//! iCloud Drive in the fake server (lot IC-03): a tree in memory, its listing, downloads,
//! uploads in three steps, folders created, items renamed, moved and trashed, with Apple's
//! shapes. Only a request with a web session the server gave is answered; others get a 421.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::fake::{Fake, Recorded, Reply, web_account};

/// The zone of the user's files.
const ZONE: &str = "com.apple.CloudDocs";
pub const ROOT: &str = "FOLDER::com.apple.CloudDocs::root";

/// An item of the fake drive.
#[derive(Debug, Clone)]
pub struct FakeItem {
    pub doc: String,
    pub parent: String,
    pub name: String,
    pub extension: String,
    pub folder: bool,
    pub content: Vec<u8>,
    pub etag: u64,
    pub modified: String,
    pub trashed: bool,
}

impl FakeItem {
    pub fn id(&self) -> String {
        let kind = if self.folder { "FOLDER" } else { "FILE" };
        format!("{kind}::{ZONE}::{}", self.doc)
    }
}

/// The fake drive: items by `drivewsid`, the root's included.
#[derive(Debug, Default)]
pub struct FakeDrive {
    pub items: BTreeMap<String, FakeItem>,
    /// Uploads under way: their bytes, by document.
    pending: BTreeMap<String, Vec<u8>>,
    counter: u64,
    /// The listing answers with this many more items than it should (a hostile server).
    pub flood: usize,
    /// Downloads send this many bytes more than the size (a hostile server).
    pub overflow: usize,
    /// The drive's calls answer as without ADP's approval.
    pub pcs_missing: bool,
}

impl FakeDrive {
    /// A drive with « Documents » holding « Notes.txt », and « Café.txt » named in NFD at the
    /// root.
    pub fn sample() -> Self {
        let mut drive = Self::default();
        drive.items.insert(
            ROOT.to_owned(),
            FakeItem {
                doc: "root".to_owned(),
                parent: String::new(),
                name: "root".to_owned(),
                extension: String::new(),
                folder: true,
                content: Vec::new(),
                etag: 1,
                modified: "2026-12-01T10:00:00Z".to_owned(),
                trashed: false,
            },
        );
        let documents = drive.add(ROOT, "Documents", "", true, Vec::new());
        drive.add(
            &documents,
            "Notes",
            "txt",
            false,
            b"Hello from iCloud".to_vec(),
        );
        drive.add(ROOT, "Cafe\u{301}", "txt", false, b"NFD".to_vec());
        drive
    }

    /// Adds an item; returns its `drivewsid`.
    pub fn add(
        &mut self,
        parent: &str,
        name: &str,
        extension: &str,
        folder: bool,
        content: Vec<u8>,
    ) -> String {
        self.counter += 1;
        let doc = format!("DOC-{:04}", self.counter);
        self.add_as(&doc, parent, name, extension, folder, content)
    }

    /// Adds an item of document `doc`.
    pub fn add_as(
        &mut self,
        doc: &str,
        parent: &str,
        name: &str,
        extension: &str,
        folder: bool,
        content: Vec<u8>,
    ) -> String {
        let item = FakeItem {
            doc: doc.to_owned(),
            parent: parent.to_owned(),
            name: name.to_owned(),
            extension: extension.to_owned(),
            folder,
            content,
            etag: 1,
            modified: "2026-12-18T09:30:00Z".to_owned(),
            trashed: false,
        };
        let id = item.id();
        self.items.insert(id.clone(), item);
        id
    }

    /// The live item named `name` (with its extension) in `parent`.
    pub fn find(&self, parent: &str, name: &str) -> Option<&FakeItem> {
        self.items
            .values()
            .find(|i| !i.trashed && i.parent == parent && full_name(i) == name)
    }

    fn by_doc(&self, doc: &str) -> Option<String> {
        self.items.values().find(|i| i.doc == doc).map(FakeItem::id)
    }
}

pub fn full_name(item: &FakeItem) -> String {
    if item.extension.is_empty() {
        item.name.clone()
    } else {
        format!("{}.{}", item.name, item.extension)
    }
}

fn raw(item: &FakeItem, with_children: Option<Vec<Value>>) -> Value {
    let mut value = json!({
        "drivewsid": item.id(),
        "docwsid": item.doc,
        "zone": ZONE,
        "parentId": item.parent,
        "name": item.name,
        "etag": item.etag.to_string(),
        "type": if item.folder { "FOLDER" } else { "FILE" },
        "dateModified": item.modified,
        "dateCreated": item.modified,
        "status": "OK",
    });
    if !item.extension.is_empty() {
        value["extension"] = json!(item.extension);
    }
    if !item.folder {
        value["size"] = json!(item.content.len());
    }
    if let Some(children) = with_children {
        value["numberOfItems"] = json!(children.len());
        value["items"] = Value::Array(children);
    }
    value
}

fn body(request: &Recorded) -> Value {
    serde_json::from_slice(&request.body).unwrap_or(Value::Null)
}

/// The drive's routes: `None` when the path is not the drive's.
pub fn route(fake: &mut Fake, request: &Recorded) -> Option<Reply> {
    let path = request.path.clone();
    let ours = ["/drivews/", "/docws/", "/content/", "/upload/"];
    if !ours.iter().any(|p| path.starts_with(p)) {
        return None;
    }
    // Downloads and uploads' hosts take no cookie: their addresses are signed.
    if !path.starts_with("/content/")
        && !path.starts_with("/upload/")
        && web_account(fake, request).is_none()
    {
        return Some(Reply::empty(421));
    }
    // With ADP on, nothing without the approval's cookie (lot IC-10).
    let pcs_missing = fake.drive.pcs_missing
        || (!path.starts_with("/upload/")
            && fake.without_pcs(request, "X-APPLE-WEBAUTH-PCS-Documents"));
    if pcs_missing && !path.starts_with("/content/") {
        return Some(Reply::json(
            421,
            json!({"error": "Missing PCS cookies from the request"}),
        ));
    }
    let base = fake.base().to_owned();
    let drive = &mut fake.drive;
    Some(match path.as_str() {
        "/drivews/retrieveItemDetailsInFolders" => {
            let asked = body(request);
            let id = asked[0]["drivewsid"].as_str().unwrap_or("").to_owned();
            match drive.items.get(&id).filter(|i| i.folder && !i.trashed) {
                Some(folder) => {
                    let mut children: Vec<Value> = drive
                        .items
                        .values()
                        .filter(|i| i.parent == id && !i.trashed)
                        .map(|i| raw(i, None))
                        .collect();
                    for n in 0..drive.flood {
                        children.push(json!({"drivewsid": format!("FILE::{ZONE}::FLOOD{n}"), "docwsid": format!("FLOOD{n}"), "name": format!("f{n}"), "type": "FILE", "size": 1}));
                    }
                    Reply::json(200, json!([raw(folder, Some(children))]))
                }
                None => Reply::json(200, json!([{"drivewsid": id, "status": "ID_INVALID"}])),
            }
        }
        "/drivews/createFolders" => {
            let asked = body(request);
            let parent = asked["destinationDrivewsId"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            let name = asked["folders"][0]["name"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            if !drive.items.get(&parent).is_some_and(|p| p.folder) {
                return Some(Reply::json(
                    200,
                    json!({"folders": [{"status": "NOT_FOUND"}]}),
                ));
            }
            let id = drive.add(&parent, &name, "", true, Vec::new());
            let item = drive
                .items
                .get(&id)
                .map(|i| raw(i, None))
                .unwrap_or(Value::Null);
            Reply::json(
                200,
                json!({"destinationDrivewsId": parent, "folders": [item]}),
            )
        }
        "/drivews/renameItems" | "/drivews/moveItems" | "/drivews/moveItemsToTrash" => {
            let asked = body(request);
            let wanted = &asked["items"][0];
            let id = wanted["drivewsid"].as_str().unwrap_or("").to_owned();
            let etag = wanted["etag"].as_str().unwrap_or("");
            let Some(item) = drive.items.get_mut(&id) else {
                return Some(Reply::json(
                    200,
                    json!({"items": [{"drivewsid": id, "status": "NOT_FOUND"}]}),
                ));
            };
            if item.etag.to_string() != etag {
                let current = item.etag.to_string();
                return Some(Reply::json(
                    200,
                    json!({"items": [{"drivewsid": id, "status": "ETAG_CONFLICT", "etag": current}]}),
                ));
            }
            item.etag += 1;
            match path.as_str() {
                "/drivews/renameItems" => {
                    let name = wanted["name"].as_str().unwrap_or("");
                    match name.rsplit_once('.').filter(|_| !item.folder) {
                        Some((stem, ext)) => {
                            item.name = stem.to_owned();
                            item.extension = ext.to_owned();
                        }
                        None => {
                            item.name = name.to_owned();
                            item.extension.clear();
                        }
                    }
                }
                "/drivews/moveItems" => {
                    item.parent = asked["destinationDrivewsId"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned();
                }
                _ => item.trashed = true,
            }
            let shown = raw(item, None);
            Reply::json(200, json!({"items": [shown]}))
        }
        _ if path.starts_with("/docws/ws/") && path.ends_with("/download/by_id") => {
            let doc = request
                .query
                .split('&')
                .find_map(|p| p.strip_prefix("document_id="))
                .unwrap_or("")
                .to_owned();
            match drive.by_doc(&doc) {
                Some(_) => Reply::json(
                    200,
                    json!({"document_id": doc, "data_token": {"url": format!("{base}/content/{doc}"), "token": "t"}}),
                ),
                None => Reply::empty(404),
            }
        }
        _ if path.starts_with("/content/") => {
            let doc = path.trim_start_matches("/content/");
            match drive.by_doc(doc).and_then(|id| drive.items.get(&id)) {
                Some(item) => {
                    let mut bytes = item.content.clone();
                    bytes.extend(std::iter::repeat_n(b'!', drive.overflow));
                    Reply {
                        status: 200,
                        headers: vec![(
                            "Content-Type".to_owned(),
                            "application/octet-stream".to_owned(),
                        )],
                        body: bytes,
                    }
                }
                None => Reply::empty(404),
            }
        }
        _ if path.starts_with("/docws/ws/") && path.ends_with("/upload/web") => {
            drive.counter += 1;
            let doc = format!("UP-{:04}", drive.counter);
            Reply::json(
                200,
                json!([{"document_id": doc, "url": format!("{base}/upload/{doc}")}]),
            )
        }
        _ if path.starts_with("/upload/") => {
            let doc = path.trim_start_matches("/upload/").to_owned();
            let Some(bytes) = multipart_file(request) else {
                return Some(Reply::empty(400));
            };
            let size = bytes.len();
            drive.pending.insert(doc.clone(), bytes);
            let mut file = json!({"fileChecksum": format!("sum-{doc}"), "wrappingKey": "wk", "referenceChecksum": "ref", "size": size});
            if size > 0 {
                file["receipt"] = json!("receipt");
            }
            Reply::json(200, json!({"singleFile": file}))
        }
        _ if path.starts_with("/docws/ws/") && path.ends_with("/update/documents") => {
            let asked = body(request);
            let sum = asked["data"]["signature"].as_str().unwrap_or("");
            let doc = asked["document_id"].as_str().unwrap_or("").to_owned();
            let uploaded = sum.strip_prefix("sum-").unwrap_or("").to_owned();
            let Some(bytes) = drive.pending.remove(&uploaded) else {
                return Some(Reply::empty(400));
            };
            let parent_doc = asked["path"]["starting_document_id"].as_str().unwrap_or("");
            let Some(parent) = drive.by_doc(parent_doc) else {
                return Some(Reply::empty(404));
            };
            let name = asked["path"]["path"].as_str().unwrap_or("").to_owned();
            let (stem, ext) = match name.rsplit_once('.') {
                Some((stem, ext)) => (stem.to_owned(), ext.to_owned()),
                None => (name.clone(), String::new()),
            };
            let id = match drive.by_doc(&doc) {
                Some(existing) => {
                    if let Some(item) = drive.items.get_mut(&existing) {
                        item.content = bytes;
                        item.etag += 1;
                    }
                    existing
                }
                None => {
                    // Apple keeps both: « Notes 2.txt ».
                    let stem = if drive.find(&parent, &name).is_some() {
                        format!("{stem} 2")
                    } else {
                        stem
                    };
                    drive.add_as(&doc, &parent, &stem, &ext, false, bytes)
                }
            };
            let item = drive.items.get(&id).cloned();
            match item {
                Some(item) => Reply::json(
                    200,
                    json!({"status": {"status_code": 0}, "results": [{"status": {"status_code": 0}, "document": {
                        "document_id": item.doc, "item_id": item.doc, "etag": item.etag.to_string(),
                        "parent_id": parent, "name": full_name(&item), "type": "FILE",
                        "size": item.content.len(), "zone": ZONE,
                    }}]}),
                ),
                None => Reply::empty(500),
            }
        }
        _ => Reply::empty(404),
    })
}

/// The one file of a multipart form.
fn multipart_file(request: &Recorded) -> Option<Vec<u8>> {
    let content_type = request.header("Content-Type")?;
    let boundary = content_type.split("boundary=").nth(1)?.trim();
    let start = format!("--{boundary}\r\n");
    let end = format!("\r\n--{boundary}--");
    let body = &request.body;
    if !body.starts_with(start.as_bytes()) {
        return None;
    }
    let headers_end = body.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let tail = body.windows(end.len()).rposition(|w| w == end.as_bytes())?;
    (tail >= headers_end).then(|| body[headers_end..tail].to_vec())
}
