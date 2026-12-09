//! The RSI Launcher as a source of games (lot G-08): Star Citizen, in a Proton prefix
//! (`~/Games/star-citizen`, or the LUG Helper's, its launch script `sc-launch.sh`). SherlockOS's
//! helper `sherlockos-star-citizen` makes it with GE-Proton through umu, installs the official
//! RSI installer, checked against its checksum, and starts the launcher (docs/games.md).
//!
//! The game is listed once the RSI Launcher is in the prefix, and while the helper installs it
//! (its progress, from the state file it writes). The launcher itself, on « Lanceurs », installs
//! it when it is missing and opens it. Star Citizen is started from the RSI Launcher, which signs
//! the player in: « Jouer » opens the launcher, never the game behind its back. While the
//! launcher runs without the game, the launch screen says that it waits for the player
//! (`Starting::Question`); the game runs while a process of the user is `StarCitizen.exe`.
//!
//! An install that failed stays listed, with why (`Status::Failed`, lot G-08b): the helper
//! writes `failed <reason>` in its state file, and the interface offers to try again. Its
//! uninstall is the helper's too: the game's files (about 100 GB) are kept aside for a later
//! install, or removed with everything else (docs/games.md).
//! « Quitter le jeu » ends `StarCitizen.exe`, the launcher kept, as Steam's client is (lot
//! G-14). The play time is the one SherlockOS counts (`played.rs`): the RSI Launcher keeps none
//! on the machine.
//!
//! A Star Citizen that Lutris installed is Lutris' game: this source then stays out.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use super::{
    Capabilities, Details, Error, Fault, Id, Install, Launch, Leftovers, Listed, Places, Progress,
    Runtime, Source, Starting, Status,
};

pub const KEY: &str = "rsi";
/// The one game of this source.
pub const STAR_CITIZEN: &str = "star-citizen";
/// SherlockOS's helper, in the session's search path.
pub const HELPER: &str = "sherlockos-star-citizen";
/// The prefix the LUG Helper proposes, under the home.
pub const DEFAULT_PREFIX: &str = "Games/star-citizen";
/// The launcher, inside the prefix.
pub const LAUNCHER_EXE: &str =
    "drive_c/Program Files/Roberts Space Industries/RSI Launcher/RSI Launcher.exe";
/// The game's folder, inside the prefix: what an uninstall can keep aside.
const GAME_DIR: &str = "drive_c/Program Files/Roberts Space Industries/StarCitizen";
/// The game's main archive, inside the prefix: its size is the game's.
const DATA_P4K: &str = "drive_c/Program Files/Roberts Space Industries/StarCitizen/LIVE/Data.p4k";
/// The launch script the LUG Helper writes, and the helper too, in the same format.
pub const LAUNCH_SCRIPT: &str = "sc-launch.sh";
/// The helper's state while it installs, under the user's data folder.
pub const STATE_FILE: &str = "sherlockos/games/star-citizen-install";
/// The helper's log of its installs and uninstalls, beside it.
pub const INSTALL_LOG: &str = "sherlockos/games/star-citizen-install.log";
/// The marks of the folders an older install left beside the prefix: a Wine prefix of before
/// Proton, the game's files kept by an uninstall.
const OLD_MARKS: [&str; 2] = [".wine-", ".keep-"];
/// Where the LUG Helper writes the prefix it installed, under the user's configuration folder.
const LUG_PREFIX_FILE: &str = "starcitizen-lug/winedir.conf";
/// Bytes read of a small file of this source, at most.
const MAX_SMALL: u64 = 4096;
/// The game's process and the launcher's, as Wine names them (`/proc/<pid>/comm` keeps 15
/// bytes: the launcher's is cut).
const GAME_PROCESS: &str = "StarCitizen.exe";
const LAUNCHER_PROCESS: &str = "RSI Launcher.exe";
/// Processes looked at, at most, in one reading of `/proc`.
const MAX_PROCESSES: usize = 100_000;

/// What this source names a game by: only Star Citizen.
pub fn valid(local: &str) -> bool {
    local == STAR_CITIZEN
}

/// How far the helper's install is, from its state file: `running <pid> <done> <total>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installing {
    pub pid: u32,
    pub done: u64,
    pub total: u64,
}

/// The state file's text, if it says an install runs.
pub fn parse_state(text: &str) -> Option<Installing> {
    let mut words = text.lines().next()?.split_ascii_whitespace();
    if words.next()? != "running" {
        return None;
    }
    let pid = words.next()?.parse().ok().filter(|p| *p != 0)?;
    let done: u64 = words.next()?.parse().ok()?;
    let total: u64 = words.next()?.parse().ok()?;
    Some(Installing {
        pid,
        done: done.min(total),
        total,
    })
}

/// The state file's text, if it says an install failed: `failed <reason>`, the reason one word
/// (an unknown one is `Fault::Other`).
pub fn parse_failure(text: &str) -> Option<Fault> {
    let mut words = text.lines().next()?.split_ascii_whitespace();
    (words.next()? == "failed").then(|| words.next().map_or(Fault::Other, Fault::parse))
}

/// Where the helper's install stands, from its state file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Installing(Installing),
    Failed(Fault),
}

/// A small regular file's text, never through a link.
fn small(path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_SMALL)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// The prefix: the one the LUG Helper wrote, if it is a folder, else `~/Games/star-citizen`.
pub fn prefix(places: &Places) -> PathBuf {
    small(&places.config_home.join(LUG_PREFIX_FILE))
        .and_then(|text| text.lines().next().map(|l| PathBuf::from(l.trim())))
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(|| places.home.join(DEFAULT_PREFIX))
}

/// Whether Lutris installed Star Citizen: its game files are named after the slug.
fn in_lutris(places: &Places) -> bool {
    [
        places.data_home.join("lutris/games"),
        places.config_home.join("lutris/games"),
    ]
    .iter()
    .filter_map(|dir| std::fs::read_dir(dir).ok())
    .flat_map(|entries| entries.take(10_000).flatten())
    .any(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        name.starts_with("star-citizen") && name.ends_with(".yml")
    })
}

/// What runs of Star Citizen among the processes of `proc` that belong to the user `uid`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Running {
    pub game: bool,
    pub launcher: bool,
    /// The game's processes (lot G-14).
    pub pids: Vec<u32>,
}

/// Whether a process named `comm`, started as `first` (the first word of its command line), is
/// the Windows program `exe`.
fn names(comm: &str, first: &str, exe: &str) -> bool {
    let cut = &exe[..exe.len().min(15)];
    let base = first.rsplit(['\\', '/']).next().unwrap_or(first);
    comm.trim_end().eq_ignore_ascii_case(cut) || base.eq_ignore_ascii_case(exe)
}

/// Reads `proc` (`/proc`) for the user `uid`'s processes of Star Citizen and its launcher.
pub fn processes(proc: &Path, uid: u32) -> Running {
    use std::os::unix::fs::MetadataExt as _;
    let mut found = Running::default();
    let Ok(entries) = std::fs::read_dir(proc) else {
        return found;
    };
    for entry in entries.take(MAX_PROCESSES).flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let dir = entry.path();
        if std::fs::metadata(&dir).ok().map(|m| m.uid()) != Some(uid) {
            continue;
        }
        let comm = small(&dir.join("comm")).unwrap_or_default();
        // The command line only of Wine's own loader, which a program can still be named by.
        let cmdline = if comm
            .get(..4)
            .is_some_and(|w| w.eq_ignore_ascii_case("wine"))
        {
            small(&dir.join("cmdline")).unwrap_or_default()
        } else {
            String::new()
        };
        let first = cmdline.split('\0').next().unwrap_or_default();
        if names(&comm, first, GAME_PROCESS) {
            found.game = true;
            if let Ok(pid) = name.to_string_lossy().parse() {
                found.pids.push(pid);
            }
        }
        found.launcher |= names(&comm, first, LAUNCHER_PROCESS);
    }
    found.pids.sort_unstable();
    found
}

/// The user running this program.
fn own_uid() -> u32 {
    // SAFETY: getuid has no precondition and cannot fail.
    unsafe { libc::getuid() }
}

#[derive(Debug, Clone)]
pub struct Rsi {
    places: Places,
    prefix: PathBuf,
    helper: Option<PathBuf>,
}

impl Rsi {
    /// Found where the helper is installed or a prefix holds the RSI Launcher, unless Lutris
    /// installed Star Citizen.
    pub fn find(places: &Places) -> Option<Self> {
        let prefix = prefix(places);
        let helper = places.program(HELPER);
        if in_lutris(places) || (helper.is_none() && !prefix.join(LAUNCHER_EXE).is_file()) {
            return None;
        }
        Some(Self {
            places: places.clone(),
            prefix,
            helper,
        })
    }

    pub fn prefix(&self) -> &Path {
        &self.prefix
    }

    /// Whether the RSI Launcher is in the prefix.
    pub fn launcher_installed(&self) -> bool {
        self.prefix.join(LAUNCHER_EXE).is_file()
    }

    /// The helper's install: under way while its process lives, failed when it said so or
    /// when it died without ending (`Fault::Interrupted`).
    pub fn state(&self) -> Option<State> {
        let text = small(&self.places.data_home.join(STATE_FILE))?;
        if let Some(fault) = parse_failure(&text) {
            return Some(State::Failed(fault));
        }
        let state = parse_state(&text)?;
        Some(if Path::new("/proc").join(state.pid.to_string()).is_dir() {
            State::Installing(state)
        } else {
            State::Failed(Fault::Interrupted)
        })
    }

    /// The helper's install under way: its process alive.
    pub fn installing(&self) -> Option<Installing> {
        match self.state()? {
            State::Installing(installing) => Some(installing),
            State::Failed(_) => None,
        }
    }

    /// Whether the game's folder holds files of the game, beyond the empty `LIVE` the install
    /// makes: the uninstall can keep them.
    fn game_files(&self) -> bool {
        std::fs::read_dir(self.prefix.join(GAME_DIR))
            .into_iter()
            .flat_map(|entries| entries.take(1000).flatten())
            .any(|entry| {
                let path = entry.path();
                !entry.file_type().is_ok_and(|t| t.is_dir())
                    || std::fs::read_dir(&path).is_ok_and(|mut inner| inner.next().is_some())
            })
    }

    /// Whether folders of older installs stand beside the prefix: `<prefix>.wine-<date>`,
    /// `<prefix>.keep-<date>`.
    fn old_installs(&self) -> bool {
        let (Some(parent), Some(name)) = (self.prefix.parent(), self.prefix.file_name()) else {
            return false;
        };
        let name = name.to_string_lossy();
        std::fs::read_dir(parent)
            .into_iter()
            .flat_map(|entries| entries.take(10_000).flatten())
            .any(|entry| {
                let other = entry.file_name();
                let other = other.to_string_lossy();
                other
                    .strip_prefix(name.as_ref())
                    .is_some_and(|rest| OLD_MARKS.iter().any(|mark| rest.starts_with(mark)))
                    && entry.file_type().is_ok_and(|t| t.is_dir())
            })
    }

    /// The helper's `uninstall`, with `how` (`--keep-game`, `--all`); it refuses while the
    /// launcher or the game runs, or an install is under way.
    fn remove(&self, id: &Id, how: &str) -> Result<(), Error> {
        if id.source() != KEY || !valid(id.local()) {
            return Err(Error::NotFound(id.to_string()));
        }
        let helper = self.helper.as_ref().ok_or(Error::Missing(HELPER))?;
        let status = std::process::Command::new(helper)
            .args(["uninstall", "--prefix"])
            .arg(&self.prefix)
            .arg(how)
            .env_clear()
            .envs(super::environment(&self.places))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|error| Error::Failed(format!("{HELPER}: {error}")))?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::Failed(format!("{HELPER} uninstall {how}: {status}")))
        }
    }

    /// The helper run with `command` on this prefix, or the prefix's own launch script when
    /// the helper is missing and the launcher installed.
    fn helper(&self, command: &str) -> Result<Launch, Error> {
        if let Some(helper) = &self.helper {
            let prefix = self.prefix.to_string_lossy().into_owned();
            return Ok(Launch {
                program: helper.clone(),
                args: vec![command.to_owned(), "--prefix".to_owned(), prefix],
            });
        }
        let script = self.prefix.join(LAUNCH_SCRIPT);
        if command != "install" && self.launcher_installed() && script.is_file() {
            return Ok(Launch {
                program: script,
                args: Vec::new(),
            });
        }
        Err(Error::Missing("sherlockos-star-citizen"))
    }

    fn id() -> Id {
        Id::new(KEY, STAR_CITIZEN)
    }
}

impl Source for Rsi {
    fn key(&self) -> &'static str {
        KEY
    }

    fn install(&self) -> Install {
        Install::Native
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            uninstall: self.helper.is_some(),
            ..Capabilities::default()
        }
    }

    fn games(&self) -> Vec<Listed> {
        let state = self.state();
        let installing = self.installing();
        let installed = self.launcher_installed() && installing.is_none();
        if !installed && state.is_none() {
            return Vec::new();
        }
        let size = if installed {
            std::fs::symlink_metadata(self.prefix.join(DATA_P4K))
                .ok()
                .filter(std::fs::Metadata::is_file)
                .map(|m| m.len())
        } else {
            installing.map(|i| i.total).filter(|t| *t > 0)
        };
        let mut listed = vec![Listed {
            id: Self::id(),
            name: "Star Citizen".to_owned(),
            installed,
            size,
            last_played: None,
            playtime: None,
            install: Install::Native,
        }];
        let (_, counted) = crate::played::read(&crate::played::file(&self.places.data_home));
        crate::played::fill(&mut listed, &counted);
        listed
    }

    fn progress(&self, id: &Id) -> Option<Progress> {
        (id.source() == KEY && valid(id.local()))
            .then(|| self.state())
            .flatten()
            .map(|state| match state {
                State::Installing(i) => Progress {
                    status: Status::Downloading,
                    done: i.done,
                    total: i.total,
                },
                State::Failed(fault) => Progress {
                    status: Status::Failed(fault),
                    done: 0,
                    total: 0,
                },
            })
    }

    /// The game's files kept aside by « Désinstaller », when it has some; the folders of older
    /// installs, which « Tout supprimer » removes too.
    fn leftovers(&self, id: &Id) -> Option<Leftovers> {
        if id.source() != KEY || !valid(id.local()) {
            return None;
        }
        let kept = self.game_files().then(|| {
            std::fs::symlink_metadata(self.prefix.join(DATA_P4K))
                .ok()
                .filter(std::fs::Metadata::is_file)
                .map(|m| m.len())
        });
        let old = self.old_installs();
        (kept.is_some() || old).then_some(Leftovers { kept, old })
    }

    /// The prefix removed, the game's files kept beside it (`<prefix>.keep-<date>`): the next
    /// install takes them back.
    fn uninstall(&self, id: &Id) -> Result<(), Error> {
        self.remove(id, "--keep-game")
    }

    /// The prefix, the game's files, and the folders of older installs removed.
    fn uninstall_all(&self, id: &Id) -> Result<(), Error> {
        self.remove(id, "--all")
    }

    fn install_log(&self, id: &Id) -> Option<PathBuf> {
        (id.source() == KEY).then(|| self.places.data_home.join(INSTALL_LOG))
    }

    fn downloads(&self) -> Vec<(Id, Progress)> {
        let id = Self::id();
        self.progress(&id).map(|p| (id, p)).into_iter().collect()
    }

    fn name(&self) -> &'static str {
        "RSI Launcher"
    }

    /// Star Citizen, while its process runs.
    fn running(&self) -> Option<Id> {
        processes(Path::new("/proc"), own_uid()).game.then(Self::id)
    }

    /// The RSI Launcher keeps no play time on the machine: the Games interface counts it.
    fn keeps_play_time(&self) -> bool {
        false
    }

    /// `StarCitizen.exe`'s processes.
    fn processes(&self, id: &Id) -> Vec<u32> {
        if id.source() != KEY || !valid(id.local()) {
            return Vec::new();
        }
        processes(Path::new("/proc"), own_uid()).pids
    }

    /// Ends `StarCitizen.exe`; the RSI Launcher stays open, as Steam's client does.
    fn stop(&self, id: &Id) -> Result<(), Error> {
        super::terminate(id, &self.processes(id))
    }

    /// A Windows game, on the GE-Proton of the helper's prefix.
    fn details(&self, id: &Id) -> Details {
        Details {
            runtime: if id.source() == KEY {
                Runtime::Compat
            } else {
                Runtime::Unknown
            },
            documents_linked: None,
        }
    }

    /// GE-Proton, through umu (read only: the helper chooses it).
    fn chosen_tool(&self, id: &Id) -> Option<String> {
        (id.source() == KEY).then(|| "GE-Proton".to_owned())
    }

    /// The launcher open without the game: it waits for the player to sign in and press
    /// « Launch Game ».
    fn starting(&self, id: &Id) -> Option<Starting> {
        let running = processes(Path::new("/proc"), own_uid());
        (id.source() == KEY && running.launcher && !running.game).then_some(Starting::Question)
    }

    /// The RSI Launcher, installed first by the helper when it is missing.
    fn launcher(&self) -> Option<Launch> {
        self.helper("open").ok()
    }

    fn open_in_launcher(&self, id: &Id) -> Option<Launch> {
        self.launch(id).ok()
    }

    /// Star Citizen starts from the RSI Launcher: « Jouer » opens it.
    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        if id.source() != KEY || !valid(id.local()) {
            return Err(Error::NotFound(id.to_string()));
        }
        if !self.launcher_installed() {
            return Err(Error::NotFound(id.to_string()));
        }
        self.helper("launch")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> (Self, Places) {
            let dir = std::env::temp_dir().join(format!("games-rsi-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("bin")).unwrap();
            let places = Places::at(&dir, &dir, &dir.join("bin"));
            (Self(dir), places)
        }

        fn file(&self, path: &str, text: &str) -> PathBuf {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_star_citizen_is_a_name() {
        assert!(valid("star-citizen"));
        for bad in ["", "Star-Citizen", "star-citizen/..", "--prefix", "ptu"] {
            assert!(!valid(bad), "{bad}");
        }
        assert_eq!(
            Id::parse("rsi:star-citizen").map(|id| id.local().to_owned()),
            Some("star-citizen".to_owned())
        );
        assert!(Id::parse("rsi:--help").is_none());
    }

    #[test]
    fn the_state_of_an_install() {
        assert_eq!(
            parse_state("running 42 10 100\n"),
            Some(Installing {
                pid: 42,
                done: 10,
                total: 100
            })
        );
        assert_eq!(
            parse_state("running 42 500 100").map(|i| i.done),
            Some(100),
            "never more than all"
        );
        for bad in [
            "",
            "failed runner",
            "running 0 1 2",
            "running x 1 2",
            "running 1 2",
        ] {
            assert_eq!(parse_state(bad), None, "{bad}");
        }
    }

    #[test]
    fn nothing_without_the_helper_nor_a_launcher() {
        let (_home, places) = Home::new("none");
        assert!(Rsi::find(&places).is_none());
    }

    #[test]
    fn the_helper_alone_offers_the_launcher_and_no_game() {
        let (home, places) = Home::new("helper");
        let helper = home.file("bin/sherlockos-star-citizen", "");
        let rsi = Rsi::find(&places).expect("found by its helper");
        assert!(rsi.games().is_empty(), "no game before an install");
        let open = rsi.launcher().unwrap();
        assert_eq!(open.program, helper);
        let prefix = home.0.join("Games/star-citizen");
        assert_eq!(open.args, ["open", "--prefix", prefix.to_str().unwrap()]);
        assert!(rsi.launch(&Rsi::id()).is_err(), "nothing to play yet");
    }

    #[test]
    fn an_install_under_way_shows_its_progress() {
        let (home, places) = Home::new("installing");
        home.file("bin/sherlockos-star-citizen", "");
        let me = std::process::id();
        home.file(
            &format!(".local/share/{STATE_FILE}"),
            &format!("running {me} 150 600\n"),
        );
        let rsi = Rsi::find(&places).unwrap();
        let games = rsi.games();
        assert_eq!(games.len(), 1);
        assert!(!games[0].installed);
        assert_eq!(games[0].size, Some(600));
        let downloads = rsi.downloads();
        assert_eq!(downloads.len(), 1);
        assert_eq!(downloads[0].0.as_str(), "rsi:star-citizen");
        assert_eq!((downloads[0].1.done, downloads[0].1.total), (150, 600));
        // A helper that died half way: its install was interrupted.
        home.file(
            &format!(".local/share/{STATE_FILE}"),
            "running 4194305 150 600\n",
        );
        assert_eq!(rsi.installing(), None);
        assert_eq!(rsi.games().len(), 1);
        assert_eq!(
            rsi.downloads()[0].1.status,
            Status::Failed(Fault::Interrupted)
        );
    }

    #[test]
    fn the_reason_of_a_failed_install() {
        assert_eq!(parse_failure("failed space\n"), Some(Fault::Space));
        assert_eq!(parse_failure("failed checksum"), Some(Fault::Checksum));
        assert_eq!(parse_failure("failed"), Some(Fault::Other));
        assert_eq!(
            parse_failure("failed from-a-newer-helper"),
            Some(Fault::Other)
        );
        for other in ["", "running 42 1 2", "failedspace", " "] {
            assert_eq!(parse_failure(other), None, "{other}");
        }
    }

    #[test]
    fn a_failed_install_is_listed_with_its_reason_and_its_log() {
        let (home, places) = Home::new("failed");
        home.file("bin/sherlockos-star-citizen", "");
        home.file(&format!(".local/share/{STATE_FILE}"), "failed download\n");
        let rsi = Rsi::find(&places).unwrap();
        let games = rsi.games();
        assert_eq!(games.len(), 1);
        assert!(!games[0].installed);
        assert_eq!(games[0].size, None);
        let progress = rsi.progress(&Rsi::id()).unwrap();
        assert_eq!(progress.status, Status::Failed(Fault::Download));
        assert_eq!(rsi.downloads().len(), 1);
        assert_eq!(
            rsi.install_log(&Rsi::id()),
            Some(home.0.join(".local/share").join(INSTALL_LOG))
        );
        assert!(rsi.launch(&Rsi::id()).is_err(), "nothing to play");
        assert!(
            rsi.launcher().is_some(),
            "the launcher's tile installs again"
        );
    }

    #[test]
    fn what_an_uninstall_leaves() {
        let (home, places) = Home::new("leftovers");
        home.file("bin/sherlockos-star-citizen", "");
        home.file(&format!("Games/star-citizen/{LAUNCHER_EXE}"), "MZ");
        std::fs::create_dir_all(home.0.join(format!("Games/star-citizen/{GAME_DIR}/LIVE")))
            .unwrap();
        let rsi = Rsi::find(&places).unwrap();
        assert!(rsi.capabilities().uninstall);
        assert_eq!(rsi.leftovers(&Rsi::id()), None, "an empty LIVE is nothing");
        home.file(&format!("Games/star-citizen/{DATA_P4K}"), "12345");
        assert_eq!(
            rsi.leftovers(&Rsi::id()),
            Some(Leftovers {
                kept: Some(Some(5)),
                old: false
            })
        );
        std::fs::remove_file(home.0.join(format!("Games/star-citizen/{DATA_P4K}"))).unwrap();
        home.file("Games/star-citizen.wine-20261208-101010/system.reg", "");
        home.file("Games/star-citizen.other/x", "");
        assert_eq!(
            rsi.leftovers(&Rsi::id()),
            Some(Leftovers {
                kept: None,
                old: true
            })
        );
        assert_eq!(rsi.leftovers(&Id::new("steam", "70")), None);
    }

    #[test]
    fn the_uninstall_is_the_helpers_and_says_when_it_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let (home, places) = Home::new("uninstall");
        let told = home.0.join("told");
        let helper = home.file(
            "bin/sherlockos-star-citizen",
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" >>'{}'\n[ \"$4\" = --keep-game ]\n",
                told.display()
            ),
        );
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let rsi = Rsi::find(&places).unwrap();
        rsi.uninstall(&Rsi::id()).unwrap();
        assert!(rsi.uninstall_all(&Rsi::id()).is_err(), "the helper refused");
        let prefix = home.0.join("Games/star-citizen");
        assert_eq!(
            std::fs::read_to_string(&told).unwrap(),
            format!(
                "uninstall\n--prefix\n{p}\n--keep-game\nuninstall\n--prefix\n{p}\n--all\n",
                p = prefix.display()
            )
        );
        assert!(rsi.uninstall(&Id::new(KEY, "ptu")).is_err());
    }

    #[test]
    fn an_installed_launcher_is_the_game_with_its_size() {
        let (home, places) = Home::new("installed");
        let helper = home.file("bin/sherlockos-star-citizen", "");
        home.file(&format!("Games/star-citizen/{LAUNCHER_EXE}"), "MZ");
        home.file(&format!("Games/star-citizen/{DATA_P4K}"), "12345");
        let rsi = Rsi::find(&places).unwrap();
        let games = rsi.games();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id.as_str(), "rsi:star-citizen");
        assert_eq!(games[0].name, "Star Citizen");
        assert!(games[0].installed);
        assert_eq!(games[0].size, Some(5));
        let play = rsi.launch(&games[0].id).unwrap();
        assert_eq!(play.program, helper);
        assert_eq!(play.args[0], "launch");
        assert!(rsi.launch(&Id::new(KEY, "ptu")).is_err());
        assert!(rsi.launch(&Id::new("steam", "70")).is_err());
    }

    #[test]
    fn the_lug_helpers_prefix_and_its_launch_script() {
        let (home, places) = Home::new("lug");
        let prefix = home.0.join("Jeux/sc");
        home.file(&format!("Jeux/sc/{LAUNCHER_EXE}"), "MZ");
        let script = home.file("Jeux/sc/sc-launch.sh", "#!/bin/sh\n");
        home.file(
            ".config/starcitizen-lug/winedir.conf",
            &format!("{}\n", prefix.display()),
        );
        let rsi = Rsi::find(&places).expect("found by the LUG Helper's prefix");
        assert_eq!(rsi.prefix(), prefix);
        let play = rsi.launch(&Rsi::id()).unwrap();
        assert_eq!(play.program, script, "no helper: the prefix's own script");
        assert!(play.args.is_empty());
    }

    #[test]
    fn the_game_and_its_launcher_by_their_processes() {
        let (home, _) = Home::new("proc");
        let proc = home.0.join("proc");
        let process = |pid: u32, comm: &str, cmdline: &str| {
            home.file(&format!("proc/{pid}/comm"), &format!("{comm}\n"));
            home.file(&format!("proc/{pid}/cmdline"), cmdline);
        };
        let uid = own_uid();
        process(1, "systemd", "/sbin/init\0");
        home.file("proc/self/comm", "StarCitizen.exe\n");
        assert_eq!(
            processes(&proc, uid),
            Running::default(),
            "not a process folder"
        );
        process(
            40,
            "RSI Launcher.ex",
            "C:\\Program Files\\Roberts Space Industries\\RSI Launcher\\RSI Launcher.exe\0",
        );
        assert_eq!(
            processes(&proc, uid),
            Running {
                game: false,
                launcher: true,
                pids: Vec::new(),
            }
        );
        process(
            41,
            "wine64-preload",
            "C:\\Program Files\\Roberts Space Industries\\StarCitizen\\LIVE\\Bin64\\StarCitizen.exe\0-no_login_dialog\0",
        );
        assert!(processes(&proc, uid).game, "by its command line");
        assert_eq!(
            processes(&proc, uid).pids,
            [41],
            "the game's, not the launcher's"
        );
        assert_eq!(
            processes(&proc, uid.wrapping_add(1)),
            Running::default(),
            "another user's"
        );
        assert!(names("StarCitizen.exe", "", GAME_PROCESS));
        assert!(!names("StarCitizen", "StarCitizen.exe.bak", GAME_PROCESS));
    }

    #[test]
    fn a_star_citizen_of_lutris_is_lutris_one() {
        let (home, places) = Home::new("lutris");
        home.file("bin/sherlockos-star-citizen", "");
        home.file(".local/share/lutris/games/star-citizen-1712345678.yml", "");
        assert!(Rsi::find(&places).is_none());
    }
}
