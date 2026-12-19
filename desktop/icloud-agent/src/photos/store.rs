//! iCloud Photos' cache on disk (lot IC-09, ADR 0077), in the account's folder of
//! `~/.cache/sherlockos/icloud` (0700), wiped at sign-out:
//!
//! - `albums.json`: the albums, smart and the user's, with their counts;
//! - `lists/<SHA-256 of the album's identifier>.json`: the photos of an album, of a smart album,
//!   or of the whole library (its walk, by which « Photothèque » is sorted by month), newest
//!   first, cleaned, without the download addresses (they expire, and they would open the
//!   photo to whoever reads them);
//! - `files/<n>`: an original, a Live Photo's video or one of Apple's renderings downloaded,
//!   under a name of ours, never Apple's;
//! - `index.json`: what is here: each content, whether it is whole, when it was last used.
//!
//! Everything is written to a temporary file then renamed, so that a stop half-way leaves the
//! last whole copy.

use std::collections::BTreeMap;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

use icloud::{AlbumKind, Photo, PhotoKind, Resource};
use serde::{Deserialize, Serialize};

use crate::drive::store::{hashed, read_within, statvfs, write};

/// The longest list read back: about 300,000 photos.
const MAX_LIST: u64 = 128 * 1024 * 1024;
/// The longest index or album list read back.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// A file of a photo at Apple, as the cache keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedResource {
    pub name: String,
    pub size: u64,
    /// The download address, in memory only: it expires, and it is the photo to whoever has it.
    #[serde(skip)]
    pub url: String,
}

impl From<&Resource> for SavedResource {
    fn from(resource: &Resource) -> Self {
        Self {
            name: resource.name.clone(),
            size: resource.size,
            url: resource.url.clone(),
        }
    }
}

impl SavedResource {
    /// The resource as the client downloads it.
    pub fn resource(&self) -> Resource {
        Resource {
            name: self.name.clone(),
            url: self.url.clone(),
            size: self.size,
            uti: String::new(),
            width: 0,
            height: 0,
        }
    }

    fn valid(&self) -> bool {
        icloud::clean::file_name(&self.name, "").as_deref() == Some(self.name.as_str())
            && self.size <= icloud::photos::MAX_SIZE
    }
}

/// A photo as the cache keeps it: what the file system shows of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPhoto {
    /// The master's record name.
    pub id: String,
    /// The asset's record name: the photo's key (two assets may share a master).
    pub asset: String,
    pub name: String,
    pub video: bool,
    /// Seconds since the epoch, 0 when Apple did not say.
    pub created: i64,
    pub added: i64,
    pub favorite: bool,
    pub original: SavedResource,
    /// A Live Photo's video.
    pub live: Option<SavedResource>,
    /// Apple's JPEG renderings.
    pub medium: Option<SavedResource>,
    pub thumb: Option<SavedResource>,
}

impl From<&Photo> for SavedPhoto {
    fn from(photo: &Photo) -> Self {
        Self {
            id: photo.id.clone(),
            asset: photo.asset.clone(),
            name: photo.name.clone(),
            video: photo.kind == PhotoKind::Video,
            created: photo.created,
            added: photo.added,
            favorite: photo.favorite,
            original: SavedResource::from(&photo.original),
            live: photo.live.as_ref().map(SavedResource::from),
            medium: photo.medium.as_ref().map(SavedResource::from),
            thumb: photo.thumb.as_ref().map(SavedResource::from),
        }
    }
}

impl SavedPhoto {
    /// Whether the cache's copy is still one: plain identifiers, clean names, sizes bounded.
    pub fn valid(&self) -> bool {
        icloud::clean::identifier(&self.id).is_some()
            && icloud::clean::identifier(&self.asset).is_some()
            && icloud::clean::file_name(&self.name, "").as_deref() == Some(self.name.as_str())
            && self.original.valid()
            && [&self.live, &self.medium, &self.thumb]
                .into_iter()
                .flatten()
                .all(SavedResource::valid)
    }

    /// When it was taken, else when it was added; 0 when neither is known.
    pub fn date(&self) -> i64 {
        if self.created != 0 {
            self.created
        } else {
            self.added
        }
    }
}

/// The photos of an album, or of the library, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedList {
    /// How many photos Apple counted.
    pub total: u64,
    /// Read to its end: a walk stopped half-way is not.
    pub complete: bool,
    /// When it was read, seconds since the epoch.
    pub at: i64,
    pub photos: Vec<SavedPhoto>,
}

/// An album as the cache keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAlbum {
    pub id: String,
    pub name: String,
    /// `AlbumKind`, by `kind_id`.
    pub kind: String,
    pub count: Option<u64>,
}

/// The identifier of an album's kind in the cache.
pub fn kind_id(kind: AlbumKind) -> &'static str {
    match kind {
        AlbumKind::Library => "library",
        AlbumKind::Favorites => "favorites",
        AlbumKind::Videos => "videos",
        AlbumKind::LivePhotos => "live",
        AlbumKind::Screenshots => "screenshots",
        AlbumKind::Panoramas => "panoramas",
        AlbumKind::SlowMotion => "slow-motion",
        AlbumKind::TimeLapse => "time-lapse",
        AlbumKind::Bursts => "bursts",
        AlbumKind::User => "user",
    }
}

/// The kind of a cache's identifier.
pub fn kind_of(id: &str) -> Option<AlbumKind> {
    AlbumKind::SMART
        .into_iter()
        .chain([AlbumKind::User])
        .find(|k| kind_id(*k) == id)
}

/// The albums, when they were listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedAlbums {
    pub at: i64,
    pub albums: Vec<SavedAlbum>,
}

/// What the cache holds of one content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Local {
    /// The content's name in `files/`.
    pub content: String,
    /// Downloaded to its end.
    pub present: bool,
    /// Last opened, milliseconds since the epoch: the oldest is freed first.
    pub used: i64,
}

/// The index of the cache.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Index {
    /// The next content's name.
    pub next: u64,
    /// Each content, by `<asset>/<part>`.
    pub files: BTreeMap<String, Local>,
}

/// The cache of one account's library.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// The cache in `root`, made if missing (0700).
    pub fn open(root: PathBuf) -> std::io::Result<Self> {
        for folder in [root.clone(), root.join("lists"), root.join("files")] {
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

    fn save<T: Serialize>(&self, path: &Path, value: &T, what: &str) {
        let saved = serde_json::to_vec(value)
            .map_err(std::io::Error::other)
            .and_then(|bytes| write(path, &bytes));
        if let Err(error) = saved {
            tracing::warn!(%error, what, "icloud: the photos' cache");
        }
    }

    /// The index, empty when there is none or it cannot be read.
    pub fn index(&self) -> Index {
        read_within(&self.root.join("index.json"), MAX_FILE)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save_index(&self, index: &Index) {
        self.save(&self.root.join("index.json"), index, "index");
    }

    /// The albums kept, without those whose copy is not one any more.
    pub fn albums(&self) -> SavedAlbums {
        let mut saved: SavedAlbums = read_within(&self.root.join("albums.json"), MAX_FILE)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        saved.albums.retain(|a| {
            icloud::clean::identifier(&a.id).is_some()
                && kind_of(&a.kind).is_some()
                && (a.kind != "user"
                    || icloud::clean::file_name(&a.name, "").as_deref() == Some(a.name.as_str()))
        });
        saved
    }

    pub fn save_albums(&self, albums: &SavedAlbums) {
        self.save(&self.root.join("albums.json"), albums, "albums");
    }

    fn list_path(&self, id: &str) -> PathBuf {
        self.root.join("lists").join(format!("{}.json", hashed(id)))
    }

    /// The photos of the album `id` kept, if any; a photo whose copy is not one any more is
    /// left out.
    pub fn list(&self, id: &str) -> Option<SavedList> {
        let mut list: SavedList =
            serde_json::from_slice(&read_within(&self.list_path(id), MAX_LIST)?).ok()?;
        list.photos.retain(SavedPhoto::valid);
        Some(list)
    }

    pub fn save_list(&self, id: &str, list: &SavedList) {
        self.save(&self.list_path(id), list, "list");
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

    /// The disk's free room for the cache, in bytes.
    pub fn free(&self) -> u64 {
        statvfs(&self.root).map_or(0, |s| s.f_bavail.saturating_mul(s.f_frsize))
    }

    /// The disk's size and free room, for `statfs`: (blocks, free blocks, block size).
    pub fn disk(&self) -> (u64, u64, u32) {
        statvfs(&self.root).map_or((0, 0, 4096), |s| {
            (
                s.f_blocks,
                s.f_bavail,
                u32::try_from(s.f_frsize).unwrap_or(4096),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(asset: &str, name: &str) -> SavedPhoto {
        SavedPhoto {
            id: format!("M-{asset}"),
            asset: asset.to_owned(),
            name: name.to_owned(),
            video: false,
            created: 1_797_586_200,
            added: 1_797_586_260,
            favorite: false,
            original: SavedResource {
                name: name.to_owned(),
                size: 3,
                url: "https://cvws.icloud-content.com/secret".to_owned(),
            },
            live: None,
            medium: None,
            thumb: None,
        }
    }

    #[test]
    fn lists_come_back_without_their_addresses_and_a_bad_name_does_not() {
        let dir = std::env::temp_dir().join(format!("icloud-photos-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(dir.clone()).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(&dir).unwrap().permissions(),
        );
        assert_eq!(mode & 0o777, 0o700);
        let list = SavedList {
            total: 2,
            complete: true,
            at: 1,
            photos: vec![photo("A-1", "IMG_1.HEIC"), photo("A-2", "../x")],
        };
        store.save_list("ALBUM-1", &list);
        let back = store.list("ALBUM-1").unwrap();
        assert_eq!(back.photos.len(), 1);
        assert_eq!(back.photos[0].original.url, "");
        assert!(
            !String::from_utf8_lossy(&std::fs::read(store.list_path("ALBUM-1")).unwrap())
                .contains("secret")
        );
        assert_eq!(store.list("ALBUM-2"), None);
        store.save_albums(&SavedAlbums {
            at: 1,
            albums: vec![
                SavedAlbum {
                    id: "ALBUM-1".to_owned(),
                    name: "Famille".to_owned(),
                    kind: "user".to_owned(),
                    count: Some(1),
                },
                SavedAlbum {
                    id: "ALBUM-2".to_owned(),
                    name: "a/b".to_owned(),
                    kind: "user".to_owned(),
                    count: None,
                },
            ],
        });
        assert_eq!(store.albums().albums.len(), 1);
        for kind in AlbumKind::SMART {
            assert_eq!(kind_of(kind_id(kind)), Some(kind));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
