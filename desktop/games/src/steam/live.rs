//! A download as Steam's client runs it now (issue #913). The client rewrites a manifest's byte
//! counts and `StateFlags` only now and then: a download running for minutes can still say
//! `BytesDownloaded 0` and `StateFlags 1026` (an update required and started, not running). What
//! it writes as it goes is read here: the lines of `logs/content_log.txt` per app, followed from
//! where they were last read, and the bytes written under `steamapps/downloading/<appid>`,
//! measured every few seconds.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use super::{Manifest, Status, Steam};

/// Bytes of the content log read from its end when it is first followed, or anew.
const MAX_BACK: u64 = 8 * 1024 * 1024;
/// Bytes of new lines read at one look, at most: the rest at the next.
const MAX_STEP: u64 = 8 * 1024 * 1024;
/// Apps whose lines are kept, at most.
const MAX_APPS: usize = 4096;
/// A log not written for this long tells nothing of now: while it downloads, the client says
/// its rate every minute and a line per write gap.
const QUIET: Duration = Duration::from_secs(300);
/// How often a download's folder of more than `SMALL` entries is measured again; a smaller one
/// at every look, so that its bytes move as they come.
const MEASURE: Duration = Duration::from_secs(10);
const SMALL: usize = 2_000;
/// Entries looked at in a download's folder, at most, and how deep.
const MAX_ENTRIES: usize = 100_000;
const MAX_DEPTH: usize = 32;

/// Where a download stands now, the manifest and what the client writes as it goes put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub status: Status,
    /// Bytes downloaded and staged, and to download and stage.
    pub done: u64,
    pub total: u64,
}

/// What the content log says of an app, its last line deciding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct App {
    /// Its update runs: `state changed : …Update Running…`, until it is paused, cancelled or
    /// its scheduler finishes.
    pub running: bool,
    /// The bytes of its last `update started` line: download and stage, done and in all.
    pub started: Option<Started>,
    /// Steam suspended its update, the player's « Pause » among others (issue #913): `update
    /// canceled : Disabled (Suspended)`, then `staying in schedule`. The manifest still says
    /// 1026, waiting; it holds until the update runs again or leaves the schedule.
    pub suspended: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Started {
    pub download: (u64, u64),
    pub stage: (u64, u64),
}

/// What the Steam source keeps between two looks: where the content log was read to, and each
/// download folder's last measure.
#[derive(Debug, Default)]
pub struct Watch {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    log: Log,
    /// When each folder was measured, its bytes and entries.
    disk: HashMap<PathBuf, (Instant, Option<(u64, usize)>)>,
}

#[derive(Debug, Default)]
struct Log {
    /// The file followed (its device and inode: a new log starts again) and the offset read to.
    file: Option<(u64, u64)>,
    offset: u64,
    apps: HashMap<u32, App>,
    /// Written within `QUIET`.
    fresh: bool,
}

impl Watch {
    /// Where each download of `manifests` stands now, in their order.
    pub fn read(&self, steam: &Steam, manifests: &[Manifest]) -> Vec<Now> {
        self.read_at(steam, manifests, SystemTime::now(), Instant::now())
    }

    pub(crate) fn read_at(
        &self,
        steam: &Steam,
        manifests: &[Manifest],
        wall: SystemTime,
        now: Instant,
    ) -> Vec<Now> {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let inner = &mut *guard;
        inner
            .log
            .follow(&steam.root.join("logs/content_log.txt"), wall);
        inner
            .disk
            .retain(|_, (at, _)| now.saturating_duration_since(*at) < MEASURE * 6);
        manifests
            .iter()
            .map(|manifest| {
                let app = inner.log.apps.get(&manifest.appid).copied();
                let running = inner.log.fresh && app.is_some_and(|a| a.running);
                let folder = downloading(manifest);
                let measured = match inner.disk.get(&folder) {
                    Some((at, Some((bytes, entries))))
                        if *entries > SMALL && now.saturating_duration_since(*at) < MEASURE =>
                    {
                        Some(*bytes)
                    }
                    _ => {
                        let measured = on_disk(&folder);
                        inner.disk.insert(folder, (now, measured));
                        measured.map(|(bytes, _)| bytes)
                    }
                };
                let now = now_of(manifest, running, app.and_then(|a| a.started), measured);
                held(now, running, app.is_some_and(|a| a.suspended))
            })
            .collect()
    }
}

/// The folder the client writes a download into before it moves it into `common`.
fn downloading(manifest: &Manifest) -> PathBuf {
    manifest
        .library
        .join("steamapps/downloading")
        .join(manifest.appid.to_string())
}

/// A download waiting in the manifest that Steam suspended, and that does not run: paused, to
/// take up again (« Reprendre »).
pub fn held(now: Now, running: bool, suspended: bool) -> Now {
    if suspended && !running && now.status == Status::Queued {
        Now {
            status: Status::Paused,
            ..now
        }
    } else {
        now
    }
}

/// The manifest's state and bytes, corrected by the log (`running`, the totals of `started`) and
/// by the bytes already in the download's folder (`on_disk`).
pub fn now_of(
    manifest: &Manifest,
    running: bool,
    started: Option<Started>,
    on_disk: Option<u64>,
) -> Now {
    let mut status = manifest.status();
    // The manifest is behind: the client says the update runs.
    if running && matches!(status, Status::Queued | Status::Paused) {
        status = Status::Downloading;
    }
    let (mut done, mut total) = manifest.progress().unwrap_or((0, 0));
    if total == 0
        && let Some(s) = started
    {
        total = s.download.1.saturating_add(s.stage.1);
        done = s.download.0.min(s.download.1) + s.stage.0.min(s.stage.1);
    }
    // The folder holds the files as they will be once staged: its share of them is the share of
    // the whole download done.
    let stage = [
        manifest.bytes_to_stage,
        started.map_or(0, |s| s.stage.1),
        manifest.bytes_to_download,
        started.map_or(0, |s| s.download.1),
    ]
    .into_iter()
    .find(|&b| b > 0);
    if let (Some(stage), Some(bytes)) = (stage, on_disk)
        && matches!(
            status,
            Status::Downloading | Status::Queued | Status::Paused
        )
    {
        let share = u128::from(total) * u128::from(bytes.min(stage)) / u128::from(stage);
        done = done.max(u64::try_from(share).unwrap_or(total));
    }
    Now {
        status,
        done: done.min(total),
        total,
    }
}

impl Log {
    /// Reads the lines written to `file` since the last look.
    fn follow(&mut self, file: &Path, wall: SystemTime) {
        let Ok(meta) = std::fs::metadata(file) else {
            *self = Self::default();
            return;
        };
        self.fresh = meta
            .modified()
            .is_ok_and(|m| wall.duration_since(m).unwrap_or_default() <= QUIET);
        let identity = (meta.dev(), meta.ino());
        let len = meta.len();
        if !meta.is_file() {
            *self = Self::default();
            return;
        }
        // A new log, or this one cut: read again from near its end.
        let again = self.file != Some(identity) || len < self.offset;
        if again {
            self.file = Some(identity);
            self.offset = len.saturating_sub(MAX_BACK);
            self.apps.clear();
        }
        if len == self.offset {
            return;
        }
        let Some(bytes) = tail(file, self.offset, len) else {
            return;
        };
        // Only whole lines; the first one cut when the reading starts in the middle of the log.
        let Some(end) = bytes.iter().rposition(|&b| b == b'\n') else {
            if bytes.len() as u64 >= MAX_STEP {
                self.offset += bytes.len() as u64;
            }
            return;
        };
        let mut lines = &bytes[..end];
        if again && self.offset > 0 {
            lines = lines
                .iter()
                .position(|&b| b == b'\n')
                .map_or(&[][..], |n| &lines[n + 1..]);
        }
        for line in String::from_utf8_lossy(lines).lines() {
            self.line(line);
        }
        self.offset += end as u64 + 1;
    }

    /// One line: `[2026-12-06 20:57:39] AppID 4242420 state changed : …`.
    fn line(&mut self, line: &str) {
        let message = line.split_once("] ").map_or(line, |(_, m)| m);
        let Some(rest) = message.strip_prefix("AppID ") else {
            return;
        };
        let Some((appid, what)) = rest.split_once(' ') else {
            return;
        };
        let Ok(appid) = appid.parse::<u32>() else {
            return;
        };
        if !self.apps.contains_key(&appid) && self.apps.len() >= MAX_APPS {
            return;
        }
        let app = self.apps.entry(appid).or_default();
        if let Some(flags) = what.strip_prefix("state changed : ") {
            app.running = flags.contains("Update Running") && !flags.contains("Update Paused");
            if flags.trim_end().ends_with("(Suspended)") {
                app.suspended = true;
            } else if app.running || !flags.contains("Update") {
                app.suspended = false;
            }
        } else if let Some(bytes) = what.strip_prefix("update started : ") {
            app.started = started(bytes).or(app.started);
        } else if let Some(reason) = what.strip_prefix("update canceled : ") {
            app.running = false;
            app.suspended = reason.trim_end().ends_with("(Suspended)");
        } else if let Some(end) = what.strip_prefix("scheduler finished : ") {
            app.running = false;
            if end.starts_with("removed from schedule") {
                app.suspended = false;
            }
        }
    }
}

/// `download 0/54953473904, store 0/0, reuse 0/0, delta 0/0, stage 0/63077578235`
fn started(text: &str) -> Option<Started> {
    let pair = |key: &str| {
        let part = text
            .split(',')
            .map(str::trim)
            .find_map(|p| p.strip_prefix(key))?;
        let (done, total) = part.trim().split_once('/')?;
        Some((done.parse().ok()?, total.trim().parse().ok()?))
    };
    Some(Started {
        download: pair("download ")?,
        stage: pair("stage ")?,
    })
}

/// The bytes from `from` to `len` of `file`, `MAX_STEP` at most.
fn tail(file: &Path, from: u64, len: u64) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(file).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.take(len.saturating_sub(from).min(MAX_STEP))
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// The bytes the files under `folder` really take on the disk: the client writes its chunks
/// with gaps in files of their final size, so their length says nothing of what came. A
/// bounded walk, never through a link. With the entries looked at.
pub fn on_disk(folder: &Path) -> Option<(u64, usize)> {
    let meta = std::fs::symlink_metadata(folder).ok()?;
    if !meta.is_dir() {
        return None;
    }
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![(folder.to_owned(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return Some((total, seen));
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_file() {
                total = total.saturating_add(meta.blocks().saturating_mul(512));
            } else if meta.is_dir() && depth < MAX_DEPTH {
                stack.push((entry.path(), depth + 1));
            }
        }
    }
    Some((total, seen))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The content log of the reference laptop while a game of 55 GB downloads (issue #913),
    /// its app ids, paths and names made up: a first update cancelled, its shader cache, then
    /// the download that runs, with nothing per app for minutes but write gaps and rates.
    const LOG: &str = "\
[2026-12-06 20:56:12] AppID 4242420 update started : download 54953473904/54953473904, store 0/0, reuse 0/0, delta 0/0, stage 63077578235/63077578235
[2026-12-06 20:56:12] AppID 4242420 state changed : Update Required,Update Queued,Update Running,Update Started,
[2026-12-06 20:56:12] AppID 4242420 update canceled : Staged file validation failed (50 missing, 0 corrupt, 0 unreadable) (Missing update files)
[2026-12-06 20:56:12] AppID 4242420 App update changed : None
[2026-12-06 20:56:12] AppID 4242420 state changed : Update Required,Update Queued,Update Started, (Missing update files)
[2026-12-06 20:56:12] AppID 4242420 state changed : Update Required,Update Paused,Update Started,
[2026-12-06 20:56:12] AppID 4242420 scheduler finished : removed from schedule (result Missing update files, state 0x602)
[2026-12-06 20:56:54] AppID 4343430 state changed : Fully Installed,Update Queued,Update Running,
[2026-12-06 20:56:57] AppID 4343430 state changed : Fully Installed,
[2026-12-06 20:56:57] AppID 4343430 scheduler finished : removed from schedule (result No Error, state 0xc)
[2026-12-06 20:57:29] AppID 4242420 state changed : Update Required,Update Queued,Update Running,Update Started,
[2026-12-06 20:57:29] AppID 4242420 update started : download 0/547725552, store 0/0, reuse 0/0, delta 0/0, stage 0/591554168
[2026-12-06 20:57:37] AppID 4242420 state changed : Update Required,Update Queued,Update Started,
[2026-12-06 20:57:37] AppID 4242420 scheduler finished : staying in schedule (result No Error, state 0x40a)
[2026-12-06 20:57:37] AppID 4242420 state changed : Update Required,Update Queued,Update Running,Update Started,
[2026-12-06 20:57:37] AppID 4242420 App update changed : Running Update,Preallocating,
[2026-12-06 20:57:39] AppID 4242420 update started : download 0/54953473904, store 0/0, reuse 0/0, delta 0/0, stage 0/63077578235
[2026-12-06 20:57:39] AppID 4242420 App update changed : Running Update,Downloading,Staging,
[2026-12-06 20:58:42] Current download rate: 622.258 Mbps
[2026-12-06 21:02:36] Detected write gap 67 MB in file \"Data.d12\"
[2026-12-06 21:02:47] Current download rate: 36.659 Mbps
";

    fn log_of(text: &str) -> Log {
        let mut log = Log::default();
        for line in text.lines() {
            log.line(line);
        }
        log
    }

    #[test]
    fn the_last_lines_of_an_app_say_its_download_runs() {
        let log = log_of(LOG);
        let app = log.apps[&4242420];
        assert!(app.running, "running since 20:57:37");
        assert_eq!(
            app.started,
            Some(Started {
                download: (0, 54_953_473_904),
                stage: (0, 63_077_578_235),
            })
        );
        assert!(!log.apps[&4343430].running, "its check is over");
        let paused = log_of(&format!(
            "{LOG}[2026-12-06 21:05:00] AppID 4242420 state changed : Update Required,Update Paused,Update Started,\n"
        ));
        assert!(!paused.apps[&4242420].running);
        let over = log_of(&format!(
            "{LOG}[2026-12-06 21:40:00] AppID 4242420 scheduler finished : removed from schedule (result No Error, state 0x4) \n"
        ));
        assert!(!over.apps[&4242420].running);
        assert_eq!(started("download 1/2, stage x/3"), None);
    }

    /// The reference laptop's content log when the player pressed « Pause » in Steam (the app
    /// id made up): the manifest says 1026, waiting, but the download is suspended until
    /// « Resume ». A suspension Steam lifts at once (its shader cache first) is not a pause.
    #[test]
    fn a_download_suspended_in_steam_is_paused_until_it_runs_again() {
        const PAUSED: &str = "\
[2026-12-06 23:55:45] AppID 4242420 state changed : Update Required,Update Queued,Update Running,Update Started,
[2026-12-06 23:55:46] AppID 4242420 App update changed : Running Update,Downloading,Staging,
[2026-12-06 23:56:30] AppID 4242420 update canceled : Disabled (Suspended)
[2026-12-06 23:56:30] AppID 4242420 App update changed : Running Update,Downloading,Staging,Stopping,
[2026-12-06 23:56:30] AppID 4242420 App update changed : None
[2026-12-06 23:56:30] AppID 4242420 state changed : Update Required,Update Queued,Update Started, (Suspended)
[2026-12-06 23:56:30] AppID 4242420 scheduler finished : staying in schedule (result Suspended, state 0x40a)
";
        let log = log_of(PAUSED);
        let app = log.apps[&4242420];
        assert!(app.suspended && !app.running);
        let waiting = manifest(1026, 0, 0);
        let now = now_of(&waiting, app.running, app.started, Some(1 << 20));
        assert_eq!(now.status, Status::Queued, "the manifest alone");
        let now = held(now, app.running, app.suspended);
        assert_eq!(now.status, Status::Paused);
        assert!(now.done > 0, "its bytes stay: {now:?}");
        // « Resume »: the update runs again.
        let resumed = log_of(&format!(
            "{PAUSED}[2026-12-06 23:58:00] AppID 4242420 state changed : Update Required,Update Queued,Update Running,Update Started,\n"
        ));
        let app = resumed.apps[&4242420];
        assert!(!app.suspended && app.running);
        // Suspended for its shader cache, running the same second: never paused.
        let shaders = log_of(
            "[2026-12-06 13:29:48] AppID 4242420 update canceled : Shader Priority (Suspended)\n\
             [2026-12-06 13:29:48] AppID 4242420 state changed : Update Required,Update Queued,Update Started, (Suspended)\n\
             [2026-12-06 13:29:48] AppID 4242420 scheduler finished : staying in schedule (result Suspended, state 0x40a)\n\
             [2026-12-06 13:29:48] AppID 4242420 state changed : Update Required,Update Queued,Update Running,Update Started,\n",
        );
        assert!(!shaders.apps[&4242420].suspended);
        // Taken out of the schedule (cancelled): no longer paused.
        let gone = log_of(&format!(
            "{PAUSED}[2026-12-06 23:59:00] AppID 4242420 scheduler finished : removed from schedule (result No Error, state 0x2)\n"
        ));
        assert!(!gone.apps[&4242420].suspended);
        // Running, or not waiting: untouched.
        let running = now_of(&manifest(1026, 0, 0), true, None, None);
        assert_eq!(held(running, true, true).status, Status::Downloading);
        let installed = now_of(&manifest(4, 0, 0), false, None, None);
        assert_eq!(held(installed, false, true).status, Status::Installed);
    }

    fn manifest(state: u32, downloaded: u64, staged: u64) -> Manifest {
        Manifest {
            appid: 4242420,
            name: "Made Up".into(),
            installdir: "Made Up".into(),
            library: PathBuf::from("/nowhere"),
            state,
            size_on_disk: 0,
            bytes_to_download: 54_953_473_904,
            bytes_downloaded: downloaded,
            bytes_to_stage: 63_077_578_235,
            bytes_staged: staged,
            last_played: 0,
        }
    }

    /// The manifest of the reference laptop six minutes in: 1026, nothing downloaded. The log
    /// says the update runs, the folder holds 25 GB of the 63 GB staged.
    #[test]
    fn a_running_download_is_told_by_the_log_and_its_folder() {
        let behind = manifest(1026, 0, 0);
        assert_eq!(behind.status(), Status::Queued);
        let now = now_of(&behind, true, None, Some(25_318_133_760));
        assert_eq!(now.status, Status::Downloading);
        assert_eq!(now.total, 54_953_473_904 + 63_077_578_235);
        let share = now.done as f64 / now.total as f64;
        assert!((share - 25_318_133_760.0 / 63_077_578_235.0).abs() < 1e-6);
        // Nothing from the log or the disk: the manifest alone, as before.
        let alone = now_of(&behind, false, None, None);
        assert_eq!((alone.status, alone.done), (Status::Queued, 0));
        // The manifest ahead of the folder (files committed): its own bytes stay.
        let ahead = now_of(
            &manifest(1026 | 256, 50_000_000_000, 0),
            true,
            None,
            Some(1),
        );
        assert_eq!(ahead.done, 50_000_000_000);
        // A manifest without bytes yet: the totals of `update started`.
        let mut bare = manifest(1026, 0, 0);
        (bare.bytes_to_download, bare.bytes_to_stage) = (0, 0);
        let started = Started {
            download: (0, 100),
            stage: (0, 200),
        };
        let now = now_of(&bare, true, Some(started), Some(50));
        assert_eq!((now.done, now.total), (75, 300));
        // Validating: the folder is not its progress.
        let checked = now_of(&manifest(131_072, 0, 0), true, None, Some(1 << 30));
        assert_eq!((checked.status, checked.done), (Status::Validating, 0));
    }

    #[test]
    fn a_folder_is_measured_by_what_it_holds() {
        let dir = std::env::temp_dir().join(format!("games-live-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/written"), vec![7u8; 1 << 20]).unwrap();
        // A file of 1 GiB with nothing written: a gap, no block.
        std::fs::File::create(dir.join("gap"))
            .unwrap()
            .set_len(1 << 30)
            .unwrap();
        let (bytes, entries) = on_disk(&dir).unwrap();
        assert!((1 << 20..1 << 22).contains(&bytes), "{bytes}");
        assert_eq!(entries, 3);
        assert_eq!(on_disk(&dir.join("none")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_log_is_followed_from_where_it_was_read() {
        let dir = std::env::temp_dir().join(format!("games-live-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("content_log.txt");
        std::fs::write(&file, LOG).unwrap();
        let mut log = Log::default();
        let now = SystemTime::now();
        log.follow(&file, now);
        assert!(log.fresh && log.apps[&4242420].running);
        assert_eq!(log.offset, LOG.len() as u64);
        // A line half written waits for its end.
        use std::io::Write;
        let mut append = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        append
            .write_all(b"[2026-12-06 21:05:00] AppID 4242420 state changed : Update Paused")
            .unwrap();
        log.follow(&file, now);
        assert!(log.apps[&4242420].running);
        append.write_all(b",\n").unwrap();
        log.follow(&file, now);
        assert!(!log.apps[&4242420].running);
        // Not written for an hour: it says nothing of now.
        log.follow(&file, now + Duration::from_secs(3600));
        assert!(!log.fresh);
        // A new log (the client started again): read from its start.
        std::fs::remove_file(&file).unwrap();
        std::fs::write(
            &file,
            "[2026-12-06 22:00:00] AppID 4343430 state changed : Update Running,\n",
        )
        .unwrap();
        log.follow(&file, now);
        assert!(!log.apps.contains_key(&4242420) && log.apps[&4343430].running);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The reference laptop's whole download of issue #913, its lines replayed as Steam wrote
    /// them (the app id made up): from `update started` at 20:57:39 to `Fully Installed` at
    /// 21:13:32, a rate line a minute. The folder fills by what each rate line says came; the
    /// manifest stays where it was seen, 1026 with nothing downloaded. At every minute the
    /// download reads as running and its bytes move: the interface's stall test (no byte for
    /// 3 minutes) never fires, and the rates add up to the bytes Steam says it downloaded.
    #[test]
    fn the_laptops_download_replayed_runs_and_moves_every_minute() {
        const START: &str = "\
[2026-12-06 20:57:37] AppID 4242420 state changed : Update Required,Update Queued,Update Running,Update Started,
[2026-12-06 20:57:37] AppID 4242420 App update changed : Running Update,Preallocating,
[2026-12-06 20:57:37] AppID 4242420 preallocated 0 files (0 MB)
[2026-12-06 20:57:39] AppID 4242420 update started : download 0/54953473904, store 0/0, reuse 0/0, delta 0/0, stage 0/63077578235
[2026-12-06 20:57:39] AppID 4242420 App update changed : Running Update,Downloading,Staging,
[2026-12-06 20:57:41] Increasing target number of download connections to 9 (rate was 0.000, now 470.898)
";
        // Seconds after 20:57:39 and the rate Steam wrote, in Mbps.
        const RATES: [(u64, f64); 15] = [
            (63, 622.258),
            (124, 648.906),
            (185, 583.931),
            (246, 417.972),
            (308, 36.659),
            (369, 606.905),
            (430, 206.204),
            (491, 598.743),
            (552, 93.809),
            (613, 619.821),
            (674, 647.804),
            (735, 509.727),
            (796, 576.120),
            (858, 559.736),
            (919, 573.053),
        ];
        const END: &str = "\
[2026-12-06 21:13:32] AppID 4242420 App update changed : Running Update,Committing,
[2026-12-06 21:13:32] AppID 4242420 state changed : Fully Installed,Update Queued,Update Running,
[2026-12-06 21:13:32] AppID 4242420 App update changed : None
[2026-12-06 21:13:32] AppID 4242420 state changed : Fully Installed,Update Queued,
[2026-12-06 21:13:32] AppID 4242420 state changed : Fully Installed,
[2026-12-06 21:13:32] AppID 4242420 scheduler finished : removed from schedule (result No Error, state 0xc)
";
        let dir = std::env::temp_dir().join(format!("games-live-replay-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("content_log.txt");
        std::fs::write(&file, LOG).unwrap();
        let mut log = Log::default();
        let wall = SystemTime::now();
        log.follow(&file, wall);
        let append = |text: &str| {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .open(&file)
                .unwrap()
                .write_all(text.as_bytes())
                .unwrap();
        };
        append(START);
        let behind = manifest(1026, 0, 0);
        let (download, stage) = (54_953_473_904f64, 63_077_578_235f64);
        let (mut came, mut since, mut last, mut moved) = (0f64, 0u64, 0u64, 0u64);
        for (at, rate) in RATES {
            let h = (20 * 60 + 57) * 60 + 39 + at;
            append(&format!(
                "[2026-12-06 {:02}:{:02}:{:02}] Current download rate: {rate:.3} Mbps\n",
                h / 3600,
                h / 60 % 60,
                h % 60
            ));
            came += rate * 1e6 / 8.0 * (at - since) as f64;
            since = at;
            log.follow(&file, wall);
            let app = log.apps[&4242420];
            assert!(log.fresh && app.running, "{at} s: running");
            let staged = (came * stage / download) as u64;
            let now = now_of(&behind, true, app.started, Some(staged));
            assert_eq!(now.status, Status::Downloading, "{at} s");
            assert!(now.done > last, "{at} s: {now:?} after {last}");
            assert!(at - moved < 180, "the stall test would fire at {at} s");
            last = now.done;
            moved = at;
        }
        // The rates add up to what Steam downloaded (the first seconds slower): within 2 %.
        assert!((came / download - 1.0).abs() < 0.02, "{came} of {download}");
        assert!(last as f64 / behind.progress().unwrap().1 as f64 > 0.97);
        // Done: no longer running, the manifest installed.
        append(END);
        log.follow(&file, wall);
        assert!(!log.apps[&4242420].running);
        let done = now_of(&manifest(4, 0, 0), false, log.apps[&4242420].started, None);
        assert_eq!(done.status, Status::Installed);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The real case of issue #913 through the Steam source: a manifest that says 1026 and
    /// nothing downloaded, a content log that says the update runs, a download folder that
    /// fills. The game downloads, its bytes move as the folder fills: not stuck.
    #[test]
    fn a_download_behind_its_manifest_runs_and_moves() {
        use crate::source::steam::{SteamSource, id};
        use crate::source::{Places, Source};
        let dir = std::env::temp_dir().join(format!("games-live-source-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (home, bin) = (dir.join("home"), dir.join("bin"));
        let root = home.join(".local/share/Steam");
        let write = |path: &Path, bytes: &[u8]| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        };
        write(
            &root.join("steamapps/appmanifest_4242420.acf"),
            b"\"AppState\" { \"appid\" \"4242420\" \"name\" \"Made Up\" \
              \"installdir\" \"Made Up\" \"StateFlags\" \"1026\" \
              \"BytesToDownload\" \"54953473904\" \"BytesDownloaded\" \"0\" \
              \"BytesToStage\" \"4194304\" \"BytesStaged\" \"0\" }",
        );
        write(&root.join("logs/content_log.txt"), LOG.as_bytes());
        let folder = root.join("steamapps/downloading/4242420");
        write(&folder.join("Data.d00"), &[7u8; 1 << 20]);
        write(&bin.join("steam"), b"");
        let source = SteamSource::find(&Places::at(&home, &dir, &bin)).unwrap();
        let game = id(4242420);
        let first = source.progress(&game).unwrap();
        assert_eq!(first.status, Status::Downloading, "the log says it runs");
        assert!(first.done > 0, "the folder holds bytes: {first:?}");
        write(&folder.join("Data.d01"), &[7u8; 1 << 20]);
        let then = source.progress(&game).unwrap();
        assert!(then.done > first.done, "{then:?} after {first:?}");
        assert_eq!(source.downloads(), [(game, then)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
