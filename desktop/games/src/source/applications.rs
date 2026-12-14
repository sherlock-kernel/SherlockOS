//! The games installed as applications (lot ST-09): every desktop entry of the session whose
//! categories say it is a game (`Game`, `ActionGame`…), from Arch's packages or Flathub, which
//! the Applications view leaves to the game mode (ADR 0062) and which no launcher lists. The
//! launchers themselves and their games' shortcuts (`steam://rungameid/`…) are their sources',
//! never this one's. A game starts as its entry says; it is removed in Supplies, the store,
//! which « Ouvrir dans Supplies » opens at its sheet (`sherlockos-store --app <desktop id>`).
//!
//! Its ids: `app:<desktop id>`, the entry's file id without `.desktop`.

use std::path::{Path, PathBuf};

use mime_apps::{DesktopEntry, Dirs};

use super::{Capabilities, Error, Id, Install, Launch, Listed, Places, Source};

pub const KEY: &str = "app";
/// The store, which opens an application's sheet.
const STORE: &str = "sherlockos-store";
/// The desktop ids SherlockOS gives its own programs: never a game of this source.
const OURS: [&str; 2] = ["games", "supplies"];
/// Games listed, at most.
const MOST: usize = 2000;

/// A desktop id without `.desktop`: letters, digits, `.`, `_`, `-`, not starting with `-` or
/// `.`, 255 bytes at most.
pub fn valid(local: &str) -> bool {
    (1..=255).contains(&local.len())
        && !local.starts_with(['-', '.'])
        && local
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

#[derive(Debug, Clone)]
pub struct Applications {
    dirs: Dirs,
    locales: Vec<String>,
    places: Places,
}

/// `fr_FR.UTF-8` gives `fr_FR`, then `fr`.
fn locales(lang: Option<&str>) -> Vec<String> {
    let Some(lang) = lang.map(|l| l.split(['.', '@']).next().unwrap_or("")) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    if !lang.is_empty() && lang != "C" && lang != "POSIX" {
        found.push(lang.to_owned());
        if let Some((language, _)) = lang.split_once('_') {
            found.push(language.to_owned());
        }
    }
    found
}

/// Whether `entry` is a game of this source.
fn is_game(entry: &DesktopEntry) -> bool {
    let id = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id);
    let game = entry.categories.iter().any(|c| c.ends_with("Game"));
    // A launcher's id or a launcher's URL: the question asked without the categories.
    let launcher = mime_apps::games::is_game_related(&entry.id, &[], &entry.exec);
    game && !launcher && !entry.no_display && !entry.terminal && !OURS.contains(&id) && valid(id)
}

/// A Flatpak's entry, exported by flatpak.
fn from_flatpak(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == "flatpak")
}

impl Applications {
    /// The session's, under `places`' data folders, when a game is installed as an
    /// application: a source without games is no source, as a launcher not installed.
    pub fn find(places: &Places) -> Option<Self> {
        let dirs = Dirs {
            config_home: places.config_home.clone(),
            config_dirs: Vec::new(),
            data_home: places.data_home.clone(),
            data_dirs: places.data_dirs.clone(),
        };
        let found = Self::at(
            dirs,
            locales(std::env::var("LANG").ok().as_deref()),
            places.clone(),
        );
        (!found.entries().is_empty()).then_some(found)
    }

    /// The tests': folders and languages of their own.
    pub fn at(dirs: Dirs, locales: Vec<String>, places: Places) -> Self {
        Self {
            dirs,
            locales,
            places,
        }
    }

    fn entries(&self) -> Vec<DesktopEntry> {
        let mut found: Vec<DesktopEntry> = mime_apps::read_applications(&self.dirs, &self.locales)
            .into_iter()
            .filter(is_game)
            .take(MOST)
            .collect();
        found.sort_by_key(|e| e.name.to_lowercase());
        found
    }

    fn entry(&self, id: &Id) -> Result<DesktopEntry, Error> {
        if id.source() != KEY || !valid(id.local()) {
            return Err(Error::NotFound(id.to_string()));
        }
        let file = format!("{}.desktop", id.local());
        self.entries()
            .into_iter()
            .find(|e| e.id == file)
            .ok_or_else(|| Error::NotFound(id.to_string()))
    }
}

impl Source for Applications {
    fn key(&self) -> &'static str {
        KEY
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
        self.entries()
            .into_iter()
            .map(|entry| {
                let local = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id);
                Listed {
                    id: Id::new(KEY, local),
                    name: entry.name.clone(),
                    installed: true,
                    size: None,
                    last_played: None,
                    playtime: None,
                    install: match from_flatpak(&entry.path) {
                        true => Install::Flatpak,
                        false => Install::Native,
                    },
                }
            })
            .collect()
    }

    /// The interface counts their play time: no launcher keeps it.
    fn keeps_play_time(&self) -> bool {
        false
    }

    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        let entry = self.entry(id)?;
        let (program, args) = entry.command(&[]).ok_or(Error::Missing("command"))?;
        Ok(Launch {
            program: PathBuf::from(program),
            args: args
                .into_iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect(),
        })
    }

    /// Its sheet in Supplies, where it is removed.
    fn open_in_launcher(&self, id: &Id) -> Option<Launch> {
        let entry = self.entry(id).ok()?;
        let program = self.places.program(STORE)?;
        let local = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id);
        Some(Launch {
            program,
            args: vec![String::from("--app"), local.to_owned()],
        })
    }

    fn name(&self) -> &'static str {
        "Supplies"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn entry(name: &str, exec: &str, categories: &str) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName={name}\nName[fr]={name} (fr)\nExec={exec}\nCategories={categories}\n"
        )
    }

    #[test]
    fn the_games_installed_as_applications_and_none_of_the_launchers() {
        let dir = std::env::temp_dir().join(format!("games-applications-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let system = dir.join("usr/share/applications");
        let flatpak = dir.join("var/lib/flatpak/exports/share/applications");
        let home = dir.join("home");
        let user = home.join(".local/share/applications");
        write(
            &system.join("supertuxkart.desktop"),
            &entry("SuperTuxKart", "supertuxkart", "Game;ArcadeGame;"),
        );
        write(
            &system.join("org.gimp.GIMP.desktop"),
            &entry("GIMP", "gimp %U", "Graphics;"),
        );
        write(
            &system.join("steam.desktop"),
            &entry("Steam", "steam %U", "Game;"),
        );
        write(
            &system.join("games.desktop"),
            &entry("Jeux", "games", "Game;"),
        );
        write(
            &user.join("Portal 2.desktop"),
            &entry("Portal 2", "steam steam://rungameid/620", "Game;"),
        );
        write(
            &flatpak.join("net.veloren.airshipper.desktop"),
            &entry(
                "Airshipper",
                "/usr/bin/flatpak run net.veloren.airshipper",
                "Game;",
            ),
        );
        write(
            &system.join("hidden.desktop"),
            &(entry("Hidden", "hidden", "Game;") + "NoDisplay=true\n"),
        );
        let bin = dir.join("bin");
        write(&bin.join(STORE), "");
        let places = Places::at(&home, &dir.join("sys"), &bin);
        let dirs = Dirs {
            config_home: home.join(".config"),
            config_dirs: Vec::new(),
            data_home: home.join(".local/share"),
            data_dirs: vec![
                dir.join("usr/share"),
                dir.join("var/lib/flatpak/exports/share"),
            ],
        };
        let source = Applications::at(dirs, locales(Some("fr_FR.UTF-8")), places);
        let games = source.games();
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Airshipper (fr)", "SuperTuxKart (fr)"]);
        assert_eq!(games[0].id.as_str(), "app:net.veloren.airshipper");
        assert_eq!(games[0].install, Install::Flatpak);
        assert!(games.iter().all(|g| g.installed));
        let kart = Id::parse("app:supertuxkart").expect("a valid id");
        let launch = source.launch(&kart).expect("its command");
        assert_eq!(launch.program, PathBuf::from("supertuxkart"));
        assert!(launch.args.is_empty());
        let opened = source.open_in_launcher(&kart).expect("the store");
        assert_eq!(opened.program, bin.join(STORE));
        assert_eq!(opened.args, ["--app", "supertuxkart"]);
        // Not a game of this source, or not an id at all.
        assert!(source.launch(&Id::new(KEY, "org.gimp.GIMP")).is_err());
        for bad in ["", "-x", ".hidden", "a/b", "a b", "../x"] {
            assert!(Id::parse(&format!("app:{bad}")).is_none(), "{bad}");
        }
        assert_eq!(locales(Some("C.UTF-8")), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
