//! The iPhone's notification centre as the desktop shows it (lot PL-03): ANCS's events and
//! answers in, what to write to the Control Point and which desktop notifications to show or
//! close out. No bus here: the service does the writing and the showing (`service`), the tests
//! drive this with bytes and a fake clock.
//!
//! - Every notification the phone tells of is asked for its attributes, then its application's
//!   name once per application, one command at a time (`ancs::Answers`); an answer awaited for
//!   more than `GIVE_UP` is given up and the next command written.
//! - Every application is shown, none filtered by default (ADR 0078); a muted one (Control
//!   Room, `phone.conf`'s `muted`) is dropped once its identifier is known, and still listed
//!   among the applications seen.
//! - « Pre-existing » notifications (already on the phone when the link came up) are shown too,
//!   quietly.
//! - At most `OPEN_MAX` are open: the oldest is closed for a new one.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::ancs::{self, Action, Answer, Answers, Category, Command, Event, Kind, Notification};

/// How long an answer of the Data Source is waited for.
pub const GIVE_UP: Duration = Duration::from_secs(2);
/// The most notifications of the phone open on the desktop.
pub const OPEN_MAX: usize = 64;
/// The most notifications waiting for their attributes or their application's name.
const WAITING_MAX: usize = 256;
/// The most applications remembered.
const APPS_MAX: usize = 512;

/// A notification to show on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub uid: u32,
    /// The desktop notification it replaces, 0 for a new one.
    pub replaces: u32,
    pub category: Category,
    /// The application's bundle identifier and display name.
    pub app: String,
    pub app_name: String,
    pub notification: Notification,
    /// Already on the phone when the link came up, or silent: no sound.
    pub quiet: bool,
    /// Pre-existing: low urgency.
    pub pre_existing: bool,
    pub important: bool,
}

/// What the service must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Write this command to the Control Point.
    Write(Command),
    Show(Shown),
    /// Close this desktop notification.
    Close(u32),
}

/// The centre's state.
#[derive(Debug, Default)]
pub struct Center {
    answers: Answers,
    asked_at: Option<Instant>,
    /// What is being answered, kept to give up an application's name.
    asking: Option<Command>,
    queue: VecDeque<Command>,
    /// The events whose attributes are awaited.
    pending: HashMap<u32, Event>,
    /// Notifications whose application's name is awaited, by application.
    waiting_app: HashMap<String, Vec<(Event, Notification)>>,
    /// The applications seen: bundle identifier to display name.
    apps: BTreeMap<String, String>,
    /// The phone's notifications open on the desktop: UID to the desktop's id, and their order.
    open: HashMap<u32, u32>,
    order: VecDeque<u32>,
}

impl Center {
    /// The applications seen since the link came up (or `clear`), by name.
    pub fn apps(&self) -> Vec<(String, String)> {
        let mut apps: Vec<(String, String)> = self
            .apps
            .iter()
            .map(|(id, name)| (id.clone(), name.clone()))
            .collect();
        apps.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then(a.0.cmp(&b.0))
        });
        apps
    }

    /// A value of the Notification Source.
    pub fn event(&mut self, bytes: &[u8], now: Instant) -> Result<Vec<Effect>, ancs::Error> {
        let event = Event::parse(bytes)?;
        let mut effects = Vec::new();
        match event.kind {
            Kind::Removed => {
                self.pending.remove(&event.uid);
                self.queue
                    .retain(|c| *c != Command::NotificationAttributes(event.uid));
                if let Some(id) = self.open.remove(&event.uid) {
                    self.order.retain(|uid| *uid != event.uid);
                    effects.push(Effect::Close(id));
                }
            }
            Kind::Added | Kind::Modified => {
                if self.pending.len() < WAITING_MAX {
                    let command = Command::NotificationAttributes(event.uid);
                    if self.pending.insert(event.uid, event).is_none() {
                        self.queue.push_back(command);
                    }
                }
            }
        }
        effects.extend(self.pump(now));
        Ok(effects)
    }

    /// A value of the Data Source. `muted` says whether an application is muted. An answer
    /// that cannot be read is left out, and the next command written.
    pub fn data(
        &mut self,
        bytes: &[u8],
        now: Instant,
        muted: &dyn Fn(&str) -> bool,
    ) -> Vec<Effect> {
        let mut effects = Vec::new();
        match self.answers.push(bytes) {
            Ok(None) => return effects,
            Ok(Some(Answer::Notification(notification))) => {
                self.asking = None;
                if let Some(event) = self.pending.remove(&notification.uid) {
                    self.received(event, notification, muted, &mut effects);
                }
            }
            Ok(Some(Answer::App(app))) => {
                self.asking = None;
                self.named(app.id, app.name, muted, &mut effects);
            }
            Err(error) => {
                tracing::debug!(%error, "an answer of the phone left out");
                if let Some(Command::AppAttributes(app)) = self.asking.take() {
                    self.named(app.clone(), app, muted, &mut effects);
                }
            }
        }
        effects.extend(self.pump(now));
        effects
    }

    fn received(
        &mut self,
        event: Event,
        notification: Notification,
        muted: &dyn Fn(&str) -> bool,
        effects: &mut Vec<Effect>,
    ) {
        if notification.app.is_empty() {
            // No application said: shown under the phone's own name.
            self.show(event, notification, String::new(), muted, effects);
            return;
        }
        if let Some(name) = self.apps.get(&notification.app).cloned() {
            self.show(event, notification, name, muted, effects);
            return;
        }
        let app = notification.app.clone();
        let waiting = self.waiting_app.entry(app.clone()).or_default();
        if waiting.len() < WAITING_MAX {
            waiting.push((event, notification));
        }
        let command = Command::AppAttributes(app);
        let asked = self.asking.as_ref() == Some(&command) || self.queue.contains(&command);
        if !asked {
            // Its name first: the notification waits for it.
            self.queue.push_front(command);
        }
    }

    fn named(
        &mut self,
        app: String,
        name: String,
        muted: &dyn Fn(&str) -> bool,
        effects: &mut Vec<Effect>,
    ) {
        let name = if name.is_empty() { app.clone() } else { name };
        if self.apps.len() < APPS_MAX || self.apps.contains_key(&app) {
            self.apps.insert(app.clone(), name.clone());
        }
        for (event, notification) in self.waiting_app.remove(&app).unwrap_or_default() {
            self.show(event, notification, name.clone(), muted, effects);
        }
    }

    fn show(
        &mut self,
        event: Event,
        notification: Notification,
        app_name: String,
        muted: &dyn Fn(&str) -> bool,
        effects: &mut Vec<Effect>,
    ) {
        if !notification.app.is_empty() && muted(&notification.app) {
            return;
        }
        let uid = notification.uid;
        let replaces = self.open.get(&uid).copied().unwrap_or(0);
        if replaces == 0
            && self.open.len() >= OPEN_MAX
            && let Some(oldest) = self.order.pop_front()
            && let Some(id) = self.open.remove(&oldest)
        {
            effects.push(Effect::Close(id));
        }
        effects.push(Effect::Show(Shown {
            uid,
            replaces,
            category: event.category,
            app: notification.app.clone(),
            app_name,
            quiet: event.flags.pre_existing() || event.flags.silent(),
            pre_existing: event.flags.pre_existing(),
            important: event.flags.important(),
            notification,
        }));
    }

    /// The desktop showed `uid` as `id`.
    pub fn shown(&mut self, uid: u32, id: u32) {
        if self.open.insert(uid, id).is_none() {
            self.order.push_back(uid);
        }
    }

    /// The command of a button of the desktop notification `id`: `positive` or `negative`.
    pub fn action(&self, id: u32, key: &str) -> Option<Command> {
        let uid = self.uid_of(id)?;
        let action = match key {
            "positive" => Action::Positive,
            "negative" => Action::Negative,
            _ => return None,
        };
        Some(Command::PerformAction(uid, action))
    }

    /// The phone's UID of the desktop notification `id`.
    pub fn uid_of(&self, id: u32) -> Option<u32> {
        self.open
            .iter()
            .find(|(_, d)| **d == id)
            .map(|(uid, _)| *uid)
    }

    /// The desktop notification `id` was closed.
    pub fn closed(&mut self, id: u32) {
        if let Some(uid) = self.uid_of(id) {
            self.open.remove(&uid);
            self.order.retain(|u| *u != uid);
        }
    }

    /// Time passed: an answer awaited too long is given up, the next command written.
    pub fn tick(&mut self, now: Instant, muted: &dyn Fn(&str) -> bool) -> Vec<Effect> {
        let mut effects = Vec::new();
        let late = self
            .asked_at
            .is_some_and(|at| self.answers.waiting() && now.duration_since(at) >= GIVE_UP);
        if late {
            self.answers.forget();
            if let Some(Command::AppAttributes(app)) = self.asking.take() {
                // Shown under its identifier rather than never.
                self.named(app.clone(), app, muted, &mut effects);
            }
        }
        effects.extend(self.pump(now));
        effects
    }

    /// The next command, when none is being answered.
    fn pump(&mut self, now: Instant) -> Vec<Effect> {
        if self.answers.waiting() {
            return Vec::new();
        }
        let Some(command) = self.queue.pop_front() else {
            return Vec::new();
        };
        self.answers.ask(&command);
        self.asked_at = Some(now);
        self.asking = Some(command.clone());
        vec![Effect::Write(command)]
    }

    /// The link went: nothing more is awaited; what is open stays (`clear` closes it).
    pub fn unlinked(&mut self) {
        self.answers.forget();
        self.asking = None;
        self.queue.clear();
        self.pending.clear();
        self.waiting_app.clear();
    }

    /// Everything forgotten: the desktop notifications open are returned to be closed.
    pub fn clear(&mut self) -> Vec<Effect> {
        self.unlinked();
        self.apps.clear();
        self.order.clear();
        self.open.drain().map(|(_, id)| Effect::Close(id)).collect()
    }
}
