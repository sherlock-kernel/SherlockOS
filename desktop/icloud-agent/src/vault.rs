//! Where the session is kept (ADR 0077, « The session in the Secret Service keyring »): one item
//! of schema `org.sherlockos.ICloud` in the default collection of the Secret Service (GNOME
//! Keyring in SherlockOS, unlocked at login), never a file. Without a keyring, or with a locked
//! one, nothing is kept and nothing is found: the session lives in the service's memory. Every
//! call has a time limit; nothing here logs a secret.

use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

/// What keeps the session's document.
pub trait Vault: Send {
    /// The document kept, if any.
    fn load(&self) -> Option<Vec<u8>>;
    /// Keeps `document`, replacing the one kept. False when it could not be kept.
    fn keep(&self, document: &[u8], label: &str) -> bool;
    /// Forgets the document kept.
    fn forget(&self);
}

const SERVICE: &str = "org.freedesktop.secrets";
const PATH: &str = "/org/freedesktop/secrets";
const INTERFACE: &str = "org.freedesktop.Secret.Service";
const ITEM: &str = "org.freedesktop.Secret.Item";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const DEFAULT: &str = "/org/freedesktop/secrets/aliases/default";
/// The schema of the session's item.
pub const SCHEMA: &str = "org.sherlockos.ICloud";
const TIMEOUT: Duration = Duration::from_secs(5);

type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// The item of the session.
pub const SESSION: &str = "icloud";
/// The item of the app-specific password of calendars and contacts (lots IC-11 and IC-12).
pub const DAV: &str = "icloud-dav";

/// The Secret Service of the session bus, for one item: the session's (`SESSION`) or the
/// app-specific password's (`DAV`).
pub struct SecretService {
    connection: Connection,
    service: &'static str,
}

impl SecretService {
    /// The session's item.
    pub fn new() -> zbus::Result<Self> {
        Self::for_item(SESSION)
    }

    /// The item of attribute `service`.
    pub fn for_item(service: &'static str) -> zbus::Result<Self> {
        let connection = zbus::blocking::connection::Builder::session()?
            .method_timeout(TIMEOUT)
            .build()?;
        Ok(Self {
            connection,
            service,
        })
    }

    fn attributes(&self) -> HashMap<&'static str, &'static str> {
        HashMap::from([("xdg:schema", SCHEMA), ("service", self.service)])
    }

    /// A plain session: the bus is the user's own.
    fn session(&self) -> zbus::Result<OwnedObjectPath> {
        let service = Proxy::new(&self.connection, SERVICE, PATH, INTERFACE)?;
        let (_, session): (OwnedValue, OwnedObjectPath) =
            service.call("OpenSession", &("plain", Value::from("")))?;
        Ok(session)
    }

    fn items(&self) -> zbus::Result<Vec<OwnedObjectPath>> {
        let service = Proxy::new(&self.connection, SERVICE, PATH, INTERFACE)?;
        let (unlocked, _locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            service.call("SearchItems", &(self.attributes(),))?;
        Ok(unlocked)
    }
}

impl Vault for SecretService {
    fn load(&self) -> Option<Vec<u8>> {
        let found = (|| -> zbus::Result<Option<Vec<u8>>> {
            let session = self.session()?;
            let Some(item) = self.items()?.into_iter().next() else {
                return Ok(None);
            };
            let item = Proxy::new(&self.connection, SERVICE, item.as_str(), ITEM)?;
            let (_, _, value, _): Secret = item.call("GetSecret", &(session,))?;
            Ok((value.len() <= icloud::MAX_DOCUMENT).then_some(value))
        })();
        match found {
            Ok(found) => found,
            Err(error) => {
                tracing::info!(%error, "keyring: nothing read");
                None
            }
        }
    }

    fn keep(&self, document: &[u8], label: &str) -> bool {
        let kept = (|| -> zbus::Result<bool> {
            let session = self.session()?;
            let collection = Proxy::new(&self.connection, SERVICE, DEFAULT, COLLECTION)?;
            let properties: HashMap<&str, Value<'_>> = HashMap::from([
                ("org.freedesktop.Secret.Item.Label", Value::from(label)),
                (
                    "org.freedesktop.Secret.Item.Attributes",
                    Value::from(self.attributes()),
                ),
            ]);
            let secret: Secret = (
                session,
                Vec::new(),
                document.to_vec(),
                "application/json".to_owned(),
            );
            let (_, prompt): (OwnedObjectPath, OwnedObjectPath) =
                collection.call("CreateItem", &(properties, secret, true))?;
            // A prompt means a locked keyring: nothing is kept rather than a window asked.
            Ok(prompt.as_str() == "/")
        })();
        match kept {
            Ok(kept) => kept,
            Err(error) => {
                tracing::info!(%error, "keyring: nothing kept");
                false
            }
        }
    }

    fn forget(&self) {
        let forgotten = (|| -> zbus::Result<()> {
            for item in self.items()? {
                let item = Proxy::new(&self.connection, SERVICE, item.as_str(), ITEM)?;
                let _: OwnedObjectPath = item.call("Delete", &())?;
            }
            Ok(())
        })();
        if let Err(error) = forgotten {
            tracing::warn!(%error, "keyring: the session could not be forgotten");
        }
    }
}

/// A vault in memory: the tests', and the service's when there is no keyring.
#[derive(Default)]
pub struct Memory {
    document: std::sync::Mutex<Option<Vec<u8>>>,
    /// Refuses to keep, as a locked keyring.
    pub locked: bool,
}

impl Memory {
    /// A vault that refuses to keep, as a locked keyring.
    pub fn locked() -> Self {
        Self {
            locked: true,
            ..Self::default()
        }
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Vec<u8>>> {
        self.document
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Vault for Memory {
    fn load(&self) -> Option<Vec<u8>> {
        self.slot().clone()
    }

    fn keep(&self, document: &[u8], _label: &str) -> bool {
        if self.locked {
            return false;
        }
        *self.slot() = Some(document.to_vec());
        true
    }

    fn forget(&self) {
        *self.slot() = None;
    }
}

impl<V: Vault + Sync> Vault for std::sync::Arc<V> {
    fn load(&self) -> Option<Vec<u8>> {
        (**self).load()
    }

    fn keep(&self, document: &[u8], label: &str) -> bool {
        (**self).keep(document, label)
    }

    fn forget(&self) {
        (**self).forget();
    }
}

impl Vault for Box<dyn Vault> {
    fn load(&self) -> Option<Vec<u8>> {
        (**self).load()
    }

    fn keep(&self, document: &[u8], label: &str) -> bool {
        (**self).keep(document, label)
    }

    fn forget(&self) {
        (**self).forget();
    }
}
