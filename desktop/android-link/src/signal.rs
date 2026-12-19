//! The phone's mobile signal (ADR 0079, lot AN-05): KDE Connect's
//! `kdeconnect.connectivity_report`, which the phone sends at the link and at each change, asked
//! again with `kdeconnect.connectivity_report.request` when the link comes up. Its body:
//! `signalStrengths`, by SIM subscription, each with `networkType` (`LTE`, `5G`, `HSPA`…) and
//! `signalStrength` (0 to 4 bars). The strongest is kept; Control Room's page shows it beside
//! the phone's state. Nothing is kept once the link is over.

use std::sync::Arc;
use std::sync::mpsc::Sender;

use kdeconnect::{Own, Packet};
use serde_json::json;
use zbus::Connection;

use crate::seen::{self, Shared, Signal};
use crate::service::{Command, Event, Peer, Plugin};

pub const REPORT: &str = "kdeconnect.connectivity_report";
pub const REQUEST: &str = "kdeconnect.connectivity_report.request";

/// The longest network name kept.
const NETWORK_MAX: usize = 16;
/// The most subscriptions read (a phone has one or two SIMs).
const SUBSCRIPTIONS_MAX: usize = 8;

/// The strongest signal of a report; `None` without a SIM (an empty `signalStrengths`).
pub fn read(packet: &Packet) -> Option<Signal> {
    if packet.kind != REPORT {
        return None;
    }
    let strengths = packet.body().object("signalStrengths")?;
    strengths
        .0
        .values()
        .take(SUBSCRIPTIONS_MAX)
        .filter_map(|value| {
            let sim = value.as_object()?;
            let bars = sim.get("signalStrength")?.as_i64()?;
            let bars = u8::try_from(bars.clamp(0, 4)).ok()?;
            let network: String = sim
                .get("networkType")
                .and_then(|n| n.as_str())
                .unwrap_or_default()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | ' '))
                .take(NETWORK_MAX)
                .collect();
            let network = match network.trim() {
                "" | "Unknown" => String::new(),
                known => known.to_owned(),
            };
            Some(Signal { network, bars })
        })
        .max_by_key(|s| s.bars)
}

/// The plugin.
pub struct SignalPlugin {
    bus: Option<Connection>,
    seen: Shared,
    events: Option<Sender<Event>>,
}

impl SignalPlugin {
    /// `bus` hears `Changed` at each change; `None` in the tests that read `seen` alone.
    pub fn new(bus: Option<Connection>, seen: Shared) -> SignalPlugin {
        SignalPlugin {
            bus,
            seen,
            events: None,
        }
    }

    fn changed(&self) {
        let Some(bus) = &self.bus else { return };
        let emitted = zbus::block_on(bus.emit_signal(
            None::<()>,
            crate::bus::PATH,
            crate::bus::INTERFACE,
            "Changed",
            &(),
        ));
        if let Err(error) = emitted {
            tracing::debug!(%error, "Changed not sent");
        }
    }

    fn forget(&self, device_id: &str) {
        let removed = seen::lock(&self.seen).signals.remove(device_id).is_some();
        if removed {
            self.changed();
        }
    }
}

impl Plugin for SignalPlugin {
    fn incoming(&self) -> &'static [&'static str] {
        &[REPORT]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[REQUEST]
    }

    fn start(&mut self, _own: Arc<Own>, events: Sender<Event>) {
        self.events = Some(events);
    }

    fn linked(&mut self, peer: &Peer) {
        if let Some(events) = &self.events {
            let ask = Packet::with(REQUEST, json!({}));
            let _ = events.send(Event::Command(Command::Send(peer.id.clone(), ask)));
        }
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        let changed = {
            let mut seen = seen::lock(&self.seen);
            match read(&packet) {
                Some(signal) => {
                    seen.signals.insert(peer.id.clone(), signal.clone()) != Some(signal)
                }
                None => seen.signals.remove(&peer.id).is_some(),
            }
        };
        if changed {
            self.changed();
        }
    }

    fn unlinked(&mut self, device_id: &str) {
        self.forget(device_id);
    }

    fn unpaired(&mut self, device_id: &str) {
        self.forget(device_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(body: serde_json::Value) -> Packet {
        Packet::with(REPORT, body)
    }

    #[test]
    fn the_strongest_sim_is_kept_and_its_network_cleaned() {
        let two = report(json!({"signalStrengths": {
            "1": {"networkType": "HSPA", "signalStrength": 2},
            "6": {"networkType": "LTE", "signalStrength": 3},
        }}));
        assert_eq!(
            read(&two),
            Some(Signal {
                network: String::from("LTE"),
                bars: 3
            })
        );
        let odd = report(json!({"signalStrengths": {
            "1": {"networkType": "5G\u{202e}<b>", "signalStrength": 9},
        }}));
        assert_eq!(
            read(&odd),
            Some(Signal {
                network: String::from("5Gb"),
                bars: 4
            })
        );
        let unknown = report(json!({"signalStrengths": {
            "1": {"networkType": "Unknown", "signalStrength": -3},
        }}));
        assert_eq!(
            read(&unknown),
            Some(Signal {
                network: String::new(),
                bars: 0
            })
        );
        // No SIM: nothing to show.
        assert_eq!(read(&report(json!({"signalStrengths": {}}))), None);
        assert_eq!(read(&report(json!({}))), None);
        assert_eq!(read(&Packet::with("kdeconnect.battery", json!({}))), None);
    }
}
