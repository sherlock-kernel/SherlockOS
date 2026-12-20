//! The phones as « Téléphone » sees them: `sherlockos-phone`'s `org.sherlockos.Phone1` (the
//! iPhone over Bluetooth, `docs/phone.md`) and `sherlockos-android`'s
//! `org.sherlockos.Android1.Phone` (an Android phone through KDE Connect, `docs/android.md`,
//! lot AN-08), both on the session bus, read whole at start and at each `Changed`, their
//! methods called off the interface thread. Nothing is kept here: what the services say is
//! shown, then read again.
//!
//! Both give the same shapes (conversations, messages, contacts), so that the window shows
//! either phone with the same screens. The calls are HFP's (`Phone1`) whichever phone is
//! shown: KDE Connect cannot dial nor answer.

use iced::futures::StreamExt;
use iced::futures::stream::{self, BoxStream};
use phone::bus::{INTERFACE, NAME, PATH, Part};
use zbus::Connection;

/// Which bus the service is on: the session's, or a test's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Link {
    Session,
    Address(String),
}

impl Link {
    pub async fn connect(&self) -> zbus::Result<Connection> {
        match self {
            Self::Session => Connection::session().await,
            Self::Address(address) => {
                zbus::connection::Builder::address(address.as_str())?
                    .build()
                    .await
            }
        }
    }
}

/// Which phone a snapshot is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Kind {
    /// `sherlockos-phone`'s: the iPhone, or any phone over Bluetooth.
    #[default]
    Iphone,
    /// `sherlockos-android`'s: an Android phone through KDE Connect.
    Android,
}

impl Kind {
    /// The phone a conversation's key belongs to: the Android phone's start with `android:`.
    pub fn of_key(key: &str) -> Kind {
        if key.starts_with(android::KEY_PREFIX) {
            Kind::Android
        } else {
            Kind::Iphone
        }
    }
}

/// `sherlockos-android`'s name, object and interfaces (`docs/android.md`).
pub mod android {
    pub const NAME: &str = "org.sherlockos.Android1";
    pub const PATH: &str = "/org/sherlockos/Android1";
    /// `Devices()`: the phones heard and paired.
    pub const MAIN: &str = "org.sherlockos.Android1";
    /// The phone's messages and contacts (lot AN-08).
    pub const INTERFACE: &str = "org.sherlockos.Android1.Phone";
    /// The prefix of its conversations' keys.
    pub const KEY_PREFIX: &str = "android:";
}

/// A message of `MessagesOf` on the Android phone: with its MMS's attachments.
type AndroidLine = (u64, i64, bool, String, String, Vec<(i64, String, Vec<u8>)>);

#[zbus::proxy(
    interface = "org.sherlockos.Android1.Phone",
    default_service = "org.sherlockos.Android1",
    default_path = "/org/sherlockos/Android1",
    gen_blocking = false
)]
pub trait AndroidPhone {
    #[zbus(property)]
    fn device(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn messages(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn contacts(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn contacts_count(&self) -> zbus::Result<u32>;
    #[allow(clippy::type_complexity)]
    fn conversations(&self) -> zbus::Result<Vec<(String, String, String, i64, String, bool, u32)>>;
    fn messages_of(&self, key: &str) -> zbus::Result<Vec<AndroidLine>>;
    fn send(&self, number: &str, text: &str) -> zbus::Result<()>;
    fn retry(&self, id: u64) -> zbus::Result<()>;
    fn mark_read(&self, key: &str) -> zbus::Result<()>;
    fn save_attachment(&self, id: u64, part: i64) -> zbus::Result<()>;
    fn search_contacts(&self, query: &str) -> zbus::Result<Vec<(String, String)>>;
    fn list_contacts(&self) -> zbus::Result<Vec<(String, Vec<String>, Vec<String>)>>;
    #[allow(clippy::type_complexity)]
    fn call_list(&self) -> zbus::Result<Vec<(String, String, String, bool, i64, Vec<u8>)>>;
    fn recent(&self) -> zbus::Result<Vec<(String, String, String, i64)>>;
    fn silence_ringer(&self) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.sherlockos.Phone1",
    default_service = "org.sherlockos.Phone",
    default_path = "/org/sherlockos/Phone",
    gen_blocking = false
)]
pub trait Phone {
    #[zbus(property)]
    fn phone(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn address(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn connected(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn notifications(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn messages(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn contacts(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn contacts_count(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn calls(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn muted(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn audio_here(&self) -> zbus::Result<bool>;
    #[allow(clippy::type_complexity)]
    fn conversations(&self) -> zbus::Result<Vec<(String, String, String, i64, String, bool, u32)>>;
    fn messages_of(&self, key: &str) -> zbus::Result<Vec<(u64, i64, bool, String, String)>>;
    fn send(&self, number: &str, text: &str) -> zbus::Result<()>;
    fn retry(&self, id: u64) -> zbus::Result<()>;
    fn mark_read(&self, key: &str) -> zbus::Result<()>;
    fn search_contacts(&self, query: &str) -> zbus::Result<Vec<(String, String)>>;
    fn list_contacts(&self) -> zbus::Result<Vec<(String, Vec<String>, Vec<String>)>>;
    fn call_list(&self) -> zbus::Result<Vec<(String, String, String, String)>>;
    fn dial(&self, number: &str) -> zbus::Result<()>;
    fn answer(&self, call: &str) -> zbus::Result<()>;
    fn hangup(&self, call: &str) -> zbus::Result<()>;
    fn send_tones(&self, tones: &str) -> zbus::Result<()>;
    fn set_muted(&self, muted: bool) -> zbus::Result<()>;
    fn move_audio_here(&self) -> zbus::Result<()>;
}

/// The longest lists kept from one read: the service bounds them already (500 conversations,
/// 200 messages each); a reply that held more would only be cut here.
const MAX_CONVERSATIONS: usize = 500;
const MAX_MESSAGES: usize = 200;
const MAX_CALLS: usize = 8;
const MAX_CONTACTS: usize = 50;
/// « Contacts »' whole list: the service keeps 5 000 at most, 16 numbers and 8 addresses each.
const MAX_LISTED: usize = 5000;
const MAX_NUMBERS: usize = 16;
const MAX_EMAILS: usize = 8;

/// A contact of « Contacts »' list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Person {
    pub name: String,
    pub numbers: Vec<String>,
    pub emails: Vec<String>,
}

/// A conversation of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub key: String,
    pub number: String,
    /// The contact's name, else the number.
    pub title: String,
    /// The last message: its time (seconds since 1970), its text, whether it went out.
    pub time: i64,
    pub last: String,
    pub outgoing: bool,
    pub unread: u32,
}

/// Where a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Received,
    Sending,
    Sent,
    Failed,
}

impl Status {
    pub fn from_key(key: &str) -> Self {
        match key {
            "sending" => Self::Sending,
            "sent" => Self::Sent,
            "failed" => Self::Failed,
            _ => Self::Received,
        }
    }
}

/// An MMS's file (the Android phone's): its part, its type, the phone's small picture of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub part: i64,
    pub mime: String,
    pub thumbnail: Option<iced::widget::image::Handle>,
}

/// The longest side of a thumbnail decoded, and its largest file: the phone sends 100 × 100.
const THUMBNAIL_SIDE: u32 = 512;
const THUMBNAIL_BYTES: usize = 64 * 1024;

impl Attachment {
    /// The phone's thumbnail decoded (a PNG or a JPEG), off the interface thread.
    fn decode(part: i64, mime: String, bytes: &[u8]) -> Attachment {
        Attachment {
            part,
            mime,
            thumbnail: thumbnail(bytes),
        }
    }
}

fn thumbnail(bytes: &[u8]) -> Option<iced::widget::image::Handle> {
    if bytes.is_empty() || bytes.len() > THUMBNAIL_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(THUMBNAIL_SIDE);
    limits.max_image_height = Some(THUMBNAIL_SIDE);
    limits.max_alloc = Some(4 * 1024 * 1024);
    reader.limits(limits);
    let rgba = reader.decode().ok()?.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(iced::widget::image::Handle::from_rgba(
        width,
        height,
        rgba.into_raw(),
    ))
}

/// A message of a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub id: u64,
    pub time: i64,
    pub outgoing: bool,
    pub text: String,
    pub status: Status,
    /// An MMS's files: the Android phone's only.
    pub attachments: Vec<Attachment>,
}

/// What a call is doing, as PipeWire's telephony says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallState {
    Dialing,
    Alerting,
    Incoming,
    Waiting,
    Active,
    Held,
    Disconnected,
}

impl CallState {
    pub fn from_key(key: &str) -> Self {
        match key {
            "dialing" => Self::Dialing,
            "alerting" => Self::Alerting,
            "incoming" => Self::Incoming,
            "waiting" => Self::Waiting,
            "active" => Self::Active,
            "held" => Self::Held,
            _ => Self::Disconnected,
        }
    }

    /// It rings here: « Répondre » and « Refuser ».
    pub fn rings(self) -> bool {
        matches!(self, Self::Incoming | Self::Waiting)
    }
}

/// A call of the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// Its object, which `Answer` and `Hangup` name.
    pub path: String,
    /// Empty when hidden.
    pub number: String,
    pub title: String,
    pub state: CallState,
}

/// The path of the Android phone's own call (lot AN-09): KDE Connect says it, cannot answer
/// nor hang it up.
pub const HANDSET_CALL: &str = "android:call";

impl Call {
    /// The Android phone's call as KDE Connect says it, not HFP's: it is answered on the phone.
    pub fn on_handset(&self) -> bool {
        self.path.starts_with(HANDSET_CALL)
    }
}

/// What a call of the session was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecentKind {
    Missed,
    Incoming,
    Outgoing,
}

/// A call of the Android phone over (lot AN-09): KDE Connect gives no history, only the calls
/// since the phone was linked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    /// Empty when hidden.
    pub number: String,
    /// The contact's name, else empty.
    pub name: String,
    pub kind: RecentKind,
    /// Seconds since 1970.
    pub time: i64,
}

impl Recent {
    /// Its name, else its number, else « Numéro masqué ».
    pub fn title(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else if !self.number.is_empty() {
            &self.number
        } else {
            sherlock_ui::phone::HIDDEN_NUMBER.get()
        }
    }
}

/// Everything the service says, at one read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The phone's name and address, empty without a phone.
    pub phone: String,
    pub address: String,
    pub connected: bool,
    pub notifications: Part,
    pub messages: Part,
    pub contacts: Part,
    pub contacts_count: u32,
    pub calls: Part,
    pub muted: bool,
    pub audio_here: bool,
    /// The most recent first.
    pub conversations: Vec<Conversation>,
    pub call_list: Vec<Call>,
    /// Which phone this is.
    pub kind: Kind,
    /// The Android phone's own call, as KDE Connect says it (lot AN-09), and whether its ringer
    /// was muted from here.
    pub handset: Vec<Call>,
    pub silenced: bool,
    /// The Android phone's calls of the session, the most recent first.
    pub recent: Vec<Recent>,
}

impl Snapshot {
    /// The calls still there, those that ring first.
    pub fn live_calls(&self) -> impl Iterator<Item = &Call> {
        self.call_list
            .iter()
            .filter(|c| c.state != CallState::Disconnected)
    }

    pub fn conversation(&self, key: &str) -> Option<&Conversation> {
        self.conversations.iter().find(|c| c.key == key)
    }

    /// The conversation with `number`, compared as the service compares numbers.
    pub fn conversation_with(&self, number: &str) -> Option<&Conversation> {
        self.conversations
            .iter()
            .find(|c| phone::number::same(&c.number, number))
    }

    pub fn unread(&self) -> u32 {
        self.conversations.iter().map(|c| c.unread).sum()
    }

    /// The phone's name, else its address.
    pub fn name(&self) -> &str {
        if self.phone.is_empty() {
            &self.address
        } else {
            &self.phone
        }
    }
}

/// Whether `sherlockos-phone`'s phone over Bluetooth is the Android phone of KDE Connect: an
/// Android phone gives its name to both (Settings › About › Device name), and no address is
/// shared between the two links. Then the window shows one phone: KDE Connect's messages, HFP's
/// calls.
pub fn same_phone(bluetooth: &Snapshot, android: &Snapshot) -> bool {
    let name = |s: &Snapshot| -> String {
        s.phone
            .chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let a = name(bluetooth);
    !a.is_empty() && a == name(android)
}

/// The Android phone as the window shows it: its messages and contacts, and the calls of HFP
/// (`sherlockos-phone`), which dial and answer whichever phone is shown; dialling is offered
/// only when HFP's phone is this one.
pub fn combine(bluetooth: Option<&Snapshot>, android: &Snapshot) -> Snapshot {
    let mut shown = android.clone();
    match bluetooth {
        Some(b) => {
            shown.calls = if same_phone(b, android) {
                b.calls
            } else {
                Part::Off
            };
            shown.muted = b.muted;
            shown.audio_here = b.audio_here;
            shown.call_list.clone_from(&b.call_list);
        }
        None => shown.calls = Part::Off,
    }
    // The phone's own call: HFP's when HFP has it too (named as the phone names it), else
    // shown as the phone's, to be answered there.
    for mine in &android.handset {
        let theirs = shown.call_list.iter_mut().find(|c| {
            c.state.rings() == mine.state.rings()
                && ((c.number.is_empty() && mine.number.is_empty())
                    || phone::number::same(&c.number, &mine.number))
        });
        match theirs {
            Some(c) => {
                if c.title.is_empty() || phone::number::same(&c.title, &c.number) {
                    c.title.clone_from(&mine.title);
                }
            }
            None => shown.call_list.push(mine.clone()),
        }
    }
    shown
}

impl Snapshot {
    /// Whether « Couper la sonnerie » mutes `call`: the Android phone's that rings, not yet
    /// muted.
    pub fn silenceable(&self, call: &Call) -> bool {
        self.kind == Kind::Android
            && !self.silenced
            && call.state.rings()
            && self.handset.iter().any(|mine| {
                mine.state.rings()
                    && (mine.path == call.path
                        || (mine.number.is_empty() && call.number.is_empty())
                        || phone::number::same(&mine.number, &call.number))
            })
    }
}

/// Why the service could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// Nobody owns `org.sherlockos.Phone`: the service is not running.
    Absent,
    /// It owns it and did not answer.
    Silent(String),
}

/// The service's proxy, its properties read at each call (it sends no `PropertiesChanged`).
pub async fn proxy(bus: &Connection) -> zbus::Result<PhoneProxy<'static>> {
    PhoneProxy::builder(bus)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

/// Reads everything the service publishes.
pub async fn read(bus: &Connection) -> Result<Snapshot, Unread> {
    let dbus = zbus::fdo::DBusProxy::new(bus)
        .await
        .map_err(|e| Unread::Silent(e.to_string()))?;
    let name = zbus::names::BusName::try_from(NAME).map_err(|e| Unread::Silent(e.to_string()))?;
    // Started by the bus when it does not run yet (`session/org.sherlockos.Phone.service`).
    if let Ok(known) = zbus::names::WellKnownName::try_from(NAME) {
        let _ = dbus.start_service_by_name(known, 0).await;
    }
    if !dbus.name_has_owner(name).await.unwrap_or(false) {
        return Err(Unread::Absent);
    }
    let silent = |e: zbus::Error| Unread::Silent(e.to_string());
    let p = proxy(bus).await.map_err(silent)?;
    let all = zbus::fdo::PropertiesProxy::builder(bus)
        .destination(NAME)
        .and_then(|b| b.path(PATH))
        .map_err(silent)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
        .map_err(silent)?;
    let interface =
        zbus::names::InterfaceName::try_from(INTERFACE).map_err(|e| silent(e.into()))?;
    let properties = all
        .get_all(interface)
        .await
        .map_err(|e| Unread::Silent(e.to_string()))?;
    let text = |key: &str| -> String {
        properties
            .get(key)
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default()
    };
    let flag = |key: &str| -> bool {
        properties
            .get(key)
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false)
    };
    let conversations = p.conversations().await.map_err(silent)?;
    let calls = p.call_list().await.map_err(silent)?;
    Ok(Snapshot {
        phone: text("Phone"),
        address: text("Address"),
        connected: flag("Connected"),
        notifications: Part::from_key(&text("Notifications")),
        messages: Part::from_key(&text("Messages")),
        contacts: Part::from_key(&text("Contacts")),
        contacts_count: properties
            .get("ContactsCount")
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0),
        calls: Part::from_key(&text("Calls")),
        muted: flag("Muted"),
        audio_here: flag("AudioHere"),
        conversations: conversations_of(conversations),
        call_list: calls
            .into_iter()
            .take(MAX_CALLS)
            .map(|(path, number, title, state)| Call {
                path,
                number,
                title,
                state: CallState::from_key(&state),
            })
            .collect(),
        kind: Kind::Iphone,
        handset: Vec::new(),
        silenced: false,
        recent: Vec::new(),
    })
}

type ConversationLine = (String, String, String, i64, String, bool, u32);

fn conversations_of(lines: Vec<ConversationLine>) -> Vec<Conversation> {
    lines
        .into_iter()
        .take(MAX_CONVERSATIONS)
        .map(
            |(key, number, title, time, last, outgoing, unread)| Conversation {
                key,
                number,
                title,
                time,
                last,
                outgoing,
                unread,
            },
        )
        .collect()
}

/// A line of `org.sherlockos.Android1`'s `Devices()`: id, name, type, state, linked, key.
type DeviceLine = (String, String, String, String, bool, String);

/// The Android phone, when `sherlockos-android` runs and a phone is paired: its name and
/// whether it is linked (`Devices`), its conversations and contacts (`Phone`). The calls are
/// left to `combine`.
pub async fn read_android(bus: &Connection) -> Option<Snapshot> {
    let dbus = zbus::fdo::DBusProxy::new(bus).await.ok()?;
    let name = zbus::names::BusName::try_from(android::NAME).ok()?;
    // Started by the bus when it does not run yet (`session/org.sherlockos.Android1.service`).
    if let Ok(known) = zbus::names::WellKnownName::try_from(android::NAME) {
        let _ = dbus.start_service_by_name(known, 0).await;
    }
    if !dbus.name_has_owner(name).await.unwrap_or(false) {
        return None;
    }
    let devices: Vec<DeviceLine> = bus
        .call_method(
            Some(android::NAME),
            android::PATH,
            Some(android::MAIN),
            "Devices",
            &(),
        )
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    let p = AndroidPhoneProxy::builder(bus)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
        .ok()?;
    // Without the interface (an older service), the phone shows without its messages.
    let held = p.device().await.unwrap_or_default();
    let paired: Vec<&DeviceLine> = devices.iter().filter(|d| d.3 == "paired").collect();
    let phone = paired
        .iter()
        .find(|d| !held.is_empty() && d.0 == held)
        .or_else(|| paired.iter().find(|d| d.4))
        .or_else(|| paired.first())?;
    let holds = !held.is_empty() && phone.0 == held;
    let part = |key: zbus::Result<String>| match key {
        Ok(key) if holds => Part::from_key(&key),
        _ => Part::Waiting,
    };
    let conversations = match holds {
        true => p.conversations().await.unwrap_or_default(),
        false => Vec::new(),
    };
    // Without the calls (an older service), none.
    let (calls, recent) = match holds {
        true => (
            p.call_list().await.unwrap_or_default(),
            p.recent().await.unwrap_or_default(),
        ),
        false => (Vec::new(), Vec::new()),
    };
    let silenced = calls.iter().any(|c| c.3);
    Some(Snapshot {
        phone: phone.1.clone(),
        address: phone.0.clone(),
        connected: phone.4,
        notifications: Part::On,
        messages: part(p.messages().await),
        contacts: part(p.contacts().await),
        contacts_count: match holds {
            true => p.contacts_count().await.unwrap_or(0),
            false => 0,
        },
        calls: Part::Off,
        muted: false,
        audio_here: true,
        conversations: conversations_of(conversations),
        call_list: Vec::new(),
        kind: Kind::Android,
        handset: calls.into_iter().map(handset_call).collect(),
        silenced,
        recent: recent.into_iter().filter_map(recent_of).collect(),
    })
}

/// A line of the Android phone's `CallList`: its call, as a call of the window.
fn handset_call(
    (number, name, state, _, _, _): (String, String, String, bool, i64, Vec<u8>),
) -> Call {
    let title = if !name.is_empty() {
        name
    } else if !number.is_empty() {
        number.clone()
    } else {
        sherlock_ui::phone::HIDDEN_NUMBER.get().to_owned()
    };
    Call {
        path: HANDSET_CALL.to_owned(),
        number,
        title,
        state: if state == "ringing" {
            CallState::Incoming
        } else {
            CallState::Active
        },
    }
}

fn recent_of((number, name, kind, time): (String, String, String, i64)) -> Option<Recent> {
    let kind = match kind.as_str() {
        "missed" => RecentKind::Missed,
        "incoming" => RecentKind::Incoming,
        "outgoing" => RecentKind::Outgoing,
        _ => return None,
    };
    Some(Recent {
        number,
        name,
        kind,
        time,
    })
}

/// The messages of the conversation `key`, the oldest first, of the phone it belongs to.
pub async fn messages_of(bus: &Connection, key: &str) -> Result<Vec<Text>, String> {
    if Kind::of_key(key) == Kind::Android {
        return android_messages_of(bus, key).await;
    }
    let p = proxy(bus).await.map_err(|e| e.to_string())?;
    let messages = p.messages_of(key).await.map_err(|e| e.to_string())?;
    let skip = messages.len().saturating_sub(MAX_MESSAGES);
    Ok(messages
        .into_iter()
        .skip(skip)
        .map(|(id, time, outgoing, text, status)| Text {
            id,
            time,
            outgoing,
            text,
            status: Status::from_key(&status),
            attachments: Vec::new(),
        })
        .collect())
}

/// The longest attachments a message keeps.
const MAX_ATTACHMENTS: usize = 8;

async fn android_messages_of(bus: &Connection, key: &str) -> Result<Vec<Text>, String> {
    let p = android_proxy(bus).await.map_err(|e| e.to_string())?;
    let messages = p.messages_of(key).await.map_err(|e| e.to_string())?;
    let skip = messages.len().saturating_sub(MAX_MESSAGES);
    Ok(messages
        .into_iter()
        .skip(skip)
        .map(|(id, time, outgoing, text, status, attachments)| Text {
            id,
            time,
            outgoing,
            text,
            status: Status::from_key(&status),
            attachments: attachments
                .into_iter()
                .take(MAX_ATTACHMENTS)
                .map(|(part, mime, bytes)| Attachment::decode(part, mime, &bytes))
                .collect(),
        })
        .collect())
}

async fn android_proxy(bus: &Connection) -> zbus::Result<AndroidPhoneProxy<'static>> {
    AndroidPhoneProxy::builder(bus)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

/// The contacts of the phone `kind` matching `query`: name and number.
pub async fn search(
    bus: &Connection,
    kind: Kind,
    query: &str,
) -> Result<Vec<(String, String)>, String> {
    let mut found = match kind {
        Kind::Iphone => {
            let p = proxy(bus).await.map_err(|e| e.to_string())?;
            p.search_contacts(query).await
        }
        Kind::Android => {
            let p = android_proxy(bus).await.map_err(|e| e.to_string())?;
            p.search_contacts(query).await
        }
    }
    .map_err(|e| e.to_string())?;
    found.truncate(MAX_CONTACTS);
    Ok(found)
}

/// Every contact of the phone `kind`, by name, for « Contacts »' list.
pub async fn contacts(bus: &Connection, kind: Kind) -> Result<Vec<Person>, String> {
    let all = match kind {
        Kind::Iphone => {
            let p = proxy(bus).await.map_err(|e| e.to_string())?;
            p.list_contacts().await
        }
        Kind::Android => {
            let p = android_proxy(bus).await.map_err(|e| e.to_string())?;
            p.list_contacts().await
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(all
        .into_iter()
        .take(MAX_LISTED)
        .map(|(name, mut numbers, mut emails)| {
            numbers.truncate(MAX_NUMBERS);
            emails.truncate(MAX_EMAILS);
            Person {
                name,
                numbers,
                emails,
            }
        })
        .collect())
}

/// What « Téléphone » asks of the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Send {
        number: String,
        text: String,
    },
    Retry(u64),
    MarkRead(String),
    Dial(String),
    Answer(String),
    Hangup(String),
    Tones(String),
    Mute(bool),
    AudioHere,
    /// An MMS's file into « Téléchargements »: the message, the part (the Android phone's).
    SaveAttachment {
        id: u64,
        part: i64,
    },
    /// « Couper la sonnerie »: the Android phone's ringer muted.
    Silence,
}

impl Ask {
    /// The phone that answers: the messages' requests the phone shown (`shown`), a
    /// conversation's its key's, the calls HFP's.
    pub fn target(&self, shown: Kind) -> Kind {
        match self {
            Ask::Send { .. } | Ask::Retry(_) => shown,
            Ask::MarkRead(key) => Kind::of_key(key),
            Ask::SaveAttachment { .. } | Ask::Silence => Kind::Android,
            _ => Kind::Iphone,
        }
    }
}

/// Why a request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The service refused its arguments: a number that cannot be written to or dialled.
    Invalid,
    /// The service did not answer.
    Silent,
}

/// Asks the service of `kind`; its answer is only whether it took the request: what follows
/// comes with `Changed`.
pub async fn ask(bus: &Connection, kind: Kind, ask: &Ask) -> Result<(), Refusal> {
    let done = match kind {
        Kind::Iphone => ask_iphone(bus, ask).await?,
        Kind::Android => ask_android(bus, ask).await?,
    };
    done.map_err(|error| match error {
        zbus::Error::FDO(e) if matches!(*e, zbus::fdo::Error::InvalidArgs(_)) => Refusal::Invalid,
        zbus::Error::MethodError(name, _, _) if name.as_str().ends_with(".InvalidArgs") => {
            Refusal::Invalid
        }
        error => {
            tracing::warn!(%error, ?ask, ?kind, "the phone's service refused");
            Refusal::Silent
        }
    })
}

async fn ask_android(bus: &Connection, ask: &Ask) -> Result<zbus::Result<()>, Refusal> {
    let p = android_proxy(bus).await.map_err(|_| Refusal::Silent)?;
    Ok(match ask {
        Ask::Send { number, text } => p.send(number, text).await,
        Ask::Retry(id) => p.retry(*id).await,
        Ask::MarkRead(key) => p.mark_read(key).await,
        Ask::SaveAttachment { id, part } => p.save_attachment(*id, *part).await,
        Ask::Silence => p.silence_ringer().await,
        // The calls are HFP's.
        _ => Err(zbus::Error::Unsupported),
    })
}

async fn ask_iphone(bus: &Connection, ask: &Ask) -> Result<zbus::Result<()>, Refusal> {
    let p = proxy(bus).await.map_err(|_| Refusal::Silent)?;
    Ok(match ask {
        Ask::Send { number, text } => p.send(number, text).await,
        Ask::Retry(id) => p.retry(*id).await,
        Ask::MarkRead(key) => p.mark_read(key).await,
        Ask::Dial(number) => p.dial(number).await,
        Ask::Answer(call) => p.answer(call).await,
        Ask::Hangup(call) => p.hangup(call).await,
        Ask::Tones(tones) => p.send_tones(tones).await,
        Ask::Mute(muted) => p.set_muted(*muted).await,
        Ask::AudioHere => p.move_audio_here().await,
        Ask::SaveAttachment { .. } | Ask::Silence => Err(zbus::Error::Unsupported),
    })
}

/// A tick each time a service says something changed (`Phone1`'s, `Android1`'s and its
/// phone's `Changed`), comes or goes.
async fn changes(bus: &Connection) -> zbus::Result<BoxStream<'static, ()>> {
    let mut all = Vec::new();
    for (interface, path) in [
        (INTERFACE, PATH),
        (android::MAIN, android::PATH),
        (android::INTERFACE, android::PATH),
    ] {
        let changed = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(interface)?
            .member("Changed")?
            .path(path)?
            .build();
        all.push(zbus::MessageStream::for_match_rule(changed, bus, None).await?);
    }
    for name in [NAME, android::NAME] {
        let owner = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.DBus")?
            .interface("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg(0, name)?
            .build();
        all.push(zbus::MessageStream::for_match_rule(owner, bus, None).await?);
    }
    Ok(stream::select_all(all).map(|_| ()).boxed())
}

/// The service's changes, for an iced subscription: nothing when the bus cannot be reached.
pub fn watch(link: &Link) -> BoxStream<'static, ()> {
    let link = link.clone();
    stream::once(async move {
        let watched = match link.connect().await {
            Ok(bus) => changes(&bus).await,
            Err(error) => Err(error),
        };
        watched.unwrap_or_else(|error| {
            tracing::warn!(%error, "the Phone application will not follow the service");
            stream::empty().boxed()
        })
    })
    .flatten()
    .boxed()
}
