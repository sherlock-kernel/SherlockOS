//! The Android phones of the picker (ADR 0079, lot AN-10): `sherlockos-android` lists the paired
//! phones linked now and sends them files (`org.sherlockos.Android1.Files`). Without the service,
//! there are none.

use std::path::PathBuf;

use owly_session::event::Device;

const NAME: &str = "org.sherlockos.Android1";
const PATH: &str = "/org/sherlockos/Android1";
const INTERFACE: &str = "org.sherlockos.Android1.Files";

/// The phones listed at most, and the longest name kept.
const PHONES_MAX: usize = 16;
const NAME_MAX: usize = 64;

/// The paired phones linked now; none when the service does not answer.
pub fn linked(bus: &zbus::blocking::Connection) -> Vec<Device> {
    let reply = bus.call_method(Some(NAME), PATH, Some(INTERFACE), "Linked", &());
    let phones: Vec<(String, String)> = match reply.and_then(|r| r.body().deserialize()) {
        Ok(phones) => phones,
        Err(error) => {
            tracing::debug!(%error, "no Android phone listed");
            return Vec::new();
        }
    };
    phones
        .into_iter()
        .filter(|(id, _)| kdeconnect_id(id))
        .take(PHONES_MAX)
        .map(|(id, name)| Device {
            id,
            name: name
                .chars()
                .filter(|c| !c.is_control())
                .take(NAME_MAX)
                .collect(),
        })
        .collect()
}

/// Hands `files` to the service for the phone `device`: whether it took them.
pub fn send(bus: &zbus::blocking::Connection, device: &str, files: &[PathBuf]) -> bool {
    let files: Vec<String> = files
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    match bus.call_method(
        Some(NAME),
        PATH,
        Some(INTERFACE),
        "SendFiles",
        &(device, files),
    ) {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "the phone's service did not take the files");
            false
        }
    }
}

/// A KDE Connect device id: 32 to 38 of `[A-Za-z0-9_-]`.
fn kdeconnect_id(id: &str) -> bool {
    (32..=38).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_device_ids_are_kept() {
        assert!(kdeconnect_id("4f3a9c1e2b7d4e8f9a0b1c2d3e4f5a6b"));
        assert!(!kdeconnect_id("abc"));
        assert!(!kdeconnect_id("4f3a9c1e2b7d4e8f9a0b1c2d3e4f5a6b/../x"));
    }
}
