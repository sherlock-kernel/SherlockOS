//! NetworkManager's secret agent of the session (lot UX-05). Until this lot the session had
//! none: a VPN, a wired 802.1X network or a mobile connection that asks its secret when it
//! connects had nobody to ask, and the connection failed without a word.
//!
//! The agent registers with NetworkManager on the system bus and hands each question to the
//! password sheet as a question of `agent` (`Asked`, `Event`), so that the sheet that asks
//! polkit's passwords asks these too. It keeps no secret: what is typed goes to
//! NetworkManager, which saves it with the connection when the connection's secrets are the
//! system's, and asks again at the next connection when they are the agent's.
//!
//! What it never does:
//!
//! - answer a caller that is not NetworkManager (the unique name that owns
//!   `org.freedesktop.NetworkManager` now): any program of the system bus could otherwise
//!   make the sheet ask a password;
//! - ask when NetworkManager does not allow it (`ALLOW_INTERACTION` unset): it only looks
//!   for a secret kept, and there is none;
//! - ask when nobody asked to connect (`USER_REQUESTED` unset): a sheet that takes the
//!   keyboard never comes by itself, whatever NetworkManager tries alone;
//! - ask a Wi-Fi network's secret: the bar, Control Room and Games ask it where the network
//!   is chosen, and ask it again there when it is refused (`network::join`,
//!   `Outcome::WrongPassword`). The agent answers that it has none, which is what
//!   NetworkManager got before the lot, and those panels go on as before;
//! - change anything when it cannot register: `serve` fails, nothing is exported, and
//!   NetworkManager behaves as without an agent.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use futures::channel::mpsc;
use futures_lite::StreamExt;
use zbus::Connection;
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::agent::{Asked, Event};
use crate::network::SERVICE;
use crate::{Problem, Result};

/// Where NetworkManager calls its agents.
pub const PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
const INTERFACE: &str = "org.freedesktop.NetworkManager.SecretAgent";
pub const AGENT_MANAGER_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
pub const AGENT_MANAGER: &str = "org.freedesktop.NetworkManager.AgentManager";
/// The agent's name for NetworkManager: one per program and user.
pub const IDENTIFIER: &str = "org.sherlockos.auth";

/// `NMSecretAgentGetSecretsFlags`: the agent may ask the user; the secret given before was
/// refused, another one is wanted; somebody asked to connect (NetworkManager did not try
/// alone).
pub const ALLOW_INTERACTION: u32 = 0x1;
pub const REQUEST_NEW: u32 = 0x2;
pub const USER_REQUESTED: u32 = 0x4;

/// The actions the sheet knows these questions by (`Asked::action`), and their details.
pub const ACTION_ENTERPRISE: &str = "org.sherlockos.network.enterprise";
pub const ACTION_VPN: &str = "org.sherlockos.network.vpn";
pub const ACTION_OTHER: &str = "org.sherlockos.network.other";
/// The name of the network or of the connection, and the secret asked when it is not the
/// usual password.
pub const DETAIL_NETWORK: &str = "network";
pub const DETAIL_SECRET: &str = "secret";

/// Secrets asked by one request at most, and the longest name of one: a request past them is
/// answered as one that needs none.
pub const MAX_SECRETS: usize = 4;
const MAX_KEY: usize = 64;
/// The longest name shown.
const MAX_NAME: usize = 64;

/// The setting, and the type, of a Wi-Fi connection.
const WIFI: &str = "802-11-wireless";

/// A connection as NetworkManager sends it: its settings by name, each a dictionary.
pub type Settings = HashMap<String, HashMap<String, OwnedValue>>;

/// The errors NetworkManager expects from an agent.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent")]
pub enum Refusal {
    /// The user closed the sheet.
    UserCanceled,
    /// NetworkManager took the request back, or the sheet went away.
    AgentCanceled,
    /// Nothing to give: no interaction allowed, nobody asked to connect, a Wi-Fi network, or
    /// a setting the agent has no question for.
    NoSecrets,
    /// The caller is not NetworkManager.
    PermissionDenied,
}

/// What a request asks, read from the connection, the setting and the hints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// One of the `ACTION_*`.
    pub action: &'static str,
    /// The connection's name.
    pub name: String,
    /// The secrets to ask, by their key in the setting.
    pub secrets: Vec<String>,
    /// What the VPN's plugin says to the user, when it does.
    pub message: String,
}

fn text(settings: &Settings, setting: &str, key: &str) -> Option<String> {
    let value = settings.get(setting)?.get(key)?;
    <&str>::try_from(value).ok().map(str::to_owned)
}

/// A name as the sheet shows it: without what does not show, bounded.
fn shown(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !crate::names::hidden(*c))
        .take(MAX_NAME)
        .collect();
    clean.trim().to_owned()
}

/// The name of a secret as a key: plain ASCII, bounded. Anything else is not asked.
fn key(hint: &str) -> Option<String> {
    let plain = hint
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '));
    (plain && !hint.is_empty() && hint.len() <= MAX_KEY).then(|| hint.to_owned())
}

/// What `setting` of `connection` needs from the user. `None`: a setting the agent has no
/// question for (it answers that it has no secret), and any secret of a Wi-Fi network, which
/// the panels that join networks ask themselves.
pub fn wanted(connection: &Settings, setting: &str, hints: &[String]) -> Option<Wanted> {
    let wifi = text(connection, "connection", "type").as_deref() == Some(WIFI)
        || connection.contains_key(WIFI)
        || setting == "802-11-wireless-security";
    if wifi {
        return None;
    }
    let id = text(connection, "connection", "id").unwrap_or_default();
    // What the plugin says, and the secrets it names.
    let message = hints
        .iter()
        .find_map(|hint| hint.strip_prefix("x-vpn-message:"))
        .map(shown)
        .unwrap_or_default();
    let named: Vec<String> = hints
        .iter()
        .filter(|hint| !hint.starts_with("x-vpn-message:"))
        .filter_map(|hint| key(hint))
        .collect();
    let action = match setting {
        "802-1x" => ACTION_ENTERPRISE,
        "vpn" => ACTION_VPN,
        "pppoe" | "gsm" | "cdma" => ACTION_OTHER,
        _ => return None,
    };
    // « password » when nothing is named.
    let secrets = match named.is_empty() {
        true => vec![String::from("password")],
        false => named,
    };
    (secrets.len() <= MAX_SECRETS).then(|| Wanted {
        action,
        name: shown(&id),
        secrets,
        message,
    })
}

/// The secrets typed, as NetworkManager wants them back: under their setting, a VPN's in its
/// own dictionary of strings.
pub fn answer(setting: &str, typed: &[(String, String)]) -> Result<Settings> {
    let owned = |value: Value<'_>| {
        OwnedValue::try_from(value).map_err(|error| Problem::Failed(error.to_string()))
    };
    let mut inner = HashMap::new();
    if setting == "vpn" {
        let secrets: HashMap<&str, &str> = typed
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        inner.insert("secrets".to_owned(), owned(Value::from(secrets))?);
    } else {
        for (key, value) in typed {
            inner.insert(key.clone(), owned(Value::from(value.as_str()))?);
        }
    }
    Ok(HashMap::from([(setting.to_owned(), inner)]))
}

/// The agent: each request becomes questions of the sheet, and waits for their answers.
struct Agent {
    events: mpsc::UnboundedSender<Event>,
    /// The unique name that owns NetworkManager's name now.
    manager: Arc<Mutex<String>>,
    /// The account of the session: the sheet names another one, never this one.
    user: String,
    /// The question shown for a request, by the connection's path and the setting.
    open: Mutex<BTreeMap<(String, String), String>>,
    asked: AtomicU64,
}

impl Agent {
    fn sent_by_the_manager(&self, header: &Header<'_>) -> std::result::Result<(), Refusal> {
        let manager = self.manager.lock().unwrap_or_else(PoisonError::into_inner);
        match header.sender() {
            Some(sender) if !manager.is_empty() && sender.as_str() == manager.as_str() => Ok(()),
            sender => {
                tracing::warn!(
                    ?sender,
                    "a call to the network agent not from NetworkManager, refused"
                );
                Err(Refusal::PermissionDenied)
            }
        }
    }

    fn tell(&self, event: Event) {
        let _ = self.events.unbounded_send(event);
    }

    fn forget(&self, request: &(String, String)) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.remove(request);
    }
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Agent {
    async fn get_secrets(
        &self,
        connection: Settings,
        connection_path: OwnedObjectPath,
        setting_name: String,
        hints: Vec<String>,
        flags: u32,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<Settings, Refusal> {
        self.sent_by_the_manager(&header)?;
        // Only when the user may be asked, and asked to connect.
        if flags & ALLOW_INTERACTION == 0 || flags & USER_REQUESTED == 0 {
            return Err(Refusal::NoSecrets);
        }
        let Some(wanted) = wanted(&connection, &setting_name, &hints) else {
            tracing::info!(
                setting = setting_name,
                "a secret asked that the sheet has no question for"
            );
            return Err(Refusal::NoSecrets);
        };
        let request = (connection_path.to_string(), setting_name.clone());
        let mut typed = Vec::new();
        for secret in &wanted.secrets {
            let cookie = format!("network-{}", self.asked.fetch_add(1, Ordering::Relaxed));
            let again = flags & REQUEST_NEW != 0;
            let (mut asked, answer) =
                Asked::new(&cookie, wanted.action, &wanted.message, &self.user, again);
            asked
                .details
                .insert(DETAIL_NETWORK.to_owned(), wanted.name.clone());
            asked
                .details
                .insert(DETAIL_SECRET.to_owned(), secret.clone());
            {
                let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
                open.insert(request.clone(), cookie.clone());
            }
            self.tell(Event::Asked(asked));
            let given = answer.await;
            self.forget(&request);
            match given {
                Ok(Some(password)) => {
                    typed.push((secret.clone(), password.as_str().to_owned()));
                    self.tell(Event::Done(cookie, false));
                }
                Ok(None) => {
                    self.tell(Event::Done(cookie, false));
                    return Err(Refusal::UserCanceled);
                }
                // The question went away unanswered: taken back, or the sheet is gone.
                Err(_) => return Err(Refusal::AgentCanceled),
            }
        }
        let secrets = answer(&setting_name, &typed).map_err(|_| Refusal::AgentCanceled);
        // The copies typed are wiped; the answer's own goes with the message.
        for (_, value) in &mut typed {
            zeroize::Zeroize::zeroize(value);
        }
        secrets
    }

    fn cancel_get_secrets(
        &self,
        connection_path: OwnedObjectPath,
        setting_name: String,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_the_manager(&header)?;
        let request = (connection_path.to_string(), setting_name);
        let cookie = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.remove(&request)
        };
        if let Some(cookie) = cookie {
            self.tell(Event::Cancelled(cookie));
        }
        Ok(())
    }

    /// Nothing is kept here: a secret that is the agent's to keep is asked again.
    fn save_secrets(
        &self,
        _connection: Settings,
        _connection_path: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_the_manager(&header)
    }

    fn delete_secrets(
        &self,
        _connection: Settings,
        _connection_path: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_the_manager(&header)
    }
}

async fn owner(bus: &Connection) -> Result<String> {
    let dbus = zbus::fdo::DBusProxy::new(bus).await?;
    let name = zbus::names::BusName::try_from(SERVICE)
        .map_err(|error| Problem::Failed(error.to_string()))?;
    match dbus.get_name_owner(name).await {
        Ok(owner) => Ok(owner.to_string()),
        Err(error) => Err(Problem::Absent(error.to_string())),
    }
}

async fn register(bus: &Connection) -> Result<()> {
    bus.call_method(
        Some(SERVICE),
        AGENT_MANAGER_PATH,
        Some(AGENT_MANAGER),
        "Register",
        &(IDENTIFIER),
    )
    .await?;
    Ok(())
}

/// Becomes NetworkManager's secret agent for this user on `bus`, and gives its questions as
/// the polkit agent gives its own (`Event::Asked`, then `Done` or `Cancelled`; never `Said`).
/// NetworkManager started again later is registered with again, as long as the questions are
/// listened to.
///
/// An error leaves nothing behind: NetworkManager is not there, or refuses the agent, and
/// everything goes on as without one.
pub async fn serve(bus: &Connection) -> Result<mpsc::UnboundedReceiver<Event>> {
    let manager = Arc::new(Mutex::new(owner(bus).await?));
    let (events, receiver) = mpsc::unbounded();
    let user = std::env::var("USER").unwrap_or_default();
    let agent = Agent {
        events: events.clone(),
        manager: manager.clone(),
        user,
        open: Mutex::new(BTreeMap::new()),
        asked: AtomicU64::new(0),
    };
    if !bus.object_server().at(PATH, agent).await? {
        return Err(Problem::Failed("an agent is served already".into()));
    }
    if let Err(problem) = register(bus).await {
        let _ = bus.object_server().remove::<Agent, _>(PATH).await;
        return Err(problem);
    }
    tracing::info!(
        interface = INTERFACE,
        "NetworkManager's secret agent of the session"
    );
    // NetworkManager gone and back (an update, a restart): its new name, and the agent again.
    let dbus = zbus::fdo::DBusProxy::new(bus).await?;
    let mut changes = dbus
        .receive_name_owner_changed_with_args(&[(0, SERVICE)])
        .await?;
    let again = bus.clone();
    let follow = async move {
        while let Some(change) = changes.next().await {
            if events.is_closed() {
                break;
            }
            let Ok(change) = change.args() else { continue };
            let new = change.new_owner().as_ref().map(ToString::to_string);
            let now = new.clone().unwrap_or_default();
            *manager.lock().unwrap_or_else(PoisonError::into_inner) = now;
            if new.is_some()
                && let Err(problem) = register(&again).await
            {
                tracing::warn!(%problem, "the network agent was not registered again");
            }
        }
    };
    bus.executor().spawn(follow, "network-agent").detach();
    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(entries: &[(&str, &[(&str, Value<'_>)])]) -> Settings {
        entries
            .iter()
            .map(|(setting, keys)| {
                let keys = keys
                    .iter()
                    .map(|(key, value)| ((*key).to_owned(), value.try_to_owned().unwrap()))
                    .collect();
                ((*setting).to_owned(), keys)
            })
            .collect()
    }

    /// The panels that join Wi-Fi networks ask their secrets, and ask them again when they
    /// are refused: the agent has none, whatever the setting asked.
    #[test]
    fn a_wifi_network_s_secret_is_left_to_the_panel_that_joins_it() {
        let home = settings(&[
            (
                "connection",
                &[
                    ("id", Value::from("Maison 1")),
                    ("type", Value::from("802-11-wireless")),
                ],
            ),
            (
                "802-11-wireless",
                &[("ssid", Value::from(b"Livebox-1A2B".to_vec()))],
            ),
            (
                "802-11-wireless-security",
                &[("key-mgmt", Value::from("wpa-psk"))],
            ),
        ]);
        assert_eq!(wanted(&home, "802-11-wireless-security", &[]), None);
        // An enterprise Wi-Fi network (eduroam): the panel asks its identity and password.
        assert_eq!(wanted(&home, "802-1x", &[]), None);
        // Whatever the connection says of itself.
        let bare = settings(&[("connection", &[("id", Value::from("x"))])]);
        assert_eq!(wanted(&bare, "802-11-wireless-security", &[]), None);
        // The same setting on a wired network is asked.
        let wired = settings(&[(
            "connection",
            &[
                ("id", Value::from("Bureau")),
                ("type", Value::from("802-3-ethernet")),
            ],
        )]);
        assert!(wanted(&wired, "802-1x", &[]).is_some());
    }

    #[test]
    fn an_enterprise_network_and_a_vpn_ask_what_the_hints_name() {
        let office = settings(&[("connection", &[("id", Value::from("Bureau"))])]);
        let asked = wanted(&office, "802-1x", &[]).unwrap();
        assert_eq!(
            (asked.action, asked.secrets),
            (ACTION_ENTERPRISE, vec!["password".into()])
        );
        let hints = ["private-key-password".to_owned()];
        assert_eq!(
            wanted(&office, "802-1x", &hints).unwrap().secrets,
            ["private-key-password"]
        );
        // A VPN: what its plugin names, and what it says; « password » when it names nothing.
        let hints = [
            "x-vpn-message:Saisis le code à usage unique".to_owned(),
            "otp".to_owned(),
        ];
        let asked = wanted(&office, "vpn", &hints).unwrap();
        assert_eq!(asked.action, ACTION_VPN);
        assert_eq!(asked.name, "Bureau");
        assert_eq!(asked.secrets, ["otp"]);
        assert_eq!(asked.message, "Saisis le code à usage unique");
        assert_eq!(wanted(&office, "vpn", &[]).unwrap().secrets, ["password"]);
    }

    #[test]
    fn what_the_sheet_has_no_question_for_is_not_asked() {
        let any = settings(&[("connection", &[("id", Value::from("x"))])]);
        assert_eq!(wanted(&any, "wireguard", &[]), None);
        assert_eq!(wanted(&any, "connection", &[]), None);
        // Too many secrets at once, and names that are not keys.
        let many: Vec<String> = (0..=MAX_SECRETS).map(|n| format!("secret{n}")).collect();
        assert_eq!(wanted(&any, "vpn", &many), None);
        let odd = [
            "pass\u{202e}word".to_owned(),
            "é".to_owned(),
            "x".repeat(65),
        ];
        assert_eq!(wanted(&any, "vpn", &odd).unwrap().secrets, ["password"]);
        // A name is shown without what hides, and bounded.
        let named = settings(&[(
            "connection",
            &[("id", Value::from("a\u{202e}b\n".repeat(40)))],
        )]);
        let name = wanted(&named, "vpn", &[]).unwrap().name;
        assert!(name.chars().count() <= 64 && !name.contains('\u{202e}') && !name.contains('\n'));
    }

    #[test]
    fn the_answer_goes_under_its_setting_and_a_vpn_s_in_its_dictionary() {
        let typed = [("password".to_owned(), "not-a-real-key".to_owned())];
        let wired = answer("802-1x", &typed).unwrap();
        let password = &wired["802-1x"]["password"];
        assert_eq!(<&str>::try_from(password).unwrap(), "not-a-real-key");
        let typed = [("password".to_owned(), "not-a-real-one".to_owned())];
        let vpn = answer("vpn", &typed).unwrap();
        let secrets = vpn["vpn"]["secrets"].try_clone().unwrap();
        let secrets = <HashMap<String, String>>::try_from(secrets).unwrap();
        assert_eq!(secrets["password"], "not-a-real-one");
    }
}
