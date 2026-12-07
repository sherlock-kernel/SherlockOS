//! The « Ventilateurs » page's view of the machine (lot Q-242, ADR 0063). The page is shown only
//! when the hardware exposes something to show: the speed of a fan, read from the kernel's
//! `hwmon` (`fanN_input`, in sysfs), and the cooling modes of an ASUS laptop, listed and set
//! through `asusctl profile` (its daemon `asusd` answers on D-Bus, and drives the firmware's
//! thermal policy). Nothing is written to sysfs here, and nothing is installed: the packages are
//! proposed by `sherlockos-hardware-offer`. Every read and every change runs in a task, off the
//! interface thread; the page reads again every `energy::READ_EVERY` while it is open.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use iced::Task;

/// The most fans read on one chip: a laptop has two or three.
const MOST_FANS: usize = 8;
/// The modes of `asusctl profile`, as it names them; it refuses any other.
const MODES: [&str; 3] = ["Quiet", "Balanced", "Performance"];

/// Where the fans are read and which program sets the mode: tests give their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    pub hwmon: PathBuf,
    pub asusctl: OsString,
}

impl Default for Roots {
    fn default() -> Self {
        Self {
            hwmon: PathBuf::from("/sys/class/hwmon"),
            asusctl: OsString::from("asusctl"),
        }
    }
}

/// A fan: the name the chip gives it (`cpu_fan`), if any, its number, and its speed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fan {
    pub label: String,
    pub number: u32,
    pub rpm: u32,
}

/// What a read finds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub fans: Vec<Fan>,
    /// The modes `asusctl` offers, as it names them (`Quiet`...), empty without `asusd`.
    pub modes: Vec<String>,
    /// The index in `modes` of the one active.
    pub active: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Read again: at the start of the program, as the page opens, every few seconds.
    Tick,
    Read(Box<Read>),
    /// The mode `.0` of `modes` chosen.
    Mode(usize),
    /// `asusctl` took the change, or refused it.
    Applied(bool),
}

/// The page's state.
#[derive(Debug, Default)]
pub struct Fans {
    pub roots: Roots,
    /// Nothing read yet: the page is hidden until something is found.
    pub read: Option<Read>,
    /// The last change was refused: the page says so until the next one.
    pub refused: bool,
    /// The mode shown before the last click, back in place if the firmware refuses it.
    before: Option<usize>,
}

impl Fans {
    /// Something to show was found: the page is in the sidebar.
    pub fn found(&self) -> bool {
        self.read
            .as_ref()
            .is_some_and(|r| !r.fans.is_empty() || !r.modes.is_empty())
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Tick => {
                let roots = self.roots.clone();
                return Task::perform(async move { read(&roots) }, |r| Msg::Read(Box::new(r)));
            }
            Msg::Read(read) => self.read = Some(*read),
            Msg::Mode(at) => {
                let Some(read) = &mut self.read else {
                    return Task::none();
                };
                let Some(mode) = read.modes.get(at).cloned() else {
                    return Task::none();
                };
                self.before = read.active.replace(at);
                self.refused = false;
                let program = self.roots.asusctl.clone();
                return Task::perform(
                    async move {
                        crate::keylight::output(&program, &["profile", "set", &mode]).is_some()
                    },
                    Msg::Applied,
                );
            }
            Msg::Applied(done) => {
                self.refused = !done;
                // The mode shown is the firmware's, not the click's.
                if !done && let Some(read) = &mut self.read {
                    read.active = self.before;
                }
            }
        }
        Task::none()
    }
}

/// The fans of the chips under `hwmon` and the modes of `asusctl`, off the interface thread.
pub fn read(roots: &Roots) -> Read {
    let modes = crate::keylight::output(&roots.asusctl, &["profile", "list"])
        .map(|said| parse_modes(&said))
        .unwrap_or_default();
    let active = crate::keylight::output(&roots.asusctl, &["profile", "get"])
        .and_then(|said| parse_active(&said, &modes));
    Read {
        fans: fans(&roots.hwmon),
        modes,
        active,
    }
}

/// The fans of every chip of `hwmon`, in the order of the chips and of their numbers: the chips'
/// `fanN_input` that answers with a speed.
pub fn fans(hwmon: &Path) -> Vec<Fan> {
    let mut chips: Vec<PathBuf> = std::fs::read_dir(hwmon)
        .map(|dir| dir.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    chips.sort();
    let mut found = Vec::new();
    for chip in chips {
        for number in 1..=MOST_FANS as u32 {
            let rpm = std::fs::read_to_string(chip.join(format!("fan{number}_input")))
                .ok()
                .and_then(|text| text.trim().parse::<u32>().ok());
            let Some(rpm) = rpm else {
                continue;
            };
            let label = std::fs::read_to_string(chip.join(format!("fan{number}_label")))
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            found.push(Fan { label, number, rpm });
        }
    }
    found.truncate(MOST_FANS);
    found
}

/// The modes `asusctl profile list` names, in its order: one a line; what is not one of ours
/// (a banner, a newer mode) is left out, so that a change asks only for what it understands.
pub fn parse_modes(said: &str) -> Vec<String> {
    said.lines()
        .filter_map(|line| {
            let word = line.trim();
            MODES.iter().find(|m| m.eq_ignore_ascii_case(word))
        })
        .map(|m| (*m).to_owned())
        .collect()
}

/// The index in `modes` of the one `asusctl profile get` says is active (« Active profile:
/// Balanced »): the last word of its line that is a mode.
pub fn parse_active(said: &str, modes: &[String]) -> Option<usize> {
    said.lines().find_map(|line| {
        let word = line.split_whitespace().last()?.trim_end_matches('.');
        modes.iter().position(|m| m.eq_ignore_ascii_case(word))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modes_and_the_active_one_are_read_from_asusctl() {
        let modes = parse_modes("Starting version 6.1\nQuiet\nBalanced\nPerformance\n");
        assert_eq!(modes, ["Quiet", "Balanced", "Performance"]);
        assert_eq!(parse_active("Active profile: Balanced\n", &modes), Some(1));
        assert_eq!(parse_active("Active profile: Turbo\n", &modes), None);
        assert!(parse_modes("").is_empty());
    }
}
