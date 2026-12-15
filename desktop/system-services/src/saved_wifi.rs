//! The Wi-Fi networks NetworkManager keeps (lot UX-30): every saved connection of type Wi-Fi,
//! whether its network is around or not, for Control Room's « Réseaux enregistrés ». Each
//! can be joined by itself or not (`connection.autoconnect`), counted as metered
//! (`connection.metered`), forgotten, and its password read (`GetSecrets`). They come in the
//! order NetworkManager tries them when several are around: the highest
//! `connection.autoconnect-priority` first, then the one used last (`connection.timestamp`).
//!
//! A setting is changed as NetworkManager's own tools do: the settings are read
//! (`GetSettings`, which never holds a secret), one key is changed, and the whole is given
//! back to `Update`, which keeps the secrets it already has when it is given none.

use std::collections::HashMap;

use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::network::{CONNECTION, SERVICE, SETTINGS, SETTINGS_PATH};
use crate::secret::Secret;
use crate::{Problem, Result};

/// `NM_METERED_YES` and `NM_METERED_UNKNOWN` (NetworkManager guesses) of `connection.metered`.
const METERED_YES: i32 = 1;
const METERED_UNKNOWN: i32 = 0;
/// The setting that holds a Wi-Fi network's password, and the keys it may be under: a
/// personal WPA, WPA2 or WPA3 password, or the first WEP key.
const SECURITY: &str = "802-11-wireless-security";
const PASSWORD_KEYS: [&str; 2] = ["psk", "wep-key0"];
/// Longest name of a network shown, in characters: a name is 32 bytes at most.
const MAX_NAME: usize = 32;
/// The most connections read, of every kind: a computer that travelled keeps many networks,
/// and each is one call to NetworkManager.
pub const MAX_LISTED: usize = 256;

/// A Wi-Fi network NetworkManager keeps a connection for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// Its connection among NetworkManager's settings.
    pub path: String,
    /// The name of the network.
    pub ssid: String,
    /// Joined by itself when it is around.
    pub auto: bool,
    /// Its rank among those joined by themselves: the highest is tried first.
    pub priority: i32,
    /// Counted as metered: applications are told to spare the data.
    pub metered: bool,
    /// When it was last in use, in seconds since 1970; 0 when it never was.
    pub used: u64,
    /// It keeps a password that can be shown: a personal network's, or a WEP key.
    pub password: bool,
}

/// The settings of a connection, as `GetSettings` gives them and `Update` takes them.
type Stored = HashMap<String, HashMap<String, OwnedValue>>;

fn value<T>(stored: &Stored, setting: &str, key: &str) -> Option<T>
where
    T: TryFrom<OwnedValue>,
{
    let value = stored.get(setting)?.get(key)?.try_clone().ok()?;
    T::try_from(value).ok()
}

/// What `stored` says of a saved Wi-Fi network; `None` when it is not one.
pub fn saved(path: &str, stored: &Stored) -> Option<Saved> {
    let ssid: Vec<u8> = value(stored, "802-11-wireless", "ssid")?;
    if ssid.is_empty() {
        return None;
    }
    let name: String = String::from_utf8_lossy(&ssid)
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    let management: Option<String> = value(stored, SECURITY, "key-mgmt");
    let password = matches!(management.as_deref(), Some("wpa-psk" | "sae" | "none"));
    Some(Saved {
        path: path.to_owned(),
        ssid: name,
        auto: value(stored, "connection", "autoconnect").unwrap_or(true),
        priority: value(stored, "connection", "autoconnect-priority").unwrap_or(0),
        metered: value::<i32>(stored, "connection", "metered") == Some(METERED_YES),
        used: value(stored, "connection", "timestamp").unwrap_or(0),
        password,
    })
}

/// The order NetworkManager tries them in: the highest priority, then the one used last;
/// then by name, so that the list does not move between two readings.
pub fn ordered(mut networks: Vec<Saved>) -> Vec<Saved> {
    networks.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then(b.used.cmp(&a.used))
            .then_with(|| a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    networks
}

async fn settings(bus: &Connection, path: &str) -> Result<Stored> {
    let reply = bus
        .call_method(Some(SERVICE), path, Some(CONNECTION), "GetSettings", &())
        .await?;
    Ok(reply.body().deserialize()?)
}

/// Every saved Wi-Fi network, in order (`ordered`); `MAX_LISTED` connections are read at most.
/// A connection that cannot be read (deleted meanwhile) is left out.
pub async fn list(bus: &Connection) -> Result<Vec<Saved>> {
    let reply = bus
        .call_method(
            Some(SERVICE),
            SETTINGS_PATH,
            Some(SETTINGS),
            "ListConnections",
            &(),
        )
        .await?;
    let connections: Vec<OwnedObjectPath> = reply.body().deserialize()?;
    let mut found = Vec::new();
    for connection in connections.into_iter().take(MAX_LISTED) {
        match settings(bus, connection.as_str()).await {
            Ok(stored) => found.extend(saved(connection.as_str(), &stored)),
            Err(problem) => tracing::debug!(%problem, %connection, "a connection is not read"),
        }
    }
    Ok(ordered(found))
}

/// Sets one key of the `connection` setting of `path` and saves it (polkit:
/// `settings.modify.system`, or `.own` for a connection of this user alone). Refused for a
/// connection that is not a Wi-Fi network's: only those are changed from here.
async fn change(bus: &Connection, path: &str, key: &str, new: Value<'_>) -> Result<()> {
    let mut stored = settings(bus, path).await?;
    if saved(path, &stored).is_none() {
        return Err(Problem::Failed(format!("{path} is not a Wi-Fi network")));
    }
    let new = OwnedValue::try_from(new)?;
    stored
        .entry(String::from("connection"))
        .or_default()
        .insert(key.to_owned(), new);
    bus.call_method(Some(SERVICE), path, Some(CONNECTION), "Update", &(stored,))
        .await?;
    Ok(())
}

/// Whether the network of `path` is joined by itself when it is around.
pub async fn set_auto(bus: &Connection, path: &str, on: bool) -> Result<()> {
    change(bus, path, "autoconnect", Value::from(on)).await
}

/// Whether the network of `path` counts as metered. Off gives the choice back to
/// NetworkManager, which guesses (a phone's shared connection says so itself).
pub async fn set_metered(bus: &Connection, path: &str, on: bool) -> Result<()> {
    let metered = if on { METERED_YES } else { METERED_UNKNOWN };
    change(bus, path, "metered", Value::from(metered)).await
}

/// Forgets the network of `path`: its connection is deleted, which leaves the network when
/// it is in use.
pub async fn forget(bus: &Connection, path: &str) -> Result<()> {
    let stored = settings(bus, path).await?;
    if saved(path, &stored).is_none() {
        return Err(Problem::Failed(format!("{path} is not a Wi-Fi network")));
    }
    bus.call_method(Some(SERVICE), path, Some(CONNECTION), "Delete", &())
        .await?;
    Ok(())
}

/// The password NetworkManager keeps for the network of `path`; `None` when it keeps none
/// (an open network, an enterprise one, a password kept elsewhere). The caller has asked
/// the user first (`authority::authorized`).
pub async fn password(bus: &Connection, path: &str) -> Result<Option<Secret>> {
    let reply = bus
        .call_method(
            Some(SERVICE),
            path,
            Some(CONNECTION),
            "GetSecrets",
            &(SECURITY,),
        )
        .await?;
    let secrets: Stored = reply.body().deserialize()?;
    let found = PASSWORD_KEYS
        .into_iter()
        .find_map(|key| value::<String>(&secrets, SECURITY, key))
        .filter(|password| !password.is_empty());
    Ok(found.map(Secret::new))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(pairs: &[(&str, &str, Value<'_>)]) -> Stored {
        let mut stored = Stored::new();
        for (setting, key, value) in pairs {
            stored.entry((*setting).to_owned()).or_default().insert(
                (*key).to_owned(),
                OwnedValue::try_from(value.try_clone().unwrap()).unwrap(),
            );
        }
        stored
    }

    #[test]
    fn a_saved_network_is_read_from_its_settings_with_networkmanagers_defaults() {
        let home = stored(&[
            ("connection", "type", Value::from("802-11-wireless")),
            ("802-11-wireless", "ssid", Value::from(b"Maison".to_vec())),
            (SECURITY, "key-mgmt", Value::from("wpa-psk")),
        ]);
        let read = saved("/c/1", &home).unwrap();
        // Nothing said: joined by itself, no rank, not metered, never used.
        assert_eq!(
            read,
            Saved {
                path: String::from("/c/1"),
                ssid: String::from("Maison"),
                auto: true,
                priority: 0,
                metered: false,
                used: 0,
                password: true,
            }
        );
        let phone = stored(&[
            (
                "802-11-wireless",
                "ssid",
                Value::from(b"T\xc3\xa9l\xc3\xa9phone".to_vec()),
            ),
            ("connection", "autoconnect", Value::from(false)),
            ("connection", "autoconnect-priority", Value::from(5_i32)),
            ("connection", "metered", Value::from(1_i32)),
            ("connection", "timestamp", Value::from(1_797_000_000_u64)),
        ]);
        let read = saved("/c/2", &phone).unwrap();
        assert_eq!(read.ssid, "Téléphone");
        assert!(!read.auto && read.metered && !read.password);
        assert_eq!((read.priority, read.used), (5, 1_797_000_000));
        // Guessed metered (3) or said not (2) is not « metered » chosen by the user.
        for guess in [0_i32, 2, 3, 4] {
            let other = stored(&[
                ("802-11-wireless", "ssid", Value::from(b"x".to_vec())),
                ("connection", "metered", Value::from(guess)),
            ]);
            assert!(!saved("/c/3", &other).unwrap().metered, "{guess}");
        }
    }

    #[test]
    fn what_is_not_a_wifi_network_is_not_one_and_a_name_is_cleaned() {
        let cable = stored(&[("connection", "type", Value::from("802-3-ethernet"))]);
        assert!(saved("/c/1", &cable).is_none());
        let unnamed = stored(&[("802-11-wireless", "ssid", Value::from(Vec::<u8>::new()))]);
        assert!(saved("/c/2", &unnamed).is_none());
        // Control characters go, bytes that are not UTF-8 are replaced, 32 characters stay.
        let odd = stored(&[(
            "802-11-wireless",
            "ssid",
            Value::from(b"Caf\xe9\n\x1b[31m du coin".to_vec()),
        )]);
        assert_eq!(saved("/c/3", &odd).unwrap().ssid, "Caf\u{fffd}[31m du coin");
        // Enterprise and open networks keep no password to show.
        for management in ["wpa-eap", "owe", "ieee8021x"] {
            let network = stored(&[
                ("802-11-wireless", "ssid", Value::from(b"x".to_vec())),
                (SECURITY, "key-mgmt", Value::from(management)),
            ]);
            assert!(!saved("/c/4", &network).unwrap().password, "{management}");
        }
    }

    #[test]
    fn the_order_is_the_one_networkmanager_tries_them_in() {
        let network = |ssid: &str, priority, used| Saved {
            path: format!("/c/{ssid}"),
            ssid: ssid.to_owned(),
            auto: true,
            priority,
            metered: false,
            used,
            password: true,
        };
        let names: Vec<String> = ordered(vec![
            network("bureau", 0, 50),
            network("Atelier", 0, 50),
            network("Gare", 0, 900),
            network("Maison", 10, 1),
            network("Ancien", -5, 9999),
        ])
        .into_iter()
        .map(|n| n.ssid)
        .collect();
        // The rank first, then the last one used, then the name whatever its case.
        assert_eq!(names, ["Maison", "Gare", "Atelier", "bureau", "Ancien"]);
    }
}
