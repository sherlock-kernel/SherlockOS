//! Whether the desktop shows the games and their launchers, `<config dir>/games.conf` (ADR 0062,
//! decision 4 of its amendment of 2026-12-04, issue #944). Off by default: the desktop and the
//! game mode stay two environments unless the user asks. The launcher's search, the Applications
//! view and the dock read it; Control Room's Default applications page writes it.
//!
//! ```text
//! # Steam, Heroic, Lutris and the games in the launcher, the Applications view and the dock.
//! desktop = off
//! ```

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "games.conf";

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// The games' place on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Config {
    /// The games and the launchers are shown on the desktop too.
    pub desktop: bool,
}

fn switch(value: &str) -> Result<bool, String> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("expected on or off, not {value:?}")),
    }
}

impl Config {
    /// Reads what can be read: a line that cannot is left at its default and listed.
    pub fn parse_lenient(text: &str) -> (Self, Vec<Error>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        for (line, pair) in crate::conf::pairs(text) {
            let taken = pair.and_then(|(key, value)| match key {
                "desktop" => switch(value).map(|on| config.desktop = on),
                key => Err(format!("unknown key {key:?}")),
            });
            if let Err(reason) = taken {
                problems.push(Error::Line { line, reason });
            }
        }
        (config, problems)
    }

    /// Reads the settings file: the default without one, a wrong line at its default.
    pub fn read(path: &Path) -> Result<Self, Error> {
        match mime_apps::read_bounded(path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(text) => Ok(Self::parse_lenient(&text).0),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::Read {
                path: path.into(),
                source,
            }),
        }
    }

    /// `text`, the file as it is, with what changed set again; everything else stays.
    pub fn write_into(&self, text: &str) -> String {
        let (read, _) = Self::parse_lenient(text);
        let word = |on: bool| String::from(if on { "on" } else { "off" });
        let values = |c: &Self| [("desktop", word(c.desktop))];
        crate::conf::update(text, &values(self), &values(&read))
    }
}

/// `<config dir>/games.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

/// Whether the session's desktop shows the games and the launchers: no without the file, or
/// when it cannot be read.
pub fn on_desktop(var: impl Fn(&str) -> Option<OsString>) -> bool {
    config_file(var).is_some_and(|path| Config::read(&path).is_ok_and(|c| c.desktop))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_stay_off_the_desktop_unless_asked() {
        assert_eq!(Config::parse_lenient("# nothing\n").0, Config::default());
        assert!(!Config::default().desktop);
        let (config, problems) = Config::parse_lenient("desktop = on\ncolor = blue\n");
        assert!(config.desktop);
        assert_eq!(problems.len(), 1);
        let (config, problems) = Config::parse_lenient("desktop = maybe\n");
        assert!(!config.desktop && problems.len() == 1);
        let on = Config { desktop: true };
        let written = on.write_into("# mine\n");
        assert_eq!(written, "# mine\ndesktop = on\n");
        assert_eq!(Config::parse_lenient(&written).0, on);
        let missing = std::env::temp_dir().join("desktop-config-no-games.conf");
        assert_eq!(Config::read(&missing).unwrap(), Config::default());
        // Through the session's configuration folder.
        let dir = std::env::temp_dir().join(format!("desktop-config-games-{}", std::process::id()));
        let var = |key: &str| (key == "XDG_CONFIG_HOME").then(|| dir.clone().into_os_string());
        assert!(!on_desktop(var));
        let file = config_file(var).expect("a path");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "desktop = on\n").unwrap();
        assert!(on_desktop(var));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
