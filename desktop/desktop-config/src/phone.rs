//! Phone Link's setting, `<config dir>/phone.conf` (ADR 0078): which phone, each part on or off,
//! and the iPhone's applications whose notifications are muted. Control Room's « Téléphone »
//! page writes it; `sherlockos-phone` reads it again when it changes.
//!
//! ```text
//! # The phone, by its Bluetooth address (without: the first paired phone).
//! phone = 00:11:22:33:44:55
//! # Each part, on by default.
//! notifications = true
//! messages = true
//! calls = true
//! contacts = true
//! # The clipboard shared with a paired Android phone, both ways (ADR 0079, lot AN-07b).
//! clipboard = true
//! # The iPhone's applications muted, by their bundle identifiers, comma-separated.
//! muted = com.facebook.Messenger, com.burbn.instagram
//! ```

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

pub use crate::dynamic_lock::Address;

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "phone.conf";
/// The most applications muted kept, and the longest identifier, in bytes.
pub const MUTED_MAX: usize = 256;
pub const APP_ID_MAX: usize = 255;

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// Phone Link's setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The phone chosen; `None`: the first paired phone.
    pub phone: Option<Address>,
    pub notifications: bool,
    pub messages: bool,
    pub calls: bool,
    pub contacts: bool,
    /// The clipboard shared with a paired Android phone, both ways (`sherlockos-android`).
    pub clipboard: bool,
    /// The bundle identifiers of the applications muted, sorted, without duplicates.
    pub muted: Vec<String>,
}

impl Default for Config {
    /// Everything on, nothing muted (the owner's rule: on by default).
    fn default() -> Self {
        Self {
            phone: None,
            notifications: true,
            messages: true,
            calls: true,
            contacts: true,
            clipboard: true,
            muted: Vec::new(),
        }
    }
}

/// A bundle identifier as kept: letters, digits, `.`, `-` and `_`.
pub fn app_id(id: &str) -> Option<&str> {
    let id = id.trim();
    let valid = !id.is_empty()
        && id.len() <= APP_ID_MAX
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    valid.then_some(id)
}

impl Config {
    /// Whether the notifications of `app` are muted.
    pub fn is_muted(&self, app: &str) -> bool {
        self.muted.iter().any(|m| m == app)
    }

    /// `app` muted or not.
    pub fn set_muted(&mut self, app: &str, muted: bool) {
        let Some(app) = app_id(app) else {
            return;
        };
        self.muted.retain(|m| m != app);
        if muted && self.muted.len() < MUTED_MAX {
            self.muted.push(app.to_owned());
            self.muted.sort();
        }
    }

    /// Reads what can be read: each line that cannot is left at its default and listed.
    pub fn parse_lenient(text: &str) -> (Self, Vec<Error>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        for (line, pair) in crate::conf::pairs(text) {
            let taken = pair.and_then(|(key, value)| {
                let flag = |value: &str| match value {
                    "true" => Ok(true),
                    "false" => Ok(false),
                    _ => Err(format!("expected true or false, not {value:?}")),
                };
                match key {
                    "phone" => config.phone = Some(value.parse()?),
                    "notifications" => config.notifications = flag(value)?,
                    "messages" => config.messages = flag(value)?,
                    "calls" => config.calls = flag(value)?,
                    "contacts" => config.contacts = flag(value)?,
                    "clipboard" => config.clipboard = flag(value)?,
                    "muted" => {
                        // The whole line or nothing.
                        let mut muted = Self::default();
                        for id in value.split(',').filter(|id| !id.trim().is_empty()) {
                            let id =
                                app_id(id).ok_or_else(|| format!("not an application: {id:?}"))?;
                            muted.set_muted(id, true);
                        }
                        config.muted = muted.muted;
                    }
                    key => return Err(format!("unknown key {key:?}")),
                }
                Ok(())
            });
            if let Err(reason) = taken {
                problems.push(Error::Line { line, reason });
            }
        }
        (config, problems)
    }

    /// Reads the settings file. A missing file is the default setting: everything on. Only a
    /// file that cannot be read at all is an error; a wrong line is left out and listed.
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

    /// `text`, the file as it is, with what changed set again; comments and the rest stay.
    pub fn write_into(&self, text: &str) -> String {
        let (read, _) = Self::parse_lenient(text);
        let values = |c: &Self| {
            [
                ("phone", c.phone.map(|a| a.to_string()).unwrap_or_default()),
                ("notifications", c.notifications.to_string()),
                ("messages", c.messages.to_string()),
                ("calls", c.calls.to_string()),
                ("contacts", c.contacts.to_string()),
                ("clipboard", c.clipboard.to_string()),
                ("muted", c.muted.join(", ")),
            ]
        };
        let mine = values(self);
        let read = values(&read);
        // No phone is no line: an empty value would not read back. An empty `muted` is written
        // when the file had one, so that the last application unmuted is unmuted.
        let had_muted = crate::conf::pairs(text).any(|(_, p)| matches!(p, Ok(("muted", _))));
        let (mine, read): (Vec<_>, Vec<_>) = mine
            .into_iter()
            .zip(read)
            .filter(|((key, value), _)| !value.is_empty() || (*key == "muted" && had_muted))
            .unzip();
        crate::conf::update(text, &mine, &read)
    }
}

/// `<config dir>/phone.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_on_by_default() {
        let (config, problems) = Config::parse_lenient("");
        assert!(problems.is_empty());
        assert_eq!(config, Config::default());
        assert!(config.notifications && config.messages && config.calls && config.contacts);
        assert!(config.clipboard);
        assert!(config.phone.is_none() && config.muted.is_empty());
        let missing = std::env::temp_dir().join("desktop-config-no-phone.conf");
        assert_eq!(Config::read_lenient(&missing).unwrap().0, Config::default());
    }

    #[test]
    fn a_wrong_line_is_left_out() {
        let (config, problems) = Config::parse_lenient(
            "phone = 00:11:22:AA:BB:CC\nmessages = no\ncalls = false\nclipboard = false\nmuted = a.b, c d\nfuture = 1\n",
        );
        assert_eq!(
            config.phone.map(|a| a.to_string()).as_deref(),
            Some("00:11:22:AA:BB:CC")
        );
        assert!(config.messages);
        assert!(!config.calls);
        assert!(!config.clipboard);
        assert!(config.muted.is_empty());
        assert_eq!(problems.len(), 3);
    }

    #[test]
    fn what_control_room_writes_reads_back() {
        let mut config = Config {
            phone: "00:11:22:AA:BB:CC".parse().ok(),
            contacts: false,
            ..Config::default()
        };
        config.set_muted("com.facebook.Messenger", true);
        config.set_muted("com.burbn.instagram", true);
        config.set_muted("com.burbn.instagram", true);
        config.set_muted("bad id\n", true);
        assert_eq!(
            config.muted,
            ["com.burbn.instagram", "com.facebook.Messenger"]
        );
        let text = config.write_into("# mine\n");
        assert!(text.starts_with("# mine\n"));
        let (read, problems) = Config::parse_lenient(&text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(read, config);
        assert!(read.is_muted("com.facebook.Messenger"));
        // The last one unmuted is written as such.
        let mut none = read.clone();
        none.set_muted("com.facebook.Messenger", false);
        none.set_muted("com.burbn.instagram", false);
        let again = none.write_into(&text);
        assert_eq!(Config::parse_lenient(&again).0, none);
    }
}
