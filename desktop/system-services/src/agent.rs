//! A polkit authentication agent for the session (lot J-60): what the game mode's Games
//! interface serves, where KDE's dialog, which needs a keyboard and a pointer, cannot be used
//! with a controller. polkit asks it (`BeginAuthentication`) when an action of a process of the
//! session needs a password; each question is handed to the interface as an `Asked`, which it
//! answers with the password typed on its on-screen keyboard, or with nothing (cancelled).
//! The password goes to polkit's helper (`admin::answer`), never checked here: PAM says
//! whether it is right. A wrong one is asked again, `TRIES` times at most.
//!
//! One agent per session: registering fails when another one is there already, and the
//! interface then leaves it to that one.
//!
//! The desktop's agent (lot UX-01, `sherlockos-auth`) is served by `serve_conversing`: polkit's
//! helper then starts as soon as the question shows (`conversation`), so that a fingerprint
//! reader PAM offers can answer before any password is typed, and what PAM says on the way
//! reaches the interface as `Event::Said`.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use futures::channel::{mpsc, oneshot};
use futures::{FutureExt as _, StreamExt as _};
use zbus::Connection;
use zbus::zvariant::{OwnedValue, Value};

use crate::admin::{self, Helper};
use crate::conversation::{self, Heard};
use crate::secret::Secret;
use crate::{Problem, Result};

const POLKIT: &str = "org.freedesktop.PolicyKit1";
const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
/// Where the session's agent is served.
pub const PATH: &str = "/org/sherlockos/SessionAgent";
/// Passwords asked for one question at most.
pub const TRIES: u8 = 3;
/// Longest message of polkit kept, in characters.
const MAX_MESSAGE: usize = 300;
/// The details of polkit shown to the user: the unit and the verb systemd gives for a service,
/// the program and the command line `pkexec` gives.
pub const DETAILS: [&str; 4] = ["unit", "verb", "program", "command_line"];
/// The most kept of one of them, in characters.
const MAX_DETAIL: usize = 200;

/// A question of polkit for the interface: what is asked, for whom, and where the answer goes.
#[derive(Debug, Clone)]
pub struct Asked {
    /// polkit's cookie: the question's name, given again when it is cancelled.
    pub cookie: String,
    /// The action, `org.freedesktop.NetworkManager.settings.modify.system`.
    pub action: String,
    /// What polkit says of it, in the session's language when the action has a translation.
    pub message: String,
    /// The account whose password is asked.
    pub user: String,
    /// A password was refused already for this question.
    pub again: bool,
    /// The icon polkit's action names, often empty.
    pub icon: String,
    /// The process the action is for (`polkit.subject-pid`, else `polkit.caller-pid`): the
    /// application that asks, when polkit says it.
    pub subject: Option<u32>,
    /// What the action is about, of the details polkit hands on (`DETAILS`), cleaned: the
    /// unit and the verb of a service, the command of `pkexec`.
    pub details: BTreeMap<String, String>,
    /// A box to tick beside the answer, when the question has one (the keyring's « Déverrouiller
    /// à chaque connexion », lot UX-04).
    pub choice: Option<Choice>,
    reply: Reply,
}

/// A box to tick beside a question: its label, and whether it is ticked, shared between the
/// interface that ticks it and the agent that reads it once the answer came.
#[derive(Debug, Clone)]
pub struct Choice {
    pub label: String,
    chosen: Arc<std::sync::atomic::AtomicBool>,
}

impl Choice {
    pub fn new(label: &str, chosen: bool) -> Self {
        Self {
            label: label.to_owned(),
            chosen: Arc::new(std::sync::atomic::AtomicBool::new(chosen)),
        }
    }

    pub fn chosen(&self) -> bool {
        self.chosen.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set(&self, chosen: bool) {
        self.chosen
            .store(chosen, std::sync::atomic::Ordering::Relaxed);
    }
}

impl PartialEq for Choice {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label && self.chosen() == other.chosen()
    }
}

impl Asked {
    /// A question and where its answer arrives: what the agent makes for each question, and
    /// what the interface's tests make.
    pub fn new(
        cookie: &str,
        action: &str,
        message: &str,
        user: &str,
        again: bool,
    ) -> (Self, oneshot::Receiver<Option<Secret>>) {
        let (sender, receiver) = oneshot::channel();
        let asked = Self {
            cookie: cookie.to_owned(),
            action: action.to_owned(),
            message: message.to_owned(),
            user: user.to_owned(),
            again,
            icon: String::new(),
            subject: None,
            details: BTreeMap::new(),
            choice: None,
            reply: Reply(Arc::new(Mutex::new(Some(sender)))),
        };
        (asked, receiver)
    }

    /// The same question, with the icon polkit named and what its details say: the process
    /// that asks, and the few details shown (`DETAILS`), each cleaned and bounded.
    pub fn from(mut self, icon: &str, details: &HashMap<String, String>) -> Self {
        self.icon = crate::names::shown(icon);
        self.subject = ["polkit.subject-pid", "polkit.caller-pid"]
            .iter()
            .find_map(|key| details.get(*key)?.parse::<u32>().ok())
            // Never pid 1 nor the kernel: they say nothing of who asks.
            .filter(|pid| *pid > 1);
        self.details = DETAILS
            .iter()
            .filter_map(|key| {
                let value: String = details
                    .get(*key)?
                    .chars()
                    .filter(|c| !crate::names::hidden(*c))
                    .take(MAX_DETAIL)
                    .collect();
                let value = value.trim().to_owned();
                (!value.is_empty()).then(|| ((*key).to_owned(), value))
            })
            .collect();
        self
    }

    /// Answers the question: the password typed, or `None` when the user cancelled.
    pub fn answer(&self, password: Option<Secret>) {
        if let Ok(mut reply) = self.reply.0.lock()
            && let Some(sender) = reply.take()
        {
            let _ = sender.send(password);
        }
    }
}

impl PartialEq for Asked {
    fn eq(&self, other: &Self) -> bool {
        self.cookie == other.cookie && self.again == other.again
    }
}

/// Where the answer of a question goes, once.
#[derive(Debug, Clone, Default)]
struct Reply(Arc<Mutex<Option<oneshot::Sender<Option<Secret>>>>>);

/// What the agent tells the interface.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Asked(Asked),
    /// polkit took the question `cookie` back (the program gave up, or timed out).
    Cancelled(String),
    /// The question is over: answered right, or not.
    Done(String, bool),
    /// PAM said something while the question `cookie` shows (`serve_conversing` only).
    Said(String, Said),
}

/// What PAM says on the way to an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// A fingerprint reader waits for a finger.
    Fingerprint,
    /// Anything else PAM tells, in its own words.
    Info(String),
    /// A problem PAM reports, in its own words.
    Error(String),
}

/// The agent served on the bus.
struct Agent {
    events: mpsc::UnboundedSender<Event>,
    helper: Helper,
    /// This user's uid: asked first when polkit lists it.
    own: u32,
    /// The questions open, by cookie: their cancellation.
    open: Mutex<HashMap<String, Reply>>,
    /// The helper starts with the question (`serve_conversing`), not once a password is typed.
    conversing: bool,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        icon_name: String,
        details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> zbus::fdo::Result<()> {
        let uids: Vec<u32> = identities
            .iter()
            .filter(|(kind, _)| kind == "unix-user")
            .filter_map(|(_, details)| details.get("uid").and_then(|v| u32::try_from(v).ok()))
            .collect();
        let uid = uids
            .iter()
            .copied()
            .find(|u| *u == self.own)
            .or_else(|| uids.first().copied())
            .ok_or_else(|| zbus::fdo::Error::Failed("no account to ask".into()))?;
        let user = admin::user_name(uid)
            .ok_or_else(|| zbus::fdo::Error::Failed(format!("no account for uid {uid}")))?;
        let message: String = crate::names::shown(&message)
            .chars()
            .take(MAX_MESSAGE)
            .collect();
        if self.conversing {
            let question = Question {
                cookie,
                action: action_id,
                message,
                user,
                icon: icon_name,
                details,
            };
            return self.converse(question).await;
        }
        for attempt in 0..TRIES {
            let (asked, receiver) = Asked::new(&cookie, &action_id, &message, &user, attempt > 0);
            let asked = asked.from(&icon_name, &details);
            if let Ok(mut open) = self.open.lock() {
                open.insert(cookie.clone(), asked.reply.clone());
            }
            if self.events.unbounded_send(Event::Asked(asked)).is_err() {
                return Err(zbus::fdo::Error::Failed("no interface to ask".into()));
            }
            // Cancelled by the user, by polkit, or the interface gone.
            let password = match receiver.await {
                Ok(Some(password)) => password,
                _ => {
                    self.forget(&cookie);
                    let _ = self
                        .events
                        .unbounded_send(Event::Done(cookie.clone(), false));
                    return Err(zbus::fdo::Error::Failed("cancelled".into()));
                }
            };
            tracing::info!(action_id, user, "a password for polkit");
            let helper = self.helper.clone();
            let (user_, cookie_) = (user.clone(), cookie.clone());
            // On a thread of its own: PAM may take seconds, and the bus goes on meanwhile.
            let (sender, receiver) = oneshot::channel();
            let spawned = std::thread::Builder::new()
                .name("polkit-helper".into())
                .spawn(move || {
                    let _ = sender.send(admin::answer(&helper, &user_, &cookie_, &password));
                });
            if let Err(error) = spawned {
                return Err(zbus::fdo::Error::Failed(error.to_string()));
            }
            match receiver.await {
                Ok(Ok(true)) => {
                    self.forget(&cookie);
                    let _ = self
                        .events
                        .unbounded_send(Event::Done(cookie.clone(), true));
                    return Ok(());
                }
                Ok(Ok(false)) => continue,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "polkit's helper");
                    break;
                }
                Err(_) => break,
            }
        }
        self.forget(&cookie);
        let _ = self.events.unbounded_send(Event::Done(cookie, false));
        Err(zbus::fdo::Error::AuthFailed("not authenticated".into()))
    }

    fn cancel_authentication(&self, cookie: String) {
        if let Some(reply) = self.open.lock().ok().and_then(|mut o| o.remove(&cookie))
            && let Ok(mut reply) = reply.0.lock()
            && let Some(sender) = reply.take()
        {
            let _ = sender.send(None);
        }
        let _ = self.events.unbounded_send(Event::Cancelled(cookie));
    }
}

/// What polkit asked, kept for the tries of one question.
struct Question {
    cookie: String,
    action: String,
    message: String,
    user: String,
    icon: String,
    details: HashMap<String, String>,
}

/// How one try of a conversing question ended.
enum Try {
    Right,
    Wrong,
    Cancelled,
}

impl Agent {
    fn forget(&self, cookie: &str) {
        if let Ok(mut open) = self.open.lock() {
            open.remove(cookie);
        }
    }

    fn tell(&self, event: Event) {
        let _ = self.events.unbounded_send(event);
    }

    /// A question answered through a helper that runs while it shows: each try starts the
    /// helper, hands PAM's words to the interface, and gives the password typed when PAM asks
    /// for it. A fingerprint PAM accepts ends the question without any password.
    async fn converse(&self, question: Question) -> zbus::fdo::Result<()> {
        let cookie = question.cookie.clone();
        for attempt in 0..TRIES {
            let (asked, answer) = Asked::new(
                &cookie,
                &question.action,
                &question.message,
                &question.user,
                attempt > 0,
            );
            let asked = asked.from(&question.icon, &question.details);
            if let Ok(mut open) = self.open.lock() {
                open.insert(cookie.clone(), asked.reply.clone());
            }
            if self.events.unbounded_send(Event::Asked(asked)).is_err() {
                return Err(zbus::fdo::Error::Failed("no interface to ask".into()));
            }
            let started = conversation::start(&self.helper, &question.user, &cookie);
            let (helper, heard) = match started {
                Ok(started) => started,
                Err(error) => {
                    tracing::warn!(%error, "polkit's helper");
                    break;
                }
            };
            match self.one_try(&cookie, &helper, heard, answer).await {
                Try::Right => {
                    tracing::info!(
                        action_id = question.action,
                        user = question.user,
                        "polkit's question answered"
                    );
                    self.forget(&cookie);
                    self.tell(Event::Done(cookie, true));
                    return Ok(());
                }
                Try::Wrong => continue,
                Try::Cancelled => {
                    self.forget(&cookie);
                    self.tell(Event::Done(cookie, false));
                    return Err(zbus::fdo::Error::Failed("cancelled".into()));
                }
            }
        }
        self.forget(&cookie);
        self.tell(Event::Done(cookie, false));
        Err(zbus::fdo::Error::AuthFailed("not authenticated".into()))
    }

    /// One helper, from its start to its end: PAM's words go to the interface, the password
    /// typed goes to PAM when it asks, whichever comes first.
    async fn one_try(
        &self,
        cookie: &str,
        helper: &conversation::Conversation,
        heard: mpsc::UnboundedReceiver<Heard>,
        answer: oneshot::Receiver<Option<Secret>>,
    ) -> Try {
        let mut heard = heard.fuse();
        let mut answer = answer.fuse();
        // PAM waits for the password; the password waits for PAM.
        let mut wanted = false;
        let mut typed: Option<Secret> = None;
        let mut given = false;
        loop {
            futures::select! {
                said = heard.next() => match said {
                    Some(Heard::Info(text)) => {
                        let said = match conversation::about_fingerprint(&text) {
                            true => Said::Fingerprint,
                            false => Said::Info(text),
                        };
                        self.tell(Event::Said(cookie.to_owned(), said));
                    }
                    Some(Heard::Error(text)) => {
                        self.tell(Event::Said(cookie.to_owned(), Said::Error(text)));
                    }
                    Some(Heard::Prompt) => match typed.take() {
                        Some(password) => {
                            helper.answer(password);
                            given = true;
                        }
                        // A second prompt in one try: the password given was not the answer.
                        None if given => return Try::Wrong,
                        None => wanted = true,
                    },
                    Some(Heard::Done(true)) => return Try::Right,
                    Some(Heard::Done(false)) | None => return Try::Wrong,
                },
                answered = answer => match answered {
                    Ok(Some(password)) if wanted => {
                        wanted = false;
                        given = true;
                        helper.answer(password);
                    }
                    Ok(Some(password)) => typed = Some(password),
                    // Cancelled by the user, by polkit, or the interface gone.
                    _ => return Try::Cancelled,
                },
                complete => return Try::Wrong,
            }
        }
    }
}

/// The agent registered for the logind session `session`, on `bus` (the system bus): its
/// questions come on the receiver while `bus` stays open. `Problem::Refused` or `Failed` when
/// polkit says no (another agent is registered for the session).
pub async fn serve(
    bus: &Connection,
    session: &str,
    helper: Helper,
) -> Result<mpsc::UnboundedReceiver<Event>> {
    register(bus, session, helper, false).await
}

/// The same agent, for the desktop (lot UX-01): the helper starts with each question, so that
/// PAM's own words (`Event::Said`) and a fingerprint reader come before the password.
pub async fn serve_conversing(
    bus: &Connection,
    session: &str,
    helper: Helper,
) -> Result<mpsc::UnboundedReceiver<Event>> {
    register(bus, session, helper, true).await
}

async fn register(
    bus: &Connection,
    session: &str,
    helper: Helper,
    conversing: bool,
) -> Result<mpsc::UnboundedReceiver<Event>> {
    let (events, receiver) = mpsc::unbounded();
    // SAFETY: getuid cannot fail.
    let own = unsafe { libc::getuid() };
    let agent = Agent {
        events,
        helper,
        own,
        open: Mutex::new(HashMap::new()),
        conversing,
    };
    bus.object_server().at(PATH, agent).await?;
    let subject = (
        "unix-session",
        HashMap::from([("session-id", Value::from(session))]),
    );
    let locale = std::env::var("LANG").unwrap_or_default();
    let registered = bus
        .call_method(
            Some(POLKIT),
            AUTHORITY_PATH,
            Some(AUTHORITY),
            "RegisterAuthenticationAgent",
            &(&subject, locale.as_str(), PATH),
        )
        .await;
    if let Err(error) = registered {
        let _ = bus.object_server().remove::<Agent, _>(PATH).await;
        return Err(Problem::from(error));
    }
    Ok(receiver)
}

/// The logind session of this process: `XDG_SESSION_ID`, as pam_systemd set it.
pub fn session_id() -> Option<String> {
    std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}
