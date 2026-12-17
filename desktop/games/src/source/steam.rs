//! Steam as a source of games (ADR 0062): its games read from its files (`crate::steam`),
//! installed through the client's own dialog, its other changes made with its client stopped
//! (`crate::client`, `crate::ops`), Proton chosen per game.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{
    Art, Capabilities, Details, Error, Health, Id, Install, LastPlayed, Launch, Launched, Library,
    Listed, Places, Played, Progress, Runtime, Settings, Source, Starting, Status, Tool,
};
use crate::client::{self, Address, Client};
use crate::steam::{FLATPAK, Manifest, Steam, live};
use crate::vdf::Vdf;
use crate::{documents, ops, proton};

pub const KEY: &str = "steam";
/// Bytes read of a Proton log's end, at most.
const MAX_LOG: u64 = 256 * 1024;
/// Bytes read of the end of each of the client's game process logs, at most.
const MAX_PROCESS_LOG: u64 = 512 * 1024;
/// Processes followed at once for one game, at most: the log is not ours.
const MAX_TRACKED: usize = 64;
/// Bytes read of what the client logged since a launch, at most.
const MAX_LAUNCH_LOG: u64 = 256 * 1024;
/// The variable that makes Proton write the game's journal, `~/steam-<appid>.log`, which
/// Sherlock reads (issue #873): given to every game the client started here runs.
pub const JOURNAL: (&str, &str) = ("PROTON_LOG", "1");
/// Wine's channels in that journal (issue #934): its errors only, which are what Sherlock reads
/// (`err:module`, `err:seh`, `err:vulkan`…), with the time and the process of each line. Proton's
/// own default with `PROTON_LOG` adds the traces of `+seh`, `+debugstr`, `+loaddll`, `+mscoree`,
/// thousands of lines a minute and some processor time. Proton keeps a `WINEDEBUG` it is given.
pub const JOURNAL_CHANNELS: (&str, &str) = ("WINEDEBUG", "+timestamp,+pid,+tid,fixme-all");
/// Past this size, the journal of the game running keeps only its last `JOURNAL_KEPT` bytes.
pub const JOURNAL_CAP: u64 = 20 * 1024 * 1024;
pub const JOURNAL_KEPT: u64 = 4 * 1024 * 1024;

/// The variable that closes the card's words in a game's launch options (lot J-43): they are
/// put first, the user's own after, and replaced up to this one at the next change.
pub const CARD_MARK: &str = "SHERLOCKOS_CARD";

/// The launch options `current` with `card`'s variables first, `CARD_MARK` last among them
/// (`card` holds it), then the user's own: before `%command%`, or with `%command%` added
/// before arguments. An empty `card` takes ours away. The words written before are replaced.
pub fn with_card(current: &str, card: &[(String, String)]) -> String {
    let own = without_card(current);
    if card.is_empty() {
        return own;
    }
    let mut words: Vec<String> = card.iter().map(|(k, v)| format!("{k}={v}")).collect();
    if !own.contains("%command%") {
        words.push("%command%".to_owned());
    }
    if !own.is_empty() {
        words.push(own);
    }
    words.join(" ")
}

/// The user's own launch options: `current` without our variables, up to `CARD_MARK`, nor the
/// `%command%` we added after them when nothing else needs it.
fn without_card(current: &str) -> String {
    let current = current.trim();
    let mark = format!("{CARD_MARK}=");
    let mut rest = current;
    let mut ours = false;
    while let Some(word) = rest.split_whitespace().next() {
        let assignment = word.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        });
        if !assignment {
            break;
        }
        rest = rest.trim_start()[word.len()..].trim_start();
        if word.starts_with(&mark) {
            ours = true;
            break;
        }
    }
    if !ours {
        return current.to_owned();
    }
    match rest.strip_prefix("%command%") {
        Some(after)
            if !after.contains("%command%")
                && after.chars().next().is_none_or(char::is_whitespace) =>
        {
            after.trim().to_owned()
        }
        _ => rest.to_owned(),
    }
}

/// The launch options of `appid` in `config`, empty when none or when the file is not there
/// yet; `None` when the file is there but is not one the interface can change: it is never
/// written then.
fn options_of(config: &Path, appid: u32) -> Option<String> {
    if !config.exists() {
        return Some(String::new());
    }
    let doc = whole(config)?;
    let id = appid.to_string();
    let path = [
        crate::compat::APPS.as_slice(),
        &[id.as_str(), "LaunchOptions"],
    ]
    .concat();
    Some(doc.value.text_at(&path).unwrap_or_default().to_owned())
}

/// A KeyValues file of the client read whole, every map closed: one the interface may write.
fn whole(path: &Path) -> Option<crate::vdf::Document> {
    let text = crate::steam::read(path)?;
    crate::vdf::complete(&text)
        .then(|| crate::vdf::parse(&text))
        .flatten()
}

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
    /// What the client writes as a download runs, followed between two looks (issue #913).
    live: live::Watch,
    /// The game asked to start last, and where the client's console and shader logs ended
    /// then: what they say after is about that launch (lot J-44).
    launched: Mutex<Option<(u32, u64, u64)>>,
}

impl SteamSource {
    /// Writes `card` into the launch options of `appid` in the account's `localconfig.vdf`
    /// when they do not hold it yet. The client keeps that file in memory and writes it again
    /// as it stops: it is stopped first, and `open` starts it again with the game. Not while
    /// another game runs, which would end with the client: that game keeps its options.
    /// `launch` through the client's runner, when there is one: a client it starts runs on the
    /// dedicated card, as the desktop's (lot Q-321).
    fn on_card(&self, mut launch: Launch) -> Launch {
        if let Some(runner) = &self.client.runner {
            let program = std::mem::replace(&mut launch.program, runner.program.clone());
            launch
                .args
                .insert(0, program.to_string_lossy().into_owned());
        }
        launch
    }

    /// A client running off the dedicated card, started by someone else than the desktop's
    /// launcher (a terminal, a script): stopped, so that the launch starts it again through
    /// the runner. Left while a game runs, which the stop would end (lot Q-321).
    fn onto_its_card(&self) -> Result<(), Error> {
        if !self.client.off_its_card() {
            return Ok(());
        }
        if !launched(&self.client.proc).is_empty() {
            tracing::warn!("Steam's client runs off the dedicated card, a game with it: left");
            return Ok(());
        }
        tracing::info!("Steam's client runs off the dedicated card: started again on it");
        self.client.stop().map_err(failed)
    }

    fn give_card(&self, appid: u32, card: &[(String, String)]) -> Result<(), Error> {
        let Some(config) = crate::compat::localconfig(&self.steam) else {
            return Ok(());
        };
        let current = match options_of(&config, appid) {
            Some(current) => current,
            None => return Ok(()),
        };
        let wanted = with_card(&current, card);
        if wanted == current {
            return Ok(());
        }
        if !launched(&self.client.proc).is_empty() {
            tracing::warn!(appid, "a game runs: the card is not written");
            return Ok(());
        }
        self.client.stop().map_err(failed)?;
        // Read again: the client wrote the file as it stopped.
        let mut doc = match whole(&config) {
            Some(doc) => doc,
            None if !config.exists() => {
                crate::vdf::Document::new("UserLocalConfigStore", Vdf::map())
            }
            None => return Err(Error::Failed(format!("{} unreadable", config.display()))),
        };
        let app = crate::compat::APPS
            .iter()
            .fold(&mut doc.value, |v, key| v.map_mut(key))
            .map_mut(&appid.to_string());
        let wanted = with_card(app.text_at(&["LaunchOptions"]).unwrap_or_default(), card);
        if wanted.is_empty() {
            app.remove("LaunchOptions");
        } else {
            app.set("LaunchOptions", Vdf::Text(wanted));
        }
        tracing::info!(appid, "the card written in the game's launch options");
        ops::write_whole(&config, &crate::vdf::write(&doc)).map_err(failed)
    }

    pub fn find(places: &Places) -> Option<Self> {
        let steam = Steam::find(&places.home)?;
        let mut client = Client::new(steam.clone(), Vec::new());
        client.path = std::env::split_paths(&places.path).collect();
        Some(Self {
            steam,
            client,
            places: places.clone(),
            live: live::Watch::default(),
            launched: Mutex::new(None),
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

    /// Stops the client, makes `change`, starts it again.
    fn stopped<T>(&self, change: impl FnOnce() -> Result<T, ops::Error>) -> Result<T, Error> {
        self.client.stop().map_err(failed)?;
        let done = change().map_err(failed);
        self.client.start().map_err(failed)?;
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

    fn stamp(&self) -> Option<u64> {
        Some(self.steam.stamp())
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

    /// The client's `RunningAppID`, while the game's processes are there: it stays when the
    /// client ends during a game (issue #866).
    /// The game whose processes are there. The client's `RunningAppID` names it when it is
    /// written, but a client started by the Games interface did not write it during a whole
    /// game on the laptop (issue #866), and it can outlive the game: the processes decide.
    fn running(&self) -> Option<Id> {
        let launched = launched(&self.client.proc);
        self.steam
            .running()
            .filter(|appid| launched.contains(appid))
            .or_else(|| launched.first().copied())
            .map(id)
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
            self.client.start().map_err(failed)?;
        }
        Ok(())
    }

    /// Never again by itself once the client crashed twice in a row (issue #863).
    fn start_background(&self) -> Result<(), Error> {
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
            .map(|launch| self.on_card(launch))
    }

    fn open_in_launcher(&self, id: &Id) -> Option<Launch> {
        let appid = appid(id)?;
        let address = format!("steam://nav/games/details/{appid}");
        self.places
            .launcher(self.install(), "steam", FLATPAK, vec![address])
            .ok()
            .map(|launch| self.on_card(launch))
    }

    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        let appid = appid(id).ok_or_else(|| Error::NotFound(id.to_string()))?;
        let address = Address::Run(appid).url();
        self.places
            .launcher(self.install(), "steam", FLATPAK, vec![address])
            .map(|launch| self.on_card(launch))
    }

    /// Hands the client `steam://rungameid/<appid>`: a client not running yet is started here,
    /// with the game's journal (issue #866). The card's variables go into the game's own launch
    /// options first (issue #874).
    fn start_game(&self, id: &Id, card: &[(String, String)]) -> Option<Result<(), Error>> {
        let Some(appid) = appid(id) else {
            return Some(Err(Error::NotFound(id.to_string())));
        };
        if let Err(error) = self.onto_its_card() {
            return Some(Err(error));
        }
        if let Err(error) = self.give_card(appid, card) {
            return Some(Err(error));
        }
        let logs = self.steam.root.join("logs");
        let end = |name: &str| std::fs::metadata(logs.join(name)).map_or(0, |m| m.len());
        *self.launched.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((appid, end(CONSOLE_LOG), end(SHADER_LOG)));
        Some(self.client.open(Address::Run(appid)).map_err(failed))
    }

    /// The client starting, then the step its console log names for the launch asked last,
    /// with the shaders' progress from its shader log.
    fn starting(&self, id: &Id) -> Option<Starting> {
        let appid = appid(id)?;
        if !self.client.running() {
            return Some(Starting::Launcher);
        }
        let (asked, console, shaders) = (*self.launched.lock().unwrap_or_else(|e| e.into_inner()))?;
        if asked != appid {
            return None;
        }
        let logs = self.steam.root.join("logs");
        match launch_step(&since(&logs.join(CONSOLE_LOG), console)?, appid)? {
            Starting::Shaders(_) => Some(Starting::Shaders(
                since(&logs.join(SHADER_LOG), shaders).and_then(|log| shaders_done(&log, appid)),
            )),
            step => Some(step),
        }
    }

    /// The manifests' downloads, as the client's content log and download folders say they
    /// stand now: the manifests are rewritten only now and then (issue #913).
    fn downloads(&self) -> Vec<(Id, Progress)> {
        let all = self.steam.manifests();
        // A download left without its manifest: paused, to take up again (issue #913).
        let interrupted: Vec<(Id, Progress)> = self
            .steam
            .interrupted(&all)
            .into_iter()
            .map(|appid| {
                let progress = Progress {
                    status: Status::Paused,
                    done: 0,
                    total: 0,
                };
                (id(appid), progress)
            })
            .collect();
        let manifests: Vec<Manifest> = all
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
            .chain(interrupted)
            .collect()
    }

    /// The processes under the client's `reaper` of the game.
    fn processes(&self, id: &Id) -> Vec<u32> {
        let Some(appid) = appid(id) else {
            return Vec::new();
        };
        let reapers: Vec<u32> = reapers(&self.client.proc, appid)
            .into_iter()
            .filter_map(|pid| u32::try_from(pid).ok())
            .collect();
        client::tree(&self.client.proc, &reapers)
    }

    fn configure(&mut self, settings: &Settings) {
        self.client.offload = settings.offload.clone();
        for (name, value) in [JOURNAL, JOURNAL_CHANNELS] {
            self.client
                .offload
                .push((name.to_owned(), value.to_owned()));
        }
        self.client.prepare = settings.prepare;
        self.client.runner = settings.runner.clone();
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

    /// Proton writes the journal in append mode: what it writes after the cut goes after the
    /// end kept, never over it.
    fn bound_log(&self, id: &Id) {
        let Some(appid) = appid(id) else {
            return;
        };
        let path = self.places.home.join(format!("steam-{appid}.log"));
        if let Err(error) = bound(&path, JOURNAL_CAP, JOURNAL_KEPT) {
            tracing::warn!(%error, game = id.as_str(), "the game's journal is not cut");
        }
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

/// Cuts the file `path` past `cap` bytes to its last `kept` bytes, from the start of a line,
/// never through a link: whether it was cut.
pub fn bound(path: &Path, cap: u64, kept: u64) -> std::io::Result<bool> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .append(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let size = file.metadata()?.len();
    if size <= cap {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(size.saturating_sub(kept)))?;
    let mut end = Vec::new();
    (&mut file).take(kept).read_to_end(&mut end)?;
    let from = end.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
    // Appended too: a line Proton writes meanwhile comes before the end kept, never under it.
    file.set_len(0)?;
    std::io::Write::write_all(&mut file, &end[from..])?;
    Ok(true)
}

/// The client's logs of its launches and of the shaders it prepares.
const CONSOLE_LOG: &str = "console_log.txt";
const SHADER_LOG: &str = "shader_log.txt";

/// What `path` holds past `offset`, its last `MAX_LAUNCH_LOG` bytes at most; all of it when it
/// is shorter (the client started again and began a new one).
fn since(path: &Path, offset: u64) -> Option<String> {
    let size = std::fs::symlink_metadata(path).ok()?.len();
    let from = if size < offset { 0 } else { offset };
    tail(path, (size - from).min(MAX_LAUNCH_LOG))
}

/// The step of `appid`'s launch in the client's console log, from its last line about it:
/// `[…] GameAction [AppID 620, ActionID 1] : LaunchApp changed task to SynchronizingCloud
/// with ""` or `… : LaunchApp waiting for user response to ProcessingShaderCache ""`. `None`
/// for a step that takes no time to say, and once the game's process is created.
pub fn launch_step(log: &str, appid: u32) -> Option<Starting> {
    let wanted = format!("GameAction [AppID {appid},");
    let line = log
        .lines()
        .rev()
        .find(|l| l.contains(&wanted) && l.contains("LaunchApp "))?;
    let (_, said) = line.split_once("LaunchApp ")?;
    let task = |rest: &str| rest.split_whitespace().next().unwrap_or("").to_owned();
    if let Some(rest) = said.strip_prefix("waiting for user response to ") {
        return Some(match task(rest).as_str() {
            "ProcessingShaderCache" => Starting::Shaders(None),
            _ => Starting::Question,
        });
    }
    match task(said.strip_prefix("changed task to ")?).as_str() {
        "SynchronizingCloud" => Some(Starting::Cloud),
        "ProcessingShaderCache" => Some(Starting::Shaders(None)),
        _ => None,
    }
}

/// How far the client prepared `appid`'s shaders, from its shader log's last line about it:
/// `[…] Still replaying 620 (55%, 23876/42752).`
pub fn shaders_done(log: &str, appid: u32) -> Option<u8> {
    let wanted = format!("Still replaying {appid} (");
    let line = log.lines().rev().find(|l| l.contains(&wanted))?;
    let (_, rest) = line.split_once(&wanted)?;
    rest.split('%')
        .next()?
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|p| *p <= 100)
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
/// The games the client's `reaper` processes started, by application id.
pub fn launched(proc: &Path) -> BTreeSet<u32> {
    let Ok(entries) = std::fs::read_dir(proc) else {
        return BTreeSet::new();
    };
    entries
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.parse::<i32>().is_ok())
        })
        .filter_map(|e| {
            let line = std::fs::read(e.path().join("cmdline")).ok()?;
            let words: Vec<&[u8]> = line.split(|b| *b == 0).collect();
            let reaper = words.iter().any(|w| w.ends_with(b"reaper"))
                && words.contains(&&b"SteamLaunch"[..]);
            reaper.then_some(())?;
            words.iter().find_map(|w| {
                std::str::from_utf8(w.strip_prefix(b"AppId=")?)
                    .ok()?
                    .parse()
                    .ok()
            })
        })
        .collect()
}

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
    use std::os::unix::process::ExitStatusExt as _;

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

    /// A game uninstalled in Steam itself, or installed there, changes the stamp the interface
    /// polls; a manifest rewritten in place does not (issue #930).
    #[test]
    fn the_stamp_follows_the_manifests_of_the_steamapps() {
        let dir = std::env::temp_dir().join(format!("games-source-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let steamapps = home.join(".local/share/Steam/steamapps");
        let manifest = |appid: u32, done: u32| {
            format!(
                "\"AppState\" {{ \"appid\" \"{appid}\" \"name\" \"Game {appid}\" \"installdir\" \
                 \"Game\" \"StateFlags\" \"4\" \"SizeOnDisk\" \"{done}\" }}"
            )
        };
        write(&steamapps.join("appmanifest_480.acf"), &manifest(480, 1));
        write(&bin.join("steam"), "");
        let source = SteamSource::find(&Places::at(&home, &dir, &bin)).unwrap();
        let first = source.stamp();
        assert!(first.is_some());
        assert_eq!(source.games().len(), 1);
        write(&steamapps.join("appmanifest_480.acf"), &manifest(480, 2));
        assert_eq!(source.stamp(), first, "a manifest rewritten: same games");
        write(&steamapps.join("appmanifest_220.acf"), &manifest(220, 1));
        let installed = source.stamp();
        assert_ne!(installed, first, "a game installed in Steam");
        std::fs::remove_file(steamapps.join("appmanifest_480.acf")).unwrap();
        assert_ne!(source.stamp(), installed, "a game uninstalled in Steam");
        assert_eq!(source.games().len(), 1);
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

    /// Issue #875: Steam's client died during a game, `RunningAppID` stayed in `registry.vdf`,
    /// and the game was taken for running: what was set for it was never put back.
    #[test]
    fn a_game_left_in_the_registry_runs_only_while_its_reaper_does() {
        let dir = std::env::temp_dir().join(format!("games-running-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let proc = dir.join("proc");
        std::fs::create_dir_all(home.join(".local/share/Steam/steamapps")).unwrap();
        std::fs::create_dir_all(&proc).unwrap();
        write(
            &home.join(".steam/registry.vdf"),
            "\"Registry\" { \"HKCU\" { \"Software\" { \"Valve\" { \"Steam\" { \
             \"RunningAppID\" \"2001\" } } } } }",
        );
        write(&bin.join("steam"), "");
        let source = SteamSource::find(&Places::at(&home, &dir, &bin))
            .unwrap()
            .with_client(|client| client.proc = proc.clone());
        assert_eq!(source.running(), None, "no client, no reaper");
        // The client gone, its game still there under its reaper.
        write(
            &proc.join("4242/cmdline"),
            "/steam/ubuntu12_32/reaper\0SteamLaunch\0AppId=2001\0--\0game\0",
        );
        assert_eq!(source.running(), Some(id(2001)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Lot J-44: what the client does between « Jouer » and the game, from its console log
    /// as it was written for a Proton game that prepared its shaders first, and the shaders'
    /// progress from its shader log; only what was written since the launch counts.
    #[test]
    fn the_steps_of_a_launch_from_the_client_logs() {
        let line = |task: &str| {
            format!("[2026-12-06 21:48:05] GameAction [AppID 70, ActionID 1] : LaunchApp {task}\n")
        };
        let mut log = String::from(
            "[2026-12-06 21:48:04] GameAction [AppID 700, ActionID 1] : LaunchApp waiting for user response to Eula \"\"\n",
        );
        assert_eq!(launch_step(&log, 70), None, "another game");
        log += &line("changed task to SynchronizingCloud with \"\"");
        assert_eq!(launch_step(&log, 70), Some(Starting::Cloud));
        log += &line("changed task to ShowInterstitials with \"\"");
        log += &line("waiting for user response to ShowInterstitials \"\"");
        assert_eq!(launch_step(&log, 70), Some(Starting::Question));
        log += &line("continues with user response \"ShowInterstitials\"");
        assert_eq!(launch_step(&log, 70), None, "answered at once");
        log += &line("changed task to ProcessingShaderCache with \"\"");
        log += &line("waiting for user response to ProcessingShaderCache \"\"");
        assert_eq!(launch_step(&log, 70), Some(Starting::Shaders(None)));
        let shaders = "[2026-12-06 21:48:05] Starting processing job for app 70!\n\
            [2026-12-06 21:48:11] Still replaying 70 (0%, 738/82687).\n\
            [2026-12-06 21:49:01] Still replaying 70 (55%, 23876/42752).\n";
        assert_eq!(shaders_done(shaders, 70), Some(55));
        assert_eq!(shaders_done(shaders, 7), None);
        log += &line("changed task to CreatingProcess with \"\"");
        log += &line("changed task to Completed with \"\"");
        assert_eq!(launch_step(&log, 70), None, "the game's process is there");

        // Through the source: the logs read from where they ended at « Jouer ».
        let dir = std::env::temp_dir().join(format!("games-starting-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let logs = home.join(".local/share/Steam/logs");
        write(
            &home.join(".local/share/Steam/steamapps/libraryfolders.vdf"),
            "",
        );
        let before = line("waiting for user response to Eula \"\"");
        write(&logs.join(CONSOLE_LOG), &before);
        write(&logs.join(SHADER_LOG), "");
        let places = Places::at(&home, &dir, &dir.join("bin"));
        let mut source = SteamSource::find(&places).unwrap();
        source.client.proc = dir.join("proc");
        let game = id(70);
        assert_eq!(
            source.starting(&game),
            Some(Starting::Launcher),
            "no client yet"
        );
        // A client answering: its pid, a process named steam.
        write(&home.join(".steam/steam.pid"), "4000");
        write(&dir.join("proc/4000/comm"), "steam\n");
        let task = dir.join("proc/4000/task/4000");
        write(
            &task.join("stat"),
            "4000 (steam) S 1 1 1 0 -1 0 0 0 0 0 7 3 0 0",
        );
        write(&task.join("status"), "voluntary_ctxt_switches:\t5\n");
        assert!(source.client.running());
        assert_eq!(source.starting(&game), None, "not asked to start");
        *source.launched.lock().unwrap() = Some((70, before.len() as u64, 0));
        assert_eq!(
            source.starting(&game),
            None,
            "the old question is not this launch's"
        );
        let mut console = std::fs::OpenOptions::new()
            .append(true)
            .open(logs.join(CONSOLE_LOG))
            .unwrap();
        use std::io::Write;
        console
            .write_all(line("waiting for user response to ProcessingShaderCache \"\"").as_bytes())
            .unwrap();
        write(&logs.join(SHADER_LOG), shaders);
        assert_eq!(source.starting(&game), Some(Starting::Shaders(Some(55))));
        assert_eq!(source.starting(&id(71)), None, "another game");

        // Running only while the game's processes are there (issue #866).
        let registry = "\"Registry\" { \"HKCU\" { \"Software\" { \"Valve\" { \"Steam\" { \"RunningAppID\" \"70\" } } } } }";
        write(&home.join(".steam/registry.vdf"), registry);
        assert_eq!(source.steam.running(), Some(70));
        assert_eq!(source.running(), None, "the client ended during the game");
        write(
            &dir.join("proc/4100/cmdline"),
            "/steam/reaper\0SteamLaunch\0AppId=70\0--\0game.exe\0",
        );
        assert_eq!(source.running(), Some(game));
        // A client that did not write the game it runs: its processes name it.
        write(&home.join(".steam/registry.vdf"), "\"Registry\" { }");
        assert_eq!(source.steam.running(), None);
        assert_eq!(source.running(), Some(id(70)), "the reaper names the game");
        // The games of the client started here write their journal, which Sherlock reads.
        source.configure(&Settings {
            offload: vec![("DRI_PRIME".into(), "1".into())],
            prepare: |command| command,
            runner: None,
        });
        for (name, value) in [JOURNAL, JOURNAL_CHANNELS] {
            let variable = (name.to_owned(), value.to_owned());
            assert!(source.client.offload.contains(&variable), "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Issue #934: the journal of a game stays under its cap: past it, only its last lines are
    /// kept, from the start of a line; one under the cap and a link are left alone.
    #[test]
    fn the_journal_of_a_game_is_cut_past_its_cap() {
        let dir = std::env::temp_dir().join(format!("games-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        write(
            &home.join(".local/share/Steam/steamapps/libraryfolders.vdf"),
            "",
        );
        let places = Places::at(&home, &dir, &dir.join("bin"));
        let source = SteamSource::find(&places).unwrap();
        let journal = home.join("steam-70.log");
        let line = |n: usize| {
            format!("{n:08}.123:0024:0028:err:module:import_dll Library X.dll not found\n")
        };
        let lines = (JOURNAL_CAP as usize) / line(0).len() + 1000;
        let text: String = (0..lines).map(line).collect();
        write(&journal, &text);
        assert!(std::fs::metadata(&journal).unwrap().len() > JOURNAL_CAP);
        source.bound_log(&id(70));
        let kept = std::fs::read_to_string(&journal).unwrap();
        assert!(
            kept.len() as u64 <= JOURNAL_KEPT,
            "{} bytes kept",
            kept.len()
        );
        assert!(kept.len() as u64 > JOURNAL_KEPT - line(0).len() as u64 * 2);
        assert!(kept.starts_with(&format!("{:08}.", lines - kept.lines().count())));
        assert!(kept.ends_with(&line(lines - 1)), "its end kept");
        // Under the cap: untouched.
        source.bound_log(&id(70));
        assert_eq!(std::fs::read_to_string(&journal).unwrap(), kept);
        // Never through a link.
        let target = dir.join("elsewhere.log");
        write(&target, &text);
        let _ = std::fs::remove_file(&journal);
        std::os::unix::fs::symlink(&target, &journal).unwrap();
        source.bound_log(&id(70));
        assert_eq!(std::fs::metadata(&target).unwrap().len(), text.len() as u64);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Issue #913: a download Steam left in `steamapps/downloading` without its manifest is a
    /// paused download (« Reprendre »), not a game to install; one with its manifest is listed
    /// once, from the manifest.
    #[test]
    fn a_download_left_without_its_manifest_is_paused() {
        let dir =
            std::env::temp_dir().join(format!("games-steam-interrupted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let steamapps = home.join(".local/share/Steam/steamapps");
        write(
            &steamapps.join("appmanifest_400.acf"),
            "\"AppState\" { \"appid\" \"400\" \"name\" \"Portal\" \"installdir\" \"Portal\" \
             \"StateFlags\" \"1538\" }",
        );
        write(&steamapps.join("downloading/state_7001_7002.patch"), "x");
        write(&steamapps.join("downloading/7003/data.pak"), "x");
        write(&steamapps.join("downloading/400/data.pak"), "x");
        write(&steamapps.join("downloading/state_400_401.patch"), "x");
        write(&steamapps.join("downloading/notes"), "x");
        write(&bin.join("steam"), "");
        let source = SteamSource::find(&Places::at(&home, &dir, &bin)).unwrap();
        let mut downloads: Vec<(String, Status)> = source
            .downloads()
            .into_iter()
            .map(|(id, p)| (id.as_str().to_owned(), p.status))
            .collect();
        downloads.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            downloads,
            [
                ("steam:400".to_owned(), Status::Paused),
                ("steam:7001".to_owned(), Status::Paused),
                ("steam:7003".to_owned(), Status::Paused),
            ]
        );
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

    fn nvidia() -> Vec<(String, String)> {
        [
            ("__NV_PRIME_RENDER_OFFLOAD", "1"),
            ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
            ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
            (CARD_MARK, "dedicated"),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .to_vec()
    }

    /// Issue #874: the card's variables go first in a game's launch options, the user's own
    /// kept after them, and are replaced, not added again, at the next change.
    #[test]
    fn the_card_goes_first_in_the_launch_options_and_is_replaced() {
        let ours = "__NV_PRIME_RENDER_OFFLOAD=1 __VK_LAYER_NV_optimus=NVIDIA_only \
                    __GLX_VENDOR_LIBRARY_NAME=nvidia SHERLOCKOS_CARD=dedicated";
        let integrated = vec![
            (
                "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE".to_owned(),
                "1".to_owned(),
            ),
            (CARD_MARK.to_owned(), "integrated".to_owned()),
        ];
        for own in [
            "",
            "-novid",
            "%command%",
            "%command% -novid",
            "DXVK_HUD=fps gamemoderun %command% -skipintro",
            "PROTON_LOG=1 %command%",
        ] {
            let written = with_card(own, &nvidia());
            assert!(written.starts_with(ours), "{own:?}: {written:?}");
            assert_eq!(written.matches("%command%").count(), 1, "{written:?}");
            assert_eq!(
                with_card(&written, &nvidia()),
                written,
                "{own:?}: unchanged"
            );
            let other = with_card(&written, &integrated);
            assert!(
                other.starts_with(
                    "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE=1 SHERLOCKOS_CARD=integrated"
                ),
                "{other:?}"
            );
            assert!(!other.contains("NVIDIA"), "replaced: {other:?}");
            let back = with_card(&other, &[]);
            assert!(!back.contains(CARD_MARK), "{back:?}");
            assert_eq!(
                with_card(&back, &nvidia()),
                written,
                "{own:?}: the same again"
            );
        }
        assert_eq!(with_card("", &nvidia()), format!("{ours} %command%"));
        assert_eq!(
            with_card("-novid", &nvidia()),
            format!("{ours} %command% -novid")
        );
        assert_eq!(
            with_card("gamemoderun %command%", &nvidia()),
            format!("{ours} gamemoderun %command%")
        );
        assert_eq!(with_card(&with_card("-novid", &nvidia()), &[]), "-novid");
        assert_eq!(with_card(&with_card("", &nvidia()), &[]), "");
        assert_eq!(
            with_card("DXVK_HUD=1 %command%", &[]),
            "DXVK_HUD=1 %command%",
            "the user's own, without ours, untouched"
        );
    }

    /// Issue #874: « Jouer » writes the card into the game's launch options, never into the
    /// client's environment, then hands the client the game; options that hold it already are
    /// not written again.
    /// Lot Q-321: a client someone started without the dedicated card's variables (from a
    /// terminal, before the game mode) is stopped at « Jouer », and the game asked of a client
    /// started again through the runner, as the desktop starts it: Detroit: Become Human ended
    /// at once under a client off its card.
    #[test]
    fn a_client_off_its_card_is_started_again_through_the_runner() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("games-runner-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        std::fs::create_dir_all(home.join(".local/share/Steam/steamapps")).unwrap();
        let executable = |path: &Path, text: &str| {
            write(path, text);
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        // The client: `-shutdown` ends the one running; otherwise what it is asked is written
        // down with the variable it gets.
        let asked = dir.join("asked");
        let pid_file = home.join(".steam/steam.pid");
        executable(
            &bin.join("steam"),
            &format!(
                "#!/bin/sh\nif [ \"$1\" = -shutdown ]; then kill \"$(cat '{}')\"; exit 0; fi\n\
                 printf '%s\\n' \"$@\" \"NV=$__NV_PRIME_RENDER_OFFLOAD\" >> '{}'\n",
                pid_file.display(),
                asked.display()
            ),
        );
        let runner = dir.join("gpu-run");
        executable(
            &runner,
            "#!/bin/sh\nexport __NV_PRIME_RENDER_OFFLOAD=1\nexec \"$@\"\n",
        );
        // The client running, started from a terminal: without the variable.
        let idle = dir.join("terminal/steam");
        executable(&idle, "#!/bin/sh\nread line\n");
        let mut running = std::process::Command::new(&idle)
            .stdin(std::process::Stdio::piped())
            .env_remove("__NV_PRIME_RENDER_OFFLOAD")
            .spawn()
            .unwrap();
        write(&pid_file, &running.id().to_string());
        // `/proc` with this client alone: no game runs.
        let proc = dir.join("proc");
        std::fs::create_dir_all(&proc).unwrap();
        let pid = running.id().to_string();
        std::os::unix::fs::symlink(Path::new("/proc").join(&pid), proc.join(&pid)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));

        let mut source = SteamSource::find(&Places::at(&home, &dir, &bin)).unwrap();
        source.configure(&Settings {
            offload: Vec::new(),
            prepare: |command| command,
            runner: Some(crate::client::Runner {
                program: runner.clone(),
                env: vec![("__NV_PRIME_RENDER_OFFLOAD".into(), "1".into())],
            }),
        });
        source.client.proc = proc;
        assert!(source.client.off_its_card());
        source.start_game(&id(620), &nvidia()).unwrap().unwrap();
        assert!(
            running.wait().unwrap().signal().is_some(),
            "the client off its card was stopped"
        );
        let start = std::time::Instant::now();
        let words = loop {
            let words = std::fs::read_to_string(&asked).unwrap_or_default();
            if words.contains("NV=") || start.elapsed().as_secs() > 10 {
                break words;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert!(
            words.lines().any(|w| w == "-silent"),
            "started again: {words:?}"
        );
        assert!(
            words.lines().any(|w| w == "steam://rungameid/620"),
            "{words:?}"
        );
        assert!(words.lines().any(|w| w == "NV=1"), "on its card: {words:?}");
        // « Ouvrir Steam » and a game's page start it there too.
        let launcher = source.launcher().unwrap();
        assert_eq!(launcher.program, runner);
        assert_eq!(launcher.args[0], bin.join("steam").to_string_lossy());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_card_is_given_to_the_game_not_to_the_client() {
        let dir = std::env::temp_dir().join(format!("games-card-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let root = home.join(".local/share/Steam");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        write(
            &root.join("config/loginusers.vdf"),
            "\"users\" { \"76561197960265738\" { \"AccountName\" \"someone\" \
             \"RememberPassword\" \"1\" \"MostRecent\" \"1\" } }",
        );
        let config = root.join("userdata/10/config/localconfig.vdf");
        write(
            &config,
            "\"UserLocalConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \
             \"620\" { \"LaunchOptions\" \"-novid\" \"Playtime\" \"12\" } } } } } \
             \"friends\" { \"name\" \"x\" } }",
        );
        // A client that writes down what it is asked, and the variables it gets.
        let asked = dir.join("asked");
        write(
            &bin.join("steam"),
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" \"NV=$__NV_PRIME_RENDER_OFFLOAD\" >> '{}'\n",
                asked.display()
            ),
        );
        std::fs::set_permissions(
            bin.join("steam"),
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        let mut source = SteamSource::find(&Places::at(&home, &dir, &bin)).unwrap();
        source.client.proc = dir.join("proc");
        source.configure(&Settings {
            offload: Vec::new(),
            prepare: |command| command,
            runner: None,
        });
        let portal = id(620);
        source.start_game(&portal, &nvidia()).unwrap().unwrap();
        let start = std::time::Instant::now();
        let words = loop {
            let words = std::fs::read_to_string(&asked).unwrap_or_default();
            if words.contains("NV=") || start.elapsed().as_secs() > 10 {
                break words;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert!(
            words.lines().any(|w| w == "steam://rungameid/620"),
            "{words:?}"
        );
        assert!(
            words.lines().any(|w| w == "NV="),
            "not the client's: {words:?}"
        );
        let written = crate::compat::launch_options(&config, 620).unwrap();
        assert_eq!(written, with_card("-novid", &nvidia()));
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(
            text.contains("\"Playtime\"\t\t\"12\"") && text.contains("friends"),
            "{text}"
        );

        // Written already: the file is left as it is.
        let before = std::fs::metadata(&config).unwrap().modified().unwrap();
        std::fs::remove_file(&asked).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        source.start_game(&portal, &nvidia()).unwrap().unwrap();
        assert_eq!(
            std::fs::metadata(&config).unwrap().modified().unwrap(),
            before
        );
        assert_eq!(source.processes(&portal), Vec::<u32>::new(), "not running");
        // A file the interface cannot read is never written over.
        std::fs::write(&config, "\"UserLocalConfigStore\" { \"Software\" {").unwrap();
        source.start_game(&id(70), &nvidia()).unwrap().unwrap();
        assert_eq!(
            std::fs::read_to_string(&config).unwrap(),
            "\"UserLocalConfigStore\" { \"Software\" {"
        );
        // Its processes: the reaper and what it started.
        write(
            &dir.join("proc/4100/cmdline"),
            "/steam/reaper\0SteamLaunch\0AppId=620\0--\0game.exe\0",
        );
        write(&dir.join("proc/4100/stat"), "4100 (reaper) S 1 0");
        write(&dir.join("proc/4101/stat"), "4101 (game.exe) S 4100 0");
        write(&dir.join("proc/4200/stat"), "4200 (other) S 1 0");
        assert_eq!(source.processes(&portal), [4100, 4101]);
        // The clients of the second and the third start write in `dir` on processes of their
        // own: the folder is removed once both wrote, never while one still may (issue: CI saw
        // « Directory not empty » here, lot J-56).
        let start = std::time::Instant::now();
        while std::fs::read_to_string(&asked)
            .unwrap_or_default()
            .lines()
            .filter(|w| w.starts_with("NV="))
            .count()
            < 2
            && start.elapsed().as_secs() < 10
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
