//! Steam's client, driven without a window (ADR 0062): started silent, on the dedicated card as
//! the desktop starts it (its `Runner`, `sherlockos-gpu-run`, lot Q-321) and its web views off
//! the card, stopped and waited for before its files are changed, handed `steam://` addresses.
//!
//! The client started here is watched (issue #863): its end is seen on the process spawned, not
//! only on `steam.pid`; two ends in a row soon after the start stop the automatic starts; a
//! client whose main thread no longer wakes is taken for hung, not for running; one that does not
//! stop when told is ended, its own processes only.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::steam::{FLATPAK, Steam};

/// How long the client may take to stop when told, before it is ended.
const STOP_TIMEOUT: Duration = Duration::from_secs(40);
/// How long the client's processes have after `SIGTERM`, before `SIGKILL`.
const TERM_TIMEOUT: Duration = Duration::from_secs(5);
/// A client that ends sooner than this after its start crashed.
const SHORT_LIFE: Duration = Duration::from_secs(90);
/// Crashes in a row after which the client is no longer started by itself.
pub const CRASHES: u32 = 2;
/// How long the client's main thread may stay without running before the client is taken for
/// hung. It wakes about 25 times a second when it answers; Steam's own watchdog complains after
/// 15 s (« BMainLoop appears to have stalled »).
pub const STALL: Duration = Duration::from_secs(30);

/// The variable, set to `1`, that tells the compositor a Steam client is the one this interface
/// started in the background: on the desktop, its library stays hidden while a Steam the user
/// started shows (the compositor's `steam.rs`).
pub const BACKGROUND_VAR: &str = "SHERLOCKOS_STEAM_BACKGROUND";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot start {program}: {source}")]
    Spawn {
        program: String,
        source: std::io::Error,
    },
    #[error("Steam's client still runs after it was killed")]
    Stuck,
    #[error("{0} is not an address this interface hands Steam")]
    Address(String),
}

/// An address of the client this interface uses: a game's id is all it carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Address {
    Run(u32),
    Validate(u32),
    /// Steam's own install dialog: how a game is installed (#862).
    Install(u32),
    /// Steam's own uninstall question: how a game is removed with the client running (#864).
    Uninstall(u32),
}

impl Address {
    pub fn url(self) -> String {
        match self {
            Self::Run(id) => format!("steam://rungameid/{id}"),
            Self::Validate(id) => format!("steam://validate/{id}"),
            Self::Install(id) => format!("steam://install/{id}"),
            Self::Uninstall(id) => format!("steam://uninstall/{id}"),
        }
    }
}

/// Where the client stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Stopped,
    /// Started here, `steam.pid` not naming it yet (its runtime and its update come first).
    Starting,
    Answering,
    /// Its process is there, its main thread has not run for `STALL`.
    Stalled,
    /// It ended `CRASHES` times in a row soon after its start: not started again by itself.
    Crashing,
}

/// What is kept of the client between two looks: shared by the clones of a `Client`.
#[derive(Debug, Default)]
struct Watch {
    /// The client started here, and when.
    child: Option<(Child, Instant)>,
    /// Ends in a row soon after the start.
    crashes: u32,
    /// The client's pid, its main thread's activity, since when that activity is the same.
    activity: Option<(u32, u64, Instant)>,
}

/// What starts the client on the dedicated card, as the desktop starts Steam from its entry
/// (`PrefersNonDefaultGPU=true`, `sherlockos-gpu-run`, ADR 0062): `program` before the client's
/// command, and the variables it gives, which a client running there holds (lot Q-321).
///
/// Detroit: Become Human (Proton, native Vulkan, on the RTX of a hybrid laptop) ended at once,
/// `vkGetSwapchainImagesKHR` faulting in `win32u.so` under `winevulkan.so`, when the client ran
/// without them, its own launch options holding the card's variables all the same; started
/// through `sherlockos-gpu-run`, as the desktop's launcher starts it, it ran.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Runner {
    pub program: PathBuf,
    pub env: Vec<(String, String)>,
}

/// The client of a `Steam`, and the variables its games get.
#[derive(Debug, Clone)]
pub struct Client {
    pub steam: Steam,
    /// The variables the client is started with, which its games inherit: the game's journal.
    /// Never MangoHud's, which went to every game (lot Q-321); the card's come from `runner`.
    pub offload: Vec<(String, String)>,
    /// Where `steam` and `flatpak` are looked for.
    pub path: Vec<PathBuf>,
    /// Gives the client's command the environment the interface was started with, before the
    /// interface narrowed its own renderer down (ADR 0018): the games must see every card.
    pub prepare: fn(&mut Command) -> &mut Command,
    /// Where the processes are read: `/proc`, a fake in the tests.
    pub proc: PathBuf,
    /// The session runs in the game mode (`SHERLOCKOS_MODE=game`).
    pub game_mode: bool,
    /// The client started on the dedicated card through it, as on the desktop (lot Q-321).
    pub runner: Option<Runner>,
    watch: Arc<Mutex<Watch>>,
}

impl Client {
    pub fn new(steam: Steam, offload: Vec<(String, String)>) -> Self {
        let path = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_else(|| vec![PathBuf::from("/usr/bin")]);
        Self {
            steam,
            offload,
            path,
            prepare: |command| command,
            proc: PathBuf::from("/proc"),
            game_mode: std::env::var_os("SHERLOCKOS_MODE").is_some_and(|mode| mode == "game"),
            runner: None,
            watch: Arc::default(),
        }
    }

    fn watch(&self) -> std::sync::MutexGuard<'_, Watch> {
        self.watch.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn program(&self, name: &str) -> Option<PathBuf> {
        self.path
            .iter()
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
    }

    /// The command that runs the client with `args`: `steam …` or `flatpak run … …`, through
    /// the `runner` when there is one.
    pub fn command(&self, args: &[&str]) -> Option<Command> {
        let program = self.program(if self.steam.flatpak {
            "flatpak"
        } else {
            "steam"
        })?;
        let mut command = match &self.runner {
            Some(runner) => {
                let mut command = Command::new(&runner.program);
                command.arg(program);
                command
            }
            None => Command::new(program),
        };
        if self.steam.flatpak {
            command.args(["run", FLATPAK]);
        }
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(command)
    }

    /// The process of `~/.steam/steam.pid`, if it is alive and is Steam.
    fn pid(&self) -> Option<u32> {
        let pid = std::fs::read_to_string(self.steam.dot_steam.join("steam.pid"))
            .ok()?
            .trim()
            .parse::<u32>()
            .ok()?;
        let comm = std::fs::read_to_string(self.proc.join(pid.to_string()).join("comm")).ok()?;
        (comm.trim().starts_with("steam") && activity(&self.proc, pid).is_some()).then_some(pid)
    }

    /// Whether the client running was started off the dedicated card: a `runner` is wanted and
    /// the client's environment lacks one of its variables. `false` when it does not run or its
    /// environment cannot be read (lot Q-321).
    pub fn off_its_card(&self) -> bool {
        let Some(runner) = self.runner.as_ref().filter(|r| !r.env.is_empty()) else {
            return false;
        };
        let Some(pid) = self.pid() else {
            return false;
        };
        let Ok(environ) = std::fs::read(self.proc.join(pid.to_string()).join("environ")) else {
            return false;
        };
        let held: Vec<&[u8]> = environ.split(|b| *b == 0).collect();
        !runner.env.iter().all(|(name, value)| {
            let pair = format!("{name}={value}");
            held.contains(&pair.as_bytes())
        })
    }

    /// Whether the client's process is there, answering or not.
    pub fn running(&self) -> bool {
        self.pid().is_some()
    }

    /// Where the client stands now.
    pub fn state(&self) -> State {
        self.state_at(Instant::now())
    }

    /// Where the client stands at `now`: the client started here reaped if it ended, counted as
    /// a crash if that was soon after its start.
    pub fn state_at(&self, now: Instant) -> State {
        let pid = self.pid();
        let mut watch = self.watch();
        if let Some((child, started)) = &mut watch.child
            && let Ok(Some(status)) = child.try_wait()
        {
            let life = now.saturating_duration_since(*started);
            watch.child = None;
            // A child that ends while the client answers only handed it its arguments.
            if pid.is_none() {
                tracing::warn!(?life, %status, "Steam's client ended");
                watch.crashes = if life < SHORT_LIFE {
                    watch.crashes + 1
                } else {
                    0
                };
            }
        }
        let Some(pid) = pid else {
            watch.activity = None;
            return if watch.child.is_some() {
                State::Starting
            } else if watch.crashes >= CRASHES {
                State::Crashing
            } else {
                State::Stopped
            };
        };
        let Some(seen) = activity(&self.proc, pid) else {
            return State::Stopped;
        };
        match watch.activity {
            Some((p, last, since)) if p == pid && last == seen => {
                if now.saturating_duration_since(since) >= STALL {
                    return State::Stalled;
                }
            }
            _ => watch.activity = Some((pid, seen, now)),
        }
        State::Answering
    }

    /// Spawns the client's program with `args`; `keep` keeps the child to watch it, the client
    /// it starts being this one.
    fn spawn(&self, args: &[&str], offload: bool, keep: bool) -> Result<(), Error> {
        let program = if self.steam.flatpak {
            "flatpak"
        } else {
            "steam"
        };
        let mut command = self.command(args).ok_or_else(|| Error::Spawn {
            program: program.into(),
            source: std::io::ErrorKind::NotFound.into(),
        })?;
        if keep {
            self.quiet_settings();
        }
        (self.prepare)(&mut command);
        command.env(BACKGROUND_VAR, "1");
        if offload {
            command.envs(self.offload.iter().map(|(k, v)| (k, v)));
        }
        use std::os::unix::process::CommandExt;
        let child = command
            .process_group(0)
            .spawn()
            .map_err(|source| Error::Spawn {
                program: program.into(),
                source,
            })?;
        if keep {
            let before = self.watch().child.replace((child, Instant::now()));
            reap(before);
        } else {
            // Hands its arguments to the client and ends.
            reap(Some((child, Instant::now())));
        }
        Ok(())
    }

    /// Before the client starts, stopped: in the game mode its toasts for controllers and its
    /// guide button turned off, the user's values put back outside it (issues #956 and #975,
    /// `ops::QUIETED`). A failure only leaves a setting as it is.
    fn quiet_settings(&self) {
        let Some(config) = crate::compat::localconfig(&self.steam) else {
            return;
        };
        for setting in crate::ops::QUIETED {
            let written = if self.game_mode {
                crate::ops::quiet(&config, setting)
            } else {
                crate::ops::restore(&config, setting)
            };
            let name = setting.name;
            match written {
                Ok(true) if self.game_mode => tracing::info!("{name} off"),
                Ok(true) => tracing::info!("{name} as the user left it"),
                Ok(false) => {}
                Err(error) => tracing::warn!("{name} unchanged: {error}"),
            }
        }
    }

    /// Starts the client without a window. Nothing when it runs, is starting, or is hung
    /// (`retry` ends that one).
    pub fn start(&self) -> Result<(), Error> {
        if !matches!(self.state(), State::Stopped | State::Crashing) {
            return Ok(());
        }
        self.spawn(&["-silent", "-cef-disable-gpu"], true, true)
    }

    /// Starts the client unless it crashed `CRASHES` times in a row: what the interface does by
    /// itself, never again until the user retries.
    pub fn start_by_itself(&self) -> Result<(), Error> {
        if self.state() == State::Crashing {
            return Ok(());
        }
        self.start()
    }

    /// The user's « Réessayer »: the crashes forgotten, a hung client ended, the client started.
    pub fn retry(&self) -> Result<(), Error> {
        if self.state() == State::Stalled {
            self.end()?;
        }
        self.watch().crashes = 0;
        self.start()
    }

    /// Stops the client and waits until it is gone: its files can be changed then. Told by
    /// `steam -shutdown`; ended when it is hung or does not stop within `STOP_TIMEOUT`.
    pub fn stop(&self) -> Result<(), Error> {
        let state = self.state();
        // Asked to end: its end is no crash.
        let child = self.watch().child.take();
        let stopped = match state {
            State::Stopped | State::Crashing => Ok(()),
            // Hung, it would not hear `-shutdown`; starting, it has nothing to save yet.
            State::Stalled | State::Starting => self.end_with(child.as_ref()),
            State::Answering => match self.spawn(&["-shutdown"], false, false) {
                Err(error) => Err(error),
                Ok(()) => {
                    let start = Instant::now();
                    loop {
                        if !self.running() {
                            break Ok(());
                        }
                        if start.elapsed() > STOP_TIMEOUT {
                            tracing::warn!(?STOP_TIMEOUT, "Steam's client did not stop: ended");
                            break self.end_with(child.as_ref());
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            },
        };
        reap(child);
        stopped
    }

    /// Ends the client: `SIGTERM`, then `SIGKILL` after `TERM_TIMEOUT`.
    fn end(&self) -> Result<(), Error> {
        let child = self.watch().child.take();
        let ended = self.end_with(child.as_ref());
        reap(child);
        ended
    }

    /// Ends the processes of the client: the child started here and what it started, the process
    /// of `steam.pid` and what it started. Nothing else.
    fn end_with(&self, child: Option<&(Child, Instant)>) -> Result<(), Error> {
        let roots: Vec<u32> = child
            .map(|(c, _)| c.id())
            .into_iter()
            .chain(self.pid())
            .collect();
        let pids = tree(&self.proc, &roots);
        signal(&pids, libc::SIGTERM);
        let start = Instant::now();
        while pids.iter().any(|p| alive(&self.proc, *p)) {
            if start.elapsed() > TERM_TIMEOUT {
                signal(&pids, libc::SIGKILL);
                std::thread::sleep(Duration::from_millis(250));
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.watch().activity = None;
        if self.running() {
            return Err(Error::Stuck);
        }
        Ok(())
    }

    /// Hands the client an address; it starts first if needed, silent.
    pub fn open(&self, address: Address) -> Result<(), Error> {
        let url = address.url();
        if self.running() {
            self.spawn(&[&url], true, false)
        } else {
            self.spawn(&["-silent", "-cef-disable-gpu", &url], true, true)
        }
    }
}

/// Waits for a child that is no longer watched, on a thread of its own.
fn reap(child: Option<(Child, Instant)>) {
    if let Some((mut child, _)) = child {
        std::thread::spawn(move || child.wait());
    }
}

/// What a process's main thread did so far: its wake-ups and its time on a processor, which
/// change as long as it runs. `None` when the process is gone or a zombie.
fn activity(proc: &Path, pid: u32) -> Option<u64> {
    let task = proc
        .join(pid.to_string())
        .join("task")
        .join(pid.to_string());
    let stat = std::fs::read_to_string(task.join("stat")).ok()?;
    // After the name in parentheses: the state, then from the 12th field utime and stime.
    let fields: Vec<&str> = stat
        .get(stat.rfind(')')? + 1..)?
        .split_whitespace()
        .collect();
    if matches!(fields.first(), Some(&("Z" | "X" | "x")) | None) {
        return None;
    }
    let time: u64 = fields
        .get(11..13)?
        .iter()
        .map(|f| f.parse::<u64>().unwrap_or(0))
        .sum();
    let status = std::fs::read_to_string(task.join("status")).ok()?;
    let switches: u64 = status
        .lines()
        .filter(|l| l.contains("ctxt_switches:"))
        .filter_map(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        .sum();
    Some(time.wrapping_add(switches))
}

fn alive(proc: &Path, pid: u32) -> bool {
    activity(proc, pid).is_some()
}

/// `roots` and every process under them, read from the parents in `proc`.
pub(crate) fn tree(proc: &Path, roots: &[u32]) -> Vec<u32> {
    let parents: Vec<(u32, u32)> = std::fs::read_dir(proc)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let pid = e.file_name().to_str()?.parse::<u32>().ok()?;
            let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
            let ppid = stat
                .get(stat.rfind(')')? + 1..)?
                .split_whitespace()
                .nth(1)?;
            Some((pid, ppid.parse().ok()?))
        })
        .collect();
    let mut found: Vec<u32> = roots.to_vec();
    let mut at = 0;
    while let Some(&parent) = found.get(at) {
        for (pid, ppid) in &parents {
            if *ppid == parent && !found.contains(pid) {
                found.push(*pid);
            }
        }
        at += 1;
    }
    found.sort_unstable();
    found.dedup();
    found
}

fn signal(pids: &[u32], signal: i32) {
    let me = std::process::id();
    for &pid in pids.iter().filter(|&&p| p > 1 && p != me) {
        let Ok(pid) = i32::try_from(pid) else {
            continue;
        };
        // SAFETY: `kill` takes a pid and a signal number, no memory; a pid gone since, or not
        // the user's, is only an error.
        let _ = unsafe { libc::kill(pid, signal) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_carry_only_the_id() {
        assert_eq!(Address::Run(620).url(), "steam://rungameid/620");
        assert_eq!(Address::Validate(7).url(), "steam://validate/7");
        assert_eq!(Address::Install(1).url(), "steam://install/1");
        assert_eq!(Address::Uninstall(1).url(), "steam://uninstall/1");
    }

    #[test]
    fn not_running_without_its_pid_file() {
        let dir = std::env::temp_dir().join(format!("games-client-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let steam = Steam {
            root: dir.join("Steam"),
            dot_steam: dir.clone(),
            flatpak: false,
        };
        let mut client = Client::new(steam, Vec::new());
        client.path = vec![dir.join("bin")];
        assert!(!client.running());
        // The pid of this test is not Steam's.
        std::fs::write(dir.join("steam.pid"), std::process::id().to_string()).unwrap();
        assert!(!client.running());
        assert!(client.command(&["-silent"]).is_none());
        assert!(client.stop().is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A client in a temporary home, its program `steam` the script `body`.
    fn fake(name: &str, body: &str) -> (Client, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("games-client-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let program = dir.join("bin/steam");
        std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let steam = Steam {
            root: dir.join("Steam"),
            dot_steam: dir.clone(),
            flatpak: false,
        };
        let mut client = Client::new(steam, Vec::new());
        client.path = vec![dir.join("bin")];
        (client, dir)
    }

    /// Waits until the client started here is no longer starting.
    fn settled(client: &Client) -> State {
        let start = Instant::now();
        loop {
            let state = client.state();
            if state != State::Starting || start.elapsed() > Duration::from_secs(10) {
                return state;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Issue #863: a client dying a few seconds after each start was started again every
    /// minute, without end.
    #[test]
    fn a_client_that_crashes_twice_is_not_started_again_by_itself() {
        let (client, dir) = fake(
            "crash",
            "echo start >> \"$(dirname \"$0\")/starts\"\nexit 1",
        );
        let starts =
            || std::fs::read_to_string(dir.join("bin/starts")).map_or(0, |s| s.lines().count());
        client.start_by_itself().unwrap();
        assert_eq!(settled(&client), State::Stopped, "one crash only");
        client.start_by_itself().unwrap();
        assert_eq!(settled(&client), State::Crashing);
        // The next minute's start: nothing.
        client.start_by_itself().unwrap();
        assert_eq!(client.state(), State::Crashing);
        assert_eq!(starts(), 2);
        // « Réessayer »: started again, the crashes forgotten.
        client.retry().unwrap();
        assert_eq!(settled(&client), State::Stopped);
        assert_eq!(starts(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Issues #956 and #975: in the game mode, the client reads its settings with its toasts for
    /// controllers and its guide button already off; on the desktop, as the user left them.
    #[test]
    fn the_client_starts_with_its_controller_toasts_and_guide_button_off_in_the_game_mode() {
        let (mut client, dir) = fake(
            "toasts",
            "cp \"$(dirname \"$0\")/../Steam/userdata/7/config/localconfig.vdf\" \
             \"$(dirname \"$0\")/seen\"",
        );
        let config = dir.join("Steam/userdata/7/config/localconfig.vdf");
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, "\"UserLocalConfigStore\"\n{\n}\n").unwrap();
        let seen = |client: &Client| {
            // `retry`: a second end soon after its start is no crash to stop for here.
            client.retry().unwrap();
            assert_ne!(settled(client), State::Starting);
            crate::steam::document(&dir.join("bin/seen"))
                .expect("the client started")
                .value
        };
        let at = |doc: &crate::vdf::Vdf, path: &[&str]| doc.text_at(path).map(str::to_owned);
        let toasts = ["system", "ControllerConnectNotificationToast"];
        let guide = ["Controller_CheckGuideButton"];
        client.game_mode = true;
        let doc = seen(&client);
        assert_eq!(at(&doc, &toasts).as_deref(), Some("0"));
        assert_eq!(at(&doc, &guide).as_deref(), Some("0"), "issue #975");
        client.game_mode = false;
        let doc = seen(&client);
        assert_eq!(at(&doc, &toasts), None);
        assert_eq!(at(&doc, &guide), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Issue #863: a client that hung after a crash kept its process, was taken for running,
    /// and « Annuler » waited 40 s for it to stop before failing.
    #[test]
    fn a_hung_client_is_seen_and_ended() {
        // `steam` that ignores `SIGTERM` and sleeps in a read that never ends: its main thread
        // never runs again.
        let (client, dir) = fake("hung", "trap '' TERM\nread line");
        let mut hung = Command::new(dir.join("bin/steam"))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        std::fs::write(dir.join("steam.pid"), hung.id().to_string()).unwrap();
        // An unrelated process of the user's: left alone.
        let mut other = Command::new("sleep").arg("30").spawn().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(client.running());
        assert_eq!(
            client.state(),
            State::Answering,
            "given the benefit of the doubt"
        );
        let now = Instant::now();
        assert_eq!(client.state_at(now + STALL / 2), State::Answering);
        assert_eq!(client.state_at(now + STALL), State::Stalled);
        // Its last look at it `STALL` ago: `stop` ends it without asking it.
        if let Some((_, _, since)) = &mut client.watch().activity {
            *since = now.checked_sub(STALL).unwrap();
        }
        let asked = Instant::now();
        client.stop().unwrap();
        assert!(asked.elapsed() < STOP_TIMEOUT, "not told to shut down");
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(hung.wait().unwrap().signal(), Some(libc::SIGKILL));
        assert!(!client.running());
        assert_eq!(client.state(), State::Stopped);
        assert!(
            other.try_wait().unwrap().is_none(),
            "only Steam's processes"
        );
        other.kill().unwrap();
        other.wait().unwrap();
        drop(hung.stdin.take());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Lot Q-321: Detroit: Become Human ended at once in the game mode, Steam's client started
    /// there without the dedicated card's variables, and ran when the client was started as the
    /// desktop starts it, through `sherlockos-gpu-run`. The client now starts through its
    /// runner, and one running without its variables is seen.
    #[test]
    fn the_client_starts_through_its_runner_and_one_off_its_card_is_seen() {
        use std::os::unix::fs::PermissionsExt;
        let (mut client, dir) = fake(
            "runner",
            "here=\"$(dirname \"$0\")\"\nprintf '%s\\n' \"$@\" > \"$here/args\"\n\
             env > \"$here/env.part\" && mv \"$here/env.part\" \"$here/env\"",
        );
        let runner = dir.join("gpu-run");
        std::fs::write(
            &runner,
            "#!/bin/sh\nexport __NV_PRIME_RENDER_OFFLOAD=1\nexec \"$@\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&runner, std::fs::Permissions::from_mode(0o755)).unwrap();
        let nv = ("__NV_PRIME_RENDER_OFFLOAD".to_owned(), "1".to_owned());
        client.runner = Some(Runner {
            program: runner.clone(),
            env: vec![nv.clone()],
        });
        let command = client.command(&["-silent"]).unwrap();
        assert_eq!(command.get_program(), runner.as_os_str());
        client.open(Address::Run(1_222_140)).unwrap();
        let start = Instant::now();
        let env = loop {
            if let Ok(env) = std::fs::read_to_string(dir.join("bin/env")) {
                break env;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "never started");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(
            env.lines().any(|l| l == "__NV_PRIME_RENDER_OFFLOAD=1"),
            "{env}"
        );
        let args = std::fs::read_to_string(dir.join("bin/args")).unwrap();
        assert!(
            args.lines().any(|l| l == "steam://rungameid/1222140"),
            "{args}"
        );

        // A client someone started without the variables (a terminal): off its card. One
        // started with them, or without a runner wanted: not.
        let idle = dir.join("idle/steam");
        std::fs::create_dir_all(idle.parent().unwrap()).unwrap();
        std::fs::write(&idle, "#!/bin/sh\nread line\n").unwrap();
        std::fs::set_permissions(&idle, std::fs::Permissions::from_mode(0o755)).unwrap();
        let running = |with: bool| {
            let mut command = Command::new(&idle);
            command.stdin(Stdio::piped()).env_remove(&nv.0);
            if with {
                command.env(&nv.0, &nv.1);
            }
            let child = command.spawn().unwrap();
            std::fs::write(dir.join("steam.pid"), child.id().to_string()).unwrap();
            std::thread::sleep(Duration::from_millis(200));
            child
        };
        let end = |mut child: Child| {
            child.kill().unwrap();
            child.wait().unwrap();
        };
        let off = running(false);
        assert!(client.running());
        assert!(client.off_its_card(), "started without the variables");
        let runner_wanted = client.runner.take();
        assert!(!client.off_its_card(), "no runner on this machine");
        client.runner = runner_wanted;
        end(off);
        let on = running(true);
        assert!(client.running());
        assert!(!client.off_its_card(), "started with them");
        end(on);
        assert!(!client.off_its_card(), "not running");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_tree_follows_the_parents() {
        let dir = std::env::temp_dir().join(format!("games-client-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (pid, ppid) in [(10, 1), (11, 10), (12, 11), (13, 1), (14, 12)] {
            let at = dir.join(pid.to_string());
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join("stat"), format!("{pid} (steam (x)) S {ppid} 0 0")).unwrap();
        }
        assert_eq!(tree(&dir, &[10]), [10, 11, 12, 14]);
        assert_eq!(tree(&dir, &[]), Vec::<u32>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
