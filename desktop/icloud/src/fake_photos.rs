//! iCloud Photos in the fake server (lot IC-08): a small library in memory, answered with
//! CloudKit's shapes as pyicloud's fixtures and icloudpd's recordings show them: the indexing
//! state, the albums by pages, the photos by rank, the counts, the lookups and the resources'
//! bytes. It can play a library still indexing, ADP, download addresses that expired and a photo
//! deleted meanwhile. Only a request with a web session the server gave is answered; others get
//! a 421. The downloads' addresses are signed: they take no cookie.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};

use crate::fake::{Fake, Recorded, Reply, web_account};

/// Where the private database of Photos answers, under the server's base.
pub const DATABASE_PATH: &str =
    "/ckdatabasews/database/1/com.apple.photos.cloud/production/private";
/// Where the resources' bytes are served.
const CONTENT_PATH: &str = "/photos-content/";
/// The root of the albums' tree.
pub const ROOT_FOLDER: &str = "----Root-Folder----";

/// A photo of the fake library: its master and its asset in one.
#[derive(Debug, Clone)]
pub struct FakePhoto {
    /// The master's record name, the photo's identifier.
    pub master: String,
    pub asset: String,
    /// Apple's file name, as Apple keeps it; `None` for a photo without one.
    pub filename: Option<String>,
    pub item_type: String,
    /// Milliseconds since the epoch.
    pub created: i64,
    pub added: i64,
    pub favorite: bool,
    /// The smart albums it is in besides « Favorites » (`VIDEO`, `LIVE`, `SCREENSHOT`…).
    pub smart: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub original: Vec<u8>,
    /// A Live Photo's video.
    pub live: Option<Vec<u8>>,
    /// The edited rendering.
    pub edited: Option<Vec<u8>>,
    pub medium: Vec<u8>,
    pub thumb: Vec<u8>,
}

impl FakePhoto {
    fn in_smart(&self, smart: &str) -> bool {
        (smart == "FAVORITE" && self.favorite) || self.smart.iter().any(|s| s == smart)
    }

    fn bytes(&self, which: &str) -> Option<&[u8]> {
        match which {
            "original" => Some(&self.original),
            "live" => self.live.as_deref(),
            "edited" => self.edited.as_deref(),
            "medium" => Some(&self.medium),
            "thumb" => Some(&self.thumb),
            _ => None,
        }
    }
}

/// An album or a folder of the fake library.
#[derive(Debug, Clone)]
pub struct FakeAlbum {
    pub id: String,
    /// Apple's name, as Apple keeps it.
    pub name: String,
    /// The folder it is in: `ROOT_FOLDER` at the top.
    pub parent: String,
    pub folder: bool,
    pub deleted: bool,
    /// Its photos, by master.
    pub photos: Vec<String>,
}

/// The fake library.
#[derive(Debug)]
pub struct FakePhotos {
    pub photos: Vec<FakePhoto>,
    pub albums: Vec<FakeAlbum>,
    /// `CheckIndexingState` answers `RUNNING`.
    pub indexing: bool,
    /// The database answers as with ADP on: « private db access disabled ».
    pub adp: bool,
    /// The addresses given carry this generation; older ones are refused (they expired).
    pub generation: u64,
    /// The albums' list comes this many records at a time, with a continuation marker.
    pub album_page: usize,
}

/// Milliseconds since the epoch of the `day` of December 2026, at 10:00 UTC.
fn december(day: i64) -> i64 {
    // 2026-12-01T10:00:00Z.
    (1_796_119_200 + (day - 1) * 86_400) * 1000
}

impl FakePhotos {
    /// The sample library, newest first: « IMG_0044.PNG » a screenshot (14 December),
    /// « IMG_0043.MOV » a video (12), « IMG_0042.HEIC » a favourite Live Photo with its video
    /// (10), « Café/Plage.JPG » named in NFD with a `/` and edited (1), and a photo without a
    /// name (20 November). The album « Été 2026 » (NFD) in the folder « Voyages » holds the
    /// Live Photo and « Café/Plage.JPG »; « Famille » at the top holds the video; « Ancien » is
    /// deleted. Masters `MASTER-0042`… and assets `ASSET-0042`… follow the photos' numbers;
    /// « Café/Plage.JPG » is 0045, the unnamed one 0046.
    pub fn sample() -> Self {
        let photo = |n: u32, filename: Option<&str>, item_type: &str, created: i64| FakePhoto {
            master: format!("MASTER-{n:04}"),
            asset: format!("ASSET-{n:04}"),
            filename: filename.map(str::to_owned),
            item_type: item_type.to_owned(),
            created,
            added: created + 60_000,
            favorite: false,
            smart: Vec::new(),
            width: 4032,
            height: 3024,
            original: format!("original of {n}").into_bytes(),
            live: None,
            edited: None,
            medium: format!("medium of {n}").into_bytes(),
            thumb: format!("thumb of {n}").into_bytes(),
        };
        let mut live = photo(42, Some("IMG_0042.HEIC"), "public.heic", december(10));
        live.favorite = true;
        live.smart = vec!["LIVE".to_owned()];
        live.live = Some(b"the Live Photo's video".to_vec());
        let mut video = photo(
            43,
            Some("IMG_0043.MOV"),
            "com.apple.quicktime-movie",
            december(12),
        );
        video.smart = vec!["VIDEO".to_owned()];
        (video.width, video.height) = (1920, 1080);
        let mut screenshot = photo(44, Some("IMG_0044.PNG"), "public.png", december(14));
        screenshot.smart = vec!["SCREENSHOT".to_owned()];
        (screenshot.width, screenshot.height) = (1179, 2556);
        let mut cafe = photo(
            45,
            Some("Cafe\u{301}/Plage.JPG"),
            "public.jpeg",
            december(1),
        );
        cafe.edited = Some(b"the edited rendering".to_vec());
        let unnamed = photo(46, None, "public.jpeg", december(1) - 11 * 86_400_000);
        let album = |id: &str, name: &str, parent: &str, folder: bool, photos: &[&str]| FakeAlbum {
            id: id.to_owned(),
            name: name.to_owned(),
            parent: parent.to_owned(),
            folder,
            deleted: false,
            photos: photos.iter().map(|p| (*p).to_owned()).collect(),
        };
        let mut old = album("ALBUM-3", "Ancien", ROOT_FOLDER, false, &["MASTER-0044"]);
        old.deleted = true;
        Self {
            photos: vec![live, video, screenshot, cafe, unnamed],
            albums: vec![
                album(ROOT_FOLDER, "", "", true, &[]),
                album("FOLDER-1", "Voyages", ROOT_FOLDER, true, &[]),
                album(
                    "ALBUM-1",
                    "E\u{301}te\u{301} 2026",
                    "FOLDER-1",
                    false,
                    &["MASTER-0042", "MASTER-0045"],
                ),
                album("ALBUM-2", "Famille", ROOT_FOLDER, false, &["MASTER-0043"]),
                old,
            ],
            indexing: false,
            adp: false,
            generation: 1,
            album_page: 2,
        }
    }

    /// The addresses given so far expire.
    pub fn expire_urls(&mut self) {
        self.generation += 1;
    }

    /// Deletes the photo of master `master`.
    pub fn delete(&mut self, master: &str) {
        self.photos.retain(|p| p.master != master);
    }

    /// The photos of a list, oldest first.
    fn listed(&self, smart: Option<&str>, album: Option<&str>) -> Vec<&FakePhoto> {
        let members = album.map(|id| {
            self.albums
                .iter()
                .find(|a| a.id == id && !a.folder && !a.deleted)
                .map(|a| a.photos.clone())
                .unwrap_or_default()
        });
        let mut photos: Vec<&FakePhoto> = self
            .photos
            .iter()
            .filter(|p| smart.is_none_or(|s| p.in_smart(s)))
            .filter(|p| members.as_ref().is_none_or(|m| m.contains(&p.master)))
            .collect();
        photos.sort_by_key(|p| p.created);
        photos
    }

    /// How many photos an index holds.
    fn count(&self, index: &str) -> u64 {
        let listed = match index.split_once(':') {
            None if index == "CPLAssetByAssetDateWithoutHiddenOrDeleted" => self.listed(None, None),
            Some(("CPLAssetInSmartAlbumByAssetDate", smart)) => {
                self.listed(Some(&smart.to_ascii_uppercase()), None)
            }
            Some(("CPLContainerRelationNotDeletedByAssetDate", album)) => {
                self.listed(None, Some(album))
            }
            _ => Vec::new(),
        };
        listed.len() as u64
    }

    fn url(&self, base: &str, photo: &FakePhoto, which: &str) -> String {
        // Apple's addresses end with a `${f}` the web page fills with a name.
        format!(
            "{base}{CONTENT_PATH}{}/{which}/${{f}}?e={}",
            photo.master, self.generation
        )
    }

    fn master_record(&self, base: &str, photo: &FakePhoto) -> Value {
        let mut fields = json!({
            "itemType": {"type": "STRING", "value": photo.item_type},
            "resOriginalWidth": {"type": "INT64", "value": photo.width},
            "resOriginalHeight": {"type": "INT64", "value": photo.height},
        });
        if let Some(name) = &photo.filename {
            fields["filenameEnc"] = json!({"type": "ENCRYPTED_BYTES", "value": B64.encode(name)});
        }
        let mut resource = |prefix: &str, which: &str, uti: &str, bytes: &[u8]| {
            fields[format!("{prefix}Res")] = json!({"type": "ASSETID", "value": {
                "fileChecksum": format!("sum-{which}"), "size": bytes.len(),
                "wrappingKey": "wk", "referenceChecksum": "ref",
                "downloadURL": self.url(base, photo, which),
            }});
            fields[format!("{prefix}FileType")] = json!({"type": "STRING", "value": uti});
            // A rendering is smaller than the original.
            if prefix != "resOriginal" {
                fields[format!("{prefix}Width")] =
                    json!({"type": "INT64", "value": photo.width / 4});
                fields[format!("{prefix}Height")] =
                    json!({"type": "INT64", "value": photo.height / 4});
            }
        };
        resource("resOriginal", "original", &photo.item_type, &photo.original);
        if let Some(live) = &photo.live {
            resource(
                "resOriginalVidCompl",
                "live",
                "com.apple.quicktime-movie",
                live,
            );
        }
        resource("resJPEGMed", "medium", "public.jpeg", &photo.medium);
        resource("resJPEGThumb", "thumb", "public.jpeg", &photo.thumb);
        json!({"recordName": photo.master, "recordType": "CPLMaster", "recordChangeTag": "m1", "fields": fields})
    }

    fn asset_record(&self, base: &str, photo: &FakePhoto) -> Value {
        let mut fields = json!({
            "masterRef": {"type": "REFERENCE", "value": {
                "recordName": photo.master, "action": "DELETE_SELF", "zoneID": {"zoneName": "PrimarySync"},
            }},
            "assetDate": {"type": "TIMESTAMP", "value": photo.created},
            "addedDate": {"type": "TIMESTAMP", "value": photo.added},
            "isFavorite": {"type": "INT64", "value": i64::from(photo.favorite)},
            "isHidden": {"type": "INT64", "value": 0},
            "isDeleted": {"type": "INT64", "value": 0},
        });
        if let Some(edited) = &photo.edited {
            fields["resJPEGFullRes"] = json!({"type": "ASSETID", "value": {
                "fileChecksum": "sum-edited", "size": edited.len(),
                "downloadURL": self.url(base, photo, "edited"),
            }});
            fields["resJPEGFullFileType"] = json!({"type": "STRING", "value": "public.jpeg"});
            fields["adjustmentType"] = json!({"type": "STRING", "value": "com.apple.photo"});
        }
        json!({"recordName": photo.asset, "recordType": "CPLAsset", "recordChangeTag": "a1", "fields": fields})
    }
}

fn body(request: &Recorded) -> Value {
    serde_json::from_slice(&request.body).unwrap_or(Value::Null)
}

/// The value of the filter `name` of a query.
fn filter<'a>(query: &'a Value, name: &str) -> Option<&'a Value> {
    query
        .get("filterBy")?
        .as_array()?
        .iter()
        .find(|f| f["fieldName"] == name)
        .map(|f| &f["fieldValue"]["value"])
}

fn error(status: u16, code: &str, reason: &str) -> Reply {
    Reply::json(
        status,
        json!({"uuid": "fake", "serverErrorCode": code, "reason": reason}),
    )
}

/// Photos' routes: `None` when the path is not theirs.
pub fn route(fake: &mut Fake, request: &Recorded) -> Option<Reply> {
    let path = request.path.clone();
    let base = fake.base().to_owned();
    if let Some(rest) = path.strip_prefix(CONTENT_PATH) {
        return Some(content(&fake.photos, rest, &request.query));
    }
    let call = path.strip_prefix(DATABASE_PATH)?.to_owned();
    if web_account(fake, request).is_none() {
        return Some(Reply::empty(421));
    }
    let without_pcs = fake.without_pcs(request, "X-APPLE-WEBAUTH-PCS-Photos");
    let library = &fake.photos;
    // ADP on and no approval's cookie, as pyicloud meets it (lot IC-10).
    if library.adp || without_pcs {
        return Some(error(
            403,
            "ACCESS_DENIED",
            "private db access disabled for this account",
        ));
    }
    // iCloud.com's query, as the web page sends it.
    let query = &request.query;
    if !query.contains("remapEnums=true") || !query.contains("dsid=") {
        return Some(error(400, "BAD_REQUEST", "missing parameters"));
    }
    let asked = body(request);
    Some(match call.as_str() {
        "/records/query" => records_query(library, &base, &asked),
        "/records/lookup" => {
            let records: Vec<Value> = asked["records"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|wanted| {
                    let name = wanted["recordName"].as_str().unwrap_or("");
                    if let Some(p) = library.photos.iter().find(|p| p.master == name) {
                        library.master_record(&base, p)
                    } else if let Some(p) = library.photos.iter().find(|p| p.asset == name) {
                        library.asset_record(&base, p)
                    } else {
                        json!({"recordName": name, "serverErrorCode": "NOT_FOUND", "reason": "Record not found"})
                    }
                })
                .collect();
            Reply::json(200, json!({"records": records, "syncToken": "sync-1"}))
        }
        "/internal/records/query/batch" => {
            let batch: Vec<Value> = asked["batch"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|entry| {
                    let index = entry["query"]["filterBy"]["fieldValue"]["value"][0]
                        .as_str()
                        .unwrap_or("");
                    json!({"records": [{
                        "recordName": format!("count-{index}"),
                        "recordType": "HyperionIndexCountLookup",
                        "fields": {"itemCount": {"type": "INT64", "value": library.count(index)}},
                    }]})
                })
                .collect();
            Reply::json(200, json!({"batch": batch}))
        }
        _ => Reply::empty(404),
    })
}

fn records_query(library: &FakePhotos, base: &str, asked: &Value) -> Reply {
    let query = &asked["query"];
    let kind = query["recordType"].as_str().unwrap_or("");
    let limit = asked["resultsLimit"].as_u64().unwrap_or(200) as usize;
    match kind {
        "CheckIndexingState" => {
            let state = if library.indexing {
                "RUNNING"
            } else {
                "FINISHED"
            };
            Reply::json(
                200,
                json!({"records": [{"recordName": "_indexing", "recordType": "CheckIndexingState", "fields": {
                    "progress": {"type": "INT64", "value": if library.indexing { 42 } else { 100 }},
                    "state": {"type": "STRING", "value": state},
                }}], "syncToken": "sync-1"}),
            )
        }
        "CPLAlbumByPositionLive" => {
            let parent = filter(query, "parentId").and_then(Value::as_str);
            // The top holds the root itself and what is in it.
            let listed: Vec<&FakeAlbum> = library
                .albums
                .iter()
                .filter(|a| match parent {
                    Some(parent) => a.parent == parent,
                    None => a.id == ROOT_FOLDER || a.parent == ROOT_FOLDER,
                })
                .collect();
            let from = asked["continuationMarker"]
                .as_str()
                .and_then(|m| m.strip_prefix("albums-"))
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(0);
            let page = library.album_page.max(1);
            let records: Vec<Value> = listed
                .iter()
                .skip(from)
                .take(page)
                .map(|a| {
                    json!({"recordName": a.id, "recordType": "CPLAlbum", "fields": {
                        "albumNameEnc": {"type": "ENCRYPTED_BYTES", "value": B64.encode(&a.name)},
                        "albumType": {"type": "INT64", "value": if a.folder { 3 } else { 0 }},
                        "isDeleted": {"type": "INT64", "value": i64::from(a.deleted)},
                        "parentId": {"type": "STRING", "value": a.parent},
                        "sortAscending": {"type": "INT64", "value": 1},
                    }})
                })
                .collect();
            let mut answer = json!({"records": records});
            if from + page < listed.len() {
                answer["continuationMarker"] = json!(format!("albums-{}", from + page));
            }
            Reply::json(200, answer)
        }
        "CPLAssetAndMasterByAssetDateWithoutHiddenOrDeleted"
        | "CPLAssetAndMasterInSmartAlbumByAssetDate"
        | "CPLBurstStackAssetAndMasterByAssetDate"
        | "CPLContainerRelationLiveByAssetDate" => {
            if filter(query, "direction").and_then(Value::as_str) != Some("ASCENDING") {
                return error(400, "BAD_REQUEST", "direction");
            }
            let start = filter(query, "startRank")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            let container = kind == "CPLContainerRelationLiveByAssetDate";
            let listed = match kind {
                "CPLAssetAndMasterInSmartAlbumByAssetDate" => {
                    let smart = filter(query, "smartAlbum").and_then(Value::as_str);
                    if smart.is_none() {
                        return error(400, "BAD_REQUEST", "smartAlbum");
                    }
                    library.listed(smart, None)
                }
                "CPLBurstStackAssetAndMasterByAssetDate" => Vec::new(),
                _ if container => {
                    let Some(album) = filter(query, "parentId").and_then(Value::as_str) else {
                        return error(400, "BAD_REQUEST", "parentId");
                    };
                    library.listed(None, Some(album))
                }
                _ => library.listed(None, None),
            };
            let per = if container { 3 } else { 2 };
            let mut records = Vec::new();
            for photo in listed.iter().skip(start).take(limit / per) {
                if container {
                    let album = filter(query, "parentId")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    records.push(json!({
                        "recordName": format!("{album}-{}", photo.asset),
                        "recordType": "CPLContainerRelation",
                        "fields": {"itemId": {"value": photo.asset}, "containerId": {"value": album}},
                    }));
                }
                // The master before its asset: the client must not count on the order.
                records.push(library.master_record(base, photo));
                records.push(library.asset_record(base, photo));
            }
            Reply::json(200, json!({"records": records, "syncToken": "sync-1"}))
        }
        _ => error(400, "BAD_REQUEST", "unknown index"),
    }
}

/// A resource's bytes, at `master/which/name?e=generation`.
fn content(library: &FakePhotos, rest: &str, query: &str) -> Reply {
    let mut parts = rest.split('/');
    let (master, which) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let generation = query
        .split('&')
        .find_map(|p| p.strip_prefix("e="))
        .and_then(|g| g.parse::<u64>().ok());
    if generation != Some(library.generation) {
        // An address that expired.
        return Reply::empty(403);
    }
    match library
        .photos
        .iter()
        .find(|p| p.master == master)
        .and_then(|p| p.bytes(which))
    {
        Some(bytes) => Reply {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "application/octet-stream".to_owned(),
            )],
            body: bytes.to_vec(),
        },
        None => Reply::empty(404),
    }
}
