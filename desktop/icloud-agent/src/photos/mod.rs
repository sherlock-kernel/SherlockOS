//! iCloud Photos as a tree of files (lot IC-09, ADR 0077), read only: what the file system asks,
//! answered from the cache and from Apple. `photos::fuse` turns the kernel's requests into these
//! calls; the tests make them directly.
//!
//! The tree, as iCloud for Windows and the Finder show a library:
//!
//! - « Photothèque/<année>/<année>-<mois> <nom du mois> »: every photo, by the month it was
//!   taken, in the computer's time zone; « Photothèque/Sans date » for the few Apple gives no
//!   date;
//! - « Favoris », then the media types that hold something, by the Photos app's names and in
//!   its order: « Vidéos », « Live Photos », « Captures d'écran », « Panoramas », « Ralentis »,
//!   « Accélérés », « Rafales »;
//! - « Albums/<nom> »: the user's albums, those of folders with the others, two of the same name
//!   told apart (« Famille (2) »).
//!
//! Each photo is a file named as on the iPhone, its size the original's, its date the day it was
//! taken; a Live Photo's video is beside it (`IMG_0042.MOV`). The months need every photo's
//! date: the service walks the whole library once in the background, a page of 100 at a time,
//! keeps the walk in the cache, and checks the count every 5 minutes: new photos are read from
//! the newest page down, a deletion walks it again, and so does a day gone by. Until the first
//! walk ends, « Photothèque » shows the months walked so far, the newest first. An album is
//! read when it is opened, again when Apple counts another number of photos or after 30
//! minutes.
//!
//! An original is downloaded when it is opened, into the cache, within its room (the oldest
//! freed first, as iCloud Drive's); offline only what is here opens, the rest fails at once
//! (`ENETUNREACH`). Nothing is written: `EROFS`. Apple's renderings (`resJPEGThumb`,
//! `resJPEGMed`) are hidden files of `.renderings`, named by each photo's attributes
//! `user.sherlockos.icloud.thumbnail` and `user.sherlockos.icloud.preview`: Evidence shows
//! a HEIC, a video or a photo in iCloud only from them, without downloading the original. The
//! thumbnails of a folder opened are downloaded in the background.

pub mod fuse;
pub mod store;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::File;
use std::os::unix::fs::{FileExt as _, OpenOptionsExt as _};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use icloud::{Album, AlbumKind, Error};
use sha2::{Digest as _, Sha256};

use crate::drive::remote::Remote;
use crate::drive::{Failure, FileState, Result, now, now_ms, unique};
use store::{Index, Local, SavedAlbum, SavedAlbums, SavedList, SavedPhoto, Store};

/// The root's inode.
pub const ROOT: u64 = 1;
/// The hidden folder of Apple's renderings.
pub const RENDERINGS: &str = ".renderings";
/// The attributes that name a photo's renderings, relative to the mount.
pub const THUMBNAIL: &str = "user.sherlockos.icloud.thumbnail";
pub const PREVIEW: &str = "user.sherlockos.icloud.preview";
/// The root's attribute that tells where the library stands: `indexing`,
/// `loading:<photos walked>/<photos>`, `ready`, empty before Apple was asked.
pub const LIBRARY: &str = "user.sherlockos.icloud.library";
/// The albums and their counts are asked again when older than this.
pub const FRESH: Duration = Duration::from_secs(60);
/// An album opened is read again at least this often.
pub const STALE: Duration = Duration::from_secs(30 * 60);
/// The library's count is checked this often.
pub const CHECK: Duration = Duration::from_secs(5 * 60);
/// The library is walked again at least this often (a deletion and an addition keep the count).
pub const WALK_AGAIN: i64 = 24 * 60 * 60;
/// A photo's download addresses are asked again past this age.
const ADDRESSES: Duration = Duration::from_secs(30 * 60);
/// A walk not finished is kept in the cache every this many pages.
const SAVE_EVERY: usize = 20;
/// The thumbnails waiting to be downloaded in the background, at most.
const PREFETCH: usize = 2_000;
/// The cache's room: 10 % of the disk's free room, within these bounds (as iCloud Drive's).
pub const MIN_ROOM: u64 = crate::drive::MIN_ROOM;
pub const MAX_ROOM: u64 = crate::drive::MAX_ROOM;

/// The names of the tree, in the user's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    pub library: String,
    pub albums: String,
    pub undated: String,
    /// The smart albums but the library, in `AlbumKind::SMART`'s order.
    pub smart: Vec<(AlbumKind, String)>,
    /// January to December.
    pub months: Vec<String>,
}

impl Names {
    /// The names of `sherlock_ui::icloud`, in the session's language.
    pub fn from_texts() -> Self {
        use sherlock_ui::icloud as t;
        Self {
            library: t::PHOTOS_LIBRARY.get().to_owned(),
            albums: t::PHOTOS_ALBUMS.get().to_owned(),
            undated: t::PHOTOS_UNDATED.get().to_owned(),
            smart: vec![
                (AlbumKind::Favorites, t::PHOTOS_FAVORITES.get().to_owned()),
                (AlbumKind::Videos, t::PHOTOS_VIDEOS.get().to_owned()),
                (AlbumKind::LivePhotos, t::PHOTOS_LIVE.get().to_owned()),
                (
                    AlbumKind::Screenshots,
                    t::PHOTOS_SCREENSHOTS.get().to_owned(),
                ),
                (AlbumKind::Panoramas, t::PHOTOS_PANORAMAS.get().to_owned()),
                (
                    AlbumKind::SlowMotion,
                    t::PHOTOS_SLOW_MOTION.get().to_owned(),
                ),
                (AlbumKind::TimeLapse, t::PHOTOS_TIME_LAPSE.get().to_owned()),
                (AlbumKind::Bursts, t::PHOTOS_BURSTS.get().to_owned()),
            ],
            months: (1..=12).map(t::photos_month).collect(),
        }
    }

    /// « 2026-12 décembre »: sorted by name, the months are in order.
    pub fn month(&self, year: i32, month: u32) -> String {
        let name = self
            .months
            .get(month.saturating_sub(1) as usize)
            .map_or("", String::as_str);
        format!("{year}-{month:02} {name}")
    }
}

/// The year and month of `seconds` since the epoch, in the computer's time zone.
pub fn year_month(seconds: i64) -> Option<(i32, u32)> {
    let time = libc::time_t::try_from(seconds).ok()?;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: both pointers are valid for the call; localtime_r fills `tm` when it returns it.
    let done = unsafe { libc::localtime_r(&time, tm.as_mut_ptr()) };
    if done.is_null() {
        return None;
    }
    // SAFETY: localtime_r returned `tm`, filled.
    let tm = unsafe { tm.assume_init() };
    Some((tm.tm_year + 1900, u32::try_from(tm.tm_mon + 1).ok()?))
}

/// What a file of a photo is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Original,
    /// A Live Photo's video.
    Live,
    /// Apple's renderings.
    Thumb,
    Medium,
}

impl Part {
    fn id(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Live => "live",
            Self::Thumb => "thumb",
            Self::Medium => "medium",
        }
    }

    /// The file of a rendering in `.renderings`.
    fn suffix(self) -> Option<&'static str> {
        match self {
            Self::Thumb => Some("-thumb.jpg"),
            Self::Medium => Some("-medium.jpg"),
            _ => None,
        }
    }
}

/// A node of the tree.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Node {
    Root,
    Library,
    Year(i32),
    Month(i32, u32),
    Undated,
    Smart(AlbumKind),
    Albums,
    /// A user's album, by its identifier.
    Album(String),
    Renderings,
    /// A file of the photo of this asset.
    File(String, Part),
}

impl Node {
    fn folder(&self) -> bool {
        !matches!(self, Self::File(..))
    }
}

/// Where the library stands, as `user.sherlockos.icloud.library` tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryState {
    /// Apple was not asked yet.
    #[default]
    Unknown,
    /// iCloud is still indexing the library (`Error::Indexing`): its photos come later.
    Indexing,
    /// The first walk is under way.
    Loading {
        done: u64,
        total: u64,
    },
    Ready,
}

impl LibraryState {
    pub fn id(self) -> String {
        match self {
            Self::Unknown => String::new(),
            Self::Indexing => "indexing".to_owned(),
            Self::Loading { done, total } => format!("loading:{done}/{total}"),
            Self::Ready => "ready".to_owned(),
        }
    }
}

/// What `stat` says of an item.
pub type Attr = crate::drive::Attr;
/// An item of a folder.
pub type Entry = crate::drive::Entry;

/// Hears each page of a walk: the photos so far and Apple's count; false stops it.
type Progress<'a> = dyn FnMut(&[SavedPhoto], u64) -> bool + 'a;

/// The photos of an album or of the library, newest first, by asset.
#[derive(Debug, Clone, Default)]
struct List {
    assets: Vec<String>,
    total: u64,
    complete: bool,
    /// When it was read, seconds since the epoch.
    at: i64,
    /// When Apple last read it in this run.
    listed: Option<Instant>,
}

/// The library by month.
#[derive(Debug, Default)]
struct Months {
    months: BTreeMap<(i32, u32), Vec<String>>,
    undated: Vec<String>,
    /// The newest date of each month and year.
    newest: HashMap<(i32, u32), i64>,
}

struct Handle {
    key: String,
    file: Arc<File>,
}

#[derive(Default)]
struct Tree {
    /// `nodes[ino - 1]`.
    nodes: Vec<Node>,
    inos: HashMap<Node, u64>,
    photos: HashMap<String, SavedPhoto>,
    /// When each photo's download addresses were given.
    addresses: HashMap<String, Instant>,
    /// The asset of each hash, for `.renderings`.
    hashes: HashMap<String, String>,
    library: List,
    albums: Vec<SavedAlbum>,
    albums_at: i64,
    albums_listed: Option<Instant>,
    lists: HashMap<String, List>,
    /// Each folder's items, until the data change.
    listings: HashMap<u64, Arc<Vec<Entry>>>,
    months: Option<Arc<Months>>,
    index: Index,
    handles: HashMap<u64, Handle>,
    next_handle: u64,
    open: HashMap<String, u32>,
    downloading: HashSet<String>,
    failed: HashSet<String>,
    /// « Télécharger maintenant »: files and folders.
    fetches: VecDeque<Node>,
    /// The thumbnails of the folder opened last.
    prefetch: VecDeque<String>,
    state: LibraryState,
    /// When the library's count was last checked.
    checked: Option<Instant>,
}

/// The key of a content in the index.
fn key(asset: &str, part: Part) -> String {
    format!("{asset}/{}", part.id())
}

/// The hash that names a photo's renderings.
fn hash(asset: &str) -> String {
    Sha256::digest(asset.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn resource(photo: &SavedPhoto, part: Part) -> Option<&store::SavedResource> {
    match part {
        Part::Original => Some(&photo.original),
        Part::Live => photo.live.as_ref(),
        Part::Thumb => photo.thumb.as_ref(),
        Part::Medium => photo.medium.as_ref(),
    }
}

fn album_of(saved: &SavedAlbum) -> Option<Album> {
    let kind = store::kind_of(&saved.kind)?;
    let mut album = Album::smart(kind).unwrap_or(Album {
        id: saved.id.clone(),
        name: saved.name.clone(),
        kind,
        count: None,
    });
    album.count = saved.count;
    Some(album)
}

/// The identifier of a smart album.
fn smart_id(kind: AlbumKind) -> String {
    Album::smart(kind).map(|a| a.id).unwrap_or_default()
}

impl Tree {
    fn ino(&mut self, node: Node) -> u64 {
        if let Some(&ino) = self.inos.get(&node) {
            return ino;
        }
        self.nodes.push(node.clone());
        let ino = self.nodes.len() as u64;
        self.inos.insert(node, ino);
        ino
    }

    fn node(&self, ino: u64) -> Result<&Node> {
        let at = usize::try_from(ino.checked_sub(1).ok_or(Failure::NotFound)?)
            .map_err(|_| Failure::NotFound)?;
        self.nodes.get(at).ok_or(Failure::NotFound)
    }

    /// The listings and the months are made again.
    fn changed(&mut self) {
        self.listings.clear();
        self.months = None;
    }

    /// Keeps `photo`; `fresh` when its download addresses were just given.
    fn learn(&mut self, photo: SavedPhoto, fresh: bool) {
        if fresh {
            self.addresses.insert(photo.asset.clone(), Instant::now());
        }
        self.hashes.insert(hash(&photo.asset), photo.asset.clone());
        let asset = photo.asset.clone();
        if let Some(old) = self.photos.get(&asset)
            && (old.name != photo.name
                || old.original.size != photo.original.size
                || old.live.is_some() != photo.live.is_some())
        {
            self.changed();
        }
        self.photos.insert(asset, photo);
    }

    fn list_of(&mut self, saved: SavedList, listed: Option<Instant>) -> List {
        let assets = saved.photos.iter().map(|p| p.asset.clone()).collect();
        for photo in saved.photos {
            self.learn(photo, listed.is_some());
        }
        List {
            assets,
            total: saved.total,
            complete: saved.complete,
            at: saved.at,
            listed,
        }
    }

    fn saved(&self, list: &List) -> SavedList {
        SavedList {
            total: list.total,
            complete: list.complete,
            at: list.at,
            photos: list
                .assets
                .iter()
                .filter_map(|a| self.photos.get(a).cloned())
                .collect(),
        }
    }

    fn months(&mut self) -> Arc<Months> {
        if let Some(months) = &self.months {
            return months.clone();
        }
        let mut months = Months::default();
        for asset in &self.library.assets {
            let Some(photo) = self.photos.get(asset) else {
                continue;
            };
            let date = photo.date();
            match (date != 0).then(|| year_month(date)).flatten() {
                Some(month) => {
                    months.months.entry(month).or_default().push(asset.clone());
                    for at in [month, (month.0, 0)] {
                        let newest = months.newest.entry(at).or_default();
                        *newest = (*newest).max(date);
                    }
                }
                None => months.undated.push(asset.clone()),
            }
        }
        let months = Arc::new(months);
        self.months = Some(months.clone());
        months
    }

    fn album_count(&self, kind: AlbumKind) -> Option<u64> {
        let id = store::kind_id(kind);
        self.albums
            .iter()
            .find(|a| a.kind == id)
            .and_then(|a| a.count)
    }

    /// The files of `assets` (newest first): named from the oldest, so that a new photo of a
    /// name already there is the one told apart.
    fn files(&self, assets: &[String]) -> Vec<(String, Node)> {
        let mut seen = HashSet::new();
        let mut files = Vec::new();
        for asset in assets.iter().rev() {
            let Some(photo) = self.photos.get(asset) else {
                continue;
            };
            files.push((
                unique(&photo.name, &mut seen),
                Node::File(asset.clone(), Part::Original),
            ));
            if let Some(live) = &photo.live {
                files.push((
                    unique(&live.name, &mut seen),
                    Node::File(asset.clone(), Part::Live),
                ));
            }
        }
        files
    }

    /// The items of the folder `node`, from what is known now.
    fn children(&mut self, node: &Node, names: &Names) -> Vec<(String, Node)> {
        match node {
            Node::Root => {
                let mut items = vec![(names.library.clone(), Node::Library)];
                // « Favoris » always, as the Photos app; a media type when it holds something.
                for (kind, name) in &names.smart {
                    if *kind == AlbumKind::Favorites
                        || self.album_count(*kind).is_some_and(|c| c > 0)
                    {
                        items.push((name.clone(), Node::Smart(*kind)));
                    }
                }
                items.push((names.albums.clone(), Node::Albums));
                items
            }
            Node::Library => {
                let months = self.months();
                let mut years: Vec<i32> = months.months.keys().map(|(y, _)| *y).collect();
                years.dedup();
                let mut items: Vec<(String, Node)> = years
                    .into_iter()
                    .map(|y| (y.to_string(), Node::Year(y)))
                    .collect();
                if !months.undated.is_empty() {
                    items.push((names.undated.clone(), Node::Undated));
                }
                items
            }
            Node::Year(year) => self
                .months()
                .months
                .keys()
                .filter(|(y, _)| y == year)
                .map(|(y, m)| (names.month(*y, *m), Node::Month(*y, *m)))
                .collect(),
            Node::Month(year, month) => {
                let months = self.months();
                let assets = months
                    .months
                    .get(&(*year, *month))
                    .cloned()
                    .unwrap_or_default();
                self.files(&assets)
            }
            Node::Undated => {
                let months = self.months();
                self.files(&months.undated)
            }
            Node::Smart(kind) => {
                let assets = self
                    .lists
                    .get(&smart_id(*kind))
                    .map(|l| l.assets.clone())
                    .unwrap_or_default();
                self.files(&assets)
            }
            Node::Album(id) => {
                let assets = self
                    .lists
                    .get(id)
                    .map(|l| l.assets.clone())
                    .unwrap_or_default();
                self.files(&assets)
            }
            Node::Albums => {
                let mut seen = HashSet::new();
                self.albums
                    .iter()
                    .filter(|a| a.kind == store::kind_id(AlbumKind::User))
                    .map(|a| (unique(&a.name, &mut seen), Node::Album(a.id.clone())))
                    .collect()
            }
            Node::Renderings | Node::File(..) => Vec::new(),
        }
    }

    fn listing(&mut self, ino: u64, names: &Names) -> Result<Arc<Vec<Entry>>> {
        if let Some(listing) = self.listings.get(&ino) {
            return Ok(listing.clone());
        }
        let node = self.node(ino)?.clone();
        if !node.folder() {
            return Err(Failure::NotFolder);
        }
        let mut entries: Vec<Entry> = self
            .children(&node, names)
            .into_iter()
            .map(|(name, node)| Entry {
                folder: node.folder(),
                ino: self.ino(node),
                name,
            })
            .collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let entries = Arc::new(entries);
        self.listings.insert(ino, entries.clone());
        Ok(entries)
    }

    fn present(&self, key: &str) -> bool {
        self.index.files.get(key).is_some_and(|l| l.present)
    }

    fn state(&self, node: &Node) -> FileState {
        let Node::File(asset, part) = node else {
            return FileState::Cloud;
        };
        let key = key(asset, *part);
        if self.downloading.contains(&key) {
            FileState::Downloading
        } else if self.failed.contains(&key) {
            FileState::Error
        } else if self.present(&key) {
            FileState::Local
        } else {
            FileState::Cloud
        }
    }

    /// A name of ours for a content.
    fn content_name(&mut self) -> String {
        self.index.next += 1;
        self.index.next.to_string()
    }
}

/// iCloud Photos' tree, its cache and its downloads.
pub struct Library {
    store: Store,
    remote: Arc<Remote>,
    names: Names,
    tree: Mutex<Tree>,
    /// A download ended, a fetch was asked, a folder was opened.
    changed: Condvar,
    room: Option<u64>,
    /// When the library was made: the date of the folders that have none.
    started: i64,
}

impl Library {
    /// The library of the cache `store`, asking Apple through `remote`, its folders named
    /// `names`; `room`: the cache's room, `None` for 10 % of the disk's free room within
    /// `MIN_ROOM` and `MAX_ROOM`.
    pub fn new(store: Store, remote: Arc<Remote>, names: Names, room: Option<u64>) -> Self {
        let mut tree = Tree {
            index: store.index(),
            ..Tree::default()
        };
        tree.ino(Node::Root);
        let albums = store.albums();
        tree.albums = albums.albums;
        tree.albums_at = albums.at;
        if let Some(saved) = store.list(&smart_id(AlbumKind::Library)) {
            tree.library = tree.list_of(saved, None);
        }
        Self {
            store,
            remote,
            names,
            tree: Mutex::new(tree),
            changed: Condvar::new(),
            room,
            started: now(),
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

    /// Where the library stands.
    pub fn state_of_library(&self) -> LibraryState {
        self.tree().state
    }

    /// The albums and their counts asked again when older than `FRESH`; the cache's copy when
    /// Apple cannot be asked.
    fn albums_fresh(&self) {
        {
            let mut tree = self.tree();
            if tree.albums_listed.is_some_and(|at| at.elapsed() < FRESH) || !self.remote.online() {
                return;
            }
            tree.albums_listed = Some(Instant::now());
        }
        match self.remote.call(|c| c.photo_albums()) {
            Ok(albums) => {
                let saved = SavedAlbums {
                    at: now(),
                    albums: albums
                        .iter()
                        .map(|a| SavedAlbum {
                            id: a.id.clone(),
                            name: a.name.clone(),
                            kind: store::kind_id(a.kind).to_owned(),
                            count: a.count,
                        })
                        .collect(),
                };
                self.store.save_albums(&saved);
                let mut tree = self.tree();
                if tree.albums != saved.albums {
                    tree.changed();
                }
                tree.albums = saved.albums;
                tree.albums_at = saved.at;
                if tree.state == LibraryState::Indexing {
                    tree.state = LibraryState::Unknown;
                    tree.checked = None;
                    self.changed.notify_all();
                }
            }
            Err(Error::Indexing) => self.tree().state = LibraryState::Indexing,
            Err(error) => tracing::info!(error = error.id(), "icloud: the albums of Photos"),
        }
    }

    /// The photos of the album `id` read from Apple when its copy is older than `FRESH` and
    /// Apple counts another number or it is older than `STALE`; from the cache when Apple
    /// cannot be asked.
    fn album_fresh(&self, id: &str) -> Result<()> {
        let known = {
            let mut tree = self.tree();
            if !tree.lists.contains_key(id)
                && let Some(saved) = self.store.list(id)
            {
                let list = tree.list_of(saved, None);
                tree.lists.insert(id.to_owned(), list);
                tree.changed();
            }
            match tree.lists.get(id) {
                Some(list) if list.listed.is_some_and(|at| at.elapsed() < FRESH) => return Ok(()),
                Some(list) => Some((list.total, list.complete, list.at)),
                None => None,
            }
        };
        if !self.remote.online() {
            return known.map(|_| ()).ok_or(Failure::Offline);
        }
        self.albums_fresh();
        let album = {
            let tree = self.tree();
            tree.albums.iter().find(|a| a.id == id).and_then(album_of)
        };
        let album = match album {
            Some(album) => album,
            None => match AlbumKind::SMART.into_iter().find(|k| smart_id(*k) == id) {
                Some(kind) => Album::smart(kind).ok_or(Failure::NotFound)?,
                // A user's album Apple does not list any more.
                None if known.is_some() || self.tree().state == LibraryState::Indexing => {
                    return Ok(());
                }
                None => return Err(Failure::NotFound),
            },
        };
        if let (Some((total, true, at)), Some(count)) = (known, album.count)
            && total == count
            && now() - at < STALE.as_secs() as i64
        {
            if let Some(list) = self.tree().lists.get_mut(id) {
                list.listed = Some(Instant::now());
            }
            return Ok(());
        }
        match self.read_album(album, None) {
            Ok(saved) => {
                self.store.save_list(id, &saved);
                let mut tree = self.tree();
                let list = tree.list_of(saved, Some(Instant::now()));
                tree.lists.insert(id.to_owned(), list);
                tree.changed();
                Ok(())
            }
            Err(error) => {
                tracing::info!(error = error.id(), "icloud: an album of Photos");
                if error == Error::Indexing {
                    self.tree().state = LibraryState::Indexing;
                }
                match known {
                    Some(_) => Ok(()),
                    None if error == Error::Indexing => Ok(()),
                    None => Err(Failure::from(error)),
                }
            }
        }
    }

    /// Every photo of `album`, newest first, a page at a time; `progress` hears each page.
    fn read_album(
        &self,
        mut album: Album,
        mut progress: Option<&mut Progress<'_>>,
    ) -> std::result::Result<SavedList, Error> {
        let mut photos: Vec<SavedPhoto> = Vec::new();
        let mut seen = HashSet::new();
        let mut offset = 0;
        loop {
            let page = self
                .remote
                .call(|c| c.photos(&album, offset, icloud::photos::MAX_PAGE))?;
            album.count = Some(page.total);
            let new: Vec<SavedPhoto> = page
                .photos
                .iter()
                .filter(|p| seen.insert(p.asset.clone()))
                .map(SavedPhoto::from)
                .collect();
            photos.extend(new);
            if let Some(progress) = progress.as_mut()
                && !progress(&photos, page.total)
            {
                return Err(Error::Offline);
            }
            match page.next {
                Some(next) => offset = next,
                None => break,
            }
        }
        Ok(SavedList {
            total: album.count.unwrap_or(photos.len() as u64),
            complete: true,
            at: now(),
            photos,
        })
    }

    /// Checks the library against Apple's count, and reads what changed: the newest pages
    /// when photos were added, the whole library when some went or a day went by. Stops when
    /// `stop` is set.
    pub fn refresh_library(&self, stop: &AtomicBool) {
        self.tree().checked = Some(Instant::now());
        {
            self.tree().albums_listed = None;
        }
        self.albums_fresh();
        let (state, count, known, complete, at) = {
            let tree = self.tree();
            (
                tree.state,
                tree.album_count(AlbumKind::Library),
                tree.library.total,
                tree.library.complete,
                tree.library.at,
            )
        };
        if state == LibraryState::Indexing {
            return;
        }
        let Some(count) = count else {
            return;
        };
        let library = Album::smart(AlbumKind::Library).map(|mut a| {
            a.count = Some(count);
            a
        });
        let Some(library) = library else {
            return;
        };
        if complete && count == known && now() - at < WALK_AGAIN {
            self.tree().state = LibraryState::Ready;
            return;
        }
        if complete && count > known && now() - at < WALK_AGAIN && self.read_newest(&library, count)
        {
            return;
        }
        // The whole library, shown as it comes while none was walked before.
        let first = !complete;
        let mut pages = 0;
        let mut progress = |photos: &[SavedPhoto], total: u64| {
            pages += 1;
            let mut tree = self.tree();
            tree.state = LibraryState::Loading {
                done: photos.len() as u64,
                total,
            };
            if first {
                for photo in photos {
                    if !tree.photos.contains_key(&photo.asset) {
                        tree.learn(photo.clone(), true);
                    }
                }
                tree.library = List {
                    assets: photos.iter().map(|p| p.asset.clone()).collect(),
                    total,
                    complete: false,
                    at: now(),
                    listed: Some(Instant::now()),
                };
                tree.changed();
                if pages % SAVE_EVERY == 0 {
                    let saved = tree.saved(&tree.library);
                    drop(tree);
                    self.store.save_list(&smart_id(AlbumKind::Library), &saved);
                }
            }
            !stop.load(Ordering::SeqCst)
        };
        match self.read_album(library, Some(&mut progress)) {
            Ok(saved) => {
                self.store.save_list(&smart_id(AlbumKind::Library), &saved);
                let mut tree = self.tree();
                tree.library = tree.list_of(saved, Some(Instant::now()));
                tree.state = LibraryState::Ready;
                tree.changed();
            }
            Err(error) => {
                tracing::info!(error = error.id(), "icloud: the walk of the library");
                let mut tree = self.tree();
                tree.state = match error {
                    Error::Indexing => LibraryState::Indexing,
                    _ if tree.library.complete => LibraryState::Ready,
                    _ => LibraryState::Unknown,
                };
                // Tried again at the next check.
            }
        }
    }

    /// The photos added since the last walk, from the newest page down to the first page
    /// already known; false when the count still differs (some went): the library is walked
    /// again.
    fn read_newest(&self, library: &Album, count: u64) -> bool {
        let mut new: Vec<SavedPhoto> = Vec::new();
        let mut offset = 0;
        loop {
            let page = match self
                .remote
                .call(|c| c.photos(library, offset, icloud::photos::MAX_PAGE))
            {
                Ok(page) => page,
                Err(error) => {
                    tracing::info!(error = error.id(), "icloud: the newest photos");
                    return true;
                }
            };
            let tree = self.tree();
            let mut known = 0;
            for photo in &page.photos {
                if tree.photos.contains_key(&photo.asset)
                    && tree.library.assets.contains(&photo.asset)
                {
                    known += 1;
                } else if !new.iter().any(|p| p.asset == photo.asset) {
                    new.push(SavedPhoto::from(photo));
                }
            }
            drop(tree);
            if known > 0 || page.next.is_none() {
                break;
            }
            offset = page.next.unwrap_or(offset);
        }
        let mut tree = self.tree();
        if tree.library.assets.len() as u64 + new.len() as u64 != count {
            return false;
        }
        let mut assets: Vec<String> = new.iter().map(|p| p.asset.clone()).collect();
        for photo in new {
            tree.learn(photo, true);
        }
        assets.append(&mut tree.library.assets);
        tree.library.assets = assets;
        tree.library.total = count;
        tree.library.at = now();
        tree.library.listed = Some(Instant::now());
        tree.state = LibraryState::Ready;
        tree.changed();
        let saved = tree.saved(&tree.library);
        drop(tree);
        self.store.save_list(&smart_id(AlbumKind::Library), &saved);
        true
    }

    /// Reads what `ino` shows when it is a folder whose copy may be old.
    fn ensure(&self, ino: u64) -> Result<Node> {
        let node = self.tree().node(ino)?.clone();
        match &node {
            Node::Root | Node::Albums => self.albums_fresh(),
            Node::Smart(kind) => self.album_fresh(&smart_id(*kind))?,
            Node::Album(id) => self.album_fresh(id)?,
            // The worker walks the library; it starts at once.
            Node::Library => self.changed.notify_all(),
            _ => {}
        }
        Ok(node)
    }

    fn attr_of(&self, tree: &mut Tree, ino: u64) -> Result<Attr> {
        let node = tree.node(ino)?.clone();
        let started = self.started;
        let attr = match &node {
            Node::File(asset, part) => {
                let photo = tree.photos.get(asset).ok_or(Failure::NotFound)?;
                let resource = resource(photo, *part).ok_or(Failure::NotFound)?;
                Attr {
                    ino,
                    folder: false,
                    size: resource.size,
                    modified: photo.date(),
                    present: tree.present(&key(asset, *part)),
                }
            }
            Node::Year(year) => {
                let newest = tree.months().newest.get(&(*year, 0)).copied();
                folder(ino, newest.unwrap_or(started))
            }
            Node::Month(year, month) => {
                let newest = tree.months().newest.get(&(*year, *month)).copied();
                folder(ino, newest.unwrap_or(started))
            }
            Node::Library if tree.library.at != 0 => folder(ino, tree.library.at),
            Node::Smart(kind) => {
                let at = tree.lists.get(&smart_id(*kind)).map_or(0, |l| l.at);
                folder(ino, if at == 0 { started } else { at })
            }
            Node::Album(id) => {
                let at = tree.lists.get(id).map_or(0, |l| l.at);
                folder(ino, if at == 0 { started } else { at })
            }
            _ => folder(ino, started),
        };
        Ok(attr)
    }

    pub fn attr(&self, ino: u64) -> Result<Attr> {
        let mut tree = self.tree();
        self.attr_of(&mut tree, ino)
    }

    pub fn lookup(&self, parent: u64, name: &str) -> Result<Attr> {
        if self.tree().node(parent)? == &Node::Renderings {
            return self.lookup_rendering(name);
        }
        if parent == ROOT && name == RENDERINGS {
            let mut tree = self.tree();
            let ino = tree.ino(Node::Renderings);
            return self.attr_of(&mut tree, ino);
        }
        self.ensure(parent)?;
        let mut tree = self.tree();
        let listing = tree.listing(parent, &self.names)?;
        let ino = listing
            .iter()
            .find(|e| e.name == name)
            .map(|e| e.ino)
            .ok_or(Failure::NotFound)?;
        self.attr_of(&mut tree, ino)
    }

    /// `<hash>-thumb.jpg` or `<hash>-medium.jpg` in `.renderings`.
    fn lookup_rendering(&self, name: &str) -> Result<Attr> {
        let mut tree = self.tree();
        let (hash, part) = [Part::Thumb, Part::Medium]
            .into_iter()
            .find_map(|part| Some((name.strip_suffix(part.suffix()?)?, part)))
            .ok_or(Failure::NotFound)?;
        let asset = tree.hashes.get(hash).cloned().ok_or(Failure::NotFound)?;
        let photo = tree.photos.get(&asset).ok_or(Failure::NotFound)?;
        resource(photo, part).ok_or(Failure::NotFound)?;
        let ino = tree.ino(Node::File(asset, part));
        self.attr_of(&mut tree, ino)
    }

    /// The items of the folder `ino`, by name; the thumbnails of its photos are downloaded in
    /// the background.
    pub fn list(&self, ino: u64) -> Result<Vec<Entry>> {
        let node = self.ensure(ino)?;
        let mut tree = self.tree();
        let listing = tree.listing(ino, &self.names)?;
        if matches!(
            node,
            Node::Month(..) | Node::Undated | Node::Smart(_) | Node::Album(_)
        ) {
            let mut thumbs: VecDeque<String> = VecDeque::new();
            for entry in listing.iter() {
                if let Ok(Node::File(asset, Part::Original)) = tree.node(entry.ino)
                    && tree.photos.get(asset).is_some_and(|p| p.thumb.is_some())
                    && !tree.present(&key(asset, Part::Thumb))
                    && thumbs.len() < PREFETCH
                {
                    thumbs.push_back(asset.clone());
                }
            }
            if !thumbs.is_empty() && thumbs != tree.prefetch {
                tree.prefetch = thumbs;
                self.changed.notify_all();
            }
        }
        Ok(listing.as_ref().clone())
    }

    pub fn state(&self, ino: u64) -> Result<FileState> {
        let tree = self.tree();
        Ok(tree.state(tree.node(ino)?))
    }

    /// The rendering of the photo of `ino` (an original or a Live Photo's video) the
    /// attribute `name` (`THUMBNAIL`, `PREVIEW`) names, relative to the mount.
    pub fn rendering(&self, ino: u64, name: &str) -> Option<String> {
        let tree = self.tree();
        let Ok(Node::File(asset, Part::Original | Part::Live)) = tree.node(ino) else {
            return None;
        };
        let photo = tree.photos.get(asset)?;
        let order = match name {
            THUMBNAIL => [Part::Thumb, Part::Medium],
            PREVIEW => [Part::Medium, Part::Thumb],
            _ => return None,
        };
        let part = order
            .into_iter()
            .find(|part| resource(photo, *part).is_some())?;
        Some(format!(
            "{RENDERINGS}/{}{}",
            hash(asset),
            part.suffix().unwrap_or_default()
        ))
    }

    /// The attributes of `ino`.
    pub fn attributes(&self, ino: u64) -> Vec<&'static str> {
        let mut names = vec![crate::drive::STATE];
        if ino == ROOT {
            names.push(LIBRARY);
        }
        for name in [THUMBNAIL, PREVIEW] {
            if self.rendering(ino, name).is_some() {
                names.push(name);
            }
        }
        names
    }

    /// The parent of the folder `ino`.
    pub fn parent(&self, ino: u64) -> u64 {
        let mut tree = self.tree();
        let parent = match tree.node(ino) {
            Ok(Node::Year(_) | Node::Undated) => Node::Library,
            Ok(Node::Month(year, _)) => Node::Year(*year),
            Ok(Node::Album(_)) => Node::Albums,
            _ => Node::Root,
        };
        tree.ino(parent)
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

    /// The photo of `asset` read again from Apple, with fresh download addresses.
    fn refresh(&self, asset: &str) -> std::result::Result<SavedPhoto, Error> {
        let id = {
            let tree = self.tree();
            tree.photos
                .get(asset)
                .map(|p| p.id.clone())
                .ok_or(Error::Gone)?
        };
        let photo = SavedPhoto::from(&self.remote.call(|c| c.photo(&id, asset))?);
        self.tree().learn(photo.clone(), true);
        Ok(photo)
    }

    /// Downloads the `part` of `asset` into `out`; its addresses are asked again when they are
    /// old or Apple refuses them.
    fn fetch_into(&self, asset: &str, part: Part, out: &Path) -> std::result::Result<(), Error> {
        for attempt in 0..2 {
            let known = {
                let tree = self.tree();
                let photo = tree.photos.get(asset).cloned().ok_or(Error::Gone)?;
                let fresh = tree
                    .addresses
                    .get(asset)
                    .is_some_and(|at| at.elapsed() < ADDRESSES);
                (fresh && attempt == 0).then_some(photo)
            };
            let photo = match known {
                Some(photo) if resource(&photo, part).is_some_and(|r| !r.url.is_empty()) => photo,
                _ => self.refresh(asset)?,
            };
            let resource = resource(&photo, part).ok_or(Error::Gone)?.resource();
            let result = self.remote.call(|client| {
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(out)
                    .map_err(|_| cache_error("write"))?;
                client.download_resource(&resource, &mut file, &mut |_| {})
            });
            match result {
                Err(Error::Gone) if attempt == 0 => {
                    self.tree().addresses.remove(asset);
                }
                other => return other.map(|_| ()),
            }
        }
        Err(Error::Gone)
    }

    /// Downloads the `part` of `asset` unless it is here. Waits for a download under way.
    pub fn download(&self, asset: &str, part: Part) -> Result<()> {
        let key = key(asset, part);
        let name = {
            let mut tree = self.tree();
            loop {
                if tree.present(&key) {
                    return Ok(());
                }
                if !tree.downloading.contains(&key) {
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
            let name = match tree.index.files.get(&key).map(|l| l.content.clone()) {
                Some(name) if !name.is_empty() => name,
                _ => tree.content_name(),
            };
            tree.downloading.insert(key.clone());
            tree.failed.remove(&key);
            name
        };
        let path = self.store.content(&name);
        let part_path = path.with_extension("part");
        let result = self
            .fetch_into(asset, part, &part_path)
            .map_err(Failure::from)
            .and_then(|()| std::fs::rename(&part_path, &path).map_err(Failure::from));
        let mut tree = self.tree();
        tree.downloading.remove(&key);
        match &result {
            Ok(()) => {
                tree.index.files.insert(
                    key.clone(),
                    Local {
                        content: name,
                        present: true,
                        used: now_ms(),
                    },
                );
                self.store.save_index(&tree.index);
            }
            Err(failure) => {
                let _ = std::fs::remove_file(&part_path);
                if *failure != Failure::Offline {
                    tree.failed.insert(key.clone());
                }
                tracing::info!(errno = failure.errno(), "icloud: a photo's download failed");
            }
        }
        drop(tree);
        self.changed.notify_all();
        if result.is_ok() {
            self.free_room(Some(&key));
        }
        result
    }

    /// Opens the file `ino`, downloading it first. Returns a handle. Nothing is written here.
    pub fn open(&self, ino: u64, write: bool) -> Result<u64> {
        if write {
            return Err(Failure::ReadOnly);
        }
        let (asset, part) = match self.tree().node(ino)? {
            Node::File(asset, part) => (asset.clone(), *part),
            _ => return Err(Failure::IsFolder),
        };
        self.download(&asset, part)?;
        let key = key(&asset, part);
        let mut tree = self.tree();
        let content = tree
            .index
            .files
            .get(&key)
            .map(|l| l.content.clone())
            .ok_or(Failure::Io)?;
        let file = File::open(self.store.content(&content))?;
        if let Some(local) = tree.index.files.get_mut(&key) {
            local.used = now_ms();
        }
        tree.next_handle += 1;
        let handle = tree.next_handle;
        tree.handles.insert(
            handle,
            Handle {
                key: key.clone(),
                file: Arc::new(file),
            },
        );
        *tree.open.entry(key).or_default() += 1;
        Ok(handle)
    }

    pub fn read(&self, handle: u64, offset: u64, size: u32) -> Result<Vec<u8>> {
        let file = {
            let tree = self.tree();
            tree.handles
                .get(&handle)
                .ok_or(Failure::BadHandle)?
                .file
                .clone()
        };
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

    pub fn release(&self, handle: u64) {
        let mut tree = self.tree();
        let Some(handle) = tree.handles.remove(&handle) else {
            return;
        };
        if let Some(count) = tree.open.get_mut(&handle.key) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                tree.open.remove(&handle.key);
            }
        }
    }

    /// The originals and Live Photos' videos under `ino`, listing each folder on the way.
    fn files_under(&self, ino: u64) -> Vec<(String, Part)> {
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        let mut folders = vec![ino];
        let mut visited = HashSet::new();
        while let Some(folder) = folders.pop() {
            if !visited.insert(folder) {
                continue;
            }
            if let Ok(Node::File(asset, part)) = self.tree().node(folder).cloned() {
                if seen.insert((asset.clone(), part)) {
                    files.push((asset, part));
                }
                continue;
            }
            let Ok(entries) = self.list(folder) else {
                continue;
            };
            let tree = self.tree();
            for entry in entries {
                match tree.node(entry.ino) {
                    Ok(Node::File(asset, part)) => {
                        if seen.insert((asset.clone(), *part)) {
                            files.push((asset.clone(), *part));
                        }
                    }
                    Ok(_) => folders.push(entry.ino),
                    Err(_) => {}
                }
            }
        }
        files
    }

    /// « Télécharger maintenant »: the file, or every photo a folder holds, downloaded by the
    /// worker.
    pub fn fetch(&self, ino: u64) {
        let mut tree = self.tree();
        if let Ok(node) = tree.node(ino).cloned()
            && !tree.fetches.contains(&node)
        {
            tree.fetches.push_back(node);
        }
        drop(tree);
        self.changed.notify_all();
    }

    /// « Libérer de l'espace »: the originals and videos of the file or of what a folder holds,
    /// removed from the cache. The renderings stay: they are small, and show the photos
    /// offline.
    pub fn free_up(&self, ino: u64) -> Result<()> {
        let files = self.files_under(ino);
        let mut tree = self.tree();
        for (asset, part) in files {
            self.evict(&mut tree, &key(&asset, part));
        }
        self.store.save_index(&tree.index);
        Ok(())
    }

    /// Removes the content `key` from the cache when it can be.
    fn evict(&self, tree: &mut Tree, key: &str) -> bool {
        if tree.open.contains_key(key) || tree.downloading.contains(key) {
            return false;
        }
        let Some(local) = tree.index.files.get_mut(key) else {
            return false;
        };
        if !local.present {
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
        self.room.unwrap_or_else(|| {
            (self.store.free().saturating_add(used) / 10).clamp(MIN_ROOM, MAX_ROOM)
        })
    }

    /// Frees the oldest contents until the cache is within its room, `except` the one just
    /// downloaded.
    pub fn free_room(&self, except: Option<&str>) {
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
        let mut candidates: Vec<(i64, String, String)> = tree
            .index
            .files
            .iter()
            .filter(|(_, l)| l.present)
            .map(|(k, l)| (l.used, k.clone(), l.content.clone()))
            .collect();
        candidates.sort();
        for (_, key, content) in candidates {
            if used <= room {
                break;
            }
            if Some(key.as_str()) == except {
                continue;
            }
            let size = std::fs::metadata(self.store.content(&content)).map_or(0, |m| m.len());
            if self.evict(&mut tree, &key) {
                used = used.saturating_sub(size);
            }
        }
        self.store.save_index(&tree.index);
    }

    /// Does one thing the worker has to do: a download asked, the library's check, a
    /// thumbnail. Returns false when there is nothing to do now.
    fn work_once(&self, stop: &AtomicBool) -> bool {
        if !self.remote.online() {
            return false;
        }
        let (fetch, due, thumb) = {
            let mut tree = self.tree();
            let fetch = tree.fetches.pop_front();
            let due = tree.checked.is_none_or(|at| at.elapsed() >= CHECK);
            let thumb = match (&fetch, due) {
                (None, false) => tree.prefetch.pop_front(),
                _ => None,
            };
            (fetch, due, thumb)
        };
        if let Some(node) = fetch {
            match node {
                Node::File(asset, part) => {
                    if let Err(failure) = self.download(&asset, part) {
                        tracing::info!(errno = failure.errno(), "icloud: a download asked failed");
                    }
                }
                folder => {
                    let ino = self.tree().ino(folder);
                    let files: Vec<Node> = self
                        .files_under(ino)
                        .into_iter()
                        .map(|(asset, part)| Node::File(asset, part))
                        .collect();
                    let mut tree = self.tree();
                    for file in files.into_iter().rev() {
                        if !tree.fetches.contains(&file) {
                            tree.fetches.push_front(file);
                        }
                    }
                }
            }
            return true;
        }
        if due {
            self.refresh_library(stop);
            return true;
        }
        match thumb {
            Some(asset) => {
                let _ = self.download(&asset, Part::Thumb);
                true
            }
            None => false,
        }
    }

    /// The worker: walks the library, downloads what is asked and the thumbnails of the folder
    /// opened, until `stop`.
    pub fn work(&self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            if !self.work_once(stop) {
                let tree = self.tree();
                let _ = self
                    .changed
                    .wait_timeout(tree, Duration::from_secs(1))
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    /// Does everything waiting now (the tests): the library's check, the downloads asked, the
    /// thumbnails.
    pub fn settle_now(&self) {
        let stop = AtomicBool::new(false);
        while self.work_once(&stop) {}
    }

    /// The library is checked again at the worker's next turn (the tests).
    pub fn check_now(&self) {
        let mut tree = self.tree();
        tree.checked = None;
        tree.albums_listed = None;
        for list in tree.lists.values_mut() {
            list.listed = None;
        }
    }

    /// Where the content of `ino` is in the cache, when it is there (the tests).
    pub fn content_path(&self, ino: u64) -> Option<PathBuf> {
        let tree = self.tree();
        let Ok(Node::File(asset, part)) = tree.node(ino) else {
            return None;
        };
        let local = tree.index.files.get(&key(asset, *part))?;
        (local.present && !local.content.is_empty()).then(|| self.store.content(&local.content))
    }
}

fn folder(ino: u64, modified: i64) -> Attr {
    Attr {
        ino,
        folder: true,
        size: 0,
        modified,
        present: false,
    }
}

/// The cache failed under a call to Apple.
fn cache_error(code: &str) -> Error {
    Error::Unexpected(icloud::Unexpected {
        step: "cache",
        status: 0,
        code: code.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_months_sort_by_name_and_the_states_are_told() {
        let names = Names::from_texts();
        assert_eq!(names.month(2026, 12), "2026-12 décembre");
        assert_eq!(names.month(2026, 1), "2026-01 janvier");
        assert!(names.month(2026, 2) < names.month(2026, 10));
        assert_eq!(LibraryState::Unknown.id(), "");
        assert_eq!(
            LibraryState::Loading {
                done: 100,
                total: 250
            }
            .id(),
            "loading:100/250"
        );
        assert_eq!(hash("ASSET-1").len(), 32);
        assert_eq!(key("ASSET-1", Part::Live), "ASSET-1/live");
    }
}
