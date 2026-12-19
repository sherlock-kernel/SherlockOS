//! The phone as touchpad and keyboard (lot AN-11): the fake phone sends KDE Connect's
//! `kdeconnect.mousepad.request` packets; the plugin drives a recording input as it drives the
//! compositor, takes the keyboard at the link and releases a drag when the phone goes.

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
mod common;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use android_link::mousepad::{self, Input, Mousepad};
use android_link::vault::Memory;
use common::fake::{Phone, Running, pair};
use kdeconnect::Packet;
use serde_json::json;

#[derive(Clone, Default)]
struct Recorded(Arc<Mutex<Vec<String>>>);

impl Recorded {
    fn push(&self, what: String) {
        self.0.lock().unwrap().push(what);
    }

    fn until(&self, count: usize) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let now = self.0.lock().unwrap().clone();
            if now.len() >= count {
                return now;
            }
            assert!(Instant::now() < deadline, "only {now:?}");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Input for Recorded {
    fn motion(&mut self, dx: f64, dy: f64) {
        self.push(format!("motion {dx} {dy}"));
    }
    fn button(&mut self, button: u32, pressed: bool) {
        self.push(format!("button {button:#x} {pressed}"));
    }
    fn scroll(&mut self, dx: f64, dy: f64) {
        self.push(format!("scroll {dx} {dy}"));
    }
    fn key(&mut self, code: u32, modifiers: u32) {
        self.push(format!("key {code} {modifiers}"));
    }
    fn text(&mut self, text: &str, modifiers: u32) {
        self.push(format!("text {text} {modifiers}"));
    }
}

#[test]
fn the_phone_moves_the_pointer_clicks_and_types() {
    let recorded = Recorded::default();
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        42_300..=42_350,
        vec![Box::new(Mousepad::new(Box::new(recorded.clone())))],
    );
    let (mut link, _) = pair(&running, &phone, &vault);

    // Linked, the phone learns its keyboard is taken.
    loop {
        let packet = Phone::receive(&mut link);
        if packet.kind == mousepad::KEYBOARD_STATE {
            assert_eq!(packet.body["state"], json!(true));
            break;
        }
    }

    for body in [
        json!({"dx": 12.0, "dy": -4.5}),
        json!({"singleclick": true}),
        json!({"scroll": true, "dx": 0.0, "dy": -20.0}),
        json!({"key": "Bonjour é", "shift": false}),
        json!({"specialKey": 1}),
        json!({"specialKey": 21, "alt": true}),
        json!({"key": "v", "ctrl": true}),
        // A drag the phone does not finish: released when it goes.
        json!({"singlehold": true}),
        json!({"dx": 30.0, "dy": 0.0}),
    ] {
        link.send(&Packet::with(mousepad::REQUEST, body)).unwrap();
    }
    let want = [
        "motion 12 -4.5",
        "button 0x110 true",
        "button 0x110 false",
        "scroll 0 -20",
        "text Bonjour é 0",
        "key 14 0",
        "key 59 4",
        "text v 2",
        "button 0x110 true",
        "motion 30 0",
    ];
    assert_eq!(recorded.until(want.len()), want);
    drop(link);
    let gone = recorded.until(want.len() + 1);
    assert_eq!(gone[want.len()], "button 0x110 false");
}
