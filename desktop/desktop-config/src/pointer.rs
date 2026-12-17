//! The pointer setting, `<config dir>/pointer.conf`: what the compositor adds to the pointer.
//! The compositor reads it again when it changes; Control Room's touchpad page writes it.
//!
//! ```text
//! # true: a green ring leaves each click, and the pointer sinks (false by default).
//! show-clicks = false
//! # The pointer's size at scale 1, from 24 to 64 (lot PZ-09); absent: the session's
//! # XCURSOR_SIZE, 24 by default.
//! cursor-size = 32
//! # An installed Xcursor theme (lot PZ-09); absent or `sherlockos`: SherlockOS's, which
//! # follows the light and dark themes.
//! cursor-theme = Adwaita
//! ```

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "pointer.conf";

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// The smallest and the largest pointer (lot PZ-09), at scale 1.
pub const CURSOR_SIZES: (u32, u32) = (24, 64);

/// The name of SherlockOS's cursor theme in the file: the house themes, dark or light as the
/// desktop is (`cursor_theme::THEME`, `LIGHT_THEME`).
pub const HOUSE_THEME: &str = "sherlockos";

/// The pointer setting. By default, nothing added, the size of the session, SherlockOS's
/// cursors.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    /// Show the clicks: the accessibility option of the cursor boards.
    pub show_clicks: bool,
    /// The pointer's size at scale 1, within `CURSOR_SIZES` (lot PZ-09); `None`: the session's
    /// `XCURSOR_SIZE`.
    pub cursor_size: Option<u32>,
    /// An installed Xcursor theme (lot PZ-09); `None`: SherlockOS's.
    pub cursor_theme: Option<String>,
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
    /// Reads `key = value` lines; `#` starts a comment line. Unknown keys and values are
    /// refused, so that a typo does not go unnoticed: the error of the first one is returned.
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
                "show-clicks" => {
                    config.show_clicks = value
                        .parse()
                        .map_err(|_| format!("expected true or false, not {value:?}"))?;
                    Ok(())
                }
                "cursor-size" => {
                    let (low, high) = CURSOR_SIZES;
                    config.cursor_size = match value {
                        "" => None,
                        value => Some(
                            value
                                .parse()
                                .ok()
                                .filter(|n| (low..=high).contains(n))
                                .ok_or_else(|| {
                                    format!("expected a size from {low} to {high}, not {value:?}")
                                })?,
                        ),
                    };
                    Ok(())
                }
                "cursor-theme" => {
                    config.cursor_theme = match value {
                        "" | HOUSE_THEME | "sherlockos-light" => None,
                        name if is_theme_name(name) => Some(name.to_owned()),
                        name => return Err(format!("not a theme name: {name:?}")),
                    };
                    Ok(())
                }
                key => Err(format!("unknown key {key:?}")),
            });
            if let Err(reason) = taken {
                problems.push(Error::Line { line, reason });
            }
        }
        (config, problems)
    }

    /// Reads the settings file as `read_lenient` does, without the list of its wrong lines.
    pub fn read(path: &Path) -> Result<Self, Error> {
        Self::read_lenient(path).map(|(config, _)| config)
    }

    /// Reads the settings file. A missing file is the default setting. A line that cannot be
    /// taken is left out and listed, and the other lines still count: one typo never turns
    /// the whole file back to the defaults (a lock set to never would lock after 5 minutes).
    /// Only a file that cannot be read at all is an error.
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
    /// else stays (see `touchpad::Config::write_into`).
    pub fn write_into(&self, text: &str) -> String {
        let (read, _) = Self::parse_lenient(text);
        let values = |c: &Self| {
            [
                ("show-clicks", c.show_clicks.to_string()),
                (
                    "cursor-size",
                    c.cursor_size.map(|n| n.to_string()).unwrap_or_default(),
                ),
                (
                    "cursor-theme",
                    c.cursor_theme.clone().unwrap_or_else(|| HOUSE_THEME.into()),
                ),
            ]
        };
        crate::conf::update(text, &values(self), &values(&read))
    }
}

/// The folders of the icon themes, where the cursor themes are, in order of precedence (as
/// `XCURSOR_PATH` lists them): `~/.local/share/icons`, `~/.icons`, then `icons` in each of
/// `$XDG_DATA_DIRS`.
pub fn icon_dirs(var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let absolute = |v: Option<OsString>| v.map(PathBuf::from).filter(|p| p.is_absolute());
    let home = absolute(var("HOME"));
    let data_home =
        absolute(var("XDG_DATA_HOME")).or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    let system: Vec<PathBuf> = match var("XDG_DATA_DIRS").filter(|d| !d.is_empty()) {
        Some(dirs) => std::env::split_paths(&dirs)
            .filter(|p| p.is_absolute())
            .collect(),
        None => vec!["/usr/local/share".into(), "/usr/share".into()],
    };
    data_home
        .map(|d| d.join("icons"))
        .into_iter()
        .chain(home.map(|h| h.join(".icons")))
        .chain(system.into_iter().map(|d| d.join("icons")))
        .collect()
}

/// The cursor themes installed in `dirs` (lot PZ-09): the folders with a `cursors` folder of
/// their own, by name, once each; SherlockOS's two and `default`, which only names another,
/// left out.
pub fn installed_themes(dirs: &[PathBuf]) -> Vec<String> {
    let mut names: Vec<String> = dirs
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .filter(|entry| entry.path().join("cursors").is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_theme_name(name))
        .filter(|name| !matches!(name.as_str(), HOUSE_THEME | "sherlockos-light" | "default"))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

/// `<config dir>/pointer.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clicks_are_not_shown_by_default() {
        assert!(!Config::default().show_clicks);
        assert_eq!(Config::parse("").unwrap(), Config::default());
        assert_eq!(Config::parse("# nothing\n\n").unwrap(), Config::default());
        let missing = std::env::temp_dir().join("desktop-config-no-pointer.conf");
        assert_eq!(Config::read(&missing).unwrap(), Config::default());
    }

    #[test]
    fn the_option_is_read_and_mistakes_are_refused() {
        let on = Config::parse("show-clicks = true").unwrap();
        assert!(on.show_clicks);
        let err = Config::parse("\nshow-clicks = yes").unwrap_err();
        assert!(matches!(err, Error::Line { line: 2, .. }), "{err}");
        let err = Config::parse("clicks = true").unwrap_err();
        assert!(matches!(err, Error::Line { line: 1, .. }), "{err}");
    }

    #[test]
    fn what_control_room_writes_reads_back() {
        for show_clicks in [false, true] {
            let config = Config {
                show_clicks,
                ..Config::default()
            };
            assert_eq!(Config::parse(&config.write_into("")).unwrap(), config);
        }
    }

    /// Lot PZ-09: the pointer's size and theme, read, refused when wrong, written back only
    /// once changed.
    #[test]
    fn the_size_and_the_theme_of_the_pointer() {
        let config = Config::parse("cursor-size = 48\ncursor-theme = Adwaita\n").unwrap();
        assert_eq!(config.cursor_size, Some(48));
        assert_eq!(config.cursor_theme.as_deref(), Some("Adwaita"));
        for house in ["sherlockos", "sherlockos-light", ""] {
            let read = Config::parse(&format!("cursor-theme = {house}")).unwrap();
            assert_eq!(read.cursor_theme, None, "{house}");
        }
        for wrong in ["cursor-size = 12", "cursor-size = 65", "cursor-size = big"] {
            assert!(Config::parse(wrong).is_err(), "{wrong}");
        }
        assert!(Config::parse("cursor-theme = ../../etc").is_err());
        assert_eq!(Config::default().write_into(""), "");
        let changed = Config {
            show_clicks: true,
            cursor_size: Some(32),
            cursor_theme: Some(String::from("Breeze_Light")),
        };
        let text = changed.write_into("show-clicks = true\n");
        assert_eq!(
            text,
            "show-clicks = true\ncursor-size = 32\ncursor-theme = Breeze_Light\n"
        );
        let back = changed;
        assert_eq!(Config::parse(&text).unwrap(), back);
        // Back to SherlockOS's theme.
        let house = Config {
            cursor_theme: None,
            ..back.clone()
        };
        assert!(
            house
                .write_into(&text)
                .contains("cursor-theme = sherlockos\n")
        );
    }

    #[test]
    fn the_installed_cursor_themes_are_found() {
        let root = std::env::temp_dir().join(format!("pointer-themes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (user, system) = (root.join("user"), root.join("system"));
        for dir in [
            user.join("Bibata/cursors"),
            system.join("Adwaita/cursors"),
            system.join("Bibata/cursors"),
            system.join("sherlockos/cursors"),
            system.join("default/cursors"),
            system.join("hicolor/48x48"),
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let found = installed_themes(&[user, system, root.join("missing")]);
        assert_eq!(found, ["Adwaita", "Bibata"]);
        let _ = std::fs::remove_dir_all(&root);
        let var = |key: &str| match key {
            "HOME" => Some("/h".into()),
            "XDG_DATA_DIRS" => Some("/usr/share:relative".into()),
            _ => None,
        };
        assert_eq!(
            icon_dirs(var),
            [
                PathBuf::from("/h/.local/share/icons"),
                PathBuf::from("/h/.icons"),
                PathBuf::from("/usr/share/icons"),
            ]
        );
    }

    #[test]
    fn the_file_is_in_the_config_dir() {
        let var = |key: &str| (key == "XDG_CONFIG_HOME").then(|| "/cfg".into());
        assert_eq!(
            config_file(var),
            Some(PathBuf::from("/cfg/sherlockos/pointer.conf"))
        );
    }
}
