//! The notification before the lock (ADR 0074): « Ton téléphone s'est éloigné », « La session se
//! verrouille dans 10 s. », with « Annuler ». Urgent, so that the notification daemon shows it
//! over a window in full screen and keeps it until it is withdrawn.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;

use sherlock_ui::dynamic_lock as texts;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// The key of « Annuler ».
const CANCEL: &str = "cancel";
/// `urgency` 2: critical.
const CRITICAL: u8 = 2;

/// What shows the notification. The service takes the desktop's, the tests a fake.
pub trait Notifier {
    /// Shows it, the session locking in `seconds`.
    fn show(&mut self, seconds: u64);
    /// Takes it back, if it shows.
    fn withdraw(&mut self);
}

/// The desktop's notification daemon on the session bus.
pub struct Desktop {
    bus: Connection,
    /// The notification that shows, 0 for none: shared with the thread that hears « Annuler ».
    shown: Arc<AtomicU32>,
}

impl Desktop {
    /// Listens on `bus` for « Annuler » on its own notification, sent as `cancel` to `sender`,
    /// on a thread of its own.
    pub fn new<T: Clone + Send + 'static>(bus: Connection, sender: Sender<T>, cancel: T) -> Self {
        let shown = Arc::new(AtomicU32::new(0));
        let listening = bus.clone();
        let mine = shown.clone();
        // Subscribed here, before the first notification can show: its click is always heard.
        let subscribe = || -> zbus::Result<MessageIterator> {
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(SERVICE)?
                .member("ActionInvoked")?
                .build();
            MessageIterator::for_match_rule(rule, &listening, Some(16))
        };
        let messages = match subscribe() {
            Ok(messages) => messages,
            Err(err) => {
                tracing::warn!("dynamic-lock: the notifications' signals: {err}");
                return Self { bus, shown };
            }
        };
        std::thread::spawn(move || {
            let listen = || -> zbus::Result<()> {
                for message in messages {
                    let message = message?;
                    let Ok((id, key)) = message.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    if id != 0
                        && id == mine.load(Ordering::SeqCst)
                        && key == CANCEL
                        && sender.send(cancel.clone()).is_err()
                    {
                        break;
                    }
                }
                Ok(())
            };
            if let Err(err) = listen() {
                tracing::warn!("dynamic-lock: the notifications' signals: {err}");
            }
        });
        Self { bus, shown }
    }
}

impl Notifier for Desktop {
    fn show(&mut self, seconds: u64) {
        let actions: &[&str] = &[CANCEL, texts::CANCEL.get()];
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("urgency", Value::from(CRITICAL));
        let replaces = self.shown.load(Ordering::SeqCst);
        let body = texts::leaving_body(seconds);
        let reply = self.bus.call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(
                texts::APP.get(),
                replaces,
                "",
                texts::LEAVING.get(),
                body.as_str(),
                actions,
                hints,
                -1i32,
            ),
        );
        match reply.and_then(|r| r.body().deserialize::<u32>()) {
            Ok(id) => self.shown.store(id, Ordering::SeqCst),
            Err(err) => tracing::warn!("dynamic-lock: no notification: {err}"),
        }
    }

    fn withdraw(&mut self) {
        let id = self.shown.swap(0, Ordering::SeqCst);
        if id == 0 {
            return;
        }
        if let Err(err) = self.bus.call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "CloseNotification",
            &(id,),
        ) {
            tracing::warn!("dynamic-lock: the notification stays: {err}");
        }
    }
}
