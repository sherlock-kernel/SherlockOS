//! The sheet: state, messages, update and view.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use iced::keyboard::{self, key::Named};
use iced::widget::{Space, button, column, container, operation, row, stack, svg, text};
use iced::window::{self, Id};
use iced::{Alignment, Element, Event, Length, Subscription, Task, event};
use iced_exwlshell::to_layer_message;
use sherlock_ui::animated::reveal;
use sherlock_ui::auth::{self as look, text as texts};
use sherlock_ui::caps_lock::{self, CapsLock};
use sherlock_ui::component as ui;
use sherlock_ui::focus;
use sherlock_ui::icon::Icon;
use sherlock_ui::motion::{self, Animation, Ease, Fade};
use sherlock_ui::surface::{Elevation, shadowed};
use sherlock_ui::{color, metrics, typography};
use system_services::agent::{Asked, Event as Polkit, Said};
use system_services::bluetooth_agent;
use system_services::conversation::about_fingerprint;
use system_services::network_agent;
use system_services::prompter;
use system_services::secret::Secret;

use crate::who::{Apps, Asker};

/// Id of the password field, to give it the keyboard.
pub const PASSWORD: &str = "password";

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    /// What polkit's agent says: a question, PAM's words, the end.
    Polkit(Polkit),
    /// The program cannot be the session's agent: it stops.
    NoAgent,
    /// A surface iced_exwlshell made: the sheet's, or the one that readies the renderer.
    Surface(Id),
    /// The application that asks the question `cookie`, found off the interface's thread.
    Asker(String, Option<Asker>),
    Typed(String),
    /// The new password typed a second time (lot UX-04).
    TypedAgain(String),
    /// The box beside the question, ticked or not (lot UX-04).
    Choice(bool),
    Reveal,
    Submit,
    Cancel,
    Details,
    Focus(focus::Direction),
    /// Another key pressed or released: Caps Lock may have changed (lot D-80d).
    Keys,
    Frame(Instant),
    Theme(color::Theme),
}

/// Where a question is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// The password is typed.
    Asking,
    /// It was sent: PAM checks it.
    Checking,
    /// Accepted, at this time of the clock: the sheet says so, then leaves.
    Allowed(Duration),
}

/// What PAM said of the fingerprint reader for this try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    /// No reader, or PAM does not use one.
    None,
    /// It waits for a finger.
    Waiting,
    /// The finger was not recognized, or the reader gave up.
    Failed,
}

/// The question shown.
#[derive(Debug, Clone)]
pub struct Question {
    pub asked: Asked,
    /// The application that asks, once found.
    pub asker: Option<Asker>,
    pub password: String,
    /// A new password typed a second time (the keyring's, lot UX-04).
    pub again: String,
    /// The password shows in clear.
    pub reveal: bool,
    pub phase: Phase,
    /// The password before this one was refused.
    pub wrong: bool,
    pub reader: Reader,
    /// What PAM says besides, in its own words.
    pub said: Option<String>,
    /// The details are unfolded.
    pub details: bool,
    /// When the field started shaking.
    shaken: Option<Duration>,
    /// When the question was shown, on the sheet's clock.
    since: Duration,
}

impl Question {
    fn new(asked: Asked, since: Duration) -> Self {
        // A question of NetworkManager, or of the keyring, comes once the secret given before
        // was refused.
        let wrong =
            asked.again && (look::network::is(&asked.action) || look::keyring::is(&asked.action));
        Self {
            asked,
            asker: None,
            password: String::new(),
            again: String::new(),
            reveal: false,
            phase: Phase::Asking,
            wrong,
            reader: Reader::None,
            said: None,
            details: false,
            shaken: None,
            since,
        }
    }

    /// The title: what is asked, in one plain sentence. SherlockOS's own for the actions it
    /// knows, polkit's message for the others.
    pub fn title(&self) -> String {
        let details = &self.asked.details;
        let detail = |key: &str| details.get(key).map_or("", String::as_str);
        let ours = look::network::title(&self.asked.action)
            .or_else(|| look::bluetooth::title(&self.asked.action));
        if let Some(title) = ours {
            return title.get().to_owned();
        }
        if self.keyring() {
            // The caller's own words: its message, else its window's title, else ours.
            let said = [self.asked.message.as_str(), detail(prompter::DETAIL_TITLE)];
            return match said.iter().find(|said| !said.trim().is_empty()) {
                Some(said) => said.trim().to_owned(),
                None => look::keyring::title(&self.asked.action).get().to_owned(),
            };
        }
        if self.asked.action == "org.freedesktop.systemd1.manage-units"
            && let Some(sentence) = look::unit_action(detail("unit"), detail("verb"))
        {
            return sentence;
        }
        if let Some(sentence) = look::action(&self.asked.action) {
            return sentence.get().to_owned();
        }
        let message = self.asked.message.trim().trim_end_matches('.');
        if message.is_empty() {
            texts::TITLE.get().to_owned()
        } else {
            message.to_owned()
        }
    }

    /// The sentence under the title: who needs the password.
    pub fn needed(&self) -> String {
        if self.bluetooth() {
            let detail = |key: &str| self.asked.details.get(key).map_or("", String::as_str);
            return look::bluetooth::needed(
                &self.asked.action,
                detail(bluetooth_agent::DETAIL_DEVICE),
                detail(bluetooth_agent::DETAIL_SERVICE),
            );
        }
        if self.keyring() {
            let detail = |key: &str| self.asked.details.get(key).map_or("", String::as_str);
            let said = detail(prompter::DETAIL_DESCRIPTION);
            return match said.is_empty() {
                true => look::keyring::needed(detail(prompter::DETAIL_CALLER)),
                false => said.to_owned(),
            };
        }
        if self.network() {
            // What the VPN's plugin says itself, when it does; else our sentence.
            let said = self.asked.message.trim();
            if !said.is_empty() {
                return said.to_owned();
            }
            let detail = |key: &str| self.asked.details.get(key).map_or("", String::as_str);
            return look::network::needed(
                &self.asked.action,
                detail(network_agent::DETAIL_NETWORK),
                detail(network_agent::DETAIL_SECRET),
            );
        }
        match &self.asker {
            Some(asker) => texts::needed_by(&asker.name),
            None => texts::NEEDED.get().to_owned(),
        }
    }

    /// The line under the field and whether it is a problem: the most recent thing to know.
    pub fn hint(&self) -> Option<(Hint, String)> {
        if let Phase::Allowed(_) = self.phase {
            return Some((Hint::Allowed, texts::ALLOWED.get().to_owned()));
        }
        if self.phase == Phase::Checking {
            return Some((Hint::Checking, texts::CHECKING.get().to_owned()));
        }
        if self.keyring() {
            // A new password typed twice: said while the two differ.
            if !self.again.is_empty() && self.again != self.password {
                return Some((Hint::Problem, look::keyring::DIFFERENT.get().to_owned()));
            }
            if self.wrong && self.password.is_empty() {
                // Why, in the caller's words when it has some.
                let said = self.asked.details.get(prompter::DETAIL_WARNING);
                let line = said.map_or_else(|| look::keyring::WRONG.get().to_owned(), Clone::clone);
                return Some((Hint::Problem, line));
            }
            return None;
        }
        if self.wrong && self.password.is_empty() {
            let line = match self.network() {
                true => look::network::WRONG,
                false => texts::WRONG,
            };
            return Some((Hint::Problem, line.get().to_owned()));
        }
        // A request nobody here may have started: said, under what it asks.
        if self.bluetooth() {
            let asks = look::bluetooth::accept(&self.asked.action).is_some();
            return asks.then(|| (Hint::Said, look::bluetooth::CAUTION.get().to_owned()));
        }
        match self.reader {
            Reader::Failed => Some((Hint::Problem, texts::FINGERPRINT_FAILED.get().to_owned())),
            Reader::Waiting => Some((Hint::Fingerprint, texts::FINGERPRINT.get().to_owned())),
            Reader::None => self.said.clone().map(|said| (Hint::Said, said)),
        }
    }

    /// The details: what polkit itself says of the question, label then value.
    pub fn detail_lines(&self) -> Vec<(&'static str, String)> {
        let mut lines = Vec::new();
        let details = &self.asked.details;
        if self.bluetooth() {
            let labels = [
                (
                    bluetooth_agent::DETAIL_DEVICE,
                    look::bluetooth::DETAIL_DEVICE,
                ),
                (
                    bluetooth_agent::DETAIL_ADDRESS,
                    look::bluetooth::DETAIL_ADDRESS,
                ),
                (
                    bluetooth_agent::DETAIL_SERVICE,
                    look::bluetooth::DETAIL_SERVICE,
                ),
            ];
            for (key, label) in labels {
                if let Some(value) = details.get(key).filter(|value| !value.is_empty()) {
                    lines.push((label.get(), value.clone()));
                }
            }
            return lines;
        }
        if self.keyring() {
            let labels = [
                (prompter::DETAIL_CALLER, look::keyring::DETAIL_CALLER),
                (prompter::DETAIL_TITLE, look::keyring::DETAIL_TITLE),
            ];
            let title = self.title();
            for (key, label) in labels {
                let value = details.get(key).filter(|value| !value.is_empty());
                if let Some(value) = value.filter(|value| **value != title) {
                    lines.push((label.get(), value.clone()));
                }
            }
            return lines;
        }
        if self.network() {
            let labels = [
                (
                    network_agent::DETAIL_NETWORK,
                    look::network::DETAIL_CONNECTION,
                ),
                (network_agent::DETAIL_SECRET, look::network::DETAIL_SECRET),
            ];
            for (key, label) in labels {
                if let Some(value) = details.get(key).filter(|value| !value.is_empty()) {
                    lines.push((label.get(), value.clone()));
                }
            }
            return lines;
        }
        if let Some(command) = details
            .get("command_line")
            .or_else(|| details.get("program"))
        {
            lines.push((texts::DETAIL_COMMAND.get(), command.clone()));
        }
        if let Some(unit) = details.get("unit") {
            lines.push((texts::DETAIL_UNIT.get(), unit.clone()));
        }
        lines.push((texts::DETAIL_ACTION.get(), self.asked.action.clone()));
        let message = self.asked.message.trim();
        if !message.is_empty() && message.trim_end_matches('.') != self.title() {
            lines.push((texts::DETAIL_MESSAGE.get(), message.to_owned()));
        }
        lines
    }

    /// A secret NetworkManager asks (lot UX-05), not a password polkit asks.
    pub fn network(&self) -> bool {
        look::network::is(&self.asked.action)
    }

    /// A question of the keyring's prompter (lot UX-04): the keyring's password, GnuPG's
    /// passphrase, a new password, a yes or a no.
    pub fn keyring(&self) -> bool {
        look::keyring::is(&self.asked.action)
    }

    /// A new password, typed twice.
    pub fn new_password(&self) -> bool {
        self.asked.action == look::keyring::NEW
    }

    /// A question a click answers, without anything typed: a Bluetooth question, a yes or a
    /// no of the keyring.
    pub fn typed(&self) -> bool {
        !self.bluetooth() && self.asked.action != look::keyring::CONFIRM
    }

    /// A question of the Bluetooth agent (lot UX-06): a code to look at and a click, no
    /// password.
    pub fn bluetooth(&self) -> bool {
        look::bluetooth::is(&self.asked.action)
    }

    /// The code a Bluetooth question shows, as it reads.
    pub fn code(&self) -> Option<String> {
        let code = self.asked.details.get(bluetooth_agent::DETAIL_CODE)?;
        self.bluetooth().then(|| look::bluetooth::spaced(code))
    }

    /// Whether a click may answer at `now`. A password is typed first, which takes its
    /// time; a Bluetooth question comes by itself, and a click meant for what was under it
    /// must not accept: it waits `ARMING`.
    pub fn armed(&self, now: Duration) -> bool {
        let seen = now.saturating_sub(self.since);
        match self.typed() {
            true => true,
            false if self.bluetooth() => seen >= look::bluetooth::ARMING,
            false => seen >= look::keyring::ARMING,
        }
    }

    /// Whether there is something to send at `now`: a password typed, or a Bluetooth
    /// question that can be accepted.
    pub fn ready(&self, now: Duration) -> bool {
        if self.phase != Phase::Asking {
            return false;
        }
        if self.bluetooth() {
            return look::bluetooth::accept(&self.asked.action).is_some() && self.armed(now);
        }
        match self.asked.action.as_str() {
            look::keyring::CONFIRM => self.armed(now),
            // Twice the same; an empty one is an answer (a keyring left without encryption:
            // the keyring asks to confirm it).
            look::keyring::NEW => self.again == self.password,
            _ => !self.password.is_empty(),
        }
    }

    /// The button that answers: « Autoriser », « Se connecter » for a network, « Confirmer »
    /// for a pairing; none for a code that is only shown.
    pub fn answer_label(&self) -> Option<&str> {
        if self.bluetooth() {
            return look::bluetooth::accept(&self.asked.action).map(|label| label.get());
        }
        if self.keyring() {
            // The caller's label (« Déverrouiller »), else ours.
            let said = self.asked.details.get(prompter::DETAIL_CONTINUE);
            return Some(said.map_or_else(
                || look::keyring::accept(&self.asked.action).get(),
                String::as_str,
            ));
        }
        Some(match self.network() {
            true => look::network::CONNECT.get(),
            false => texts::ALLOW.get(),
        })
    }

    /// The button that gives up: « Annuler »; « Refuser » or « Fermer » for a Bluetooth
    /// question.
    pub fn cancel_label(&self) -> &str {
        if let Some(said) = self.asked.details.get(prompter::DETAIL_CANCEL)
            && self.keyring()
        {
            return said;
        }
        match self.bluetooth() {
            true => look::bluetooth::refuse(&self.asked.action).get(),
            false => texts::CANCEL.get(),
        }
    }

    /// The password, taken out of the field and wiped with it; its second typing wiped too.
    fn take_password(&mut self) -> Secret {
        drop(Secret::new(std::mem::take(&mut self.again)));
        Secret::new(std::mem::take(&mut self.password))
    }
}

/// What the line under the field is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    Problem,
    Fingerprint,
    Checking,
    Allowed,
    Said,
    /// « Verr. Maj activé », while nothing else is to say (lot D-80d).
    CapsLock,
}

/// The agent's interface: one question at a time, the others waiting.
pub struct Sheet {
    /// Reads the installed applications, off the interface's thread, at each question.
    apps: fn() -> Apps,
    /// Told `false` when the program cannot be the session's agent (`run`).
    pub no_agent: Option<Arc<AtomicBool>>,
    /// The account of the session: a question for another one names it.
    pub user: Option<String>,
    pub surface: Option<Id>,
    /// The surface has no alpha (software rendering, ADR 0018): a plain background, as the
    /// lock screen's, instead of a scrim over the desktop. Learnt by the warm-up.
    pub opaque: bool,
    /// The small surface drawn once at the start, so that the renderer and the fonts are
    /// ready before the first question, and the frames seen since.
    warming: Option<(Id, u8)>,
    pub question: Option<Question>,
    /// The questions that came while one shows.
    pub waiting: VecDeque<Asked>,
    /// How far the sheet is open, 0 to 1, and its way out once it closes.
    opened: Animation,
    closing: Option<Fade>,
    origin: Instant,
    now: Duration,
    /// Caps Lock followed in the compositor's file (lot D-80d); never on without it.
    pub caps_lock: CapsLock,
}

impl Sheet {
    pub fn new(apps: fn() -> Apps) -> Self {
        Self {
            apps,
            no_agent: None,
            user: std::env::var("USER").ok().filter(|user| !user.is_empty()),
            surface: None,
            opaque: false,
            warming: None,
            question: None,
            waiting: VecDeque::new(),
            opened: Animation::new(look::OPEN_SPRING, 1.0, 1.0, Duration::ZERO),
            closing: None,
            origin: Instant::now(),
            now: Duration::ZERO,
            caps_lock: CapsLock::default(),
        }
    }

    /// Opens the small surface that readies the renderer (see `warming`).
    pub fn warm_up(&mut self) -> Task<Message> {
        let (id, task) = Message::layershell_open(launcher::warm_surface(crate::NAMESPACE));
        self.warming = Some((id, 0));
        task
    }

    /// The time of the clock, never before the last event's.
    fn clock(&mut self) -> Duration {
        self.now = self.now.max(self.origin.elapsed());
        self.now
    }

    /// The clock set by a test.
    pub fn at(&mut self, now: Duration) {
        self.now = now;
    }

    /// How far the sheet shows, 0 to 1: its opacity.
    pub fn presence(&self) -> f32 {
        let opened = self.opened.value(self.now).clamp(0.0, 1.0) as f32;
        self.closing
            .map_or(opened, |fade| opened * fade.value(self.now))
    }

    /// The scale of the card: it grows as it opens, shrinks a little as it leaves.
    pub fn scale(&self) -> f32 {
        match self.closing {
            Some(fade) => look::CLOSE_SCALE + (1.0 - look::CLOSE_SCALE) * fade.value(self.now),
            None => {
                let opened = self.opened.value(self.now) as f32;
                look::OPEN_SCALE + (1.0 - look::OPEN_SCALE) * opened
            }
        }
    }

    /// The horizontal offset of the field while it shakes after a wrong password.
    pub fn shake(&self) -> f32 {
        if motion::still() {
            return 0.0;
        }
        self.question
            .as_ref()
            .and_then(|q| q.shaken)
            .map_or(0.0, |at| {
                sherlock_ui::panels::shake(self.now.saturating_sub(at))
            })
    }

    fn animating(&self) -> bool {
        if self.warming.is_some() {
            return true;
        }
        if self.surface.is_none() {
            return false;
        }
        // A Bluetooth question's answer comes alive after a moment: drawn again then.
        let arming = self.question.as_ref().is_some_and(|q| !q.armed(self.now));
        let shaking = self.question.as_ref().is_some_and(|q| {
            q.shaken
                .is_some_and(|at| self.now.saturating_sub(at) < sherlock_ui::lock::screen::SHAKE)
        });
        let allowed = self
            .question
            .as_ref()
            .is_some_and(|q| matches!(q.phase, Phase::Allowed(_)));
        shaking
            || arming
            || allowed
            || self.closing.is_some()
            || !self.opened.is_done(self.now, look::PRECISION)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let frames = match self.animating() {
            true => window::frames().map(Message::Frame),
            false => Subscription::none(),
        };
        Subscription::batch([
            Subscription::run(crate::questions),
            event::listen_with(on_event),
            frames,
            Subscription::run(launcher::appearance).map(Message::Theme),
        ])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Polkit(event) => return self.polkit(event),
            Message::NoAgent => {
                if let Some(agent) = &self.no_agent {
                    agent.store(false, Ordering::Relaxed);
                }
                return iced::exit();
            }
            Message::Surface(id) if Some(id) == self.surface => {
                let now = self.clock();
                // « Réduire les animations »: the sheet is there at once.
                let from = if motion::still() { 1.0 } else { 0.0 };
                self.opened = Animation::new(look::OPEN_SPRING, from, 1.0, now);
                self.caps_lock.refresh();
                return operation::focus(PASSWORD);
            }
            Message::Asker(cookie, asker) => {
                if let Some(question) = &mut self.question
                    && question.asked.cookie == cookie
                {
                    question.asker = asker;
                }
            }
            Message::Typed(password) => {
                if let Some(question) = &mut self.question
                    && question.phase == Phase::Asking
                {
                    question.password = password;
                }
            }
            Message::TypedAgain(password) => {
                if let Some(question) = &mut self.question
                    && question.phase == Phase::Asking
                {
                    question.again = password;
                }
            }
            Message::Choice(chosen) => {
                if let Some(question) = &mut self.question
                    && question.phase == Phase::Asking
                    && let Some(choice) = &question.asked.choice
                {
                    choice.set(chosen);
                }
            }
            Message::Reveal => {
                if let Some(question) = &mut self.question {
                    question.reveal = !question.reveal;
                }
                return operation::focus(PASSWORD);
            }
            Message::Submit => self.submit(),
            Message::Cancel => {
                // The agent ends the question, and tells it: `Polkit::Done` closes the sheet.
                if let Some(question) = &mut self.question
                    && !matches!(question.phase, Phase::Allowed(_))
                {
                    drop(question.take_password());
                    question.asked.answer(None);
                }
            }
            Message::Details => {
                if let Some(question) = &mut self.question {
                    question.details = !question.details;
                }
            }
            Message::Focus(direction) => return focus::advance(direction),
            Message::Keys => {
                self.caps_lock.refresh();
            }
            Message::Frame(at) => return self.frame(at),
            Message::Theme(theme) => color::set_active(theme),
            _ => {}
        }
        Task::none()
    }

    /// Sends the password typed, or the acceptance of a Bluetooth question.
    fn submit(&mut self) {
        let now = self.clock();
        if let Some(question) = &mut self.question
            && question.ready(now)
        {
            let password = question.take_password();
            question.phase = Phase::Checking;
            question.wrong = false;
            question.said = None;
            question.asked.answer(Some(password));
        }
    }

    /// What the agent says.
    fn polkit(&mut self, event: Polkit) -> Task<Message> {
        match event {
            Polkit::Asked(asked) => self.asked(asked),
            Polkit::Said(cookie, said) => {
                if let Some(question) = &mut self.question
                    && question.asked.cookie == cookie
                {
                    match said {
                        Said::Fingerprint => question.reader = Reader::Waiting,
                        // A problem while the reader waits, or one that names it: the
                        // finger was not taken, the password still is.
                        Said::Error(text)
                            if question.reader == Reader::Waiting || about_fingerprint(&text) =>
                        {
                            question.reader = Reader::Failed;
                        }
                        Said::Error(text) | Said::Info(text) => question.said = Some(text),
                    }
                }
                Task::none()
            }
            Polkit::Cancelled(cookie) => self.over(&cookie, false),
            Polkit::Done(cookie, allowed) => self.over(&cookie, allowed),
        }
    }

    /// A question: the first try of a new one, or the next try of the one shown.
    fn asked(&mut self, asked: Asked) -> Task<Message> {
        let now = self.clock();
        if let Some(question) = &mut self.question {
            if question.asked.cookie != asked.cookie {
                self.waiting.push_back(asked);
                return Task::none();
            }
            // The same question again: the password was wrong.
            drop(question.take_password());
            question.wrong = asked.again;
            question.asked = asked;
            question.phase = Phase::Asking;
            question.reader = Reader::None;
            question.said = None;
            question.shaken = question.wrong.then_some(now);
            return operation::focus(PASSWORD);
        }
        self.show(asked)
    }

    /// Shows `asked`: on the surface already there, or on a new one.
    fn show(&mut self, asked: Asked) -> Task<Message> {
        tracing::info!(action = asked.action, "a password asked");
        let (cookie, subject, apps) = (asked.cookie.clone(), asked.subject, self.apps);
        let now = self.clock();
        self.question = Some(Question::new(asked, now));
        self.closing = None;
        // The application that asks: read from `/proc` and the desktop entries, on the pool.
        let asker = Task::perform(
            async move { subject.and_then(|pid| apps().asker(pid)) },
            move |asker| Message::Asker(cookie.clone(), asker),
        );
        let open = match self.surface {
            Some(_) => operation::focus(PASSWORD),
            None => {
                let (id, open) = Message::layershell_open(crate::surface());
                self.surface = Some(id);
                self.opaque = sherlock_ui::surface::gpu_drawn() == Some(false);
                open
            }
        };
        Task::batch([open, asker])
    }

    /// The question `cookie` is over.
    fn over(&mut self, cookie: &str, allowed: bool) -> Task<Message> {
        self.waiting.retain(|asked| asked.cookie != cookie);
        let now = self.clock();
        let Some(question) = &mut self.question else {
            return Task::none();
        };
        if question.asked.cookie != cookie || matches!(question.phase, Phase::Allowed(_)) {
            return Task::none();
        }
        drop(question.take_password());
        if allowed && !motion::still() {
            // Said, then gone (`frame`).
            question.phase = Phase::Allowed(now);
            return Task::none();
        }
        self.next()
    }

    /// The question shown is done with: the next one takes its place, or the sheet leaves.
    fn next(&mut self) -> Task<Message> {
        if let Some(asked) = self.waiting.pop_front() {
            return self.show(asked);
        }
        self.question = None;
        if motion::still() {
            return self.remove();
        }
        let now = self.clock();
        self.closing = Some(Fade::eased(1.0, 0.0, now, look::CLOSE, Ease::InQuad));
        Task::none()
    }

    fn remove(&mut self) -> Task<Message> {
        self.closing = None;
        self.surface
            .take()
            .map_or_else(Task::none, |id| Task::done(Message::RemoveWindow(id)))
    }

    /// A frame: the time moves on; the sheet leaves once its check was seen, and its surface
    /// goes once it faded out.
    fn frame(&mut self, at: Instant) -> Task<Message> {
        self.now = self.now.max(at.saturating_duration_since(self.origin));
        if let Some((id, seen)) = self.warming {
            // Drawn once: the renderer is ready, the surface can go.
            if seen >= 1 {
                self.warming = None;
                return Task::done(Message::RemoveWindow(id));
            }
            self.warming = Some((id, seen + 1));
        }
        self.settle()
    }

    /// What the time that passed ends: the check of an accepted password, the way out.
    pub fn settle(&mut self) -> Task<Message> {
        if let Some(question) = &self.question
            && let Phase::Allowed(since) = question.phase
            && self.now.saturating_sub(since) >= look::SUCCESS
        {
            return self.next();
        }
        if self.closing.is_some_and(|fade| fade.is_done(self.now)) {
            return self.remove();
        }
        Task::none()
    }

    pub fn view(&self, id: Id) -> Element<'_, Message> {
        if self.warming.is_some_and(|(warm, _)| warm == id) {
            return view_warm_up();
        }
        self.view_sheet()
    }

    /// The scrim over the screen and the card in its middle.
    pub fn view_sheet(&self) -> Element<'_, Message> {
        let shown = self.presence();
        let card: Element<'_, Message> = match &self.question {
            Some(question) => self.view_card(question),
            // Leaving: the scrim alone fades out.
            None => Space::new().into(),
        };
        let card = reveal(card).opacity(shown).scale(self.scale(), (0.5, 0.5));
        let opaque = self.opaque;
        let backdrop = move |_: &iced::Theme| {
            let p = color::palette();
            let fill = if opaque {
                p.desktop
            } else {
                color::Color {
                    a: p.scrim.a * shown,
                    ..p.scrim
                }
            };
            container::Style {
                background: Some(iced::Background::Color(fill.exact())),
                ..container::Style::default()
            }
        };
        container(card)
            .center(Length::Fill)
            .padding(look::ROOM)
            .style(backdrop)
            .into()
    }

    /// The card of `question`.
    /// « Verr. Maj activé » under a password field while Caps Lock is on (lot D-80d).
    fn caps_hint(&self, question: &Question) -> Option<(Hint, String)> {
        (self.caps_lock.on() && !question.bluetooth())
            .then(|| (Hint::CapsLock, caps_lock::ON.get().to_owned()))
    }

    pub fn view_card<'a>(&'a self, question: &'a Question) -> Element<'a, Message> {
        let p = color::palette();
        let asking = question.phase == Phase::Asking;
        let title = text(question.title())
            .font(typography::title())
            .size(typography::title_small_size())
            .align_x(Alignment::Center)
            .width(Length::Fill);
        let needed = ui::description(question.needed())
            .align_x(Alignment::Center)
            .width(Length::Fill);
        let mut head = column![title, needed]
            .spacing(look::TITLE_GAP)
            .align_x(Alignment::Center);
        // Another account's password than the session's: said, so that the right one is typed.
        if self
            .user
            .as_deref()
            .is_some_and(|own| own != question.asked.user)
        {
            head = head.push(
                ui::description(texts::account(&question.asked.user))
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        let typed: Option<fn(String) -> Message> = asking.then_some(Message::Typed);
        let placeholder = match question.new_password() {
            true => look::keyring::FIELD_NEW,
            false => texts::PASSWORD,
        };
        let field = ui::text_field(placeholder.get(), &question.password, typed)
            .id(PASSWORD)
            .secure(!question.reveal)
            .on_submit(Message::Submit)
            .width(Length::Fill);
        let (eye, label) = if question.reveal {
            (Icon::EyeOff, texts::HIDE.get())
        } else {
            (Icon::Eye, texts::SHOW.get())
        };
        let eye = ui::icon_button(eye, label, asking.then_some(Message::Reveal));
        let dx = self.shake();
        let ask: Element<'a, Message> = match question.bluetooth() {
            // No password: the code, when there is one.
            true => view_code(question.code()),
            false => {
                let ask = row![field, eye]
                    .spacing(metrics::GAP_INLINE / 2.0)
                    .align_y(Alignment::Center);
                let mut ask = column![ask].spacing(metrics::GAP_TIGHT * 3.0);
                if question.new_password() {
                    // Typed again, under the first and as wide as it.
                    let typed: Option<fn(String) -> Message> =
                        asking.then_some(Message::TypedAgain);
                    let again = look::keyring::FIELD_AGAIN.get();
                    let again = ui::text_field(again, &question.again, typed)
                        .secure(!question.reveal)
                        .on_submit(Message::Submit)
                        .width(Length::Fill);
                    let beside = Space::new().width(metrics::ICON_BUTTON);
                    ask = ask.push(row![again, beside].spacing(metrics::GAP_INLINE / 2.0));
                }
                reveal(ask).offset(dx, 0.0).into()
            }
        };
        // The box to tick beside the answer (« Déverrouiller à chaque connexion »).
        let choice = question.asked.choice.as_ref().map(|choice| {
            let toggled: Option<fn(bool) -> Message> = asking.then_some(Message::Choice);
            row![
                ui::toggle(choice.chosen(), toggled),
                ui::body(choice.label.clone()).width(Length::Fill),
            ]
            .spacing(metrics::GAP_INLINE)
            .align_y(Alignment::Center)
        });
        let ready = question.ready(self.now).then_some(Message::Submit);
        let cancel = (!matches!(question.phase, Phase::Allowed(_))).then_some(Message::Cancel);
        let chevron = if question.details {
            Icon::ChevronDown
        } else {
            Icon::Chevron
        };
        // A quiet toggle, its chevron turned once the details show.
        let details = button(
            row![
                ui::icon(chevron, metrics::ICON_SIZE_SMALL, p.text_secondary),
                ui::body(texts::DETAILS.get()).color(p.text_secondary),
            ]
            .spacing(metrics::GAP_TIGHT * 2.0)
            .align_y(Alignment::Center)
            .height(Length::Fill),
        )
        .on_press(Message::Details)
        .height(metrics::BUTTON_HEIGHT)
        .padding([0.0, look::DETAILS_TOGGLE_PADDING])
        .style(sherlock_ui::theme::icon_button);
        let details =
            focus::Focusable::new(details, Some(Message::Details), metrics::ICON_BUTTON_RADIUS);
        // It sinks under a press, as the kit's controls do (lot UX-32c).
        let details = ui::pressable(details, true);
        let mut buttons = row![
            details,
            Space::new().width(Length::Fill),
            ui::secondary_button(question.cancel_label(), cancel),
        ]
        .spacing(metrics::BUTTON_STACK_GAP)
        .align_y(Alignment::Center);
        if let Some(label) = question.answer_label() {
            buttons = buttons.push(ui::primary_button(label, ready));
        }
        let glyph = match question.bluetooth() {
            true => Icon::Bluetooth,
            false => Icon::Lock,
        };
        let shows = match question.bluetooth() {
            true => question.code().is_some(),
            false => question.typed(),
        };
        let mut content = column![
            container(view_icon(question.asker.as_ref(), glyph)).center_x(Length::Fill),
            head,
            match shows {
                true => column![
                    ask,
                    view_hint(question.hint().or_else(|| self.caps_hint(question)))
                ],
                // Nothing to look at but the sentence and its caution.
                false => column![view_hint(question.hint())],
            }
            .spacing(metrics::GAP_TIGHT * 3.0),
        ]
        .spacing(look::GAP);
        if let Some(choice) = choice {
            content = content.push(choice);
        }
        if question.details {
            content = content.push(view_details(question.detail_lines()));
        }
        let content = content.push(buttons);
        let card = container(content)
            .width(look::WIDTH)
            .padding(look::PADDING)
            .style(sherlock_ui::theme::glass);
        // Glass, the desktop blurred behind it, over its shadow.
        let glass = sherlock_ui::glass::glass(card, metrics::PANEL_RADIUS);
        shadowed(glass, metrics::PANEL_RADIUS, Elevation::Panel).into()
    }
}

/// The code of a Bluetooth question, large enough to be compared at a glance; nothing when
/// the question has none (a service).
fn view_code<'a>(code: Option<String>) -> Element<'a, Message> {
    let p = color::palette();
    let Some(code) = code else {
        return Space::new().into();
    };
    container(
        text(code)
            .font(typography::code_medium())
            .size(look::bluetooth::code_size()),
    )
    .center_x(Length::Fill)
    .padding(look::bluetooth::CODE_PADDING)
    .style(move |_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(p.field.into())),
        border: iced::border::rounded(look::DETAILS_RADIUS),
        ..container::Style::default()
    })
    .into()
}

/// The glyph of what is asked (a lock, the Bluetooth rune), or the application's icon with
/// the glyph on its corner.
fn view_icon<'a>(asker: Option<&Asker>, glyph: Icon) -> Element<'a, Message> {
    let p = color::palette();
    let disc = |side: f32, fill: color::Color| {
        move |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(fill.into())),
            border: iced::border::rounded(side / 2.0),
            ..container::Style::default()
        }
    };
    let Some(icon) = asker.and_then(|asker| asker.icon.as_deref()) else {
        return container(ui::icon(glyph, look::LOCK_GLYPH, p.accent_text))
            .center(look::ICON)
            .style(disc(look::ICON, p.field))
            .into();
    };
    let picture = sherlock_ui::raster::app_icon(&svg::Handle::from_path(icon), look::ICON);
    let badge = container(ui::icon(glyph, look::BADGE_GLYPH, p.accent_text))
        .center(look::BADGE)
        .style(disc(look::BADGE, p.card));
    stack![
        container(picture).center(look::ICON + look::BADGE / 2.0),
        container(badge)
            .align_right(look::ICON + look::BADGE / 2.0)
            .align_bottom(look::ICON + look::BADGE / 2.0),
    ]
    .into()
}

/// The line under the field, its room kept when there is nothing to say.
fn view_hint<'a>(hint: Option<(Hint, String)>) -> Element<'a, Message> {
    let p = color::palette();
    // At least a line high, so that the card keeps its height when the line comes and goes.
    let room = Space::new().height(look::HINT_HEIGHT);
    let Some((kind, line)) = hint else {
        return room.into();
    };
    let tint = match kind {
        Hint::Problem => p.salmon_text,
        Hint::Allowed => p.accent_text,
        _ => p.text_secondary,
    };
    let glyph: Element<'a, Message> = match kind {
        Hint::Checking => ui::spinner(look::HINT_GLYPH),
        Hint::Allowed => ui::icon(Icon::Check, look::HINT_GLYPH, tint).into(),
        Hint::CapsLock => ui::icon(Icon::CapsLock, look::HINT_GLYPH, tint).into(),
        Hint::Fingerprint => {
            let document = look::glyph(look::FINGERPRINT).into_bytes();
            svg(svg::Handle::from_memory(document))
                .width(look::HINT_GLYPH)
                .height(look::HINT_GLYPH)
                .style(move |_, _| svg::Style {
                    color: Some(tint.into()),
                })
                .into()
        }
        Hint::Problem | Hint::Said => Space::new().into(),
    };
    row![
        room,
        glyph,
        Space::new().width(metrics::GAP_INLINE / 2.0),
        ui::description(line).color(tint)
    ]
    .align_y(Alignment::Center)
    .into()
}

/// What polkit says of the question: a label and its value on each line.
fn view_details<'a>(lines: Vec<(&'static str, String)>) -> Element<'a, Message> {
    let p = color::palette();
    let mut list = column![].spacing(look::DETAILS_GAP);
    for (label, value) in lines {
        list = list.push(
            column![
                text(label)
                    .size(typography::section_label_size())
                    .color(p.text_secondary),
                text(value)
                    .font(typography::code())
                    .size(typography::code_small_size())
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(metrics::GAP_TIGHT),
        );
    }
    container(list)
        .width(Length::Fill)
        .padding(look::DETAILS_PADDING)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(p.field.into())),
            border: iced::border::rounded(look::DETAILS_RADIUS),
            ..container::Style::default()
        })
        .into()
}

/// What the surface that readies the renderer draws: text in the interface fonts and an icon,
/// so that the fonts and the SVG renderer are loaded, and whether the GPU draws
/// (`Elevation::Flat` learns it).
pub fn view_warm_up<'a>() -> Element<'a, Message> {
    let p = color::palette();
    let content = row![
        ui::icon(Icon::Lock, look::LOCK_GLYPH, p.accent_text),
        text(texts::PASSWORD.get())
            .font(typography::title())
            .size(typography::title_small_size()),
        ui::description(texts::ALLOW.get()),
    ];
    shadowed(content, 0.0, Elevation::Flat).into()
}

/// Escape cancels and Tab moves the focus, whatever has it; Enter is the field's and the
/// focused button's. The other keys, pressed or released, read Caps Lock again (lot D-80d).
pub fn on_event(event: Event, _: event::Status, _: Id) -> Option<Message> {
    let Event::Keyboard(event) = event else {
        return None;
    };
    if let keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(Named::Escape),
        ..
    } = event
    {
        return Some(Message::Cancel);
    }
    let key = matches!(
        event,
        keyboard::Event::KeyPressed { .. } | keyboard::Event::KeyReleased { .. }
    );
    focus::tab(event)
        .map(Message::Focus)
        .or(key.then_some(Message::Keys))
}
