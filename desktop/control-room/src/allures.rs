//! « Allures » (lot PZ-10): looks that set several settings at once, as Plasma's global themes:
//! the accent colour, the wallpaper, the corners, the glass and the blur of the windows, the
//! speed of the animations, the size of the text (lot PZ-06), the dock's size and magnification,
//! and the bar's glass. Each is
//! previewed by a miniature of the desktop on « Apparence », applied in one click, and undone in
//! one click (`App::undo_allure`), back to the settings it replaced.
//!
//! An allure is nothing but the settings it writes, in the files where they already are
//! (`appearance.conf`, `wallpaper.conf`, `dock.conf`, `bar.conf`): no file of its own, nothing
//! to migrate, and the processes that follow those files follow it live. « SherlockOS » is the
//! desktop as designed: the defaults of every one of these settings.

use appearance_config::{Accent, AccentChoice, BlurStrength, Corners, Glass, Speed, TextSize};
use dock_config::bar::BarGlass;
use sherlock_ui::control_room::texts as t;
use sherlock_ui::i18n::Tr;
use sherlock_ui::metrics;

use crate::app::Change;
use crate::settings::{File, Settings};

/// The looks offered, in the order of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Allure {
    /// The desktop as designed: every setting at its default.
    SherlockOs,
    /// The aurora, blue, the glass at its clearest and the blur strong, the corners rounder.
    Aurora,
    /// The lamps of the rainy street: orange, frosted glass, the bar tinted, the text larger.
    Lantern,
    /// The station at dusk: purple, rounder corners, slower animations.
    Dusk,
    /// Sober and quick: graphite, small corners, solid glass, smaller text, a smaller dock
    /// without magnification, an opaque bar.
    Graphite,
}

/// What an allure sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    pub accent: Accent,
    /// Id of a wallpaper of the collection.
    pub wallpaper: &'static str,
    pub corners: Corners,
    pub glass: Glass,
    pub blur: BlurStrength,
    pub speed: Speed,
    /// The size of the text, in percent (lot PZ-06).
    pub text_size: u16,
    /// The side of a dock icon at rest.
    pub dock_size: f32,
    pub magnification: bool,
    pub bar_glass: BarGlass,
}

/// The files an allure writes: it is offered only when all of them can be written.
pub const FILES: [File; 4] = [File::Appearance, File::Wallpaper, File::Dock, File::Bar];

impl Allure {
    pub const ALL: [Self; 5] = [
        Self::SherlockOs,
        Self::Aurora,
        Self::Lantern,
        Self::Dusk,
        Self::Graphite,
    ];

    pub fn name(self) -> Tr {
        match self {
            Self::SherlockOs => t::ALLURE_SHERLOCKOS,
            Self::Aurora => t::ALLURE_AURORA,
            Self::Lantern => t::ALLURE_LANTERN,
            Self::Dusk => t::ALLURE_DUSK,
            Self::Graphite => t::ALLURE_GRAPHITE,
        }
    }

    pub fn values(self) -> Values {
        let designed = Values {
            accent: Accent::Green,
            wallpaper: sherlock_ui::wallpapers::DEFAULT,
            corners: Corners::Round,
            glass: Glass::Clear,
            blur: BlurStrength::Normal,
            speed: Speed::Normal,
            text_size: 100,
            dock_size: metrics::DOCK_ICON,
            magnification: true,
            bar_glass: BarGlass::Translucent,
        };
        match self {
            Self::SherlockOs => designed,
            Self::Aurora => Values {
                accent: Accent::Blue,
                wallpaper: "aurora",
                corners: Corners::Rounder,
                blur: BlurStrength::Strong,
                ..designed
            },
            Self::Lantern => Values {
                accent: Accent::Orange,
                wallpaper: "rain-trail",
                glass: Glass::Frosted,
                text_size: 110,
                bar_glass: BarGlass::Tinted,
                ..designed
            },
            Self::Dusk => Values {
                accent: Accent::Purple,
                wallpaper: "last-train",
                corners: Corners::Rounder,
                glass: Glass::Frosted,
                speed: Speed::Slow,
                bar_glass: BarGlass::Tinted,
                ..designed
            },
            Self::Graphite => Values {
                accent: Accent::Graphite,
                wallpaper: "ring",
                corners: Corners::Small,
                glass: Glass::Solid,
                blur: BlurStrength::Light,
                speed: Speed::Fast,
                text_size: 90,
                dock_size: 44.0,
                magnification: false,
                bar_glass: BarGlass::Opaque,
            },
        }
    }

    /// The changes that give the settings this allure.
    pub fn changes(self) -> Vec<Change> {
        let v = self.values();
        vec![
            Change::Accent(AccentChoice::Preset(v.accent)),
            Change::Wallpaper(v.wallpaper),
            Change::Corners(v.corners),
            Change::Glass(v.glass),
            Change::Blur(v.blur),
            Change::AnimSpeed(v.speed),
            Change::TextSize(text_size(v.text_size)),
            Change::DockSize(crate::app::dock_share(v.dock_size)),
            Change::Magnification(v.magnification),
            Change::BarGlass(v.bar_glass),
        ]
    }

    /// Whether `settings` are this allure's, so that its miniature is ringed.
    pub fn is_current(self, settings: &Settings) -> bool {
        let v = self.values();
        let look = &settings.appearance.look;
        let wallpaper = &settings.wallpaper;
        let shown = match (&wallpaper.path, &wallpaper.slideshow) {
            (None, desktop_config::wallpaper::Slideshow::Off) => Some(
                wallpaper
                    .wallpaper
                    .as_deref()
                    .unwrap_or(sherlock_ui::wallpapers::DEFAULT),
            ),
            _ => None,
        };
        // The pendant of the light theme counts as its wallpaper.
        let wallpaper_is = |id: &str| {
            sherlock_ui::wallpapers::by_id(id)
                .is_some_and(|w| w.id == v.wallpaper || w.pair == Some(v.wallpaper))
        };
        settings.appearance.accent == AccentChoice::Preset(v.accent)
            && shown.is_some_and(wallpaper_is)
            && look.corners == v.corners
            && look.glass == v.glass
            && look.blur == v.blur
            && look.speed == v.speed
            && settings.appearance.text.size == text_size(v.text_size)
            && crate::app::dock_share(settings.dock.icon_size)
                == crate::app::dock_share(v.dock_size)
            && settings.dock.magnification == v.magnification
            && settings.bar.glass == v.bar_glass
    }
}

/// The text size of `percent`, one of those offered.
fn text_size(percent: u16) -> TextSize {
    TextSize::new(percent).unwrap_or_default()
}

/// The look of the bar's glass, for the miniature: as the bar draws it.
pub fn bar_look(glass: BarGlass) -> sherlock_ui::theme::BarLook {
    use sherlock_ui::theme::BarLook;
    match glass {
        BarGlass::Translucent => BarLook::Translucent,
        BarGlass::Tinted => BarLook::Tinted,
        BarGlass::Opaque => BarLook::Opaque,
    }
}

/// The changes that bring back what `settings` show of everything an allure sets: what « Annuler »
/// applies after an allure.
pub fn undo_of(settings: &Settings) -> Vec<Change> {
    use desktop_config::wallpaper::Slideshow;
    let look = &settings.appearance.look;
    let wallpaper = &settings.wallpaper;
    let mut changes = vec![Change::Accent(settings.appearance.accent)];
    // The wallpaper as it was: a slideshow, the user's image, or a picture of the collection.
    changes.push(match (&wallpaper.slideshow, &wallpaper.path) {
        (Slideshow::Collection, _) => Change::SlideshowCollection,
        (Slideshow::Folder(folder), _) => {
            Change::SlideshowFolder(crate::app::intern(folder.clone()))
        }
        (Slideshow::Off, Some(path)) => Change::OwnImage(crate::app::intern(path.clone())),
        (Slideshow::Off, None) => Change::Wallpaper(crate::app::intern_name(
            wallpaper
                .wallpaper
                .as_deref()
                .unwrap_or(sherlock_ui::wallpapers::DEFAULT),
        )),
    });
    changes.extend([
        Change::Corners(look.corners),
        Change::Glass(look.glass),
        Change::Blur(look.blur),
        Change::AnimSpeed(look.speed),
        Change::TextSize(settings.appearance.text.size),
        Change::DockSize(crate::app::dock_share(settings.dock.icon_size)),
        Change::Magnification(settings.dock.magnification),
        Change::BarGlass(settings.bar.glass),
    ]);
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// « SherlockOS » is the desktop as designed: the defaults of every setting it touches.
    #[test]
    fn sherlockos_is_the_desktop_as_designed() {
        let designed = Settings::default();
        assert!(Allure::SherlockOs.is_current(&designed));
        for allure in &Allure::ALL[1..] {
            assert!(!allure.is_current(&designed), "{allure:?}");
        }
        assert_eq!(Allure::SherlockOs.changes(), undo_of(&designed));
    }

    /// Every allure names a wallpaper of the collection, and each differs from the others.
    #[test]
    fn every_allure_is_its_own_and_its_wallpaper_exists() {
        for allure in Allure::ALL {
            let v = allure.values();
            assert!(
                sherlock_ui::wallpapers::by_id(v.wallpaper).is_some(),
                "{allure:?}"
            );
            for other in Allure::ALL.into_iter().filter(|o| *o != allure) {
                assert_ne!(v, other.values(), "{allure:?} {other:?}");
            }
        }
    }
}
