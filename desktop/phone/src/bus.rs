//! `org.sherlockos.Phone1` on the session bus (ADR 0078): what the service knows of the phone,
//! for « Téléphone » and Control Room, and what they can ask of it. Its properties change
//! without `PropertiesChanged`: `Changed` says that something did, and the readers read again.

use std::sync::{Arc, Mutex, PoisonError};

use futures::channel::mpsc::UnboundedSender;
use zbus::object_server::SignalEmitter;

/// The bus name, the object and the interface.
pub const NAME: &str = "org.sherlockos.Phone";
pub const PATH: &str = "/org/sherlockos/Phone";
pub const INTERFACE: &str = "org.sherlockos.Phone1";

/// The state of a part of Phone Link.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Part {
    /// Its switch is off.
    Off,
    /// On, the phone not there yet.
    #[default]
    Waiting,
    /// A pairing asked to the user (notifications).
    Pairing,
    On,
    /// The computer cannot (no adapter, no telephony service).
    Unavailable,
}

impl Part {
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Waiting => "waiting",
            Self::Pairing => "pairing",
            Self::On => "on",
            Self::Unavailable => "unavailable",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "off" => Self::Off,
            "pairing" => Self::Pairing,
            "on" => Self::On,
            "unavailable" => Self::Unavailable,
            _ => Self::Waiting,
        }
    }
}

/// What the service publishes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// The phone's name and address, empty without a phone.
    pub phone: String,
    pub address: String,
    pub connected: bool,
    pub notifications: Part,
    /// The phone's battery, 0 to 100.
    pub battery: Option<u8>,
    /// The iPhone's applications seen: bundle identifier and name.
    pub apps: Vec<(String, String)>,
}

/// What a reader asks of the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// « Tout effacer »: what the service holds of the phone forgotten, its notifications closed.
    ClearAll,
}

/// The served object.
pub struct Phone {
    pub state: Arc<Mutex<State>>,
    pub requests: UnboundedSender<Request>,
}

impl Phone {
    fn read<T>(&self, f: impl FnOnce(&State) -> T) -> T {
        f(&self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[zbus::interface(name = "org.sherlockos.Phone1")]
impl Phone {
    #[zbus(property(emits_changed_signal = "false"))]
    fn phone(&self) -> String {
        self.read(|s| s.phone.clone())
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn address(&self) -> String {
        self.read(|s| s.address.clone())
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn connected(&self) -> bool {
        self.read(|s| s.connected)
    }

    /// `off`, `waiting`, `pairing`, `on` or `unavailable`.
    #[zbus(property(emits_changed_signal = "false"))]
    fn notifications(&self) -> String {
        self.read(|s| s.notifications.key().to_owned())
    }

    /// 0 to 100, -1 when unknown.
    #[zbus(property(emits_changed_signal = "false"))]
    fn battery(&self) -> i32 {
        self.read(|s| s.battery.map_or(-1, i32::from))
    }

    /// The iPhone's applications seen since the session began: bundle identifier and name.
    fn apps(&self) -> Vec<(String, String)> {
        self.read(|s| s.apps.clone())
    }

    /// « Tout effacer ».
    fn clear_all(&self) {
        let _ = self.requests.unbounded_send(Request::ClearAll);
    }

    /// Something changed: read again.
    #[zbus(signal)]
    pub async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}
