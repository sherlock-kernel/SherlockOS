//! What Evidence remembers from one start to the next, in `$XDG_CONFIG_HOME/evidence/settings`,
//! one `key=on` or `key=off` line each: whether the preview is shown (lot E-08), whether the
//! tab bar shows with a single tab, and whether the tabs open again at launch (lot E-37).
//! Unknown lines are ignored; a missing key keeps its default.

use std::io;
use std::path::{Path, PathBuf};

/// Longest settings file read: a few lines.
const MAX_SIZE: u64 = 4096;

/// The choices kept in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// The preview shown or hidden; `None` when never chosen.
    pub preview: Option<bool>,
    /// « Afficher la barre d'onglets »: the bar shows even with one tab, as in the Finder.
    pub tab_bar: bool,
    /// « Rouvrir les onglets au lancement »: on unless turned off, as the Finder's windows.
    pub restore_tabs: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preview: None,
            tab_bar: false,
            restore_tabs: true,
        }
    }
}

/// The settings file under the configuration folder.
pub fn path(config_home: &Path) -> PathBuf {
    config_home.join("evidence").join("settings")
}

/// The settings the file holds, the defaults for what it does not say. Read with a bound, as
/// every settings file of the desktop (`mime_apps::file`, lot Q-41).
pub fn read(path: &Path) -> Settings {
    let mut settings = Settings::default();
    let Ok(text) = mime_apps::file::read_bounded(path, MAX_SIZE) else {
        return settings;
    };
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        let on = match value.trim() {
            "on" => true,
            "off" => false,
            _ => continue,
        };
        match key.trim() {
            "preview" => settings.preview = Some(on),
            "tab_bar" => settings.tab_bar = on,
            "restore_tabs" => settings.restore_tabs = on,
            _ => {}
        }
    }
    settings
}

/// Writes the settings through the desktop's one atomic writer: a crash never leaves half a
/// file.
pub fn write(path: &Path, settings: &Settings) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let word = |on: bool| if on { "on" } else { "off" };
    let mut text = String::new();
    if let Some(preview) = settings.preview {
        text.push_str(&format!("preview={}\n", word(preview)));
    }
    text.push_str(&format!("tab_bar={}\n", word(settings.tab_bar)));
    text.push_str(&format!("restore_tabs={}\n", word(settings.restore_tabs)));
    mime_apps::file::write_atomically(path, &text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn the_preview_choice_is_remembered() {
        let tmp = TempDir::new("prefs");
        let file = path(tmp.path());
        assert_eq!(read(&file), Settings::default());
        let hidden = Settings {
            preview: Some(false),
            ..Settings::default()
        };
        write(&file, &hidden).expect("write");
        assert_eq!(read(&file).preview, Some(false));
        write(&file, &Settings::default()).expect("write");
        assert_eq!(read(&file).preview, None);
        std::fs::write(&file, "autre=1\n").expect("write");
        assert_eq!(read(&file), Settings::default());
        // The file of an older Evidence: the preview only, the tabs' defaults.
        std::fs::write(&file, "preview=on\n").expect("write");
        assert_eq!(
            read(&file),
            Settings {
                preview: Some(true),
                ..Settings::default()
            }
        );
    }

    /// Lot E-37: the tab bar shown with one tab, and the tabs not reopened, are kept beside the
    /// preview.
    #[test]
    fn the_tab_choices_are_remembered() {
        let tmp = TempDir::new("prefs-tabs");
        let file = path(tmp.path());
        assert!(read(&file).restore_tabs, "on by default");
        assert!(!read(&file).tab_bar, "off by default");
        let chosen = Settings {
            preview: Some(true),
            tab_bar: true,
            restore_tabs: false,
        };
        write(&file, &chosen).expect("write");
        assert_eq!(read(&file), chosen);
    }
}
