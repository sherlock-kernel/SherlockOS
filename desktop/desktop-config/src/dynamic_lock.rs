//! The dynamic lock's setting, `<config dir>/dynamic-lock.conf` (ADR 0074): whether the session
//! locks when the phone leaves, which phone, and how soon. Control Room's « Verrouillage » page
//! writes it; `sherlockos-dynamic-lock` reads it again when it changes. A file of its own: the
//! reader of `lock.conf` refuses keys it does not know.
//!
//! ```text
//! # Lock when the phone leaves (false by default).
//! enabled = true
//! # The phone, by its Bluetooth address.
//! phone = 00:11:22:33:44:55
//! # low: the link lost only; medium: or a weak signal; high: sooner (medium by default).
//! sensitivity = medium
//! ```

use std::{
    ffi::OsString,
    fmt, io,
    path::{Path, PathBuf},
    str::FromStr,
};

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "dynamic-lock.conf";

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// A Bluetooth address, `00:11:22:33:44:55`, its bytes in the order it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Address(pub [u8; 6]);

impl FromStr for Address {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("expected a Bluetooth address, not {text:?}");
        let mut bytes = [0u8; 6];
        let mut parts = text.split(':');
        for byte in &mut bytes {
            let part = parts.next().filter(|p| p.len() == 2).ok_or_else(wrong)?;
            *byte = u8::from_str_radix(part, 16).map_err(|_| wrong())?;
        }
        match parts.next() {
            Some(_) => Err(wrong()),
            None => Ok(Self(bytes)),
        }
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02X}:{b:02X}:{c:02X}:{d:02X}:{e:02X}:{g:02X}")
    }
}

impl Address {
    /// The address of a BlueZ device's object path (`/org/bluez/hci0/dev_00_11_22_33_44_55`).
    pub fn of_path(path: &str) -> Option<Self> {
        let (_, device) = path.rsplit_once("/dev_")?;
        device.replace('_', ":").parse().ok()
    }
}

/// How soon the phone counts as away.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sensitivity {
    /// When the link is lost only.
    Low,
    /// The link lost, or a weak signal.
    #[default]
    Medium,
    /// The link lost, or a signal a little weaker than at the desk.
    High,
}

impl Sensitivity {
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    pub fn key(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// The dynamic lock's setting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    /// Lock when the phone leaves.
    pub enabled: bool,
    /// The phone; kept when the switch is turned off.
    pub phone: Option<Address>,
    pub sensitivity: Sensitivity,
}

impl Config {
    /// On, with a phone: what the service acts on.
    pub fn phone_watched(&self) -> Option<Address> {
        self.phone.filter(|_| self.enabled)
    }

    /// Reads what can be read: each line that cannot is left at its default and listed.
    pub fn parse_lenient(text: &str) -> (Self, Vec<Error>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        for (line, pair) in crate::conf::pairs(text) {
            let taken = pair.and_then(|(key, value)| match key {
                "enabled" => {
                    config.enabled = match value {
                        "true" => true,
                        "false" => false,
                        _ => return Err(format!("expected true or false, not {value:?}")),
                    };
                    Ok(())
                }
                "phone" => {
                    config.phone = Some(value.parse()?);
                    Ok(())
                }
                "sensitivity" => {
                    config.sensitivity = Sensitivity::ALL
                        .into_iter()
                        .find(|s| s.key() == value)
                        .ok_or_else(|| format!("expected low, medium or high, not {value:?}"))?;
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

    /// Reads the settings file. A missing file is the default setting: off. Only a file that
    /// cannot be read at all is an error; a wrong line is left out and listed.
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
                ("enabled", c.enabled.to_string()),
                ("phone", c.phone.map(|a| a.to_string()).unwrap_or_default()),
                ("sensitivity", c.sensitivity.key().to_owned()),
            ]
        };
        let mine = values(self);
        // No phone is no line: an empty value would not read back.
        let mine: Vec<(&str, String)> = mine.into_iter().filter(|(_, v)| !v.is_empty()).collect();
        let read: Vec<(&str, String)> = values(&read)
            .into_iter()
            .filter(|(key, _)| mine.iter().any(|(k, _)| k == key))
            .collect();
        crate::conf::update(text, &mine, &read)
    }
}

/// `<config dir>/dynamic-lock.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: Address = Address([0x00, 0x11, 0x22, 0xAA, 0xBB, 0xCC]);

    #[test]
    fn off_by_default_and_the_phone_only_counts_when_on() {
        assert_eq!(Config::default().phone_watched(), None);
        let (config, problems) =
            Config::parse_lenient("enabled = true\nphone = 00:11:22:aa:bb:cc\n");
        assert!(problems.is_empty());
        assert_eq!(config.phone_watched(), Some(PHONE));
        assert_eq!(config.sensitivity, Sensitivity::Medium);
        let off = Config {
            enabled: false,
            ..config
        };
        assert_eq!(off.phone_watched(), None);
    }

    #[test]
    fn addresses_are_read_strictly() {
        assert_eq!(PHONE.to_string(), "00:11:22:AA:BB:CC");
        assert_eq!("00:11:22:AA:BB:CC".parse(), Ok(PHONE));
        assert_eq!(
            Address::of_path("/org/bluez/hci0/dev_00_11_22_AA_BB_CC"),
            Some(PHONE)
        );
        for wrong in [
            "",
            "00:11:22:AA:BB",
            "00:11:22:AA:BB:CC:DD",
            "0:11:22:AA:BB:CCC",
            "00:11:22:AA:BB:GG",
            "00-11-22-AA-BB-CC",
        ] {
            assert!(wrong.parse::<Address>().is_err(), "{wrong}");
        }
        assert_eq!(Address::of_path("/org/bluez/hci0"), None);
    }

    #[test]
    fn a_wrong_line_is_left_out_and_the_rest_counts() {
        let (config, problems) = Config::parse_lenient(
            "enabled = yes\nphone = 00:11:22:AA:BB:CC\nsensitivity = high\nfuture = 1\n",
        );
        assert!(!config.enabled);
        assert_eq!(config.phone, Some(PHONE));
        assert_eq!(config.sensitivity, Sensitivity::High);
        assert_eq!(problems.len(), 2);
        assert!(matches!(problems[0], Error::Line { line: 1, .. }));
        let missing = std::env::temp_dir().join("desktop-config-no-dynamic-lock.conf");
        assert_eq!(Config::read_lenient(&missing).unwrap().0, Config::default());
    }

    #[test]
    fn what_control_room_writes_reads_back() {
        for sensitivity in Sensitivity::ALL {
            let config = Config {
                enabled: true,
                phone: Some(PHONE),
                sensitivity,
            };
            let text = config.write_into("# mine\n");
            assert!(text.starts_with("# mine\n"));
            let (read, problems) = Config::parse_lenient(&text);
            assert!(problems.is_empty());
            assert_eq!(read, config);
        }
        // Turned off, the phone stays; without a phone, no empty line.
        let off = Config {
            enabled: false,
            ..Config::default()
        };
        assert_eq!(
            off.write_into("enabled = true\nphone = 00:11:22:AA:BB:CC\n"),
            "enabled = false\nphone = 00:11:22:AA:BB:CC\n"
        );
        assert!(!Config::default().write_into("").contains("phone"));
    }
}
