//! The agent's own thread: it holds the receiving window (`owly_session::Window`), runs the
//! `owly` processes it asks for, gives them their time limits, and tells the interface, the bus,
//! the notifications and the system what to do. Nothing here draws or speaks D-Bus itself: the
//! `Sinks` do, so that the tests drive it with a fake `owly` and a recorder.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use owly_session::card::{Availability, Report, Unable};
use owly_session::event::{Event, Request};
use owly_session::process::{Item, Owly, Running};
use owly_session::window::{Input, Notice, Output, Phase, Window};

use crate::outgoing::{self, Ended, Outgoing};
use crate::preview::Picture;

/// How often the window's clock moves and the processes are read.
pub const TICK: Duration = Duration::from_millis(200);
/// `radio up` must say `ready` within this; the iPhone may take as long to be heard
/// (ADR 0072).
pub const RADIO_READY: Duration = Duration::from_secs(30);
/// `receive` must say `ready` within this.
pub const RECEIVER_READY: Duration = Duration::from_secs(15);
/// How long the receiver and the radio are given to stop before they are killed.
pub const RECEIVER_STOP: Duration = Duration::from_secs(2);
pub const RADIO_STOP: Duration = Duration::from_secs(10);
/// The card is not asked again sooner than this.
pub const DOCTOR_AGAIN: Duration = Duration::from_secs(10);

/// What the interface, the bus and the system tell the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// The tile or the bus: open a window.
    Receive,
    /// The indicator or the bus: stop; asks first when a file is under way.
    Stop,
    /// The user said yes to losing the file under way.
    StopConfirmed,
    /// The answer of the sheet before the Wi-Fi is cut.
    Confirm(bool),
    /// The answer of a request's sheet.
    Answer { id: u64, accept: bool },
    /// The computer is going to sleep.
    Sleep,
    /// The Wi-Fi is back, or not, after a window that cut it.
    WifiBack(bool),
    /// Ask the card again, as when the Wi-Fi changed.
    Refresh,
    /// What `owly doctor` said.
    Doctor(Report),
    /// Send these files: the radio held, the devices looked for, the picker shown (AD-06).
    Send(Vec<PathBuf>),
    /// The device picked in the picker, by its id.
    Pick(String),
    /// Look for devices again.
    SearchAgain,
    /// « Annuler » on the picker or the progress.
    CancelSend,
    /// An `owly` process said something: read it now rather than at the next tick.
    Wake,
    /// The session ends.
    Quit,
}

/// What the interface shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Show {
    /// The sheet before the Wi-Fi is cut, for a window of `minutes`.
    Confirm {
        minutes: u64,
    },
    CloseConfirm,
    /// « Arrêter la réception ? »
    AskStop,
    /// A request, its preview to come.
    Request(Request),
    /// The preview of request `id`, decoded or not.
    Preview(u64, Option<Picture>),
    CloseRequest(u64),
    /// The picker or the progress of a sending; its end.
    Send(outgoing::Shown),
    CloseSend,
}

/// What the agent says of itself on the bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// What the card can do; `None` until it was asked.
    pub report: Option<Report>,
    pub phase: Phase,
    /// The end of the window, in seconds since the epoch, while it is open; 0 otherwise.
    pub until: u64,
    /// A file accepted is under way.
    pub receiving: bool,
    /// The Wi-Fi is cut because of the window or a sending.
    pub wifi_cut: bool,
    /// A sending is under way.
    pub sending: bool,
}

impl Status {
    pub fn new() -> Status {
        Status {
            report: None,
            phase: Phase::Closed,
            until: 0,
            receiving: false,
            wifi_cut: false,
            sending: false,
        }
    }

    /// Whether the feature is offered: the desktop shows nothing of it otherwise.
    pub fn available(&self) -> bool {
        self.report
            .as_ref()
            .is_some_and(|report| matches!(report.availability, Availability::Ready(_)))
    }

    /// The state, one word, as the bus gives it.
    pub fn state(&self) -> &'static str {
        if self.sending {
            return "sending";
        }
        if !self.available() && self.phase == Phase::Closed {
            return match self.report {
                None => "checking",
                Some(_) => "unavailable",
            };
        }
        match self.phase {
            Phase::Closed => "closed",
            Phase::Asking => "asking",
            Phase::Starting => "starting",
            Phase::Open if self.receiving => "receiving",
            Phase::Open => "open",
            Phase::Finishing => "finishing",
            Phase::Restoring => "restoring",
        }
    }

    /// What the card can do, one word, for Control Room.
    pub fn card(&self) -> &'static str {
        match self.report.as_ref().map(|report| report.availability) {
            None => "checking",
            Some(Availability::Ready(mode)) if mode.keeps_wifi() => "ready",
            Some(Availability::Ready(_)) => "ready-wifi-cut",
            Some(Availability::Unable(why)) => match why {
                Unable::NoCard => "no-card",
                Unable::WifiOff => "wifi-off",
                Unable::NotConnected => "not-connected",
                Unable::Network => "network",
                Unable::Service => "service",
                Unable::Unreadable => "unreadable",
            },
        }
    }
}

impl Default for Status {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the agent's decisions go.
pub trait Sinks: Send {
    /// To the interface.
    fn show(&mut self, show: Show);
    /// To the bus, when it changed.
    fn status(&mut self, status: &Status);
    /// A notification; files are checked to be in `folder`.
    fn notify(&mut self, notice: Notice, folder: &Path);
    /// Follow the Wi-Fi until it is back, then send `Command::WifiBack`.
    fn watch_wifi(&mut self, commands: Sender<Command>);
    /// Hold the sleep while the radio is lent, `Command::Sleep` sent when it comes; let it go.
    fn hold_sleep(&mut self, commands: &Sender<Command>);
    fn release_sleep(&mut self);
    /// Ask the card, off this thread, then send `Command::Doctor`.
    fn doctor(&mut self, owly: &Owly, commands: Sender<Command>);
    /// Decode a preview, off this thread, then `show` it.
    fn decode(&mut self, id: u64, bytes: Vec<u8>);
    /// How a sending ended, as a notification.
    fn sent(&mut self, ended: Ended);
    /// The paired Android phones linked now (`org.sherlockos.Android1.Files`, lot AN-10).
    fn phones(&mut self) -> Vec<owly_session::event::Device>;
    /// Hands `files` to `sherlockos-android` for the phone `device`: whether it took them.
    fn send_to_phone(&mut self, device: &str, files: &[PathBuf]) -> bool;
}

/// A process and when it started.
struct Started {
    running: Running,
    since: Instant,
    ready: bool,
}

/// The desktop, where AirDrop's files land when `desktop.conf` says so (lot DK-05).
#[derive(Debug, Clone)]
pub struct Desktop {
    pub folder: PathBuf,
    pub settings: PathBuf,
}

/// The agent's state.
pub struct Controller<S: Sinks> {
    owly: Owly,
    sinks: S,
    commands: Sender<Command>,
    folder: PathBuf,
    /// The desktop, chosen at each window when `desktop.conf` asks for it, and the folder of
    /// the window under way (lot DK-05).
    desktop: Option<Desktop>,
    receiving: PathBuf,
    name: String,
    /// Whether the computer has a Wi-Fi interface: without one the card is never asked.
    wireless: bool,
    report: Option<Report>,
    doctored: Option<Instant>,
    window: Option<Window>,
    radio: Option<Started>,
    receiver: Option<Started>,
    /// The end of the window, kept from when it opened.
    until: u64,
    pending: VecDeque<Input>,
    published: Option<Status>,
    /// A sending under way, and what its sheet shows.
    outgoing: Option<Outgoing>,
    outgoing_shown: Option<outgoing::Shown>,
    /// A sending cut the Wi-Fi: its return is told.
    wifi_after_send: bool,
    /// When things happened, for the timing lines of the journal.
    times: Times,
}

/// The moments of a window, logged with their durations (lot AD-09): where the time goes
/// from the tile to the file in « Téléchargements ».
#[derive(Default)]
struct Times {
    opened: Option<Instant>,
    receiver_ready: Option<Instant>,
    shown: HashMap<u64, Instant>,
    answered: HashMap<u64, Instant>,
}

/// Milliseconds from `from` to `to`.
fn ms(from: Instant, to: Instant) -> u64 {
    u64::try_from(to.saturating_duration_since(from).as_millis()).unwrap_or(u64::MAX)
}

/// The bytes of the files received, read from the folder.
fn bytes_of(paths: &[PathBuf]) -> u64 {
    paths
        .iter()
        .filter_map(|path| std::fs::symlink_metadata(path).ok())
        .map(|meta| meta.len())
        .sum()
}

/// The timing line of an event of the receiver: the transfer's bytes, seconds and speed once a
/// request's files are whole.
fn log_event(times: &Times, event: &Event, now: Instant) {
    match event {
        Event::Received { id, paths } => {
            let bytes = bytes_of(paths);
            let since = times.answered.get(id).copied();
            let seconds = since.map(|at| now.saturating_duration_since(at).as_secs_f64());
            let kb_per_s = seconds
                .filter(|s| *s > 0.0)
                .map(|s| (bytes as f64 / 1024.0 / s).round() as u64);
            tracing::info!(
                id,
                files = paths.len(),
                bytes,
                seconds = seconds.map(|s| (s * 10.0).round() / 10.0),
                kb_per_s,
                since_shown_ms = times.shown.get(id).map(|at| ms(*at, now)),
                "receiving: files whole in the folder (from the answer to the last byte)"
            );
        }
        Event::Request(request) => {
            tracing::info!(id = request.id, "receiving: owly has a request");
        }
        Event::Withdrawn { id } | Event::Urls { id, .. } | Event::Failed { id, .. } => {
            tracing::info!(
                id,
                event = event.name(),
                since_answer_ms = times.answered.get(id).map(|at| ms(*at, now)),
                "receiving: request over"
            );
        }
        Event::Ready | Event::Receiver(_) => {}
    }
}

impl<S: Sinks> Controller<S> {
    pub fn new(
        owly: Owly,
        sinks: S,
        commands: Sender<Command>,
        folder: PathBuf,
        name: String,
        wireless: bool,
    ) -> Controller<S> {
        // Each line of an `owly` process wakes the loop: a request, a file, the radio ready are
        // handled at once, not up to a tick later.
        let waker = commands.clone();
        let owly = owly.with_wake(move || {
            let _ = waker.send(Command::Wake);
        });
        Controller {
            owly,
            sinks,
            commands,
            receiving: folder.clone(),
            folder,
            desktop: None,
            name,
            wireless,
            report: None,
            doctored: None,
            window: None,
            radio: None,
            receiver: None,
            until: 0,
            pending: VecDeque::new(),
            published: None,
            outgoing: None,
            outgoing_shown: None,
            wifi_after_send: false,
            times: Times::default(),
        }
    }

    pub fn sinks(&mut self) -> &mut S {
        &mut self.sinks
    }

    /// The files may land on `desktop` when `desktop.conf` asks for it (lot DK-05).
    pub fn landing_on(mut self, desktop: Option<Desktop>) -> Self {
        self.desktop = desktop;
        self
    }

    /// Where the files of a window land: the desktop when « Fichiers AirDrop sur le bureau »
    /// is on, read as the window opens, else « Téléchargements ».
    pub fn landing(&self) -> PathBuf {
        match &self.desktop {
            Some(desktop)
                if desktop_config::desktop::Config::read(&desktop.settings)
                    .is_ok_and(|c| c.airdrop_on_desktop) =>
            {
                desktop.folder.clone()
            }
            _ => self.folder.clone(),
        }
    }

    /// Runs until `Command::Quit` or the end of the commands, then gives everything back.
    pub fn run(mut self, commands: Receiver<Command>) {
        self.refresh(Instant::now());
        loop {
            match commands.recv_timeout(TICK) {
                Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(command) => self.command(command, Instant::now()),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.step(Instant::now());
        }
        self.shutdown();
    }

    fn phase(&self) -> Phase {
        self.window.as_ref().map_or(Phase::Closed, Window::phase)
    }

    /// Asks the card again, unless it was asked a moment ago or a window is under way.
    pub fn refresh(&mut self, now: Instant) {
        if self.phase() != Phase::Closed
            || self.outgoing.is_some()
            || self
                .doctored
                .is_some_and(|at| now.saturating_duration_since(at) < DOCTOR_AGAIN)
        {
            return;
        }
        self.doctored = Some(now);
        if self.wireless {
            self.sinks.doctor(&self.owly, self.commands.clone());
        } else {
            self.report = Some(Report::unable(Unable::NoCard));
        }
        self.publish(now);
    }

    pub fn command(&mut self, command: Command, now: Instant) {
        let input = match command {
            Command::Receive => {
                let mode = self.report.as_ref().and_then(Report::mode);
                match (mode, self.phase()) {
                    (Some(mode), Phase::Closed) if self.outgoing.is_none() => {
                        tracing::info!(?mode, "receiving: opened");
                        self.times = Times {
                            opened: Some(now),
                            ..Times::default()
                        };
                        self.window = Some(Window::new(mode, now));
                        Input::Open
                    }
                    _ => return,
                }
            }
            Command::Stop if self.outgoing.is_some() => {
                self.end_send(Ended::Cancelled, now);
                return;
            }
            Command::Stop => Input::Stop { confirmed: false },
            Command::StopConfirmed => Input::Stop { confirmed: true },
            Command::Confirm(yes) => Input::Confirm(yes),
            Command::Answer { id, accept } => Input::Answer { id, accept },
            Command::Sleep => {
                if self.outgoing.is_some() {
                    self.end_send(Ended::Cancelled, now);
                }
                Input::Sleep
            }
            Command::WifiBack(back) if self.wifi_after_send && self.phase() == Phase::Closed => {
                self.wifi_after_send = false;
                self.sinks.notify(Notice::WifiBack(back), &self.receiving);
                return;
            }
            Command::WifiBack(back) => Input::WifiBack(back),
            Command::Send(files) => {
                self.send(files, now);
                return;
            }
            Command::Pick(id) => {
                // An Android phone: the files handed to its service, the picker closed.
                let phone = self.outgoing.as_ref().and_then(|o| {
                    let (device, _) = o.phone(&id)?;
                    Some((device, o.files().to_vec()))
                });
                if let Some((device, files)) = phone {
                    let handed = self.sinks.send_to_phone(&device, &files);
                    self.end_send(if handed { Ended::Handed } else { Ended::Failed }, now);
                    return;
                }
                let ended = match &mut self.outgoing {
                    Some(outgoing) => outgoing.pick(&self.owly, &id),
                    None => None,
                };
                if let Some(ended) = ended {
                    self.end_send(ended, now);
                }
                self.show_send();
                return;
            }
            Command::SearchAgain => {
                let cuts = self
                    .report
                    .as_ref()
                    .and_then(Report::mode)
                    .is_some_and(|mode| !mode.keeps_wifi());
                if let Some(outgoing) = &mut self.outgoing {
                    match outgoing.shown() {
                        // « Chercher les appareils Apple »: the radio now.
                        outgoing::Shown::Picker {
                            apple: outgoing::Apple::Waiting,
                            ..
                        } => {
                            if let Err(error) = outgoing.look_for_apple(&self.owly, cuts, now) {
                                tracing::warn!(%error, "owly radio did not start for a sending");
                            }
                        }
                        _ => outgoing.search_again(&self.owly, now),
                    }
                }
                self.show_send();
                return;
            }
            Command::CancelSend => {
                if self.outgoing.is_some() {
                    self.end_send(Ended::Cancelled, now);
                }
                return;
            }
            Command::Refresh => {
                self.refresh(now);
                return;
            }
            Command::Doctor(report) => {
                self.report = Some(report);
                self.publish(now);
                return;
            }
            Command::Wake => return,
            Command::Quit => return,
        };
        self.pending.push_back(input);
        self.drain(now);
    }

    /// Starts a sending, when the card can or an Android phone is linked, and nothing else
    /// holds the radio. The radio waits when it would cut the Wi-Fi the phones need.
    fn send(&mut self, files: Vec<PathBuf>, now: Instant) {
        let mode = self.report.as_ref().and_then(Report::mode);
        if self.phase() != Phase::Closed || self.outgoing.is_some() {
            tracing::info!("a sending asked while the radio is busy");
            return;
        }
        let Some(files) = outgoing::files(&files) else {
            return;
        };
        let phones = self.sinks.phones();
        if mode.is_none() && phones.is_empty() {
            tracing::info!("a sending asked with no card that can and no phone linked");
            return;
        }
        let cuts = mode.is_some_and(|mode| !mode.keeps_wifi());
        let look_now = mode.is_some() && !(cuts && !phones.is_empty());
        self.sinks.hold_sleep(&self.commands);
        let owly = look_now.then_some(&self.owly);
        match Outgoing::start(owly, files, cuts, phones, now) {
            Ok(mut outgoing) => {
                if mode.is_some() && !look_now {
                    outgoing.wait_for_apple();
                }
                self.outgoing = Some(outgoing);
                self.show_send();
            }
            Err(error) => {
                tracing::warn!(%error, "owly radio did not start for a sending");
                self.sinks.release_sleep();
                self.sinks.sent(Ended::Failed);
            }
        }
        self.publish(now);
    }

    /// Shows the sending's sheet when it changed.
    fn show_send(&mut self) {
        let shown = self.outgoing.as_ref().map(Outgoing::shown);
        if shown != self.outgoing_shown {
            if let Some(shown) = &shown {
                self.sinks.show(Show::Send(shown.clone()));
            }
            self.outgoing_shown = shown;
        }
    }

    /// The sending is over: everything stops, the radio is given back, the end is told.
    fn end_send(&mut self, ended: Ended, now: Instant) {
        let Some(outgoing) = self.outgoing.take() else {
            return;
        };
        let cut = outgoing.wifi_cut;
        outgoing.stop();
        self.outgoing_shown = None;
        self.sinks.show(Show::CloseSend);
        self.sinks.release_sleep();
        self.sinks.sent(ended);
        if cut {
            self.wifi_after_send = true;
            self.sinks.watch_wifi(self.commands.clone());
        }
        self.publish(now);
    }

    /// Reads the processes, checks their time limits, moves the window's clock.
    pub fn step(&mut self, now: Instant) {
        if let Some(outgoing) = &mut self.outgoing {
            let ended = outgoing.step(&self.owly, now);
            match ended {
                Some(ended) => self.end_send(ended, now),
                None => self.show_send(),
            }
        }
        self.read_processes(now);
        if self.phase() != Phase::Closed {
            self.pending.push_back(Input::Tick);
        }
        self.drain(now);
    }

    fn read_processes(&mut self, now: Instant) {
        if let Some(radio) = &mut self.radio {
            while let Some(item) = radio.running.next(Duration::ZERO) {
                match item {
                    Item::Event(Event::Ready) if !radio.ready => {
                        radio.ready = true;
                        tracing::info!(
                            took_ms = ms(radio.since, now),
                            "receiving: the radio is up"
                        );
                        self.pending.push_back(Input::RadioReady);
                    }
                    Item::Ended => {
                        tracing::warn!("the radio ended by itself");
                        self.pending.push_back(Input::Broken);
                        break;
                    }
                    _ => {}
                }
            }
            if !radio.ready && now.saturating_duration_since(radio.since) >= RADIO_READY {
                tracing::warn!("the radio was not ready in time");
                self.pending.push_back(Input::Broken);
            }
        }
        if let Some(receiver) = &mut self.receiver {
            while let Some(item) = receiver.running.next(Duration::ZERO) {
                match item {
                    Item::Event(Event::Ready) => {
                        if !receiver.ready {
                            receiver.ready = true;
                            self.times.receiver_ready = Some(now);
                            tracing::info!(
                                took_ms = ms(receiver.since, now),
                                since_opened_ms = self.times.opened.map(|at| ms(at, now)),
                                "receiving: listening, devices can see this computer"
                            );
                            self.pending.push_back(Input::ReceiverReady);
                        }
                    }
                    Item::Event(event) => {
                        log_event(&self.times, &event, now);
                        self.pending.push_back(Input::Event(event));
                    }
                    Item::Malformed => {}
                    Item::Ended => {
                        tracing::warn!("the receiver ended by itself");
                        self.pending.push_back(Input::Broken);
                        break;
                    }
                }
            }
            if !receiver.ready && now.saturating_duration_since(receiver.since) >= RECEIVER_READY {
                tracing::warn!("the receiver was not ready in time");
                self.pending.push_back(Input::Broken);
            }
        }
    }

    /// Hands the inputs to the window and does what it says, until nothing is left.
    fn drain(&mut self, now: Instant) {
        while let Some(input) = self.pending.pop_front() {
            let Some(window) = &mut self.window else {
                self.pending.clear();
                break;
            };
            let was = window.phase();
            for output in window.handle(input, now) {
                self.output(output, now);
            }
            if was != Phase::Open
                && let Some(left) = self.window.as_ref().and_then(|w| w.left(now))
            {
                let epoch = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                self.until = (epoch + left).as_secs();
            }
        }
        if self.phase() == Phase::Closed && self.holds_nothing() {
            self.until = 0;
        }
        self.publish(now);
    }

    fn holds_nothing(&self) -> bool {
        self.radio.is_none() && self.receiver.is_none()
    }

    fn output(&mut self, output: Output, now: Instant) {
        match output {
            Output::AskConfirm => {
                let minutes = self
                    .window
                    .as_ref()
                    .map_or(1, |w| w.mode().policy().window.as_secs().div_ceil(60));
                self.sinks.show(Show::Confirm { minutes });
            }
            Output::CloseConfirm => self.sinks.show(Show::CloseConfirm),
            Output::AskStop => self.sinks.show(Show::AskStop),
            Output::StartRadio(bound) => {
                self.sinks.hold_sleep(&self.commands);
                match self.owly.radio(bound) {
                    Ok(running) => {
                        self.radio = Some(Started {
                            running,
                            since: now,
                            ready: false,
                        });
                    }
                    Err(error) => {
                        tracing::warn!(%error, "owly radio did not start");
                        self.pending.push_back(Input::Broken);
                    }
                }
            }
            Output::StartReceiver => {
                self.receiving = self.landing();
                let made = std::fs::create_dir_all(&self.receiving);
                match made.and_then(|()| self.owly.receive(&self.receiving, &self.name)) {
                    Ok(running) => {
                        self.receiver = Some(Started {
                            running,
                            since: now,
                            ready: false,
                        });
                    }
                    Err(error) => {
                        tracing::warn!(%error, "owly receive did not start");
                        self.pending.push_back(Input::Broken);
                    }
                }
            }
            Output::ShowRequest(mut request) => {
                let id = request.id;
                let icon = request.icon.take();
                self.times.shown.insert(id, now);
                tracing::info!(
                    id,
                    items = request.items.len() + request.more,
                    preview_bytes = icon.as_ref().map(Vec::len),
                    since_listening_ms = self.times.receiver_ready.map(|at| ms(at, now)),
                    "receiving: a request, its sheet shown"
                );
                self.sinks.show(Show::Request(request));
                match icon {
                    Some(bytes) => self.sinks.decode(id, bytes),
                    None => self.sinks.show(Show::Preview(id, None)),
                }
            }
            Output::CloseRequest(id) => self.sinks.show(Show::CloseRequest(id)),
            Output::Answer { id, accept } => {
                self.times.answered.insert(id, now);
                tracing::info!(
                    id,
                    accept,
                    after_ms = self.times.shown.get(&id).map(|at| ms(*at, now)),
                    "receiving: answered"
                );
                let answered = self
                    .receiver
                    .as_mut()
                    .map(|receiver| receiver.running.answer(id, accept));
                if let Some(Err(error)) = answered {
                    tracing::warn!(%error, "the answer was not written");
                    self.pending.push_back(Input::Broken);
                }
            }
            Output::StopAll => {
                self.stop_processes();
                self.sinks.release_sleep();
                tracing::info!(
                    open_ms = self.times.opened.map(|at| ms(at, Instant::now())),
                    "receiving: closed, the radio given back"
                );
            }
            Output::WatchWifi => self.sinks.watch_wifi(self.commands.clone()),
            Output::Notify(notice) => self.sinks.notify(notice, &self.receiving),
        }
    }

    /// The receiver, then the radio, each within its bound: the Wi-Fi comes back.
    ///
    /// (Each stop is timed by `Running::stop`.)
    fn stop_processes(&mut self) {
        if let Some(receiver) = self.receiver.take() {
            let stopped = receiver.running.stop(RECEIVER_STOP);
            tracing::info!(?stopped, "the receiver stopped");
        }
        if let Some(radio) = self.radio.take() {
            let stopped = radio.running.stop(RADIO_STOP);
            tracing::info!(?stopped, "the radio was given back");
        }
    }

    fn status(&self) -> Status {
        let window = self.window.as_ref();
        Status {
            report: self.report.clone(),
            phase: self.phase(),
            until: if self.phase() == Phase::Open {
                self.until
            } else {
                0
            },
            receiving: window.is_some_and(Window::receiving),
            wifi_cut: window.is_some_and(Window::wifi_cut)
                || self.outgoing.as_ref().is_some_and(|o| o.wifi_cut),
            sending: self.outgoing.is_some(),
        }
    }

    fn publish(&mut self, _now: Instant) {
        let status = self.status();
        if self.published.as_ref() != Some(&status) {
            self.sinks.status(&status);
            self.published = Some(status);
        }
    }

    /// The session ends: everything is given back.
    pub fn shutdown(&mut self) {
        if let Some(outgoing) = self.outgoing.take() {
            outgoing.stop();
        }
        self.stop_processes();
        self.sinks.release_sleep();
        self.window = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    /// What the controller did, in order.
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Did {
        Show(Show),
        Notify(Notice),
        WatchWifi,
        HoldSleep,
        ReleaseSleep,
        Doctor,
        Decode(u64),
        Sent(Ended),
    }

    #[derive(Default)]
    struct Recorder {
        did: Vec<Did>,
        statuses: Vec<Status>,
        /// The Android phones linked (lot AN-10), and what was handed to them.
        phones: Vec<owly_session::event::Device>,
        handed: Vec<(String, Vec<PathBuf>)>,
    }

    impl Sinks for Recorder {
        fn show(&mut self, show: Show) {
            self.did.push(Did::Show(show));
        }
        fn status(&mut self, status: &Status) {
            self.statuses.push(status.clone());
        }
        fn notify(&mut self, notice: Notice, _: &Path) {
            self.did.push(Did::Notify(notice));
        }
        fn watch_wifi(&mut self, _: Sender<Command>) {
            self.did.push(Did::WatchWifi);
        }
        fn hold_sleep(&mut self, _: &Sender<Command>) {
            self.did.push(Did::HoldSleep);
        }
        fn release_sleep(&mut self) {
            self.did.push(Did::ReleaseSleep);
        }
        fn doctor(&mut self, _: &Owly, _: Sender<Command>) {
            self.did.push(Did::Doctor);
        }
        fn decode(&mut self, id: u64, _: Vec<u8>) {
            self.did.push(Did::Decode(id));
        }
        fn sent(&mut self, ended: Ended) {
            self.did.push(Did::Sent(ended));
        }
        fn phones(&mut self) -> Vec<owly_session::event::Device> {
            self.phones.clone()
        }
        fn send_to_phone(&mut self, device: &str, files: &[PathBuf]) -> bool {
            self.handed.push((device.to_owned(), files.to_vec()));
            true
        }
    }

    /// The fake `owly` of owly-session's tests, in a folder of this test's own.
    struct Fake {
        dir: PathBuf,
        owly: Owly,
    }

    impl Fake {
        fn new() -> Fake {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "share-agent-fake-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a folder");
            let script = dir.join("owly");
            let fake = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../owly-session/tests/fixtures/fake-owly");
            fs::write(
                &script,
                format!(
                    "#!/bin/sh\nFAKE_OWLY_DIR='{}' exec '{}' \"$@\"\n",
                    dir.display(),
                    fake.display()
                ),
            )
            .expect("written");
            let mut permissions = fs::metadata(&script).expect("there").permissions();
            std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
            fs::set_permissions(&script, permissions).expect("executable");
            Fake {
                owly: Owly::new(&script),
                dir,
            }
        }

        fn write(&self, name: &str, text: &str) {
            fs::write(self.dir.join(name), format!("{text}\n")).expect("written");
        }

        fn log(&self) -> String {
            fs::read_to_string(self.dir.join("log")).unwrap_or_default()
        }

        fn controller(&self, mode: &str) -> Controller<Recorder> {
            let (commands, _) = mpsc::channel();
            let mut controller = Controller::new(
                self.owly.clone(),
                Recorder::default(),
                commands,
                self.dir.join("Downloads"),
                String::from("test"),
                true,
            );
            let json = format!(
                r#"{{"station":"wlan0","driver":"mt7921e","device":"14c3:7961","status":"tested","mode":"{mode}","channel":44,"hardware":true,"missing":[]}}"#
            );
            controller.command(Command::Doctor(Report::parse(&json)), Instant::now());
            controller
        }
    }

    /// Lot DK-05: AirDrop's files land on the desktop when `desktop.conf` says so, read as
    /// each window opens; in « Téléchargements » otherwise, or without the file.
    #[test]
    fn the_files_land_on_the_desktop_when_the_owner_chooses_it() {
        let fake = Fake::new();
        let settings = fake.dir.join("desktop.conf");
        let controller = fake.controller("managed").landing_on(Some(Desktop {
            folder: fake.dir.join("Bureau"),
            settings: settings.clone(),
        }));
        assert_eq!(controller.landing(), fake.dir.join("Downloads"));
        fs::write(&settings, "airdrop-on-desktop = on\n").expect("written");
        assert_eq!(controller.landing(), fake.dir.join("Bureau"));
        fs::write(&settings, "airdrop-on-desktop = off\n").expect("written");
        assert_eq!(controller.landing(), fake.dir.join("Downloads"));
    }

    /// Steps the controller until `done` says so, 10 s at most.
    fn until(controller: &mut Controller<Recorder>, done: impl Fn(&Controller<Recorder>) -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done(controller) {
            assert!(Instant::now() < limit, "{:?}", controller.sinks.did);
            controller.step(Instant::now());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn shown(controller: &Controller<Recorder>, wanted: &Show) -> bool {
        controller.sinks.did.contains(&Did::Show(wanted.clone()))
    }

    #[test]
    fn without_a_wifi_card_the_card_is_never_asked() {
        let fake = Fake::new();
        let (commands, _) = mpsc::channel();
        let mut controller = Controller::new(
            fake.owly.clone(),
            Recorder::default(),
            commands,
            fake.dir.clone(),
            String::new(),
            false,
        );
        controller.refresh(Instant::now());
        assert!(!controller.sinks.did.contains(&Did::Doctor));
        let status = controller.status();
        assert_eq!((status.state(), status.card()), ("unavailable", "no-card"));
        // Nothing opens.
        controller.command(Command::Receive, Instant::now());
        assert_eq!(controller.phase(), Phase::Closed);
    }

    #[test]
    fn a_request_is_shown_answered_and_its_files_announced() {
        let fake = Fake::new();
        fake.write(
            "receive.jsonl",
            &[
                r#"{"event":"request","id":7,"sender":"iPhone","items":["photo.jpg"],"timeout":15}"#,
                "answer",
                r#"{"event":"received","id":7,"paths":["/x/photo.jpg"]}"#,
            ]
            .join("\n"),
        );
        let mut controller = fake.controller("exclusive");
        assert_eq!(controller.status().state(), "closed");
        controller.command(Command::Receive, Instant::now());
        // A mode that cuts the Wi-Fi asks first: nothing runs yet.
        assert!(shown(&controller, &Show::Confirm { minutes: 1 }));
        assert!(controller.radio.is_none());
        controller.command(Command::Confirm(true), Instant::now());
        assert!(controller.sinks.did.contains(&Did::HoldSleep));
        until(&mut controller, |c| c.phase() == Phase::Open);
        assert!(controller.status().until > 0);
        assert!(controller.status().wifi_cut);
        until(&mut controller, |c| {
            c.sinks
                .did
                .iter()
                .any(|did| matches!(did, Did::Show(Show::Request(r)) if r.id == 7))
        });
        assert!(shown(&controller, &Show::Preview(7, None)));
        controller.command(
            Command::Answer {
                id: 7,
                accept: true,
            },
            Instant::now(),
        );
        assert!(shown(&controller, &Show::CloseRequest(7)));
        until(&mut controller, |c| {
            c.sinks
                .did
                .iter()
                .any(|did| matches!(did, Did::Notify(Notice::Received(_))))
        });
        assert!(fake.log().contains(r#"answer {"id":7,"accept":true}"#));
        // Stopped: the receiver, then the radio, and the Wi-Fi is followed.
        controller.command(Command::Stop, Instant::now());
        assert_eq!(controller.phase(), Phase::Restoring);
        assert!(controller.radio.is_none() && controller.receiver.is_none());
        assert!(fake.log().contains("restored"), "{}", fake.log());
        let did = &controller.sinks.did;
        let released = did.iter().position(|d| *d == Did::ReleaseSleep);
        let watched = did.iter().position(|d| *d == Did::WatchWifi);
        assert!(released.is_some() && watched.is_some(), "{did:?}");
        controller.command(Command::WifiBack(true), Instant::now());
        assert!(
            controller
                .sinks
                .did
                .contains(&Did::Notify(Notice::WifiBack(true)))
        );
        assert_eq!(controller.status().state(), "closed");
    }

    #[test]
    fn a_mode_that_keeps_the_wifi_opens_at_once_and_a_preview_is_decoded() {
        let fake = Fake::new();
        fake.write(
            "receive.jsonl",
            r#"{"event":"request","id":3,"sender":"iPad","items":["a.png"],"timeout":15,"icon":"iVBORw0KGgo="}"#,
        );
        let mut controller = fake.controller("shared");
        controller.command(Command::Receive, Instant::now());
        assert!(
            !controller
                .sinks
                .did
                .iter()
                .any(|did| matches!(did, Did::Show(Show::Confirm { .. })))
        );
        until(&mut controller, |c| c.sinks.did.contains(&Did::Decode(3)));
        assert!(!controller.status().wifi_cut);
        // Refused by the sheet.
        controller.command(
            Command::Answer {
                id: 3,
                accept: false,
            },
            Instant::now(),
        );
        controller.command(Command::Stop, Instant::now());
        // The Wi-Fi was kept: nothing to follow.
        assert_eq!(controller.phase(), Phase::Closed);
        assert!(!controller.sinks.did.contains(&Did::WatchWifi));
    }

    #[test]
    fn a_radio_that_is_not_ready_in_time_gives_up_and_says_so() {
        let fake = Fake::new();
        fake.write("radio.late", "");
        let mut controller = fake.controller("shared");
        controller.command(Command::Receive, Instant::now());
        assert_eq!(controller.phase(), Phase::Starting);
        // Its time passed.
        controller.step(Instant::now() + RADIO_READY);
        assert!(
            controller
                .sinks
                .did
                .contains(&Did::Notify(Notice::NotStarted))
        );
        assert!(controller.radio.is_none());
        assert_eq!(controller.phase(), Phase::Closed);
    }

    #[test]
    fn the_sleep_and_the_end_of_the_session_give_the_radio_back() {
        let fake = Fake::new();
        let mut controller = fake.controller("shared");
        controller.command(Command::Receive, Instant::now());
        until(&mut controller, |c| c.phase() == Phase::Open);
        controller.command(Command::Sleep, Instant::now());
        assert!(controller.radio.is_none());
        assert!(fake.log().contains("restored"));

        let fake = Fake::new();
        let mut controller = fake.controller("shared");
        controller.command(Command::Receive, Instant::now());
        until(&mut controller, |c| {
            c.radio.as_ref().is_some_and(|r| r.ready)
        });
        controller.shutdown();
        assert!(controller.radio.is_none());
        assert!(fake.log().contains("restored"));
    }

    #[test]
    fn files_are_sent_to_the_device_picked_and_the_radio_given_back() {
        let fake = Fake::new();
        fake.write(
            "browse.jsonl",
            r#"{"event":"receiver","id":"abc","name":"Jane's iPhone","address":"fe80::1"}"#,
        );
        fake.write(
            "send.err",
            "accepted\\r100 / 200 bytes\\r200 / 200 bytes\\n",
        );
        fake.write("send.out", "delivered");
        let file = fake.dir.join("photo.jpg");
        fs::write(&file, b"x").expect("written");
        let mut controller = fake.controller("exclusive");
        // Relative paths and missing files are left out; nothing left, nothing starts.
        controller.command(
            Command::Send(vec![PathBuf::from("photo.jpg"), fake.dir.join("missing")]),
            Instant::now(),
        );
        assert!(controller.outgoing.is_none());
        controller.command(Command::Send(vec![file.clone()]), Instant::now());
        assert_eq!(controller.status().state(), "sending");
        assert!(controller.status().wifi_cut);
        // Nothing else takes the radio meanwhile.
        controller.command(Command::Receive, Instant::now());
        assert_eq!(controller.phase(), Phase::Closed);
        let found = |c: &Controller<Recorder>| {
            c.sinks.did.iter().any(|did| {
                matches!(did, Did::Show(Show::Send(outgoing::Shown::Picker { devices, .. }))
                    if devices.iter().any(|d| d.id == "abc"))
            })
        };
        until(&mut controller, found);
        controller.command(Command::Pick(String::from("abc")), Instant::now());
        until(&mut controller, |c| c.outgoing.is_none());
        assert!(
            controller
                .sinks
                .did
                .contains(&Did::Sent(Ended::Delivered(String::from("Jane's iPhone"))))
        );
        assert!(controller.sinks.did.contains(&Did::Show(Show::CloseSend)));
        assert!(controller.sinks.did.contains(&Did::WatchWifi));
        assert!(
            fake.log().contains("send --seconds 30 --to=abc --"),
            "{}",
            fake.log()
        );
        assert!(fake.log().contains("restored"));
        // The Wi-Fi's return is told after a sending too.
        controller.command(Command::WifiBack(true), Instant::now());
        assert!(
            controller
                .sinks
                .did
                .contains(&Did::Notify(Notice::WifiBack(true)))
        );
    }

    #[test]
    fn a_sending_cancelled_gives_the_radio_back() {
        let fake = Fake::new();
        fake.write("browse.jsonl", "");
        let file = fake.dir.join("a.txt");
        fs::write(&file, b"x").expect("written");
        let mut controller = fake.controller("shared");
        controller.command(Command::Send(vec![file]), Instant::now());
        until(&mut controller, |c| c.sinks.did.contains(&Did::HoldSleep));
        controller.command(Command::CancelSend, Instant::now());
        assert!(controller.outgoing.is_none());
        assert!(controller.sinks.did.contains(&Did::Sent(Ended::Cancelled)));
        assert!(controller.sinks.did.contains(&Did::ReleaseSleep));
        assert!(
            !controller.sinks.did.contains(&Did::WatchWifi),
            "the Wi-Fi was kept"
        );
        assert_eq!(controller.status().state(), "closed");
    }

    fn phone() -> owly_session::event::Device {
        owly_session::event::Device {
            id: String::from("4f3a9c1e2b7d4e8f9a0b1c2d3e4f5a6b"),
            name: String::from("Galaxy S24"),
        }
    }

    fn last_picker(c: &Controller<Recorder>) -> Option<outgoing::Shown> {
        c.sinks.did.iter().rev().find_map(|did| match did {
            Did::Show(Show::Send(shown @ outgoing::Shown::Picker { .. })) => Some(shown.clone()),
            _ => None,
        })
    }

    /// Lot AN-10: with a card that cuts the Wi-Fi, a linked Android phone is offered alone, the
    /// radio not taken; picked, the files go to its service, nothing cut, nothing more said.
    #[test]
    fn a_linked_phone_is_offered_first_and_the_wifi_it_needs_is_kept() {
        let fake = Fake::new();
        fake.write("browse.jsonl", "");
        let file = fake.dir.join("photo.jpg");
        fs::write(&file, b"x").expect("written");
        let mut controller = fake.controller("exclusive");
        controller.sinks.phones = vec![phone()];
        controller.command(Command::Send(vec![file.clone()]), Instant::now());
        let Some(outgoing::Shown::Picker {
            phones,
            apple,
            searching,
            wifi_cut,
            ..
        }) = last_picker(&controller)
        else {
            panic!("no picker: {:?}", controller.sinks.did);
        };
        assert_eq!(phones, [phone()]);
        assert_eq!(apple, outgoing::Apple::Waiting);
        assert!(!searching && !wifi_cut);
        assert!(!fake.log().contains("radio"), "{}", fake.log());
        controller.command(
            Command::Pick(format!("{}{}", outgoing::PHONE, phone().id)),
            Instant::now(),
        );
        assert!(controller.outgoing.is_none());
        assert_eq!(controller.sinks.handed, [(phone().id, vec![file])]);
        assert!(controller.sinks.did.contains(&Did::Sent(Ended::Handed)));
        assert!(controller.sinks.did.contains(&Did::Show(Show::CloseSend)));
        assert!(!controller.sinks.did.contains(&Did::WatchWifi));
    }

    /// Lot AN-10: « Chercher les appareils Apple » takes the radio, the Wi-Fi cut as before.
    #[test]
    fn apple_devices_are_looked_for_when_asked() {
        let fake = Fake::new();
        fake.write(
            "browse.jsonl",
            r#"{"event":"receiver","id":"abc","name":"Jane's iPhone","address":"fe80::1"}"#,
        );
        let file = fake.dir.join("a.txt");
        fs::write(&file, b"x").expect("written");
        let mut controller = fake.controller("exclusive");
        controller.sinks.phones = vec![phone()];
        controller.command(Command::Send(vec![file]), Instant::now());
        controller.command(Command::SearchAgain, Instant::now());
        let found = |c: &Controller<Recorder>| {
            matches!(last_picker(c), Some(outgoing::Shown::Picker { devices, phones, apple: outgoing::Apple::Looked, .. })
                if devices.iter().any(|d| d.id == "abc") && phones.len() == 1)
        };
        until(&mut controller, found);
        assert!(controller.status().wifi_cut);
        controller.command(Command::CancelSend, Instant::now());
        assert!(controller.sinks.did.contains(&Did::WatchWifi));
    }

    /// Lot AN-10: without a card that can, a linked phone still gets files; without either,
    /// nothing starts.
    #[test]
    fn a_phone_alone_is_enough_to_send() {
        let fake = Fake::new();
        let file = fake.dir.join("a.txt");
        fs::write(&file, b"x").expect("written");
        let (commands, _) = mpsc::channel();
        let mut controller = Controller::new(
            fake.owly.clone(),
            Recorder::default(),
            commands,
            fake.dir.join("Downloads"),
            String::from("test"),
            true,
        );
        controller.command(Command::Send(vec![file.clone()]), Instant::now());
        assert!(controller.outgoing.is_none(), "no card, no phone");
        controller.sinks.phones = vec![phone()];
        controller.command(Command::Send(vec![file]), Instant::now());
        assert!(matches!(
            last_picker(&controller),
            Some(outgoing::Shown::Picker {
                apple: outgoing::Apple::None,
                searching: false,
                ..
            })
        ));
        controller.command(Command::CancelSend, Instant::now());
        assert!(controller.outgoing.is_none());
    }

    #[test]
    fn the_card_is_not_asked_again_too_soon_nor_during_a_window() {
        let fake = Fake::new();
        let mut controller = fake.controller("shared");
        let t0 = Instant::now();
        controller.refresh(t0);
        controller.refresh(t0 + Duration::from_secs(1));
        let asked =
            |c: &Controller<Recorder>| c.sinks.did.iter().filter(|d| **d == Did::Doctor).count();
        assert_eq!(asked(&controller), 1);
        controller.command(Command::Receive, t0);
        controller.refresh(t0 + DOCTOR_AGAIN * 2);
        assert_eq!(asked(&controller), 1, "not while a window is under way");
        controller.shutdown();
    }
}
