//! The bar's own settings (lot D-26s), in the group `[Bar]` of the bar's settings file,
//! `$XDG_CONFIG_HOME/bar/bar.conf`, beside the icons kept in it (`[Tray]`, lot D-45a):
//!
//! ```text
//! [Bar]
//! ShowDate=true
//! ShowSeconds=false
//! BatteryPercent=true
//! EarbudsBattery=true
//! LowBatteryWarning=true
//! Clock=auto
//! ShowNetwork=true
//! ShowBluetooth=true
//! ShowSound=true
//! ShowBattery=true
//! ShowTray=true
//! Glass=translucent
//! ```
//!
//! Every key is optional; a value the file gets wrong gives the default and a `Problem`. The
//! bar follows the file live; Control Room writes it on its « Barre » page. `Clock`, the
//! `Show…` of the indicators and `Glass` come with lot PZ-07. Here, with the dock's, because
//! both programs and Control Room already read key files with this crate.

use std::path::PathBuf;

use crate::{KeyFile, Problem};

/// The group of these settings.
pub const GROUP: &str = "Bar";
const SHOW_DATE: &str = "ShowDate";
const SHOW_SECONDS: &str = "ShowSeconds";
const BATTERY_PERCENT: &str = "BatteryPercent";
const EARBUDS_BATTERY: &str = "EarbudsBattery";
const LOW_BATTERY: &str = "LowBatteryWarning";
const CLOCK: &str = "Clock";
const SHOW_NETWORK: &str = "ShowNetwork";
const SHOW_BLUETOOTH: &str = "ShowBluetooth";
const SHOW_SOUND: &str = "ShowSound";
const SHOW_BATTERY: &str = "ShowBattery";
const SHOW_TRAY: &str = "ShowTray";
const GLASS: &str = "Glass";

/// How the clock counts the hours (lot PZ-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClockFormat {
    /// As the region of the session says: « 18:02 » in France, « 6:02 PM » in the US.
    #[default]
    Region,
    /// « 18:02 », wherever.
    TwentyFour,
    /// « 6:02 PM », wherever.
    Twelve,
}

impl ClockFormat {
    pub const ALL: [Self; 3] = [Self::Region, Self::TwentyFour, Self::Twelve];

    /// Its word in the file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Region => "auto",
            Self::TwentyFour => "24h",
            Self::Twelve => "12h",
        }
    }

    /// The 12-hour clock forced (`Some(true)`), the 24-hour one (`Some(false)`), or the
    /// region's (`None`).
    pub fn twelve_hours(self) -> Option<bool> {
        match self {
            Self::Region => None,
            Self::TwentyFour => Some(false),
            Self::Twelve => Some(true),
        }
    }
}

/// The glass of the bar (lot PZ-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BarGlass {
    /// The glass of the windows' setting (« Verre » on « Apparence »), as always.
    #[default]
    Translucent,
    /// The same glass, tinted with the accent colour.
    Tinted,
    /// No glass: the bar's colour, opaque, whatever the windows' glass.
    Opaque,
}

impl BarGlass {
    pub const ALL: [Self; 3] = [Self::Translucent, Self::Tinted, Self::Opaque];

    /// Its word in the file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Translucent => "translucent",
            Self::Tinted => "tinted",
            Self::Opaque => "opaque",
        }
    }
}

/// What the bar shows beside its icons, and how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarConfig {
    /// The short date before the time: « mar. 24 nov. ».
    pub show_date: bool,
    /// The time to the second, ticking.
    pub show_seconds: bool,
    /// The battery's charge in figures beside its gauge.
    pub battery_percent: bool,
    /// The connected earbuds' battery among the indicators (lot EB-10).
    pub earbuds_battery: bool,
    /// A notification when a device's battery runs low, at 20 % and 10 % (lot PH-03).
    pub low_battery: bool,
    /// 24 or 12 hours, or the region's (lot PZ-07).
    pub clock: ClockFormat,
    /// The indicators shown (lot PZ-07): the network, Bluetooth, the sound, the battery. With
    /// all of them hidden, the control centre keeps a button of its own.
    pub show_network: bool,
    pub show_bluetooth: bool,
    pub show_sound: bool,
    pub show_battery: bool,
    /// The notification area: the icons kept in the bar and the chevron of the others.
    pub show_tray: bool,
    /// Translucent, tinted with the accent, or opaque (lot PZ-07).
    pub glass: BarGlass,
}

impl Default for BarConfig {
    /// What the bar always showed before: the date, the minutes, the percentage, every icon,
    /// the region's clock, the glass of the windows.
    fn default() -> Self {
        Self {
            show_date: true,
            show_seconds: false,
            battery_percent: true,
            earbuds_battery: true,
            low_battery: true,
            clock: ClockFormat::Region,
            show_network: true,
            show_bluetooth: true,
            show_sound: true,
            show_battery: true,
            show_tray: true,
            glass: BarGlass::Translucent,
        }
    }
}

/// One of the `words` of `key`, ignoring case, or `default` and a problem.
fn word<T: Copy>(
    file: &KeyFile,
    key: &'static str,
    words: &[(T, &str)],
    default: T,
    problems: &mut Vec<Problem>,
) -> T {
    let Some(raw) = file.get(GROUP, key) else {
        return default;
    };
    match words
        .iter()
        .find(|(_, w)| w.eq_ignore_ascii_case(raw.trim()))
    {
        Some((value, _)) => *value,
        None => {
            let expected: Vec<&str> = words.iter().map(|(_, w)| *w).collect();
            problems.push(Problem {
                key,
                value: raw,
                expected: match expected[..] {
                    ["true", "false"] => String::from("true or false"),
                    _ => format!("one of {}", expected.join(", ")),
                },
            });
            default
        }
    }
}

const FLAG: [(bool, &str); 2] = [(true, "true"), (false, "false")];

impl BarConfig {
    /// Reads `text`, the content of the whole file. Values that cannot be taken are listed.
    pub fn parse(text: &str) -> (Self, Vec<Problem>) {
        let file = KeyFile::parse(text);
        let d = Self::default();
        let mut problems = Vec::new();
        let p = &mut problems;
        let config = Self {
            show_date: word(&file, SHOW_DATE, &FLAG, d.show_date, p),
            show_seconds: word(&file, SHOW_SECONDS, &FLAG, d.show_seconds, p),
            battery_percent: word(&file, BATTERY_PERCENT, &FLAG, d.battery_percent, p),
            earbuds_battery: word(&file, EARBUDS_BATTERY, &FLAG, d.earbuds_battery, p),
            low_battery: word(&file, LOW_BATTERY, &FLAG, d.low_battery, p),
            clock: word(
                &file,
                CLOCK,
                &ClockFormat::ALL.map(|c| (c, c.key())),
                d.clock,
                p,
            ),
            show_network: word(&file, SHOW_NETWORK, &FLAG, d.show_network, p),
            show_bluetooth: word(&file, SHOW_BLUETOOTH, &FLAG, d.show_bluetooth, p),
            show_sound: word(&file, SHOW_SOUND, &FLAG, d.show_sound, p),
            show_battery: word(&file, SHOW_BATTERY, &FLAG, d.show_battery, p),
            show_tray: word(&file, SHOW_TRAY, &FLAG, d.show_tray, p),
            glass: word(
                &file,
                GLASS,
                &BarGlass::ALL.map(|g| (g, g.key())),
                d.glass,
                p,
            ),
        };
        (config, problems)
    }

    /// Each key and its word in the file.
    fn words(&self) -> [(&'static str, &'static str); 12] {
        let flag = |on: bool| if on { "true" } else { "false" };
        [
            (SHOW_DATE, flag(self.show_date)),
            (SHOW_SECONDS, flag(self.show_seconds)),
            (BATTERY_PERCENT, flag(self.battery_percent)),
            (EARBUDS_BATTERY, flag(self.earbuds_battery)),
            (LOW_BATTERY, flag(self.low_battery)),
            (CLOCK, self.clock.key()),
            (SHOW_NETWORK, flag(self.show_network)),
            (SHOW_BLUETOOTH, flag(self.show_bluetooth)),
            (SHOW_SOUND, flag(self.show_sound)),
            (SHOW_BATTERY, flag(self.show_battery)),
            (SHOW_TRAY, flag(self.show_tray)),
            (GLASS, self.glass.key()),
        ]
    }

    /// `text` with the keys whose value differs from what `text` says set again; every other
    /// line, the icons kept in the bar among them, stays as it is.
    pub fn write_into(&self, text: &str) -> String {
        let (read, _) = Self::parse(text);
        let mut file = KeyFile::parse(text);
        let mut changed = false;
        for ((key, now), (_, before)) in self.words().into_iter().zip(read.words()) {
            if now != before {
                file.set(GROUP, key, now);
                changed = true;
            }
        }
        match changed {
            true => file.to_text(),
            false => text.to_owned(),
        }
    }
}

/// Path of the file: `$XDG_CONFIG_HOME/bar/bar.conf`.
pub fn path() -> Option<PathBuf> {
    Some(crate::config_home()?.join("bar/bar.conf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_settings_are_read_and_only_a_change_is_written() {
        let (config, problems) = BarConfig::parse("");
        assert_eq!(config, BarConfig::default());
        assert!(problems.is_empty());
        let text =
            "# mine\n[Tray]\nPinned=discord;steam\n\n[Bar]\nShowDate=false\nShowSeconds=maybe\n";
        let (config, problems) = BarConfig::parse(text);
        assert!(!config.show_date && !config.show_seconds && config.battery_percent);
        assert!(config.earbuds_battery, "shown by default");
        assert!(config.low_battery, "warned by default");
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].key, SHOW_SECONDS);
        // Nothing changed: the text stays as it is, its wrong line too.
        assert_eq!(config.write_into(text), text);
        let changed = BarConfig {
            battery_percent: false,
            ..config
        };
        let written = changed.write_into(text);
        assert!(
            written.starts_with("# mine\n[Tray]\nPinned=discord;steam\n"),
            "{written}"
        );
        assert!(written.contains("ShowDate=false\nShowSeconds=maybe\nBatteryPercent=false\n"));
        assert_eq!(BarConfig::parse(&written).0, changed);
        // Without a group, it is added at the end.
        let fresh = BarConfig {
            show_seconds: true,
            ..BarConfig::default()
        };
        assert_eq!(
            fresh.write_into("[Tray]\nPinned=vpn\n"),
            "[Tray]\nPinned=vpn\n[Bar]\nShowSeconds=true\n"
        );
        // The earbuds' battery hidden, then shown again (lot EB-10).
        let hidden = BarConfig {
            earbuds_battery: false,
            ..BarConfig::default()
        };
        let written = hidden.write_into("");
        assert!(written.contains("EarbudsBattery=false\n"), "{written}");
        assert_eq!(BarConfig::parse(&written).0, hidden);
        assert!(
            BarConfig::parse(&BarConfig::default().write_into(&written))
                .0
                .earbuds_battery
        );
        // The warnings of a low battery off (lot PH-03).
        let quiet = BarConfig {
            low_battery: false,
            ..BarConfig::default()
        };
        let written = quiet.write_into("");
        assert!(written.contains("LowBatteryWarning=false\n"), "{written}");
        assert_eq!(BarConfig::parse(&written).0, quiet);
    }

    /// Lot PZ-07: the clock's hours, the indicators and the notification area shown, the
    /// glass; nothing written while they keep their defaults.
    #[test]
    fn the_clock_the_icons_and_the_glass_of_the_bar() {
        let text = "[Bar]\nClock=12H\nShowSound=false\nShowTray=false\nGlass=tinted\n";
        let (config, problems) = BarConfig::parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(config.clock, ClockFormat::Twelve);
        assert_eq!(config.clock.twelve_hours(), Some(true));
        assert!(!config.show_sound && !config.show_tray);
        assert!(config.show_network && config.show_bluetooth && config.show_battery);
        assert_eq!(config.glass, BarGlass::Tinted);
        let (wrong, problems) = BarConfig::parse("[Bar]\nClock=13h\nGlass=glass\n");
        assert_eq!(wrong, BarConfig::default());
        assert_eq!(problems.len(), 2);
        assert_eq!(problems[0].expected, "one of auto, 24h, 12h");
        // The defaults write nothing.
        assert_eq!(BarConfig::default().write_into(""), "");
        assert_eq!(ClockFormat::Region.twelve_hours(), None);
        let all = BarConfig {
            clock: ClockFormat::TwentyFour,
            show_network: false,
            show_bluetooth: false,
            show_sound: false,
            show_battery: false,
            show_tray: false,
            glass: BarGlass::Opaque,
            ..BarConfig::default()
        };
        let written = all.write_into("[Tray]\nPinned=vpn\n");
        assert_eq!(
            written,
            "[Tray]\nPinned=vpn\n[Bar]\nClock=24h\nShowNetwork=false\nShowBluetooth=false\n\
             ShowSound=false\nShowBattery=false\nShowTray=false\nGlass=opaque\n"
        );
        assert_eq!(BarConfig::parse(&written).0, all);
        for format in ClockFormat::ALL {
            let one = BarConfig {
                clock: format,
                ..BarConfig::default()
            };
            assert_eq!(BarConfig::parse(&one.write_into("")).0, one);
        }
        for glass in BarGlass::ALL {
            let one = BarConfig {
                glass,
                ..BarConfig::default()
            };
            assert_eq!(BarConfig::parse(&one.write_into("")).0, one);
        }
    }
}
