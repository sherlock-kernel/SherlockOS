//! The clipboard shared with the phone (ADR 0079, lot AN-07b), both ways, as KDE Connect and
//! Phone Link do: a text copied on the desktop goes to every paired phone linked, a text the
//! phone sends becomes the desktop's clipboard (and an item of the Super + V history, its
//! origin the phone's name). On by default; `clipboard = false` in `phone.conf` stops both
//! ways, read again at each copy.
//!
//! The desktop's side is the compositor's (`sherlock_clipboard_history_v1` version 2, on the
//! shell socket, `shell_protocol::clipboard_text`): it never gives a secret a password manager
//! copies, nor anything while the session is locked, and takes nothing then.
//!
//! KDE Connect's packets (`plugins/clipboard/clipboardplugin.cpp` of kdeconnect-kde,
//! `ClipboardPlugin.kt` of kdeconnect-android):
//!
//! - `kdeconnect.clipboard` `{content}`: a text copied, both ways;
//! - `kdeconnect.clipboard.connect` `{content, timestamp}`: at the link, the clipboard and when
//!   it changed, in milliseconds; taken only if newer than ours, never when 0 (unknown).
//!
//! Untrusted input: a text above 1 MiB, empty, or not a string is dropped, never cut. Files and
//! pictures (`kdeconnect.clipboard.file`) are not shared: text only.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kdeconnect::{Own, Packet};
use serde_json::{Value as Json, json};

use crate::service::{Command, Event, Peer, Plugin};

pub const CLIPBOARD: &str = "kdeconnect.clipboard";
pub const CONNECT: &str = "kdeconnect.clipboard.connect";
/// The longest text shared, in bytes: the compositor's.
pub const MAX_TEXT: usize = shell_protocol::clipboard_text::MAX_TEXT;
/// How long the desktop's side waits before trying the shell socket again.
const RETRY: Duration = Duration::from_secs(5);

/// A text copied on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    /// When, in milliseconds since the Unix epoch.
    pub time: i64,
}

/// The desktop's clipboard, as the plugin gives it a text.
pub trait Desktop: Send {
    /// Makes `text` the clipboard; `from` is the phone's name.
    fn set(&mut self, text: &str, from: &str);
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Whether the clipboard is shared: `phone.conf`'s `clipboard`, on when missing.
pub fn shared(settings: Option<&std::path::Path>) -> bool {
    settings.is_none_or(|file| {
        desktop_config::phone::Config::read_lenient(file).map_or(true, |(c, _)| c.clipboard)
    })
}

/// The compositor's clipboard, through the shell socket: what it says copied comes out of the
/// receiver, what is set goes to it. A thread keeps the connection and tries again while the
/// compositor is not there.
pub fn shell() -> (Box<dyn Desktop>, Receiver<Copied>) {
    let (copied, receiver) = channel();
    let (sets, wanted) = channel::<(String, String)>();
    let spawned = std::thread::Builder::new()
        .name("clipboard-shell".into())
        .spawn(move || follow(&wanted, &copied));
    if let Err(error) = spawned {
        tracing::warn!(%error, "the desktop's clipboard is not followed");
    }
    (Box::new(ShellDesktop(sets)), receiver)
}

struct ShellDesktop(Sender<(String, String)>);

impl Desktop for ShellDesktop {
    fn set(&mut self, text: &str, from: &str) {
        let _ = self.0.send((text.to_owned(), from.to_owned()));
    }
}

/// The thread of `shell`: ends when the plugin is gone.
fn follow(wanted: &Receiver<(String, String)>, copied: &Sender<Copied>) {
    use shell_protocol::clipboard_text::ClipboardText;
    let mut said = false;
    loop {
        let mut connection = match ClipboardText::connect() {
            Ok(connection) => {
                tracing::info!("the desktop's clipboard followed");
                said = false;
                connection
            }
            Err(error) => {
                if !said {
                    tracing::info!(%error, "the desktop's clipboard not followed yet");
                    said = true;
                }
                match wanted.recv_timeout(RETRY) {
                    Err(RecvTimeoutError::Disconnected) => return,
                    // Given while the compositor is away: not kept.
                    Ok(_) | Err(RecvTimeoutError::Timeout) => continue,
                }
            }
        };
        loop {
            let mut lost = None;
            loop {
                match wanted.try_recv() {
                    Ok((text, from)) => {
                        if let Err(error) = connection.set(&text, &from) {
                            lost = Some(error);
                            break;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                }
            }
            if lost.is_none() {
                match connection.wait(Duration::from_millis(100)) {
                    Ok(texts) => {
                        for c in texts {
                            let time = i64::try_from(c.time.saturating_mul(1000)).unwrap_or(0);
                            if copied.send(Copied { text: c.text, time }).is_err() {
                                return;
                            }
                        }
                    }
                    Err(error) => lost = Some(error),
                }
            }
            if let Some(error) = lost {
                tracing::info!(%error, "the desktop's clipboard lost");
                break;
            }
        }
    }
}

enum Job {
    Linked(Peer),
    Packet(Peer, Packet),
    Gone(String),
    Copied(Copied),
}

/// The plugin.
pub struct Clipboard {
    settings: Option<PathBuf>,
    desktop: Option<(Box<dyn Desktop>, Receiver<Copied>)>,
    jobs: Option<Sender<Job>>,
}

impl Clipboard {
    /// `settings` is `phone.conf`; `desktop` and `copied` the desktop's clipboard (`shell`, or
    /// the tests' fake).
    pub fn new(
        settings: Option<PathBuf>,
        desktop: Box<dyn Desktop>,
        copied: Receiver<Copied>,
    ) -> Clipboard {
        Clipboard {
            settings,
            desktop: Some((desktop, copied)),
            jobs: None,
        }
    }

    fn job(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Plugin for Clipboard {
    fn incoming(&self) -> &'static [&'static str] {
        &[CLIPBOARD, CONNECT]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[CLIPBOARD, CONNECT]
    }

    fn start(&mut self, _own: Arc<Own>, events: Sender<Event>) {
        let Some((desktop, copied)) = self.desktop.take() else {
            return;
        };
        let (jobs, receiver) = channel();
        self.jobs = Some(jobs.clone());
        // What the desktop copies joins the jobs.
        std::thread::spawn(move || {
            while let Ok(c) = copied.recv() {
                if jobs.send(Job::Copied(c)).is_err() {
                    return;
                }
            }
        });
        let settings = self.settings.clone();
        std::thread::spawn(move || {
            Worker {
                desktop,
                events,
                settings,
                linked: BTreeMap::new(),
                current: None,
            }
            .run(&receiver);
        });
    }

    fn linked(&mut self, peer: &Peer) {
        self.job(Job::Linked(peer.clone()));
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        self.job(Job::Packet(peer.clone(), packet));
    }

    fn unlinked(&mut self, device_id: &str) {
        self.job(Job::Gone(device_id.to_owned()));
    }

    fn unpaired(&mut self, device_id: &str) {
        self.job(Job::Gone(device_id.to_owned()));
    }
}

struct Worker {
    desktop: Box<dyn Desktop>,
    events: Sender<Event>,
    settings: Option<PathBuf>,
    linked: BTreeMap<String, Peer>,
    /// The clipboard's text as last known, and when it changed (milliseconds).
    current: Option<Copied>,
}

impl Worker {
    fn run(mut self, jobs: &Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            match job {
                Job::Linked(peer) => self.linked(peer),
                Job::Packet(peer, packet) => self.packet(&peer, &packet),
                Job::Gone(device) => {
                    self.linked.remove(&device);
                }
                Job::Copied(copied) => self.copied(copied),
            }
        }
    }

    fn shared(&self) -> bool {
        shared(self.settings.as_deref())
    }

    fn send(&self, device: &str, packet: Packet) {
        let _ = self
            .events
            .send(Event::Command(Command::Send(device.to_owned(), packet)));
    }

    /// A phone linked: the clipboard and when it changed, as kdeconnect-kde does.
    fn linked(&mut self, peer: Peer) {
        if self.shared()
            && let Some(current) = &self.current
        {
            self.send(
                &peer.id,
                Packet::with(
                    CONNECT,
                    json!({"content": current.text, "timestamp": current.time}),
                ),
            );
        }
        self.linked.insert(peer.id.clone(), peer);
    }

    /// Copied on the desktop: to every phone linked.
    fn copied(&mut self, copied: Copied) {
        if self.current.as_ref().is_some_and(|c| c.text == copied.text) {
            return;
        }
        let packet = Packet::with(CLIPBOARD, json!({"content": copied.text}));
        self.current = Some(copied);
        if !self.shared() {
            return;
        }
        for id in self.linked.keys() {
            self.send(id, packet.clone());
        }
    }

    fn packet(&mut self, peer: &Peer, packet: &Packet) {
        if !self.shared() {
            return;
        }
        let Some(text) = packet
            .body
            .get("content")
            .and_then(Json::as_str)
            .filter(|t| !t.is_empty() && t.len() <= MAX_TEXT)
        else {
            return;
        };
        if packet.kind == CONNECT {
            // Unknown (0), or older than ours: the desktop's stays.
            let time = packet.body.get("timestamp").and_then(Json::as_i64);
            let ours = self.current.as_ref().map_or(0, |c| c.time);
            if time.is_none_or(|t| t <= 0 || t < ours) {
                return;
            }
        }
        if self.current.as_ref().is_some_and(|c| c.text == text) {
            return;
        }
        self.current = Some(Copied {
            text: text.to_owned(),
            time: now_ms(),
        });
        self.desktop.set(text, &peer.name);
        // The other phones linked get it too, as from the desktop.
        let forward = Packet::with(CLIPBOARD, json!({"content": text}));
        for id in self.linked.keys().filter(|id| **id != peer.id) {
            self.send(id, forward.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_on_unless_phone_conf_says_otherwise() {
        assert!(shared(None));
        let dir = std::env::temp_dir().join(format!("android-clipboard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("phone.conf");
        assert!(shared(Some(&file)));
        std::fs::write(&file, "muted = com.whatsapp\n").unwrap();
        assert!(shared(Some(&file)));
        std::fs::write(&file, "clipboard = false\n").unwrap();
        assert!(!shared(Some(&file)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
