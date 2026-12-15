//! What the launcher learns (lot A-45): each application started from it, how many times and
//! when last, in `$XDG_STATE_HOME/sherlockos/launcher-recents`. The applications search ranks a
//! match by it, frequent and recent first among matches as good (`boost`), and an empty query
//! shows the last ones started (`latest`). One line per application, `<id>\t<count>\t<seconds>`;
//! the file is the launcher's own, and a line it cannot read is left out.

use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The file, under the state folder.
pub const FILE: &str = "sherlockos/launcher-recents";
/// The applications kept: the least used go first.
pub const MAX_ENTRIES: usize = 100;
/// The longest file read, in bytes.
pub const MAX_BYTES: u64 = 64 * 1024;
/// The most a match gains: less than what separates an exact name from a prefix, a prefix from
/// a word (`app_search`), so that a better match always comes first and only matches as good
/// are reordered.
pub const MAX_BOOST: u32 = 90;
/// The applications shown on an empty query.
pub const SHOWN: usize = 5;

const DAY: u64 = 24 * 60 * 60;

/// One application's uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    /// The application's desktop id, without `.desktop`: the dock's and the results' `app`.
    pub id: String,
    pub count: u32,
    /// Seconds since the epoch.
    pub last: u64,
}

/// The applications started, most recent first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recents {
    uses: Vec<Use>,
}

/// How much one use counts at `age` seconds: as Firefox's frecency does, by buckets.
fn weight(age: u64) -> f64 {
    match age / DAY {
        0..4 => 1.0,
        4..14 => 0.7,
        14..31 => 0.5,
        31..90 => 0.3,
        _ => 0.1,
    }
}

/// Now, in seconds since the epoch.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Recents {
    /// The session's file: `$XDG_STATE_HOME`, else `~/.local/state`.
    pub fn path() -> Option<PathBuf> {
        let state = std::env::var_os("XDG_STATE_HOME")
            .filter(|dir| Path::new(dir).is_absolute())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|home| !home.is_empty())
                    .map(|home| PathBuf::from(home).join(".local/state"))
            })?;
        Some(state.join(FILE))
    }

    /// The file at `path`; nothing when it is missing or too large.
    pub fn read(path: &Path) -> Self {
        let Ok(file) = std::fs::File::open(path) else {
            return Self::default();
        };
        let mut text = String::new();
        let mut limited = std::io::Read::take(file, MAX_BYTES + 1);
        if std::io::Read::read_to_string(&mut limited, &mut text).is_err()
            || text.len() as u64 > MAX_BYTES
        {
            return Self::default();
        }
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Self {
        let mut uses: Vec<Use> = text
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let id = fields.next()?;
                let count = fields.next()?.parse().ok()?;
                let last = fields.next()?.parse().ok()?;
                let valid =
                    !id.is_empty() && fields.next().is_none() && !id.contains(char::is_control);
                valid.then(|| Use {
                    id: id.to_owned(),
                    count,
                    last,
                })
            })
            .collect();
        // In the file's order, most recent first; a second line of the same id is left out.
        let mut seen = std::collections::HashSet::new();
        uses.retain(|u| seen.insert(u.id.clone()));
        uses.truncate(MAX_ENTRIES);
        Self { uses }
    }

    pub fn to_text(&self) -> String {
        self.uses
            .iter()
            .map(|u| format!("{}\t{}\t{}\n", u.id, u.count, u.last))
            .collect()
    }

    /// `id` started at `now`.
    pub fn record(&mut self, id: &str, now: u64) {
        if id.is_empty() || id.contains(char::is_control) {
            return;
        }
        let count = match self.uses.iter().position(|u| u.id == id) {
            Some(at) => self.uses.remove(at).count.saturating_add(1),
            None => 1,
        };
        self.uses.insert(
            0,
            Use {
                id: id.to_owned(),
                count,
                last: now,
            },
        );
        if self.uses.len() > MAX_ENTRIES {
            // The one that counts least goes, never the one just started.
            let least = self
                .uses
                .iter()
                .enumerate()
                .skip(1)
                .min_by(|(_, a), (_, b)| {
                    let (a, b) = (a.frecency(now), b.frecency(now));
                    a.total_cmp(&b)
                })
                .map(|(at, _)| at);
            if let Some(at) = least {
                self.uses.remove(at);
            }
        }
    }

    /// Written whole beside the file, then renamed over it.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(self.to_text().as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)
    }

    /// What a match of `id` gains, at `now`: up to `MAX_BOOST` for an application started
    /// often and lately, nothing for one never started.
    pub fn boost(&self, id: &str, now: u64) -> u32 {
        let Some(found) = self.uses.iter().find(|u| u.id == id) else {
            return 0;
        };
        // Six recent starts reach the most; one start, a sixth of it.
        let gained = found.frecency(now).min(6.0) / 6.0 * f64::from(MAX_BOOST);
        // In 0..=MAX_BOOST, as the bound above keeps it.
        gained.round() as u32
    }

    /// The applications, most recently started first.
    pub fn latest(&self) -> impl Iterator<Item = &str> {
        self.uses.iter().map(|u| u.id.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.uses.is_empty()
    }
}

impl Use {
    /// Its starts, each weighed by the age of the last one.
    fn frecency(&self, now: u64) -> f64 {
        f64::from(self.count) * weight(now.saturating_sub(self.last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_are_counted_and_the_latest_come_first() {
        let mut recents = Recents::default();
        recents.record("firefox", 100);
        recents.record("kate", 200);
        recents.record("firefox", 300);
        assert_eq!(recents.latest().collect::<Vec<_>>(), ["firefox", "kate"]);
        let text = recents.to_text();
        assert_eq!(text, "firefox\t2\t300\nkate\t1\t200\n");
        assert_eq!(Recents::parse(&text), recents);
        // A line it cannot read, a second line of the same id, a tab in the id: left out.
        let read = Recents::parse("kate\t1\t200\nnope\nfirefox\tx\t1\nkate\t9\t50\na\tb\t1\t2\n");
        assert_eq!(read.latest().collect::<Vec<_>>(), ["kate"]);
        recents.record("bad\nid", 400);
        recents.record("", 400);
        assert_eq!(recents.latest().count(), 2);
    }

    #[test]
    fn the_boost_grows_with_starts_and_fades_with_age_never_past_its_bound() {
        let now = 1_000 * DAY;
        let mut recents = Recents::default();
        assert_eq!(recents.boost("kate", now), 0);
        recents.record("kate", now);
        let once = recents.boost("kate", now);
        assert_eq!(once, MAX_BOOST / 6);
        for _ in 0..5 {
            recents.record("kate", now);
        }
        assert_eq!(recents.boost("kate", now), MAX_BOOST);
        assert!(recents.boost("kate", now + 20 * DAY) < MAX_BOOST);
        assert!(recents.boost("kate", now + 200 * DAY) < recents.boost("kate", now + 20 * DAY));
    }

    #[test]
    fn the_least_used_goes_past_the_bound_and_the_file_is_read_back() {
        let now = 1_000 * DAY;
        let mut recents = Recents::default();
        for n in 0..MAX_ENTRIES {
            recents.record(&format!("app{n}"), now);
            recents.record(&format!("app{n}"), now);
        }
        recents.record("old", now - 365 * DAY);
        assert_eq!(recents.latest().count(), MAX_ENTRIES);
        assert_eq!(
            recents.latest().next(),
            Some("old"),
            "the one just started stays"
        );
        recents.record("new", now);
        assert!(
            !recents.latest().any(|id| id == "old"),
            "the least used went"
        );
        let dir = std::env::temp_dir().join(format!("launcher-recents-{}", std::process::id()));
        let path = dir.join(FILE);
        recents.write(&path).unwrap();
        assert_eq!(Recents::read(&path), recents);
        std::fs::write(&path, "x".repeat(MAX_BYTES as usize + 1)).unwrap();
        assert!(Recents::read(&path).is_empty());
        assert!(Recents::read(&dir.join("missing")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
