//! Receiving from Android devices through Quick Share (ADR 0079, lot AN-13), in the same window
//! as AirDrop's: while it is open the computer listens on a TCP port of its own, is announced
//! on the network as Quick Share's service (`beacon`), and each device that connects goes
//! through `quick_share::receive` on a thread of its own. Its offer (who, what, the four digits)
//! comes to the agent's thread as `Heard::Offered`, the sheet answers, the files go to the
//! window's folder, and the end comes as `Heard::Ended`.
//!
//! Never a permanent listener: the window lasts `WINDOW`, then nothing new is accepted; what was
//! accepted may still come for `GRACE`, then it is stopped. The sender is untrusted: at most
//! `CONNECTIONS_MAX` at once, every read bounded by the library, nothing written before
//! « Accepter ».

use std::collections::{BTreeMap, HashMap};
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use quick_share::receive::{self, Host};
use quick_share::{Answer, Endpoint, Error, Kind, Offer, Received, Receiving};

use crate::controller::Command;

/// How long the computer is visible: as Quick Share's « Tout le monde » on Android, and as
/// AirDrop's window when the Wi-Fi is kept.
pub const WINDOW: Duration = Duration::from_secs(10 * 60);
/// How long a transfer accepted inside the window may run past its end.
pub const GRACE: Duration = owly_session::card::TRANSFER_GRACE;
/// How long a request's sheet waits for an answer: then the sender is told « timed out ».
pub const ANSWER_WITHIN: Duration = Duration::from_secs(60);
/// The devices connected at once, at most; the others are closed at once.
pub const CONNECTIONS_MAX: usize = 8;
/// How often the listening thread looks whether it must stop.
const POLL: Duration = Duration::from_millis(100);
/// The progress is told at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// What the receiving threads tell the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// A device offers this: its sheet shows.
    Offered { id: u64, offer: Offer },
    /// Bytes received out of all of them, once accepted.
    Progress { id: u64, done: u64, total: u64 },
    /// The connection ended.
    Ended { id: u64, outcome: Outcome },
}

/// How a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Received(Received),
    /// Refused here, not answered in time, or nothing that can be received.
    Declined,
    /// Not enough room: the sender was told.
    NoRoom,
    /// Stopped here.
    Cancelled,
    /// Stopped by the sender.
    PeerCancelled,
    /// Broken: the network, the protocol, the disk.
    Failed,
}

impl Outcome {
    fn of(result: Result<Received, Error>) -> Outcome {
        match result {
            Ok(received) => Outcome::Received(received),
            Err(Error::Declined | Error::TimedOut | Error::Unsupported) => Outcome::Declined,
            Err(Error::NoRoom) => Outcome::NoRoom,
            Err(Error::Cancelled) => Outcome::Cancelled,
            Err(Error::PeerCancelled) => Outcome::PeerCancelled,
            Err(_) => Outcome::Failed,
        }
    }
}

/// A request as its sheet shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    /// The name the device gives, empty when it hides it.
    pub sender: String,
    pub kind: Kind,
    /// The four digits both screens show.
    pub pin: String,
    /// The files' names, then the texts' titles.
    pub items: Vec<String>,
    pub count: usize,
    /// The bytes the files take.
    pub size: u64,
}

impl Request {
    pub fn of(id: u64, offer: &Offer) -> Request {
        let items: Vec<String> = offer
            .files
            .iter()
            .map(|file| owly_session::clean::file_name(&file.name))
            .chain(
                offer
                    .texts
                    .iter()
                    .map(|text| owly_session::clean::name(&text.title)),
            )
            .collect();
        Request {
            id,
            sender: owly_session::clean::name(offer.peer.name.as_deref().unwrap_or_default()),
            kind: offer.peer.kind,
            pin: offer.pin.clone(),
            count: items.len(),
            items,
            size: offer.size(),
        }
    }
}

/// What tells the network the window is open (the mDNS service, the BLE advertisement): it is
/// told to stop when the window ends.
pub trait Beacon: Send {
    fn stop(self: Box<Self>);
}

/// The beacons of a window, started off the agent's thread: one that comes after the window
/// stopped is stopped at once.
#[derive(Clone, Default)]
pub struct Beacons(Arc<Mutex<Kept>>);

/// Whether the window stopped, and the beacons that announce it.
type Kept = (bool, Vec<Box<dyn Beacon>>);

impl Beacons {
    /// The window is announced by `beacon` until it ends.
    pub fn add(&self, beacon: Box<dyn Beacon>) {
        let mut kept = lock(&self.0);
        if kept.0 {
            drop(kept);
            beacon.stop();
        } else {
            kept.1.push(beacon);
        }
    }

    /// Stops them all, off the agent's thread: saying goodbye takes a moment.
    pub fn stop(&self) {
        let gone: Vec<Box<dyn Beacon>> = {
            let mut kept = lock(&self.0);
            kept.0 = true;
            std::mem::take(&mut kept.1)
        };
        if gone.is_empty() {
            return;
        }
        let _ = std::thread::Builder::new()
            .name(String::from("share-beacons"))
            .spawn(move || {
                for beacon in gone {
                    beacon.stop();
                }
            });
    }
}

/// What the agent's thread and the receiving threads share.
#[derive(Default)]
struct Shared {
    answers: Mutex<HashMap<u64, Answer>>,
    /// Everything stops: the window was stopped, the computer sleeps, the session ends.
    cancelled: AtomicBool,
    /// The connections under way.
    live: AtomicUsize,
}

/// A connection the agent knows of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Transfer {
    /// Its sheet is shown, not yet answered.
    asked: bool,
    accepted: bool,
}

/// The ids of connections, unique for the agent's life.
static NEXT: AtomicU64 = AtomicU64::new(1);

/// An open Quick Share window.
pub struct Nearby {
    pub endpoint: Endpoint,
    pub port: u16,
    pub folder: PathBuf,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    beacons: Beacons,
    until: Instant,
    listening: bool,
    transfers: BTreeMap<u64, Transfer>,
}

impl Nearby {
    /// Listens on `listener` for `WINDOW`, each connection received into `folder` and told to
    /// `commands`.
    pub fn open(
        listener: TcpListener,
        endpoint: Endpoint,
        folder: PathBuf,
        commands: Sender<Command>,
        now: Instant,
    ) -> std::io::Result<Nearby> {
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let shared = Arc::new(Shared::default());
        let stop = Arc::new(AtomicBool::new(false));
        let how = Receiving {
            folder: folder.clone(),
            fallback_name: String::from("fichier"),
            answer_within: ANSWER_WITHIN,
            code: None,
        };
        {
            let shared = shared.clone();
            let stop = stop.clone();
            std::thread::Builder::new()
                .name(String::from("share-nearby"))
                .spawn(move || listen(&listener, &how, &commands, &shared, &stop))?;
        }
        tracing::info!(
            port,
            endpoint = endpoint.id_text(),
            "Quick Share: listening"
        );
        Ok(Nearby {
            endpoint,
            port,
            folder,
            shared,
            stop,
            beacons: Beacons::default(),
            until: now + WINDOW,
            listening: true,
            transfers: BTreeMap::new(),
        })
    }

    /// Where the beacons that announce the window go.
    pub fn beacons(&self) -> Beacons {
        self.beacons.clone()
    }

    /// Whether devices may still send.
    pub fn listening(&self) -> bool {
        self.listening
    }

    /// The end of the window.
    pub fn until(&self) -> Instant {
        self.until
    }

    /// The time left, while devices may send.
    pub fn left(&self, now: Instant) -> Option<Duration> {
        self.listening
            .then(|| self.until.saturating_duration_since(now))
    }

    /// Whether files accepted are coming.
    pub fn receiving(&self) -> bool {
        self.transfers.values().any(|t| t.accepted)
    }

    /// Whether anything is still under way: listening, or a connection the agent knows of.
    pub fn busy(&self) -> bool {
        self.listening || !self.transfers.is_empty()
    }

    /// A device offers something: whether its sheet may show. Past the window, it is refused.
    pub fn offered(&mut self, id: u64) -> bool {
        if !self.listening {
            self.answer(id, Answer::Reject);
            return false;
        }
        self.transfers.insert(
            id,
            Transfer {
                asked: true,
                accepted: false,
            },
        );
        true
    }

    /// The sheet's answer, or « not enough room ».
    pub fn answer(&mut self, id: u64, answer: Answer) {
        if let Some(transfer) = self.transfers.get_mut(&id) {
            if !transfer.asked {
                return;
            }
            transfer.asked = false;
            transfer.accepted = answer == Answer::Accept;
        }
        lock(&self.shared.answers).insert(id, answer);
    }

    /// Whether request `id` waits for its sheet's answer.
    pub fn asked(&self, id: u64) -> bool {
        self.transfers.get(&id).is_some_and(|t| t.asked)
    }

    /// Connection `id` ended: whether its files had been accepted.
    pub fn ended(&mut self, id: u64) -> bool {
        lock(&self.shared.answers).remove(&id);
        self.transfers.remove(&id).is_some_and(|t| t.accepted)
    }

    /// The clock: the window ends at `until`, the transfers past it are stopped after `GRACE`.
    /// Returns the requests whose sheets must close.
    pub fn tick(&mut self, now: Instant) -> Vec<u64> {
        let mut closed = Vec::new();
        if self.listening && now >= self.until {
            tracing::info!("Quick Share: the window ended");
            closed = self.stop_listening();
        }
        if !self.listening && now >= self.until + GRACE && !self.transfers.is_empty() {
            tracing::info!("Quick Share: the transfers past the window stopped");
            self.shared.cancelled.store(true, Ordering::Relaxed);
        }
        closed
    }

    /// Nothing new is accepted: the listener and the beacons stop; the requests not answered
    /// are refused, their ids returned.
    fn stop_listening(&mut self) -> Vec<u64> {
        self.listening = false;
        self.stop.store(true, Ordering::Relaxed);
        self.beacons.stop();
        let asked: Vec<u64> = self
            .transfers
            .iter()
            .filter(|(_, t)| t.asked)
            .map(|(id, _)| *id)
            .collect();
        for id in &asked {
            self.answer(*id, Answer::Reject);
        }
        asked
    }

    /// Everything stops: the listener, the beacons, the transfers under way. Returns the
    /// requests whose sheets must close.
    pub fn stop(&mut self) -> Vec<u64> {
        let asked = self.stop_listening();
        self.shared.cancelled.store(true, Ordering::Relaxed);
        asked
    }
}

impl Drop for Nearby {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Accepts connections until told to stop, each on a thread of its own.
fn listen(
    listener: &TcpListener,
    how: &Receiving,
    commands: &Sender<Command>,
    shared: &Arc<Shared>,
    stop: &AtomicBool,
) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, from)) => {
                if shared.live.load(Ordering::Relaxed) >= CONNECTIONS_MAX {
                    tracing::info!(%from, "Quick Share: too many connections, one closed");
                    continue;
                }
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                tracing::info!(id, %from, "Quick Share: a device connected");
                let link = Link {
                    id,
                    commands: commands.clone(),
                    shared: shared.clone(),
                    told: None,
                };
                let how = how.clone();
                shared.live.fetch_add(1, Ordering::Relaxed);
                let spawned = std::thread::Builder::new()
                    .name(String::from("share-nearby-in"))
                    .spawn(move || serve(stream, &how, link));
                if spawned.is_err() {
                    shared.live.fetch_sub(1, Ordering::Relaxed);
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => std::thread::sleep(POLL),
            Err(error) => {
                tracing::debug!(%error, "Quick Share: accept");
                std::thread::sleep(POLL);
            }
        }
    }
}

/// One connection, from the handshake to its end.
fn serve(stream: TcpStream, how: &Receiving, mut link: Link) {
    let _ = stream.set_nonblocking(false);
    let result = receive::receive(stream, how, &mut link);
    if let Err(error) = &result {
        tracing::info!(id = link.id, %error, "Quick Share: the connection ended");
    }
    let outcome = Outcome::of(result);
    link.shared.live.fetch_sub(1, Ordering::Relaxed);
    let _ = link.commands.send(Command::Nearby(Heard::Ended {
        id: link.id,
        outcome,
    }));
}

/// What a connection's thread asks of the agent.
struct Link {
    id: u64,
    commands: Sender<Command>,
    shared: Arc<Shared>,
    /// When the progress was last told.
    told: Option<Instant>,
}

impl Host for Link {
    fn offered(&mut self, offer: &Offer) {
        let _ = self.commands.send(Command::Nearby(Heard::Offered {
            id: self.id,
            offer: offer.clone(),
        }));
    }

    fn answer(&mut self) -> Option<Answer> {
        if self.shared.cancelled.load(Ordering::Relaxed) {
            return Some(Answer::Reject);
        }
        lock(&self.shared.answers).remove(&self.id)
    }

    fn progress(&mut self, done: u64, total: u64) {
        let now = Instant::now();
        if done < total
            && self
                .told
                .is_some_and(|at| now.saturating_duration_since(at) < PROGRESS_EVERY)
        {
            return;
        }
        self.told = Some(now);
        let _ = self.commands.send(Command::Nearby(Heard::Progress {
            id: self.id,
            done,
            total,
        }));
    }

    fn cancelled(&mut self) -> bool {
        self.shared.cancelled.load(Ordering::Relaxed)
    }
}

/// The bytes free for the user in `folder`'s file system; `None` when it cannot be read.
pub fn free_space(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt as _;
    let mut path = folder.as_os_str().as_bytes().to_vec();
    path.push(0);
    // SAFETY: statvfs is plain data, all zeros a valid value.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` ends with a zero, `stat` is a statvfs to fill.
    let done = unsafe { libc::statvfs(path.as_ptr().cast(), &mut stat) };
    (done == 0).then(|| stat.f_bavail.saturating_mul(stat.f_frsize))
}

/// The listener of a window: any address, a port the system gives.
pub fn bind() -> std::io::Result<TcpListener> {
    TcpListener::bind(("0.0.0.0", 0))
}
