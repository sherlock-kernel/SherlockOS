//! `sherlockos-dynamic-lock`, the session service of the dynamic lock (ADR 0074): started and kept
//! by `sherlockos-session` in the desktop mode. A second one finds the first on the bus and stops.
//! It locks the session when the phone moves away; it never unlocks. See `docs/dynamic-lock.md`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use desktop_config::dynamic_lock::{Address, Config, config_file};
use dynamic_lock::bluez;
use dynamic_lock::locker::Logind;
use dynamic_lock::notice::Desktop;
use dynamic_lock::presence::Timings;
use dynamic_lock::radio::{self, Channel, Failure};
use dynamic_lock::service::{Input, Service};
use dynamic_lock::status;
use tracing_subscriber::EnvFilter;

/// How often the setting and the lock mark are looked at.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How often the signal is read while the link holds.
const SIGNAL_EVERY: Duration = Duration::from_secs(2);
/// The wait between two attempts at the link.
const RETRY_EVERY: Duration = Duration::from_secs(5);
/// How long the channel's end still counts as held: BlueZ's reason may come after the channel
/// saw the end (`bluez::reason`).
const HELD_AFTER: Duration = Duration::from_secs(2);

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    sherlock_ui::i18n::init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "dynamic-lock: stopped");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let session = zbus::blocking::Connection::session()?;
    let start = Instant::now();
    let (sender, inputs) = mpsc::channel::<Input>();
    let service = Service::new(
        Timings::default(),
        start,
        Logind::new(
            zbus::block_on(system_services::bus::system_for_actions())?,
            std::env::var("XDG_SESSION_ID")
                .ok()
                .filter(|s| !s.is_empty()),
        ),
        Desktop::new(session.clone(), sender.clone(), Input::Cancel),
    );
    if !status::serve(&session, service.state())? {
        tracing::info!("dynamic-lock: already running");
        return Ok(());
    }
    let system = zbus::block_on(system_services::bus::system())?;
    let watched = Arc::new(Mutex::new(None::<Address>));
    let held = Arc::new(AtomicBool::new(false));
    let wanted = Arc::new(Mutex::new(None::<(u16, Address)>));
    // BlueZ's view of the phone, forwarded.
    let (seen_sender, seen) = mpsc::channel();
    bluez::watch(system.clone(), watched.clone(), held.clone(), seen_sender);
    forward(seen, sender.clone(), Input::Bluez);
    let file = config_file(|k| std::env::var_os(k));
    let mark = std::env::var_os("SHERLOCKOS_LOCK_MARK").map(PathBuf::from);
    look(file, mark, sender.clone());
    sleeps(system, sender.clone());
    keep_link(wanted.clone(), held, sender);
    serve(service, &inputs, &session, &watched, &wanted, start);
    Ok(())
}

/// Runs the service on the inputs until every sender is gone.
fn serve(
    mut service: Service<Logind, Desktop>,
    inputs: &mpsc::Receiver<Input>,
    session: &zbus::blocking::Connection,
    watched: &Mutex<Option<Address>>,
    wanted: &Mutex<Option<(u16, Address)>>,
    start: Instant,
) {
    let mut last_tick = start;
    loop {
        let input = match inputs.recv_timeout(LOOK_EVERY) {
            Ok(input) => input,
            Err(RecvTimeoutError::Timeout) => Input::Tick,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let now = Instant::now();
        service.step(now, input);
        if now.saturating_duration_since(last_tick) >= LOOK_EVERY {
            service.step(now, Input::Tick);
            last_tick = now;
        }
        *watched.lock().unwrap_or_else(PoisonError::into_inner) = service.phone();
        *wanted.lock().unwrap_or_else(PoisonError::into_inner) = service.wanted();
        if let Err(err) = status::show(session, service.state()) {
            tracing::warn!("dynamic-lock: the state on the bus: {err}");
        }
    }
}

/// Forwards what `from` receives to `to`, wrapped, on a thread of its own.
fn forward<T: Send + 'static>(from: mpsc::Receiver<T>, to: Sender<Input>, wrap: fn(T) -> Input) {
    std::thread::spawn(move || {
        for item in from {
            if to.send(wrap(item)).is_err() {
                return;
            }
        }
    });
}

/// When `path` last changed, `None` when it is missing.
fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    std::fs::metadata(path)
        .ok()
        .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
}

/// Looks at the setting and at the lock mark every second, and sends what changed.
fn look(file: Option<PathBuf>, mark: Option<PathBuf>, sender: Sender<Input>) {
    std::thread::spawn(move || {
        let mut setting = None;
        let mut locked = None;
        loop {
            if let Some(file) = &file {
                let now = stamp(file);
                if setting != Some(now) {
                    let config = match Config::read_lenient(file) {
                        Ok((config, problems)) => {
                            for problem in problems {
                                tracing::warn!("dynamic-lock: {}: {problem}", file.display());
                            }
                            config
                        }
                        Err(err) => {
                            tracing::warn!("dynamic-lock: {err}");
                            Config::default()
                        }
                    };
                    if sender.send(Input::Setting(config)).is_err() {
                        return;
                    }
                    setting = Some(now);
                }
            }
            let now = mark.as_deref().is_some_and(Path::exists);
            if locked != Some(now) {
                if sender.send(Input::SessionLocked(now)).is_err() {
                    return;
                }
                locked = Some(now);
            }
            std::thread::sleep(LOOK_EVERY);
        }
    });
}

/// logind's `PrepareForSleep(true)`, sent as `Input::Sleep`.
fn sleeps(system: zbus::Connection, sender: Sender<Input>) {
    std::thread::spawn(move || {
        let listen = || -> zbus::Result<()> {
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender("org.freedesktop.login1")?
                .member("PrepareForSleep")?
                .build();
            let blocking = zbus::blocking::Connection::from(system);
            for message in zbus::blocking::MessageIterator::for_match_rule(rule, &blocking, None)? {
                let going: bool = message?.body().deserialize()?;
                if going && sender.send(Input::Sleep).is_err() {
                    break;
                }
            }
            Ok(())
        };
        if let Err(err) = listen() {
            tracing::warn!("dynamic-lock: logind's sleep: {err}");
        }
    });
}

/// Holds the channel to the phone while `wanted` names it, reads its signal, and opens it again
/// when it ends; `held` says whether it holds now.
fn keep_link(
    wanted: Arc<Mutex<Option<(u16, Address)>>>,
    held: Arc<AtomicBool>,
    sender: Sender<Input>,
) {
    std::thread::spawn(move || {
        let want = || *wanted.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let Some((index, phone)) = want() else {
                std::thread::sleep(LOOK_EVERY);
                continue;
            };
            let channel = match Channel::open(phone) {
                Ok(channel) => channel,
                Err(err) => {
                    let failure = Failure::of(&err);
                    tracing::debug!("dynamic-lock: no link: {err}");
                    if sender.send(Input::Channel(failure)).is_err() {
                        return;
                    }
                    std::thread::sleep(RETRY_EVERY);
                    continue;
                }
            };
            held.store(true, Ordering::SeqCst);
            let ended = loop {
                if want() != Some((index, phone)) {
                    // Closed by the service: BlueZ's « local » is not the user's.
                    held.store(false, Ordering::SeqCst);
                    break None;
                }
                match radio::signal(index, phone) {
                    Ok(Some(signal)) => {
                        if sender.send(Input::Signal(signal)).is_err() {
                            return;
                        }
                    }
                    Ok(None) => {}
                    Err(err) => tracing::debug!("dynamic-lock: no signal: {err}"),
                }
                match channel.hold(SIGNAL_EVERY) {
                    Ok(true) => {}
                    // The phone closed it: opened again at once, still held.
                    Ok(false) => break None,
                    Err(err) => break Some(err),
                }
            };
            drop(channel);
            if let Some(err) = ended {
                tracing::info!("dynamic-lock: the link ended: {err}");
                if sender.send(Input::Channel(Failure::of(&err))).is_err() {
                    return;
                }
                std::thread::sleep(HELD_AFTER);
                held.store(false, Ordering::SeqCst);
                std::thread::sleep(RETRY_EVERY.saturating_sub(HELD_AFTER));
            }
        }
    });
}
