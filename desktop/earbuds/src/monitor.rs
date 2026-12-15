//! BlueZ hears the case opening (ADR 0073, lot EB-07b): a passive advertisement monitor on
//! Apple's « Proximity Pairing » (`org.bluez.AdvertisementMonitorManager1`, a pattern on
//! `4C 00 07` in the manufacturer data), and the devices whose manufacturer data changes.
//!
//! BlueZ 5.88 offers the monitor only when `bluetoothd` runs with its experimental interfaces:
//! without it, `register` says so and nothing is scanned; an advertisement is then heard only
//! while something else discovers (Control Room's Bluetooth page). No active scan, ever.

use std::collections::HashMap;

use futures::channel::mpsc::UnboundedSender;
use futures::stream::{BoxStream, StreamExt};
use zbus::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::bluez::{self, Objects};
use crate::case::{Heard, Known};
use crate::proximity::{self, APPLE, KIND};

pub const MANAGER: &str = "org.bluez.AdvertisementMonitorManager1";
/// The root of the service's monitors on the system bus, with its `ObjectManager`.
pub const ROOT: &str = "/org/sherlockos/earbuds";
pub const MONITOR: &str = "/org/sherlockos/earbuds/monitor0";
const DEVICE: &str = "org.bluez.Device1";

/// The monitor BlueZ calls: each device it finds goes to `found`.
pub struct Monitor {
    pub found: UnboundedSender<String>,
}

#[zbus::interface(name = "org.bluez.AdvertisementMonitor1")]
impl Monitor {
    fn release(&self) {
        tracing::info!("BlueZ released the advertisement monitor");
    }

    fn activate(&self) {
        tracing::info!("the advertisement monitor listens for cases opening");
    }

    fn device_found(&self, device: OwnedObjectPath) {
        let _ = self.found.unbounded_send(device.to_string());
    }

    fn device_lost(&self, _device: OwnedObjectPath) {}

    #[zbus(property, name = "Type")]
    fn kind(&self) -> String {
        String::from("or_patterns")
    }

    /// AD type 0xFF (manufacturer data) from its start: Apple's identifier, little-endian, then
    /// the kind.
    #[zbus(property)]
    fn patterns(&self) -> Vec<(u8, u8, Vec<u8>)> {
        let [low, high] = APPLE.to_le_bytes();
        vec![(0, 0xFF, vec![low, high, KIND])]
    }
}

/// The adapter that offers the monitor, if one does.
pub fn adapter(objects: &Objects) -> Option<String> {
    let mut found: Vec<String> = objects
        .iter()
        .filter(|(_, interfaces)| interfaces.contains_key(MANAGER))
        .map(|(path, _)| path.to_string())
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Serves the monitor on `system` and registers it with BlueZ. `Ok(false)`: BlueZ offers no
/// monitor (its experimental interfaces are off).
pub async fn register(system: &Connection, found: UnboundedSender<String>) -> zbus::Result<bool> {
    let objects = bluez::objects(system).await?;
    let Some(adapter) = adapter(&objects) else {
        return Ok(false);
    };
    let server = system.object_server();
    server.at(ROOT, zbus::fdo::ObjectManager).await?;
    server.at(MONITOR, Monitor { found }).await?;
    system
        .call_method(
            Some("org.bluez"),
            adapter.as_str(),
            Some(MANAGER),
            "RegisterMonitor",
            &(ObjectPath::try_from(ROOT)?,),
        )
        .await?;
    Ok(true)
}

/// The devices whose manufacturer data BlueZ changes, by path: what it hears while it scans.
pub async fn changes(system: &Connection) -> zbus::Result<BoxStream<'static, String>> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.bluez")?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .arg(0, DEVICE)?
        .build();
    let stream = zbus::MessageStream::for_match_rule(rule, system, Some(64)).await?;
    Ok(stream
        .filter_map(|message| async move {
            let message = message.ok()?;
            let path = message.header().path()?.to_string();
            let (_, changed, _): (String, HashMap<String, OwnedValue>, Vec<String>) =
                message.body().deserialize().ok()?;
            changed.contains_key("ManufacturerData").then_some(path)
        })
        .boxed())
}

/// Apple's manufacturer data among a device's properties, at most `proximity::MAX_LEN` bytes.
pub fn apple_data(properties: &HashMap<String, OwnedValue>) -> Option<Vec<u8>> {
    let Value::Dict(dict) = &**properties.get("ManufacturerData")? else {
        return None;
    };
    let (_, value) = dict
        .iter()
        .find(|(company, _)| matches!(company, Value::U16(APPLE)))?;
    let value = match value {
        Value::Value(inner) => &**inner,
        other => other,
    };
    let Value::Array(bytes) = value else {
        return None;
    };
    if bytes.len() > proximity::MAX_LEN {
        return None;
    }
    bytes
        .iter()
        .map(|b| match b {
            Value::U8(b) => Some(*b),
            _ => None,
        })
        .collect()
}

fn text(properties: &HashMap<String, OwnedValue>, name: &str) -> Option<String> {
    properties
        .get(name)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| String::try_from(v).ok())
}

fn flag(properties: &HashMap<String, OwnedValue>, name: &str) -> bool {
    properties
        .get(name)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

/// The device at `path` among BlueZ's `objects`, as heard, when it carries Apple's data.
pub fn heard(objects: &Objects, path: &str) -> Option<Heard> {
    let (_, interfaces) = objects.iter().find(|(p, _)| p.as_str() == path)?;
    let device = interfaces.get(DEVICE)?;
    Some(Heard {
        path: path.to_owned(),
        address: text(device, "Address")?,
        data: apple_data(device)?,
        rssi: device
            .get("RSSI")
            .and_then(|v| v.try_clone().ok())
            .and_then(|v| i16::try_from(v).ok()),
    })
}

/// BlueZ's paired devices, by path.
pub fn known(objects: &Objects) -> Vec<Known> {
    let mut found: Vec<Known> = objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let device = interfaces.get(DEVICE)?;
            if !flag(device, "Paired") {
                return None;
            }
            let address = text(device, "Address")?;
            Some(Known {
                path: path.to_string(),
                name: text(device, "Alias").unwrap_or_else(|| address.clone()),
                address,
                connected: flag(device, "Connected"),
            })
        })
        .collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Dict;

    fn device(data: Option<Vec<u8>>, paired: bool) -> HashMap<String, OwnedValue> {
        let mut device = HashMap::new();
        device.insert(
            String::from("Address"),
            OwnedValue::try_from(Value::from("70:81:94:0D:FB:AA")).unwrap(),
        );
        device.insert(String::from("Paired"), OwnedValue::from(paired));
        device.insert(String::from("RSSI"), OwnedValue::from(-52i16));
        if let Some(data) = data {
            let mut dict: HashMap<u16, Value> = HashMap::new();
            dict.insert(APPLE, Value::new(data));
            device.insert(
                String::from("ManufacturerData"),
                OwnedValue::try_from(Value::Dict(Dict::from(dict))).unwrap(),
            );
        }
        device
    }

    fn objects(entries: Vec<(&str, HashMap<String, OwnedValue>)>) -> Objects {
        entries
            .into_iter()
            .map(|(path, device)| {
                let mut interfaces = HashMap::new();
                interfaces.insert(String::from(DEVICE), device);
                (OwnedObjectPath::try_from(path).unwrap(), interfaces)
            })
            .collect()
    }

    #[test]
    fn a_device_heard_carries_apples_data_and_its_strength() {
        let objects = objects(vec![
            (
                "/org/bluez/hci0/dev_1",
                device(Some(vec![0x07, 0x19, 0x00]), false),
            ),
            ("/org/bluez/hci0/dev_2", device(None, true)),
            (
                "/org/bluez/hci0/dev_3",
                device(Some(vec![0x07; proximity::MAX_LEN + 1]), false),
            ),
        ]);
        let heard = heard(&objects, "/org/bluez/hci0/dev_1").unwrap();
        assert_eq!(heard.data, vec![0x07, 0x19, 0x00]);
        assert_eq!(heard.rssi, Some(-52));
        assert_eq!(heard.address, "70:81:94:0D:FB:AA");
        // No Apple data, too much of it, no such device.
        assert_eq!(super::heard(&objects, "/org/bluez/hci0/dev_2"), None);
        assert_eq!(super::heard(&objects, "/org/bluez/hci0/dev_3"), None);
        assert_eq!(super::heard(&objects, "/org/bluez/hci0/dev_9"), None);
        // Only the paired one is known, its address as its name without an alias.
        let known = known(&objects);
        assert_eq!(known.len(), 1);
        assert_eq!(known[0].name, "70:81:94:0D:FB:AA");
        assert!(!known[0].connected);
    }

    #[test]
    fn the_pattern_is_apples_proximity_pairing() {
        let (found, _) = futures::channel::mpsc::unbounded();
        let monitor = Monitor { found };
        assert_eq!(monitor.kind(), "or_patterns");
        assert_eq!(monitor.patterns(), vec![(0, 0xFF, vec![0x4C, 0x00, 0x07])]);
    }
}
