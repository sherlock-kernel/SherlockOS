//! Prism Launcher as a source of games (lot G-09): its Minecraft instances, each a game, read
//! from its data folder (`~/.local/share/PrismLauncher`, or the Flatpak's under `~/.var/app`).
//! `prismlauncher.cfg` says where the instances are (`InstanceDir`, relative to the data folder
//! or absolute); each instance is a folder whose name is its id, with its `instance.cfg` (name,
//! last launch, time played) and its `mmc-pack.json` (Minecraft's version and the mod loader).
//!
//! An instance starts with `prismlauncher --launch <id>`, which signs the account in and
//! downloads what is missing first; Minecraft Java runs natively. The game runs while a Java
//! process of the user works in the instance's folder; Prism alone running is its start.
//! Creating, changing and removing instances, mods and accounts stay in Prism.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    Capabilities, Details, Error, Id, Install, LastPlayed, Launch, Listed, Places, Played, Runtime,
    Source, Starting,
};

pub const KEY: &str = "prism";
pub const FLATPAK: &str = "org.prismlauncher.PrismLauncher";
/// Its program, natively and inside its Flatpak.
const PROGRAM: &str = "prismlauncher";
/// Its data folder, under the user's data folder or the Flatpak's `data`.
const DATA: &str = "PrismLauncher";
/// Its configuration, in the data folder.
const CONFIG: &str = "prismlauncher.cfg";
/// Bytes read of an `.cfg` file, at most.
const MAX_CFG: u64 = 64 * 1024;
/// Bytes read of an `mmc-pack.json`, at most.
const MAX_PACK: u64 = 1024 * 1024;
/// Instances read, at most.
const MAX_INSTANCES: usize = 1000;
/// Characters kept of an instance's name.
const MAX_NAME: usize = 100;
/// Processes looked at, at most, in one reading of `/proc`.
const MAX_PROCESSES: usize = 100_000;

/// An instance's id, the name of its folder: 1 to 100 bytes of letters, digits, spaces and
/// `_-.()+`, not starting with `-` or `.` nor ending with a space. Others are left out.
pub fn valid(local: &str) -> bool {
    (1..=100).contains(&local.len())
        && !local.starts_with(['-', '.', ' '])
        && !local.ends_with(' ')
        && local
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.' | '(' | ')' | '+'))
}

/// A small regular file's bytes, never through a link.
fn small(path: &Path, max: u64) -> Option<Vec<u8>> {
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

/// The value of `key` in Prism's INI text (`key=value`, its `[General]` section or none), its
/// quotes and escapes undone.
pub fn ini(text: &str, key: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with(['[', '#', ';']))
        .filter_map(|line| line.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, value)| {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            let mut out = String::with_capacity(value.len());
            let mut chars = value.chars();
            while let Some(c) = chars.next() {
                if c != '\\' {
                    out.push(c);
                    continue;
                }
                match chars.next() {
                    Some('n' | 't') => out.push(' '),
                    Some(other) => out.push(other),
                    None => {}
                }
            }
            out
        })
}

/// A `.cfg` file's text, within bounds.
fn cfg(path: &Path) -> Option<String> {
    small(path, MAX_CFG).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The folder of the instances, from `prismlauncher.cfg` in `data`: `instances` by default.
pub fn instances(data: &Path) -> PathBuf {
    let dir = cfg(&data.join(CONFIG))
        .and_then(|text| ini(&text, "InstanceDir"))
        .filter(|dir| !dir.is_empty())
        .unwrap_or_else(|| String::from("instances"));
    // An absolute folder replaces the data folder.
    data.join(dir)
}

/// The Minecraft an instance plays: its version, and its mod loader if it has one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Edition {
    pub minecraft: Option<String>,
    /// The loader's name (« Fabric »), and its version.
    pub loader: Option<(&'static str, String)>,
}

/// The loaders by the uid of their component in `mmc-pack.json`.
const LOADERS: [(&str, &str); 5] = [
    ("net.minecraftforge", "Forge"),
    ("net.neoforged", "NeoForge"),
    ("net.fabricmc.fabric-loader", "Fabric"),
    ("org.quiltmc.quilt-loader", "Quilt"),
    ("com.mumfrey.liteloader", "LiteLoader"),
];

/// What an instance's `mmc-pack.json` says of its Minecraft.
pub fn edition(pack: &str) -> Edition {
    let Ok(pack) = serde_json::from_str::<Value>(pack) else {
        return Edition::default();
    };
    let mut edition = Edition::default();
    for component in pack["components"]
        .as_array()
        .into_iter()
        .flatten()
        .take(200)
    {
        let (Some(uid), Some(version)) = (component["uid"].as_str(), component["version"].as_str())
        else {
            continue;
        };
        let version: String = version
            .chars()
            .take(40)
            .filter(|c| !c.is_control())
            .collect();
        if uid == "net.minecraft" {
            edition.minecraft = Some(version);
        } else if let Some((_, name)) = LOADERS.iter().find(|(u, _)| *u == uid) {
            edition.loader.get_or_insert((*name, version));
        }
    }
    edition
}

/// The instances of the folder `instances`, sorted by their ids.
pub fn read(instances: &Path, install: Install) -> Vec<Listed> {
    let mut ids: Vec<String> = std::fs::read_dir(instances)
        .into_iter()
        .flatten()
        .flatten()
        .take(MAX_INSTANCES)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|id| valid(id))
        .collect();
    ids.sort();
    ids.into_iter()
        .filter_map(|id| {
            let dir = instances.join(&id);
            // A link is not followed: an instance is a folder of the instances' folder.
            if !std::fs::symlink_metadata(&dir).ok()?.is_dir() {
                return None;
            }
            let text = cfg(&dir.join("instance.cfg"))?;
            // Every instance of today's Prism is `OneSix`; another type is not Minecraft's.
            if ini(&text, "InstanceType").is_some_and(|t| t != "OneSix") {
                return None;
            }
            let name: String = ini(&text, "name")
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_NAME)
                .collect();
            let name = match name.trim() {
                "" => id.clone(),
                name => name.to_owned(),
            };
            let number = |key| ini(&text, key).and_then(|v| v.parse::<u64>().ok());
            Some(Listed {
                id: Id::new(KEY, &id),
                name,
                installed: true,
                size: None,
                // Milliseconds since 1970.
                last_played: number("lastLaunchTime")
                    .filter(|ms| *ms > 0)
                    .map(|ms| LastPlayed::Seconds(ms / 1000)),
                // Seconds.
                playtime: number("totalTimePlayed")
                    .filter(|s| *s > 0)
                    .map(|s| Played::Minutes(s / 60)),
                install,
            })
        })
        .collect()
}

/// What runs of Prism among the processes of `proc` that belong to the user `uid`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Running {
    /// The instance whose Minecraft runs, and the pids of its Java.
    pub game: Option<(String, Vec<i32>)>,
    /// Prism itself.
    pub launcher: bool,
}

/// Reads `proc` (`/proc`) for the user `uid`'s Prism, and the Java that works in a folder of
/// `instances` (its canonical path): Prism starts Minecraft in the instance's game folder.
pub fn processes(proc: &Path, uid: u32, instances: &Path) -> Running {
    use std::os::unix::fs::MetadataExt as _;
    let mut found = Running::default();
    let Ok(entries) = std::fs::read_dir(proc) else {
        return found;
    };
    for entry in entries.take(MAX_PROCESSES).flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let dir = entry.path();
        if std::fs::metadata(&dir).ok().map(|m| m.uid()) != Some(uid) {
            continue;
        }
        let comm = small(&dir.join("comm"), 64).unwrap_or_default();
        let comm = String::from_utf8_lossy(&comm);
        let comm = comm.trim_end();
        if comm == PROGRAM {
            found.launcher = true;
            continue;
        }
        if !comm.starts_with("java") {
            continue;
        }
        let Some(id) = std::fs::read_link(dir.join("cwd"))
            .ok()
            .and_then(|cwd| {
                let inside = cwd.strip_prefix(instances).ok()?.to_owned();
                inside
                    .components()
                    .next()?
                    .as_os_str()
                    .to_str()
                    .map(String::from)
            })
            .filter(|id| valid(id))
        else {
            continue;
        };
        match &mut found.game {
            Some((running, pids)) if *running == id => pids.push(pid),
            Some(_) => {}
            None => found.game = Some((id, vec![pid])),
        }
    }
    found
}

/// The user running this program.
fn own_uid() -> u32 {
    // SAFETY: getuid has no precondition and cannot fail.
    unsafe { libc::getuid() }
}

#[derive(Debug, Clone)]
pub struct Prism {
    places: Places,
    /// Its data folder.
    data: PathBuf,
    install: Install,
}

impl Prism {
    /// Found natively where its program is (its data folder made at its first start), else as
    /// a Flatpak that ran once.
    pub fn find(places: &Places) -> Option<Self> {
        let native = places.data_home.join(DATA);
        let flatpak = places
            .flatpak(FLATPAK)
            .map(|dir| dir.join("data").join(DATA));
        let (data, install) =
            if places.program(PROGRAM).is_some() && (native.is_dir() || flatpak.is_none()) {
                (native, Install::Native)
            } else {
                (flatpak?, Install::Flatpak)
            };
        Some(Self {
            places: places.clone(),
            data,
            install,
        })
    }

    pub fn instances(&self) -> PathBuf {
        instances(&self.data)
    }

    /// What the instance `id` plays, read from its `mmc-pack.json`.
    pub fn edition(&self, id: &Id) -> Option<Edition> {
        if id.source() != KEY || !valid(id.local()) {
            return None;
        }
        let pack = small(
            &self.instances().join(id.local()).join("mmc-pack.json"),
            MAX_PACK,
        )?;
        Some(edition(&String::from_utf8_lossy(&pack)))
    }

    fn processes(&self) -> Running {
        let instances = self.instances();
        let instances = std::fs::canonicalize(&instances).unwrap_or(instances);
        processes(Path::new("/proc"), own_uid(), &instances)
    }

    fn run(&self, args: Vec<String>) -> Result<Launch, Error> {
        self.places.launcher(self.install, PROGRAM, FLATPAK, args)
    }
}

impl Source for Prism {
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
        read(&self.instances(), self.install)
    }

    /// The names of the instances' folders: an instance made in Prism shows at once.
    fn stamp(&self) -> Option<u64> {
        use std::hash::{Hash as _, Hasher as _};
        let mut names: Vec<String> = std::fs::read_dir(self.instances())
            .ok()?
            .flatten()
            .take(MAX_INSTANCES)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        names.hash(&mut hasher);
        Some(hasher.finish())
    }

    fn name(&self) -> &'static str {
        "Prism Launcher"
    }

    /// The instance whose Minecraft runs.
    fn running(&self) -> Option<Id> {
        self.processes().game.map(|(id, _)| Id::new(KEY, &id))
    }

    /// Prism running without the game: it signs in and downloads what the instance needs.
    fn starting(&self, id: &Id) -> Option<Starting> {
        if id.source() != KEY {
            return None;
        }
        let running = self.processes();
        (running.launcher && running.game.is_none()).then_some(Starting::Launcher)
    }

    fn details(&self, _id: &Id) -> Details {
        Details {
            runtime: Runtime::Native,
            documents_linked: None,
        }
    }

    fn launcher(&self) -> Option<Launch> {
        self.run(Vec::new()).ok()
    }

    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        if id.source() != KEY || !valid(id.local()) {
            return Err(Error::NotFound(id.to_string()));
        }
        self.run(vec![String::from("--launch"), id.local().to_owned()])
    }

    /// The Java of `id`'s Minecraft (lot G-14): what « Revenir au jeu » finds its window by,
    /// what the card it renders on is read from.
    fn processes(&self, id: &Id) -> Vec<u32> {
        match Prism::processes(self).game {
            Some((running, pids)) if id.source() == KEY && running == id.local() => pids
                .into_iter()
                .filter_map(|pid| u32::try_from(pid).ok())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Ends the instance's Java, as Prism's « Kill » does, more gently.
    fn stop(&self, id: &Id) -> Result<(), Error> {
        let pids = match self.processes().game {
            Some((running, pids)) if id.source() == KEY && running == id.local() => pids,
            _ => return Err(Error::NotFound(id.to_string())),
        };
        for pid in pids {
            // SAFETY: `kill` takes a pid and a signal number, no memory; a pid gone since is
            // only an error.
            let _ = unsafe { libc::kill(pid, libc::SIGTERM) };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> (Self, Places) {
            let dir =
                std::env::temp_dir().join(format!("games-prism-{name}-{}", std::process::id()));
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

    const DATA_DIR: &str = ".local/share/PrismLauncher";

    #[test]
    fn an_instance_is_named_by_its_folder_only() {
        for good in [
            "1.20.1",
            "Fabulously Optimized",
            "All the Mods 9 (1)",
            "Monde_de_Léa",
            "Vanilla+",
        ] {
            assert!(valid(good), "{good}");
            assert!(Id::parse(&format!("prism:{good}")).is_some(), "{good}");
        }
        for bad in [
            "",
            "--launch",
            "-x",
            ".",
            "..",
            ".hidden",
            "a/../b",
            "a/b",
            "a\\b",
            " lead",
            "trail ",
            "a\nb",
            "a&b",
            "a;b",
            "a:b",
            "a\"b",
            &"x".repeat(101),
        ] {
            assert!(!valid(bad), "{bad:?}");
        }
    }

    #[test]
    fn its_ini_files_read_with_their_quotes_and_escapes() {
        let text = "[General]\nInstanceType=OneSix\nname=\"Mon monde, \\\"le vrai\\\"\"\n\
                    # name=commented\niconKey = flame\nnotes=line\\nnext\n";
        assert_eq!(ini(text, "InstanceType").as_deref(), Some("OneSix"));
        assert_eq!(ini(text, "name").as_deref(), Some("Mon monde, \"le vrai\""));
        assert_eq!(ini(text, "iconKey").as_deref(), Some("flame"));
        assert_eq!(ini(text, "notes").as_deref(), Some("line next"));
        assert_eq!(ini(text, "missing"), None);
    }

    #[test]
    fn nothing_without_its_program_nor_its_flatpak() {
        let (home, places) = Home::new("none");
        home.file(&format!("{DATA_DIR}/prismlauncher.cfg"), "");
        assert!(Prism::find(&places).is_none(), "data but no program");
    }

    #[test]
    fn reads_its_instances_with_their_time() {
        let (home, places) = Home::new("native");
        let program = home.file("bin/prismlauncher", "");
        home.file(
            &format!("{DATA_DIR}/instances/1.20.1/instance.cfg"),
            "[General]\nInstanceType=OneSix\nname=Survie 1.20\niconKey=grass\n\
             lastLaunchTime=1795000000123\ntotalTimePlayed=5430\n",
        );
        home.file(
            &format!("{DATA_DIR}/instances/1.20.1/mmc-pack.json"),
            r#"{"components": [{"uid": "org.lwjgl3", "version": "3.3.1"},
                {"uid": "net.minecraft", "version": "1.20.1"},
                {"uid": "net.fabricmc.intermediary", "version": "1.20.1"},
                {"uid": "net.fabricmc.fabric-loader", "version": "0.15.11"}],
                "formatVersion": 1}"#,
        );
        // Never played, no name: its folder names it.
        home.file(
            &format!("{DATA_DIR}/instances/Neuve/instance.cfg"),
            "InstanceType=OneSix\n",
        );
        // Prism's own folders, a hostile name, a folder without its file, a file.
        home.file(&format!("{DATA_DIR}/instances/_LAUNCHER_TEMP/x"), "");
        home.file(&format!("{DATA_DIR}/instances/.tmp/instance.cfg"), "name=x");
        home.file(
            &format!("{DATA_DIR}/instances/--launch/instance.cfg"),
            "name=Evil",
        );
        home.file(&format!("{DATA_DIR}/instances/empty/notes.txt"), "");
        home.file(&format!("{DATA_DIR}/instances/instgroups.json"), "{}");
        home.file(
            &format!("{DATA_DIR}/instances/legacy/instance.cfg"),
            "InstanceType=Legacy\n",
        );

        let prism = Prism::find(&places).expect("found by its program");
        assert_eq!(prism.install(), Install::Native);
        let games = prism.games();
        let ids: Vec<&str> = games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["prism:1.20.1", "prism:Neuve"]);
        assert_eq!(games[0].name, "Survie 1.20");
        assert_eq!(
            games[0].last_played,
            Some(LastPlayed::Seconds(1_795_000_000))
        );
        assert_eq!(games[0].playtime, Some(Played::Minutes(90)));
        assert_eq!(
            (games[1].name.as_str(), &games[1].last_played),
            ("Neuve", &None)
        );
        assert_eq!(games[1].playtime, None);
        assert!(ids.iter().all(|id| Id::parse(id).is_some()));

        assert_eq!(
            prism.edition(&games[0].id),
            Some(Edition {
                minecraft: Some("1.20.1".into()),
                loader: Some(("Fabric", "0.15.11".into())),
            })
        );
        assert_eq!(prism.edition(&games[1].id), None, "no mmc-pack.json");
        assert_eq!(prism.details(&games[0].id).runtime, Runtime::Native);

        let play = prism.launch(&games[0].id).unwrap();
        assert_eq!(play.program, program);
        assert_eq!(play.args, ["--launch", "1.20.1"]);
        assert!(prism.launch(&Id::new(KEY, "--help")).is_err());
        assert!(prism.launch(&Id::new("lutris", "celeste")).is_err());
        assert_eq!(prism.launcher().unwrap().args, Vec::<String>::new());

        let before = prism.stamp();
        home.file(&format!("{DATA_DIR}/instances/Autre/instance.cfg"), "");
        assert_ne!(prism.stamp(), before, "a new instance changes the stamp");
    }

    #[test]
    fn the_flatpak_and_an_instance_folder_of_its_own() {
        let (home, places) = Home::new("flatpak");
        home.file("bin/flatpak", "");
        let data = ".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher";
        let elsewhere = home.0.join("Jeux/Minecraft");
        home.file(
            &format!("{data}/prismlauncher.cfg"),
            &format!("[General]\nInstanceDir={}\n", elsewhere.display()),
        );
        home.file(
            "Jeux/Minecraft/Créatif/instance.cfg",
            "name=Créatif\ntotalTimePlayed=30\n",
        );
        let prism = Prism::find(&places).expect("found as a Flatpak");
        assert_eq!(prism.install(), Install::Flatpak);
        assert_eq!(prism.instances(), elsewhere);
        let games = prism.games();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id.as_str(), "prism:Créatif");
        assert_eq!(games[0].playtime, Some(Played::Minutes(0)));
        assert_eq!(games[0].install, Install::Flatpak);
        let play = prism.launch(&games[0].id).unwrap();
        assert_eq!(play.program, home.0.join("bin/flatpak"));
        assert_eq!(
            play.args,
            [
                "run",
                "org.prismlauncher.PrismLauncher",
                "--launch",
                "Créatif"
            ]
        );
    }

    #[test]
    fn a_relative_instance_folder_and_a_link_not_followed() {
        let (home, places) = Home::new("relative");
        home.file("bin/prismlauncher", "");
        home.file(
            &format!("{DATA_DIR}/prismlauncher.cfg"),
            "InstanceDir=mes instances\n",
        );
        home.file(
            &format!("{DATA_DIR}/mes instances/a/instance.cfg"),
            "name=A\n",
        );
        home.file("ailleurs/instance.cfg", "name=Linked\n");
        std::os::unix::fs::symlink(
            home.0.join("ailleurs"),
            home.0.join(DATA_DIR).join("mes instances/b"),
        )
        .unwrap();
        let prism = Prism::find(&places).unwrap();
        let names: Vec<String> = prism.games().into_iter().map(|g| g.name).collect();
        assert_eq!(names, ["A"]);
    }

    #[test]
    fn the_edition_of_each_loader() {
        let pack = |uid: &str| {
            format!(
                r#"{{"components": [{{"uid": "net.minecraft", "version": "1.21.1"}},
                    {{"uid": "{uid}", "version": "21.1.0"}}]}}"#
            )
        };
        for (uid, name) in LOADERS {
            assert_eq!(edition(&pack(uid)).loader.map(|l| l.0), Some(name), "{uid}");
        }
        assert_eq!(edition(&pack("org.lwjgl3")).loader, None, "vanilla");
        assert_eq!(edition("not json"), Edition::default());
    }

    #[test]
    fn the_game_and_prism_by_their_processes() {
        let (home, _) = Home::new("proc");
        let proc = home.0.join("proc");
        let instances = home.0.join("instances");
        std::fs::create_dir_all(instances.join("1.20.1/minecraft")).unwrap();
        std::fs::create_dir_all(instances.join("--x/minecraft")).unwrap();
        let process = |pid: u32, comm: &str, cwd: &Path| {
            home.file(&format!("proc/{pid}/comm"), &format!("{comm}\n"));
            std::os::unix::fs::symlink(cwd, proc.join(format!("{pid}/cwd"))).unwrap();
        };
        let uid = own_uid();
        process(1, "systemd", Path::new("/"));
        assert_eq!(processes(&proc, uid, &instances), Running::default());
        process(30, "prismlauncher", &home.0);
        // A shell in the instance's folder, and a Java of a hostile folder: not the game.
        process(31, "bash", &instances.join("1.20.1/minecraft"));
        process(32, "java", &instances.join("--x/minecraft"));
        assert_eq!(
            processes(&proc, uid, &instances),
            Running {
                game: None,
                launcher: true
            }
        );
        process(40, "java", &instances.join("1.20.1/minecraft"));
        assert_eq!(
            processes(&proc, uid, &instances).game,
            Some(("1.20.1".to_owned(), vec![40]))
        );
        assert_eq!(
            processes(&proc, uid.wrapping_add(1), &instances),
            Running::default(),
            "another user's"
        );
    }
}
