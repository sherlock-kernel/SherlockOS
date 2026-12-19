//! A fake notification daemon: what it was asked, and the buttons the test clicks.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

pub const PATH: &str = "/org/freedesktop/Notifications";

/// A notification asked.
#[derive(Debug, Clone)]
pub struct Asked {
    pub app: String,
    pub replaces: u32,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    pub urgency: Option<u8>,
    pub quiet: bool,
    pub resident: bool,
    pub id: u32,
}

#[derive(Debug, Default)]
pub struct Got {
    /// Says `inline-reply` among its capabilities, as the desktop's daemon (lot AN-04b).
    pub inline_reply: bool,
    pub shown: Vec<Asked>,
    pub closed: Vec<u32>,
    next: u32,
}

pub struct Daemon(pub Arc<Mutex<Got>>);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Daemon {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app: String,
        replaces: u32,
        _icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        _expire: i32,
    ) -> u32 {
        let flag = |key: &str| {
            hints
                .get(key)
                .and_then(|v| bool::try_from(v).ok())
                .unwrap_or(false)
        };
        let mut got = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let id = if replaces != 0 {
            replaces
        } else {
            got.next += 1;
            got.next
        };
        got.shown.push(Asked {
            app,
            replaces,
            summary,
            body,
            actions,
            urgency: hints.get("urgency").and_then(|v| u8::try_from(v).ok()),
            quiet: flag("suppress-sound"),
            resident: flag("resident"),
            id,
        });
        id
    }

    fn get_capabilities(&self) -> Vec<String> {
        let got = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = vec!["actions".to_owned(), "body".to_owned()];
        if got.inline_reply {
            all.push("inline-reply".to_owned());
        }
        all
    }

    fn close_notification(&self, id: u32) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .closed
            .push(id);
    }

    #[zbus(signal)]
    pub async fn notification_replied(
        emitter: &SignalEmitter<'_>,
        id: u32,
        text: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        key: &str,
    ) -> zbus::Result<()>;
}

/// The daemon on `bus`, and what it was asked.
pub fn start(bus: &mut super::Bus) -> (zbus::blocking::Connection, Arc<Mutex<Got>>) {
    let got = Arc::new(Mutex::new(Got::default()));
    let daemon = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .unwrap()
        .name("org.freedesktop.Notifications")
        .unwrap()
        .serve_at(PATH, Daemon(got.clone()))
        .unwrap()
        .build()
        .unwrap();
    bus.served.push(daemon.clone());
    (daemon, got)
}

/// Clicks the button `key` of the notification `id`.
pub fn click(daemon: &zbus::blocking::Connection, id: u32, key: &str) {
    let served = daemon.object_server().interface::<_, Daemon>(PATH).unwrap();
    zbus::block_on(Daemon::action_invoked(served.signal_emitter(), id, key)).unwrap();
}

/// Types `text` in the reply field of the notification `id`.
pub fn reply(daemon: &zbus::blocking::Connection, id: u32, text: &str) {
    let served = daemon.object_server().interface::<_, Daemon>(PATH).unwrap();
    zbus::block_on(Daemon::notification_replied(
        served.signal_emitter(),
        id,
        text,
    ))
    .unwrap();
}
