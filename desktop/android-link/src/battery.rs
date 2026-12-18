//! The phone's battery in the desktop's « Batteries » (ADR 0079, lot AN-06): KDE Connect's
//! `kdeconnect.battery` (`currentCharge`, `isCharging`) given to the shared surface through
//! `org.sherlockos.BatterySource1` as `org.sherlockos.BatterySource.KdeConnect` (docs/batteries.md).
//! The bar, its notifications at 20 % and 10 % and Control Room show it from there: no battery
//! interface of our own.
//!
//! A phone is listed while it is linked and has said its level; out of reach or unpaired, it
//! leaves the list. A level outside 0 to 100 (`-1`: no battery) is not listed.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use kdeconnect::{DeviceType, Own, Packet};
use system_services::batteries::{Given, Kind, Level, Part, Source};
use zbus::Connection;

use crate::service::{Event, Peer, Plugin};

pub const BATTERY: &str = "kdeconnect.battery";
/// The program's name under `org.sherlockos.BatterySource.`.
pub const PROGRAM: &str = "KdeConnect";

/// A phone's level, as it said it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Said {
    pub percent: u8,
    pub charging: bool,
}

/// The level of a `kdeconnect.battery` packet; `None` without a battery or a level out of
/// bounds.
pub fn read(packet: &Packet) -> Option<Said> {
    if packet.kind != BATTERY {
        return None;
    }
    let body = packet.body();
    let percent = u8::try_from(body.i64("currentCharge")?)
        .ok()
        .filter(|p| *p <= 100)?;
    Some(Said {
        percent,
        charging: body.bool("isCharging").unwrap_or(false),
    })
}

/// The shared surface's kind of a KDE Connect device.
pub fn kind(device: DeviceType) -> Kind {
    match device {
        DeviceType::Phone => Kind::Phone,
        DeviceType::Tablet => Kind::Tablet,
        DeviceType::Desktop | DeviceType::Laptop => Kind::Computer,
        DeviceType::Tv => Kind::Other,
    }
}

/// The plugin.
pub struct Battery {
    bus: Connection,
    source: Source,
    phones: BTreeMap<String, (Peer, Said)>,
}

impl Battery {
    pub fn new(bus: Connection) -> Battery {
        Battery {
            bus,
            source: Source::default(),
            phones: BTreeMap::new(),
        }
    }

    /// What the surface lists now.
    pub fn given(&self) -> Vec<Given> {
        self.phones
            .values()
            .map(|(peer, said)| Given {
                id: peer.id.clone(),
                name: peer.name.clone(),
                kind: kind(peer.kind),
                levels: vec![Level {
                    part: Part::Main,
                    percent: said.percent,
                    charging: said.charging,
                }],
                address: None,
            })
            .collect()
    }

    fn publish(&self) {
        if let Err(error) = zbus::block_on(self.source.set(&self.bus, self.given())) {
            tracing::info!(%error, "the phone's battery not given");
        }
    }
}

impl Plugin for Battery {
    fn incoming(&self) -> &'static [&'static str] {
        &[BATTERY]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[]
    }

    fn start(&mut self, _own: Arc<Own>, _events: Sender<Event>) {
        if let Err(error) = zbus::block_on(self.source.serve(&self.bus, PROGRAM)) {
            tracing::warn!(%error, "the batteries' source not served");
        }
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        let changed = match read(&packet) {
            Some(said) => {
                self.phones.insert(peer.id.clone(), (peer.clone(), said))
                    != Some((peer.clone(), said))
            }
            None => self.phones.remove(&peer.id).is_some(),
        };
        if changed {
            self.publish();
        }
    }

    fn unlinked(&mut self, device_id: &str) {
        if self.phones.remove(device_id).is_some() {
            self.publish();
        }
    }

    fn unpaired(&mut self, device_id: &str) {
        self.unlinked(device_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_level_and_charging_are_read_and_bounded() {
        let packet = |body| Packet::with(BATTERY, body);
        assert_eq!(
            read(&packet(
                json!({"currentCharge": 64, "isCharging": true, "thresholdEvent": 0})
            )),
            Some(Said {
                percent: 64,
                charging: true
            })
        );
        assert_eq!(
            read(&packet(json!({"currentCharge": 15}))),
            Some(Said {
                percent: 15,
                charging: false
            })
        );
        assert_eq!(read(&packet(json!({"currentCharge": -1}))), None);
        assert_eq!(read(&packet(json!({"currentCharge": 101}))), None);
        assert_eq!(read(&packet(json!({"currentCharge": "64"}))), None);
        assert_eq!(kind(DeviceType::Tablet), Kind::Tablet);
    }
}
