//! The icons of the cards (lot ST-04). The catalogs keep them on the disk, so nothing is fetched
//! (ADR 0065): Flathub's PNG files first; Arch's are JPEG XL, which nothing in the workspace
//! decodes, so an Arch application takes its icon from the icon theme by its stock name, as the
//! Applications view finds icons (`icon_theme::session_lookup`), which an installed package
//! provides; else the generic icon of its category; else the card shows its initial. Each icon
//! is looked up and drawn once, off the interface thread, for the cards shown.

use std::collections::HashMap;
use std::path::PathBuf;

use app_catalog::CachedIcon;
use iced::widget::image;
use icon_theme::Lookup;

use crate::shelf::Entry;

/// The size icons are looked up for in a theme, at scale 2.
const LOOKUP_SIZE: u32 = 64;
const LOOKUP_SCALE: u32 = 2;

/// What finds one application's icon: its catalogs' files, its theme names.
#[derive(Debug, Clone)]
pub struct Wanted {
    pub id: String,
    files: Vec<CachedIcon>,
    names: Vec<String>,
}

impl Wanted {
    pub fn of(entry: &Entry) -> Self {
        let mut files = Vec::new();
        let mut names = Vec::new();
        for offer in &entry.app.offers {
            files.extend(
                offer
                    .component
                    .icons
                    .iter()
                    .filter(|icon| drawable(&icon.path))
                    .cloned(),
            );
            if let Some(name) = &offer.component.stock_icon
                && !names.contains(name)
            {
                names.push(name.clone());
            }
        }
        if let Some(generic) = entry.category.generic_icon() {
            names.push(generic.to_owned());
        }
        Self {
            id: entry.id().to_owned(),
            files,
            names,
        }
    }

    /// The file of its icon: the smallest of its catalogs' files at least `side` pixels wide,
    /// otherwise the largest there; else the first of its names the theme has.
    pub fn file(&self, lookup: Option<&Lookup>, side: u32) -> Option<PathBuf> {
        let pixels = |icon: &CachedIcon| icon.width.saturating_mul(icon.scale);
        let there: Vec<&CachedIcon> = self.files.iter().filter(|i| i.path.is_file()).collect();
        let cached = there
            .iter()
            .filter(|icon| pixels(icon) >= side)
            .min_by_key(|icon| pixels(icon))
            .or_else(|| there.iter().max_by_key(|icon| pixels(icon)));
        if let Some(icon) = cached {
            return Some(icon.path.clone());
        }
        let lookup = lookup?;
        self.names
            .iter()
            .find_map(|name| lookup.find(name, LOOKUP_SIZE, LOOKUP_SCALE))
    }
}

/// A PNG or an SVG: what `sherlock_ui::raster` draws. Arch's `.jxl` are not.
fn drawable(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("svg"))
}

/// Draws the icons of `wanted`, `side` pixels a side: `None` for an application without one.
/// Blocking: a task runs it.
pub fn draw(wanted: Vec<Wanted>, lookup: Option<Lookup>, side: u32) -> Drawn {
    wanted
        .into_iter()
        .map(|w| {
            let handle = w
                .file(lookup.as_ref(), side)
                .and_then(|path| sherlock_ui::raster::rasterize_file(&path, side))
                .map(|pixels| image::Handle::from_rgba(side, side, pixels));
            (w.id, handle)
        })
        .collect()
}

/// The icons drawn, by application id.
pub type Drawn = Vec<(String, Option<image::Handle>)>;

/// The icons known so far, by application id: `None` when it has none.
pub type Icons = HashMap<String, Option<image::Handle>>;

#[cfg(test)]
mod tests {
    use app_catalog::{Bounds, load_catalog};

    use super::*;
    use crate::fixture;
    use crate::shelf::Shelf;

    #[test]
    fn flathubs_files_then_the_theme_by_name_never_arch_s_jpeg_xl() {
        let system = fixture::system("icons");
        let shelf = Shelf::new(load_catalog(&system.locations, &Bounds::default(), "fr"));
        let wanted = |id: &str| Wanted::of(shelf.get(shelf.position(id).unwrap()).unwrap());
        let file = |id: &str| wanted(id).file(Some(&system.lookup), 96);
        let flathub = system
            .locations
            .root
            .join("var/lib/flatpak/appstream/flathub/x86_64/active/icons");
        assert_eq!(
            file("com.spotify.Client"),
            Some(flathub.join("128x128/com.spotify.Client.png")),
            "the smallest at least as large"
        );
        assert_eq!(
            wanted("com.spotify.Client").file(None, 300),
            Some(flathub.join("128x128/com.spotify.Client.png")),
            "else the largest"
        );
        // GIMP has Flathub's PNG; Thunderbird, from Arch only, its theme's icon; Inkscape,
        // neither: its .jxl are never drawn.
        assert_eq!(
            file("org.gimp.GIMP"),
            Some(flathub.join("128x128/org.gimp.GIMP.png"))
        );
        let thunderbird = file("org.mozilla.Thunderbird").unwrap();
        assert!(thunderbird.ends_with("hicolor/64x64/apps/org.mozilla.Thunderbird.png"));
        assert_eq!(file("org.inkscape.Inkscape"), None);
        assert!(wanted("org.inkscape.Inkscape").files.is_empty());

        let drawn = draw(
            vec![
                wanted("com.spotify.Client"),
                wanted("org.inkscape.Inkscape"),
            ],
            Some(system.lookup.clone()),
            96,
        );
        assert_eq!(drawn.len(), 2);
        assert!(drawn[0].1.is_some(), "Spotify's PNG drawn");
        assert!(drawn[1].1.is_none(), "Inkscape shows its initial");
    }
}
