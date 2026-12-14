//! Wine's registry files read (lot G-17): `system.reg` (HKEY_LOCAL_MACHINE) and `user.reg`
//! (HKEY_CURRENT_USER) of a prefix, text files Wine writes as `REGEDIT4` with its own escapes.
//! Only string values are read; a launcher's installs are found there (Ubisoft Connect's,
//! Rockstar's).
//!
//! ```text
//! [Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\5595] 1733000000
//! #time=1db4a…
//! "InstallDir"="C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Trackmania/"
//! ```

use std::path::{Path, PathBuf};

/// Bytes read of a registry file, at most.
const MAX_REGISTRY: u64 = 64 * 1024 * 1024;
/// Keys kept, at most.
const MAX_KEYS: usize = 10_000;

/// A key of the registry: its path (with `\`), its string values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub path: String,
    pub values: Vec<(String, String)>,
}

impl Key {
    /// The string value `name`, its name in any case.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A string of Wine's registry file, between its quotes, unescaped: `\\`, `\"`, `\n`, `\t`,
/// `\r`, `\0`, `\xHHHH`.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('x') => {
                let mut hex = String::new();
                while hex.len() < 4 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
                    hex.extend(chars.next());
                }
                if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(c);
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// A quoted string at the start of `text`, unescaped, and what follows it.
fn quoted(text: &str) -> Option<(String, &str)> {
    let rest = text.strip_prefix('"')?;
    let mut escaped = false;
    for (at, c) in rest.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some((unescape(&rest[..at]), &rest[at + 1..])),
            _ => {}
        }
    }
    None
}

/// The keys of a registry file's text whose path starts with `under` (any case), with their
/// string values.
pub fn keys(text: &str, under: &str) -> Vec<Key> {
    let under = under.to_ascii_lowercase();
    let mut found: Vec<Key> = Vec::new();
    let mut current: Option<Key> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('[') {
            found.extend(current.take());
            if found.len() >= MAX_KEYS {
                break;
            }
            let Some(end) = rest.rfind(']') else { continue };
            let path = unescape(&rest[..end]);
            current = path
                .to_ascii_lowercase()
                .starts_with(&under)
                .then_some(Key {
                    path,
                    values: Vec::new(),
                });
            continue;
        }
        let Some(key) = current.as_mut() else {
            continue;
        };
        let Some((name, rest)) = quoted(line) else {
            continue;
        };
        if let Some((value, _)) = rest.strip_prefix('=').and_then(quoted) {
            key.values.push((name, value));
        }
    }
    found.extend(current);
    found
}

/// The keys of the prefix's `system.reg` (HKEY_LOCAL_MACHINE) under `under`.
pub fn machine(prefix: &Path, under: &str) -> Vec<Key> {
    super::small(&prefix.join("system.reg"), MAX_REGISTRY)
        .map(|text| keys(&text, under))
        .unwrap_or_default()
}

/// A Windows path as a folder of the prefix: `C:\…` or `C:/…` inside its `drive_c`, `Z:\…` a
/// Unix path inside the prefix. `None` for any other drive, or `..`.
pub fn unix_path(prefix: &Path, windows: &str) -> Option<PathBuf> {
    let path = windows.replace('\\', "/");
    let (drive, rest) = path.split_once(':')?;
    let base = match drive {
        "C" | "c" => prefix.join("drive_c"),
        "Z" | "z" => PathBuf::from("/"),
        _ => return None,
    };
    let mut out = base;
    for part in rest.split('/').filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." || part.contains(':') {
            return None;
        }
        out.push(part);
    }
    out.starts_with(prefix).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYSTEM: &str = r#"WINE REGISTRY Version 2
;; All keys relative to \\Machine

[Software\\Wow6432Node\\Ubisoft\\Launcher] 1733000000
#time=1db4a00000000
"InstallDir"="C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\"

[Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\5595] 1733000000
#time=1db4a00000000
"InstallDir"="C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Trackmania/"
"Language"=dword:00000000

[SOFTWARE\\WOW6432Node\\Ubisoft\\Launcher\\Installs\\13504] 1733000000
"installdir"="C:/Games/Assassin's Creed \"Valhalla\"/"

[Software\\Other] 1
"InstallDir"="C:\\x"
"#;

    #[test]
    fn the_keys_under_a_path_with_their_strings() {
        let found = keys(
            SYSTEM,
            "Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\",
        );
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0].path,
            "Software\\Wow6432Node\\Ubisoft\\Launcher\\Installs\\5595"
        );
        assert_eq!(
            found[0].value("InstallDir"),
            Some("C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Trackmania/")
        );
        assert_eq!(found[0].value("Language"), None, "a dword");
        assert_eq!(
            found[1].value("InstallDir"),
            Some("C:/Games/Assassin's Creed \"Valhalla\"/")
        );
        assert_eq!(unescape("a\\x00e9b\\\\c"), "aéb\\c");
    }

    #[test]
    fn a_windows_path_in_the_prefix() {
        let prefix = Path::new("/home/a/Games/ubisoft");
        assert_eq!(
            unix_path(prefix, "C:/Program Files (x86)/Ubisoft/games/Trackmania/"),
            Some(prefix.join("drive_c/Program Files (x86)/Ubisoft/games/Trackmania"))
        );
        assert_eq!(
            unix_path(prefix, "C:\\Games\\X"),
            Some(prefix.join("drive_c/Games/X"))
        );
        assert_eq!(
            unix_path(prefix, "Z:\\home\\a\\Games\\ubisoft\\drive_c\\G"),
            Some(prefix.join("drive_c/G"))
        );
        for bad in [
            "Z:\\home\\a\\Jeux",
            "D:\\Games\\X",
            "C:\\..\\..\\x",
            "relative",
            "C:\\a:b",
        ] {
            assert_eq!(unix_path(prefix, bad), None, "{bad}");
        }
    }
}
