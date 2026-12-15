//! The settings of the earbuds, `<config dir>/earbuds.conf` (ADR 0073): whether the playback
//! pauses when an earbud leaves the ear (lot EB-05). The earbuds' service reads it at each
//! change of wear; Control Room's Bluetooth page writes it.
//!
//! ```text
//! # Pause the playback when an earbud leaves the ear, resume it when it is back.
//! pause-on-removal = on
//! ```

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "earbuds.conf";

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// The earbuds' settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// « Mettre en pause quand tu retires un écouteur », on by default.
    pub pause_on_removal: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pause_on_removal: true,
        }
    }
}

fn switch(value: &str) -> Result<bool, String> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("expected on or off, not {value:?}")),
    }
}

fn word(on: bool) -> String {
    String::from(if on { "on" } else { "off" })
}

impl Config {
    /// Reads `key = value` lines; `#` starts a comment line. Unknown keys and values are
    /// refused: the error of the first one is returned.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let (config, mut problems) = Self::parse_lenient(text);
        match problems.is_empty() {
            true => Ok(config),
            false => Err(problems.remove(0)),
        }
    }

    /// Reads what can be read: each line that cannot is left at its default and listed.
    pub fn parse_lenient(text: &str) -> (Self, Vec<Error>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        for (line, pair) in crate::conf::pairs(text) {
            let taken = pair.and_then(|(key, value)| match key {
                "pause-on-removal" => switch(value).map(|on| config.pause_on_removal = on),
                key => Err(format!("unknown key {key:?}")),
            });
            if let Err(reason) = taken {
                problems.push(Error::Line { line, reason });
            }
        }
        (config, problems)
    }

    /// Reads the settings file. A missing file is the default setting; a wrong line keeps its
    /// default, the others count.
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
        let values = |c: &Self| [("pause-on-removal", word(c.pause_on_removal))];
        crate::conf::update(text, &values(self), &values(&read))
    }
}

/// `<config dir>/earbuds.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pause_is_on_by_default_and_can_be_switched_off() {
        assert_eq!(Config::parse("# nothing\n").unwrap(), Config::default());
        assert!(Config::default().pause_on_removal);
        let off = Config::parse("pause-on-removal = off\n").unwrap();
        assert!(!off.pause_on_removal);
        assert!(Config::parse("pause-on-removal = maybe\n").is_err());
        assert!(Config::parse("volume = 3\n").is_err());
        let missing = std::env::temp_dir().join("desktop-config-no-earbuds.conf");
        assert_eq!(Config::read(&missing).unwrap(), Config::default());
    }

    #[test]
    fn what_control_room_writes_reads_back_and_keeps_the_rest() {
        let off = Config {
            pause_on_removal: false,
        };
        let written = off.write_into("# mine\n");
        assert!(written.starts_with("# mine\n"), "{written}");
        assert_eq!(Config::parse(&written).unwrap(), off);
    }
}
