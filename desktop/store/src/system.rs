//! What Supplies reads and runs outside itself (lot ST-05): the programs, the files of the
//! session, and a bounded run of a program. Every path is a field, so that the tests stand in
//! fakes for `flatpak` and `curl` and keep the settings and the cache in a folder of their own.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The programs and files Supplies uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// `flatpak`: the sandbox of a Flathub application (`remote-info --show-metadata`).
    pub flatpak: OsString,
    /// `curl`: the screenshots, from Flathub's mirror only.
    pub curl: OsString,
    /// What opens a homepage in the default browser.
    pub open: OsString,
    /// The settings: `$XDG_CONFIG_HOME/sherlockos/store.conf`; none without a home.
    pub settings: Option<PathBuf>,
    /// The screenshots kept: `$XDG_CACHE_HOME/sherlockos/store/screenshots`.
    pub screenshots: Option<PathBuf>,
    /// `sherlockos-update`, whose `app plan` plans an installation or a removal (lot ST-05b).
    pub update: OsString,
    /// The applications « Découvrir » puts forward (lot ST-06b).
    pub featured: PathBuf,
    /// The state of `sherlockos-update`'s last run, `plan` beside it (lot ST-06).
    pub update_state: PathBuf,
    /// The state of the last run of `sherlockos-app@`: `/var/lib/sherlockos-update/app`.
    pub app_state: PathBuf,
    /// The bus systemd and NetworkManager are on: the system's when none.
    pub bus: Option<String>,
}

impl Paths {
    /// The session's: the programs on `PATH`, the folders of the XDG variables, else the home's.
    pub fn session() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let home = var("HOME").map(PathBuf::from);
        let config = var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".config")));
        let cache = var("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".cache")));
        Self {
            flatpak: OsString::from("flatpak"),
            curl: OsString::from("curl"),
            open: OsString::from("xdg-open"),
            settings: config.map(|c| c.join("sherlockos/store.conf")),
            screenshots: cache.map(|c| c.join("sherlockos/store/screenshots")),
            update: OsString::from("/usr/lib/sherlockos/sherlockos-update"),
            featured: PathBuf::from("/usr/share/sherlockos/store/featured.conf"),
            update_state: PathBuf::from("/var/lib/sherlockos-update/state"),
            app_state: PathBuf::from("/var/lib/sherlockos-update/app"),
            bus: None,
        }
    }

    /// Everything under `dir`, the programs given: for the tests. `sherlockos-update` is
    /// `dir/bin/sherlockos-update`, and the bus one that is not there: never the system's.
    pub fn under(dir: &Path, flatpak: &Path, curl: &Path) -> Self {
        Self {
            flatpak: flatpak.into(),
            curl: curl.into(),
            open: OsString::from("true"),
            settings: Some(dir.join("config/sherlockos/store.conf")),
            screenshots: Some(dir.join("cache/sherlockos/store/screenshots")),
            update: dir.join("bin/sherlockos-update").into(),
            featured: dir.join("featured.conf"),
            update_state: dir.join("state/state"),
            app_state: dir.join("state/app"),
            bus: Some(format!("unix:path={}", dir.join("no-bus").display())),
        }
    }
}

/// What a program said: whether it succeeded, its output (at most the bytes asked), its errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Most bytes kept of what a program writes on its error output.
const MOST_ERROR: u64 = 4096;

/// Runs `program args` with `LC_ALL=C`, no input, for `timeout` at most (then killed), keeping
/// `most` bytes of its output. `None` when it does not start or is killed. Blocking: a task
/// runs it.
pub fn run(program: &OsString, args: &[&str], timeout: Duration, most: u64) -> Option<Output> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| tracing::warn!(?program, %error, "did not start"))
        .ok()?;
    let stdout = child.stdout.take()?;
    let stderr = child.stderr.take()?;
    let out = std::thread::spawn(move || bounded(stdout, most));
    let err = std::thread::spawn(move || bounded(stderr, MOST_ERROR));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                // Its readers are left to end with whatever still holds the pipes.
                tracing::warn!(?program, "stopped: it took too long");
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    Some(Output {
        success: status.success(),
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    })
}

/// At most `most` bytes of `from`, the rest read and dropped so that the program never blocks.
fn bounded(from: impl Read, most: u64) -> String {
    let mut from = from;
    let mut kept = Vec::new();
    let _ = from.by_ref().take(most).read_to_end(&mut kept);
    let _ = std::io::copy(&mut from, &mut std::io::sink());
    String::from_utf8_lossy(&kept).into_owned()
}

/// Opens `url` in the default browser, without waiting for it: whether it started.
pub fn open(program: &OsString, url: &str) -> bool {
    let started = Command::new(program)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("open".into())
                .spawn(move || child.wait());
            true
        }
        Err(error) => {
            tracing::warn!(%error, "the browser did not start");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_bounded_in_bytes_and_in_time() {
        let sh = OsString::from("sh");
        let said = run(
            &sh,
            &["-c", "yes | head -c 100000"],
            Duration::from_secs(5),
            10,
        )
        .unwrap();
        assert!(said.success);
        assert_eq!(said.stdout, "y\ny\ny\ny\ny\n");
        let slow = run(&sh, &["-c", "sleep 5"], Duration::from_millis(100), 10);
        assert_eq!(slow, None, "killed");
        let failed = run(
            &sh,
            &["-c", "echo no >&2; exit 3"],
            Duration::from_secs(5),
            10,
        )
        .unwrap();
        assert!(!failed.success);
        assert_eq!(failed.stderr, "no\n");
        assert!(
            run(
                &OsString::from("/nonexistent"),
                &[],
                Duration::from_secs(1),
                1
            )
            .is_none()
        );
    }
}
