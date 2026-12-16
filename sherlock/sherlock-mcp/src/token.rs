//! The access tokens of the servers at an address (lot A-57), in the Secret Service keyring
//! (GNOME Keyring, KWallet, KeePassXC on the session bus), as the saved hosts' passwords (lot
//! T-04): never in `mcp.json`, nor on a command line, nor in a log. sherlockd reads a server's
//! token when it connects to it and sends it as `Authorization: Bearer`, to that address only.
//! Without a keyring, or with a locked one, nothing is kept and nothing is found: the server is
//! spoken to without a token. Every call has a time limit; none runs on an interface thread.

use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const SERVICE: &str = "org.freedesktop.secrets";
const PATH: &str = "/org/freedesktop/secrets";
const INTERFACE: &str = "org.freedesktop.Secret.Service";
const ITEM: &str = "org.freedesktop.Secret.Item";
const DEFAULT: &str = "/org/freedesktop/secrets/aliases/default";
/// The schema of the servers' tokens: `server` finds one.
pub const SCHEMA: &str = "org.sherlockos.McpServer";
const TIMEOUT: Duration = Duration::from_secs(5);
/// The longest token kept or read, in bytes.
pub const MAX_TOKEN: usize = 8192;

type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// The attributes that find the token of `server`.
pub fn attributes(server: &str) -> HashMap<&str, &str> {
    HashMap::from([("xdg:schema", SCHEMA), ("server", server)])
}

/// Whether `token` can be sent in a header: printable ASCII without spaces, `MAX_TOKEN` bytes
/// at most, not empty.
pub fn valid(token: &str) -> bool {
    !token.is_empty() && token.len() <= MAX_TOKEN && token.bytes().all(|b| b.is_ascii_graphic())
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

fn items(connection: &Connection, server: &str) -> zbus::Result<Vec<OwnedObjectPath>> {
    let service = Proxy::new(connection, SERVICE, PATH, INTERFACE)?;
    let (unlocked, _locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
        service.call("SearchItems", &(attributes(server),))?;
    Ok(unlocked)
}

/// The token kept for `server`, if an unlocked keyring has a valid one.
pub fn find(server: &str) -> Option<String> {
    let found = (|| -> zbus::Result<Option<String>> {
        let (connection, session) = open()?;
        let Some(item) = items(&connection, server)?.into_iter().next() else {
            return Ok(None);
        };
        let item = Proxy::new(&connection, SERVICE, item.as_str(), ITEM)?;
        let (_, _, value, _): Secret = item.call("GetSecret", &(session,))?;
        Ok(String::from_utf8(value).ok().filter(|t| valid(t)))
    })();
    found.ok().flatten()
}

/// Keeps `token` for `server`, replacing the old one. False without a keyring, when it is
/// locked (it would ask through a prompt), or for a token that is not one (`valid`).
pub fn keep(server: &str, label: &str, token: &str) -> bool {
    if !valid(token) {
        return false;
    }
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
                Value::from(attributes(server)),
            ),
        ]);
        let secret: Secret = (
            session,
            Vec::new(),
            token.as_bytes().to_vec(),
            "text/plain".to_owned(),
        );
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) =
            collection.call("CreateItem", &(properties, secret, true))?;
        Ok(prompt.as_str() == "/")
    })();
    kept.unwrap_or(false)
}

/// Forgets the token of `server` (the server removed). Nothing without a keyring.
pub fn forget(server: &str) {
    let _ = (|| -> zbus::Result<()> {
        let (connection, _) = open()?;
        for item in items(&connection, server)? {
            let item = Proxy::new(&connection, SERVICE, item.as_str(), ITEM)?;
            let _: OwnedObjectPath = item.call("Delete", &())?;
        }
        Ok(())
    })();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_found_by_its_server_and_must_fit_in_a_header() {
        let a = attributes("notion");
        assert_eq!(a.get("xdg:schema"), Some(&SCHEMA));
        assert_eq!(a.get("server"), Some(&"notion"));
        assert!(valid("ghp_0123456789abcdef"));
        assert!(valid("eyJhbGciOi.eyJzdWIi.sig-_~+/="));
        for bad in [
            "",
            "with space",
            "line\nbreak",
            "é",
            &"x".repeat(MAX_TOKEN + 1),
        ] {
            assert!(!valid(bad), "{bad:?}");
        }
    }
}
