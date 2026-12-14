//! « Mises à jour » (lot ST-06): the store has no update path of its own (ADR 0065); it reads
//! what Control Room reads, `sherlockos-update`'s state (`/var/lib/sherlockos-update/state`, its
//! `plan` beside it: `name old new` per package of the last check), says how many updates wait
//! and which of the catalog's applications they bring, and asks flatpak which of Flathub's
//! applications have a newer version (`flatpak remote-ls --updates`, which needs the network).
//! Its button opens Control Room's page. Also the refresh of Flathub's catalog when it is older
//! than a day (`flatpak update --appstream`, which polkit allows an active session).

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use crate::system::{self, Paths};

/// What the last run of `sherlockos-update` found or did (`result`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    /// Updates wait, to install in Control Room.
    Available,
    /// Downloaded, to install at the next restart or now.
    Ready,
    /// Installed, a restart asked.
    Installed,
    /// Held, waiting, failed, rolled back: Control Room says why.
    Problem,
    /// No release followed yet.
    NoRelease,
}

/// A package of the last check's plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub name: String,
    pub old: String,
    pub new: String,
}

/// The state, read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct System {
    /// None before any run.
    pub outcome: Option<Outcome>,
    pub available: u32,
    pub restart: bool,
    /// The last update of Flathub's applications failed (`flatpak=failed`).
    pub flatpak_failed: bool,
    /// When it was written: `2026-12-14T03:00:12Z`.
    pub checked: Option<String>,
    pub plan: Vec<Planned>,
}

/// What « Mises à jour » shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Updates {
    pub system: System,
    /// The Flathub applications with a newer version, by id; none when flatpak could not say
    /// (offline).
    pub flathub: Option<Vec<String>>,
}

/// Most bytes and lines read of the state and the plan.
const MOST_BYTES: u64 = 256 * 1024;
const MOST_LINES: usize = 4096;
/// How long flatpak may take.
const TIMEOUT: Duration = Duration::from_secs(60);

fn read(path: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MOST_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

pub fn parse_state(text: &str) -> System {
    let values: HashMap<&str, &str> = text
        .lines()
        .take(MOST_LINES)
        .filter_map(|l| l.split_once('='))
        .collect();
    System {
        outcome: values.get("result").map(|result| match *result {
            "up-to-date" => Outcome::UpToDate,
            "available" => Outcome::Available,
            "ready" => Outcome::Ready,
            "installed" => Outcome::Installed,
            "no-release" => Outcome::NoRelease,
            _ => Outcome::Problem,
        }),
        available: values
            .get("available")
            .and_then(|n| n.parse().ok())
            .unwrap_or(0),
        restart: values.get("restart") == Some(&"yes"),
        flatpak_failed: values.get("flatpak") == Some(&"failed"),
        checked: values
            .get("checked")
            .filter(|c| c.len() <= 32)
            .map(|c| (*c).to_owned()),
        plan: Vec::new(),
    }
}

pub fn parse_plan(text: &str) -> Vec<Planned> {
    text.lines()
        .take(MOST_LINES)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (name, old, new) = (words.next()?, words.next()?, words.next()?);
            Some(Planned {
                name: name.to_owned(),
                old: old.to_owned(),
                new: new.to_owned(),
            })
        })
        .collect()
}

/// The ids flatpak lists, one per line: application ids only.
pub fn parse_ids(text: &str) -> Vec<String> {
    text.lines()
        .take(MOST_LINES)
        .map(str::trim)
        .filter(|id| {
            id.len() <= 255
                && id.split('.').count() >= 3
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
        .map(str::to_owned)
        .collect()
}

/// Reads the state and asks flatpak. Blocking: a task runs it.
pub fn read_updates(paths: &Paths, online: bool) -> Updates {
    let mut system = read(&paths.update_state)
        .map(|t| parse_state(&t))
        .unwrap_or_default();
    if let Some(plan) = read(&paths.update_state.with_file_name("plan")) {
        system.plan = parse_plan(&plan);
    }
    let flathub = match online {
        true => {
            let args = [
                "remote-ls",
                "--updates",
                "--system",
                "--app",
                "--columns=application",
            ];
            system::run(&paths.flatpak, &args, TIMEOUT, MOST_BYTES)
                .filter(|said| said.success)
                .map(|said| parse_ids(&said.stdout))
        }
        false => None,
    };
    Updates { system, flathub }
}

/// Refreshes Flathub's catalog of the system: whether flatpak did it. Blocking.
pub fn refresh_flathub(paths: &Paths) -> bool {
    let args = ["update", "--appstream", "--system", "flathub"];
    let said = system::run(&paths.flatpak, &args, TIMEOUT, 64 * 1024);
    let done = said.as_ref().is_some_and(|s| s.success);
    if !done {
        tracing::info!(?said, "Flathub's catalog was not refreshed");
    }
    done
}

/// Whether Flathub's catalog, written at `updated`, is older than `age` (or missing).
pub fn older_than(updated: Option<std::time::SystemTime>, age: Duration) -> bool {
    updated
        .and_then(|time| time.elapsed().ok())
        .is_none_or(|elapsed| elapsed > age)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_and_the_plan_as_control_room_reads_them() {
        let system = parse_state(
            "checked=2026-12-14T03:00:12Z\nresult=available\navailable=12\nflatpak=failed\n",
        );
        assert_eq!(system.outcome, Some(Outcome::Available));
        assert_eq!(system.available, 12);
        assert!(system.flatpak_failed && !system.restart);
        assert_eq!(parse_state("result=held\n").outcome, Some(Outcome::Problem));
        assert_eq!(parse_state("").outcome, None);
        let plan = parse_plan("gimp 3.0.6-1 3.0.8-1\nbroken\n");
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].new, "3.0.8-1");
        assert_eq!(
            parse_ids("com.spotify.Client\nnot an id\n../x\norg.gimp.GIMP\n"),
            ["com.spotify.Client", "org.gimp.GIMP"]
        );
        let day = Duration::from_secs(86_400);
        assert!(older_than(None, day));
        assert!(!older_than(Some(std::time::SystemTime::now()), day));
    }
}
