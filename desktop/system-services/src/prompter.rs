//! The keyring's prompter of the session (lot UX-04): what `gnome-keyring-daemon` asks (the
//! password of a keyring that did not open with the session, the password of a new one, a
//! yes or a no) and what `pinentry-gnome3` asks for GnuPG (the passphrase of a key) is asked
//! through gcr's prompter, `org.gnome.keyring.SystemPrompter` on the session bus. Served here,
//! the question shows on the password sheet (`sherlockos-auth`) in place of GNOME's dialog.
//!
//! The protocol, as gcr speaks it (`org.gnome.keyring.internal.Prompter`):
//!
//! 1. the program exports a callback object and calls `BeginPrompting(callback)`;
//! 2. one prompt shows at a time: when its turn comes the prompter calls the callback's
//!    `PromptReady("", {}, exchange)`, which opens the secret exchange (`secret_exchange`);
//! 3. the program calls `PerformPrompt(callback, "password" | "confirm", properties,
//!    exchange)`: the texts of the question, and its side of the exchange;
//! 4. the prompter answers with `PromptReady("yes" | "no", properties, exchange)`: the
//!    password sealed in the exchange, and the box ticked or not;
//! 5. the program asks again (a wrong password) or calls `StopPrompting(callback)`, answered
//!    with the callback's `PromptDone()`.
//!
//! Anyone on the session bus may call it, as with gcr's own prompter: the sheet shows the
//! caller's words cleaned and bounded, and names the program that asks. The name is asked
//! for without taking it from a prompter already there, and gcr's stays installed: when this
//! one does not run, the bus starts gcr's as before.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use futures::StreamExt;
use futures::channel::mpsc;
use zbus::Connection;
use zbus::fdo::RequestNameFlags;
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::agent::{Asked, Choice, Event};
use crate::names;
use crate::secret::Secret;
use crate::secret_exchange::Exchange;

pub const NAME: &str = "org.gnome.keyring.SystemPrompter";
pub const PATH: &str = "/org/gnome/keyring/Prompter";
pub const INTERFACE: &str = "org.gnome.keyring.internal.Prompter";
pub const CALLBACK: &str = "org.gnome.keyring.internal.Prompter.Callback";

/// The questions, as the sheet tells them apart: a password, a new password (typed twice), a
/// yes or a no.
pub const ACTION_PASSWORD: &str = "org.sherlockos.keyring.password";
pub const ACTION_NEW: &str = "org.sherlockos.keyring.new-password";
pub const ACTION_CONFIRM: &str = "org.sherlockos.keyring.confirm";

/// The caller's words, among the details of the question.
pub const DETAIL_TITLE: &str = "keyring.title";
pub const DETAIL_DESCRIPTION: &str = "keyring.description";
pub const DETAIL_WARNING: &str = "keyring.warning";
pub const DETAIL_CONTINUE: &str = "keyring.continue";
pub const DETAIL_CANCEL: &str = "keyring.cancel";
/// The program that asks: the name of its executable.
pub const DETAIL_CALLER: &str = "keyring.caller";

/// The prompts that may wait for their turn; one more is refused.
pub const MAX_WAITING: usize = 16;

const MAX_TITLE: usize = 80;
const MAX_MESSAGE: usize = 160;
const MAX_DESCRIPTION: usize = 480;
const MAX_LINES: usize = 8;
const MAX_LABEL: usize = 24;

/// The errors gcr's prompter answers with.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.gnome.keyring.Prompter")]
pub enum Refusal {
    /// This callback is prompting already, or its question is still shown.
    InProgress(String),
    /// Not this prompt's turn, a question that cannot be read, too many prompts waiting.
    Failed(String),
}

#[derive(Debug, thiserror::Error)]
pub enum Problem {
    #[error("the bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("the bus: {0}")]
    Fdo(#[from] zbus::fdo::Error),
    #[error("another prompter has the name")]
    Taken,
    #[error("{0}")]
    Failed(String),
}

pub type Result<T> = std::result::Result<T, Problem>;

/// `text` as the sheet shows it: without hidden characters, each line trimmed, the empty ones
/// left out, `lines` lines and `chars` characters at most (« … » past them).
pub fn cleaned(text: &str, chars: usize, lines: usize) -> String {
    let text = &text[..text.floor_char_boundary(chars * 8)];
    let mut out = String::new();
    let mut kept = 0;
    let mut cut = false;
    for line in text.lines() {
        let line: String = line.chars().filter(|c| !names::hidden(*c)).collect();
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if kept == lines {
            cut = true;
            break;
        }
        if kept > 0 {
            out.push('\n');
        }
        out.push_str(line);
        kept += 1;
    }
    if out.chars().count() > chars {
        out = out.chars().take(chars).collect();
        cut = true;
    }
    if cut {
        out.push('…');
    }
    out
}

/// A button's label without GTK's mnemonic marks: « _Déverrouiller » is « Déverrouiller »,
/// « a__b » is « a_b ».
pub fn label(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                chars.next();
                out.push('_');
            }
            continue;
        }
        out.push(c);
    }
    cleaned(&out, MAX_LABEL, 1)
}

/// What a `PerformPrompt` asks, read from its type and its properties.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub action: &'static str,
    pub message: String,
    pub details: Vec<(&'static str, String)>,
    /// The box to tick, and whether it comes ticked.
    pub choice: Option<(String, bool)>,
    /// The caller says the answer before this one was wrong.
    pub again: bool,
}

/// The question of a prompt of type `kind` with `properties`; none for a type the sheet has
/// no question for.
pub fn wanted(kind: &str, properties: &HashMap<String, OwnedValue>) -> Option<Wanted> {
    let text = |key: &str| {
        properties
            .get(key)
            .and_then(|value| <&str>::try_from(value).ok())
            .unwrap_or_default()
    };
    let flag = |key: &str| {
        properties
            .get(key)
            .and_then(|value| bool::try_from(value).ok())
            .unwrap_or_default()
    };
    let action = match kind {
        "password" if flag("password-new") => ACTION_NEW,
        "password" => ACTION_PASSWORD,
        "confirm" => ACTION_CONFIRM,
        _ => return None,
    };
    let title = cleaned(text("title"), MAX_TITLE, 1);
    let mut message = cleaned(text("message"), MAX_MESSAGE, 1);
    if message.is_empty() {
        message.clone_from(&title);
    }
    let warning = cleaned(text("warning"), MAX_MESSAGE, 2);
    let mut details = Vec::new();
    let mut keep = |key: &'static str, value: String| {
        if !value.is_empty() {
            details.push((key, value));
        }
    };
    keep(DETAIL_TITLE, title);
    keep(
        DETAIL_DESCRIPTION,
        cleaned(text("description"), MAX_DESCRIPTION, MAX_LINES),
    );
    keep(DETAIL_WARNING, warning.clone());
    keep(DETAIL_CONTINUE, label(text("continue-label")));
    keep(DETAIL_CANCEL, label(text("cancel-label")));
    let choice = cleaned(text("choice-label"), MAX_MESSAGE, 1);
    let choice = (!choice.is_empty()).then(|| (label_kept(&choice), flag("choice-chosen")));
    Some(Wanted {
        action,
        message,
        details,
        choice,
        again: !warning.is_empty(),
    })
}

/// A box's label: its mnemonic marks left out, its length kept.
fn label_kept(text: &str) -> String {
    text.replace("__", "\u{0}")
        .replace('_', "")
        .replace('\u{0}', "_")
}

/// A program that prompts: its unique name on the bus and the callback object it exports.
type Caller = (String, OwnedObjectPath);

/// The prompt whose turn it is.
struct Current {
    caller: Caller,
    exchange: Exchange,
    /// The name of the caller's executable, found once.
    program: String,
    /// The question on the sheet, between a `PerformPrompt` and its answer.
    shown: Option<String>,
    /// The cookie of this prompt's questions: one for all its tries, so that a password asked
    /// again is the same question on the sheet.
    cookie: String,
}

#[derive(Default)]
struct Turns {
    current: Option<Current>,
    waiting: VecDeque<Caller>,
}

#[derive(Clone)]
struct Prompter {
    events: mpsc::UnboundedSender<Event>,
    turns: Arc<Mutex<Turns>>,
    asked: Arc<AtomicU64>,
    user: String,
}

/// What `PromptReady` carries besides the reply: the properties that changed.
type Properties = HashMap<&'static str, Value<'static>>;

impl Prompter {
    fn turns(&self) -> std::sync::MutexGuard<'_, Turns> {
        self.turns.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, event: Event) {
        let _ = self.events.unbounded_send(event);
    }

    /// Calls `method` of the callback of `caller`.
    async fn call<B>(bus: &Connection, caller: &Caller, method: &str, body: &B) -> bool
    where
        B: zbus::export::serde::Serialize + zbus::zvariant::DynamicType,
    {
        let called = bus
            .call_method(
                Some(caller.0.as_str()),
                caller.1.as_str(),
                Some(CALLBACK),
                method,
                body,
            )
            .await;
        if let Err(error) = &called {
            tracing::info!(%error, method, "a prompt's callback did not answer");
        }
        called.is_ok()
    }

    /// Tells the callback of `caller` that its prompt is over, without waiting for an answer:
    /// the message is on its way when this returns. A program stops listening once its
    /// `StopPrompting` is answered, so it must have been told before, as gcr's own prompter
    /// does: told after, the message reached GLib while it let go of its connection, and one
    /// time in some thousands the program's next prompt never began.
    async fn done(bus: &Connection, caller: &Caller) {
        let message = zbus::Message::method_call(caller.1.as_str(), "PromptDone")
            .and_then(|message| message.destination(caller.0.as_str()))
            .and_then(|message| message.interface(CALLBACK))
            .and_then(|message| message.with_flags(zbus::message::Flags::NoReplyExpected))
            .and_then(|message| message.build(&()));
        let sent = match message {
            Ok(message) => bus.send(&message).await,
            Err(error) => Err(error),
        };
        if let Err(error) = sent {
            tracing::info!(%error, "a prompt's callback could not be told it is done");
        }
    }

    /// Gives the turn to the next prompt waiting, when nothing is prompting: its exchange is
    /// opened and its callback told.
    async fn advance(&self, bus: &Connection) {
        loop {
            let caller = {
                let mut turns = self.turns();
                if turns.current.is_some() {
                    return;
                }
                let Some(caller) = turns.waiting.pop_front() else {
                    return;
                };
                caller
            };
            let exchange = match Exchange::new() {
                Ok(exchange) => exchange,
                Err(problem) => {
                    tracing::warn!(%problem, "no secret exchange: the prompt is not served");
                    Self::done(bus, &caller).await;
                    continue;
                }
            };
            let Ok(hello) = exchange.send(None) else {
                continue;
            };
            let program = program(bus, &caller.0).await;
            let cookie = format!("keyring-{}", self.asked.fetch_add(1, Ordering::Relaxed));
            {
                let mut turns = self.turns();
                if turns.current.is_some() {
                    // Another turn started meanwhile: this one waits again, first.
                    turns.waiting.push_front(caller);
                    return;
                }
                turns.current = Some(Current {
                    caller: caller.clone(),
                    exchange,
                    program,
                    shown: None,
                    cookie,
                });
            }
            let ready = ("", Properties::new(), hello.as_str());
            if Self::call(bus, &caller, "PromptReady", &ready).await {
                return;
            }
            // A program that left before its turn: the next one.
            self.end(&caller);
        }
    }

    /// Ends the turn of `caller` if it has it, or its wait: the question shown is taken off
    /// the sheet. Whether it had the turn or waited.
    fn end(&self, caller: &Caller) -> bool {
        let mut turns = self.turns();
        if turns.current.as_ref().is_some_and(|c| &c.caller == caller) {
            if let Some(current) = turns.current.take() {
                drop(turns);
                match current.shown {
                    Some(cookie) => self.tell(Event::Cancelled(cookie)),
                    None => self.tell(Event::Done(current.cookie, false)),
                }
            }
            return true;
        }
        let before = turns.waiting.len();
        turns.waiting.retain(|waiting| waiting != caller);
        turns.waiting.len() != before
    }

    /// Every prompt of the program `name`, which left the bus.
    fn gone(&self, name: &str) -> bool {
        let callers: Vec<Caller> = {
            let turns = self.turns();
            let current = turns.current.iter().map(|c| c.caller.clone());
            current
                .chain(turns.waiting.iter().cloned())
                .filter(|caller| caller.0 == name)
                .collect()
        };
        let mut ended = false;
        for caller in &callers {
            ended |= self.end(caller);
        }
        ended
    }

    /// The answer of the sheet to the question `cookie` of `caller`, sent to its callback.
    async fn answered(
        &self,
        bus: &Connection,
        caller: Caller,
        cookie: String,
        action: &'static str,
        choice: Option<Choice>,
        given: Option<Secret>,
    ) {
        let sent = {
            let mut turns = self.turns();
            let Some(current) = turns
                .current
                .as_mut()
                .filter(|c| c.caller == caller && c.shown.as_deref() == Some(cookie.as_str()))
            else {
                // Stopped meanwhile: nothing to answer.
                return;
            };
            current.shown = None;
            let secret = given.as_ref().filter(|_| action != ACTION_CONFIRM);
            current.exchange.send(secret)
        };
        let reply = match (&given, &sent) {
            (Some(_), Ok(_)) => "yes",
            _ => "no",
        };
        let mut properties = Properties::new();
        if let Some(choice) = &choice {
            properties.insert("choice-chosen", Value::from(choice.chosen()));
        }
        let exchange = sent.unwrap_or_default();
        let ready = (reply, properties, exchange.as_str());
        if !Self::call(bus, &caller, "PromptReady", &ready).await {
            self.end(&caller);
            self.advance(bus).await;
        }
    }
}

/// The name of the executable behind the bus name `name`: read from the kernel, which the
/// program cannot rename as it can its own title.
async fn program(bus: &Connection, name: &str) -> String {
    let Ok(dbus) = zbus::fdo::DBusProxy::new(bus).await else {
        return String::new();
    };
    let Ok(name) = zbus::names::BusName::try_from(name) else {
        return String::new();
    };
    let Ok(pid) = dbus.get_connection_unix_process_id(name).await else {
        return String::new();
    };
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|exe| Some(names::shown(exe.file_name()?.to_str()?)))
        .unwrap_or_default()
}

fn sender(header: &Header<'_>) -> std::result::Result<String, Refusal> {
    header
        .sender()
        .map(ToString::to_string)
        .ok_or_else(|| Refusal::Failed("a call without a sender".into()))
}

#[zbus::interface(name = "org.gnome.keyring.internal.Prompter")]
impl Prompter {
    async fn begin_prompting(
        &self,
        callback: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<(), Refusal> {
        let caller = (sender(&header)?, callback);
        {
            let mut turns = self.turns();
            let prompting = turns.current.as_ref().is_some_and(|c| c.caller == caller)
                || turns.waiting.contains(&caller);
            if prompting {
                return Err(Refusal::InProgress(
                    "already begun prompting for this prompt callback".into(),
                ));
            }
            if turns.waiting.len() >= MAX_WAITING {
                tracing::warn!("too many prompts waiting, one refused");
                return Err(Refusal::Failed("too many prompts waiting".into()));
            }
            turns.waiting.push_back(caller);
        }
        // Once this call is answered: the callback is told when its turn comes.
        let (prompter, bus) = (self.clone(), bus.clone());
        let executor = bus.executor().clone();
        executor
            .spawn(
                async move { prompter.advance(&bus).await },
                "keyring-prompt",
            )
            .detach();
        Ok(())
    }

    async fn perform_prompt(
        &self,
        callback: OwnedObjectPath,
        kind: String,
        properties: HashMap<String, OwnedValue>,
        exchange: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<(), Refusal> {
        let caller = (sender(&header)?, callback);
        let Some(wanted) = wanted(&kind, &properties) else {
            tracing::info!(kind, "a prompt the sheet has no question for");
            return Err(Refusal::Failed(format!("no prompt of type {kind}")));
        };
        let (asked, answer) = {
            let mut turns = self.turns();
            let Some(current) = turns.current.as_mut().filter(|c| c.caller == caller) else {
                return Err(Refusal::Failed(
                    "not begun prompting for this prompt callback".into(),
                ));
            };
            if current.shown.is_some() {
                return Err(Refusal::InProgress("already performing a prompt".into()));
            }
            if let Err(problem) = current.exchange.receive(&exchange) {
                tracing::warn!(%problem, "a prompt's secret exchange was refused");
                return Err(Refusal::Failed(problem.to_string()));
            }
            let (mut asked, answer) = Asked::new(
                &current.cookie,
                wanted.action,
                &wanted.message,
                &self.user,
                wanted.again,
            );
            for (key, value) in &wanted.details {
                asked.details.insert((*key).to_owned(), value.clone());
            }
            if !current.program.is_empty() {
                asked
                    .details
                    .insert(DETAIL_CALLER.to_owned(), current.program.clone());
            }
            asked.choice = wanted
                .choice
                .as_ref()
                .map(|(label, chosen)| Choice::new(label, *chosen));
            current.shown = Some(current.cookie.clone());
            (asked, answer)
        };
        let (cookie, choice) = (asked.cookie.clone(), asked.choice.clone());
        self.tell(Event::Asked(asked));
        let (prompter, bus) = (self.clone(), bus.clone());
        let executor = bus.executor().clone();
        let wait = async move {
            // An answer, or a sheet that went away: a refusal then.
            let given = answer.await.ok().flatten();
            prompter
                .answered(&bus, caller, cookie, wanted.action, choice, given)
                .await;
        };
        executor.spawn(wait, "keyring-answer").detach();
        Ok(())
    }

    async fn stop_prompting(
        &self,
        callback: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<(), Refusal> {
        let caller = (sender(&header)?, callback);
        if self.end(&caller) {
            // Told before this call is answered, then the next prompt has its turn.
            Self::done(bus, &caller).await;
            let (prompter, bus) = (self.clone(), bus.clone());
            let executor = bus.executor().clone();
            let next = async move { prompter.advance(&bus).await };
            executor.spawn(next, "keyring-next").detach();
        }
        Ok(())
    }
}

/// Serves the keyring's prompter on the session bus `bus` and returns its questions. The
/// name is asked for without taking it from a prompter already there (gcr's, which leaves by
/// itself once idle): this one has it after. Without the name nothing is served, and the bus
/// starts gcr's prompter as before.
pub async fn serve(bus: &Connection) -> Result<mpsc::UnboundedReceiver<Event>> {
    let (events, receiver) = mpsc::unbounded();
    let prompter = Prompter {
        events: events.clone(),
        turns: Arc::new(Mutex::new(Turns::default())),
        asked: Arc::new(AtomicU64::new(0)),
        user: std::env::var("USER").unwrap_or_default(),
    };
    if !bus.object_server().at(PATH, prompter.clone()).await? {
        return Err(Problem::Failed("a prompter is served already".into()));
    }
    // The programs that leave without `StopPrompting`: their prompts end with them.
    let dbus = zbus::fdo::DBusProxy::new(bus).await?;
    let mut losses = dbus
        .receive_name_owner_changed_with_args(&[(2, "")])
        .await?;
    let follow = {
        let bus = bus.clone();
        async move {
            while let Some(change) = losses.next().await {
                if events.is_closed() {
                    break;
                }
                let Ok(change) = change.args() else { continue };
                if prompter.gone(change.name().as_str()) {
                    prompter.advance(&bus).await;
                }
            }
        }
    };
    bus.executor().spawn(follow, "keyring-prompter").detach();
    // Queued behind a prompter already there; never taken from it.
    let asked = bus
        .request_name_with_flags(NAME, RequestNameFlags::AllowReplacement.into())
        .await;
    match asked {
        Ok(zbus::fdo::RequestNameReply::InQueue) => {
            tracing::info!(
                name = NAME,
                "a prompter is there already: the session's has the name after it"
            );
            Ok(receiver)
        }
        Ok(_) => {
            tracing::info!(name = NAME, "the keyring's prompter of the session");
            Ok(receiver)
        }
        Err(error) => {
            let _ = bus.object_server().remove::<Prompter, _>(PATH).await;
            Err(Problem::Bus(error))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn properties(pairs: &[(&str, Value<'_>)]) -> HashMap<String, OwnedValue> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.try_to_owned().unwrap()))
            .collect()
    }

    #[test]
    fn a_prompt_is_read_into_a_question_cleaned_and_bounded() {
        let unlock = properties(&[
            ("title", Value::from("Déverrouiller le trousseau")),
            ("message", Value::from("Authentification requise")),
            (
                "description",
                Value::from(
                    "Le trousseau « Connexion » est verrouillé.\n\n  Saisis son mot de passe.\u{202E}",
                ),
            ),
            (
                "choice-label",
                Value::from("_Déverrouiller ce trousseau à chaque connexion"),
            ),
            ("choice-chosen", Value::from(true)),
            ("continue-label", Value::from("_Déverrouiller")),
            ("cancel-label", Value::from("A_nnuler")),
        ]);
        let wanted = super::wanted("password", &unlock).unwrap();
        assert_eq!(wanted.action, ACTION_PASSWORD);
        assert_eq!(wanted.message, "Authentification requise");
        assert!(!wanted.again);
        assert_eq!(
            wanted.choice,
            Some((
                "Déverrouiller ce trousseau à chaque connexion".to_owned(),
                true
            ))
        );
        let detail = |key: &str| {
            let found = wanted.details.iter().find(|(k, _)| *k == key);
            found.map(|(_, value)| value.as_str())
        };
        assert_eq!(detail(DETAIL_TITLE), Some("Déverrouiller le trousseau"));
        assert_eq!(
            detail(DETAIL_DESCRIPTION),
            Some("Le trousseau « Connexion » est verrouillé.\nSaisis son mot de passe.")
        );
        assert_eq!(detail(DETAIL_CONTINUE), Some("Déverrouiller"));
        assert_eq!(detail(DETAIL_CANCEL), Some("Annuler"));
        assert_eq!(detail(DETAIL_WARNING), None);

        // A password asked again says why; a new password is another question; a yes or no.
        let again = properties(&[("warning", Value::from("Le mot de passe est incorrect"))]);
        let wanted_again = super::wanted("password", &again).unwrap();
        assert!(wanted_again.again);
        assert_eq!(wanted_again.message, "");
        let new = properties(&[("password-new", Value::from(true))]);
        assert_eq!(super::wanted("password", &new).unwrap().action, ACTION_NEW);
        assert_eq!(
            super::wanted("confirm", &new).unwrap().action,
            ACTION_CONFIRM
        );
        assert_eq!(super::wanted("fingerprint", &new), None);

        // A page of text, a wrong type: bounded, ignored.
        let long = "mot ".repeat(1000);
        let flood = properties(&[
            ("message", Value::from(long.as_str())),
            ("description", Value::from("ligne\n".repeat(100))),
            ("title", Value::from(42_u32)),
            ("continue-label", Value::from(long.as_str())),
        ]);
        let wanted = super::wanted("password", &flood).unwrap();
        assert_eq!(wanted.message.chars().count(), MAX_MESSAGE + 1);
        let description = &wanted
            .details
            .iter()
            .find(|(k, _)| *k == DETAIL_DESCRIPTION);
        assert_eq!(description.unwrap().1.lines().count(), MAX_LINES);
        assert!(wanted.details.iter().all(|(k, _)| *k != DETAIL_TITLE));
        let kept = &wanted.details.iter().find(|(k, _)| *k == DETAIL_CONTINUE);
        assert_eq!(kept.unwrap().1.chars().count(), MAX_LABEL + 1);
    }

    #[test]
    fn a_label_loses_its_mnemonic_marks_only() {
        assert_eq!(label("_OK"), "OK");
        assert_eq!(label("Enregistrer _sous"), "Enregistrer sous");
        assert_eq!(label("a__b"), "a_b");
        assert_eq!(label(""), "");
    }
}
