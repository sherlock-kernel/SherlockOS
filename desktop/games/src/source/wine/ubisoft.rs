//! Ubisoft Connect on Proton (lot G-17): Assassin's Creed, Far Cry, Anno, Trackmania…
//! `sherlockos-ubisoft-connect` installs it in `~/Games/ubisoft-connect` from Ubisoft's own
//! installer.
//!
//! Its games are read from the registry of the prefix, where Ubisoft Connect writes each install
//! (`HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`, `InstallDir`),
//! as Playnite reads them: the id is Ubisoft's number of the game, the name its
//! folder's. « Jouer » hands Ubisoft Connect its address `uplay://launch/<id>/0`, as its own
//! shortcuts do: it signs the account in, updates the game and starts it.

use std::path::Path;

use super::registry;
use super::{Found, Launcher, Play, slug};

pub static LAUNCHER: Launcher = Launcher {
    key: "ubisoft",
    name: "Ubisoft Connect",
    helper: "sherlockos-ubisoft-connect",
    prefix: "Games/ubisoft-connect",
    exe: "drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/UbisoftConnect.exe",
    programs: &PROGRAMS,
    library,
};

/// Ubisoft Connect's own programs, as Wine names them.
pub const PROGRAMS: [&str; 7] = [
    "ubisoftconnect.exe",
    "upc.exe",
    "uplaywebcore.exe",
    "ubisoftgamelauncher.exe",
    "ubisoftgamelauncher64.exe",
    "uplayservice.exe",
    "uplaycrashreporter.exe",
];

/// Where Ubisoft Connect writes its installs, under HKEY_LOCAL_MACHINE.
const INSTALLS: &str = "Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\";

/// The games of the prefix's registry.
fn library(prefix: &Path) -> Vec<Found> {
    games(prefix, &registry::machine(prefix, INSTALLS))
}

/// The games of `keys`, those under `INSTALLS`: a number of Ubisoft's, a folder in the prefix.
pub fn games(prefix: &Path, keys: &[registry::Key]) -> Vec<Found> {
    keys.iter()
        .filter_map(|key| {
            let id = key.path.rsplit('\\').next()?;
            if id.is_empty() || id.len() > 10 || !id.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let folder = registry::unix_path(prefix, key.value("InstallDir")?)?;
            if !folder.is_dir() {
                return None;
            }
            let name = folder.file_name()?.to_string_lossy().into_owned();
            Some(Found {
                local: slug(&name).map_or_else(|| id.to_owned(), |s| format!("{s}-{id}")),
                name,
                folder,
                play: Play::Launcher(vec![format!("uplay://launch/{id}/0")]),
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
    fn the_games_of_ubisoft_connect() {
        let (home, places) = Home::new("ubisoft");
        home.file("bin/sherlockos-ubisoft-connect", "");
        let prefix = home.0.join("Games/ubisoft-connect");
        home.file(&format!("Games/ubisoft-connect/{}", LAUNCHER.exe), "MZ");
        let games =
            "Games/ubisoft-connect/drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games";
        home.file(&format!("{games}/Trackmania/Trackmania.exe"), "MZ");
        home.file(&format!("{games}/Anno 1800/Bin/Win64/Anno1800.exe"), "MZ");
        home.file(
            "Games/ubisoft-connect/system.reg",
            r#"WINE REGISTRY Version 2

[Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\5595] 1733000000
"InstallDir"="C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Trackmania/"

[Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\4553] 1733000000
"InstallDir"="C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Anno 1800/"

[Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\46] 1733000000
"InstallDir"="C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Far Cry 3/"

[Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\--help] 1733000000
"InstallDir"="C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Trackmania/"

[Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\77] 1733000000
"InstallDir"="D:/Games/Elsewhere/"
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
                ("ubisoft:anno-1800-4553", "Anno 1800"),
                ("ubisoft:trackmania-5595", "Trackmania")
            ],
            "a folder missing, a key not a number, another drive left out"
        );
        let play = source.launch(&listed[1].id).unwrap();
        assert_eq!(
            play.args,
            [
                "launch",
                "--prefix",
                prefix.to_str().unwrap(),
                "--",
                "uplay://launch/5595/0"
            ]
        );
    }
}
