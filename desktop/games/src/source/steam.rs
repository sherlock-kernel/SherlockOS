//! Steam as a source of games (ADR 0062): its games read from its files (`crate::steam`),
//! installed through the client's own dialog, its other changes made with its client stopped
//! (`crate::client`, `crate::ops`), Proton chosen per game.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::{
    Art, Capabilities, Details, Error, Health, Id, Install, LastPlayed, Launch, Launched, Library,
    Listed, Places, Played, Progress, Runtime, Settings, Source, Status, Tool,
};
use crate::client::{self, Address, Client};
use crate::steam::{FLATPAK, Manifest, Steam, live};
use crate::{documents, ops, proton};

pub const KEY: &str = "steam";
/// Bytes read of a Proton log's end, at most.
const MAX_LOG: u64 = 256 * 1024;
/// Bytes read of the end of each of the client's game process logs, at most.
const MAX_PROCESS_LOG: u64 = 512 * 1024;
/// Processes followed at once for one game, at most: the log is not ours.
const MAX_TRACKED: usize = 64;

/// A Steam application id: 1 to 10 digits.
pub fn valid(local: &str) -> bool {
    (1..=10).contains(&local.len()) && local.bytes().all(|b| b.is_ascii_digit())
}

/// The appid of a Steam game's id.
pub fn appid(id: &Id) -> Option<u32> {
    (id.source() == KEY && valid(id.local()))
        .then(|| id.local().parse().ok())
        .flatten()
}

pub fn id(appid: u32) -> Id {
    Id::new(KEY, &appid.to_string())
}

#[derive(Debug)]
pub struct SteamSource {
    pub steam: Steam,
    client: Client,
    places: Places,
    /// Its downloads paused by the interface: the client stays stopped after a change.
    paused: AtomicBool,
    /// What the client writes as a download runs, followed between two looks (issue #913).
    live: live::Watch,
}

impl SteamSource {
    pub fn find(places: &Places) -> Option<Self> {
        let steam = Steam::find(&places.home)?;
        let mut client = Client::new(steam.clone(), Vec::new());
        client.path = std::env::split_paths(&places.path).collect();
        Some(Self {
            steam,
            client,
            places: places.clone(),
            paused: AtomicBool::new(false),
            live: live::Watch::default(),
        })
    }

    /// The client's settings, such as the dedicated card's variables its games inherit.
    pub fn with_client(mut self, change: impl FnOnce(&mut Client)) -> Self {
        change(&mut self.client);
        self
    }

    fn manifest(&self, id: &Id) -> Result<Manifest, Error> {
        let appid = appid(id).ok_or_else(|| Error::NotFound(id.to_string()))?;
        self.steam
            .manifests()
            .into_iter()
            .find(|m| m.appid == appid)
            .ok_or_else(|| Error::NotFound(id.to_string()))
    }

    /// Stops the client, makes `change`, starts it again unless its downloads are paused.
    fn stopped<T>(&self, change: impl FnOnce() -> Result<T, ops::Error>) -> Result<T, Error> {
        self.client.stop().map_err(failed)?;
        let done = change().map_err(failed);
        if !self.paused.load(Ordering::Relaxed) {
            self.client.start().map_err(failed)?;
        }
        done
    }
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Failed(error.to_string())
}

impl Source for SteamSource {
    fn key(&self) -> &'static str {
        KEY
    }

    fn install(&self) -> Install {
        if self.steam.flatpak {
            Install::Flatpak
        } else {
            Install::Native
        }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            owned: true,
            install: true,
            uninstall: true,
            relocate: true,
            verify: true,
            pause: true,
            compat_tools: true,
            repair_prefix: true,
            launch: true,
            logs: true,
        }
    }

    fn games(&self) -> Vec<Listed> {
        let install = self.install();
        self.steam
            .games()
            .into_iter()
            .map(|game| {
                let installed = game
                    .manifest
                    .as_ref()
                    .is_some_and(|m| m.status() == Status::Installed);
                let size = match &game.manifest {
                    Some(m) if installed => Some(m.size_on_disk),
                    _ => game.size,
                };
                Listed {
                    id: id(game.appid),
                    name: game.name,
                    installed,
                    size,
                    last_played: (game.last_played > 0)
                        .then_some(LastPlayed::Seconds(game.last_played)),
                    playtime: (game.playtime_minutes > 0)
                        .then_some(Played::Minutes(game.playtime_minutes)),
                    install,
                }
            })
            .collect()
    }

    fn libraries(&self) -> Vec<Library> {
        self.steam.libraries()
    }

    fn library_of(&self, id: &Id) -> Option<PathBuf> {
        self.manifest(id).ok().map(|m| m.library)
    }

    fn art(&self, id: &Id, art: Art) -> Option<PathBuf> {
        self.steam.art(appid(id)?, art)
    }

    fn progress(&self, id: &Id) -> Option<Progress> {
        self.downloads()
            .into_iter()
            .find(|(d, _)| d == id)
            .map(|(_, p)| p)
    }

    fn running(&self) -> Option<Id> {
        self.steam.running().map(id)
    }

    fn signed_in(&self) -> bool {
        self.steam.signed_in()
    }

    /// A client already running without an account has its sign-in window hidden since it
    /// mapped: it is started again, so that the window maps while the compositor's mark is there.
    fn sign_in(&self, show: bool) -> Result<(), Error> {
        if self.steam.signed_in() {
            return Ok(());
        }
        self.client.stop().map_err(failed)?;
        if show {
            self.paused.store(false, Ordering::Relaxed);
            self.client.start().map_err(failed)?;
        }
        Ok(())
    }

    /// Never again by itself once the client crashed twice in a row (issue #863).
    fn start_background(&self) -> Result<(), Error> {
        if self.paused.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.client.start_by_itself().map_err(failed)
    }

    fn health(&self) -> Health {
        match self.client.state() {
            client::State::Starting | client::State::Answering => Health::Fine,
            client::State::Stopped => Health::Stopped,
            client::State::Stalled => Health::Stalled,
            client::State::Crashing => Health::Crashing,
        }
    }

    fn retry_background(&self) -> Result<(), Error> {
        self.paused.store(false, Ordering::Relaxed);
        self.client.retry().map_err(failed)
    }

    fn name(&self) -> &'static str {
        "Steam"
    }

    fn launcher(&self) -> Option<Launch> {
        self.places
            .launcher(
                self.install(),
                "steam",
                FLATPAK,
                vec!["steam://open/games".into()],
            )
            .ok()
    }

    fn open_in_launcher(&self, id: &Id) -> Option<Launch> {
        let appid = appid(id)?;
        let address = format!("steam://nav/games/details/{appid}");
        self.places
            .launcher(self.install(), "steam", FLATPAK, vec![address])
            .ok()
    }

    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        let appid = appid(id).ok_or_else(|| Error::NotFound(id.to_string()))?;
        let address = Address::Run(appid).url();
        self.places
            .launcher(self.install(), "steam", FLATPAK, vec![address])
    }

    /// The manifests' downloads, as the client's content log and download folders say they
    /// stand now: the manifests are rewritten only now and then (issue #913).
    fn downloads(&self) -> Vec<(Id, Progress)> {
        let manifests: Vec<Manifest> = self
            .steam
            .manifests()
            .into_iter()
            .filter(|m| m.status() != Status::Installed)
            .collect();
        let now = self.live.read(&self.steam, &manifests);
        manifests
            .iter()
            .zip(now)
            .map(|(m, now)| {
                let progress = Progress {
                    status: now.status,
                    done: now.done,
                    total: now.total,
                };
                (id(m.appid), progress)
            })
            .collect()
    }

    fn configure(&mut self, settings: &Settings) {
        self.client.offload = settings.offload.clone();
        self.client.prepare = settings.prepare;
    }

    fn before_launch(&self, id: &Id, documents: &Path) -> Result<(), Error> {
        let manifest = self.manifest(id)?;
        let compatdata = ops::prefix(&manifest.library, manifest.appid);
        documents::link(&compatdata, documents, manifest.appid)
            .map(|_| ())
            .map_err(failed)
    }

    /// Proton or native from the game's systems in `appinfo.vdf` (issue #876): a Linux game
    /// runs natively unless a Proton version is chosen for it, any other with Proton. A game the
    /// client has not described is told by its prefix, which Proton makes at the first start.
    fn details(&self, id: &Id) -> Details {
        let Ok(manifest) = self.manifest(id) else {
            return Details::default();
        };
        let compatdata = ops::prefix(&manifest.library, manifest.appid);
        let prefix = compatdata.join("pfx").is_dir();
        let native = match self.steam.native(manifest.appid) {
            Some(true) => {
                proton::chosen_for(&proton::config_file(&self.steam), manifest.appid).is_none()
            }
            Some(false) => false,
            None => !prefix,
        };
        Details {
            runtime: if native {
                Runtime::Native
            } else {
                Runtime::Compat
            },
            documents_linked: prefix.then(|| documents::of_prefix(&compatdata).is_symlink()),
        }
    }

    /// The end of Proton's log (`~/steam-<appid>.log`, written when the game runs with
    /// `PROTON_LOG=1`), never through a link. The caller masks what looks like a secret.
    fn log(&self, id: &Id, lines: usize) -> Option<Vec<String>> {
        let appid = appid(id)?;
        let text = tail(
            &self.places.home.join(format!("steam-{appid}.log")),
            MAX_LOG,
        )?;
        let all: Vec<&str> = text.lines().collect();
        Some(
            all[all.len().saturating_sub(lines)..]
                .iter()
                .map(|line| (*line).to_owned())
                .collect(),
        )
    }

    /// The client's `logs/gameprocess_log.txt`, after the one it kept from before its last
    /// start (lot J-41).
    fn last_launch(&self, id: &Id) -> Option<Launched> {
        let appid = appid(id)?;
        let logs = self.steam.root.join("logs");
        let text: String = ["gameprocess_log.previous.txt", "gameprocess_log.txt"]
            .iter()
            .filter_map(|name| tail(&logs.join(name), MAX_PROCESS_LOG))
            .collect::<Vec<_>>()
            .join("\n");
        last_launch(&text, appid)
    }

    /// Hands the running client `steam://install/<appid>` (ADR 0062, amended for #862): its
    /// install dialog (library, size, « Installer ») shows in our frame, and the client writes
    /// the game's manifest itself. Never a manifest of ours: one written by hand made the client
    /// crash at every start and downloaded nothing.
    fn install_game(&self, id: &Id) -> Result<(), Error> {
        let appid = appid(id).ok_or_else(|| Error::NotFound(id.to_string()))?;
        self.client.open(Address::Install(appid)).map_err(failed)
    }

    /// Hands the client `steam://uninstall/<appid>` (issue #864): Steam asks in its own window,
    /// shown in our frame, then removes the game itself, running on. Never with the client
    /// stopped: a game running and the other downloads would stop with it.
    fn uninstall(&self, id: &Id) -> Result<(), Error> {
        let manifest = self.manifest(id)?;
        self.client
            .open(Address::Uninstall(manifest.appid))
            .map_err(failed)
    }

    fn relocate(&self, id: &Id, library: &Path, moved: &mut dyn FnMut(u64)) -> Result<(), Error> {
        let manifest = self.manifest(id)?;
        self.stopped(|| ops::move_to(&manifest, library, moved))
    }

    /// Steam starts a game under its `reaper` (`… SteamLaunch AppId=<appid> -- …`), which
    /// takes the game's processes down with it: it is told to end, as the client's « Stop ».
    fn stop(&self, id: &Id) -> Result<(), Error> {
        let appid = appid(id).ok_or_else(|| Error::NotFound(id.to_string()))?;
        let pids = reapers(std::path::Path::new("/proc"), appid);
        if pids.is_empty() {
            return Err(Error::NotFound(id.to_string()));
        }
        for pid in pids {
            // SAFETY: `kill` takes a pid and a signal number, no memory; a pid gone since is
            // only an error.
            let _ = unsafe { libc::kill(pid, libc::SIGTERM) };
        }
        Ok(())
    }

    fn verify(&self, id: &Id) -> Result<(), Error> {
        let appid = appid(id).ok_or_else(|| Error::NotFound(id.to_string()))?;
        self.client.open(Address::Validate(appid)).map_err(failed)
    }

    /// Stops the client, which keeps its downloads' state in their manifests: all of them pause.
    fn pause_downloads(&self) -> Result<(), Error> {
        self.paused.store(true, Ordering::Relaxed);
        self.client.stop().map_err(failed)
    }

    fn resume_downloads(&self) -> Result<(), Error> {
        self.paused.store(false, Ordering::Relaxed);
        self.client.start().map_err(failed)
    }

    fn tools(&self) -> Vec<Tool> {
        proton::tools(&self.steam)
            .into_iter()
            .map(|t| Tool {
                name: t.name,
                display: t.display,
            })
            .collect()
    }

    fn chosen_tool(&self, id: &Id) -> Option<String> {
        proton::chosen(&proton::config_file(&self.steam), appid(id)?)
    }

    fn choose_tool(&self, id: &Id, tool: Option<&str>) -> Result<(), Error> {
        let appid = appid(id).ok_or_else(|| Error::NotFound(id.to_string()))?;
        let config = proton::config_file(&self.steam);
        self.stopped(|| ops::choose_tool(&config, appid, tool))
    }

    fn repair_prefix(&self, id: &Id, stamp: &str) -> Result<(), Error> {
        let manifest = self.manifest(id)?;
        self.stopped(|| ops::repair_prefix(&manifest.library, manifest.appid, stamp).map(|_| ()))
    }
}

/// The last `max` bytes of the file `path`, never through a link.
fn tail(path: &Path, max: u64) -> Option<String> {
    let mut file: File = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let size = file.metadata().ok().filter(|m| m.is_file())?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(max))).ok()?;
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The last start of `appid` in the client's game process log: from the first process it
/// tracks to the last one it lets go. Its lines read `[2026-12-05 21:04:10] AppID 620 adding PID
/// 4242 as a tracked process "…"` and `[…] AppID 620 no longer tracking PID 4242, exit code 0`;
/// `Client version` starts a new client, which tracks nothing yet.
pub fn last_launch(log: &str, appid: u32) -> Option<Launched> {
    let mut last: Option<Launched> = None;
    let mut tracked: Vec<u32> = Vec::new();
    let mut code = 0;
    for line in log.lines() {
        let Some((at, rest)) = stamped(line) else {
            continue;
        };
        if rest.starts_with("Client version") {
            tracked.clear();
            continue;
        }
        let Some((app, rest)) = rest.strip_prefix("AppID ").and_then(|r| r.split_once(' ')) else {
            continue;
        };
        if app.parse::<u32>().ok() != Some(appid) {
            continue;
        }
        if let Some(pid) = rest
            .strip_prefix("adding PID ")
            .and_then(|r| r.split(' ').next())
            .and_then(|p| p.parse::<u32>().ok())
        {
            if tracked.is_empty() {
                last = Some(Launched { at, ended: None });
                code = 0;
            }
            if tracked.len() < MAX_TRACKED {
                tracked.push(pid);
            }
        } else if let Some((pid, exit)) = rest
            .strip_prefix("no longer tracking PID ")
            .and_then(|r| r.split_once(", exit code "))
            .and_then(|(p, c)| Some((p.parse::<u32>().ok()?, c.trim().parse::<i64>().ok()?)))
        {
            let before = tracked.len();
            tracked.retain(|p| *p != pid);
            if code == 0 {
                code = exit;
            }
            if before > 0
                && tracked.is_empty()
                && let Some(launch) = &mut last
            {
                launch.ended = Some((at.saturating_sub(launch.at), code));
            }
        }
    }
    last
}

/// A line's `[YYYY-MM-DD HH:MM:SS] ` stamp, in seconds since 1970 as if it were UTC, and the
/// rest of the line.
fn stamped(line: &str) -> Option<(u64, &str)> {
    let (stamp, rest) = line.strip_prefix('[')?.split_once("] ")?;
    let (date, time) = stamp.split_once(' ')?;
    let numbers = |text: &str, sep: char| -> Option<[i64; 3]> {
        let mut parts = text.split(sep).map(|p| p.parse::<i64>().ok());
        let found = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(found)
    };
    let [year, month, day] = numbers(date, '-')?;
    let [hour, minute, second] = numbers(time, ':')?;
    let valid = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && (0..24).contains(&hour)
        && (0..60).contains(&minute)
        && (0..=60).contains(&second);
    if !valid {
        return None;
    }
    // Days since 1970 of a date of the Gregorian calendar (Howard Hinnant's `days_from_civil`).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
    Some((u64::try_from(seconds).ok()?, rest))
}

/// The pids under `proc` of Steam's `reaper` for `appid`, the user's own only being readable.
pub fn reapers(proc: &Path, appid: u32) -> Vec<i32> {
    let wanted = format!("AppId={appid}");
    let Ok(entries) = std::fs::read_dir(proc) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok())
        .filter(|pid| {
            let Ok(line) = std::fs::read(proc.join(pid.to_string()).join("cmdline")) else {
                return false;
            };
            let words: Vec<&[u8]> = line.split(|b| *b == 0).collect();
            words.iter().any(|w| w.ends_with(b"reaper"))
                && words.contains(&&b"SteamLaunch"[..])
                && words.contains(&wanted.as_bytes())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A Windows game installed and never started has no prefix yet: it runs with Proton all
    /// the same (issue #876). A Linux game runs natively unless a Proton version is chosen.
    #[test]
    fn proton_or_native_from_the_systems_of_the_game() {
        let dir = std::env::temp_dir().join(format!("games-source-os-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let root = home.join(".local/share/Steam");
        for (appid, name) in [
            (2001, "Windows Quest"),
            (2002, "Linux Quest"),
            (2003, "Forced Quest"),
            (2004, "Unknown Quest"),
            (2005, "Ran Quest"),
        ] {
            write(
                &root.join(format!("steamapps/appmanifest_{appid}.acf")),
                &format!(
                    "\"AppState\" {{ \"appid\" \"{appid}\" \"name\" \"{name}\" \
                     \"installdir\" \"{name}\" \"StateFlags\" \"4\" }}"
                ),
            );
        }
        std::fs::create_dir_all(root.join("steamapps/compatdata/2005/pfx")).unwrap();
        std::fs::create_dir_all(root.join("appcache")).unwrap();
        std::fs::write(
            root.join("appcache/appinfo.vdf"),
            crate::appinfo::tests::file_with(
                29,
                &[
                    (2001, "Windows Quest", "Game", "Windows Quest", "windows"),
                    (2002, "Linux Quest", "Game", "Linux Quest", "windows,linux"),
                    (2003, "Forced Quest", "Game", "Forced Quest", "linux"),
                    (2005, "Ran Quest", "Game", "Ran Quest", "windows"),
                ],
            ),
        )
        .unwrap();
        write(
            &root.join("config/config.vdf"),
            "\"InstallConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \
             \"CompatToolMapping\" { \"0\" { \"name\" \"proton_experimental\" } \
             \"2003\" { \"name\" \"proton_9\" } } } } } }",
        );
        write(&bin.join("steam"), "");
        let source = SteamSource::find(&Places::at(&home, &dir, &bin)).unwrap();
        let details = |appid: u32| source.details(&id(appid));
        assert_eq!(
            details(2001).runtime,
            Runtime::Compat,
            "before its first start"
        );
        assert_eq!(details(2001).documents_linked, None, "no prefix yet");
        assert_eq!(
            details(2002).runtime,
            Runtime::Native,
            "the default tool is not for it"
        );
        assert_eq!(details(2003).runtime, Runtime::Compat, "Proton chosen");
        assert_eq!(
            details(2004).runtime,
            Runtime::Native,
            "not described, no prefix"
        );
        assert_eq!(details(2005).runtime, Runtime::Compat);
        assert_eq!(details(2005).documents_linked, Some(false));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lists_reads_the_log_and_launches_by_appid() {
        let dir = std::env::temp_dir().join(format!("games-source-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let steamapps = home.join(".local/share/Steam/steamapps");
        let manifest = |appid: &str, name: &str, flags: u32| {
            format!(
                "\"AppState\" {{ \"appid\" \"{appid}\" \"name\" \"{name}\" \"installdir\" \
                 \"{name}\" \"StateFlags\" \"{flags}\" \"SizeOnDisk\" \"1500\" \
                 \"BytesToDownload\" \"100\" \"BytesDownloaded\" \"40\" }}"
            )
        };
        write(
            &steamapps.join("appmanifest_1145360.acf"),
            &manifest("1145360", "Hades", 4),
        );
        write(
            &steamapps.join("appmanifest_400.acf"),
            &manifest("400", "Portal", 1026 | 256),
        );
        write(
            &steamapps.join("appmanifest_1493710.acf"),
            &manifest("1493710", "Proton 8.0", 4),
        );
        write(&home.join("steam-1145360.log"), "one\ntwo\nthree\n");
        write(&bin.join("steam"), "");
        let places = Places::at(&home, &dir, &bin);
        let source = SteamSource::find(&places).unwrap();
        let games = source.games();
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        assert!(
            names.contains(&"Hades") && names.contains(&"Portal"),
            "{names:?}"
        );
        assert!(!names.contains(&"Proton 8.0"), "a tool is not a game");
        let hades = games.iter().find(|g| g.name == "Hades").unwrap();
        assert!(hades.installed && hades.size == Some(1500));
        assert_eq!(hades.id.as_str(), "steam:1145360");
        let portal = Id::parse("steam:400").unwrap();
        let progress = source.progress(&portal).unwrap();
        assert_eq!(
            (progress.status, progress.done, progress.total),
            (Status::Downloading, 40, 100)
        );
        assert!(source.progress(&hades.id).is_none());
        assert_eq!(source.log(&hades.id, 2).unwrap(), ["two", "three"]);
        assert!(source.log(&portal, 2).is_none());
        let launch = source.launch(&hades.id).unwrap();
        assert_eq!(launch.args, ["steam://rungameid/1145360"]);
        assert!(source.launch(&Id::new("lutris", "hades")).is_err());
        // The reaper of a game, found by its command line.
        let proc = dir.join("proc");
        for (pid, line) in [
            (
                "4242",
                "/steam/ubuntu12_32/reaper\0SteamLaunch\0AppId=1145360\0--\0game.exe\0",
            ),
            (
                "4243",
                "/steam/ubuntu12_32/reaper\0SteamLaunch\0AppId=400\0--\0x\0",
            ),
            ("4244", "bash\0AppId=1145360\0"),
        ] {
            write(&proc.join(pid).join("cmdline"), line);
        }
        assert_eq!(reapers(&proc, 1_145_360), [4242]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Lot J-41: the last start of a game from the client's game process log, the one kept from
    /// before its last start first; a Proton game tracks two processes, the start ends with the
    /// last one; a client stopped while the game ran leaves that start without an end.
    #[test]
    fn the_last_launch_from_the_game_process_log() {
        let dir = std::env::temp_dir().join(format!("games-launched-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let logs = home.join(".local/share/Steam/logs");
        write(
            &logs.join("gameprocess_log.previous.txt"),
            "[2026-12-04 20:00:00] Client version: 1700000000\n\
             [2026-12-04 20:01:00] AppID 620 adding PID 100 as a tracked process \"reaper\"\n\
             [2026-12-04 22:01:00] AppID 620 no longer tracking PID 100, exit code 0\n",
        );
        write(
            &logs.join("gameprocess_log.txt"),
            "[2026-12-05 21:04:10] Client version: 1700000001\n\
             [2026-12-05 21:04:12] AppID 620 adding PID 4242 as a tracked process \"reaper\"\n\
             [2026-12-05 21:04:13] AppID 620 adding PID 4250 as a tracked process \"game.exe\"\n\
             [2026-12-05 21:04:15] AppID 700 adding PID 5000 as a tracked process \"other\"\n\
             [2026-12-05 21:04:19] AppID 620 no longer tracking PID 4250, exit code 1\n\
             [2026-12-05 21:04:20] AppID 620 no longer tracking PID 4242, exit code 0\n\
             [2026-12-05 21:04:20] Remove 620 from running list\n",
        );
        write(&bin.join("steam"), "");
        std::fs::create_dir_all(home.join(".local/share/Steam/steamapps")).unwrap();
        let source = SteamSource::find(&Places::at(&home, &dir, &bin)).unwrap();
        // 2026-12-05 21:04:12, read as UTC.
        let at = 1_796_504_652;
        assert_eq!(
            source.last_launch(&id(620)),
            Some(Launched {
                at,
                ended: Some((8, 1))
            }),
            "ended after 8 s, its game's exit code kept"
        );
        assert_eq!(
            source.last_launch(&id(700)),
            Some(Launched {
                at: at + 3,
                ended: None
            })
        );
        assert_eq!(source.last_launch(&id(800)), None, "never started");
        let earlier = "[2026-12-04 20:01:00] AppID 620 adding PID 100 as a tracked process\n\
                       [2026-12-04 20:02:00] Client version: 1700000001\n\
                       [2026-12-04 20:03:00] AppID 620 no longer tracking PID 100, exit code 0\n";
        assert_eq!(
            last_launch(earlier, 620).map(|l| l.ended),
            Some(None),
            "the client stopped meanwhile: its end is not known"
        );
        assert_eq!(
            last_launch("[2026-13-01 00:00:00] AppID 620 adding PID 1", 620),
            None
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #862: a game the account owns, not installed, is installed by Steam's own dialog: the
    /// client is handed `steam://install/<appid>` and no manifest is written by us. #864: it is
    /// uninstalled the same way, by `steam://uninstall/<appid>`.
    #[test]
    fn installs_through_the_client_never_a_manifest_of_ours() {
        let dir = std::env::temp_dir().join(format!("games-install-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let root = home.join(".local/share/Steam");
        write(
            &root.join("steamapps/libraryfolders.vdf"),
            &format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}",
                root.display()
            ),
        );
        write(
            &root.join("config/loginusers.vdf"),
            "\"users\" { \"76561197960265738\" { \"AccountName\" \"someone\" \
             \"PersonaName\" \"Watson\" \"RememberPassword\" \"1\" \"MostRecent\" \"1\" } }",
        );
        write(
            &root.join("userdata/10/config/localconfig.vdf"),
            "\"UserLocalConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \
             \"620\" { } } } } } }",
        );
        std::fs::create_dir_all(root.join("appcache")).unwrap();
        std::fs::write(
            root.join("appcache/appinfo.vdf"),
            crate::appinfo::tests::file(29, &[(620, "Portal 2", "Game", "Portal 2")]),
        )
        .unwrap();
        // A client that writes down what it is asked.
        let asked = dir.join("asked");
        write(
            &bin.join("steam"),
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" >> '{}'\n",
                asked.display()
            ),
        );
        std::fs::set_permissions(
            bin.join("steam"),
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        let source = SteamSource::find(&Places::at(&home, &dir, &bin)).unwrap();
        let portal = id(620);
        assert!(
            source
                .games()
                .iter()
                .any(|g| g.id == portal && !g.installed),
            "owned, not installed"
        );
        source.install_game(&portal).unwrap();
        let start = std::time::Instant::now();
        let words = loop {
            let words = std::fs::read_to_string(&asked).unwrap_or_default();
            if words.contains("steam://") || start.elapsed().as_secs() > 10 {
                break words;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert!(
            words.lines().any(|w| w == "steam://install/620"),
            "the client is asked to install: {words:?}"
        );
        assert!(
            !root.join("steamapps/appmanifest_620.acf").exists(),
            "no manifest written by us"
        );
        assert!(source.downloads().is_empty());

        // #864: installed, it is removed by Steam's own question, the client never stopped and
        // no file of the game touched by us.
        write(
            &root.join("steamapps/appmanifest_620.acf"),
            "\"AppState\" { \"appid\" \"620\" \"name\" \"Portal 2\" \
             \"installdir\" \"Portal 2\" \"StateFlags\" \"4\" }",
        );
        write(&root.join("steamapps/common/Portal 2/game.bin"), "");
        std::fs::remove_file(&asked).unwrap();
        source.uninstall(&portal).unwrap();
        let start = std::time::Instant::now();
        let words = loop {
            let words = std::fs::read_to_string(&asked).unwrap_or_default();
            if words.contains("steam://") || start.elapsed().as_secs() > 10 {
                break words;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert!(
            words.lines().any(|w| w == "steam://uninstall/620"),
            "the client is asked to uninstall: {words:?}"
        );
        assert!(!words.contains("-shutdown"), "the client is not stopped");
        assert!(root.join("steamapps/common/Portal 2/game.bin").exists());
        assert!(root.join("steamapps/appmanifest_620.acf").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
