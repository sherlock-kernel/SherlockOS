//! What BlueZ says of the computer's adapter and of the phone (ADR 0074): whether the adapter is
//! there and on, whether the phone is paired and linked, and why its link ended
//! (`Device1.Disconnected`). Read with `system_services::bluetooth` once its signals are listened
//! to, again at each of them, when BlueZ starts or stops, and every 5 s; the tests give a private
//! bus with a fake BlueZ.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use desktop_config::dynamic_lock::Address;
use system_services::bluetooth::{self, Bluetooth};
use zbus::Connection;
use zbus::blocking::MessageIterator;

use crate::presence::{Adapter, Lost};

/// How often BlueZ is read without a signal.
pub const READ_EVERY: Duration = Duration::from_secs(5);

/// The phone and its adapter, as BlueZ shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub adapter: Adapter,
    /// The adapter's index (`hci0` is 0), for the signal.
    pub index: Option<u16>,
    /// The phone's object path.
    pub path: Option<String>,
    pub paired: bool,
    pub connected: bool,
}

impl Phone {
    /// Without an adapter.
    pub fn missing() -> Self {
        Self {
            adapter: Adapter::Missing,
            index: None,
            path: None,
            paired: false,
            connected: false,
        }
    }

    /// `phone` in what BlueZ gave; `None` is BlueZ or its adapter absent.
    pub fn of(read: Option<&Bluetooth>, phone: Address) -> Self {
        let Some(read) = read else {
            return Self::missing();
        };
        let path = format!(
            "{}/dev_{}",
            read.adapter,
            phone.to_string().replace(':', "_")
        );
        let device = read.devices.iter().find(|d| d.path == path);
        Self {
            adapter: match read.powered {
                true => Adapter::Ready,
                false => Adapter::Off,
            },
            index: crate::radio::adapter_index(&read.adapter),
            path: Some(path),
            paired: device.is_some_and(|d| d.paired),
            connected: device.is_some_and(|d| d.connected),
        }
    }
}

/// Why the link ended, from BlueZ's reason. `held`: the service held its channel then, so an end
/// by this computer was the user's « Déconnecter », not the service's own.
pub fn reason(name: &str, held: bool) -> Lost {
    match name {
        "org.bluez.Reason.Local" if held => Lost::ByUser,
        "org.bluez.Reason.Authentication" => Lost::Forgotten,
        "org.bluez.Reason.Suspend" => Lost::Suspend,
        // Timeout (out of range), Remote (the phone's Bluetooth off), Unknown, Local without
        // the channel.
        _ => Lost::Away,
    }
}

/// What the watcher sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    Phone(Phone),
    Lost(Lost),
}

/// Watches BlueZ on `bus` for the phone `watched` names, until `sender` is closed: the phone
/// sent each time it changes, and the link's end with its reason. `held` says whether the
/// service holds its channel. Runs on three threads of its own.
///
/// BlueZ is first read once the bus sends its signals here: a change after that read is never
/// missed (a link that ends just after the phone was seen), nor waits for `READ_EVERY`.
pub fn watch(
    bus: Connection,
    watched: Arc<Mutex<Option<Address>>>,
    held: Arc<std::sync::atomic::AtomicBool>,
    sender: Sender<Seen>,
) {
    let (poke, poked) = mpsc::channel::<()>();
    let phone_path = Arc::new(Mutex::new(None::<String>));
    // Each listener says once its rule is on the bus; a listener that failed says it by going.
    let (signals_ready, signals_listening) = mpsc::channel::<()>();
    let (owner_ready, owner_listening) = mpsc::channel::<()>();

    // BlueZ's signals: any of them is a change, read again; the phone's `Disconnected` also
    // says why its link ended.
    let signals = bus.clone();
    let reasons = sender.clone();
    let path = phone_path.clone();
    let pokes = poke.clone();
    let listen = move || -> zbus::Result<()> {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(bluetooth::SERVICE)?
            .build();
        let blocking = zbus::blocking::Connection::from(signals);
        let messages = MessageIterator::for_match_rule(rule, &blocking, Some(64))?;
        let _ = signals_ready.send(());
        for message in messages {
            let message = message?;
            let header = message.header();
            let mine = header.path().is_some_and(|p| {
                path.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_deref()
                    == Some(p.as_str())
            });
            if mine
                && header
                    .member()
                    .is_some_and(|m| m.as_str() == "Disconnected")
            {
                let held = held.load(std::sync::atomic::Ordering::SeqCst);
                if let Ok((name, _)) = message.body().deserialize::<(String, String)>()
                    && reasons.send(Seen::Lost(reason(&name, held))).is_err()
                {
                    break;
                }
            }
            if pokes.send(()).is_err() {
                break;
            }
        }
        Ok(())
    };
    std::thread::spawn(move || {
        if let Err(err) = listen() {
            tracing::warn!("dynamic-lock: BlueZ's signals: {err}");
        }
    });

    // BlueZ starting or stopping: its name changes hands, read again.
    let owner = bus.clone();
    let listen = move || -> zbus::Result<()> {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.DBus")?
            .interface("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg(0, bluetooth::SERVICE)?
            .build();
        let blocking = zbus::blocking::Connection::from(owner);
        let messages = MessageIterator::for_match_rule(rule, &blocking, Some(8))?;
        let _ = owner_ready.send(());
        for message in messages {
            message?;
            if poke.send(()).is_err() {
                break;
            }
        }
        Ok(())
    };
    std::thread::spawn(move || {
        if let Err(err) = listen() {
            tracing::warn!("dynamic-lock: BlueZ's name: {err}");
        }
    });

    std::thread::spawn(move || {
        let _ = signals_listening.recv();
        let _ = owner_listening.recv();
        read_on(bus, watched, phone_path, poked, sender);
    });
}

/// Reads BlueZ at each poke and every `READ_EVERY`, and sends the phone when it changed.
fn read_on(
    bus: Connection,
    watched: Arc<Mutex<Option<Address>>>,
    path: Arc<Mutex<Option<String>>>,
    poked: Receiver<()>,
    sender: Sender<Seen>,
) {
    let mut last: Option<(Address, Phone)> = None;
    loop {
        let address = *watched.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(address) = address {
            let read = zbus::block_on(bluetooth::read(&bus)).ok();
            let phone = Phone::of(read.as_ref(), address);
            path.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone_from(&phone.path);
            let now = Some((address, phone.clone()));
            if now != last {
                if sender.send(Seen::Phone(phone)).is_err() {
                    return;
                }
                last = now;
            }
        } else {
            last = None;
        }
        match poked.recv_timeout(READ_EVERY) {
            // Signals come in bursts: one read for the burst.
            Ok(()) => while poked.try_recv().is_ok() {},
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use system_services::bluetooth::{Beacons, Device, Kind};

    const PHONE: Address = Address([0x00, 0x11, 0x22, 0xAA, 0xBB, 0xCC]);

    fn device(path: &str, paired: bool, connected: bool) -> Device {
        Device {
            path: path.to_owned(),
            name: "Téléphone de test".to_owned(),
            kind: Kind::Phone,
            paired,
            connected,
            battery: None,
            apple: false,
        }
    }

    #[test]
    fn the_phone_is_found_by_its_address_on_the_first_adapter() {
        let read = Bluetooth {
            adapter: "/org/bluez/hci1".to_owned(),
            powered: true,
            connected: 1,
            devices: vec![
                device("/org/bluez/hci1/dev_00_11_22_AA_BB_CD", true, true),
                device("/org/bluez/hci1/dev_00_11_22_AA_BB_CC", true, false),
            ],
            beacons: Beacons::default(),
        };
        let phone = Phone::of(Some(&read), PHONE);
        assert_eq!(phone.adapter, Adapter::Ready);
        assert_eq!(phone.index, Some(1));
        assert_eq!(
            phone.path.as_deref(),
            Some("/org/bluez/hci1/dev_00_11_22_AA_BB_CC")
        );
        assert!(phone.paired && !phone.connected);
        let off = Bluetooth {
            powered: false,
            devices: Vec::new(),
            ..read
        };
        let phone = Phone::of(Some(&off), PHONE);
        assert_eq!(phone.adapter, Adapter::Off);
        assert!(!phone.paired);
        assert_eq!(Phone::of(None, PHONE), Phone::missing());
    }

    #[test]
    fn bluezs_reasons() {
        assert_eq!(reason("org.bluez.Reason.Timeout", true), Lost::Away);
        assert_eq!(reason("org.bluez.Reason.Remote", true), Lost::Away);
        assert_eq!(reason("org.bluez.Reason.Unknown", true), Lost::Away);
        assert_eq!(reason("org.bluez.Reason.Local", true), Lost::ByUser);
        assert_eq!(reason("org.bluez.Reason.Local", false), Lost::Away);
        assert_eq!(
            reason("org.bluez.Reason.Authentication", false),
            Lost::Forgotten
        );
        assert_eq!(reason("org.bluez.Reason.Suspend", true), Lost::Suspend);
        assert_eq!(reason("anything", true), Lost::Away);
    }
}
