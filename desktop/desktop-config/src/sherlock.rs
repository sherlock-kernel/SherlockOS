//! Where Sherlock shows itself, `<config dir>/sherlock.conf` (lot A-24): its three presences,
//! each on or off. The launcher reads it for the mascot of its panel, the bar for the head, the
//! companion for itself; Control Room's Sherlock page writes it.
//!
//! ```text
//! # The mascot in Sherlock's panel.
//! panel = on
//! # The companion on the screen, which can be moved and hidden: off until it has been tried
//! # on real machines, shown from Control Room's Sherlock page.
//! companion = off
//! # The head in the bar.
//! bar = on
//! # His outfit by the date: the seasons and the feasts of the year (lot M-02).
//! seasons = on
//! # The model Claude Code answers with (lot A-53): default, opus, sonnet or haiku.
//! model = default
//! ```

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "sherlock.conf";

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// Sherlock's presences, each on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub panel: bool,
    pub companion: bool,
    pub bar: bool,
    /// The mascot dressed for the season or the feast of the day (lot M-02).
    pub seasons: bool,
    /// The model Claude Code answers with (lot A-53); `sherlockd` reads it at each request.
    pub model: Model,
}

/// The model of Claude Code's answers (lot A-53): its own choice, or one of its families by
/// the alias Claude Code knows (`--model opus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Model {
    /// Claude Code's own choice: no `--model`.
    #[default]
    Default,
    Opus,
    Sonnet,
    Haiku,
}

impl Model {
    pub const ALL: [Self; 4] = [Self::Default, Self::Opus, Self::Sonnet, Self::Haiku];

    /// Its word in the file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Opus => "opus",
            Self::Sonnet => "sonnet",
            Self::Haiku => "haiku",
        }
    }

    /// The alias handed to Claude Code's `--model`; none for its own choice.
    pub fn alias(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            model => Some(model.key()),
        }
    }

    fn parse(value: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|m| m.key() == value)
            .ok_or_else(|| format!("expected default, opus, sonnet or haiku, not {value:?}"))
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            panel: true,
            // Off by default until the companion has been tried on real machines (lot A-25).
            companion: false,
            bar: true,
            seasons: true,
            model: Model::Default,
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
    /// Reads what can be read: each line that cannot is left at its default and listed.
    pub fn parse_lenient(text: &str) -> (Self, Vec<Error>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        for (line, pair) in crate::conf::pairs(text) {
            let taken = pair.and_then(|(key, value)| match key {
                "panel" => switch(value).map(|on| config.panel = on),
                "companion" => switch(value).map(|on| config.companion = on),
                "bar" => switch(value).map(|on| config.bar = on),
                "seasons" => switch(value).map(|on| config.seasons = on),
                "model" => Model::parse(value).map(|model| config.model = model),
                key => Err(format!("unknown key {key:?}")),
            });
            if let Err(reason) = taken {
                problems.push(Error::Line { line, reason });
            }
        }
        (config, problems)
    }

    /// Reads the settings file: the defaults without one, a wrong line at its default.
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
        let values = |c: &Self| {
            [
                ("panel", word(c.panel)),
                ("companion", word(c.companion)),
                ("bar", word(c.bar)),
                ("seasons", word(c.seasons)),
                ("model", c.model.key().to_owned()),
            ]
        };
        crate::conf::update(text, &values(self), &values(&read))
    }
}

/// Whether the mascot dresses for the date (`seasons`), by the settings file at `path`: yes
/// without one, or when it cannot be read.
pub fn seasons(path: Option<&Path>) -> bool {
    path.is_none_or(|path| Config::read(path).map_or(true, |c| c.seasons))
}

/// `<config dir>/sherlock.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_presence_shows_by_default_and_each_turns_off() {
        assert_eq!(Config::parse_lenient("# nothing\n").0, Config::default());
        let (config, problems) = Config::parse_lenient("companion = off\nbar = maybe\n");
        assert!(config.panel && !config.companion && config.bar);
        assert_eq!(problems.len(), 1);
        let off = Config {
            bar: false,
            ..Config::default()
        };
        let written = off.write_into("# mine\n");
        assert_eq!(written, "# mine\nbar = off\n");
        assert_eq!(Config::parse_lenient(&written).0, off);
        let missing = std::env::temp_dir().join("desktop-config-no-sherlock.conf");
        assert_eq!(Config::read(&missing).unwrap(), Config::default());
        assert!(seasons(Some(&missing)) && seasons(None));
        let plain = Config::parse_lenient("seasons = off\n").0;
        assert!(!plain.seasons && plain.panel);
        let written = Config::default().write_into("seasons = off\n");
        assert_eq!(written, "seasons = on\n");
    }

    /// Lot A-53: the model, read leniently and written alone.
    #[test]
    fn the_model_is_read_and_written() {
        let (config, problems) = Config::parse_lenient("model = opus\n");
        assert!(problems.is_empty());
        assert_eq!(config.model, Model::Opus);
        assert_eq!(config.model.alias(), Some("opus"));
        assert_eq!(Model::Default.alias(), None);
        let (config, problems) = Config::parse_lenient("model = gpt\n");
        assert_eq!((config.model, problems.len()), (Model::Default, 1));
        let text = "# mine\npanel = on\n";
        let haiku = Config {
            model: Model::Haiku,
            ..Config::default()
        };
        assert_eq!(
            haiku.write_into(text),
            "# mine\npanel = on\nmodel = haiku\n"
        );
        assert_eq!(Config::default().write_into(text), text, "nothing changed");
    }
}
