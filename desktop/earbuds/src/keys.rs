//! The identity resolving keys of the pairs (ADR 0073, lot EB-07a), kept so that a case opening
//! is recognised while its earbuds are not connected: one file per pair,
//! `$XDG_STATE_HOME/sherlockos/earbuds/<address>.irk`, the key in hexadecimal, readable by the
//! user alone (0600, in a folder 0700). The encryption key AAP gives with it is not kept:
//! nothing reads the encrypted end of the advertisement.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The folder of the keys under `$XDG_STATE_HOME` (or `~/.local/state`).
pub fn dir(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let state = var("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("sherlockos/earbuds"))
}

/// The file of the pair at `address`: its octets, without colons, upper case.
fn file(dir: &Path, address: &str) -> Option<PathBuf> {
    let name: String = address.chars().filter(|c| *c != ':').collect();
    (name.len() == 12 && name.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| dir.join(format!("{}.irk", name.to_ascii_uppercase())))
}

fn hex(key: &[u8; 16]) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 16]> {
    let text = text.trim();
    if text.len() != 32 || !text.is_ascii() {
        return None;
    }
    let mut key = [0u8; 16];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(key)
}

/// Keeps the key of the pair at `address`, if it changed: written aside, then renamed over the
/// old one, 0600 from its creation.
pub fn keep(dir: &Path, address: &str, irk: &[u8; 16]) -> io::Result<bool> {
    let path = file(dir, address).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    if read(dir, address).as_ref() == Some(irk) {
        return Ok(false);
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    let aside = path.with_extension("irk.new");
    let _ = fs::remove_file(&aside);
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&aside)?;
    out.write_all(hex(irk).as_bytes())?;
    out.sync_all()?;
    fs::rename(&aside, &path)?;
    Ok(true)
}

/// The key kept for the pair at `address`.
pub fn read(dir: &Path, address: &str) -> Option<[u8; 16]> {
    let path = file(dir, address)?;
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(64)
        .read_to_string(&mut text)
        .ok()?;
    unhex(&text)
}

/// Every key kept, with its pair's address (`AA:BB:…`), at most `MAX`.
pub fn all(dir: &Path) -> Vec<(String, [u8; 16])> {
    const MAX: usize = 32;
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let octets = name.strip_suffix(".irk")?;
            if octets.len() != 12 {
                return None;
            }
            let address = (0..6)
                .map(|i| octets.get(2 * i..2 * i + 2))
                .collect::<Option<Vec<_>>>()?
                .join(":");
            Some((address.clone(), read(dir, &address)?))
        })
        .take(MAX)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_for_the_user_alone_and_read_back() {
        let dir = std::env::temp_dir().join(format!("earbuds-keys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let key = [7u8; 16];
        assert!(keep(&dir, "a0:b1:c2:d3:e4:f5", &key).unwrap());
        // The same key again: nothing written.
        assert!(!keep(&dir, "A0:B1:C2:D3:E4:F5", &key).unwrap());
        assert_eq!(read(&dir, "A0:B1:C2:D3:E4:F5"), Some(key));
        let path = dir.join("A0B1C2D3E4F5.irk");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(all(&dir), vec![(String::from("A0:B1:C2:D3:E4:F5"), key)]);
        // A new key replaces it.
        assert!(keep(&dir, "A0:B1:C2:D3:E4:F5", &[9u8; 16]).unwrap());
        assert_eq!(read(&dir, "A0:B1:C2:D3:E4:F5"), Some([9u8; 16]));
        // No other name, nor a broken file.
        assert!(keep(&dir, "../../etc", &key).is_err());
        fs::write(dir.join("000000000000.irk"), "zz").unwrap();
        assert_eq!(read(&dir, "00:00:00:00:00:00"), None);
        assert_eq!(all(&dir).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
