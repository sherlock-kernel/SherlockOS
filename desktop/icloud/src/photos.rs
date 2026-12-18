//! iCloud Photos' calls (lot IC-08, ADR 0077): CloudKit's `ckdatabasews`, database
//! `com.apple.photos.cloud`, zone `PrimarySync`, as pyicloud's `services/photos` and icloudpd's
//! `pyicloud_ipd/services/photos.py` make them. `CheckIndexingState` says whether the library is
//! ready; `records/query` lists the user's albums (`CPLAlbumByPositionLive`, folders walked) and
//! the photos of the library (`CPLAssetAndMasterByAssetDateWithoutHiddenOrDeleted`), of a smart
//! album (`CPLAssetAndMasterInSmartAlbumByAssetDate` and its `smartAlbum` filter) or of an album
//! (`CPLContainerRelationLiveByAssetDate` and its `parentId`); `internal/records/query/batch`
//! counts them (`HyperionIndexCountLookup`); `records/lookup` reads a photo again, with fresh
//! download addresses.
//!
//! A photo is two records: the master (the original file: its name, its type, its resources)
//! and the asset (the dates, the favourite, the edits). Each resource has a download address that
//! expires. Everything is untrusted: answers bounded before they are parsed, names cleaned into
//! file names, identifiers plain, sizes, dimensions and dates bounded, every address checked. A
//! download is written within the size Apple gave, without a cookie.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Write;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};

use crate::auth::Client;
use crate::clean;
use crate::error::Error;
use crate::http::{Endpoints, Method};

/// The database and the zone of the user's library.
pub const DATABASE: &str = "com.apple.photos.cloud";
pub const ZONE: &str = "PrimarySync";

/// The longest answer read: a page of photos, a page of albums, the counts.
const MAX_ANSWER: usize = 4 * 1024 * 1024;
/// The most photos in a page (pyicloud's).
pub const MAX_PAGE: usize = 100;
/// The most user's albums kept, the most folders walked, the most pages of albums read.
pub const MAX_ALBUMS: usize = 10_000;
const MAX_FOLDERS: usize = 1_000;
const MAX_ALBUM_PAGES: usize = 100;
/// The most counts asked in one batch.
const MAX_BATCH: usize = 20;
/// The largest count believed.
const MAX_COUNT: u64 = 1_000_000_000;
/// The largest resource: iCloud's 50 GB, as Drive's files.
pub const MAX_SIZE: u64 = crate::drive::MAX_SIZE;
/// The largest width or height believed.
const MAX_DIMENSION: u64 = 1_000_000;
/// The longest name, encoded, and the longest download address read.
const MAX_ENCODED_NAME: usize = 2048;
const MAX_URL: usize = 4096;
/// `CheckIndexingState` is asked this many times: Apple may say `RUNNING` once for a library
/// that is ready (icloudpd 1387).
const INDEXING_TRIES: usize = 3;
/// The dates believed, in seconds: from 1900 (a scanned photo) to 9999.
const EARLIEST: i64 = -2_208_988_800;
const LATEST: i64 = 253_402_300_799;

/// The album records that are not albums: the roots of the tree.
const ROOT_FOLDERS: [&str; 2] = ["----Root-Folder----", "----Project-Root-Folder----"];
/// `albumType`: an album holds photos, a folder holds albums.
const ALBUM_TYPE: i64 = 0;
const FOLDER_TYPE: i64 = 3;

/// What Apple is asked of each record: what `Photo` keeps, nothing more.
const DESIRED_KEYS: [&str; 34] = [
    "recordName",
    "recordType",
    "recordChangeTag",
    "masterRef",
    "filenameEnc",
    "itemType",
    "assetDate",
    "addedDate",
    "isFavorite",
    "isHidden",
    "isDeleted",
    "resOriginalRes",
    "resOriginalFileType",
    "resOriginalWidth",
    "resOriginalHeight",
    "resOriginalVidComplRes",
    "resOriginalVidComplFileType",
    "resOriginalVidComplWidth",
    "resOriginalVidComplHeight",
    "resJPEGFullRes",
    "resJPEGFullFileType",
    "resJPEGFullWidth",
    "resJPEGFullHeight",
    "resJPEGMedRes",
    "resJPEGMedFileType",
    "resJPEGMedWidth",
    "resJPEGMedHeight",
    "resJPEGThumbRes",
    "resJPEGThumbFileType",
    "resJPEGThumbWidth",
    "resJPEGThumbHeight",
    "adjustmentType",
    "duration",
    "assetSubtypeV2",
];

/// What an album is. The smart albums are Apple's; `User` is one the user made. « Masquées »
/// and « Supprimés récemment » are left out: the first is locked on the iPhone, the second is
/// iCloud's trash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AlbumKind {
    /// Every photo but the hidden and the deleted ones.
    Library,
    Favorites,
    Videos,
    LivePhotos,
    Screenshots,
    Panoramas,
    SlowMotion,
    TimeLapse,
    Bursts,
    User,
}

impl AlbumKind {
    /// The smart albums, in the order the Photos app shows them.
    pub const SMART: [AlbumKind; 9] = [
        Self::Library,
        Self::Favorites,
        Self::Videos,
        Self::LivePhotos,
        Self::Screenshots,
        Self::Panoramas,
        Self::SlowMotion,
        Self::TimeLapse,
        Self::Bursts,
    ];

    /// Apple's index of the album's photos: what `HyperionIndexCountLookup` counts. A smart
    /// album's is its identifier too.
    fn index(self) -> &'static str {
        match self {
            Self::Library => "CPLAssetByAssetDateWithoutHiddenOrDeleted",
            Self::Favorites => "CPLAssetInSmartAlbumByAssetDate:Favorite",
            Self::Videos => "CPLAssetInSmartAlbumByAssetDate:Video",
            Self::LivePhotos => "CPLAssetInSmartAlbumByAssetDate:Live",
            Self::Screenshots => "CPLAssetInSmartAlbumByAssetDate:Screenshot",
            Self::Panoramas => "CPLAssetInSmartAlbumByAssetDate:Panorama",
            Self::SlowMotion => "CPLAssetInSmartAlbumByAssetDate:Slomo",
            Self::TimeLapse => "CPLAssetInSmartAlbumByAssetDate:Timelapse",
            Self::Bursts => "CPLAssetBurstStackAssetByAssetDate",
            Self::User => "CPLContainerRelationNotDeletedByAssetDate",
        }
    }

    /// The record type of the album's list.
    fn list(self) -> &'static str {
        match self {
            Self::Library => "CPLAssetAndMasterByAssetDateWithoutHiddenOrDeleted",
            Self::Bursts => "CPLBurstStackAssetAndMasterByAssetDate",
            Self::User => "CPLContainerRelationLiveByAssetDate",
            _ => "CPLAssetAndMasterInSmartAlbumByAssetDate",
        }
    }

    /// The `smartAlbum` filter of a smart album's list.
    fn smart_album(self) -> Option<&'static str> {
        Some(match self {
            Self::Favorites => "FAVORITE",
            Self::Videos => "VIDEO",
            Self::LivePhotos => "LIVE",
            Self::Screenshots => "SCREENSHOT",
            Self::Panoramas => "PANORAMA",
            Self::SlowMotion => "SLOMO",
            Self::TimeLapse => "TIMELAPSE",
            _ => return None,
        })
    }

    /// Apple's English name of a smart album (pyicloud's `SmartAlbumEnum`); an interface names
    /// it from its kind, in the user's language.
    fn apple_name(self) -> &'static str {
        match self {
            Self::Library => "Library",
            Self::Favorites => "Favorites",
            Self::Videos => "Videos",
            Self::LivePhotos => "Live",
            Self::Screenshots => "Screenshots",
            Self::Panoramas => "Panoramas",
            Self::SlowMotion => "Slo-mo",
            Self::TimeLapse => "Time-lapse",
            Self::Bursts => "Bursts",
            Self::User => "",
        }
    }
}

/// An album of the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Album {
    /// A smart album's index (`CPLAssetInSmartAlbumByAssetDate:Favorite`), a user's album's
    /// record name.
    pub id: String,
    /// A user's album's name, cleaned into a file name (`clean::file_name`); a smart album's
    /// English name at Apple (`Favorites`).
    pub name: String,
    pub kind: AlbumKind,
    /// How many photos it holds, when Apple said.
    pub count: Option<u64>,
}

impl Album {
    /// The smart album `kind`, not counted yet; `None` for `User`.
    pub fn smart(kind: AlbumKind) -> Option<Self> {
        (kind != AlbumKind::User).then(|| Self {
            id: kind.index().to_owned(),
            name: kind.apple_name().to_owned(),
            kind,
            count: None,
        })
    }

    /// What `HyperionIndexCountLookup` counts for it.
    fn count_index(&self) -> String {
        match self.kind {
            AlbumKind::User => format!("{}:{}", self.kind.index(), self.id),
            kind => kind.index().to_owned(),
        }
    }
}

/// A photo or a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoKind {
    Photo,
    Video,
}

/// A file of a photo at Apple: the original, the Live Photo's video, a rendering.
#[derive(Clone, PartialEq, Eq)]
pub struct Resource {
    /// Its file name: the photo's name with the resource's own extension (`IMG_0042.MOV` for a
    /// Live Photo's video, `IMG_0042.JPG` for a rendering).
    pub name: String,
    /// The download address: checked, and good for a while only (`Client::photo` gives fresh
    /// ones).
    pub url: String,
    pub size: u64,
    /// Apple's type (`public.heic`, `com.apple.quicktime-movie`), empty when it gave none.
    pub uti: String,
    /// In pixels, 0 when Apple did not say.
    pub width: u32,
    pub height: u32,
}

impl std::fmt::Debug for Resource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The address is signed: it opens the file to whoever has it.
        f.debug_struct("Resource")
            .field("name", &self.name)
            .field("size", &self.size)
            .field("uti", &self.uti)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// A photo of the library, cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    /// The master's record name: the photo's identifier.
    pub id: String,
    /// The asset's record name.
    pub asset: String,
    /// Its file name, from Apple's (`IMG_0042.HEIC`), cleaned; made of the identifier and the
    /// type's extension when Apple gave none.
    pub name: String,
    pub kind: PhotoKind,
    /// When it was taken (`assetDate`) and added to the library (`addedDate`), in seconds since
    /// the epoch; 0 when Apple did not say.
    pub created: i64,
    pub added: i64,
    pub favorite: bool,
    /// The original's, in pixels.
    pub width: u32,
    pub height: u32,
    /// The original file.
    pub original: Resource,
    /// A Live Photo's video (`resOriginalVidCompl`).
    pub live: Option<Resource>,
    /// The edited rendering (`resJPEGFull`), when the photo was edited.
    pub edited: Option<Resource>,
    /// Apple's JPEG renderings: medium (`resJPEGMed`) and thumbnail (`resJPEGThumb`).
    pub medium: Option<Resource>,
    pub thumb: Option<Resource>,
}

/// A page of an album's photos, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub photos: Vec<Photo>,
    /// How many photos the album holds.
    pub total: u64,
    /// The offset of the next page, `None` after the last one.
    pub next: Option<u64>,
}

/// The zone of every call.
fn zone() -> Value {
    json!({"zoneName": ZONE})
}

fn string_filter(name: &str, value: &str) -> Value {
    json!({"fieldName": name, "comparator": "EQUALS", "fieldValue": {"type": "STRING", "value": value}})
}

/// A field's value of a record.
fn field<'a>(record: &'a Value, name: &str) -> Option<&'a Value> {
    record.get("fields")?.get(name)?.get("value")
}

/// A number Apple sent as a number or as text.
fn number(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

/// A flag Apple sent as 1, 0 or a boolean.
fn flag(record: &Value, name: &str) -> bool {
    field(record, name).and_then(number) == Some(1)
}

fn text<'a>(record: &'a Value, name: &str) -> &'a str {
    record.get(name).and_then(Value::as_str).unwrap_or("")
}

/// A date in milliseconds, in seconds; 0 outside the years 1900 to 9999.
fn date(record: &Value, name: &str) -> i64 {
    field(record, name)
        .and_then(number)
        .map(|ms| ms.div_euclid(1000))
        .filter(|s| (EARLIEST..=LATEST).contains(s))
        .unwrap_or(0)
}

fn dimension(value: Option<&Value>) -> u32 {
    value
        .and_then(number)
        .and_then(|n| u64::try_from(n).ok())
        .filter(|n| *n <= MAX_DIMENSION)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

/// A type of Apple's (`public.heic`), kept when it is plain.
fn uti(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .filter(|t| {
            t.len() <= 128
                && t.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        })
        .unwrap_or("")
        .to_owned()
}

/// The extension of a type (icloudpd's `ITEM_TYPE_EXTENSIONS`).
fn extension(uti: &str) -> Option<&'static str> {
    Some(match uti {
        "public.heic" => "HEIC",
        "public.heif" => "HEIF",
        "public.jpeg" => "JPG",
        "public.png" => "PNG",
        "public.jpeg-xl" => "JXL",
        "com.compuserve.gif" => "GIF",
        "public.tiff" => "TIFF",
        "com.apple.quicktime-movie" => "MOV",
        "public.mpeg-4" => "MP4",
        "com.adobe.raw-image" => "DNG",
        "com.canon.cr2-raw-image" => "CR2",
        "com.canon.cr3-raw-image" => "CR3",
        "com.sony.arw-raw-image" => "ARW",
        "com.fuji.raw-image" => "RAF",
        "com.nikon.raw-image" => "NEF",
        "com.olympus.raw-image" => "ORF",
        "com.panasonic.rw2-raw-image" => "RW2",
        _ => return None,
    })
}

/// Whether a photo of this type and name is a video.
fn is_video(uti: &str, name: &str) -> bool {
    match uti {
        "com.apple.quicktime-movie" | "public.mpeg-4" | "public.movie" | "public.avi" => true,
        _ if extension(uti).is_some() => false,
        _ => {
            let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
            matches!(ext.as_deref(), Some("mov" | "mp4" | "m4v" | "avi"))
        }
    }
}

/// The name Apple gave the original (`filenameEnc`: Base64 of UTF-8, or text), cleaned.
fn original_name(master: &Value) -> Option<String> {
    let encoded = master.get("fields")?.get("filenameEnc")?;
    let value = encoded
        .get("value")?
        .as_str()
        .filter(|v| v.len() <= MAX_ENCODED_NAME)?;
    let raw = if encoded.get("type").and_then(Value::as_str) == Some("STRING") {
        value.to_owned()
    } else {
        String::from_utf8(B64.decode(value).ok()?).ok()?
    };
    clean::file_name(&raw, "")
}

/// A file name from the identifier and the type, when Apple gave none (icloudpd's).
fn fallback_name(id: &str, uti: &str, video: bool) -> String {
    let stem: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(12)
        .collect();
    let ext = extension(uti).unwrap_or(if video { "MOV" } else { "JPG" });
    format!("{stem}.{ext}")
}

/// The resource `prefix` (`resOriginal`, `resJPEGThumb`…) of the first of `records` that has it
/// (the asset, then the master, as icloudpd looks); named `stem` and its type's extension,
/// `default` without one. `None` when its address is not Apple's or its size past the bound.
fn resource(
    endpoints: &Endpoints,
    records: &[&Value],
    prefix: &str,
    stem: &str,
    default: &str,
) -> Option<Resource> {
    let res = format!("{prefix}Res");
    let record = records.iter().find(|r| field(r, &res).is_some())?;
    let value = field(record, &res)?;
    let url = value
        .get("downloadURL")
        .and_then(Value::as_str)
        .filter(|u| u.len() <= MAX_URL && endpoints.allows(u))?
        .to_owned();
    let size = value
        .get("size")
        .and_then(number)
        .and_then(|n| u64::try_from(n).ok())
        .filter(|n| *n <= MAX_SIZE)?;
    let uti = uti(field(record, &format!("{prefix}FileType")));
    let name = clean::file_name(stem, extension(&uti).unwrap_or(default))?;
    Some(Resource {
        name,
        url,
        size,
        uti,
        width: dimension(field(record, &format!("{prefix}Width"))),
        height: dimension(field(record, &format!("{prefix}Height"))),
    })
}

/// A photo from its master and its asset; `None` when it cannot be shown: no original, a bad
/// identifier, hidden or deleted.
fn photo_of(endpoints: &Endpoints, master: &Value, asset: &Value) -> Option<Photo> {
    let id = clean::identifier(text(master, "recordName"))?;
    let asset_id = clean::identifier(text(asset, "recordName"))?;
    if flag(asset, "isHidden") || flag(asset, "isDeleted") || flag(master, "isDeleted") {
        return None;
    }
    let item_type = uti(field(master, "itemType"));
    let named = original_name(master);
    let video = is_video(&item_type, named.as_deref().unwrap_or(""));
    let name = named.unwrap_or_else(|| fallback_name(&id, &item_type, video));
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
        _ => name.clone(),
    };
    let both = [asset, master];
    let mut original = resource(endpoints, &both, "resOriginal", &stem, "")?;
    // The original keeps Apple's name, whatever its type says.
    original.name = name.clone();
    let rendering = |prefix: &str| resource(endpoints, &both, prefix, &stem, "JPG");
    Some(Photo {
        id,
        asset: asset_id,
        kind: if video {
            PhotoKind::Video
        } else {
            PhotoKind::Photo
        },
        created: date(asset, "assetDate"),
        added: date(asset, "addedDate"),
        favorite: flag(asset, "isFavorite"),
        width: dimension(field(master, "resOriginalWidth")).max(original.width),
        height: dimension(field(master, "resOriginalHeight")).max(original.height),
        live: if video {
            None
        } else {
            resource(endpoints, &both, "resOriginalVidCompl", &stem, "MOV")
        },
        // The edit is the asset's: a master's full rendering is not one.
        edited: if video {
            None
        } else {
            resource(endpoints, &[asset], "resJPEGFull", &stem, "JPG")
        },
        medium: rendering("resJPEGMed"),
        thumb: rendering("resJPEGThumb"),
        original,
        name,
    })
}

/// The records of an answer.
fn records(answer: &Value) -> &[Value] {
    answer
        .get("records")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// The photos of a page of records, in Apple's order, `take` at most. Several assets may share
/// one master (a duplicate): each asset is a photo.
fn page_photos(endpoints: &Endpoints, records: &[Value], take: usize) -> Vec<Photo> {
    let masters: BTreeMap<&str, &Value> = records
        .iter()
        .filter(|r| text(r, "recordType") == "CPLMaster")
        .map(|r| (text(r, "recordName"), r))
        .collect();
    records
        .iter()
        .filter(|r| text(r, "recordType") == "CPLAsset")
        .take(take)
        .filter_map(|asset| {
            let master = field(asset, "masterRef")
                .and_then(|m| m.get("recordName"))
                .and_then(Value::as_str)
                .and_then(|name| masters.get(name))?;
            photo_of(endpoints, master, asset)
        })
        .collect()
}

impl Client {
    /// The address of `path` in the private database of Photos, with iCloud.com's query.
    fn photos_url(&self, path: &str) -> Result<String, Error> {
        let base = self.service("ckdatabasews").ok_or(Error::NoService)?;
        Ok(format!(
            "{base}/database/1/{DATABASE}/production/private/{path}?remapEnums=true&getCurrentSyncToken=true&{}",
            self.client_params()
        ))
    }

    fn photos_call(&mut self, step: &'static str, path: &str, body: Value) -> Result<Value, Error> {
        let url = self.photos_url(path)?;
        self.service_call(step, Method::Post, url, Some(body), MAX_ANSWER)
    }

    /// Whether the library is ready: `CheckIndexingState` says `FINISHED`. `Indexing` when it
    /// does not, after a few tries.
    pub fn photos_ready(&mut self) -> Result<(), Error> {
        let body = json!({"query": {"recordType": "CheckIndexingState"}, "zoneID": zone()});
        for _ in 0..INDEXING_TRIES {
            let answer = self.photos_call("CheckIndexingState", "records/query", body.clone())?;
            let state = records(&answer)
                .first()
                .and_then(|r| field(r, "state"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if state == "FINISHED" {
                return Ok(());
            }
            tracing::info!(finished = false, "photos: library indexing");
        }
        Err(Error::Indexing)
    }

    /// The albums: the smart ones (`AlbumKind::SMART`) then the user's, in Apple's order, the
    /// albums of folders with the others (a folder itself is not listed), each counted. Asks
    /// first whether the library is ready (`Indexing` when it is not).
    pub fn photo_albums(&mut self) -> Result<Vec<Album>, Error> {
        self.photos_ready()?;
        let mut albums: Vec<Album> = AlbumKind::SMART
            .iter()
            .filter_map(|kind| Album::smart(*kind))
            .collect();
        albums.extend(self.user_albums()?);
        self.count_albums(&mut albums)?;
        Ok(albums)
    }

    /// The user's albums, folders walked one level at a time (icloudpd's `_fetch_folders`).
    fn user_albums(&mut self) -> Result<Vec<Album>, Error> {
        let mut albums: Vec<Album> = Vec::new();
        let mut known = BTreeSet::new();
        let mut folders = BTreeSet::new();
        let mut pending: VecDeque<Option<String>> = VecDeque::from([None]);
        let mut pages = 0;
        while let Some(parent) = pending.pop_front() {
            let mut marker: Option<String> = None;
            let mut markers = BTreeSet::new();
            loop {
                pages += 1;
                if pages > MAX_ALBUM_PAGES {
                    return Ok(albums);
                }
                let mut query = json!({"recordType": "CPLAlbumByPositionLive"});
                if let Some(parent) = &parent {
                    query["filterBy"] = json!([string_filter("parentId", parent)]);
                }
                let mut body = json!({"query": query, "zoneID": zone()});
                if let Some(marker) = &marker {
                    body["continuationMarker"] = json!(marker);
                }
                let answer = self.photos_call("CPLAlbumByPositionLive", "records/query", body)?;
                for record in records(&answer) {
                    let Some(id) = clean::identifier(text(record, "recordName")) else {
                        continue;
                    };
                    if ROOT_FOLDERS.contains(&id.as_str()) || flag(record, "isDeleted") {
                        continue;
                    }
                    let kind = field(record, "albumType")
                        .and_then(number)
                        .unwrap_or(ALBUM_TYPE);
                    if kind == FOLDER_TYPE {
                        if folders.len() < MAX_FOLDERS && folders.insert(id.clone()) {
                            pending.push_back(Some(id));
                        }
                        continue;
                    }
                    // A smart album of the user's (6) has rules, not photos of its own.
                    if kind != ALBUM_TYPE || albums.len() >= MAX_ALBUMS || known.contains(&id) {
                        continue;
                    }
                    let Some(name) = field(record, "albumNameEnc")
                        .and_then(Value::as_str)
                        .filter(|v| v.len() <= MAX_ENCODED_NAME)
                        .and_then(|v| B64.decode(v).ok())
                        .and_then(|bytes| String::from_utf8(bytes).ok())
                        .and_then(|name| clean::file_name(&name, ""))
                    else {
                        continue;
                    };
                    known.insert(id.clone());
                    albums.push(Album {
                        id,
                        name,
                        kind: AlbumKind::User,
                        count: None,
                    });
                }
                // A marker seen before would only give the same page again.
                match answer
                    .get("continuationMarker")
                    .and_then(Value::as_str)
                    .filter(|m| !m.is_empty() && m.len() <= MAX_URL)
                {
                    Some(next) if markers.insert(next.to_owned()) => {
                        marker = Some(next.to_owned());
                    }
                    _ => break,
                }
            }
        }
        Ok(albums)
    }

    /// Counts `albums` (`HyperionIndexCountLookup`), a batch for up to 20 of them. An album
    /// Apple does not count keeps `None`.
    fn count_albums(&mut self, albums: &mut [Album]) -> Result<(), Error> {
        for chunk in albums.chunks_mut(MAX_BATCH) {
            let batch: Vec<Value> = chunk
                .iter()
                .map(|album| {
                    json!({
                        "resultsLimit": 1,
                        "query": {
                            "filterBy": {
                                "fieldName": "indexCountID",
                                "fieldValue": {"type": "STRING_LIST", "value": [album.count_index()]},
                                "comparator": "IN",
                            },
                            "recordType": "HyperionIndexCountLookup",
                        },
                        "zoneWide": true,
                        "zoneID": zone(),
                    })
                })
                .collect();
            let answer = self.photos_call(
                "HyperionIndexCountLookup",
                "internal/records/query/batch",
                json!({"batch": batch}),
            )?;
            let counted = answer
                .get("batch")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            for (album, result) in chunk.iter_mut().zip(counted) {
                album.count = records(result)
                    .first()
                    .and_then(|r| field(r, "itemCount"))
                    .and_then(number)
                    .and_then(|n| u64::try_from(n).ok())
                    .map(|n| n.min(MAX_COUNT));
            }
        }
        Ok(())
    }

    /// How many photos `album` holds.
    pub fn photo_count(&mut self, album: &Album) -> Result<u64, Error> {
        let mut one = [album.clone()];
        self.count_albums(&mut one)?;
        one[0]
            .count
            .ok_or(Error::unexpected("HyperionIndexCountLookup", 200, "count"))
    }

    /// `limit` photos of `album` (100 at most) from `offset`, newest first; the album is
    /// counted first when its count is not known. Apple's lists go from the oldest: the page is
    /// asked from the other end and turned around. Photos that cannot be shown (no original,
    /// hidden, a bad identifier) are left out, so a page may be shorter than `limit` before the
    /// last one.
    pub fn photos(&mut self, album: &Album, offset: u64, limit: usize) -> Result<Page, Error> {
        if album.kind == AlbumKind::User && clean::identifier(&album.id).is_none() {
            return Err(Error::unexpected("records/query", 0, "album"));
        }
        let limit = limit.clamp(1, MAX_PAGE) as u64;
        let total = match album.count {
            Some(count) => count.min(MAX_COUNT),
            None => self.photo_count(album)?,
        };
        if offset >= total {
            return Ok(Page {
                photos: Vec::new(),
                total,
                next: None,
            });
        }
        // Ranks counted from the oldest: the page is [start, end).
        let end = total - offset;
        let start = end.saturating_sub(limit);
        let take = usize::try_from(end - start).unwrap_or(MAX_PAGE);
        let mut filters = vec![
            json!({"fieldName": "startRank", "fieldValue": {"type": "INT64", "value": start}, "comparator": "EQUALS"}),
            string_filter("direction", "ASCENDING"),
        ];
        if let Some(smart) = album.kind.smart_album() {
            filters.push(string_filter("smartAlbum", smart));
        }
        // An album's list has a relation record besides each asset and master.
        let per = if album.kind == AlbumKind::User {
            filters.push(string_filter("parentId", &album.id));
            3
        } else {
            2
        };
        let body = json!({
            "query": {"recordType": album.kind.list(), "filterBy": filters},
            "resultsLimit": take * per,
            "desiredKeys": DESIRED_KEYS.as_slice(),
            "zoneID": zone(),
        });
        let answer = self.photos_call("records/query", "records/query", body)?;
        let mut photos = page_photos(self.endpoints(), records(&answer), take);
        photos.reverse();
        Ok(Page {
            photos,
            total,
            next: (offset + limit < total).then_some(offset + limit),
        })
    }

    /// The photo `id` (its master) and `asset` read again (`records/lookup`), with fresh
    /// download addresses. `Gone` when it was deleted or hidden meanwhile.
    pub fn photo(&mut self, id: &str, asset: &str) -> Result<Photo, Error> {
        let (Some(id), Some(asset)) = (clean::identifier(id), clean::identifier(asset)) else {
            return Err(Error::unexpected("records/lookup", 0, "arguments"));
        };
        let body = json!({
            "records": [{"recordName": asset}, {"recordName": id}],
            "zoneID": zone(),
            "desiredKeys": DESIRED_KEYS.as_slice(),
        });
        let answer = self.photos_call("records/lookup", "records/lookup", body)?;
        let found = records(&answer);
        if found
            .iter()
            .any(|r| text(r, "serverErrorCode") == "NOT_FOUND")
        {
            return Err(Error::Gone);
        }
        let named = |kind: &str, name: &str| {
            found
                .iter()
                .find(|r| text(r, "recordType") == kind && text(r, "recordName") == name)
        };
        let (Some(master), Some(record)) = (named("CPLMaster", &id), named("CPLAsset", &asset))
        else {
            return Err(Error::Gone);
        };
        let of = field(record, "masterRef")
            .and_then(|m| m.get("recordName"))
            .and_then(Value::as_str);
        if of != Some(id.as_str()) {
            return Err(Error::unexpected("records/lookup", 200, "master"));
        }
        photo_of(self.endpoints(), master, record).ok_or(Error::Gone)
    }

    /// Downloads `resource` into `out`, calling `progress` with the bytes written so far;
    /// returns the size written, which is Apple's. An address refused (it expired, or the photo
    /// is gone) is `Gone`: `Client::photo` gives fresh ones, or says it is gone.
    pub fn download_resource(
        &mut self,
        resource: &Resource,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64, Error> {
        self.fetch(
            "photo download",
            resource.url.clone(),
            resource.size,
            out,
            progress,
            resource_failure,
        )
    }
}

/// The case of a refused download: its signed address, not the session, is the matter.
fn resource_failure(step: &'static str, status: u16, _body: &[u8]) -> Error {
    match status {
        401 | 403 | 404 | 410 => Error::Gone,
        429 | 503 => Error::Refused,
        _ => Error::unexpected(step, status, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoints() -> Endpoints {
        Endpoints::apple()
    }

    fn master(fields: Value) -> Value {
        json!({"recordName": "MASTER-1", "recordType": "CPLMaster", "fields": fields})
    }

    fn asset(fields: Value) -> Value {
        json!({"recordName": "ASSET-1", "recordType": "CPLAsset", "fields": fields})
    }

    fn res(url: &str, size: u64) -> Value {
        json!({"value": {"size": size, "downloadURL": url, "fileChecksum": "x"}})
    }

    const URL: &str = "https://cvws.icloud-content.com/B/abc/${f}?o=1";

    #[test]
    fn a_live_photo_is_its_heic_and_its_mov() {
        let m = master(json!({
            "filenameEnc": {"value": B64.encode("IMG_0042.HEIC"), "type": "ENCRYPTED_BYTES"},
            "itemType": {"value": "public.heic"},
            "resOriginalRes": res(URL, 3_456_789),
            "resOriginalFileType": {"value": "public.heic"},
            "resOriginalWidth": {"value": 4032},
            "resOriginalHeight": {"value": 3024},
            "resOriginalVidComplRes": res(URL, 456_789),
            "resOriginalVidComplFileType": {"value": "com.apple.quicktime-movie"},
            "resJPEGThumbRes": res(URL, 12_345),
            "resJPEGThumbFileType": {"value": "public.jpeg"},
            "resJPEGFullRes": res(URL, 1),
        }));
        let a = asset(json!({
            "masterRef": {"value": {"recordName": "MASTER-1"}},
            "assetDate": {"value": 1_797_586_200_123_i64},
            "addedDate": {"value": 1_797_586_300_000_i64},
            "isFavorite": {"value": 1},
        }));
        let photo = photo_of(&endpoints(), &m, &a).expect("photo");
        assert_eq!(photo.name, "IMG_0042.HEIC");
        assert_eq!(
            (photo.kind, photo.width, photo.height),
            (PhotoKind::Photo, 4032, 3024)
        );
        assert_eq!((photo.created, photo.added), (1_797_586_200, 1_797_586_300));
        assert!(photo.favorite);
        assert_eq!(photo.original.size, 3_456_789);
        let live = photo.live.expect("live");
        assert_eq!((live.name.as_str(), live.size), ("IMG_0042.MOV", 456_789));
        assert_eq!(photo.thumb.expect("thumb").name, "IMG_0042.JPG");
        // A full rendering on the master is not an edit.
        assert_eq!(photo.edited, None);
        assert!(!format!("{:?}", photo.original).contains("icloud-content"));
    }

    #[test]
    fn what_cannot_be_shown_is_left_out_and_names_fall_back() {
        let ok = asset(json!({"masterRef": {"value": {"recordName": "MASTER-1"}}}));
        // No name: the identifier and the type's extension.
        let unnamed = master(json!({
            "itemType": {"value": "com.apple.quicktime-movie"},
            "resOriginalRes": res(URL, 10),
        }));
        let photo = photo_of(&endpoints(), &unnamed, &ok).expect("photo");
        assert_eq!(photo.name, "MASTER_1.MOV");
        assert_eq!(photo.kind, PhotoKind::Video);
        // A name as text, with a `/`.
        let text_name = master(json!({
            "filenameEnc": {"value": "a/b.JPG", "type": "STRING"},
            "resOriginalRes": res(URL, 10),
        }));
        assert_eq!(
            photo_of(&endpoints(), &text_name, &ok).expect("photo").name,
            "a\u{2215}b.JPG"
        );
        // No original, an address off Apple's hosts, a size past the bound.
        for bad in [
            json!({}),
            json!({"resOriginalRes": res("https://evil.example.org/x", 10)}),
            json!({"resOriginalRes": res("http://cvws.icloud-content.com/x", 10)}),
            json!({"resOriginalRes": res(URL, MAX_SIZE + 1)}),
        ] {
            assert!(
                photo_of(&endpoints(), &master(bad.clone()), &ok).is_none(),
                "{bad}"
            );
        }
        // Hidden or deleted.
        let good = master(json!({"resOriginalRes": res(URL, 10)}));
        for hidden in ["isHidden", "isDeleted"] {
            let mut fields = json!({"masterRef": {"value": {"recordName": "MASTER-1"}}});
            fields[hidden] = json!({"value": 1});
            assert!(photo_of(&endpoints(), &good, &asset(fields)).is_none());
        }
        // A bad identifier.
        let mut slash = good.clone();
        slash["recordName"] = json!("MASTER/1");
        assert!(photo_of(&endpoints(), &slash, &ok).is_none());
    }

    #[test]
    fn dates_and_dimensions_are_bounded() {
        let at = |ms: Value| asset(json!({"assetDate": {"value": ms}}));
        assert_eq!(date(&at(json!(0)), "assetDate"), 0);
        assert_eq!(date(&at(json!(-1_000)), "assetDate"), -1);
        assert_eq!(date(&at(json!(i64::MAX)), "assetDate"), 0);
        assert_eq!(date(&at(json!(i64::MIN)), "assetDate"), 0);
        assert_eq!(
            date(&at(json!("1797586200000")), "assetDate"),
            1_797_586_200
        );
        assert_eq!(dimension(Some(&json!(4032))), 4032);
        assert_eq!(dimension(Some(&json!(-1))), 0);
        assert_eq!(dimension(Some(&json!(u64::MAX))), 0);
    }

    #[test]
    fn each_album_counts_in_its_index() {
        let favorites = Album::smart(AlbumKind::Favorites).expect("smart");
        assert_eq!(
            favorites.count_index(),
            "CPLAssetInSmartAlbumByAssetDate:Favorite"
        );
        assert_eq!(Album::smart(AlbumKind::User), None);
        let user = Album {
            id: "ALBUM-1".to_owned(),
            name: "Vacances".to_owned(),
            kind: AlbumKind::User,
            count: None,
        };
        assert_eq!(
            user.count_index(),
            "CPLContainerRelationNotDeletedByAssetDate:ALBUM-1"
        );
        for kind in AlbumKind::SMART {
            assert!(clean::identifier(kind.index()).is_some(), "{kind:?}");
        }
    }
}
