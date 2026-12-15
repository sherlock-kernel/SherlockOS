//! The case opening, the loop (ADR 0073, lot EB-07b): what BlueZ hears (`monitor`) becomes an
//! offer (`case::Watcher`), shown (`notice`); a click on « Connecter » connects the pair through
//! BlueZ, on « Appairer » opens Control Room's Bluetooth page.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Instant;

use futures::stream::{self, StreamExt};
use zbus::Connection;
use zbus::zvariant::OwnedValue;

use crate::bluez;
use crate::case::{Offer, Watcher};
use crate::monitor;
use crate::notice::{self, Clicked};
use crate::proximity::{self, Advert};

/// The offers shown kept for their buttons: the last few.
const SHOWN: usize = 8;

enum Input {
    Heard(String),
    Clicked(Clicked),
}

/// The device at `path`'s properties, from BlueZ.
async fn device(system: &Connection, path: &str) -> Option<HashMap<String, OwnedValue>> {
    let reply = system
        .call_method(
            Some("org.bluez"),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &("org.bluez.Device1",),
        )
        .await
        .ok()?;
    reply.body().deserialize().ok()
}

/// Whether Apple's `data` may make an offer: an open case, or a pair in pairing mode. Checked
/// before BlueZ's devices and the keys are read, at every advertisement of every Apple device.
fn worth_it(data: &[u8]) -> bool {
    match proximity::parse(data) {
        Ok(Advert::Paired(case)) => case.lid_open == Some(true),
        Ok(Advert::PairingMode) => true,
        Err(_) => false,
    }
}

/// Watches until a bus ends. `keys`: where the pairs' keys are (`keys::dir`); without it, only
/// pairing offers.
pub async fn run(system: Connection, session: Connection, keys: Option<PathBuf>) {
    let (found_tx, found) = futures::channel::mpsc::unbounded();
    match monitor::register(&system, found_tx).await {
        Ok(true) => tracing::info!("BlueZ listens for cases opening"),
        Ok(false) => tracing::info!(
            "BlueZ offers no advertisement monitor: a case opening is heard only while Bluetooth's page scans"
        ),
        Err(error) => tracing::warn!(%error, "no advertisement monitor"),
    }
    let changes = match monitor::changes(&system).await {
        Ok(changes) => changes,
        Err(error) => {
            tracing::warn!(%error, "BlueZ's advertisements not followed");
            stream::pending().boxed()
        }
    };
    let clicks = match notice::clicks(&session).await {
        Ok(clicks) => clicks,
        Err(error) => {
            tracing::warn!(%error, "the notifications' buttons not followed");
            stream::pending().boxed()
        }
    };
    let mut inputs = stream::select(
        stream::select(found, changes).map(Input::Heard),
        clicks.map(Input::Clicked),
    );
    let mut watcher = Watcher::default();
    let mut shown: VecDeque<(u32, Offer)> = VecDeque::new();
    while let Some(input) = inputs.next().await {
        match input {
            Input::Heard(path) => {
                let Some(properties) = device(&system, &path).await else {
                    continue;
                };
                let Some(data) = monitor::apple_data(&properties) else {
                    continue;
                };
                if !worth_it(&data) {
                    continue;
                }
                let Ok(objects) = bluez::objects(&system).await else {
                    continue;
                };
                let Some(heard) = monitor::heard(&objects, &path) else {
                    continue;
                };
                let kept = keys.as_deref().map(crate::keys::all).unwrap_or_default();
                let known = monitor::known(&objects);
                let Some(offer) = watcher.heard(&heard, &kept, &known, Instant::now()) else {
                    continue;
                };
                // The same pair's last offer is replaced, not stacked.
                let replaces = shown
                    .iter()
                    .find(|(_, o)| same_pair(o, &offer))
                    .map_or(0, |(id, _)| *id);
                match notice::show(&session, &offer, replaces).await {
                    Ok(id) => {
                        shown.retain(|(i, _)| *i != id);
                        shown.push_back((id, offer));
                        while shown.len() > SHOWN {
                            shown.pop_front();
                        }
                    }
                    Err(error) => tracing::warn!(%error, "the case opening not shown"),
                }
            }
            Input::Clicked(clicked) => {
                let Some((_, offer)) = shown.iter().find(|(id, _)| *id == clicked.id) else {
                    continue;
                };
                match (offer, clicked.key.as_str()) {
                    (Offer::Connect { path, .. }, notice::CONNECT) => {
                        tracing::info!(device = %path, "« Connecter » from the case opening");
                        if let Err(problem) =
                            system_services::bluetooth::connect(&system, path).await
                        {
                            tracing::warn!(%problem, "the earbuds not connected");
                        }
                    }
                    // The sheet of lot UX-07 takes over here once it is a shared component.
                    (Offer::Pair { .. }, notice::PAIR) => notice::open_bluetooth_page(),
                    _ => {}
                }
            }
        }
    }
}

fn same_pair(a: &Offer, b: &Offer) -> bool {
    match (a, b) {
        (Offer::Connect { path: a, .. }, Offer::Connect { path: b, .. }) => a == b,
        (Offer::Pair { .. }, Offer::Pair { .. }) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_open_case_or_pairing_mode_is_worth_reading_further() {
        let mut open = vec![
            0x07, 0x19, 0x01, 0x24, 0x20, 0x75, 0x78, 0x65, 0x01, 0x00, 0x04,
        ];
        assert!(worth_it(&open));
        open[8] = 0x09;
        assert!(!worth_it(&open));
        assert!(worth_it(&[0x07, 0x19, 0x00]));
        assert!(!worth_it(&[0x10, 0x05, 0x01]));
        assert!(!worth_it(&[]));
    }
}
