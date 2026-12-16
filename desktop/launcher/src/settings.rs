//! « Réglages » (lot A-45): Control Room's pages, found by their name and the words of the
//! sentence under it, as Spotlight finds System Settings' panes; choosing one starts
//! `control-room --page <id>`, which shows it in the Control Room already open.

use sherlock_ui::launcher::{CONTROL_ROOM_PAGES as PAGES, Glyph, text};

use crate::search::Haystack;
use crate::source::{Action, Command, Hit, Query, Source, Tile};

/// Control Room's program.
pub const PROGRAM: &str = "control-room";
/// Its desktop id, for its systemd scope.
pub const DESKTOP_ID: &str = "control-room.desktop";
/// The pages shown at most: a precise query finds its page first, and the files after them
/// keep their room.
pub const MAX_PAGES: usize = 2;

/// The pages, folded once.
#[derive(Debug, Clone)]
pub struct Settings {
    pages: Vec<(&'static str, &'static str, &'static str, Haystack)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

impl Settings {
    pub fn new() -> Self {
        let pages = PAGES
            .iter()
            .map(|(id, name, about)| {
                let (name, about) = (name.get(), about.get());
                // « Wi-Fi » is typed « wifi » as often: its words joined are keywords too.
                let joined: Vec<String> = about
                    .split(|c: char| c.is_whitespace() || c == ',' || c == '.')
                    .filter(|word| word.contains('-'))
                    .map(|word| word.replace('-', ""))
                    .collect();
                (*id, name, about, Haystack::new(name, Some(about), &joined))
            })
            .collect();
        Self { pages }
    }

    /// What opens page `id`.
    pub fn command(id: &str) -> Command {
        Command {
            program: PROGRAM.into(),
            args: vec!["--page".into(), id.into()],
            dir: None,
            app: Some(DESKTOP_ID.to_owned()),
        }
    }
}

/// « Appareils Apple » is offered only while the sharing agent says the card can, as Control
/// Room shows it (lot AD-07): its file in `$XDG_RUNTIME_DIR`, read without waking it.
fn apple_offered() -> bool {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .is_some_and(|dir| dir.join("sherlockos-share").join("available").exists())
}

impl Source for Settings {
    fn section(&self) -> &'static str {
        text::SETTINGS.get()
    }

    /// Best score first, then the sidebar's order.
    fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        let mut found: Vec<(u32, usize)> = self
            .pages
            .iter()
            .enumerate()
            .filter(|(_, page)| page.0 != "apple" || apple_offered())
            .filter_map(|(at, page)| Some((page.3.score(&query.terms)?, at)))
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        found
            .into_iter()
            .take(limit.min(MAX_PAGES))
            .filter_map(|(_, at)| self.pages.get(at))
            .map(|(id, name, about, _)| Hit {
                title: (*name).to_owned(),
                subtitle: Some((*about).to_owned()),
                tile: Tile::Glyph(Glyph::Settings),
                action: Action::Start(Self::command(id)),
                app: None,
                actions: Vec::new(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(query: &str) -> Vec<String> {
        Settings::new()
            .search(&Query::new(query), 5)
            .into_iter()
            .map(|hit| hit.title)
            .collect()
    }

    #[test]
    fn a_page_is_found_by_its_name_and_its_sentence_and_opens_in_control_room() {
        assert_eq!(titles("blue")[0], "Bluetooth");
        assert_eq!(titles("clavier")[0], "Clavier");
        // A word of the sentence under it, not of its name.
        assert!(
            titles("fond").contains(&"Apparence".to_owned()),
            "{:?}",
            titles("fond")
        );
        assert_eq!(titles("wifi")[0], "Réseau");
        assert_eq!(titles("wi-fi")[0], "Réseau");
        assert!(titles("zzzz").is_empty());
        let hit = &Settings::new().search(&Query::new("bluetooth"), 1)[0];
        assert_eq!(
            hit.action,
            Action::Start(Command {
                program: "control-room".into(),
                args: vec!["--page".into(), "bluetooth".into()],
                dir: None,
                app: Some("control-room.desktop".into()),
            })
        );
        assert_eq!(hit.tile, Tile::Glyph(Glyph::Settings));
        assert_eq!(hit.app, None, "never pinned to the dock as an application");
    }
}
