//! The batteries of the devices around the computer (lot PH-01): phones, earbuds and headsets,
//! mice, keyboards, controllers, pens. One list for the bar, its notifications and Control Room,
//! whatever says the level. See `docs/batteries.md`.
//!
//! **The sources**, read on the buses given:
//!
//! - **UPower** (system bus): every device it lists that is not a power supply of the computer:
//!   the mice, keyboards, controllers and pens the kernel reads (Logitech's receivers through
//!   `hid-logitech-hidpp`, Sony's and Microsoft's controllers, Wacom's pens), and BlueZ's
//!   batteries.
//! - **BlueZ** (system bus): `org.bluez.Battery1` of a connected device, for one UPower does not
//!   list (UPower absent, or older).
//! - **The earbuds' service** (session bus, `org.sherlockos.Earbuds`, ADR 0073): the left and
//!   right earbuds and the case, each with its charging.
//! - **Sources of other programs** (session bus): any program owning a name under
//!   `org.sherlockos.BatterySource.` and serving `org.sherlockos.BatterySource1` at
//!   `/org/sherlockos/BatterySource` (`SOURCE_*`, `Source`): Phone Link gives the iPhone's level
//!   this way, KDE Connect's bridge an Android phone's.
//!
//! **One entry per device.** Entries of the same Bluetooth address are one device: its name is
//! BlueZ's (the one the user gave it), its levels the richest source's (the earbuds' service,
//! then another program's, then UPower, then BlueZ), its type the first known.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use futures::StreamExt;
use futures::stream::{self, BoxStream};
use zbus::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// The prefix of the names of other programs' sources.
pub const SOURCE_PREFIX: &str = "org.sherlockos.BatterySource.";
/// Where a source serves its interface.
pub const SOURCE_PATH: &str = "/org/sherlockos/BatterySource";
/// The interface of a source.
pub const SOURCE_INTERFACE: &str = "org.sherlockos.BatterySource1";

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const BLUEZ_BATTERY: &str = "org.bluez.Battery1";
const EARBUDS: &str = "org.sherlockos.Earbuds";
const EARBUDS_PATH: &str = "/org/sherlockos/Earbuds";

/// What a device is: its icon, and where it goes in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Phone,
    Tablet,
    Earbuds,
    Headphones,
    Headset,
    Speaker,
    Watch,
    Mouse,
    Keyboard,
    Touchpad,
    Gamepad,
    Pen,
    Remote,
    Computer,
    Other,
}

impl Kind {
    /// The word of the interface (`phone`, `earbuds`…), and back.
    pub const ALL: [Kind; 15] = [
        Self::Phone,
        Self::Tablet,
        Self::Earbuds,
        Self::Headphones,
        Self::Headset,
        Self::Speaker,
        Self::Watch,
        Self::Mouse,
        Self::Keyboard,
        Self::Touchpad,
        Self::Gamepad,
        Self::Pen,
        Self::Remote,
        Self::Computer,
        Self::Other,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Tablet => "tablet",
            Self::Earbuds => "earbuds",
            Self::Headphones => "headphones",
            Self::Headset => "headset",
            Self::Speaker => "speaker",
            Self::Watch => "watch",
            Self::Mouse => "mouse",
            Self::Keyboard => "keyboard",
            Self::Touchpad => "touchpad",
            Self::Gamepad => "gamepad",
            Self::Pen => "pen",
            Self::Remote => "remote",
            Self::Computer => "computer",
            Self::Other => "other",
        }
    }

    pub fn from_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|k| k.id() == id)
            .unwrap_or(Self::Other)
    }

    /// From UPower's `Type`.
    pub fn of_upower(kind: u32) -> Self {
        match kind {
            5 => Self::Mouse,
            6 => Self::Keyboard,
            7 | 8 => Self::Phone,
            10 => Self::Tablet,
            11 => Self::Computer,
            12 => Self::Gamepad,
            13 => Self::Pen,
            14 => Self::Touchpad,
            17 => Self::Headset,
            18 => Self::Speaker,
            19 => Self::Headphones,
            22 => Self::Remote,
            26 => Self::Watch,
            _ => Self::Other,
        }
    }

    /// From BlueZ's kind of the device, its icon made precise (`bluetooth::Kind::refined`).
    pub fn of_bluetooth(kind: crate::bluetooth::Kind) -> Self {
        use crate::bluetooth::Kind as Bluez;
        match kind {
            Bluez::Earbuds => Self::Earbuds,
            Bluez::Headphones => Self::Headphones,
            Bluez::Headset => Self::Headset,
            Bluez::Speaker => Self::Speaker,
            Bluez::Mouse => Self::Mouse,
            Bluez::Keyboard => Self::Keyboard,
            Bluez::Phone => Self::Phone,
            Bluez::Tablet => Self::Tablet,
            Bluez::Watch => Self::Watch,
            Bluez::Computer => Self::Computer,
            Bluez::Gamepad => Self::Gamepad,
            Bluez::Pen => Self::Pen,
            Bluez::Other => Self::Other,
        }
    }
}

/// Which part of a device a level is: the device itself, or an earbud or the case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Main,
    Left,
    Right,
    Case,
}

impl Part {
    pub fn id(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Left => "left",
            Self::Right => "right",
            Self::Case => "case",
        }
    }

    /// The interface's word; the earbuds' service says `single` for a headset.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "main" | "single" => Some(Self::Main),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "case" => Some(Self::Case),
            _ => None,
        }
    }
}

/// One level: a part, its percentage (0 to 100), whether it charges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub part: Part,
    pub percent: u8,
    pub charging: bool,
}

/// Where a device's levels came from, richest last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    Bluez,
    UPower,
    Source,
    Earbuds,
}

/// A device and its batteries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Stable while it is there: `bt:<ADDRESS>` for a Bluetooth device, else its source's own.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// By part (`Main`, or `Left`, `Right`, `Case`), at least one.
    pub levels: Vec<Level>,
    pub origin: Origin,
    /// Its BlueZ path, when BlueZ knows it: the bar and Control Room open its settings.
    pub bluez: Option<String>,
}

impl Device {
    /// The level the bar shows alone: the lowest of the earbuds (the case left out), or the
    /// device's.
    pub fn lowest(&self) -> Option<Level> {
        let worn = self.levels.iter().filter(|l| l.part != Part::Case);
        worn.min_by_key(|l| l.percent)
            .or_else(|| self.levels.first())
            .copied()
    }

    /// Whether some part charges.
    pub fn charging(&self) -> bool {
        self.levels.iter().any(|l| l.charging)
    }
}

/// A Bluetooth address, upper case with colons, out of a BlueZ path (`dev_AA_BB_…`), a kernel
/// power supply (`hid-aa:bb:…-battery`) or an address itself; `None` otherwise.
pub fn address(text: &str) -> Option<String> {
    let candidates = [
        text.rsplit('/')
            .next()
            .and_then(|last| last.strip_prefix("dev_"))
            .map(|a| a.replace('_', ":")),
        text.strip_prefix("hid-")
            .and_then(|rest| rest.get(..17))
            .map(str::to_owned),
        text.rsplit('/').next().map(str::to_owned),
    ];
    candidates.into_iter().flatten().find_map(|a| {
        let upper = a.to_ascii_uppercase();
        let parts: Vec<&str> = upper.split(':').collect();
        (parts.len() == 6
            && parts
                .iter()
                .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit())))
        .then_some(upper)
    })
}

/// A level from a source, bounded: above 100 is dropped.
fn level(part: Part, percent: f64, charging: bool) -> Option<Level> {
    (percent.is_finite() && (0.0..=100.0).contains(&percent)).then(|| Level {
        part,
        percent: percent.round() as u8,
        charging,
    })
}

/// One device as a source sees it, before the merge.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub key: String,
    pub name: String,
    pub kind: Kind,
    pub levels: Vec<Level>,
    pub origin: Origin,
    pub bluez: Option<String>,
}

/// The devices, one per key, richest levels kept, sorted by kind then name.
pub fn merge(seen: Vec<Seen>) -> Vec<Device> {
    let mut merged: BTreeMap<String, Device> = BTreeMap::new();
    for s in seen {
        match merged.get_mut(&s.key) {
            None => {
                merged.insert(
                    s.key.clone(),
                    Device {
                        id: s.key,
                        name: s.name,
                        kind: s.kind,
                        levels: s.levels,
                        origin: s.origin,
                        bluez: s.bluez,
                    },
                );
            }
            Some(device) => {
                // BlueZ's name is the user's.
                if s.origin == Origin::Bluez && !s.name.is_empty() || device.name.is_empty() {
                    device.name = s.name.clone();
                }
                if device.kind == Kind::Other || s.kind == Kind::Earbuds {
                    device.kind = s.kind;
                }
                if !s.levels.is_empty() && (device.levels.is_empty() || s.origin > device.origin) {
                    device.levels = s.levels;
                    device.origin = s.origin;
                }
                if device.bluez.is_none() {
                    device.bluez = s.bluez;
                }
            }
        }
    }
    // A device no source gives a level of (BlueZ's name alone) is not listed.
    let mut devices: Vec<Device> = merged
        .into_values()
        .filter(|d| !d.levels.is_empty())
        .collect();
    for device in &mut devices {
        device.levels.sort_by_key(|l| l.part);
        device.levels.dedup_by_key(|l| l.part);
    }
    devices.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));
    devices
}

// ---------------------------------------------------------------------------------------------
// UPower

/// A UPower device's properties, as `upower` reads them.
pub fn of_upower(path: &str, properties: &HashMap<String, OwnedValue>) -> Option<Seen> {
    let get = |name: &str| properties.get(name).and_then(|v| v.try_clone().ok());
    let flag = |name: &str| get(name).and_then(|v| bool::try_from(v).ok());
    let text = |name: &str| {
        get(name)
            .and_then(|v| String::try_from(v).ok())
            .unwrap_or_default()
    };
    // The computer's own batteries and its mains: the bar's battery shows them.
    if flag("PowerSupply").unwrap_or(true) || flag("IsPresent") == Some(false) {
        return None;
    }
    let kind = get("Type").and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
    if matches!(kind, 1..=4) {
        return None;
    }
    let percent = get("Percentage").and_then(|v| f64::try_from(v).ok())?;
    // 1 charging, 5 waiting to charge: plugged in.
    let state = get("State")
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    let native = text("NativePath");
    let serial = text("Serial");
    let address = address(&native).or_else(|| address(&serial));
    let bluez = native.starts_with("/org/bluez/").then(|| native.clone());
    let level = level(Part::Main, percent, matches!(state, 1 | 5))?;
    let name = text("Model");
    Some(Seen {
        key: address.map_or_else(|| format!("upower:{path}"), |a| format!("bt:{a}")),
        name,
        kind: Kind::of_upower(kind),
        levels: vec![level],
        origin: Origin::UPower,
        bluez,
    })
}

/// UPower's devices. UPower absent: none.
pub async fn upower(system: &Connection) -> Vec<Seen> {
    let Ok(reply) = system
        .call_method(
            Some(UPOWER),
            UPOWER_PATH,
            Some(UPOWER),
            "EnumerateDevices",
            &(),
        )
        .await
    else {
        return Vec::new();
    };
    let Ok(paths) = reply.body().deserialize::<Vec<OwnedObjectPath>>() else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    for path in paths.iter().take(64) {
        let properties = system
            .call_method(
                Some(UPOWER),
                path.as_str(),
                Some("org.freedesktop.DBus.Properties"),
                "GetAll",
                &(UPOWER_DEVICE,),
            )
            .await
            .ok()
            .and_then(|r| r.body().deserialize::<HashMap<String, OwnedValue>>().ok());
        if let Some(device) = properties.and_then(|p| of_upower(path.as_str(), &p)) {
            seen.push(device);
        }
    }
    seen
}

// ---------------------------------------------------------------------------------------------
// BlueZ

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;

/// BlueZ's connected devices: their names, types and paths for the merge, and their level when
/// they have `org.bluez.Battery1`.
pub fn of_bluez(objects: &HashMap<OwnedObjectPath, Interfaces>) -> Vec<Seen> {
    objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let device = interfaces.get(crate::bluetooth::DEVICE)?;
            let get = |p: &HashMap<String, OwnedValue>, name: &str| {
                p.get(name).and_then(|v| v.try_clone().ok())
            };
            if !get(device, "Connected").and_then(|v| bool::try_from(v).ok())? {
                return None;
            }
            let levels = interfaces
                .get(BLUEZ_BATTERY)
                .and_then(|battery| get(battery, "Percentage"))
                .and_then(|v| u8::try_from(v).ok())
                .and_then(|percent| level(Part::Main, f64::from(percent), false))
                .into_iter()
                .collect();
            let text = |name: &str| {
                get(device, name)
                    .and_then(|v| String::try_from(v).ok())
                    .unwrap_or_default()
            };
            let address = address(&text("Address")).or_else(|| address(path.as_str()))?;
            Some(Seen {
                key: format!("bt:{address}"),
                name: text("Alias"),
                kind: Kind::of_bluetooth(crate::bluetooth::kind_of(device)),
                levels,
                origin: Origin::Bluez,
                bluez: Some(path.to_string()),
            })
        })
        .collect()
}

/// BlueZ's devices; BlueZ absent: none.
pub async fn bluez(system: &Connection) -> Vec<Seen> {
    let reply = system
        .call_method(
            Some(crate::bluetooth::SERVICE),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await;
    reply
        .ok()
        .and_then(|r| {
            r.body()
                .deserialize::<HashMap<OwnedObjectPath, Interfaces>>()
                .ok()
        })
        .map(|objects| of_bluez(&objects))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// The earbuds' service

/// An entry of `org.sherlockos.Earbuds.Devices()` (`earbuds::bus::Entry`, read here as its
/// tuple: this crate is below the earbuds' one): the BlueZ path, the family, the batteries, the
/// modes, the mode, the wear.
type EarbudsEntry = (
    String,
    String,
    Vec<(String, u8, bool)>,
    Vec<String>,
    String,
    (String, String),
);

/// An earbuds' entry: its levels by part. Its name and type come from BlueZ (the merge).
pub fn of_earbuds(entry: &EarbudsEntry) -> Option<Seen> {
    let (path, _, batteries, _, _, _) = entry;
    let address = address(path)?;
    let levels: Vec<Level> = batteries
        .iter()
        .take(4)
        .filter_map(|(part, percent, charging)| {
            level(Part::from_id(part)?, f64::from(*percent), *charging)
        })
        .collect();
    let earbuds = levels.iter().any(|l| l.part != Part::Main);
    Some(Seen {
        key: format!("bt:{address}"),
        name: String::new(),
        kind: if earbuds {
            Kind::Earbuds
        } else {
            Kind::Headphones
        },
        levels,
        origin: Origin::Earbuds,
        bluez: Some(path.clone()),
    })
}

/// The earbuds' service's entries; the service absent: none.
pub async fn earbuds(session: &Connection) -> Vec<Seen> {
    session
        .call_method(Some(EARBUDS), EARBUDS_PATH, Some(EARBUDS), "Devices", &())
        .await
        .ok()
        .and_then(|r| r.body().deserialize::<Vec<EarbudsEntry>>().ok())
        .map(|entries| entries.iter().take(16).filter_map(of_earbuds).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Other programs' sources

/// A device as a source gives it (`Devices() -> a(sssa(syb)a{sv})`): its id among the
/// source's, its name, its kind (`Kind::id`), its levels (part, percent, charging), and more:
/// `address` (s), a Bluetooth address to be one entry with BlueZ's.
pub type SourceDevice = (
    String,
    String,
    String,
    Vec<(String, u8, bool)>,
    HashMap<String, OwnedValue>,
);

/// A source's device, bounded: an unknown part or a level above 100 is dropped.
pub fn of_source(name: &str, device: &SourceDevice) -> Option<Seen> {
    let (id, label, kind, levels, more) = device;
    let levels: Vec<Level> = levels
        .iter()
        .take(4)
        .filter_map(|(part, percent, charging)| {
            level(Part::from_id(part)?, f64::from(*percent), *charging)
        })
        .collect();
    let address = more
        .get("address")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| String::try_from(v).ok())
        .and_then(|a| address(&a));
    let short: String = label.chars().take(64).collect();
    Some(Seen {
        key: address.map_or_else(
            || format!("{name}:{}", id.chars().take(64).collect::<String>()),
            |a| format!("bt:{a}"),
        ),
        name: short,
        kind: Kind::from_id(kind),
        levels,
        origin: Origin::Source,
        bluez: None,
    })
}

/// Every source's devices on `session`.
pub async fn sources(session: &Connection) -> Vec<Seen> {
    let Ok(dbus) = zbus::fdo::DBusProxy::new(session).await else {
        return Vec::new();
    };
    let Ok(names) = dbus.list_names().await else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    for name in names
        .iter()
        .filter(|n| n.starts_with(SOURCE_PREFIX))
        .take(16)
    {
        let devices = session
            .call_method(
                Some(name.as_str()),
                SOURCE_PATH,
                Some(SOURCE_INTERFACE),
                "Devices",
                &(),
            )
            .await
            .ok()
            .and_then(|r| r.body().deserialize::<Vec<SourceDevice>>().ok())
            .unwrap_or_default();
        seen.extend(
            devices
                .iter()
                .take(16)
                .filter_map(|d| of_source(name.as_str(), d)),
        );
    }
    seen
}

/// Every device with a battery, now.
pub async fn read(system: &Connection, session: &Connection) -> Vec<Device> {
    let mut seen = upower(system).await;
    seen.extend(bluez(system).await);
    seen.extend(earbuds(session).await);
    seen.extend(sources(session).await);
    merge(seen)
}

/// One item per change of any source: UPower's devices and their properties, BlueZ's, the
/// earbuds' service's, a source's `Changed`, a source or a service arriving or leaving. A
/// reader reads everything again, coalescing the bursts itself.
pub async fn changes(
    system: &Connection,
    session: &Connection,
) -> zbus::Result<BoxStream<'static, ()>> {
    let signal = |interface: &'static str, member: &'static str| {
        zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(interface)
            .and_then(|r| r.member(member))
    };
    let mut streams = Vec::new();
    let system_rules = [
        signal(UPOWER, "DeviceAdded")?.path(UPOWER_PATH)?.build(),
        signal(UPOWER, "DeviceRemoved")?.path(UPOWER_PATH)?.build(),
        signal("org.freedesktop.DBus.Properties", "PropertiesChanged")?
            .path_namespace("/org/freedesktop/UPower/devices")?
            .build(),
    ];
    for rule in system_rules {
        let messages = zbus::MessageStream::for_match_rule(rule, system, None).await?;
        streams.push(messages.map(|_| ()).boxed());
    }
    match crate::bluetooth::changes(system).await {
        Ok(changes) => streams.push(changes),
        Err(problem) => tracing::debug!(%problem, "BlueZ's changes not followed"),
    }
    let session_rules = [
        signal(EARBUDS, "Changed")?.path(EARBUDS_PATH)?.build(),
        signal(SOURCE_INTERFACE, "Changed")?
            .path(SOURCE_PATH)?
            .build(),
    ];
    for rule in session_rules {
        let messages = zbus::MessageStream::for_match_rule(rule, session, None).await?;
        streams.push(messages.map(|_| ()).boxed());
    }
    let owners = signal("org.freedesktop.DBus", "NameOwnerChanged")?
        .sender("org.freedesktop.DBus")?
        .build();
    for bus in [system, session] {
        let messages = zbus::MessageStream::for_match_rule(owners.clone(), bus, None).await?;
        streams.push(
            messages
                .filter_map(|message| async move {
                    let message = message.ok()?;
                    let (name, _, _): (String, String, String) =
                        message.body().deserialize().ok()?;
                    (name.starts_with(SOURCE_PREFIX)
                        || name == EARBUDS
                        || name == UPOWER
                        || name == crate::bluetooth::SERVICE)
                        .then_some(())
                })
                .boxed(),
        );
    }
    Ok(stream::select_all(streams).boxed())
}

// ---------------------------------------------------------------------------------------------
// A source, for the programs that give a level

/// A device a program gives: what `Source::set` takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
    /// Stable among the program's devices.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// At least one; `Part::Main` for a phone.
    pub levels: Vec<Level>,
    /// Its Bluetooth address, when it has one: one entry with BlueZ's view of it.
    pub address: Option<String>,
}

/// `org.sherlockos.BatterySource1`, served by a program that knows a level BlueZ and UPower do
/// not: `serve` it, then `set` its devices at each change.
#[derive(Clone, Default)]
pub struct Source(Arc<Mutex<Vec<Given>>>);

#[zbus::interface(name = "org.sherlockos.BatterySource1")]
impl Source {
    fn devices(&self) -> Vec<SourceDevice> {
        let given = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        given
            .iter()
            .map(|g| {
                let mut more = HashMap::new();
                if let Some(address) = g.address.as_ref()
                    && let Ok(value) =
                        OwnedValue::try_from(zbus::zvariant::Value::from(address.as_str()))
                {
                    more.insert(String::from("address"), value);
                }
                (
                    g.id.clone(),
                    g.name.clone(),
                    g.kind.id().to_owned(),
                    g.levels
                        .iter()
                        .map(|l| (l.part.id().to_owned(), l.percent, l.charging))
                        .collect(),
                    more,
                )
            })
            .collect()
    }

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

impl Source {
    /// Serves the source on `session` as `org.sherlockos.BatterySource.<program>`
    /// (`program`: letters and digits, e.g. `PhoneLink`).
    pub async fn serve(&self, session: &Connection, program: &str) -> zbus::Result<()> {
        session
            .object_server()
            .at(SOURCE_PATH, self.clone())
            .await?;
        session
            .request_name(format!("{SOURCE_PREFIX}{program}"))
            .await?;
        Ok(())
    }

    /// The devices now; the readers hear of it when they differ.
    pub async fn set(&self, session: &Connection, devices: Vec<Given>) -> zbus::Result<()> {
        {
            let mut given = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if *given == devices {
                return Ok(());
            }
            *given = devices;
        }
        let emitter = SignalEmitter::new(session, SOURCE_PATH)?;
        Self::changed(&emitter).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn value<'a>(v: impl Into<Value<'a>>) -> OwnedValue {
        OwnedValue::try_from(v.into()).unwrap()
    }

    fn upower_device(
        kind: u32,
        percent: f64,
        state: u32,
        native: &str,
        model: &str,
    ) -> HashMap<String, OwnedValue> {
        HashMap::from([
            (String::from("Type"), value(kind)),
            (String::from("Percentage"), value(percent)),
            (String::from("State"), value(state)),
            (String::from("PowerSupply"), value(false)),
            (String::from("IsPresent"), value(true)),
            (String::from("NativePath"), value(native)),
            (String::from("Model"), value(model)),
        ])
    }

    #[test]
    fn addresses_are_read_from_paths_supplies_and_addresses() {
        assert_eq!(
            address("/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5").as_deref(),
            Some("A0:B1:C2:D3:E4:F5")
        );
        assert_eq!(
            address("hid-a0:b1:c2:d3:e4:f5-battery").as_deref(),
            Some("A0:B1:C2:D3:E4:F5")
        );
        assert_eq!(
            address("a0:b1:c2:d3:e4:f5").as_deref(),
            Some("A0:B1:C2:D3:E4:F5")
        );
        assert_eq!(address("hidpp_battery_0"), None);
        assert_eq!(address("/org/bluez/hci0"), None);
        assert_eq!(address("A0:B1:C2:D3:E4"), None);
    }

    #[test]
    fn upower_gives_the_peripherals_not_the_computers_battery() {
        let mouse = upower_device(5, 42.0, 2, "hidpp_battery_0", "MX Master 3");
        let seen = of_upower("/org/freedesktop/UPower/devices/mouse_hidpp", &mouse).unwrap();
        assert_eq!(seen.kind, Kind::Mouse);
        assert_eq!(seen.name, "MX Master 3");
        assert_eq!(
            seen.levels,
            vec![Level {
                part: Part::Main,
                percent: 42,
                charging: false
            }]
        );
        assert!(seen.key.starts_with("upower:"));

        let mut laptop = upower_device(2, 80.0, 2, "BAT0", "");
        laptop.insert(String::from("PowerSupply"), value(true));
        assert_eq!(of_upower("/x", &laptop), None);
        let mains = upower_device(1, 0.0, 0, "AC", "");
        assert_eq!(of_upower("/x", &mains), None);
        let mut gone = upower_device(5, 10.0, 2, "x", "");
        gone.insert(String::from("IsPresent"), value(false));
        assert_eq!(of_upower("/x", &gone), None);
        let wrong = upower_device(6, 140.0, 2, "x", "");
        assert_eq!(of_upower("/x", &wrong), None);

        let pad = upower_device(12, 60.0, 1, "/org/bluez/hci0/dev_11_22_33_44_55_66", "Pad");
        let seen = of_upower("/y", &pad).unwrap();
        assert_eq!(seen.key, "bt:11:22:33:44:55:66");
        assert!(seen.levels[0].charging);
        assert_eq!(
            seen.bluez.as_deref(),
            Some("/org/bluez/hci0/dev_11_22_33_44_55_66")
        );
    }

    #[test]
    fn one_device_from_several_sources_keeps_the_richest_levels_and_bluezs_name() {
        let path = "/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5";
        let entry: EarbudsEntry = (
            path.to_owned(),
            String::from("apple"),
            vec![
                (String::from("left"), 82, false),
                (String::from("right"), 15, false),
                (String::from("case"), 60, true),
                (String::from("nose"), 50, false),
            ],
            Vec::new(),
            String::new(),
            (String::new(), String::new()),
        );
        let earbuds = of_earbuds(&entry).unwrap();
        let bluez = Seen {
            key: String::from("bt:A0:B1:C2:D3:E4:F5"),
            name: String::from("AirPods de Dorian"),
            kind: Kind::Headphones,
            levels: Vec::new(),
            origin: Origin::Bluez,
            bluez: Some(path.to_owned()),
        };
        let keyboard = Seen {
            key: String::from("bt:00:00:00:00:00:01"),
            name: String::from("Clavier sans batterie"),
            kind: Kind::Keyboard,
            levels: Vec::new(),
            origin: Origin::Bluez,
            bluez: None,
        };
        let phone = of_source(
            "org.sherlockos.BatterySource.PhoneLink",
            &(
                String::from("iphone"),
                String::from("iPhone"),
                String::from("phone"),
                vec![
                    (String::from("main"), 64, true),
                    (String::from("main"), 200, true),
                ],
                HashMap::new(),
            ),
        )
        .unwrap();
        let mouse = of_upower("/m", &upower_device(5, 30.0, 2, "hidpp", "Souris")).unwrap();
        let devices = merge(vec![bluez, mouse, earbuds, phone, keyboard]);
        let names: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["iPhone", "AirPods de Dorian", "Souris"]);
        let airpods = &devices[1];
        assert_eq!(airpods.kind, Kind::Earbuds);
        assert_eq!(airpods.origin, Origin::Earbuds);
        assert_eq!(airpods.levels.len(), 3, "the unknown part dropped");
        assert_eq!(airpods.lowest().unwrap().percent, 15);
        assert!(airpods.charging());
        assert_eq!(airpods.bluez.as_deref(), Some(path));
        assert_eq!(devices[0].levels.len(), 1, "the level above 100 dropped");
        assert_eq!(
            devices[0].id,
            "org.sherlockos.BatterySource.PhoneLink:iphone"
        );
    }

    #[test]
    fn a_source_with_an_address_is_one_with_bluez() {
        let more = HashMap::from([(String::from("address"), value("a0:b1:c2:d3:e4:f5"))]);
        let phone = of_source(
            "org.sherlockos.BatterySource.PhoneLink",
            &(
                String::from("1"),
                String::from("iPhone"),
                String::from("phone"),
                vec![(String::from("main"), 64, false)],
                more,
            ),
        )
        .unwrap();
        let bluez = Seen {
            key: String::from("bt:A0:B1:C2:D3:E4:F5"),
            name: String::from("iPhone de Dorian"),
            kind: Kind::Phone,
            levels: vec![Level {
                part: Part::Main,
                percent: 60,
                charging: false,
            }],
            origin: Origin::Bluez,
            bluez: Some(String::from("/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5")),
        };
        let devices = merge(vec![phone, bluez]);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "iPhone de Dorian");
        assert_eq!(devices[0].levels[0].percent, 64);
        assert!(devices[0].bluez.is_some());
    }

    #[test]
    fn kinds_have_words_and_come_from_upower_and_bluez() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_id(kind.id()), kind);
        }
        assert_eq!(Kind::from_id("toaster"), Kind::Other);
        assert_eq!(Kind::of_upower(12), Kind::Gamepad);
        assert_eq!(Kind::of_upower(13), Kind::Pen);
        use crate::bluetooth::Kind as Bluez;
        assert_eq!(Kind::of_bluetooth(Bluez::Headphones), Kind::Headphones);
        assert_eq!(Kind::of_bluetooth(Bluez::Gamepad), Kind::Gamepad);
        assert_eq!(Kind::of_bluetooth(Bluez::Watch), Kind::Watch);
    }
}
