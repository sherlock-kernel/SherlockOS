//! iCloud Drive mounted with FUSE (lot IC-06, ADR 0077): the kernel's requests turned into the
//! calls of `drive::Drive`. `fuser` speaks the protocol without libfuse; `fusermount3` mounts,
//! and unmounts once the service is gone (`auto_unmount`). The mount is the user's only
//! (`default_permissions`, 0700 folders, 0600 files), without devices nor set-user-ID.
//!
//! Requests that wait for Apple (a download when a file is opened, a listing older than 30 s)
//! block one of the session's threads; the others go on.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fuser::{
    Config, Errno, FileAttr, FileHandle, FileType, FopenFlags, Generation, INodeNo, MountOption,
    OpenAccMode, OpenFlags, ReplyAttr, ReplyCreate, ReplyData, ReplyDirectory, ReplyEmpty,
    ReplyEntry, ReplyOpen, ReplyStatfs, ReplyWrite, ReplyXattr, Request,
};

use crate::drive::{Attr, Drive, Failure, STATE};

/// How long the kernel keeps names and attributes.
pub(crate) const TTL: Duration = Duration::from_secs(1);
/// The session's threads: a download blocks one.
const THREADS: usize = 4;

/// The file system served.
pub struct DriveFs {
    drive: Arc<Drive>,
    uid: u32,
    gid: u32,
}

fn errno(failure: Failure) -> Errno {
    Errno::from_i32(failure.errno())
}

pub(crate) fn time(seconds: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(u64::try_from(seconds).unwrap_or(0))
}

impl DriveFs {
    pub fn new(drive: Arc<Drive>) -> Self {
        // SAFETY: getuid and getgid cannot fail.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        Self { drive, uid, gid }
    }

    fn attr(&self, attr: &Attr) -> FileAttr {
        let modified = time(attr.modified);
        FileAttr {
            ino: INodeNo(attr.ino),
            size: attr.size,
            // A file in iCloud only takes no room here.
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
            perm: if attr.folder { 0o700 } else { 0o600 },
            nlink: if attr.folder { 2 } else { 1 },
            uid: self.uid,
            gid: self.gid,
            rdev: 0,
            blksize: 4096,
            flags: 0,
        }
    }

    fn entry(&self, result: crate::drive::Result<Attr>, reply: ReplyEntry) {
        match result {
            Ok(attr) => reply.entry(&TTL, &self.attr(&attr), Generation(0)),
            Err(failure) => reply.error(errno(failure)),
        }
    }
}

fn name(name: &OsStr) -> Result<&str, Errno> {
    name.to_str().ok_or(Errno::from_i32(libc::EINVAL))
}

impl fuser::Filesystem for DriveFs {
    fn lookup(&self, _req: &Request, parent: INodeNo, name_: &OsStr, reply: ReplyEntry) {
        match name(name_) {
            Ok(name) => self.entry(self.drive.lookup(parent.0, name), reply),
            Err(errno) => reply.error(errno),
        }
    }

    fn getattr(&self, _req: &Request, ino: INodeNo, _fh: Option<FileHandle>, reply: ReplyAttr) {
        match self.drive.attr(ino.0) {
            Ok(attr) => reply.attr(&TTL, &self.attr(&attr)),
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn setattr(
        &self,
        _req: &Request,
        ino: INodeNo,
        _mode: Option<u32>,
        _uid: Option<u32>,
        _gid: Option<u32>,
        size: Option<u64>,
        _atime: Option<fuser::TimeOrNow>,
        _mtime: Option<fuser::TimeOrNow>,
        _ctime: Option<SystemTime>,
        fh: Option<FileHandle>,
        _crtime: Option<SystemTime>,
        _chgtime: Option<SystemTime>,
        _bkuptime: Option<SystemTime>,
        _flags: Option<fuser::BsdFileFlags>,
        _kill_suid_gid: bool,
        reply: ReplyAttr,
    ) {
        // Modes, owners and dates are iCloud's: only the size changes here.
        let result = match size {
            Some(size) => self.drive.truncate(ino.0, fh.map(|h| h.0), size),
            None => self.drive.attr(ino.0),
        };
        match result {
            Ok(attr) => reply.attr(&TTL, &self.attr(&attr)),
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn mkdir(
        &self,
        _req: &Request,
        parent: INodeNo,
        name_: &OsStr,
        _mode: u32,
        _umask: u32,
        _owner: fuser::Owner,
        reply: ReplyEntry,
    ) {
        match name(name_) {
            Ok(name) => self.entry(self.drive.mkdir(parent.0, name), reply),
            Err(errno) => reply.error(errno),
        }
    }

    fn unlink(&self, _req: &Request, parent: INodeNo, name_: &OsStr, reply: ReplyEmpty) {
        match name(name_).map(|n| self.drive.remove(parent.0, n, false)) {
            Ok(Ok(())) => reply.ok(),
            Ok(Err(failure)) => reply.error(errno(failure)),
            Err(errno) => reply.error(errno),
        }
    }

    fn rmdir(&self, _req: &Request, parent: INodeNo, name_: &OsStr, reply: ReplyEmpty) {
        match name(name_).map(|n| self.drive.remove(parent.0, n, true)) {
            Ok(Ok(())) => reply.ok(),
            Ok(Err(failure)) => reply.error(errno(failure)),
            Err(errno) => reply.error(errno),
        }
    }

    fn rename(
        &self,
        _req: &Request,
        parent: INodeNo,
        name_: &OsStr,
        new_parent: INodeNo,
        new_name: &OsStr,
        flags: fuser::RenameFlags,
        _owner: Option<fuser::Owner>,
        reply: ReplyEmpty,
    ) {
        // `RENAME_EXCHANGE` and `RENAME_NOREPLACE` have no equivalent on iCloud.
        if !flags.is_empty() {
            reply.error(Errno::from_i32(libc::EINVAL));
            return;
        }
        let result = name(name_).and_then(|from| {
            let to = name(new_name)?;
            self.drive
                .rename(parent.0, from, new_parent.0, to)
                .map_err(errno)
        });
        match result {
            Ok(()) => reply.ok(),
            Err(errno) => reply.error(errno),
        }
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
        let truncate = flags.0 & libc::O_TRUNC != 0;
        match self.drive.open(ino.0, write, truncate) {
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
        match self.drive.read(fh.0, offset, size) {
            Ok(data) => reply.data(&data),
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn write(
        &self,
        _req: &Request,
        _ino: INodeNo,
        fh: FileHandle,
        offset: u64,
        data: &[u8],
        _write_flags: fuser::WriteFlags,
        _flags: OpenFlags,
        _lock_owner: Option<fuser::LockOwner>,
        reply: ReplyWrite,
    ) {
        match self.drive.write(fh.0, offset, data) {
            Ok(written) => reply.written(written),
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn flush(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _fh: FileHandle,
        _lock_owner: fuser::LockOwner,
        reply: ReplyEmpty,
    ) {
        reply.ok();
    }

    fn fsync(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _fh: FileHandle,
        _datasync: bool,
        reply: ReplyEmpty,
    ) {
        // The cache is written as the file is: it is sent once closed.
        reply.ok();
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
        self.drive.release(fh.0);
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
        let entries = match self.drive.list(ino.0) {
            Ok(entries) => entries,
            Err(failure) => {
                reply.error(errno(failure));
                return;
            }
        };
        let parent = self.drive.parent(ino.0).map_or(ino.0, |(p, _)| p);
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

    fn fsyncdir(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _fh: FileHandle,
        _datasync: bool,
        reply: ReplyEmpty,
    ) {
        reply.ok();
    }

    fn statfs(&self, _req: &Request, _ino: INodeNo, reply: ReplyStatfs) {
        // The cache's disk: what can be written before it is sent.
        let (blocks, free, size) = self.drive.store().disk();
        reply.statfs(blocks, free, free, 0, 0, size, 255, size);
    }

    fn getxattr(&self, _req: &Request, ino: INodeNo, name: &OsStr, size: u32, reply: ReplyXattr) {
        if name != STATE {
            reply.error(Errno::from_i32(libc::ENODATA));
            return;
        }
        match self.drive.state(ino.0) {
            Ok(state) => {
                let value = state.id().as_bytes();
                if size == 0 {
                    reply.size(u32::try_from(value.len()).unwrap_or(0));
                } else if value.len() > size as usize {
                    reply.error(Errno::ERANGE);
                } else {
                    reply.data(value);
                }
            }
            Err(failure) => reply.error(errno(failure)),
        }
    }

    fn listxattr(&self, _req: &Request, _ino: INodeNo, size: u32, reply: ReplyXattr) {
        let names = format!("{STATE}\0");
        if size == 0 {
            reply.size(u32::try_from(names.len()).unwrap_or(0));
        } else if names.len() > size as usize {
            reply.error(Errno::ERANGE);
        } else {
            reply.data(names.as_bytes());
        }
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
        reply.error(Errno::from_i32(libc::ENOTSUP));
    }

    fn removexattr(&self, _req: &Request, _ino: INodeNo, _name: &OsStr, reply: ReplyEmpty) {
        reply.error(Errno::from_i32(libc::ENOTSUP));
    }

    fn create(
        &self,
        _req: &Request,
        parent: INodeNo,
        name_: &OsStr,
        _mode: u32,
        _umask: u32,
        _flags: i32,
        _kill_suid_gid: bool,
        _owner: fuser::Owner,
        reply: ReplyCreate,
    ) {
        let result = name(name_).and_then(|n| self.drive.create(parent.0, n).map_err(errno));
        match result {
            Ok((attr, handle)) => reply.created(
                &TTL,
                &self.attr(&attr),
                Generation(0),
                FileHandle(handle),
                FopenFlags::empty(),
            ),
            Err(errno) => reply.error(errno),
        }
    }
}

/// `$XDG_RUNTIME_DIR/sherlockos-icloud/iCloud Drive`: outside the home, so that an indexer or a
/// backup walking it does not download the whole drive.
pub fn mount_point() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())?;
    Some(runtime.join("sherlockos-icloud").join("iCloud Drive"))
}

/// A mounted file system: unmounted when dropped.
pub struct Mounted {
    session: Option<fuser::BackgroundSession>,
    pub path: PathBuf,
}

impl Drop for Mounted {
    fn drop(&mut self) {
        if let Some(session) = self.session.take()
            && let Err(error) = session.umount_and_join()
        {
            tracing::warn!(%error, "icloud: the drive's unmount");
        }
    }
}

/// `$XDG_RUNTIME_DIR/sherlockos-icloud/Photos iCloud` (lot IC-09), beside iCloud Drive.
pub fn photos_mount_point() -> Option<PathBuf> {
    Some(mount_point()?.with_file_name("Photos iCloud"))
}

/// Mounts `drive` at `path`, made if missing (0700). A mount left by a service that stopped
/// is unmounted first.
pub fn mount(drive: Arc<Drive>, path: &Path) -> std::io::Result<Mounted> {
    mount_fs(|| DriveFs::new(drive.clone()), path, false)
}

/// Mounts the file system `make` builds at `path`, made if missing (0700), read only when `read_only`.
/// A mount left by a service that stopped is unmounted first.
pub fn mount_fs<F: fuser::Filesystem + Send + Sync + 'static>(
    make: impl Fn() -> F,
    path: &Path,
    read_only: bool,
) -> std::io::Result<Mounted> {
    use std::os::unix::fs::DirBuilderExt as _;
    if std::fs::metadata(path).is_err() {
        // A dead mount answers ENOTCONN: detached before it is mounted again.
        let _ = std::process::Command::new("fusermount3")
            .args(["-u", "-z"])
            .arg(path)
            .stderr(std::process::Stdio::null())
            .status();
    }
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let mut config = Config::default();
    config.mount_options = vec![
        MountOption::FSName("icloud".to_owned()),
        MountOption::Subtype("sherlockos-icloud".to_owned()),
        MountOption::DefaultPermissions,
        MountOption::NoDev,
        MountOption::NoSuid,
        MountOption::AutoUnmount,
    ];
    if read_only {
        config.mount_options.push(MountOption::RO);
    }
    config.n_threads = Some(THREADS);
    let session = match fuser::Session::new(make(), path, &config) {
        Ok(session) => session,
        // `auto_unmount` without `allow_other` needs fusermount3 3.15: an older one mounts
        // without it, the mount then left to `Mounted`'s drop and to the next start's
        // unmounting above.
        Err(error) if error.kind() == std::io::ErrorKind::InvalidInput => {
            tracing::info!("fusermount3 too old to unmount by itself: {error}");
            config
                .mount_options
                .retain(|option| *option != MountOption::AutoUnmount);
            fuser::Session::new(make(), path, &config)?
        }
        Err(error) => return Err(error),
    }
    .spawn()?;
    Ok(Mounted {
        session: Some(session),
        path: path.to_owned(),
    })
}
