//! obexd, BlueZ's OBEX client (`org.bluez.obex` on the session bus, started by D-Bus): the MAP
//! and PBAP sessions with the phone, a message fetched, a reply pushed (ADR 0078). The files it
//! writes and reads are in `$XDG_RUNTIME_DIR/sherlockos-phone` (`Folder`), 0700, each removed
//! once read.

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

pub const SERVICE: &str = "org.bluez.obex";
pub const CLIENT_PATH: &str = "/org/bluez/obex";
pub const CLIENT: &str = "org.bluez.obex.Client1";
pub const MESSAGE_ACCESS: &str = "org.bluez.obex.MessageAccess1";
pub const MESSAGE: &str = "org.bluez.obex.Message1";
pub const TRANSFER: &str = "org.bluez.obex.Transfer1";
pub const PHONEBOOK: &str = "org.bluez.obex.PhonebookAccess1";

/// The folder of the files exchanged with obexd, for the user alone.
#[derive(Debug, Clone)]
pub struct Folder {
    pub path: PathBuf,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

impl Folder {
    /// `$XDG_RUNTIME_DIR/sherlockos-phone`.
    pub fn session(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<Self> {
        let runtime = var("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?;
        Some(Self {
            path: Path::new(&runtime).join("sherlockos-phone"),
        })
    }

    /// The folder made (0700), what an earlier service left in it removed.
    pub fn prepare(&self) -> std::io::Result<()> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.path)?;
        for entry in std::fs::read_dir(&self.path)?.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
        Ok(())
    }

    /// A new file name in the folder, `<prefix>-<n>.<extension>`, not created.
    pub fn name(&self, prefix: &str, extension: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        self.path
            .join(format!("{prefix}-{}-{n}.{extension}", std::process::id()))
    }

    /// `content` written to a new file of the folder, 0600.
    pub fn write(&self, prefix: &str, extension: &str, content: &[u8]) -> std::io::Result<PathBuf> {
        let path = self.name(prefix, extension);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        file.write_all(content)?;
        Ok(path)
    }
}

/// Reads at most `max` bytes of `path`, then removes it: a file of the phone lives for one read.
pub fn take(path: &Path, max: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let read = std::fs::File::open(path).and_then(|file| {
        let mut bytes = Vec::new();
        file.take(max as u64 + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    });
    let _ = std::fs::remove_file(path);
    let bytes = read?;
    if bytes.len() > max {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file too large",
        ));
    }
    Ok(bytes)
}

/// A session with the phone at `address`: `map` or `pbap`. May wait for the phone (until the
/// connection's method timeout): run off the service's loop (`spawn`).
pub async fn create_session(
    session: &Connection,
    address: &str,
    target: &str,
) -> zbus::Result<String> {
    let mut args: HashMap<&str, Value<'_>> = HashMap::new();
    args.insert("Target", Value::from(target));
    let reply = session
        .call_method(
            Some(SERVICE),
            CLIENT_PATH,
            Some(CLIENT),
            "CreateSession",
            &(address, args),
        )
        .await?;
    let path: OwnedObjectPath = reply.body().deserialize()?;
    Ok(path.to_string())
}

/// MAP's working folder set to `folder` (`telecom/msg`).
pub async fn set_folder(session: &Connection, map: &str, folder: &str) -> zbus::Result<()> {
    session
        .call_method(
            Some(SERVICE),
            map,
            Some(MESSAGE_ACCESS),
            "SetFolder",
            &(folder,),
        )
        .await?;
    Ok(())
}

/// Ends a session; an error is only logged.
pub async fn remove_session(session: &Connection, path: &str) {
    let Ok(path) = zbus::zvariant::ObjectPath::try_from(path) else {
        return;
    };
    let removed = session
        .call_method(
            Some(SERVICE),
            CLIENT_PATH,
            Some(CLIENT),
            "RemoveSession",
            &(path,),
        )
        .await;
    if let Err(error) = removed {
        tracing::debug!(%error, "obexd's session not removed");
    }
}

/// A transfer started: its path and its status now (`queued`, `active`, `complete`, `error`).
pub type Started = (String, String);

fn started(reply: &zbus::Message) -> zbus::Result<Started> {
    let (path, properties): (OwnedObjectPath, HashMap<String, OwnedValue>) =
        reply.body().deserialize()?;
    let status = properties
        .get("Status")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| String::try_from(v).ok())
        .unwrap_or_default();
    Ok((path.to_string(), status))
}

/// The message at `message` fetched into `file` (bMessage), without attachments.
pub async fn get(session: &Connection, message: &str, file: &Path) -> zbus::Result<Started> {
    let reply = session
        .call_method(
            Some(SERVICE),
            message,
            Some(MESSAGE),
            "Get",
            &(file.to_string_lossy().as_ref(), false),
        )
        .await?;
    started(&reply)
}

/// The bMessage in `file` pushed to `folder` (`outbox`) of the MAP session `map`.
pub async fn push(
    session: &Connection,
    map: &str,
    file: &Path,
    folder: &str,
) -> zbus::Result<Started> {
    let mut args: HashMap<&str, Value<'_>> = HashMap::new();
    args.insert("Charset", Value::from("utf8"));
    let reply = session
        .call_method(
            Some(SERVICE),
            map,
            Some(MESSAGE_ACCESS),
            "PushMessage",
            &(file.to_string_lossy().as_ref(), folder, args),
        )
        .await?;
    started(&reply)
}
