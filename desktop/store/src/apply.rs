//! Applying a plan (lot ST-05b): its unit, `sherlockos-app@….service`, started through systemd's
//! D-Bus API (`StartUnit(<unit>, "replace")` on `org.freedesktop.systemd1.Manager`, the system
//! bus) with the flag that lets polkit ask the administrator's password
//! (`50-sherlockos-app.rules`, `auth_admin_keep`); then its run followed in
//! `/var/lib/sherlockos-update/app`, which every user may read. The run is the system's: closing
//! the window never stops pacman nor flatpak. Before the password, NetworkManager says whether the
//! computer is online. And a Flatpak's data, `~/.var/app/<id>`, weighed and deleted as the user,
//! when the removal's box asks it.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use zbus::blocking::{Connection, Proxy};
use zbus::proxy::MethodFlags;

use crate::system::Paths;

/// Why a unit did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// polkit said no: the password was not given, or the dialog closed.
    Denied,
    /// The bus or systemd failed.
    Failed,
}

fn connect(paths: &Paths) -> zbus::Result<Connection> {
    match &paths.bus {
        Some(address) => zbus::blocking::connection::Builder::address(address.as_str())?.build(),
        None => Connection::system(),
    }
}

/// Starts `unit`, polkit asking the password first: when this returns, the unit's job is
/// queued. Blocking for as long as the password is asked: a task runs it.
pub fn start(paths: &Paths, unit: &str) -> Result<(), StartError> {
    let call = || -> zbus::Result<()> {
        let bus = connect(paths)?;
        let manager = Proxy::new(
            &bus,
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
        )?;
        let _: Option<zbus::zvariant::OwnedObjectPath> = manager.call_with_flags(
            "StartUnit",
            MethodFlags::AllowInteractiveAuth.into(),
            &(unit, "replace"),
        )?;
        Ok(())
    };
    match call() {
        Ok(()) => Ok(()),
        Err(zbus::Error::MethodError(name, said, _))
            if matches!(
                name.as_str(),
                "org.freedesktop.DBus.Error.AccessDenied"
                    | "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired"
            ) =>
        {
            tracing::info!(%unit, ?said, "polkit refused the unit");
            Err(StartError::Denied)
        }
        Err(error) => {
            tracing::warn!(%unit, %error, "the unit was not started");
            Err(StartError::Failed)
        }
    }
}

/// Whether the computer is online, as NetworkManager says it (`Connectivity`: 4 full, 3 a
/// portal, 2 limited, 1 none). Without NetworkManager, or when it does not know (0), it is
/// taken as online: the plan's own errors say the rest.
pub fn online(paths: &Paths) -> bool {
    let read = || -> zbus::Result<u32> {
        let bus = connect(paths)?;
        let manager = Proxy::new(
            &bus,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
        )?;
        manager.get_property("Connectivity")
    };
    !matches!(read(), Ok(1 | 2))
}

/// Where a run is (`step`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Check,
    Install,
    Remove,
    Flatpak,
}

/// Why a run failed, from its `reason` (English, for the journal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Another update, or pacman, holds the lock.
    Busy,
    /// Refused when made again (`refused: <why>`).
    Refused,
    /// The plan is no longer the one shown: plan again.
    Changed,
    /// No snapshot could be taken: nothing changed.
    Snapshot,
    /// pacman failed; the snapshot taken before.
    Pacman(Option<u32>),
    /// Flathub could not install it.
    Flathub,
    /// Flathub gave another commit than the one planned: removed again.
    Commit,
    /// It could not be removed.
    Removal,
    /// Stopped before its end.
    Stopped,
}

impl Failure {
    pub fn of(reason: &str, snapshot: Option<u32>) -> Self {
        if reason.starts_with("busy") {
            Self::Busy
        } else if reason.starts_with("refused") {
            Self::Refused
        } else if reason.contains("plan changed") || reason.contains("plan cannot be made") {
            Self::Changed
        } else if reason.contains("snapshot can be taken") || reason.contains("snapshot before") {
            Self::Snapshot
        } else if reason.starts_with("pacman failed") {
            Self::Pacman(snapshot)
        } else if reason.contains("another commit") {
            Self::Commit
        } else if reason.contains("installed from Flathub") {
            Self::Flathub
        } else if reason.contains("could not be removed") {
            Self::Removal
        } else {
            Self::Stopped
        }
    }
}

/// How a run is, or ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Running(Option<Step>),
    Done,
    Failed(Failure),
}

/// The state of the last run (`/var/lib/sherlockos-update/app`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// When it was written: each step writes it again.
    pub changed: String,
    /// `<source>:<id>`.
    pub app: String,
    pub fingerprint: String,
    pub outcome: Outcome,
}

/// Most bytes of the state read.
const MOST_STATE: u64 = 4096;

/// Reads the state; none when it is not one this store knows.
pub fn parse_run(text: &str) -> Option<Run> {
    let values: HashMap<&str, &str> = text.lines().filter_map(|l| l.split_once('=')).collect();
    let snapshot = values.get("snapshot").and_then(|n| n.parse().ok());
    let outcome = match *values.get("result")? {
        "running" => Outcome::Running(match values.get("step").copied() {
            Some("check") => Some(Step::Check),
            Some("install") => Some(Step::Install),
            Some("remove") => Some(Step::Remove),
            Some("flatpak") => Some(Step::Flatpak),
            _ => None,
        }),
        "done" => Outcome::Done,
        "failed" => Outcome::Failed(Failure::of(
            values.get("reason").copied().unwrap_or_default(),
            snapshot,
        )),
        _ => return None,
    };
    Some(Run {
        changed: values.get("changed")?.to_string(),
        app: values.get("app")?.to_string(),
        fingerprint: values.get("fingerprint")?.to_string(),
        outcome,
    })
}

/// The state of the last run, read now.
pub fn read_run(path: &Path) -> Option<Run> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MOST_STATE)
        .read_to_string(&mut text)
        .ok()?;
    parse_run(&text)
}

/// Most files counted when a Flatpak's data is weighed.
const MOST_FILES: usize = 200_000;

/// A Flatpak's data: `~/.var/app/<id>`, when `id` is an id and the folder a real one.
pub fn data_dir(home: &Path, id: &str) -> Option<PathBuf> {
    let fine = !id.is_empty()
        && id.len() <= 255
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    let dir = home.join(".var/app").join(id);
    let real = std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
    (fine && real).then_some(dir)
}

/// What `dir` holds, in bytes, its links not followed, `MOST_FILES` counted at most.
pub fn weigh(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut left = vec![dir.to_path_buf()];
    while let Some(folder) = left.pop() {
        let Ok(read) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in read.flatten() {
            seen += 1;
            if seen > MOST_FILES {
                return total;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                left.push(entry.path());
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_says_where_the_run_is_and_why_it_failed() {
        let state = "changed=2026-12-14T10:00:00Z\naction=add\napp=arch:gimp\n\
                     fingerprint=0123456789abcdef\nresult=running\nstep=install\nsnapshot=41\n";
        let run = parse_run(state).unwrap();
        assert_eq!(run.app, "arch:gimp");
        assert_eq!(run.outcome, Outcome::Running(Some(Step::Install)));
        let failed = |reason: &str| {
            parse_run(&format!(
                "changed=x\napp=a\nfingerprint=f\nresult=failed\nreason={reason}\nsnapshot=41\n"
            ))
            .unwrap()
            .outcome
        };
        let cases = [
            ("busy: another update or pacman is running", Failure::Busy),
            ("refused: module: nothing changed", Failure::Refused),
            (
                "the plan changed since it was shown: nothing changed, plan again",
                Failure::Changed,
            ),
            (
                "no snapshot can be taken (snapper, configuration root): nothing changed",
                Failure::Snapshot,
            ),
            (
                "pacman failed: the system can go back to snapshot 41",
                Failure::Pacman(Some(41)),
            ),
            (
                "app/a/x86_64/stable could not be installed from Flathub",
                Failure::Flathub,
            ),
            (
                "Flathub gave another commit than the one planned (abc): removed, plan again",
                Failure::Commit,
            ),
            ("app/a/x86_64/stable could not be removed", Failure::Removal),
            (
                "stopped, see journalctl -u 'sherlockos-app@*'",
                Failure::Stopped,
            ),
        ];
        for (reason, failure) in cases {
            assert_eq!(failed(reason), Outcome::Failed(failure), "{reason}");
        }
        assert!(parse_run("result=maybe\n").is_none());
    }

    #[test]
    fn a_flatpaks_data_is_weighed_never_through_a_link() {
        let dir = std::env::temp_dir().join(format!("store-data-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data = dir.join(".var/app/org.a.B");
        std::fs::create_dir_all(data.join("config")).unwrap();
        std::fs::write(data.join("config/a"), [0u8; 1000]).unwrap();
        std::fs::write(data.join("b"), [0u8; 24]).unwrap();
        std::os::unix::fs::symlink("/usr", data.join("usr")).unwrap();
        assert_eq!(data_dir(&dir, "org.a.B"), Some(data.clone()));
        assert_eq!(weigh(&data), 1024);
        assert_eq!(data_dir(&dir, ".."), None);
        assert_eq!(data_dir(&dir, "org.c.D"), None, "nothing there");
        std::os::unix::fs::symlink(&data, dir.join(".var/app/org.e.F")).unwrap();
        assert_eq!(data_dir(&dir, "org.e.F"), None, "a link is not its data");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
