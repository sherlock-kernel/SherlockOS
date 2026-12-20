//! The warning before memory is full (lot Q-330, `docs/memory.md`).
//!
//! systemd-oomd stops the heaviest cgroup of the user's manager once its memory pressure stays
//! above 50 % for 20 seconds, or once swap is 90 % used (`distro/packages/sherlockos/memory`).
//! Before that, as macOS's « Votre système manque de mémoire d'application » does, the user is
//! told which application is the heaviest and offered to close it: the choice stays theirs while
//! there is still time. The thresholds here come well before oomd's, with a margin between the
//! one that warns and the one that withdraws the warning, so that it does not blink.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Swap used, in hundredths, from which the warning comes (oomd stops an application at 90).
pub const SWAP_TIGHT: u64 = 75;
/// Swap used, in hundredths, under which the warning goes.
pub const SWAP_CALM: u64 = 60;
/// The memory pressure (`full avg10`, in %) from which the warning comes (oomd: 50 for 20 s).
pub const PRESSURE_TIGHT: f64 = 20.0;
/// The memory pressure under which the warning goes.
pub const PRESSURE_CALM: f64 = 5.0;
/// Memory and swap left, in hundredths of both, under which the warning comes.
pub const LEFT_TIGHT: u64 = 10;
/// Memory and swap left, in hundredths, above which the warning goes.
pub const LEFT_CALM: u64 = 20;
/// A warning ignored comes back after this time if memory is still tight.
pub const AGAIN: Duration = Duration::from_secs(5 * 60);

/// What `/proc/meminfo` says, in kB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Meminfo {
    pub total: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

impl Meminfo {
    /// Swap used, in hundredths; 0 without swap.
    pub fn swap_used(&self) -> u64 {
        if self.swap_total == 0 {
            return 0;
        }
        self.swap_total.saturating_sub(self.swap_free) * 100 / self.swap_total
    }

    /// Memory and swap left, in hundredths of both.
    pub fn left(&self) -> u64 {
        let all = self.total + self.swap_total;
        if all == 0 {
            return 100;
        }
        (self.available + self.swap_free).min(all) * 100 / all
    }
}

/// `/proc/meminfo`'s text read.
pub fn parse_meminfo(text: &str) -> Option<Meminfo> {
    let mut info = Meminfo::default();
    let mut found = 0;
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let field = match key {
            "MemTotal" => &mut info.total,
            "MemAvailable" => &mut info.available,
            "SwapTotal" => &mut info.swap_total,
            "SwapFree" => &mut info.swap_free,
            _ => continue,
        };
        *field = rest.split_whitespace().next()?.parse().ok()?;
        found += 1;
    }
    (found == 4 && info.total > 0).then_some(info)
}

/// The `full avg10` of a `memory.pressure` file (a cgroup's or `/proc/pressure/memory`): the
/// share of the last ten seconds where every task waited for memory, as oomd reads it.
pub fn parse_pressure(text: &str) -> Option<f64> {
    let line = text.lines().find(|line| line.starts_with("full "))?;
    line.split_whitespace()
        .find_map(|field| field.strip_prefix("avg10="))?
        .parse()
        .ok()
}

/// How tight memory is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Room enough: a warning shown goes.
    Calm,
    /// Between the two thresholds: what is shown stays.
    Between,
    /// Close to what makes oomd act: the warning comes.
    Tight,
}

/// The level of `info` with the pressure `pressure`.
pub fn level(info: &Meminfo, pressure: f64) -> Level {
    if info.swap_used() >= SWAP_TIGHT || pressure >= PRESSURE_TIGHT || info.left() < LEFT_TIGHT {
        Level::Tight
    } else if info.swap_used() < SWAP_CALM && pressure < PRESSURE_CALM && info.left() >= LEFT_CALM {
        Level::Calm
    } else {
        Level::Between
    }
}

/// What to do with the warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// Show it (again).
    Show,
    /// Withdraw the one shown.
    Withdraw,
}

/// The warning's state: shown or not, since when.
#[derive(Debug, Default)]
pub struct Warning {
    shown: Option<Instant>,
}

impl Warning {
    /// What to do at `now` at `level`. Shown once while memory stays tight, again after `AGAIN`
    /// (the user may have closed it, or the heaviest application changed), withdrawn once calm.
    pub fn step(&mut self, level: Level, now: Instant) -> Step {
        match (level, self.shown) {
            (Level::Tight, None) => {
                self.shown = Some(now);
                Step::Show
            }
            (Level::Tight, Some(at)) if now.saturating_duration_since(at) >= AGAIN => {
                self.shown = Some(now);
                Step::Show
            }
            (Level::Calm, Some(_)) => {
                self.shown = None;
                Step::Withdraw
            }
            _ => Step::Nothing,
        }
    }

    /// The warning is gone (an application stopped, closed by its button): shown again at the
    /// next tight reading.
    pub fn forget(&mut self) {
        self.shown = None;
    }
}

/// An application's cgroup and what it holds in memory and in swap, in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heavy {
    pub unit: String,
    pub bytes: u64,
}

fn read_u64(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The heaviest application under `app_slice` (the user manager's `app.slice`): a scope or a
/// service named `app-…`, as our launcher, Flatpak and the desktop entries' launchers name them.
/// The session's services (`session.slice`: the bus, the sound, the portals) are elsewhere, and
/// the session bus's own services (`dbus-:…`) are not applications.
pub fn heaviest(app_slice: &Path) -> Option<Heavy> {
    std::fs::read_dir(app_slice)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let unit = entry.file_name().into_string().ok()?;
            if !unit.starts_with("app-")
                || !(unit.ends_with(".scope") || unit.ends_with(".service"))
            {
                return None;
            }
            let dir = entry.path();
            let bytes = read_u64(&dir.join("memory.current"))?
                + read_u64(&dir.join("memory.swap.current")).unwrap_or(0);
            Some(Heavy { unit, bytes })
        })
        .max_by_key(|heavy| heavy.bytes)
}

/// The user manager's cgroup of the user `uid`.
pub fn manager_cgroup(uid: u32) -> PathBuf {
    PathBuf::from(format!(
        "/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024;

    fn info(total: u64, available: u64, swap_total: u64, swap_free: u64) -> Meminfo {
        Meminfo {
            total: total * GIB,
            available: available * GIB,
            swap_total: swap_total * GIB,
            swap_free: swap_free * GIB,
        }
    }

    #[test]
    fn meminfo_and_pressure_are_read() {
        let text = "MemTotal:       32000000 kB\nMemFree:  100 kB\nMemAvailable:   8000000 kB\n\
                    SwapCached: 0 kB\nSwapTotal:      40000000 kB\nSwapFree:       30000000 kB\n";
        assert_eq!(
            parse_meminfo(text),
            Some(Meminfo {
                total: 32_000_000,
                available: 8_000_000,
                swap_total: 40_000_000,
                swap_free: 30_000_000,
            })
        );
        assert_eq!(parse_meminfo("MemTotal: 1 kB\n"), None, "a field missing");
        let pressure = "some avg10=31.50 avg60=10.00 avg300=2.00 total=123\n\
                        full avg10=22.25 avg60=8.00 avg300=1.00 total=99\n";
        assert_eq!(parse_pressure(pressure), Some(22.25));
        assert_eq!(parse_pressure("some avg10=1.00\n"), None);
    }

    #[test]
    fn the_owners_machine_is_warned_before_oomd_acts() {
        // 31 GiB of memory, 31 GiB of zram and 8 GiB of swap file, as on 19/12.
        assert_eq!(
            level(&info(31, 20, 39, 39), 0.0),
            Level::Calm,
            "an ordinary day"
        );
        assert_eq!(
            level(&info(31, 2, 39, 15), 0.0),
            Level::Between,
            "61 % of swap used"
        );
        assert_eq!(
            level(&info(31, 1, 39, 9), 0.0),
            Level::Tight,
            "swap 77 % used"
        );
        assert_eq!(
            level(&info(31, 10, 39, 39), 25.0),
            Level::Tight,
            "under pressure"
        );
        assert_eq!(level(&info(31, 10, 39, 39), 10.0), Level::Between);
        // No swap: what is left of memory alone.
        assert_eq!(level(&info(16, 1, 0, 0), 0.0), Level::Tight);
        assert_eq!(level(&info(16, 8, 0, 0), 0.0), Level::Calm);
    }

    #[test]
    fn the_warning_comes_once_goes_when_calm_and_comes_back_if_ignored() {
        let mut warning = Warning::default();
        let now = Instant::now();
        assert_eq!(warning.step(Level::Calm, now), Step::Nothing);
        assert_eq!(warning.step(Level::Tight, now), Step::Show);
        let later = now + Duration::from_secs(10);
        assert_eq!(warning.step(Level::Tight, later), Step::Nothing);
        assert_eq!(warning.step(Level::Between, later), Step::Nothing);
        assert_eq!(warning.step(Level::Tight, now + AGAIN), Step::Show);
        assert_eq!(warning.step(Level::Calm, now + AGAIN), Step::Withdraw);
        assert_eq!(warning.step(Level::Calm, now + AGAIN), Step::Nothing);
        assert_eq!(warning.step(Level::Tight, now + AGAIN), Step::Show);
        warning.forget();
        assert_eq!(warning.step(Level::Tight, now + AGAIN), Step::Show);
    }

    #[test]
    fn the_heaviest_application_is_found_in_the_app_slice() {
        let dir = std::env::temp_dir().join(format!("memory-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let unit = |name: &str, current: u64, swap: Option<u64>| {
            let path = dir.join(name);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("memory.current"), format!("{current}\n")).unwrap();
            if let Some(swap) = swap {
                std::fs::write(path.join("memory.swap.current"), format!("{swap}\n")).unwrap();
            }
        };
        unit("app-sherlockos-kitty-0000002a.scope", 6_000, Some(9_000));
        unit(
            "app-flatpak-app.zen_browser.zen-528482248.scope",
            12_000,
            None,
        );
        unit("dbus-:1.2-org.sherlockos.Share1@0.service", 90_000, None);
        unit("app-sherlockos-inquiry-a32fb520.slice", 80_000, None);
        assert_eq!(
            heaviest(&dir),
            Some(Heavy {
                unit: "app-sherlockos-kitty-0000002a.scope".into(),
                bytes: 15_000,
            }),
            "memory and swap counted, the bus's services and slices left out"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(heaviest(&dir), None);
    }
}
