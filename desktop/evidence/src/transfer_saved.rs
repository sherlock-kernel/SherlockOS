//! The transfers left unfinished when Evidence closes (lot E-44), offered again at its next
//! start with « Reprendre » and « Abandonner ». In `$XDG_STATE_HOME/sherlockos/evidence-transfers`,
//! one block per transfer, blocks apart by an empty line:
//!
//! ```text
//! move keep-both file:///home/moi/Archives
//! file:///home/moi/a.txt
//! file:///home/moi/b
//! ```
//!
//! then for a copy cut in the middle of an item, `partial <address>`: the item it was writing,
//! put in the trash before the copy goes on. Addresses as `text/uri-list` writes them
//! (`transfer::uri`), so any name is kept. Bounded on reading; written atomically, the newest
//! state always last on the disk. Only the window started without a folder keeps the file, as
//! for its tabs (`session::enabled`). No iced here.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::transfer::{path_of, uri};
use crate::transfer_job::Taken;
use crate::transfer_queue::{Queue, State};

/// Longest file read.
const MAX_SIZE: u64 = 8 * 1024 * 1024;
/// Most transfers read back.
const MAX_JOBS: usize = 100;
const HEADER: &str = "# Evidence: transfers left unfinished, offered again at the next start.";

/// A transfer read back: what is left to carry, where, how, and the item cut in the middle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub sources: Vec<PathBuf>,
    pub dest: PathBuf,
    pub moving: bool,
    pub taken: Taken,
    pub partial: Option<PathBuf>,
}

/// The file under the desktop's state folder.
pub fn path(state_dir: &Path) -> PathBuf {
    state_dir.join("evidence-transfers")
}

fn taken_word(taken: Taken) -> &'static str {
    match taken {
        Taken::Replace => "replace",
        Taken::KeepBoth => "keep-both",
        Taken::Skip => "skip",
    }
}

fn taken_of(word: &str) -> Option<Taken> {
    match word {
        "replace" => Some(Taken::Replace),
        "keep-both" => Some(Taken::KeepBoth),
        "skip" => Some(Taken::Skip),
        _ => None,
    }
}

/// What the file should hold for `queue`: the transfers waiting, under way (what is left of
/// it) and left from last time; `None` when there is none, and the file goes.
pub fn to_text(queue: &Queue) -> Option<String> {
    let mut text = String::from(HEADER);
    text.push('\n');
    let mut any = false;
    for job in &queue.jobs {
        if !matches!(
            job.state,
            State::Waiting | State::Running | State::Interrupted
        ) {
            continue;
        }
        let running = job.state == State::Running;
        let left = job.left(running);
        if left.is_empty() {
            continue;
        }
        any = true;
        text.push('\n');
        let verb = if job.moving { "move" } else { "copy" };
        text.push_str(&format!(
            "{verb} {} {}\n",
            taken_word(job.taken),
            uri(&job.dest)
        ));
        let partial = match running {
            true => job.progress.current(),
            false => job.partial.clone(),
        };
        if let Some(partial) = partial.filter(|_| !job.moving) {
            text.push_str(&format!("partial {}\n", uri(&partial)));
        }
        for source in left {
            text.push_str(&uri(source));
            text.push('\n');
        }
    }
    any.then_some(text)
}

/// The transfers `text` holds; lines that cannot be read are left out, a block without its
/// head or its items too.
pub fn from_text(text: &str) -> Vec<Saved> {
    let mut out = Vec::new();
    let mut current: Option<Saved> = None;
    let close = |current: &mut Option<Saved>, out: &mut Vec<Saved>| {
        if let Some(saved) = current.take().filter(|s| !s.sources.is_empty()) {
            out.push(saved);
        }
    };
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with('#') {
            continue;
        }
        if line.is_empty() {
            close(&mut current, &mut out);
            continue;
        }
        match current.as_mut() {
            None => {
                let mut words = line.splitn(3, ' ');
                let moving = match words.next() {
                    Some("move") => true,
                    Some("copy") => false,
                    _ => continue,
                };
                let Some(taken) = words.next().and_then(taken_of) else {
                    continue;
                };
                let Some(dest) = words.next().and_then(path_of) else {
                    continue;
                };
                current = Some(Saved {
                    sources: Vec::new(),
                    dest,
                    moving,
                    taken,
                    partial: None,
                });
            }
            Some(saved) => {
                if let Some(address) = line.strip_prefix("partial ") {
                    saved.partial = path_of(address).filter(|p| p.parent() == Some(&saved.dest));
                } else if let Some(source) = path_of(line) {
                    saved.sources.push(source);
                }
            }
        }
    }
    close(&mut current, &mut out);
    out.truncate(MAX_JOBS);
    out
}

/// What the file holds; nothing when it cannot be read.
pub fn read(path: &Path) -> Vec<Saved> {
    mime_apps::file::read_bounded(path, MAX_SIZE)
        .map(|text| from_text(&text))
        .unwrap_or_default()
}

/// The number of the last write done, file by file: an older one coming late is not written.
static WRITTEN: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());

/// Writes `text` atomically, or removes the file when there is nothing to keep. `number`
/// orders the writes: one older than the last written is dropped, as the newer state is on the
/// disk already.
pub fn write(path: &Path, text: Option<&str>, number: u64) -> io::Result<()> {
    let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    match written.iter_mut().find(|(file, _)| file == path) {
        Some((_, last)) if number < *last => return Ok(()),
        Some((_, last)) => *last = number,
        None => written.push((path.to_path_buf(), number)),
    }
    match text {
        Some(text) => mime_apps::file::write_atomically(path, text),
        None => match std::fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    /// Lot E-44: what is left of each transfer not over, any name kept; read back as written,
    /// what cannot be read left out; the newest write last on the disk, no file when nothing
    /// is left.
    #[test]
    fn the_transfers_left_are_kept_and_read_back() {
        let mut queue = Queue::default();
        let odd = PathBuf::from("/home/moi/rapport\n100 % «\u{a0}final\u{a0}».pdf");
        let photos = PathBuf::from("/run/user/1000/gvfs/sftp:host=nas/srv/photos");
        let running = queue.push(
            vec![PathBuf::from("/home/moi/a"), PathBuf::from("/home/moi/b")],
            photos.clone(),
            false,
            Taken::KeepBoth,
        );
        let waiting = queue.push(
            vec![odd.clone()],
            PathBuf::from("/home/moi/Archives"),
            true,
            Taken::Replace,
        );
        let done = queue.push(
            vec![PathBuf::from("/x")],
            PathBuf::from("/y"),
            false,
            Taken::Skip,
        );
        let job = queue.start_next().expect("the first");
        assert_eq!(job.id, running);
        queue.get_mut(done).expect("there").state = State::Done;
        // The first item copied, the second being written.
        job.progress.item_done_for_tests();
        job.progress.writing_for_tests(Some(&photos.join("b")));
        let text = to_text(&queue).expect("something left");
        let saved = from_text(&text);
        assert_eq!(
            saved,
            [
                Saved {
                    sources: vec![PathBuf::from("/home/moi/b")],
                    dest: photos.clone(),
                    moving: false,
                    taken: Taken::KeepBoth,
                    partial: Some(photos.join("b")),
                },
                Saved {
                    sources: vec![odd],
                    dest: PathBuf::from("/home/moi/Archives"),
                    moving: true,
                    taken: Taken::Replace,
                    partial: None,
                },
            ]
        );
        assert!(queue.get(waiting).is_some());
        // Lines that cannot be read: left out; a partial item outside its folder too.
        let odd_text = "move nowhere file:///a\nfile:///b\n\ncopy skip http://x/\nfile:///c\n\n\
                        copy skip file:///d\npartial file:///etc/passwd\nfile:///e/../f\nfile:///g\n";
        assert_eq!(
            from_text(odd_text),
            [Saved {
                sources: vec![PathBuf::from("/g")],
                dest: PathBuf::from("/d"),
                moving: false,
                taken: Taken::Skip,
                partial: None,
            }]
        );
        // Nothing left: no text, and the file goes.
        let mut empty = Queue::default();
        let gone = empty.push(
            vec![PathBuf::from("/x")],
            PathBuf::from("/y"),
            false,
            Taken::Skip,
        );
        empty.get_mut(gone).expect("there").state = State::Stopped;
        assert_eq!(to_text(&empty), None);

        let tmp = TempDir::new("transfers-file");
        let file = path(&tmp.path().join("state"));
        write(&file, Some(&text), 10).expect("written");
        assert_eq!(read(&file), saved);
        // An older write coming late changes nothing.
        write(&file, None, 9).expect("dropped");
        assert_eq!(read(&file), saved);
        write(&file, None, 11).expect("removed");
        assert!(!file.exists());
        assert!(read(&file).is_empty());
    }
}
