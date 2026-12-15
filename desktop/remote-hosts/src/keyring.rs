//! The secrets of the saved hosts in the Secret Service keyring (lot T-04): GNOME Keyring,
//! KWallet or KeePassXC on the session bus, as Evidence keeps its servers' passwords (lot
//! E-07b). A password or a key's passphrase is never written in a file nor on a command line.
//! Without a keyring, or with a locked one, nothing is kept and nothing is found: ssh asks in
//! the terminal. Every call has a time limit; none runs on an interface thread.

use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const SERVICE: &str = "org.freedesktop.secrets";
const PATH: &str = "/org/freedesktop/secrets";
const INTERFACE: &str = "org.freedesktop.Secret.Service";
const DEFAULT: &str = "/org/freedesktop/secrets/aliases/default";
/// The schema of the hosts' secrets: `alias` and `kind` find one.
pub const SCHEMA: &str = "org.sherlockos.RemoteHost";
const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_SECRET: usize = 4096;

type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// What a secret opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The host's password.
    Password,
    /// The passphrase of the host's key.
    Passphrase,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Passphrase => "passphrase",
        }
    }
}

/// The attributes that find the secret of `kind` for the host `alias`.
pub fn attributes(alias: &str, kind: Kind) -> HashMap<&str, &str> {
    HashMap::from([
        ("xdg:schema", SCHEMA),
        ("alias", alias),
        ("kind", kind.word()),
    ])
}

fn open() -> zbus::Result<(Connection, OwnedObjectPath)> {
    let connection = zbus::blocking::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()?;
    let service = Proxy::new(&connection, SERVICE, PATH, INTERFACE)?;
    let (_, session): (OwnedValue, OwnedObjectPath) =
        service.call("OpenSession", &("plain", Value::from("")))?;
    Ok((connection, session))
}

fn items(connection: &Connection, alias: &str, kind: Kind) -> zbus::Result<Vec<OwnedObjectPath>> {
    let service = Proxy::new(connection, SERVICE, PATH, INTERFACE)?;
    let (unlocked, _locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
        service.call("SearchItems", &(attributes(alias, kind),))?;
    Ok(unlocked)
}

/// The secret of `kind` kept for `alias`, if an unlocked keyring has it.
pub fn find(alias: &str, kind: Kind) -> Option<String> {
    let found = (|| -> zbus::Result<Option<String>> {
        let (connection, session) = open()?;
        let Some(item) = items(&connection, alias, kind)?.into_iter().next() else {
            return Ok(None);
        };
        let item = Proxy::new(
            &connection,
            SERVICE,
            item.as_str(),
            "org.freedesktop.Secret.Item",
        )?;
        let (_, _, value, _): Secret = item.call("GetSecret", &(session,))?;
        if value.len() > MAX_SECRET {
            return Ok(None);
        }
        Ok(String::from_utf8(value).ok())
    })();
    found.unwrap_or_else(|error| {
        tracing::info!(%error, "no keyring to read");
        None
    })
}

/// Keeps `secret` for `alias`, replacing the old one. False without a keyring, or when it is
/// locked (it would ask through a prompt).
pub fn keep(alias: &str, kind: Kind, label: &str, secret: &str) -> bool {
    let kept = (|| -> zbus::Result<bool> {
        let (connection, session) = open()?;
        let collection = Proxy::new(
            &connection,
            SERVICE,
            DEFAULT,
            "org.freedesktop.Secret.Collection",
        )?;
        let properties: HashMap<&str, Value<'_>> = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(label)),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Value::from(attributes(alias, kind)),
            ),
        ]);
        let secret: Secret = (
            session,
            Vec::new(),
            secret.as_bytes().to_vec(),
            "text/plain".to_owned(),
        );
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) =
            collection.call("CreateItem", &(properties, secret, true))?;
        Ok(prompt.as_str() == "/")
    })();
    kept.unwrap_or_else(|error| {
        tracing::info!(%error, "no keyring to keep the secret");
        false
    })
}

/// Forgets the secret of `kind` for `alias` (a host removed, or its password no longer kept).
pub fn forget(alias: &str, kind: Kind) {
    let done = (|| -> zbus::Result<()> {
        let (connection, _) = open()?;
        for item in items(&connection, alias, kind)? {
            let item = Proxy::new(
                &connection,
                SERVICE,
                item.as_str(),
                "org.freedesktop.Secret.Item",
            )?;
            let _: OwnedObjectPath = item.call("Delete", &())?;
        }
        Ok(())
    })();
    if let Err(error) = done {
        tracing::info!(%error, "no keyring to forget the secret");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_found_by_its_host_and_its_kind() {
        let a = attributes("nas", Kind::Passphrase);
        assert_eq!(a.get("xdg:schema"), Some(&SCHEMA));
        assert_eq!(a.get("alias"), Some(&"nas"));
        assert_eq!(a.get("kind"), Some(&"passphrase"));
        assert_eq!(
            attributes("nas", Kind::Password).get("kind"),
            Some(&"password")
        );
    }
}
