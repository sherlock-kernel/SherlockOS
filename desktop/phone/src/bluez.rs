//! What the service reads of BlueZ (lot PL-03): the adapter, the phone, the ANCS
//! characteristics of a paired iPhone, from one `GetManagedObjects`. Pure: the tests give it
//! objects of their own.

use std::collections::HashMap;

use desktop_config::phone::Address;
use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::ancs;

pub const SERVICE: &str = "org.bluez";
pub const ADAPTER: &str = "org.bluez.Adapter1";
pub const DEVICE: &str = "org.bluez.Device1";
pub const BATTERY: &str = "org.bluez.Battery1";
pub const ADVERTISING: &str = "org.bluez.LEAdvertisingManager1";
pub const GATT_SERVICE: &str = "org.bluez.GattService1";
pub const CHARACTERISTIC: &str = "org.bluez.GattCharacteristic1";
/// A device's LE and BR/EDR sides, each with its own `Bonded` and `Connected` (BlueZ ≥ 5.83).
pub const BEARER_LE: &str = "org.bluez.Bearer.LE1";
pub const BEARER_BREDR: &str = "org.bluez.Bearer.BREDR1";

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;
pub type Objects = HashMap<OwnedObjectPath, Interfaces>;

/// The phone, as BlueZ sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub path: String,
    pub address: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    /// `Battery1`'s level, 0 to 100.
    pub battery: Option<u8>,
    /// Its LE side: whether it is bonded and connected over LE. ANCS lives only there.
    pub le: Le,
}

/// A device's LE side, as BlueZ tells it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Le {
    /// Bonded over LE: the iPhone reconnects over LE by itself and lets ANCS be subscribed.
    pub bonded: bool,
    /// An LE link is up now.
    pub connected: bool,
    /// BlueZ says it per bearer (`Bearer.LE1`, `Bearer.BREDR1`); else read from `Device1`.
    pub known: bool,
}

impl Le {
    /// The LE side of a device: `Bearer.LE1` when BlueZ has it; a device with only
    /// `Bearer.BREDR1` has none (bonded over BR/EDR only, as a phone paired from the computer's
    /// Bluetooth settings); an older BlueZ: `Device1`'s bond, and its GATT resolved as the link.
    fn of(interfaces: &Interfaces) -> Self {
        if let Some(le) = interfaces.get(BEARER_LE) {
            return Self {
                bonded: flag(le, "Bonded") || flag(le, "Paired"),
                connected: flag(le, "Connected"),
                known: true,
            };
        }
        if interfaces.contains_key(BEARER_BREDR) {
            return Self {
                bonded: false,
                connected: false,
                known: true,
            };
        }
        let device = &interfaces[DEVICE];
        Self {
            bonded: flag(device, "Paired"),
            connected: flag(device, "Connected") && flag(device, "ServicesResolved"),
            known: false,
        }
    }
}

/// The ANCS characteristics of a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ancs {
    pub device: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub notification_source: String,
    pub control_point: String,
    pub data_source: String,
    /// That device's battery, when it serves the Battery Service.
    pub battery: Option<u8>,
    /// Its LE side.
    pub le: Le,
    /// BlueZ notifies both the Notification Source and the Data Source: the iPhone's
    /// notifications come. A `StartNotify` that BlueZ only queued (no LE link) leaves it false.
    pub notifying: bool,
}

impl Ancs {
    /// The same characteristics of the same device (its battery, name or links may differ).
    pub fn same_as(&self, other: &Ancs) -> bool {
        self.device == other.device
            && self.notification_source == other.notification_source
            && self.data_source == other.data_source
            && self.control_point == other.control_point
    }
}

/// What the service needs of BlueZ now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    /// The first adapter, and whether it is on.
    pub adapter: Option<String>,
    pub powered: bool,
    /// Whether it can advertise (`LEAdvertisingManager1`).
    pub advertises: bool,
    pub phone: Option<Phone>,
    /// The device whose ANCS is used: the phone's own, else the first connected one (an
    /// iPhone over BLE may be a device object of its own).
    pub ancs: Option<Ancs>,
}

fn property<T: TryFrom<OwnedValue>>(
    properties: &HashMap<String, OwnedValue>,
    name: &str,
) -> Option<T> {
    properties
        .get(name)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| T::try_from(v).ok())
}

fn flag(properties: &HashMap<String, OwnedValue>, name: &str) -> bool {
    property(properties, name).unwrap_or(false)
}

fn battery(interfaces: &Interfaces) -> Option<u8> {
    interfaces
        .get(BATTERY)
        .and_then(|b| property::<u8>(b, "Percentage"))
        .map(|level| level.min(100))
}

fn name(device: &HashMap<String, OwnedValue>) -> String {
    let alias: Option<String> = property(device, "Alias");
    let name = alias
        .or_else(|| property(device, "Name"))
        .unwrap_or_default();
    crate::text::one_line(&crate::text::clean_str(&name, 128))
}

/// The view of `objects`, the phone being `chosen` (`phone.conf`) or else the first paired
/// device whose icon is `phone`.
pub fn view(objects: &Objects, chosen: Option<Address>) -> View {
    let mut paths: Vec<&OwnedObjectPath> = objects.keys().collect();
    paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut view = View::default();
    if let Some(path) = paths.iter().find(|p| objects[**p].contains_key(ADAPTER)) {
        let interfaces = &objects[*path];
        view.adapter = Some(path.to_string());
        view.powered = flag(&interfaces[ADAPTER], "Powered");
        view.advertises = interfaces.contains_key(ADVERTISING);
    }
    let devices: Vec<(&str, &Interfaces)> = paths
        .iter()
        .filter(|p| objects[**p].contains_key(DEVICE))
        .map(|p| (p.as_str(), &objects[*p]))
        .collect();
    let phone = devices.iter().find(|(path, interfaces)| {
        let device = &interfaces[DEVICE];
        match chosen {
            Some(chosen) => {
                let address: Option<String> = property(device, "Address");
                address.and_then(|a| a.parse::<Address>().ok()) == Some(chosen)
                    || Address::of_path(path) == Some(chosen)
            }
            None => {
                flag(device, "Paired")
                    && property::<String>(device, "Icon").as_deref() == Some("phone")
            }
        }
    });
    view.phone = phone.map(|(path, interfaces)| {
        let device = &interfaces[DEVICE];
        Phone {
            path: (*path).to_owned(),
            address: property(device, "Address").unwrap_or_default(),
            name: name(device),
            paired: flag(device, "Paired"),
            connected: flag(device, "Connected"),
            battery: battery(interfaces),
            le: Le::of(interfaces),
        }
    });
    let ancs_of = |path: &str, interfaces: &Interfaces| -> Option<Ancs> {
        let prefix = format!("{path}/");
        let find = |uuid: &str| {
            paths.iter().find_map(|p| {
                let characteristic = objects[*p].get(CHARACTERISTIC)?;
                let found: String = property(characteristic, "UUID")?;
                (p.as_str().starts_with(&prefix) && found.eq_ignore_ascii_case(uuid))
                    .then(|| p.to_string())
            })
        };
        let notifying = |characteristic: &str| {
            objects
                .iter()
                .find(|(p, _)| p.as_str() == characteristic)
                .and_then(|(_, i)| i.get(CHARACTERISTIC))
                .is_some_and(|c| flag(c, "Notifying"))
        };
        let device = &interfaces[DEVICE];
        let notification_source = find(ancs::NOTIFICATION_SOURCE)?;
        let data_source = find(ancs::DATA_SOURCE)?;
        Some(Ancs {
            device: path.to_owned(),
            name: name(device),
            paired: flag(device, "Paired"),
            connected: flag(device, "Connected"),
            notifying: notifying(&notification_source) && notifying(&data_source),
            notification_source,
            control_point: find(ancs::CONTROL_POINT)?,
            data_source,
            battery: battery(interfaces),
            le: Le::of(interfaces),
        })
    };
    // The ANCS in use, among the connected devices that have one: the one BlueZ notifies, else
    // one over an LE link (the iPhone's LE side may be a device of its own, at a private
    // address), else the phone's own. BlueZ keeps the GATT services of a phone bonded over
    // BR/EDR from an earlier link: they are there, but nothing comes through them.
    let own = view.phone.as_ref().map(|p| p.path.as_str());
    view.ancs = devices
        .iter()
        .filter_map(|(path, interfaces)| ancs_of(path, interfaces))
        .filter(|ancs| ancs.connected)
        .min_by_key(|ancs| {
            (
                !ancs.notifying,
                !ancs.le.connected,
                Some(ancs.device.as_str()) != own,
            )
        });
    view
}

/// BlueZ's objects now.
pub async fn objects(system: &Connection) -> zbus::Result<Objects> {
    let reply = system
        .call_method(
            Some(SERVICE),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await?;
    reply.body().deserialize()
}
