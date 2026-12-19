//! The phone's battery in the shared « Batteries » (lot AN-06) and « Faire sonner »: the fake
//! phone says its level, `org.sherlockos.BatterySource.KdeConnect` gives it on a private bus.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use android_link::battery::{self, Battery};
use android_link::service::{self, Command};
use android_link::vault::Memory;
use common::Bus;
use common::fake::{Phone, Running, pair};
use kdeconnect::Packet;
use serde_json::json;
use zbus::zvariant::OwnedValue;

type Device = (
    String,
    String,
    String,
    Vec<(String, u8, bool)>,
    HashMap<String, OwnedValue>,
);

fn devices(client: &zbus::Connection) -> Vec<Device> {
    let reply = zbus::block_on(client.call_method(
        Some("org.sherlockos.BatterySource.KdeConnect"),
        "/org/sherlockos/BatterySource",
        Some("org.sherlockos.BatterySource1"),
        "Devices",
        &(),
    ));
    match reply {
        Ok(reply) => reply.body().deserialize().unwrap(),
        Err(_) => Vec::new(),
    }
}

fn until(client: &zbus::Connection, what: &str, wanted: impl Fn(&[Device]) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let now = devices(client);
        if wanted(&now) {
            return;
        }
        assert!(Instant::now() < deadline, "never: {what}; last {now:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_phones_level_and_charging_reach_the_batteries_and_it_rings() {
    let bus = Bus::start("battery");
    let client = bus.connect();
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_800..=41_850,
        vec![Box::new(Battery::new(bus.connect()))],
    );
    let (mut link, _) = pair(&running, &phone, &vault);
    let id = phone.id().to_owned();

    // The level and its charging, as the phone says them at the link and at each change.
    let level = |percent: i64, charging: bool| {
        Packet::with(
            battery::BATTERY,
            json!({"currentCharge": percent, "isCharging": charging, "thresholdEvent": 0}),
        )
    };
    link.send(&level(64, true)).unwrap();
    until(&client, "64 % charging", |d| {
        d.len() == 1
            && d[0].0 == id
            && d[0].1 == "Galaxy S24"
            && d[0].2 == "phone"
            && d[0].3 == vec![("main".to_owned(), 64, true)]
    });
    link.send(&level(63, false)).unwrap();
    until(&client, "63 % on battery", |d| {
        d.len() == 1 && d[0].3 == vec![("main".to_owned(), 63, false)]
    });
    // No battery (a tablet without one says -1): not listed.
    link.send(&level(-1, false)).unwrap();
    until(&client, "nothing listed", <[Device]>::is_empty);
    link.send(&level(50, false)).unwrap();
    until(&client, "listed again", |d| d.len() == 1);

    // « Faire sonner ».
    running.command(Command::Ring(id.clone()));
    let ring = loop {
        let packet = Phone::receive(&mut link);
        if packet.kind == service::RING {
            break packet;
        }
    };
    assert!(ring.body.is_empty());

    // Out of reach: the phone leaves the list.
    drop(link);
    until(&client, "the phone gone", <[Device]>::is_empty);
}
