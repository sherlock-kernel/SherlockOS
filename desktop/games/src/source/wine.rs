//! The Windows launchers on Proton (lot G-16 and after): the EA app, Ubisoft Connect (lot
//! G-17), Battle.net (lot G-18), the Rockstar Games Launcher (lot G-19), each in a prefix of
//! its own under `~/Games`, made, filled and started by SherlockOS's helper
//! `sherlockos-<launcher>` with GE-Proton through umu, as the RSI Launcher is (lot G-08,
//! `docs/games.md`). One source per launcher, the same code: a launcher is a `Launcher`, its
//! names, its files and how its games are read.
//!
//! - **The launcher**: its tile in « Lanceurs » installs it the first time (the helper downloads
//!   the publisher's installer, checks its Authenticode signature, runs it in the prefix), then
//!   opens it; its progress comes from the helper's state file, as Heroic's and Star Citizen's.
//! - **Its games**: those the launcher installed in the prefix, read from its own files
//!   (`Launcher::library`); « Jouer » starts each through the launcher's command line when it
//!   has one, else the game's program in the prefix, whose DRM asks the launcher.
//! - **Running**: the helper gives the launcher, and through it every program of the prefix, the
//!   variable `SHERLOCKOS_LAUNCHER=<key>`. A process of the user with it whose Windows program is
//!   in a game's folder is that game; the launcher's own programs are the launcher (a
//!   companion of the game mode, ADR 0066). The compositor reads the same variable.
//! - The play time is SherlockOS's (`played.rs`): these launchers keep none we can read.

pub mod battlenet;
pub mod ea;
pub mod registry;
pub mod rockstar;
pub mod ubisoft;

use std::io::Read as _;
use std::path::{Path, PathBuf};

use super::{
    Capabilities, Details, Error, Id, Install, Launch, LauncherState, Listed, Places, Runtime,
    Source, Starting,
};

/// The variable the helpers give a launcher and the programs it starts.
pub const MARK: &str = "SHERLOCKOS_LAUNCHER";
/// Bytes read of a process's environment or command line, at most.
const MAX_PROC_FILE: u64 = 256 * 1024;
/// Processes looked at, at most, in one reading of `/proc`.
const MAX_PROCESSES: usize = 100_000;
/// Bytes read of a small file of a launcher, at most.
pub(crate) const MAX_SMALL: u64 = 1024 * 1024;
/// Games read of one launcher, at most.
pub(crate) const MAX_GAMES: usize = 1000;

/// A Windows launcher run on Proton in a prefix of its own.
#[derive(Debug)]
pub struct Launcher {
    /// The key of its games' ids, and its word as a companion (`ea`).
    pub key: &'static str,
    /// Its name, as its maker writes it.
    pub name: &'static str,
    /// SherlockOS's helper, in the session's search path.
    pub helper: &'static str,
    /// Its prefix, under the home.
    pub prefix: &'static str,
    /// Its program, inside the prefix.
    pub exe: &'static str,
    /// Its own Windows programs, in lower case: what is the launcher, never a game.
    pub programs: &'static [&'static str],
    /// Its installed games, read from its files in the prefix.
    pub library: fn(&Path) -> Vec<Found>,
}

impl Launcher {
    /// The helper's state while it installs, under the user's data folder.
    pub fn state_file(&self) -> String {
        format!("sherlockos/games/{}-install", self.key)
    }

    /// The helper's log, beside it.
    pub fn install_log(&self) -> String {
        format!("sherlockos/games/{}-install.log", self.key)
    }

    /// Whether `program`, a Windows program's name, is one of the launcher's own.
    pub fn owns(&self, program: &str) -> bool {
        self.programs
            .iter()
            .any(|own| own.eq_ignore_ascii_case(program))
    }
}

/// Every launcher of this kind.
pub const LAUNCHERS: [&Launcher; 4] = [
    &ea::LAUNCHER,
    &ubisoft::LAUNCHER,
    &battlenet::LAUNCHER,
    &rockstar::LAUNCHER,
];

/// The launcher of `key`.
pub fn launcher(key: &str) -> Option<&'static Launcher> {
    LAUNCHERS.into_iter().find(|l| l.key == key)
}

/// What these sources name a game by, after their key: `[a-z0-9._-]`, 1 to 64, starting with
/// a letter or a digit, never `..`.
pub fn valid(local: &str) -> bool {
    (1..=64).contains(&local.len())
        && local
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && !local.contains("..")
        && local
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// `name` made into a valid local name: lower case, its other characters as `-`.
pub fn slug(name: &str) -> Option<String> {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_end_matches('-').chars().take(64).collect();
    let slug = slug.trim_end_matches('-').to_owned();
    valid(&slug).then_some(slug)
}

/// How a game starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Play {
    /// A program in the prefix with its arguments, through umu: the game's own, whose DRM asks
    /// the launcher, or the launcher's program that takes a game on its command line.
    Program(PathBuf, Vec<String>),
    /// The launcher, with these arguments (its command line, or an address it opens).
    Launcher(Vec<String>),
}

/// A game a launcher installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What it is named by after the source's key (`valid`).
    pub local: String,
    pub name: String,
    /// Its folder, inside the prefix.
    pub folder: PathBuf,
    pub play: Play,
}

/// A small regular file's text, never through a link.
pub(crate) fn small(path: &Path, max: u64) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(max)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The folders under `dir`, never through a link, at most `MAX_GAMES`, by name.
pub(crate) fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flat_map(|entries| entries.take(MAX_GAMES).flatten())
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// The path of a Windows program's command line, relative to the prefix's `drive_c`, in lower
/// case with `/`: `C:\Program Files\…`, or `Z:\<the prefix>\drive_c\…` as Wine writes a Unix
/// path. `None` for a program outside `drive_c` or of Windows itself.
pub fn in_drive_c(first: &str, prefix: &Path) -> Option<String> {
    let path = first.replace('\\', "/").to_lowercase();
    let rest = if let Some(rest) = path.strip_prefix("c:/") {
        rest.to_owned()
    } else {
        let unix = path.strip_prefix("z:")?;
        let root = format!("{}/drive_c/", prefix.to_string_lossy().to_lowercase());
        unix.strip_prefix(&root)?.to_owned()
    };
    (!rest.starts_with("windows/") && !rest.is_empty()).then_some(rest)
}

/// A process the helper's mark names, as read from `/proc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    /// Its Windows program's name, in lower case (`eadesktop.exe`), if it is one.
    pub program: Option<String>,
    /// Its program's path relative to `drive_c`, in lower case (`in_drive_c`).
    pub path: Option<String>,
}

/// The value of `name` in a process environment, if it is set.
fn variable<'a>(environ: &'a [u8], name: &str) -> Option<&'a [u8]> {
    environ.split(|b| *b == 0).find_map(|var| {
        var.strip_prefix(name.as_bytes())
            .and_then(|rest| rest.strip_prefix(b"="))
    })
}

fn read_bounded(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_PROC_FILE)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// The user `uid`'s processes under `proc` (`/proc`) that carry `SHERLOCKOS_LAUNCHER=<key>`.
pub fn marked(proc: &Path, uid: u32, key: &str, prefix: &Path) -> Vec<Process> {
    use std::os::unix::fs::MetadataExt as _;
    let Ok(entries) = std::fs::read_dir(proc) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.take(MAX_PROCESSES).flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let dir = entry.path();
        if std::fs::metadata(&dir).ok().map(|m| m.uid()) != Some(uid) {
            continue;
        }
        let Some(environ) = read_bounded(&dir.join("environ")) else {
            continue;
        };
        if variable(&environ, MARK) != Some(key.as_bytes()) {
            continue;
        }
        let cmdline = read_bounded(&dir.join("cmdline")).unwrap_or_default();
        let first = cmdline.split(|b| *b == 0).next().unwrap_or_default();
        let first = String::from_utf8_lossy(first);
        let base = first
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let windows = base.len() > 4 && base.ends_with(".exe");
        found.push(Process {
            pid,
            program: windows.then_some(base),
            path: windows.then(|| in_drive_c(&first, prefix)).flatten(),
        });
    }
    found.sort_by_key(|p| p.pid);
    found
}

/// The pids of the game in `folder` (relative to `drive_c`, lower case, with `/`) among
/// `processes`: its programs, the launcher's own left out.
pub fn game_pids(processes: &[Process], launcher: &Launcher, folder: &str) -> Vec<u32> {
    let folder = format!("{}/", folder.trim_end_matches('/'));
    processes
        .iter()
        .filter(|p| {
            p.path
                .as_deref()
                .is_some_and(|path| path.starts_with(&folder))
                && !p
                    .program
                    .as_deref()
                    .is_some_and(|program| launcher.owns(program))
        })
        .map(|p| p.pid)
        .collect()
}

/// Whether the launcher itself runs among `processes`.
pub fn launcher_runs(processes: &[Process], launcher: &Launcher) -> bool {
    processes.iter().any(|p| {
        p.program
            .as_deref()
            .is_some_and(|program| launcher.owns(program))
    })
}

/// Whether the launcher `launcher` of the user runs now: its program carries the mark.
pub fn runs(launcher: &Launcher) -> bool {
    launcher_runs(
        &marked(Path::new("/proc"), own_uid(), launcher.key, Path::new("/")),
        launcher,
    )
}

/// The user running this program.
fn own_uid() -> u32 {
    // SAFETY: getuid has no precondition and cannot fail.
    unsafe { libc::getuid() }
}

#[derive(Debug, Clone)]
pub struct WineSource {
    launcher: &'static Launcher,
    places: Places,
    prefix: PathBuf,
    helper: Option<PathBuf>,
}

impl WineSource {
    /// Found where its helper is installed, or its prefix holds the launcher.
    pub fn find(places: &Places, launcher: &'static Launcher) -> Option<Self> {
        let prefix = places.home.join(launcher.prefix);
        let helper = places.program(launcher.helper);
        if helper.is_none() && !prefix.join(launcher.exe).is_file() {
            return None;
        }
        Some(Self {
            launcher,
            places: places.clone(),
            prefix,
            helper,
        })
    }

    pub fn prefix(&self) -> &Path {
        &self.prefix
    }

    /// Whether the launcher is in the prefix.
    pub fn installed(&self) -> bool {
        self.prefix.join(self.launcher.exe).is_file()
    }

    /// The helper's install under way: its process alive.
    pub fn installing(&self) -> Option<super::rsi::Installing> {
        let text = small(
            &self.places.data_home.join(self.launcher.state_file()),
            4096,
        )?;
        let state = super::rsi::parse_state(&text)?;
        Path::new("/proc")
            .join(state.pid.to_string())
            .is_dir()
            .then_some(state)
    }

    /// Its games, as the launcher's files say; none while it is not installed.
    fn found(&self) -> Vec<Found> {
        if !self.installed() {
            return Vec::new();
        }
        let mut found = (self.launcher.library)(&self.prefix);
        found.retain(|f| valid(&f.local) && f.folder.starts_with(&self.prefix));
        found.sort_by(|a, b| a.local.cmp(&b.local));
        found.dedup_by(|a, b| a.local == b.local);
        found.truncate(MAX_GAMES);
        found
    }

    fn game(&self, id: &Id) -> Option<Found> {
        if id.source() != self.launcher.key || !valid(id.local()) {
            return None;
        }
        self.found().into_iter().find(|f| f.local == id.local())
    }

    /// A game's folder relative to `drive_c`, as `game_pids` compares it.
    fn relative(&self, found: &Found) -> Option<String> {
        let drive_c = self.prefix.join("drive_c");
        let rel = found.folder.strip_prefix(&drive_c).ok()?;
        Some(rel.to_string_lossy().to_lowercase())
    }

    fn marked(&self) -> Vec<Process> {
        marked(
            Path::new("/proc"),
            own_uid(),
            self.launcher.key,
            &self.prefix,
        )
    }

    /// The helper with `command` on this prefix, then `args` after `--`.
    fn helper(&self, command: &str, args: &[String]) -> Result<Launch, Error> {
        let helper = self
            .helper
            .clone()
            .ok_or(Error::Missing(self.launcher.helper))?;
        let mut all = vec![
            command.to_owned(),
            "--prefix".to_owned(),
            self.prefix.to_string_lossy().into_owned(),
        ];
        if !args.is_empty() {
            all.push("--".to_owned());
            all.extend(args.iter().cloned());
        }
        Ok(Launch {
            program: helper,
            args: all,
        })
    }
}

impl Source for WineSource {
    fn key(&self) -> &'static str {
        self.launcher.key
    }

    fn install(&self) -> Install {
        Install::Native
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            ..Capabilities::default()
        }
    }

    fn games(&self) -> Vec<Listed> {
        let mut listed: Vec<Listed> = self
            .found()
            .into_iter()
            .map(|f| Listed {
                id: Id::new(self.launcher.key, &f.local),
                name: f.name,
                installed: true,
                size: None,
                last_played: None,
                playtime: None,
                install: Install::Native,
            })
            .collect();
        let (_, counted) = crate::played::read(&crate::played::file(&self.places.data_home));
        crate::played::fill(&mut listed, &counted);
        listed
    }

    /// The games' names: a game installed or removed in the launcher shows at once.
    fn stamp(&self) -> Option<u64> {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.installed().hash(&mut hasher);
        for found in self.found() {
            found.local.hash(&mut hasher);
            found.name.hash(&mut hasher);
        }
        Some(hasher.finish())
    }

    fn name(&self) -> &'static str {
        self.launcher.name
    }

    /// The first of its games with a process.
    fn running(&self) -> Option<Id> {
        let processes = self.marked();
        if processes.is_empty() {
            return None;
        }
        self.found().into_iter().find_map(|f| {
            let folder = self.relative(&f)?;
            (!game_pids(&processes, self.launcher, &folder).is_empty())
                .then(|| Id::new(self.launcher.key, &f.local))
        })
    }

    /// The launcher keeps no play time we can read: the Games interface counts it.
    fn keeps_play_time(&self) -> bool {
        false
    }

    fn processes(&self, id: &Id) -> Vec<u32> {
        let Some(folder) = self.game(id).and_then(|f| self.relative(&f)) else {
            return Vec::new();
        };
        game_pids(&self.marked(), self.launcher, &folder)
    }

    /// Ends the game's programs; the launcher stays, as Steam's client does.
    fn stop(&self, id: &Id) -> Result<(), Error> {
        super::terminate(id, &self.processes(id))
    }

    /// Before its program runs: the launcher, or umu and Proton, start it.
    fn starting(&self, id: &Id) -> Option<Starting> {
        let game = self.game(id)?;
        let folder = self.relative(&game)?;
        let processes = self.marked();
        (!processes.is_empty() && game_pids(&processes, self.launcher, &folder).is_empty())
            .then_some(Starting::Launcher)
    }

    /// The launcher, installed first by the helper when it is missing.
    fn launcher(&self) -> Option<Launch> {
        self.helper("open", &[]).ok()
    }

    fn launcher_state(&self) -> LauncherState {
        if let Some(installing) = self.installing() {
            let percent = (installing.total > 0)
                .then(|| (installing.done.saturating_mul(100) / installing.total).min(100) as u8);
            return LauncherState::Installing(percent);
        }
        if self.installed() {
            LauncherState::Ready
        } else {
            LauncherState::Missing
        }
    }

    /// The launcher opened: its own page of the game is a click away.
    fn open_in_launcher(&self, id: &Id) -> Option<Launch> {
        self.game(id)?;
        self.helper("launch", &[]).ok()
    }

    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        let game = self
            .game(id)
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        match game.play {
            Play::Launcher(args) => self.helper("launch", &args),
            Play::Program(program, args) => {
                if !program.starts_with(self.prefix.join("drive_c")) {
                    return Err(Error::NotFound(id.to_string()));
                }
                let mut all = vec![program.to_string_lossy().into_owned()];
                all.extend(args);
                self.helper("run", &all)
            }
        }
    }

    /// A Windows game, on the GE-Proton of the helper's prefix.
    fn details(&self, id: &Id) -> Details {
        Details {
            runtime: if id.source() == self.launcher.key {
                Runtime::Compat
            } else {
                Runtime::Unknown
            },
            documents_linked: None,
        }
    }

    /// GE-Proton, through umu (read only: the helper chooses it).
    fn chosen_tool(&self, id: &Id) -> Option<String> {
        (id.source() == self.launcher.key).then(|| "GE-Proton".to_owned())
    }

    fn install_log(&self, id: &Id) -> Option<PathBuf> {
        (id.source() == self.launcher.key)
            .then(|| self.places.data_home.join(self.launcher.install_log()))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct Home(pub PathBuf);

    impl Home {
        pub(crate) fn new(name: &str) -> (Self, Places) {
            let dir =
                std::env::temp_dir().join(format!("games-wine-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("bin")).unwrap();
            let places = Places::at(&dir, &dir, &dir.join("bin"));
            (Self(dir), places)
        }

        pub(crate) fn file(&self, path: &str, text: &str) -> PathBuf {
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

    fn library(prefix: &Path) -> Vec<Found> {
        folders(&prefix.join("drive_c/Games"))
            .into_iter()
            .filter_map(|folder| {
                let name = folder.file_name()?.to_string_lossy().into_owned();
                Some(Found {
                    local: slug(&name)?,
                    play: if name.starts_with("Url") {
                        Play::Launcher(vec![format!("test://launch/{name}")])
                    } else {
                        Play::Program(folder.join("game.exe"), Vec::new())
                    },
                    name,
                    folder,
                })
            })
            .collect()
    }

    static TEST: Launcher = Launcher {
        key: "test",
        name: "Test Launcher",
        helper: "sherlockos-test-launcher",
        prefix: "Games/test-launcher",
        exe: "drive_c/Launcher/Launcher.exe",
        programs: &["launcher.exe", "helper.exe"],
        library,
    };

    #[test]
    fn names_are_never_options_paths_nor_urls() {
        for good in ["the-sims-4", "fc-26", "a", "apex.legends", "x_1"] {
            assert!(valid(good), "{good}");
        }
        for bad in [
            "",
            "-x",
            ".x",
            "a..b",
            "a/b",
            "A",
            "a b",
            "a&b",
            "a?b",
            "a:b",
            &"a".repeat(65),
        ] {
            assert!(!valid(bad), "{bad}");
        }
        assert_eq!(slug("The Sims™ 4").as_deref(), Some("the-sims-4"));
        assert_eq!(slug("EA SPORTS FC™ 26").as_deref(), Some("ea-sports-fc-26"));
        assert_eq!(slug("™"), None);
        assert_eq!(
            Id::parse("ea:the-sims-4").map(|id| id.local().to_owned()),
            Some("the-sims-4".to_owned())
        );
        assert!(Id::parse("ea:--help").is_none());
    }

    #[test]
    fn a_windows_path_inside_the_prefix() {
        let prefix = Path::new("/home/a/Games/ea-app");
        assert_eq!(
            in_drive_c(
                "C:\\Program Files\\EA Games\\The Sims 4\\TS4_x64.exe",
                prefix
            )
            .as_deref(),
            Some("program files/ea games/the sims 4/ts4_x64.exe")
        );
        assert_eq!(
            in_drive_c(
                "Z:\\home\\a\\Games\\ea-app\\drive_c\\Program Files\\EA Games\\x.exe",
                prefix
            )
            .as_deref(),
            Some("program files/ea games/x.exe")
        );
        assert_eq!(in_drive_c("Z:\\home\\a\\other\\x.exe", prefix), None);
        assert_eq!(
            in_drive_c("C:\\windows\\system32\\services.exe", prefix),
            None
        );
        assert_eq!(in_drive_c("/usr/bin/umu-run", prefix), None);
    }

    #[test]
    fn nothing_without_the_helper_nor_the_launcher() {
        let (_home, places) = Home::new("none");
        assert!(WineSource::find(&places, &TEST).is_none());
    }

    #[test]
    fn the_helper_alone_offers_the_launcher_to_install() {
        let (home, places) = Home::new("helper");
        let helper = home.file("bin/sherlockos-test-launcher", "");
        let source = WineSource::find(&places, &TEST).expect("found by its helper");
        assert_eq!(source.launcher_state(), LauncherState::Missing);
        assert!(source.games().is_empty());
        let open = source.launcher().unwrap();
        assert_eq!(open.program, helper);
        let prefix = home.0.join("Games/test-launcher");
        assert_eq!(open.args, ["open", "--prefix", prefix.to_str().unwrap()]);
        // An install under way, by a process alive: its percent.
        home.file(
            ".local/share/sherlockos/games/test-install",
            &format!("running {} 25 100\n", std::process::id()),
        );
        assert_eq!(source.launcher_state(), LauncherState::Installing(Some(25)));
        home.file(
            ".local/share/sherlockos/games/test-install",
            "running 4194305 25 100\n",
        );
        assert_eq!(source.launcher_state(), LauncherState::Missing, "it died");
    }

    #[test]
    fn its_games_and_how_each_starts() {
        let (home, places) = Home::new("games");
        let helper = home.file("bin/sherlockos-test-launcher", "");
        home.file(
            "Games/test-launcher/drive_c/Games/Comète Rouge/game.exe",
            "MZ",
        );
        home.file("Games/test-launcher/drive_c/Games/Url Game/x", "");
        home.file("Games/test-launcher/drive_c/Games/™/x", "");
        let source = WineSource::find(&places, &TEST).unwrap();
        assert!(source.games().is_empty(), "the launcher is not installed");
        let stamp = source.stamp();
        home.file("Games/test-launcher/drive_c/Launcher/Launcher.exe", "MZ");
        assert_ne!(source.stamp(), stamp, "the library changed");
        assert_eq!(source.launcher_state(), LauncherState::Ready);
        let games = source.games();
        let ids: Vec<_> = games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["test:com-te-rouge", "test:url-game"]);
        assert_eq!(games[0].name, "Comète Rouge");
        let prefix = home.0.join("Games/test-launcher");
        let p = prefix.to_str().unwrap();
        let play = source.launch(&games[0].id).unwrap();
        assert_eq!(play.program, helper);
        let exe = prefix.join("drive_c/Games/Comète Rouge/game.exe");
        assert_eq!(
            play.args,
            ["run", "--prefix", p, "--", exe.to_str().unwrap()]
        );
        let play = source.launch(&games[1].id).unwrap();
        assert_eq!(
            play.args,
            ["launch", "--prefix", p, "--", "test://launch/Url Game"]
        );
        assert_eq!(
            source.open_in_launcher(&games[0].id).unwrap().args,
            ["launch", "--prefix", p]
        );
        assert!(source.launch(&Id::new("test", "other")).is_err());
        assert!(source.launch(&Id::new("steam", "70")).is_err());
        assert_eq!(source.details(&games[0].id).runtime, Runtime::Compat);
        assert!(!source.keeps_play_time());
    }

    #[test]
    fn the_game_and_its_launcher_by_their_processes() {
        let (home, _) = Home::new("proc");
        let proc = home.0.join("proc");
        let prefix = Path::new("/home/a/Games/test-launcher");
        let process = |pid: u32, environ: &str, cmdline: &str| {
            home.file(&format!("proc/{pid}/environ"), environ);
            home.file(&format!("proc/{pid}/cmdline"), cmdline);
        };
        let uid = own_uid();
        process(1, "HOME=/h\0", "/sbin/init\0");
        process(
            10,
            "HOME=/h\0SHERLOCKOS_LAUNCHER=test\0",
            "C:\\Launcher\\Launcher.exe\0",
        );
        process(11, "SHERLOCKOS_LAUNCHER=test\0", "/usr/bin/umu-run\0x\0");
        process(
            12,
            "SHERLOCKOS_LAUNCHER=other\0",
            "C:\\Games\\Comète Rouge\\game.exe\0",
        );
        let found = marked(&proc, uid, "test", prefix);
        assert_eq!(found.iter().map(|p| p.pid).collect::<Vec<_>>(), [10, 11]);
        assert!(launcher_runs(&found, &TEST));
        assert!(game_pids(&found, &TEST, "games/comète rouge").is_empty());
        process(
            13,
            "SHERLOCKOS_LAUNCHER=test\0",
            "Z:\\home\\a\\Games\\test-launcher\\drive_c\\Games\\Comète Rouge\\bin\\game.exe\0",
        );
        process(
            14,
            "SHERLOCKOS_LAUNCHER=test\0",
            "C:\\Games\\Comète Rouge\\helper.exe\0",
        );
        let found = marked(&proc, uid, "test", prefix);
        assert_eq!(game_pids(&found, &TEST, "games/comète rouge"), [13]);
        assert!(
            game_pids(&found, &TEST, "games/comète").is_empty(),
            "a folder"
        );
        assert!(marked(&proc, uid.wrapping_add(1), "test", prefix).is_empty());
    }
}
