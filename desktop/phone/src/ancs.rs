//! Apple Notification Center Service (ANCS), as Apple's specification describes it: the iPhone
//! is the GATT server, this computer the Notification Consumer.
//!
//! - The Notification Source tells of each notification added, modified or removed, in 8 bytes
//!   (`Event::parse`).
//! - The Control Point takes the commands (`Command::bytes`): a notification's attributes, an
//!   application's name, a notification's positive or negative action.
//! - The Data Source answers the first two, possibly over several GATT notifications: `Answers`
//!   puts them back together, one command at a time, and refuses what is too long or does not
//!   match what was asked.

use crate::text;

/// The service and its characteristics, as BlueZ writes UUIDs (lower case).
pub const SERVICE: &str = "7905f431-b5ce-4e99-a40f-4b1e122d00d0";
pub const NOTIFICATION_SOURCE: &str = "9fbf120d-6301-42d9-8c58-25e699a21dbd";
pub const CONTROL_POINT: &str = "69d1d8f3-45e1-49a8-9821-9bbdfdaad9d9";
pub const DATA_SOURCE: &str = "22eac6e9-24d6-4bb5-be44-b36ace7c7bfb";

/// The longest title and subtitle asked, in bytes: a line of a notification.
pub const TITLE_MAX: u16 = 128;
/// The longest message asked, in bytes.
pub const MESSAGE_MAX: u16 = 1024;
/// The longest answer put back together, in bytes: the attributes asked fit well within it.
pub const ANSWER_MAX: usize = 4096;
/// The longest application identifier accepted, in bytes (a bundle identifier).
pub const APP_ID_MAX: usize = 255;

/// What happened to a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Added,
    Modified,
    Removed,
}

/// The categories of ANCS, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Other,
    IncomingCall,
    MissedCall,
    Voicemail,
    Social,
    Schedule,
    Email,
    News,
    HealthAndFitness,
    BusinessAndFinance,
    Location,
    Entertainment,
}

impl Category {
    fn from_byte(byte: u8) -> Self {
        match byte {
            1 => Self::IncomingCall,
            2 => Self::MissedCall,
            3 => Self::Voicemail,
            4 => Self::Social,
            5 => Self::Schedule,
            6 => Self::Email,
            7 => Self::News,
            8 => Self::HealthAndFitness,
            9 => Self::BusinessAndFinance,
            10 => Self::Location,
            11 => Self::Entertainment,
            // 0, and any category a later iOS adds.
            _ => Self::Other,
        }
    }
}

/// The flags of an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flags(pub u8);

impl Flags {
    pub const SILENT: u8 = 1;
    pub const IMPORTANT: u8 = 1 << 1;
    pub const PRE_EXISTING: u8 = 1 << 2;
    pub const POSITIVE_ACTION: u8 = 1 << 3;
    pub const NEGATIVE_ACTION: u8 = 1 << 4;

    pub fn silent(self) -> bool {
        self.0 & Self::SILENT != 0
    }
    pub fn important(self) -> bool {
        self.0 & Self::IMPORTANT != 0
    }
    pub fn pre_existing(self) -> bool {
        self.0 & Self::PRE_EXISTING != 0
    }
    pub fn positive(self) -> bool {
        self.0 & Self::POSITIVE_ACTION != 0
    }
    pub fn negative(self) -> bool {
        self.0 & Self::NEGATIVE_ACTION != 0
    }
}

/// One event of the Notification Source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    pub flags: Flags,
    pub category: Category,
    /// How many notifications of that category the phone holds.
    pub count: u8,
    /// The notification's identifier, for the commands.
    pub uid: u32,
}

/// What is wrong with what the phone sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not the length the specification gives.
    Length(usize),
    /// An event or a command the specification does not know.
    Unknown(u8),
    /// An answer longer than `ANSWER_MAX`.
    TooLong,
    /// An answer that is not the one to the command asked.
    Unexpected,
    /// An answer that arrived when nothing was asked.
    Unasked,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Length(length) => write!(f, "unexpected length {length}"),
            Self::Unknown(byte) => write!(f, "unknown identifier {byte}"),
            Self::TooLong => write!(f, "answer longer than {ANSWER_MAX} bytes"),
            Self::Unexpected => f.write_str("answer to another command"),
            Self::Unasked => f.write_str("answer to no command"),
        }
    }
}

impl std::error::Error for Error {}

impl Event {
    /// The 8 bytes of a Notification Source value.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let &[kind, flags, category, count, a, b, c, d] = bytes else {
            return Err(Error::Length(bytes.len()));
        };
        let kind = match kind {
            0 => Kind::Added,
            1 => Kind::Modified,
            2 => Kind::Removed,
            other => return Err(Error::Unknown(other)),
        };
        Ok(Self {
            kind,
            flags: Flags(flags),
            category: Category::from_byte(category),
            count,
            uid: u32::from_le_bytes([a, b, c, d]),
        })
    }
}

/// The attributes of a notification, by their identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribute {
    AppIdentifier = 0,
    Title = 1,
    Subtitle = 2,
    Message = 3,
    Date = 5,
    PositiveActionLabel = 6,
    NegativeActionLabel = 7,
}

/// The attributes asked for every notification, in this order.
pub const ASKED: [Attribute; 7] = [
    Attribute::AppIdentifier,
    Attribute::Title,
    Attribute::Subtitle,
    Attribute::Message,
    Attribute::Date,
    Attribute::PositiveActionLabel,
    Attribute::NegativeActionLabel,
];

/// The actions of Perform Notification Action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Positive,
    Negative,
}

/// A command of the Control Point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Every attribute of `ASKED`, the texts bounded.
    NotificationAttributes(u32),
    /// The application's display name.
    AppAttributes(String),
    PerformAction(u32, Action),
}

impl Command {
    /// The bytes written to the Control Point.
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Self::NotificationAttributes(uid) => {
                let mut out = vec![0];
                out.extend_from_slice(&uid.to_le_bytes());
                for attribute in ASKED {
                    out.push(attribute as u8);
                    match attribute {
                        Attribute::Title | Attribute::Subtitle => {
                            out.extend_from_slice(&TITLE_MAX.to_le_bytes())
                        }
                        Attribute::Message => out.extend_from_slice(&MESSAGE_MAX.to_le_bytes()),
                        _ => {}
                    }
                }
                out
            }
            Self::AppAttributes(app) => {
                let mut out = vec![1];
                out.extend(app.bytes().filter(|&b| b != 0).take(APP_ID_MAX));
                // The identifier ends with a NUL, then the display name (0) is asked.
                out.extend_from_slice(&[0, 0]);
                out
            }
            Self::PerformAction(uid, action) => {
                let mut out = vec![2];
                out.extend_from_slice(&uid.to_le_bytes());
                out.push(match action {
                    Action::Positive => 0,
                    Action::Negative => 1,
                });
                out
            }
        }
    }
}

/// A date as ANCS writes it, `yyyyMMdd'T'HHmmSS`, in the phone's local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Date {
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 15 || bytes[8] != b'T' {
            return None;
        }
        let digits = |range: std::ops::Range<usize>| -> Option<u16> {
            let part = text.get(range)?;
            if !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            part.parse().ok()
        };
        let date = Self {
            year: digits(0..4)?,
            month: u8::try_from(digits(4..6)?).ok()?,
            day: u8::try_from(digits(6..8)?).ok()?,
            hour: u8::try_from(digits(9..11)?).ok()?,
            minute: u8::try_from(digits(11..13)?).ok()?,
            second: u8::try_from(digits(13..15)?).ok()?,
        };
        let valid = (1..=12).contains(&date.month)
            && (1..=31).contains(&date.day)
            && date.hour < 24
            && date.minute < 60
            && date.second < 61;
        valid.then_some(date)
    }
}

/// A notification's attributes, cleaned (`text::clean`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Notification {
    pub uid: u32,
    /// The bundle identifier of its application (`com.apple.MobileSMS`).
    pub app: String,
    pub title: String,
    pub subtitle: String,
    pub message: String,
    pub date: Option<Date>,
    /// The labels of its actions, when the phone gives them (« Accepter », « Effacer »).
    pub positive: Option<String>,
    pub negative: Option<String>,
}

/// An application's display name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
}

/// An answer of the Data Source, whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Notification(Notification),
    App(App),
}

/// What is being answered.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Notification(u32),
    App(String),
}

/// The Data Source's answers put back together, for one command at a time: `ask` when the
/// command is written, `push` each value the phone notifies. The service asks the next command
/// only once this one is answered, or given up (`forget`, after a delay of its own).
#[derive(Debug, Default)]
pub struct Answers {
    asked: Option<Asked>,
    buffer: Vec<u8>,
}

impl Answers {
    /// `command` was written: its answer is awaited. A perform action has none.
    pub fn ask(&mut self, command: &Command) {
        self.buffer.clear();
        self.asked = match command {
            Command::NotificationAttributes(uid) => Some(Asked::Notification(*uid)),
            Command::AppAttributes(app) => Some(Asked::App(app.clone())),
            Command::PerformAction(..) => None,
        };
    }

    /// Whether an answer is awaited.
    pub fn waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// The answer awaited is given up.
    pub fn forget(&mut self) {
        self.asked = None;
        self.buffer.clear();
    }

    /// A value notified by the Data Source: the answer once whole, `None` while a part is
    /// missing. An error forgets the answer awaited.
    pub fn push(&mut self, value: &[u8]) -> Result<Option<Answer>, Error> {
        let Some(asked) = &self.asked else {
            return Err(Error::Unasked);
        };
        if self.buffer.len() + value.len() > ANSWER_MAX {
            self.forget();
            return Err(Error::TooLong);
        }
        self.buffer.extend_from_slice(value);
        let parsed = match asked {
            Asked::Notification(uid) => notification(*uid, &self.buffer),
            Asked::App(app) => application(app, &self.buffer),
        };
        match parsed {
            Ok(Some(answer)) => {
                self.forget();
                Ok(Some(answer))
            }
            Ok(None) => Ok(None),
            Err(error) => {
                self.forget();
                Err(error)
            }
        }
    }
}

/// The attributes of `bytes` from `start`: `None` while one is cut, else each identifier with
/// its value and where they end.
/// Attributes read: each identifier with its value.
type Read<'a> = Vec<(u8, &'a [u8])>;

fn attributes(bytes: &[u8], start: usize, count: usize) -> Option<(Read<'_>, usize)> {
    let mut at = start;
    let mut found = Vec::with_capacity(count);
    while found.len() < count {
        let header = bytes.get(at..at + 3)?;
        let id = header[0];
        let length = usize::from(u16::from_le_bytes([header[1], header[2]]));
        let value = bytes.get(at + 3..at + 3 + length)?;
        found.push((id, value));
        at += 3 + length;
    }
    Some((found, at))
}

fn notification(uid: u32, bytes: &[u8]) -> Result<Option<Answer>, Error> {
    if bytes.len() < 5 {
        return Ok(None);
    }
    if bytes[0] != 0 {
        return Err(Error::Unexpected);
    }
    if u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) != uid {
        return Err(Error::Unexpected);
    }
    let Some((found, end)) = attributes(bytes, 5, ASKED.len()) else {
        return Ok(None);
    };
    if end != bytes.len() {
        return Err(Error::Length(bytes.len()));
    }
    let mut out = Notification {
        uid,
        ..Notification::default()
    };
    let title = usize::from(TITLE_MAX);
    for (id, value) in found {
        let label =
            |value: &[u8]| Some(text::one_line(&text::clean(value, 64))).filter(|l| !l.is_empty());
        match id {
            0 => out.app = text::clean(value, APP_ID_MAX),
            1 => out.title = text::one_line(&text::clean(value, title)),
            2 => out.subtitle = text::one_line(&text::clean(value, title)),
            3 => out.message = text::clean(value, usize::from(MESSAGE_MAX)),
            5 => out.date = Date::parse(&text::clean(value, 32)),
            6 => out.positive = label(value),
            7 => out.negative = label(value),
            other => return Err(Error::Unknown(other)),
        }
    }
    Ok(Some(Answer::Notification(out)))
}

fn application(app: &str, bytes: &[u8]) -> Result<Option<Answer>, Error> {
    let Some(&command) = bytes.first() else {
        return Ok(None);
    };
    if command != 1 {
        return Err(Error::Unexpected);
    }
    let Some(nul) = bytes[1..].iter().position(|&b| b == 0) else {
        if bytes.len() > 1 + APP_ID_MAX {
            return Err(Error::TooLong);
        }
        return Ok(None);
    };
    let id = &bytes[1..1 + nul];
    if id != app.as_bytes() {
        return Err(Error::Unexpected);
    }
    let Some((found, end)) = attributes(bytes, 2 + nul, 1) else {
        return Ok(None);
    };
    if end != bytes.len() {
        return Err(Error::Length(bytes.len()));
    }
    let name = match found.first() {
        Some((0, value)) => text::one_line(&text::clean(value, 128)),
        Some((other, _)) => return Err(Error::Unknown(*other)),
        None => String::new(),
    };
    Ok(Some(Answer::App(App {
        id: app.to_owned(),
        name,
    })))
}

/// The bytes of a notification's answer, as an iPhone sends them: for the fake iPhone of the
/// tests (here so that the tests of the service and of this crate share it).
pub fn answer_bytes(uid: u32, attributes: &[(Attribute, &str)]) -> Vec<u8> {
    let mut out = vec![0];
    out.extend_from_slice(&uid.to_le_bytes());
    for attribute in ASKED {
        let value = attributes
            .iter()
            .find(|(a, _)| *a == attribute)
            .map_or("", |(_, v)| *v);
        out.push(attribute as u8);
        out.extend_from_slice(&(value.len() as u16).to_le_bytes());
        out.extend_from_slice(value.as_bytes());
    }
    out
}

/// The bytes of an application's answer, as an iPhone sends them (for the fakes).
pub fn app_answer_bytes(app: &str, name: &str) -> Vec<u8> {
    let mut out = vec![1];
    out.extend_from_slice(app.as_bytes());
    out.push(0);
    out.push(0);
    out.extend_from_slice(&(name.len() as u16).to_le_bytes());
    out.extend_from_slice(name.as_bytes());
    out
}

/// The 8 bytes of a Notification Source event (for the fakes).
pub fn event_bytes(kind: Kind, flags: u8, category: u8, uid: u32) -> [u8; 8] {
    let kind = match kind {
        Kind::Added => 0,
        Kind::Modified => 1,
        Kind::Removed => 2,
    };
    let [a, b, c, d] = uid.to_le_bytes();
    [kind, flags, category, 1, a, b, c, d]
}
