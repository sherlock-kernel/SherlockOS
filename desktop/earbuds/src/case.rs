//! The case opening, what is done (ADR 0073, lot EB-07b): an advertisement heard becomes an
//! offer, « Connecter » for one's own pair, « Appairer » for a pair in pairing mode close by, at
//! most one per pair a minute. `proximity` reads the advertisement, `keys` gives the pairs' keys,
//! `monitor` makes BlueZ hear it, `notice` shows the offer.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::model::Batteries;
use crate::proximity::{self, Advert};

/// An offer is not made again for the same pair this soon.
pub const AGAIN_AFTER: Duration = Duration::from_secs(60);
/// A pair in pairing mode is offered only this close (RSSI, dBm): a neighbour's must not prompt.
/// Not measured on real AirPods.
pub const NEAR: i16 = -60;

/// A paired device BlueZ knows: its path, its address, its name, whether it is connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub path: String,
    pub address: String,
    pub name: String,
    pub connected: bool,
}

/// What an advertisement heard is: its device's path and address, Apple's manufacturer data,
/// the signal's strength when BlueZ gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub path: String,
    pub address: String,
    pub data: Vec<u8>,
    pub rssi: Option<i16>,
}

/// What the service offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// One's own pair, its case open, not connected: « Connecter » connects `path`.
    Connect {
        path: String,
        name: String,
        batteries: Batteries,
    },
    /// A pair in pairing mode, close by: « Appairer » opens Bluetooth's page. `path` is the
    /// device BlueZ heard; the sheet of lot UX-07 will pair it there.
    Pair { path: String },
}

/// The offers made, per pair, so that one is not made again before `AGAIN_AFTER`.
#[derive(Debug, Default)]
pub struct Watcher {
    offered: HashMap<String, Instant>,
}

/// The key of the offers for a pair in pairing mode: one for all of them, whose addresses change.
const PAIRING: &str = "pairing";

impl Watcher {
    /// The offer `heard` makes, given the pairs' `keys` (`keys::all`) and BlueZ's paired
    /// devices `known`.
    pub fn heard(
        &mut self,
        heard: &Heard,
        keys: &[(String, [u8; 16])],
        known: &[Known],
        now: Instant,
    ) -> Option<Offer> {
        self.offered
            .retain(|_, at| now.saturating_duration_since(*at) < AGAIN_AFTER);
        let (key, offer) = match proximity::parse(&heard.data).ok()? {
            Advert::Paired(case) => {
                if case.lid_open != Some(true) {
                    return None;
                }
                // A key of one of the pairs this computer knows resolves the address: theirs.
                let identity = keys
                    .iter()
                    .find(|(_, irk)| proximity::resolves(&heard.address, irk))
                    .map(|(address, _)| address)?;
                let device = known
                    .iter()
                    .find(|k| k.address.eq_ignore_ascii_case(identity))?;
                if device.connected {
                    return None;
                }
                (
                    device.address.to_ascii_uppercase(),
                    Offer::Connect {
                        path: device.path.clone(),
                        name: device.name.clone(),
                        batteries: case.batteries,
                    },
                )
            }
            Advert::PairingMode => {
                if heard.rssi.is_none_or(|rssi| rssi < NEAR) {
                    return None;
                }
                (
                    String::from(PAIRING),
                    Offer::Pair {
                        path: heard.path.clone(),
                    },
                )
            }
        };
        if self.offered.contains_key(&key) {
            return None;
        }
        self.offered.insert(key, now);
        Some(offer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Battery;

    /// The specification's key (Bluetooth Core, Vol 3, Part H, D.7) as AAP gives it, and an
    /// address it resolves.
    fn key() -> [u8; 16] {
        let mut irk = [
            0xec, 0x02, 0x34, 0xa3, 0x57, 0xc8, 0xad, 0x05, 0x34, 0x10, 0x10, 0xa6, 0x0a, 0x39,
            0x7d, 0x9b,
        ];
        irk.reverse();
        irk
    }
    const RESOLVED: &str = "70:81:94:0D:FB:AA";

    fn open_case() -> Vec<u8> {
        let mut data = vec![
            0x07, 0x19, 0x01, 0x24, 0x20, 0x75, 0x78, 0x65, 0x01, 0x00, 0x04,
        ];
        data.extend([0u8; 16]);
        data
    }

    fn heard(address: &str, data: Vec<u8>, rssi: Option<i16>) -> Heard {
        Heard {
            path: String::from("/org/bluez/hci0/dev_70_81_94_0D_FB_AA"),
            address: address.to_owned(),
            data,
            rssi,
        }
    }

    fn mine(connected: bool) -> Vec<Known> {
        vec![Known {
            path: String::from("/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5"),
            address: String::from("a0:b1:c2:d3:e4:f5"),
            name: String::from("AirPods de Dorian"),
            connected,
        }]
    }

    #[test]
    fn ones_own_case_open_offers_to_connect_once_a_minute() {
        let keys = vec![(String::from("A0:B1:C2:D3:E4:F5"), key())];
        let mut watcher = Watcher::default();
        let now = Instant::now();
        let offer = watcher.heard(
            &heard(RESOLVED, open_case(), Some(-80)),
            &keys,
            &mine(false),
            now,
        );
        let Some(Offer::Connect {
            path,
            name,
            batteries,
        }) = offer
        else {
            panic!("no offer: {offer:?}");
        };
        assert_eq!(path, "/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5");
        assert_eq!(name, "AirPods de Dorian");
        assert_eq!(batteries.left, Battery::new(80, false));
        // The case keeps advertising: no second offer within the minute, one after.
        let again = heard(RESOLVED, open_case(), None);
        assert_eq!(
            watcher.heard(&again, &keys, &mine(false), now + Duration::from_secs(30)),
            None
        );
        assert!(
            watcher
                .heard(
                    &again,
                    &keys,
                    &mine(false),
                    now + AGAIN_AFTER + Duration::from_secs(1)
                )
                .is_some()
        );
    }

    #[test]
    fn no_offer_for_a_neighbours_pair_a_connected_one_or_a_closed_case() {
        let keys = vec![(String::from("A0:B1:C2:D3:E4:F5"), key())];
        let now = Instant::now();
        // Another key: a neighbour's AirPods of the same model.
        let other = vec![(String::from("A0:B1:C2:D3:E4:F5"), [1u8; 16])];
        let open = heard(RESOLVED, open_case(), None);
        assert_eq!(
            Watcher::default().heard(&open, &other, &mine(false), now),
            None
        );
        // No key kept at all, or the pair forgotten by BlueZ.
        assert_eq!(
            Watcher::default().heard(&open, &[], &mine(false), now),
            None
        );
        assert_eq!(Watcher::default().heard(&open, &keys, &[], now), None);
        // Connected already.
        assert_eq!(
            Watcher::default().heard(&open, &keys, &mine(true), now),
            None
        );
        // The lid closed, or the earbud advertising out of the case.
        let mut closed = open_case();
        closed[8] = 0x09;
        let closed = heard(RESOLVED, closed, None);
        assert_eq!(
            Watcher::default().heard(&closed, &keys, &mine(false), now),
            None
        );
        let mut out = open_case();
        out[5] = 0x20;
        let out = heard(RESOLVED, out, None);
        assert_eq!(
            Watcher::default().heard(&out, &keys, &mine(false), now),
            None
        );
        // Not a case's advertisement.
        let beacon = heard(RESOLVED, vec![0x10, 0x05, 0x01, 0x18], None);
        assert_eq!(
            Watcher::default().heard(&beacon, &keys, &mine(false), now),
            None
        );
    }

    #[test]
    fn a_pair_in_pairing_mode_close_by_offers_to_pair() {
        let mut watcher = Watcher::default();
        let now = Instant::now();
        let pairing = vec![0x07, 0x19, 0x00, 0x24, 0x20];
        // Far, or without a strength: nothing.
        assert_eq!(
            watcher.heard(
                &heard("4C:11:22:33:44:55", pairing.clone(), Some(-75)),
                &[],
                &[],
                now
            ),
            None
        );
        assert_eq!(
            watcher.heard(
                &heard("4C:11:22:33:44:55", pairing.clone(), None),
                &[],
                &[],
                now
            ),
            None
        );
        let near = heard("4C:11:22:33:44:55", pairing.clone(), Some(-50));
        assert_eq!(
            watcher.heard(&near, &[], &[], now),
            Some(Offer::Pair {
                path: near.path.clone()
            })
        );
        // Its address changes: still one offer a minute.
        let moved = heard("5D:11:22:33:44:66", pairing, Some(-40));
        assert_eq!(
            watcher.heard(&moved, &[], &[], now + Duration::from_secs(5)),
            None
        );
    }
}
