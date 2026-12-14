//! What « Propriétés » shows of an item and the permissions it changes (lot E-29): its owner,
//! its dates, the size of a folder counted off the interface thread, and who may read, write
//! and run it, as Files and the Finder show them (no octal). No iced here.

use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

/// Who a permission is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Owner,
    Group,
    Others,
}

impl Who {
    pub const ALL: [Who; 3] = [Who::Owner, Who::Group, Who::Others];

    /// How far the bits of `Who` are shifted in a mode.
    fn shift(self) -> u32 {
        match self {
            Who::Owner => 6,
            Who::Group => 3,
            Who::Others => 0,
        }
    }
}

/// What someone may do, as Files says it: a folder's « read » includes going in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    None,
    Read,
    ReadWrite,
}

impl Access {
    pub const ALL: [Access; 3] = [Access::None, Access::Read, Access::ReadWrite];
}

/// An item's description.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_link: bool,
    /// Where a link points.
    pub target: Option<PathBuf>,
    /// The size of a file; a folder's comes later (`folder_size`).
    pub size: u64,
    pub mode: u32,
    pub uid: u32,
    pub owner: String,
    pub group: String,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub created: Option<SystemTime>,
    /// The user may change its permissions: it is theirs.
    pub mine: bool,
}

/// Reads `path`'s description. A link is described by what it points to, its target noted.
pub fn read(path: &Path) -> std::io::Result<Info> {
    let link = std::fs::symlink_metadata(path)?;
    let is_link = link.file_type().is_symlink();
    let meta = if is_link {
        std::fs::metadata(path).unwrap_or(link)
    } else {
        link
    };
    let me = current_uid();
    Ok(Info {
        path: path.to_path_buf(),
        is_dir: meta.is_dir(),
        is_link,
        target: is_link.then(|| std::fs::read_link(path).ok()).flatten(),
        size: meta.len(),
        mode: meta.permissions().mode() & 0o7777,
        uid: meta.uid(),
        owner: name_of("/etc/passwd", meta.uid()),
        group: name_of("/etc/group", meta.gid()),
        modified: meta.modified().ok(),
        accessed: meta.accessed().ok(),
        created: meta.created().ok(),
        mine: me == Some(meta.uid()) || me == Some(0),
    })
}

/// The user's uid, from `/proc/self`.
fn current_uid() -> Option<u32> {
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// The name of `id` in `/etc/passwd` or `/etc/group`, else the number.
fn name_of(file: &str, id: u32) -> String {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let mut fields = line.split(':');
                let name = fields.next()?;
                let number = fields.nth(1)?;
                (number.parse() == Ok(id)).then(|| name.to_owned())
            })
        })
        .unwrap_or_else(|| id.to_string())
}

/// What `who` may do under `mode`.
pub fn access(mode: u32, who: Who) -> Access {
    let bits = (mode >> who.shift()) & 0o7;
    // Writing without reading (`-w-`) is shown as nothing: it is not one of the choices.
    match (bits & 0o4 != 0, bits & 0o2 != 0) {
        (true, true) => Access::ReadWrite,
        (true, false) => Access::Read,
        (false, _) => Access::None,
    }
}

/// `mode` with `who` given `access`. A folder's read goes with entering it; a file keeps its
/// execute bit, unless nothing is allowed.
pub fn with_access(mode: u32, who: Who, access: Access, is_dir: bool) -> u32 {
    let shift = who.shift();
    let exec = (mode >> shift) & 0o1;
    let bits = match (access, is_dir) {
        (Access::None, _) => 0,
        (Access::Read, true) => 0o5,
        (Access::ReadWrite, true) => 0o7,
        (Access::Read, false) => 0o4 | exec,
        (Access::ReadWrite, false) => 0o6 | exec,
    };
    (mode & !(0o7 << shift)) | (bits << shift)
}

/// Whether a file may be run as a program: by its owner.
pub fn executable(mode: u32) -> bool {
    mode & 0o100 != 0
}

/// `mode` made executable or not, for whoever may read it (as `chmod +x` with a usual umask).
pub fn with_executable(mode: u32, on: bool) -> u32 {
    if on {
        mode | ((mode & 0o444) >> 2)
    } else {
        mode & !0o111
    }
}

/// Gives `path` its new `mode` (a link: its target, as chmod does).
pub fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// The size and the items of a folder, links not followed, other disks left out; stops early
/// when `stop` is set. Read errors are skipped.
pub fn folder_size(path: &Path, stop: &Arc<AtomicBool>) -> (u64, usize) {
    let dev = std::fs::symlink_metadata(path).map(|m| m.dev()).ok();
    let mut stack = vec![path.to_path_buf()];
    let (mut bytes, mut items) = (0u64, 0usize);
    while let Some(dir) = stack.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.filter_map(Result::ok) {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            items += 1;
            if meta.is_dir() {
                if Some(meta.dev()) == dev {
                    stack.push(entry.path());
                }
            } else {
                bytes += meta.len();
            }
        }
    }
    (bytes, items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use std::fs;

    #[test]
    fn access_reads_and_changes_like_files_says_it() {
        assert_eq!(access(0o644, Who::Owner), Access::ReadWrite);
        assert_eq!(access(0o644, Who::Group), Access::Read);
        assert_eq!(access(0o640, Who::Others), Access::None);
        // A file keeps its execute bit; a folder's read goes with entering it.
        assert_eq!(
            with_access(0o755, Who::Group, Access::ReadWrite, false),
            0o775
        );
        assert_eq!(with_access(0o755, Who::Others, Access::None, false), 0o750);
        assert_eq!(with_access(0o700, Who::Others, Access::Read, true), 0o705);
        assert_eq!(with_access(0o644, Who::Group, Access::None, false), 0o604);
        assert!(!executable(0o644));
        assert_eq!(with_executable(0o640, true), 0o750);
        assert_eq!(with_executable(0o755, false), 0o644);
    }

    #[test]
    fn an_item_is_described_and_its_permissions_changed() {
        let tmp = TempDir::new("properties");
        let file = tmp.path().join("run.sh");
        fs::write(&file, "#!/bin/sh\n").expect("write");
        set_mode(&file, 0o644).expect("chmod");
        let info = read(&file).expect("read");
        assert!(info.mine && !info.is_dir && info.size == 10);
        assert_eq!(info.mode, 0o644);
        assert!(!info.owner.is_empty());
        set_mode(&file, with_executable(info.mode, true)).expect("chmod");
        assert_eq!(read(&file).expect("read").mode, 0o755);

        fs::create_dir(tmp.path().join("d")).expect("folder");
        fs::write(tmp.path().join("d/a"), "12345").expect("write");
        let (bytes, items) = folder_size(tmp.path(), &Arc::new(AtomicBool::new(false)));
        assert_eq!((bytes, items), (15, 3));
    }
}
