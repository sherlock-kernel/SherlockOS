//! Android phones (ADR 0079, `docs/android.md`): the session service `sherlockos-android`, which
//! speaks KDE Connect's protocol (`kdeconnect`) with the KDE Connect application on the phone.
//!
//! - `vault`: the computer's key and the paired phones' pins, in the keyring.
//! - `network`: whether the network is private (the computer visible), where the hellos go.
//! - `service`: the loop: ports, links, pairing, what the bus shows.
//! - `bus`: `org.sherlockos.Android1`.
//! - `notice`: the pairing a phone asks, as a notification.
//! - The plugins, a part of the phone each: `notifications`, `battery`, `media`, `files`,
//!   `messages` and `calls` (with `telephone`, what « Téléphone » reads), `clipboard`, `players`.
//!
//! `serve` puts them together on a session bus; the tests give their own bus, vault and
//! surroundings.

pub mod battery;
pub mod bus;
pub mod calls;
pub mod clipboard;
pub mod commands;
pub mod files;
pub mod media;
pub mod messages;
pub mod mousepad;
pub mod network;
pub mod notice;
pub mod notifications;
pub mod players;
pub mod seen;
pub mod service;
pub mod signal;
pub mod telephone;
pub mod vault;

use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use zbus::Connection;

use crate::service::{Config, Entry, Event, Observer, Plugin, Snapshot};
use crate::vault::Vault;

/// What the loop tells: the bus's signal, the pairing's notifications.
struct BusObserver {
    bus: Connection,
    notices: notice::Notices,
    events: Sender<Event>,
}

impl Observer for BusObserver {
    fn changed(&self, _: &Snapshot) {
        let emitted = zbus::block_on(self.bus.emit_signal(
            None::<()>,
            bus::PATH,
            bus::INTERFACE,
            "Changed",
            &(),
        ));
        if let Err(error) = emitted {
            tracing::debug!(%error, "Changed not sent");
        }
    }

    fn asked(&self, entry: &Entry) {
        self.notices.ask(&self.bus, entry, self.events.clone());
    }

    fn answered(&self, device_id: &str) {
        self.notices.close(&self.bus, device_id);
    }
}

/// Serves `org.sherlockos.Android1` on `bus` (already owning the name, or not: the tests) and
/// runs the loop until it ends.
/// Whether a part is switched on in `phone.conf` (the iPhone's file, ADR 0078): `part` reads
/// its switch; a missing or unreadable file leaves every part on.
pub fn switched_on(
    settings: Option<&std::path::Path>,
    part: fn(&desktop_config::phone::Config) -> bool,
) -> bool {
    settings.is_none_or(|file| {
        desktop_config::phone::Config::read_lenient(file).map_or(true, |(c, _)| part(&c))
    })
}

pub fn serve(
    bus: Connection,
    config: Config,
    vault: Arc<dyn Vault>,
    events: Sender<Event>,
    receiver: Receiver<Event>,
    plugins: Vec<Box<dyn Plugin>>,
    seen: seen::Shared,
) -> zbus::Result<()> {
    let snapshot = Arc::new(Mutex::new(Snapshot::default()));
    let object = bus::Android::new(events.clone(), snapshot.clone(), seen);
    zbus::block_on(bus.object_server().at(bus::PATH, object))?;
    let observer = BusObserver {
        bus,
        notices: notice::Notices::default(),
        events: events.clone(),
    };
    service::run(
        config,
        vault,
        events,
        receiver,
        snapshot,
        Box::new(observer),
        plugins,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_on_unless_phone_conf_switches_it_off() {
        let dir = std::env::temp_dir().join(format!("android-switch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("phone.conf");
        assert!(switched_on(None, |c| c.messages));
        assert!(switched_on(Some(&file), |c| c.messages), "no file");
        std::fs::write(&file, "messages = false\n").unwrap();
        assert!(!switched_on(Some(&file), |c| c.messages));
        assert!(switched_on(Some(&file), |c| c.calls));
        assert!(switched_on(Some(&file), |c| c.notifications));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
