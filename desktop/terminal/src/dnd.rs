//! Drops on Inquiry and its text clipboard on Wayland (lot T-03).
//!
//! winit, under iced, receives no drop on Wayland, and `iced_exwlshell` neither: before T-03 a
//! file dragged from Evidence, or the screenshot's thumbnail, was refused by the window (no
//! `wl_data_offer.accept`, no action), so the compositor glided it back. As Evidence and
//! Control Room do (lots E-03, Q-63, CR-01), Inquiry speaks `wl_data_device` itself, on the
//! runtime's own connection, with an event queue of its own in a thread: it accepts a drag
//! that carries files, text or a picture, reads it when dropped (bounded, off this thread),
//! and tells the window what was dropped and where. The same thread serves the text clipboard
//! and the primary selection (`iced_exwlshell::set_text_clipboard`), instead of
//! smithay-clipboard's second state of the protocol over the same socket, which would mix up
//! the offers the compositor creates.
//!
//! The thread never reads the socket (lot Q-314, as Evidence's since Q-297): the runtime reads
//! it, and puts this thread's events in its queue, which wakes it. Two readers of one
//! connection lose events: the runtime looks at its queue, then waits on the socket; when the
//! thread read the socket in between, the runtime's events lay in its queue while it waited on
//! a socket with nothing more to say, and Inquiry showed no window.
//!
//! The same thread carries a tab torn off (`tabs`): a drag of its own, with a window attached
//! that the compositor moves with the pointer (`xdg_toplevel_drag_v1`), and the drop of that
//! tab on the bar of a window of the program. It tells which window has the keyboard, too.

use std::io::{Read as _, Write as _};
use std::os::fd::{AsFd as _, AsRawFd as _, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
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
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use wayland_protocols::wp::primary_selection::zv1::client::{
    zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1 as PrimaryManager,
    zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1 as PrimaryDevice},
    zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1 as PrimaryOffer},
    zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1 as PrimarySource},
};
use wayland_protocols::xdg::toplevel_drag::v1::client::{
    xdg_toplevel_drag_manager_v1::XdgToplevelDragManagerV1 as DragManager,
    xdg_toplevel_drag_v1::XdgToplevelDragV1 as ToplevelDrag,
};

use crate::dropped::{self, Dropped};

/// The text types offered when copying.
const OFFERED: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
/// How long a paste waits for the clipboard's text: iced's clipboard reads at once.
const TEXT_PATIENCE: Duration = Duration::from_millis(400);
/// Longest wait for the next piece of a drop or a paste.
const PATIENCE: Duration = Duration::from_secs(5);
/// Most bytes read from the clipboard or a drop (a screenshot's picture fits).
const MAX_BYTES: usize = 32 << 20;
/// Pace of the thread when nothing comes: its commands, the drops read. The events wake it at
/// once.
const TICK: Duration = Duration::from_millis(16);

/// The type a tab carried offers: a window of this program, whose tab it is.
pub const TAB_TYPE: &str = "application/x-sherlockos-inquiry-tab";
/// Longest wait for the window a tab is torn off into to be made, before the drag starts.
const CARRY_PATIENCE: Duration = Duration::from_secs(1);

/// A drop, once read: the window it landed in, where (logical pixels) and what it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Drop {
    pub window: Option<iced::window::Id>,
    pub at: (f32, f32),
    pub dropped: Dropped,
    /// Alt was held (the compositor chose « ask », lot T-07b): a folder is gone to with `cd`.
    pub asked: bool,
}

enum Command {
    Write(Kind, String),
    Read(Kind, mpsc::Sender<Option<String>>),
    Carry(Carry),
}

/// A window carried by the pointer held since the last press (`tabs`): `window`, held at
/// `grab` of it, its drag started from `origin`, where the press was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Carry {
    pub origin: iced::window::Id,
    pub window: iced::window::Id,
    pub grab: (f32, f32),
}

/// What the thread tells the windows.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    /// This window has the keyboard.
    Focus(iced::window::Id),
    /// A tab carried over this window: at `x` of its bar, or off it (`None`).
    TabOver(iced::window::Id, Option<f32>),
    /// The carried window dropped on the bar of window `on`, at `x`.
    TabDropped {
        on: iced::window::Id,
        x: f32,
        carried: iced::window::Id,
    },
    /// The carried window's drag is over.
    CarryEnded(iced::window::Id),
}

/// The thread's commands, once started.
static LINK: Mutex<Option<mpsc::Sender<Command>>> = Mutex::new(None);
/// Whether a surface of the window has the keyboard (lot T-06: a long command's end is told
/// when it has not). True until the compositor says otherwise.
static FOCUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Whether the window has the keyboard.
pub fn focused() -> bool {
    FOCUSED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The drops, handed to the window's subscription once.
static DROPS: Mutex<Option<stream::UnboundedReceiver<Drop>>> = Mutex::new(None);
/// What the thread tells the windows, handed to their subscription once.
static TOLD: Mutex<Option<stream::UnboundedReceiver<Told>>> = Mutex::new(None);
/// The compositor carries windows with a drag (`xdg_toplevel_drag_v1`).
static CAN_CARRY: AtomicBool = AtomicBool::new(false);

/// Whether a window can be carried by the pointer (`carry`).
pub fn can_carry() -> bool {
    CAN_CARRY.load(Ordering::Relaxed)
}

/// Carries `carry.window` with the pointer, from the press that holds it; once the window is
/// made when it is new. Nothing happens when the button is released before.
pub fn carry(carry: Carry) {
    SessionText::send(Command::Carry(carry));
}

/// What the thread tells the windows, for their subscription.
pub fn told() -> impl iced::futures::Stream<Item = Told> {
    use iced::futures::StreamExt as _;
    let receiver = TOLD.lock().ok().and_then(|mut r| r.take());
    match receiver {
        Some(receiver) => receiver.left_stream(),
        None => iced::futures::stream::pending().right_stream(),
    }
}

/// Inquiry runs on `iced_exwlshell` with this connection: the drops and the clipboard use it
/// too. The thread starts at once, to know the keyboard's serials before the first copy.
pub fn share(connection: Connection) {
    let (commands, received) = mpsc::channel();
    let (drops, receiver) = stream::unbounded();
    let (tell, told) = stream::unbounded();
    let spawned = thread::Builder::new()
        .name("inquiry-data".into())
        .spawn(move || run(&connection, &received, &drops, tell));
    match spawned {
        Ok(_) => {
            if let Ok(mut link) = LINK.lock() {
                *link = Some(commands);
            }
            if let Ok(mut slot) = DROPS.lock() {
                *slot = Some(receiver);
            }
            if let Ok(mut slot) = TOLD.lock() {
                *slot = Some(told);
            }
        }
        Err(error) => tracing::warn!(%error, "no drag and drop, no clipboard"),
    }
}

/// The drops, for the window's subscription.
pub fn drops() -> impl iced::futures::Stream<Item = Drop> {
    use iced::futures::StreamExt as _;
    let receiver = DROPS.lock().ok().and_then(|mut r| r.take());
    match receiver {
        Some(receiver) => receiver.left_stream(),
        None => iced::futures::stream::pending().right_stream(),
    }
}

/// The text clipboard of the window (`iced_exwlshell::set_text_clipboard`).
pub struct SessionText;

impl SessionText {
    fn send(command: Command) -> bool {
        let link = LINK.lock().ok().and_then(|l| l.clone());
        link.is_some_and(|l| l.send(command).is_ok())
    }
}

impl iced_exwlshell::TextClipboard for SessionText {
    fn read(&self, kind: Kind) -> Option<String> {
        let (reply, answer) = mpsc::channel();
        if !Self::send(Command::Read(kind, reply)) {
            return None;
        }
        answer.recv_timeout(TEXT_PATIENCE).ok().flatten()
    }

    fn write(&mut self, kind: Kind, contents: String) {
        Self::send(Command::Write(kind, contents));
    }
}

/// A drag over a window: its offer, the serial of its entry, where the pointer is, the window,
/// and whether it carries a tab.
struct Over {
    offer: WlDataOffer,
    serial: u32,
    at: (f32, f32),
    window: Option<iced::window::Id>,
    tab: bool,
}

/// The drag of a carried window, while it lasts.
struct Carrying {
    source: WlDataSource,
    drag: ToplevelDrag,
    window: iced::window::Id,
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
    /// The serial of the last press of a button: what a drag starts from.
    pressed: Option<u32>,
    drags: Option<DragManager>,
    /// A window to carry, waiting for it to be made, and since when.
    waiting: Option<(Carry, Instant)>,
    carrying: Option<Carrying>,
    tell: Option<stream::UnboundedSender<Told>>,
    offers: Vec<(WlDataOffer, Vec<String>)>,
    selection: Option<WlDataOffer>,
    over: Option<Over>,
    /// Drops being read, by their offer, with the window and where they landed.
    reading: Vec<Reading>,
    /// The offers whose action the compositor last set to « ask » (Alt held, lot T-07b).
    asked: Vec<WlDataOffer>,
    /// Where the reading threads hand what they read.
    reads: Option<mpsc::Sender<Read>>,
    primary_manager: Option<PrimaryManager>,
    primary_device: Option<PrimaryDevice>,
    primary_offers: Vec<(PrimaryOffer, Vec<String>)>,
    primary: Option<PrimaryOffer>,
    /// The text this thread put on the clipboard, and on the primary selection, while they are
    /// still its own: read back without the compositor. The interface waits for that answer,
    /// and the compositor's request to write it would come through the interface's own reading
    /// of the socket (lot Q-314).
    clipped: Option<(WlDataSource, String)>,
    selected: Option<(PrimarySource, String)>,
}

/// A drop being read: its offer, the window and where it landed, and whether it was « ask ».
type Reading = (WlDataOffer, Option<iced::window::Id>, (f32, f32), bool);

/// A drop read off the protocol's thread: its offer, what it held.
type Read = (WlDataOffer, Option<Dropped>);

fn run(
    connection: &Connection,
    commands: &mpsc::Receiver<Command>,
    drops: &stream::UnboundedSender<Drop>,
    tell: stream::UnboundedSender<Told>,
) {
    let mut queue = connection.new_event_queue();
    let qh = queue.handle();
    let mut worker = Worker {
        tell: Some(tell),
        ..Worker::default()
    };
    let registry = connection.display().get_registry(&qh, ());
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let mut cx = task::Context::from_waker(&waker);
    if let Err(error) = roundtrip(connection, &mut queue, &mut cx, &mut worker) {
        tracing::warn!(%error, "no drag and drop, no clipboard");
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
    if let Some((id, version)) = find(DragManager::interface().name) {
        worker.drags = Some(registry.bind(id, version.min(1), &qh, ()));
        CAN_CARRY.store(true, Ordering::Relaxed);
    }
    let (reads, read) = mpsc::channel::<Read>();
    worker.reads = Some(reads);
    loop {
        if let Err(error) = dispatch(&mut queue, &mut cx, &mut worker) {
            tracing::warn!(%error, "drag and drop and clipboard stopped");
            return;
        }
        loop {
            match commands.try_recv() {
                Ok(command) => worker.command(command, &qh),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
        while let Ok((offer, content)) = read.try_recv() {
            worker.finish_drop(&offer, content, drops);
        }
        worker.start_carry(&qh);
        if connection.flush().is_err() {
            return;
        }
        // Until an event comes into the queue (its waker), or the next tick.
        thread::park_timeout(TICK);
    }
}

/// Wakes the thread when the runtime puts an event in its queue.
struct Unpark(thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.unpark();
    }
}

/// Dispatches the events the runtime read for this queue, and asks to be woken by the next one.
/// Never reads the socket: the runtime is its only reader (lot Q-314).
fn dispatch(
    queue: &mut wayland_client::EventQueue<Worker>,
    cx: &mut task::Context,
    worker: &mut Worker,
) -> Result<(), wayland_client::DispatchError> {
    match queue.poll_dispatch_pending(cx, worker) {
        task::Poll::Ready(Err(error)) => Err(error),
        task::Poll::Ready(Ok(never)) => match never {},
        task::Poll::Pending => Ok(()),
    }
}

/// The globals, read with a `wl_display.sync` whose answer the runtime reads:
/// `wayland-client`'s `roundtrip` would read the socket itself.
fn roundtrip(
    connection: &Connection,
    queue: &mut wayland_client::EventQueue<Worker>,
    cx: &mut task::Context,
    worker: &mut Worker,
) -> Result<(), wayland_client::DispatchError> {
    let synced = Arc::new(AtomicBool::new(false));
    connection.display().sync(&queue.handle(), synced.clone());
    loop {
        dispatch(queue, cx, worker)?;
        if synced.load(Ordering::SeqCst) {
            return Ok(());
        }
        connection.flush()?;
        thread::park_timeout(TICK);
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
        self.asked.retain(|o| o != offer);
        offer.destroy();
    }

    /// The drag left the window it was over: a tab's place there is gone.
    fn leave(&mut self) {
        let Some(over) = self.over.take() else {
            return;
        };
        if over.tab
            && let Some(window) = over.window
        {
            self.tell(Told::TabOver(window, None));
        }
        self.forget(&over.offer);
    }

    /// Tells the source whether the window takes the drag where it is: a copy of what it
    /// carries, when Inquiry can type it. Said again at each motion, as the protocol asks.
    fn answer(&self) {
        let Some(over) = &self.over else {
            return;
        };
        if over.tab {
            return self.answer_tab(over);
        }
        match dropped::chosen(self.types_of(&over.offer)) {
            Some(mime) => {
                over.offer.accept(over.serial, Some(mime.to_owned()));
                if over.offer.version() >= 3 {
                    // « Ask » too: what the compositor chooses when Alt is held.
                    over.offer
                        .set_actions(DndAction::Copy | DndAction::Ask, DndAction::Copy);
                }
            }
            None => {
                over.offer.accept(over.serial, None);
                if over.offer.version() >= 3 {
                    over.offer
                        .set_actions(DndAction::empty(), DndAction::empty());
                }
            }
        }
    }

    /// A tab carried over a window of the program: taken over its bar, where it would go told
    /// to the window. Another Inquiry's tab is not taken: its panes live in that program.
    fn answer_tab(&self, over: &Over) {
        let bar = self.carrying.is_some() && crate::tabs::over_bar(over.at.1);
        let (Some(window), true) = (over.window, bar) else {
            over.offer.accept(over.serial, None);
            if over.offer.version() >= 3 {
                over.offer
                    .set_actions(DndAction::empty(), DndAction::empty());
            }
            if let Some(window) = over.window {
                self.tell(Told::TabOver(window, None));
            }
            return;
        };
        over.offer.accept(over.serial, Some(TAB_TYPE.to_owned()));
        if over.offer.version() >= 3 {
            over.offer.set_actions(DndAction::Move, DndAction::Move);
        }
        self.tell(Told::TabOver(window, Some(over.at.0)));
    }

    fn tell(&self, told: Told) {
        if let Some(tell) = &self.tell {
            let _ = tell.unbounded_send(told);
        }
    }

    /// The window waiting to be carried, once it is made: the drag starts, from the press
    /// that still holds the pointer, the window attached to it.
    fn start_carry(&mut self, qh: &QueueHandle<Self>) {
        let Some((carry, since)) = self.waiting else {
            return;
        };
        let origin = iced_exwlshell::toplevels::toplevel(carry.origin);
        let carried = iced_exwlshell::toplevels::toplevel(carry.window);
        let (Some((origin, _)), Some((_, toplevel))) = (origin, carried) else {
            if since.elapsed() > CARRY_PATIENCE {
                tracing::warn!(?carry, "the window to carry was never made");
                self.waiting = None;
                self.tell(Told::CarryEnded(carry.window));
            }
            return;
        };
        self.waiting = None;
        let (Some(manager), Some(device), Some(drags), Some(serial)) =
            (&self.manager, &self.device, &self.drags, self.pressed)
        else {
            self.tell(Told::CarryEnded(carry.window));
            return;
        };
        let source = manager.create_data_source(qh, Carried(carry.window));
        source.offer(TAB_TYPE.to_owned());
        if source.version() >= 3 {
            source.set_actions(DndAction::Move);
        }
        let drag = drags.get_xdg_toplevel_drag(&source, qh, ());
        let (x, y) = carry.grab;
        drag.attach(&toplevel, x.round() as i32, y.round() as i32);
        device.start_drag(Some(&source), &origin, None, serial);
        tracing::info!(?carry, "window carried");
        if let Some(old) = self.carrying.replace(Carrying {
            source,
            drag,
            window: carry.window,
        }) {
            old.source.destroy();
        }
    }

    /// The drag of the carried window is over: its objects go.
    fn carry_ended(&mut self, source: &WlDataSource) {
        if self.carrying.as_ref().is_some_and(|c| c.source == *source)
            && let Some(carrying) = self.carrying.take()
        {
            carrying.drag.destroy();
            self.tell(Told::CarryEnded(carrying.window));
        }
        source.destroy();
    }

    /// The drop of `offer` at `at`: its content is asked for, read off this thread.
    fn start_read(&mut self, offer: WlDataOffer, window: Option<iced::window::Id>, at: (f32, f32)) {
        let Some(reads) = self.reads.clone() else {
            return;
        };
        let mime = dropped::chosen(self.types_of(&offer));
        tracing::info!(types = ?self.types_of(&offer), ?mime, "drop");
        let asked = self.asked.contains(&offer);
        self.reading.push((offer.clone(), window, at, asked));
        let Some(mime) = mime else {
            let _ = reads.send((offer, None));
            return;
        };
        // A Flatpak application's files (lot T-14): the portal's key and the list (or the
        // text) are both asked for; the files the portal gives are taken, else the rest.
        if let Some(portal) = dropped::portal_type(self.types_of(&offer)) {
            let (list, listed) = std::sync::mpsc::channel();
            if mime != portal {
                receive(
                    |fd| offer.receive(mime.to_owned(), fd),
                    move |bytes| {
                        let _ = list.send(bytes);
                    },
                );
            }
            let read = offer.clone();
            receive(
                |fd| offer.receive(portal.to_owned(), fd),
                move |key| {
                    let content = key
                        .and_then(|key| dropped::portal_key(&key))
                        .and_then(|key| retrieve_files(&key))
                        .map(Dropped::Paths)
                        .or_else(|| {
                            listed
                                .recv_timeout(PATIENCE * 4)
                                .ok()
                                .flatten()
                                .and_then(|bytes| content_of(mime, &bytes))
                        });
                    let _ = reads.send((read, content));
                },
            );
            return;
        }
        let read = offer.clone();
        receive(
            |fd| offer.receive(mime.to_owned(), fd),
            move |bytes| {
                let content = bytes.and_then(|bytes| content_of(mime, &bytes));
                let _ = reads.send((read, content));
            },
        );
    }

    /// A drop read: the source is told it is done, the window what it holds.
    fn finish_drop(
        &mut self,
        offer: &WlDataOffer,
        content: Option<Dropped>,
        drops: &stream::UnboundedSender<Drop>,
    ) {
        let Some(index) = self.reading.iter().position(|(o, _, _, _)| o == offer) else {
            return;
        };
        let (offer, window, at, asked) = self.reading.remove(index);
        if offer.version() >= 3 && content.is_some() {
            // An « ask » is answered before the end: a copy.
            if asked {
                offer.set_actions(DndAction::Copy, DndAction::Copy);
            }
            offer.finish();
        }
        self.forget(&offer);
        match content {
            Some(dropped) => {
                tracing::info!(?dropped, "dropped");
                let _ = drops.unbounded_send(Drop {
                    window,
                    at,
                    dropped,
                    asked,
                });
            }
            None => tracing::info!("the drop held nothing to type"),
        }
    }

    fn command(&mut self, command: Command, qh: &QueueHandle<Self>) {
        match command {
            Command::Carry(carry) => self.waiting = Some((carry, Instant::now())),
            Command::Write(Kind::Primary, text) => {
                let (Some(manager), Some(device), Some(serial)) =
                    (&self.primary_manager, &self.primary_device, self.input)
                else {
                    return;
                };
                let source = manager.create_source(qh, Given(text.clone()));
                OFFERED.iter().for_each(|t| source.offer((*t).to_owned()));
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
                    Some((offer, mime)) => receive(
                        |fd| offer.receive(mime.into(), fd),
                        move |bytes| {
                            let _ = reply.send(bytes.map(|b| String::from_utf8_lossy(&b).into()));
                        },
                    ),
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
                OFFERED.iter().for_each(|t| source.offer((*t).to_owned()));
                device.set_selection(Some(&source), serial);
                self.clipped = Some((source, text));
            }
            Command::Read(Kind::Standard, reply) => {
                // Its own text, as for the primary selection (`clipped`).
                if let Some((_, text)) = &self.clipped {
                    let _ = reply.send(Some(text.clone()));
                    return;
                }
                let found = self
                    .selection
                    .as_ref()
                    .and_then(|offer| Some((offer.clone(), text_type(self.types_of(offer))?)));
                match found {
                    Some((offer, mime)) => receive(
                        |fd| offer.receive(mime.into(), fd),
                        move |bytes| {
                            let _ = reply.send(bytes.map(|b| String::from_utf8_lossy(&b).into()));
                        },
                    ),
                    None => {
                        let _ = reply.send(None);
                    }
                }
            }
        }
    }
}

/// The files the document portal holds under `key` (`org.freedesktop.portal.FileTransfer`):
/// paths this machine can open, which the dragging application chose to share.
fn retrieve_files(key: &str) -> Option<Vec<std::path::PathBuf>> {
    let connection = zbus::blocking::Connection::session().ok()?;
    let options: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
        std::collections::HashMap::new();
    let reply = connection
        .call_method(
            Some("org.freedesktop.portal.Documents"),
            "/org/freedesktop/portal/documents",
            Some("org.freedesktop.portal.FileTransfer"),
            "RetrieveFiles",
            &(key, options),
        )
        .inspect_err(|error| tracing::warn!(%error, "the portal gave no files"))
        .ok()?;
    let files: Vec<String> = reply.body().deserialize().ok()?;
    let paths: Vec<std::path::PathBuf> = files
        .into_iter()
        .take(dropped::MAX_FILES)
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .collect();
    (!paths.is_empty()).then_some(paths)
}

/// What the bytes of a drop in `mime` give: a picture is saved in the cache and typed as its
/// file; the rest as `dropped::read` says.
fn content_of(mime: &str, bytes: &[u8]) -> Option<Dropped> {
    if mime != dropped::PNG {
        return dropped::read(mime, bytes);
    }
    let folder = dropped::drops_folder()?;
    match dropped::save_png(&folder, bytes) {
        Ok(path) => Some(Dropped::Paths(vec![path])),
        Err(error) => {
            tracing::warn!(%error, "the dropped picture is not saved");
            None
        }
    }
}

/// The preferred text type among `types`.
fn text_type(types: &[String]) -> Option<&'static str> {
    dropped::TEXTS
        .into_iter()
        .find(|t| types.iter().any(|s| s == t))
}

/// Asks the owner to write into a pipe (`ask`), and reads it off this thread: the owner may be
/// slow, or never write.
fn receive(
    ask: impl FnOnce(std::os::fd::BorrowedFd<'_>),
    done: impl FnOnce(Option<Vec<u8>>) + Send + 'static,
) {
    let Ok((reader, writer)) = std::io::pipe() else {
        done(None);
        return;
    };
    ask(writer.as_fd());
    drop(writer);
    let spawned = thread::Builder::new()
        .name("inquiry-receive".into())
        .spawn(move || done(read_bounded(OwnedFd::from(reader))));
    if let Err(error) = spawned {
        tracing::warn!(%error, "nothing read");
    }
}

/// Up to `MAX_BYTES`, each piece awaited `PATIENCE` at most.
fn read_bounded(fd: OwnedFd) -> Option<Vec<u8>> {
    let mut file = std::fs::File::from(fd);
    let start = Instant::now();
    let mut data = Vec::new();
    let mut piece = [0; 16 << 10];
    loop {
        if start.elapsed() > PATIENCE * 4 || !readable(file.as_raw_fd(), PATIENCE) {
            return None;
        }
        match file.read(&mut piece) {
            Ok(0) => return Some(data),
            Ok(n) if data.len() + n <= MAX_BYTES => data.extend_from_slice(&piece[..n]),
            _ => return None,
        }
    }
}

/// Waits at most `wait` for `fd` to be readable.
fn readable(fd: i32, wait: Duration) -> bool {
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: one valid `pollfd`, on the stack, for the duration of the call.
    unsafe { libc::poll(&mut poll, 1, ms) > 0 }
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
            wl_keyboard::Event::Enter {
                serial, surface, ..
            } => {
                worker.keyed = Some(serial);
                FOCUSED.store(true, std::sync::atomic::Ordering::Relaxed);
                if let Some(window) = iced_exwlshell::toplevels::window_of(&surface) {
                    worker.tell(Told::Focus(window));
                }
            }
            wl_keyboard::Event::Leave { .. } => {
                FOCUSED.store(false, std::sync::atomic::Ordering::Relaxed);
            }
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

impl Dispatch<WlPointer, ()> for Worker {
    fn event(
        worker: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button { serial, state, .. } = event {
            worker.input = Some(serial);
            if state == WEnum::Value(wl_pointer::ButtonState::Pressed) {
                worker.pressed = Some(serial);
            }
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
                    && worker.over.as_ref().is_none_or(|o| o.offer != old)
                    && worker.reading.iter().all(|(o, _, _, _)| *o != old)
                {
                    worker.forget(&old);
                }
            }
            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id,
            } => {
                let Some(offer) = id else {
                    return;
                };
                worker.leave();
                let at = (x as f32, y as f32);
                let window = iced_exwlshell::toplevels::window_of(&surface);
                let tab = worker.types_of(&offer).iter().any(|t| t == TAB_TYPE);
                tracing::info!(?at, types = ?worker.types_of(&offer), "drag over the window");
                worker.over = Some(Over {
                    offer,
                    serial,
                    at,
                    window,
                    tab,
                });
                worker.answer();
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                if let Some(over) = worker.over.as_mut() {
                    over.at = (x as f32, y as f32);
                    worker.answer();
                }
            }
            wl_data_device::Event::Leave => worker.leave(),
            wl_data_device::Event::Drop => {
                let Some(over) = worker.over.take() else {
                    return;
                };
                if !over.tab {
                    worker.start_read(over.offer, over.window, over.at);
                    return;
                }
                // A tab, on the bar of a window: it joins that window.
                let carried = worker.carrying.as_ref().map(|c| c.window);
                if let (Some(on), Some(carried), true) =
                    (over.window, carried, crate::tabs::over_bar(over.at.1))
                {
                    if over.offer.version() >= 3 {
                        over.offer.finish();
                    }
                    worker.tell(Told::TabDropped {
                        on,
                        x: over.at.0,
                        carried,
                    });
                }
                worker.forget(&over.offer);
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
        match event {
            wl_data_offer::Event::Offer { mime_type } => {
                if let Some((_, types)) = worker.offers.iter_mut().find(|(o, _)| o == offer)
                    && types.len() < 64
                {
                    types.push(mime_type);
                }
            }
            wl_data_offer::Event::Action {
                dnd_action: WEnum::Value(action),
            } => {
                worker.asked.retain(|o| o != offer);
                if action.contains(DndAction::Ask) {
                    worker.asked.push(offer.clone());
                }
            }
            _ => {}
        }
    }
}

/// The window a source carries (`Carrying`).
struct Carried(iced::window::Id);

impl Dispatch<WlDataSource, Carried> for Worker {
    fn event(
        worker: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        carried: &Carried,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            // What a tab is, to another program that would read it: a window of this one.
            wl_data_source::Event::Send { fd, .. } => {
                write_off_thread(fd, format!("{}\n", std::process::id()));
            }
            wl_data_source::Event::DndFinished | wl_data_source::Event::Cancelled => {
                tracing::debug!(window = ?carried.0, "carried window let go");
                worker.carry_ended(source);
            }
            _ => {}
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
                if OFFERED.contains(&mime_type.as_str()) =>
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
delegate_noop!(Worker: DragManager);
delegate_noop!(Worker: ToplevelDrag);
delegate_noop!(Worker: PrimaryManager);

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
                if OFFERED.contains(&mime_type.as_str()) =>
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
        .name("inquiry-copy".into())
        .spawn(move || {
            let _ = std::fs::File::from(fd).write_all(text.as_bytes());
        });
}
