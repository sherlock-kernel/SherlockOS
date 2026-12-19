//! A fake notification daemon on the private bus: what it was asked, and the buttons and
//! dismissals the test does.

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
    pub image: Option<String>,
    pub id: u32,
}

#[derive(Debug, Default)]
pub struct Got {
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
            quiet: hints
                .get("suppress-sound")
                .and_then(|v| bool::try_from(v).ok())
                .unwrap_or(false),
            image: hints
                .get("image-path")
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| String::try_from(v).ok()),
            id,
        });
        id
    }

    fn get_capabilities(&self) -> Vec<String> {
        ["actions", "body", "body-markup", "inline-reply"]
            .map(String::from)
            .to_vec()
    }

    fn close_notification(&self, id: u32) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .closed
            .push(id);
    }

    #[zbus(signal)]
    pub async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        key: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn notification_replied(
        emitter: &SignalEmitter<'_>,
        id: u32,
        text: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;
}

/// The daemon on `bus`, and what it was asked.
pub fn start(bus: &super::Bus) -> (zbus::Connection, Arc<Mutex<Got>>) {
    let got = Arc::new(Mutex::new(Got::default()));
    let daemon = bus.connect();
    zbus::block_on(async {
        daemon
            .object_server()
            .at(PATH, Daemon(got.clone()))
            .await
            .unwrap();
        daemon
            .request_name("org.freedesktop.Notifications")
            .await
            .unwrap();
    });
    (daemon, got)
}

/// Clicks the button `key` of the notification `id`.
pub fn click(daemon: &zbus::Connection, id: u32, key: &str) {
    let emitter = SignalEmitter::new(daemon, PATH).unwrap();
    zbus::block_on(Daemon::action_invoked(&emitter, id, key)).unwrap();
}

/// The user dismisses the notification `id`.
pub fn dismiss(daemon: &zbus::Connection, id: u32) {
    let emitter = SignalEmitter::new(daemon, PATH).unwrap();
    zbus::block_on(Daemon::notification_closed(&emitter, id, 2)).unwrap();
}

/// The user types `text` in the reply field of the notification `id`, then the desktop closes
/// it, as the daemon does.
pub fn reply(daemon: &zbus::Connection, id: u32, text: &str) {
    let emitter = SignalEmitter::new(daemon, PATH).unwrap();
    zbus::block_on(Daemon::notification_replied(&emitter, id, text)).unwrap();
    zbus::block_on(Daemon::notification_closed(&emitter, id, 2)).unwrap();
}
