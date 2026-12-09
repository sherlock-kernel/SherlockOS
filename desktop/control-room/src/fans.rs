//! The « Ventilateurs » page's view of the machine (lot Q-242, ADR 0063). The page is shown only
//! when the kernel exposes a fan: its speed is read from `hwmon` (`fanN_input`, in sysfs), as is
//! the fan curve the firmware follows where the chip has one (`pwmN_auto_pointM_temp` and
//! `_pwm`, as the `asus_custom_fan_curve` chip of an ASUS laptop). The cooling mode is the
//! kernel's `platform_profile`, which power-profiles-daemon already drives: « Énergie » is its
//! one control, the page shows the profile and opens that page. Everything here is read-only:
//! writing a curve would need a root helper (below, `docs/control-room.md`). Every read runs in a
//! task, off the interface thread; the page reads again every `energy::READ_EVERY`.

use std::path::{Path, PathBuf};

use iced::Task;

/// The most fans, and curve points, read on one chip: a laptop has two or three fans, eight points.
const MOST_FANS: usize = 8;
const MOST_POINTS: u32 = 8;

/// Where the machine is read: sysfs, or folders of the tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    pub hwmon: PathBuf,
    pub platform_profile: PathBuf,
}

impl Default for Roots {
    fn default() -> Self {
        Self {
            hwmon: PathBuf::from("/sys/class/hwmon"),
            platform_profile: PathBuf::from("/sys/firmware/acpi/platform_profile"),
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

/// The curve of a fan, as the chip says it: points of a temperature (degrees) and a speed
/// (percent of the maximum), and whether it is the user's (`pwmN_enable` is 1) or the firmware's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Curve {
    pub number: u32,
    pub points: Vec<(u32, u32)>,
    pub custom: bool,
}

/// What a read finds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub fans: Vec<Fan>,
    pub curves: Vec<Curve>,
    /// The kernel's `platform_profile` (`balanced`, `performance`, `low-power`...), if it has one.
    pub profile: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Read again: at the start of the program, as the page opens, every few seconds.
    Tick,
    Read(Box<Read>),
}

/// The page's state.
#[derive(Debug, Default)]
pub struct Fans {
    pub roots: Roots,
    /// Nothing read yet: the page is hidden until a fan is found.
    pub read: Option<Read>,
}

impl Fans {
    /// A fan was found: the page is in the sidebar.
    pub fn found(&self) -> bool {
        self.read.as_ref().is_some_and(|r| !r.fans.is_empty())
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Tick => {
                let roots = self.roots.clone();
                return Task::perform(async move { read(&roots) }, |r| Msg::Read(Box::new(r)));
            }
            Msg::Read(read) => self.read = Some(*read),
        }
        Task::none()
    }
}

/// The fans, their curves and the profile, off the interface thread.
pub fn read(roots: &Roots) -> Read {
    let (fans, curves) = chips(&roots.hwmon);
    let profile = std::fs::read_to_string(&roots.platform_profile)
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    Read {
        fans,
        curves,
        profile,
    }
}

fn number(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The fans and the curves of every chip of `hwmon`, in the order of the chips and of their
/// numbers: the `fanN_input` that answers with a speed, the `pwmN_auto_pointM_*` that all answer.
pub fn chips(hwmon: &Path) -> (Vec<Fan>, Vec<Curve>) {
    let mut chips: Vec<PathBuf> = std::fs::read_dir(hwmon)
        .map(|dir| dir.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    chips.sort();
    let (mut fans, mut curves) = (Vec::new(), Vec::new());
    for chip in chips {
        for n in 1..=MOST_FANS as u32 {
            if let Some(rpm) = number(&chip.join(format!("fan{n}_input"))) {
                let label = std::fs::read_to_string(chip.join(format!("fan{n}_label")))
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                fans.push(Fan {
                    label,
                    number: n,
                    rpm,
                });
            }
            let points: Vec<(u32, u32)> = (1..=MOST_POINTS)
                .map_while(|m| {
                    let temp = number(&chip.join(format!("pwm{n}_auto_point{m}_temp")))?;
                    let pwm = number(&chip.join(format!("pwm{n}_auto_point{m}_pwm")))?;
                    Some((temp, (pwm.min(255) * 100 + 127) / 255))
                })
                .collect();
            if !points.is_empty() {
                let custom = number(&chip.join(format!("pwm{n}_enable"))) == Some(1);
                curves.push(Curve {
                    number: n,
                    points,
                    custom,
                });
            }
        }
    }
    fans.truncate(MOST_FANS);
    (fans, curves)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_that_is_not_there_is_none_and_a_curve_is_in_percent() {
        let roots = Roots {
            hwmon: PathBuf::from("/nonexistent/hwmon"),
            platform_profile: PathBuf::from("/nonexistent/profile"),
        };
        assert_eq!(read(&roots), Read::default());
    }
}
