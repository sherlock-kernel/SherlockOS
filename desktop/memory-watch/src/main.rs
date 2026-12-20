//! `sherlockos-memory-watch` (lot Q-330, `docs/memory.md`): warns when memory is almost full,
//! naming the heaviest application with a button that closes it, and follows the user's journal
//! to show a notification for each application systemd-oomd or the kernel stopped because memory
//! was full. Started by `sherlockos-session`, which starts it again when it stops.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use memory_watch::pressure::{self, Step, Warning};
use memory_watch::{KERNEL_KILL, OOMD_KILL, Told};
use tracing_subscriber::EnvFilter;
use zbus::blocking::Connection;
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const APP: &str = "SherlockOS";
const ICON: &str = "dialog-warning";
/// The warning's button that closes the heaviest application.
const CLOSE: &str = "close";
const DISMISS: &str = "dismiss";
/// How often memory is read: oomd acts after 20 seconds of pressure.
const EVERY: Duration = Duration::from_secs(2);

/// The warning shown: its notification's id and the unit its button closes.
#[derive(Debug, Default)]
struct Shown {
    id: u32,
    unit: String,
}

type State = Arc<Mutex<(Warning, Option<Shown>)>>;

fn notify(
    bus: &Connection,
    replaces: u32,
    summary: &str,
    body: &str,
    actions: &[&str],
    urgency: u8,
) -> Option<u32> {
    let hints: HashMap<&str, Value<'_>> = HashMap::from([("urgency", Value::U8(urgency))]);
    let reply = bus.call_method(
        Some(SERVICE),
        PATH,
        Some(SERVICE),
        "Notify",
        &(APP, replaces, ICON, summary, body, actions, hints, -1i32),
    );
    match reply.and_then(|reply| reply.body().deserialize::<u32>()) {
        Ok(id) => Some(id),
        Err(error) => {
            tracing::warn!(%error, "the notification could not be shown");
            None
        }
    }
}

fn withdraw(bus: &Connection, id: u32) {
    let _ = bus.call_method(
        Some(SERVICE),
        PATH,
        Some(SERVICE),
        "CloseNotification",
        &(id,),
    );
}

/// The desktop entries, read at each use, which is rare: the applications installed since are
/// known.
fn entries() -> Vec<mime_apps::DesktopEntry> {
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    mime_apps::read_applications(&mime_apps::Dirs::from_env(&home), &memory_watch::locales())
}

/// Reads memory every `EVERY` and shows, renews or withdraws the warning.
fn watch_pressure(bus: Connection, state: State, manager: PathBuf) {
    let app_slice = manager.join("app.slice");
    loop {
        std::thread::sleep(EVERY);
        let Some(info) = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|text| pressure::parse_meminfo(&text))
        else {
            continue;
        };
        // The user manager's pressure, what oomd watches; the whole system's otherwise.
        let level = [
            manager.join("memory.pressure"),
            "/proc/pressure/memory".into(),
        ]
        .iter()
        .find_map(|path| pressure::parse_pressure(&std::fs::read_to_string(path).ok()?))
        .unwrap_or(0.0);
        let level = pressure::level(&info, level);
        let mut guard = state.lock().unwrap_or_else(|poison| poison.into_inner());
        let (warning, shown) = &mut *guard;
        match warning.step(level, Instant::now()) {
            Step::Nothing => {}
            Step::Withdraw => {
                if let Some(shown) = shown.take() {
                    withdraw(&bus, shown.id);
                }
            }
            Step::Show => {
                let Some(heavy) = pressure::heaviest(&app_slice) else {
                    warning.forget();
                    continue;
                };
                let app = memory_watch::name(&heavy.unit, &entries());
                tracing::warn!(
                    ?level,
                    unit = heavy.unit,
                    bytes = heavy.bytes,
                    "memory almost full"
                );
                let (summary, body, close) = memory_watch::warning(&app, heavy.bytes);
                let actions = [
                    CLOSE,
                    close.as_str(),
                    DISMISS,
                    sherlock_ui::memory::DISMISS.get(),
                ];
                let replaces = shown.as_ref().map_or(0, |shown| shown.id);
                if let Some(id) = notify(&bus, replaces, &summary, &body, &actions, 2) {
                    *shown = Some(Shown {
                        id,
                        unit: heavy.unit,
                    });
                }
            }
        }
    }
}

/// The warning's buttons: « Fermer Firefox » stops its unit, as the user's manager stops it.
fn watch_buttons(bus: Connection, state: State) {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SERVICE)
        .and_then(|rule| rule.member("ActionInvoked"))
        .and_then(|rule| rule.path(PATH))
        .map(|rule| rule.build());
    let messages =
        rule.and_then(|rule| zbus::blocking::MessageIterator::for_match_rule(rule, &bus, Some(16)));
    let messages = match messages {
        Ok(messages) => messages,
        Err(error) => {
            tracing::warn!(%error, "the warning's buttons cannot be followed");
            return;
        }
    };
    for message in messages.flatten() {
        let Ok((id, key)) = message.body().deserialize::<(u32, String)>() else {
            continue;
        };
        let mut guard = state.lock().unwrap_or_else(|poison| poison.into_inner());
        let (warning, shown) = &mut *guard;
        if shown.as_ref().is_none_or(|shown| shown.id != id) {
            continue;
        }
        let Some(shown) = shown.take() else { continue };
        if key != CLOSE {
            continue;
        }
        // Tight still once it is closed: the next heaviest is named at once.
        warning.forget();
        tracing::info!(unit = shown.unit, "closed from the warning");
        match Command::new("systemctl")
            .args(["--user", "stop", "--no-block", "--", &shown.unit])
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => tracing::warn!(%status, unit = shown.unit, "not stopped"),
            Err(error) => tracing::warn!(%error, "systemctl cannot be started"),
        }
    }
}

/// The uid of this process, from its `/proc` folder: the user manager's cgroup is named by it.
fn uid() -> Option<u32> {
    std::fs::metadata(Path::new("/proc/self"))
        .ok()
        .map(|meta| meta.uid())
}

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    sherlock_ui::i18n::init();
    let bus = match Connection::session() {
        Ok(bus) => bus,
        Err(error) => {
            tracing::error!(%error, "no session bus");
            return ExitCode::FAILURE;
        }
    };
    let state: State = Arc::default();
    if let Some(uid) = uid() {
        let (bus, state) = (bus.clone(), state.clone());
        let manager = pressure::manager_cgroup(uid);
        let _ = std::thread::Builder::new()
            .name("memory-pressure".into())
            .spawn(move || watch_pressure(bus, state, manager));
    }
    {
        let (bus, state) = (bus.clone(), state.clone());
        let _ = std::thread::Builder::new()
            .name("memory-buttons".into())
            .spawn(move || watch_buttons(bus, state));
    }
    // The lines to come only, of the two messages; journalctl ends with this process's group.
    let child = Command::new("journalctl")
        .args(["--user", "--follow", "--lines=0", "--output=json"])
        .arg(format!("MESSAGE_ID={OOMD_KILL}"))
        .arg(format!("MESSAGE_ID={KERNEL_KILL}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            tracing::error!(%error, "journalctl cannot be started");
            return ExitCode::FAILURE;
        }
    };
    let Some(stdout) = child.stdout.take() else {
        return ExitCode::FAILURE;
    };
    let mut told = Told::default();
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        let Some(kill) = memory_watch::parse(&line) else {
            continue;
        };
        if !told.first(&kill.unit, Instant::now()) {
            continue;
        }
        let app = memory_watch::name(&kill.unit, &entries());
        tracing::warn!(unit = kill.unit, ?kill.by, app, "stopped because memory was full");
        let (summary, body) = memory_watch::notice(&app);
        // The warning, if shown, becomes the news: one notification about memory at a time.
        let replaces = {
            let mut guard = state.lock().unwrap_or_else(|poison| poison.into_inner());
            let (warning, shown) = &mut *guard;
            warning.forget();
            shown.take().map_or(0, |shown| shown.id)
        };
        notify(&bus, replaces, &summary, &body, &[], 1);
    }
    let _ = child.kill();
    let _ = child.wait();
    tracing::warn!("journalctl stopped");
    ExitCode::FAILURE
}
