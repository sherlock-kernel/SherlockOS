//! The clipboard both ways (lot AN-07b): the fake phone paired with the service, a fake
//! desktop clipboard in place of the compositor's (whose side is tested in the compositor's
//! crate, `tests/clipboard.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

// The private bus is not needed here.
#[allow(dead_code)]
mod common;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use android_link::clipboard::{self, Clipboard, Copied, Desktop};
use android_link::vault::Memory;
use common::fake::{Phone, Running, pair};
use kdeconnect::{Link, Packet};
use serde_json::json;

/// The desktop's clipboard: what the service set, with where it came from.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Vec<(String, String)>>>);

impl Desktop for Fake {
    fn set(&mut self, text: &str, from: &str) {
        self.0
            .lock()
            .unwrap()
            .push((text.to_owned(), from.to_owned()));
    }
}

impl Fake {
    /// Waits for the desktop to be given `text`, and returns everything it was given.
    fn until(&self, text: &str) -> Vec<(String, String)> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let set = self.0.lock().unwrap().clone();
            if set.iter().any(|(t, _)| t == text) {
                return set;
            }
            assert!(Instant::now() < deadline, "never set: {text}; {set:?}");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn copy(copied: &Sender<Copied>, text: &str) -> i64 {
    let time = now_ms();
    copied
        .send(Copied {
            text: text.to_owned(),
            time,
        })
        .unwrap();
    time
}

/// The next clipboard packet the phone gets.
fn next(link: &mut Link) -> Packet {
    loop {
        let packet = Phone::receive(link);
        if packet.kind.starts_with(clipboard::CLIPBOARD) {
            return packet;
        }
    }
}

fn settings() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("android-clipboard-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("phone.conf")
}

#[test]
fn the_clipboard_goes_both_ways_unless_switched_off() {
    let file = settings();
    let desktop = Fake::default();
    let (copied, receiver) = channel();
    // Copied before the phone comes: told at the link, with when.
    let before = copy(&copied, "Bonjour");
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        42_100..=42_150,
        vec![Box::new(Clipboard::new(
            Some(file.clone()),
            Box::new(desktop.clone()),
            receiver,
        ))],
    );
    let (mut link, _) = pair(&running, &phone, &vault);
    let connect = next(&mut link);
    assert_eq!(connect.kind, clipboard::CONNECT);
    assert_eq!(connect.body.get("content"), Some(&json!("Bonjour")));
    assert_eq!(connect.body.get("timestamp"), Some(&json!(before)));

    // Copied on the desktop: to the phone.
    copy(&copied, "12 rue des Lilas");
    let sent = next(&mut link);
    assert_eq!(sent.kind, clipboard::CLIPBOARD);
    assert_eq!(sent.body.get("content"), Some(&json!("12 rue des Lilas")));

    // Copied on the phone: the desktop's, from the phone's name.
    link.send(&Packet::with(
        clipboard::CLIPBOARD,
        json!({"content": "Code 4521"}),
    ))
    .unwrap();
    let set = desktop.until("Code 4521");
    assert_eq!(set.last().unwrap().1, "Galaxy S24");
    // The same text coming back from the desktop is not sent back.
    copy(&copied, "Code 4521");
    copy(&copied, "suivant");
    assert_eq!(next(&mut link).body.get("content"), Some(&json!("suivant")));

    // At the link, the phone's clipboard is taken only if newer than ours, never when its
    // time is unknown.
    link.send(&Packet::with(
        clipboard::CONNECT,
        json!({"content": "ancien", "timestamp": 1000}),
    ))
    .unwrap();
    link.send(&Packet::with(
        clipboard::CONNECT,
        json!({"content": "inconnu", "timestamp": 0}),
    ))
    .unwrap();
    link.send(&Packet::with(
        clipboard::CONNECT,
        json!({"content": "récent", "timestamp": now_ms() + 1000}),
    ))
    .unwrap();
    // Too long, or not text: dropped, never cut.
    let long = "x".repeat(clipboard::MAX_TEXT + 1);
    link.send(&Packet::with(
        clipboard::CLIPBOARD,
        json!({"content": long}),
    ))
    .unwrap();
    link.send(&Packet::with(clipboard::CLIPBOARD, json!({"content": 42})))
        .unwrap();
    link.send(&Packet::with(
        clipboard::CLIPBOARD,
        json!({"content": "repère"}),
    ))
    .unwrap();
    let set: Vec<String> = desktop
        .until("repère")
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert_eq!(set, ["Code 4521", "récent", "repère"]);

    // Switched off in phone.conf: nothing either way.
    std::fs::write(&file, "clipboard = false\n").unwrap();
    link.send(&Packet::with(
        clipboard::CLIPBOARD,
        json!({"content": "privé"}),
    ))
    .unwrap();
    copy(&copied, "du bureau, privé");
    // Read by the worker while off; then on again, a marker each way.
    thread::sleep(Duration::from_millis(500));
    std::fs::write(&file, "clipboard = true\n").unwrap();
    link.send(&Packet::with(
        clipboard::CLIPBOARD,
        json!({"content": "de nouveau"}),
    ))
    .unwrap();
    let set = desktop.until("de nouveau");
    assert!(set.iter().all(|(text, _)| text != "privé"));
    copy(&copied, "à nouveau du bureau");
    assert_eq!(
        next(&mut link).body.get("content"),
        Some(&json!("à nouveau du bureau"))
    );
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}
