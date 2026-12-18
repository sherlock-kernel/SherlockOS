//! `sherlockos-phone` as « Téléphone » sees it: `org.sherlockos.Phone1` on the session bus
//! (`docs/phone.md`), read whole at start and at each `Changed`, its methods called off the
//! interface thread. Nothing is kept here: what the service says is shown, then read again.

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

/// A message of a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub id: u64,
    pub time: i64,
    pub outgoing: bool,
    pub text: String,
    pub status: Status,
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
        conversations: conversations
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
            .collect(),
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
    })
}

/// The messages of the conversation `key`, the oldest first.
pub async fn messages_of(bus: &Connection, key: &str) -> Result<Vec<Text>, String> {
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
        })
        .collect())
}

/// The contacts matching `query`: name and number.
pub async fn search(bus: &Connection, query: &str) -> Result<Vec<(String, String)>, String> {
    let p = proxy(bus).await.map_err(|e| e.to_string())?;
    let mut found = p.search_contacts(query).await.map_err(|e| e.to_string())?;
    found.truncate(MAX_CONTACTS);
    Ok(found)
}

/// What « Téléphone » asks of the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Send { number: String, text: String },
    Retry(u64),
    MarkRead(String),
    Dial(String),
    Answer(String),
    Hangup(String),
    Tones(String),
    Mute(bool),
    AudioHere,
}

/// Why a request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The service refused its arguments: a number that cannot be written to or dialled.
    Invalid,
    /// The service did not answer.
    Silent,
}

/// Asks the service; its answer is only whether it took the request: what follows comes with
/// `Changed`.
pub async fn ask(bus: &Connection, ask: &Ask) -> Result<(), Refusal> {
    let p = proxy(bus).await.map_err(|_| Refusal::Silent)?;
    let done = match ask {
        Ask::Send { number, text } => p.send(number, text).await,
        Ask::Retry(id) => p.retry(*id).await,
        Ask::MarkRead(key) => p.mark_read(key).await,
        Ask::Dial(number) => p.dial(number).await,
        Ask::Answer(call) => p.answer(call).await,
        Ask::Hangup(call) => p.hangup(call).await,
        Ask::Tones(tones) => p.send_tones(tones).await,
        Ask::Mute(muted) => p.set_muted(*muted).await,
        Ask::AudioHere => p.move_audio_here().await,
    };
    done.map_err(|error| match error {
        zbus::Error::FDO(e) if matches!(*e, zbus::fdo::Error::InvalidArgs(_)) => Refusal::Invalid,
        zbus::Error::MethodError(name, _, _) if name.as_str().ends_with(".InvalidArgs") => {
            Refusal::Invalid
        }
        error => {
            tracing::warn!(%error, ?ask, "the phone's service refused");
            Refusal::Silent
        }
    })
}

/// A tick each time the service says something changed, comes or goes.
async fn changes(bus: &Connection) -> zbus::Result<BoxStream<'static, ()>> {
    let changed = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(INTERFACE)?
        .member("Changed")?
        .path(PATH)?
        .build();
    let owner = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, NAME)?
        .build();
    let changed = zbus::MessageStream::for_match_rule(changed, bus, None).await?;
    let owner = zbus::MessageStream::for_match_rule(owner, bus, None).await?;
    Ok(stream::select(changed, owner).map(|_| ()).boxed())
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
