//! The launchers of the desktop (lot Q-318): a `.desktop` file shows its application's name in
//! the session's language and its icon, never its file name, and a double click starts it once
//! the user has allowed it, as GNOME's desktop does.
//!
//! What runs is what the file says, and a file can come from anywhere (a download, an archive):
//! a launcher not allowed yet asks first, saying which command it runs; allowed, it is
//! remembered by the SHA-256 of its content, in `$XDG_STATE_HOME/sherlockos/desktop-launchers`.
//! A launcher changed after it was allowed is a new one and asks again; GNOME's
//! `metadata::trusted` stays even when the file is rewritten. The file is read once for its
//! name, its icon and its digest, and the program started is the one of the very bytes allowed:
//! nothing can change between the question and the start. A program or a script that is not a
//! launcher is still never run by a double click (audit I-14).
//!
//! The file of the launchers allowed, its fields separated by a tab (⇥ here):
//!
//! ```text
//! # The launchers of the desktop allowed to run (docs/desktop.md).
//! 3f2a…c9 ⇥ Steam
//! ```

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use evidence::listing::{Entry, Kind};
use mime_apps::DesktopEntry;
use sha2::{Digest as _, Sha256};

/// Name of the file of the launchers allowed, in the desktop's state folder.
pub const FILE: &str = "desktop-launchers";
/// Largest file of launchers allowed read: thousands of them.
pub const MAX_SIZE: u64 = 1 << 20;

/// The SHA-256 of a launcher's content.
pub type Digest = [u8; 32];

/// A launcher read: its application, and the digest of the bytes it was read from.
#[derive(Debug, Clone, PartialEq)]
pub struct Launcher {
    pub entry: DesktopEntry,
    pub digest: Digest,
}

impl Launcher {
    /// The name shown under its icon: `Name[fr]`, else `Name`.
    pub fn name(&self) -> &str {
        &self.entry.name
    }

    /// The command it runs, as the question shows it: its program and arguments, its field
    /// codes (`%U`…) expanded without files, an argument with a space in quotes.
    pub fn command(&self) -> String {
        let Some((program, args)) = self.entry.command(&[]) else {
            return self.entry.exec.clone();
        };
        std::iter::once(program)
            .chain(args)
            .map(|arg| {
                let arg = arg.to_string_lossy().into_owned();
                if arg.contains(char::is_whitespace) || arg.is_empty() {
                    format!("\"{arg}\"")
                } else {
                    arg
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Whether `entry` is a launcher: a file named `*.desktop`.
pub fn is_launcher(entry: &Entry) -> bool {
    entry.kind == Kind::File && has_launcher_name(&entry.path)
}

/// Whether `path` is named as a launcher.
pub fn has_launcher_name(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("desktop"))
}

/// Reads the launcher at `path`, off the interface thread: a regular file of a sane size
/// (`mime_apps::entry::read_entry`) that is an application with a command, its name taken in
/// `locales` first. `None` for anything else, which keeps its file name and never runs.
pub fn read(path: &Path, locales: &[String]) -> Option<Launcher> {
    let text = mime_apps::entry::read_entry(path)?;
    let digest: Digest = Sha256::digest(text.as_bytes()).into();
    let id = path.file_name()?.to_string_lossy().into_owned();
    let entry = mime_apps::entry::parse(&id, path, &text, locales)?;
    (!entry.name.trim().is_empty()).then_some(Launcher { entry, digest })
}

/// The launchers of `paths` read, each with the date it had: a later change reads it again.
pub type Read = Vec<(PathBuf, Option<std::time::SystemTime>, Option<Launcher>)>;

/// Reads the launchers among `entries`.
pub fn read_all(
    entries: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    locales: &[String],
) -> Read {
    entries
        .into_iter()
        .map(|(path, modified)| {
            let launcher = read(&path, locales);
            (path, modified, launcher)
        })
        .collect()
}

/// The launchers allowed to run, by digest, with the name they had then.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Allowed {
    digests: BTreeMap<Digest, String>,
}

impl Allowed {
    /// Reads the file's text; a line that cannot be read is left out.
    pub fn parse(text: &str) -> Self {
        let mut allowed = Self::default();
        for line in text.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let (hex, name) = line.split_once('\t').unwrap_or((line, ""));
            if let Some(digest) = from_hex(hex.trim()) {
                allowed.digests.insert(digest, name.to_owned());
            }
        }
        allowed
    }

    /// The file's text.
    pub fn write(&self) -> String {
        let mut out =
            String::from("# The launchers of the desktop allowed to run (docs/desktop.md).\n");
        for (digest, name) in &self.digests {
            // A name on one line: a tab or a line break in it would break the file.
            let name: String = name
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            out.push_str(&format!("{}\t{name}\n", to_hex(digest)));
        }
        out
    }

    pub fn contains(&self, launcher: &Launcher) -> bool {
        self.digests.contains_key(&launcher.digest)
    }

    pub fn allow(&mut self, launcher: &Launcher) {
        self.digests
            .insert(launcher.digest, launcher.name().to_owned());
    }

    pub fn forbid(&mut self, launcher: &Launcher) {
        self.digests.remove(&launcher.digest);
    }

    pub fn len(&self) -> usize {
        self.digests.len()
    }

    pub fn is_empty(&self) -> bool {
        self.digests.is_empty()
    }
}

fn to_hex(digest: &Digest) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Digest> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut digest = [0u8; 32];
    for (i, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(digest)
}

/// `$XDG_STATE_HOME/sherlockos/desktop-launchers`.
pub fn file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    desktop_config::session::state_dir(var).map(|dir| dir.join(FILE))
}

/// Reads the file; nothing allowed when it is missing or cannot be read.
pub fn load(path: &Path) -> Allowed {
    match evidence::ops::read_small(path, MAX_SIZE) {
        Ok(bytes) => Allowed::parse(&String::from_utf8_lossy(&bytes)),
        Err(_) => Allowed::default(),
    }
}

/// Writes the file at once, atomically, its folder made if needed, readable by the user only.
pub fn save(path: &Path, allowed: &Allowed) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    mime_apps::file::write_bytes_atomically(path, allowed.write().as_bytes(), Some(0o600))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEAM: &str = "[Desktop Entry]\nName=Steam\nName[fr]=Steam (fr)\nComment=Application for managing and playing games on Steam\nExec=/usr/bin/steam %U\nIcon=steam\nTerminal=false\nType=Application\nCategories=Network;FileTransfer;Game;\n\n[Desktop Action Store]\nName=Store\nExec=steam steam://store\n";

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("desktop-launchers-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_launcher_shows_its_name_in_the_language_of_the_session() {
        let dir = folder("name");
        let path = dir.join("steam.desktop");
        std::fs::write(&path, STEAM).unwrap();
        let french = read(&path, &["fr_FR".into(), "fr".into()]).unwrap();
        assert_eq!(french.name(), "Steam (fr)");
        let other = read(&path, &["de".into()]).unwrap();
        assert_eq!(
            other.name(),
            "Steam",
            "the plain Name without a translation"
        );
        assert_eq!(other.entry.icon.as_deref(), Some("steam"));
        assert_eq!(other.command(), "/usr/bin/steam", "%U without files");
        assert_eq!(french.digest, other.digest, "the same bytes");
        // Not an application, or no name: it keeps its file name and never runs.
        for (name, text) in [
            (
                "link.desktop",
                "[Desktop Entry]\nType=Link\nName=Site\nURL=https://a.b\n",
            ),
            (
                "hidden.desktop",
                "[Desktop Entry]\nType=Application\nName=X\nExec=x\nHidden=true\n",
            ),
            (
                "empty.desktop",
                "[Desktop Entry]\nType=Application\nName= \nExec=x\n",
            ),
            (
                "noexec.desktop",
                "[Desktop Entry]\nType=Application\nName=X\n",
            ),
        ] {
            std::fs::write(dir.join(name), text).unwrap();
            assert!(read(&dir.join(name), &[]).is_none(), "{name}");
        }
        // A folder, or a link to a device that never ends, is never read.
        std::fs::create_dir_all(dir.join("folder.desktop")).unwrap();
        assert!(read(&dir.join("folder.desktop"), &[]).is_none());
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero.desktop")).unwrap();
        assert!(read(&dir.join("zero.desktop"), &[]).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_launcher_allowed_is_remembered_until_it_changes() {
        let dir = folder("allowed");
        let path = dir.join("steam.desktop");
        std::fs::write(&path, STEAM).unwrap();
        let steam = read(&path, &[]).unwrap();
        let mut allowed = Allowed::default();
        assert!(!allowed.contains(&steam));
        allowed.allow(&steam);
        assert!(allowed.contains(&steam));
        let file = dir.join("state/desktop-launchers");
        save(&file, &allowed).unwrap();
        let again = load(&file);
        assert_eq!(again, allowed);
        assert!(again.contains(&steam), "remembered in the next session");
        // The same name, another command: asked again.
        std::fs::write(&path, STEAM.replace("/usr/bin/steam", "/tmp/x")).unwrap();
        let changed = read(&path, &[]).unwrap();
        assert_eq!(changed.name(), "Steam");
        assert!(!again.contains(&changed));
        // Withdrawn.
        let mut allowed = again;
        allowed.forbid(&steam);
        assert!(allowed.is_empty());
        // Broken lines are left out, a name with a tab stays on its line.
        let read_back = Allowed::parse("# c\nzz\tA\n0123\tB\n");
        assert!(read_back.is_empty());
        let mut odd = steam.clone();
        odd.entry.name = String::from("A\tB\nC");
        let mut allowed = Allowed::default();
        allowed.allow(&odd);
        assert_eq!(Allowed::parse(&allowed.write()).len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_file_follows_xdg() {
        let var = |key: &str| (key == "XDG_STATE_HOME").then(|| "/st".into());
        assert_eq!(
            file(var),
            Some(PathBuf::from("/st/sherlockos/desktop-launchers"))
        );
    }
}
