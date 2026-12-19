//! iCloud Drive as a tree of files (lot IC-06, ADR 0077, « iCloud Drive: a FUSE file system the
//! service mounts »): what the file system asks, answered from the cache and from Apple. `fuse`
//! turns the kernel's requests into these calls; the tests make them directly.
//!
//! - The tree comes from each folder's listing, kept in the cache and read again from Apple
//!   when the folder is opened and its copy is older than 30 s.
//! - A file is downloaded when it is opened and its content is not in the cache; reading it
//!   then reads the cache.
//! - What is written goes to the cache; the file is sent when it is closed (a moment later, so
//!   that an editor's « write a copy, rename it over » is sent once).
//! - Folders are created, items renamed, moved and put in iCloud's trash with the network only.
//! - Each file's state is an extended attribute, `user.sherlockos.icloud.state`.
//! - Downloaded files not kept are freed oldest first past the cache's room.
//! - Offline, the tree stays browsable, a downloaded file opens, a file in iCloud only fails at
//!   once (`ENETUNREACH`), and what is written waits.

pub mod remote;
pub mod store;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::os::unix::fs::{FileExt as _, OpenOptionsExt as _};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use icloud::{Error, Item, Kind, Listing};

use remote::Remote;
use store::{Local, SavedItem, Store};

/// The extended attribute that tells each file's state.
pub const STATE: &str = "user.sherlockos.icloud.state";
/// A folder's listing is read again from Apple when its copy is older than this.
pub const FRESH: Duration = Duration::from_secs(30);
/// A closed file is sent this long after, so that a burst of writes is sent once.
pub const SETTLE: Duration = Duration::from_secs(2);
/// A file that failed to be sent is tried again after this.
const RETRY: Duration = Duration::from_secs(60);
/// The cache's room: 10 % of the disk's free room, within these bounds.
pub const MIN_ROOM: u64 = 1024 * 1024 * 1024;
pub const MAX_ROOM: u64 = 50 * 1024 * 1024 * 1024;
/// The root's inode.
pub const ROOT: u64 = 1;
/// The identifiers of files made here and not sent yet start with this.
const NEW: &str = "LOCAL::";

/// A file's state, as `user.sherlockos.icloud.state` tells it (ADR 0077).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    /// In iCloud only.
    Cloud,
    /// Downloaded.
    Local,
    /// « Toujours conserver sur cet appareil ».
    Kept,
    Downloading,
    /// Written here, to be sent.
    WaitingUpload,
    Uploading,
    /// The last download or upload failed.
    Error,
}

impl FileState {
    pub fn id(self) -> &'static str {
        match self {
            Self::Cloud => "cloud",
            Self::Local => "local",
            Self::Kept => "kept",
            Self::Downloading => "downloading",
            Self::WaitingUpload => "waiting-upload",
            Self::Uploading => "uploading",
            Self::Error => "error",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "cloud" => Self::Cloud,
            "local" => Self::Local,
            "kept" => Self::Kept,
            "downloading" => Self::Downloading,
            "waiting-upload" => Self::WaitingUpload,
            "uploading" => Self::Uploading,
            "error" => Self::Error,
            _ => return None,
        })
    }
}

/// Why a request of the file system fails: each an `errno`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    NotFound,
    NotFolder,
    IsFolder,
    /// Apple is out of reach, or the account is not ready: `ENETUNREACH`.
    Offline,
    Exists,
    NotEmpty,
    /// A name that cannot be one on iCloud Drive.
    Invalid,
    /// Apple or the cache failed.
    Io,
    BadHandle,
    /// Written to iCloud Photos, which is read only here: `EROFS`.
    ReadOnly,
}

impl Failure {
    pub fn errno(self) -> i32 {
        match self {
            Self::NotFound => libc::ENOENT,
            Self::NotFolder => libc::ENOTDIR,
            Self::IsFolder => libc::EISDIR,
            Self::Offline => libc::ENETUNREACH,
            Self::Exists => libc::EEXIST,
            Self::NotEmpty => libc::ENOTEMPTY,
            Self::Invalid => libc::EINVAL,
            Self::Io => libc::EIO,
            Self::BadHandle => libc::EBADF,
            Self::ReadOnly => libc::EROFS,
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Offline
            | Error::Expired
            | Error::NeedsPassword
            | Error::Refused
            | Error::Adp
            | Error::AdpDenied
            | Error::AdpExpired
            | Error::WebAccessOff
            | Error::Terms
            | Error::Locked => Self::Offline,
            Error::Gone => Self::NotFound,
            Error::Exists => Self::Exists,
            _ => Self::Io,
        }
    }
}

impl From<std::io::Error> for Failure {
    fn from(_: std::io::Error) -> Self {
        Self::Io
    }
}

pub type Result<T> = std::result::Result<T, Failure>;

/// What `stat` says of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attr {
    pub ino: u64,
    pub folder: bool,
    pub size: u64,
    /// Seconds since the epoch.
    pub modified: i64,
    /// Its content is in the cache (a file in iCloud only takes no room: `du` says 0).
    pub present: bool,
}

/// An item of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub ino: u64,
    pub name: String,
    pub folder: bool,
}

struct Node {
    item: Item,
    parent: u64,
    /// A folder's items; `None` until it is listed.
    children: Option<Vec<u64>>,
    /// When Apple last listed it.
    listed: Option<Instant>,
}

struct Handle {
    ino: u64,
    file: Arc<File>,
    wrote: bool,
}

#[derive(Default)]
struct Tree {
    nodes: HashMap<u64, Node>,
    ids: HashMap<String, u64>,
    next: u64,
    index: store::Index,
    handles: HashMap<u64, Handle>,
    next_handle: u64,
    open: HashMap<u64, u32>,
    downloading: HashSet<u64>,
    uploading: HashSet<u64>,
    failed: HashSet<u64>,
    /// When each written file was closed, or failed to be sent.
    settled: HashMap<u64, Instant>,
    /// Counts each file's writes, so that a write during its upload keeps it to be sent.
    versions: HashMap<u64, u64>,
    /// Downloads asked by « Télécharger maintenant » or a kept folder.
    fetches: VecDeque<u64>,
}

/// The cache failed under a call to Apple.
fn cache_error(code: &str) -> Error {
    Error::Unexpected(icloud::Unexpected {
        step: "cache",
        status: 0,
        code: code.to_owned(),
    })
}

/// Milliseconds since the epoch: when a file was last used.
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// `name`, or « name (2).ext » and so on when another item of the folder has it: two names
/// Apple keeps apart can be one once cleaned (NFD and NFC, a `/` shown as « ∕ »).
pub(crate) fn unique(name: &str, seen: &mut HashSet<String>) -> String {
    if seen.insert(name.to_owned()) {
        return name.to_owned();
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| format!("{stem} ({n}){extension}"))
        .find(|candidate| seen.insert(candidate.clone()))
        .unwrap_or_default()
}

fn root_item() -> Item {
    Item {
        id: icloud::drive::ROOT.to_owned(),
        doc: "root".to_owned(),
        zone: icloud::drive::ZONE.to_owned(),
        parent: String::new(),
        name: String::new(),
        kind: Kind::Folder,
        size: 0,
        modified: 0,
        etag: String::new(),
    }
}

impl Tree {
    fn node(&self, ino: u64) -> Result<&Node> {
        self.nodes.get(&ino).ok_or(Failure::NotFound)
    }

    fn local(&self, ino: u64) -> Option<&Local> {
        let id = &self.nodes.get(&ino)?.item.id;
        self.index.files.get(id)
    }

    /// What the cache holds of `ino`, made when missing.
    fn local_mut(&mut self, ino: u64) -> Option<&mut Local> {
        let id = self.nodes.get(&ino)?.item.id.clone();
        Some(self.index.files.entry(id).or_default())
    }

    /// What the cache holds of `ino`, if anything.
    fn local_known(&mut self, ino: u64) -> Option<&mut Local> {
        let id = &self.nodes.get(&ino)?.item.id;
        self.index.files.get_mut(id)
    }

    /// A name of ours for a content.
    fn content_name(&mut self) -> String {
        self.index.next += 1;
        self.index.next.to_string()
    }

    /// The node of `item` in the folder `parent`, made or brought up to date.
    fn add(&mut self, mut item: Item, parent: u64) -> u64 {
        if let Some(parent) = self.nodes.get(&parent) {
            item.parent = parent.item.id.clone();
        }
        if let Some(&ino) = self.ids.get(&item.id) {
            if let Some(node) = self.nodes.get_mut(&ino) {
                if node.parent != parent {
                    let old = node.parent;
                    node.parent = parent;
                    if let Some(children) =
                        self.nodes.get_mut(&old).and_then(|n| n.children.as_mut())
                    {
                        children.retain(|&c| c != ino);
                    }
                }
                if let Some(node) = self.nodes.get_mut(&ino) {
                    node.item = item;
                }
            }
            return ino;
        }
        self.next += 1;
        let ino = self.next;
        self.ids.insert(item.id.clone(), ino);
        self.nodes.insert(
            ino,
            Node {
                item,
                parent,
                children: None,
                listed: None,
            },
        );
        ino
    }

    /// Forgets `ino` and what it holds: the nodes, the contents, the listings.
    fn drop_node(&mut self, ino: u64, store: &Store) {
        let Some(node) = self.nodes.remove(&ino) else {
            return;
        };
        self.ids.remove(&node.item.id);
        if let Some(parent) = self.nodes.get_mut(&node.parent)
            && let Some(children) = parent.children.as_mut()
        {
            children.retain(|&c| c != ino);
        }
        for child in node.children.unwrap_or_default() {
            self.drop_node(child, store);
        }
        if node.item.kind.is_folder() {
            store.forget_listing(&node.item.id);
            self.index.kept.remove(&node.item.id);
        }
        if let Some(local) = self.index.files.remove(&node.item.id)
            && !local.content.is_empty()
            && !self.open.contains_key(&ino)
        {
            let _ = std::fs::remove_file(store.content(&local.content));
        }
        self.failed.remove(&ino);
        self.settled.remove(&ino);
    }

    fn child(&self, parent: u64, name: &str) -> Option<u64> {
        self.nodes
            .get(&parent)?
            .children
            .as_ref()?
            .iter()
            .copied()
            .find(|c| self.nodes.get(c).is_some_and(|n| n.item.name == name))
    }

    /// Whether the folder `ino` or one above it is kept.
    fn folder_kept(&self, mut ino: u64) -> bool {
        while let Some(node) = self.nodes.get(&ino) {
            if self.index.kept.contains(&node.item.id) {
                return true;
            }
            if ino == ROOT {
                break;
            }
            ino = node.parent;
        }
        false
    }

    fn state(&self, ino: u64) -> FileState {
        let Some(node) = self.nodes.get(&ino) else {
            return FileState::Cloud;
        };
        if node.item.kind.is_folder() {
            return if self.folder_kept(ino) {
                FileState::Kept
            } else {
                FileState::Cloud
            };
        }
        let local = self.local(ino);
        if self.uploading.contains(&ino) {
            FileState::Uploading
        } else if local.is_some_and(|l| l.dirty) {
            if self.failed.contains(&ino) {
                FileState::Error
            } else {
                FileState::WaitingUpload
            }
        } else if self.downloading.contains(&ino) {
            FileState::Downloading
        } else if self.failed.contains(&ino) {
            FileState::Error
        } else {
            match local {
                Some(l) if l.present && l.kept => FileState::Kept,
                Some(l) if l.present => FileState::Local,
                _ => FileState::Cloud,
            }
        }
    }

    /// Puts the listing in the tree: items kept by identifier, files made here kept, files
    /// written here and deleted on iCloud kept as new ones, the rest forgotten. Returns the
    /// files of a kept folder to download.
    fn merge(&mut self, ino: u64, listing: Listing, fresh: bool, store: &Store) -> Vec<u64> {
        if let Some(node) = self.nodes.get_mut(&ino) {
            node.item.etag = listing.folder.etag.clone();
            node.item.modified = listing.folder.modified;
        }
        let before = self
            .nodes
            .get(&ino)
            .and_then(|n| n.children.clone())
            .unwrap_or_default();
        let mut children = Vec::with_capacity(listing.items.len());
        let mut changed = false;
        let mut seen = HashSet::new();
        for mut item in listing.items {
            item.name = unique(&item.name, &mut seen);
            let etag = item.etag.clone();
            let child = self.add(item, ino);
            if let Some(local) = self.local_known(child)
                && local.present
                && !local.dirty
                && !local.etag.is_empty()
                && local.etag != etag
            {
                // iCloud has a newer content: the old one is not served any more.
                local.present = false;
                changed = true;
            }
            children.push(child);
        }
        for old in before {
            if children.contains(&old) {
                continue;
            }
            let Some(node) = self.nodes.get(&old) else {
                continue;
            };
            let id = node.item.id.clone();
            if id.starts_with(NEW) {
                children.push(old);
            } else if self.index.files.get(&id).is_some_and(|l| l.dirty) {
                // Deleted on iCloud, written here: sent again as a new file.
                let mut item = node.item.clone();
                item.id = format!("{NEW}{}", self.content_name());
                if let Some(mut local) = self.index.files.remove(&id) {
                    local.new = Some(SavedItem::from(&item));
                    self.index.files.insert(item.id.clone(), local);
                }
                self.ids.remove(&id);
                self.ids.insert(item.id.clone(), old);
                if let Some(node) = self.nodes.get_mut(&old) {
                    node.item = item;
                }
                children.push(old);
                changed = true;
            } else {
                // Gone from iCloud: out of the tree, without a trace in the cache.
                self.drop_node(old, store);
                changed = true;
            }
        }
        // The files made here in this folder, after a restart.
        let folder = self.nodes.get(&ino).map(|n| n.item.clone());
        if let Some(folder) = folder {
            let new: Vec<SavedItem> = self
                .index
                .files
                .values()
                .filter_map(|l| l.new.clone())
                .filter(|n| n.parent == folder.id && !self.ids.contains_key(&n.id))
                .collect();
            for saved in new {
                if let Some(item) = saved.item() {
                    children.push(self.add(item, ino));
                }
            }
        }
        if let Some(node) = self.nodes.get_mut(&ino) {
            node.children = Some(children.clone());
            if fresh {
                node.listed = Some(Instant::now());
            }
        }
        if !self.folder_kept(ino) {
            if changed {
                store.save_index(&self.index);
            }
            return Vec::new();
        }
        // A kept folder's files are kept, the new ones downloaded.
        let files: Vec<u64> = children
            .into_iter()
            .filter(|c| {
                self.nodes
                    .get(c)
                    .is_some_and(|n| n.item.kind == Kind::File && !n.item.id.starts_with(NEW))
            })
            .collect();
        let mut fetch = Vec::new();
        for file in files {
            if let Some(local) = self.local_mut(file) {
                if !local.kept {
                    local.kept = true;
                    changed = true;
                }
                if !local.present {
                    fetch.push(file);
                }
            }
        }
        if changed {
            store.save_index(&self.index);
        }
        fetch
    }
}

/// iCloud Drive's tree, its cache and its transfers.
pub struct Drive {
    store: Store,
    remote: Arc<Remote>,
    tree: Mutex<Tree>,
    /// A download ended, a file was closed, a fetch was asked.
    changed: Condvar,
    tuning: Tuning,
}

/// The drive's times and room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tuning {
    /// The cache's room; `None`: 10 % of the disk's free room within `MIN_ROOM` and `MAX_ROOM`.
    pub room: Option<u64>,
    /// How long a closed file waits before it is sent.
    pub settle: Duration,
    /// How old a listing may be before Apple is asked again.
    pub fresh: Duration,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            room: None,
            settle: SETTLE,
            fresh: FRESH,
        }
    }
}

impl Drive {
    /// The drive of the cache `store`, asking Apple through `remote`.
    pub fn new(store: Store, remote: Arc<Remote>, tuning: Tuning) -> Self {
        let mut tree = Tree {
            next: ROOT,
            index: store.index(),
            ..Tree::default()
        };
        let root = store
            .listing(icloud::drive::ROOT)
            .map(|l| l.folder)
            .unwrap_or_else(root_item);
        tree.ids.insert(root.id.clone(), ROOT);
        tree.nodes.insert(
            ROOT,
            Node {
                item: root,
                parent: ROOT,
                children: None,
                listed: None,
            },
        );
        Self {
            store,
            remote,
            tree: Mutex::new(tree),
            changed: Condvar::new(),
            tuning,
        }
    }

    pub fn remote(&self) -> &Remote {
        &self.remote
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    fn tree(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lists the folder `ino` from Apple when its copy is older than `Tuning::fresh`, from the cache
    /// when Apple cannot be asked.
    fn listed(&self, ino: u64) -> Result<()> {
        let (id, listed, known) = {
            let tree = self.tree();
            let node = tree.node(ino)?;
            if !node.item.kind.is_folder() {
                return Err(Failure::NotFolder);
            }
            if node.item.id.starts_with(NEW) {
                return Ok(());
            }
            (node.item.id.clone(), node.listed, node.children.is_some())
        };
        if listed.is_some_and(|at| at.elapsed() < self.tuning.fresh) {
            return Ok(());
        }
        let mut failure = Failure::Offline;
        if self.remote.online() {
            match self.remote.call(|c| c.list(&id)) {
                Ok(listing) => {
                    self.store.save_listing(&listing);
                    let fetch = self.tree().merge(ino, listing, true, &self.store);
                    self.fetch_all(fetch);
                    return Ok(());
                }
                Err(Error::Gone) => {
                    let mut tree = self.tree();
                    if ino != ROOT {
                        tree.drop_node(ino, &self.store);
                    }
                    return Err(Failure::NotFound);
                }
                Err(error) => {
                    tracing::info!(error = error.id(), "icloud: a folder of the drive");
                    failure = Failure::from(error);
                }
            }
        }
        if known {
            return Ok(());
        }
        match self.store.listing(&id) {
            Some(listing) => {
                self.tree().merge(ino, listing, false, &self.store);
                Ok(())
            }
            None => Err(failure),
        }
    }

    fn fetch_all(&self, inos: Vec<u64>) {
        if inos.is_empty() {
            return;
        }
        let mut tree = self.tree();
        for ino in inos {
            if !tree.fetches.contains(&ino) {
                tree.fetches.push_back(ino);
            }
        }
        self.changed.notify_all();
    }

    fn attr_of(&self, tree: &Tree, ino: u64) -> Result<Attr> {
        let node = tree.node(ino)?;
        let local = tree.local(ino);
        let written = local.is_some_and(|l| l.dirty || l.new.is_some());
        let size = if written {
            local
                .and_then(|l| std::fs::metadata(self.store.content(&l.content)).ok())
                .map_or(0, |m| m.len())
        } else {
            node.item.size
        };
        Ok(Attr {
            ino,
            folder: node.item.kind.is_folder(),
            size,
            modified: node.item.modified,
            present: local.is_some_and(|l| l.present),
        })
    }

    pub fn attr(&self, ino: u64) -> Result<Attr> {
        let tree = self.tree();
        self.attr_of(&tree, ino)
    }

    pub fn lookup(&self, parent: u64, name: &str) -> Result<Attr> {
        self.listed(parent)?;
        let tree = self.tree();
        let ino = tree.child(parent, name).ok_or(Failure::NotFound)?;
        self.attr_of(&tree, ino)
    }

    /// The items of the folder `ino`, by name.
    pub fn list(&self, ino: u64) -> Result<Vec<Entry>> {
        self.listed(ino)?;
        let tree = self.tree();
        let node = tree.node(ino)?;
        let mut entries: Vec<Entry> = node
            .children
            .iter()
            .flatten()
            .filter_map(|c| {
                let child = tree.nodes.get(c)?;
                Some(Entry {
                    ino: *c,
                    name: child.item.name.clone(),
                    folder: child.item.kind.is_folder(),
                })
            })
            .collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    pub fn state(&self, ino: u64) -> Result<FileState> {
        let tree = self.tree();
        tree.node(ino)?;
        Ok(tree.state(ino))
    }

    /// The parent of `ino` and its name, for the bus's paths.
    pub fn parent(&self, ino: u64) -> Option<(u64, String)> {
        let tree = self.tree();
        let node = tree.nodes.get(&ino)?;
        Some((node.parent, node.item.name.clone()))
    }

    /// Downloads the file `ino` unless its content is here. Waits for a download under way.
    pub fn download(&self, ino: u64) -> Result<()> {
        let (item, name) = {
            let mut tree = self.tree();
            loop {
                let node = tree.node(ino)?;
                if node.item.kind.is_folder() {
                    return Err(Failure::IsFolder);
                }
                if tree.local(ino).is_some_and(|l| l.present) {
                    return Ok(());
                }
                if !tree.downloading.contains(&ino) {
                    break;
                }
                tree = self
                    .changed
                    .wait_timeout(tree, Duration::from_secs(1))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
            if !self.remote.online() {
                return Err(Failure::Offline);
            }
            let item = tree.node(ino)?.item.clone();
            if item.id.starts_with(NEW) {
                return Err(Failure::NotFound);
            }
            let name = match tree.local(ino).map(|l| l.content.clone()) {
                Some(name) if !name.is_empty() => name,
                _ => tree.content_name(),
            };
            tree.downloading.insert(ino);
            tree.failed.remove(&ino);
            (item, name)
        };
        let path = self.store.content(&name);
        let part = path.with_extension("part");
        let result = self.remote.call(|client| {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&part)
                .map_err(|_| cache_error("write"))?;
            client.download(&item, &mut file, &mut |_| {})
        });
        let result = result
            .map_err(Failure::from)
            .and_then(|_| std::fs::rename(&part, &path).map_err(Failure::from));
        let mut tree = self.tree();
        tree.downloading.remove(&ino);
        match &result {
            Ok(()) => {
                if let Some(local) = tree.local_mut(ino) {
                    local.content = name;
                    local.present = true;
                    local.etag = item.etag.clone();
                    local.used = now_ms();
                }
                self.store.save_index(&tree.index);
            }
            Err(failure) => {
                let _ = std::fs::remove_file(&part);
                if *failure != Failure::Offline {
                    tree.failed.insert(ino);
                }
                tracing::info!(errno = failure.errno(), "icloud: a download failed");
            }
        }
        drop(tree);
        self.changed.notify_all();
        if result.is_ok() {
            self.free_room(Some(ino));
        }
        result
    }

    fn handle(&self, tree: &mut Tree, ino: u64, file: File, wrote: bool) -> u64 {
        tree.next_handle += 1;
        let handle = tree.next_handle;
        tree.handles.insert(
            handle,
            Handle {
                ino,
                file: Arc::new(file),
                wrote,
            },
        );
        *tree.open.entry(ino).or_default() += 1;
        if let Some(local) = tree.local_known(ino) {
            local.used = now_ms();
        }
        handle
    }

    /// Opens the file `ino`, downloading it first unless it is truncated. Returns a handle.
    pub fn open(&self, ino: u64, write: bool, truncate: bool) -> Result<u64> {
        if !(write && truncate) {
            self.download(ino)?;
        }
        let mut tree = self.tree();
        if tree.node(ino)?.item.kind.is_folder() {
            return Err(Failure::IsFolder);
        }
        let name = match tree.local(ino).map(|l| l.content.clone()) {
            Some(name) if !name.is_empty() => name,
            _ => tree.content_name(),
        };
        let truncated = write && truncate;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(truncated)
            .truncate(truncated)
            .mode(0o600)
            .open(self.store.content(&name))?;
        let etag = tree.node(ino)?.item.etag.clone();
        if let Some(local) = tree.local_mut(ino) {
            if truncated && !local.present {
                local.etag = etag;
            }
            local.content = name;
            local.present = true;
        }
        Ok(self.handle(&mut tree, ino, file, truncated))
    }

    fn file(&self, handle: u64) -> Result<(u64, Arc<File>)> {
        let tree = self.tree();
        let handle = tree.handles.get(&handle).ok_or(Failure::BadHandle)?;
        Ok((handle.ino, handle.file.clone()))
    }

    pub fn read(&self, handle: u64, offset: u64, size: u32) -> Result<Vec<u8>> {
        let (_, file) = self.file(handle)?;
        let mut buffer = vec![0; size as usize];
        let mut done = 0;
        while done < buffer.len() {
            let read = file.read_at(&mut buffer[done..], offset + done as u64)?;
            if read == 0 {
                break;
            }
            done += read;
        }
        buffer.truncate(done);
        Ok(buffer)
    }

    pub fn write(&self, handle: u64, offset: u64, data: &[u8]) -> Result<u32> {
        let (ino, file) = self.file(handle)?;
        file.write_all_at(data, offset)?;
        let mut tree = self.tree();
        if let Some(handle) = tree.handles.get_mut(&handle) {
            handle.wrote = true;
        }
        *tree.versions.entry(ino).or_default() += 1;
        Ok(u32::try_from(data.len()).unwrap_or(u32::MAX))
    }

    /// Marks `ino` written: sent once it has settled.
    fn written(&self, tree: &mut Tree, ino: u64) {
        if let Some(local) = tree.local_mut(ino) {
            local.dirty = true;
        }
        *tree.versions.entry(ino).or_default() += 1;
        tree.settled.insert(ino, Instant::now());
        tree.failed.remove(&ino);
        self.store.save_index(&tree.index);
        self.changed.notify_all();
    }

    /// Sets the size of `ino` (`truncate`), through `handle` when it is open.
    pub fn truncate(&self, ino: u64, handle: Option<u64>, size: u64) -> Result<Attr> {
        if let Some(handle) = handle
            && let Ok((_, file)) = self.file(handle)
        {
            file.set_len(size)?;
            let mut tree = self.tree();
            if let Some(handle) = tree.handles.get_mut(&handle) {
                handle.wrote = true;
            }
            *tree.versions.entry(ino).or_default() += 1;
            return self.attr_of(&tree, ino);
        }
        let handle = self.open(ino, true, size == 0)?;
        let result = self.file(handle).and_then(|(_, f)| Ok(f.set_len(size)?));
        if let Some(open) = self.tree().handles.get_mut(&handle) {
            open.wrote = true;
        }
        self.release(handle);
        result?;
        self.attr(ino)
    }

    /// Closes `handle`; a file written is sent once it has settled.
    pub fn release(&self, handle: u64) {
        let mut tree = self.tree();
        let Some(handle) = tree.handles.remove(&handle) else {
            return;
        };
        let ino = handle.ino;
        if let Some(count) = tree.open.get_mut(&ino) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                tree.open.remove(&ino);
            }
        }
        if handle.wrote {
            self.written(&mut tree, ino);
        }
    }

    /// Makes the file `name` in the folder `parent`, open; it is sent once closed. Works
    /// offline: it waits.
    pub fn create(&self, parent: u64, name: &str) -> Result<(Attr, u64)> {
        if icloud::clean::file_name(name, "").as_deref() != Some(name) {
            return Err(Failure::Invalid);
        }
        self.listed(parent)?;
        let mut tree = self.tree();
        let folder = tree.node(parent)?.item.clone();
        if !folder.kind.is_folder() {
            return Err(Failure::NotFolder);
        }
        if folder.id.starts_with(NEW) {
            return Err(Failure::Offline);
        }
        if tree.child(parent, name).is_some() {
            return Err(Failure::Exists);
        }
        let content = tree.content_name();
        let item = Item {
            id: format!("{NEW}{content}"),
            doc: String::new(),
            zone: folder.zone.clone(),
            parent: folder.id.clone(),
            name: name.to_owned(),
            kind: Kind::File,
            size: 0,
            modified: now(),
            etag: String::new(),
        };
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(self.store.content(&content))?;
        tree.index.files.insert(
            item.id.clone(),
            Local {
                content,
                present: true,
                dirty: true,
                used: now_ms(),
                new: Some(SavedItem::from(&item)),
                ..Local::default()
            },
        );
        let ino = tree.add(item, parent);
        if let Some(children) = tree
            .nodes
            .get_mut(&parent)
            .and_then(|n| n.children.as_mut())
        {
            children.push(ino);
        }
        self.store.save_index(&tree.index);
        let handle = self.handle(&mut tree, ino, file, true);
        Ok((self.attr_of(&tree, ino)?, handle))
    }

    /// Makes the folder `name` in `parent`, on iCloud: with the network only.
    pub fn mkdir(&self, parent: u64, name: &str) -> Result<Attr> {
        if icloud::clean::file_name(name, "").as_deref() != Some(name) {
            return Err(Failure::Invalid);
        }
        self.listed(parent)?;
        let id = {
            let tree = self.tree();
            if tree.child(parent, name).is_some() {
                return Err(Failure::Exists);
            }
            tree.node(parent)?.item.id.clone()
        };
        let item = self.remote.call(|c| c.create_folder(&id, name))?;
        let mut tree = self.tree();
        let ino = tree.add(item, parent);
        if let Some(node) = tree.nodes.get_mut(&ino) {
            node.children = Some(Vec::new());
            node.listed = Some(Instant::now());
        }
        if let Some(children) = tree
            .nodes
            .get_mut(&parent)
            .and_then(|n| n.children.as_mut())
            && !children.contains(&ino)
        {
            children.push(ino);
        }
        self.attr_of(&tree, ino)
    }

    /// Calls `call` with the item of `ino`; when Apple says it changed meanwhile, lists its
    /// folder again and calls once more.
    fn with_item<T>(
        &self,
        ino: u64,
        call: impl Fn(&mut icloud::Client, &Item) -> std::result::Result<T, Error>,
    ) -> Result<T> {
        for attempt in 0..2 {
            let (item, parent) = {
                let tree = self.tree();
                let node = tree.node(ino)?;
                (node.item.clone(), node.parent)
            };
            match self.remote.call(|c| call(c, &item)) {
                Err(Error::Conflict) if attempt == 0 => {
                    if let Some(node) = self.tree().nodes.get_mut(&parent) {
                        node.listed = None;
                    }
                    self.listed(parent)?;
                }
                other => return other.map_err(Failure::from),
            }
        }
        Err(Failure::Io)
    }

    /// Deletes `name` from `parent`: to iCloud's trash (« Suppressions récentes »), with the
    /// network only; a file made here and not sent is just forgotten.
    pub fn remove(&self, parent: u64, name: &str, folder: bool) -> Result<()> {
        self.listed(parent)?;
        let (ino, new) = {
            let tree = self.tree();
            let ino = tree.child(parent, name).ok_or(Failure::NotFound)?;
            let node = tree.node(ino)?;
            match (folder, node.item.kind.is_folder()) {
                (true, false) => return Err(Failure::NotFolder),
                (false, true) => return Err(Failure::IsFolder),
                _ => {}
            }
            (ino, node.item.id.starts_with(NEW))
        };
        if !new {
            if folder {
                self.listed(ino)?;
                if self
                    .tree()
                    .nodes
                    .get(&ino)
                    .and_then(|n| n.children.as_ref())
                    .is_some_and(|c| !c.is_empty())
                {
                    return Err(Failure::NotEmpty);
                }
            }
            if !self.remote.online() {
                return Err(Failure::Offline);
            }
            match self.with_item(ino, |c, item| c.trash(item)) {
                Ok(()) | Err(Failure::NotFound) => {}
                Err(failure) => return Err(failure),
            }
        }
        let mut tree = self.tree();
        tree.drop_node(ino, &self.store);
        self.store.save_index(&tree.index);
        Ok(())
    }

    /// Renames or moves `name` of `parent` to `new_name` in `new_parent`. A file made here and
    /// not sent moves at once; one renamed over an existing file becomes that file's new
    /// content (an editor's save); the rest is done on iCloud, with the network only.
    pub fn rename(&self, parent: u64, name: &str, new_parent: u64, new_name: &str) -> Result<()> {
        if icloud::clean::file_name(new_name, "").as_deref() != Some(new_name) {
            return Err(Failure::Invalid);
        }
        self.listed(parent)?;
        self.listed(new_parent)?;
        let (ino, target, new, folder_id) = {
            let tree = self.tree();
            let ino = tree.child(parent, name).ok_or(Failure::NotFound)?;
            let target = tree.child(new_parent, new_name);
            let node = tree.node(ino)?;
            let folder = tree.node(new_parent)?;
            if !folder.item.kind.is_folder() {
                return Err(Failure::NotFolder);
            }
            if target == Some(ino) {
                return Ok(());
            }
            if let Some(target) = target {
                let other = tree.node(target)?;
                match (node.item.kind.is_folder(), other.item.kind.is_folder()) {
                    (false, true) => return Err(Failure::IsFolder),
                    (true, false) => return Err(Failure::NotFolder),
                    _ => {}
                }
            }
            (
                ino,
                target,
                node.item.id.starts_with(NEW),
                folder.item.id.clone(),
            )
        };

        if new {
            let mut tree = self.tree();
            if let Some(target) = target {
                let target_new = tree.node(target)?.item.id.starts_with(NEW);
                if target_new {
                    tree.drop_node(target, &self.store);
                } else {
                    // An editor's save: the new content becomes the target's.
                    let source = tree.local(ino).cloned().unwrap_or_default();
                    let old = tree.local(target).map(|l| l.content.clone());
                    if let Some(old) = old.filter(|o| !o.is_empty()) {
                        let _ = std::fs::remove_file(self.store.content(&old));
                    }
                    let etag = tree.node(target)?.item.etag.clone();
                    if let Some(local) = tree.local_mut(target) {
                        local.content = source.content.clone();
                        local.present = true;
                        local.etag = etag;
                        local.used = now_ms();
                    }
                    let id = tree.node(ino)?.item.id.clone();
                    tree.index.files.remove(&id);
                    tree.ids.remove(&id);
                    tree.nodes.remove(&ino);
                    if let Some(children) = tree
                        .nodes
                        .get_mut(&parent)
                        .and_then(|n| n.children.as_mut())
                    {
                        children.retain(|&c| c != ino);
                    }
                    let busy = tree.open.contains_key(&ino);
                    if busy {
                        tree.open.remove(&ino);
                        let handles: Vec<u64> = tree
                            .handles
                            .iter()
                            .filter(|(_, h)| h.ino == ino)
                            .map(|(k, _)| *k)
                            .collect();
                        for handle in handles {
                            if let Some(h) = tree.handles.get_mut(&handle) {
                                h.ino = target;
                            }
                            *tree.open.entry(target).or_default() += 1;
                        }
                    }
                    self.written(&mut tree, target);
                    return Ok(());
                }
            }
            let mut item = tree.node(ino)?.item.clone();
            item.name = new_name.to_owned();
            item.parent = folder_id;
            if let Some(local) = tree.local_mut(ino) {
                local.new = Some(SavedItem::from(&item));
            }
            tree.add(item, new_parent);
            if let Some(children) = tree
                .nodes
                .get_mut(&parent)
                .and_then(|n| n.children.as_mut())
            {
                children.retain(|&c| c != ino);
            }
            if let Some(children) = tree
                .nodes
                .get_mut(&new_parent)
                .and_then(|n| n.children.as_mut())
                && !children.contains(&ino)
            {
                children.push(ino);
            }
            self.store.save_index(&tree.index);
            return Ok(());
        }

        if !self.remote.online() {
            return Err(Failure::Offline);
        }
        if let Some(target) = target {
            let target_new = self.tree().node(target)?.item.id.starts_with(NEW);
            if !target_new {
                if self.tree().node(target)?.item.kind.is_folder() {
                    self.listed(target)?;
                    if self
                        .tree()
                        .nodes
                        .get(&target)
                        .and_then(|n| n.children.as_ref())
                        .is_some_and(|c| !c.is_empty())
                    {
                        return Err(Failure::NotEmpty);
                    }
                }
                match self.with_item(target, |c, item| c.trash(item)) {
                    Ok(()) | Err(Failure::NotFound) => {}
                    Err(failure) => return Err(failure),
                }
            }
            self.tree().drop_node(target, &self.store);
        }
        if parent != new_parent {
            let moved = self.with_item(ino, |c, item| c.move_to(item, &folder_id))?;
            self.tree().add(moved, new_parent);
            let mut tree = self.tree();
            if let Some(children) = tree
                .nodes
                .get_mut(&new_parent)
                .and_then(|n| n.children.as_mut())
                && !children.contains(&ino)
            {
                children.push(ino);
            }
        }
        if name != new_name {
            let renamed = self.with_item(ino, |c, item| c.rename(item, new_name))?;
            self.tree().add(renamed, new_parent);
        }
        let tree = self.tree();
        self.store.save_index(&tree.index);
        Ok(())
    }

    /// The inode of `path`, relative to the mount.
    pub fn resolve(&self, path: &Path) -> Result<u64> {
        let mut ino = ROOT;
        for component in path.components() {
            match component {
                Component::Normal(name) => {
                    let name = name.to_str().ok_or(Failure::NotFound)?;
                    ino = self.lookup(ino, name)?.ino;
                }
                Component::CurDir | Component::RootDir => {}
                _ => return Err(Failure::NotFound),
            }
        }
        Ok(ino)
    }

    /// « Télécharger maintenant »: the file, or everything a folder holds, downloaded by the
    /// worker.
    pub fn fetch(&self, ino: u64) {
        self.fetch_all(vec![ino]);
    }

    /// The files under the folder `ino`, listing each folder on the way.
    fn files_under(&self, ino: u64) -> Vec<u64> {
        let mut files = Vec::new();
        let mut folders = vec![ino];
        while let Some(folder) = folders.pop() {
            if self.listed(folder).is_err() {
                continue;
            }
            let tree = self.tree();
            for child in tree
                .nodes
                .get(&folder)
                .and_then(|n| n.children.clone())
                .unwrap_or_default()
            {
                match tree.nodes.get(&child) {
                    Some(node) if node.item.kind.is_folder() => folders.push(child),
                    Some(_) => files.push(child),
                    None => {}
                }
            }
        }
        files
    }

    /// « Toujours conserver sur cet appareil »: the file, or a folder and what it holds and
    /// will hold, downloaded and never freed; off, they may be freed again.
    pub fn keep(&self, ino: u64, on: bool) -> Result<()> {
        let folder = {
            let mut tree = self.tree();
            let node = tree.node(ino)?;
            let (folder, id) = (node.item.kind.is_folder(), node.item.id.clone());
            if folder {
                if on {
                    tree.index.kept.insert(id);
                } else {
                    tree.index.kept.remove(&id);
                }
            } else if let Some(local) = tree.local_mut(ino) {
                local.kept = on;
            }
            self.store.save_index(&tree.index);
            folder
        };
        let files = if folder {
            self.files_under(ino)
        } else {
            vec![ino]
        };
        let mut tree = self.tree();
        for &file in &files {
            if let Some(local) = tree.local_mut(file) {
                local.kept = on;
            }
        }
        self.store.save_index(&tree.index);
        drop(tree);
        if on {
            self.fetch_all(files);
        } else {
            self.free_room(None);
        }
        Ok(())
    }

    /// « Libérer de l'espace »: the content of the file, or of what a folder holds, removed
    /// from the cache and no longer kept. A file waiting to be sent, or open, stays.
    pub fn free_up(&self, ino: u64) -> Result<()> {
        let folder = self.tree().node(ino)?.item.kind.is_folder();
        let files = if folder {
            let mut tree = self.tree();
            let id = tree.node(ino)?.item.id.clone();
            tree.index.kept.remove(&id);
            drop(tree);
            self.files_under(ino)
        } else {
            vec![ino]
        };
        let mut tree = self.tree();
        for file in files {
            self.evict(&mut tree, file, true);
        }
        self.store.save_index(&tree.index);
        Ok(())
    }

    /// Removes the content of `ino` from the cache when it can be.
    fn evict(&self, tree: &mut Tree, ino: u64, unkeep: bool) -> bool {
        if tree.open.contains_key(&ino)
            || tree.downloading.contains(&ino)
            || tree.uploading.contains(&ino)
        {
            return false;
        }
        let Some(local) = tree.local_known(ino) else {
            return false;
        };
        if local.dirty || local.new.is_some() || !local.present {
            return false;
        }
        if unkeep {
            local.kept = false;
        } else if local.kept {
            return false;
        }
        local.present = false;
        let content = std::mem::take(&mut local.content);
        if !content.is_empty() {
            let _ = std::fs::remove_file(self.store.content(&content));
        }
        true
    }

    /// The cache's room in bytes.
    pub fn room(&self, used: u64) -> u64 {
        self.tuning.room.unwrap_or_else(|| {
            (self.store.free().saturating_add(used) / 10).clamp(MIN_ROOM, MAX_ROOM)
        })
    }

    /// Frees the oldest downloaded files not kept until the cache is within its room, `except`
    /// the one just downloaded.
    pub fn free_room(&self, except: Option<u64>) {
        let mut tree = self.tree();
        let names = tree
            .index
            .files
            .values()
            .filter(|l| !l.content.is_empty())
            .map(|l| l.content.clone());
        let mut used = self.store.used(names);
        let room = self.room(used);
        if used <= room {
            return;
        }
        let mut candidates: Vec<(i64, u64, String)> = tree
            .index
            .files
            .iter()
            .filter(|(_, l)| l.present && !l.dirty && !l.kept && l.new.is_none())
            .filter_map(|(id, l)| Some((l.used, *tree.ids.get(id)?, l.content.clone())))
            .collect();
        candidates.sort();
        for (_, ino, content) in candidates {
            if used <= room {
                break;
            }
            if Some(ino) == except {
                continue;
            }
            let size = std::fs::metadata(self.store.content(&content)).map_or(0, |m| m.len());
            if self.evict(&mut tree, ino, false) {
                used = used.saturating_sub(size);
            }
        }
        self.store.save_index(&tree.index);
    }

    /// The files waiting to be sent.
    pub fn pending(&self) -> u32 {
        let tree = self.tree();
        let count = tree.index.files.values().filter(|l| l.dirty).count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// The next file to send: written, closed, settled, not failing.
    fn next_upload(&self, tree: &Tree, settle: Duration) -> Option<u64> {
        tree.index
            .files
            .iter()
            .filter(|(_, l)| l.dirty)
            .filter_map(|(id, _)| tree.ids.get(id).copied())
            .find(|ino| {
                !tree.open.contains_key(ino)
                    && !tree.uploading.contains(ino)
                    && tree.settled.get(ino).is_none_or(|at| {
                        let wait = if tree.failed.contains(ino) {
                            RETRY
                        } else {
                            settle
                        };
                        at.elapsed() >= wait
                    })
            })
    }

    /// Sends the file `ino`: a new file, or a new content of a file iCloud has.
    fn upload(&self, ino: u64) {
        let (parent, name, replace, path, version) = {
            let mut tree = self.tree();
            let Some(node) = tree.nodes.get(&ino) else {
                return;
            };
            let Some(parent) = tree.nodes.get(&node.parent).map(|p| p.item.clone()) else {
                return;
            };
            let name = node.item.name.clone();
            let replace = (!node.item.id.starts_with(NEW)).then(|| node.item.clone());
            let Some(local) = tree.local(ino).filter(|l| l.dirty) else {
                return;
            };
            let path = self.store.content(&local.content);
            let version = tree.versions.get(&ino).copied().unwrap_or(0);
            tree.uploading.insert(ino);
            (parent, name, replace, path, version)
        };
        let result = self.remote.call(|client| {
            let file = File::open(&path).map_err(|_| cache_error("read"))?;
            let meta = file.metadata().map_err(|_| cache_error("read"))?;
            let modified = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map_or_else(now, |d| i64::try_from(d.as_secs()).unwrap_or(0));
            client.upload(
                &parent,
                &name,
                Box::new(file),
                meta.len(),
                modified,
                replace.as_ref(),
            )
        });
        let mut tree = self.tree();
        tree.uploading.remove(&ino);
        match result {
            Ok(sent) => {
                if !tree.nodes.contains_key(&ino) {
                    // Deleted while it was sent: to iCloud's trash as well.
                    drop(tree);
                    let _ = self.remote.call(|c| c.trash(&sent));
                    return;
                }
                let old = tree
                    .nodes
                    .get(&ino)
                    .map(|n| n.item.id.clone())
                    .unwrap_or_default();
                if old != sent.id {
                    if let Some(twin) = tree.ids.get(&sent.id).copied().filter(|t| *t != ino) {
                        // A listing showed it before the answer came.
                        tree.nodes.remove(&twin);
                        for node in tree.nodes.values_mut() {
                            if let Some(children) = node.children.as_mut() {
                                children.retain(|&c| c != twin);
                            }
                        }
                    }
                    tree.ids.remove(&old);
                    tree.ids.insert(sent.id.clone(), ino);
                    if let Some(local) = tree.index.files.remove(&old) {
                        tree.index.files.insert(sent.id.clone(), local);
                    }
                }
                let parent_ino = tree.nodes.get(&ino).map_or(ROOT, |n| n.parent);
                let etag = sent.etag.clone();
                tree.add(sent, parent_ino);
                let still = tree.versions.get(&ino).copied().unwrap_or(0) == version;
                if let Some(local) = tree.local_known(ino) {
                    local.new = None;
                    local.etag = etag;
                    if still {
                        local.dirty = false;
                    }
                }
                tree.failed.remove(&ino);
                tree.settled.remove(&ino);
                self.store.save_index(&tree.index);
            }
            Err(Error::Offline | Error::Expired | Error::NeedsPassword) => {}
            Err(error) => {
                tracing::info!(error = error.id(), "icloud: a file could not be sent");
                tree.failed.insert(ino);
                tree.settled.insert(ino, Instant::now());
            }
        }
        drop(tree);
        self.changed.notify_all();
    }

    /// Does one thing the worker has to do: sends a settled file, or downloads a fetched one.
    /// Returns false when there is nothing to do now.
    fn work_once(&self, settle: Duration) -> bool {
        if !self.remote.online() {
            return false;
        }
        let (upload, fetch) = {
            let mut tree = self.tree();
            match self.next_upload(&tree, settle) {
                Some(ino) => (Some(ino), None),
                None => (None, tree.fetches.pop_front()),
            }
        };
        if let Some(ino) = upload {
            self.upload(ino);
            return true;
        }
        let Some(ino) = fetch else {
            return false;
        };
        let folder = self
            .tree()
            .nodes
            .get(&ino)
            .is_some_and(|n| n.item.kind.is_folder());
        if folder {
            let files = self.files_under(ino);
            self.fetch_all(files);
        } else if let Err(failure) = self.download(ino) {
            tracing::info!(errno = failure.errno(), "icloud: a download asked failed");
        }
        true
    }

    /// The worker: sends and downloads in the background until `stop`.
    pub fn work(&self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            if !self.work_once(self.tuning.settle) {
                let tree = self.tree();
                let _ = self
                    .changed
                    .wait_timeout(tree, Duration::from_secs(1))
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    /// Sends and downloads everything waiting now, without the settling time (the tests).
    pub fn settle_now(&self) {
        while self.work_once(Duration::ZERO) {}
    }

    /// Where the content of `ino` is in the cache, when it is there (the tests).
    pub fn content_path(&self, ino: u64) -> Option<PathBuf> {
        let tree = self.tree();
        let local = tree.local(ino)?;
        (local.present && !local.content.is_empty()).then(|| self.store.content(&local.content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_names_one_once_cleaned_are_told_apart() {
        let mut seen = HashSet::new();
        assert_eq!(unique("Café.txt", &mut seen), "Café.txt");
        assert_eq!(unique("Café.txt", &mut seen), "Café (2).txt");
        assert_eq!(unique("Café.txt", &mut seen), "Café (3).txt");
        assert_eq!(unique("Photos", &mut seen), "Photos");
        assert_eq!(unique("Photos", &mut seen), "Photos (2)");
        assert_eq!(unique(".bashrc", &mut seen), ".bashrc");
        assert_eq!(unique(".bashrc", &mut seen), ".bashrc (2)");
    }

    #[test]
    fn each_state_has_its_name() {
        for state in [
            FileState::Cloud,
            FileState::Local,
            FileState::Kept,
            FileState::Downloading,
            FileState::WaitingUpload,
            FileState::Uploading,
            FileState::Error,
        ] {
            assert_eq!(FileState::from_id(state.id()), Some(state));
        }
        assert_eq!(FileState::from_id("other"), None);
    }
}
