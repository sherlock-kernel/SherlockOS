//! The phone's mobile signal (lot AN-05): asked at the link, the fake phone's
//! `kdeconnect.connectivity_report` kept for Control Room's page (`Changed` said on a private
//! bus), forgotten when the link ends.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use android_link::seen::{self, Shared, Signal};
use android_link::signal::{self, SignalPlugin};
use android_link::vault::Memory;
use common::Bus;
use common::fake::{Phone, Running, pair};
use kdeconnect::Packet;
use serde_json::json;

fn until(seen: &Shared, what: &str, wanted: impl Fn(Option<&Signal>) -> bool, id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let now = seen::lock(seen).signals.get(id).cloned();
        if wanted(now.as_ref()) {
            return;
        }
        assert!(Instant::now() < deadline, "never: {what}; last {now:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_signal_is_asked_kept_and_forgotten() {
    let bus = Bus::start("signal");
    let vault = Memory::default();
    let phone = Phone::new();
    let seen = Shared::default();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_900..=41_950,
        vec![Box::new(SignalPlugin::new(
            Some(bus.connect()),
            seen.clone(),
        ))],
    );
    let (mut link, _) = pair(&running, &phone, &vault);
    let id = phone.id().to_owned();

    // Asked when the link comes up.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if Phone::receive(&mut link).kind == signal::REQUEST {
            break;
        }
        assert!(Instant::now() < deadline, "the report never asked");
    }

    let report = |network: &str, bars: i64| {
        Packet::with(
            signal::REPORT,
            json!({"signalStrengths": {"1": {"networkType": network, "signalStrength": bars}}}),
        )
    };
    link.send(&report("LTE", 3)).unwrap();
    until(
        &seen,
        "LTE, 3 bars",
        |s| s.is_some_and(|s| s.network == "LTE" && s.bars == 3),
        &id,
    );
    link.send(&report("5G", 4)).unwrap();
    until(&seen, "5G, 4 bars", |s| s.is_some_and(|s| s.bars == 4), &id);
    // The SIM taken out: nothing to show.
    link.send(&Packet::with(
        signal::REPORT,
        json!({"signalStrengths": {}}),
    ))
    .unwrap();
    until(&seen, "no signal", |s| s.is_none(), &id);
    link.send(&report("HSPA", 1)).unwrap();
    until(&seen, "HSPA again", |s| s.is_some(), &id);

    // Out of reach: forgotten.
    drop(link);
    until(&seen, "forgotten", |s| s.is_none(), &id);
}
