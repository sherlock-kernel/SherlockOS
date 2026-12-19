//! The Android phone's calls (ADR 0079, lot AN-09): KDE Connect's `kdeconnect.telephony`, as
//! kdeconnect-android's `TelephonyPlugin.kt` sends it (master `b5bdeedc`, December 2026).
//!
//! | `event` | When | Fields |
//! | --- | --- | --- |
//! | `ringing` | A call rings | `phoneNumber`, `contactName` (the phone's contact, else the number), `phoneThumbnail` (the contact's photo, a JPEG in Base64) |
//! | `talking` | A call is under way, answered or dialled | the same, the number often absent for a call dialled |
//! | the last one again with `isCancel` `"true"` (a string) | The call is over | |
//! | `missedCall` | After the cancel of a call that rang | `phoneNumber`, `contactName` |
//!
//! KDE Connect cannot answer nor hang up: answering stays HFP's (ADR 0078). What it gives here:
//!
//! - a call that rings, with the caller's name, is a critical notification with « Couper la
//!   sonnerie » (`kdeconnect.telephony.request_mute`, `{"action": "mute"}`, which mutes the
//!   phone's ringer until the call ends); unless `sherlockos-phone` rings the same call over
//!   HFP within a moment, whose notification answers it;
//! - `CallList` and `Recent` on `org.sherlockos.Android1.Phone`, which « Téléphone » shows
//!   beside HFP's calls (`telephone`);
//! - no notification of a missed call: the phone's dialer gives one, and AN-04 shows it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_lite::StreamExt;
use kdeconnect::{Own, Packet};
use serde_json::{Value, json};
use zbus::Connection;
use zbus::zvariant::Value as Variant;

use crate::service::{Event, Peer, Plugin};
use crate::telephone::{self, Shared};

pub const TELEPHONY: &str = "kdeconnect.telephony";
pub const REQUEST_MUTE: &str = "kdeconnect.telephony.request_mute";

/// The calls of the session kept per phone, the most recent first.
pub const MAX_RECENT: usize = 50;
/// The longest name or number kept.
const MAX_TEXT: usize = 256;
/// The contact's photo, at most: Android sends a thumbnail of a few KiB.
pub const MAX_PHOTO: usize = 64 * 1024;
/// How long `sherlockos-phone` is given to ring the same call over HFP before the phone's own
/// notification shows: its notification answers, ours could only silence.
pub const HFP_GRACE: Duration = Duration::from_millis(1500);

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const SILENCE: &str = "silence";
const DEFAULT: &str = "default";
/// The phone application, opened on the call by a click on the notification.
const APP_PROGRAM: &str = "sherlockos-phone-app";

/// What the phone said of a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub event: String,
    pub cancel: bool,
    /// Empty when hidden.
    pub number: String,
    /// The phone's contact, empty when it is only the number.
    pub name: String,
    pub photo: Vec<u8>,
}

impl Said {
    pub fn parse(packet: &Packet) -> Option<Said> {
        let body = &packet.body;
        let event = body.get("event")?.as_str()?.to_owned();
        // Android writes `"true"`, the documentation and kdeconnect-kde a boolean.
        let cancel = match body.get("isCancel") {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => s == "true",
            _ => false,
        };
        let text = |key: &str| {
            body.get(key)
                .and_then(Value::as_str)
                .map(|s| crate::notifications::clean(s, MAX_TEXT))
                .unwrap_or_default()
        };
        let number = text("phoneNumber");
        let mut name = text("contactName");
        // Without the contacts' permission, Android gives the number as the name.
        if name == number || phone::number::same(&name, &number) {
            name.clear();
        }
        let photo = body
            .get("phoneThumbnail")
            .and_then(Value::as_str)
            .map(crate::messages::thumbnail)
            .filter(|p| p.len() <= MAX_PHOTO)
            .unwrap_or_default();
        Some(Said {
            event,
            cancel,
            number,
            name,
            photo,
        })
    }
}

/// The call the phone has now: it has one at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ongoing {
    pub number: String,
    pub name: String,
    pub photo: Vec<u8>,
    pub ringing: bool,
    /// It rang here before it was under way: answered, not dialled.
    pub rang: bool,
    /// Its ringer muted from here.
    pub silenced: bool,
    /// Seconds since 1970, when it started ringing or talking.
    pub since: i64,
}

/// What a call of the session was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Missed,
    Incoming,
    Outgoing,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Missed => "missed",
            Kind::Incoming => "incoming",
            Kind::Outgoing => "outgoing",
        }
    }
}

/// A call of the session, over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Past {
    pub number: String,
    pub name: String,
    pub kind: Kind,
    /// Seconds since 1970.
    pub time: i64,
}

/// The calls of one phone.
#[derive(Debug, Default)]
pub struct Calls {
    pub now: Option<Ongoing>,
    /// The most recent first.
    pub recent: Vec<Past>,
}

/// What the notifications' thread is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A call rings: shown after the grace, unless HFP rings it.
    Rings,
    /// The ringer muted: the notification says so, without its button.
    Silenced,
    /// No call rings any more.
    Over,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

impl Calls {
    /// What the phone said, filed: what the notification does.
    pub fn file(&mut self, said: Said, at: i64) -> Option<Change> {
        match (said.event.as_str(), said.cancel) {
            ("ringing", false) => {
                self.now = Some(Ongoing {
                    number: said.number,
                    name: said.name,
                    photo: said.photo,
                    ringing: true,
                    rang: true,
                    silenced: false,
                    since: at,
                });
                Some(Change::Rings)
            }
            ("talking", false) => {
                let rang = self.now.as_ref().is_some_and(|c| c.ringing);
                let was = self.now.take();
                let (number, name, photo) = match was {
                    // A call dialled gives no number: the one that rang is kept.
                    Some(c) if said.number.is_empty() && rang => (c.number, c.name, c.photo),
                    _ => (said.number, said.name, said.photo),
                };
                self.now = Some(Ongoing {
                    number,
                    name,
                    photo,
                    ringing: false,
                    rang,
                    silenced: false,
                    since: at,
                });
                rang.then_some(Change::Over)
            }
            ("ringing", true) => {
                let was = self.now.take();
                was.is_some().then_some(Change::Over)
            }
            ("talking", true) => {
                if let Some(c) = self.now.take() {
                    let kind = if c.rang {
                        Kind::Incoming
                    } else {
                        Kind::Outgoing
                    };
                    self.remember(Past {
                        number: c.number,
                        name: c.name,
                        kind,
                        time: c.since,
                    });
                }
                None
            }
            ("missedCall", _) => {
                self.remember(Past {
                    number: said.number,
                    name: said.name,
                    kind: Kind::Missed,
                    time: at,
                });
                // A cancel lost on the way: nothing rings after a missed call.
                self.now.take().filter(|c| c.ringing).map(|_| Change::Over)
            }
            _ => None,
        }
    }

    fn remember(&mut self, past: Past) {
        self.recent.insert(0, past);
        self.recent.truncate(MAX_RECENT);
    }

    /// The link is over: no call is known under way.
    pub fn unlinked(&mut self) -> Option<Change> {
        self.now.take().filter(|c| c.ringing).map(|_| Change::Over)
    }
}

/// A line of `CallList`: number, name, `ringing` or `talking`, whether its ringer is muted,
/// since (seconds), the contact's photo (JPEG bytes, or empty).
pub type CallLine = (String, String, String, bool, i64, Vec<u8>);
/// A line of `Recent`: number, name, `missed`, `incoming` or `outgoing`, time (seconds).
pub type RecentLine = (String, String, String, i64);

impl Ongoing {
    pub fn line(&self) -> CallLine {
        (
            self.number.clone(),
            self.name.clone(),
            if self.ringing { "ringing" } else { "talking" }.to_owned(),
            self.silenced,
            self.since,
            self.photo.clone(),
        )
    }
}

impl Past {
    pub fn line(&self) -> RecentLine {
        (
            self.number.clone(),
            self.name.clone(),
            self.kind.key().to_owned(),
            self.time,
        )
    }
}

/// The ringer of `device`'s call muted: the packet sent, the call said silenced. Whether it
/// was.
pub fn silence(shared: &Shared, device: &str) -> bool {
    let mut telephone = telephone::lock(shared);
    let Some(handset) = telephone.phones.get_mut(device) else {
        return false;
    };
    let Some(call) = handset.calls.now.as_mut().filter(|c| c.ringing) else {
        return false;
    };
    call.silenced = true;
    let sent = telephone.send(
        device,
        Packet::with(REQUEST_MUTE, json!({"action": "mute"})),
    );
    telephone.changed();
    if sent && let Some(jobs) = &telephone.calls_jobs {
        let _ = jobs.send(Job::Change(device.to_owned(), Change::Silenced));
    }
    sent
}

/// The plugin.
pub struct CallsPlugin {
    shared: Shared,
    bus: Connection,
    grace: Duration,
    /// `phone.conf`, whose `calls` switch is read at each packet (lot AN-05).
    settings: Option<PathBuf>,
}

impl CallsPlugin {
    pub fn new(bus: Connection, shared: Shared) -> CallsPlugin {
        CallsPlugin {
            shared,
            bus,
            grace: HFP_GRACE,
            settings: None,
        }
    }

    /// `phone.conf`'s `calls = false`: the phone's calls no longer ring on the desktop.
    pub fn with_settings(mut self, settings: Option<PathBuf>) -> CallsPlugin {
        self.settings = settings;
        self
    }

    /// The moment HFP is given (the tests' is short).
    pub fn with_grace(mut self, grace: Duration) -> CallsPlugin {
        self.grace = grace;
        self
    }

    fn job(&self, job: Job) {
        if let Some(jobs) = &telephone::lock(&self.shared).calls_jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Plugin for CallsPlugin {
    fn incoming(&self) -> &'static [&'static str] {
        &[TELEPHONY]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[REQUEST_MUTE]
    }

    fn start(&mut self, _own: Arc<Own>, _events: Sender<Event>) {
        let (jobs, receiver) = channel();
        telephone::lock(&self.shared).calls_jobs = Some(jobs.clone());
        let bus = self.bus.clone();
        let _ = std::thread::Builder::new()
            .name("android-calls-answers".into())
            .spawn(move || {
                if let Err(error) = zbus::block_on(listen(&bus, &jobs)) {
                    tracing::warn!(%error, "the calls' notifications are not heard");
                }
            });
        let worker = Worker {
            bus: self.bus.clone(),
            shared: self.shared.clone(),
            grace: self.grace,
            open: HashMap::new(),
        };
        let _ = std::thread::Builder::new()
            .name("android-calls".into())
            .spawn(move || worker.run(&receiver));
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        if !crate::switched_on(self.settings.as_deref(), |c| c.calls) {
            tracing::debug!(device = %peer.id, "the phone's calls are switched off");
            return;
        }
        let Some(said) = Said::parse(&packet) else {
            tracing::debug!(device = %peer.id, "a call's packet unreadable");
            return;
        };
        let change = {
            let mut telephone = telephone::lock(&self.shared);
            let handset = telephone.phones.entry(peer.id.clone()).or_default();
            if handset.name.is_empty() {
                handset.name.clone_from(&peer.name);
            }
            let change = handset.calls.file(said, now());
            telephone.changed();
            change
        };
        if let Some(change) = change {
            self.job(Job::Change(peer.id.clone(), change));
        }
    }

    fn unlinked(&mut self, device_id: &str) {
        let change = {
            let mut telephone = telephone::lock(&self.shared);
            let change = telephone
                .phones
                .get_mut(device_id)
                .and_then(|h| h.calls.unlinked());
            telephone.changed();
            change
        };
        if let Some(change) = change {
            self.job(Job::Change(device_id.to_owned(), change));
        }
    }

    fn unpaired(&mut self, device_id: &str) {
        self.job(Job::Change(device_id.to_owned(), Change::Over));
    }
}

/// What the notifications' thread does.
#[derive(Debug)]
pub enum Job {
    Change(String, Change),
    /// The grace is over for the call of a phone that rang at this time.
    Shown(String, i64),
    Action(u32, String),
    Closed(u32),
}

async fn listen(bus: &Connection, jobs: &Sender<Job>) -> zbus::Result<()> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(NOTIFICATIONS)?
        .path(NOTIFICATIONS_PATH)?
        .build();
    let mut signals = zbus::MessageStream::for_match_rule(rule, bus, Some(64)).await?;
    while let Some(message) = signals.next().await {
        let Ok(message) = message else { continue };
        let header = message.header();
        let job = match header.member().map(|m| m.as_str()) {
            Some("ActionInvoked") => message
                .body()
                .deserialize::<(u32, String)>()
                .ok()
                .map(|(id, key)| Job::Action(id, key)),
            Some("NotificationClosed") => message
                .body()
                .deserialize::<(u32, u32)>()
                .ok()
                .map(|(id, _)| Job::Closed(id)),
            _ => None,
        };
        if let Some(job) = job
            && jobs.send(job).is_err()
        {
            break;
        }
    }
    Ok(())
}

struct Worker {
    bus: Connection,
    shared: Shared,
    grace: Duration,
    /// By phone, the desktop's id of its call's notification.
    open: HashMap<String, u32>,
}

impl Worker {
    fn run(mut self, jobs: &Receiver<Job>) {
        let sender = telephone::lock(&self.shared).calls_jobs.clone();
        while let Ok(job) = jobs.recv() {
            match job {
                Job::Change(device, Change::Rings) => {
                    let since = self.ringing(&device).map(|c| c.since);
                    if let (Some(since), Some(sender)) = (since, sender.clone()) {
                        let grace = self.grace;
                        let _ = std::thread::Builder::new()
                            .name("android-call-grace".into())
                            .spawn(move || {
                                std::thread::sleep(grace);
                                let _ = sender.send(Job::Shown(device, since));
                            });
                    }
                }
                Job::Shown(device, since) => {
                    let Some(call) = self.ringing(&device).filter(|c| c.since == since) else {
                        continue;
                    };
                    if hfp_rings(&self.bus, &call.number) {
                        tracing::debug!("the call rings over HFP: its notification answers it");
                        continue;
                    }
                    self.show(&device, &call);
                }
                Job::Change(device, Change::Silenced) => {
                    if let (Some(call), Some(_)) = (self.ringing(&device), self.open.get(&device)) {
                        self.show(&device, &call);
                    }
                }
                Job::Change(device, Change::Over) => {
                    if let Some(id) = self.open.remove(&device) {
                        self.close(id);
                    }
                }
                Job::Action(id, key) => {
                    let Some(device) = self.device_of(id) else {
                        continue;
                    };
                    match key.as_str() {
                        SILENCE => {
                            silence(&self.shared, &device);
                        }
                        DEFAULT => crate::files::start(APP_PROGRAM, "--call"),
                        _ => {}
                    }
                }
                Job::Closed(id) => {
                    if let Some(device) = self.device_of(id) {
                        self.open.remove(&device);
                    }
                }
            }
        }
    }

    fn device_of(&self, id: u32) -> Option<String> {
        self.open
            .iter()
            .find(|(_, open)| **open == id)
            .map(|(device, _)| device.clone())
    }

    fn ringing(&self, device: &str) -> Option<Ongoing> {
        let telephone = telephone::lock(&self.shared);
        telephone
            .phones
            .get(device)
            .and_then(|h| h.calls.now.clone())
            .filter(|c| c.ringing)
    }

    /// The call's notification: who calls, on which phone, « Couper la sonnerie » until it is.
    fn show(&mut self, device: &str, call: &Ongoing) {
        let phone_name = telephone::lock(&self.shared)
            .phones
            .get(device)
            .map(|h| h.name.clone())
            .unwrap_or_default();
        let summary = if !call.name.is_empty() {
            call.name.clone()
        } else if !call.number.is_empty() {
            call.number.clone()
        } else {
            sherlock_ui::phone::HIDDEN_NUMBER.get().to_owned()
        };
        let mut body = sherlock_ui::t!("android-call-ringing", phone = phone_name.as_str());
        if !call.name.is_empty() && !call.number.is_empty() {
            body = format!("{body}\n{}", call.number);
        }
        if call.silenced {
            body = format!("{body}\n{}", sherlock_ui::android::CALL_SILENCED.get());
        }
        let mut actions: Vec<&str> = vec![DEFAULT, sherlock_ui::phone::app::NAME.get()];
        if !call.silenced {
            actions.extend([SILENCE, sherlock_ui::android::CALL_SILENCE.get()]);
        }
        let hints: HashMap<&str, Variant<'_>> = HashMap::from([
            ("urgency", Variant::U8(2)),
            ("resident", Variant::Bool(true)),
            ("category", Variant::Str("call.incoming".into())),
            ("desktop-entry", Variant::Str("phone".into())),
        ]);
        let replaces = self.open.get(device).copied().unwrap_or(0);
        let reply = zbus::block_on(self.bus.call_method(
            Some(NOTIFICATIONS),
            NOTIFICATIONS_PATH,
            Some(NOTIFICATIONS),
            "Notify",
            &(
                sherlock_ui::phone::PHONE.get(),
                replaces,
                "call-start",
                summary.as_str(),
                escape(&body).as_str(),
                actions,
                hints,
                0i32,
            ),
        ));
        match reply.and_then(|r| r.body().deserialize::<u32>()) {
            Ok(id) => {
                self.open.insert(device.to_owned(), id);
            }
            Err(error) => tracing::info!(%error, "the call could not be shown"),
        }
    }

    fn close(&self, id: u32) {
        let _ = zbus::block_on(self.bus.call_method(
            Some(NOTIFICATIONS),
            NOTIFICATIONS_PATH,
            Some(NOTIFICATIONS),
            "CloseNotification",
            &(id,),
        ));
    }
}

fn escape(text: &str) -> String {
    crate::notifications::escape(text)
}

/// Whether `sherlockos-phone` has a call that rings from `number` over HFP (both hidden counts):
/// then its notification, which answers, is the one shown.
fn hfp_rings(bus: &Connection, number: &str) -> bool {
    let reply = zbus::block_on(bus.call_method(
        Some(phone::bus::NAME),
        phone::bus::PATH,
        Some(phone::bus::INTERFACE),
        "CallList",
        &(),
    ));
    let Ok(reply) = reply else { return false };
    let Ok(calls) = reply
        .body()
        .deserialize::<Vec<(String, String, String, String)>>()
    else {
        return false;
    };
    calls.iter().any(|(_, theirs, _, state)| {
        matches!(state.as_str(), "incoming" | "waiting")
            && ((theirs.is_empty() && number.is_empty()) || phone::number::same(theirs, number))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(event: &str, number: &str, name: &str) -> Packet {
        Packet::with(
            TELEPHONY,
            json!({"event": event, "phoneNumber": number, "contactName": name}),
        )
    }

    fn cancel(mut packet: Packet) -> Packet {
        packet.body.insert("isCancel".into(), json!("true"));
        packet
    }

    fn file(calls: &mut Calls, packet: &Packet, at: i64) -> Option<Change> {
        calls.file(Said::parse(packet).unwrap(), at)
    }

    #[test]
    fn a_call_reads_as_android_sends_it() {
        let ringing = said("ringing", "+33 6 12 34 56 78", "Marie Curie");
        let s = Said::parse(&ringing).unwrap();
        assert_eq!((s.event.as_str(), s.cancel), ("ringing", false));
        assert_eq!(s.name, "Marie Curie");
        assert!(Said::parse(&cancel(ringing)).unwrap().cancel);
        // The documentation's boolean too.
        let mut other = said("talking", "0612345678", "0612345678");
        other.body.insert("isCancel".into(), json!(true));
        let s = Said::parse(&other).unwrap();
        assert!(s.cancel);
        assert!(s.name.is_empty(), "the number given as a name is no name");
        assert!(Said::parse(&Packet::with(TELEPHONY, json!({}))).is_none());
    }

    #[test]
    fn a_call_that_rings_is_answered_hung_up_or_missed() {
        let mut calls = Calls::default();
        let ringing = said("ringing", "+33612345678", "Marie Curie");
        assert_eq!(file(&mut calls, &ringing, 10), Some(Change::Rings));
        assert!(calls.now.as_ref().unwrap().ringing);
        // Answered on the phone: under way, the notification gone.
        let talking = said("talking", "+33612345678", "Marie Curie");
        assert_eq!(file(&mut calls, &talking, 15), Some(Change::Over));
        assert!(!calls.now.as_ref().unwrap().ringing);
        assert_eq!(file(&mut calls, &cancel(talking), 90), None);
        assert_eq!(calls.now, None);
        assert_eq!(calls.recent[0].kind, Kind::Incoming);
        assert_eq!(calls.recent[0].time, 15);

        // Rings, then nobody answers: the cancel, then the missed call.
        let paul = said("ringing", "+33698765432", "Paul Langevin");
        file(&mut calls, &paul, 100);
        assert_eq!(file(&mut calls, &cancel(paul), 120), Some(Change::Over));
        assert_eq!(
            file(
                &mut calls,
                &said("missedCall", "+33698765432", "Paul Langevin"),
                120
            ),
            None
        );
        assert_eq!(calls.recent[0].kind, Kind::Missed);
        assert_eq!(calls.recent[0].name, "Paul Langevin");

        // A call dialled on the phone, without its number.
        file(&mut calls, &said("talking", "", ""), 200);
        file(&mut calls, &cancel(said("talking", "", "")), 260);
        assert_eq!(calls.recent[0].kind, Kind::Outgoing);
        assert_eq!(calls.recent.len(), 3);
    }

    #[test]
    fn the_session_keeps_its_last_calls_only() {
        let mut calls = Calls::default();
        for i in 0..(MAX_RECENT + 10) {
            let at = i64::try_from(i).unwrap();
            file(&mut calls, &said("missedCall", "0612345678", ""), at);
        }
        assert_eq!(calls.recent.len(), MAX_RECENT);
        assert_eq!(calls.recent[0].time, i64::try_from(MAX_RECENT + 9).unwrap());
    }

    #[test]
    fn the_link_lost_ends_the_call_that_rang() {
        let mut calls = Calls::default();
        file(&mut calls, &said("ringing", "0612345678", ""), 1);
        assert_eq!(calls.unlinked(), Some(Change::Over));
        assert_eq!(calls.unlinked(), None);
    }
}
