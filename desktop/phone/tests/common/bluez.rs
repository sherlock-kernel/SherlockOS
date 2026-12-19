//! A fake BlueZ with a fake iPhone: the adapter and its advertising manager, the phone's
//! device and battery, and its ANCS service whose Control Point answers as an iPhone does, on
//! the Data Source, in parts.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use phone::ancs::{self, Attribute};
use zbus::message::Header;
use zbus::object_server::ObjectServer;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

pub const ADAPTER: &str = "/org/bluez/hci0";
pub const PHONE: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF";
pub const ADDRESS: &str = "AA:BB:CC:DD:EE:FF";
pub const NS: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service0010/char0011";
pub const CP: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service0010/char0014";
pub const DS: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service0010/char0017";

/// What the fake was asked.
#[derive(Debug, Default)]
pub struct Seen {
    /// The advertisements registered: their path, `Type` and `SolicitUUIDs` read back.
    pub registered: Vec<(String, String, Vec<String>)>,
    pub unregistered: Vec<String>,
    pub started: Vec<String>,
    /// The commands written to the Control Point.
    pub written: Vec<Vec<u8>>,
    pub paired: Vec<String>,
    /// The adapter's `Pairable`: false, as BlueZ leaves it without `AlwaysPairable`.
    pub pairable: bool,
}

/// The fake iPhone's notifications and applications.
#[derive(Debug, Default)]
pub struct Iphone {
    /// UID to application, title, message, positive and negative labels.
    pub notifications: HashMap<u32, (String, String, String, String, String)>,
    pub apps: HashMap<String, String>,
}

pub type Shared = (Arc<Mutex<Seen>>, Arc<Mutex<Iphone>>);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Adapter(pub Arc<Mutex<Seen>>);

#[zbus::interface(name = "org.bluez.Adapter1")]
impl Adapter {
    #[zbus(property)]
    fn powered(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn address(&self) -> String {
        "00:11:22:33:44:55".into()
    }
    #[zbus(property)]
    fn pairable(&self) -> bool {
        lock(&self.0).pairable
    }
    #[zbus(property)]
    fn set_pairable(&mut self, pairable: bool) {
        lock(&self.0).pairable = pairable;
    }
}

pub struct Advertising(pub Arc<Mutex<Seen>>);

#[zbus::interface(name = "org.bluez.LEAdvertisingManager1")]
impl Advertising {
    async fn register_advertisement(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        path: OwnedObjectPath,
        _options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(|s| s.to_owned());
        let reply = connection
            .call_method(
                sender,
                path.as_str(),
                Some("org.freedesktop.DBus.Properties"),
                "GetAll",
                &("org.bluez.LEAdvertisement1",),
            )
            .await?;
        let all: HashMap<String, OwnedValue> = reply.body().deserialize()?;
        let kind = all
            .get("Type")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok());
        let uuids = all
            .get("SolicitUUIDs")
            .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok());
        lock(&self.0).registered.push((
            path.to_string(),
            kind.unwrap_or_default(),
            uuids.unwrap_or_default(),
        ));
        Ok(())
    }

    fn unregister_advertisement(&self, path: OwnedObjectPath) {
        lock(&self.0).unregistered.push(path.to_string());
    }
}

pub struct Device {
    pub seen: Arc<Mutex<Seen>>,
    pub paired: bool,
}

#[zbus::interface(name = "org.bluez.Device1")]
impl Device {
    #[zbus(property)]
    fn address(&self) -> String {
        ADDRESS.into()
    }
    #[zbus(property)]
    fn alias(&self) -> String {
        "iPhone de Dorian".into()
    }
    #[zbus(property)]
    fn icon(&self) -> String {
        "phone".into()
    }
    #[zbus(property)]
    fn paired(&self) -> bool {
        self.paired
    }
    #[zbus(property)]
    fn connected(&self) -> bool {
        true
    }
    fn pair(&self, #[zbus(header)] header: Header<'_>) {
        lock(&self.seen)
            .paired
            .push(header.path().map(|p| p.to_string()).unwrap_or_default());
    }
}

pub struct Battery(pub u8);

#[zbus::interface(name = "org.bluez.Battery1")]
impl Battery {
    #[zbus(property)]
    fn percentage(&self) -> u8 {
        self.0
    }
}

pub struct Service;

#[zbus::interface(name = "org.bluez.GattService1")]
impl Service {
    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> String {
        ancs::SERVICE.into()
    }
}

pub struct Characteristic {
    pub uuid: &'static str,
    pub value: Vec<u8>,
    pub shared: Shared,
}

#[zbus::interface(name = "org.bluez.GattCharacteristic1")]
impl Characteristic {
    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> String {
        self.uuid.into()
    }

    #[zbus(property)]
    fn value(&self) -> Vec<u8> {
        self.value.clone()
    }

    fn start_notify(&self, #[zbus(header)] header: Header<'_>) {
        lock(&self.shared.0)
            .started
            .push(header.path().map(|p| p.to_string()).unwrap_or_default());
    }

    fn stop_notify(&self) {}

    /// The Control Point: the command recorded, the iPhone's answer sent on the Data Source in
    /// parts of 20 bytes (a small ATT MTU).
    async fn write_value(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        value: Vec<u8>,
        _options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<()> {
        lock(&self.shared.0).written.push(value.clone());
        let answer = {
            let iphone = lock(&self.shared.1);
            match value.first() {
                Some(0) if value.len() >= 5 => {
                    let uid = u32::from_le_bytes([value[1], value[2], value[3], value[4]]);
                    iphone
                        .notifications
                        .get(&uid)
                        .map(|(app, title, message, yes, no)| {
                            ancs::answer_bytes(
                                uid,
                                &[
                                    (Attribute::AppIdentifier, app),
                                    (Attribute::Title, title),
                                    (Attribute::Message, message),
                                    (Attribute::Date, "20261218T101500"),
                                    (Attribute::PositiveActionLabel, yes),
                                    (Attribute::NegativeActionLabel, no),
                                ],
                            )
                        })
                }
                Some(1) => {
                    let end = value.iter().skip(1).position(|&b| b == 0).unwrap_or(0) + 1;
                    let app = String::from_utf8_lossy(&value[1..end]).into_owned();
                    iphone
                        .apps
                        .get(&app)
                        .map(|name| ancs::app_answer_bytes(&app, name))
                }
                _ => None,
            }
        };
        if let Some(answer) = answer {
            let ds = server.interface::<_, Characteristic>(DS).await?;
            for part in answer.chunks(20) {
                ds.get_mut().await.value = part.to_vec();
                ds.get().await.value_changed(ds.signal_emitter()).await?;
            }
        }
        Ok(())
    }
}

/// The fake BlueZ.
pub struct Fake {
    pub connection: zbus::blocking::Connection,
    pub seen: Arc<Mutex<Seen>>,
    pub iphone: Arc<Mutex<Iphone>>,
}

impl Fake {
    /// BlueZ with an adapter and the paired iPhone (or not), its battery, no ANCS yet.
    pub fn start(bus: &mut super::Bus, paired: bool, battery: Option<u8>) -> Self {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let iphone = Arc::new(Mutex::new(Iphone::default()));
        let connection = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name("org.bluez")
            .unwrap()
            .serve_at("/", zbus::fdo::ObjectManager)
            .unwrap()
            .serve_at(ADAPTER, Adapter(seen.clone()))
            .unwrap()
            .serve_at(ADAPTER, Advertising(seen.clone()))
            .unwrap()
            .serve_at(
                PHONE,
                Device {
                    seen: seen.clone(),
                    paired,
                },
            )
            .unwrap()
            .build()
            .unwrap();
        if let Some(level) = battery {
            connection
                .object_server()
                .at(PHONE, Battery(level))
                .unwrap();
        }
        bus.served.push(connection.clone());
        Self {
            connection,
            seen,
            iphone,
        }
    }

    /// The iPhone's ANCS appears (the iPhone connected over BLE).
    pub fn add_ancs(&self) {
        let server = self.connection.object_server();
        server
            .at("/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service0010", Service)
            .unwrap();
        for (path, uuid) in [
            (NS, ancs::NOTIFICATION_SOURCE),
            (CP, ancs::CONTROL_POINT),
            (DS, ancs::DATA_SOURCE),
        ] {
            let characteristic = Characteristic {
                uuid,
                value: Vec::new(),
                shared: (self.seen.clone(), self.iphone.clone()),
            };
            server.at(path, characteristic).unwrap();
        }
    }

    /// The iPhone tells of a notification on its Notification Source.
    pub fn event(&self, bytes: [u8; 8]) {
        let ns = self
            .connection
            .object_server()
            .interface::<_, Characteristic>(NS)
            .unwrap();
        ns.get_mut().value = bytes.to_vec();
        let emitter = ns.signal_emitter().clone();
        zbus::block_on(ns.get().value_changed(&emitter)).unwrap();
    }

    pub fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        lock(&self.seen)
    }
}
