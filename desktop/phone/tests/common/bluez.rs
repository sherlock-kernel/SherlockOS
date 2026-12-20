//! A fake BlueZ with a fake iPhone: the adapter and its advertising manager, the phone's
//! device and battery, and its ANCS service whose Control Point answers as an iPhone does, on
//! the Data Source, in parts. Its `StartNotify` is BlueZ's: without the iPhone's LE link it is
//! only queued (`Notifying` stays false), asked again it answers `InProgress`, and the link up
//! it notifies.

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
/// The iPhone's LE side as a device of its own, at a private address (no LE bond yet).
pub const LE_PHONE: &str = "/org/bluez/hci0/dev_5A_11_22_33_44_55";

/// BlueZ's errors.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
pub enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    InProgress(String),
}

/// How the fake iPhone is bonded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bond {
    /// Over LE (and BR/EDR): it opens its LE link by itself.
    Le,
    /// Over BR/EDR only (`Bearer.BREDR1`, no `Bearer.LE1`): no LE link.
    Classic,
}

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
    /// The `StartNotify`s answered `InProgress`.
    pub in_progress: Vec<String>,
    /// The iPhone's LE link is up.
    pub le_up: bool,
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
    pub address: &'static str,
    pub icon: &'static str,
}

#[zbus::interface(name = "org.bluez.Device1")]
impl Device {
    #[zbus(property)]
    fn address(&self) -> String {
        self.address.into()
    }
    #[zbus(property)]
    fn alias(&self) -> String {
        "iPhone de Dorian".into()
    }
    #[zbus(property)]
    fn icon(&self) -> String {
        self.icon.into()
    }
    #[zbus(property)]
    fn paired(&self) -> bool {
        self.paired
    }
    #[zbus(property)]
    fn connected(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn services_resolved(&self) -> bool {
        lock(&self.seen).le_up
    }
    fn pair(&self, #[zbus(header)] header: Header<'_>) {
        lock(&self.seen)
            .paired
            .push(header.path().map(|p| p.to_string()).unwrap_or_default());
    }
}

/// A device's LE side.
pub struct BearerLe {
    pub seen: Arc<Mutex<Seen>>,
    pub bonded: bool,
    /// Connected whatever the fake's LE link (the iPhone's LE side as a device of its own).
    pub always: bool,
}

#[zbus::interface(name = "org.bluez.Bearer.LE1")]
impl BearerLe {
    #[zbus(property)]
    fn bonded(&self) -> bool {
        self.bonded
    }
    #[zbus(property)]
    fn paired(&self) -> bool {
        self.bonded
    }
    #[zbus(property)]
    fn connected(&self) -> bool {
        self.always || lock(&self.seen).le_up
    }
}

/// A device's BR/EDR side.
pub struct BearerBredr;

#[zbus::interface(name = "org.bluez.Bearer.BREDR1")]
impl BearerBredr {
    #[zbus(property)]
    fn bonded(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn connected(&self) -> bool {
        true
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
    pub notifying: bool,
    /// A `StartNotify` taken without an LE link: notified once the link is up.
    pub queued: bool,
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

    #[zbus(property)]
    fn notifying(&self) -> bool {
        self.notifying
    }

    /// As BlueZ: notifying already, `Ok`; queued already, `InProgress`; no LE link, queued.
    async fn start_notify(
        &mut self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> Result<(), Error> {
        let path = header.path().map(|p| p.to_string()).unwrap_or_default();
        if self.notifying {
            return Ok(());
        }
        if self.queued {
            lock(&self.shared.0).in_progress.push(path);
            return Err(Error::InProgress("In Progress".into()));
        }
        let le_up = {
            let mut seen = lock(&self.shared.0);
            seen.started.push(path);
            seen.le_up
        };
        if le_up {
            self.notifying = true;
            self.notifying_changed(&emitter).await?;
        } else {
            self.queued = true;
        }
        Ok(())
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
    /// BlueZ with an adapter and the paired iPhone (or not), bonded over LE, its battery, no
    /// ANCS yet.
    pub fn start(bus: &mut super::Bus, paired: bool, battery: Option<u8>) -> Self {
        Self::bonded(bus, paired, battery, Bond::Le)
    }

    /// The same, bonded as `bond` says; with `Bond::Classic`, no `Bearer.LE1` (BlueZ ≥ 5.83).
    pub fn bonded(bus: &mut super::Bus, paired: bool, battery: Option<u8>, bond: Bond) -> Self {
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
                    address: ADDRESS,
                    icon: "phone",
                },
            )
            .unwrap()
            .serve_at(PHONE, BearerBredr)
            .unwrap()
            .build()
            .unwrap();
        if let Some(level) = battery {
            connection
                .object_server()
                .at(PHONE, Battery(level))
                .unwrap();
        }
        if bond == Bond::Le {
            connection
                .object_server()
                .at(
                    PHONE,
                    BearerLe {
                        seen: seen.clone(),
                        bonded: paired,
                        always: false,
                    },
                )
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
        lock(&self.seen).le_up = true;
        self.add_ancs_at(PHONE);
    }

    /// The iPhone's ANCS as BlueZ keeps it from an earlier link, without an LE link: its
    /// `StartNotify`s are only queued.
    pub fn add_cached_ancs(&self) {
        self.add_ancs_at(PHONE);
    }

    fn add_ancs_at(&self, device: &str) {
        let server = self.connection.object_server();
        server
            .at(format!("{device}/service0010").as_str(), Service)
            .unwrap();
        for (char, uuid) in [
            ("char0011", ancs::NOTIFICATION_SOURCE),
            ("char0014", ancs::CONTROL_POINT),
            ("char0017", ancs::DATA_SOURCE),
        ] {
            let characteristic = Characteristic {
                uuid,
                value: Vec::new(),
                shared: (self.seen.clone(), self.iphone.clone()),
                notifying: false,
                queued: false,
            };
            server
                .at(
                    format!("{device}/service0010/{char}").as_str(),
                    characteristic,
                )
                .unwrap();
        }
    }

    /// The iPhone's LE side connects as a device of its own, at a private address, not bonded
    /// over LE, with its ANCS.
    pub fn add_le_side(&self) {
        let server = self.connection.object_server();
        server
            .at(
                LE_PHONE,
                Device {
                    seen: self.seen.clone(),
                    paired: false,
                    address: "5A:11:22:33:44:55",
                    icon: "",
                },
            )
            .unwrap();
        server
            .at(
                LE_PHONE,
                BearerLe {
                    seen: self.seen.clone(),
                    bonded: false,
                    always: true,
                },
            )
            .unwrap();
        self.add_ancs_at(LE_PHONE);
    }

    /// The iPhone paired again over LE: its `Bearer.LE1`, bonded.
    pub fn bond_le(&self) {
        self.connection
            .object_server()
            .at(
                PHONE,
                BearerLe {
                    seen: self.seen.clone(),
                    bonded: true,
                    always: false,
                },
            )
            .unwrap();
    }

    /// The iPhone's LE link up or down: BlueZ notifies what it queued, or stops notifying and
    /// keeps the asks to notify at the next link.
    pub fn le_link(&self, up: bool) {
        lock(&self.seen).le_up = up;
        let server = self.connection.object_server();
        for path in [NS, DS] {
            let Ok(characteristic) = server.interface::<_, Characteristic>(path) else {
                continue;
            };
            let emitter = characteristic.signal_emitter().clone();
            let changed = {
                let mut c = characteristic.get_mut();
                let was = c.notifying;
                if up && c.queued {
                    c.queued = false;
                    c.notifying = true;
                } else if !up && c.notifying {
                    c.notifying = false;
                    c.queued = true;
                }
                was != c.notifying
            };
            if changed {
                zbus::block_on(characteristic.get().notifying_changed(&emitter)).unwrap();
            }
        }
        if let Ok(device) = server.interface::<_, Device>(PHONE) {
            let emitter = device.signal_emitter().clone();
            zbus::block_on(device.get().services_resolved_changed(&emitter)).unwrap();
        }
        if let Ok(bearer) = server.interface::<_, BearerLe>(PHONE) {
            let emitter = bearer.signal_emitter().clone();
            zbus::block_on(bearer.get().connected_changed(&emitter)).unwrap();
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
