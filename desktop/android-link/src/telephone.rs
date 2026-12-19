//! The Android phone as « Téléphone » reads it (ADR 0079, lot AN-08): `org.sherlockos.Android1.Phone`
//! on the same object as `org.sherlockos.Android1`, shaped as `sherlockos-phone`'s
//! `org.sherlockos.Phone1` (ADR 0078) so that the application shows both phones with the same
//! screens. The `messages` plugin fills it from the phone's packets; what the application asks
//! goes to the phone as packets.
//!
//! - `Device`, `Messages` (`waiting` until the phone has answered once on this link, `on`),
//!   `Contacts` (the same), `ContactsCount`: properties, read at each `Changed`.
//! - `Conversations() → a(sssxsbu)`: key, number (the addresses, `, ` between them in a group),
//!   title (the contacts' names, else the addresses), the last time (seconds), the last text,
//!   whether it went out, the unread count; the most recent first.
//! - `MessagesOf(key) → a(txbssa(xsay))`: id, time, whether it went out, text, status
//!   (`received`, `sending`, `sent`, `failed`), the MMS's attachments (part, MIME type, the
//!   phone's thumbnail as PNG or JPEG bytes); the oldest first. The first read of a
//!   conversation on a link asks the phone for its history.
//! - `Send(number, text)` (a number, or the addresses of a group separated by `,`),
//!   `Retry(id)`, `MarkRead(key)`, `SaveAttachment(id, part)`: the attachment comes as a file
//!   into « Téléchargements » (`files`).
//! - `SearchContacts(query) → a(ss)`, `ListContacts() → a(sasas)`, `ContactName(number) → s`:
//!   the phone's contacts.
//! - `CallList() → a(sssbxay)` (lot AN-09, `calls`): the phone's call now, if any: number,
//!   name, `ringing` or `talking`, whether its ringer was muted from here, since (seconds), the
//!   contact's photo (JPEG, or empty). `Recent() → a(sssx)`: the calls of the session, the most
//!   recent first: number, name, `missed`, `incoming` or `outgoing`, time (seconds).
//!   `SilenceRinger()`: « Couper la sonnerie ».
//! - `Changed()`: a signal, at most every 100 ms.
//!
//! Everything is kept in memory only, per phone, and forgotten when it is unpaired.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kdeconnect::Packet;
use zbus::Connection;
use zbus::object_server::SignalEmitter;

use crate::calls::{self, CallLine, Calls, RecentLine};
use crate::messages::{self, Store};
use crate::service::{Command, Event};

pub const INTERFACE: &str = "org.sherlockos.Android1.Phone";

/// The longest a reply waits for the phone to file it before it is said failed: KDE Connect
/// gives no answer to `kdeconnect.sms.request`, only the message once in the phone's database.
pub const UNCONFIRMED_AFTER: Duration = Duration::from_secs(120);

/// A part's state, as `org.sherlockos.Phone1` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    /// Linked, nothing from the phone yet (its permission not given, or still reading).
    #[default]
    Waiting,
    On,
}

impl Part {
    pub fn key(self) -> &'static str {
        match self {
            Part::Waiting => "waiting",
            Part::On => "on",
        }
    }
}

/// What is known of one paired phone.
#[derive(Debug, Default)]
pub struct Handset {
    pub name: String,
    pub linked: bool,
    /// When it was last linked: the phone shown is the last one.
    pub since: Option<Instant>,
    pub messages: Part,
    pub contacts: Part,
    pub store: Store,
    pub calls: Calls,
}

/// The state the plugins and the bus object share.
pub struct Telephone {
    pub phones: BTreeMap<String, Handset>,
    /// The loop, to send packets; set when the plugin starts.
    pub events: Option<Sender<Event>>,
    pub unconfirmed_after: Duration,
    /// The calls' notifications, once their plugin started.
    pub calls_jobs: Option<Sender<calls::Job>>,
    changed: Sender<()>,
}

pub type Shared = Arc<Mutex<Telephone>>;

pub fn lock(shared: &Shared) -> MutexGuard<'_, Telephone> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Telephone {
    /// The shared state, and the thread that sends `Changed` on `bus`.
    pub fn new(bus: Connection) -> Shared {
        let (changed, heard) = channel();
        let shared = Arc::new(Mutex::new(Telephone {
            phones: BTreeMap::new(),
            events: None,
            unconfirmed_after: UNCONFIRMED_AFTER,
            calls_jobs: None,
            changed,
        }));
        let weak = Arc::downgrade(&shared);
        let _ = std::thread::Builder::new()
            .name("android-phone-changed".into())
            .spawn(move || signal(&bus, &heard, &weak));
        shared
    }

    /// The bus object's readers are told to read again.
    pub fn changed(&self) {
        let _ = self.changed.send(());
    }

    /// The phone « Téléphone » shows: the linked one linked last, else the one linked last.
    pub fn shown(&self) -> Option<(&String, &Handset)> {
        self.phones.iter().max_by_key(|(_, h)| (h.linked, h.since))
    }

    fn shown_mut(&mut self) -> Option<(String, &mut Handset)> {
        let id = self.shown().map(|(id, _)| id.clone())?;
        let handset = self.phones.get_mut(&id)?;
        Some((id, handset))
    }

    /// A packet to a phone, when it is linked.
    pub fn send(&self, device: &str, packet: Packet) -> bool {
        let linked = self.phones.get(device).is_some_and(|h| h.linked);
        match (&self.events, linked) {
            (Some(events), true) => events
                .send(Event::Command(Command::Send(device.to_owned(), packet)))
                .is_ok(),
            _ => false,
        }
    }

    /// The replies the phone has not filed in time, said failed: whether one was.
    fn expire(&mut self, now: Instant) -> bool {
        let after = self.unconfirmed_after;
        let mut any = false;
        for handset in self.phones.values_mut() {
            any |= handset.store.expire(now, after);
        }
        any
    }
}

/// `Changed`, once for a burst of changes (a phone answering with its 300 conversations sends
/// 300 packets); every few seconds, the replies not filed in time.
fn signal(bus: &Connection, heard: &Receiver<()>, shared: &std::sync::Weak<Mutex<Telephone>>) {
    loop {
        let emit = match heard.recv_timeout(Duration::from_secs(2)) {
            Ok(()) => {
                std::thread::sleep(Duration::from_millis(100));
                while heard.try_recv().is_ok() {}
                true
            }
            Err(RecvTimeoutError::Timeout) => match shared.upgrade() {
                Some(shared) => lock(&shared).expire(Instant::now()),
                None => return,
            },
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if emit {
            let emitted = zbus::block_on(bus.emit_signal(
                None::<()>,
                crate::bus::PATH,
                INTERFACE,
                "Changed",
                &(),
            ));
            if let Err(error) = emitted {
                tracing::debug!(%error, "the phone's Changed not sent");
            }
        }
    }
}

/// A line of `Conversations`.
pub type ConversationLine = (String, String, String, i64, String, bool, u32);
/// An attachment of `MessagesOf`: part, MIME type, thumbnail.
pub type AttachmentLine = (i64, String, Vec<u8>);
/// A line of `MessagesOf`.
pub type MessageLine = (u64, i64, bool, String, String, Vec<AttachmentLine>);

/// The object served.
pub struct PhoneObject {
    pub shared: Shared,
}

impl PhoneObject {
    fn lock(&self) -> MutexGuard<'_, Telephone> {
        lock(&self.shared)
    }
}

#[zbus::interface(name = "org.sherlockos.Android1.Phone")]
impl PhoneObject {
    /// The id of the phone shown, empty without one.
    #[zbus(property(emits_changed_signal = "false"))]
    fn device(&self) -> String {
        self.lock()
            .shown()
            .map(|(id, _)| id.clone())
            .unwrap_or_default()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn messages(&self) -> String {
        self.lock()
            .shown()
            .map(|(_, h)| h.messages.key())
            .unwrap_or("waiting")
            .to_owned()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn contacts(&self) -> String {
        self.lock()
            .shown()
            .map(|(_, h)| h.contacts.key())
            .unwrap_or("waiting")
            .to_owned()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn contacts_count(&self) -> u32 {
        self.lock()
            .shown()
            .map(|(_, h)| u32::try_from(h.store.contacts().len()).unwrap_or(u32::MAX))
            .unwrap_or(0)
    }

    fn conversations(&self) -> Vec<ConversationLine> {
        self.lock()
            .shown()
            .map(|(_, h)| h.store.conversations())
            .unwrap_or_default()
    }

    fn messages_of(&self, key: String) -> Vec<MessageLine> {
        let mut telephone = self.lock();
        let Some((id, handset)) = telephone.shown_mut() else {
            return Vec::new();
        };
        let linked = handset.linked;
        let lines = handset.store.messages_of(&key);
        let ask = linked.then(|| handset.store.ask_history(&key)).flatten();
        if let Some(packet) = ask {
            telephone.send(&id, packet);
        }
        lines
    }

    fn send(&self, number: String, text: String) -> zbus::fdo::Result<()> {
        let mut telephone = self.lock();
        let Some((id, handset)) = telephone.shown_mut() else {
            return Err(zbus::fdo::Error::Failed("no Android phone".into()));
        };
        if !handset.linked {
            return Err(zbus::fdo::Error::Failed("the phone is not linked".into()));
        }
        let packet = handset
            .store
            .send(&number, &text, Instant::now())
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("not a number or no text".into()))?;
        telephone.send(&id, packet);
        telephone.changed();
        Ok(())
    }

    fn retry(&self, id: u64) {
        let mut telephone = self.lock();
        let Some((device, handset)) = telephone.shown_mut() else {
            return;
        };
        if !handset.linked {
            return;
        }
        if let Some(packet) = handset.store.retry(id, Instant::now()) {
            telephone.send(&device, packet);
            telephone.changed();
        }
    }

    fn mark_read(&self, key: String) {
        let mut telephone = self.lock();
        if let Some((_, handset)) = telephone.shown_mut()
            && handset.store.mark_read(&key)
        {
            telephone.changed();
        }
    }

    /// The attachment `part` of the message `id`, asked of the phone: it comes as a file.
    fn save_attachment(&self, id: u64, part: i64) -> zbus::fdo::Result<()> {
        let telephone = self.lock();
        let Some((device, handset)) = telephone.shown() else {
            return Err(zbus::fdo::Error::Failed("no Android phone".into()));
        };
        let packet = handset
            .store
            .attachment_request(id, part)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("no such attachment".into()))?;
        if telephone.send(device, packet) {
            Ok(())
        } else {
            Err(zbus::fdo::Error::Failed("the phone is not linked".into()))
        }
    }

    /// The contacts whose name holds `query` (case ignored) or whose number holds its digits
    /// (two at least), by name, at most 50: name and number, one line per number.
    fn search_contacts(&self, query: String) -> Vec<(String, String)> {
        self.lock()
            .shown()
            .map(|(_, h)| messages::search(h.store.contacts(), &query))
            .unwrap_or_default()
    }

    /// Every contact, by name (case ignored): its name, numbers and e-mail addresses.
    fn list_contacts(&self) -> Vec<phone::vcard::Listed> {
        self.lock()
            .shown()
            .map(|(_, h)| phone::vcard::list(h.store.contacts()))
            .unwrap_or_default()
    }

    fn contact_name(&self, number: String) -> String {
        self.lock()
            .shown()
            .and_then(|(_, h)| h.store.name(&number).map(str::to_owned))
            .unwrap_or_default()
    }

    /// The phone's call now: none, or one.
    fn call_list(&self) -> Vec<CallLine> {
        self.lock()
            .shown()
            .and_then(|(_, h)| h.calls.now.as_ref().map(calls::Ongoing::line))
            .into_iter()
            .collect()
    }

    fn recent(&self) -> Vec<RecentLine> {
        self.lock()
            .shown()
            .map(|(_, h)| h.calls.recent.iter().map(calls::Past::line).collect())
            .unwrap_or_default()
    }

    /// « Couper la sonnerie »: the phone's ringer muted for the call that rings.
    fn silence_ringer(&self) -> zbus::fdo::Result<()> {
        let device = self.lock().shown().map(|(id, _)| id.clone());
        match device {
            Some(device) if calls::silence(&self.shared, &device) => Ok(()),
            _ => Err(zbus::fdo::Error::Failed(
                "no call rings on a linked phone".into(),
            )),
        }
    }

    #[zbus(signal)]
    pub async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}
