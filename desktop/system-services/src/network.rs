//! Wi-Fi through NetworkManager on the system bus: switch it on and off, the network it is on,
//! the networks around, joining one (with its password when it has none saved, or a hidden one
//! by its name), following the activation to its end, and forgetting a saved network. Shared
//! by the bar's quick settings and Control Room's network page, which also joins WEP and
//! enterprise networks (`join_with`). Enhanced Open (OWE) networks are open ones; the captive
//! portal behind a network is read from NetworkManager's connectivity check (`reach`, lot Q-282).

use std::collections::HashMap;
use std::time::Duration;

use futures_lite::StreamExt;
use zbus::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::bus::{get, set};
use crate::{Problem, Result};

pub const SERVICE: &str = "org.freedesktop.NetworkManager";
pub const PATH: &str = "/org/freedesktop/NetworkManager";
pub const MANAGER: &str = "org.freedesktop.NetworkManager";
pub const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
pub const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
pub const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
pub(crate) const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
pub(crate) const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
pub const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
/// `NM_ACTIVE_CONNECTION_STATE_ACTIVATED` and `_DEACTIVATED`.
const ACTIVATED: u32 = 2;
const DEACTIVATED: u32 = 4;
/// `NM_ACTIVE_CONNECTION_STATE_REASON_NO_SECRETS` and `_LOGIN_FAILED`: what a wrong password
/// ends with, no secret agent offering another one.
const NO_SECRETS: u32 = 9;
const LOGIN_FAILED: u32 = 10;
/// Longest wait for an activation, past the authentication and the address (DHCP): « Connexion… »
/// never stays for ever.
pub const ACTIVATION_LIMIT: Duration = Duration::from_secs(60);
/// Saved connections read at most, to find the saved networks.
pub const MAX_SAVED: usize = 64;
/// The access point given for a hidden network: NetworkManager finds it by its name.
pub const ANY_POINT: &str = "/";
/// Longest name of a network, in bytes (IEEE 802.11).
pub const MAX_SSID: usize = 32;
/// `NM_DEVICE_TYPE_WIFI`.
const TYPE_WIFI: u32 = 2;
/// Access point flags: `NM_802_11_AP_FLAGS_PRIVACY`, and the key managements of the WPA and
/// RSN flags (`NM80211ApSecurityFlags` of `nm-dbus-interface.h`): `KEY_MGMT_PSK`,
/// `KEY_MGMT_802_1X`, `KEY_MGMT_SAE`, `KEY_MGMT_OWE` (Enhanced Open, lot Q-282),
/// `KEY_MGMT_OWE_TM` (an open access point that also offers OWE: transition mode) and
/// `KEY_MGMT_EAP_SUITE_B_192` (WPA3 Enterprise 192 bits). The lower bits are the ciphers, which
/// say nothing of what the network asks of the user.
const PRIVACY: u32 = 0x1;
const KEY_PSK: u32 = 0x100;
const KEY_8021X: u32 = 0x200;
const KEY_SAE: u32 = 0x400;
const KEY_OWE: u32 = 0x800;
const KEY_OWE_TM: u32 = 0x1000;
const KEY_SUITE_B_192: u32 = 0x2000;
/// Networks listed at most, the strongest ones.
pub const MAX_NETWORKS: usize = 12;

/// How a network is protected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    /// No password: an open network, or an Enhanced Open one (OWE), which NetworkManager
    /// encrypts by itself.
    Open,
    /// WPA or WPA2 with a password.
    Psk,
    /// WPA3 with a password only.
    Sae,
    /// WEP, or enterprise (802.1X): not joined from the bar.
    Other,
}

/// A network around.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    /// Signal, 0 to 100.
    pub strength: u8,
    pub security: Security,
    pub active: bool,
    /// NetworkManager has a connection saved for it: joined without a password, and forgotten.
    pub saved: bool,
    /// Its access point, which a connection is asked on; `ANY_POINT` for a hidden network.
    pub path: String,
}

impl Network {
    /// A hidden network, typed by its name in « Autre réseau… ».
    pub fn hidden(ssid: &str, security: Security) -> Self {
        Self {
            ssid: ssid.to_owned(),
            strength: 0,
            security,
            active: false,
            saved: false,
            path: String::from(ANY_POINT),
        }
    }
}

/// The Wi-Fi as NetworkManager sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wifi {
    pub enabled: bool,
    /// The radio switch or the firmware keeps the Wi-Fi off.
    pub hardware_off: bool,
    /// The first Wi-Fi device; `None` without one.
    pub device: Option<String>,
    /// The one connected at the top, then the saved ones, then the others; in each group the
    /// strongest first (`arranged`).
    pub networks: Vec<Network>,
}

impl Wifi {
    /// The network the Wi-Fi is connected to.
    pub fn connected(&self) -> Option<&Network> {
        self.networks.iter().find(|n| n.active)
    }

    /// The networks around that NetworkManager has a connection saved for, the one in use
    /// left out: « Réseaux connus ».
    pub fn known(&self) -> impl Iterator<Item = &Network> {
        self.networks.iter().filter(|n| n.saved && !n.active)
    }

    /// The networks around that were never joined, the one in use left out: « Autres
    /// réseaux ».
    pub fn others(&self) -> impl Iterator<Item = &Network> {
        self.networks.iter().filter(|n| !n.saved && !n.active)
    }
}

/// The networks around in the order they are shown: the one in use, then the saved ones,
/// then the others, the strongest first in each group. `MAX_NETWORKS` at most, but a saved
/// network around is never the one left out: the others are, the weakest first.
pub fn arranged(mut found: Vec<Network>) -> Vec<Network> {
    found.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then(b.saved.cmp(&a.saved))
            .then(b.strength.cmp(&a.strength))
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    let kept = found.iter().filter(|n| n.active || n.saved).count();
    found.truncate(kept.max(MAX_NETWORKS));
    found
}

/// Reads the Wi-Fi state.
pub async fn read(bus: &Connection) -> Result<Wifi> {
    let enabled: bool = get(bus, SERVICE, PATH, MANAGER, "WirelessEnabled").await?;
    let hardware: bool = get(bus, SERVICE, PATH, MANAGER, "WirelessHardwareEnabled").await?;
    let device = wifi_device(bus).await?;
    let networks = match &device {
        Some(device) if enabled => networks(bus, device).await?,
        _ => Vec::new(),
    };
    Ok(Wifi {
        enabled,
        hardware_off: !hardware,
        device,
        networks,
    })
}

async fn wifi_device(bus: &Connection) -> Result<Option<String>> {
    let reply = bus
        .call_method(Some(SERVICE), PATH, Some(MANAGER), "GetDevices", &())
        .await?;
    let devices: Vec<OwnedObjectPath> = reply.body().deserialize()?;
    for device in devices {
        let kind: u32 = get(bus, SERVICE, device.as_str(), DEVICE, "DeviceType").await?;
        if kind == TYPE_WIFI {
            return Ok(Some(device.to_string()));
        }
    }
    Ok(None)
}

async fn networks(bus: &Connection, device: &str) -> Result<Vec<Network>> {
    // Without the settings service, nothing shows as saved: a network is still joined.
    let saved: Vec<Vec<u8>> = match saved_connections(bus).await {
        Ok(saved) => saved.into_iter().map(|(_, ssid)| ssid).collect(),
        Err(problem) => {
            tracing::debug!(%problem, "the saved networks are not known");
            Vec::new()
        }
    };
    let active: OwnedObjectPath = get(bus, SERVICE, device, WIRELESS, "ActiveAccessPoint").await?;
    let points: Vec<OwnedObjectPath> = get(bus, SERVICE, device, WIRELESS, "AccessPoints").await?;
    let mut found: Vec<Network> = Vec::new();
    for point in points {
        let path = point.as_str();
        let ssid: Vec<u8> = get(bus, SERVICE, path, ACCESS_POINT, "Ssid").await?;
        // A hidden network has no name to show.
        if ssid.is_empty() {
            continue;
        }
        let strength: u8 = get(bus, SERVICE, path, ACCESS_POINT, "Strength").await?;
        let flags: u32 = get(bus, SERVICE, path, ACCESS_POINT, "Flags").await?;
        let wpa: u32 = get(bus, SERVICE, path, ACCESS_POINT, "WpaFlags").await?;
        let rsn: u32 = get(bus, SERVICE, path, ACCESS_POINT, "RsnFlags").await?;
        let network = Network {
            ssid: String::from_utf8_lossy(&ssid).into_owned(),
            strength: strength.min(100),
            security: security(flags, wpa, rsn),
            active: point == active,
            saved: saved.contains(&ssid),
            path: path.to_owned(),
        };
        // One line per name: the access point in use, else the strongest.
        match found.iter_mut().find(|n| n.ssid == network.ssid) {
            Some(known)
                if !known.active && (network.active || network.strength > known.strength) =>
            {
                *known = network;
            }
            Some(_) => {}
            None => found.push(network),
        }
    }
    Ok(arranged(found))
}

/// How an access point is protected, from its flags. Enterprise first: an access point that
/// offers 802.1X asks for an identity. OWE (Enhanced Open) and its transition mode ask for
/// nothing: open, though the access point says `PRIVACY` (the hotspots of schools, stations
/// and cafes, which their captive portal follows). `PRIVACY` without any key management is
/// WEP.
pub fn security(flags: u32, wpa: u32, rsn: u32) -> Security {
    let keys = wpa | rsn;
    if keys & (KEY_8021X | KEY_SUITE_B_192) != 0 {
        Security::Other
    } else if keys & KEY_PSK != 0 {
        Security::Psk
    } else if keys & KEY_SAE != 0 {
        Security::Sae
    } else if keys & (KEY_OWE | KEY_OWE_TM) != 0 {
        Security::Open
    } else if flags & PRIVACY != 0 {
        // WEP: privacy without WPA.
        Security::Other
    } else {
        Security::Open
    }
}

/// An open access point that also offers OWE (transition mode): NetworkManager completes a
/// connection without security to OWE, which a device without OWE cannot join; the same
/// network is then joined plain open (`plain_open`).
pub fn owe_transition(flags: u32, rsn: u32) -> bool {
    flags & PRIVACY == 0 && rsn & KEY_OWE_TM != 0
}

/// `NM_CONNECTIVITY_PORTAL` and `NM_CONNECTIVITY_FULL`: a login page stands between the network
/// and the Internet, or the Internet answers.
pub const PORTAL: u32 = 2;
pub const FULL: u32 = 4;
/// The page opened for a captive portal when NetworkManager gives no plain `http` address of
/// its check: the one of Arch's `networkmanager` (`20-connectivity.conf`). The portal answers
/// it with its login page.
pub const PORTAL_PAGE: &str = "http://ping.archlinux.org/nm-check.txt";
/// Longest address taken from NetworkManager, in bytes.
const MAX_URI: usize = 512;
/// Longest name of a network shown in the notification of a portal, in characters.
const MAX_NAME: usize = 64;

/// What NetworkManager's connectivity check says of the Internet (lot Q-282).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    Full,
    /// A captive portal intercepts the traffic of the primary connection.
    Portal(Portal),
    /// None, limited, or not checked.
    Other,
}

/// A captive portal: the connection behind it, the name of its network, the page to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portal {
    /// The active connection (its D-Bus path): a new join is a new one.
    pub connection: String,
    pub name: String,
    pub page: String,
}

/// The connectivity, and the portal of the primary connection when there is one.
pub async fn reach(bus: &Connection) -> Result<Reach> {
    let connectivity: u32 = get(bus, SERVICE, PATH, MANAGER, "Connectivity").await?;
    match connectivity {
        FULL => return Ok(Reach::Full),
        PORTAL => {}
        _ => return Ok(Reach::Other),
    }
    let primary: OwnedObjectPath = get(bus, SERVICE, PATH, MANAGER, "PrimaryConnection").await?;
    if primary.as_str() == ANY_POINT {
        return Ok(Reach::Other);
    }
    let name: String = get(bus, SERVICE, primary.as_str(), ACTIVE, "Id")
        .await
        .unwrap_or_default();
    // Since NetworkManager 1.20; the default page without it.
    let uri: String = get(bus, SERVICE, PATH, MANAGER, "ConnectivityCheckUri")
        .await
        .unwrap_or_default();
    Ok(Reach::Portal(Portal {
        connection: primary.to_string(),
        name: shown_name(&name),
        page: portal_page(&uri),
    }))
}

/// The page opened for a portal: NetworkManager's check address when it is plain `http` (a
/// portal cannot answer `https` with its page), else `PORTAL_PAGE`.
pub fn portal_page(uri: &str) -> String {
    let uri = uri.trim();
    let plain = uri.len() <= MAX_URI
        && uri
            .strip_prefix("http://")
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_graphic()));
    if plain { uri } else { PORTAL_PAGE }.to_owned()
}

/// A network's name as a notification shows it: no control character, `MAX_NAME` at most.
fn shown_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Asks NetworkManager to check the connectivity now (polkit: `network-control`), rather than
/// at its next check, up to 5 minutes later: a login done on the portal shows at once.
pub async fn check_connectivity(bus: &Connection) -> Result<u32> {
    let reply = bus
        .call_method(Some(SERVICE), PATH, Some(MANAGER), "CheckConnectivity", &())
        .await?;
    Ok(reply.body().deserialize()?)
}

/// Switches the Wi-Fi on or off (polkit: `org.freedesktop.NetworkManager.enable-disable-wifi`).
pub async fn enable(bus: &Connection, on: bool) -> Result<()> {
    set(
        bus,
        SERVICE,
        PATH,
        MANAGER,
        "WirelessEnabled",
        Value::from(on),
    )
    .await
}

/// `org.freedesktop.NetworkManager.IP4Config`.
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";

/// What the Wi-Fi device says of the network it is on: its address, its gateway, its band
/// (the game mode's « Paramètres », lot J-59). A part NetworkManager does not give is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Details {
    /// The first IPv4 address and its prefix: `192.168.1.20/24`.
    pub address: Option<String>,
    pub gateway: Option<String>,
    /// The access point's frequency, in MHz: 2.4, 5 or 6 GHz.
    pub frequency: Option<u32>,
    /// The device's hardware address as it shows on the network, `AA:BB:CC:DD:EE:FF`: a
    /// random one when NetworkManager hides the real one (lot UX-33b).
    pub hardware: Option<String>,
}

/// The details of the network `device` is on; all `None` while it is on none.
pub async fn details(bus: &Connection, device: &str) -> Result<Details> {
    let mut found = Details {
        hardware: get::<String>(bus, SERVICE, device, DEVICE, "HwAddress")
            .await
            .ok()
            .filter(|a| !a.is_empty()),
        ..Details::default()
    };
    let point: OwnedObjectPath = get(bus, SERVICE, device, WIRELESS, "ActiveAccessPoint").await?;
    if point.as_str() != ANY_POINT {
        found.frequency = get::<u32>(bus, SERVICE, point.as_str(), ACCESS_POINT, "Frequency")
            .await
            .ok()
            .filter(|f| *f > 0);
    }
    let config: OwnedObjectPath = get(bus, SERVICE, device, DEVICE, "Ip4Config").await?;
    if config.as_str() == ANY_POINT {
        return Ok(found);
    }
    let addresses: Vec<HashMap<String, OwnedValue>> =
        get(bus, SERVICE, config.as_str(), IP4, "AddressData")
            .await
            .unwrap_or_default();
    found.address = addresses.first().and_then(|data| {
        let address = data.get("address")?.try_clone().ok()?;
        let address = String::try_from(address).ok()?;
        let prefix = data
            .get("prefix")
            .and_then(|p| p.try_clone().ok())
            .and_then(|p| u32::try_from(p).ok());
        Some(match prefix {
            Some(prefix) => format!("{}/{prefix}", crate::names::shown(&address)),
            None => crate::names::shown(&address),
        })
    });
    found.gateway = get::<String>(bus, SERVICE, config.as_str(), IP4, "Gateway")
        .await
        .ok()
        .map(|g| crate::names::shown(&g))
        .filter(|g| !g.is_empty());
    Ok(found)
}

/// Asks the device for a new scan; the networks change afterwards.
pub async fn scan(bus: &Connection, device: &str) -> Result<()> {
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    bus.call_method(
        Some(SERVICE),
        device,
        Some(WIRELESS),
        "RequestScan",
        &(options,),
    )
    .await?;
    Ok(())
}

/// The saved Wi-Fi connections and the name of their network, `MAX_SAVED` at most.
async fn saved_connections(bus: &Connection) -> Result<Vec<(OwnedObjectPath, Vec<u8>)>> {
    let reply = bus
        .call_method(
            Some(SERVICE),
            SETTINGS_PATH,
            Some(SETTINGS),
            "ListConnections",
            &(),
        )
        .await?;
    let connections: Vec<OwnedObjectPath> = reply.body().deserialize()?;
    let mut found = Vec::new();
    for connection in connections.into_iter().take(MAX_SAVED) {
        let settings = settings_of(bus, &connection).await?;
        let name = settings
            .get("802-11-wireless")
            .and_then(|wireless| wireless.get("ssid"))
            .and_then(|ssid| ssid.try_clone().ok())
            .and_then(|ssid| Vec::<u8>::try_from(ssid).ok());
        if let Some(name) = name {
            found.push((connection, name));
        }
    }
    Ok(found)
}

/// The settings of a saved connection, without its secrets.
type Stored = HashMap<String, HashMap<String, OwnedValue>>;

async fn settings_of(bus: &Connection, connection: &OwnedObjectPath) -> Result<Stored> {
    let reply = bus
        .call_method(
            Some(SERVICE),
            connection.as_str(),
            Some(CONNECTION),
            "GetSettings",
            &(),
        )
        .await?;
    Ok(reply.body().deserialize()?)
}

/// The saved connection of the network `ssid`, if there is one.
pub async fn saved(bus: &Connection, ssid: &str) -> Result<Option<OwnedObjectPath>> {
    let found = saved_connections(bus).await?;
    Ok(found
        .into_iter()
        .find(|(_, name)| name == ssid.as_bytes())
        .map(|(connection, _)| connection))
}

/// Forgets the network `ssid`: every saved connection of it is deleted, which disconnects it
/// when it is in use (polkit: `settings.modify.system`).
pub async fn forget(bus: &Connection, ssid: &str) -> Result<()> {
    for (connection, name) in saved_connections(bus).await? {
        if name == ssid.as_bytes() {
            delete(bus, &connection).await?;
        }
    }
    Ok(())
}

async fn delete(bus: &Connection, connection: &OwnedObjectPath) -> Result<()> {
    bus.call_method(
        Some(SERVICE),
        connection.as_str(),
        Some(CONNECTION),
        "Delete",
        &(),
    )
    .await?;
    Ok(())
}

fn object(path: &str) -> Result<ObjectPath<'_>> {
    ObjectPath::try_from(path).map_err(|e| Problem::Failed(e.to_string()))
}

/// A connection asked of NetworkManager: its activation, which `outcome` follows, and the
/// connection it created, deleted if that first activation fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub active: OwnedObjectPath,
    pub created: Option<OwnedObjectPath>,
}

/// Joins `network` on `device`: its saved connection when it has one (its password replaced by
/// `password` when one is given: it was wrong), else a new connection, with `password` for a
/// protected network. NetworkManager keeps the new connection, its password readable by root
/// only, and asks polkit. The answer comes before the network is joined: `outcome` follows it.
pub async fn connect(
    bus: &Connection,
    device: &str,
    network: &Network,
    password: Option<&str>,
) -> Result<Attempt> {
    let device = object(device)?;
    let point = object(&network.path)?;
    if let Some(connection) = saved(bus, &network.ssid).await? {
        if let Some(password) = password.filter(|p| !p.is_empty()) {
            let mut settings = settings_of(bus, &connection).await?;
            let security = settings
                .entry(String::from("802-11-wireless-security"))
                .or_default();
            let management = match network.security {
                Security::Sae => "sae",
                _ => "wpa-psk",
            };
            security
                .entry(String::from("key-mgmt"))
                .or_insert(owned(Value::from(management))?);
            security.insert(String::from("psk"), owned(Value::from(password))?);
            bus.call_method(
                Some(SERVICE),
                connection.as_str(),
                Some(CONNECTION),
                "Update",
                &(settings,),
            )
            .await?;
        }
        let reply = bus
            .call_method(
                Some(SERVICE),
                PATH,
                Some(MANAGER),
                "ActivateConnection",
                &(&connection, &device, &point),
            )
            .await?;
        let active: OwnedObjectPath = reply.body().deserialize()?;
        return Ok(Attempt {
            active,
            created: None,
        });
    }
    let settings = new_connection(network, password)?;
    let reply = bus
        .call_method(
            Some(SERVICE),
            PATH,
            Some(MANAGER),
            "AddAndActivateConnection",
            &(settings, &device, &point),
        )
        .await?;
    let (created, active): (OwnedObjectPath, OwnedObjectPath) = reply.body().deserialize()?;
    Ok(Attempt {
        active,
        created: Some(created),
    })
}

fn owned(value: Value<'_>) -> Result<OwnedValue> {
    value
        .try_into_owned()
        .map_err(|e| Problem::Failed(e.to_string()))
}

/// How an activation ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Joined,
    /// The password was refused: it is asked again.
    WrongPassword,
    /// Deactivated for another reason (`NMActiveConnectionStateReason`).
    Failed(u32),
    /// Still not joined after `ACTIVATION_LIMIT`.
    TimedOut,
}

/// How a state of an activation and its reason end it, if they do.
pub fn ending(state: u32, reason: u32) -> Option<Outcome> {
    match (state, reason) {
        (ACTIVATED, _) => Some(Outcome::Joined),
        (DEACTIVATED, NO_SECRETS | LOGIN_FAILED) => Some(Outcome::WrongPassword),
        (DEACTIVATED, reason) => Some(Outcome::Failed(reason)),
        _ => None,
    }
}

/// Follows the activation `active` to its end (`StateChanged` of
/// `org.freedesktop.NetworkManager.Connection.Active`), `limit` at most. An activation gone
/// before its state was read failed.
pub async fn outcome(bus: &Connection, active: &str, limit: Duration) -> Result<Outcome> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(SERVICE)?
        .path(active)?
        .interface(ACTIVE)?
        .member("StateChanged")?
        .build();
    // Listened to before the state is read: no change is lost in between.
    let mut changes = zbus::MessageStream::for_match_rule(rule, bus, None).await?;
    match get::<u32>(bus, SERVICE, active, ACTIVE, "State").await {
        Ok(state) => {
            if let Some(end) = ending(state, 0) {
                return Ok(end);
            }
        }
        Err(problem) => {
            tracing::debug!(%problem, "the activation is gone");
            return Ok(Outcome::Failed(0));
        }
    }
    let ended = async {
        while let Some(message) = changes.next().await {
            let Ok(message) = message else { continue };
            let Ok((state, reason)) = message.body().deserialize::<(u32, u32)>() else {
                continue;
            };
            if let Some(end) = ending(state, reason) {
                return end;
            }
        }
        Outcome::Failed(0)
    };
    // A timer of zbus's own runtime (async-io): no thread, no interface toolkit.
    let timer = async {
        async_io::Timer::after(limit).await;
        Outcome::TimedOut
    };
    Ok(futures_lite::future::or(ended, timer).await)
}

/// Joins `network` and follows the activation to its end. A connection created for it that
/// fails is deleted: NetworkManager never keeps a wrong password.
pub async fn join(
    bus: &Connection,
    device: &str,
    network: &Network,
    password: Option<&str>,
) -> Result<Outcome> {
    let attempt = connect(bus, device, network, password).await?;
    let end = follow(bus, &attempt).await?;
    if attempt.created.is_some() && network.security == Security::Open && network.path != ANY_POINT
    {
        return open_again(bus, device, &network.ssid, &network.path, end).await;
    }
    Ok(end)
}

/// After a new open connection through `point` ended with `end`: when it failed and the access
/// point is in OWE transition mode, the network joined again plain open (`plain_open`), else
/// `end`.
async fn open_again(
    bus: &Connection,
    device: &str,
    ssid: &str,
    point: &str,
    end: Outcome,
) -> Result<Outcome> {
    if !matches!(end, Outcome::Failed(_)) {
        return Ok(end);
    }
    let flags = get::<u32>(bus, SERVICE, point, ACCESS_POINT, "Flags").await;
    let rsn = get::<u32>(bus, SERVICE, point, ACCESS_POINT, "RsnFlags").await;
    let (Ok(flags), Ok(rsn)) = (flags, rsn) else {
        return Ok(end);
    };
    if !owe_transition(flags, rsn) {
        return Ok(end);
    }
    tracing::info!("OWE failed on an access point in transition mode: joined plain open");
    plain_open(bus, device, ssid, point).await
}

/// Joins the network `ssid` through `point` with a connection without security, as given:
/// `AddAndActivateConnection` would complete it to OWE again. NetworkManager accepts it on an
/// access point that says only `KEY_MGMT_OWE_TM`.
async fn plain_open(bus: &Connection, device: &str, ssid: &str, point: &str) -> Result<Outcome> {
    let settings = connection(ssid, false, &Credentials::None)?;
    let reply = bus
        .call_method(
            Some(SERVICE),
            SETTINGS_PATH,
            Some(SETTINGS),
            "AddConnection",
            &(settings,),
        )
        .await?;
    let created: OwnedObjectPath = reply.body().deserialize()?;
    let activated = bus
        .call_method(
            Some(SERVICE),
            PATH,
            Some(MANAGER),
            "ActivateConnection",
            &(&created, &object(device)?, &object(point)?),
        )
        .await;
    let active: OwnedObjectPath = match activated {
        Ok(reply) => reply.body().deserialize()?,
        Err(error) => {
            if let Err(problem) = delete(bus, &created).await {
                tracing::warn!(%problem, "cannot delete the connection that failed");
            }
            return Err(error.into());
        }
    };
    let attempt = Attempt {
        active,
        created: Some(created),
    };
    follow(bus, &attempt).await
}

/// Follows `attempt` to its end, `ACTIVATION_LIMIT` at most, and deletes the connection it
/// created when it fails.
async fn follow(bus: &Connection, attempt: &Attempt) -> Result<Outcome> {
    let end = outcome(bus, attempt.active.as_str(), ACTIVATION_LIMIT).await?;
    if let (Outcome::WrongPassword | Outcome::Failed(_), Some(created)) = (end, &attempt.created)
        && let Err(problem) = delete(bus, created).await
    {
        tracing::warn!(%problem, "cannot delete the connection that failed");
    }
    Ok(end)
}

/// The settings of a new connection to `network`.
pub type Settings<'a> = HashMap<&'static str, HashMap<&'static str, Value<'a>>>;

/// The settings of a new connection to `network`, with `password` when it is protected.
pub fn new_connection<'a>(network: &'a Network, password: Option<&'a str>) -> Result<Settings<'a>> {
    let mut settings = HashMap::from([
        (
            "connection",
            HashMap::from([
                ("type", Value::from("802-11-wireless")),
                ("id", Value::from(network.ssid.as_str())),
            ]),
        ),
        (
            "802-11-wireless",
            HashMap::from([
                ("ssid", Value::from(network.ssid.as_bytes())),
                ("mode", Value::from("infrastructure")),
            ]),
        ),
    ]);
    if network.ssid.is_empty() || network.ssid.len() > MAX_SSID {
        return Err(Problem::Failed(String::from(
            "a network name has 1 to 32 bytes",
        )));
    }
    if network.path == ANY_POINT
        && let Some(wireless) = settings.get_mut("802-11-wireless")
    {
        wireless.insert("hidden", Value::from(true));
    }
    let management = match network.security {
        Security::Open => return Ok(settings),
        Security::Psk => "wpa-psk",
        Security::Sae => "sae",
        Security::Other => {
            return Err(Problem::Failed(String::from(
                "this network is joined from the settings only",
            )));
        }
    };
    let password = password
        .filter(|p| !p.is_empty())
        .ok_or_else(|| Problem::Failed(String::from("a protected network needs a password")))?;
    settings.insert(
        "802-11-wireless-security",
        HashMap::from([
            ("key-mgmt", Value::from(management)),
            ("psk", Value::from(password)),
        ]),
    );
    Ok(settings)
}

/// What a network asks to be joined, beyond its name (lot D-26n, Control Room).
#[derive(Clone, PartialEq, Eq)]
pub enum Credentials {
    /// Open: nothing.
    None,
    /// WPA, WPA2 or WPA3 with a password.
    Password(String),
    /// WEP, with its key.
    Wep(String),
    /// WPA2 or WPA3 Enterprise (802.1X): an identity and its password, the inner method, and
    /// the domain the server's certificate must name (eduroam asks for one).
    Enterprise {
        method: Eap,
        identity: String,
        password: String,
        domain: Option<String>,
    },
}

// The secrets never go to the log.
impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::None => "None",
            Self::Password(_) => "Password(…)",
            Self::Wep(_) => "Wep(…)",
            Self::Enterprise { .. } => "Enterprise(…)",
        })
    }
}

/// The outer method of an enterprise network, both with MSCHAPv2 inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eap {
    Peap,
    Ttls,
}

/// The longest identity, password or domain taken (the name: `MAX_SSID`), so that nothing
/// unbounded goes to the bus.
pub const MAX_FIELD: usize = 256;

/// The settings of a new connection to the network `ssid` with `credentials`; `hidden`: the
/// network does not say its name, the device asks for it.
pub fn connection<'a>(
    ssid: &'a str,
    hidden: bool,
    credentials: &'a Credentials,
) -> Result<Settings<'a>> {
    let bad = |what: &str| Err(Problem::Failed(format!("{what} is empty or too long")));
    if ssid.is_empty() || ssid.len() > MAX_SSID {
        return bad("the network's name");
    }
    let too_long = |text: &str| text.is_empty() || text.len() > MAX_FIELD;
    let mut settings = HashMap::from([
        (
            "connection",
            HashMap::from([
                ("type", Value::from("802-11-wireless")),
                ("id", Value::from(ssid)),
            ]),
        ),
        (
            "802-11-wireless",
            HashMap::from([
                ("ssid", Value::from(ssid.as_bytes())),
                ("mode", Value::from("infrastructure")),
                ("hidden", Value::from(hidden)),
            ]),
        ),
    ]);
    let security = match credentials {
        Credentials::None => return Ok(settings),
        Credentials::Password(password) if too_long(password) => return bad("the password"),
        Credentials::Password(password) => HashMap::from([
            ("key-mgmt", Value::from("wpa-psk")),
            ("psk", Value::from(password.as_str())),
        ]),
        Credentials::Wep(key) if too_long(key) => return bad("the key"),
        Credentials::Wep(key) => HashMap::from([
            ("key-mgmt", Value::from("none")),
            ("auth-alg", Value::from("open")),
            ("wep-key0", Value::from(key.as_str())),
            // A passphrase, hashed to the key by NetworkManager; 1 is a key in hexadecimal.
            (
                "wep-key-type",
                Value::from(if is_hex_key(key) { 1u32 } else { 2u32 }),
            ),
        ]),
        Credentials::Enterprise {
            method,
            identity,
            password,
            domain,
        } => {
            if too_long(identity) || too_long(password) {
                return bad("the identity or the password");
            }
            let eap = match method {
                Eap::Peap => "peap",
                Eap::Ttls => "ttls",
            };
            let mut dot1x = HashMap::from([
                ("eap", Value::from(vec![eap])),
                ("identity", Value::from(identity.as_str())),
                ("password", Value::from(password.as_str())),
                ("phase2-auth", Value::from("mschapv2")),
            ]);
            if let Some(domain) = domain.as_deref().filter(|d| !d.is_empty()) {
                if domain.len() > MAX_FIELD {
                    return bad("the domain");
                }
                dot1x.insert("domain-suffix-match", Value::from(domain));
            }
            settings.insert("802-1x", dot1x);
            HashMap::from([("key-mgmt", Value::from("wpa-eap"))])
        }
    };
    settings.insert("802-11-wireless-security", security);
    Ok(settings)
}

/// A WEP key given in hexadecimal: 10 or 26 digits.
fn is_hex_key(key: &str) -> bool {
    matches!(key.len(), 10 | 26) && key.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Joins the network `ssid` with `credentials`, on `device`: through `point` (an access point
/// of the scan) or, for a hidden network, by its name (lot D-26n, Control Room). NetworkManager
/// keeps the connection, its secrets readable by root only, and asks polkit; the activation is
/// followed to its end as `join` does, and the connection deleted when it fails.
pub async fn join_with(
    bus: &Connection,
    device: &str,
    ssid: &str,
    point: Option<&str>,
    credentials: &Credentials,
) -> Result<Outcome> {
    let settings = connection(ssid, point.is_none(), credentials)?;
    let device = object(device)?;
    let point = object(point.unwrap_or(ANY_POINT))?;
    let reply = bus
        .call_method(
            Some(SERVICE),
            PATH,
            Some(MANAGER),
            "AddAndActivateConnection",
            &(settings, &device, &point),
        )
        .await?;
    let (created, active): (OwnedObjectPath, OwnedObjectPath) = reply.body().deserialize()?;
    let attempt = Attempt {
        active,
        created: Some(created),
    };
    let end = follow(bus, &attempt).await?;
    match (credentials, point) {
        (Credentials::None, point) if point.as_str() != ANY_POINT => {
            open_again(bus, device.as_str(), ssid, point.as_str(), end).await
        }
        _ => Ok(end),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_security_of_a_network_comes_from_its_flags() {
        assert_eq!(security(0, 0, 0), Security::Open);
        assert_eq!(security(PRIVACY, 0, KEY_PSK), Security::Psk);
        assert_eq!(security(PRIVACY, KEY_PSK, 0), Security::Psk);
        assert_eq!(security(PRIVACY, 0, KEY_SAE), Security::Sae);
        assert_eq!(security(PRIVACY, 0, KEY_SAE | KEY_PSK), Security::Psk);
        assert_eq!(security(PRIVACY, 0, KEY_8021X), Security::Other);
        assert_eq!(security(PRIVACY, 0, 0), Security::Other);
    }

    fn around(ssid: &str, strength: u8, saved: bool, active: bool) -> Network {
        Network {
            ssid: ssid.to_owned(),
            strength,
            security: Security::Psk,
            active,
            saved,
            path: format!("/ap/{ssid}"),
        }
    }

    #[test]
    fn the_one_in_use_comes_first_then_the_saved_ones_then_the_others_by_signal() {
        let wifi = Wifi {
            enabled: true,
            hardware_off: false,
            device: None,
            networks: arranged(vec![
                around("Gare", 90, false, false),
                around("Bureau", 20, true, false),
                around("Maison", 40, true, true),
                around("Voisin", 60, false, false),
                around("Atelier", 70, true, false),
            ]),
        };
        let names = |networks: Vec<&Network>| -> Vec<String> {
            networks.into_iter().map(|n| n.ssid.clone()).collect()
        };
        assert_eq!(
            names(wifi.networks.iter().collect()),
            ["Maison", "Atelier", "Bureau", "Gare", "Voisin"]
        );
        assert_eq!(wifi.connected().map(|n| n.ssid.as_str()), Some("Maison"));
        // The one in use is in neither list: it has its own line above them.
        assert_eq!(names(wifi.known().collect()), ["Atelier", "Bureau"]);
        assert_eq!(names(wifi.others().collect()), ["Gare", "Voisin"]);
    }

    #[test]
    fn a_saved_network_around_is_never_the_one_cut_from_a_long_list() {
        // Twenty strangers stronger than the two saved networks.
        let mut found: Vec<Network> = (0..20)
            .map(|i| around(&format!("Inconnu {i:02}"), 80 - i, false, false))
            .collect();
        found.push(around("Maison", 5, true, false));
        found.push(around("Bureau", 3, true, false));
        let shown = arranged(found);
        assert_eq!(shown.len(), MAX_NETWORKS);
        assert_eq!(shown[0].ssid, "Maison");
        assert_eq!(shown[1].ssid, "Bureau");
        // The strangers kept are the strongest.
        assert_eq!(shown[2].ssid, "Inconnu 00");
        assert_eq!(shown[MAX_NETWORKS - 1].ssid, "Inconnu 09");
        // More saved networks around than the list is long: all of them stay.
        let many: Vec<Network> = (0..MAX_NETWORKS as u8 + 3)
            .map(|i| around(&format!("Connu {i:02}"), 50, true, false))
            .chain([around("Gare", 99, false, false)])
            .collect();
        let shown = arranged(many);
        assert_eq!(shown.len(), MAX_NETWORKS + 3);
        assert!(shown.iter().all(|n| n.saved));
    }

    /// The ciphers of `NM80211ApSecurityFlags`: pairwise and group CCMP, TKIP, WEP 40 and 104.
    const CCMP: u32 = 0x8 | 0x80;
    const TKIP: u32 = 0x4 | 0x40;
    const WEP: u32 = 0x1 | 0x2 | 0x10 | 0x20;

    #[test]
    fn the_flags_of_real_access_points_give_their_security() {
        // A hotspot with a captive portal in Enhanced Open (OWE): no password, though it says
        // PRIVACY. It was « Entreprise ou WEP » (lot Q-282).
        assert_eq!(security(PRIVACY, 0, KEY_OWE | CCMP), Security::Open);
        // The open access point of OWE transition mode, and its hidden OWE twin.
        assert_eq!(security(0, 0, KEY_OWE_TM), Security::Open);
        assert_eq!(
            security(PRIVACY, 0, KEY_OWE | KEY_OWE_TM | CCMP),
            Security::Open
        );
        assert!(owe_transition(0, KEY_OWE_TM));
        assert!(!owe_transition(PRIVACY, KEY_OWE | CCMP));
        assert!(!owe_transition(0, 0));
        // A plain open hotspot.
        assert_eq!(security(0, 0, 0), Security::Open);
        // WPA2 at home, WPA/WPA2 mixed, WPA3 transition (SAE and PSK), WPA3 only.
        assert_eq!(security(PRIVACY, 0, KEY_PSK | CCMP), Security::Psk);
        assert_eq!(
            security(PRIVACY, KEY_PSK | TKIP, KEY_PSK | CCMP | TKIP),
            Security::Psk
        );
        assert_eq!(
            security(PRIVACY, 0, KEY_PSK | KEY_SAE | CCMP),
            Security::Psk
        );
        assert_eq!(security(PRIVACY, 0, KEY_SAE | CCMP), Security::Sae);
        // eduroam (WPA2 Enterprise), WPA3 Enterprise 192 bits, WEP.
        assert_eq!(security(PRIVACY, 0, KEY_8021X | CCMP), Security::Other);
        assert_eq!(
            security(PRIVACY, 0, KEY_SUITE_B_192 | CCMP),
            Security::Other
        );
        assert_eq!(security(PRIVACY, WEP, 0), Security::Other);
        // Ciphers alone ask nothing of the user: only the key management does.
        assert_eq!(security(0, 0, CCMP), Security::Open);
    }

    #[test]
    fn a_portal_opens_a_plain_http_page() {
        let check = "http://ping.archlinux.org/nm-check.txt";
        assert_eq!(portal_page(check), check);
        assert_eq!(
            portal_page(" http://nmcheck.gnome.org/check_network_status.txt "),
            "http://nmcheck.gnome.org/check_network_status.txt"
        );
        // A portal cannot answer https; nothing else than the web, nothing odd.
        for odd in [
            "",
            "https://ping.archlinux.org/nm-check.txt",
            "file:///etc/passwd",
            "http://",
            "http://a b",
            "javascript:alert(1)",
        ] {
            assert_eq!(portal_page(odd), PORTAL_PAGE, "{odd}");
        }
        assert_eq!(
            portal_page(&format!("http://{}", "a".repeat(MAX_URI))),
            PORTAL_PAGE
        );
        assert_eq!(shown_name("CESI_HotSpot"), "CESI_HotSpot");
        assert_eq!(shown_name("Caf\u{e9}\n\u{1b}[31m"), "Caf\u{e9}[31m");
        assert_eq!(shown_name(&"x".repeat(100)).len(), MAX_NAME);
    }

    #[test]
    fn a_protected_network_needs_its_password() {
        let network = |security| Network {
            ssid: String::from("Maison"),
            strength: 70,
            security,
            active: false,
            saved: false,
            path: String::from("/ap/1"),
        };
        let open = network(Security::Open);
        let settings = new_connection(&open, None).unwrap();
        assert!(!settings.contains_key("802-11-wireless-security"));
        let psk = network(Security::Psk);
        assert!(new_connection(&psk, None).is_err());
        assert!(new_connection(&psk, Some("")).is_err());
        let settings = new_connection(&psk, Some("secret")).unwrap();
        let security = &settings["802-11-wireless-security"];
        assert_eq!(security["key-mgmt"], Value::from("wpa-psk"));
        assert!(new_connection(&network(Security::Other), Some("x")).is_err());
        // A hidden network is asked by its name; a name too long is refused.
        let hidden = Network::hidden("Cachette", Security::Open);
        let settings = new_connection(&hidden, None).unwrap();
        assert_eq!(settings["802-11-wireless"]["hidden"], Value::from(true));
        assert!(!new_connection(&open, None).unwrap()["802-11-wireless"].contains_key("hidden"));
        let long = Network::hidden(&"x".repeat(33), Security::Open);
        assert!(new_connection(&long, None).is_err());
    }

    #[test]
    fn an_activation_ends_joined_refused_or_failed() {
        assert_eq!(ending(1, 0), None);
        assert_eq!(ending(ACTIVATED, 0), Some(Outcome::Joined));
        assert_eq!(
            ending(DEACTIVATED, NO_SECRETS),
            Some(Outcome::WrongPassword)
        );
        assert_eq!(
            ending(DEACTIVATED, LOGIN_FAILED),
            Some(Outcome::WrongPassword)
        );
        assert_eq!(ending(DEACTIVATED, 6), Some(Outcome::Failed(6)));
    }

    #[test]
    fn every_kind_of_network_gets_its_settings() {
        let none = Credentials::None;
        let hidden = connection("Cachée", true, &none).unwrap();
        assert_eq!(hidden["802-11-wireless"]["hidden"], Value::from(true));
        assert!(!hidden.contains_key("802-11-wireless-security"));
        let wep = Credentials::Wep(String::from("0123456789"));
        let settings = connection("Vieux", false, &wep).unwrap();
        let security = &settings["802-11-wireless-security"];
        assert_eq!(security["key-mgmt"], Value::from("none"));
        assert_eq!(security["wep-key-type"], Value::from(1u32));
        let eduroam = Credentials::Enterprise {
            method: Eap::Peap,
            identity: String::from("moi@universite.fr"),
            password: String::from("secret"),
            domain: Some(String::from("universite.fr")),
        };
        let settings = connection("eduroam", false, &eduroam).unwrap();
        assert_eq!(
            settings["802-11-wireless-security"]["key-mgmt"],
            Value::from("wpa-eap")
        );
        let dot1x = &settings["802-1x"];
        assert_eq!(dot1x["phase2-auth"], Value::from("mschapv2"));
        assert_eq!(dot1x["domain-suffix-match"], Value::from("universite.fr"));
        // Bounded, and never in the log.
        assert!(connection(&"x".repeat(33), false, &none).is_err());
        assert!(connection("", false, &none).is_err());
        let long = Credentials::Password("p".repeat(MAX_FIELD + 1));
        assert!(connection("Maison", false, &long).is_err());
        assert!(!format!("{eduroam:?}").contains("secret"));
    }
}
