//! The text clipboard of the fields of a program on `iced_exwlshell` (Control Room since lot
//! CR-01, the bar since lot Q-288), as Evidence serves its own (lot Q-63): a thread with a data
//! device of its own on the runtime's Wayland connection, on a queue of its own, instead of
//! smithay-clipboard's second state of the protocol over the same socket. The primary
//! selection (lot E-17: selecting copies, the middle button pastes) is served by the same
//! thread, with `zwp_primary_selection_v1`.
//!
//! The program opens its connection, gives it to `share` and to the runtime
//! (`ExWlSettings::with_connection`), and names `session` to `iced_exwlshell::set_text_clipboard`.
//! The thread sleeps until the compositor writes or a field asks (a pipe wakes it): the bar,
//! which runs all session long, pays nothing while no one types.
//!
//! The thread never reads the socket (lot Q-313, as Evidence's since Q-297): the runtime reads
//! it, and puts this thread's events in its queue, whose waker writes to the same pipe. Two
//! readers of one connection lose events: the runtime looks at its queue, then waits on the
//! socket; when the thread read the socket in between, the runtime's events lay in its queue
//! while it waited on a socket with nothing more to say, and the window never came. The text the
//! program copied itself is read back from the thread: the compositor's request to write it
//! would come through the runtime's next read, while the runtime waits for that very text.
//!
//! The same thread takes files dropped on the window (lot L-33: the Lab's « Fichiers »), for a
//! program that asks: winit, under iced, receives no drop on Wayland, and `iced_exwlshell`
//! neither. The program says when its window takes files (`welcome_files`): a drag that carries
//! a `text/uri-list` is then accepted as a copy, read when dropped (bounded, off this thread),
//! and its local files handed to `dropped_files`. Otherwise the drag is refused, as before, and
//! the compositor glides it back to where it came from.

use std::ffi::OsString;
use std::io::{PipeReader, PipeWriter, Read as _, Write as _};
use std::os::fd::{AsFd as _, AsRawFd as _, OwnedFd};
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Component, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::task::{self, Wake, Waker};
use std::thread;
use std::time::{Duration, Instant};

use iced::advanced::clipboard::Kind;
use iced::futures::channel::mpsc as stream;
use wayland_client::protocol::{
    wl_callback::{self, WlCallback},
    wl_data_device::{self, WlDataDevice},
    wl_data_device_manager::{DndAction, WlDataDeviceManager},
    wl_data_offer::{self, WlDataOffer},
    wl_data_source::{self, WlDataSource},
    wl_keyboard::{self, WlKeyboard},
    wl_pointer::{self, WlPointer},
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
};
use wayland_client::{
    Connection, Dispatch, DispatchError, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    event_created_child,
};
use wayland_protocols::wp::primary_selection::zv1::client::{
    zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1 as PrimaryManager,
    zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1 as PrimaryDevice},
    zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1 as PrimaryOffer},
    zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1 as PrimarySource},
};

/// The text types offered and read, the preferred first.
const TEXTS: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
/// How long a field waits for the clipboard's text: iced's clipboard reads at once.
const PATIENCE: Duration = Duration::from_millis(400);
/// Most bytes read from the clipboard, or from the list of a drop.
const MAX_BYTES: usize = 1 << 20;
/// The list of files a file manager drags (RFC 2483): Evidence offers it with its text.
pub const URI_LIST: &str = "text/uri-list";
/// Most files taken from one drop.
pub const MAX_FILES: usize = 10_000;
/// How long a drop's list may take to come: a file manager writes it at once.
const DROP_PATIENCE: Duration = Duration::from_secs(5);

/// What the fields ask of the thread.
enum Command {
    Write(Kind, String),
    Read(Kind, mpsc::Sender<Option<String>>),
}

/// The runtime's connection, given by `shell::run`.
static SHARED: OnceLock<Connection> = OnceLock::new();
/// The thread's commands, once started, and the pipe that wakes it.
static LINK: Mutex<Option<Link>> = Mutex::new(None);

/// The way to the thread.
struct Link {
    commands: mpsc::Sender<Command>,
    wake: PipeWriter,
}

/// Whether the window takes the files dropped on it now (`welcome_files`).
static WELCOME: AtomicBool = AtomicBool::new(false);
/// Where the thread hands the files dropped, and where the window takes them from, once.
static DROPS: Mutex<Option<Drops>> = Mutex::new(None);

struct Drops {
    sender: stream::UnboundedSender<Vec<PathBuf>>,
    receiver: Option<stream::UnboundedReceiver<Vec<PathBuf>>>,
}

/// Whether the window takes files dropped on it now (the Lab: while a running sandbox shows
/// its « Fichiers »). A drag over the window is accepted only then; said again at each motion.
pub fn welcome_files(welcome: bool) {
    WELCOME.store(welcome, Ordering::Relaxed);
}

/// The local files dropped on the window, a list per drop, for its subscription
/// (`Subscription::run(dropped_files)`). Taken once: a second call waits forever.
pub fn dropped_files() -> impl iced::futures::Stream<Item = Vec<PathBuf>> {
    use iced::futures::StreamExt as _;
    let receiver = drops_sender()
        .and_then(|_| DROPS.lock().ok())
        .and_then(|mut d| d.as_mut().and_then(|d| d.receiver.take()));
    match receiver {
        Some(receiver) => receiver.left_stream(),
        None => iced::futures::stream::pending().right_stream(),
    }
}

/// The sender of the drops, made on first use.
fn drops_sender() -> Option<stream::UnboundedSender<Vec<PathBuf>>> {
    let mut drops = DROPS.lock().ok()?;
    let drops = drops.get_or_insert_with(|| {
        let (sender, receiver) = stream::unbounded();
        Drops {
            sender,
            receiver: Some(receiver),
        }
    });
    Some(drops.sender.clone())
}

/// The program runs on `iced_exwlshell` with this connection: the clipboard uses it too.
/// Its thread starts at once, to know the keyboard's serials before the first copy.
pub fn share(connection: Connection) {
    let _ = SHARED.set(connection.clone());
    if let Ok(mut link) = LINK.lock() {
        *link = start(connection);
    }
}

/// The clipboard of a window of the runtime (`iced_exwlshell::set_text_clipboard`).
pub fn session() -> Box<dyn iced_exwlshell::TextClipboard> {
    Box::new(Session)
}

struct Session;

impl Session {
    /// Sends `command` to the thread, started on first use.
    fn send(command: Command) -> bool {
        let Ok(mut link) = LINK.lock() else {
            return false;
        };
        if link.is_none() {
            *link = SHARED.get().cloned().and_then(start);
        }
        let Some(link) = link.as_mut() else {
            return false;
        };
        // The byte wakes the thread; a full pipe already will.
        link.commands.send(command).is_ok() && {
            let _ = link.wake.write(&[1]);
            true
        }
    }
}

impl iced_exwlshell::TextClipboard for Session {
    fn read(&self, kind: Kind) -> Option<String> {
        let (reply, answer) = mpsc::channel();
        if !Self::send(Command::Read(kind, reply)) {
            return None;
        }
        answer.recv_timeout(PATIENCE).ok().flatten()
    }

    fn write(&mut self, kind: Kind, contents: String) {
        Self::send(Command::Write(kind, contents));
    }
}

/// Starts the thread on `connection`.
fn start(connection: Connection) -> Option<Link> {
    let (commands, received) = mpsc::channel();
    let (woken, wake) = match std::io::pipe() {
        Ok(pipe) => pipe,
        Err(error) => {
            tracing::warn!(%error, "no clipboard");
            return None;
        }
    };
    let Ok(read_wake) = wake.try_clone() else {
        tracing::warn!("no clipboard");
        return None;
    };
    let spawned = thread::Builder::new()
        .name("sherlock-clipboard".into())
        .spawn(move || run(&connection, &received, &woken, read_wake));
    match spawned {
        Ok(_) => Some(Link { commands, wake }),
        Err(error) => {
            tracing::warn!(%error, "no clipboard");
            None
        }
    }
}

#[derive(Default)]
struct Worker {
    globals: Vec<(u32, String, u32)>,
    seat: Option<WlSeat>,
    manager: Option<WlDataDeviceManager>,
    device: Option<WlDataDevice>,
    /// The serial of the keyboard's last enter or key: what a selection is set with.
    keyed: Option<u32>,
    /// The serial of the last key or button: what the primary selection is set with.
    input: Option<u32>,
    offers: Vec<(WlDataOffer, Vec<String>)>,
    selection: Option<WlDataOffer>,
    primary_manager: Option<PrimaryManager>,
    primary_device: Option<PrimaryDevice>,
    primary_offers: Vec<(PrimaryOffer, Vec<String>)>,
    primary: Option<PrimaryOffer>,
    /// A drag over the window: its offer and the serial of its entry.
    over: Option<(WlDataOffer, u32)>,
    /// Drops whose list is being read.
    reading: Vec<WlDataOffer>,
    /// Where the reading threads hand the lists, and the pipe that wakes this thread then.
    reads: Option<(mpsc::Sender<Read>, PipeWriter)>,
    /// The text this thread put on the clipboard, and on the primary selection, while they are
    /// still its own: read back without the compositor (`Command::Read`). The field waits for
    /// that answer, and the compositor's request to write it would come through the runtime's
    /// own reading of the socket (lot Q-313).
    clipped: Option<(WlDataSource, String)>,
    selected: Option<(PrimarySource, String)>,
}

/// A drop's list, read: its offer and its files (`None`: nothing could be read).
type Read = (WlDataOffer, Option<Vec<PathBuf>>);

fn run(
    connection: &Connection,
    commands: &mpsc::Receiver<Command>,
    woken: &PipeReader,
    read_wake: PipeWriter,
) {
    let mut queue = connection.new_event_queue();
    let qh = queue.handle();
    let mut worker = Worker::default();
    // The runtime's reads wake the thread through the pipe its fields write to.
    let Ok(queue_wake) = read_wake.try_clone() else {
        tracing::warn!("no clipboard");
        return;
    };
    let waker = Waker::from(Arc::new(Ring(queue_wake)));
    let mut cx = task::Context::from_waker(&waker);
    let (reads, read) = mpsc::channel::<Read>();
    worker.reads = Some((reads, read_wake));
    let registry = connection.display().get_registry(&qh, ());
    if let Err(error) = roundtrip(connection, &mut queue, &mut cx, &mut worker, woken) {
        tracing::warn!(%error, "no clipboard");
        return;
    }
    let find = |name: &str| {
        worker
            .globals
            .iter()
            .find(|g| g.1 == name)
            .map(|g| (g.0, g.2))
    };
    if let Some((id, version)) = find(WlSeat::interface().name) {
        worker.seat = Some(registry.bind(id, version.min(5), &qh, ()));
    }
    if let (Some((id, version)), Some(seat)) =
        (find(WlDataDeviceManager::interface().name), &worker.seat)
    {
        let manager: WlDataDeviceManager = registry.bind(id, version.min(3), &qh, ());
        worker.device = Some(manager.get_data_device(seat, &qh, ()));
        worker.manager = Some(manager);
    }
    if let (Some((id, version)), Some(seat)) =
        (find(PrimaryManager::interface().name), &worker.seat)
    {
        let manager: PrimaryManager = registry.bind(id, version.min(1), &qh, ());
        worker.primary_device = Some(manager.get_device(seat, &qh, ()));
        worker.primary_manager = Some(manager);
    }
    loop {
        if let Err(error) = dispatch(&mut queue, &mut cx, &mut worker) {
            tracing::warn!(%error, "clipboard stopped");
            return;
        }
        loop {
            match commands.try_recv() {
                Ok(command) => worker.command(command, &qh),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
        while let Ok((offer, files)) = read.try_recv() {
            worker.finish_drop(&offer, files);
        }
        if connection.flush().is_err() {
            return;
        }
        // Asleep until the runtime reads an event of this queue, a field asks or a drop's list
        // is read: all three write to the pipe.
        sleep(woken);
    }
}

/// Wakes the thread when the runtime puts an event in its queue: a byte in its pipe.
struct Ring(PipeWriter);

impl Wake for Ring {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        // A full pipe already wakes it.
        let _ = (&self.0).write(&[1]);
    }
}

/// Dispatches the events the runtime read for this queue, and asks to be woken by the next one.
/// Never reads the socket: the runtime is its only reader (lot Q-313).
fn dispatch(
    queue: &mut EventQueue<Worker>,
    cx: &mut task::Context,
    worker: &mut Worker,
) -> Result<(), DispatchError> {
    match queue.poll_dispatch_pending(cx, worker) {
        task::Poll::Ready(Err(error)) => Err(error),
        task::Poll::Ready(Ok(never)) => match never {},
        task::Poll::Pending => Ok(()),
    }
}

/// The globals, read with a `wl_display.sync` whose answer the runtime reads: `wayland-client`'s
/// `roundtrip` would read the socket itself.
fn roundtrip(
    connection: &Connection,
    queue: &mut EventQueue<Worker>,
    cx: &mut task::Context,
    worker: &mut Worker,
    woken: &PipeReader,
) -> Result<(), DispatchError> {
    let synced = Arc::new(AtomicBool::new(false));
    connection.display().sync(&queue.handle(), synced.clone());
    loop {
        dispatch(queue, cx, worker)?;
        if synced.load(Ordering::SeqCst) {
            return Ok(());
        }
        connection.flush()?;
        sleep(woken);
    }
}

impl Worker {
    fn types_of(&self, offer: &WlDataOffer) -> &[String] {
        self.offers
            .iter()
            .find(|o| o.0 == *offer)
            .map(|o| o.1.as_slice())
            .unwrap_or_default()
    }

    fn forget(&mut self, offer: &WlDataOffer) {
        self.offers.retain(|o| o.0 != *offer);
        offer.destroy();
    }

    /// Whether the window takes the drag of `offer` now: files, while it welcomes them.
    fn takes(&self, offer: &WlDataOffer) -> bool {
        WELCOME.load(Ordering::Relaxed) && self.types_of(offer).iter().any(|t| t == URI_LIST)
    }

    /// Tells the source whether the window takes the drag where it is: a copy of its files, or
    /// nothing. Said again at each motion, as the protocol asks.
    fn answer(&self) {
        let Some((offer, serial)) = &self.over else {
            return;
        };
        let taken = self.takes(offer);
        offer.accept(*serial, taken.then(|| URI_LIST.to_owned()));
        if offer.version() >= 3 {
            let action = match taken {
                true => DndAction::Copy,
                false => DndAction::empty(),
            };
            offer.set_actions(action, action);
        }
    }

    /// The drop of `offer`: its list is asked for, read off this thread.
    fn start_drop(&mut self, offer: WlDataOffer) {
        let Some((reads, wake)) = &self.reads else {
            return self.forget(&offer);
        };
        if !self.takes(&offer) {
            return self.forget(&offer);
        }
        let (Ok((reader, writer)), Ok(mut wake)) = (std::io::pipe(), wake.try_clone()) else {
            return self.forget(&offer);
        };
        offer.receive(URI_LIST.to_owned(), writer.as_fd());
        drop(writer);
        self.reading.push(offer.clone());
        let reads = reads.clone();
        let spawned = thread::Builder::new()
            .name("sherlock-drop".into())
            .spawn(move || {
                let files = read_bounded(OwnedFd::from(reader), DROP_PATIENCE)
                    .map(|bytes| local_files(&bytes))
                    .filter(|files| !files.is_empty());
                let _ = reads.send((offer, files));
                let _ = wake.write(&[1]);
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "a drop not read");
        }
    }

    /// A drop's list read: the source is told it is done, the window what it holds.
    fn finish_drop(&mut self, offer: &WlDataOffer, files: Option<Vec<PathBuf>>) {
        let Some(index) = self.reading.iter().position(|o| o == offer) else {
            return;
        };
        let offer = self.reading.remove(index);
        if offer.version() >= 3 && files.is_some() {
            offer.finish();
        }
        self.forget(&offer);
        match (files, drops_sender()) {
            (Some(files), Some(sender)) => {
                tracing::info!(count = files.len(), "files dropped");
                let _ = sender.unbounded_send(files);
            }
            _ => tracing::info!("the drop held no local file"),
        }
    }

    fn command(&mut self, command: Command, qh: &QueueHandle<Self>) {
        match command {
            Command::Write(Kind::Primary, text) => {
                let (Some(manager), Some(device), Some(serial)) =
                    (&self.primary_manager, &self.primary_device, self.input)
                else {
                    return;
                };
                let source = manager.create_source(qh, Given(text.clone()));
                TEXTS.iter().for_each(|t| source.offer((*t).to_owned()));
                device.set_selection(Some(&source), serial);
                self.selected = Some((source, text));
            }
            Command::Read(Kind::Primary, reply) => {
                // Its own text, without asking the compositor to have it written (`selected`).
                if let Some((_, text)) = &self.selected {
                    let _ = reply.send(Some(text.clone()));
                    return;
                }
                let found = self.primary.as_ref().and_then(|offer| {
                    let types = self.primary_offers.iter().find(|o| o.0 == *offer)?;
                    Some((offer.clone(), text_type(&types.1)?))
                });
                match found {
                    Some((offer, mime)) => receive(reply, |fd| offer.receive(mime.into(), fd)),
                    None => {
                        let _ = reply.send(None);
                    }
                }
            }
            Command::Write(Kind::Standard, text) => {
                let (Some(manager), Some(device), Some(serial)) =
                    (&self.manager, &self.device, self.keyed)
                else {
                    tracing::debug!(keyed = ?self.keyed, "nothing copied: no keyboard serial yet");
                    return;
                };
                let source = manager.create_data_source(qh, Given(text.clone()));
                TEXTS.iter().for_each(|t| source.offer((*t).to_owned()));
                device.set_selection(Some(&source), serial);
                self.clipped = Some((source, text));
            }
            Command::Read(Kind::Standard, reply) => {
                // Its own text, as for the primary selection (`clipped`).
                if let Some((_, text)) = &self.clipped {
                    let _ = reply.send(Some(text.clone()));
                    return;
                }
                let found = self.selection.as_ref().and_then(|offer| {
                    let types = self.offers.iter().find(|o| o.0 == *offer)?;
                    Some((offer.clone(), text_type(&types.1)?))
                });
                match found {
                    Some((offer, mime)) => receive(reply, |fd| offer.receive(mime.into(), fd)),
                    None => {
                        let _ = reply.send(None);
                    }
                }
            }
        }
    }
}

/// The preferred text type among `types`.
fn text_type(types: &[String]) -> Option<&'static str> {
    TEXTS.into_iter().find(|t| types.iter().any(|s| s == t))
}

/// Asks the owner to write into a pipe (`ask`), and reads it off this thread: the owner may be
/// slow, or never write.
fn receive(reply: mpsc::Sender<Option<String>>, ask: impl FnOnce(std::os::fd::BorrowedFd<'_>)) {
    let Ok((reader, writer)) = std::io::pipe() else {
        let _ = reply.send(None);
        return;
    };
    ask(writer.as_fd());
    drop(writer);
    let _ = thread::Builder::new()
        .name("sherlock-paste".into())
        .spawn(move || {
            let text = read_bounded(OwnedFd::from(reader), PATIENCE)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
            let _ = reply.send(text);
        });
}

/// Up to `MAX_BYTES`, within `patience`.
fn read_bounded(fd: OwnedFd, patience: Duration) -> Option<Vec<u8>> {
    let mut file = std::fs::File::from(fd);
    let start = Instant::now();
    let mut data = Vec::new();
    let mut piece = [0; 16 << 10];
    loop {
        if start.elapsed() > patience || !readable(file.as_raw_fd(), patience) {
            return None;
        }
        match file.read(&mut piece) {
            Ok(0) => return Some(data),
            Ok(n) if data.len() + n <= MAX_BYTES => data.extend_from_slice(&piece[..n]),
            _ => return None,
        }
    }
}

/// The longest sleep of the thread, in case a wake-up went astray.
const NAP: Duration = Duration::from_secs(1);

/// Waits at most `NAP` for the pipe, and empties it.
fn sleep(woken: &PipeReader) {
    if readable(woken.as_raw_fd(), NAP) {
        drain(woken);
    }
}

/// Empties the wake-up pipe; the commands themselves are in the channel.
fn drain(woken: &PipeReader) {
    let mut bytes = [0; 64];
    while readable(woken.as_raw_fd(), Duration::ZERO) {
        match (&*woken).read(&mut bytes) {
            Ok(n) if n > 0 => {}
            _ => return,
        }
    }
}

/// Waits at most `wait` for `fd` to be readable.
fn readable(fd: i32, wait: Duration) -> bool {
    let mut poll = libc_poll(fd);
    let ms = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: one valid `pollfd`, on the stack, for the duration of the call.
    unsafe { libc::poll(&mut poll, 1, ms) > 0 }
}

fn libc_poll(fd: i32) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}

/// The local files of a `text/uri-list` (RFC 2483), in its order: its other addresses (a
/// web page's, another machine's) are left out.
pub fn local_files(list: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(list)
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(local_path)
        .take(MAX_FILES)
        .collect()
}

/// The path of a local `file://` address: no other host than this one, absolute, decoded,
/// without `..`.
pub fn local_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = if rest.starts_with('/') {
        rest
    } else {
        // `file://localhost/…`, or this machine's name.
        let slash = rest.find('/')?;
        let host = &rest[..slash];
        let here = host.eq_ignore_ascii_case("localhost")
            || std::fs::read_to_string("/etc/hostname").is_ok_and(|h| h.trim() == host);
        if !here {
            return None;
        }
        &rest[slash..]
    };
    // A fragment or a query is not part of a file's path.
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let path = PathBuf::from(OsString::from_vec(decoded(path)?));
    let clean = path.is_absolute()
        && path
            .components()
            .all(|c| !matches!(c, Component::ParentDir | Component::CurDir));
    clean.then_some(path)
}

/// `text` with its `%XX` turned back into bytes; `None` when it hides a NUL.
fn decoded(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    (!out.contains(&0)).then_some(out)
}

/// The text a source of the thread holds.
struct Given(String);

/// The answer to `roundtrip`'s `wl_display.sync`.
impl Dispatch<WlCallback, Arc<AtomicBool>> for Worker {
    fn event(
        _: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        synced: &Arc<AtomicBool>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            synced.store(true, Ordering::SeqCst);
        }
    }
}

impl Dispatch<WlRegistry, ()> for Worker {
    fn event(
        worker: &mut Self,
        _: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            worker.globals.push((name, interface, version));
        }
    }
}

impl Dispatch<WlSeat, ()> for Worker {
    fn event(
        _: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        {
            if capabilities.contains(wl_seat::Capability::Keyboard) {
                seat.get_keyboard(qh, ());
            }
            // The serial of a press: what a selection made with the mouse is copied with.
            if capabilities.contains(wl_seat::Capability::Pointer) {
                seat.get_pointer(qh, ());
            }
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Worker {
    fn event(
        worker: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Enter { serial, .. } => worker.keyed = Some(serial),
            wl_keyboard::Event::Key { serial, .. } => {
                worker.keyed = Some(serial);
                worker.input = Some(serial);
            }
            // The keymap is the runtime's business: its file is closed here.
            wl_keyboard::Event::Keymap { fd, .. } => drop(fd),
            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for Worker {
    fn event(
        worker: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => worker.offers.push((id, Vec::new())),
            wl_data_device::Event::Selection { id } => {
                if let Some(old) = std::mem::replace(&mut worker.selection, id)
                    && worker.over.as_ref().is_none_or(|o| o.0 != old)
                    && !worker.reading.contains(&old)
                {
                    worker.forget(&old);
                }
            }
            // A drag over the window: kept while the window may take its files, answered at
            // each motion (the window may welcome them on the way); its offer goes otherwise.
            wl_data_device::Event::Enter {
                serial,
                id: Some(offer),
                ..
            } => {
                if let Some((old, _)) = worker.over.take() {
                    worker.forget(&old);
                }
                if worker.types_of(&offer).iter().any(|t| t == URI_LIST) && worker.reads.is_some() {
                    worker.over = Some((offer, serial));
                    worker.answer();
                } else {
                    worker.forget(&offer);
                }
            }
            wl_data_device::Event::Motion { .. } => worker.answer(),
            wl_data_device::Event::Leave => {
                if let Some((offer, _)) = worker.over.take() {
                    worker.forget(&offer);
                }
            }
            wl_data_device::Event::Drop => {
                if let Some((offer, _)) = worker.over.take() {
                    worker.start_drop(offer);
                }
            }
            _ => {}
        }
    }

    event_created_child!(Worker, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Dispatch<WlDataOffer, ()> for Worker {
    fn event(
        worker: &mut Self,
        offer: &WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event
            && let Some((_, types)) = worker.offers.iter_mut().find(|(o, _)| o == offer)
            && types.len() < 64
        {
            types.push(mime_type);
        }
    }
}

impl Dispatch<WlDataSource, Given> for Worker {
    fn event(
        worker: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        given: &Given,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd }
                if TEXTS.contains(&mime_type.as_str()) =>
            {
                write_off_thread(fd, given.0.clone());
            }
            wl_data_source::Event::Cancelled => {
                // Another selection replaced this one.
                if worker
                    .clipped
                    .as_ref()
                    .is_some_and(|(own, _)| own == source)
                {
                    worker.clipped = None;
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

delegate_noop!(Worker: WlDataDeviceManager);
delegate_noop!(Worker: PrimaryManager);

impl Dispatch<WlPointer, ()> for Worker {
    fn event(
        worker: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button { serial, .. } = event {
            worker.input = Some(serial);
        }
    }
}

impl Dispatch<PrimaryDevice, ()> for Worker {
    fn event(
        worker: &mut Self,
        _: &PrimaryDevice,
        event: zwp_primary_selection_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_primary_selection_device_v1::Event::DataOffer { offer } => {
                worker.primary_offers.push((offer, Vec::new()));
            }
            zwp_primary_selection_device_v1::Event::Selection { id } => {
                if let Some(old) = std::mem::replace(&mut worker.primary, id) {
                    worker.primary_offers.retain(|o| o.0 != old);
                    old.destroy();
                }
            }
            _ => {}
        }
    }

    event_created_child!(Worker, PrimaryDevice, [
        zwp_primary_selection_device_v1::EVT_DATA_OFFER_OPCODE => (PrimaryOffer, ()),
    ]);
}

impl Dispatch<PrimaryOffer, ()> for Worker {
    fn event(
        worker: &mut Self,
        offer: &PrimaryOffer,
        event: zwp_primary_selection_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_primary_selection_offer_v1::Event::Offer { mime_type } = event
            && let Some((_, types)) = worker.primary_offers.iter_mut().find(|(o, _)| o == offer)
            && types.len() < 64
        {
            types.push(mime_type);
        }
    }
}

impl Dispatch<PrimarySource, Given> for Worker {
    fn event(
        worker: &mut Self,
        source: &PrimarySource,
        event: zwp_primary_selection_source_v1::Event,
        given: &Given,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_primary_selection_source_v1::Event::Send { mime_type, fd }
                if TEXTS.contains(&mime_type.as_str()) =>
            {
                write_off_thread(fd, given.0.clone());
            }
            zwp_primary_selection_source_v1::Event::Cancelled => {
                // Another selection replaced this one.
                if worker
                    .selected
                    .as_ref()
                    .is_some_and(|(own, _)| own == source)
                {
                    worker.selected = None;
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

/// Writes `text` into `fd` off this thread: the reader may be slow, or never read.
fn write_off_thread(fd: OwnedFd, text: String) {
    let _ = thread::Builder::new()
        .name("sherlock-copy".into())
        .spawn(move || {
            let _ = std::fs::File::from(fd).write_all(text.as_bytes());
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_list_gives_its_local_files_in_order() {
        let list = b"# from Evidence\r\nfile:///home/ada/notes%20de%20cours.txt\r\n\
            file://localhost/home/ada/projet\r\nhttps://example.org/page\r\n\
            file://elsewhere.example/etc/passwd\r\nfile:///home/ada/../root\r\n";
        assert_eq!(
            local_files(list),
            [
                PathBuf::from("/home/ada/notes de cours.txt"),
                PathBuf::from("/home/ada/projet"),
            ]
        );
    }

    #[test]
    fn an_address_hiding_a_nul_or_a_relative_path_is_no_file() {
        assert_eq!(local_path("file:///tmp/a%00b"), None);
        assert_eq!(local_path("file:///tmp/a%zz"), None);
        assert_eq!(local_path("file://localhost"), None);
        assert_eq!(local_path("/home/ada/notes.txt"), None);
        assert_eq!(
            local_path("file:///home/ada/caf%C3%A9.txt#ligne"),
            Some(PathBuf::from("/home/ada/café.txt"))
        );
    }
}
