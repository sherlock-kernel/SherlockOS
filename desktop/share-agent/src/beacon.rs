//! How Android devices learn that the receiving window is open (ADR 0079, lot AN-13).
//!
//! - **mDNS** (`Mdns`): the service `_FC9F5ED42C8A._tcp` with the window's instance name, its
//!   port and its TXT `n` (the endpoint's kind and name), as NearDrop's `PROTOCOL.md` says. This
//!   is what a phone on the same network finds.
//! - **BLE** (`Ble`): the advertisement of service `FE2C` Quick Share's senders listen for, as
//!   rquickshare's, through BlueZ, for the window's length only (its `Timeout` says so to BlueZ
//!   too). Without Bluetooth, or with it off, nothing is advertised: the network is enough.
//!
//! Both stop with the window (`nearby::Beacon`). While the picker of a sending is open the same
//! advertisement is sent, and the devices are looked for by their service (`Browse`, lot AN-14).

use std::collections::HashMap;
use std::time::Duration;

use quick_share::Endpoint;
use quick_share::endpoint::SERVICE_TYPE;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::nearby::Beacon;

/// The service announced on the network for the window.
pub struct Mdns {
    daemon: mdns_sd::ServiceDaemon,
    fullname: String,
}

/// The mDNS record of `endpoint` listening on `port`: its instance name, its TXT `n`. The host
/// name is the endpoint's, not the computer's: nothing more of it is said on the network.
pub fn service(endpoint: &Endpoint, port: u16) -> Result<mdns_sd::ServiceInfo, mdns_sd::Error> {
    let host = format!(
        "sherlockos-{}.local.",
        endpoint.id_text().to_ascii_lowercase()
    );
    let txt = [("n", endpoint.txt())];
    mdns_sd::ServiceInfo::new(
        SERVICE_TYPE,
        &endpoint.service_name(),
        &host,
        (),
        port,
        &txt[..],
    )
    .map(mdns_sd::ServiceInfo::enable_addr_auto)
}

impl Mdns {
    /// Announces `endpoint` on `port` on the computer's networks.
    pub fn start(endpoint: &Endpoint, port: u16) -> Result<Mdns, mdns_sd::Error> {
        let info = service(endpoint, port)?;
        let fullname = info.get_fullname().to_owned();
        let daemon = mdns_sd::ServiceDaemon::new()?;
        daemon.register(info)?;
        tracing::info!(fullname, "Quick Share: announced on the network");
        Ok(Mdns { daemon, fullname })
    }
}

impl Beacon for Mdns {
    fn stop(self: Box<Self>) {
        // The goodbye said, a second at most, then the daemon ends.
        if let Ok(said) = self.daemon.unregister(&self.fullname) {
            let _ = said.recv_timeout(Duration::from_secs(1));
        }
        if let Ok(ended) = self.daemon.shutdown() {
            let _ = ended.recv_timeout(Duration::from_secs(1));
        }
        tracing::info!("Quick Share: no longer announced");
    }
}

/// The Quick Share devices of the network, looked for while the picker is open (lot AN-14):
/// each one resolved goes to the agent as `Command::Found`, each one gone as `Command::Lost`.
pub struct Browse {
    daemon: mdns_sd::ServiceDaemon,
}

impl Browse {
    /// Looks for devices, `own` (this computer's receiving window, if open) left out.
    pub fn start(
        commands: std::sync::mpsc::Sender<crate::controller::Command>,
        own: Option<String>,
    ) -> Result<Browse, mdns_sd::Error> {
        use crate::controller::Command;
        use crate::nearby_send::Found;
        let daemon = mdns_sd::ServiceDaemon::new()?;
        let events = daemon.browse(SERVICE_TYPE)?;
        let _ = std::thread::Builder::new()
            .name(String::from("share-browse"))
            .spawn(move || {
                while let Ok(event) = events.recv() {
                    match event {
                        mdns_sd::ServiceEvent::ServiceResolved(service) => {
                            if own.as_deref() == Some(service.get_fullname()) {
                                continue;
                            }
                            let n = service
                                .txt_properties
                                .get_property_val_str("n")
                                .map(str::to_owned);
                            let addresses: Vec<std::net::IpAddr> = service
                                .get_addresses()
                                .iter()
                                .map(mdns_sd::ScopedIp::to_ip_addr)
                                .collect();
                            let found = Found::of(
                                service.get_fullname(),
                                n.as_deref(),
                                &addresses,
                                service.get_port(),
                            );
                            if let Some(found) = found {
                                tracing::info!(name = found.name, "Quick Share: a device found");
                                if commands.send(Command::Found(found)).is_err() {
                                    break;
                                }
                            }
                        }
                        mdns_sd::ServiceEvent::ServiceRemoved(_, fullname) => {
                            if commands.send(Command::Lost(fullname)).is_err() {
                                break;
                            }
                        }
                        mdns_sd::ServiceEvent::SearchStopped(_) => break,
                        _ => {}
                    }
                }
            });
        Ok(Browse { daemon })
    }
}

impl Beacon for Browse {
    fn stop(self: Box<Self>) {
        let _ = self.daemon.stop_browse(SERVICE_TYPE);
        if let Ok(ended) = self.daemon.shutdown() {
            let _ = ended.recv_timeout(Duration::from_secs(1));
        }
    }
}

/// Where the advertisement is served for BlueZ to read.
pub const BLE_PATH: &str = "/org/sherlockos/share/quickshare";
/// Quick Share's 16-bit service, in BlueZ's long form.
pub const BLE_SERVICE: &str = "0000fe2c-0000-1000-8000-00805f9b34fb";
/// The service data of the advertisement, as rquickshare sends it.
pub const BLE_DATA: [u8; 24] = [
    0xfc, 0x12, 0x8e, 0x01, 0x42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xbf, 0x2d, 0x5b, 0xa0, 0xe1, 0xd8,
    0x75, 0x24, 0xca, 0x00,
];

const BLUEZ: &str = "org.bluez";
const ADVERTISING: &str = "org.bluez.LEAdvertisingManager1";
const ADAPTER: &str = "org.bluez.Adapter1";

/// `org.bluez.LEAdvertisement1`: a broadcast with Quick Share's service data.
struct Advertisement {
    seconds: u16,
}

#[zbus::interface(name = "org.bluez.LEAdvertisement1")]
impl Advertisement {
    fn release(&self) {
        tracing::info!("Quick Share: BlueZ released the advertisement");
    }

    #[zbus(property(emits_changed_signal = "const"), name = "Type")]
    fn kind(&self) -> String {
        "broadcast".to_owned()
    }

    #[zbus(property(emits_changed_signal = "const"), name = "ServiceData")]
    fn service_data(&self) -> HashMap<String, OwnedValue> {
        let data = OwnedValue::try_from(Value::from(BLE_DATA.to_vec()));
        data.map(|data| HashMap::from([(BLE_SERVICE.to_owned(), data)]))
            .unwrap_or_default()
    }

    /// BlueZ withdraws it by itself then, whatever happens to the agent.
    #[zbus(property(emits_changed_signal = "const"), name = "Timeout")]
    fn timeout(&self) -> u16 {
        self.seconds
    }
}

/// The advertisement registered with an adapter.
pub struct Ble {
    bus: zbus::blocking::Connection,
    adapter: OwnedObjectPath,
}

/// The first powered adapter that can advertise.
fn adapter(bus: &zbus::blocking::Connection) -> Option<OwnedObjectPath> {
    type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;
    let reply = bus
        .call_method(
            Some(BLUEZ),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .ok()?;
    let objects: Objects = reply.body().deserialize().ok()?;
    let mut adapters: Vec<OwnedObjectPath> = objects
        .into_iter()
        .filter(|(_, interfaces)| {
            interfaces.contains_key(ADVERTISING)
                && interfaces
                    .get(ADAPTER)
                    .and_then(|adapter| adapter.get("Powered"))
                    .and_then(|powered| bool::try_from(powered).ok())
                    == Some(true)
        })
        .map(|(path, _)| path)
        .collect();
    adapters.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    adapters.into_iter().next()
}

impl Ble {
    /// Advertises for `length` on the system's Bluetooth; `None` without a powered adapter.
    pub fn start(length: Duration) -> Option<Ble> {
        let bus = zbus::blocking::connection::Builder::system()
            .ok()?
            .build()
            .ok()?;
        Ble::start_on(bus, length)
    }

    /// The same on `bus` (the tests' fake BlueZ).
    pub fn start_on(bus: zbus::blocking::Connection, length: Duration) -> Option<Ble> {
        let adapter = adapter(&bus)?;
        let seconds = u16::try_from(length.as_secs()).unwrap_or(u16::MAX).max(1);
        if let Err(error) = bus.object_server().at(BLE_PATH, Advertisement { seconds }) {
            tracing::info!(%error, "Quick Share: no BLE advertisement");
            return None;
        }
        let options: HashMap<&str, Value<'_>> = HashMap::new();
        let path = ObjectPath::try_from(BLE_PATH).ok()?;
        match bus.call_method(
            Some(BLUEZ),
            adapter.as_str(),
            Some(ADVERTISING),
            "RegisterAdvertisement",
            &(path, options),
        ) {
            Ok(_) => {
                tracing::info!(
                    adapter = adapter.as_str(),
                    "Quick Share: advertised over BLE"
                );
                Some(Ble { bus, adapter })
            }
            Err(error) => {
                tracing::info!(%error, "Quick Share: BlueZ did not take the advertisement");
                None
            }
        }
    }
}

impl Beacon for Ble {
    fn stop(self: Box<Self>) {
        if let Ok(path) = ObjectPath::try_from(BLE_PATH) {
            let _ = self.bus.call_method(
                Some(BLUEZ),
                self.adapter.as_str(),
                Some(ADVERTISING),
                "UnregisterAdvertisement",
                &(path,),
            );
        }
        let _ = self
            .bus
            .object_server()
            .remove::<Advertisement, _>(BLE_PATH);
        tracing::info!("Quick Share: no longer advertised over BLE");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quick_share::{Kind, Peer};

    /// The record a phone reads: Quick Share's type, the window's instance name and port, its
    /// TXT `n` naming the computer as a laptop; no daemon started, nothing sent.
    #[test]
    fn the_window_is_announced_as_quick_shares_service() {
        let endpoint = Endpoint::new("Bureau de Camille", Kind::Laptop);
        let info = service(&endpoint, 41_234).expect("a record");
        assert_eq!(info.get_type(), SERVICE_TYPE);
        assert_eq!(
            info.get_fullname(),
            format!("{}.{SERVICE_TYPE}", endpoint.service_name())
        );
        assert_eq!(info.get_port(), 41_234);
        assert!(
            info.get_hostname().starts_with("sherlockos-"),
            "{}",
            info.get_hostname()
        );
        let n = info.get_property_val_str("n").expect("its TXT");
        let peer = Peer::from_txt(n).expect("readable");
        assert_eq!(peer.kind, Kind::Laptop);
        assert_eq!(peer.name.as_deref(), Some("Bureau de Camille"));
        assert_eq!(
            quick_share::endpoint::endpoint_of_service(info.get_fullname()),
            Some(endpoint.id)
        );
    }

    #[test]
    fn the_ble_data_is_quick_shares() {
        assert_eq!(BLE_SERVICE[4..8].to_ascii_uppercase(), "FE2C");
        assert_eq!(BLE_DATA[..4], [0xfc, 0x12, 0x8e, 0x01]);
    }
}
