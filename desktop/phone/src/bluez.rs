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
        let device = &interfaces[DEVICE];
        Some(Ancs {
            device: path.to_owned(),
            name: name(device),
            paired: flag(device, "Paired"),
            connected: flag(device, "Connected"),
            notification_source: find(ancs::NOTIFICATION_SOURCE)?,
            control_point: find(ancs::CONTROL_POINT)?,
            data_source: find(ancs::DATA_SOURCE)?,
            battery: battery(interfaces),
        })
    };
    let own = view
        .phone
        .as_ref()
        .and_then(|phone| devices.iter().find(|(p, _)| *p == phone.path))
        .and_then(|(path, interfaces)| ancs_of(path, interfaces))
        .filter(|ancs| ancs.connected);
    view.ancs = own.or_else(|| {
        devices
            .iter()
            .filter_map(|(path, interfaces)| ancs_of(path, interfaces))
            .find(|ancs| ancs.connected)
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
