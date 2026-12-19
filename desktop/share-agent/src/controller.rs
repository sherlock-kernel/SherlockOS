//! The agent's own thread: it holds the receiving window (`owly_session::Window`), runs the
//! `owly` processes it asks for, gives them their time limits, and tells the interface, the bus,
//! the notifications and the system what to do. Nothing here draws or speaks D-Bus itself: the
//! `Sinks` do, so that the tests drive it with a fake `owly` and a recorder.
//!
//! The same window receives from Android devices through Quick Share (ADR 0079, lot AN-13,
//! `nearby`): opened with AirDrop's when the card keeps the Wi-Fi, alone without a card that
//! can, and, when AirDrop's mode would cut the Wi-Fi Quick Share needs, after a sheet that asks
//! which devices to receive from.

use std::collections::{HashMap, VecDeque};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use owly_session::card::{Availability, Report, Unable};
use owly_session::event::{Event, Request};
use owly_session::process::{Item, Owly, Running};
use owly_session::window::{CONFIRM_WAIT, Input, Notice, Output, Phase, Window};
use quick_share::{Answer, Endpoint};

use crate::nearby::{self, Beacons, Heard, Nearby};
use crate::nearby_send;
use crate::notice::Said;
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
    Answer {
        id: u64,
        accept: bool,
    },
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
    /// The answer of the sheet that asks which devices to receive from (lot AN-13).
    Choose(Choice),
    /// A Quick Share connection said something (lot AN-13).
    Nearby(Heard),
    /// The answer of a Quick Share request's sheet.
    NearbyAnswer {
        id: u64,
        accept: bool,
    },
    /// A Quick Share device found on the network while the picker looks (lot AN-14), or gone.
    Found(nearby_send::Found),
    Lost(String),
    /// What the Quick Share sending said.
    NearbySent(nearby_send::Heard),
    /// Back from the QR code to the list (lot AN-15).
    HideCode,
    /// The session ends.
    Quit,
}

/// Which devices to receive from, when AirDrop's mode would cut the Wi-Fi Quick Share needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Quick Share: the Wi-Fi kept.
    Android,
    /// AirDrop: the Wi-Fi cut for its window.
    Apple,
    Cancel,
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
    /// Which devices to receive from, AirDrop's window lasting `minutes` (lot AN-13).
    Choose {
        minutes: u64,
    },
    CloseChoose,
    /// A Quick Share request with its four digits; its end.
    NearbyRequest(nearby::Request),
    CloseNearby(u64),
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
    /// Quick Share receives (lot AN-13): the feature is offered without a card that can.
    pub quick_share: bool,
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
            quick_share: false,
        }
    }

    /// Whether receiving is offered: Quick Share, or a card that can. The desktop shows
    /// nothing of it otherwise.
    pub fn available(&self) -> bool {
        self.quick_share || self.apple()
    }

    /// Whether the card can do AirDrop: what Evidence's « Envoyer à un appareil… » and Control
    /// Room's « Appareils Apple » follow (the marker).
    pub fn apple(&self) -> bool {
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
    /// The listener of a Quick Share window (lot AN-13).
    fn nearby_listener(&mut self) -> std::io::Result<TcpListener>;
    /// Announces the window of `endpoint` on `port` (mDNS, BLE), off this thread, each beacon
    /// put in `beacons`.
    fn announce(&mut self, endpoint: &Endpoint, port: u16, beacons: Beacons);
    /// The bytes free in `folder`.
    fn free_space(&mut self, folder: &Path) -> Option<u64>;
    /// A notification of its own (a text received, no room).
    fn say(&mut self, said: Said);
    /// Looks for Quick Share devices (lot AN-14), off this thread: what is found goes to
    /// `commands`, the beacons that look and announce in `beacons`; `own` is this computer's
    /// receiving window, left out.
    fn look_nearby(&mut self, own: Option<String>, beacons: Beacons, commands: Sender<Command>);
    /// Sends `files` to a Quick Share device at `address` as `own`.
    fn send_nearby(
        &mut self,
        address: std::net::SocketAddr,
        own: Endpoint,
        files: Vec<PathBuf>,
        code: Option<quick_share::QrKey>,
        commands: Sender<Command>,
    ) -> std::io::Result<nearby_send::Sending>;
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
    /// Whether Quick Share receives (lot AN-13).
    quick_share: bool,
    /// The Quick Share window, and its end in seconds since the epoch.
    nearby: Option<Nearby>,
    nearby_until: u64,
    /// Since when the sheet asks which devices to receive from.
    choosing: Option<Instant>,
    /// AirDrop was chosen on that sheet: its own sheet is not shown again.
    chosen: bool,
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
            quick_share: true,
            nearby: None,
            nearby_until: 0,
            choosing: None,
            chosen: false,
        }
    }

    /// Whether Quick Share receives too (on in the session).
    pub fn with_quick_share(mut self, on: bool) -> Self {
        self.quick_share = on;
        self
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
                if self.phase() != Phase::Closed
                    || self.outgoing.is_some()
                    || self.nearby.is_some()
                    || self.choosing.is_some()
                {
                    return;
                }
                match mode {
                    // One card cannot do both: which devices, asked (lot AN-13).
                    Some(mode) if !mode.keeps_wifi() && self.quick_share => {
                        self.choosing = Some(now);
                        let minutes = mode.policy().window.as_secs().div_ceil(60);
                        self.sinks.show(Show::Choose { minutes });
                        self.publish(now);
                        return;
                    }
                    Some(mode) => {
                        if self.quick_share {
                            self.open_nearby(now);
                        }
                        self.open_window(mode, now)
                    }
                    None if self.quick_share => {
                        self.open_nearby(now);
                        self.publish(now);
                        return;
                    }
                    None => return,
                }
            }
            Command::Choose(choice) => {
                if self.choosing.take().is_none() {
                    return;
                }
                self.sinks.show(Show::CloseChoose);
                tracing::info!(?choice, "receiving: chosen");
                let mode = self.report.as_ref().and_then(Report::mode);
                match (choice, mode) {
                    (Choice::Android, _) => self.open_nearby(now),
                    (Choice::Apple, Some(mode)) => {
                        // Chosen knowing the Wi-Fi is cut: AirDrop's sheet is not asked again.
                        self.chosen = true;
                        let open = self.open_window(mode, now);
                        self.pending.push_back(open);
                        self.pending.push_back(Input::Confirm(true));
                        self.drain(now);
                    }
                    _ => {}
                }
                self.publish(now);
                return;
            }
            Command::Nearby(heard) => {
                self.heard(heard);
                self.publish(now);
                return;
            }
            Command::NearbyAnswer { id, accept } => {
                if let Some(nearby) = &mut self.nearby
                    && nearby.asked(id)
                {
                    tracing::info!(id, accept, "Quick Share: answered");
                    nearby.answer(
                        id,
                        if accept {
                            Answer::Accept
                        } else {
                            Answer::Reject
                        },
                    );
                }
                self.publish(now);
                return;
            }
            Command::Stop if self.outgoing.is_some() => {
                self.end_send(Ended::Cancelled, now);
                return;
            }
            Command::Stop => {
                if self.choosing.take().is_some() {
                    self.sinks.show(Show::CloseChoose);
                    self.publish(now);
                    return;
                }
                let receiving = self.nearby.as_ref().is_some_and(Nearby::receiving)
                    || self.window.as_ref().is_some_and(Window::receiving);
                if receiving {
                    self.sinks.show(Show::AskStop);
                    return;
                }
                self.stop_nearby();
                Input::Stop { confirmed: true }
            }
            Command::StopConfirmed => {
                self.stop_nearby();
                Input::Stop { confirmed: true }
            }
            Command::Confirm(yes) => Input::Confirm(yes),
            Command::Answer { id, accept } => Input::Answer { id, accept },
            Command::Sleep => {
                if self.outgoing.is_some() {
                    self.end_send(Ended::Cancelled, now);
                }
                self.stop_nearby();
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
            Command::Pick(id) if id.starts_with(nearby_send::PREFIX) => {
                self.pick_nearby(&id, now);
                return;
            }
            // « Afficher un code QR » (lot AN-15): the phone that scans it receives.
            Command::Pick(id) if id == nearby_send::CODE => {
                if let Some(outgoing) = &mut self.outgoing
                    && outgoing.show_code()
                {
                    let beacons = outgoing.look_nearby(now);
                    let own = self.own_service();
                    self.sinks.look_nearby(own, beacons, self.commands.clone());
                }
                self.show_send();
                return;
            }
            Command::HideCode => {
                if let Some(outgoing) = &mut self.outgoing {
                    outgoing.hide_code();
                }
                self.show_send();
                return;
            }
            Command::Found(found) => {
                let scanned = self.outgoing.as_mut().and_then(|o| o.found(found));
                match scanned {
                    Some(found) => {
                        tracing::info!(name = found.name, "Quick Share: the QR code scanned");
                        let code = self.outgoing.as_mut().and_then(Outgoing::take_code);
                        self.send_nearby_to(found, code, now);
                    }
                    None => self.show_send(),
                }
                return;
            }
            Command::Lost(id) => {
                if let Some(outgoing) = &mut self.outgoing {
                    outgoing.lost(&id);
                }
                self.show_send();
                return;
            }
            Command::NearbySent(heard) => {
                let ended = self.outgoing.as_mut().and_then(|o| o.heard(heard));
                match ended {
                    Some(ended) => self.end_send(ended, now),
                    None => self.show_send(),
                }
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
                if let Some(outgoing) = &mut self.outgoing
                    && outgoing.quick_ended()
                {
                    let beacons = outgoing.look_nearby(now);
                    let own = self.own_service();
                    self.sinks.look_nearby(own, beacons, self.commands.clone());
                }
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
        let quick = self.quick_share;
        if mode.is_none() && phones.is_empty() && !quick {
            tracing::info!("a sending asked with no card that can and no phone linked");
            return;
        }
        let cuts = mode.is_some_and(|mode| !mode.keeps_wifi());
        // The radio waits when it would cut the Wi-Fi the phones and Quick Share need.
        let look_now = mode.is_some() && !(cuts && (!phones.is_empty() || quick));
        self.sinks.hold_sleep(&self.commands);
        let owly = look_now.then_some(&self.owly);
        match Outgoing::start(owly, files, cuts, phones, now) {
            Ok(mut outgoing) => {
                if mode.is_some() && !look_now {
                    outgoing.wait_for_apple();
                }
                if quick {
                    let beacons = outgoing.look_nearby(now);
                    let own = self.own_service();
                    self.sinks.look_nearby(own, beacons, self.commands.clone());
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

    /// This computer's Quick Share service while its receiving window is open: not listed.
    fn own_service(&self) -> Option<String> {
        self.nearby.as_ref().map(|nearby| {
            format!(
                "{}.{}",
                nearby.endpoint.service_name(),
                quick_share::endpoint::SERVICE_TYPE
            )
        })
    }

    /// The Quick Share device `id` was picked: the files go (lot AN-14).
    fn pick_nearby(&mut self, id: &str, now: Instant) {
        let Some(outgoing) = &self.outgoing else {
            return;
        };
        let Some(found) = outgoing.nearby(id) else {
            return;
        };
        self.send_nearby_to(found, None, now);
    }

    /// The files go to `found`, signed with the QR code it scanned if it did.
    fn send_nearby_to(
        &mut self,
        found: nearby_send::Found,
        code: Option<quick_share::QrKey>,
        now: Instant,
    ) {
        let Some(outgoing) = &self.outgoing else {
            return;
        };
        let files = outgoing.files().to_vec();
        let own = Endpoint::new(&self.name, quick_share::Kind::Laptop);
        tracing::info!(name = found.name, "Quick Share: sending");
        match self
            .sinks
            .send_nearby(found.address, own, files, code, self.commands.clone())
        {
            Ok(sending) => {
                if let Some(outgoing) = &mut self.outgoing {
                    outgoing.sending_nearby(sending, &found);
                }
                self.show_send();
            }
            Err(error) => {
                tracing::warn!(%error, "Quick Share: the sending did not start");
                self.end_send(Ended::Failed, now);
            }
        }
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
        if self
            .choosing
            .is_some_and(|since| now.saturating_duration_since(since) >= CONFIRM_WAIT)
        {
            self.choosing = None;
            self.sinks.show(Show::CloseChoose);
        }
        if let Some(nearby) = &mut self.nearby {
            for id in nearby.tick(now) {
                self.sinks.show(Show::CloseNearby(id));
            }
            if !nearby.busy() {
                self.nearby = None;
            }
        }
        self.drain(now);
    }

    /// Opens AirDrop's window: what to hand it.
    fn open_window(&mut self, mode: owly_session::card::Mode, now: Instant) -> Input {
        tracing::info!(?mode, "receiving: opened");
        self.times = Times {
            opened: Some(now),
            ..Times::default()
        };
        self.window = Some(Window::new(mode, now));
        Input::Open
    }

    /// Opens Quick Share's window (lot AN-13): the listener, its announcement.
    fn open_nearby(&mut self, now: Instant) {
        let folder = self.landing();
        let listener = std::fs::create_dir_all(&folder).and_then(|()| self.sinks.nearby_listener());
        let endpoint = Endpoint::new(&self.name, quick_share::Kind::Laptop);
        let opened = listener.and_then(|listener| {
            Nearby::open(listener, endpoint, folder, self.commands.clone(), now)
        });
        match opened {
            Ok(nearby) => {
                self.sinks
                    .announce(&nearby.endpoint, nearby.port, nearby.beacons());
                let epoch = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                self.nearby_until = (epoch + nearby::WINDOW).as_secs();
                self.nearby = Some(nearby);
            }
            Err(error) => {
                tracing::warn!(%error, "Quick Share: no listener");
                self.sinks.notify(Notice::NotStarted, &self.receiving);
            }
        }
    }

    /// Stops Quick Share's window and what is under way, said when files were coming.
    fn stop_nearby(&mut self) {
        let Some(mut nearby) = self.nearby.take() else {
            return;
        };
        let receiving = nearby.receiving();
        for id in nearby.stop() {
            self.sinks.show(Show::CloseNearby(id));
        }
        if receiving {
            self.sinks.notify(Notice::Interrupted, &nearby.folder);
        }
        tracing::info!("Quick Share: stopped");
    }

    /// What a Quick Share connection said.
    fn heard(&mut self, heard: Heard) {
        let Some(nearby) = &mut self.nearby else {
            return;
        };
        match heard {
            Heard::Offered { id, offer } => {
                if !nearby.offered(id) {
                    return;
                }
                let size = offer.size();
                let folder = nearby.folder.clone();
                if self
                    .sinks
                    .free_space(&folder)
                    .is_some_and(|free| size > free)
                {
                    tracing::info!(id, size, "Quick Share: not enough room");
                    if let Some(nearby) = &mut self.nearby {
                        nearby.answer(id, Answer::NoRoom);
                    }
                    self.sinks.say(crate::notice::no_room());
                    return;
                }
                let request = nearby::Request::of(id, &offer);
                tracing::info!(
                    id,
                    items = request.count,
                    bytes = size,
                    "Quick Share: a request, its sheet shown"
                );
                self.sinks.show(Show::NearbyRequest(request));
            }
            Heard::Progress { id, done, total } => {
                tracing::debug!(id, done, total, "Quick Share: progress");
            }
            Heard::Ended { id, outcome } => {
                if nearby.asked(id) {
                    self.sinks.show(Show::CloseNearby(id));
                }
                let accepted = nearby.ended(id);
                let folder = nearby.folder.clone();
                if !nearby.busy() {
                    self.nearby = None;
                }
                tracing::info!(id, ?outcome, "Quick Share: over");
                match outcome {
                    nearby::Outcome::Received(received) => {
                        if !received.files.is_empty() {
                            self.sinks.notify(Notice::Received(received.files), &folder);
                        }
                        let (links, texts): (Vec<_>, Vec<_>) = received
                            .texts
                            .into_iter()
                            .partition(|(kind, _)| *kind == quick_share::receive::TextKind::Link);
                        if !links.is_empty() {
                            let links = links.into_iter().map(|(_, link)| link).collect();
                            self.sinks.notify(Notice::Links(links), &folder);
                        }
                        for (_, text) in texts {
                            self.sinks.say(crate::notice::text(&text));
                        }
                    }
                    nearby::Outcome::NoRoom => self.sinks.say(crate::notice::no_room()),
                    nearby::Outcome::PeerCancelled | nearby::Outcome::Failed if accepted => {
                        self.sinks.notify(Notice::Failed, &folder);
                    }
                    _ => {}
                }
            }
        }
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
            Output::AskConfirm if self.chosen => {}
            Output::CloseConfirm if self.chosen => self.chosen = false,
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
        let owly = self.phase();
        let nearby = self.nearby.as_ref();
        let listening = nearby.is_some_and(Nearby::listening);
        // Both windows as one: open while either listens.
        let phase = match (owly, nearby) {
            _ if self.choosing.is_some() => Phase::Asking,
            (Phase::Closed, Some(_)) if listening => Phase::Open,
            (Phase::Closed, Some(_)) => Phase::Finishing,
            (Phase::Finishing, Some(_)) if listening => Phase::Open,
            (phase, _) => phase,
        };
        let until = match phase {
            Phase::Open => {
                let owly = if owly == Phase::Open { self.until } else { 0 };
                let nearby = if listening { self.nearby_until } else { 0 };
                owly.max(nearby)
            }
            _ => 0,
        };
        Status {
            report: self.report.clone(),
            phase,
            until,
            receiving: window.is_some_and(Window::receiving)
                || nearby.is_some_and(Nearby::receiving),
            wifi_cut: window.is_some_and(Window::wifi_cut)
                || self.outgoing.as_ref().is_some_and(|o| o.wifi_cut),
            sending: self.outgoing.is_some(),
            quick_share: self.quick_share,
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
        if let Some(mut nearby) = self.nearby.take() {
            let _ = nearby.stop();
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
    use std::sync::Arc;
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
        Announced(u16),
        Said(String),
        /// Quick Share devices looked for (lot AN-14), this computer's window left out.
        Looked(Option<String>),
    }

    #[derive(Default)]
    struct Recorder {
        did: Vec<Did>,
        statuses: Vec<Status>,
        /// The Android phones linked (lot AN-10), and what was handed to them.
        phones: Vec<owly_session::event::Device>,
        handed: Vec<(String, Vec<PathBuf>)>,
        /// The beacons of Quick Share's windows stopped (lot AN-13), the room on the disk.
        beacons_stopped: Arc<AtomicUsize>,
        free: Option<u64>,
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
        fn nearby_listener(&mut self) -> std::io::Result<TcpListener> {
            TcpListener::bind(("127.0.0.1", 0))
        }
        fn announce(&mut self, _: &Endpoint, port: u16, beacons: Beacons) {
            self.did.push(Did::Announced(port));
            beacons.add(Box::new(Beacon(self.beacons_stopped.clone())));
        }
        fn free_space(&mut self, _: &Path) -> Option<u64> {
            self.free
        }
        fn say(&mut self, said: Said) {
            self.did.push(Did::Said(said.summary));
        }
        fn look_nearby(&mut self, own: Option<String>, beacons: Beacons, _: Sender<Command>) {
            self.did.push(Did::Looked(own));
            beacons.add(Box::new(Beacon(self.beacons_stopped.clone())));
        }
        fn send_nearby(
            &mut self,
            address: std::net::SocketAddr,
            own: Endpoint,
            files: Vec<PathBuf>,
            code: Option<quick_share::QrKey>,
            commands: Sender<Command>,
        ) -> std::io::Result<nearby_send::Sending> {
            nearby_send::Sending::start(address, own, files, code, commands)
        }
    }

    /// A beacon that counts its stops.
    struct Beacon(Arc<AtomicUsize>);

    impl nearby::Beacon for Beacon {
        fn stop(self: Box<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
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
            )
            .with_quick_share(false);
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
        )
        .with_quick_share(false);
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
        )
        .with_quick_share(false);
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

    /// A controller whose commands are kept, for Quick Share's threads to reach it (lot AN-13);
    /// `mode` the card's, or none.
    fn nearby_controller(
        fake: &Fake,
        mode: Option<&str>,
    ) -> (Controller<Recorder>, mpsc::Receiver<Command>) {
        let (commands, heard) = mpsc::channel();
        let mut controller = Controller::new(
            fake.owly.clone(),
            Recorder::default(),
            commands,
            fake.dir.join("Downloads"),
            String::from("Bureau de Camille"),
            mode.is_some(),
        );
        match mode {
            Some(mode) => {
                let json = format!(
                    r#"{{"station":"wlan0","driver":"mt7921e","device":"14c3:7961","status":"tested","mode":"{mode}","channel":44,"hardware":true,"missing":[]}}"#
                );
                controller.command(Command::Doctor(Report::parse(&json)), Instant::now());
            }
            None => controller.refresh(Instant::now()),
        }
        (controller, heard)
    }

    /// Hands what Quick Share's threads said to the controller until `done`, 10 s at most.
    fn pump(
        controller: &mut Controller<Recorder>,
        heard: &mpsc::Receiver<Command>,
        done: impl Fn(&Controller<Recorder>) -> bool,
    ) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done(controller) {
            assert!(Instant::now() < limit, "{:?}", controller.sinks.did);
            while let Ok(command) = heard.try_recv() {
                controller.command(command, Instant::now());
            }
            controller.step(Instant::now());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn port(controller: &Controller<Recorder>) -> u16 {
        controller
            .sinks
            .did
            .iter()
            .find_map(|did| match did {
                Did::Announced(port) => Some(*port),
                _ => None,
            })
            .expect("announced")
    }

    fn request(controller: &Controller<Recorder>) -> Option<nearby::Request> {
        controller.sinks.did.iter().rev().find_map(|did| match did {
            Did::Show(Show::NearbyRequest(request)) => Some(request.clone()),
            _ => None,
        })
    }

    /// A fake Android phone sending through Quick Share on the loopback: what it saw.
    #[derive(Default)]
    struct Phone {
        pin: String,
        accepted: bool,
    }

    impl quick_share::send::Host for Phone {
        fn pin(&mut self, pin: &str) {
            self.pin = pin.to_owned();
        }
        fn accepted(&mut self) {
            self.accepted = true;
        }
        fn progress(&mut self, _: u64, _: u64) {}
        fn cancelled(&mut self) -> bool {
            false
        }
    }

    type Sending = std::thread::JoinHandle<(Result<(), quick_share::Error>, Phone)>;

    /// The phone sends `files` to the window's port, on a thread.
    fn phone_sends(port: u16, files: Vec<PathBuf>) -> Sending {
        std::thread::spawn(move || {
            let mut phone = Phone::default();
            let own = Endpoint::new("Galaxy S24", quick_share::Kind::Phone);
            let result = quick_share::send(
                std::net::SocketAddr::from(([127, 0, 0, 1], port)),
                &own,
                &files,
                Duration::from_secs(10),
                &mut phone,
            );
            (result, phone)
        })
    }

    /// Lot AN-13: without a card that can, Quick Share receives alone. The window is announced,
    /// open for ten minutes; a phone's request shows its name, its files and the four digits
    /// both screens show; accepted, the file lands whole in « Téléchargements » and is said;
    /// stopped, the announcement stops.
    #[test]
    fn without_a_card_an_android_phone_sends_through_quick_share() {
        let fake = Fake::new();
        let (mut controller, heard) = nearby_controller(&fake, None);
        assert!(controller.status().available() && !controller.status().apple());
        assert_eq!(controller.status().card(), "no-card");
        controller.command(Command::Receive, Instant::now());
        assert_eq!(controller.status().state(), "open");
        assert!(controller.status().until > 0);
        assert!(!controller.status().wifi_cut);
        assert!(!fake.log().contains("radio"), "no radio: {}", fake.log());
        let photo = fake.dir.join("photo.jpg");
        let bytes: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(&photo, &bytes).expect("written");
        let sending = phone_sends(port(&controller), vec![photo]);
        pump(&mut controller, &heard, |c| request(c).is_some());
        let shown = request(&controller).expect("a request");
        assert_eq!(shown.sender, "Galaxy S24");
        assert_eq!(shown.items, ["photo.jpg"]);
        assert_eq!(shown.pin.len(), 4);
        controller.command(
            Command::NearbyAnswer {
                id: shown.id,
                accept: true,
            },
            Instant::now(),
        );
        pump(&mut controller, &heard, |c| {
            c.sinks
                .did
                .iter()
                .any(|did| matches!(did, Did::Notify(Notice::Received(_))))
        });
        let (result, phone) = sending.join().expect("the phone");
        assert!(result.is_ok(), "{result:?}");
        assert!(phone.accepted);
        assert_eq!(phone.pin, shown.pin, "the same four digits on both sides");
        let landed = fake.dir.join("Downloads").join("photo.jpg");
        assert_eq!(fs::read(&landed).expect("received"), bytes);
        assert_eq!(controller.status().state(), "open", "still open for others");
        controller.command(Command::Stop, Instant::now());
        assert_eq!(controller.status().state(), "closed");
        let stopped = controller.sinks.beacons_stopped.clone();
        let limit = Instant::now() + Duration::from_secs(5);
        while stopped.load(Ordering::Relaxed) == 0 {
            assert!(Instant::now() < limit, "the beacon was not stopped");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Lot AN-13: « Refuser » tells the phone; a disk too full answers « not enough room » on
    /// its own and says so; nothing is written either way.
    #[test]
    fn a_request_refused_or_too_big_writes_nothing() {
        let fake = Fake::new();
        let (mut controller, heard) = nearby_controller(&fake, None);
        controller.command(Command::Receive, Instant::now());
        let file = fake.dir.join("notes.txt");
        fs::write(&file, b"hello").expect("written");
        let sending = phone_sends(port(&controller), vec![file.clone()]);
        pump(&mut controller, &heard, |c| request(c).is_some());
        let id = request(&controller).expect("shown").id;
        controller.command(Command::NearbyAnswer { id, accept: false }, Instant::now());
        let (result, phone) = sending.join().expect("the phone");
        assert!(
            matches!(result, Err(quick_share::Error::Declined)),
            "{result:?}"
        );
        assert!(!phone.accepted);

        controller.sinks.free = Some(2);
        let sending = phone_sends(port(&controller), vec![file]);
        let (result, _) = loop {
            while let Ok(command) = heard.try_recv() {
                controller.command(command, Instant::now());
            }
            if sending.is_finished() {
                break sending.join().expect("the phone");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(
            matches!(result, Err(quick_share::Error::NoRoom)),
            "{result:?}"
        );
        assert!(
            controller
                .sinks
                .did
                .iter()
                .any(|did| matches!(did, Did::Said(_))),
            "{:?}",
            controller.sinks.did
        );
        assert!(
            fs::read_dir(fake.dir.join("Downloads"))
                .expect("the folder")
                .next()
                .is_none()
        );
        controller.shutdown();
    }

    /// Lot AN-13: one card that would cut the Wi-Fi Quick Share needs: a sheet asks which
    /// devices. Android keeps the Wi-Fi and takes no radio; Apple cuts it without asking again.
    #[test]
    fn one_card_that_cannot_do_both_asks_which_devices() {
        let fake = Fake::new();
        let (mut controller, _heard) = nearby_controller(&fake, Some("exclusive"));
        controller.command(Command::Receive, Instant::now());
        assert!(shown(&controller, &Show::Choose { minutes: 1 }));
        assert_eq!(controller.status().state(), "asking");
        controller.command(Command::Choose(Choice::Android), Instant::now());
        assert!(shown(&controller, &Show::CloseChoose));
        assert_eq!(controller.status().state(), "open");
        assert!(!controller.status().wifi_cut);
        assert!(!fake.log().contains("radio"), "{}", fake.log());
        controller.command(Command::Stop, Instant::now());
        assert_eq!(controller.status().state(), "closed");

        controller.command(Command::Receive, Instant::now());
        controller.command(Command::Choose(Choice::Apple), Instant::now());
        assert!(
            !controller
                .sinks
                .did
                .iter()
                .any(|did| matches!(did, Did::Show(Show::Confirm { .. }))),
            "AirDrop's sheet is not asked again"
        );
        assert_eq!(controller.phase(), Phase::Starting);
        assert!(controller.nearby.is_none());
        assert!(controller.status().wifi_cut);
        controller.shutdown();

        // Not answered: the sheet goes after its wait, nothing opened.
        let fake = Fake::new();
        let (mut controller, _heard) = nearby_controller(&fake, Some("exclusive"));
        let t0 = Instant::now();
        controller.command(Command::Receive, t0);
        controller.step(t0 + CONFIRM_WAIT);
        assert!(shown(&controller, &Show::CloseChoose));
        assert_eq!(controller.status().state(), "closed");
    }

    /// Lot AN-13: a card that keeps the Wi-Fi opens both windows at once, as one.
    #[test]
    fn a_card_that_keeps_the_wifi_receives_from_both_at_once() {
        let fake = Fake::new();
        let (mut controller, _heard) = nearby_controller(&fake, Some("shared"));
        controller.command(Command::Receive, Instant::now());
        assert!(
            !controller
                .sinks
                .did
                .iter()
                .any(|did| matches!(did, Did::Show(Show::Choose { .. })))
        );
        assert!(controller.nearby.is_some());
        until(&mut controller, |c| c.phase() == Phase::Open);
        assert_eq!(controller.status().state(), "open");
        controller.command(Command::Stop, Instant::now());
        assert!(controller.nearby.is_none());
        assert_eq!(controller.status().state(), "closed");
    }

    /// Lot AN-13: the window ends by itself after ten minutes, its announcement with it.
    #[test]
    fn the_quick_share_window_ends_by_itself() {
        let fake = Fake::new();
        let (mut controller, _heard) = nearby_controller(&fake, None);
        let t0 = Instant::now();
        controller.command(Command::Receive, t0);
        controller.step(t0 + nearby::WINDOW - Duration::from_secs(1));
        assert_eq!(controller.status().state(), "open");
        controller.step(t0 + nearby::WINDOW);
        assert!(controller.nearby.is_none());
        assert_eq!(controller.status().state(), "closed");
        let limit = Instant::now() + Duration::from_secs(5);
        while controller.sinks.beacons_stopped.load(Ordering::Relaxed) == 0 {
            assert!(Instant::now() < limit, "the beacon was not stopped");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A fake Android phone receiving through Quick Share on the loopback (lot AN-14): it
    /// accepts, and keeps the four digits it saw.
    struct Receiver {
        pin: Arc<std::sync::Mutex<String>>,
        accept: bool,
        /// The sender signed with the QR code this phone scanned: it receives without asking.
        by_code: bool,
    }

    impl quick_share::receive::Host for Receiver {
        fn offered(&mut self, offer: &quick_share::Offer) {
            *self.pin.lock().expect("the pin") = offer.pin.clone();
            self.by_code = offer.by_code;
        }
        fn answer(&mut self) -> Option<quick_share::Answer> {
            Some(if self.accept || self.by_code {
                quick_share::Answer::Accept
            } else {
                quick_share::Answer::Reject
            })
        }
        fn progress(&mut self, _: u64, _: u64) {}
        fn cancelled(&mut self) -> bool {
            false
        }
    }

    type Receiving = std::thread::JoinHandle<Result<quick_share::Received, quick_share::Error>>;

    /// The phone listens on the loopback, receives once into `folder`.
    fn phone_receives(
        folder: PathBuf,
        accept: bool,
    ) -> (nearby_send::Found, Arc<std::sync::Mutex<String>>, Receiving) {
        phone_scans(folder, accept, None)
    }

    /// The same phone, having scanned the QR code `code` (lot AN-15).
    fn phone_scans(
        folder: PathBuf,
        accept: bool,
        code: Option<String>,
    ) -> (nearby_send::Found, Arc<std::sync::Mutex<String>>, Receiving) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let address = listener.local_addr().expect("its address");
        let pin = Arc::new(std::sync::Mutex::new(String::new()));
        let mut host = Receiver {
            pin: pin.clone(),
            accept,
            by_code: false,
        };
        let scanned = code.clone();
        let receiving = std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("the computer");
            let how = quick_share::Receiving {
                folder,
                fallback_name: String::from("file"),
                answer_within: Duration::from_secs(10),
                code: scanned,
            };
            quick_share::receive(stream, &how, &mut host)
        });
        let phone = Endpoint::new("Pixel 9", quick_share::Kind::Phone);
        let found = nearby_send::Found {
            id: format!(
                "{}.{}",
                phone.service_name(),
                quick_share::endpoint::SERVICE_TYPE
            ),
            name: String::from("Pixel 9"),
            kind: quick_share::Kind::Phone,
            address,
            info: phone.info(),
        };
        (found, pin, receiving)
    }

    /// Lot AN-14: without a card, the picker looks for Quick Share devices; one found is listed,
    /// picked, its four digits shown while it answers, the file sent whole, the end said.
    #[test]
    fn an_android_device_found_through_quick_share_is_sent_the_files() {
        let fake = Fake::new();
        let (mut controller, heard) = nearby_controller(&fake, None);
        let file = fake.dir.join("photo.jpg");
        let bytes: Vec<u8> = (0..900_000u32).map(|i| (i % 253) as u8).collect();
        fs::write(&file, &bytes).expect("written");
        controller.command(Command::Send(vec![file]), Instant::now());
        assert!(controller.sinks.did.contains(&Did::Looked(None)));
        let Some(outgoing::Shown::Picker {
            quick: true,
            searching: true,
            apple: outgoing::Apple::None,
            ..
        }) = last_picker(&controller)
        else {
            panic!("no picker: {:?}", controller.sinks.did);
        };
        let folder = fake.dir.join("phone");
        fs::create_dir_all(&folder).expect("a folder");
        let (found, pin, receiving) = phone_receives(folder.clone(), true);
        controller.command(Command::Found(found.clone()), Instant::now());
        let id = format!("{}{}", nearby_send::PREFIX, found.id);
        assert!(matches!(
            last_picker(&controller),
            Some(outgoing::Shown::Picker { nearby, .. }) if nearby.iter().any(|d| d.id == id && d.name == "Pixel 9")
        ));
        controller.command(Command::Pick(id), Instant::now());
        pump(&mut controller, &heard, |c| {
            c.sinks
                .did
                .contains(&Did::Sent(Ended::Delivered(String::from("Pixel 9"))))
        });
        let shown_pin = controller.sinks.did.iter().find_map(|did| match did {
            Did::Show(Show::Send(outgoing::Shown::Progress { pin: Some(pin), .. })) => {
                Some(pin.clone())
            }
            _ => None,
        });
        let received = receiving.join().expect("the phone").expect("received");
        assert_eq!(received.files.len(), 1);
        assert_eq!(fs::read(&received.files[0]).expect("whole"), bytes);
        assert_eq!(
            shown_pin.as_deref(),
            Some(pin.lock().expect("pin").as_str())
        );
        assert!(controller.outgoing.is_none());
        assert!(controller.sinks.did.contains(&Did::Show(Show::CloseSend)));
    }

    /// Lot AN-14: a device that refuses is said; one gone from the network leaves the picker.
    #[test]
    fn a_quick_share_device_that_refuses_or_leaves() {
        let fake = Fake::new();
        let (mut controller, heard) = nearby_controller(&fake, None);
        let file = fake.dir.join("a.txt");
        fs::write(&file, b"hello").expect("written");
        controller.command(Command::Send(vec![file.clone()]), Instant::now());
        let (found, _, receiving) = phone_receives(fake.dir.clone(), false);
        controller.command(Command::Found(found.clone()), Instant::now());
        controller.command(Command::Lost(found.id.clone()), Instant::now());
        assert!(matches!(
            last_picker(&controller),
            Some(outgoing::Shown::Picker { nearby, .. }) if nearby.is_empty()
        ));
        controller.command(Command::Found(found.clone()), Instant::now());
        controller.command(
            Command::Pick(format!("{}{}", nearby_send::PREFIX, found.id)),
            Instant::now(),
        );
        pump(&mut controller, &heard, |c| c.outgoing.is_none());
        assert!(
            controller
                .sinks
                .did
                .contains(&Did::Sent(Ended::Declined(String::from("Pixel 9"))))
        );
        assert!(matches!(
            receiving.join().expect("the phone"),
            Err(quick_share::Error::Declined)
        ));
    }

    /// Lot AN-14: with a card that would cut the Wi-Fi, Quick Share is looked for and the radio
    /// waits, as for a linked phone; looking ends after its time, « Chercher de nouveau » looks
    /// again.
    #[test]
    fn quick_share_keeps_the_wifi_a_card_would_cut() {
        let fake = Fake::new();
        let (mut controller, _heard) = nearby_controller(&fake, Some("exclusive"));
        let file = fake.dir.join("a.txt");
        fs::write(&file, b"x").expect("written");
        let t0 = Instant::now();
        controller.command(Command::Send(vec![file]), t0);
        assert!(matches!(
            last_picker(&controller),
            Some(outgoing::Shown::Picker {
                apple: outgoing::Apple::Waiting,
                quick: true,
                wifi_cut: false,
                ..
            })
        ));
        assert!(!fake.log().contains("radio"), "{}", fake.log());
        controller.step(t0 + outgoing::BROWSE);
        assert!(matches!(
            last_picker(&controller),
            Some(outgoing::Shown::Picker {
                searching: false,
                ..
            })
        ));
        controller.command(Command::SearchAgain, t0 + outgoing::BROWSE);
        let looked = controller
            .sinks
            .did
            .iter()
            .filter(|did| matches!(did, Did::Looked(_)))
            .count();
        assert_eq!(looked, 2);
        controller.command(Command::CancelSend, Instant::now());
    }

    /// Lot AN-15: « Afficher un code QR » shows a code and looks for as long as it is shown; a
    /// hidden Galaxy that scanned it is recognized, its name read from it, sent the files at
    /// once, signed, and receives without asking. A device that scanned another code is not.
    #[test]
    fn a_galaxy_that_scans_the_qr_code_receives_at_once() {
        let fake = Fake::new();
        let (mut controller, heard) = nearby_controller(&fake, None);
        let file = fake.dir.join("photo.jpg");
        fs::write(&file, b"une photo").expect("written");
        let t0 = Instant::now();
        controller.command(Command::Send(vec![file]), t0);
        controller.command(Command::Pick(String::from(nearby_send::CODE)), t0);
        let Some(Show::Send(outgoing::Shown::Code { count: 1, url })) =
            controller.sinks.did.iter().rev().find_map(|did| match did {
                Did::Show(show @ Show::Send(_)) => Some(show.clone()),
                _ => None,
            })
        else {
            panic!("no code: {:?}", controller.sinks.did);
        };
        assert!(url.starts_with(quick_share::qr::URL));
        // Still looking after the usual time, while the code is shown.
        controller.step(t0 + outgoing::BROWSE * 2);
        assert!(
            controller
                .outgoing
                .as_ref()
                .is_some_and(Outgoing::looking_nearby)
        );
        // A device that scanned another code: nothing.
        let other = quick_share::QrKey::new().expect("another code");
        let (mut stranger, _, _) = phone_receives(fake.dir.clone(), false);
        stranger.info.truncate(17);
        stranger.info[0] |= 0x10;
        stranger.info.extend(
            quick_share::qr::record_of_scan(&other.url(), Some("Inconnu")).expect("a record"),
        );
        controller.command(Command::Found(stranger), Instant::now());
        assert!(matches!(
            controller.outgoing.as_ref().map(Outgoing::shown),
            Some(outgoing::Shown::Code { .. })
        ));
        // The Galaxy, hidden, that scanned this one.
        let folder = fake.dir.join("galaxy");
        fs::create_dir_all(&folder).expect("a folder");
        let (mut galaxy, _, receiving) = phone_scans(folder, false, Some(url.clone()));
        galaxy.name = String::new();
        galaxy.info.truncate(17);
        galaxy.info[0] |= 0x10;
        galaxy
            .info
            .extend(quick_share::qr::record_of_scan(&url, Some("Galaxy S24")).expect("a record"));
        controller.command(Command::Found(galaxy), Instant::now());
        pump(&mut controller, &heard, |c| c.outgoing.is_none());
        assert!(
            controller
                .sinks
                .did
                .contains(&Did::Sent(Ended::Delivered(String::from("Galaxy S24")))),
            "{:?}",
            controller.sinks.did
        );
        let received = receiving.join().expect("the phone").expect("received");
        assert_eq!(fs::read(&received.files[0]).expect("whole"), b"une photo");
        // « Retour » from a code goes back to the list.
        let file = fake.dir.join("b.txt");
        fs::write(&file, b"b").expect("written");
        controller.command(Command::Send(vec![file]), Instant::now());
        controller.command(
            Command::Pick(String::from(nearby_send::CODE)),
            Instant::now(),
        );
        controller.command(Command::HideCode, Instant::now());
        assert!(matches!(
            controller.outgoing.as_ref().map(Outgoing::shown),
            Some(outgoing::Shown::Picker { .. })
        ));
        controller.command(Command::CancelSend, Instant::now());
    }
}
