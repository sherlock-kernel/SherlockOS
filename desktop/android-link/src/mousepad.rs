//! The phone as touchpad and keyboard (ADR 0079, lot AN-11), as KDE Connect's « Remote input »
//! and Phone Link has none: what the phone's KDE Connect sends from its touchpad screen and its
//! keyboard moves the pointer, clicks, scrolls and types on the desktop.
//!
//! Through the compositor, never uinput: `sherlock_remote_input_v1` on the shell socket
//! (`shell_protocol::remote`), which takes each request as from the machine's own mouse and
//! keyboard and refuses everything while the session is locked, the keys of the session, and
//! what is outside its lists (`docs/compositor.md`).
//!
//! KDE Connect's packets (kdeconnect-kde `plugins/mousepad/waylandremoteinput.cpp`,
//! kdeconnect-android `plugins/mousepad/MousePadPlugin.kt` and `KeyListenerView.kt`):
//!
//! - `kdeconnect.mousepad.request`, from the phone: `dx`, `dy` (a step); `singleclick`,
//!   `doubleclick`, `middleclick`, `rightclick`; `singlehold`, `singlerelease` (a drag);
//!   `scroll` with `dx`, `dy`; `key` (a text) or `specialKey` (an index in KDE Connect's table),
//!   with `ctrl`, `alt`, `shift`, `super`;
//! - `kdeconnect.mousepad.keyboardstate` `{state}`, to the phone at the link: the keyboard is
//!   taken.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use kdeconnect::{Own, Packet};
use serde_json::{Value as Json, json};

use crate::service::{Command, Event, Peer, Plugin};

pub const REQUEST: &str = "kdeconnect.mousepad.request";
pub const KEYBOARD_STATE: &str = "kdeconnect.mousepad.keyboardstate";

/// Linux's codes of the buttons.
pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;
pub const BTN_MIDDLE: u32 = 0x112;

/// The modifiers, as the protocol sums them.
pub const SHIFT: u32 = 1;
pub const CTRL: u32 = 2;
pub const ALT: u32 = 4;
pub const SUPER: u32 = 8;

/// KDE Connect's special keys, by their index (`SpecialKeysMap` of kdeconnect-kde), as Linux's
/// key codes: Backspace, Tab, Line Feed, the arrows, Page Up and Down, Home, End, Return,
/// Delete, Escape, Print, Scroll Lock, Control, Alt, Shift, Super, F1 to F12.
pub const SPECIAL_KEYS: [u32; 33] = [
    0, 14, 15, 101, 105, 103, 106, 108, 104, 109, 102, 107, 28, 111, 1, 99, 70, 29, 56, 42, 125,
    59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88,
];

/// The most characters a packet types.
pub const MAX_TEXT: usize = 256;
/// A double click's two clicks are this far apart: some toolkits take two presses of the same
/// time as one (kdeconnect-kde waits as much).
const DOUBLE_CLICK_GAP: Duration = Duration::from_millis(20);

/// The desktop's pointer and keyboard, as the plugin drives them.
pub trait Input: Send {
    fn motion(&mut self, dx: f64, dy: f64);
    fn button(&mut self, button: u32, pressed: bool);
    fn scroll(&mut self, dx: f64, dy: f64);
    /// A key by Linux's code, pressed and released with `modifiers` held.
    fn key(&mut self, code: u32, modifiers: u32);
    fn text(&mut self, text: &str, modifiers: u32);
    /// The requests sent: the end of a packet.
    fn flush(&mut self) {}
}

/// The compositor's, through the shell socket; connected when first needed, and again after
/// the compositor is gone (not more than every 2 seconds).
#[derive(Default)]
pub struct Compositor {
    connection: Option<shell_protocol::remote::RemoteInput>,
    tried: Option<Instant>,
}

impl Compositor {
    fn with(&mut self, ask: impl FnOnce(&shell_protocol::remote::RemoteInput)) {
        if self.connection.is_none()
            && self
                .tried
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
        {
            self.tried = Some(Instant::now());
            match shell_protocol::remote::RemoteInput::connect() {
                Ok(connection) => self.connection = Some(connection),
                Err(error) => tracing::info!(%error, "the phone's input not taken"),
            }
        }
        if let Some(connection) = &self.connection {
            ask(connection);
        }
    }
}

impl Input for Compositor {
    fn motion(&mut self, dx: f64, dy: f64) {
        self.with(|c| c.motion(dx, dy));
    }
    fn button(&mut self, button: u32, pressed: bool) {
        self.with(|c| c.button(button, pressed));
    }
    fn scroll(&mut self, dx: f64, dy: f64) {
        self.with(|c| c.scroll(dx, dy));
    }
    fn key(&mut self, code: u32, modifiers: u32) {
        self.with(|c| c.key(code, modifiers));
    }
    fn text(&mut self, text: &str, modifiers: u32) {
        self.with(|c| c.text(text, modifiers));
    }
    fn flush(&mut self) {
        if let Some(connection) = &mut self.connection
            && let Err(error) = connection.flush()
        {
            tracing::info!(%error, "the phone's input lost the compositor");
            self.connection = None;
        }
    }
}

enum Job {
    Linked(Peer),
    Packet(String, Packet),
    Gone(String),
}

/// The plugin.
pub struct Mousepad {
    input: Option<Box<dyn Input>>,
    jobs: Option<Sender<Job>>,
}

impl Mousepad {
    pub fn new(input: Box<dyn Input>) -> Mousepad {
        Mousepad {
            input: Some(input),
            jobs: None,
        }
    }

    fn job(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Plugin for Mousepad {
    fn incoming(&self) -> &'static [&'static str] {
        &[REQUEST]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[KEYBOARD_STATE]
    }

    fn start(&mut self, _own: Arc<Own>, events: Sender<Event>) {
        let Some(input) = self.input.take() else {
            return;
        };
        let (jobs, receiver) = channel();
        self.jobs = Some(jobs);
        std::thread::spawn(move || run(input, &events, &receiver));
    }

    fn linked(&mut self, peer: &Peer) {
        self.job(Job::Linked(peer.clone()));
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        self.job(Job::Packet(peer.id.clone(), packet));
    }

    fn unlinked(&mut self, device_id: &str) {
        self.job(Job::Gone(device_id.to_owned()));
    }

    fn unpaired(&mut self, device_id: &str) {
        self.job(Job::Gone(device_id.to_owned()));
    }
}

fn run(mut input: Box<dyn Input>, events: &Sender<Event>, jobs: &Receiver<Job>) {
    // The phones holding the left button (a drag): released when they go.
    let mut holding: Vec<String> = Vec::new();
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Linked(peer) => {
                let packet = Packet::with(KEYBOARD_STATE, json!({"state": true}));
                let _ = events.send(Event::Command(Command::Send(peer.id, packet)));
            }
            Job::Packet(device, packet) => {
                let body = &packet.body;
                let flag = |key: &str| body.get(key).and_then(Json::as_bool) == Some(true);
                if flag("singlehold") || flag("singlerelease") {
                    holding.retain(|h| *h != device);
                    if flag("singlehold") {
                        holding.push(device);
                    }
                }
                apply(input.as_mut(), &packet);
                input.flush();
            }
            Job::Gone(device) => {
                if holding.contains(&device) {
                    holding.retain(|h| *h != device);
                    if holding.is_empty() {
                        input.button(BTN_LEFT, false);
                        input.flush();
                    }
                }
            }
        }
    }
}

fn number(body: &serde_json::Map<String, Json>, key: &str) -> f64 {
    body.get(key)
        .and_then(Json::as_f64)
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// What a `kdeconnect.mousepad.request` asks, as kdeconnect-kde reads it: one gesture a packet,
/// in this order.
pub fn apply(input: &mut dyn Input, packet: &Packet) {
    let body = &packet.body;
    let flag = |key: &str| body.get(key).and_then(Json::as_bool) == Some(true);
    let click = |input: &mut dyn Input, button: u32| {
        input.button(button, true);
        input.button(button, false);
    };
    let (dx, dy) = (number(body, "dx"), number(body, "dy"));
    let key: String = body
        .get("key")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .chars()
        .filter(|c| *c != '\0')
        .take(MAX_TEXT)
        .collect();
    let special = body
        .get("specialKey")
        .and_then(Json::as_u64)
        .and_then(|i| SPECIAL_KEYS.get(usize::try_from(i).ok()?))
        .copied()
        .filter(|code| *code != 0);
    if flag("singleclick") {
        click(input, BTN_LEFT);
    } else if flag("doubleclick") {
        click(input, BTN_LEFT);
        input.flush();
        std::thread::sleep(DOUBLE_CLICK_GAP);
        click(input, BTN_LEFT);
    } else if flag("middleclick") {
        click(input, BTN_MIDDLE);
    } else if flag("rightclick") {
        click(input, BTN_RIGHT);
    } else if flag("singlehold") {
        input.button(BTN_LEFT, true);
    } else if flag("singlerelease") {
        input.button(BTN_LEFT, false);
    } else if flag("scroll") {
        input.scroll(dx, dy);
    } else if special.is_some() || !key.is_empty() {
        let modifiers = [
            ("shift", SHIFT),
            ("ctrl", CTRL),
            ("alt", ALT),
            ("super", SUPER),
        ]
        .iter()
        .filter(|(name, _)| flag(name))
        .fold(0, |sum, (_, bit)| sum | bit);
        match special {
            Some(code) => input.key(code, modifiers),
            None => input.text(&key, modifiers),
        }
    } else if dx != 0.0 || dy != 0.0 {
        input.motion(dx, dy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake(Vec<String>);

    impl Input for Fake {
        fn motion(&mut self, dx: f64, dy: f64) {
            self.0.push(format!("motion {dx} {dy}"));
        }
        fn button(&mut self, button: u32, pressed: bool) {
            self.0.push(format!("button {button:#x} {pressed}"));
        }
        fn scroll(&mut self, dx: f64, dy: f64) {
            self.0.push(format!("scroll {dx} {dy}"));
        }
        fn key(&mut self, code: u32, modifiers: u32) {
            self.0.push(format!("key {code} {modifiers}"));
        }
        fn text(&mut self, text: &str, modifiers: u32) {
            self.0.push(format!("text {text} {modifiers}"));
        }
    }

    fn sent(body: Json) -> Vec<String> {
        let mut fake = Fake::default();
        apply(&mut fake, &Packet::with(REQUEST, body));
        fake.0
    }

    #[test]
    fn each_gesture_of_the_phone_is_one_of_the_desktop() {
        assert_eq!(sent(json!({"dx": 3.5, "dy": -2})), ["motion 3.5 -2"]);
        assert_eq!(
            sent(json!({"singleclick": true})),
            ["button 0x110 true", "button 0x110 false"]
        );
        assert_eq!(sent(json!({"doubleclick": true})).len(), 4);
        assert_eq!(sent(json!({"rightclick": true}))[0], "button 0x111 true");
        assert_eq!(sent(json!({"middleclick": true}))[0], "button 0x112 true");
        assert_eq!(sent(json!({"singlehold": true})), ["button 0x110 true"]);
        assert_eq!(sent(json!({"singlerelease": true})), ["button 0x110 false"]);
        assert_eq!(
            sent(json!({"scroll": true, "dx": 0, "dy": 12})),
            ["scroll 0 12"]
        );
        // Return (12) with Shift; Super alone, as the Android application sends it.
        assert_eq!(sent(json!({"specialKey": 12, "shift": true})), ["key 28 1"]);
        assert_eq!(
            sent(json!({"specialKey": 20, "super": true})),
            ["key 125 8"]
        );
        assert_eq!(sent(json!({"key": "c", "ctrl": true})), ["text c 2"]);
        assert_eq!(sent(json!({"key": "é\u{0}"})), ["text é 0"]);
        // Outside the table, nothing; nothing either for an empty packet or a NaN.
        assert!(sent(json!({"specialKey": 33})).is_empty());
        assert!(sent(json!({"specialKey": -1})).is_empty());
        assert!(sent(json!({})).is_empty());
        let long = "x".repeat(1000);
        assert_eq!(
            sent(json!({ "key": long }))[0].len(),
            "text  0".len() + MAX_TEXT
        );
    }
}
