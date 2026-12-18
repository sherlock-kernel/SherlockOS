//! The session service `sherlockos-earbuds` (ADR 0073, lot EB-03): a channel and a driver thread
//! per candidate BlueZ gives, their state published on the session bus.
//!
//! `serve` takes the candidates as a stream and the way to open a channel as a function, so that
//! the tests give it a stream of their own and a fake channel; `main` gives it BlueZ
//! (`candidates_of`) and L2CAP (`link::l2cap`). Wear detection (lot EB-05a) is given the same
//! way (`Wearing`): MPRIS for real, a fake in the tests. The other families' devices come as a
//! stream of reports (`others`, lot EB-08): Fast Pair's message streams for real.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use futures::channel::mpsc;
use futures::stream::{self, BoxStream};
use futures::{FutureExt, StreamExt};
use zbus::Connection;
use zbus::fdo::{RequestNameFlags, RequestNameReply};

use crate::bluez::{self, Action, Candidate, Supervisor};
use crate::bus::{self, Entry, Service, Shared};
use crate::driver::{self, Ended, Update};
use crate::link::Link;
use crate::playback::Playback;
use crate::stream::Report;
use crate::wear::{Decision, Detection};

/// How the service opens a channel: `link::l2cap` on AAP's PSM, or a fake one in the tests.
pub type Opener = Arc<dyn Fn(&Candidate) -> std::io::Result<Link> + Send + Sync>;

/// What a driver thread tells the loop, or a pause that ended.
enum Event {
    Update(Update),
    Ended(Ended),
    /// The players a pause stopped.
    Paused(Vec<String>),
}

/// What wear detection needs: how to pause and resume, and the file of its setting
/// (`earbuds.conf`; `None`: always on). And where the pairs' keys are kept (`keys::dir`; `None`:
/// nowhere).
#[derive(Clone)]
pub struct Wearing {
    pub playback: Arc<dyn Playback>,
    pub settings: Option<PathBuf>,
    pub keys: Option<PathBuf>,
}

impl Wearing {
    /// Whether it is on now: read at each change, so that Control Room's switch counts at once.
    fn on(&self) -> bool {
        let Some(path) = &self.settings else {
            return true;
        };
        match desktop_config::earbuds::Config::read(path) {
            Ok(config) => config.pause_on_removal,
            Err(error) => {
                tracing::warn!(%error, "earbuds.conf not read: wear detection stays on");
                true
            }
        }
    }
}

/// One pair's wear detection: its decisions, the players it paused, and its last decision for
/// a pause still under way on its thread.
#[derive(Default)]
struct Worn {
    detection: Detection,
    paused: Vec<String>,
    last: Option<Decision>,
}

/// Bursts of BlueZ's signals are read once, this long after the first.
const SETTLE: Duration = Duration::from_millis(300);

/// The candidates now, then at each change BlueZ announces on `system`. BlueZ absent: none.
pub fn candidates_of(system: Connection) -> BoxStream<'static, Vec<Candidate>> {
    let read = |system: Connection| async move {
        match bluez::objects(&system).await {
            Ok(objects) => bluez::candidates(&objects),
            Err(error) => {
                tracing::debug!(%error, "BlueZ's devices not read");
                Vec::new()
            }
        }
    };
    stream::once(read(system.clone()))
        .chain(
            stream::once(async move {
                let changes = match system_services::bluetooth::changes(&system).await {
                    Ok(changes) => changes,
                    Err(problem) => {
                        tracing::warn!(%problem, "BlueZ's changes not followed");
                        stream::pending().boxed()
                    }
                };
                stream::unfold((changes, system), move |(mut changes, system)| async move {
                    changes.next().await?;
                    async_io::Timer::after(SETTLE).await;
                    while changes.next().now_or_never().flatten().is_some() {}
                    let found = read(system.clone()).await;
                    Some((found, (changes, system)))
                })
            })
            .flatten(),
        )
        .boxed()
}

/// Serves `org.sherlockos.Earbuds` on `session` until `candidates` ends. When another service
/// holds the name already, returns at once.
pub async fn serve(
    session: &Connection,
    shared: Shared,
    candidates: BoxStream<'static, Vec<Candidate>>,
    open: Opener,
    wearing: Wearing,
    others: BoxStream<'static, Report>,
) -> zbus::Result<()> {
    let mut candidates = candidates.fuse();
    // The other families' devices (lot EB-08): Fast Pair's message streams.
    let mut others = others.fuse();
    // The object first, then the name: a call that comes with the name finds the object.
    session
        .object_server()
        .at(bus::PATH, Service(shared.clone()))
        .await?;
    system_services::bus::objects_listening(session).await?;
    let flags = RequestNameFlags::DoNotQueue.into();
    if session.request_name_with_flags(bus::NAME, flags).await? != RequestNameReply::PrimaryOwner {
        tracing::info!("another earbuds' service runs in this session");
        return Ok(());
    }
    let emitter = session
        .object_server()
        .interface::<_, Service>(bus::PATH)
        .await?
        .signal_emitter()
        .to_owned();
    let changed = async || {
        if let Err(error) = Service::changed(&emitter).await {
            tracing::debug!(%error, "Changed not sent");
        }
    };
    let (events, mut heard) = mpsc::unbounded::<(String, u64, Event)>();
    let mut supervisor = Supervisor::default();
    // Each channel's stop and its number, so that a thread of a channel closed before is not
    // taken for the one opened after it to the same device.
    let mut stops: HashMap<String, (u64, Arc<AtomicBool>)> = HashMap::new();
    let mut opened = 0u64;
    let mut known: Vec<Candidate> = Vec::new();
    let mut worn: HashMap<String, Worn> = HashMap::new();
    let mut replan = false;
    loop {
        if replan {
            replan = false;
            for action in supervisor.plan(&known, Instant::now()) {
                match action {
                    Action::Open(candidate) => {
                        let stop = Arc::new(AtomicBool::new(false));
                        opened += 1;
                        stops.insert(candidate.path.clone(), (opened, stop.clone()));
                        let (commands_tx, commands) = std::sync::mpsc::channel();
                        shared
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .commands(&candidate.path, commands_tx);
                        spawn(
                            candidate,
                            opened,
                            open.clone(),
                            commands,
                            stop,
                            events.clone(),
                        );
                    }
                    Action::Close(path) => {
                        if let Some((_, stop)) = stops.remove(&path) {
                            stop.store(true, Ordering::Relaxed);
                        }
                        let removed = shared
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .remove(&path);
                        if removed {
                            changed().await;
                        }
                    }
                }
            }
        }
        let wait = supervisor
            .next_retry()
            .map(|at| at.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(3600));
        futures::select! {
            found = candidates.next() => {
                let Some(found) = found else { return Ok(()) };
                known = found;
                replan = true;
            }
            report = others.next() => {
                let Some((path, state)) = report else { continue };
                // A device AAP already speaks to keeps its entry: AAP says more.
                let changed_now = {
                    let mut published = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    match state {
                        _ if stops.contains_key(&path) => false,
                        Some(state) => published.put(Entry::of(&path, bus::GOOGLE, &state)),
                        None => published.remove(&path),
                    }
                };
                if changed_now {
                    changed().await;
                }
            }
            event = heard.next() => {
                let Some((path, number, event)) = event else { continue };
                // A thread of a channel already closed or replaced: not heard.
                if stops.get(&path).map(|(n, _)| *n) != Some(number) {
                    continue;
                }
                match event {
                    Event::Update(Update::Speaking) => {
                        tracing::info!(device = %path, "earbuds speaking AAP");
                        supervisor.speaking(&path);
                    }
                    Event::Update(Update::State(state)) => {
                        let entry = Entry::of(&path, bus::APPLE, &state);
                        let put = {
                            let mut published = shared.lock().unwrap_or_else(PoisonError::into_inner);
                            // Both: AirPods' own settings (lot PH-04d) beside the entry.
                            published.put(entry) | published.put_settings(&path, state.settings)
                        };
                        if put {
                            changed().await;
                        }
                    }
                    Event::Update(Update::Wear(before, after)) => {
                        let pair = worn.entry(path.clone()).or_default();
                        let decision = pair.detection.change(before, after, Instant::now());
                        pair.last = Some(decision);
                        let on = wearing.on();
                        tracing::info!(
                            device = %path,
                            ?before,
                            ?after,
                            ?decision,
                            pause_on_removal = on,
                            "the earbuds' wear changed"
                        );
                        match decision {
                            Decision::Pause if on => {
                                let address = known.iter().find(|c| c.path == path).map(|c| c.address.clone());
                                match address {
                                    Some(address) => pause(&wearing, address, path.clone(), number, events.clone()),
                                    None => tracing::warn!(device = %path, "no address for the earbuds: nothing paused"),
                                }
                            }
                            // Switched off: no pause, so nothing to resume.
                            Decision::Pause => pair.detection = Detection::default(),
                            Decision::Resume => resume(&wearing, std::mem::take(&mut pair.paused)),
                            Decision::Forget => pair.paused.clear(),
                            Decision::Nothing => {}
                        }
                    }
                    Event::Paused(players) => {
                        let pair = worn.entry(path.clone()).or_default();
                        match pair.last {
                            // Put back before the pause ended: resumed at once.
                            Some(Decision::Resume) => resume(&wearing, players),
                            Some(Decision::Forget) => {}
                            _ => pair.paused.extend(players),
                        }
                    }
                    // The pair's key, kept for the case opening (lot EB-07a).
                    Event::Update(Update::Keys(keys)) => {
                        let address = known.iter().find(|c| c.path == path).map(|c| c.address.clone());
                        if let (Some(dir), Some(address)) = (&wearing.keys, address) {
                            match crate::keys::keep(dir, &address, &keys.irk) {
                                Ok(true) => tracing::info!(device = %path, "the pair's key kept"),
                                Ok(false) => {}
                                Err(error) => tracing::warn!(%error, "the pair's key not kept"),
                            }
                        }
                    }
                    Event::Ended(ended) => {
                        worn.remove(&path);
                        tracing::info!(device = %path, ?ended, "channel to the earbuds ended");
                        stops.remove(&path);
                        supervisor.ended(&path, Instant::now());
                        let removed = shared.lock().unwrap_or_else(PoisonError::into_inner).remove(&path);
                        if removed {
                            changed().await;
                        }
                        replan = true;
                    }
                }
            }
            () = FutureExt::map(async_io::Timer::after(wait), |_| ()).fuse() => replan = true,
        }
    }
}

/// Pauses, on a thread of its own (`pactl` and the players may take a moment), the players
/// whose sound goes to the earbuds at `address`; tells the loop which.
fn pause(
    wearing: &Wearing,
    address: String,
    path: String,
    number: u64,
    events: mpsc::UnboundedSender<(String, u64, Event)>,
) {
    let playback = wearing.playback.clone();
    let thread = std::thread::Builder::new()
        .name(String::from("earbuds-pause"))
        .spawn(move || {
            let players = playback.pause(&address);
            let _ = events.unbounded_send((path, number, Event::Paused(players)));
        });
    if let Err(error) = thread {
        tracing::warn!(%error, "no thread to pause the playback");
    }
}

/// Resumes `players`, those still paused, on a thread of its own.
fn resume(wearing: &Wearing, players: Vec<String>) {
    if players.is_empty() {
        tracing::info!("the earbud is back: nothing was paused, nothing to resume");
        return;
    }
    let playback = wearing.playback.clone();
    let thread = std::thread::Builder::new()
        .name(String::from("earbuds-resume"))
        .spawn(move || playback.resume(&players));
    if let Err(error) = thread {
        tracing::warn!(%error, "no thread to resume the playback");
    }
}

/// The thread of one channel: opens it, drives it, says how it ended.
fn spawn(
    candidate: Candidate,
    number: u64,
    open: Opener,
    commands: std::sync::mpsc::Receiver<driver::Command>,
    stop: Arc<AtomicBool>,
    events: mpsc::UnboundedSender<(String, u64, Event)>,
) {
    let path = candidate.path.clone();
    let thread = std::thread::Builder::new()
        .name(String::from("earbuds-channel"))
        .spawn(move || {
            let tell = |event| {
                let _ = events.unbounded_send((path.clone(), number, event));
            };
            let ended = match open(&candidate) {
                Ok(link) => driver::drive(&link, candidate.product, &commands, &stop, |u| {
                    tell(Event::Update(u));
                }),
                Err(error) => Ended::Failed(error.to_string()),
            };
            tell(Event::Ended(ended));
        });
    if let Err(error) = thread {
        tracing::warn!(%error, "no thread for the earbuds' channel");
    }
}
