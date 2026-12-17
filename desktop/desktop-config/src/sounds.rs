//! The desktop's sounds (lot PZ-12): `$XDG_CONFIG_HOME/sherlockos/sounds.conf`, which Control
//! Room writes on « Son », and how a program of the desktop plays one (`play`).
//!
//! ```text
//! # true: the desktop plays its sounds (false by default: the desktop as it was, silent).
//! enabled = true
//! # A freedesktop sound theme: sherlockos (by default), freedesktop, or another installed one.
//! theme = sherlockos
//! # Each event, when the sounds are on (all true by default).
//! notification = true
//! volume = true
//! screenshot = true
//! trash = true
//! ```
//!
//! The file is read again at each sound: a change counts at once, in every program, without a
//! restart. The sound is looked up as the freedesktop sound theme specification says (the
//! theme, then the themes it inherits, then `freedesktop`, in `$XDG_DATA_HOME/sounds` then each
//! `$XDG_DATA_DIRS/sounds`), and played by `pw-play` (PipeWire), else `paplay`, in a process of
//! its own: never a wait in the program that asks. See `docs/sound.md`.

pub mod synth;

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "sounds.conf";

/// SherlockOS's own sound theme (`sound-theme` makes it).
pub const HOUSE_THEME: &str = "sherlockos";

/// The theme every other falls back to.
pub const FALLBACK_THEME: &str = "freedesktop";

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// The events of the desktop that make a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Event {
    /// A notification shown.
    Notification,
    /// The volume changed with its keys.
    Volume,
    /// A screenshot taken.
    Screenshot,
    /// The trash emptied.
    Trash,
}

impl Event {
    pub const ALL: [Self; 4] = [
        Self::Notification,
        Self::Volume,
        Self::Screenshot,
        Self::Trash,
    ];

    /// Its key in the file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Notification => "notification",
            Self::Volume => "volume",
            Self::Screenshot => "screenshot",
            Self::Trash => "trash",
        }
    }

    /// The names of its sound in a theme, the first found played (the freedesktop sound
    /// naming specification).
    pub fn names(self) -> &'static [&'static str] {
        match self {
            Self::Notification => &["message-new-instant", "dialog-information", "bell"],
            Self::Volume => &["audio-volume-change"],
            Self::Screenshot => &["screen-capture", "camera-shutter"],
            Self::Trash => &["trash-empty"],
        }
    }
}

/// The sounds setting: off by default, each event on once they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    /// A sound theme; `None`: SherlockOS's.
    pub theme: Option<String>,
    pub notification: bool,
    pub volume: bool,
    pub screenshot: bool,
    pub trash: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            theme: None,
            notification: true,
            volume: true,
            screenshot: true,
            trash: true,
        }
    }
}

/// Whether `name` reads as the name of a theme folder: no path, no control character.
fn is_theme_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.contains('/')
        && !name.starts_with('.')
        && !name.chars().any(char::is_control)
}

impl Config {
    /// Whether `event` makes its sound.
    pub fn plays(&self, event: Event) -> bool {
        self.enabled && *self.event(event)
    }

    pub fn event(&self, event: Event) -> &bool {
        match event {
            Event::Notification => &self.notification,
            Event::Volume => &self.volume,
            Event::Screenshot => &self.screenshot,
            Event::Trash => &self.trash,
        }
    }

    pub fn event_mut(&mut self, event: Event) -> &mut bool {
        match event {
            Event::Notification => &mut self.notification,
            Event::Volume => &mut self.volume,
            Event::Screenshot => &mut self.screenshot,
            Event::Trash => &mut self.trash,
        }
    }

    /// The theme to look the sounds up in.
    pub fn theme_name(&self) -> &str {
        self.theme.as_deref().unwrap_or(HOUSE_THEME)
    }

    /// Reads `key = value` lines; the error of the first wrong one is returned.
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
            let taken = pair.and_then(|(key, value)| {
                let flag = |value: &str| {
                    value
                        .parse::<bool>()
                        .map_err(|_| format!("expected true or false, not {value:?}"))
                };
                match key {
                    "enabled" => config.enabled = flag(value)?,
                    "theme" => {
                        config.theme = match value {
                            "" | HOUSE_THEME => None,
                            name if is_theme_name(name) => Some(name.to_owned()),
                            name => return Err(format!("not a theme name: {name:?}")),
                        }
                    }
                    key => match Event::ALL.into_iter().find(|e| e.key() == key) {
                        Some(event) => *config.event_mut(event) = flag(value)?,
                        None => return Err(format!("unknown key {key:?}")),
                    },
                }
                Ok(())
            });
            if let Err(reason) = taken {
                problems.push(Error::Line { line, reason });
            }
        }
        (config, problems)
    }

    /// Reads the settings file: a missing file is the default; a wrong line is left out.
    pub fn read_lenient(path: &Path) -> Result<(Self, Vec<Error>), Error> {
        match mime_apps::read_bounded(path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(text) => Ok(Self::parse_lenient(&text)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok((Self::default(), Vec::new())),
            Err(source) => Err(Error::Read {
                path: path.into(),
                source,
            }),
        }
    }

    /// `text`, the file as it is, with the keys whose value changed set again; everything
    /// else stays.
    pub fn write_into(&self, text: &str) -> String {
        let (read, _) = Self::parse_lenient(text);
        let values = |c: &Self| {
            let mut values = vec![
                ("enabled", c.enabled.to_string()),
                ("theme", c.theme_name().to_owned()),
            ];
            values.extend(Event::ALL.map(|e| (e.key(), c.event(e).to_string())));
            values
        };
        crate::conf::update(text, &values(self), &values(&read))
    }
}

/// `<config dir>/sounds.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

/// The folders of the sound themes, in order of precedence: `$XDG_DATA_HOME/sounds`, then
/// `sounds` in each of `$XDG_DATA_DIRS`.
pub fn sound_dirs(var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let absolute = |v: Option<OsString>| v.map(PathBuf::from).filter(|p| p.is_absolute());
    let data_home = absolute(var("XDG_DATA_HOME"))
        .or_else(|| absolute(var("HOME")).map(|h| h.join(".local/share")));
    let system: Vec<PathBuf> = match var("XDG_DATA_DIRS").filter(|d| !d.is_empty()) {
        Some(dirs) => std::env::split_paths(&dirs)
            .filter(|p| p.is_absolute())
            .collect(),
        None => vec!["/usr/local/share".into(), "/usr/share".into()],
    };
    data_home
        .into_iter()
        .chain(system)
        .map(|d| d.join("sounds"))
        .collect()
}

/// The sound themes installed in `dirs`: the folders with an `index.theme`, by name, once each.
pub fn installed_themes(dirs: &[PathBuf]) -> Vec<String> {
    let mut names: Vec<String> = dirs
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .filter(|entry| entry.path().join("index.theme").is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_theme_name(name))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

/// The themes `theme` inherits, from the `Inherits` line of its `index.theme`.
fn inherits(dirs: &[PathBuf], theme: &str) -> Vec<String> {
    dirs.iter()
        .map(|dir| dir.join(theme).join("index.theme"))
        .find_map(|index| mime_apps::read_bounded(&index, mime_apps::MAX_SETTINGS_SIZE).ok())
        .map(|text| {
            text.lines()
                .filter_map(|line| line.trim().strip_prefix("Inherits="))
                .flat_map(|list| list.split(','))
                .map(str::trim)
                .filter(|name| is_theme_name(name))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The file of `event`'s sound in `theme`: in the theme, then the themes it inherits, then
/// `freedesktop`; in `stereo`, an `.oga`, `.ogg` or `.wav`.
pub fn find(dirs: &[PathBuf], theme: &str, event: Event) -> Option<PathBuf> {
    let mut themes = vec![theme.to_owned()];
    let mut at = 0;
    // The chain of inheritance, each theme once, bounded.
    while at < themes.len() && themes.len() < 16 {
        for parent in inherits(dirs, &themes[at]) {
            if !themes.contains(&parent) {
                themes.push(parent);
            }
        }
        at += 1;
    }
    if !themes.iter().any(|t| t == FALLBACK_THEME) {
        themes.push(FALLBACK_THEME.to_owned());
    }
    themes.iter().find_map(|theme| {
        event.names().iter().find_map(|name| {
            dirs.iter().find_map(|dir| {
                ["oga", "ogg", "wav"]
                    .iter()
                    .map(|ext| dir.join(theme).join("stereo").join(format!("{name}.{ext}")))
                    .find(|path| path.is_file())
            })
        })
    })
}

/// Plays `event`'s sound if the settings of the moment say so: reads `sounds.conf`, finds the
/// file, and starts `pw-play` (else `paplay`) without waiting for it. Returns the file played.
pub fn play(event: Event) -> Option<PathBuf> {
    let var = |key: &str| std::env::var_os(key);
    let config = config_file(var)
        .and_then(|path| Config::read_lenient(&path).ok())
        .map(|(config, _)| config)
        .unwrap_or_default();
    if !config.plays(event) {
        return None;
    }
    let file = find(&sound_dirs(var), config.theme_name(), event)?;
    play_file(&file);
    Some(file)
}

/// Plays `file` in a process of its own, never waited for; its end is reaped by a thread.
pub fn play_file(file: &Path) {
    let started = ["pw-play", "paplay"].into_iter().find_map(|player| {
        std::process::Command::new(player)
            .arg(file)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()
    });
    if let Some(mut child) = started {
        let _ = std::thread::Builder::new()
            .name(String::from("sound"))
            .spawn(move || {
                let _ = child.wait();
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_by_default_and_each_event_on_once_enabled() {
        let config = Config::default();
        assert!(Event::ALL.iter().all(|e| !config.plays(*e)));
        assert_eq!(Config::parse("").unwrap(), config);
        let on = Config::parse("enabled = true\ntrash = false\n").unwrap();
        assert!(on.plays(Event::Notification) && !on.plays(Event::Trash));
        assert_eq!(on.theme_name(), HOUSE_THEME);
        assert!(Config::parse("volume = loud").is_err());
        assert!(Config::parse("theme = ../x").is_err());
        assert!(Config::parse("chime = true").is_err());
        assert_eq!(Config::default().write_into(""), "");
        let mut changed = on.clone();
        changed.theme = Some(String::from("freedesktop"));
        changed.trash = true;
        let text = changed.write_into("# mine\nenabled = true\ntrash = false\n");
        assert_eq!(
            text,
            "# mine\nenabled = true\ntrash = true\ntheme = freedesktop\n"
        );
        assert_eq!(Config::parse(&text).unwrap(), changed);
    }

    #[test]
    fn a_sound_is_found_in_the_theme_then_what_it_inherits() {
        let root = std::env::temp_dir().join(format!("sounds-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (user, system) = (root.join("user"), root.join("system"));
        let file = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        file(
            user.join("mine/index.theme"),
            "[Sound Theme]\nInherits=middle\n",
        );
        file(user.join("mine/stereo/trash-empty.wav"), "");
        file(
            system.join("middle/index.theme"),
            "[Sound Theme]\nInherits=freedesktop\n",
        );
        file(system.join("middle/stereo/camera-shutter.ogg"), "");
        file(system.join("freedesktop/index.theme"), "[Sound Theme]\n");
        file(
            system.join("freedesktop/stereo/message-new-instant.oga"),
            "",
        );
        file(system.join("freedesktop/stereo/screen-capture.oga"), "");
        let dirs = [user.clone(), system.clone()];
        let found = |event| find(&dirs, "mine", event);
        assert_eq!(
            found(Event::Trash),
            Some(user.join("mine/stereo/trash-empty.wav"))
        );
        // A theme nearer in the chain wins over a better name further: the middle's shutter
        // before freedesktop's screen capture.
        assert_eq!(
            found(Event::Screenshot),
            Some(system.join("middle/stereo/camera-shutter.ogg"))
        );
        assert_eq!(
            found(Event::Notification),
            Some(system.join("freedesktop/stereo/message-new-instant.oga"))
        );
        assert_eq!(found(Event::Volume), None);
        assert_eq!(installed_themes(&dirs), ["freedesktop", "middle", "mine"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
