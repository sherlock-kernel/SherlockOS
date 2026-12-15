//! The tabs of the last window, reopened at launch as the Finder reopens its windows (lot E-37).
//! In `$XDG_CONFIG_HOME/evidence/tabs`: `active=<n>`, then one line per tab, `folder\t<path>`
//! or `trash`. Bounded on reading and on writing; a folder whose name holds a tab or a line
//! break, or that is not UTF-8, is not kept.
//!
//! Only the window started without a folder saves and restores (`main` says so with `enable`):
//! the tests, the file picker and the windows opened on a folder never touch the file.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::Location;

/// Longest file read.
const MAX_SIZE: u64 = 64 * 1024;

/// The tabs saved: their places, and the one shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    pub tabs: Vec<Location>,
    pub active: usize,
}

impl Saved {
    fn to_text(&self) -> String {
        let mut text = format!("active={}\n", self.active);
        for tab in &self.tabs {
            match tab {
                Location::Trash => text.push_str("trash\n"),
                Location::Folder(dir) => {
                    if let Some(path) = dir.to_str().filter(|p| !p.contains(['\t', '\n', '\r'])) {
                        text.push_str("folder\t");
                        text.push_str(path);
                        text.push('\n');
                    }
                }
            }
        }
        text
    }

    fn from_text(text: &str) -> Self {
        let mut saved = Self::default();
        for line in text.lines() {
            if let Some(n) = line.strip_prefix("active=") {
                saved.active = n.trim().parse().unwrap_or(0);
            } else if line == "trash" {
                saved.tabs.push(Location::Trash);
            } else if let Some(path) = line.strip_prefix("folder\t")
                && Path::new(path).is_absolute()
            {
                saved.tabs.push(Location::Folder(PathBuf::from(path)));
            }
        }
        saved.tabs.truncate(crate::app::MAX_TABS);
        saved.active = saved.active.min(saved.tabs.len().saturating_sub(1));
        saved
    }

    /// The tabs that can open now: folders still there (a disk unplugged, a server no longer
    /// connected are left out), the trash when there is one. The tab shown stays the same one
    /// when it is kept, else the nearest before it.
    pub fn available(self, trash: bool) -> Self {
        let mut active = 0;
        let mut tabs = Vec::new();
        for (i, tab) in self.tabs.into_iter().enumerate() {
            let here = match &tab {
                Location::Trash => trash,
                Location::Folder(dir) => dir.is_dir(),
            };
            if here {
                if i <= self.active {
                    active = tabs.len();
                }
                tabs.push(tab);
            }
        }
        Self { tabs, active }
    }
}

/// The file under the configuration folder.
pub fn path(config_home: &Path) -> PathBuf {
    config_home.join("evidence").join("tabs")
}

/// What the file holds; nothing when it cannot be read.
pub fn read(path: &Path) -> Saved {
    mime_apps::file::read_bounded(path, MAX_SIZE)
        .map(|text| Saved::from_text(&text))
        .unwrap_or_default()
}

/// Writes the file atomically.
pub fn write(path: &Path, saved: &Saved) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    mime_apps::file::write_atomically(path, &saved.to_text())
}

static ENABLED: AtomicBool = AtomicBool::new(false);

/// The application's window started without a folder (from the dock, the launcher): it
/// reopens the saved tabs, when the setting allows, and keeps its own in the file. A window
/// opened on a folder by another application, or by « Déplacer vers une nouvelle fenêtre »,
/// leaves the file alone.
pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn the_tabs_are_written_and_read_back() {
        let tmp = TempDir::new("session");
        let file = path(tmp.path());
        assert_eq!(read(&file), Saved::default());
        let saved = Saved {
            tabs: vec![
                Location::Folder(PathBuf::from("/home/ada/Images")),
                Location::Trash,
                Location::Folder(PathBuf::from("/run/user/1000/gvfs/sftp:host=nas/srv")),
                Location::Folder(PathBuf::from("/tmp/a\tb")),
            ],
            active: 2,
        };
        write(&file, &saved).expect("write");
        let back = read(&file);
        assert_eq!(back.tabs.len(), 3, "the folder with a tab is not kept");
        assert_eq!(back.tabs[..3], saved.tabs[..3]);
        assert_eq!(back.active, 2);
        // Nonsense is skipped, the tab shown stays among the tabs.
        let odd = Saved::from_text("active=9\nweird\nfolder\trelative\nfolder\t/a\n");
        assert_eq!(odd.tabs, [Location::Folder(PathBuf::from("/a"))]);
        assert_eq!(odd.active, 0);
    }

    #[test]
    fn the_folders_gone_are_left_out() {
        let tmp = TempDir::new("session-gone");
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        std::fs::create_dir_all(&a).expect("folder");
        let saved = Saved {
            tabs: vec![
                Location::Folder(a.clone()),
                Location::Folder(b),
                Location::Trash,
            ],
            active: 1,
        };
        let kept = saved.clone().available(true);
        assert_eq!(kept.tabs, [Location::Folder(a.clone()), Location::Trash]);
        assert_eq!(kept.active, 0, "the tab before the one gone");
        let kept = saved.available(false);
        assert_eq!(kept.tabs, [Location::Folder(a)]);
    }
}
