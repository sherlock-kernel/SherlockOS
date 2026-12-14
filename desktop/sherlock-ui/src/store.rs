//! Supplies, the store (ADR 0065, lot ST-04): its sizes, styles and texts. No board of its own
//! (the author's answer 6): the window follows the Labo board (`docs/design/planches/Labo.dc.html`)
//! for its title bar, its sections on the left and its cards, and the settings' board
//! (`Reglages.dc.html`) for the search field over the sections. See `docs/store.md`.

use crate::i18n::Tr;

/// Default size of the window.
pub const WINDOW: (f32, f32) = (1180.0, 720.0);
/// The column on the left: its width, its padding (vertical, horizontal), the gap under the
/// search field and before « Installées ».
pub const SIDEBAR_WIDTH: f32 = 232.0;
pub const SIDEBAR_PADDING: (f32, f32) = (12.0, 10.0);
pub const SEARCH_GAP: f32 = 10.0;
pub const SECTION_GAP: f32 = 14.0;
/// The page: its padding (vertical, horizontal), and the gap under its title.
pub const PAGE_PADDING: (f32, f32) = (22.0, 24.0);
pub const PAGE_GAP: f32 = 20.0;
/// The cards of the applications, as the board's tools: the narrowest a card gets before the
/// grid drops a column, their height, padding, radius and gap; the icon and the gaps inside.
pub const CARD_MIN_WIDTH: f32 = 250.0;
pub const CARD_HEIGHT: f32 = 96.0;
pub const CARD_PADDING: f32 = 14.0;
pub const CARD_RADIUS: f32 = 12.0;
pub const CARD_GAP: f32 = 12.0;
pub const CARD_ICON: f32 = 48.0;
pub const CARD_ICON_GAP: f32 = 12.0;
pub const CARD_LINE_GAP: f32 = 2.0;
/// The most columns of the grid.
pub const MAX_COLUMNS: usize = 4;
/// The tiles of the categories on « Découvrir ».
pub const TILE_MIN_WIDTH: f32 = 200.0;
pub const TILE_HEIGHT: f32 = 104.0;
/// An application without an icon shows its initial, this share of the icon's side.
pub const LETTER_RATIO: f32 = 0.42;
pub const INITIAL_RADIUS: f32 = 12.0;
/// Cards drawn at first, and added by each « Afficher plus »: Flathub and Arch hold thousands.
pub const PAGE: usize = 48;
/// The widest a notice grows.
pub const NOTICE_MAX_WIDTH: f32 = 560.0;

/// The texts of the store (`store.ftl`).
pub mod text {
    use super::Tr;

    pub const APP_NAME: Tr = Tr("store-name");
    pub const TAGLINE: Tr = Tr("store-tagline");
    pub const MINIMIZE: Tr = Tr("store-minimize");
    pub const MAXIMIZE: Tr = Tr("store-maximize");
    pub const CLOSE: Tr = Tr("store-close");
    pub const SEARCH: Tr = Tr("store-search");
    pub const DISCOVER: Tr = Tr("store-discover");
    pub const DISCOVER_LINE: Tr = Tr("store-discover-line");
    pub const CATEGORIES: Tr = Tr("store-categories");
    pub const INSTALLED: Tr = Tr("store-installed");
    pub const INSTALLED_LINE: Tr = Tr("store-installed-line");
    pub const NOTHING_INSTALLED: Tr = Tr("store-nothing-installed");
    pub const UPDATES: Tr = Tr("store-updates");
    pub const UPDATES_LINE: Tr = Tr("store-updates-line");
    pub const UPDATES_NOTICE: Tr = Tr("store-updates-notice");
    pub const UPDATES_NOTICE_LINE: Tr = Tr("store-updates-notice-line");
    pub const OPEN_CONTROL_ROOM: Tr = Tr("store-open-control-room");
    pub const OPEN_FAILED: Tr = Tr("store-open-failed");
    pub const LOADING: Tr = Tr("store-loading");
    pub const EMPTY: Tr = Tr("store-empty");
    pub const EMPTY_LINE: Tr = Tr("store-empty-line");
    pub const TRUNCATED: Tr = Tr("store-truncated");
    pub const MORE: Tr = Tr("store-more");
    pub const INSTALLED_MARK: Tr = Tr("store-installed-mark");
    pub const SOURCE_SHERLOCKOS: Tr = Tr("store-source-sherlockos");
    pub const SOURCE_ARCH: Tr = Tr("store-source-arch");
    pub const SOURCE_FLATHUB: Tr = Tr("store-source-flathub");

    /// « 12 applications ».
    pub fn count(count: usize) -> String {
        crate::t!("store-count", count = count)
    }

    /// The title of a search's results.
    pub fn results(query: &str) -> String {
        crate::t!("store-results", query = query)
    }

    pub fn no_result(query: &str) -> String {
        crate::t!("store-no-result", query = query)
    }
}

#[cfg(feature = "iced")]
pub use styles::*;

#[cfg(feature = "iced")]
mod styles {
    use iced::widget::{button, container};
    use iced::{Background, Theme, border};

    use crate::{metrics, theme};

    /// An application's card: the board's, the card's ground and edge.
    pub fn card(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.card.into())),
            border: border::width(metrics::BORDER_WIDTH)
                .color(p.card_border)
                .rounded(super::CARD_RADIUS),
            text_color: Some(p.text_primary.into()),
            ..container::Style::default()
        }
    }

    /// A category's tile on « Découvrir »: a card whose edge stands out under the pointer.
    pub fn tile(theme: &Theme, status: button::Status) -> button::Style {
        let p = theme::palette(theme);
        let edge = match status {
            button::Status::Hovered | button::Status::Pressed => p.secondary_border,
            _ => p.card_border,
        };
        button::Style {
            background: Some(Background::Color(p.card.into())),
            text_color: p.text_primary.into(),
            border: border::width(metrics::BORDER_WIDTH)
                .color(edge)
                .rounded(super::CARD_RADIUS),
            ..button::Style::default()
        }
    }

    /// The ground of an initial, in place of a missing icon.
    pub fn initial(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.chip.into())),
            border: border::rounded(super::INITIAL_RADIUS),
            ..container::Style::default()
        }
    }

    /// The hairline between the sections and the page.
    pub fn divider(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.divider.into())),
            ..container::Style::default()
        }
    }
}
