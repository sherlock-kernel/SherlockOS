//! Supplies' settings (lot ST-05), in `$XDG_CONFIG_HOME/sherlockos/store.conf`, one `key=value`
//! per line: `screenshots=no` when the screenshots are not loaded (they are by default, the
//! author's answer 5), and `flathub=<id>` for each application whose sheet installs from Flathub
//! though Arch has it too (Arch first otherwise, ADR 0065). Read bounded; written whole, to a file
//! beside it renamed over it.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

/// Most bytes read of the file, and most applications kept with Flathub chosen.
const MOST_BYTES: u64 = 64 * 1024;
const MOST_CHOSEN: usize = 1000;
/// Longest application id kept (AppStream ids are far shorter).
const LONGEST_ID: usize = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// « Charger les captures d'écran ».
    pub screenshots: bool,
    /// The applications installed from Flathub when Arch has them too.
    pub flathub: BTreeSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            screenshots: true,
            flathub: BTreeSet::new(),
        }
    }
}

/// An id as AppStream writes them: letters, digits, `.`, `_`, `-`.
fn fine_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= LONGEST_ID
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl Settings {
    /// The settings of `path`; the defaults for what is missing or cannot be read.
    pub fn read(path: Option<&Path>) -> Self {
        let mut settings = Self::default();
        let Some(file) = path.and_then(|p| std::fs::File::open(p).ok()) else {
            return settings;
        };
        let mut text = String::new();
        let _ = file.take(MOST_BYTES).read_to_string(&mut text);
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match (key.trim(), value.trim()) {
                ("screenshots", "no") => settings.screenshots = false,
                ("screenshots", "yes") => settings.screenshots = true,
                ("flathub", id) if fine_id(id) && settings.flathub.len() < MOST_CHOSEN => {
                    settings.flathub.insert(id.to_owned());
                }
                _ => {}
            }
        }
        settings
    }

    /// Writes them to `path`: whether it was written.
    pub fn write(&self, path: Option<&Path>) -> bool {
        let Some(path) = path else {
            return false;
        };
        let mut text = format!(
            "# Supplies' settings (docs/store.md).\nscreenshots={}\n",
            if self.screenshots { "yes" } else { "no" }
        );
        for id in self.flathub.iter().take(MOST_CHOSEN) {
            text.push_str(&format!("flathub={id}\n"));
        }
        let new = path.with_extension("conf.new");
        let written = path
            .parent()
            .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
            && std::fs::write(&new, text).is_ok()
            && std::fs::rename(&new, path).is_ok();
        if !written {
            tracing::warn!(?path, "the settings were not written");
        }
        written
    }

    /// Keeps Flathub as `id`'s source, or forgets it (Arch again).
    pub fn choose_flathub(&mut self, id: &str, flathub: bool) {
        if !flathub {
            self.flathub.remove(id);
        } else if fine_id(id) && self.flathub.len() < MOST_CHOSEN {
            self.flathub.insert(id.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_are_read_bounded_and_written_whole() {
        let dir = std::env::temp_dir().join(format!("store-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sherlockos/store.conf");
        assert_eq!(Settings::read(Some(&path)), Settings::default());
        assert!(Settings::default().screenshots, "on by default");

        let mut settings = Settings {
            screenshots: false,
            ..Settings::default()
        };
        settings.choose_flathub("org.gimp.GIMP", true);
        settings.choose_flathub("../../etc/passwd", true);
        assert!(settings.write(Some(&path)));
        let read = Settings::read(Some(&path));
        assert_eq!(read, settings);
        assert_eq!(read.flathub.len(), 1, "a path is no id");
        let mut again = read.clone();
        again.choose_flathub("org.gimp.GIMP", false);
        assert!(again.flathub.is_empty());

        std::fs::write(&path, "screenshots=maybe\nflathub=a b\nnonsense\n").unwrap();
        assert_eq!(Settings::read(Some(&path)), Settings::default());
        assert!(!Settings::default().write(None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
