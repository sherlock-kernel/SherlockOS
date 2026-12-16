//! Test helpers: a temporary folder removed at the end, the active theme held by one test.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use sherlock_ui::color::{self, Theme};

/// A test that sets the active theme holds it: captures run one at a time.
static THEME: Mutex<()> = Mutex::new(());

/// Makes `which` the active theme until the guard is dropped.
pub fn in_theme(which: Theme) -> MutexGuard<'static, ()> {
    let guard = THEME.lock().unwrap_or_else(PoisonError::into_inner);
    color::set_active(which);
    guard
}

/// The day the items of a capture are dated: 3 March 2025, a day of another year than the run's,
/// so that the listing writes it whole (« 3 mars 2025 ») whatever the hour and the day of the
/// run. A date of the run reads « aujourd'hui, 14:07 », and no two runs draw the same picture.
pub fn still_day() -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_741_000_000)
}

/// Dates everything under `root`, itself included, of `still_day`. Links are left alone. To call
/// once the items are written and before the application reads them: a capture refuses a
/// listing with a date of the run (`scenarios::capture_at`).
pub fn still(root: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(root) else {
        return;
    };
    if meta.is_symlink() {
        return;
    }
    if meta.is_dir() {
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            still(&entry.path());
        }
    }
    // After its items: nothing is written in a folder once it is dated.
    let _ = std::fs::File::open(root)
        .and_then(|f| f.set_times(std::fs::FileTimes::new().set_modified(still_day())));
}

/// The first item of `entries` dated less than two days ago: what a capture must not show.
pub fn dated_of_the_run(entries: &[crate::listing::Entry]) -> Option<&str> {
    let recent = std::time::Duration::from_secs(2 * 24 * 3600);
    let now = std::time::SystemTime::now();
    entries
        .iter()
        .find(|entry| {
            entry
                .modified
                .is_some_and(|when| now.duration_since(when).is_ok_and(|age| age < recent))
        })
        .map(|entry| entry.name.as_str())
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Temporary folder owned by one test, removed when it goes out of scope.
pub struct TempDir {
    path: PathBuf,
    /// The lock of a folder whose path is the same at every run, held as long as the folder.
    _lock: Option<std::fs::File>,
}

impl TempDir {
    pub fn new(name: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("evidence-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temporary folder");
        Self { path, _lock: None }
    }

    /// A folder whose path is the same at every run, `<tmp>/evidence-<name>`: for a capture
    /// that shows the path, where the process's number would change the picture from one run to
    /// the next. Two runs at once take turns: the second waits on the folder's lock. One test
    /// holds one folder of a name at a time.
    pub fn at_fixed_path(name: &str) -> Self {
        use std::os::fd::AsRawFd as _;
        let path = std::env::temp_dir().join(format!("evidence-{name}"));
        let lock = std::fs::File::create(path.with_extension("lock")).expect("lock file");
        // SAFETY: `flock` only takes the descriptor of `lock`, open for the whole call.
        let taken = unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) };
        assert_eq!(taken, 0, "the lock of {}", path.display());
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temporary folder");
        Self {
            path,
            _lock: Some(lock),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Before the lock goes, with the fields: the next run finds the place free.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
