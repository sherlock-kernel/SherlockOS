//! Files both ways with the phone (ADR 0079, lot AN-10), KDE Connect's `kdeconnect.share.request`.
//!
//! - **Received**: a file the phone shares is fetched from the phone (its address, its pinned
//!   certificate) into « Téléchargements », under a name of its own (`photo (2).jpg` when
//!   `photo.jpg` is there), first as a hidden `.part` renamed once whole. A notification follows
//!   it with a bar while it comes; then « Fichier reçu », a click showing it in Evidence. A text
//!   shared is shown; a link is shown, and opened in the browser only when the user clicks
//!   « Ouvrir le lien » (`http` and `https` only). Nothing is opened by itself.
//! - **Sent**: `SendFiles(device, files)` on `org.sherlockos.Android1.Files` (the same object as
//!   `org.sherlockos.Android1`): each file offered on a port of 1739 to 1764 to the phone's
//!   address only, inside TLS with its pinned certificate, the phone told by a
//!   `kdeconnect.share.request` with the file's name and size; a notification with a bar, then
//!   « Envoyé à … » or what went wrong. The sharing agent's picker calls it (`docs/android.md`).
//! - An MMS's attachment « Téléphone » asks (`kdeconnect.sms.attachment_file`, lot AN-08) is
//!   received as a file the phone shares.
//! - `$XDG_RUNTIME_DIR/sherlockos-android/linked` exists while a paired phone is linked: Evidence's
//!   « Envoyer à un appareil… » reads it without waking anything.
//!
//! Untrusted input: a name loses its folders, control and direction characters, a leading dot,
//! and is cut to 255 bytes; a size above `MAX_FILE`, or more than the disk can take, is refused
//! before connecting; texts are cleaned and bounded.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use kdeconnect::payload::Offer;
use kdeconnect::tls::Expected;
use kdeconnect::{Own, Packet};
use serde_json::json;
use sherlock_ui::android as texts;
use zbus::Connection;
use zbus::zvariant::Value;

use crate::notifications::{clean, escape};
use crate::service::{Command, Event, Peer, Plugin};

pub const SHARE: &str = "kdeconnect.share.request";
pub const SHARE_UPDATE: &str = "kdeconnect.share.request.update";

/// The interface served beside `org.sherlockos.Android1`, on the same object.
pub const INTERFACE: &str = "org.sherlockos.Android1.Files";

/// The largest file received: a long video, never a disk.
pub const MAX_FILE: u64 = 64 * 1024 * 1024 * 1024;
/// The files sent at once, at most (the sharing agent's bound).
pub const MAX_SENT: usize = 100;
/// The longest text and link shown, in bytes.
const MAX_TEXT: usize = 4 * 1024;
const MAX_URL: usize = 2 * 1024;
/// The longest file name kept, in bytes.
const MAX_NAME: usize = 255;
/// A file smaller than this comes without a bar: it is there before the bar would show.
const QUIET_BELOW: u64 = 4 * 1024 * 1024;

const SERVICE: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS: &str = "/org/freedesktop/Notifications";
const ICON: &str = "phone";
/// Evidence, which shows a file in its folder, selected (as the sharing agent's notices).
const EVIDENCE: &str = "evidence";
const BROWSER: &str = "xdg-open";

/// What the phone shares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shared {
    /// A file, its name cleaned, its size, the port it is offered on, and how many come in all.
    File {
        name: String,
        size: u64,
        port: u16,
        count: u32,
    },
    Text(String),
    /// An `http` or `https` link.
    Link(String),
}

impl Shared {
    pub fn parse(packet: &Packet) -> Option<Shared> {
        // An MMS's attachment asked from « Téléphone » (lot AN-08) comes as a shared file.
        if packet.kind != SHARE && packet.kind != crate::messages::ATTACHMENT_FILE {
            return None;
        }
        let body = packet.body();
        if let Some(name) = body.string("filename") {
            let size = u64::try_from(packet.payload_size?).ok()?;
            let port = packet.payload_port?;
            let count = body
                .i64("numberOfFiles")
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n >= 1)
                .unwrap_or(1);
            return Some(Shared::File {
                name: file_name(name),
                size,
                port,
                count,
            });
        }
        if let Some(url) = body.string("url") {
            let url = clean(url, MAX_URL);
            return web_link(&url).then_some(Shared::Link(url));
        }
        let text = clean(body.string("text")?, MAX_TEXT);
        (!text.is_empty()).then_some(Shared::Text(text))
    }
}

/// Whether `url` is a web link, the only kind offered to open: no `file:`, no `javascript:`.
pub fn web_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// A file name the phone gave, made safe: its last part only, without control and direction
/// characters nor a leading dot, cut to 255 bytes on a character, the extension kept;
/// « fichier » when nothing is left.
pub fn file_name(given: &str) -> String {
    let last = given.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut name: String = clean(last, MAX_NAME * 2)
        .chars()
        .filter(|c| *c != '\n' && *c != '…')
        .collect();
    name = name.trim().trim_start_matches('.').trim().to_owned();
    if name.len() > MAX_NAME {
        let (stem, extension) = split_extension(&name);
        let room = MAX_NAME.saturating_sub(extension.len());
        let mut stem = stem.to_owned();
        while stem.len() > room {
            stem.pop();
        }
        name = format!("{stem}{extension}");
    }
    if name.is_empty() {
        texts::FILE.get().to_owned()
    } else {
        name
    }
}

/// `photo.jpg` as `photo` and `.jpg`; a name without a dot (or a long one after it) has none.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 16 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// A name of `folder` nothing has: `name`, else `photo (2).jpg`, `photo (3).jpg`…
pub fn free_name(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, extension) = split_extension(name);
    (2..10_000)
        .map(|n| folder.join(format!("{stem} ({n}){extension}")))
        .find(|path| !path.exists())
        .unwrap_or_else(|| folder.join(format!("{stem} ({}){extension}", std::process::id())))
}

/// The folder files land in: `XDG_DOWNLOAD_DIR` of `$XDG_CONFIG_HOME/user-dirs.dirs`
/// (« Téléchargements » in French), else `~/Downloads`, as the sharing agent and the dock read
/// it.
pub fn downloads() -> Option<PathBuf> {
    use std::io::Read;
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let mut text = String::new();
    let read = File::open(config.join("user-dirs.dirs"))
        .and_then(|file| file.take(64 * 1024).read_to_string(&mut text));
    let found = read.ok().and_then(|_| {
        text.lines().find_map(|line| {
            let value = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=")?;
            let value = value.trim().trim_matches('"');
            let path = match value.strip_prefix("$HOME") {
                Some(rest) => home.join(rest.trim_start_matches('/')),
                None => PathBuf::from(value),
            };
            (path.is_absolute() && path != home).then_some(path)
        })
    });
    Some(found.unwrap_or_else(|| home.join("Downloads")))
}

/// The file that says a paired phone is linked: `$XDG_RUNTIME_DIR/sherlockos-android/linked`.
pub fn marker() -> Option<PathBuf> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    runtime
        .is_absolute()
        .then(|| runtime.join("sherlockos-android").join("linked"))
}

/// Where the plugin puts and offers files.
#[derive(Debug, Clone)]
pub struct Places {
    /// Where received files go; `None`: nothing is received.
    pub downloads: Option<PathBuf>,
    /// The marker file, `None` in the tests that do not look at it.
    pub marker: Option<PathBuf>,
    /// Where files are offered: every address, 1739 to 1764 (the tests: the loopback).
    pub offer_ip: IpAddr,
    pub offer_ports: RangeInclusive<u16>,
}

impl Places {
    /// The session's.
    pub fn session() -> Places {
        Places {
            downloads: downloads(),
            marker: marker(),
            offer_ip: IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
            offer_ports: kdeconnect::payload::MIN_PORT..=kdeconnect::payload::MAX_PORT,
        }
    }
}

/// What the plugin and its bus object share.
struct Inner {
    bus: Connection,
    places: Places,
    own: Option<Arc<Own>>,
    events: Option<Sender<Event>>,
    /// The paired phones linked now.
    linked: HashMap<String, Peer>,
    /// Sendings under way, by phone: one at a time each.
    sending: Vec<String>,
}

type State = Arc<Mutex<Inner>>;

fn lock(state: &State) -> std::sync::MutexGuard<'_, Inner> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The plugin.
pub struct Files {
    state: State,
}

impl Files {
    pub fn new(bus: Connection, places: Places) -> Files {
        Files {
            state: Arc::new(Mutex::new(Inner {
                bus,
                places,
                own: None,
                events: None,
                linked: HashMap::new(),
                sending: Vec::new(),
            })),
        }
    }

    fn mark(&self) {
        let state = lock(&self.state);
        let Some(marker) = &state.places.marker else {
            return;
        };
        if state.linked.is_empty() {
            let _ = std::fs::remove_file(marker);
        } else {
            if let Some(folder) = marker.parent() {
                let _ = create_private_dir(folder);
            }
            let _ = std::fs::write(marker, b"");
        }
    }
}

impl Plugin for Files {
    fn incoming(&self) -> &'static [&'static str] {
        &[SHARE, SHARE_UPDATE, crate::messages::ATTACHMENT_FILE]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[SHARE]
    }

    fn start(&mut self, own: Arc<Own>, events: Sender<Event>) {
        let bus = {
            let mut state = lock(&self.state);
            state.own = Some(own);
            state.events = Some(events);
            state.bus.clone()
        };
        let object = FilesObject {
            state: self.state.clone(),
        };
        if let Err(error) = zbus::block_on(bus.object_server().at(crate::bus::PATH, object)) {
            tracing::warn!(%error, "SendFiles not served");
        }
        self.mark();
    }

    fn linked(&mut self, peer: &Peer) {
        lock(&self.state)
            .linked
            .insert(peer.id.clone(), peer.clone());
        self.mark();
    }

    fn unlinked(&mut self, device_id: &str) {
        lock(&self.state).linked.remove(device_id);
        self.mark();
    }

    fn unpaired(&mut self, device_id: &str) {
        self.unlinked(device_id);
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        let Some(shared) = Shared::parse(&packet) else {
            return;
        };
        let state = self.state.clone();
        let peer = peer.clone();
        // Off the loop: a file takes the time it takes.
        let _ = std::thread::Builder::new()
            .name("android-receive".into())
            .spawn(move || receive(&state, &peer, shared));
    }
}

/// A file, a text or a link from the phone.
fn receive(state: &State, peer: &Peer, shared: Shared) {
    let (bus, own, downloads) = {
        let state = lock(state);
        (
            state.bus.clone(),
            state.own.clone(),
            state.places.downloads.clone(),
        )
    };
    match shared {
        Shared::Text(text) => {
            let summary = texts::TEXT_RECEIVED.get().to_owned();
            notify(&bus, 0, &peer.name, &summary, &escape(&text), None, &[]);
        }
        Shared::Link(url) => {
            let summary = texts::LINK_RECEIVED.get().to_owned();
            let actions = [("open", texts::OPEN_LINK.get())];
            let body = escape(&url);
            spawn_click(bus, peer.name.clone(), summary, body, &actions, move |_| {
                start(BROWSER, &url)
            });
        }
        Shared::File {
            name, size, port, ..
        } => {
            let (Some(own), Some(folder)) = (own, downloads) else {
                return;
            };
            match fetch(&bus, peer, &own, &folder, &name, size, port) {
                Ok(path) => {
                    let summary = texts::FILE_RECEIVED.get().to_owned();
                    let shown = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let actions = [("show", texts::SHOW_IN_EVIDENCE.get())];
                    spawn_click(
                        bus,
                        peer.name.clone(),
                        summary,
                        escape(&shown),
                        &actions,
                        move |_| start(EVIDENCE, &path.to_string_lossy()),
                    );
                }
                Err(error) => {
                    tracing::info!(%error, "a file of the phone not received");
                    let summary = texts::RECEIVE_FAILED.get();
                    let body = sherlock_ui::t!("android-receive-failed-body", file = escape(&name));
                    notify(&bus, 0, &peer.name, summary, &body, None, &[]);
                }
            }
        }
    }
}

/// Fetches a file into `folder`, its bar shown while it comes: the path it got.
fn fetch(
    bus: &Connection,
    peer: &Peer,
    own: &Own,
    folder: &Path,
    name: &str,
    size: u64,
    port: u16,
) -> Result<PathBuf, String> {
    if size > MAX_FILE {
        return Err(format!("{size} bytes, above the bound"));
    }
    create_private_dir(folder).map_err(|e| e.to_string())?;
    if let Some(free) = free_space(folder)
        && free < size
    {
        return Err(format!("{size} bytes, {free} free"));
    }
    // Hidden, and short whatever the name: a name of 255 bytes leaves no room for more.
    let partial = folder.join(format!(".android-{}-{port}.part", std::process::id()));
    let file = File::create(&partial).map_err(|e| e.to_string())?;
    let summary = texts::RECEIVING.get().to_owned();
    let mut sink = Progress::new(bus, &peer.name, summary, escape(name), size, file);
    let expected = Expected {
        device_id: peer.id.clone(),
        pinned: Some(peer.pin.clone()),
    };
    let address = std::net::SocketAddr::new(peer.ip, port);
    let got = kdeconnect::payload::fetch(address, own, expected, size, MAX_FILE, &mut sink);
    sink.done();
    match got {
        Ok(n) if n == size => {
            let path = free_name(folder, name);
            std::fs::rename(&partial, &path).map_err(|e| e.to_string())?;
            Ok(path)
        }
        Ok(n) => {
            let _ = std::fs::remove_file(&partial);
            Err(format!("{n} bytes of {size}"))
        }
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            Err(error.to_string())
        }
    }
}

/// The free bytes of the disk of `folder`.
fn free_space(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is a C string that outlives the call; `stat` is written by it on success.
    let done = unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) };
    if done != 0 {
        return None;
    }
    // SAFETY: `statvfs` returned 0, so it filled `stat`.
    let stat = unsafe { stat.assume_init() };
    Some(stat.f_bavail.saturating_mul(stat.f_frsize))
}

/// A writer that shows its share in a notification with a bar, at most every 2 %, from
/// `QUIET_BELOW` up.
struct Progress<'a, W: Write> {
    bus: &'a Connection,
    app: &'a str,
    summary: String,
    body: String,
    total: u64,
    done: u64,
    shown: Option<(u32, u8)>,
    inner: W,
}

impl<'a, W: Write> Progress<'a, W> {
    fn new(
        bus: &'a Connection,
        app: &'a str,
        summary: String,
        body: String,
        total: u64,
        inner: W,
    ) -> Self {
        Progress {
            bus,
            app,
            summary,
            body,
            total,
            done: 0,
            shown: None,
            inner,
        }
    }

    fn show(&mut self) {
        if self.total < QUIET_BELOW {
            return;
        }
        let percent =
            u8::try_from(self.done.saturating_mul(100) / self.total.max(1)).unwrap_or(100);
        let (replaces, last) = self.shown.unwrap_or((0, 0));
        if self.shown.is_some() && percent < last.saturating_add(2) && percent < 100 {
            return;
        }
        let id = notify(
            self.bus,
            replaces,
            self.app,
            &self.summary,
            &self.body,
            Some(percent),
            &[],
        )
        .unwrap_or(replaces);
        self.shown = Some((id, percent));
    }

    /// The bar goes.
    fn done(&mut self) {
        if let Some((id, _)) = self.shown.take() {
            close(self.bus, id);
        }
    }
}

impl<W: Write> Write for Progress<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(bytes)?;
        self.done += n as u64;
        self.show();
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// A notification of the phone's: its id. `progress`: a bar (the `value` hint).
fn notify(
    bus: &Connection,
    replaces: u32,
    app: &str,
    summary: &str,
    body: &str,
    progress: Option<u8>,
    actions: &[&str],
) -> Option<u32> {
    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
    if let Some(percent) = progress {
        hints.insert("value", Value::I32(i32::from(percent)));
        hints.insert("suppress-sound", Value::Bool(true));
    }
    let reply = zbus::block_on(bus.call_method(
        Some(SERVICE),
        NOTIFICATIONS,
        Some(SERVICE),
        "Notify",
        &(app, replaces, ICON, summary, body, actions, hints, -1i32),
    ));
    match reply.and_then(|r| r.body().deserialize::<u32>()) {
        Ok(id) => Some(id),
        Err(error) => {
            tracing::info!(%error, "a notification of the phone's files not shown");
            None
        }
    }
}

fn close(bus: &Connection, id: u32) {
    let _ = zbus::block_on(bus.call_method(
        Some(SERVICE),
        NOTIFICATIONS,
        Some(SERVICE),
        "CloseNotification",
        &(id,),
    ));
}

/// A notification with buttons (and a click on it doing the first's), waited for on a thread
/// of its own: `then` runs with the key pressed.
fn spawn_click(
    bus: Connection,
    app: String,
    summary: String,
    body: String,
    actions: &[(&str, &str)],
    then: impl FnOnce(&str) + Send + 'static,
) {
    let mut list: Vec<String> = vec!["default".into(), String::new()];
    for (key, label) in actions {
        list.push((*key).to_owned());
        list.push((*label).to_owned());
    }
    let _ = std::thread::Builder::new()
        .name("android-files-notice".into())
        .spawn(move || {
            let pressed = zbus::block_on(wait_for_click(&bus, &app, &summary, &body, &list));
            if let Some(key) = pressed {
                then(&key);
            }
        });
}

async fn wait_for_click(
    bus: &Connection,
    app: &str,
    summary: &str,
    body: &str,
    actions: &[String],
) -> Option<String> {
    use futures_lite::StreamExt;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SERVICE)
        .ok()?
        .path(NOTIFICATIONS)
        .ok()?
        .build();
    let mut signals = zbus::MessageStream::for_match_rule(rule, bus, Some(16))
        .await
        .ok()?;
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let reply = bus
        .call_method(
            Some(SERVICE),
            NOTIFICATIONS,
            Some(SERVICE),
            "Notify",
            &(app, 0u32, ICON, summary, body, actions, hints, -1i32),
        )
        .await
        .ok()?;
    let id: u32 = reply.body().deserialize().ok()?;
    while let Some(message) = signals.next().await {
        let Ok(message) = message else { continue };
        let header = message.header();
        match header.member().map(|m| m.as_str()) {
            Some("ActionInvoked") => {
                if let Ok((got, key)) = message.body().deserialize::<(u32, String)>()
                    && got == id
                {
                    return Some(key);
                }
            }
            Some("NotificationClosed") => {
                if let Ok((got, _)) = message.body().deserialize::<(u32, u32)>()
                    && got == id
                {
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

/// Starts `program` with one argument, in the session's place for it (`SHERLOCKOS_BIN` first,
/// the tests' fakes).
pub(crate) fn start(program: &str, argument: &str) {
    let path = std::env::var_os("SHERLOCKOS_BIN")
        .map(|dir| Path::new(&dir).join(program))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| program.into());
    match std::process::Command::new(&path)
        .arg(argument)
        .stdin(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            let _ = std::thread::spawn(move || child.wait());
        }
        Err(error) => tracing::warn!(%error, program, "not started"),
    }
}

/// `org.sherlockos.Android1.Files`.
struct FilesObject {
    state: State,
}

#[zbus::interface(name = "org.sherlockos.Android1.Files")]
impl FilesObject {
    /// Sends `files` (absolute paths of regular files, 100 at most; the others are left out)
    /// to the paired phone `device`, linked now. An error when it is not, or nothing is left.
    fn send_files(&self, device: String, files: Vec<String>) -> zbus::fdo::Result<()> {
        let files: Vec<PathBuf> = sendable(files.into_iter().map(PathBuf::from));
        if files.is_empty() {
            return Err(zbus::fdo::Error::InvalidArgs("no file to send".into()));
        }
        let peer = {
            let mut state = lock(&self.state);
            let Some(peer) = state.linked.get(&device).cloned() else {
                return Err(zbus::fdo::Error::Failed("the phone is not linked".into()));
            };
            if state.sending.contains(&device) {
                return Err(zbus::fdo::Error::Failed("a sending is under way".into()));
            }
            state.sending.push(device.clone());
            peer
        };
        let state = self.state.clone();
        let _ = std::thread::Builder::new()
            .name("android-send".into())
            .spawn(move || {
                send(&state, &peer, &files);
                lock(&state).sending.retain(|d| *d != peer.id);
            });
        Ok(())
    }

    /// The paired phones linked now, which files can be sent to: id and name.
    fn linked(&self) -> Vec<(String, String)> {
        let mut linked: Vec<(String, String)> = lock(&self.state)
            .linked
            .values()
            .map(|peer| (peer.id.clone(), peer.name.clone()))
            .collect();
        linked.sort();
        linked
    }
}

/// The files that may be sent: absolute paths of regular files, each once, `MAX_SENT` at most.
pub fn sendable(given: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in given {
        if kept.len() == MAX_SENT {
            break;
        }
        if path.is_absolute() && path.is_file() && !kept.contains(&path) {
            kept.push(path);
        }
    }
    kept
}

/// Sends `files` to `peer`, one after the other, the bar showing all of them.
fn send(state: &State, peer: &Peer, files: &[PathBuf]) {
    let (bus, own, events, ip, ports) = {
        let state = lock(state);
        let (Some(own), Some(events)) = (state.own.clone(), state.events.clone()) else {
            return;
        };
        (
            state.bus.clone(),
            own,
            events,
            state.places.offer_ip,
            state.places.offer_ports.clone(),
        )
    };
    let sizes: Vec<u64> = files
        .iter()
        .map(|f| f.metadata().map(|m| m.len()).unwrap_or(0))
        .collect();
    let total: u64 = sizes.iter().sum();
    let count = u32::try_from(files.len()).unwrap_or(u32::MAX);
    let summary = sherlock_ui::t!("android-sending", name = peer.name.as_str());
    let body = texts::files(files.len());
    let mut progress = Progress::new(&bus, &peer.name, summary, body, total, std::io::sink());
    let mut failed = None;
    for (path, size) in files.iter().zip(&sizes) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let result = File::open(path)
            .map_err(|e| e.to_string())
            .and_then(|mut file| {
                let offer = Offer::listen_on(ip, ports.clone()).map_err(|e| e.to_string())?;
                let mut packet = Packet::with(
                    SHARE,
                    json!({
                        "filename": name,
                        "numberOfFiles": count,
                        "totalPayloadSize": total,
                    }),
                );
                packet.payload_size = i64::try_from(*size).ok();
                packet.payload_port = Some(offer.port);
                let _ = events.send(Event::Command(Command::Send(peer.id.clone(), packet)));
                let expected = Expected {
                    device_id: peer.id.clone(),
                    pinned: Some(peer.pin.clone()),
                };
                let mut counted = Counted {
                    file: &mut file,
                    progress: &mut progress,
                };
                offer
                    .serve(peer.ip, &own, expected, &mut counted, *size)
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(sent) if sent == *size => {}
            Ok(sent) => {
                failed = Some(format!("{sent} bytes of {size}"));
                break;
            }
            Err(error) => {
                failed = Some(error);
                break;
            }
        }
    }
    progress.done();
    match failed {
        None => {
            let summary = sherlock_ui::t!("android-sent", name = peer.name.as_str());
            notify(
                &bus,
                0,
                &peer.name,
                &summary,
                &texts::files(files.len()),
                None,
                &[],
            );
        }
        Some(error) => {
            tracing::info!(%error, "files not sent to the phone");
            let summary = sherlock_ui::t!("android-send-failed", name = peer.name.as_str());
            notify(
                &bus,
                0,
                &peer.name,
                &summary,
                texts::SEND_FAILED_BODY.get(),
                None,
                &[],
            );
        }
    }
}

/// A file read for the phone, its bytes counted on the bar.
struct Counted<'a, 'b, R: std::io::Read> {
    file: &'a mut R,
    progress: &'a mut Progress<'b, std::io::Sink>,
}

impl<R: std::io::Read> std::io::Read for Counted<'_, '_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(buffer)?;
        let _ = self.progress.write(&buffer[..n])?;
        Ok(n)
    }
}

/// A folder only the user reads (for the marker; « Téléchargements » exists already).
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: i64, port: u16) -> Packet {
        let mut packet = Packet::with(SHARE, json!({"filename": name, "numberOfFiles": 2}));
        packet.payload_size = Some(size);
        packet.payload_port = Some(port);
        packet
    }

    #[test]
    fn what_the_phone_shares_is_read_and_cleaned() {
        assert_eq!(
            Shared::parse(&file("../../.bashrc", 10, 1739)),
            Some(Shared::File {
                name: "bashrc".into(),
                size: 10,
                port: 1739,
                count: 2
            })
        );
        assert_eq!(
            Shared::parse(&file("IMG_2041\u{202e}gpj.exe", 10, 1739)),
            Some(Shared::File {
                name: "IMG_2041gpj.exe".into(),
                size: 10,
                port: 1739,
                count: 2
            })
        );
        // No size or port: not a file.
        let bare = Packet::with(SHARE, json!({"filename": "a.jpg"}));
        assert_eq!(Shared::parse(&bare), None);
        let link = Packet::with(SHARE, json!({"url": "https://example.org/a b"}));
        assert_eq!(Shared::parse(&link), None, "a space in a link");
        let link = Packet::with(SHARE, json!({"url": "https://example.org/a"}));
        assert_eq!(
            Shared::parse(&link),
            Some(Shared::Link("https://example.org/a".into()))
        );
        let script = Packet::with(SHARE, json!({"url": "javascript:alert(1)"}));
        assert_eq!(Shared::parse(&script), None);
        let text = Packet::with(SHARE, json!({"text": " Le code : 4521\u{0} "}));
        assert_eq!(
            Shared::parse(&text),
            Some(Shared::Text("Le code : 4521".into()))
        );
    }

    #[test]
    fn names_are_kept_short_and_never_taken_twice() {
        let long = format!("{}.jpg", "a".repeat(400));
        let cut = file_name(&long);
        assert!(cut.len() <= 255 && cut.ends_with(".jpg"), "{cut}");
        assert_eq!(file_name("/"), texts::FILE.get());
        assert_eq!(file_name("..."), texts::FILE.get());
        let dir = std::env::temp_dir().join(format!("android-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_name(&dir, "photo.jpg"), dir.join("photo.jpg"));
        std::fs::write(dir.join("photo.jpg"), b"").unwrap();
        assert_eq!(free_name(&dir, "photo.jpg"), dir.join("photo (2).jpg"));
        std::fs::write(dir.join("photo (2).jpg"), b"").unwrap();
        assert_eq!(free_name(&dir, "photo.jpg"), dir.join("photo (3).jpg"));
        std::fs::write(dir.join("notes"), b"").unwrap();
        assert_eq!(free_name(&dir, "notes"), dir.join("notes (2)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
