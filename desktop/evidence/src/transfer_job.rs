//! Copies and moves with their progress, a way to stop them, and a choice when a name is taken
//! (lot E-11, audit I-11). The work runs on one thread; `Progress` is shared with the interface,
//! which reads it at each frame and can ask it to stop. A stopped copy removes the item it was
//! writing, as a failed one does (`ops`). No iced here.

use std::cell::RefCell;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::ops::{self, Report};
use crate::trash::Trash;

/// Entries counted at most before a copy, to know its size: beyond, the bar shows what is
/// known.
const MAX_COUNTED: usize = 200_000;
/// Bytes copied between two looks at `Progress`.
const CHUNK: usize = 1024 * 1024;
/// How often a paused copy looks whether it may go on (lot E-40).
const PAUSE_STEP: std::time::Duration = std::time::Duration::from_millis(50);

/// How far an operation is, shared between its thread and the interface.
#[derive(Debug, Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    stop: AtomicBool,
    /// Paused by the user (lot E-40): the copy waits between two chunks, in the middle of a
    /// file as well, since Evidence copies the bytes itself.
    paused: AtomicBool,
    /// The sources handled so far, in their order (lot E-44): tried again, the transfer starts
    /// after them.
    items: AtomicUsize,
    /// The item a copy is writing, removed when it stops: kept for Evidence's next start, in
    /// case it closes in the middle (lot E-44).
    current: Mutex<Option<PathBuf>>,
    /// A move on one disk: each item is renamed at once, nothing to pause (lot E-44).
    instant: AtomicBool,
}

impl Progress {
    /// Asks the operation to stop at its next chunk.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Pauses the copy at its next chunk, or lets it go on.
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// The sources handled so far.
    pub fn items(&self) -> usize {
        self.items.load(Ordering::Relaxed)
    }

    /// The item being written, if any.
    pub fn current(&self) -> Option<PathBuf> {
        self.current.lock().ok()?.clone()
    }

    fn set_current(&self, target: Option<&Path>) {
        if let Ok(mut current) = self.current.lock() {
            *current = target.map(Path::to_path_buf);
        }
    }

    /// The move renames on one disk: instant, it cannot be paused.
    pub fn instant(&self) -> bool {
        self.instant.load(Ordering::Relaxed)
    }

    /// Asked to stop: before the next item as well as in the middle of a file.
    fn check(&self) -> ops::Result<()> {
        match self.stopped() {
            true => Err(io::Error::from(io::ErrorKind::Interrupted).into()),
            false => Ok(()),
        }
    }

    /// One more source handled.
    fn item_done(&self) {
        self.items.fetch_add(1, Ordering::Relaxed);
    }

    /// The tests of the queue and its file: one item handled, one being written.
    #[cfg(test)]
    pub fn item_done_for_tests(&self) {
        self.item_done();
    }

    #[cfg(test)]
    pub fn writing_for_tests(&self, target: Option<&Path>) {
        self.set_current(target);
    }

    /// From 0 to 1; 0 while the size is unknown.
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f64 / total as f64).clamp(0.0, 1.0) as f32
    }
}

thread_local! {
    /// The progress of the operation running on this thread, read by `copy_bytes`.
    static CURRENT: RefCell<Option<Arc<Progress>>> = const { RefCell::new(None) };
}

/// Runs `job` with `progress` as the progress of this thread.
pub fn with_progress<T>(progress: Arc<Progress>, job: impl FnOnce() -> T) -> T {
    CURRENT.with(|c| *c.borrow_mut() = Some(progress));
    let out = job();
    CURRENT.with(|c| *c.borrow_mut() = None);
    out
}

/// Copies a file's bytes by chunks, counting them and stopping when asked: `Interrupted`.
pub fn copy_bytes(source: &mut impl Read, target: &mut impl Write) -> io::Result<u64> {
    let progress = CURRENT.with(|c| c.borrow().clone());
    let mut buffer = vec![0u8; CHUNK];
    let mut copied = 0;
    loop {
        // Paused: it waits, unless asked to stop meanwhile.
        while progress
            .as_ref()
            .is_some_and(|p| p.paused() && !p.stopped())
        {
            std::thread::sleep(PAUSE_STEP);
        }
        if progress.as_ref().is_some_and(|p| p.stopped()) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let read = match source.read(&mut buffer) {
            Ok(0) => return Ok(copied),
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        target.write_all(&buffer[..read])?;
        copied += read as u64;
        if let Some(p) = &progress {
            p.done.fetch_add(read as u64, Ordering::Relaxed);
        }
    }
}

/// The bytes of regular files under `paths`, at most `MAX_COUNTED` entries looked at.
pub fn size_of(paths: &[PathBuf]) -> u64 {
    let mut total = 0;
    let mut seen = 0;
    let mut stack: Vec<PathBuf> = paths.to_vec();
    while let Some(path) = stack.pop() {
        seen += 1;
        if seen > MAX_COUNTED {
            break;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_file() {
            total += meta.len();
        } else if meta.is_dir()
            && let Ok(items) = fs::read_dir(&path)
        {
            stack.extend(items.filter_map(Result::ok).map(|i| i.path()));
        }
    }
    total
}

/// Whether one of `sources` is on another file system than `dest`: a drop copies then, unless
/// Shift asks to move, as in Files, Dolphin, the Finder and the Explorer (lot E-25). Photos
/// dragged off a USB key stay on it. Unknown counts as another disk.
pub fn crosses_disks(sources: &[PathBuf], dest: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let Ok(here) = fs::metadata(dest).map(|m| m.dev()) else {
        return true;
    };
    sources
        .iter()
        .any(|source| fs::symlink_metadata(source).map_or(true, |m| m.dev() != here))
}

/// What to do with a name already taken in the destination, for all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// The item there goes to the trash, the new one takes its place.
    Replace,
    /// The new one gets another name: « nom (copie) ».
    KeepBoth,
    /// The new one is left aside.
    Skip,
}

/// The names of `sources` already taken in `dest` (where they would go), not counting an item
/// over itself.
pub fn taken(sources: &[PathBuf], dest: &Path) -> Vec<String> {
    sources
        .iter()
        .filter_map(|source| {
            let name = source.file_name()?;
            let target = dest.join(name);
            (target != *source && fs::symlink_metadata(&target).is_ok())
                .then(|| name.to_string_lossy().into_owned())
        })
        .collect()
}

/// Where `source` goes in `dest`, given the choice for taken names: none when it is skipped.
/// Copied into its own folder, an item is duplicated, « nom (copie) », as Ctrl+D does: a drop
/// with Ctrl in the folder the files come from (lot E-25).
fn target(
    source: &Path,
    dest: &Path,
    taken: Taken,
    trash: Option<&Trash>,
    copying: bool,
) -> ops::Result<Option<PathBuf>> {
    let name = source.file_name().ok_or(ops::Error::InvalidName)?;
    let target = dest.join(name);
    if target == source && copying {
        let is_dir = fs::symlink_metadata(source)?.is_dir();
        return Ok(Some(dest.join(ops::free_name(dest, name, is_dir))));
    }
    if target == source || fs::symlink_metadata(&target).is_err() {
        return Ok(Some(target));
    }
    match taken {
        Taken::Skip => Ok(None),
        Taken::KeepBoth => {
            let is_dir = fs::symlink_metadata(source)?.is_dir();
            Ok(Some(dest.join(ops::free_name(dest, name, is_dir))))
        }
        // On a server, which has no trash, the item replaced is deleted, as the user chose
        // « Remplacer » (lot E-34).
        Taken::Replace if crate::remote::is_remote(&target) => {
            ops::delete_for_good(std::slice::from_ref(&target))?;
            Ok(Some(target))
        }
        // Never deleted for good: the item replaced goes to the trash.
        Taken::Replace => {
            let trash = trash.ok_or(ops::Error::Exists(name.to_string_lossy().into_owned()))?;
            trash.put(&target)?;
            Ok(Some(target))
        }
    }
}

/// Copies `sources` into `dest` with `progress`, taken names handled by `taken`.
pub fn copy(
    sources: &[PathBuf],
    dest: &Path,
    taken: Taken,
    trash: Option<&Trash>,
    progress: Arc<Progress>,
) -> ops::Result<Report> {
    progress.total.store(size_of(sources), Ordering::Relaxed);
    with_progress(progress.clone(), || {
        let mut report = Report::default();
        for source in sources {
            progress.check()?;
            if let Some(target) = target(source, dest, taken, trash, true)? {
                progress.set_current(Some(&target));
                let one = ops::copy_into_as(source, &target);
                progress.set_current(None);
                let one = one?;
                report.paths.extend(one.paths);
                report.skipped += one.skipped;
            }
            progress.item_done();
        }
        Ok(report)
    })
}

/// Moves `sources` into `dest` with `progress` (a copy between disks counts), taken names
/// handled by `taken`. On one disk each item is renamed: the sizes are not counted then, and
/// the progress says it is instant (lot E-44).
pub fn move_(
    sources: &[PathBuf],
    dest: &Path,
    taken: Taken,
    trash: Option<&Trash>,
    progress: Arc<Progress>,
) -> ops::Result<Report> {
    if crosses_disks(sources, dest) {
        progress.total.store(size_of(sources), Ordering::Relaxed);
    } else {
        progress.instant.store(true, Ordering::Relaxed);
    }
    with_progress(progress.clone(), || {
        let mut report = Report::default();
        for source in sources {
            progress.check()?;
            if let Some(target) = target(source, dest, taken, trash, false)? {
                if target != *source {
                    ops::move_path(source, &target, &mut report)?;
                    report.moved.push((source.clone(), target.clone()));
                }
                report.paths.push(target);
            }
            progress.item_done();
        }
        Ok(report)
    })
}

/// The item a copy was writing when Evidence closed (lot E-44): half-written, it goes to the
/// trash before the copy goes on; on a server, which has no trash, it is deleted, as only the
/// copy made it. Gone already, nothing to do.
pub fn discard_partial(partial: &Path, trash: Option<&Trash>) -> ops::Result<()> {
    if fs::symlink_metadata(partial).is_err() {
        return Ok(());
    }
    if crate::remote::is_remote(partial) {
        return ops::delete_for_good(&[partial.to_path_buf()]);
    }
    match trash {
        Some(trash) => trash.put(partial).map(|_| ()),
        // Never deleted for good: without a trash it stays, the copy takes another name.
        None => Ok(()),
    }
}

/// Whether `source` was moved into `dest` already: gone from its place, its name there. A move
/// called off, or cut by Evidence closing, goes on without it when tried again (lot E-44).
pub fn moved_already(source: &Path, dest: &Path) -> bool {
    fs::symlink_metadata(source).is_err()
        && source
            .file_name()
            .is_some_and(|name| fs::symlink_metadata(dest.join(name)).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_copy_counts_its_bytes_and_stops_when_asked() {
        let tmp = TempDir::new("progress");
        let (src, dest) = (tmp.path().join("src"), tmp.path().join("dest"));
        fs::create_dir_all(&src).expect("folder");
        fs::create_dir_all(&dest).expect("folder");
        fs::write(src.join("a"), vec![1u8; 3 * CHUNK + 10]).expect("write");
        fs::write(src.join("b"), b"bb").expect("write");
        let progress = Arc::new(Progress::default());
        let sources = vec![src.join("a"), src.join("b")];
        copy(&sources, &dest, Taken::KeepBoth, None, progress.clone()).expect("copy");
        assert_eq!(
            progress.total.load(Ordering::Relaxed),
            3 * CHUNK as u64 + 12
        );
        assert_eq!(progress.fraction(), 1.0);
        // Asked to stop: nothing half-written is left.
        let stopped = Arc::new(Progress::default());
        stopped.stop();
        let other = tmp.path().join("other");
        fs::create_dir_all(&other).expect("folder");
        assert!(copy(&sources, &other, Taken::KeepBoth, None, stopped).is_err());
        assert!(!other.join("a").exists());
    }

    /// Lot E-40: a paused copy waits in the middle of its file, then goes on where it was;
    /// stopped while paused, it ends at once.
    #[test]
    fn a_paused_copy_waits_and_goes_on() {
        let tmp = TempDir::new("pause");
        let (src, dest) = (tmp.path().join("src"), tmp.path().join("dest"));
        fs::create_dir_all(&src).expect("folder");
        fs::create_dir_all(&dest).expect("folder");
        fs::write(src.join("a"), vec![1u8; 4 * CHUNK]).expect("write");
        let progress = Arc::new(Progress::default());
        progress.set_paused(true);
        let (job, sources, to) = (progress.clone(), vec![src.join("a")], dest.clone());
        let copying = std::thread::spawn(move || copy(&sources, &to, Taken::KeepBoth, None, job));
        std::thread::sleep(PAUSE_STEP * 4);
        assert_eq!(
            progress.done.load(Ordering::Relaxed),
            0,
            "nothing while paused"
        );
        assert!(!copying.is_finished());
        progress.set_paused(false);
        copying.join().expect("the thread").expect("copied");
        assert_eq!(progress.fraction(), 1.0);
        assert_eq!(
            fs::metadata(dest.join("a")).expect("copied").len(),
            4 * CHUNK as u64
        );
        // Stopped while paused: it ends, nothing half-written left.
        let stopped = Arc::new(Progress::default());
        stopped.set_paused(true);
        let (job, sources) = (stopped.clone(), vec![src.join("a")]);
        let other = tmp.path().join("other");
        fs::create_dir_all(&other).expect("folder");
        let to = other.clone();
        let copying = std::thread::spawn(move || copy(&sources, &to, Taken::KeepBoth, None, job));
        std::thread::sleep(PAUSE_STEP * 2);
        stopped.stop();
        assert!(copying.join().expect("the thread").is_err());
        assert!(!other.join("a").exists());
    }

    /// Lot E-25: a move that skips a taken name is undone item by item, each back to its own
    /// place; a copy into the folder the item is in duplicates it.
    #[test]
    fn a_move_that_skips_is_undone_and_a_copy_home_duplicates() {
        let tmp = TempDir::new("skip-undo");
        let (src, dest) = (tmp.path().join("src"), tmp.path().join("dest"));
        fs::create_dir_all(&src).expect("folder");
        fs::create_dir_all(&dest).expect("folder");
        for name in ["a", "b", "c"] {
            fs::write(src.join(name), name).expect("write");
        }
        fs::write(dest.join("b"), "ancien").expect("write");
        let sources = vec![src.join("a"), src.join("b"), src.join("c")];
        let p = || Arc::new(Progress::default());
        let report = move_(&sources, &dest, Taken::Skip, None, p()).expect("move");
        let step = crate::undo::moved(&report);
        assert_eq!(
            step,
            crate::undo::Step::Moved(vec![
                (src.join("a"), dest.join("a")),
                (src.join("c"), dest.join("c")),
            ])
        );
        step.undo(None).expect("undo");
        assert_eq!(fs::read_to_string(src.join("c")).expect("read"), "c");
        assert_eq!(fs::read_to_string(dest.join("b")).expect("read"), "ancien");
        assert!(!dest.join("a").exists() && !dest.join("c").exists());

        let report = copy(&[src.join("a")], &src, Taken::KeepBoth, None, p()).expect("copy");
        assert_eq!(report.paths.len(), 1);
        assert_ne!(report.paths[0], src.join("a"));
        assert_eq!(fs::read_to_string(&report.paths[0]).expect("read"), "a");
    }

    /// Lot E-25: the same disk, or another one (`/proc` is never the disk of a test folder).
    #[test]
    fn a_drop_knows_when_it_crosses_disks() {
        let tmp = TempDir::new("disks");
        let file = tmp.path().join("f");
        fs::write(&file, "x").expect("write");
        assert!(!crosses_disks(std::slice::from_ref(&file), tmp.path()));
        assert!(crosses_disks(&[PathBuf::from("/proc/version")], tmp.path()));
        assert!(crosses_disks(&[tmp.path().join("gone")], tmp.path()));
    }

    #[test]
    fn taken_names_are_replaced_kept_both_or_skipped() {
        let tmp = TempDir::new("taken");
        let trash = Trash::at(&tmp.path().join("donnees/Trash"));
        let (src, dest) = (tmp.path().join("src"), tmp.path().join("dest"));
        fs::create_dir_all(&src).expect("folder");
        fs::create_dir_all(&dest).expect("folder");
        fs::write(src.join("a.txt"), "nouveau").expect("write");
        fs::write(dest.join("a.txt"), "ancien").expect("write");
        let sources = vec![src.join("a.txt")];
        assert_eq!(taken(&sources, &dest), ["a.txt"]);
        let p = || Arc::new(Progress::default());
        copy(&sources, &dest, Taken::Skip, Some(&trash), p()).expect("skip");
        assert_eq!(
            fs::read_to_string(dest.join("a.txt")).expect("read"),
            "ancien"
        );
        copy(&sources, &dest, Taken::KeepBoth, Some(&trash), p()).expect("both");
        assert_eq!(fs::read_dir(&dest).expect("list").count(), 2);
        copy(&sources, &dest, Taken::Replace, Some(&trash), p()).expect("replace");
        assert_eq!(
            fs::read_to_string(dest.join("a.txt")).expect("read"),
            "nouveau"
        );
        // The replaced one is in the trash, not lost.
        assert_eq!(trash.list().expect("trash").len(), 1);
        // A move onto a taken name, kept both.
        fs::write(src.join("b.txt"), "b").expect("write");
        fs::write(dest.join("b.txt"), "x").expect("write");
        move_(&[src.join("b.txt")], &dest, Taken::KeepBoth, None, p()).expect("move");
        assert!(!src.join("b.txt").exists());
        assert_eq!(fs::read_dir(&dest).expect("list").count(), 4);
    }
    /// Lot E-44: on one disk a move renames, instant, without counting sizes; a source moved
    /// already is known as such; a half-written copy goes to the trash.
    #[test]
    fn a_move_on_one_disk_is_instant_and_a_moved_item_known() {
        let tmp = TempDir::new("instant");
        let trash = Trash::at(&tmp.path().join("donnees/Trash"));
        let (src, dest) = (tmp.path().join("src"), tmp.path().join("dest"));
        fs::create_dir_all(&src).expect("folder");
        fs::create_dir_all(&dest).expect("folder");
        fs::write(src.join("a"), vec![1u8; 1000]).expect("write");
        let progress = Arc::new(Progress::default());
        move_(
            &[src.join("a")],
            &dest,
            Taken::KeepBoth,
            None,
            progress.clone(),
        )
        .expect("moved");
        assert!(progress.instant());
        assert_eq!(progress.total.load(Ordering::Relaxed), 0);
        assert_eq!(progress.items(), 1);
        assert!(moved_already(&src.join("a"), &dest));
        fs::write(src.join("b"), "b").expect("write");
        assert!(!moved_already(&src.join("b"), &dest), "still in its place");
        assert!(!moved_already(&src.join("c"), &dest), "nowhere");
        // Stopped before its first item: nothing moves.
        let stopped = Arc::new(Progress::default());
        stopped.stop();
        assert!(move_(&[src.join("b")], &dest, Taken::KeepBoth, None, stopped).is_err());
        assert!(src.join("b").exists());
        // The half-written item: to the trash; gone already, nothing to do.
        fs::write(dest.join("b"), "moit").expect("write");
        discard_partial(&dest.join("b"), Some(&trash)).expect("trashed");
        assert!(!dest.join("b").exists());
        assert_eq!(trash.list().expect("trash").len(), 1);
        discard_partial(&dest.join("b"), Some(&trash)).expect("nothing");
    }
}
