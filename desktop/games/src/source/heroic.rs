//! Heroic Games Launcher as a source of games (ADR 0044, lot G-11): the games it installed from
//! Epic (Legendary), GOG (gogdl) and Amazon (Nile), with their play time and the covers of its
//! image cache, launched through Heroic itself (`heroic --no-gui heroic://launch?…`), which
//! signs the account in, syncs the saves and starts the game on GE-Proton through umu.
//!
//! Heroic is a Flatpak from Flathub (`com.heroicgameslauncher.hgl`), installed for the user by
//! SherlockOS's helper `sherlockos-heroic` the first time « Lanceurs » opens it; the helper
//! also gives Heroic GE-Proton as its default before its first start, never after
//! (`docs/games.md`). A native Heroic (the AUR's) is read the same way. Installing, removing and
//! the Wine settings of a game stay in Heroic.
//!
//! The files read, as Heroic 2.22 writes them (checked against its sources):
//! - `legendaryConfig/legendary/installed.json`: Legendary's, an object by app name;
//! - `gog_store/installed.json`: `{"installed": [...]}`, each with its `appName`;
//! - `nile_config/nile/installed.json`: Nile's, an array of `{id, version, path, size}`;
//! - `store_cache/{legendary,gog,nile}_library.json`: the titles and the art's addresses;
//! - `images-cache/<sha256 of an address>`: the pictures Heroic showed once;
//! - `store/timestamp.json`: the last start and the minutes played, by app name;
//! - `GamesConfig/<appName>.json`: a game's own settings (its Wine or Proton);
//! - under its state folder (`~/.local/state/Heroic/logs`, the Flatpak's under
//!   `~/.var/app/com.heroicgameslauncher.hgl/.local/state`), `games/<appName>_<runner>/install.log`
//!   and `update.log`: what Legendary, gogdl or Nile print while they download, written as it
//!   comes (`callRunner`'s log writers), read for the download's progress (lot G-14e).

use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde_json::Value;

use super::{
    Capabilities, Details, Error, Id, Install, LastPlayed, Launch, LauncherState, Listed, Places,
    Played, Progress, Runtime, Source, Starting, Status,
};

pub const KEY: &str = "heroic";
pub const FLATPAK: &str = "com.heroicgameslauncher.hgl";
/// Heroic's program, natively.
pub const PROGRAM: &str = "heroic";
/// SherlockOS's helper, in the session's search path: installs Heroic, then opens it.
pub const HELPER: &str = "sherlockos-heroic";
/// The helper's state while it installs, under the user's data folder.
pub const STATE_FILE: &str = "sherlockos/games/heroic-install";
/// Bytes read of one of Heroic's files, at most.
const MAX_FILE: u64 = 16 * 1024 * 1024;
/// Bytes read of a process's environment or command line, at most.
const MAX_PROC_FILE: u64 = 256 * 1024;
/// Processes looked at, at most, in one reading of `/proc`.
const MAX_PROCESSES: usize = 100_000;
/// How long the helper's `fix-games` may take before a launch, at most.
const FIX_GAMES_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
/// Games read from one of Heroic's lists, at most.
const MAX_GAMES: usize = 10_000;
/// What Heroic adds to an Epic picture's address for its cards (`getImageFormatting`).
const EPIC_RESIZE: &str = "?h=400&resize=1&w=300";

/// A download's log not written to for so long is not followed any more: the download ended,
/// was paused or Heroic was closed (Heroic writes nothing when it stops one).
const DOWNLOAD_QUIET: std::time::Duration = std::time::Duration::from_secs(30);
/// Bytes read at the end of a download's log: its last progress lines.
const LOG_TAIL: u64 = 64 * 1024;
/// Download logs looked at, at most.
const MAX_LOGS: usize = 1000;

/// The stores Heroic installs from, by the runner that names them.
const RUNNERS: [&str; 3] = ["legendary", "gog", "nile"];

/// What Heroic names a game by, after `heroic:`: `legendary:<appName>`, `gog:<appName>` or
/// `nile:<appName>`.
pub fn valid(local: &str) -> bool {
    match local.split_once(':') {
        Some(("legendary" | "gog", app)) => app_name(app, false),
        // Amazon's ids are `amzn1.adg.product.<uuid>`.
        Some(("nile", app)) => app_name(app, true),
        _ => false,
    }
}

/// A Heroic application name: `[A-Za-z0-9_-]` (and `.` for Amazon's, never `..`), 1 to 100,
/// starting with a letter or a digit.
fn app_name(text: &str, dots: bool) -> bool {
    (1..=100).contains(&text.len())
        && text
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && !text.contains("..")
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || (dots && b == b'.'))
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

/// Where a download stands, from the end of its log: the last `Progress: 12.34`, the last
/// `Downloaded: 1234.56 MiB`, and Legendary's `Download size: 7353.66 MiB` (Heroic reads the
/// same words, `onInstallOrUpdateOutput`). The size in all is Legendary's, else what the
/// percentage and the bytes downloaded give. `None` without a percentage, or at 100 %.
pub fn parse_download(text: &str) -> Option<(u64, u64)> {
    let last = |word: &str| {
        text.rmatch_indices(word).find_map(|(at, _)| {
            let rest = &text[at + word.len()..];
            let number: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            number
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)
        })
    };
    const MIB: f64 = 1024.0 * 1024.0;
    let percent = last("Progress: ")?;
    if percent >= 100.0 {
        return None;
    }
    let done = last("Downloaded: ").map(|m| m * MIB);
    let size = last("Download size: ")
        .map(|m| m * MIB)
        .filter(|s| *s > 0.0);
    let (done, total) = match (done, size) {
        (Some(done), Some(total)) => (done, total),
        (Some(done), None) if percent > 0.5 => (done, done * 100.0 / percent),
        (_, Some(total)) => (total * percent / 100.0, total),
        // Neither: the share alone, on a scale of its own.
        _ => (percent * 100.0, 10_000.0),
    };
    let total = total.max(1.0) as u64;
    Some(((done as u64).min(total), total))
}

/// The id after `heroic:` of a game's log folder, `<appName>_<runner>`: the runner after the
/// last `_` (app names may hold one).
fn log_game(folder: &str) -> Option<String> {
    let (app, runner) = folder.rsplit_once('_')?;
    let local = format!("{runner}:{app}");
    (RUNNERS.contains(&runner) && valid(&local)).then_some(local)
}

/// The downloads under way, from the logs in `logs` (Heroic's `logs` folder): a game's
/// `install.log` or `update.log` written within `DOWNLOAD_QUIET` of `now` and not at 100 %.
pub fn downloads_in(logs: &Path, now: SystemTime) -> Vec<(String, u64, u64)> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(logs.join("games")) else {
        return found;
    };
    for entry in entries.take(MAX_LOGS).flatten() {
        let Some(local) = log_game(&entry.file_name().to_string_lossy()) else {
            continue;
        };
        let fresh = ["install.log", "update.log"]
            .iter()
            .map(|name| entry.path().join(name))
            .filter_map(|path| {
                let meta = std::fs::symlink_metadata(&path).ok()?;
                let modified = meta.modified().ok()?;
                let age = now.duration_since(modified).unwrap_or_default();
                (meta.is_file() && age <= DOWNLOAD_QUIET).then_some((modified, path, meta.len()))
            })
            .max_by_key(|(modified, _, _)| *modified);
        let Some((_, path, len)) = fresh else {
            continue;
        };
        let mut tail = Vec::new();
        let read = std::fs::File::open(&path).and_then(|mut file| {
            file.seek(SeekFrom::Start(len.saturating_sub(LOG_TAIL)))?;
            file.take(LOG_TAIL).read_to_end(&mut tail)
        });
        if read.is_err() {
            continue;
        }
        // Legendary says the size once, near the start: looked for there too.
        let mut text = String::from_utf8_lossy(&tail).into_owned();
        if len > LOG_TAIL
            && let Some(head) = bytes(&path, LOG_TAIL)
        {
            text.insert_str(0, &String::from_utf8_lossy(&head));
        }
        if let Some((done, total)) = parse_download(&text) {
            found.push((local, done, total));
        }
    }
    found.sort();
    found
}

/// A regular file's bytes, up to `max`, never through a link.
fn bytes(path: &Path, max: u64) -> Option<Vec<u8>> {
    use std::io::Read;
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
    Some(bytes)
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&bytes(path, MAX_FILE)?).ok()
}

/// `2026-11-27T20:00:00.000Z` (JavaScript's `toISOString`) as seconds since 1970.
pub fn iso_seconds(text: &str) -> Option<u64> {
    let text = text.strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut date = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let time = time.split('.').next()?;
    let mut time = time.splitn(3, ':').map(str::parse::<i64>);
    let (hour, minute, second) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..61).contains(&second)
    {
        return None;
    }
    // Days from 1970-01-01 to the date (Howard Hinnant's `days_from_civil`).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + hour * 3_600 + minute * 60 + second).ok()
}

/// A size as Heroic writes GOG's (`filesize`'s `12.3 GiB`, or `850 MB`), in bytes.
pub fn parse_size(text: &str) -> Option<u64> {
    let (number, unit) = text.trim().split_once(' ')?;
    let number: f64 = number
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
    let factor: f64 = match unit {
        "B" | "bytes" => 1.0,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    Some((number * factor) as u64)
}

/// A game Heroic installed, as its runner's list gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Installed {
    runner: &'static str,
    app: String,
    title: Option<String>,
    size: Option<u64>,
    folder: Option<PathBuf>,
    /// A Windows build, run on Proton (Amazon's are all Windows).
    windows: bool,
}

/// The games of the three runners' lists in `config`, DLCs left out.
fn installed(config: &Path) -> Vec<Installed> {
    let mut games = Vec::new();
    let windows = |platform: &Value| {
        platform
            .as_str()
            .is_none_or(|p| p.eq_ignore_ascii_case("windows"))
    };
    let epic = json(&config.join("legendaryConfig/legendary/installed.json"));
    for (app, entry) in epic
        .as_ref()
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .take(MAX_GAMES)
    {
        if !app_name(app, false) || entry["is_dlc"].as_bool() == Some(true) {
            continue;
        }
        games.push(Installed {
            runner: "legendary",
            app: app.clone(),
            title: entry["title"].as_str().map(str::to_owned),
            size: entry["install_size"].as_u64(),
            folder: entry["install_path"].as_str().map(PathBuf::from),
            windows: windows(&entry["platform"]),
        });
    }
    let gog = json(&config.join("gog_store/installed.json"));
    let list = gog.as_ref().and_then(|g| g["installed"].as_array());
    for entry in list.into_iter().flatten().take(MAX_GAMES) {
        let Some(app) = entry["appName"].as_str().filter(|a| app_name(a, false)) else {
            continue;
        };
        if entry["is_dlc"].as_bool() == Some(true) {
            continue;
        }
        games.push(Installed {
            runner: "gog",
            app: app.to_owned(),
            title: None,
            size: entry["install_size"].as_str().and_then(parse_size),
            folder: entry["install_path"].as_str().map(PathBuf::from),
            windows: windows(&entry["platform"]),
        });
    }
    let amazon = json(&config.join("nile_config/nile/installed.json"));
    for entry in amazon
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_GAMES)
    {
        let Some(app) = entry["id"].as_str().filter(|a| app_name(a, true)) else {
            continue;
        };
        games.push(Installed {
            runner: "nile",
            app: app.to_owned(),
            title: None,
            size: entry["size"].as_u64(),
            folder: entry["path"].as_str().map(PathBuf::from),
            windows: true,
        });
    }
    games
}

/// What Heroic's library cache says of a game: its title and its pictures' addresses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Info {
    title: Option<String>,
    square: Option<String>,
    cover: Option<String>,
    background: Option<String>,
    logo: Option<String>,
}

type Library = HashMap<(&'static str, String), Info>;

/// The library caches of `config`: `store_cache/<runner>_library.json`.
fn library_files(config: &Path) -> [(&'static str, PathBuf, &'static str); 3] {
    let cache = config.join("store_cache");
    [
        ("legendary", cache.join("legendary_library.json"), "library"),
        ("gog", cache.join("gog_library.json"), "games"),
        ("nile", cache.join("nile_library.json"), "library"),
    ]
}

fn read_library(config: &Path) -> Library {
    let mut library = Library::new();
    for (runner, path, list) in library_files(config) {
        let Some(value) = json(&path) else {
            continue;
        };
        for game in value[list].as_array().into_iter().flatten().take(MAX_GAMES) {
            let Some(app) = game["app_name"].as_str() else {
                continue;
            };
            let text = |key: &str| {
                game[key]
                    .as_str()
                    .filter(|t| !t.is_empty() && *t != "fallback")
                    .map(str::to_owned)
            };
            library.insert(
                (runner, app.to_owned()),
                Info {
                    title: text("title"),
                    square: text("art_square"),
                    cover: text("art_cover"),
                    background: text("art_background"),
                    logo: text("art_logo"),
                },
            );
        }
    }
    library
}

/// The file of Heroic's image cache that holds the picture at `url`, if Heroic kept it.
pub fn cached_image(config: &Path, url: &str) -> Option<PathBuf> {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    let digest = sha2::Sha256::digest(url.as_bytes());
    let mut name = String::with_capacity(64);
    for byte in digest {
        let _ = write!(name, "{byte:02x}");
    }
    let path = config.join("images-cache").join(name);
    std::fs::symlink_metadata(&path)
        .ok()
        .filter(|m| m.is_file() && m.len() > 0)
        .map(|_| path)
}

/// The addresses Heroic shows a picture of `art`'s kind at, most likely first.
fn addresses(runner: &str, info: &Info, art: super::Art) -> Vec<String> {
    use super::Art;
    let resized = |url: &str| {
        let mut both = vec![url.to_owned()];
        if runner == "legendary" {
            both.insert(0, format!("{url}{EPIC_RESIZE}"));
        }
        both
    };
    let logo = |url: &str| vec![format!("{url}{EPIC_RESIZE}"), url.to_owned()];
    match art {
        Art::Portrait => info.square.as_deref().map(resized).unwrap_or_default(),
        Art::Header => info.cover.iter().cloned().collect(),
        Art::Hero => info
            .background
            .iter()
            .chain(info.cover.iter())
            .cloned()
            .collect(),
        Art::Logo => info.logo.as_deref().map(logo).unwrap_or_default(),
    }
}

/// The games Heroic installed, from its configuration folder `config`.
pub fn read(config: &Path, install: Install) -> Vec<Listed> {
    listed(&installed(config), &read_library(config), config, install)
}

fn listed(games: &[Installed], library: &Library, config: &Path, install: Install) -> Vec<Listed> {
    let times = json(&config.join("store/timestamp.json")).unwrap_or(Value::Null);
    games
        .iter()
        .map(|game| {
            let time = &times[game.app.as_str()];
            let info = library.get(&(game.runner, game.app.clone()));
            // GOG's and Amazon's lists have no title: the library's, else the game's folder.
            let name = game
                .title
                .clone()
                .or_else(|| info.and_then(|i| i.title.clone()))
                .or_else(|| {
                    game.folder
                        .as_deref()
                        .and_then(Path::file_name)
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| game.app.clone());
            let last_played = time["lastPlayed"].as_str().map(|t| {
                iso_seconds(t).map_or_else(|| LastPlayed::Text(t.to_owned()), LastPlayed::Seconds)
            });
            Listed {
                id: Id::new(KEY, &format!("{}:{}", game.runner, game.app)),
                name,
                installed: true,
                size: game.size,
                last_played,
                playtime: time["totalPlayed"].as_u64().map(Played::Minutes),
                install,
            }
        })
        .collect()
}

/// What runs of Heroic's games among the processes of `proc` that belong to the user `uid`:
/// a Windows program started for a game (`game`), or only what Heroic starts before it
/// (`preparing`: Legendary, gogdl or Nile, umu, Proton's runtime).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Running {
    pub game: Option<String>,
    pub preparing: Option<String>,
    /// Every process Heroic started for a game, with the game (lot G-14): what is ended by
    /// « Quitter le jeu », what the card it renders on is read from.
    pub pids: Vec<(String, u32)>,
}

/// The game a process's environment says Heroic started it for: Heroic gives every game's
/// command `HEROIC_APP_RUNNER` and `HEROIC_APP_NAME` (`setupWrapperEnvVars`).
fn game_of(environ: &[u8]) -> Option<String> {
    let (mut runner, mut app) = (None, None);
    for variable in environ.split(|b| *b == 0) {
        if let Some(value) = variable.strip_prefix(b"HEROIC_APP_RUNNER=") {
            runner = std::str::from_utf8(value).ok();
        } else if let Some(value) = variable.strip_prefix(b"HEROIC_APP_NAME=") {
            app = std::str::from_utf8(value).ok();
        }
    }
    let local = format!("{}:{}", runner?, app?);
    valid(&local).then_some(local)
}

/// Whether a command line is a Windows program's, not one of Wine's or Proton's own.
fn windows_program(cmdline: &[u8]) -> bool {
    let first = cmdline.split(|b| *b == 0).next().unwrap_or_default();
    let first = String::from_utf8_lossy(first).to_ascii_lowercase();
    first.ends_with(".exe") && !first.starts_with("c:\\windows\\")
}

/// Whether a command line is a native game's program: its first word under the game's folder
/// `folder` (lot G-14), a Linux build that has no `.exe` to tell it from gogdl or umu.
fn native_program(cmdline: &[u8], folder: &Path) -> bool {
    let first = cmdline.split(|b| *b == 0).next().unwrap_or_default();
    let first = Path::new(std::ffi::OsStr::from_bytes(first));
    folder.is_absolute() && folder.components().count() > 2 && first.starts_with(folder)
}

/// Reads `proc` (`/proc`) for the user `uid`'s processes started by Heroic for a game;
/// `natives`, the folders of its native games by their id, tell a Linux game's program.
pub fn processes(proc: &Path, uid: u32, natives: &[(String, PathBuf)]) -> Running {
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
        let Some(game) = bytes(&dir.join("environ"), MAX_PROC_FILE).and_then(|e| game_of(&e))
        else {
            continue;
        };
        if let Ok(pid) = name.to_string_lossy().parse() {
            found.pids.push((game.clone(), pid));
        }
        let cmdline = bytes(&dir.join("cmdline"), MAX_PROC_FILE).unwrap_or_default();
        let native = || {
            natives
                .iter()
                .any(|(local, folder)| *local == game && native_program(&cmdline, folder))
        };
        if windows_program(&cmdline) || native() {
            found.game.get_or_insert(game);
        } else {
            found.preparing.get_or_insert(game);
        }
    }
    if found.game.is_some() {
        found.preparing = None;
    }
    found.pids.sort_unstable();
    found
}

/// The user running this program.
fn own_uid() -> u32 {
    // SAFETY: getuid has no precondition and cannot fail.
    unsafe { libc::getuid() }
}

/// The library cache read once, kept while its files do not change.
#[derive(Debug, Default)]
struct Cached {
    stamp: Vec<Option<SystemTime>>,
    library: Arc<Library>,
}

#[derive(Debug, Clone)]
pub struct Heroic {
    places: Places,
    /// Its configuration folder.
    config: PathBuf,
    /// Its logs folder, where the downloads are followed (lot G-14e).
    logs: PathBuf,
    install: Install,
    helper: Option<PathBuf>,
    cached: Arc<Mutex<Option<Cached>>>,
}

impl Heroic {
    /// Found where Heroic ran once (its configuration folder, native first, then the
    /// Flatpak's), or where the helper can install it: Heroic's Flatpak then.
    pub fn find(places: &Places) -> Option<Self> {
        let native = places.config_home.join("heroic");
        let flatpak = places
            .home
            .join(".var/app")
            .join(FLATPAK)
            .join("config/heroic");
        let helper = places.program(HELPER);
        let (config, install) = if native.is_dir() {
            (native, Install::Native)
        } else if (places.flatpak(FLATPAK).is_some() && flatpak.is_dir()) || helper.is_some() {
            // The Flatpak's, or the one the helper installs.
            (flatpak, Install::Flatpak)
        } else {
            return None;
        };
        let state = match install {
            Install::Native => places.home.join(".local/state"),
            Install::Flatpak => places
                .home
                .join(".var/app")
                .join(FLATPAK)
                .join(".local/state"),
        };
        Some(Self {
            places: places.clone(),
            config,
            logs: state.join("Heroic/logs"),
            install,
            helper,
            cached: Arc::default(),
        })
    }

    pub fn config(&self) -> &Path {
        &self.config
    }

    /// Whether Heroic itself is installed: its program, or its Flatpak for the user or the
    /// system.
    pub fn installed(&self) -> bool {
        match self.install {
            Install::Native => self.places.program(PROGRAM).is_some(),
            Install::Flatpak => {
                self.places.program("flatpak").is_some()
                    && [
                        self.places.data_home.join("flatpak/app").join(FLATPAK),
                        Path::new("/var/lib/flatpak/app").join(FLATPAK),
                    ]
                    .iter()
                    .any(|dir| dir.is_dir())
            }
        }
    }

    /// The helper's install under way: its process alive.
    pub fn installing(&self) -> Option<Installing> {
        let text = bytes(&self.places.data_home.join(STATE_FILE), 4096)?;
        let state = parse_state(&String::from_utf8_lossy(&text))?;
        Path::new("/proc")
            .join(state.pid.to_string())
            .is_dir()
            .then_some(state)
    }

    /// The library cache, read again only when one of its files changed.
    fn library(&self) -> Arc<Library> {
        let stamp: Vec<Option<SystemTime>> = library_files(&self.config)
            .iter()
            .map(|(_, path, _)| std::fs::metadata(path).and_then(|m| m.modified()).ok())
            .collect();
        let Ok(mut cached) = self.cached.lock() else {
            return Arc::new(read_library(&self.config));
        };
        if let Some(kept) = cached.as_ref().filter(|c| c.stamp == stamp) {
            return Arc::clone(&kept.library);
        }
        let library = Arc::new(read_library(&self.config));
        *cached = Some(Cached {
            stamp,
            library: Arc::clone(&library),
        });
        library
    }

    /// The runner and the app name of `id`, if it is one of this source's.
    fn split(id: &Id) -> Option<(&str, &str)> {
        (id.source() == KEY && valid(id.local()))
            .then(|| id.local().split_once(':'))
            .flatten()
    }

    /// The folders of the native games installed, by their id after `heroic:`.
    fn natives(&self) -> Vec<(String, PathBuf)> {
        installed(&self.config)
            .into_iter()
            .filter(|g| !g.windows)
            .filter_map(|g| Some((format!("{}:{}", g.runner, g.app), g.folder?)))
            .collect()
    }

    /// A game's own settings: `GamesConfig/<appName>.json`, `{"<appName>": {…}}`.
    fn game_settings(&self, app: &str) -> Option<Value> {
        let file = json(&self.config.join("GamesConfig").join(format!("{app}.json")))?;
        Some(file[app].clone()).filter(Value::is_object)
    }
}

impl Source for Heroic {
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
        let library = self.library();
        let mut games = listed(
            &installed(&self.config),
            &library,
            &self.config,
            self.install,
        );
        // A game Heroic installs for the first time: listed, not installed, while it downloads
        // (lot G-14e), named as Heroic's library names it.
        for (id, progress) in self.downloads() {
            if games.iter().any(|g| g.id == id) {
                continue;
            }
            let Some((runner, app)) = Self::split(&id) else {
                continue;
            };
            let runner = RUNNERS
                .iter()
                .find(|r| **r == runner)
                .copied()
                .unwrap_or("");
            let name = library
                .get(&(runner, app.to_owned()))
                .and_then(|i| i.title.clone())
                .unwrap_or_else(|| app.to_owned());
            games.push(Listed {
                id: id.clone(),
                name,
                installed: false,
                size: Some(progress.total),
                last_played: None,
                playtime: None,
                install: self.install,
            });
        }
        games
    }

    /// The downloads Legendary, gogdl or Nile print in Heroic's logs (lot G-14e).
    fn downloads(&self) -> Vec<(Id, Progress)> {
        downloads_in(&self.logs, SystemTime::now())
            .into_iter()
            .map(|(local, done, total)| {
                let progress = Progress {
                    status: Status::Downloading,
                    done,
                    total,
                };
                (Id::new(KEY, &local), progress)
            })
            .collect()
    }

    fn progress(&self, id: &Id) -> Option<Progress> {
        Self::split(id)?;
        self.downloads()
            .into_iter()
            .find(|(d, _)| d == id)
            .map(|(_, p)| p)
    }

    /// The three installed lists' dates: a game installed or removed in Heroic shows at once.
    fn stamp(&self) -> Option<u64> {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for path in [
            "legendaryConfig/legendary/installed.json",
            "gog_store/installed.json",
            "nile_config/nile/installed.json",
        ] {
            let meta = std::fs::metadata(self.config.join(path)).ok();
            meta.map(|m| (m.len(), m.modified().ok())).hash(&mut hasher);
        }
        // A first download starting or ending lists, or unlists, its game (lot G-14e).
        for (local, _, _) in downloads_in(&self.logs, SystemTime::now()) {
            local.hash(&mut hasher);
        }
        Some(hasher.finish())
    }

    fn art(&self, id: &Id, art: super::Art) -> Option<PathBuf> {
        let (runner, app) = Self::split(id)?;
        let runner = RUNNERS.iter().find(|r| **r == runner)?;
        let library = self.library();
        let info = library.get(&(*runner, app.to_owned()))?;
        addresses(runner, info, art)
            .iter()
            .find_map(|url| cached_image(&self.config, url))
    }

    fn name(&self) -> &'static str {
        "Heroic"
    }

    /// The game whose Windows program runs, started by Heroic.
    fn running(&self) -> Option<Id> {
        let game = processes(Path::new("/proc"), own_uid(), &self.natives()).game?;
        Some(Id::new(KEY, &game))
    }

    /// Every process Heroic started for `id`: its Windows program, Wine's, umu's.
    fn processes(&self, id: &Id) -> Vec<u32> {
        if Self::split(id).is_none() {
            return Vec::new();
        }
        processes(Path::new("/proc"), own_uid(), &self.natives())
            .pids
            .into_iter()
            .filter(|(game, _)| game == id.local())
            .map(|(_, pid)| pid)
            .collect()
    }

    /// Ends every process Heroic started for `id`, as Heroic's « Stop » does (lot G-14).
    fn stop(&self, id: &Id) -> Result<(), Error> {
        super::terminate(id, &self.processes(id))
    }

    /// Heroic itself, where a game is uninstalled, its Wine set and its store opened (lot
    /// G-14): Heroic has no address for one game's page.
    fn open_in_launcher(&self, id: &Id) -> Option<Launch> {
        Self::split(id)?;
        self.launcher()
    }

    /// Heroic prepares `id` (Legendary, gogdl or Nile checks it and syncs its saves, umu sets
    /// Proton up) and its Windows program has not started yet.
    fn starting(&self, id: &Id) -> Option<Starting> {
        Self::split(id)?;
        let running = processes(Path::new("/proc"), own_uid(), &self.natives());
        (running.game.is_none() && running.preparing.as_deref() == Some(id.local()))
            .then_some(Starting::Launcher)
    }

    /// A Windows game runs on Proton: the game's own Wine or Proton in Heroic, else its build.
    fn details(&self, id: &Id) -> Details {
        let Some((runner, app)) = Self::split(id) else {
            return Details::default();
        };
        let game = installed(&self.config)
            .into_iter()
            .find(|g| g.runner == runner && g.app == app);
        let runtime = match game {
            Some(game) if game.windows => Runtime::Compat,
            Some(_) => Runtime::Native,
            None => Runtime::Unknown,
        };
        Details {
            runtime,
            documents_linked: None,
        }
    }

    /// The Wine or Proton Heroic runs `id` with (read only: it is chosen in Heroic).
    fn chosen_tool(&self, id: &Id) -> Option<String> {
        let (_, app) = Self::split(id)?;
        let settings = self.game_settings(app)?;
        settings["wineVersion"]["name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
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

    /// Heroic, through the helper when it is there: it installs Heroic the first time, with
    /// GE-Proton as its default, then opens it.
    fn launcher(&self) -> Option<Launch> {
        if let Some(helper) = &self.helper {
            return Some(Launch {
                program: helper.clone(),
                args: vec![String::from("open")],
            });
        }
        self.places
            .launcher(self.install, PROGRAM, FLATPAK, Vec::new())
            .ok()
    }

    /// The helper's `fix-games` first (lot G-15): the settings HoYoverse's games need for their
    /// anti-cheat, written only while Heroic is not running. Best effort: a failure is logged,
    /// the game starts all the same.
    fn before_launch(&self, id: &Id, _documents: &Path) -> Result<(), Error> {
        let (Some(helper), Some(_)) = (&self.helper, Self::split(id)) else {
            return Ok(());
        };
        let child = std::process::Command::new(helper)
            .arg("fix-games")
            .env_clear()
            .envs(super::environment(&self.places))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                tracing::warn!(%error, "sherlockos-heroic fix-games does not start");
                return Ok(());
            }
        };
        let deadline = std::time::Instant::now() + FIX_GAMES_WAIT;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() {
                        tracing::warn!(%status, "sherlockos-heroic fix-games failed");
                    }
                    return Ok(());
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                _ => {
                    tracing::warn!("sherlockos-heroic fix-games is too long: the game starts");
                    let _ = child.kill();
                    let _ = child.wait();
                    return Ok(());
                }
            }
        }
    }

    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        let Some((runner, app)) = Self::split(id) else {
            return Err(Error::NotFound(id.to_string()));
        };
        let args = vec![
            String::from("--no-gui"),
            format!("heroic://launch?appName={app}&runner={runner}"),
        ];
        self.places.launcher(self.install, PROGRAM, FLATPAK, args)
    }
}

#[cfg(test)]
mod tests;
