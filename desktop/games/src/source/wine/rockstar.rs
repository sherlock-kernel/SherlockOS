//! The Rockstar Games Launcher on Proton (lot G-19): Grand Theft Auto V, Red Dead Redemption 2,
//! L.A. Noire… `sherlockos-rockstar` installs it in `~/Games/rockstar` from Rockstar's own
//! installer.
//!
//! Its games are read from the registry of the prefix, where the launcher writes each title's
//! folder (`HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Rockstar Games\<title>`, `InstallFolder`),
//! the launcher's own key and Social Club's left out. « Jouer » runs the launcher with
//! `-launchTitleInFolder <folder>`, its command line for a title: it signs the account in and
//! starts the game.

use std::path::Path;

use super::{Found, Launcher, Play, registry, slug};

pub static LAUNCHER: Launcher = Launcher {
    key: "rockstar",
    name: "Rockstar Games Launcher",
    helper: "sherlockos-rockstar",
    prefix: "Games/rockstar",
    exe: LAUNCHER_EXE,
    programs: &PROGRAMS,
    library,
};

/// The launcher's program, inside the prefix.
const LAUNCHER_EXE: &str = "drive_c/Program Files/Rockstar Games/Launcher/Launcher.exe";

/// The launcher's own programs, as Wine names them. `launcher.exe` is many launchers' name:
/// only a process with the helper's mark counts.
pub const PROGRAMS: [&str; 5] = [
    "launcher.exe",
    "launcherpatcher.exe",
    "rockstarservice.exe",
    "socialclubhelper.exe",
    "rockstarerrorhandler.exe",
];

/// Where the titles are, under HKEY_LOCAL_MACHINE.
const TITLES: &str = "Software\\Wow6432Node\\Rockstar Games\\";
/// The keys there that are no game.
const NOT_GAMES: [&str; 3] = ["launcher", "rockstar games social club", "social club"];

/// The games of the prefix's registry.
fn library(prefix: &Path) -> Vec<Found> {
    games(prefix, &registry::machine(prefix, TITLES))
}

/// The games of `keys`, those right under `TITLES` with an `InstallFolder` in the prefix.
pub fn games(prefix: &Path, keys: &[registry::Key]) -> Vec<Found> {
    keys.iter()
        .filter_map(|key| {
            let title = key.path.get(TITLES.len()..)?;
            if title.is_empty()
                || title.contains('\\')
                || NOT_GAMES.iter().any(|n| title.eq_ignore_ascii_case(n))
            {
                return None;
            }
            let windows = key.value("InstallFolder")?;
            let folder = registry::unix_path(prefix, windows)?;
            if !folder.is_dir() {
                return None;
            }
            Some(Found {
                local: slug(title)?,
                name: title.to_owned(),
                folder,
                play: Play::Program(
                    prefix.join(LAUNCHER_EXE),
                    vec!["-launchTitleInFolder".to_owned(), windows.to_owned()],
                ),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::WineSource;
    use super::super::tests::Home;
    use super::*;
    use crate::source::Source as _;

    #[test]
    fn the_games_of_the_rockstar_games_launcher() {
        let (home, places) = Home::new("rockstar");
        home.file("bin/sherlockos-rockstar", "");
        let prefix = home.0.join("Games/rockstar");
        home.file(&format!("Games/rockstar/{LAUNCHER_EXE}"), "MZ");
        home.file(
            "Games/rockstar/drive_c/Program Files/Rockstar Games/Grand Theft Auto V/GTA5.exe",
            "MZ",
        );
        home.file(
            "Games/rockstar/drive_c/Program Files/Rockstar Games/Red Dead Redemption 2/RDR2.exe",
            "MZ",
        );
        home.file(
            "Games/rockstar/system.reg",
            r#"WINE REGISTRY Version 2

[Software\\Wow6432Node\\Rockstar Games\\Grand Theft Auto V] 1733000000
"InstallFolder"="C:\\Program Files\\Rockstar Games\\Grand Theft Auto V"

[Software\\Wow6432Node\\Rockstar Games\\Launcher] 1733000000
"InstallFolder"="C:\\Program Files\\Rockstar Games\\Launcher"

[Software\\Wow6432Node\\Rockstar Games\\Rockstar Games Social Club] 1733000000
"InstallFolder"="C:\\Program Files\\Rockstar Games\\Social Club"

[Software\\Wow6432Node\\Rockstar Games\\Red Dead Redemption 2] 1733000000
"InstallFolder"="C:\\Program Files\\Rockstar Games\\Red Dead Redemption 2"

[Software\\Wow6432Node\\Rockstar Games\\Red Dead Redemption 2\\Settings] 1733000000
"InstallFolder"="C:\\Program Files\\Rockstar Games\\Red Dead Redemption 2"

[Software\\Wow6432Node\\Rockstar Games\\L.A. Noire] 1733000000
"InstallFolder"="C:\\Program Files\\Rockstar Games\\L.A. Noire"
"#,
        );
        let source = WineSource::find(&places, &LAUNCHER).unwrap();
        let listed = source.games();
        let names: Vec<_> = listed
            .iter()
            .map(|g| (g.id.as_str(), g.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("rockstar:grand-theft-auto-v", "Grand Theft Auto V"),
                ("rockstar:red-dead-redemption-2", "Red Dead Redemption 2")
            ],
            "the launcher, Social Club, a key below a title and a missing folder left out"
        );
        let launcher = prefix.join(LAUNCHER_EXE);
        assert_eq!(
            source.launch(&listed[0].id).unwrap().args,
            [
                "run",
                "--prefix",
                prefix.to_str().unwrap(),
                "--",
                launcher.to_str().unwrap(),
                "-launchTitleInFolder",
                "C:\\Program Files\\Rockstar Games\\Grand Theft Auto V"
            ]
        );
    }
}
