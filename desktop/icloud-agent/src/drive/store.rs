//! iCloud Drive's cache on disk (ADR 0077, « iCloud Drive »), in the account's folder of
//! `~/.cache/sherlockos/icloud` (0700), wiped at sign-out:
//!
//! - `listings/<SHA-256 of the folder's identifier>.json`: each folder's listing as Apple gave
//!   it, cleaned, read again when the folder is opened and its copy is older than 30 s;
//! - `files/<n>`: the content of a downloaded or written file, under a name of ours, never
//!   Apple's;
//! - `index.json`: what is here: each file's content, whether it is complete, kept, waiting to
//!   be sent, when it was last used; the kept folders; the files made here not sent yet.
//!
//! Everything is written to a temporary file then renamed, so that a stop half-way leaves the
//! last whole copy.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use icloud::{Item, Kind, Listing};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

/// The longest index or listing read back (a listing holds 100,000 items at most).
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// An item as the cache keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedItem {
    pub id: String,
    pub doc: String,
    pub zone: String,
    pub parent: String,
    pub name: String,
    /// `folder`, `file` or `app`.
    pub kind: String,
    pub size: u64,
    pub modified: i64,
    pub etag: String,
}

impl From<&Item> for SavedItem {
    fn from(item: &Item) -> Self {
        Self {
            id: item.id.clone(),
            doc: item.doc.clone(),
            zone: item.zone.clone(),
            parent: item.parent.clone(),
            name: item.name.clone(),
            kind: match item.kind {
                Kind::Folder => "folder",
                Kind::File => "file",
                Kind::AppLibrary => "app",
            }
            .to_owned(),
            size: item.size,
            modified: item.modified,
            etag: item.etag.clone(),
        }
    }
}

impl SavedItem {
    /// The item, or `None` when the cache's copy is not one any more (a name changed by hand).
    pub fn item(&self) -> Option<Item> {
        let kind = match self.kind.as_str() {
            "folder" => Kind::Folder,
            "file" => Kind::File,
            "app" => Kind::AppLibrary,
            _ => return None,
        };
        (icloud::clean::file_name(&self.name, "").as_deref() == Some(self.name.as_str())
            || self.id == icloud::drive::ROOT)
            .then(|| Item {
                id: self.id.clone(),
                doc: self.doc.clone(),
                zone: self.zone.clone(),
                parent: self.parent.clone(),
                name: self.name.clone(),
                kind,
                size: self.size.min(icloud::drive::MAX_SIZE),
                modified: self.modified,
                etag: self.etag.clone(),
            })
    }
}

#[derive(Serialize, Deserialize)]
struct SavedListing {
    folder: SavedItem,
    items: Vec<SavedItem>,
}

/// What the cache holds of one file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Local {
    /// The content's name in `files/`, empty when none was ever written.
    pub content: String,
    /// The content is whole: downloaded to the end, or written here.
    pub present: bool,
    /// The etag of the item whose content this is: another etag means iCloud has a newer one.
    pub etag: String,
    /// « Toujours conserver sur cet appareil ».
    pub kept: bool,
    /// Last opened, seconds since the epoch: the oldest is freed first.
    pub used: i64,
    /// Written here and not sent yet: never freed.
    pub dirty: bool,
    /// A file made here and not sent yet: its parent and name (its identifier is ours).
    pub new: Option<SavedItem>,
}

/// The index of the cache.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Index {
    /// The next content's name.
    pub next: u64,
    /// Each file the cache knows, by its identifier.
    pub files: BTreeMap<String, Local>,
    /// The kept folders: what they hold is downloaded and kept.
    pub kept: BTreeSet<String>,
}

/// The cache of one account's drive.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

/// The name of a listing's file.
pub(crate) fn hashed(id: &str) -> String {
    Sha256::digest(id.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Reads `path` within `MAX_FILE`.
fn read(path: &Path) -> Option<Vec<u8>> {
    read_within(path, MAX_FILE)
}

/// Reads `path` within `max` bytes.
pub(crate) fn read_within(path: &Path, max: u64) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Writes `bytes` to `path` through a temporary file.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temporary = path.with_extension("part");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_data()?;
    std::fs::rename(&temporary, path)
}

impl Store {
    /// The cache in `root`, made if missing (0700).
    pub fn open(root: PathBuf) -> std::io::Result<Self> {
        for folder in [root.clone(), root.join("listings"), root.join("files")] {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&folder)?;
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The index, empty when there is none or it cannot be read.
    pub fn index(&self) -> Index {
        read(&self.root.join("index.json"))
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save_index(&self, index: &Index) {
        let saved = serde_json::to_vec(index)
            .map_err(std::io::Error::other)
            .and_then(|bytes| write(&self.root.join("index.json"), &bytes));
        if let Err(error) = saved {
            tracing::warn!(%error, "icloud: the drive's index");
        }
    }

    fn listing_path(&self, id: &str) -> PathBuf {
        self.root
            .join("listings")
            .join(format!("{}.json", hashed(id)))
    }

    /// The listing of the folder `id` the cache kept, if any.
    pub fn listing(&self, id: &str) -> Option<Listing> {
        let saved: SavedListing = serde_json::from_slice(&read(&self.listing_path(id))?).ok()?;
        let folder = saved.folder.item()?;
        if folder.id != id {
            return None;
        }
        let items = saved.items.iter().filter_map(SavedItem::item).collect();
        Some(Listing { folder, items })
    }

    pub fn save_listing(&self, listing: &Listing) {
        let saved = SavedListing {
            folder: SavedItem::from(&listing.folder),
            items: listing.items.iter().map(SavedItem::from).collect(),
        };
        let written = serde_json::to_vec(&saved)
            .map_err(std::io::Error::other)
            .and_then(|bytes| write(&self.listing_path(&listing.folder.id), &bytes));
        if let Err(error) = written {
            tracing::warn!(%error, "icloud: a listing of the drive");
        }
    }

    pub fn forget_listing(&self, id: &str) {
        let _ = std::fs::remove_file(self.listing_path(id));
    }

    /// The path of the content `name` (a name of ours).
    pub fn content(&self, name: &str) -> PathBuf {
        self.root.join("files").join(name)
    }

    /// The bytes the contents take on the disk.
    pub fn used(&self, names: impl Iterator<Item = String>) -> u64 {
        names
            .filter_map(|n| std::fs::metadata(self.content(&n)).ok())
            .map(|m| m.len())
            .sum()
    }

    /// The disk the cache is on, as `statvfs` tells it.
    fn statvfs(&self) -> Option<libc::statvfs> {
        statvfs(&self.root)
    }

    /// The disk's free room for the cache, in bytes.
    pub fn free(&self) -> u64 {
        self.statvfs()
            .map_or(0, |s| s.f_bavail.saturating_mul(s.f_frsize))
    }

    /// The disk's size and free room, for `statfs`: (blocks, free blocks, block size).
    pub fn disk(&self) -> (u64, u64, u32) {
        self.statvfs().map_or((0, 0, 4096), |s| {
            (
                s.f_blocks,
                s.f_bavail,
                u32::try_from(s.f_frsize).unwrap_or(4096),
            )
        })
    }
}

/// The disk `path` is on, as `statvfs` tells it.
pub(crate) fn statvfs(path: &Path) -> Option<libc::statvfs> {
    let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: `path` is a valid C string, `stat` a buffer of the right type that statvfs fills
    // when it returns 0.
    let done = unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) };
    // SAFETY: statvfs returned 0, so it filled `stat`.
    (done == 0).then(|| unsafe { stat.assume_init() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, name: &str, kind: Kind) -> Item {
        Item {
            id: id.to_owned(),
            doc: "D".to_owned(),
            zone: icloud::drive::ZONE.to_owned(),
            parent: icloud::drive::ROOT.to_owned(),
            name: name.to_owned(),
            kind,
            size: 3,
            modified: 1_797_586_200,
            etag: "1".to_owned(),
        }
    }

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "icloud-store-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn listings_and_the_index_come_back_and_a_bad_name_does_not() {
        let dir = folder();
        let store = Store::open(dir.clone()).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(&dir).unwrap().permissions(),
        );
        assert_eq!(mode & 0o777, 0o700);
        let root = item(icloud::drive::ROOT, "", Kind::Folder);
        let mut listing = Listing {
            folder: root,
            items: vec![
                item("FILE::z::A", "a.txt", Kind::File),
                item("FOLDER::z::B", "B", Kind::Folder),
            ],
        };
        store.save_listing(&listing);
        assert_eq!(store.listing(icloud::drive::ROOT), Some(listing.clone()));
        assert_eq!(store.listing("FOLDER::z::B"), None);
        // A name made bad by hand in the cache is left out when read back.
        listing.items[0].name = "../x".to_owned();
        store.save_listing(&listing);
        assert_eq!(store.listing(icloud::drive::ROOT).unwrap().items.len(), 1);

        let mut index = Index::default();
        index.files.insert(
            "FILE::z::A".to_owned(),
            Local {
                content: "1".to_owned(),
                present: true,
                kept: true,
                ..Local::default()
            },
        );
        index.kept.insert("FOLDER::z::B".to_owned());
        store.save_index(&index);
        assert_eq!(store.index(), index);
        std::fs::write(dir.join("index.json"), b"{not json").unwrap();
        assert_eq!(store.index(), Index::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
