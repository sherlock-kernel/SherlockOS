//! Bluetooth through BlueZ on the system bus: the adapter and whether it is powered, its
//! devices (paired, and found by a scan), connecting, disconnecting, pairing with an agent that
//! asks the user, and forgetting a device. Shared by the quick settings of the bar and
//! Control Room's Bluetooth page (lot D-26o): every call takes the connection it goes through,
//! a system bus with a time limit on its calls, from a task off the interface thread.
//!
//! Lot Q-284: the beacons a scan hears (Apple's « Find My » and Continuity advertisements, LE
//! devices that offer nothing to connect to, or that are not in pairing mode) are counted, not
//! offered to pair; and a failed action says why (`Trouble`): the device does not answer, it
//! refused, something is already under way, no profile to use, or BlueZ itself is gone.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures::channel::{mpsc, oneshot};
use futures::stream::{self, BoxStream};
use futures::{FutureExt, StreamExt};
use zbus::Connection;
use zbus::message::Header;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::bus::{ACTION_TIMEOUT, READ_TIMEOUT, set};
use crate::{Problem, Result};

pub const SERVICE: &str = "org.bluez";
/// Where BlueZ's adapters and devices live.
pub const PATH: &str = "/org/bluez";
pub const ADAPTER: &str = "org.bluez.Adapter1";
pub const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const AGENT_MANAGER: &str = "org.bluez.AgentManager1";
/// Where the program that pairs a device serves its agent, only while it pairs: the bar or
/// Control Room, each on its own connection.
pub const AGENT_PATH: &str = "/org/sherlockos/agent";
/// What the agent can do: show a code, ask for a yes or a no.
const CAPABILITY: &str = "KeyboardDisplay";
/// Devices found by a scan listed at most, besides the paired ones.
pub const MAX_FOUND: usize = 12;
/// Apple's company identifier in `ManufacturerData` (Bluetooth SIG assigned numbers).
pub const APPLE: u16 = 0x004C;
/// The first byte of Apple's data, the kind of its message, that BlueZ shows on devices a scan
/// hears: Proximity Pairing (0x07) is AirPods' case being opened, the rest are Continuity's
/// (AirDrop, Handoff, Nearby, « Find My » 0x12…). None of them is a device to pair from here:
/// AirPods pair as a classic device, with a class and a name, once in pairing mode.
const APPLE_BEACONS: [u8; 12] = [
    0x02, 0x05, 0x07, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x12,
];
/// The marker of an action a device left unanswered, BlueZ still answering: `Trouble::NoAnswer`.
const NO_ANSWER: &str = "org.sherlockos.Bluetooth.NoAnswer";

/// What a device is: from its BlueZ `Icon` (a freedesktop icon name), refined by its class, its
/// appearance and Apple's product (`Kind::refined`, lot PH-04b), for the icon of its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Earbuds,
    Headphones,
    Headset,
    Speaker,
    Mouse,
    Keyboard,
    Phone,
    Tablet,
    Watch,
    Computer,
    Gamepad,
    Pen,
    Other,
}

/// AirPods by their product in Apple's Device ID (`Modalias` `bluetooth:v004Cp<product>…`), as
/// LibrePods lists them: AirPods 1 to 4, Pro 1 to 3. AirPods Max (`0x200A`, `0x201F`) are
/// headphones.
const AIRPODS: [u16; 9] = [
    0x2002, 0x200F, 0x2013, 0x2019, 0x201B, 0x200E, 0x2014, 0x2024, 0x2027,
];

impl Kind {
    /// From BlueZ's `Icon` alone. BlueZ names a speaker `audio-card`, as any sound device that
    /// is no headset nor headphones.
    pub fn of(icon: &str) -> Self {
        match icon {
            "audio-headset" => Self::Headset,
            "audio-headphones" => Self::Headphones,
            "audio-card" | "multimedia-player" => Self::Speaker,
            "input-mouse" => Self::Mouse,
            "input-tablet" => Self::Pen,
            "input-keyboard" => Self::Keyboard,
            "phone" => Self::Phone,
            "computer" => Self::Computer,
            "input-gaming" => Self::Gamepad,
            _ => Self::Other,
        }
    }

    /// Sound goes to it: earbuds, headphones, a headset or a speaker.
    pub fn is_audio(self) -> bool {
        matches!(
            self,
            Self::Earbuds | Self::Headphones | Self::Headset | Self::Speaker
        )
    }

    /// The kind BlueZ's `Icon` gives, made precise where BlueZ is vague: AirPods by Apple's
    /// product are earbuds; an LE appearance of earbuds, headphones, a headset, a speaker or a
    /// watch (Bluetooth SIG's assigned numbers, categories `0x025`, `0x021` and `0x003`); a
    /// classic class of a loudspeaker or a wristwatch, which BlueZ gives no icon of.
    pub fn refined(self, class: Option<u32>, appearance: Option<u16>, modalias: &str) -> Self {
        if apple_product(modalias).is_some_and(|product| AIRPODS.contains(&product)) {
            return Self::Earbuds;
        }
        if let Some(appearance) = appearance {
            match (appearance >> 6, appearance & 0x3F) {
                (0x025, 0x01) => return Self::Earbuds,
                (0x025, 0x02) => return Self::Headset,
                (0x025, 0x03 | 0x04) => return Self::Headphones,
                (0x021, _) => return Self::Speaker,
                (0x003, _) => return Self::Watch,
                _ => {}
            }
        }
        if let Some(class) = class {
            let (major, minor) = ((class >> 8) & 0x1F, (class >> 2) & 0x3F);
            match (major, minor) {
                (0x04, 0x05) => return Self::Speaker,
                (0x07, 0x01) => return Self::Watch,
                _ => {}
            }
        }
        self
    }
}

/// The product of Apple's Device ID, `bluetooth:v004Cp2027d0B21` giving `0x2027`.
fn apple_product(modalias: &str) -> Option<u16> {
    let rest = modalias.to_ascii_lowercase();
    let rest = rest.strip_prefix("bluetooth:v004cp")?;
    u16::from_str_radix(rest.get(..4)?, 16).ok()
}

/// The kind of a BlueZ device from its properties (`Kind::refined`).
pub fn kind_of(properties: &HashMap<String, OwnedValue>) -> Kind {
    let icon: Option<String> = property(properties, "Icon");
    let modalias: Option<String> = property(properties, "Modalias");
    Kind::of(icon.as_deref().unwrap_or_default()).refined(
        property(properties, "Class"),
        property(properties, "Appearance"),
        modalias.as_deref().unwrap_or_default(),
    )
}

/// A device of the adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub path: String,
    pub name: String,
    pub kind: Kind,
    pub paired: bool,
    pub connected: bool,
    /// Its battery, 0 to 100, when it says (`org.bluez.Battery1`).
    pub battery: Option<u8>,
    /// Made by Apple, by its own word: Apple's identifier in its advertisement or its Device ID
    /// (`Modalias` `bluetooth:v004C…`). Only then do the texts name AirPods.
    pub apple: bool,
}

/// What a scan heard and left out of the list: beacons, not devices to pair.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Beacons {
    pub count: usize,
    /// One of them is Apple's (« Find My », AirPods' case, an iPhone near): AirPods to pair must
    /// be put in pairing mode, they are not this beacon.
    pub apple: bool,
}

/// The first Bluetooth adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bluetooth {
    pub adapter: String,
    pub powered: bool,
    /// Devices connected through it.
    pub connected: usize,
    /// The paired devices, connected ones first, then the named ones a scan found.
    pub devices: Vec<Device>,
    /// The beacons left out of `devices`.
    pub beacons: Beacons,
}

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;
type Objects = HashMap<OwnedObjectPath, Interfaces>;

fn property<T: TryFrom<OwnedValue>>(
    properties: &HashMap<String, OwnedValue>,
    name: &str,
) -> Option<T> {
    properties
        .get(name)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| T::try_from(v).ok())
}

/// A boolean property, false when it is missing.
fn flag(properties: &HashMap<String, OwnedValue>, name: &str) -> bool {
    property(properties, name).unwrap_or(false)
}

/// The data of `ManufacturerData` (`a{qv}`, each value `ay`), by company.
fn manufacturer_data(properties: &HashMap<String, OwnedValue>) -> Vec<(u16, Vec<u8>)> {
    let Some(Value::Dict(dict)) = properties.get("ManufacturerData").map(|v| &**v) else {
        return Vec::new();
    };
    dict.iter()
        .filter_map(|(company, data)| {
            let Value::U16(company) = company else {
                return None;
            };
            let data = match data {
                Value::Value(inner) => &**inner,
                other => other,
            };
            let Value::Array(bytes) = data else {
                return None;
            };
            let bytes = bytes
                .iter()
                .filter_map(|b| match b {
                    Value::U8(b) => Some(*b),
                    _ => None,
                })
                .collect();
            Some((*company, bytes))
        })
        .collect()
}

/// Made by Apple, by its advertisement or its Device ID.
fn by_apple(properties: &HashMap<String, OwnedValue>) -> bool {
    let modalias: Option<String> = property(properties, "Modalias");
    manufacturer_data(properties)
        .iter()
        .any(|(company, _)| *company == APPLE)
        || modalias.is_some_and(|m| m.to_ascii_lowercase().starts_with("bluetooth:v004c"))
}

/// What a device found by a scan is, from what BlueZ knows of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heard {
    /// A device to offer: paired, or one that can be paired.
    Device,
    /// A beacon: `true` when it is Apple's.
    Beacon(bool),
}

/// Whether a device is a beacon, on facts BlueZ gives (lot Q-284). A device paired, trusted or
/// connected never is; nor is one a classic inquiry heard (it has a `Class`). Without one, a
/// beacon is: Apple's advertisement of one of its kinds (`APPLE_BEACONS`) from an address that
/// is random or with « Find My »; an LE device whose flags say it is not discoverable (not in
/// pairing mode); without flags, an LE device from a random address that offers nothing (no
/// service, no appearance). BlueZ does not expose whether an advertisement is connectable.
fn heard(properties: &HashMap<String, OwnedValue>) -> Heard {
    let known = ["Paired", "Trusted", "Connected", "Bonded"]
        .iter()
        .any(|name| flag(properties, name));
    if known || properties.contains_key("Class") {
        return Heard::Device;
    }
    let random = property::<String>(properties, "AddressType").as_deref() == Some("random");
    let apple = manufacturer_data(properties)
        .into_iter()
        .filter(|(company, _)| *company == APPLE)
        .filter_map(|(_, data)| data.first().copied())
        .any(|kind| APPLE_BEACONS.contains(&kind) && (random || kind == 0x12));
    if apple {
        return Heard::Beacon(true);
    }
    // LE flags: bit 0 limited, bit 1 general discoverable mode, that is in pairing mode.
    let flags: Option<Vec<u8>> = property(properties, "AdvertisingFlags");
    match flags.as_deref().and_then(<[u8]>::first) {
        Some(flags) if flags & 0x03 != 0 => return Heard::Device,
        Some(_) => return Heard::Beacon(by_apple(properties)),
        None => {}
    }
    let uuids: Vec<String> = property(properties, "UUIDs").unwrap_or_default();
    let offers = !uuids.is_empty() || properties.contains_key("Appearance");
    if random && !offers {
        Heard::Beacon(false)
    } else {
        Heard::Device
    }
}

/// A device of the objects, if it has a name to show: a device found without one would only
/// show its address.
fn device(path: &str, interfaces: &Interfaces) -> Option<Device> {
    let properties = interfaces.get(DEVICE)?;
    let paired = flag(properties, "Paired");
    let named: Option<String> = property(properties, "Name");
    let alias: Option<String> = property(properties, "Alias");
    // The alias is the name unless the user renamed the device (`rename`); without a name of
    // its own, BlueZ makes it of the address.
    let name = match (named, alias) {
        (Some(_), Some(alias)) if !alias.is_empty() => alias,
        (Some(name), _) => name,
        (None, Some(alias)) if paired => alias,
        (None, _) => return None,
    };
    let battery = interfaces
        .get(BATTERY)
        .and_then(|b| property::<u8>(b, "Percentage"))
        .map(|p| p.min(100));
    Some(Device {
        path: path.to_owned(),
        // Chosen by whoever owns the device, near: cleaned before it is shown.
        name: crate::names::shown(&name),
        kind: kind_of(properties),
        paired,
        connected: flag(properties, "Connected"),
        battery,
        apple: by_apple(properties),
    })
}

/// Reads the first adapter and its devices; `Problem::Absent` without one.
pub async fn read(bus: &Connection) -> Result<Bluetooth> {
    listed(&objects(bus).await?, |_| true)
}

/// The first adapter and the controllers a scan found around it, not paired yet (lot J-52b):
/// what the game mode offers to pair. `Problem::Absent` without an adapter.
pub async fn controllers_found(bus: &Connection) -> Result<Bluetooth> {
    listed(&objects(bus).await?, |d| {
        d.kind == Kind::Gamepad && !d.paired
    })
}

/// Makes every adapter pairable (`Pairable` on) where it is not; returns those it changed.
///
/// BlueZ leaves an adapter not pairable without `AlwaysPairable` in its `main.conf` (off by
/// default), and nothing of the session turned it on: an iPhone's LE bonding, which ANCS needs,
/// and a device that pairs back (a headset, a keyboard) were refused. As GNOME and KDE, the
/// adapter is pairable while the session's agent is there to ask the user
/// (`bluetooth_agent::serve`), and for a pairing or Phone Link's notifications.
pub async fn pairable(bus: &Connection) -> Result<Vec<String>> {
    let mut changed = Vec::new();
    for (path, interfaces) in objects(bus).await? {
        let Some(adapter) = interfaces.get(ADAPTER) else {
            continue;
        };
        if flag(adapter, "Pairable") {
            continue;
        }
        set(
            bus,
            SERVICE,
            path.as_str(),
            ADAPTER,
            "Pairable",
            Value::from(true),
        )
        .await?;
        changed.push(path.to_string());
    }
    Ok(changed)
}

async fn objects(bus: &Connection) -> Result<Objects> {
    let reply = bus
        .call_method(
            Some(SERVICE),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await?;
    Ok(reply.body().deserialize()?)
}

/// The first adapter of `objects` and its devices that `keep` keeps: the paired ones, connected
/// first, then at most `MAX_FOUND` found by a scan, by name.
fn listed(objects: &Objects, keep: impl Fn(&Device) -> bool) -> Result<Bluetooth> {
    let mut adapters: Vec<(&str, bool)> = objects
        .iter()
        .filter_map(|(path, interfaces)| {
            interfaces
                .get(ADAPTER)
                .map(|adapter| (path.as_str(), flag(adapter, "Powered")))
        })
        .collect();
    // The same adapter every time: the first by path (hci0).
    adapters.sort();
    let Some((adapter, powered)) = adapters.first().copied() else {
        return Err(Problem::Absent(String::from("no Bluetooth adapter")));
    };
    let prefix = format!("{adapter}/");
    let mut beacons = Beacons::default();
    let mut devices: Vec<Device> = Vec::new();
    for (path, interfaces) in objects {
        if !path.as_str().starts_with(&prefix) {
            continue;
        }
        if let Some(Heard::Beacon(apple)) = interfaces.get(DEVICE).map(heard) {
            beacons.count += 1;
            beacons.apple |= apple;
            continue;
        }
        if let Some(device) = device(path.as_str(), interfaces).filter(|d| keep(d)) {
            devices.push(device);
        }
    }
    devices.sort_by(|a, b| {
        (b.paired, b.connected)
            .cmp(&(a.paired, a.connected))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let paired = devices.iter().filter(|d| d.paired).count();
    devices.truncate(paired + MAX_FOUND);
    Ok(Bluetooth {
        adapter: adapter.to_owned(),
        powered,
        connected: devices.iter().filter(|d| d.connected).count(),
        devices,
        beacons,
    })
}

/// Powers the adapter on or off.
pub async fn power(bus: &Connection, adapter: &str, on: bool) -> Result<()> {
    set(bus, SERVICE, adapter, ADAPTER, "Powered", Value::from(on)).await
}

async fn call(bus: &Connection, path: &str, interface: &str, method: &str) -> Result<()> {
    bus.call_method(Some(SERVICE), path, Some(interface), method, &())
        .await?;
    Ok(())
}

/// Looks for devices around (`on`), or stops looking.
///
/// A scan already running is not a failure: BlueZ keeps one discovery per client and answers
/// `InProgress` to a second `StartDiscovery` from the same connection, while another client
/// (the share agent looking for Quick Share and AirDrop, the bar) may scan at the same time.
/// Stopping a scan BlueZ no longer holds (the adapter went off, the connection was renewed)
/// is done too.
pub async fn discover(bus: &Connection, adapter: &str, on: bool) -> Result<()> {
    let method = if on {
        "StartDiscovery"
    } else {
        "StopDiscovery"
    };
    match call(bus, adapter, ADAPTER, method).await {
        Err(problem) if scan_as_asked(&problem, on) => Ok(()),
        done => done,
    }
}

/// Whether BlueZ's answer `problem` to `StartDiscovery` (`on`) or `StopDiscovery` means the
/// adapter already does what was asked.
fn scan_as_asked(problem: &Problem, on: bool) -> bool {
    let (name, detail) = bluez_error(problem);
    if on {
        name == "org.bluez.Error.InProgress" || name == "org.bluez.Error.Busy"
    } else {
        name == "org.bluez.Error.NotReady"
            || (name == "org.bluez.Error.Failed"
                && detail.to_ascii_lowercase().contains("no discovery started"))
    }
}

/// Connects a paired device: its profiles, audio through PipeWire's BlueZ plugin. Already
/// connected is done.
pub async fn connect(bus: &Connection, device: &str) -> Result<()> {
    match device_call(bus, device, "Connect", limit(bus)).await {
        Err(problem) if already_connected(&problem) => Ok(()),
        done => done,
    }
}

fn already_connected(problem: &Problem) -> bool {
    let (name, detail) = bluez_error(problem);
    name == "org.bluez.Error.AlreadyConnected" || detail.ends_with("connection-already-connected")
}

/// The time limit of `bus`, that of the actions without one.
fn limit(bus: &Connection) -> Duration {
    bus.method_timeout().unwrap_or(ACTION_TIMEOUT)
}

/// How long `Pair` may take: twice the limit of the connection (120 s on the bus of actions),
/// more than D-Bus's default 25 s. The device answers, then the user reads and confirms a code,
/// then BlueZ exchanges the keys.
fn pair_limit(bus: &Connection) -> Duration {
    limit(bus) * 2
}

/// Calls `method` of a device with a time limit of its own, `limit`, instead of the
/// connection's. Past it, BlueZ is asked whether it still answers: if it does, the device is
/// the one that did not (`Trouble::NoAnswer`); else BlueZ is gone (`Problem::Absent`).
async fn device_call(bus: &Connection, device: &str, method: &str, limit: Duration) -> Result<()> {
    let proxy = zbus::Proxy::new(bus, SERVICE, device, DEVICE).await?;
    let call = async {
        proxy
            .call_with_flags::<_, _, ()>(method, Default::default(), &())
            .await
            .map(|_| true)
    };
    let late = async {
        async_io::Timer::after(limit).await;
        Ok(false)
    };
    if futures_lite::future::or(call, late).await? {
        return Ok(());
    }
    if alive(bus).await {
        Err(Problem::Failed(format!(
            "{NO_ANSWER}: {method} unanswered after {} s",
            limit.as_secs_f32()
        )))
    } else {
        Err(Problem::Absent(format!(
            "BlueZ does not answer since {method}"
        )))
    }
}

/// BlueZ answers a ping within `READ_TIMEOUT`.
async fn alive(bus: &Connection) -> bool {
    let ping = async {
        bus.call_method(
            Some(SERVICE),
            "/",
            Some("org.freedesktop.DBus.Peer"),
            "Ping",
            &(),
        )
        .await
        .is_ok()
    };
    let late = async {
        async_io::Timer::after(READ_TIMEOUT).await;
        false
    };
    futures_lite::future::or(ping, late).await
}

/// Why a Bluetooth action failed, for the words the user reads (lot Q-284).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// The device did not answer: off, out of reach, or not in pairing mode.
    NoAnswer,
    /// The device refused the pairing, or the codes did not match.
    Rejected,
    /// The user, or the device, cancelled.
    Canceled,
    /// Another connection or pairing is under way.
    InProgress,
    /// No profile of the device can be used here: for audio, PipeWire's BlueZ plugin is not
    /// running, or the device offers nothing this computer knows.
    Unavailable,
    /// The device lost the keys of this computer: forget it, then pair it again.
    KeyMissing,
    /// The adapter is off or not ready.
    NotReady,
    /// The device left: BlueZ no longer knows it.
    Gone,
    /// polkit or D-Bus refused the action.
    NotAllowed,
    /// BlueZ is not on the bus, or does not answer.
    ServiceDown,
    Other,
}

/// The name of a D-Bus error in a problem's text (`org.bluez.Error.Failed: Page Timeout`), and
/// what follows it.
fn bluez_error(problem: &Problem) -> (&str, &str) {
    let text = match problem {
        Problem::Absent(text) | Problem::Refused(text) | Problem::Failed(text) => text.as_str(),
    };
    text.split_once(": ").unwrap_or((text, ""))
}

/// What went wrong, from BlueZ's error: its name, and for `Failed` the reason BlueZ gives since
/// 5.66 (`br-connection-page-timeout`, `le-connection-abort-by-local`…).
pub fn trouble(problem: &Problem) -> Trouble {
    let (name, detail) = bluez_error(problem);
    let detail = detail.to_ascii_lowercase();
    let reason = detail
        .strip_prefix("br-connection-")
        .or_else(|| detail.strip_prefix("le-connection-"));
    if let Some(reason) = reason {
        return match reason {
            "page-timeout" | "timeout" | "abort-by-local" | "aborted-by-local"
            | "aborted-by-remote" | "abort-by-remote" | "unknown" => Trouble::NoAnswer,
            "profile-unavailable" | "not-supported" | "sdp-search" => Trouble::Unavailable,
            "busy" | "concurrent-connection-limit" | "already-connected" => Trouble::InProgress,
            "adapter-not-powered" => Trouble::NotReady,
            "canceled" => Trouble::Canceled,
            "refused" => Trouble::Rejected,
            "key-missing" => Trouble::KeyMissing,
            _ => Trouble::Other,
        };
    }
    match name.strip_prefix("org.bluez.Error.") {
        Some("AuthenticationFailed" | "AuthenticationRejected" | "Rejected") => Trouble::Rejected,
        Some("AuthenticationCanceled" | "Canceled") => Trouble::Canceled,
        Some("AuthenticationTimeout" | "ConnectionAttemptFailed") => Trouble::NoAnswer,
        Some("InProgress" | "Busy" | "AlreadyExists" | "AlreadyConnected") => Trouble::InProgress,
        Some("NotAvailable" | "NotSupported" | "ProfileUnavailable") => Trouble::Unavailable,
        Some("NotReady" | "NotPowered") => Trouble::NotReady,
        Some("DoesNotExist") => Trouble::Gone,
        Some("NotAuthorized" | "NotPermitted") => Trouble::NotAllowed,
        Some("Failed") => {
            if ["page timeout", "host is down", "timed out", "timeout"]
                .iter()
                .any(|t| detail.contains(t))
            {
                Trouble::NoAnswer
            } else if ["protocol not available", "profile", "not supported"]
                .iter()
                .any(|t| detail.contains(t))
            {
                Trouble::Unavailable
            } else if detail.contains("in progress") || detail.contains("busy") {
                Trouble::InProgress
            } else {
                Trouble::Other
            }
        }
        _ if name == NO_ANSWER => Trouble::NoAnswer,
        _ if name == "org.freedesktop.DBus.Error.UnknownObject" => Trouble::Gone,
        _ => match problem {
            Problem::Refused(_) => Trouble::NotAllowed,
            Problem::Absent(_) => Trouble::ServiceDown,
            Problem::Failed(_) => Trouble::Other,
        },
    }
}

pub async fn disconnect(bus: &Connection, device: &str) -> Result<()> {
    call(bus, device, DEVICE, "Disconnect").await
}

/// Stops a pairing under way.
pub async fn cancel_pairing(bus: &Connection, device: &str) -> Result<()> {
    call(bus, device, DEVICE, "CancelPairing").await
}

/// Forgets a paired device: BlueZ removes it and its keys.
pub async fn forget(bus: &Connection, adapter: &str, device: &str) -> Result<()> {
    let device = ObjectPath::try_from(device).map_err(|e| Problem::Failed(e.to_string()))?;
    bus.call_method(
        Some(SERVICE),
        adapter,
        Some(ADAPTER),
        "RemoveDevice",
        &(device,),
    )
    .await?;
    Ok(())
}

/// Longest name given to a device, in characters: BlueZ keeps its alias as it is given.
pub const MAX_ALIAS_CHARS: usize = 64;

/// Renames a device (its `Alias`, kept by BlueZ): the name shown everywhere from then on. An
/// empty name gives the device its own back. Control characters are left out and the name is
/// cut to `MAX_ALIAS_CHARS`.
pub async fn rename(bus: &Connection, device: &str, name: &str) -> Result<()> {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_ALIAS_CHARS)
        .collect();
    set(
        bus,
        SERVICE,
        device,
        DEVICE,
        "Alias",
        Value::from(name.trim()),
    )
    .await
}

/// One item per change BlueZ announces on `bus`: a property of an adapter or a device (powered,
/// connected, paired, a battery level, a name), a device found by a scan or forgotten. For a
/// view that reads everything again, coalescing the bursts itself.
pub async fn changes(bus: &Connection) -> Result<BoxStream<'static, ()>> {
    let signal =
        |interface: &'static str, member: &'static str, path: &'static str, namespace: bool| {
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender(SERVICE)?
                .interface(interface)?
                .member(member)?;
            let rule = if namespace {
                rule.path_namespace(path)?
            } else {
                rule.path(path)?
            };
            zbus::Result::Ok(rule.build())
        };
    let rules = [
        signal(
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            PATH,
            true,
        )?,
        signal(
            "org.freedesktop.DBus.ObjectManager",
            "InterfacesAdded",
            "/",
            false,
        )?,
        signal(
            "org.freedesktop.DBus.ObjectManager",
            "InterfacesRemoved",
            "/",
            false,
        )?,
    ];
    let mut streams = Vec::new();
    for rule in rules {
        let messages = zbus::MessageStream::for_match_rule(rule, bus, None).await?;
        streams.push(messages.map(|_| ()).boxed());
    }
    Ok(stream::select_all(streams).boxed())
}

/// What the agent asks the user while a device pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// Both sides show this code: « Confirmer » if they match.
    Confirm(String),
    /// The code to type on the device, then « Confirmer ».
    Type(String),
    /// The code the device asks to be typed on it; nothing to answer.
    Show(String),
}

/// The answer to a question of the agent, once: `true` for « Confirmer ». Dropped unanswered,
/// it cancels.
#[derive(Clone, Default)]
pub struct Reply(Arc<Mutex<Option<oneshot::Sender<bool>>>>);

impl Reply {
    pub fn new(sender: oneshot::Sender<bool>) -> Self {
        Self(Arc::new(Mutex::new(Some(sender))))
    }

    pub fn send(&self, yes: bool) {
        let sender = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(sender) = sender {
            let _ = sender.send(yes);
        }
    }
}

impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Reply")
    }
}

/// What happens while a device pairs.
#[derive(Debug, Clone)]
pub enum Pairing {
    Ask(Asked, Reply),
    /// BlueZ cancelled its question.
    Canceled,
    Done(Result<()>),
}

/// The errors BlueZ expects from an agent.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum Refusal {
    Rejected,
    Canceled,
}

/// The agent of the bar: each question goes to the panel, and waits for its answer there. It
/// answers BlueZ alone (`bluez`, the unique name that owned `org.bluez` when the agent was
/// registered), and about the device being paired alone; anything else is rejected.
struct Agent {
    events: mpsc::UnboundedSender<Pairing>,
    bluez: String,
    device: String,
}

impl Agent {
    fn sent_by_bluez(&self, header: &Header<'_>) -> std::result::Result<(), Refusal> {
        match header.sender() {
            Some(sender) if sender.as_str() == self.bluez => Ok(()),
            sender => {
                tracing::warn!(
                    ?sender,
                    "a call to the Bluetooth agent not from BlueZ, rejected"
                );
                Err(Refusal::Rejected)
            }
        }
    }

    /// From BlueZ, about the device being paired.
    fn about(
        &self,
        header: &Header<'_>,
        device: &OwnedObjectPath,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(header)?;
        if device.as_str() == self.device {
            Ok(())
        } else {
            tracing::warn!(%device, "the Bluetooth agent asked about another device, rejected");
            Err(Refusal::Rejected)
        }
    }

    async fn ask(&self, asked: Asked) -> std::result::Result<(), Refusal> {
        let (sender, answer) = oneshot::channel();
        self.events
            .unbounded_send(Pairing::Ask(asked, Reply::new(sender)))
            .map_err(|_| Refusal::Canceled)?;
        match answer.await {
            Ok(true) => Ok(()),
            Ok(false) => Err(Refusal::Rejected),
            Err(_) => Err(Refusal::Canceled),
        }
    }

    fn show(&self, code: String) {
        let _ = self
            .events
            .unbounded_send(Pairing::Ask(Asked::Show(code), Reply::default()));
    }
}

/// A code of six digits, from the kernel's random numbers.
pub(crate) fn fresh_code() -> u32 {
    use std::io::Read as _;
    let mut bytes = [0u8; 4];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    if read.is_err() {
        tracing::warn!("no random numbers: the pairing code is drawn from the clock");
        bytes = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or_default()
            .to_le_bytes();
    }
    u32::from_le_bytes(bytes) % 1_000_000
}

fn code(passkey: u32) -> String {
    format!("{passkey:06}")
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self, #[zbus(header)] header: Header<'_>) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)
    }

    async fn request_pin_code(
        &self,
        device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<String, Refusal> {
        self.about(&header, &device)?;
        let pin = code(fresh_code());
        self.ask(Asked::Type(pin.clone())).await?;
        Ok(pin)
    }

    fn display_pin_code(
        &self,
        device: OwnedObjectPath,
        pincode: String,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.about(&header, &device)?;
        self.show(pincode);
        Ok(())
    }

    async fn request_passkey(
        &self,
        device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<u32, Refusal> {
        self.about(&header, &device)?;
        let passkey = fresh_code();
        self.ask(Asked::Type(code(passkey))).await?;
        Ok(passkey)
    }

    fn display_passkey(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
        _entered: u16,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.about(&header, &device)?;
        self.show(code(passkey));
        Ok(())
    }

    async fn request_confirmation(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.about(&header, &device)?;
        self.ask(Asked::Confirm(code(passkey))).await
    }

    /// A pairing without a code that BlueZ asks the agent to allow: refused. A « Just Works »
    /// pairing started by `Pair` does not ask.
    fn request_authorization(
        &self,
        _device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        Err(Refusal::Rejected)
    }

    /// A service of a device that asks to connect: refused, always.
    fn authorize_service(
        &self,
        _device: OwnedObjectPath,
        _uuid: String,
        #[zbus(header)] header: Header<'_>,
    ) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        Err(Refusal::Rejected)
    }

    fn cancel(&self, #[zbus(header)] header: Header<'_>) -> std::result::Result<(), Refusal> {
        self.sent_by_bluez(&header)?;
        let _ = self.events.unbounded_send(Pairing::Canceled);
        Ok(())
    }
}

/// Pairs `device`, then trusts it and connects it. The agent is served and registered for this
/// pairing only; its questions come in the stream, which ends with `Done`. `bus` has the time
/// limit of the actions: a device that does not answer ends in an error, never in a wait.
/// Dropped before its end (the panel closed), the stream cancels the pairing and unregisters
/// the agent at once.
pub fn pair(bus: Connection, device: String) -> BoxStream<'static, Pairing> {
    let (events, questions) = mpsc::unbounded();
    let done = events.clone();
    let work = async move {
        let result = pair_with(&bus, &device, events).await;
        let _ = done.unbounded_send(Pairing::Done(result));
    };
    // The questions end once the agent and `done` are dropped: after `Done`.
    let driven = work.into_stream().filter_map(|()| async { None });
    stream::select(questions, driven).boxed()
}

/// The unique name that owns `org.bluez` now: the only caller the agent answers.
async fn bluez_owner(bus: &Connection) -> Result<String> {
    let reply = bus
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetNameOwner",
            &(SERVICE,),
        )
        .await?;
    Ok(reply.body().deserialize::<String>()?)
}

async fn unregister(bus: &Connection) {
    let path = ObjectPath::from_static_str_unchecked(AGENT_PATH);
    let _ = bus
        .call_method(
            Some(SERVICE),
            "/org/bluez",
            Some(AGENT_MANAGER),
            "UnregisterAgent",
            &(&path,),
        )
        .await;
    let _ = bus.object_server().remove::<Agent, _>(AGENT_PATH).await;
}

/// The pairing under way on each connection (by its bus and unique name): its number and its device.
/// One at a time per connection, as BlueZ takes one agent per client: a newer one (the page
/// left and opened again, another device clicked) takes over from an older one still waiting or
/// left behind, instead of failing with « déjà en cours » until the program restarts.
static CURRENT: Mutex<Option<HashMap<String, Held>>> = Mutex::new(None);

/// A pairing under way on a connection.
#[derive(Debug, Default)]
struct Held {
    number: u64,
    /// Empty until its agent is served.
    device: String,
}

static NUMBER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What `CURRENT` holds for `bus`, given to `f`.
fn current<T>(bus: &Connection, f: impl FnOnce(&mut Option<Held>) -> T) -> T {
    // The bus's own id too: two buses give the same unique names (the tests' each).
    let me = format!(
        "{} {}",
        bus.server_guid(),
        bus.unique_name()
            .map(ToString::to_string)
            .unwrap_or_default()
    );
    let mut all = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
    let all = all.get_or_insert_with(HashMap::new);
    let mut held = all.remove(&me);
    let answer = f(&mut held);
    if let Some(held) = held {
        all.insert(me, held);
    }
    answer
}

/// Whether pairing number `mine` is still the current one on `bus`.
fn still_current(bus: &Connection, mine: u64) -> bool {
    current(bus, |held| held.as_ref().is_some_and(|h| h.number == mine))
}

/// Undoes a pairing left before its end: `CancelPairing` while `Pair` is under way, then the
/// agent unregistered, on the connection's own executor since the pairing's future is gone.
/// Nothing when a newer pairing took over: the agent is the newer one's.
struct Cleanup {
    bus: Connection,
    device: String,
    number: u64,
    /// `Pair` has not answered yet.
    pairing: bool,
    armed: bool,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let (bus, device, pairing) = (self.bus.clone(), self.device.clone(), self.pairing);
        let number = self.number;
        let undo = async move {
            if pairing && let Err(problem) = cancel_pairing(&bus, &device).await {
                tracing::warn!(%problem, "the pairing left could not be cancelled");
            }
            end(&bus, number).await;
        };
        self.bus
            .executor()
            .spawn(undo, "bluetooth-pairing-cleanup")
            .detach();
    }
}

/// The end of pairing number `number`, when no newer one took over: the agent unregistered and
/// removed.
async fn end(bus: &Connection, number: u64) {
    let mine = current(bus, |held| {
        let mine = held.as_ref().is_some_and(|h| h.number == number);
        if mine {
            *held = None;
        }
        mine
    });
    if mine {
        unregister(bus).await;
    }
}

/// Takes over from an older pairing of this program, if one is left: its `Pair` cancelled, its
/// agent unregistered and removed.
async fn take_over(bus: &Connection, number: u64) {
    let older = current(bus, |held| {
        let older = held.take();
        *held = Some(Held {
            number,
            ..Held::default()
        });
        older
    });
    let Some(Held { device, .. }) = older else {
        return;
    };
    if !device.is_empty() {
        tracing::info!(device, "a newer pairing takes over");
        let _ = cancel_pairing(bus, &device).await;
    }
    unregister(bus).await;
}

async fn pair_with(
    bus: &Connection,
    device: &str,
    events: mpsc::UnboundedSender<Pairing>,
) -> Result<()> {
    let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let bluez = bluez_owner(bus).await?;
    take_over(bus, number).await;
    let agent = Agent {
        events,
        bluez,
        device: device.to_owned(),
    };
    if !bus.object_server().at(AGENT_PATH, agent).await? || !still_current(bus, number) {
        // Another pairing started in the meantime: it is the newer one.
        return Err(Problem::Failed(String::from(
            "org.bluez.Error.InProgress: a pairing is already under way",
        )));
    }
    current(bus, |held| {
        if let Some(held) = held.as_mut() {
            device.clone_into(&mut held.device);
        }
    });
    // From here on, whatever ends the pairing (an error, the stream dropped) cleans up.
    let mut cleanup = Cleanup {
        bus: bus.clone(),
        device: device.to_owned(),
        number,
        pairing: false,
        armed: true,
    };
    // BlueZ asks the agent right after the pairing starts: zbus must read its calls by then
    // (lot Q-59b).
    crate::bus::objects_listening(bus).await?;
    // Pairable, as GNOME and KDE are while their page is open: a device that pairs back (a
    // headset, a keyboard) is refused by an adapter that is not (`pairable`).
    if let Err(problem) = pairable(bus).await {
        tracing::warn!(%problem, "the adapter could not be made pairable");
    }
    let path = ObjectPath::from_static_str_unchecked(AGENT_PATH);
    let registered = bus
        .call_method(
            Some(SERVICE),
            "/org/bluez",
            Some(AGENT_MANAGER),
            "RegisterAgent",
            &(&path, CAPABILITY),
        )
        .await;
    let paired = match registered {
        Ok(_) => {
            cleanup.pairing = true;
            let paired = device_call(bus, device, "Pair", pair_limit(bus)).await;
            cleanup.pairing = false;
            match paired {
                Ok(()) => trust_connect(bus, device).await,
                // Paired already (by an earlier try that ended late): trusted and connected.
                Err(problem) if bluez_error(&problem).0 == "org.bluez.Error.AlreadyExists" => {
                    trust_connect(bus, device).await
                }
                Err(problem) => {
                    if trouble(&problem) == Trouble::NoAnswer
                        && let Err(left) = cancel_pairing(bus, device).await
                    {
                        tracing::warn!(%left, "the pairing left could not be cancelled");
                    }
                    Err(problem)
                }
            }
        }
        Err(error) => Err(Problem::from(error)),
    };
    cleanup.armed = false;
    end(bus, number).await;
    paired
}

async fn trust_connect(bus: &Connection, device: &str) -> Result<()> {
    set(bus, SERVICE, device, DEVICE, "Trusted", Value::from(true)).await?;
    connect(bus, device).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_of_a_device_comes_from_its_icon() {
        assert_eq!(Kind::of("audio-headset"), Kind::Headset);
        assert_eq!(Kind::of("input-mouse"), Kind::Mouse);
        assert_eq!(Kind::of("input-keyboard"), Kind::Keyboard);
        assert_eq!(Kind::of("phone"), Kind::Phone);
        assert_eq!(Kind::of(""), Kind::Other);
        assert_eq!(code(42), "000042");
        assert!(fresh_code() < 1_000_000);
    }

    /// Lot PH-04b: BlueZ's icon made precise, for the icon of each line.
    #[test]
    fn earbuds_speakers_and_watches_are_told_apart() {
        let airpods = "bluetooth:v004Cp2027d0B21";
        let headset = Kind::of("audio-headset");
        assert_eq!(
            headset.refined(Some(0x240404), None, airpods),
            Kind::Earbuds
        );
        // AirPods Max are headphones, as BlueZ says.
        let max = "bluetooth:v004Cp201Fd0100";
        assert_eq!(Kind::Headphones.refined(None, None, max), Kind::Headphones);
        assert_eq!(headset.refined(Some(0x240404), None, ""), Kind::Headset);
        // LE appearances: earbud, headphones, a speaker, a watch.
        assert_eq!(Kind::Other.refined(None, Some(0x0941), ""), Kind::Earbuds);
        assert_eq!(
            Kind::Other.refined(None, Some(0x0943), ""),
            Kind::Headphones
        );
        assert_eq!(Kind::Other.refined(None, Some(0x0841), ""), Kind::Speaker);
        assert_eq!(Kind::Other.refined(None, Some(0x00C2), ""), Kind::Watch);
        // Classes: a loudspeaker BlueZ calls `audio-card`, a wristwatch it gives no icon.
        let speaker = Kind::of("audio-card");
        assert_eq!(speaker, Kind::Speaker);
        assert_eq!(Kind::Other.refined(Some(0x240414), None, ""), Kind::Speaker);
        assert_eq!(Kind::Other.refined(Some(0x000704), None, ""), Kind::Watch);
        assert_eq!(Kind::Mouse.refined(Some(0x002580), None, ""), Kind::Mouse);
        assert!(Kind::Earbuds.is_audio() && Kind::Speaker.is_audio());
        assert!(!Kind::Watch.is_audio());
        assert_eq!(apple_product("garbage"), None);
        assert_eq!(apple_product("bluetooth:v004Cp20"), None);
    }

    #[test]
    fn the_controllers_found_are_the_gamepads_not_paired() {
        let value = |v: Value<'_>| OwnedValue::try_from(v).unwrap();
        let device = |name: &str, icon: &str, paired: bool| {
            let properties = HashMap::from([
                (String::from("Name"), value(Value::from(name))),
                (String::from("Icon"), value(Value::from(icon))),
                (String::from("Paired"), value(Value::from(paired))),
            ]);
            HashMap::from([(String::from(DEVICE), properties)])
        };
        let path = |p: &str| OwnedObjectPath::try_from(p).unwrap();
        let adapter = HashMap::from([(String::from("Powered"), value(Value::from(true)))]);
        let objects: Objects = HashMap::from([
            (
                path("/org/bluez/hci0"),
                HashMap::from([(String::from(ADAPTER), adapter)]),
            ),
            (
                path("/org/bluez/hci0/dev_1"),
                device("Manette sans fil", "input-gaming", false),
            ),
            (
                path("/org/bluez/hci0/dev_2"),
                device("Casque", "audio-headset", false),
            ),
            (
                path("/org/bluez/hci0/dev_3"),
                device("Manette du salon", "input-gaming", true),
            ),
        ]);
        let all = listed(&objects, |_| true).unwrap();
        assert_eq!(all.devices.len(), 3);
        let found = listed(&objects, |d| d.kind == Kind::Gamepad && !d.paired).unwrap();
        assert!(found.powered);
        let names: Vec<&str> = found.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Manette sans fil"]);
        assert!(matches!(
            listed(&Objects::new(), |_| true),
            Err(Problem::Absent(_))
        ));
    }

    fn owned(v: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(v).unwrap()
    }

    /// `ManufacturerData` as BlueZ sends it: `a{qv}`, each value an `ay`.
    fn manufacturer(company: u16, data: &[u8]) -> OwnedValue {
        let mut dict = zbus::zvariant::Dict::new(
            &zbus::zvariant::Signature::U16,
            &zbus::zvariant::Signature::Variant,
        );
        dict.append(
            Value::U16(company),
            Value::Value(Box::new(Value::from(data.to_vec()))),
        )
        .unwrap();
        owned(Value::Dict(dict))
    }

    /// Properties of `org.bluez.Device1` as `bluetoothctl info` shows them.
    fn properties(list: Vec<(&str, OwnedValue)>) -> HashMap<String, OwnedValue> {
        list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }

    fn text(s: &str) -> OwnedValue {
        owned(Value::from(s))
    }

    fn yes_no(b: bool) -> OwnedValue {
        owned(Value::from(b))
    }

    /// The AirPods of the report (Q-284): « Find My » from a random address, the name BlueZ
    /// kept in its cache, nothing paired.
    fn find_my(named: bool) -> HashMap<String, OwnedValue> {
        let mut data = vec![0x12, 0x19, 0x10];
        data.extend([0xA5; 22]);
        data.extend([0x01, 0x00]);
        let mut list = vec![
            ("Address", text("74:77:86:0D:A3:6C")),
            ("AddressType", text("random")),
            ("Alias", text("74-77-86-0D-A3-6C")),
            ("Paired", yes_no(false)),
            ("Bonded", yes_no(false)),
            ("Trusted", yes_no(false)),
            ("Blocked", yes_no(false)),
            ("LegacyPairing", yes_no(false)),
            ("Connected", yes_no(false)),
            ("ServicesResolved", yes_no(false)),
            ("RSSI", owned(Value::I16(-62))),
            ("ManufacturerData", manufacturer(APPLE, &data)),
        ];
        if named {
            list.push(("Name", text("AirPods Pro")));
            list.push(("Alias", text("AirPods Pro")));
        }
        properties(list)
    }

    /// The same AirPods in pairing mode (case open, button held): heard by a classic inquiry,
    /// with their class (audio, headphones) and their Device ID.
    fn airpods_pairing() -> HashMap<String, OwnedValue> {
        properties(vec![
            ("Address", text("74:77:86:0D:A3:6D")),
            ("AddressType", text("public")),
            ("Name", text("AirPods Pro")),
            ("Alias", text("AirPods Pro")),
            ("Class", owned(Value::U32(0x0024_0418))),
            ("Icon", text("audio-headphones")),
            ("Paired", yes_no(false)),
            ("Trusted", yes_no(false)),
            ("Connected", yes_no(false)),
            ("LegacyPairing", yes_no(false)),
            ("Modalias", text("bluetooth:v004Cp2014d0E36")),
            (
                "UUIDs",
                owned(Value::from(vec![
                    "0000110b-0000-1000-8000-00805f9b34fb",
                    "0000111e-0000-1000-8000-00805f9b34fb",
                ])),
            ),
            ("RSSI", owned(Value::I16(-48))),
        ])
    }

    #[test]
    fn beacons_are_told_from_devices_on_what_bluez_says() {
        // « Find My », named from BlueZ's cache or not: a beacon of Apple's.
        assert_eq!(heard(&find_my(true)), Heard::Beacon(true));
        assert_eq!(heard(&find_my(false)), Heard::Beacon(true));
        // The AirPods in pairing mode: a device, Apple's by its Device ID.
        let pairing = airpods_pairing();
        assert_eq!(heard(&pairing), Heard::Device);
        assert!(by_apple(&pairing));
        // An iPhone near (Nearby Info, 0x10) from a random address.
        let iphone = properties(vec![
            ("AddressType", text("random")),
            ("Alias", text("5C-1A-2B-3C-4D-5E")),
            (
                "ManufacturerData",
                manufacturer(APPLE, &[0x10, 0x05, 0x01, 0x18, 0x3A, 0x7B, 0x21]),
            ),
        ]);
        assert_eq!(heard(&iphone), Heard::Beacon(true));
        // A mouse in pairing mode over LE: random address, HID service, an appearance, flags
        // « limited discoverable, no BR/EDR ».
        let mouse = properties(vec![
            ("AddressType", text("random")),
            ("Name", text("Souris MX")),
            ("Appearance", owned(Value::U16(0x03C2))),
            ("Icon", text("input-mouse")),
            (
                "UUIDs",
                owned(Value::from(vec!["00001812-0000-1000-8000-00805f9b34fb"])),
            ),
            ("AdvertisingFlags", owned(Value::from(vec![0x05u8]))),
        ]);
        assert_eq!(heard(&mouse), Heard::Device);
        // The same mouse bonded to another computer: flags without a discoverable mode.
        let mut elsewhere = mouse.clone();
        elsewhere.insert(
            String::from("AdvertisingFlags"),
            owned(Value::from(vec![0x04u8])),
        );
        assert_eq!(heard(&elsewhere), Heard::Beacon(false));
        // A tag from a random address that offers nothing (Microsoft's data alone).
        let tag = properties(vec![
            ("AddressType", text("random")),
            ("Name", text("Balise")),
            (
                "ManufacturerData",
                manufacturer(0x0006, &[0x01, 0x09, 0x20]),
            ),
        ]);
        assert_eq!(heard(&tag), Heard::Beacon(false));
        // The same with flags that say it is in pairing mode: a device.
        let mut discoverable = tag.clone();
        discoverable.insert(
            String::from("AdvertisingFlags"),
            owned(Value::from(vec![0x06u8])),
        );
        assert_eq!(heard(&discoverable), Heard::Device);
        // Paired, it is always a device, whatever it advertises.
        let mut paired = find_my(true);
        paired.insert(String::from("Paired"), yes_no(true));
        assert_eq!(heard(&paired), Heard::Device);
        // A classic headset of another maker: a device, not Apple's.
        let headset = properties(vec![
            ("AddressType", text("public")),
            ("Name", text("Casque")),
            ("Class", owned(Value::U32(0x0024_0404))),
            ("Icon", text("audio-headset")),
        ]);
        assert_eq!(heard(&headset), Heard::Device);
        assert!(!by_apple(&headset));
    }

    #[test]
    fn the_list_leaves_the_beacons_out_and_counts_them() {
        let path = |p: &str| OwnedObjectPath::try_from(p).unwrap();
        let adapter = HashMap::from([(String::from("Powered"), owned(Value::from(true)))]);
        let only = |p| HashMap::from([(String::from(DEVICE), p)]);
        let mut objects: Objects = HashMap::from([
            (
                path("/org/bluez/hci0"),
                HashMap::from([(String::from(ADAPTER), adapter)]),
            ),
            (path("/org/bluez/hci0/dev_1"), only(find_my(true))),
        ]);
        // The report: only the beacon, so nothing to pair; the page says why.
        let read = listed(&objects, |_| true).unwrap();
        assert!(read.devices.is_empty());
        assert_eq!(
            read.beacons,
            Beacons {
                count: 1,
                apple: true
            }
        );
        // Once in pairing mode, the AirPods are offered, as Apple's and audio.
        objects.insert(path("/org/bluez/hci0/dev_2"), only(airpods_pairing()));
        let read = listed(&objects, |_| true).unwrap();
        let names: Vec<(&str, Kind, bool)> = read
            .devices
            .iter()
            .map(|d| (d.name.as_str(), d.kind, d.apple))
            .collect();
        assert_eq!(names, [("AirPods Pro", Kind::Earbuds, true)]);
        assert_eq!(read.beacons.count, 1);
    }

    #[test]
    fn a_scan_already_running_or_already_stopped_is_what_was_asked() {
        let failed = |text: &str| Problem::Failed(text.to_owned());
        for text in [
            "org.bluez.Error.InProgress: Operation already in progress",
            "org.bluez.Error.InProgress: In Progress",
            "org.bluez.Error.Busy: Operation already in progress",
        ] {
            assert!(scan_as_asked(&failed(text), true), "{text}");
            assert!(!scan_as_asked(&failed(text), false), "{text}");
        }
        for text in [
            "org.bluez.Error.Failed: No discovery started",
            "org.bluez.Error.NotReady: Resource Not Ready",
        ] {
            assert!(scan_as_asked(&failed(text), false), "{text}");
        }
        // A real failure stays one.
        assert!(!scan_as_asked(
            &failed("org.bluez.Error.NotReady: Resource Not Ready"),
            true
        ));
        assert!(!scan_as_asked(
            &failed("org.bluez.Error.NotAuthorized: Operation Not Authorized"),
            true
        ));
    }

    #[test]
    fn bluez_errors_say_what_went_wrong() {
        let failed = |text: &str| trouble(&Problem::Failed(text.to_owned()));
        // What BlueZ 5.7x answers `Pair` and `Connect`.
        for text in [
            "org.bluez.Error.ConnectionAttemptFailed: Page Timeout",
            "org.bluez.Error.AuthenticationTimeout: Authentication Timeout",
            "org.bluez.Error.Failed: br-connection-page-timeout",
            "org.bluez.Error.Failed: le-connection-abort-by-local",
            "org.bluez.Error.Failed: Host is down",
            "org.sherlockos.Bluetooth.NoAnswer: Pair unanswered after 120 s",
        ] {
            assert_eq!(failed(text), Trouble::NoAnswer, "{text}");
        }
        for text in [
            "org.bluez.Error.AuthenticationFailed: Authentication Failed",
            "org.bluez.Error.AuthenticationRejected: Authentication Rejected",
            "org.bluez.Error.Failed: br-connection-refused",
        ] {
            assert_eq!(failed(text), Trouble::Rejected, "{text}");
        }
        assert_eq!(
            failed("org.bluez.Error.AuthenticationCanceled: Authentication Canceled"),
            Trouble::Canceled
        );
        for text in [
            "org.bluez.Error.InProgress: In Progress",
            "org.bluez.Error.InProgress: a pairing is already under way",
            "org.bluez.Error.Failed: br-connection-busy",
        ] {
            assert_eq!(failed(text), Trouble::InProgress, "{text}");
        }
        for text in [
            "org.bluez.Error.Failed: br-connection-profile-unavailable",
            "org.bluez.Error.Failed: Protocol not available",
            "org.bluez.Error.NotAvailable: Operation currently not available",
        ] {
            assert_eq!(failed(text), Trouble::Unavailable, "{text}");
        }
        assert_eq!(
            failed("org.bluez.Error.Failed: br-connection-key-missing"),
            Trouble::KeyMissing
        );
        assert_eq!(
            failed("org.bluez.Error.NotReady: Resource Not Ready"),
            Trouble::NotReady
        );
        assert_eq!(
            failed("org.bluez.Error.DoesNotExist: Does Not Exist"),
            Trouble::Gone
        );
        assert_eq!(
            failed("org.bluez.Error.Failed: Input/output error"),
            Trouble::Other
        );
        // BlueZ itself gone, or a call that timed out with it: the service, not the device.
        let absent = Problem::Absent(String::from(
            "org.freedesktop.DBus.Error.ServiceUnknown: The name is not activatable",
        ));
        assert_eq!(trouble(&absent), Trouble::ServiceDown);
        let late = Problem::Absent(String::from("I/O error: timed out"));
        assert_eq!(trouble(&late), Trouble::ServiceDown);
        let polkit = Problem::Refused(String::from(
            "org.freedesktop.DBus.Error.AccessDenied: Rejected send message",
        ));
        assert_eq!(trouble(&polkit), Trouble::NotAllowed);
        assert!(already_connected(&Problem::Failed(String::from(
            "org.bluez.Error.AlreadyConnected: Already Connected"
        ))));
    }

    #[test]
    fn a_reply_answers_once_and_a_dropped_one_cancels() {
        let (sender, answer) = oneshot::channel();
        let reply = Reply::new(sender);
        reply.send(true);
        reply.send(false);
        assert_eq!(zbus::block_on(answer), Ok(true));
        let (sender, answer) = oneshot::channel::<bool>();
        drop(Reply::new(sender));
        assert!(zbus::block_on(answer).is_err());
    }
}
