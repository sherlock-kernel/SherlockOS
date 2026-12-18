//! The computer's time zones for the calendars (lot IC-11): an event's `TZID` read in
//! `/usr/share/zoneinfo`, the user's own zone in `/etc/localtime`, each file read once and kept
//! (`system_services::time`'s reader of TZif files).

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use icloud::ical::Zones;

/// Largest zone file read.
const MAX_ZONE_FILE: u64 = 1 << 16;
/// The most zones kept.
const MAX_ZONES: usize = 64;

fn read(path: &Path) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_ZONE_FILE)
        .read_to_end(&mut data)
        .ok()?;
    data.starts_with(b"TZif").then_some(data)
}

/// The zones of the computer.
pub struct SystemZones {
    dir: PathBuf,
    /// The user's zone's file.
    local: Option<Vec<u8>>,
    read: Mutex<HashMap<String, Option<Vec<u8>>>>,
}

impl SystemZones {
    /// The zones under `dir` (`/usr/share/zoneinfo`), the user's in `localtime`
    /// (`/etc/localtime`).
    pub fn new(dir: &Path, localtime: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
            local: read(localtime),
            read: Mutex::new(HashMap::new()),
        }
    }

    /// The computer's.
    pub fn system() -> Self {
        Self::new(
            Path::new(system_services::time::ZONEINFO),
            Path::new(system_services::time::LOCALTIME),
        )
    }
}

impl Zones for SystemZones {
    fn offset(&self, zone: &str, unix: i64) -> Option<i32> {
        if matches!(zone, "UTC" | "GMT" | "Etc/UTC" | "Z") {
            return Some(0);
        }
        if !system_services::time::valid(zone) {
            return None;
        }
        let mut read_ones = self
            .read
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !read_ones.contains_key(zone) {
            if read_ones.len() >= MAX_ZONES {
                read_ones.clear();
            }
            read_ones.insert(zone.to_owned(), read(&self.dir.join(zone)));
        }
        let data = read_ones.get(zone)?.as_ref()?;
        system_services::time::tzif_offset(data, unix)
    }

    fn local(&self, unix: i64) -> i32 {
        self.local
            .as_ref()
            .and_then(|data| system_services::time::tzif_offset(data, unix))
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_outside_the_folder_is_never_read() {
        let zones = SystemZones::new(Path::new("/nonexistent"), Path::new("/nonexistent"));
        assert_eq!(zones.offset("../../etc/passwd", 0), None);
        assert_eq!(zones.offset("/etc/passwd", 0), None);
        assert_eq!(zones.offset("Europe/Paris", 0), None);
        assert_eq!(zones.offset("UTC", 0), Some(0));
        assert_eq!(zones.local(0), 0);
    }
}
