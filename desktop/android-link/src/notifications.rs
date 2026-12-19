//! The phone's notifications on the desktop (ADR 0079, lot AN-04).
//!
//! - **Every** notification the phone sends (`kdeconnect.notification`) becomes a desktop
//!   notification: its application's name, its title, its text, its picture, the phone's
//!   actions as buttons. No application is filtered by default; the ones the user muted
//!   (`muted` of `phone.conf`, by Android package, as the iPhone's by bundle) are dropped.
//! - Those the phone already had when the link came up (`silent`) come at low urgency and
//!   without sound, so that a reconnection does not ring.
//! - Removed on the phone (`isCancel`), it closes on the desktop. Dismissed on the desktop, it is
//!   dismissed on the phone (`kdeconnect.notification.request` with `cancel`) when the phone
//!   says it can be (`isClearable`). A button sends `kdeconnect.notification.action`.
//! - At each link of a paired phone, the phone is asked for all it has
//!   (`kdeconnect.notification.request` with `request`).
//! - « Répondre » (lot AN-04b): a notification the phone can answer (`requestReplyId`) gets the
//!   desktop's reply field (`inline-reply`, when the daemon has it); the text typed goes back as
//!   `kdeconnect.notification.reply`. The phone's notification stays on the phone.
//!
//! Untrusted input: every text cleaned (control and direction characters dropped) and bounded,
//! escaped before the body's markup; at most 8 buttons of 32 characters; at most
//! `MAX_OPEN` notifications per phone, the oldest closed first; a picture only as a PNG of at
//! most 512 KiB, fetched from the phone's address with its pinned certificate into
//! `$XDG_RUNTIME_DIR/sherlockos-android` (the user's alone), named by its hash.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use futures_lite::StreamExt;
use kdeconnect::tls::Expected;
use kdeconnect::{Own, Packet};
use serde_json::json;
use zbus::Connection;
use zbus::zvariant::Value;

use crate::service::{Command, Event, Peer, Plugin};

pub const NOTIFICATION: &str = "kdeconnect.notification";
pub const REQUEST: &str = "kdeconnect.notification.request";
pub const ACTION: &str = "kdeconnect.notification.action";
pub const REPLY: &str = "kdeconnect.notification.reply";

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const ICON: &str = "phone";
/// The prefix of a button's key: `action-0`, `action-1`…
const ACTION_KEY: &str = "action-";
/// `NotificationClosed`'s reason when the user dismissed it.
const DISMISSED: u32 = 2;
/// The action that opens the desktop's reply field, and its capability (KDE's extension).
const INLINE_REPLY: &str = "inline-reply";
/// The longest reply sent to the phone, in bytes.
pub const MAX_REPLY: usize = 4 * 1024;

/// The phone's settings in the desktop's folder, shared with the iPhone's (ADR 0078):
/// `muted` lists the applications whose notifications are not shown.
pub const SETTINGS: &str = "phone.conf";

/// The most notifications open per phone.
pub const MAX_OPEN: usize = 64;
/// The bounds of what is shown, in bytes.
const MAX_APP: usize = 64;
const MAX_TITLE: usize = 256;
const MAX_TEXT: usize = 4 * 1024;
const MAX_ACTIONS: usize = 8;
const MAX_ACTION: usize = 32 * 4;
const MAX_KEY: usize = 512;
/// The largest picture fetched.
pub const MAX_ICON: u64 = 512 * 1024;

/// A notification as the phone sends it, cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The phone's key (Android's `StatusBarNotification` key: `0|com.whatsapp|1|…`).
    pub key: String,
    pub app: String,
    /// The Android package, from the key, when it has one.
    pub package: Option<String>,
    pub title: String,
    pub text: String,
    pub clearable: bool,
    pub silent: bool,
    pub actions: Vec<String>,
    /// The reply's id, when the application takes a reply (lot AN-04b).
    pub reply_id: Option<String>,
    /// The picture: its hash (32 hexadecimal digits), its size, its port.
    pub icon: Option<(String, u64, u16)>,
}

/// What a packet asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Show(Shown),
    Cancel(String),
}

/// A text of the phone made safe: control and direction characters dropped (line breaks kept,
/// two at most in a row), trimmed, cut on a character with « … ».
pub fn clean(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut breaks = 0;
    for c in text.chars() {
        let c = match c {
            '\r' => continue,
            '\t' => ' ',
            '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => continue,
            c if c.is_control() && c != '\n' => continue,
            c => c,
        };
        if c == '\n' {
            breaks += 1;
            if breaks > 2 {
                continue;
            }
        } else {
            breaks = 0;
        }
        if out.len() + c.len_utf8() > max {
            while out.len() + '…'.len_utf8() > max {
                out.pop();
            }
            out.push('…');
            break;
        }
        out.push(c);
    }
    out.trim().to_owned()
}

/// The body's markup escaped: the desktop's notifications read `<b>`, `<i>` and entities.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// An Android package name: letters, digits, `_`, parts joined by `.`.
pub fn package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.contains('.')
        && name.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

/// The package of a notification's key, `user|package|id|tag|uid`.
fn package_of(key: &str) -> Option<String> {
    let package = key.split('|').nth(1)?;
    package_name(package).then(|| package.to_owned())
}

fn hash(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Incoming {
    pub fn parse(packet: &Packet) -> Option<Incoming> {
        if packet.kind != NOTIFICATION {
            return None;
        }
        let body = packet.body();
        let key = body
            .string("id")
            .filter(|k| !k.is_empty() && k.len() <= MAX_KEY)?;
        if body.bool("isCancel") == Some(true) {
            return Some(Incoming::Cancel(key.to_owned()));
        }
        let app = clean(body.string("appName").unwrap_or_default(), MAX_APP);
        let title = clean(body.string("title").unwrap_or_default(), MAX_TITLE);
        let mut text = clean(body.string("text").unwrap_or_default(), MAX_TEXT);
        if title.is_empty() && text.is_empty() {
            text = clean(body.string("ticker").unwrap_or_default(), MAX_TEXT);
        }
        let actions = body
            .strings("actions", MAX_ACTIONS)
            .into_iter()
            .map(|label| clean(label, MAX_ACTION))
            .filter(|label| !label.is_empty())
            .collect();
        let icon = match (
            body.string("payloadHash"),
            packet.payload_size,
            packet.payload_port,
        ) {
            (Some(h), Some(size), Some(port)) if hash(h) && size > 0 => u64::try_from(size)
                .ok()
                .map(|size| (h.to_ascii_lowercase(), size, port)),
            _ => None,
        };
        Some(Incoming::Show(Shown {
            key: key.to_owned(),
            package: package_of(key),
            app,
            title,
            text,
            clearable: body.bool("isClearable").unwrap_or(false),
            silent: body.bool("silent").unwrap_or(false),
            actions,
            reply_id: body
                .string("requestReplyId")
                .filter(|id| !id.is_empty() && id.len() <= MAX_KEY)
                .map(str::to_owned),
            icon,
        }))
    }
}

/// The applications muted, from `phone.conf`'s `muted` (comma-separated). A missing or
/// unreadable file mutes nothing.
pub fn muted(file: Option<&Path>) -> Vec<String> {
    let Some(file) = file else { return Vec::new() };
    let Ok(text) = std::fs::read(file) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&text[..text.len().min(64 * 1024)]).into_owned();
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| key.trim() == "muted")
        .flat_map(|(_, value)| {
            value
                .split(',')
                .map(|app| app.trim().to_owned())
                .filter(|app| !app.is_empty())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether `shown` is muted by `muted`: by its package, else by its application's name.
pub fn is_muted(shown: &Shown, muted: &[String]) -> bool {
    muted.iter().any(|m| {
        shown.package.as_deref() == Some(m.as_str()) || (!shown.app.is_empty() && *m == shown.app)
    })
}

enum Job {
    Linked(Peer),
    Packet(Peer, Packet),
    Unpaired(String),
    Action(u32, String),
    Closed(u32, u32),
    Replied(u32, String),
}

/// One notification on the desktop.
struct Open {
    device: String,
    key: String,
    clearable: bool,
    actions: Vec<String>,
    /// The phone's id of the reply, when it takes one.
    reply_id: Option<String>,
}

/// The plugin.
pub struct Notifications {
    bus: Connection,
    /// `phone.conf`, where `muted` is read at each notification.
    settings: Option<PathBuf>,
    /// Where pictures are kept.
    pictures: PathBuf,
    jobs: Option<Sender<Job>>,
    /// The applications seen, for Control Room's « Muet » (lot AN-05).
    seen: crate::seen::Shared,
}

impl Notifications {
    pub fn new(bus: Connection, settings: Option<PathBuf>, pictures: PathBuf) -> Notifications {
        Notifications {
            bus,
            settings,
            pictures,
            jobs: None,
            seen: crate::seen::Shared::default(),
        }
    }

    /// The applications seen are kept in `seen`, which the bus object reads.
    pub fn with_seen(mut self, seen: crate::seen::Shared) -> Notifications {
        self.seen = seen;
        self
    }

    fn job(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Plugin for Notifications {
    fn incoming(&self) -> &'static [&'static str] {
        &[NOTIFICATION]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[REQUEST, ACTION, REPLY]
    }

    fn start(&mut self, own: Arc<Own>, events: Sender<Event>) {
        let (jobs, receiver) = channel();
        self.jobs = Some(jobs.clone());
        // The desktop's answers: buttons and dismissals.
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            if let Err(error) = zbus::block_on(listen(&bus, &jobs)) {
                tracing::warn!(%error, "the notifications' answers are not heard");
            }
        });
        let worker = Worker {
            bus: self.bus.clone(),
            settings: self.settings.clone(),
            pictures: self.pictures.clone(),
            seen: self.seen.clone(),
            own,
            events,
            open: HashMap::new(),
            order: HashMap::new(),
        };
        std::thread::spawn(move || worker.run(receiver));
    }

    fn linked(&mut self, peer: &Peer) {
        self.job(Job::Linked(peer.clone()));
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        self.job(Job::Packet(peer.clone(), packet));
    }

    fn unpaired(&mut self, device_id: &str) {
        self.job(Job::Unpaired(device_id.to_owned()));
    }
}

async fn listen(bus: &Connection, jobs: &Sender<Job>) -> zbus::Result<()> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SERVICE)?
        .path(PATH)?
        .build();
    let mut signals = zbus::MessageStream::for_match_rule(rule, bus, Some(64)).await?;
    while let Some(message) = signals.next().await {
        let Ok(message) = message else { continue };
        let header = message.header();
        let job = match header.member().map(|m| m.as_str()) {
            Some("ActionInvoked") => message
                .body()
                .deserialize::<(u32, String)>()
                .ok()
                .map(|(id, key)| Job::Action(id, key)),
            Some("NotificationClosed") => message
                .body()
                .deserialize::<(u32, u32)>()
                .ok()
                .map(|(id, reason)| Job::Closed(id, reason)),
            Some("NotificationReplied") => message
                .body()
                .deserialize::<(u32, String)>()
                .ok()
                .map(|(id, text)| Job::Replied(id, text)),
            _ => None,
        };
        if let Some(job) = job
            && jobs.send(job).is_err()
        {
            break;
        }
    }
    Ok(())
}

struct Worker {
    bus: Connection,
    settings: Option<PathBuf>,
    pictures: PathBuf,
    seen: crate::seen::Shared,
    own: Arc<Own>,
    events: Sender<Event>,
    /// By the desktop's id.
    open: HashMap<u32, Open>,
    /// Per phone, the desktop's ids in the order shown.
    order: HashMap<String, VecDeque<u32>>,
}

impl Worker {
    fn run(mut self, jobs: Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            match job {
                Job::Linked(peer) => {
                    self.send(&peer.id, Packet::with(REQUEST, json!({"request": true})))
                }
                Job::Packet(peer, packet) => match Incoming::parse(&packet) {
                    Some(Incoming::Show(shown)) => self.show(&peer, shown),
                    Some(Incoming::Cancel(key)) => {
                        if let Some(id) = self.find(&peer.id, &key) {
                            self.close(id);
                        }
                    }
                    None => tracing::debug!(device = %peer.id, "a notification unreadable"),
                },
                Job::Unpaired(device) => {
                    let ids: Vec<u32> = self.order.remove(&device).unwrap_or_default().into();
                    for id in ids {
                        self.close(id);
                    }
                }
                Job::Action(id, key) => self.action(id, &key),
                Job::Closed(id, reason) => self.closed(id, reason),
                Job::Replied(id, text) => self.replied(id, &text),
            }
        }
    }

    fn send(&self, device: &str, packet: Packet) {
        let _ = self
            .events
            .send(Event::Command(Command::Send(device.to_owned(), packet)));
    }

    fn find(&self, device: &str, key: &str) -> Option<u32> {
        self.open
            .iter()
            .find(|(_, open)| open.device == device && open.key == key)
            .map(|(id, _)| *id)
    }

    fn show(&mut self, peer: &Peer, shown: Shown) {
        // Seen even when muted or switched off, so that it can be unmuted.
        if let Some(package) = &shown.package {
            crate::seen::lock(&self.seen).app(package, &shown.app);
        }
        if !crate::switched_on(self.settings.as_deref(), |c| c.notifications) {
            tracing::debug!("the phone's notifications are switched off");
            return;
        }
        let muted = muted(self.settings.as_deref());
        if is_muted(&shown, &muted) {
            tracing::debug!(app = %shown.app, "muted");
            return;
        }
        let picture = shown
            .icon
            .as_ref()
            .and_then(|icon| self.picture(peer, icon));
        let replaces = self.find(&peer.id, &shown.key).unwrap_or(0);
        let app = if shown.app.is_empty() {
            peer.name.clone()
        } else {
            shown.app.clone()
        };
        let summary = if shown.title.is_empty() {
            app.clone()
        } else {
            shown.title.clone()
        };
        let keys: Vec<String> = (0..shown.actions.len())
            .map(|i| format!("{ACTION_KEY}{i}"))
            .collect();
        let mut actions: Vec<&str> = Vec::new();
        // The reply field first: the message's own answer, as on the phone.
        let reply_id = shown.reply_id.clone().filter(|_| self.inline_reply());
        if reply_id.is_some() {
            actions.push(INLINE_REPLY);
            actions.push(sherlock_ui::notifications::text::REPLY.get());
        }
        for (key, label) in keys.iter().zip(&shown.actions) {
            actions.push(key);
            actions.push(label);
        }
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        if shown.silent {
            hints.insert("urgency", Value::U8(0));
            hints.insert("suppress-sound", Value::Bool(true));
        }
        if let Some(picture) = &picture {
            hints.insert(
                "image-path",
                Value::from(picture.to_string_lossy().into_owned()),
            );
        }
        let body = escape(&shown.text);
        let reply = zbus::block_on(self.bus.call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(
                app.as_str(),
                replaces,
                ICON,
                summary.as_str(),
                body.as_str(),
                actions,
                hints,
                -1i32,
            ),
        ));
        let id: u32 = match reply.and_then(|r| r.body().deserialize()) {
            Ok(id) => id,
            Err(error) => {
                tracing::info!(%error, "a notification of the phone not shown");
                return;
            }
        };
        if replaces != 0 && replaces != id {
            self.forget(replaces);
        }
        self.open.insert(
            id,
            Open {
                device: peer.id.clone(),
                key: shown.key,
                clearable: shown.clearable,
                actions: shown.actions,
                reply_id,
            },
        );
        let order = self.order.entry(peer.id.clone()).or_default();
        order.retain(|kept| *kept != id);
        order.push_back(id);
        if order.len() > MAX_OPEN
            && let Some(oldest) = order.pop_front()
        {
            self.close(oldest);
        }
    }

    /// Whether the desktop's notifications take a reply typed in the bubble (`inline-reply`).
    fn inline_reply(&self) -> bool {
        let capabilities = zbus::block_on(self.bus.call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "GetCapabilities",
            &(),
        ));
        capabilities
            .and_then(|reply| reply.body().deserialize::<Vec<String>>())
            .is_ok_and(|all| all.iter().any(|c| c == INLINE_REPLY))
    }

    /// The text typed in the reply field of `id`, sent to the phone. The desktop closes the
    /// notification after: it is forgotten here first, so that the phone keeps its own.
    fn replied(&mut self, id: u32, text: &str) {
        let Some(open) = self.forget(id) else { return };
        let Some(reply_id) = open.reply_id else {
            return;
        };
        let message = clean(text, MAX_REPLY);
        if message.is_empty() {
            return;
        }
        let packet = Packet::with(
            REPLY,
            json!({"requestReplyId": reply_id, "message": message}),
        );
        self.send(&open.device, packet);
    }

    /// The picture of a notification, fetched once: `<hash>.png` in the runtime folder.
    fn picture(&self, peer: &Peer, (hash, size, port): &(String, u64, u16)) -> Option<PathBuf> {
        if *size > MAX_ICON {
            return None;
        }
        let path = self.pictures.join(format!("{hash}.png"));
        if path.exists() {
            return Some(path);
        }
        create_private_dir(&self.pictures).ok()?;
        let mut bytes = Vec::new();
        let expected = Expected {
            device_id: peer.id.clone(),
            pinned: Some(peer.pin.clone()),
        };
        let address = std::net::SocketAddr::new(peer.ip, *port);
        match kdeconnect::payload::fetch(address, &self.own, expected, *size, MAX_ICON, &mut bytes)
        {
            Ok(n) if n == *size && bytes.starts_with(b"\x89PNG\r\n\x1a\n") => {}
            Ok(_) => return None,
            Err(error) => {
                tracing::info!(%error, "a notification's picture not fetched");
                return None;
            }
        }
        let temporary = self.pictures.join(format!(".{hash}.part"));
        std::fs::write(&temporary, &bytes).ok()?;
        std::fs::rename(&temporary, &path).ok()?;
        Some(path)
    }

    fn close(&mut self, id: u32) {
        self.forget(id);
        let _ = zbus::block_on(self.bus.call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "CloseNotification",
            &(id,),
        ));
    }

    fn forget(&mut self, id: u32) -> Option<Open> {
        let open = self.open.remove(&id)?;
        if let Some(order) = self.order.get_mut(&open.device) {
            order.retain(|kept| *kept != id);
        }
        Some(open)
    }

    fn action(&mut self, id: u32, key: &str) {
        let Some(open) = self.open.get(&id) else {
            return;
        };
        let Some(index) = key
            .strip_prefix(ACTION_KEY)
            .and_then(|i| i.parse::<usize>().ok())
        else {
            return;
        };
        let Some(label) = open.actions.get(index) else {
            return;
        };
        let packet = Packet::with(ACTION, json!({"key": open.key, "action": label}));
        self.send(&open.device, packet);
    }

    fn closed(&mut self, id: u32, reason: u32) {
        if reason != DISMISSED {
            // Expired: it stays on the phone and in the desktop's centre.
            return;
        }
        let Some(open) = self.forget(id) else { return };
        if open.clearable {
            self.send(
                &open.device,
                Packet::with(REQUEST, json!({"cancel": open.key})),
            );
        }
    }
}

/// A folder only the user reads.
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// The folder of the pictures: `$XDG_RUNTIME_DIR/sherlockos-android`.
pub fn pictures_dir() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    runtime
        .is_absolute()
        .then(|| runtime.join("sherlockos-android"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A notification as KDE Connect's Android application sends it.
    fn whatsapp() -> Packet {
        Packet::with(
            NOTIFICATION,
            json!({
                "id": "0|com.whatsapp|1|null|10215",
                "appName": "WhatsApp",
                "title": "Maman",
                "text": "Tu viens dîner ?\u{202e} <b>",
                "isClearable": true,
                "actions": ["Marquer comme lu", "", 42],
                "requestReplyId": "a1b2",
                "time": "1734512345678",
            }),
        )
    }

    #[test]
    fn a_notification_of_the_phone_is_read_and_cleaned() {
        let Some(Incoming::Show(shown)) = Incoming::parse(&whatsapp()) else {
            panic!("not read");
        };
        assert_eq!(shown.package.as_deref(), Some("com.whatsapp"));
        assert_eq!(shown.app, "WhatsApp");
        assert_eq!(shown.title, "Maman");
        assert_eq!(shown.text, "Tu viens dîner ? <b>");
        assert_eq!(escape(&shown.text), "Tu viens dîner ? &lt;b&gt;");
        assert_eq!(shown.actions, vec!["Marquer comme lu".to_owned()]);
        assert_eq!(shown.reply_id.as_deref(), Some("a1b2"));
        assert!(shown.clearable && !shown.silent);
        assert_eq!(shown.icon, None);
        let cancel = Packet::with(NOTIFICATION, json!({"id": "k", "isCancel": true}));
        assert_eq!(Incoming::parse(&cancel), Some(Incoming::Cancel("k".into())));
        assert_eq!(
            Incoming::parse(&Packet::with(NOTIFICATION, json!({}))),
            None
        );
    }

    #[test]
    fn texts_are_bounded_and_without_controls() {
        assert_eq!(clean("a\u{0}b\r\n\n\n\nc\u{2066}", 100), "ab\n\nc");
        let long = clean(&"é".repeat(100), 21);
        assert!(long.len() <= 21 && long.ends_with('…'));
        assert!(package_name("com.google.android.apps.messaging"));
        assert!(!package_name("WhatsApp"));
        assert!(!package_name("com..x"));
        assert_eq!(
            package_of("0|com.whatsapp|1|null|10215").as_deref(),
            Some("com.whatsapp")
        );
        assert_eq!(package_of("nothing"), None);
    }

    #[test]
    fn the_muted_applications_are_read_from_the_settings() {
        let dir = std::env::temp_dir().join(format!("android-muted-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("phone.conf");
        std::fs::write(
            &file,
            "notifications = true\nmuted = com.whatsapp, com.burbn.instagram\n",
        )
        .unwrap();
        let muted = muted(Some(&file));
        assert_eq!(muted, vec!["com.whatsapp", "com.burbn.instagram"]);
        let Some(Incoming::Show(shown)) = Incoming::parse(&whatsapp()) else {
            panic!()
        };
        assert!(is_muted(&shown, &muted));
        assert!(!is_muted(&shown, &[]));
        assert!(super::muted(Some(&dir.join("none"))).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
