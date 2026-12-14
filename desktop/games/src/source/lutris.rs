//! Lutris as a source of games (ADR 0044): its installed games from its own listing
//! (`lutris --list-games --installed --json`), launched by `lutris:rungame/<slug>`. It neither
//! installs nor removes from our interface.
//!
//! The game running (lot G-14e): Lutris writes no state while a game runs, but gives every
//! process it starts for one `LUTRIS_GAME_UUID` (its run) and `GAME_NAME` (the game's name,
//! `configure_game`). The user's processes that carry both are that game's: « Revenir au jeu »,
//! « Quitter le jeu » (`SIGTERM`) and the card read back go through them. The name is matched
//! with the listing's, read last.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;

use super::{Capabilities, Error, Id, Install, LastPlayed, Launch, Listed, Places, Played, Source};

pub const KEY: &str = "lutris";
pub const FLATPAK: &str = "net.lutris.Lutris";

/// A Lutris slug: `[a-z0-9-]`, 1 to 128, not starting with `-`.
pub fn valid(local: &str) -> bool {
    (1..=128).contains(&local.len())
        && !local.starts_with('-')
        && local
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Bytes read of a process's environment, at most.
const MAX_ENVIRON: u64 = 256 * 1024;
/// Processes looked at, at most, in one reading of `/proc`.
const MAX_PROCESSES: usize = 100_000;

#[derive(Debug, Clone)]
pub struct Lutris {
    places: Places,
    install: Install,
    /// The games of the last listing, by slug and name: who a running game's name is.
    names: Arc<Mutex<Vec<(String, String)>>>,
}

/// The game a process's environment says Lutris started it for: its `GAME_NAME`, when it
/// carries a `LUTRIS_GAME_UUID` too.
fn game_of(environ: &[u8]) -> Option<String> {
    let (mut run, mut name) = (false, None);
    for variable in environ.split(|b| *b == 0) {
        if variable.starts_with(b"LUTRIS_GAME_UUID=") {
            run = true;
        } else if let Some(value) = variable.strip_prefix(b"GAME_NAME=") {
            name = Some(String::from_utf8_lossy(value).into_owned());
        }
    }
    name.filter(|n| run && !n.is_empty())
}

/// The processes of the user `uid` under `proc` (`/proc`) that Lutris started for a game, with
/// the game's name, by pid.
pub fn processes(proc: &Path, uid: u32) -> Vec<(String, u32)> {
    use std::io::Read as _;
    use std::os::unix::fs::MetadataExt as _;
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(proc) else {
        return found;
    };
    for entry in entries.take(MAX_PROCESSES).flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if std::fs::metadata(entry.path()).ok().map(|m| m.uid()) != Some(uid) {
            continue;
        }
        let mut environ = Vec::new();
        let read = std::fs::File::open(entry.path().join("environ"))
            .and_then(|f| f.take(MAX_ENVIRON).read_to_end(&mut environ));
        if read.is_ok()
            && let Some(name) = game_of(&environ)
        {
            found.push((name, pid));
        }
    }
    found.sort_unstable_by_key(|(_, pid)| *pid);
    found
}

/// The user running this program.
fn own_uid() -> u32 {
    // SAFETY: getuid has no precondition and cannot fail.
    unsafe { libc::getuid() }
}

impl Lutris {
    pub fn find(places: &Places) -> Option<Self> {
        let install =
            if places.program("lutris").is_some() && places.data_home.join("lutris").is_dir() {
                Install::Native
            } else {
                places.flatpak(FLATPAK).map(|_| Install::Flatpak)?
            };
        Some(Self {
            places: places.clone(),
            install,
            names: Arc::default(),
        })
    }

    /// The name of the game `id`, from the last listing.
    fn name_of(&self, id: &Id) -> Option<String> {
        if id.source() != KEY {
            return None;
        }
        let names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        names
            .iter()
            .find(|(slug, _)| slug == id.local())
            .map(|(_, name)| name.clone())
    }

    /// The game running among `processes`, by its name in the last listing.
    fn running_in(&self, processes: &[(String, u32)]) -> Option<Id> {
        let names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        processes.iter().find_map(|(name, _)| {
            names
                .iter()
                .find(|(_, n)| n == name)
                .map(|(slug, _)| Id::new(KEY, slug))
        })
    }
}

/// The games of Lutris' JSON listing, which may follow a line or two of its log.
pub fn parse(text: &str, install: Install) -> Vec<Listed> {
    let games = text
        .find('[')
        .and_then(|at| serde_json::from_str::<Vec<Value>>(&text[at..]).ok())
        .unwrap_or_default();
    let shown = |v: &Value| match v {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    games
        .iter()
        .filter_map(|game| {
            let slug = game["slug"].as_str().filter(|s| valid(s))?;
            Some(Listed {
                id: Id::new(KEY, slug),
                name: game["name"].as_str().unwrap_or(slug).to_owned(),
                installed: true,
                size: None,
                last_played: shown(&game["lastplayed"]).map(LastPlayed::Text),
                playtime: shown(&game["playtime"]).map(Played::Text),
                install,
            })
        })
        .collect()
}

impl Source for Lutris {
    fn key(&self) -> &'static str {
        KEY
    }

    fn install(&self) -> Install {
        self.install
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            ..Capabilities::default()
        }
    }

    fn games(&self) -> Vec<Listed> {
        let listing = ["--list-games", "--installed", "--json"];
        let text = match self.install {
            Install::Native => self
                .places
                .program("lutris")
                .and_then(|p| super::output(&self.places, &p, &listing)),
            Install::Flatpak => self.places.program("flatpak").and_then(|p| {
                let mut args = vec!["run", FLATPAK];
                args.extend(listing);
                super::output(&self.places, &p, &args)
            }),
        };
        let games = text.map(|t| parse(&t, self.install)).unwrap_or_default();
        let names = games
            .iter()
            .map(|g| (g.id.local().to_owned(), g.name.clone()))
            .collect();
        *self.names.lock().unwrap_or_else(PoisonError::into_inner) = names;
        games
    }

    /// The game whose processes carry Lutris' marks (lot G-14e).
    fn running(&self) -> Option<Id> {
        self.running_in(&processes(Path::new("/proc"), own_uid()))
    }

    /// The processes Lutris started for `id`.
    fn processes(&self, id: &Id) -> Vec<u32> {
        let Some(name) = self.name_of(id) else {
            return Vec::new();
        };
        processes(Path::new("/proc"), own_uid())
            .into_iter()
            .filter(|(n, _)| *n == name)
            .map(|(_, pid)| pid)
            .collect()
    }

    /// Ends the processes Lutris started for `id`, as its « Stop » does.
    fn stop(&self, id: &Id) -> Result<(), Error> {
        super::terminate(id, &self.processes(id))
    }

    fn name(&self) -> &'static str {
        "Lutris"
    }

    fn launcher(&self) -> Option<Launch> {
        self.places
            .launcher(self.install, "lutris", FLATPAK, Vec::new())
            .ok()
    }

    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        if id.source() != KEY || !valid(id.local()) {
            return Err(Error::NotFound(id.to_string()));
        }
        let address = format!("lutris:rungame/{}", id.local());
        self.places
            .launcher(self.install, "lutris", FLATPAK, vec![address])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_its_listing_after_its_log() {
        let text = "2026-11-28 INFO Startup\n[{\"slug\": \"celeste\", \"name\": \"Celeste\", \
                    \"playtime\": \"1:30:00\", \"lastplayed\": 1795000000}, \
                    {\"slug\": \"--evil\", \"name\": \"Evil\"}]";
        let games = parse(text, Install::Native);
        assert_eq!(
            games.len(),
            1,
            "a slug that could pass for an option is left out"
        );
        assert_eq!(games[0].id.as_str(), "lutris:celeste");
        assert_eq!(games[0].playtime, Some(Played::Text("1:30:00".into())));
        assert_eq!(
            games[0].last_played,
            Some(LastPlayed::Text("1795000000".into()))
        );
        assert!(parse("no listing", Install::Native).is_empty());
    }

    /// Lot G-14e: the game running by the marks Lutris gives its processes, named as in the
    /// listing; a process without the run's mark, or another user's, is not one.
    #[test]
    fn the_game_running_by_its_processes_marks() {
        use std::os::unix::fs::MetadataExt as _;
        let dir = std::env::temp_dir().join(format!("games-lutris-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let process = |pid: u32, environ: &[u8]| {
            let at = dir.join(pid.to_string());
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join("environ"), environ).unwrap();
        };
        process(
            4100,
            b"HOME=/h\0LUTRIS_GAME_UUID=1f0c\0GAME_NAME=Celeste\0GAME_DIRECTORY=/g\0",
        );
        process(4101, b"GAME_NAME=Celeste\0LUTRIS_GAME_UUID=1f0c\0");
        process(4200, b"GAME_NAME=Celeste\0");
        std::fs::create_dir_all(dir.join("self")).unwrap();
        let uid = std::fs::metadata(&dir).unwrap().uid();
        let found = processes(&dir, uid);
        assert_eq!(
            found,
            [("Celeste".to_owned(), 4100), ("Celeste".to_owned(), 4101)]
        );
        assert!(
            processes(&dir, uid.wrapping_add(1)).is_empty(),
            "another user's"
        );
        let places = Places::at(&dir, &dir, &dir);
        let lutris = Lutris {
            places,
            install: Install::Native,
            names: Arc::new(Mutex::new(vec![(
                String::from("celeste"),
                String::from("Celeste"),
            )])),
        };
        assert_eq!(lutris.running_in(&found), Some(Id::new(KEY, "celeste")));
        assert_eq!(lutris.running_in(&[("Other".into(), 1)]), None);
        assert_eq!(
            lutris.name_of(&Id::new(KEY, "celeste")).as_deref(),
            Some("Celeste")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
