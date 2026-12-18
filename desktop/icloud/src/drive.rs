//! iCloud Drive's calls (lot IC-03, ADR 0077): a folder listed (`drivews`'s
//! `retrieveItemDetailsInFolders`), a file downloaded (`docws`'s `download/by_id`, then the
//! address it gives), sent in three steps (`upload/web`, the bytes, `update/documents`), folders
//! created, items renamed, moved and put in iCloud's trash. As rclone's `api/drive.go` and
//! pyicloud's `services/drive.py` make them.
//!
//! What Apple lists is untrusted: names cleaned into file names (`clean::file_name`), sizes and
//! dates bounded, a folder's items bounded, every address checked before it is called. A
//! download is written within the size the listing gave, and stops past it.

use std::io::{Read, Write};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::Client;
use crate::clean;
use crate::error::Error;
use crate::http::{Call, Method, Scope};

/// The drive's root and its trash.
pub const ROOT: &str = "FOLDER::com.apple.CloudDocs::root";
/// The zone of the user's own files.
pub const ZONE: &str = "com.apple.CloudDocs";

/// The longest listing read.
const MAX_LISTING: usize = 4 * 1024 * 1024;
/// The most items kept of a folder.
pub const MAX_ITEMS: usize = 100_000;
/// The largest file: iCloud Drive's 50 GB.
pub const MAX_SIZE: u64 = 50 * 1000 * 1000 * 1000;
/// The slowest a transfer may be before it is given up: its time limit is its size at this
/// speed, and at least `MIN_TRANSFER`.
const SLOWEST: u64 = 32 * 1024;
const MIN_TRANSFER: Duration = Duration::from_secs(120);

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
    /// An application's folder (« Pages », « Numbers »…): a folder of its own zone.
    AppLibrary,
}

impl Kind {
    pub fn is_folder(self) -> bool {
        matches!(self, Self::Folder | Self::AppLibrary)
    }
}

/// An item of the drive, cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// `drivewsid`: `TYPE::zone::document`.
    pub id: String,
    /// `docwsid`: the document's identifier.
    pub doc: String,
    pub zone: String,
    /// The parent's `drivewsid`, empty for the root.
    pub parent: String,
    /// The file name to show and to use: Apple's name and extension, cleaned.
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// Seconds since the epoch.
    pub modified: i64,
    pub etag: String,
}

/// A folder and what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub folder: Item,
    pub items: Vec<Item>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawItem {
    drivewsid: String,
    docwsid: String,
    zone: String,
    parent_id: String,
    name: String,
    extension: String,
    #[serde(rename = "type")]
    kind: String,
    size: Value,
    date_modified: String,
    date_created: String,
    etag: String,
    status: String,
    items: Option<Vec<RawItem>>,
}

/// Seconds since the epoch of an ISO 8601 date (`2026-12-18T09:30:00Z`, fractions and offsets
/// ignored); `None` past the years 1970 to 9999.
pub fn parse_date(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        text.get(range)?.bytes().try_fold(0i64, |n, b| {
            b.is_ascii_digit().then(|| n * 10 + i64::from(b - b'0'))
        })
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

fn item(raw: &RawItem, parent: &str) -> Option<Item> {
    let kind = match raw.kind.as_str() {
        "FOLDER" => Kind::Folder,
        "FILE" => Kind::File,
        "APP_LIBRARY" | "APP_CONTAINER" => Kind::AppLibrary,
        _ => return None,
    };
    let id = clean::identifier(&raw.drivewsid)?;
    let zone = clean::identifier(&raw.zone).unwrap_or_else(|| ZONE.to_owned());
    let doc = clean::identifier(&raw.docwsid).unwrap_or_default();
    let name = if id == ROOT {
        String::new()
    } else {
        clean::file_name(&raw.name, &raw.extension)?
    };
    let size = match &raw.size {
        Value::Number(n) => n.as_u64().unwrap_or(0),
        Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    }
    .min(MAX_SIZE);
    let modified = parse_date(&raw.date_modified)
        .or_else(|| parse_date(&raw.date_created))
        .unwrap_or(0);
    let parent = clean::identifier(&raw.parent_id).unwrap_or_else(|| parent.to_owned());
    Some(Item {
        id,
        doc,
        zone,
        parent,
        name,
        kind,
        size: if kind == Kind::File { size } else { 0 },
        modified,
        etag: clean::identifier(&raw.etag).unwrap_or_default(),
    })
}

/// The case of a failed answer of a Drive call.
fn failure(step: &'static str, status: u16, body: &[u8]) -> Error {
    let text = String::from_utf8_lossy(&body[..body.len().min(4096)]);
    match status {
        // Without the PCS cookies of ADP's approval (rclone: « Missing PCS cookies », 421 or
        // 423), before the session's own expiry.
        _ if text.contains("PCS") || text.contains("ZONE_NOT_FOUND") => Error::Adp,
        401 | 421 | 423 | 450 => Error::Expired,
        403 if text.contains("ACCESS_DENIED") => Error::Adp,
        429 | 503 => Error::Refused,
        404 => Error::Gone,
        _ => Error::unexpected(step, status, ""),
    }
}

/// The time limit of a transfer of `size` bytes.
fn transfer_time(size: u64) -> Duration {
    MIN_TRANSFER.max(Duration::from_secs(size / SLOWEST))
}

/// The MIME type of a name, for the upload's form.
fn content_type(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match extension.as_deref() {
        Some("txt" | "md") => "text/plain",
        Some("pdf") => "application/pdf",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("heic") => "image/heic",
        Some("mov") => "video/quicktime",
        Some("mp4") => "video/mp4",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}

impl Client {
    fn drivews(&self) -> Result<String, Error> {
        self.service("drivews")
            .map(str::to_owned)
            .ok_or(Error::NoService)
    }

    fn docws(&self) -> Result<String, Error> {
        self.service("docws")
            .map(str::to_owned)
            .ok_or(Error::NoService)
    }

    /// One JSON call to a service of the drive.
    fn drive_call(
        &mut self,
        step: &'static str,
        method: Method,
        url: String,
        body: Option<Value>,
        limit: usize,
    ) -> Result<Value, Error> {
        if !self.endpoints().allows(&url) {
            return Err(Error::unexpected(step, 0, "address"));
        }
        let mut headers = self.icloud_headers();
        // iCloud.com sends its JSON as text, which spares a preflight (pyicloud, rclone).
        headers.retain(|(name, _)| *name != "Content-Type");
        headers.push(("Content-Type", "text/plain".to_owned()));
        let answer = self.http.send(Call {
            step,
            method,
            url,
            headers,
            body: body.map(|b| b.to_string().into_bytes()),
            scope: Scope::Icloud,
            limit,
            jar: &mut self.data.jar,
        })?;
        tracing::debug!(step, status = answer.status, "drive");
        if !answer.ok() {
            return Err(failure(step, answer.status, &answer.body));
        }
        serde_json::from_slice(&answer.body)
            .map_err(|_| Error::unexpected(step, answer.status, "shape"))
    }

    /// The folder `id` and its items. Items Apple lists that are not files, folders or
    /// application folders, or whose name cannot be a file name, are left out.
    pub fn list(&mut self, id: &str) -> Result<Listing, Error> {
        let url = format!("{}/retrieveItemDetailsInFolders", self.drivews()?);
        let body = json!([{"drivewsid": id, "partialData": false, "includeHierarchy": false}]);
        let answer = self.drive_call(
            "retrieveItemDetailsInFolders",
            Method::Post,
            url,
            Some(body),
            MAX_LISTING,
        )?;
        let raw: Vec<RawItem> = serde_json::from_value(answer)
            .map_err(|_| Error::unexpected("retrieveItemDetailsInFolders", 200, "shape"))?;
        let Some(first) = raw.first() else {
            return Err(Error::Gone);
        };
        if first.status == "ID_INVALID" || first.status == "NOT_FOUND" {
            return Err(Error::Gone);
        }
        let folder = item(first, "").ok_or(Error::unexpected(
            "retrieveItemDetailsInFolders",
            200,
            "folder",
        ))?;
        let items = first
            .items
            .iter()
            .flatten()
            .take(MAX_ITEMS)
            .filter_map(|raw| item(raw, &folder.id))
            .collect();
        Ok(Listing { folder, items })
    }

    /// Downloads the file `item` into `out`, calling `progress` with the bytes written so far.
    /// Returns the size written, which is the listing's.
    pub fn download(
        &mut self,
        item: &Item,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64, Error> {
        if item.kind != Kind::File {
            return Err(Error::unexpected("download", 0, "folder"));
        }
        let url = format!(
            "{}/ws/{}/download/by_id?document_id={}",
            self.docws()?,
            item.zone,
            item.doc
        );
        let answer = self.drive_call("download/by_id", Method::Get, url, None, 64 * 1024)?;
        let token = answer
            .get("data_token")
            .or_else(|| answer.get("package_token"))
            .and_then(|t| t.get("url"))
            .and_then(Value::as_str)
            .ok_or(Error::unexpected("download/by_id", 200, "url"))?
            .to_owned();
        let mut url = token;
        for _ in 0..3 {
            if !self.endpoints().allows(&url) {
                return Err(Error::unexpected("download", 0, "address"));
            }
            let mut response =
                self.http
                    .stream(Method::Get, &url, None, transfer_time(item.size))?;
            let status = response.status().as_u16();
            // Apple's odd redirect (rclone).
            if status == 330 || (300..400).contains(&status) {
                url = response
                    .headers()
                    .get("location")
                    .and_then(|l| l.to_str().ok())
                    .ok_or(Error::unexpected("download", status, "location"))?
                    .to_owned();
                continue;
            }
            if !(200..300).contains(&status) {
                let mut body = Vec::new();
                let _ = (&mut response).take(4096).read_to_end(&mut body);
                return Err(failure("download", status, &body));
            }
            let mut written = 0u64;
            let mut buffer = vec![0u8; 256 * 1024];
            loop {
                let read = response.read(&mut buffer).map_err(|_| Error::Offline)?;
                if read == 0 {
                    break;
                }
                written += read as u64;
                if written > item.size {
                    return Err(Error::unexpected("download", status, "too-large"));
                }
                out.write_all(&buffer[..read])
                    .map_err(|_| Error::unexpected("download", status, "write"))?;
                progress(written);
            }
            if written != item.size {
                return Err(Error::unexpected("download", status, "short"));
            }
            return Ok(written);
        }
        Err(Error::unexpected("download", 0, "redirects"))
    }

    /// Sends `size` bytes of `data` as the file `name` in the folder `parent` (its `docwsid`
    /// and zone), dated `modified`. A file of that name is kept beside (Apple adds « 2 »).
    /// `replace` is the document to replace, for a file written again.
    pub fn upload(
        &mut self,
        parent: &Item,
        name: &str,
        data: Box<dyn Read + Send>,
        size: u64,
        modified: i64,
        replace: Option<&Item>,
    ) -> Result<Item, Error> {
        if !parent.kind.is_folder()
            || size > MAX_SIZE
            || clean::file_name(name, "").as_deref() != Some(name)
        {
            return Err(Error::unexpected("upload/web", 0, "arguments"));
        }
        let zone = parent.zone.clone();
        let docws = self.docws()?;
        // The upload's token, from the validation cookie (pyicloud).
        let token = self
            .session()
            .jar
            .value(Scope::Icloud, "X-APPLE-WEBAUTH-VALIDATE")
            .and_then(|v| {
                v.split(':')
                    .find_map(|p| p.strip_prefix("t="))
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let url = format!(
            "{docws}/ws/{zone}/upload/web?token={}",
            clean::identifier(&token).unwrap_or_default()
        );
        let answer = self.drive_call(
            "upload/web",
            Method::Post,
            url,
            Some(json!({"filename": name, "type": "FILE", "size": size, "content_type": content_type(name)})),
            64 * 1024,
        )?;
        let slot = answer.get(0).cloned().unwrap_or(Value::Null);
        let document = slot
            .get("document_id")
            .and_then(Value::as_str)
            .and_then(clean::identifier)
            .ok_or(Error::unexpected("upload/web", 200, "document"))?;
        let target = slot
            .get("url")
            .and_then(Value::as_str)
            .ok_or(Error::unexpected("upload/web", 200, "url"))?
            .to_owned();
        if !self.endpoints().allows(&target) {
            return Err(Error::unexpected("upload", 0, "address"));
        }

        // The bytes, as a form with one file whose field and file name are the name.
        let boundary = format!("sherlockos-{document}");
        let head = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{n}\"; filename=\"{n}\"\r\nContent-Type: {t}\r\n\r\n",
            n = name.replace(['"', '\\'], "_"),
            t = content_type(name)
        );
        let tail = format!("\r\n--{boundary}--\r\n");
        let length = head.len() as u64 + size + tail.len() as u64;
        let body = std::io::Cursor::new(head.into_bytes())
            .chain(data.take(size))
            .chain(std::io::Cursor::new(tail.into_bytes()));
        let scope = if self.endpoints().icloud_host(&target) {
            Scope::Icloud
        } else {
            Scope::None
        };
        let mut response = self.http.stream(
            Method::Post,
            &target,
            Some((
                reqwest::blocking::Body::sized(body, length),
                format!("multipart/form-data; boundary={boundary}"),
                scope,
                &self.data.jar,
            )),
            transfer_time(size),
        )?;
        let status = response.status().as_u16();
        let mut text = Vec::new();
        (&mut response)
            .take(64 * 1024)
            .read_to_end(&mut text)
            .map_err(|_| Error::Offline)?;
        if !(200..300).contains(&status) {
            return Err(failure("upload", status, &text));
        }
        let sent: Value = serde_json::from_slice(&text)
            .map_err(|_| Error::unexpected("upload", status, "shape"))?;
        let file = sent
            .get("singleFile")
            .ok_or(Error::unexpected("upload", status, "file"))?;
        let field = |name: &str| file.get(name).cloned().unwrap_or(Value::Null);
        let mut data = json!({
            "signature": field("fileChecksum"),
            "wrapping_key": field("wrappingKey"),
            "reference_signature": field("referenceChecksum"),
            "size": field("size"),
        });
        if let Some(receipt) = file.get("receipt").filter(|r| r.is_string()) {
            data["receipt"] = receipt.clone();
        }
        let millis = modified.saturating_mul(1000);
        let update = json!({
            "data": data,
            "command": "add_file",
            "create_short_guid": true,
            "document_id": replace.map(|r| r.doc.clone()).unwrap_or(document),
            "path": {"starting_document_id": parent.doc, "path": name},
            "allow_conflict": true,
            "file_flags": {"is_writable": true, "is_executable": false, "is_hidden": false},
            "mtime": millis,
            "btime": millis,
        });
        let url = format!("{docws}/ws/{zone}/update/documents");
        let answer = self.drive_call(
            "update/documents",
            Method::Post,
            url,
            Some(update),
            256 * 1024,
        )?;
        let doc = answer
            .get("results")
            .and_then(|r| r.get(0))
            .and_then(|r| r.get("document"))
            .ok_or(Error::unexpected("update/documents", 200, "document"))?;
        let text = |name: &str| {
            doc.get(name)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let doc_id = clean::identifier(&text("document_id")).ok_or(Error::unexpected(
            "update/documents",
            200,
            "document",
        ))?;
        Ok(Item {
            id: format!("FILE::{zone}::{doc_id}"),
            doc: doc_id,
            zone,
            parent: parent.id.clone(),
            name: clean::file_name(&text("name"), "").unwrap_or_else(|| name.to_owned()),
            kind: Kind::File,
            size: doc
                .get("size")
                .and_then(Value::as_u64)
                .unwrap_or(size)
                .min(MAX_SIZE),
            modified,
            etag: clean::identifier(&text("etag")).unwrap_or_default(),
        })
    }

    /// The first item of an answer of `createFolders`, `renameItems`, `moveItems`, retrying
    /// once when Apple says the etag changed.
    fn changed(
        &mut self,
        step: &'static str,
        key: &str,
        answer: &Value,
        parent: &str,
    ) -> Result<Item, Error> {
        let raw: RawItem = answer
            .get(key)
            .and_then(|items| items.get(0))
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .ok_or(Error::unexpected(step, 200, "shape"))?;
        match raw.status.as_str() {
            "" | "OK" => item(&raw, parent).ok_or(Error::unexpected(step, 200, "item")),
            "ETAG_CONFLICT" => Err(Error::Conflict),
            "NOT_FOUND" | "ID_INVALID" => Err(Error::Gone),
            "NAME_CONFLICT" | "ALREADY_EXISTS" => Err(Error::Exists),
            other => Err(Error::unexpected(step, 200, other)),
        }
    }

    /// Creates the folder `name` in the folder `parent` (its `drivewsid`).
    pub fn create_folder(&mut self, parent: &str, name: &str) -> Result<Item, Error> {
        if clean::file_name(name, "").as_deref() != Some(name) {
            return Err(Error::unexpected("createFolders", 0, "name"));
        }
        let mut temp = [0u8; 8];
        getrandom::fill(&mut temp).map_err(|_| Error::unexpected("random", 0, ""))?;
        let temp: String = temp.iter().map(|b| format!("{b:02x}")).collect();
        let url = format!("{}/createFolders", self.drivews()?);
        let body = json!({
            "destinationDrivewsId": parent,
            "folders": [{"clientId": format!("FOLDER::UNKNOWN_ZONE::TempId-{temp}"), "name": name}],
        });
        let answer = self.drive_call("createFolders", Method::Post, url, Some(body), 256 * 1024)?;
        self.changed("createFolders", "folders", &answer, parent)
    }

    /// Renames `item` to `name`.
    pub fn rename(&mut self, item: &Item, name: &str) -> Result<Item, Error> {
        if clean::file_name(name, "").as_deref() != Some(name) {
            return Err(Error::unexpected("renameItems", 0, "name"));
        }
        let url = format!("{}/renameItems", self.drivews()?);
        let body = json!({"items": [{"drivewsid": item.id, "name": name, "etag": item.etag}]});
        let answer = self.drive_call("renameItems", Method::Post, url, Some(body), 256 * 1024)?;
        self.changed("renameItems", "items", &answer, &item.parent)
    }

    /// Moves `item` into the folder `folder` (its `drivewsid`).
    pub fn move_to(&mut self, item: &Item, folder: &str) -> Result<Item, Error> {
        let url = format!("{}/moveItems", self.drivews()?);
        let body = json!({
            "destinationDrivewsId": folder,
            "items": [{"drivewsid": item.id, "etag": item.etag, "clientId": item.id}],
        });
        let answer = self.drive_call("moveItems", Method::Post, url, Some(body), 256 * 1024)?;
        self.changed("moveItems", "items", &answer, folder)
    }

    /// Puts `item` in iCloud's trash (« Suppressions récentes », 30 days).
    pub fn trash(&mut self, item: &Item) -> Result<(), Error> {
        let url = format!("{}/moveItemsToTrash", self.drivews()?);
        let body =
            json!({"items": [{"drivewsid": item.id, "etag": item.etag, "clientId": item.id}]});
        let answer = self.drive_call(
            "moveItemsToTrash",
            Method::Post,
            url,
            Some(body),
            256 * 1024,
        )?;
        self.changed("moveItemsToTrash", "items", &answer, &item.parent)
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apples_dates_are_read_and_bounded() {
        assert_eq!(parse_date("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_date("2026-12-18T09:30:00Z"), Some(1_797_586_200));
        assert_eq!(parse_date("2024-02-29T23:59:59.123Z"), Some(1_709_251_199));
        assert_eq!(parse_date("1969-12-31T23:59:59Z"), None);
        assert_eq!(parse_date("2026-13-01T00:00:00Z"), None);
        assert_eq!(parse_date("2026-12-18 09:30:00"), None);
        assert_eq!(parse_date("20x6-12-18T09:30:00Z"), None);
        assert_eq!(parse_date(""), None);
    }

    #[test]
    fn an_item_is_kept_only_when_it_can_be_a_file() {
        let raw = |kind: &str, name: &str, ext: &str| RawItem {
            drivewsid: format!("{kind}::com.apple.CloudDocs::ABC"),
            docwsid: "ABC".to_owned(),
            name: name.to_owned(),
            extension: ext.to_owned(),
            kind: kind.to_owned(),
            size: json!(12),
            date_modified: "2026-12-18T09:30:00Z".to_owned(),
            ..RawItem::default()
        };
        let file = item(&raw("FILE", "Notes", "txt"), ROOT).expect("file");
        assert_eq!(file.name, "Notes.txt");
        assert_eq!(file.size, 12);
        assert_eq!(file.parent, ROOT);
        assert_eq!(file.zone, ZONE);
        let folder = item(&raw("FOLDER", "Photos", ""), ROOT).expect("folder");
        assert_eq!((folder.kind, folder.size), (Kind::Folder, 0));
        assert!(item(&raw("ALIAS", "x", ""), ROOT).is_none());
        assert!(item(&raw("FILE", "..", ""), ROOT).is_none());
        assert!(item(&raw("FILE", "", ""), ROOT).is_none());
        let mut huge = raw("FILE", "big", "bin");
        huge.size = json!(u64::MAX);
        assert_eq!(item(&huge, ROOT).expect("big").size, MAX_SIZE);
        let mut bad_id = raw("FILE", "x", "");
        bad_id.drivewsid = "FILE::zone::a/b".to_owned();
        assert!(item(&bad_id, ROOT).is_none());
    }
}
