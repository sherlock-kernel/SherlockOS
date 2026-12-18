//! Where the keys are kept (ADR 0079): the Secret Service keyring, never a file.
//!
//! - The computer's key and certificate (`kind` `own`): one item, made at the first start.
//! - Each paired phone's certificate (`kind` `device`, `device` its id, `name` its name): what a
//!   link must show to be trusted. A pin is public, but a pin written by
//!   someone else would let a stranger in: it is kept where the key is.
//!
//! The service reads them through `Vault`; `SecretService` is the keyring, `Memory` the tests'.
//! A keyring that is missing or locked is an error: the service then waits, and pairs nothing.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zeroize::Zeroizing;

const SERVICE: &str = "org.freedesktop.secrets";
const PATH: &str = "/org/freedesktop/secrets";
const INTERFACE: &str = "org.freedesktop.Secret.Service";
const ITEM: &str = "org.freedesktop.Secret.Item";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const DEFAULT: &str = "/org/freedesktop/secrets/aliases/default";
/// The schema of the items: `kind` and `device` find one.
pub const SCHEMA: &str = "org.sherlockos.Android";
const TIMEOUT: Duration = Duration::from_secs(5);
/// The longest secret read: a key and a certificate are a few KiB.
const MAX_SECRET: usize = 64 * 1024;
/// The most phones kept.
pub const MAX_DEVICES: usize = 32;

/// A paired phone, as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub device_id: String,
    pub name: String,
    pub certificate: Vec<u8>,
}

/// Why the keyring did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No keyring on the bus.
    Missing,
    /// The keyring is locked (it would ask through a prompt).
    Locked,
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Missing => f.write_str("no keyring"),
            Error::Locked => f.write_str("the keyring is locked"),
            Error::Other(why) => f.write_str(why),
        }
    }
}

impl From<zbus::Error> for Error {
    fn from(error: zbus::Error) -> Self {
        match &error {
            zbus::Error::MethodError(name, _, _)
                if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown" =>
            {
                Error::Missing
            }
            zbus::Error::MethodError(name, _, _)
                if name.as_str() == "org.freedesktop.Secret.Error.IsLocked" =>
            {
                Error::Locked
            }
            _ => Error::Other(error.to_string()),
        }
    }
}

/// Where the service keeps its keys.
pub trait Vault: Send + Sync {
    /// The computer's key and certificate (`kdeconnect::Own::to_secret`), if kept.
    fn own(&self) -> Result<Option<Zeroizing<Vec<u8>>>, Error>;
    fn keep_own(&self, secret: &[u8]) -> Result<(), Error>;
    /// The paired phones.
    fn pins(&self) -> Result<Vec<Pin>, Error>;
    fn keep_pin(&self, pin: &Pin) -> Result<(), Error>;
    fn forget_pin(&self, device_id: &str) -> Result<(), Error>;
}

/// The tests' vault, in memory; `locked` makes every call fail as a locked keyring.
#[derive(Debug, Default, Clone)]
pub struct Memory {
    inner: Arc<Mutex<MemoryInner>>,
}

#[derive(Debug, Default)]
struct MemoryInner {
    own: Option<Vec<u8>>,
    pins: BTreeMap<String, Pin>,
    locked: bool,
}

impl Memory {
    pub fn set_locked(&self, locked: bool) {
        self.lock().locked = locked;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MemoryInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn open(&self) -> Result<std::sync::MutexGuard<'_, MemoryInner>, Error> {
        let inner = self.lock();
        match inner.locked {
            true => Err(Error::Locked),
            false => Ok(inner),
        }
    }
}

impl Vault for Memory {
    fn own(&self) -> Result<Option<Zeroizing<Vec<u8>>>, Error> {
        Ok(self.open()?.own.clone().map(Zeroizing::new))
    }

    fn keep_own(&self, secret: &[u8]) -> Result<(), Error> {
        self.open()?.own = Some(secret.to_vec());
        Ok(())
    }

    fn pins(&self) -> Result<Vec<Pin>, Error> {
        Ok(self.open()?.pins.values().cloned().collect())
    }

    fn keep_pin(&self, pin: &Pin) -> Result<(), Error> {
        self.open()?.pins.insert(pin.device_id.clone(), pin.clone());
        Ok(())
    }

    fn forget_pin(&self, device_id: &str) -> Result<(), Error> {
        self.open()?.pins.remove(device_id);
        Ok(())
    }
}

type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// The Secret Service keyring on a session bus.
#[derive(Debug, Clone)]
pub struct SecretService {
    bus: Connection,
}

impl SecretService {
    pub fn new(bus: Connection) -> SecretService {
        SecretService { bus }
    }

    /// The session bus, with this module's time limit.
    pub fn session() -> Result<SecretService, Error> {
        let bus = zbus::blocking::connection::Builder::session()?
            .method_timeout(TIMEOUT)
            .build()?;
        Ok(SecretService::new(bus))
    }

    fn session_path(&self) -> Result<OwnedObjectPath, Error> {
        let service = Proxy::new(&self.bus, SERVICE, PATH, INTERFACE)?;
        let (_, session): (OwnedValue, OwnedObjectPath) =
            service.call("OpenSession", &("plain", Value::from("")))?;
        Ok(session)
    }

    fn search(&self, attributes: &HashMap<&str, &str>) -> Result<Vec<OwnedObjectPath>, Error> {
        let service = Proxy::new(&self.bus, SERVICE, PATH, INTERFACE)?;
        let (unlocked, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            service.call("SearchItems", &(attributes,))?;
        if unlocked.is_empty() && !locked.is_empty() {
            return Err(Error::Locked);
        }
        Ok(unlocked)
    }

    fn secret(
        &self,
        item: &OwnedObjectPath,
        session: &OwnedObjectPath,
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        let item = Proxy::new(&self.bus, SERVICE, item.as_str(), ITEM)?;
        let (_, _, value, _): Secret = item.call("GetSecret", &(session,))?;
        let value = Zeroizing::new(value);
        if value.len() > MAX_SECRET {
            return Err(Error::Other("a secret too long".into()));
        }
        Ok(value)
    }

    fn create(
        &self,
        label: &str,
        attributes: HashMap<&str, &str>,
        value: &[u8],
    ) -> Result<(), Error> {
        let session = self.session_path()?;
        let collection = Proxy::new(&self.bus, SERVICE, DEFAULT, COLLECTION)?;
        let properties: HashMap<&str, Value<'_>> = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(label)),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Value::from(attributes),
            ),
        ]);
        let secret: Secret = (
            session,
            Vec::new(),
            value.to_vec(),
            "application/octet-stream".to_owned(),
        );
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) =
            collection.call("CreateItem", &(properties, secret, true))?;
        match prompt.as_str() {
            "/" => Ok(()),
            _ => Err(Error::Locked),
        }
    }

    fn delete(&self, attributes: &HashMap<&str, &str>) -> Result<(), Error> {
        for item in self.search(attributes)? {
            let item = Proxy::new(&self.bus, SERVICE, item.as_str(), ITEM)?;
            let _: OwnedObjectPath = item.call("Delete", &())?;
        }
        Ok(())
    }
}

/// The attributes of the computer's key.
pub fn own_attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([("xdg:schema", SCHEMA), ("kind", "own")])
}

/// The attributes of one phone's pin, or of every pin without `device_id`.
pub fn pin_attributes(device_id: Option<&str>) -> HashMap<&str, &str> {
    let mut attributes = HashMap::from([("xdg:schema", SCHEMA), ("kind", "device")]);
    if let Some(id) = device_id {
        attributes.insert("device", id);
    }
    attributes
}

impl Vault for SecretService {
    fn own(&self) -> Result<Option<Zeroizing<Vec<u8>>>, Error> {
        let Some(item) = self.search(&own_attributes())?.into_iter().next() else {
            return Ok(None);
        };
        let session = self.session_path()?;
        self.secret(&item, &session).map(Some)
    }

    fn keep_own(&self, secret: &[u8]) -> Result<(), Error> {
        self.create(
            sherlock_ui::android::KEYRING_OWN.get(),
            own_attributes(),
            secret,
        )
    }

    fn pins(&self) -> Result<Vec<Pin>, Error> {
        let items = self.search(&pin_attributes(None))?;
        let session = self.session_path()?;
        let mut pins = Vec::new();
        for item in items.into_iter().take(MAX_DEVICES) {
            let proxy = Proxy::new(&self.bus, SERVICE, item.as_str(), ITEM)?;
            let attributes: HashMap<String, String> = proxy.get_property("Attributes")?;
            let Some(device_id) = attributes.get("device") else {
                continue;
            };
            if !kdeconnect::identity::valid_device_id(device_id) {
                continue;
            }
            let certificate = self.secret(&item, &session)?;
            if kdeconnect::der::fields(&certificate).is_none() {
                continue;
            }
            pins.push(Pin {
                device_id: device_id.clone(),
                name: name_of(attributes.get("name").map(String::as_str)),
                certificate: certificate.to_vec(),
            });
        }
        Ok(pins)
    }

    fn keep_pin(&self, pin: &Pin) -> Result<(), Error> {
        let label = sherlock_ui::t!("android-keyring-phone", name = pin.name.as_str());
        let mut attributes = pin_attributes(Some(&pin.device_id));
        attributes.insert("name", &pin.name);
        self.create(&label, attributes, &pin.certificate)
    }

    fn forget_pin(&self, device_id: &str) -> Result<(), Error> {
        self.delete(&pin_attributes(Some(device_id)))
    }
}

/// A phone's name as kept, cleaned again: the keyring can be written by others.
fn name_of(kept: Option<&str>) -> String {
    let name = kdeconnect::identity::clean_name(kept.unwrap_or_default());
    if name.is_empty() {
        "Android".to_owned()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_name_is_cleaned_again() {
        assert_eq!(name_of(Some("Galaxy S24")), "Galaxy S24");
        assert_eq!(name_of(Some("<>")), "Android");
        assert_eq!(name_of(None), "Android");
    }

    #[test]
    fn the_memory_vault_keeps_and_locks() {
        let vault = Memory::default();
        assert_eq!(vault.own().unwrap(), None);
        vault.keep_own(b"key").unwrap();
        assert_eq!(
            vault.own().unwrap().as_deref().map(Vec::as_slice),
            Some(&b"key"[..])
        );
        let pin = Pin {
            device_id: "740bd4b9b4184ee497d6caf1da8151be".into(),
            name: "Pixel".into(),
            certificate: vec![1, 2],
        };
        vault.keep_pin(&pin).unwrap();
        assert_eq!(vault.pins().unwrap(), vec![pin.clone()]);
        vault.set_locked(true);
        assert_eq!(vault.pins(), Err(Error::Locked));
        vault.set_locked(false);
        vault.forget_pin(&pin.device_id).unwrap();
        assert!(vault.pins().unwrap().is_empty());
    }

    #[test]
    fn items_are_found_by_their_kind_and_device() {
        assert_eq!(own_attributes().get("kind"), Some(&"own"));
        let one = pin_attributes(Some("abc"));
        assert_eq!(one.get("device"), Some(&"abc"));
        assert_eq!(one.get("xdg:schema"), Some(&SCHEMA));
        assert_eq!(pin_attributes(None).get("device"), None);
    }
}
