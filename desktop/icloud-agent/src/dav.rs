//! Calendars and contacts (lots IC-11 and IC-12, ADR 0077): the account's calendars over CalDAV
//! and its contacts over CardDAV, with the app-specific password the user made on account.apple.com and pasted in Control Room. The
//! password lives in the keyring only (`vault::DAV`, beside the session's item), never in a file
//! or a log; it is forgotten at « Se déconnecter », by « Déconnecter », and when Apple refuses it
//! (revoked on account.apple.com). The events of a window (a month before today to three months
//! after) and the contacts are read on connecting, every 15 minutes, when the network or the computer comes back,
//! and kept in the cache (`calendars.json`, 0600, wiped with the cache at sign-out), so that the
//! bar shows them offline. Read-only.
//!
//! The worker runs on a thread of its own: Apple's answers never hold the bus.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use icloud::ical::{Object, Zones};
use icloud::rrule::DAY;
use icloud::{Calendar, Dav, Endpoints, Error};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::status::{State as Account, Status};
use crate::vault::Vault;

/// How often the events are read again, and again while offline or after Apple refused.
pub const REFRESH_EVERY: Duration = Duration::from_secs(15 * 60);
pub const RETRY_EVERY: Duration = Duration::from_secs(5 * 60);
/// The window kept: a month before today, three months after.
pub const BEFORE: i64 = 31 * DAY;
pub const AFTER: i64 = 92 * DAY;
/// The most occurrences kept, and given by one call.
const MAX_KEPT: usize = 20_000;
pub const MAX_GIVEN: usize = 2_000;
/// The cache's file, in the service's cache folder.
pub const CACHE_FILE: &str = "calendars.json";
const MAX_CACHE: u64 = 32 * 1024 * 1024;

/// Where calendars stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum State {
    /// No app-specific password: « Calendriers et contacts » offers to connect.
    #[default]
    Off,
    /// A password is being checked with Apple.
    Connecting,
    /// Read from Apple at `Data::updated`.
    Ready,
    /// Apple out of reach: what the cache holds is shown.
    Offline,
}

impl State {
    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Connecting => "connecting",
            Self::Ready => "ready",
            Self::Offline => "offline",
        }
    }
}

/// A calendar as the bus gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarInfo {
    pub id: String,
    pub name: String,
    /// `#RRGGBB`, or empty.
    pub color: String,
    /// Apple's tag of its contents.
    pub ctag: String,
}

/// An occurrence of an event, in a calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub calendar: String,
    pub uid: String,
    pub title: String,
    pub location: String,
    /// Seconds since the epoch; for a day's event, its first day at 00:00 UTC.
    pub start: i64,
    /// Excluded; for a day's event, the day after its last at 00:00 UTC.
    pub end: i64,
    pub all_day: bool,
}

/// A contact as the bus gives it (lot IC-12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactInfo {
    pub uid: String,
    pub name: String,
    pub organization: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
}

/// An address book and Apple's tag of its contents (lot IC-12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookInfo {
    pub id: String,
    pub ctag: String,
}

/// What the service says of calendars and contacts: the bus reads it, the cache keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Data {
    pub state: State,
    /// The last error's identifier: `wrong-password` (at connecting), `revoked` (a kept password
    /// Apple refuses now), `refused`, `offline`, `unexpected`; empty for none.
    pub error: String,
    /// When the events were read from Apple, in seconds since the epoch; 0 never.
    pub updated: u64,
    pub calendars: Vec<CalendarInfo>,
    pub events: Vec<Event>,
    /// The window read, `[from, to)`.
    pub from: i64,
    pub to: i64,
    /// The address books and their contacts, by name (lot IC-12).
    #[serde(default)]
    pub books: Vec<BookInfo>,
    #[serde(default)]
    pub contacts: Vec<ContactInfo>,
}

/// The cache's document: the data, and the account it belongs to.
#[derive(Serialize, Deserialize)]
struct Cached {
    account: String,
    data: Data,
}

impl Data {
    /// The occurrences that meet `[from, to)`, by start: a day's event meets it by the days of
    /// `zones`' user.
    pub fn events_between(&self, from: i64, to: i64, zones: &dyn Zones) -> Vec<Event> {
        let mut found: Vec<Event> = self
            .events
            .iter()
            .filter(|e| {
                let (start, end) = match e.all_day {
                    true => (
                        e.start - i64::from(zones.local(e.start)),
                        e.end - i64::from(zones.local(e.end)),
                    ),
                    false => (e.start, e.end),
                };
                start < to && (end > from || (end == start && start >= from))
            })
            .take(MAX_GIVEN)
            .cloned()
            .collect();
        found.sort_by(|a, b| (a.start, !a.all_day, &a.title).cmp(&(b.start, !b.all_day, &b.title)));
        found
    }
}

/// What the bus, the account and the network ask.
pub enum Ask {
    /// The account's status changed.
    Account(Status),
    /// « Connecter » with this app-specific password, as typed.
    Connect(Zeroizing<String>),
    /// « Déconnecter »: the password and the cache forgotten.
    Disconnect,
    /// Read again now: the network or the computer came back, or the user asked.
    Refresh,
}

/// The worker: the password, the client, the data.
pub struct Worker<V: Vault> {
    endpoints: Endpoints,
    vault: V,
    label: String,
    cache: Option<PathBuf>,
    zones: Arc<dyn Zones + Send + Sync>,
    /// The signed-in account's Apple ID, in lower case.
    account: Option<String>,
    password: Option<Zeroizing<String>>,
    data: Data,
    /// Nothing is asked to Apple before this time (seconds since the epoch).
    paused_until: i64,
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// The account of a status: signed in, whatever iCloud's web services allow.
fn account_of(status: &Status) -> Option<Option<String>> {
    match status.state {
        Account::Ready | Account::Offline | Account::Blocked | Account::NeedsPassword
            if !status.apple_id.is_empty() =>
        {
            Some(Some(status.apple_id.clone()))
        }
        Account::SignedOut => Some(None),
        // A sign-in under way changes nothing yet.
        _ => None,
    }
}

impl<V: Vault> Worker<V> {
    pub fn new(
        endpoints: Endpoints,
        vault: V,
        label: String,
        cache: Option<PathBuf>,
        zones: Arc<dyn Zones + Send + Sync>,
    ) -> Self {
        Self {
            endpoints,
            vault,
            label,
            cache,
            zones,
            account: None,
            password: None,
            data: Data::default(),
            paused_until: 0,
        }
    }

    pub fn data(&self) -> &Data {
        &self.data
    }

    pub fn zones(&self) -> &dyn Zones {
        self.zones.as_ref()
    }

    /// Whether a password is kept: the timer reads again.
    pub fn connected(&self) -> bool {
        self.password.is_some()
    }

    fn cache_file(&self) -> Option<PathBuf> {
        self.cache.as_ref().map(|c| c.join(CACHE_FILE))
    }

    /// Runs `ask` at `now`; `publish` hears each data on the way (« connecting »).
    pub fn handle(&mut self, ask: Ask, now: i64, publish: &mut dyn FnMut(&Data)) {
        match ask {
            Ask::Account(status) => match account_of(&status) {
                Some(Some(account)) if self.account.as_deref() != Some(account.as_str()) => {
                    if self.account.is_some() {
                        // Another account: nothing of the first one is kept.
                        self.forget();
                    }
                    self.account = Some(account);
                    self.restore(now);
                }
                Some(None) if self.account.is_some() => {
                    // « Se déconnecter »: the password and the events go with the session.
                    self.forget();
                    self.account = None;
                }
                _ => {}
            },
            Ask::Connect(typed) => self.connect(&typed, now, publish),
            Ask::Disconnect => self.forget(),
            Ask::Refresh => self.refresh(now),
        }
    }

    /// The account's password and events, as kept.
    fn restore(&mut self, now: i64) {
        let Some(account) = self.account.clone() else {
            return;
        };
        let kept = self.vault.load().map(Zeroizing::new);
        let Some(kept) = kept else {
            return;
        };
        // The item holds « apple-id\npassword ».
        let text = std::str::from_utf8(&kept).unwrap_or("");
        match text.split_once('\n') {
            Some((owner, password)) if owner == account => {
                self.password = Some(Zeroizing::new(password.to_owned()));
            }
            _ => {
                self.vault.forget();
                return;
            }
        }
        self.data = self.read_cache(&account).unwrap_or_default();
        self.data.state = State::Offline;
        self.refresh(now);
    }

    fn connect(&mut self, typed: &str, now: i64, publish: &mut dyn FnMut(&Data)) {
        let Some(account) = self.account.clone() else {
            self.data.error = Error::NotSigningIn.id().to_owned();
            return;
        };
        let Some(password) = icloud::app_password(typed) else {
            self.data.error = Error::WrongPassword.id().to_owned();
            return;
        };
        if self.data.state == State::Connecting {
            return;
        }
        self.data.state = State::Connecting;
        self.data.error.clear();
        publish(&self.data);
        match self.read(&account, &password, now) {
            Ok(data) => {
                let item = Zeroizing::new(format!("{account}\n{}", password.as_str()));
                if !self.vault.keep(item.as_bytes(), &self.label) {
                    tracing::info!("icloud: calendars' password in memory only");
                }
                self.password = Some(password);
                self.data = data;
                self.write_cache(&account);
                tracing::info!(
                    calendars = self.data.calendars.len(),
                    "icloud: calendars connected"
                );
            }
            Err(error) => {
                tracing::info!(error = error.id(), "icloud: calendars not connected");
                self.data.state = State::Off;
                self.data.error = error.id().to_owned();
            }
        }
    }

    /// Reads again with the kept password.
    fn refresh(&mut self, now: i64) {
        let (Some(account), Some(password)) = (self.account.clone(), self.password.clone()) else {
            return;
        };
        if now < self.paused_until {
            return;
        }
        match self.read(&account, &password, now) {
            Ok(data) => {
                let changed =
                    data.calendars != self.data.calendars || data.events != self.data.events;
                self.data = data;
                if changed {
                    self.write_cache(&account);
                }
            }
            Err(Error::Offline) => {
                self.data.state = State::Offline;
                self.data.error.clear();
            }
            Err(Error::WrongPassword) => {
                // Revoked on account.apple.com: nothing kept, the row asks a new one.
                tracing::info!("icloud: the calendars' password was refused");
                self.forget();
                self.data.error = "revoked".to_owned();
            }
            Err(error) => {
                tracing::info!(error = error.id(), "icloud: calendars");
                if error == Error::Refused {
                    self.paused_until =
                        now + i64::try_from(crate::agent::PAUSE.as_secs()).unwrap_or(900);
                }
                self.data.state = State::Offline;
                self.data.error = error.id().to_owned();
            }
        }
    }

    /// The calendars and their events in the window around `now`, from Apple; a calendar whose
    /// tag did not change keeps the events read before, when the window is the same.
    fn read(&self, account: &str, password: &str, now: i64) -> Result<Data, Error> {
        let dav = Dav::new(self.endpoints.clone(), account, password)?;
        let calendars: Vec<Calendar> = dav.calendars()?;
        let from = now.div_euclid(DAY) * DAY - BEFORE;
        let to = now.div_euclid(DAY) * DAY + AFTER;
        let mut events = Vec::new();
        for calendar in &calendars {
            let before = self.data.calendars.iter().find(|c| c.id == calendar.id);
            let same = before.is_some_and(|c| !c.ctag.is_empty() && c.ctag == calendar.ctag)
                && self.data.from == from
                && self.data.to == to
                && self.data.state != State::Off;
            if same {
                events.extend(
                    self.data
                        .events
                        .iter()
                        .filter(|e| e.calendar == calendar.id)
                        .cloned(),
                );
                continue;
            }
            for text in dav.calendar_objects(&calendar.id, from, to)? {
                for o in Object::parse(&text).occurrences(from, to, self.zones.as_ref()) {
                    if events.len() >= MAX_KEPT {
                        break;
                    }
                    events.push(Event {
                        calendar: calendar.id.clone(),
                        uid: o.uid,
                        title: icloud::caldav::clean_name(&o.summary),
                        location: icloud::caldav::clean_name(&o.location),
                        start: o.start,
                        end: o.end,
                        all_day: o.all_day,
                    });
                }
            }
        }
        events.sort_by(|a, b| (a.start, &a.calendar, &a.uid).cmp(&(b.start, &b.calendar, &b.uid)));
        let (books, contacts) = self.read_contacts(&dav)?;
        Ok(Data {
            state: State::Ready,
            error: String::new(),
            updated: u64::try_from(now).unwrap_or(0),
            calendars: calendars
                .into_iter()
                .map(|c| CalendarInfo {
                    id: c.id,
                    name: c.name,
                    color: c.color,
                    ctag: c.ctag,
                })
                .collect(),
            events,
            from,
            to,
            books,
            contacts,
        })
    }

    /// The address books and their contacts (lot IC-12); a book whose tag did not change keeps
    /// the contacts read before. Apple refusing the password, or the network gone, stops the
    /// whole reading; any other failure keeps the contacts read before, the calendars read.
    fn read_contacts(&self, dav: &Dav) -> Result<(Vec<BookInfo>, Vec<ContactInfo>), Error> {
        let kept = || (self.data.books.clone(), self.data.contacts.clone());
        let books = match dav.address_books() {
            Ok(books) => books,
            Err(error @ (Error::WrongPassword | Error::Offline | Error::Refused)) => {
                return Err(error);
            }
            Err(error) => {
                tracing::warn!(
                    error = error.id(),
                    "icloud: the address books were not read"
                );
                return Ok(kept());
            }
        };
        let same = !books.is_empty()
            && self.data.state != State::Off
            && books.len() == self.data.books.len()
            && books.iter().all(|b| {
                !b.ctag.is_empty()
                    && self
                        .data
                        .books
                        .iter()
                        .any(|before| before.id == b.id && before.ctag == b.ctag)
            });
        if same {
            return Ok(kept());
        }
        let mut contacts = Vec::new();
        for book in &books {
            match dav.contacts(&book.id) {
                Ok(found) => contacts.extend(found.into_iter().map(|c| ContactInfo {
                    uid: c.uid,
                    name: c.name,
                    organization: c.organization,
                    emails: c.emails,
                    phones: c.phones,
                })),
                Err(error @ (Error::WrongPassword | Error::Offline | Error::Refused)) => {
                    return Err(error);
                }
                Err(error) => {
                    tracing::warn!(error = error.id(), "icloud: the contacts were not read");
                    return Ok(kept());
                }
            }
        }
        contacts
            .sort_by(|a, b| (icloud_fold(&a.name), &a.uid).cmp(&(icloud_fold(&b.name), &b.uid)));
        contacts.dedup_by(|a, b| !a.uid.is_empty() && a.uid == b.uid);
        contacts.truncate(MAX_KEPT);
        let books = books
            .into_iter()
            .map(|b| BookInfo {
                id: b.id,
                ctag: b.ctag,
            })
            .collect();
        Ok((books, contacts))
    }

    /// The password, the events and their cache forgotten.
    fn forget(&mut self) {
        if self.password.take().is_some() || self.data.state != State::Off {
            tracing::info!("icloud: calendars disconnected");
        }
        self.vault.forget();
        if let Some(file) = self.cache_file()
            && let Err(error) = std::fs::remove_file(&file)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "icloud: the calendars' cache could not be deleted");
        }
        self.data = Data::default();
        self.paused_until = 0;
    }

    fn read_cache(&self, account: &str) -> Option<Data> {
        let file = self.cache_file()?;
        let size = std::fs::metadata(&file).ok()?.len();
        if size > MAX_CACHE {
            return None;
        }
        let cached: Cached = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
        (cached.account == account).then_some(cached.data)
    }

    fn write_cache(&self, account: &str) {
        let Some(file) = self.cache_file() else {
            return;
        };
        let cached = Cached {
            account: account.to_owned(),
            data: self.data.clone(),
        };
        if let Err(error) = write_private(&file, &cached) {
            tracing::warn!(%error, "icloud: the calendars' cache");
        }
    }
}

/// `value` as JSON in `file`, 0600 in a folder 0700, replaced whole.
fn write_private(file: &Path, value: &impl Serialize) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
    let folder = file.parent().unwrap_or(Path::new("."));
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let text = serde_json::to_vec(value).map_err(std::io::Error::other)?;
    let partial = file.with_extension("json.partial");
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&partial)?;
    out.write_all(&text)?;
    out.sync_all()?;
    std::fs::rename(&partial, file)
}

/// The data the bus reads, and what tells the bus it changed.
#[derive(Clone)]
pub struct Shared {
    pub data: Arc<Mutex<Data>>,
    pub zones: Arc<dyn Zones + Send + Sync>,
}

impl Shared {
    pub fn new(zones: Arc<dyn Zones + Send + Sync>) -> Self {
        Self {
            data: Arc::new(Mutex::new(Data::default())),
            zones,
        }
    }

    pub fn read<T>(&self, what: impl Fn(&Data) -> T) -> T {
        what(&self.data.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Keeps `data`; the one before.
    pub fn set(&self, data: &Data) -> Data {
        let mut kept = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *kept, data.clone())
    }
}

/// Serves the asks until every sender is gone: reads again every `REFRESH_EVERY` while
/// connected, every `RETRY_EVERY` while offline. `publish` hears each data with the one before.
pub fn run<V: Vault>(worker: &mut Worker<V>, asks: &Receiver<Ask>, publish: &mut dyn FnMut(&Data)) {
    let mut last = std::time::Instant::now();
    loop {
        let every = match worker.data().state {
            State::Offline => RETRY_EVERY,
            _ => REFRESH_EVERY,
        };
        let ask = match asks.recv_timeout(every.saturating_sub(last.elapsed())) {
            Ok(ask) => ask,
            Err(RecvTimeoutError::Timeout) => Ask::Refresh,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if matches!(ask, Ask::Refresh) {
            last = std::time::Instant::now();
        }
        worker.handle(ask, now_seconds(), publish);
        publish(worker.data());
    }
}

/// A name lowered, for the contacts' order.
fn icloud_fold(name: &str) -> String {
    name.to_lowercase()
}
