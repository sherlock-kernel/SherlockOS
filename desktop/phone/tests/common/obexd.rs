//! A fake obexd: MAP sessions, the phone's new messages, the replies pushed, transfers that end
//! a moment after they start, as obexd's do.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use zbus::object_server::ObjectServer;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

pub const SESSION: &str = "/org/bluez/obex/client/session0";

/// What the fake was asked.
#[derive(Debug, Default)]
pub struct Seen {
    /// Each session: the address and the target.
    pub created: Vec<(String, String)>,
    pub removed: Vec<String>,
    pub folders: Vec<String>,
    /// Each reply pushed: its folder and its bMessage.
    pub pushed: Vec<(String, String)>,
    /// Whether the next pushes fail.
    pub fail_push: bool,
    /// The phone books pulled (PBAP): their targets.
    pub pulled: Vec<String>,
    next: u32,
}

pub type Shared = Arc<Mutex<Seen>>;

fn lock(seen: &Shared) -> std::sync::MutexGuard<'_, Seen> {
    seen.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Transfer {
    pub status: String,
}

#[zbus::interface(name = "org.bluez.obex.Transfer1")]
impl Transfer {
    #[zbus(property)]
    fn status(&self) -> String {
        self.status.clone()
    }
}

/// A transfer at a new path, `queued`; `complete` (or `error`) 50 ms later, on a thread.
async fn transfer(
    server: &ObjectServer,
    seen: &Shared,
    ok: bool,
) -> zbus::fdo::Result<(OwnedObjectPath, HashMap<String, OwnedValue>)> {
    let n = {
        let mut seen = lock(seen);
        seen.next += 1;
        seen.next
    };
    let path = format!("{SESSION}/transfer{n}");
    server
        .at(
            path.as_str(),
            Transfer {
                status: "queued".into(),
            },
        )
        .await?;
    let iface = server.interface::<_, Transfer>(path.as_str()).await?;
    // Ended a moment later, as obexd's do; on the connection's executor, as a service's task.
    let connection = iface.signal_emitter().connection().clone();
    connection
        .executor()
        .spawn(
            async move {
                async_io::Timer::after(Duration::from_millis(50)).await;
                iface.get_mut().await.status = if ok { "complete" } else { "error" }.into();
                iface
                    .get()
                    .await
                    .status_changed(iface.signal_emitter())
                    .await
                    .unwrap();
            },
            "transfer",
        )
        .detach();
    let mut properties = HashMap::new();
    properties.insert(
        "Status".to_owned(),
        OwnedValue::try_from(Value::from("queued")).unwrap(),
    );
    Ok((OwnedObjectPath::try_from(path).unwrap(), properties))
}

pub struct Client(pub Shared);

#[zbus::interface(name = "org.bluez.obex.Client1")]
impl Client {
    async fn create_session(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        destination: String,
        args: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let target = args
            .get("Target")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default();
        let path = if target == "pbap" {
            "/org/bluez/obex/client/session1"
        } else {
            SESSION
        };
        lock(&self.0).created.push((destination, target.clone()));
        if target == "pbap" {
            server
                .at(path, super::obexd::Phonebook(self.0.clone(), None))
                .await?;
        } else {
            server.at(path, MessageAccess(self.0.clone())).await?;
        }
        Ok(OwnedObjectPath::try_from(path).unwrap())
    }

    fn remove_session(&self, path: OwnedObjectPath) {
        lock(&self.0).removed.push(path.to_string());
    }
}

pub struct MessageAccess(pub Shared);

#[zbus::interface(name = "org.bluez.obex.MessageAccess1")]
impl MessageAccess {
    fn set_folder(&self, name: String) {
        lock(&self.0).folders.push(name);
    }

    async fn push_message(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        file: String,
        folder: String,
        _args: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<(OwnedObjectPath, HashMap<String, OwnedValue>)> {
        let content = std::fs::read_to_string(&file).unwrap_or_default();
        let ok = {
            let mut seen = lock(&self.0);
            seen.pushed.push((folder, content));
            !seen.fail_push
        };
        transfer(server, &self.0, ok).await
    }
}

pub struct Message {
    pub seen: Shared,
    pub folder: String,
    pub content: Vec<u8>,
}

#[zbus::interface(name = "org.bluez.obex.Message1")]
impl Message {
    #[zbus(property)]
    fn folder(&self) -> String {
        self.folder.clone()
    }

    #[zbus(property, name = "Type")]
    fn kind(&self) -> String {
        "sms-gsm".into()
    }

    async fn get(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        file: String,
        _attachment: bool,
    ) -> zbus::fdo::Result<(OwnedObjectPath, HashMap<String, OwnedValue>)> {
        std::fs::write(&file, &self.content).unwrap();
        transfer(server, &self.seen, true).await
    }
}

/// The PBAP session (lot PL-05): `PullAll` writes the phone book given.
pub struct Phonebook(pub Shared, pub Option<Vec<u8>>);

#[zbus::interface(name = "org.bluez.obex.PhonebookAccess1")]
impl Phonebook {
    fn select(&self, _location: String, _phonebook: String) {}

    async fn pull_all(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        file: String,
        _filters: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<(OwnedObjectPath, HashMap<String, OwnedValue>)> {
        let book = self
            .1
            .clone()
            .unwrap_or_else(|| PHONEBOOK.as_bytes().to_vec());
        std::fs::write(&file, book).unwrap();
        lock(&self.0).pulled.push(file);
        transfer(server, &self.0, true).await
    }
}

/// The phone book the fake phone gives.
pub const PHONEBOOK: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Claire Martin\r\nTEL;TYPE=CELL:06 12 34 56 78\r\nEMAIL:claire@example.org\r\nEND:VCARD\r\n\
BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Maman\r\nTEL:+33 6 00 00 00 01\r\nEND:VCARD\r\n";

/// The fake obexd.
pub struct Fake {
    pub connection: zbus::blocking::Connection,
    pub seen: Shared,
    next: std::sync::atomic::AtomicU32,
}

impl Fake {
    pub fn start(bus: &mut super::Bus) -> Self {
        let seen = Shared::default();
        let connection = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name("org.bluez.obex")
            .unwrap()
            .serve_at("/", zbus::fdo::ObjectManager)
            .unwrap()
            .serve_at("/org/bluez/obex", Client(seen.clone()))
            .unwrap()
            .build()
            .unwrap();
        bus.served.push(connection.clone());
        Self {
            connection,
            seen,
            next: std::sync::atomic::AtomicU32::new(1),
        }
    }

    /// The phone reports a new message in `folder` (`TELECOM/MSG/INBOX`).
    pub fn new_message(&self, folder: &str, content: &[u8]) {
        let n = self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let message = Message {
            seen: self.seen.clone(),
            folder: folder.to_owned(),
            content: content.to_vec(),
        };
        self.connection
            .object_server()
            .at(format!("{SESSION}/message{n}").as_str(), message)
            .unwrap();
    }

    pub fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        lock(&self.seen)
    }
}
