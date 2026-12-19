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
    /// The phone said no (contacts: « Synchroniser les contacts » off on the iPhone).
    Refused,
    /// Notifications: the iPhone is bonded over BR/EDR only and opens no LE link, where ANCS
    /// lives. It must be paired again from the iPhone (Control Room says how).
    Classic,
    /// Notifications: the LE link is up, BlueZ asked, the iPhone does not send yet (its
    /// « Partager les notifications système » off, or its answer awaited).
    Allow,
}

impl Part {
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Waiting => "waiting",
            Self::Pairing => "pairing",
            Self::On => "on",
            Self::Unavailable => "unavailable",
            Self::Refused => "refused",
            Self::Classic => "classic",
            Self::Allow => "allow",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "off" => Self::Off,
            "pairing" => Self::Pairing,
            "on" => Self::On,
            "unavailable" => Self::Unavailable,
            "refused" => Self::Refused,
            "classic" => Self::Classic,
            "allow" => Self::Allow,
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
    pub messages: Part,
    pub contacts: Part,
    pub contacts_count: u32,
    pub calls: Part,
    /// Path, number, title, state.
    pub call_list: Vec<(String, String, String, String)>,
    pub muted: bool,
    pub audio_here: bool,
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
    /// A reply of `text` to `number`, checked already.
    Send {
        number: String,
        text: String,
    },
    /// A reply that failed, sent again.
    Retry(u64),
    /// A conversation read.
    MarkRead(String),
    Call(crate::service::CallRequest),
}

/// The served object.
pub struct Phone {
    pub state: Arc<Mutex<State>>,
    pub store: Arc<Mutex<crate::messages::Store>>,
    pub contacts: Arc<Mutex<Vec<crate::vcard::Contact>>>,
    pub requests: UnboundedSender<Request>,
}

impl Phone {
    fn call(&self, request: crate::service::CallRequest) {
        let _ = self.requests.unbounded_send(Request::Call(request));
    }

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

    /// `off`, `waiting`, `pairing`, `classic`, `allow`, `on` or `unavailable`.
    #[zbus(property(emits_changed_signal = "false"))]
    fn notifications(&self) -> String {
        self.read(|s| s.notifications.key().to_owned())
    }

    /// `off`, `waiting`, `on` or `unavailable` (no runtime folder or no adapter).
    #[zbus(property(emits_changed_signal = "false"))]
    fn messages(&self) -> String {
        self.read(|s| s.messages.key().to_owned())
    }

    /// The conversations, the most recent first: key, number, title (the contact's name or the
    /// number), last message's time (seconds since the epoch), its text, whether it went out,
    /// unread count.
    fn conversations(&self) -> Vec<(String, String, String, i64, String, bool, u32)> {
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        store
            .conversations()
            .iter()
            .map(|c| {
                let last = c.last();
                (
                    c.key.clone(),
                    c.number.clone(),
                    c.title().to_owned(),
                    last.map_or(0, |m| m.time),
                    last.map(|m| m.text.clone()).unwrap_or_default(),
                    last.is_some_and(|m| m.outgoing),
                    c.unread,
                )
            })
            .collect()
    }

    /// The messages of the conversation `key`, the oldest first: id, time, whether it went
    /// out, text, status (`received`, `sending`, `sent`, `failed`).
    fn messages_of(&self, key: &str) -> Vec<(u64, i64, bool, String, String)> {
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        store
            .conversation(key)
            .map(|c| {
                c.messages
                    .iter()
                    .map(|m| {
                        (
                            m.id,
                            m.time,
                            m.outgoing,
                            m.text.clone(),
                            m.status.key().to_owned(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A reply of `text` to `number`, through the phone. Refused when the number cannot be
    /// written to, the text is empty or too long.
    fn send(&self, number: &str, text: &str) -> zbus::fdo::Result<()> {
        crate::bmessage::reply(number, text)
            .map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))?;
        let _ = self.requests.unbounded_send(Request::Send {
            number: number.to_owned(),
            text: text.to_owned(),
        });
        Ok(())
    }

    /// A reply that failed, sent again.
    fn retry(&self, id: u64) {
        let _ = self.requests.unbounded_send(Request::Retry(id));
    }

    /// The conversation `key` read.
    fn mark_read(&self, key: &str) {
        let _ = self
            .requests
            .unbounded_send(Request::MarkRead(key.to_owned()));
    }

    /// `off`, `waiting`, `on`, `refused` (« Synchroniser les contacts » off on the iPhone) or
    /// `unavailable`.
    #[zbus(property(emits_changed_signal = "false"))]
    fn contacts(&self) -> String {
        self.read(|s| s.contacts.key().to_owned())
    }

    /// How many contacts were read.
    #[zbus(property(emits_changed_signal = "false"))]
    fn contacts_count(&self) -> u32 {
        self.read(|s| s.contacts_count)
    }

    /// The contacts whose name holds `query` (case ignored) or whose number holds its digits
    /// (two at least), by name, at most 50: name and number, one line per number.
    fn search_contacts(&self, query: &str) -> Vec<(String, String)> {
        let query = query.trim().to_lowercase();
        let digits = crate::number::digits(&query);
        let contacts = self.contacts.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found: Vec<(String, String)> = contacts
            .iter()
            .flat_map(|c| c.numbers.iter().map(move |n| (c.name.clone(), n.clone())))
            .filter(|(name, number)| {
                query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || (digits.len() >= 2 && crate::number::digits(number).contains(&digits))
            })
            .collect();
        found.sort_by_key(|(name, _)| name.to_lowercase());
        found.truncate(50);
        found
    }

    /// Every contact, by name (case ignored): its name, numbers and e-mail addresses, for
    /// « Contacts »' whole list.
    fn list_contacts(&self) -> Vec<crate::vcard::Listed> {
        let contacts = self.contacts.lock().unwrap_or_else(PoisonError::into_inner);
        crate::vcard::list(&contacts)
    }

    /// The name of `number` among the contacts, empty when none has it.
    fn contact_name(&self, number: &str) -> String {
        let contacts = self.contacts.lock().unwrap_or_else(PoisonError::into_inner);
        contacts
            .iter()
            .find(|c| c.numbers.iter().any(|n| crate::number::same(n, number)))
            .map(|c| c.name.clone())
            .unwrap_or_default()
    }

    /// `off`, `waiting` (the phone's hands-free link not up), `on` or `unavailable` (no
    /// PipeWire telephony, no adapter).
    #[zbus(property(emits_changed_signal = "false"))]
    fn calls(&self) -> String {
        self.read(|s| s.calls.key().to_owned())
    }

    /// The phone's calls: path, number (empty when hidden), title (the contact's name, the
    /// phone's, the number or « Numéro masqué »), state (`dialing`, `alerting`, `incoming`,
    /// `waiting`, `active`, `held`, `disconnected`).
    fn call_list(&self) -> Vec<(String, String, String, String)> {
        self.read(|s| s.call_list.clone())
    }

    /// Whether the microphone is muted from here during the call.
    #[zbus(property(emits_changed_signal = "false"))]
    fn muted(&self) -> bool {
        self.read(|s| s.muted)
    }

    /// Whether the call's audio is on the computer.
    #[zbus(property(emits_changed_signal = "false"))]
    fn audio_here(&self) -> bool {
        self.read(|s| s.audio_here)
    }

    /// `number` called through the phone; `InvalidArgs` when it cannot be dialled.
    fn dial(&self, number: &str) -> zbus::fdo::Result<()> {
        let number = crate::number::dialable(number)
            .filter(|n| !n.is_empty())
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("not a number".into()))?;
        self.call(crate::service::CallRequest::Dial(number));
        Ok(())
    }

    fn answer(&self, call: &str) {
        self.call(crate::service::CallRequest::Answer(call.to_owned()));
    }

    fn hangup(&self, call: &str) {
        self.call(crate::service::CallRequest::Hangup(call.to_owned()));
    }

    fn hangup_all(&self) {
        self.call(crate::service::CallRequest::HangupAll);
    }

    /// Keypad tones during a call: `0`–`9`, `*`, `#`, at most 32.
    fn send_tones(&self, tones: &str) -> zbus::fdo::Result<()> {
        if tones.is_empty()
            || tones.len() > 32
            || !tones
                .chars()
                .all(|c| c.is_ascii_digit() || c == '*' || c == '#')
        {
            return Err(zbus::fdo::Error::InvalidArgs("not keypad tones".into()));
        }
        self.call(crate::service::CallRequest::Tones(tones.to_owned()));
        Ok(())
    }

    /// The microphone muted or given back, during a call.
    fn set_muted(&self, muted: bool) {
        self.call(crate::service::CallRequest::Mute(muted));
    }

    /// The call's audio brought to the computer, when the phone kept it.
    fn move_audio_here(&self) {
        self.call(crate::service::CallRequest::AudioHere);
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
