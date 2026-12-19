//! Tokens of Evidence, the file manager, added with its multiple selection and its fuller
//! right-click menu (lot E-01): the lasso dragged on the background of the listing, and the
//! new menu entries. No board draws it: its look is the
//! selection's blue, lighter, with a border. The other tokens of Evidence are in `texts`
//! and `metrics`. See `docs/evidence.md`.

use crate::color::{self, Color};
use crate::i18n::Tr;
use crate::{metrics, typography};

/// How far the pointer goes from the press, in logical pixels, before a press on the background
/// becomes a lasso: a click with a slight slip stays a click.
pub const LASSO_THRESHOLD: f32 = 4.0;
/// Band along the top and bottom edges of the listing where a lasso scrolls it: one row.
pub const LASSO_EDGE: f32 = crate::metrics::LIST_ROW_HEIGHT;
/// Fastest scroll under a lasso held past an edge, in logical pixels per second: 25 rows.
pub const LASSO_SCROLL: f32 = 1000.0;
/// Longest time one frame of that scroll accounts for: a frame late by more scrolls no further.
pub const LASSO_LONGEST_STEP: std::time::Duration = std::time::Duration::from_millis(100);
/// Width of the lasso's border, and its corner radius.
pub const LASSO_BORDER_WIDTH: f32 = 1.0;
pub const LASSO_RADIUS: f32 = 3.0;
/// Opacity of the selection's blue inside the lasso.
const LASSO_FILL_ALPHA: f32 = 0.14;

/// Inside of the lasso.
pub fn lasso_fill() -> Color {
    Color {
        a: LASSO_FILL_ALPHA,
        ..color::palette().blue
    }
}

/// Border of the lasso.
pub fn lasso_border() -> Color {
    color::palette().blue
}

/// Smallest window: the right-click menu (about 380 high) and the application chooser keep
/// their rows whole in it.
pub const MIN_WINDOW: (f32, f32) = (720.0, 460.0);

/// Longest wait for a read on D-Bus (UDisks2), as the bar's; then the devices are left out.
pub const BUS_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
/// Longest wait for an action on D-Bus (mount, unmount, eject), which may wait for the
/// password asked by polkit.
pub const BUS_ACTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// The application chooser: what its panel holds besides the list (title, search field,
/// the switch's two lines, button, the gaps between them, its padding) and a margin above and below it. The
/// list takes the rest of the window's height, up to `metrics::CHOOSER_LIST_HEIGHT`, never
/// less than `CHOOSER_MIN_ROWS` rows.
pub fn chooser_chrome() -> f32 {
    typography::card_title_size() * 1.3
    + metrics::FIELD_HEIGHT
    // The switch's sentence takes two lines.
    + 2.0 * typography::ui_size() * 1.3
    + metrics::BUTTON_HEIGHT
    + 4.0 * metrics::PREVIEW_GAP
    + 2.0 * metrics::PANEL_PADDING
    + 2.0 * CHOOSER_MARGIN
}
pub const CHOOSER_MARGIN: f32 = 24.0;
/// Type-ahead (lot E-30): a pause this long starts a new name.
pub const TYPE_AHEAD_PAUSE: std::time::Duration = std::time::Duration::from_millis(1000);

/// « Propriétés » (lot E-29): what its panel holds besides the part that scrolls (title,
/// « Fermer », the gaps, its padding) and a margin above and below; the part that scrolls never
/// shorter than `PROPERTIES_LEAST`.
pub fn properties_chrome() -> f32 {
    typography::card_title_size() * 1.3
        + metrics::BUTTON_HEIGHT
        + 2.0 * metrics::PREVIEW_GAP
        + 2.0 * metrics::PANEL_PADDING
        + 2.0 * CHOOSER_MARGIN
}
pub const PROPERTIES_LEAST: f32 = 160.0;
pub const CHOOSER_MIN_ROWS: f32 = 4.0;

/// The name of a file always keeps this much room in the listing: the columns, the preview
/// and then the sidebar fold before it shrinks further (lot E-05).
pub const NAME_MIN_WIDTH: f32 = 220.0;

/// The path bar (lot E-04). A segment of the breadcrumb is never wider than this: a longer
/// name keeps its start and its end around « … ».
pub const CRUMB_MAX_WIDTH: f32 = 180.0;
/// The breadcrumb and the text field cross-fade in this time, each way.
pub const PATH_SWITCH: std::time::Duration = std::time::Duration::from_millis(160);
/// A path that leads nowhere: the field shakes three times, as macOS says no.
pub const PATH_SHAKE: std::time::Duration = crate::motion::SHAKE;
pub const PATH_SHAKE_AMPLITUDE: f32 = crate::motion::SHAKE_FIELD;
/// The completion list: rows shown at most before it scrolls, and how far it slides in.
pub const COMPLETION_ROWS: f32 = 8.0;
pub const COMPLETION_SLIDE: f32 = 6.0;
/// The completion reads at most this many entries of a folder, and gives up after this time:
/// a huge or slow folder (a network share) never holds the field.
pub const COMPLETION_MAX_ENTRIES: usize = 20_000;
pub const COMPLETION_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);
/// Folders offered at most in the list.
pub const COMPLETION_MAX_SHOWN: usize = 200;
/// Folders the « Aller au dossier » sheet remembers.
pub const RECENT_FOLDERS: usize = 10;
/// Below this window width, the search folds to its icon until it is used, and the path bar
/// takes its room.
pub const SEARCH_COMPACT_WIDTH: f32 = 1000.0;
/// Width of the « Aller au dossier » sheet.
pub const GO_TO_WIDTH: f32 = 460.0;

/// The tab bar (lot D-27b), shown from two tabs on: its height, and the padding of a tab.
pub const TAB_BAR_HEIGHT: f32 = 34.0;
pub const TAB_PADDING: f32 = 4.0;
/// The preview slides in and out in this time when its button or Ctrl+Alt+P toggles it.
pub const PREVIEW_SLIDE: std::time::Duration = std::time::Duration::from_millis(220);
/// The large preview of Space (lot E-12): it zooms in and out in this time, from this scale,
/// and takes this share of the window.
pub const QUICK_LOOK_ZOOM: std::time::Duration = std::time::Duration::from_millis(200);
pub const QUICK_LOOK_FROM: f32 = 0.85;
pub const QUICK_LOOK_SHARE: f32 = 0.8;

/// Entries of the right-click menu that Evidence does not offer yet: shown greyed.
pub const COMPRESS: Tr = Tr("evidence-compress");
pub const PROPERTIES: Tr = Tr("evidence-properties");
/// The submenus of the menu on the background: the sort, and the view with its three kinds
/// (only the list exists so far).
pub const SORT_BY: Tr = Tr("evidence-sort-by");
pub const VIEW: Tr = Tr("evidence-view");
pub const VIEW_LIST: Tr = Tr("evidence-view-list");
pub const VIEW_ICONS: Tr = Tr("evidence-view-icons");
pub const VIEW_COLUMNS: Tr = Tr("evidence-view-columns");
pub const VIEW_GALLERY: Tr = Tr("evidence-view-gallery");
/// The slider of the grid of icons (lot E-13).
pub const ICON_SIZE: Tr = Tr("evidence-icon-size");

/// The grid of icons (lot E-13): the side of its icons, from the slider, then each tile, an
/// icon over two lines of name, and the gaps between tiles.
pub const GRID_ICON_MIN: f32 = 32.0;
pub const GRID_ICON_MAX: f32 = 128.0;
pub const GRID_ICON_DEFAULT: f32 = 64.0;
pub const GRID_TILE_EXTRA: f32 = 40.0;
pub const GRID_LABEL_HEIGHT: f32 = 36.0;
pub const GRID_GAP: f32 = 8.0;
pub const GRID_TILE_PADDING: f32 = 6.0;
/// The gallery (lot E-13c): the strip under the item shown large, its tiles and their icons,
/// the icon shown large when there is no picture, and the widest a text is shown.
pub const GALLERY_STRIP: f32 = 104.0;
pub const GALLERY_STRIP_PADDING: f32 = 10.0;
pub const GALLERY_TILE: f32 = 84.0;
pub const GALLERY_STRIP_ICON: f32 = 48.0;
/// A thumbnail in the strip (lot E-14), larger than an icon: it fills more of its tile.
pub const GALLERY_STRIP_PICTURE: f32 = 72.0;
pub const GALLERY_ICON: f32 = 160.0;
pub const GALLERY_TEXT_WIDTH: f32 = 720.0;
/// The bar of the search's tokens, under the toolbar (lot E-15).
pub const FILTER_BAR_HEIGHT: f32 = 44.0;
/// Its choice of where the search looks.
pub const SCOPE_WIDTH: f32 = 280.0;
/// The list's triangles (lot E-13d): their side, and the step to the right of each level.
pub const DISCLOSURE: f32 = 14.0;
pub const DISCLOSURE_INDENT: f32 = 18.0;
/// A column of the columns view (lot E-13b), its rule included.
pub const COLUMN_WIDTH: f32 = 240.0;
/// The rule between two headers of the list, which a drag widens (lot E-46): shorter than the
/// header, as the Finder's.
pub const HEADER_EDGE: f32 = 14.0;
/// The view's slider, as wide as a short field.
pub const ICON_SLIDER_WIDTH: f32 = 140.0;
/// Changing the view fades the new one in.
pub const VIEW_SWITCH: std::time::Duration = std::time::Duration::from_millis(180);

/// The « Serveurs » page (lot E-38), as Inquiry's (lot T-17): its padding, the widest its
/// search is, its cards, their gaps and padding, the square of a protocol, the dot of a server
/// connected.
pub const SERVERS_PADDING: f32 = 24.0;
pub const SERVERS_SEARCH_WIDTH: f32 = 320.0;
pub const SERVER_CARD_WIDTH: f32 = 304.0;
pub const SERVER_CARD_HEIGHT: f32 = 116.0;
pub const SERVER_CARD_RADIUS: f32 = 12.0;
pub const SERVER_CARD_GAP: f32 = 12.0;
pub const SERVER_CARD_PADDING: f32 = 14.0;
pub const SERVER_MARK: f32 = 36.0;
pub const SERVER_MARK_RADIUS: f32 = 9.0;
pub const SERVER_DOT: f32 = 8.0;
/// A server's bookmarks (lot E-41): the step to the right of the sidebar's, the line of
/// chips on a card, and how many chips it shows.
pub const BOOKMARK_INDENT: f32 = 16.0;
pub const CARD_BOOKMARKS_HEIGHT: f32 = 30.0;
pub const CARD_BOOKMARKS: usize = 2;

/// The list of transfers (lot E-40): its width, its tallest before it scrolls, and its gap
/// from the window's edge and the status bar.
pub const TRANSFERS_WIDTH: f32 = 400.0;
pub const TRANSFERS_MAX_HEIGHT: f32 = 420.0;
pub const TRANSFERS_MARGIN: f32 = 10.0;
/// The empty page's square, and the widest its words are.
pub const SERVERS_EMPTY_MARK: f32 = 56.0;
pub const SERVERS_EMPTY_WIDTH: f32 = 440.0;

/// The two panes (lot E-39): the line that marks the pane with the keyboard, under its path.
pub const SIDE_MARK_HEIGHT: f32 = 2.0;
/// The most segments the local pane's path shows, the last ones.
pub const SIDE_CRUMBS: usize = 3;

#[cfg(feature = "iced")]
pub use style::{lasso, server_card, server_dot, server_mark, side_mark, side_row};

#[cfg(feature = "iced")]
mod style {
    use iced::widget::container;
    use iced::{Background, Theme, border};

    /// A server's card on the « Serveurs » page (lot E-38): the card's surface, the hover's
    /// veil, the accent's edge when the keyboard chose it.
    pub fn server_card(
        chosen: bool,
    ) -> impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style {
        use iced::widget::button::{Status, Style};
        move |_, status| {
            let p = crate::color::palette();
            let fill = match status {
                Status::Hovered => p.chip_hover,
                Status::Pressed => p.pressed,
                _ => p.card,
            };
            let (edge, width) = if chosen {
                (p.accent, 2.0)
            } else {
                (p.card_border, crate::metrics::BORDER_WIDTH)
            };
            Style {
                background: Some(Background::Color(fill.into())),
                text_color: p.text_primary.into(),
                border: border::width(width)
                    .color(edge)
                    .rounded(super::SERVER_CARD_RADIUS),
                ..Style::default()
            }
        }
    }

    /// The square of a server's protocol: its tint, faint, behind the glyph in the tint.
    pub fn server_mark(tint: crate::color::Color) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(
                crate::color::Color { a: 0.16, ..tint }.into(),
            )),
            text_color: Some(tint.into()),
            border: border::rounded(super::SERVER_MARK_RADIUS),
            ..container::Style::default()
        }
    }

    /// The dot of a server connected.
    pub fn server_dot(tint: crate::color::Color) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(tint.into())),
            border: border::rounded(super::SERVER_DOT / 2.0),
            ..container::Style::default()
        }
    }

    /// A row of the local pane of the two panes (lot E-39): the chosen one is selected while
    /// the pane has the keyboard, only hinted at otherwise.
    pub fn side_row(chosen: bool, active: bool) -> impl Fn(&Theme) -> container::Style {
        move |_| {
            let p = crate::color::palette();
            let fill = match (chosen, active) {
                (true, true) => Some(p.selected_row),
                (true, false) => Some(p.hover),
                (false, _) => None,
            };
            container::Style {
                text_color: Some(p.text_primary.into()),
                background: fill.map(|f| Background::Color(f.into())),
                border: border::rounded(crate::metrics::LIST_ROW_RADIUS),
                ..container::Style::default()
            }
        }
    }

    /// The line under the path of the pane with the keyboard: the accent, else the rule.
    pub fn side_mark(active: bool) -> impl Fn(&Theme) -> container::Style {
        move |_| {
            let p = crate::color::palette();
            let fill = if active { p.accent } else { p.border };
            container::Style {
                background: Some(Background::Color(fill.into())),
                ..container::Style::default()
            }
        }
    }

    /// The lasso: a light fill of the selection's blue, with a border.
    pub fn lasso(_: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(super::lasso_fill().into())),
            border: border::width(super::LASSO_BORDER_WIDTH)
                .color(super::lasso_border())
                .rounded(super::LASSO_RADIUS),
            ..container::Style::default()
        }
    }
}

// The lasso starts before a row is crossed, and scrolls from a band narrower than the
// listing.
const _: () = {
    assert!(LASSO_THRESHOLD < crate::metrics::LIST_ROW_HEIGHT / 2.0);
    assert!(LASSO_SCROLL / 60.0 < LASSO_EDGE);
};

/// The colours of the tags (lot E-18), in the Finder's order: red, orange, yellow, green, blue,
/// purple, grey. The same in both themes, as the folders: a mark on an object.
pub const TAG_COLORS: [Color; 7] = [
    Color::rgb(0xF2, 0x5C, 0x54),
    Color::rgb(0xF5, 0x9E, 0x3B),
    Color::rgb(0xF2, 0xCC, 0x3C),
    Color::rgb(0x5B, 0xC2, 0x6A),
    Color::rgb(0x4A, 0x9B, 0xE8),
    Color::rgb(0xB0, 0x7C, 0xE0),
    Color::rgb(0x9A, 0xA0, 0xA8),
];
/// Side of a tag's dot beside a name, and in the menu, the sidebar.
pub const TAG_DOT: f32 = 10.0;
pub const TAG_DOT_MENU: f32 = 16.0;
/// How much the dots of one item overlap, and the ring that parts them.
pub const TAG_OVERLAP: f32 = 4.0;
pub const TAG_RING: f32 = 1.5;
/// Gap between the dots of the menu.
pub const TAG_MENU_GAP: f32 = 6.0;

/// The chooser keeps more than its fewest rows in the smallest window, at the text size as
/// designed (lot PZ-06: larger text gives it fewer).
#[test]
fn the_chooser_keeps_its_fewest_rows() {
    assert!(MIN_WINDOW.1 - chooser_chrome() > CHOOSER_MIN_ROWS * metrics::MENU_ITEM_HEIGHT);
}
