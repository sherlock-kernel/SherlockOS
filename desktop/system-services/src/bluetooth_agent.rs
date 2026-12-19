//! The session's Bluetooth agent (lot UX-06). The bar serves an agent of its own for each
//! pairing it starts (`bluetooth::pair`), and for nothing else: a pairing started by the
//! device (a keyboard that asks to pair, a phone that sends its code) and a service of a
//! paired device that asks to connect had nobody to ask, and BlueZ refused them.
//!
//! This agent is BlueZ's default one for the session. Its questions go to the password
//! sheet as questions of `agent` (`Asked`, `Event`): a code to check, a code to type on the
//! device, a code the device shows, a service to allow. A pairing a program starts with an
//! agent of its own (the bar's) is still asked by that program: BlueZ asks the caller's agent
//! first.
//!
//! What it never does:
//!
//! - answer a caller that is not BlueZ (the unique name that owns `org.bluez` now);
//! - accept by itself: every answer is a click of the user, and a question nobody answers is
//!   refused when BlueZ gives up;
//! - accept a pairing without a code (`RequestAuthorization`): there is nothing the user
//!   could check, and the bar's rule stays;
//! - ask for a service of a device that is not paired: refused, as before;
//! - ask again at once for a device the user just refused (`REFUSED_FOR`): a device that
//!   insists cannot hold the screen;
//! - change anything when it cannot register: nothing stays on the bus, and BlueZ behaves as
//!   without a default agent.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures::channel::mpsc;
use futures_lite::StreamExt;
use zbus::Connection;
use zbus::message::Header;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};

use crate::agent::{Asked, Event};
use crate::bluetooth::{DEVICE, SERVICE};
use crate::bus::{get, set};
use crate::{Problem, Result};

/// Where BlueZ calls the session's agent. The bar's own, for its pairings, is elsewhere
/// (`bluetooth::AGENT_PATH`) and on its own connection.
pub const PATH: &str = "/org/sherlockos/auth/bluetooth";
pub const AGENT_MANAGER_PATH: &str = "/org/bluez";
pub const AGENT_MANAGER: &str = "org.bluez.AgentManager1";
/// The agent shows codes and lets them be confirmed, as the bar's.
pub const CAPABILITY: &str = "KeyboardDisplay";

/// The actions the sheet knows these questions by (`Asked::action`).
/// Both sides show the same code: « Confirmer » if they match.
pub const ACTION_CONFIRM: &str = "org.sherlockos.bluetooth.confirm";
/// A code to type on the device, then « Confirmer ».
pub const ACTION_TYPE: &str = "org.sherlockos.bluetooth.type";
/// A code the device asks to be typed on it: nothing to answer, the sheet closes when the
/// pairing ends.
pub const ACTION_SHOW: &str = "org.sherlockos.bluetooth.show";
/// A service of a paired device that asks to connect.
pub const ACTION_SERVICE: &str = "org.sherlockos.bluetooth.service";

/// The details of a question: the device's name and address, the code, the service's UUID.
pub const DETAIL_DEVICE: &str = "device";
pub const DETAIL_ADDRESS: &str = "address";
pub const DETAIL_CODE: &str = "code";
pub const DETAIL_SERVICE: &str = "service";

/// How long a code the device asks for stays shown when nothing ends it.
pub const SHOWN_FOR: Duration = Duration::from_secs(60);
/// After « Annuler », how long the same device is refused without a question.
pub const REFUSED_FOR: Duration = Duration::from_secs(60);
/// How long a device accepted is waited for before it is trusted.
const PAIRED_WITHIN: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(500);

/// The errors BlueZ expects from an agent.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
pub enum Refusal {
    Rejected,
    Canceled,
}

/// What BlueZ says of a device.
struct Known {
    name: String,
    address: String,
    paired: bool,
}

/// The question shown now. BlueZ asks one at a time, and its `Cancel` names none.
#[derive(Default)]
struct Open {
    cookie: Option<String>,
    /// The device and the code of a code shown: BlueZ repeats `DisplayPasskey` at each key.
    shown: Option<(String, String)>,
}

struct Agent {
    events: mpsc::UnboundedSender<Event>,
    /// The unique name that owns BlueZ's name now.
    bluez: Arc<Mutex<String>>,
    /// The account of the session: the sheet names another one, never this one.
    user: String,
    open: Arc<Mutex<Open>>,
    /// The devices refused, and when.
    refused: Mutex<HashMap<String, Instant>>,
    asked: AtomicU64,
}

/// A code of six digits as both sides show it.
fn code(passkey: u32) -> String {
    format!("{:06}", passkey % 1_000_000)
}

impl Agent {
    fn sent_by_bluez(&self, header: &Header<'_>) -> std::result::Result<(), Refusal> {
        let bluez = self.bluez.lock().unwrap_or_else(PoisonError::into_inner);
        match header.sender() {
            Some(sender) if !bluez.is_empty() && sender.as_str() == bluez.as_str() => Ok(()),
            sender => {
                tracing::warn!(
                    ?sender,
                    "a call to the session's Bluetooth agent not from BlueZ, rejected"
                );
                Err(Refusal::Rejected)
            }
        }
    }

    fn tell(&self, event: Event) {
        let _ = self.events.unbounded_send(event);
    }

    /// Whether `device` was refused less than `REFUSED_FOR` ago. Older refusals are dropped.
    fn refused_lately(&self, device: &str) -> bool {
        let mut refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        refused.retain(|_, at| at.elapsed() < REFUSED_FOR);
        refused.contains_key(device)
    }

    fn refuse(&self, device: &str) {
        let mut refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        refused.insert(device.to_owned(), Instant::now());
    }

    /// The question `action` about `device`, shown: its cookie and where its answer comes.
    fn question(
        &self,
        action: &str,
        known: &Known,
        code: Option<&str>,
        service: Option<&str>,
    ) -> (
        String,
        futures::channel::oneshot::Receiver<Option<crate::secret::Secret>>,
    ) {
        let cookie = format!("bluetooth-{}", self.asked.fetch_add(1, Ordering::Relaxed));
        let (mut asked, answer) = Asked::new(&cookie, action, "", &self.user, false);
        let details = [
            (DETAIL_DEVICE, Some(known.name.as_str())),
            (DETAIL_ADDRESS, Some(known.address.as_str())),
            (DETAIL_CODE, code),
            (DETAIL_SERVICE, service),
        ];
        for (key, value) in details {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                asked.details.insert(key.to_owned(), value.to_owned());
            }
        }
        self.tell(Event::Asked(asked));
        (cookie, answer)
    }

    /// Asks `action` about `device` and waits for the click: « Confirmer » is `Ok`.
    async fn ask(
        &self,
        bus: &Connection,
        device: &OwnedObjectPath,
        action: &str,
        code: Option<&str>,
        service: Option<&str>,
    ) -> std::result::Result<(), Refusal> {
        if self.refused_lately(device.as_str()) {
            tracing::info!(%device, "a device refused a moment ago asks again: rejected");
            return Err(Refusal::Rejected);
        }
        let Some(known) = known(bus, device.as_str()).await else {
            return Err(Refusal::Rejected);
        };
        // A service is allowed to a device the user paired, to no other.
        if action == ACTION_SERVICE && !known.paired {
            tracing::info!(%device, "a service of a device that is not paired: rejected");
            return Err(Refusal::Rejected);
        }
        let (cookie, answer) = self.question(action, &known, code, service);
        {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            *open = Open {
                cookie: Some(cookie.clone()),
                shown: None,
            };
        }
        let given = answer.await;
        {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            if open.cookie.as_deref() == Some(cookie.as_str()) {
                *open = Open::default();
            }
        }
        match given {
            Ok(Some(_)) => {
                self.tell(Event::Done(cookie, false));
                Ok(())
            }
            Ok(None) => {
                self.tell(Event::Done(cookie, false));
                self.refuse(device.as_str());
                Err(Refusal::Rejected)
            }
            // The question went away unanswered: BlueZ took it back, or the sheet is gone.
            Err(_) => Err(Refusal::Canceled),
        }
    }

    /// Shows `code`, which the device asks to be typed on it. Nothing is answered: the sheet
    /// closes when the device is paired, when BlueZ cancels, at « Fermer », or after
    /// `SHOWN_FOR`.
    async fn show(&self, bus: &Connection, device: &OwnedObjectPath, code: String) {
        {
            let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            let same = open
                .shown
                .as_ref()
                .is_some_and(|(of, shown)| of == device.as_str() && *shown == code);
            if same {
                return;
            }
        }
        if self.refused_lately(device.as_str()) {
            return;
        }
        let Some(known) = known(bus, device.as_str()).await else {
            return;
        };
        let (cookie, answer) = self.question(ACTION_SHOW, &known, Some(&code), None);
        {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            *open = Open {
                cookie: Some(cookie.clone()),
                shown: Some((device.to_string(), code)),
            };
        }
        let (events, open) = (self.events.clone(), self.open.clone());
        let (watched, device) = (bus.clone(), device.to_string());
        let watch = async move {
            let bus = watched;
            let paired = async {
                let started = Instant::now();
                while started.elapsed() < SHOWN_FOR {
                    async_io::Timer::after(POLL).await;
                    // Paired, or gone: nothing left to type.
                    match get::<bool>(&bus, SERVICE, &device, DEVICE, "Paired").await {
                        Ok(false) => {}
                        Ok(true) | Err(_) => break,
                    }
                }
            };
            let closed = async {
                let _ = answer.await;
            };
            futures_lite::future::or(paired, closed).await;
            let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
            // Still this question: BlueZ's `Cancel` did not end it first.
            if open.cookie.as_deref() == Some(cookie.as_str()) {
                *open = Open::default();
                let _ = events.unbounded_send(Event::Done(cookie, false));
            }
        };
        // The method returns now: BlueZ does not wait for a code shown.
        bus.executor().spawn(watch, "bluetooth-code-shown").detach();
    }

    /// The device accepted is trusted once it is paired, off the method's own time.
    fn trust_later(bus: &Connection, device: &OwnedObjectPath) {
        let work = trust_once_paired(bus.clone(), device.to_string());
        bus.executor().spawn(work, "bluetooth-trust").detach();
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self, #[zbus(header)] header: Header<'_>) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)
    }

    /// An old device that pairs with a PIN: ours, drawn here, to type on it.
    async fn request_pin_code(
        &self,
        device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<String, Refusal> {
        self.sent_by_bluez(&header)?;
        let pin = code(crate::bluetooth::fresh_code());
        self.ask(bus, &device, ACTION_TYPE, Some(&pin), None)
            .await?;
        Self::trust_later(bus, &device);
        Ok(pin)
    }

    async fn display_pin_code(
        &self,
        device: OwnedObjectPath,
        pincode: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        // A PIN is the device's word too: digits and letters, sixteen at most.
        let plain = pincode.len() <= 16 && pincode.chars().all(|c| c.is_ascii_alphanumeric());
        if !plain || pincode.is_empty() {
            return Err(Refusal::Rejected);
        }
        self.show(bus, &device, pincode).await;
        Ok(())
    }

    async fn request_passkey(
        &self,
        device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<u32, Refusal> {
        self.sent_by_bluez(&header)?;
        let passkey = crate::bluetooth::fresh_code();
        let shown = code(passkey);
        self.ask(bus, &device, ACTION_TYPE, Some(&shown), None)
            .await?;
        Self::trust_later(bus, &device);
        Ok(passkey % 1_000_000)
    }

    async fn display_passkey(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
        _entered: u16,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        self.show(bus, &device, code(passkey)).await;
        Ok(())
    }

    async fn request_confirmation(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        let shown = code(passkey);
        self.ask(bus, &device, ACTION_CONFIRM, Some(&shown), None)
            .await?;
        Self::trust_later(bus, &device);
        Ok(())
    }

    /// A pairing without a code: refused, always. There is nothing the user could check,
    /// and the bar's agent refuses it too.
    fn request_authorization(
        &self,
        _device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        Err(Refusal::Rejected)
    }

    /// A service of a paired device that is not trusted asks to connect: allowed this time
    /// by a click, never kept.
    async fn authorize_service(
        &self,
        device: OwnedObjectPath,
        uuid: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        let plain = uuid.len() <= 36 && uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        if !plain {
            return Err(Refusal::Rejected);
        }
        let uuid = uuid.to_ascii_lowercase();
        self.ask(bus, &device, ACTION_SERVICE, None, Some(&uuid))
            .await
    }

    /// BlueZ takes its question back (the device gave up, or its time passed).
    fn cancel(&self, #[zbus(header)] header: Header<'_>) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        let cookie = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *open).cookie
        };
        if let Some(cookie) = cookie {
            self.tell(Event::Cancelled(cookie));
        }
        Ok(())
    }
}

/// What BlueZ says of `device`. `None`: no such device.
async fn known(bus: &Connection, device: &str) -> Option<Known> {
    let address = get::<String>(bus, SERVICE, device, DEVICE, "Address")
        .await
        .ok()?;
    // The name the device gives itself is its word, not ours: shown on one line, bounded,
    // without what hides.
    let name = match get::<String>(bus, SERVICE, device, DEVICE, "Alias").await {
        Ok(alias) => crate::names::shown(&alias),
        Err(_) => String::new(),
    };
    let paired = get::<bool>(bus, SERVICE, device, DEVICE, "Paired")
        .await
        .unwrap_or(false);
    Some(Known {
        name: if name.is_empty() {
            address.clone()
        } else {
            name
        },
        address,
        paired,
    })
}

/// Trusts `device` once BlueZ says it is paired, as the bar does for the devices it pairs:
/// its services then connect without a question each.
async fn trust_once_paired(bus: Connection, device: String) {
    let started = Instant::now();
    while started.elapsed() < PAIRED_WITHIN {
        match get::<bool>(&bus, SERVICE, &device, DEVICE, "Paired").await {
            Ok(true) => {
                let trusted = set(&bus, SERVICE, &device, DEVICE, "Trusted", Value::from(true));
                if let Err(problem) = trusted.await {
                    tracing::warn!(%problem, "the device paired could not be trusted");
                }
                return;
            }
            Ok(false) => async_io::Timer::after(POLL).await,
            Err(_) => return,
        };
    }
}

async fn owner(bus: &Connection) -> Option<String> {
    let dbus = zbus::fdo::DBusProxy::new(bus).await.ok()?;
    let name = zbus::names::BusName::try_from(SERVICE).ok()?;
    let owner = dbus.get_name_owner(name).await.ok()?;
    Some(owner.to_string())
}

/// Registers the agent served at `PATH` and makes it the default one. A failure of the
/// second undoes the first.
async fn register(bus: &Connection) -> Result<()> {
    let path = ObjectPath::from_static_str_unchecked(PATH);
    bus.call_method(
        Some(SERVICE),
        AGENT_MANAGER_PATH,
        Some(AGENT_MANAGER),
        "RegisterAgent",
        &(&path, CAPABILITY),
    )
    .await?;
    let default = bus
        .call_method(
            Some(SERVICE),
            AGENT_MANAGER_PATH,
            Some(AGENT_MANAGER),
            "RequestDefaultAgent",
            &(&path,),
        )
        .await;
    if default.is_ok() {
        // The session's agent is there to ask the user: the adapter can take pairings, an
        // iPhone's LE bonding for its notifications among them (`bluetooth::pairable`).
        match crate::bluetooth::pairable(bus).await {
            Ok(changed) if !changed.is_empty() => tracing::info!(?changed, "made pairable"),
            Ok(_) => {}
            Err(problem) => tracing::warn!(%problem, "the adapters could not be made pairable"),
        }
    }
    if let Err(error) = default {
        let _ = bus
            .call_method(
                Some(SERVICE),
                AGENT_MANAGER_PATH,
                Some(AGENT_MANAGER),
                "UnregisterAgent",
                &(&path,),
            )
            .await;
        return Err(Problem::from(error));
    }
    Ok(())
}

/// Serves the agent at `PATH` and registers it with the BlueZ that owns the name now. An
/// error leaves nothing on the bus.
async fn appear(bus: &Connection, agent: Agent) -> Result<()> {
    if !bus.object_server().at(PATH, agent).await? {
        return Err(Problem::Failed("an agent is served already".into()));
    }
    // BlueZ may ask right after the registration: zbus must read its calls by then.
    let ready = match crate::bus::objects_listening(bus).await {
        Ok(()) => register(bus).await,
        Err(error) => Err(Problem::from(error)),
    };
    if ready.is_err() {
        let _ = bus.object_server().remove::<Agent, _>(PATH).await;
    }
    ready
}

/// Becomes BlueZ's default agent for the session on `bus`, and gives its questions as the
/// polkit agent gives its own (`Event::Asked`, then `Done` or `Cancelled`; never `Said`).
/// BlueZ that starts later, or again, is registered with then, as long as the questions are
/// listened to.
///
/// When the agent cannot register, nothing of it stays on the bus: BlueZ is as without a
/// default agent, and the programs that pair with an agent of their own are untouched.
pub async fn serve(bus: &Connection) -> Result<mpsc::UnboundedReceiver<Event>> {
    let (events, receiver) = mpsc::unbounded();
    let bluez = Arc::new(Mutex::new(String::new()));
    let user = std::env::var("USER").unwrap_or_default();
    let agent = {
        let (events, bluez) = (events.clone(), bluez.clone());
        move || Agent {
            events: events.clone(),
            bluez: bluez.clone(),
            user: user.clone(),
            open: Arc::new(Mutex::new(Open::default())),
            refused: Mutex::new(HashMap::new()),
            asked: AtomicU64::new(0),
        }
    };
    // Listened to before the owner is read: a BlueZ that starts in between is not missed.
    let dbus = zbus::fdo::DBusProxy::new(bus).await?;
    let mut changes = dbus
        .receive_name_owner_changed_with_args(&[(0, SERVICE)])
        .await?;
    if let Some(now) = owner(bus).await {
        *bluez.lock().unwrap_or_else(PoisonError::into_inner) = now;
        match appear(bus, agent()).await {
            Ok(()) => tracing::info!("the Bluetooth agent of the session"),
            Err(problem) => {
                tracing::info!(%problem, "no Bluetooth agent of the session: as without one");
            }
        }
    }
    let again = bus.clone();
    let follow = async move {
        while let Some(change) = changes.next().await {
            if events.is_closed() {
                break;
            }
            let Ok(change) = change.args() else { continue };
            let new = change.new_owner().as_ref().map(ToString::to_string);
            *bluez.lock().unwrap_or_else(PoisonError::into_inner) = new.clone().unwrap_or_default();
            // The agent of the BlueZ that left is gone with it.
            let _ = again.object_server().remove::<Agent, _>(PATH).await;
            if new.is_some()
                && let Err(problem) = appear(&again, agent()).await
            {
                tracing::warn!(%problem, "the Bluetooth agent was not registered again");
            }
        }
    };
    bus.executor().spawn(follow, "bluetooth-agent").detach();
    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_has_six_digits() {
        assert_eq!(code(42), "000042");
        assert_eq!(code(123_456), "123456");
        assert_eq!(code(1_123_456), "123456");
    }
}
