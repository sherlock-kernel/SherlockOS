//! iCloud Photos mounted with FUSE, read only (lot IC-09, ADR 0077): the kernel's requests
//! turned into the calls of `photos::Library`. Mounted `ro` beside iCloud Drive, the user's only
//! (`default_permissions`, 0500 folders, 0400 files), without devices nor set-user-ID: whatever
//! writes is refused with `EROFS` before it reaches the service.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use fuser::{
    Errno, FileAttr, FileHandle, FileType, FopenFlags, Generation, INodeNo, OpenAccMode, OpenFlags,
    ReplyAttr, ReplyData, ReplyDirectory, ReplyEmpty, ReplyEntry, ReplyOpen, ReplyStatfs,
    ReplyXattr, Request,
};

use super::{LIBRARY, Library, ROOT};
use crate::drive::{Attr, Failure, STATE};
use crate::fuse::{Mounted, TTL, mount_fs, time};

/// The file system served.
pub struct PhotosFs {
    library: Arc<Library>,
    uid: u32,
    gid: u32,
}

fn errno(failure: Failure) -> Errno {
    Errno::from_i32(failure.errno())
}

fn erofs() -> Errno {
    Errno::from_i32(libc::EROFS)
}

/// Answers an attribute's `value` as the kernel asks: its size when `size` is 0.
fn xattr(value: &[u8], size: u32, reply: ReplyXattr) {
    if size == 0 {
        reply.size(u32::try_from(value.len()).unwrap_or(0));
    } else if value.len() > size as usize {
        reply.error(Errno::ERANGE);
    } else {
        reply.data(value);
    }
}

impl PhotosFs {
    pub fn new(library: Arc<Library>) -> Self {
        // SAFETY: getuid and getgid cannot fail.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        Self { library, uid, gid }
    }

    fn attr(&self, attr: &Attr) -> FileAttr {
        let modified = time(attr.modified);
        FileAttr {
            ino: INodeNo(attr.ino),
            size: attr.size,
            // A photo in iCloud only takes no room here.
            blocks: if attr.present {
                attr.size.div_ceil(512)
            } else {
                0
            },
            atime: modified,
            mtime: modified,
            ctime: modified,
            crtime: modified,
            kind: if attr.folder {
                FileType::Directory
            } else {
                FileType::RegularFile
            },
            perm: if attr.folder { 0o500 } else { 0o400 },
            nlink: if attr.folder { 2 } else { 1 },
            uid: self.uid,
            gid: self.gid,
            rdev: 0,
            blksize: 4096,
            flags: 0,
        }
    }
}

impl fuser::Filesystem for PhotosFs {
    fn lookup(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
        let Some(name) = name.to_str() else {
            reply.error(Errno::from_i32(libc::ENOENT));
            return;
        };
        match self.library.lookup(parent.0, name) {
            Ok(attr) => reply.entry(&TTL, &self.attr(&attr), Generation(0)),
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn getattr(&self, _req: &Request, ino: INodeNo, _fh: Option<FileHandle>, reply: ReplyAttr) {
        match self.library.attr(ino.0) {
            Ok(attr) => reply.attr(&TTL, &self.attr(&attr)),
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn setattr(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _mode: Option<u32>,
        _uid: Option<u32>,
        _gid: Option<u32>,
        _size: Option<u64>,
        _atime: Option<fuser::TimeOrNow>,
        _mtime: Option<fuser::TimeOrNow>,
        _ctime: Option<SystemTime>,
        _fh: Option<FileHandle>,
        _crtime: Option<SystemTime>,
        _chgtime: Option<SystemTime>,
        _bkuptime: Option<SystemTime>,
        _flags: Option<fuser::BsdFileFlags>,
        _kill_suid_gid: bool,
        reply: ReplyAttr,
    ) {
        reply.error(erofs());
    }

    fn open(
        &self,
        _req: &Request,
        ino: INodeNo,
        flags: OpenFlags,
        _kill_suid_gid: bool,
        reply: ReplyOpen,
    ) {
        let write = flags.acc_mode() != OpenAccMode::O_RDONLY;
        match self.library.open(ino.0, write) {
            Ok(handle) => reply.opened(FileHandle(handle), FopenFlags::empty()),
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn read(
        &self,
        _req: &Request,
        _ino: INodeNo,
        fh: FileHandle,
        offset: u64,
        size: u32,
        _flags: OpenFlags,
        _lock_owner: Option<fuser::LockOwner>,
        reply: ReplyData,
    ) {
        match self.library.read(fh.0, offset, size) {
            Ok(data) => reply.data(&data),
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn release(
        &self,
        _req: &Request,
        _ino: INodeNo,
        fh: FileHandle,
        _flags: OpenFlags,
        _lock_owner: Option<fuser::LockOwner>,
        _flush: bool,
        reply: ReplyEmpty,
    ) {
        self.library.release(fh.0);
        reply.ok();
    }

    fn readdir(
        &self,
        _req: &Request,
        ino: INodeNo,
        _fh: FileHandle,
        offset: u64,
        mut reply: ReplyDirectory,
    ) {
        let entries = match self.library.list(ino.0) {
            Ok(entries) => entries,
            Err(failure) => {
                reply.error(errno(failure));
                return;
            }
        };
        let parent = if ino.0 == ROOT {
            ROOT
        } else {
            self.library.parent(ino.0)
        };
        let all = [
            (ino.0, ".".to_owned(), true),
            (parent, "..".to_owned(), true),
        ]
        .into_iter()
        .chain(entries.into_iter().map(|e| (e.ino, e.name, e.folder)));
        for (at, (ino, name, folder)) in all.enumerate().skip(usize::try_from(offset).unwrap_or(0))
        {
            let kind = if folder {
                FileType::Directory
            } else {
                FileType::RegularFile
            };
            if reply.add(INodeNo(ino), at as u64 + 1, kind, name) {
                break;
            }
        }
        reply.ok();
    }

    fn statfs(&self, _req: &Request, _ino: INodeNo, reply: ReplyStatfs) {
        let (blocks, free, size) = self.library.store().disk();
        reply.statfs(blocks, free, free, 0, 0, size, 255, size);
    }

    fn getxattr(&self, _req: &Request, ino: INodeNo, name: &OsStr, size: u32, reply: ReplyXattr) {
        let Some(name) = name.to_str() else {
            reply.error(Errno::from_i32(libc::ENODATA));
            return;
        };
        if name == STATE {
            match self.library.state(ino.0) {
                Ok(state) => xattr(state.id().as_bytes(), size, reply),
                Err(failure) => reply.error(errno(failure)),
            }
        } else if name == LIBRARY && ino.0 == ROOT {
            xattr(self.library.state_of_library().id().as_bytes(), size, reply);
        } else {
            match self.library.rendering(ino.0, name) {
                Some(path) => xattr(path.as_bytes(), size, reply),
                None => reply.error(Errno::from_i32(libc::ENODATA)),
            }
        }
    }

    fn listxattr(&self, _req: &Request, ino: INodeNo, size: u32, reply: ReplyXattr) {
        let names: String = self
            .library
            .attributes(ino.0)
            .into_iter()
            .map(|n| format!("{n}\0"))
            .collect();
        xattr(names.as_bytes(), size, reply);
    }

    fn setxattr(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _name: &OsStr,
        _value: &[u8],
        _flags: i32,
        _position: u32,
        reply: ReplyEmpty,
    ) {
        reply.error(erofs());
    }

    fn removexattr(&self, _req: &Request, _ino: INodeNo, _name: &OsStr, reply: ReplyEmpty) {
        reply.error(erofs());
    }
}

/// Mounts `library` at `path`, read only, made if missing (0700).
pub fn mount(library: Arc<Library>, path: &Path) -> std::io::Result<Mounted> {
    mount_fs(|| PhotosFs::new(library.clone()), path, true)
}
