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

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures::channel::{mpsc, oneshot};
use zbus::Connection;
use zbus::zvariant::{OwnedValue, Value};

use crate::admin::{self, Helper};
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
    reply: Reply,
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
            reply: Reply(Arc::new(Mutex::new(Some(sender)))),
        };
        (asked, receiver)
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
}

/// The agent served on the bus.
struct Agent {
    events: mpsc::UnboundedSender<Event>,
    helper: Helper,
    /// This user's uid: asked first when polkit lists it.
    own: u32,
    /// The questions open, by cookie: their cancellation.
    open: Mutex<HashMap<String, Reply>>,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        _icon_name: String,
        _details: HashMap<String, String>,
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
        for attempt in 0..TRIES {
            let (asked, receiver) = Asked::new(&cookie, &action_id, &message, &user, attempt > 0);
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

impl Agent {
    fn forget(&self, cookie: &str) {
        if let Ok(mut open) = self.open.lock() {
            open.remove(cookie);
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
    let (events, receiver) = mpsc::unbounded();
    // SAFETY: getuid cannot fail.
    let own = unsafe { libc::getuid() };
    let agent = Agent {
        events,
        helper,
        own,
        open: Mutex::new(HashMap::new()),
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
