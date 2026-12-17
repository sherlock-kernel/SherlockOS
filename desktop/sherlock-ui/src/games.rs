//! The Games interface of the game mode (ADR 0062, lot J-24): its sizes, colors, styles and
//! texts, after the game mode's boards (`docs/design/planches/Jeu*.dc.html`). A full-screen
//! window driven by a controller: every focusable part has a ring of the accent when focused.

use std::time::Duration;

use crate::color::Color;
use crate::i18n::Tr;

/// The board's screen: the interface's sizes grow from it with the screen, up to `MAX_SCALE`
/// (a television at 1080p and two metres reads them as the board at 50 cm).
pub const REFERENCE: (f32, f32) = (1440.0, 900.0);
pub const MAX_SCALE: f32 = 2.0;
/// The window on the desktop (lot Q-210): the size it opens at before the compositor maximizes
/// it, and the smallest one the interface lays out without cutting anything. The game mode's
/// session shows it full screen instead.
pub const WINDOW: (f32, f32) = (1280.0, 800.0);
pub const MIN_WINDOW: (f32, f32) = (1152.0, 680.0);
/// The veil of the board's chips and of the texts over a game's picture.
pub const VEIL: Color = Color::rgba(8, 15, 28, 0.55);
/// The chips and the secondary buttons on a picture, in the light board.
pub const CHIP_LIGHT: Color = Color::rgba(255, 255, 255, 0.72);
/// The chips on a picture in the dark theme: a light glass, so that they never float.
pub const CHIP_DARK: Color = Color::rgba(255, 255, 255, 0.10);
/// The margin around everything, the header's height, the gap between the parts.
pub const MARGIN: f32 = 48.0;
/// The margin on a wide screen (lot G-13): from `MARGIN` at `MARGIN_FROM` wide, laid out, it
/// grows to this at `MARGIN_UP_TO` (a television at 1080p), about 4 % of the width as consoles
/// keep, so that nothing hugs the edges of a screen read from the sofa. See `margin`.
pub const MARGIN_WIDE: f32 = 64.0;
pub const MARGIN_FROM: f32 = 1280.0;
pub const MARGIN_UP_TO: f32 = 1600.0;
pub const TOP: f32 = 24.0;
pub const HEADER_HEIGHT: f32 = 48.0;
pub const GAP: f32 = 24.0;
/// Between a title and what it titles, between two words of a line.
pub const TIGHT: f32 = 8.0;
pub const SMALL_GAP: f32 = 14.0;
/// The header's buttons: height, padding, radius; the tabs' group around them.
pub const TAB_HEIGHT: f32 = 44.0;
pub const TAB_PADDING: f32 = 16.0;
pub const TAB_RADIUS: f32 = 12.0;
pub const TABS_PADDING: f32 = 4.0;
pub const TABS_RADIUS: f32 = 16.0;
/// The header's search field, as wide as the board's.
pub const SEARCH_WIDTH: f32 = 220.0;
/// A pill's radius.
pub const PILL_RADIUS: f32 = 16.0;
pub const DOT: f32 = 8.0;
/// A count beside a tab (the downloads).
pub const BADGE: f32 = 22.0;
/// The hero of « Accueil », across the page (lot J-38): its share of the height, between two
/// heights; the radius and padding of the panels.
pub const HERO_SHARE: f32 = 0.43;
pub const HERO_MIN: f32 = 260.0;
pub const HERO_MAX: f32 = 388.0;
pub const PANEL_RADIUS: f32 = 24.0;
pub const PANEL_PADDING: f32 = 20.0;
/// The gap between the parts of a panel's row (its icon, its label, its value or switch): tight, a
/// half-width cell of « Accès rapide » is 192 wide and « Bluetooth » must show whole in it.
pub const PANEL_ROW_GAP: f32 = TIGHT;
pub const HERO_PADDING: f32 = 40.0;
/// The words of the hero sit on the left of its picture.
pub const HERO_WORDS: f32 = 420.0;
/// A game's logo on its picture, at most.
pub const LOGO_SIZE: (f32, f32) = (600.0, 180.0);
/// The panel's title, the hero's.
pub fn hero_title_size() -> f32 {
    crate::typography::scaled(44.0)
}
pub fn section_title_size() -> f32 {
    crate::typography::scaled(20.0)
}
/// The texts, larger than the desktop's: the game mode is read from the sofa too.
pub fn body_size() -> f32 {
    crate::typography::scaled(16.0)
}
pub fn meta_size() -> f32 {
    crate::typography::scaled(14.0)
}
pub fn overline_size() -> f32 {
    crate::typography::scaled(12.5)
}
/// A game's name under its cover or tile, and the line under it: read at three metres (lot G-13).
pub fn name_size() -> f32 {
    crate::typography::scaled(16.0)
}
pub fn badge_size() -> f32 {
    crate::typography::scaled(14.0)
}
/// The hero's big buttons.
pub const PLAY_HEIGHT: f32 = 52.0;
pub const PLAY_RADIUS: f32 = 14.0;
pub fn play_size() -> f32 {
    crate::typography::scaled(17.0)
}
pub const PLAY_PADDING: [f32; 2] = [14.0, 30.0];
pub const ACTION_PADDING: [f32; 2] = [15.0, 22.0];
/// A chip of the hero (Proton, the card, the controller).
pub const CHIP_PADDING: [f32; 2] = [5.0, 11.0];
pub const CHIP_RADIUS: f32 = 8.0;
pub fn chip_size() -> f32 {
    crate::typography::scaled(13.0)
}
/// A line of the onboarding's lists.
pub const ROW_HEIGHT: f32 = 48.0;
/// A shelf of the home: covers across (the library's grid counts its own, lot J-39); the gap.
pub const COLUMNS: usize = 6;
pub const GRID_GAP: f32 = 16.0;
/// A grid's title and the gap under it.
pub const GRID_TITLE: f32 = 42.0;
/// A cover, tall as Steam's (600 by 900), in the grid.
pub const COVER_HEIGHT: f32 = 190.0;
pub const COVER_RADIUS: f32 = 16.0;
/// The words under a cover.
pub const UNDER_COVER: f32 = 34.0;
/// The library's grid (lot J-39): as many columns as covers this wide at least fit, each as tall
/// as Steam's (2 by 3); its name and a second line under it; a game not installed dimmed.
pub const LIBRARY_COVER_MIN: f32 = 176.0;
pub const COVER_RATIO: f32 = 1.5;
pub const UNDER_LIBRARY_COVER: f32 = 48.0;
pub const NOT_INSTALLED_OPACITY: f32 = 0.45;
/// The search's results above the on-screen keyboard: a wide tile, its picture's size.
pub const RESULT_TILE: (f32, f32) = (248.0, 116.0);
/// A key of the on-screen keyboard on a screen lower than `PANEL_SHORT`.
pub const KEY_HEIGHT_SHORT: f32 = 44.0;
/// A wide tile of a home shelf: the game's header picture (Steam's is 460 by 215), its name and
/// when it was played under it; the games of « Récents » at most.
pub const TILE: (f32, f32) = (248.0, 116.0);
pub const UNDER_TILE: f32 = 48.0;
pub const RECENT_MAX: usize = 12;
/// Covers of a shelf at most.
pub const SHELF_MAX: usize = 40;
/// The ring and the glow of the focused part, its growth. Lot G-13 made the ring thicker and
/// the growth larger: from three metres the focus must be seen at a glance, as on a console.
pub const RING: f32 = 4.0;
pub const GLOW: f32 = 40.0;
pub const FOCUS_SCALE: f32 = 1.08;
/// The covers decoded at this height at most: enough for a 4K screen's grid.
pub const COVER_PIXELS: u32 = 450;
pub const HERO_PIXELS: u32 = 900;
pub const LOGO_PIXELS: u32 = 360;
pub const TILE_PIXELS: u32 = 280;
/// Pictures cropped to their boxes kept at most, before they are made again.
pub const CROPS_KEPT: usize = 400;
/// « Prêt à jouer » warns below this much room on the game's disk.
pub const READY_SPACE: u64 = 2_000_000_000;
/// Sherlock's steps come one after the other, all shown after this.
pub const STEP_EVERY: Duration = Duration::from_millis(300);
pub const STEPS_SHOWN: Duration = Duration::from_millis(1500);
/// The background's picture: this wide, blurred by this much, shown this strongly.
pub const BACKDROP_PIXELS: u32 = 320;
pub const BACKDROP_BLUR: f32 = 9.0;
pub const BACKDROP_OPACITY: f32 = 0.6;
/// How far the background slides per column of the focus, up to that many columns.
pub const PARALLAX_STEP: f32 = 6.0;
pub const PARALLAX_COLUMNS: usize = 8;
/// A game's page and the sheets over it.
pub const PAGE_WIDTH: f32 = 880.0;
pub const PAGE_PICTURE: f32 = 0.62;
pub const SHEET_WIDTH: f32 = 620.0;
pub const SHERLOCK_SHEET_HEIGHT: f32 = 760.0;
/// Sherlock's sheet (lot J-51): wider than the others, his face beside its title, his journal's
/// lines under a cause hidden on a screen lower than this, and how far a press scrolls the
/// journal.
pub const SHERLOCK_SHEET_WIDTH: f32 = 680.0;
pub const SHERLOCK_FACE: f32 = 56.0;
pub const EVIDENCE_HEIGHT: f32 = 800.0;
pub const JOURNAL_SCROLL: f32 = 160.0;
pub const SHEET_RADIUS: f32 = 24.0;
pub const SHEET_PADDING: f32 = 28.0;
pub const CHOICE_PADDING: f32 = 14.0;
pub const PROGRESS_HEIGHT: f32 = 8.0;
/// A figure of a game's page (« 42 h », « 12,4 Go »).
pub fn figure_size() -> f32 {
    crate::typography::scaled(22.0)
}
pub const FIGURE_GAP: f32 = 36.0;
/// A row of the downloads: its height, its cover.
pub const DOWNLOAD_HEIGHT: f32 = 112.0;
pub const DOWNLOAD_COVER: (f32, f32) = (60.0, 90.0);
/// The width of a button on a download's row, so that they line up from row to row (lot J-45).
pub const ROW_BUTTON: f32 = 196.0;
/// The games « Terminés » lists at most, the last ones first.
pub const FINISHED_MAX: usize = 6;
/// The hints of the controller's buttons at the bottom, read from the sofa (lot G-13).
pub fn hint_size() -> f32 {
    crate::typography::scaled(15.0)
}
pub const BUTTON_GLYPH: f32 = 28.0;
/// A key cap in the hints (the last input a keyboard or the pointer): a rounded square, not a
/// disc; the gap between two hints.
pub const KEY_CAP_RADIUS: f32 = 7.0;
pub const HINT_GAP: f32 = 28.0;
pub const GLYPH_PADDING: f32 = 9.5;
/// A shape drawn in a button's mark.
pub const GLYPH_SHAPE: f32 = 17.0;
/// The letters on a button's mark (« A », « LB ») and on a key cap.
pub fn glyph_size() -> f32 {
    crate::typography::scaled(13.0)
}
/// How long a destructive action is held, its frame's fill.
pub const HOLD: Duration = Duration::from_millis(1200);
/// How long a part chosen with A or Enter is drawn pressed (lot UX-32d): the kit's whole
/// press, down and back (`motion::PRESS_FADE` each way), as a quick click shows it.
pub const PRESS_HELD: Duration = Duration::from_millis(180);
/// The on-screen keyboard: its width, a key's height and radius, the field's height.
pub const KEYBOARD_WIDTH: f32 = 900.0;
pub const KEY_HEIGHT: f32 = 52.0;
pub const KEY_RADIUS: f32 = 10.0;
pub fn key_size() -> f32 {
    crate::typography::scaled(18.0)
}
pub const FIELD_HEIGHT: f32 = 56.0;
/// The icon of an empty page, of a controller's card.
pub const EMPTY_ICON: f32 = 48.0;
pub const CONTROLLER_ICON: f32 = 32.0;
/// The Quick Access menu: its width, its margin, a part's padding, an icon, the cover of the
/// game running (lot J-46).
pub const QUICK_WIDTH: f32 = 440.0;
pub const QUICK_MARGIN: f32 = 24.0;
pub const QUICK_CELL_PADDING: f32 = 14.0;
pub const QUICK_ICON: f32 = 20.0;
pub const QUICK_COVER: (f32, f32) = (42.0, 60.0);
pub const FOOTER_HEIGHT: f32 = 32.0;
/// The onboarding of the game mode (lots J-34 and J-50): its column, a service's card, the
/// frame left for a service's own sign-in window, a button tried, the steps' marks, and how
/// long « Connecté » glows.
pub const ONBOARD_WIDTH: f32 = 920.0;
/// The marks' column of « Trois boutons à connaître » (lot J-50): « Super + G » fits, « Super »
/// since lot J-55.
pub const BUTTONS_MARK: f32 = 96.0;
pub const SERVICE_HEIGHT: f32 = 96.0;
pub const SERVICE_ICON: f32 = 28.0;
pub const SERVICE_BADGE: f32 = 52.0;
pub const CONNECT_SLOT: (f32, f32) = (820.0, 470.0);
/// Discord's window in the game mode (lot Q-220): the share of the screen it covers, centred,
/// across and down. The band left under it holds the Games interface's hint.
pub const DISCORD_PANEL: (f32, f32) = (0.72, 0.8);
/// How long Discord's window is waited for in its sign-in frame before saying it did not open.
pub const DISCORD_WAIT: Duration = Duration::from_secs(30);
pub const TRY_GLYPH: f32 = 58.0;
pub const STEP_MARK: f32 = 28.0;
pub const STEP_LINE: f32 = 36.0;
pub const CONNECTED_GLOW: Duration = Duration::from_millis(1600);
/// The discs behind the onboarding, as the desktop's: their size (a share of the screen's
/// height) and their center (shares of its width and height). Only the top and left edges cut
/// a disc: a part laid out past the right or the bottom one would be squeezed.
pub const DISCS: [(f32, f32, f32); 3] =
    [(0.95, 0.06, -0.12), (0.34, 0.86, 0.66), (0.16, 0.76, 0.17)];

/// The families of controllers whose buttons carry different marks (lot J-28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Family {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

/// A button by its place, as the Linux gamepad specification names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    South,
    East,
    West,
    North,
    Shoulders,
    /// LB and RB alone, at the ends of the header's sections (lot J-37).
    Previous,
    Next,
    Start,
    /// Select: Xbox's View, PlayStation's Create, Nintendo's minus.
    View,
    /// LT and RT, as one mark.
    Triggers,
}

/// What a button carries: letters, as printed on it (not translated), or a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Letters(&'static str),
    Cross,
    Circle,
    Square,
    Triangle,
    /// Xbox's Menu button: three lines (≡).
    Lines,
    /// Xbox's View button: two windows (⧉).
    Windows,
}

/// The mark of `button` on a controller of `family`. Nintendo's letters are swapped with
/// Xbox's: its bottom button is B, its right one A.
pub fn face(family: Family, button: Button) -> Face {
    use Button::*;
    match (family, button) {
        (Family::PlayStation, South) => Face::Cross,
        (Family::PlayStation, East) => Face::Circle,
        (Family::PlayStation, West) => Face::Square,
        (Family::PlayStation, North) => Face::Triangle,
        (Family::PlayStation, Shoulders) => Face::Letters("L1 R1"),
        (Family::PlayStation, Previous) => Face::Letters("L1"),
        (Family::PlayStation, Next) => Face::Letters("R1"),
        (Family::PlayStation, Start) => Face::Letters("Options"),
        (Family::PlayStation, View) => Face::Letters("Create"),
        (Family::PlayStation, Triggers) => Face::Letters("L2 R2"),
        (Family::Nintendo, South) => Face::Letters("B"),
        (Family::Nintendo, East) => Face::Letters("A"),
        (Family::Nintendo, West) => Face::Letters("Y"),
        (Family::Nintendo, North) => Face::Letters("X"),
        (Family::Nintendo, Shoulders) => Face::Letters("L R"),
        (Family::Nintendo, Previous) => Face::Letters("L"),
        (Family::Nintendo, Next) => Face::Letters("R"),
        (Family::Nintendo, Start) => Face::Letters("+"),
        (Family::Nintendo, View) => Face::Letters("−"),
        (Family::Nintendo, Triggers) => Face::Letters("ZL ZR"),
        (Family::Xbox, South) => Face::Letters("A"),
        (Family::Xbox, East) => Face::Letters("B"),
        (Family::Xbox, West) => Face::Letters("X"),
        (Family::Xbox, North) => Face::Letters("Y"),
        (Family::Xbox, Shoulders) => Face::Letters("LB RB"),
        (Family::Xbox, Previous) => Face::Letters("LB"),
        (Family::Xbox, Next) => Face::Letters("RB"),
        (Family::Xbox, Start) => Face::Lines,
        (Family::Xbox, View) => Face::Windows,
        (Family::Xbox, Triggers) => Face::Letters("LT RT"),
    }
}

/// The key that does what `button` does, as its cap reads in the hints (lot J-35): Enter for
/// A, Escape for B, F2, Ctrl F, F10, F3, Tab for the shoulders, the page keys for the triggers.
pub fn key_cap(button: Button) -> Tr {
    use text as t;
    match button {
        Button::South => t::CAP_ENTER,
        Button::East => t::CAP_ESCAPE,
        Button::West => t::CAP_OPTIONS,
        Button::North => t::CAP_SEARCH,
        Button::Start => t::CAP_MENU,
        Button::View => t::CAP_VIEW,
        Button::Shoulders | Button::Next => t::CAP_TAB,
        Button::Previous => t::CAP_PREVIOUS_TAB,
        Button::Triggers => t::CAP_PAGES,
    }
}

/// The drawing of a shape, on a grid of 24 with rounded ends, tinted by the one who draws it.
pub fn shape_svg(face: Face) -> Option<&'static str> {
    Some(match face {
        Face::Cross => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round"><path d="M7 7l10 10M17 7L7 17"/></svg>"#
        }
        Face::Circle => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2"><circle cx="12" cy="12" r="6.5"/></svg>"#
        }
        Face::Square => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linejoin="round"><rect x="6.5" y="6.5" width="11" height="11" rx="1"/></svg>"#
        }
        Face::Triangle => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linejoin="round"><path d="M12 6l6.5 11h-13z"/></svg>"#
        }
        Face::Lines => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round"><path d="M6 7.5h12M6 12h12M6 16.5h12"/></svg>"#
        }
        Face::Windows => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linejoin="round"><rect x="5" y="5" width="10" height="10" rx="1.5"/><path d="M9 19h8.5a1.5 1.5 0 0 0 1.5-1.5V9"/></svg>"#
        }
        Face::Letters(_) => return None,
    })
}

/// The guide button's mark (« Manettes », the first start): a dot, the same on every
/// controller, tinted by the one who draws it.
pub const GUIDE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="6.5" fill="black"/></svg>"#;
/// Sherlock's words in his bubbles.
pub fn sherlock_size() -> f32 {
    crate::typography::scaled(14.0)
}
/// The movements: the focused cover growing on a spring with a slight overshoot (lot G-13; it
/// settles in about 250 ms), a screen coming in (and from how far below), the background
/// crossing to another game, the parallax, a shelf sliding, the placeholders' breath and their
/// opacity's bounds.
pub const FOCUS_SPRING: crate::motion::Spring = crate::motion::Spring::new(420.0, 32.0);
pub const SCREEN_ENTER: Duration = Duration::from_millis(260);
pub const SCREEN_RISE: f32 = 18.0;
pub const BACKDROP_FADE: Duration = Duration::from_millis(420);
pub const PARALLAX_MOVE: Duration = Duration::from_millis(500);
pub const SHELF_SLIDE: Duration = Duration::from_millis(220);
pub const SKELETON_PERIOD: Duration = Duration::from_millis(1400);
pub const SKELETON_ALPHA: (f32, f32) = (0.05, 0.12);
/// The panel of lot J-36 (« Menu », later « Options » and « Accès rapide »), as wide as
/// `QUICK_WIDTH` and `QUICK_MARGIN` from the edges: a row's height, shorter below
/// `PANEL_SHORT` of height, its radius, an account's initial, how far and how long it slides in.
pub const PANEL_ROW: f32 = 52.0;
pub const PANEL_ROW_SHORT: f32 = 46.0;
pub const PANEL_SHORT: f32 = 800.0;
/// « Menu » below `PANEL_SHORT` (lot J-53, ten rows and a sentence at 1280 by 720): the gap
/// between its rows, above a group's title, and its padding above and below, tighter; its rows
/// and texts keep their sizes.
pub const PANEL_GAP_SHORT: f32 = 4.0;
pub const PANEL_GROUP_GAP_SHORT: f32 = 2.0;
pub const PANEL_PADDING_SHORT: f32 = 16.0;
pub const PANEL_ROW_RADIUS: f32 = 14.0;
pub const AVATAR: f32 = 40.0;
pub const PANEL_SLIDE: f32 = 24.0;
pub const PANEL_ENTER: Duration = SCREEN_ENTER;
/// A game's page (lot J-41): the width of « Sur cet ordinateur » and the height of its rows.
pub const FACTS_WIDTH: f32 = 400.0;
pub const FACT_ROW: f32 = 46.0;
/// « Manettes » (lot J-52): a controller's card at least this high, a row of the card
/// « Boutons », the page's title.
pub const PAD_CARD: f32 = 96.0;
pub const BUTTONS_ROW: f32 = 40.0;
pub fn page_title_size() -> f32 {
    crate::typography::scaled(32.0)
}

/// The toast of lot J-40: how long it shows, its corners, the room around its words, its
/// widest, its distance above the hint bar, and the strip at the bottom of the screen it is
/// drawn in over a game (logical pixels).
pub const TOAST: Duration = Duration::from_secs(4);
pub const TOAST_RADIUS: f32 = 14.0;
pub const TOAST_PADDING: [f32; 2] = [12.0, 20.0];
pub const TOAST_WIDTH: f32 = 620.0;
pub const TOAST_LIFT: f32 = 12.0;
pub const TOAST_STRIP: u32 = 140;
/// The message screen of lot J-40: its icon, its title, the width of its sentences, the room
/// between its parts, between its buttons and above them.
pub const MESSAGE_ICON: f32 = 44.0;
pub fn message_title_size() -> f32 {
    crate::typography::scaled(36.0)
}
pub const MESSAGE_WIDTH: f32 = 620.0;
pub const MESSAGE_GAP: f32 = 16.0;
pub const MESSAGE_BUTTON_GAP: f32 = 10.0;
pub const MESSAGE_BUTTONS_LIFT: f32 = 14.0;

/// The name's color on a generated cover (lot G-14e).
pub const GENERATED_INK: Color = Color::rgb(0xF4, 0xEE, 0xE2);
/// The two colors, top and bottom, of the ground of a generated cover, by the game's id
/// (`source:local`).
pub fn cover_grounds(id: &str) -> (Color, Color) {
    const GROUNDS: [(Color, Color); 6] = [
        (Color::rgb(0x1D, 0x2B, 0x53), Color::rgb(0x0E, 0x14, 0x2A)),
        (Color::rgb(0x4A, 0x1E, 0x3F), Color::rgb(0x1F, 0x0D, 0x1E)),
        (Color::rgb(0x14, 0x45, 0x4A), Color::rgb(0x08, 0x1E, 0x22)),
        (Color::rgb(0x55, 0x2E, 0x14), Color::rgb(0x24, 0x12, 0x08)),
        (Color::rgb(0x2E, 0x2A, 0x5C), Color::rgb(0x12, 0x10, 0x2B)),
        (Color::rgb(0x23, 0x46, 0x2B), Color::rgb(0x0D, 0x1E, 0x12)),
    ];
    if id == "rsi:star-citizen" {
        return (Color::rgb(0x1B, 0x3A, 0x63), Color::rgb(0x05, 0x09, 0x16));
    }
    if id.starts_with("prism:") {
        return (Color::rgb(0x3E, 0x7A, 0x2E), Color::rgb(0x4A, 0x33, 0x1C));
    }
    // FNV-1a: the same ground for the same game, from one start to the next.
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    GROUNDS[(hash % GROUNDS.len() as u64) as usize]
}

/// The styles, for the programs that draw with iced.
#[cfg(feature = "iced")]
mod style {
    use iced::gradient::Linear;
    use iced::widget::{button, container, float};
    use iced::{Background, Border, Gradient, Radians, Shadow, Theme, Vector, border};

    use super::*;
    use crate::color;
    use crate::theme::palette;

    /// The page's background.
    pub fn screen(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.game.into())),
            text_color: Some(p.text_primary.into()),
            ..container::Style::default()
        }
    }

    /// `color` at the opacity `a`.
    fn faded(color: Color, a: f32) -> Color {
        Color { a, ..color }
    }

    /// A veil one step deeper: what a part whose hover is `veil` lies on under a press (lot
    /// UX-32d).
    fn deeper(veil: Color) -> Color {
        Color {
            a: (veil.a * 1.5).min(1.0),
            ..veil
        }
    }

    fn ring(focused: bool, radius: f32) -> Border {
        if focused {
            border::width(RING)
                .color(color::palette().accent)
                .rounded(radius)
        } else {
            border::rounded(radius)
        }
    }

    /// A tab of the header, chosen (cream, as the board) or not; ringed when focused.
    pub fn tab(chosen: bool, focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            let p = palette(theme);
            let fill = if chosen {
                Some(p.cream)
            } else {
                match status {
                    button::Status::Pressed => Some(p.pressed),
                    button::Status::Hovered => Some(p.hover),
                    _ if focused => Some(p.hover),
                    _ => None,
                }
            };
            button::Style {
                background: fill.map(|c| Background::Color(c.into())),
                text_color: if chosen {
                    p.text_on_cream
                } else {
                    p.text_secondary
                }
                .into(),
                border: ring(focused, TAB_RADIUS),
                ..button::Style::default()
            }
        }
    }

    /// The header's way back to the desktop.
    pub fn back(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| button::Style {
            background: Some(Background::Color(
                match status {
                    button::Status::Pressed => deeper(palette(theme).chip_hover),
                    _ => palette(theme).neutral_soft,
                }
                .into(),
            )),
            text_color: palette(theme).text_primary.into(),
            border: ring(focused, TAB_RADIUS),
            ..button::Style::default()
        }
    }

    /// The group of the tabs, a soft glass.
    pub fn tabs(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette(theme).neutral_soft.into())),
            border: border::rounded(TABS_RADIUS),
            ..container::Style::default()
        }
    }

    /// A count beside a tab.
    pub fn badge(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.accent.into())),
            text_color: Some(p.text_on_accent.into()),
            border: border::rounded(BADGE / 2.0),
            ..container::Style::default()
        }
    }

    /// Over the blurred picture behind everything: light at the top, the page's own color
    /// lower down, where the texts are.
    pub fn backdrop_scrim(theme: &Theme) -> container::Style {
        let base = palette(theme).game;
        let gradient = Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, faded(base, 0.35).into())
            .add_stop(0.45, faded(base, 0.78).into())
            .add_stop(1.0, faded(base, 0.97).into());
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(gradient))),
            ..container::Style::default()
        }
    }

    /// Over a game's sharp picture, on the side of its words: they stay readable whatever the
    /// picture.
    pub fn words_scrim(theme: &Theme) -> container::Style {
        let base = palette(theme).game;
        let gradient = Linear::new(Radians(std::f32::consts::FRAC_PI_2))
            .add_stop(0.0, faded(base, 0.94).into())
            .add_stop(0.4, faded(base, 0.72).into())
            .add_stop(0.85, faded(base, 0.0).into());
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(gradient))),
            border: border::rounded(PANEL_RADIUS),
            ..container::Style::default()
        }
    }

    /// Under a game page's picture: it melts into the page.
    pub fn page_scrim(theme: &Theme) -> container::Style {
        let base = palette(theme).game;
        let gradient = Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, faded(base, 0.15).into())
            .add_stop(0.55, faded(base, 0.55).into())
            .add_stop(1.0, base.into());
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(gradient))),
            ..container::Style::default()
        }
    }

    /// The ground of a cover drawn for a game without a picture we may show (lot G-14e): Star
    /// Citizen's night of space, Minecraft's grass over its earth, and for any other game one of
    /// a few deep grounds chosen by its id, always the same for it. Dark in both themes: the
    /// name drawn on it is cream.
    pub fn generated_cover(id: &str) -> impl Fn(&Theme) -> container::Style + use<> {
        let (top, bottom) = cover_grounds(id);
        move |_| {
            let gradient = Linear::new(Radians(std::f32::consts::PI * 0.85))
                .add_stop(0.0, top.into())
                .add_stop(1.0, bottom.into());
            container::Style {
                background: Some(Background::Gradient(Gradient::Linear(gradient))),
                text_color: Some(GENERATED_INK.into()),
                border: border::rounded(COVER_RADIUS),
                ..container::Style::default()
            }
        }
    }

    /// The veil a new screen comes in under, `alpha` its opacity.
    pub fn veil(opacity: f32) -> impl Fn(&Theme) -> container::Style {
        move |theme| container::Style {
            background: Some(Background::Color(
                faded(palette(theme).game, opacity).into(),
            )),
            ..container::Style::default()
        }
    }

    /// The glow under the focused cover.
    pub fn glow(theme: &Theme) -> float::Style {
        float::Style {
            shadow: Shadow {
                color: faded(palette(theme).accent, 0.55).into(),
                offset: Vector::new(0.0, 8.0),
                blur_radius: GLOW,
            },
            shadow_border_radius: border::radius(COVER_RADIUS),
        }
    }

    /// A line between two rows of a panel.
    pub fn divider(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette(theme).divider.into())),
            ..container::Style::default()
        }
    }

    /// Over the game while the Quick Access menu is open: dimmed a little.
    pub fn quick_scrim(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(faded(palette(theme).game, 0.45).into())),
            ..container::Style::default()
        }
    }

    /// A key of the on-screen keyboard.
    pub fn key(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            let p = palette(theme);
            let fill = match status {
                button::Status::Pressed => deeper(p.chip_hover),
                button::Status::Hovered => p.chip_hover,
                _ if focused => p.chip_hover,
                _ => p.neutral_soft,
            };
            button::Style {
                background: Some(Background::Color(fill.into())),
                text_color: p.text_primary.into(),
                border: ring(focused, KEY_RADIUS),
                ..button::Style::default()
            }
        }
    }

    /// The field of the on-screen keyboard.
    pub fn field(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.field.into())),
            text_color: Some(p.text_primary.into()),
            border: border::width(1.0).color(p.card_border).rounded(KEY_RADIUS),
            ..container::Style::default()
        }
    }

    /// Its caret.
    pub fn caret(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette(theme).accent.into())),
            ..container::Style::default()
        }
    }

    /// A confirmation held: a salmon frame, ringed when focused.
    pub fn held(focused: bool) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            container::Style {
                background: Some(Background::Color(p.neutral_soft.into())),
                text_color: Some(p.salmon_text.into()),
                border: if focused {
                    border::width(RING).color(p.accent).rounded(PLAY_RADIUS)
                } else {
                    border::rounded(PLAY_RADIUS)
                },
                ..container::Style::default()
            }
        }
    }

    /// What fills it as it is held.
    pub fn hold_fill(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(faded(palette(theme).salmon, 0.35).into())),
            border: border::rounded(PLAY_RADIUS - RING),
            ..container::Style::default()
        }
    }

    /// The ring of the focused cover, drawn over its picture.
    pub fn cover_ring(theme: &Theme) -> container::Style {
        container::Style {
            border: border::width(RING)
                .color(palette(theme).accent)
                .rounded(COVER_RADIUS),
            ..container::Style::default()
        }
    }

    /// A placeholder while the library loads, `alpha` the breath's opacity.
    pub fn skeleton(opacity: f32, radius: f32) -> impl Fn(&Theme) -> container::Style {
        move |theme| container::Style {
            background: Some(Background::Color(
                faded(palette(theme).text_primary, opacity).into(),
            )),
            border: border::rounded(radius),
            ..container::Style::default()
        }
    }

    /// A row of the downloads, ringed when focused.
    pub fn row(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            let p = palette(theme);
            let fill = match status {
                button::Status::Pressed => deeper(p.chip_hover),
                button::Status::Hovered => p.chip_hover,
                _ => p.neutral_soft,
            };
            button::Style {
                background: Some(Background::Color(fill.into())),
                text_color: p.text_primary.into(),
                border: ring(focused, PANEL_RADIUS),
                ..button::Style::default()
            }
        }
    }

    /// A row of a panel (lot J-36), ringed when focused.
    pub fn panel_row(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| button::Style {
            border: ring(focused, PANEL_ROW_RADIUS),
            ..row(false)(theme, status)
        }
    }

    /// A card of a panel that is not chosen: the game running in « Accès rapide » (lot J-46).
    pub fn panel_card(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette(theme).neutral_soft.into())),
            border: border::rounded(PANEL_ROW_RADIUS),
            ..container::Style::default()
        }
    }

    /// The disc of an account's initial.
    pub fn avatar(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette(theme).blue_dark.into())),
            text_color: Some(palette(theme).cream.into()),
            border: border::rounded(AVATAR / 2.0),
            ..container::Style::default()
        }
    }

    /// A pill: « Par défaut » beside a library of the onboarding.
    pub fn pill(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.accent_soft.into())),
            text_color: Some(p.accent_text.into()),
            border: border::rounded(PILL_RADIUS),
            ..container::Style::default()
        }
    }

    /// Its dot.
    pub fn dot(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette(theme).accent.into())),
            border: border::rounded(DOT / 2.0),
            ..container::Style::default()
        }
    }

    /// The « Reprendre » panel, under its picture.
    pub fn hero(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.desktop_discs[1].into())),
            border: border::rounded(PANEL_RADIUS),
            ..container::Style::default()
        }
    }

    /// The sheets and the cards.
    pub fn panel(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.terminal_block.into())),
            text_color: Some(p.text_primary.into()),
            border: border::width(1.0)
                .color(p.card_border)
                .rounded(PANEL_RADIUS),
            ..container::Style::default()
        }
    }

    /// A toast (lot J-40): the panel's colour, lifted by a shadow.
    pub fn toast(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            shadow: Shadow {
                color: p.shadow_base.into(),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 32.0,
            },
            border: border::width(1.0)
                .color(p.card_border)
                .rounded(TOAST_RADIUS),
            ..panel(theme)
        }
    }

    /// A sheet over the page: the panel with a shadow.
    pub fn sheet(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            shadow: Shadow {
                color: p.shadow_base.into(),
                offset: Vector::new(0.0, 28.0),
                blur_radius: 70.0,
            },
            border: border::width(1.0)
                .color(p.card_border)
                .rounded(SHEET_RADIUS),
            ..panel(theme)
        }
    }

    /// The scrim behind a sheet.
    pub fn scrim(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.scrim.into())),
            ..container::Style::default()
        }
    }

    /// A chip on a picture.
    pub fn chip(theme: &Theme) -> container::Style {
        let p = palette(theme);
        let light = p.game.luminance() > 0.5;
        container::Style {
            background: Some(Background::Color(
                if light { CHIP_LIGHT } else { CHIP_DARK }.into(),
            )),
            border: border::width(1.0).color(p.card_border).rounded(CHIP_RADIUS),
            ..container::Style::default()
        }
    }

    /// The big green « Jouer »; ringed in cream when focused, the green being taken.
    pub fn play(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            let p = palette(theme);
            let fill = match status {
                button::Status::Hovered => p.accent_hover,
                button::Status::Pressed => p.accent_pressed,
                button::Status::Disabled => p.disabled,
                button::Status::Active => p.accent,
            };
            button::Style {
                background: Some(Background::Color(fill.into())),
                text_color: p.text_on_accent.into(),
                // On a light page the cream would not show: the text's color rings it there.
                border: if focused {
                    let ring = if p.game.luminance() > 0.5 {
                        p.text_primary
                    } else {
                        p.cream
                    };
                    border::width(RING).color(ring).rounded(PLAY_RADIUS)
                } else {
                    border::rounded(PLAY_RADIUS)
                },
                ..button::Style::default()
            }
        }
    }

    /// A dark button on a picture or a panel (« Options », the actions of a page).
    pub fn action(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            let p = palette(theme);
            let fill = match status {
                button::Status::Pressed => deeper(p.chip_hover),
                button::Status::Hovered => p.chip_hover,
                _ => p.neutral_soft,
            };
            button::Style {
                background: Some(Background::Color(fill.into())),
                text_color: if status == button::Status::Disabled {
                    p.text_tertiary
                } else {
                    p.text_primary
                }
                .into(),
                border: ring(focused, PLAY_RADIUS),
                ..button::Style::default()
            }
        }
    }

    /// A destructive action (« Désinstaller »), salmon.
    pub fn danger(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            let base = action(focused)(theme, status);
            button::Style {
                text_color: palette(theme).salmon_text.into(),
                ..base
            }
        }
    }

    /// A cover, ringed when focused; its color shows until its picture is decoded.
    pub fn cover(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, _status| button::Style {
            background: Some(Background::Color(palette(theme).desktop_discs[1].into())),
            text_color: palette(theme).text_primary.into(),
            border: ring(focused, COVER_RADIUS),
            ..button::Style::default()
        }
    }

    /// A choice of a list in a sheet (a library, a Proton version).
    pub fn choice(chosen: bool, focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            let p = palette(theme);
            let fill = if status == button::Status::Pressed {
                Some(if chosen {
                    crate::theme::menu_pressed(p)
                } else {
                    p.pressed
                })
            } else if chosen {
                Some(p.selected_row)
            } else if matches!(status, button::Status::Hovered) || focused {
                Some(p.hover)
            } else {
                None
            };
            button::Style {
                background: fill.map(|c| Background::Color(c.into())),
                text_color: p.text_primary.into(),
                border: ring(focused, 12.0),
                ..button::Style::default()
            }
        }
    }

    /// Sherlock's bubble, cream as everything that comes from him.
    pub fn sherlock(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.cream.into())),
            text_color: Some(p.text_on_cream.into()),
            border: border::rounded(14.0),
            ..container::Style::default()
        }
    }

    /// A step of the onboarding in its line: done (the accent), the current one (cream, as a
    /// chosen tab), or to come.
    pub fn step_mark(done: bool, current: bool) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            let (fill, words) = if current {
                (p.cream, p.text_on_cream)
            } else if done {
                (p.accent, p.text_on_accent)
            } else {
                (p.neutral_soft, p.text_secondary)
            };
            container::Style {
                background: Some(Background::Color(fill.into())),
                text_color: Some(words.into()),
                border: if current {
                    border::width(2.0).color(p.accent).rounded(STEP_MARK / 2.0)
                } else {
                    border::rounded(STEP_MARK / 2.0)
                },
                ..container::Style::default()
            }
        }
    }

    /// The line between two steps, the accent once passed.
    pub fn step_line(done: bool) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            container::Style {
                background: Some(Background::Color(
                    if done { p.accent } else { p.divider }.into(),
                )),
                ..container::Style::default()
            }
        }
    }

    /// A service's card: the panel, its border the accent while « Connecté » glows (`glow`
    /// from 1 down to 0).
    pub fn service(glow: f32) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            let base = panel(theme);
            if glow <= 0.0 {
                return base;
            }
            container::Style {
                border: border::width(1.0 + RING * glow)
                    .color(faded(p.accent, glow.max(0.35)))
                    .rounded(PANEL_RADIUS),
                shadow: Shadow {
                    color: faded(p.accent, 0.45 * glow).into(),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: GLOW * glow,
                },
                ..base
            }
        }
    }

    /// A service's icon, on a soft square.
    pub fn service_badge(theme: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette(theme).neutral_soft.into())),
            border: border::rounded(14.0),
            ..container::Style::default()
        }
    }

    /// The dot of a service's state: `fine` the accent, the amber otherwise.
    pub fn presence(fine: bool) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            container::Style {
                background: Some(Background::Color(
                    if fine { p.accent } else { p.amber }.into(),
                )),
                border: border::rounded(DOT / 2.0),
                ..container::Style::default()
            }
        }
    }

    /// The place left for a service's own sign-in window, which the compositor centers over it.
    pub fn slot(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.terminal_block.into())),
            text_color: Some(p.text_secondary.into()),
            border: border::width(1.5)
                .color(p.card_border)
                .rounded(SHEET_RADIUS),
            shadow: Shadow {
                color: faded(p.shadow_base, 0.5 * p.shadow_base.a).into(),
                offset: Vector::new(0.0, 16.0),
                blur_radius: 48.0,
            },
            ..container::Style::default()
        }
    }

    /// A button of « Ta manette »: lit in the accent once tried.
    pub fn tried(lit: bool) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            container::Style {
                background: Some(Background::Color(
                    if lit { p.accent } else { p.neutral_soft }.into(),
                )),
                text_color: Some(
                    if lit {
                        p.text_on_accent
                    } else {
                        p.text_primary
                    }
                    .into(),
                ),
                border: border::rounded(TRY_GLYPH / 2.0),
                ..container::Style::default()
            }
        }
    }

    /// A disc behind the onboarding, of the desktop's colors.
    pub fn disc(which: usize, size: f32) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            let color = p.desktop_discs[which % p.desktop_discs.len()];
            container::Style {
                background: Some(Background::Color(faded(color, 0.45).into())),
                border: border::rounded(size / 2.0),
                ..container::Style::default()
            }
        }
    }

    /// A controller button's letter in the hints.
    pub fn glyph(theme: &Theme) -> container::Style {
        mark(false, false, 1.0)(theme)
    }

    /// A mark of the hint bar (lot J-35): a controller's button (a disc) or a key cap (a
    /// rounded square), cream for the main hint, at `opacity` while the marks cross-fade.
    pub fn mark(main: bool, key: bool, opacity: f32) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            let (fill, ink) = if main {
                (p.cream, p.text_on_cream)
            } else {
                (p.neutral_soft, p.text_primary)
            };
            container::Style {
                background: Some(Background::Color(faded(fill, fill.a * opacity).into())),
                text_color: Some(faded(ink, ink.a * opacity).into()),
                border: border::rounded(if key {
                    KEY_CAP_RADIUS
                } else {
                    BUTTON_GLYPH / 2.0
                }),
                ..container::Style::default()
            }
        }
    }

    /// The bar under a cover that downloads (lot J-39): green, grey while paused.
    pub fn cover_bar(paused: bool) -> impl Fn(&Theme) -> container::Style {
        move |theme| {
            let p = palette(theme);
            container::Style {
                background: Some(Background::Color(
                    if paused { p.text_tertiary } else { p.accent }.into(),
                )),
                border: border::rounded(PROGRESS_HEIGHT / 2.0),
                ..container::Style::default()
            }
        }
    }

    /// « Utilisée » beside a controller's name (lot J-52): green on a soft green.
    pub fn tag(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.accent_soft.into())),
            text_color: Some(p.accent_text.into()),
            border: border::rounded(CHIP_RADIUS),
            ..container::Style::default()
        }
    }

    /// The ink of a mark's shape, as `mark` colors its letters.
    pub fn mark_ink(main: bool, opacity: f32) -> Color {
        let p = color::palette();
        let ink = if main {
            p.text_on_cream
        } else {
            p.text_primary
        };
        faded(ink, ink.a * opacity)
    }
}

#[cfg(feature = "iced")]
pub use style::*;

pub mod text {
    use super::Tr;

    // The hint bar of lot J-35: its words, and the key caps of the keyboard and the pointer.
    pub const HINT_OPEN: Tr = Tr("games-hint-open");
    pub const HINT_MENU: Tr = Tr("games-hint-menu");
    pub const HINT_PAGE: Tr = Tr("games-hint-page");
    pub const HINT_TYPE: Tr = Tr("games-hint-type");
    pub const HINT_RESULTS: Tr = Tr("games-hint-results");
    pub const CAP_ENTER: Tr = Tr("games-cap-enter");
    pub const CAP_ESCAPE: Tr = Tr("games-cap-escape");
    pub const CAP_OPTIONS: Tr = Tr("games-cap-options");
    pub const CAP_SEARCH: Tr = Tr("games-cap-search");
    pub const CAP_MENU: Tr = Tr("games-cap-menu");
    pub const CAP_VIEW: Tr = Tr("games-cap-view");
    pub const CAP_TAB: Tr = Tr("games-cap-tab");
    pub const CAP_PAGES: Tr = Tr("games-cap-pages");
    pub const CAP_PREVIOUS_TAB: Tr = Tr("games-cap-previous-tab");
    // The shell of lot J-37: B's way back to the top, the header's network.
    pub const HINT_TOP: Tr = Tr("games-hint-top");
    pub const OFFLINE: Tr = Tr("games-offline");

    pub const TITLE: Tr = Tr("games-title");
    pub const HOME: Tr = Tr("games-home");
    pub const INSTALLED_SHELF: Tr = Tr("games-installed-shelf");
    pub const OWNED_SHELF: Tr = Tr("games-owned-shelf");
    pub const PLAYTIME: Tr = Tr("games-playtime");
    pub const LAST_SESSION: Tr = Tr("games-last-session");
    pub const SIZE: Tr = Tr("games-size");
    pub const TODAY: Tr = Tr("games-today");
    pub const YESTERDAY: Tr = Tr("games-yesterday");
    pub const FAVORITES: Tr = Tr("games-favorites");
    pub const FAVORITE_ADD: Tr = Tr("games-favorite-add");
    pub const FAVORITE_REMOVE: Tr = Tr("games-favorite-remove");
    pub const CONTROLLERS: Tr = Tr("games-controllers");
    pub const NO_CONTROLLER: Tr = Tr("games-no-controller");
    pub const RUMBLE_TEST: Tr = Tr("games-rumble-test");
    pub const KIND_XBOX: Tr = Tr("games-kind-xbox");
    pub const KIND_PLAYSTATION: Tr = Tr("games-kind-playstation");
    pub const KIND_NINTENDO: Tr = Tr("games-kind-nintendo");
    pub const SEARCH: Tr = Tr("games-search");
    pub const SEARCH_EMPTY: Tr = Tr("games-search-empty");
    pub const KEY_SPACE: Tr = Tr("games-key-space");
    pub const KEY_DONE: Tr = Tr("games-key-done");
    pub const HINT_ERASE: Tr = Tr("games-hint-erase");
    pub const HINT_DONE: Tr = Tr("games-hint-done");
    pub const HINT_CLOSE: Tr = Tr("games-hint-close");
    pub const HINT_HOLD: Tr = Tr("games-hint-hold");
    pub const HOLD_UNINSTALL: Tr = Tr("games-hold-uninstall");
    pub const HOLD_PREFIX: Tr = Tr("games-hold-prefix");
    pub const QUICK_TITLE: Tr = Tr("games-quick-title");
    pub const VOLUME: Tr = Tr("games-volume");
    pub const MUTED_SOUND: Tr = Tr("games-muted-sound");
    pub const BRIGHTNESS: Tr = Tr("games-brightness");
    pub const WIFI: Tr = Tr("games-wifi");
    pub const BLUETOOTH: Tr = Tr("games-bluetooth");
    pub const FPS_LIMIT: Tr = Tr("games-fps-limit");
    pub const FPS_NONE: Tr = Tr("games-fps-none");
    pub const POWER: Tr = Tr("games-power");
    pub const POWER_SAVER: Tr = Tr("games-power-saver");
    pub const POWER_BALANCED: Tr = Tr("games-power-balanced");
    pub const POWER_PERFORMANCE: Tr = Tr("games-power-performance");
    pub const SCREENSHOT: Tr = Tr("games-screenshot");
    pub const DISCORD: Tr = Tr("games-discord");
    pub const DISCORD_INSTALL: Tr = Tr("games-discord-install");
    pub const DISCORD_INSTALLING: Tr = Tr("games-discord-installing");
    pub const DISCORD_HIDE: Tr = Tr("games-discord-hide");
    pub const DISCORD_OVER: Tr = Tr("games-discord-over");
    pub const DISCORD_POINTER: Tr = Tr("games-discord-pointer");
    pub const BACK_TO_DESKTOP: Tr = Tr("games-back-to-desktop");
    pub const QUIT_GAME: Tr = Tr("games-quit-game");
    pub const QUITTING: Tr = Tr("games-quitting");
    pub const JOINING: Tr = Tr("games-joining");
    pub const NOT_JOINED: Tr = Tr("games-not-joined");
    pub const NO_FLATPAK: Tr = Tr("games-no-flatpak");
    pub const PASSWORD_FOR: Tr = Tr("games-password-for");
    pub const ASK_SHERLOCK: Tr = Tr("games-ask-sherlock");
    pub const STEP_LOG: Tr = Tr("games-step-log");
    pub const STEP_TOOL: Tr = Tr("games-step-tool");
    pub const STEP_ANTICHEAT: Tr = Tr("games-step-anticheat");
    pub const STEP_PREFIX: Tr = Tr("games-step-prefix");
    pub const READY_DRIVER: Tr = Tr("games-ready-driver");
    pub const READY_DAMAGED: Tr = Tr("games-ready-damaged");
    pub const PLAY_ANYWAY: Tr = Tr("games-play-anyway");
    /// The game running brought back in front (issue #916).
    pub const BACK_TO_GAME: Tr = Tr("games-back-to-game");
    pub const LAUNCH_CANCEL: Tr = Tr("games-launch-cancel");
    pub const LAUNCH_STARTING: Tr = Tr("games-launch-starting");
    pub const LAUNCH_SLOW: Tr = Tr("games-launch-slow");
    pub const LAUNCHERS: Tr = Tr("games-launchers");
    pub const OPEN_LAUNCHER: Tr = Tr("games-open-launcher");
    /// Heroic's tile of « Lanceurs », with the stores it opens (lot G-11).
    pub const HEROIC_LAUNCHER: Tr = Tr("games-heroic-launcher");
    /// A launcher still to install: its tile installs it first.
    pub const INSTALL_LAUNCHER: Tr = Tr("games-install-launcher");
    pub const INSTALLING_LAUNCHER: Tr = Tr("games-installing-launcher");
    pub const CONTROLLER: Tr = Tr("games-controller");
    pub const CONTROLLER_SEEN: Tr = Tr("games-controller-seen");
    pub const CONTROLLER_NONE: Tr = Tr("games-controller-none");
    pub const FREE_SPACE: Tr = Tr("games-free-space");
    pub const NONE: Tr = Tr("games-none");
    pub const LIBRARY: Tr = Tr("games-library");
    pub const RECENT: Tr = Tr("games-recent");
    pub const DOWNLOADS: Tr = Tr("games-downloads");
    pub const RESUME: Tr = Tr("games-resume");
    pub const PLAY: Tr = Tr("games-play");
    pub const OPTIONS: Tr = Tr("games-options");
    pub const PROTON: Tr = Tr("games-proton");
    pub const NATIVE: Tr = Tr("games-native");
    pub const EMPTY: Tr = Tr("games-empty");
    pub const NO_DOWNLOAD: Tr = Tr("games-no-download");
    pub const NOT_INSTALLED: Tr = Tr("games-not-installed");
    pub const INSTALLED: Tr = Tr("games-installed");
    pub const QUEUED: Tr = Tr("games-queued");
    pub const PAUSED: Tr = Tr("games-paused");
    pub const VALIDATING: Tr = Tr("games-validating");
    pub const UNINSTALLING: Tr = Tr("games-uninstalling");
    pub const DAMAGED: Tr = Tr("games-damaged");
    pub const INSTALL: Tr = Tr("games-install");
    pub const INSTALL_ASKED: Tr = Tr("games-install-asked");
    pub const INSTALL_TITLE: Tr = Tr("games-install-title");
    pub const INSTALL_SIZE: Tr = Tr("games-install-size");
    pub const INSTALL_LINE: Tr = Tr("games-install-line");
    pub const INSTALL_CHOOSE: Tr = Tr("games-install-choose");
    pub const INSTALL_NO_ROOM: Tr = Tr("games-install-no-room");
    pub const INSTALL_IN_STEAM: Tr = Tr("games-install-in-steam");
    pub const INSTALL_STARTING: Tr = Tr("games-install-starting");
    pub const INSTALL_STARTED: Tr = Tr("games-install-started");
    pub const INSTALL_SHOWN: Tr = Tr("games-install-shown");
    pub const INSTALL_NO_ANSWER: Tr = Tr("games-install-no-answer");
    pub const INSTALL_NOT_STARTED: Tr = Tr("games-install-not-started");
    pub const RESUME_STARTING: Tr = Tr("games-resume-starting");
    pub const RESUME_STARTED: Tr = Tr("games-resume-started");
    pub const RESUME_SHOWN: Tr = Tr("games-resume-shown");
    pub const NOT_ENOUGH: Tr = Tr("games-not-enough");
    pub const SIZE_UNKNOWN: Tr = Tr("games-size-unknown");
    pub const CONTINUE: Tr = Tr("games-continue");
    pub const CANCEL: Tr = Tr("games-cancel");
    pub const BACK: Tr = Tr("games-back");
    pub const VERIFY: Tr = Tr("games-verify");
    pub const UNINSTALL: Tr = Tr("games-uninstall");
    pub const UNINSTALL_CONFIRM: Tr = Tr("games-uninstall-confirm");
    pub const PROTON_CHOICE: Tr = Tr("games-proton-choice");
    pub const PROTON_DEFAULT: Tr = Tr("games-proton-default");
    pub const PROTON_LINE: Tr = Tr("games-proton-line");
    pub const PLAYING: Tr = Tr("games-playing");
    pub const STEAM_RESTART: Tr = Tr("games-steam-restart");
    pub const WORKING: Tr = Tr("games-working");
    pub const DONE: Tr = Tr("games-done");
    pub const NO_STEAM: Tr = Tr("games-no-steam");
    pub const NO_STEAM_LINE: Tr = Tr("games-no-steam-line");
    pub const SIGN_IN: Tr = Tr("games-sign-in");
    pub const SIGN_IN_LINE: Tr = Tr("games-sign-in-line");
    pub const SIGN_IN_BUTTON: Tr = Tr("games-sign-in-button");
    pub const LAUNCHER_CRASHED: Tr = Tr("games-launcher-crashed");
    pub const LAUNCHER_STALLED: Tr = Tr("games-launcher-stalled");
    pub const RETRY: Tr = Tr("games-retry");
    pub const DOWNLOAD_STALLED: Tr = Tr("games-download-stalled");
    pub const DOWNLOAD_LAUNCHER_STOPPED: Tr = Tr("games-download-launcher-stopped");
    pub const DOWNLOAD_LAUNCHER_STALLED: Tr = Tr("games-download-launcher-stalled");
    pub const HINT_SELECT: Tr = Tr("games-hint-select");
    pub const HINT_BACK: Tr = Tr("games-hint-back");
    pub const HINT_OPTIONS: Tr = Tr("games-hint-options");
    pub const DOCUMENTS_LINKED: Tr = Tr("games-documents-linked");
    // The onboarding (lots J-34 and J-50).
    pub const LATER: Tr = Tr("games-later");
    pub const NEXT: Tr = Tr("games-next");
    pub const STEP_ACCOUNTS: Tr = Tr("games-onboarding-accounts-step");
    pub const STEP_CONTROLLER: Tr = Tr("games-onboarding-controller-step");
    pub const ACCOUNTS: Tr = Tr("games-accounts");
    pub const ACCOUNTS_LINE: Tr = Tr("games-accounts-line");
    pub const SIGNED_IN: Tr = Tr("games-presence-signed-in");
    pub const SIGNED_OUT: Tr = Tr("games-presence-signed-out");
    pub const ABSENT: Tr = Tr("games-presence-absent");
    pub const INSTALLED_APP: Tr = Tr("games-presence-installed");
    pub const OPEN: Tr = Tr("games-presence-open");
    pub const INSTALLING: Tr = Tr("games-presence-installing");
    pub const SHOW: Tr = Tr("games-show");
    pub const CONNECT_STEAM_LINE: Tr = Tr("games-connect-steam-line");
    pub const CONNECT_DISCORD_LINE: Tr = Tr("games-connect-discord-line");
    pub const CONNECT_DISCORD_SHOWN: Tr = Tr("games-connect-discord-shown");
    pub const CONNECT_DISCORD_HIDDEN: Tr = Tr("games-connect-discord-hidden");
    pub const CONNECT_DISCORD_MISSING: Tr = Tr("games-connect-discord-missing");
    pub const CONNECT_DONE: Tr = Tr("games-connect-done");
    pub const CONNECT_UPDATING_LINE: Tr = Tr("games-connect-updating-line");
    pub const CONNECT_LATE_LINE: Tr = Tr("games-connect-late-line");
    pub const CONNECT_RETRY: Tr = Tr("games-connect-retry");
    pub const CONTROLLER_TITLE: Tr = Tr("games-onboarding-controller");
    pub const CONTROLLER_LINE: Tr = Tr("games-onboarding-controller-line");
    pub const CONTROLLER_MISSING: Tr = Tr("games-onboarding-controller-missing");
    // The account menu of the header's person icon (issue #868).
    pub const ACCOUNT_STEAM_WHERE: Tr = Tr("games-account-steam-where");
    // The « Menu » panel of lot J-36.
    pub const MENU_GAME_MODE: Tr = Tr("games-menu-game-mode");
    pub const MENU_COMPUTER: Tr = Tr("games-menu-computer");
    pub const MENU_STEAM_ACCOUNT: Tr = Tr("games-menu-steam-account");
    pub const MENU_SIGNED_IN: Tr = Tr("games-menu-signed-in");
    pub const MENU_SIGNED_OUT: Tr = Tr("games-menu-signed-out");
    pub const MENU_NO_CONTROLLER: Tr = Tr("games-menu-no-controller");
    pub const MENU_CARD: Tr = Tr("games-menu-card");
    pub const MENU_CARD_AUTO: Tr = Tr("games-menu-card-auto");
    pub const MENU_CARD_AUTO_LINE: Tr = Tr("games-menu-card-auto-line");
    /// Beside an NVIDIA card, only Steam's games go to it (lot G-21, ADR 0068).
    pub const MENU_CARD_AUTO_LINE_STEAM: Tr = Tr("games-menu-card-auto-line-steam");
    pub const MENU_CARD_DEDICATED: Tr = Tr("games-menu-card-dedicated");
    pub const MENU_CARD_INTEGRATED: Tr = Tr("games-menu-card-integrated");
    pub const MENU_CARD_HELP: Tr = Tr("games-menu-card-help");
    pub const MENU_OPEN_STEAM: Tr = Tr("games-menu-open-steam");
    pub const MENU_SWITCH_ACCOUNT: Tr = Tr("games-menu-switch-account");
    pub const MENU_SWITCH_ACCOUNT_LINE: Tr = Tr("games-menu-switch-account-line");
    pub const MENU_SIGN_OUT: Tr = Tr("games-menu-sign-out");
    pub const MENU_SIGN_OUT_LINE: Tr = Tr("games-menu-sign-out-line");
    // « Mettre en veille » and « Éteindre » (lot J-53).
    pub const MENU_SLEEP: Tr = Tr("games-menu-sleep");
    pub const MENU_POWER_OFF: Tr = Tr("games-menu-power-off");
    pub const MENU_POWER_OFF_GAME: Tr = Tr("games-menu-power-off-game");
    pub const MENU_POWER_OFF_DOWNLOADS: Tr = Tr("games-menu-power-off-downloads");
    // The first start in three steps (lot J-50), and « Premiers pas » in « Menu ».
    pub const STEP_BUTTONS: Tr = Tr("games-onboarding-buttons-step");
    pub const FIRST_BUTTONS: Tr = Tr("games-onboarding-buttons");
    pub const FIRST_BUTTONS_LINE: Tr = Tr("games-onboarding-buttons-line");
    pub const FIRST_BUTTONS_CHOOSE: Tr = Tr("games-onboarding-buttons-choose");
    pub const FIRST_BUTTONS_BACK: Tr = Tr("games-onboarding-buttons-back");
    pub const FIRST_BUTTONS_QUICK: Tr = Tr("games-onboarding-buttons-quick");
    pub const CAP_GUIDE: Tr = Tr("games-cap-guide");
    pub const ONBOARDING_DONE: Tr = Tr("games-onboarding-done");
    pub const MENU_FIRST_STEPS: Tr = Tr("games-menu-first-steps");

    // « Bibliothèque » (lot J-39): its filter, its sort, the states under a cover, the search.
    pub const FILTER_ALL: Tr = Tr("games-filter-all");
    pub const FILTER_INSTALLED: Tr = Tr("games-filter-installed");
    pub const FILTER_FAVORITES: Tr = Tr("games-filter-favorites");
    pub const SORT_BY: Tr = Tr("games-sort-by");
    pub const SORT_LAST_PLAYED: Tr = Tr("games-sort-last-played");
    pub const SORT_NAME: Tr = Tr("games-sort-name");
    pub const SORT_SIZE: Tr = Tr("games-sort-size");
    pub const SORT_PLAYTIME: Tr = Tr("games-sort-playtime");
    pub const HINT_SORT: Tr = Tr("games-hint-sort");
    pub const NONE_INSTALLED: Tr = Tr("games-none-installed");
    pub const NO_FAVORITE: Tr = Tr("games-no-favorite");
    pub const CLEAR_SEARCH: Tr = Tr("games-clear-search");
    pub const COVER_RUNNING: Tr = Tr("games-cover-running");
    pub const COVER_NOT_INSTALLED: Tr = Tr("games-cover-not-installed");
    pub const COVER_UPDATE: Tr = Tr("games-cover-update");
    pub const COVER_MISSING: Tr = Tr("games-cover-missing");
    // The home of lot J-38: the hero's states.
    pub const HOME_PLAYING: Tr = Tr("games-home-playing");
    pub const HOME_READY: Tr = Tr("games-home-ready");
    pub const HOME_FIRST_GAME: Tr = Tr("games-home-first-game");
    pub const HOME_OPEN_LIBRARY: Tr = Tr("games-home-open-library");
    pub const HOME_NO_GAME: Tr = Tr("games-home-no-game");
    pub const HOME_NO_GAME_LINE: Tr = Tr("games-home-no-game-line");
    // A game's page (lot J-41): its states, « Sur cet ordinateur ».
    pub const PAGE_DOWNLOADING: Tr = Tr("games-page-downloading");
    pub const PAGE_RUNNING: Tr = Tr("games-page-running");
    pub const PAGE_NOT_INSTALLED: Tr = Tr("games-page-not-installed");
    pub const PAGE_FILES_MISSING: Tr = Tr("games-page-files-missing");
    pub const PAGE_VERIFYING: Tr = Tr("games-page-verifying");
    pub const PAGE_SEE_DOWNLOADS: Tr = Tr("games-page-see-downloads");
    pub const PAGE_FACTS: Tr = Tr("games-page-facts");
    pub const PAGE_SYSTEM: Tr = Tr("games-page-system");
    pub const PAGE_PLACE: Tr = Tr("games-page-place");
    pub const PAGE_INTERNAL: Tr = Tr("games-page-internal");
    pub const PAGE_LAST_LAUNCH: Tr = Tr("games-page-last-launch");
    pub const PAGE_NEVER_LAUNCHED: Tr = Tr("games-page-never-launched");
    // The « Options » panel of a game (lot J-42).
    pub const OPTIONS_LAUNCH: Tr = Tr("games-options-launch");
    pub const OPTIONS_FILES: Tr = Tr("games-options-files");
    pub const OPTIONS_PROTON_STEAM: Tr = Tr("games-options-proton-steam");
    pub const OPTIONS_PROTON_HELP: Tr = Tr("games-options-proton-help");
    pub const OPTIONS_PROTON_RUNNING: Tr = Tr("games-options-proton-running");
    pub const OPTIONS_COUNTER: Tr = Tr("games-options-counter");
    pub const OPTIONS_COUNTER_LINE: Tr = Tr("games-options-counter-line");
    /// The counter or the frame limit changed over a game started without MangoHud (lot Q-321).
    pub const OPTIONS_COUNTER_NEXT: Tr = Tr("games-options-counter-next");
    pub const OPTIONS_SHERLOCK_LINE: Tr = Tr("games-options-sherlock-line");
    pub const OPTIONS_SHERLOCK_NEVER: Tr = Tr("games-options-sherlock-never");
    pub const UNINSTALL_FILES_UNSIZED: Tr = Tr("games-uninstall-files-unsized");
    pub const UNINSTALL_ASKED: Tr = Tr("games-uninstall-asked");
    // An install that failed, and an uninstall that can keep the game's files (lot G-08b).
    pub const UNINSTALL_ALL: Tr = Tr("games-uninstall-all");
    pub const HOLD_UNINSTALL_ALL: Tr = Tr("games-hold-uninstall-all");
    pub const UNINSTALL_ALL_OLD: Tr = Tr("games-uninstall-all-old");
    pub const UNINSTALL_ALL_FILES: Tr = Tr("games-uninstall-all-files");
    pub const UNINSTALL_KEPT_UNSIZED: Tr = Tr("games-uninstall-keep-unsized");
    pub const INSTALL_FAILED: Tr = Tr("games-install-failed");
    pub const FAILED_SPACE: Tr = Tr("games-failed-space");
    pub const FAILED_DOWNLOAD: Tr = Tr("games-failed-download");
    pub const FAILED_CHECKSUM: Tr = Tr("games-failed-checksum");
    pub const FAILED_PREPARE: Tr = Tr("games-failed-prepare");
    pub const FAILED_INSTALLER: Tr = Tr("games-failed-installer");
    pub const FAILED_MISSING: Tr = Tr("games-failed-missing");
    pub const FAILED_BUSY: Tr = Tr("games-failed-busy");
    pub const FAILED_INTERRUPTED: Tr = Tr("games-failed-interrupted");
    pub const FAILED_OTHER: Tr = Tr("games-failed-other");
    // « Accès rapide » on the panel (lot J-46).
    pub const QUICK_PERFORMANCE: Tr = Tr("games-quick-performance");
    pub const QUICK_TOOLS: Tr = Tr("games-quick-tools");
    // « Manettes » of lot J-52.
    pub const NO_CONTROLLER_LINE: Tr = Tr("games-no-controller-line");
    pub const CONTROLLER_USED: Tr = Tr("games-controller-used");
    pub const LINK_USB: Tr = Tr("games-link-usb");
    pub const ON_POWER: Tr = Tr("games-on-power");
    pub const BUTTONS: Tr = Tr("games-buttons");
    pub const BUTTONS_OPTIONS: Tr = Tr("games-buttons-options");
    pub const BUTTONS_SECTIONS: Tr = Tr("games-buttons-sections");
    pub const BUTTONS_QUICK: Tr = Tr("games-buttons-quick");
    // The capture's toast and the message screens of lot J-40.
    pub const CAPTURE_SAVED: Tr = Tr("games-capture-saved");
    pub const CAPTURE_FAILED: Tr = Tr("games-capture-failed");
    pub const SIGN_IN_STEAM: Tr = Tr("games-sign-in-steam");
    // « Revenir au bureau ? » (lot J-48).
    pub const LEAVE_TITLE: Tr = Tr("games-leave-title");
    pub const LEAVE_STAY: Tr = Tr("games-leave-stay");
    pub const LEAVE_DISCORD: Tr = Tr("games-leave-discord");
    pub const HOLD_DESKTOP: Tr = Tr("games-hold-desktop");
    /// The group of the other windows of the game mode, in « Accès rapide » (lot J-47).
    pub const QUICK_WINDOWS: Tr = Tr("games-quick-windows");
    pub const HINT_CLOSE_WINDOW: Tr = Tr("games-hint-close-window");
    /// The notification area in « Accès rapide » (lot G-12b).
    pub const QUICK_TRAY: Tr = Tr("games-quick-tray");
    pub const HINT_TRAY_MENU: Tr = Tr("games-hint-tray-menu");
    // The card of a game, in its « Options » (lot J-43).
    pub const OPTIONS_CARD_AUTO_DEDICATED: Tr = Tr("games-options-card-auto-dedicated");
    pub const OPTIONS_CARD_AUTO_INTEGRATED: Tr = Tr("games-options-card-auto-integrated");
    pub const OPTIONS_CARD_INTEGRATED_LINE: Tr = Tr("games-options-card-integrated-line");
    pub const OPTIONS_CARD_HELP: Tr = Tr("games-options-card-help");
    /// A game the interface starts itself (lot G-14): no launcher to restart.
    pub const OPTIONS_CARD_HELP_OWN: Tr = Tr("games-options-card-help-own");
    /// A game of Heroic, whose settings are written before Heroic starts (lot G-21).
    pub const OPTIONS_CARD_HELP_HEROIC: Tr = Tr("games-options-card-help-heroic");
    // Its Bluetooth pairing, lot J-52b.
    pub const PAIR_OPEN: Tr = Tr("games-pair-open");
    pub const PAIR_LINE: Tr = Tr("games-pair-line");
    pub const PAIR_SEARCHING: Tr = Tr("games-pair-searching");
    pub const PAIR_HINT: Tr = Tr("games-pair-hint");
    pub const PAIR_PAIRING: Tr = Tr("games-pair-pairing");
    pub const PAIR_CODE_LINE: Tr = Tr("games-pair-code-line");
    pub const PAIR_CONFIRM: Tr = Tr("games-pair-confirm");
    pub const PAIR_FAILED: Tr = Tr("games-pair-failed");
    // Why, when it is known (lot Q-284).
    pub const PAIR_REJECTED: Tr = Tr("games-pair-rejected");
    pub const PAIR_BUSY: Tr = Tr("games-pair-busy");
    pub const PAIR_SERVICE_DOWN: Tr = Tr("games-pair-service-down");
    pub const PAIR_SEARCH_FAILED: Tr = Tr("games-pair-search-failed");
    pub const PAIRED: Tr = Tr("games-paired");
    // « Téléchargements » of lot J-45.
    pub const NO_DOWNLOAD_LINE: Tr = Tr("games-no-download-line");
    pub const DOWNLOADS_RUNNING: Tr = Tr("games-downloads-running");
    pub const DOWNLOADS_NEXT: Tr = Tr("games-downloads-next");
    pub const DOWNLOADS_DONE: Tr = Tr("games-downloads-done");
    pub const HOLD_CANCEL: Tr = Tr("games-hold-cancel");
    // Discord's states (lot J-49).
    pub const DISCORD_ABSENT: Tr = Tr("games-discord-absent");
    pub const DISCORD_NO_FLATPAK: Tr = Tr("games-discord-no-flatpak");
    pub const DISCORD_CLOSE: Tr = Tr("games-discord-close");
    // The game mode's companions (ADR 0066).
    pub const COMPANION_HIDDEN: Tr = Tr("games-companion-hidden");
    pub const COMPANION_BACKGROUND: Tr = Tr("games-companion-background");
    // « Ajouter un jeu » of lot G-10, a page of « Menu », and « Retirer de la bibliothèque ».
    pub const MENU_ADD: Tr = Tr("games-menu-add");
    pub const MENU_ADD_LINE: Tr = Tr("games-menu-add-line");
    pub const ADD_PROGRAM: Tr = Tr("games-add-program");
    pub const ADD_NAME: Tr = Tr("games-add-name");
    pub const ADD_COVER: Tr = Tr("games-add-cover");
    pub const ADD_NONE: Tr = Tr("games-add-none");
    pub const ADD_NO_COVER: Tr = Tr("games-add-no-cover");
    pub const ADD_CONFIRM: Tr = Tr("games-add-confirm");
    pub const ADD_HELP: Tr = Tr("games-add-help");
    pub const ADD_CHOOSE_PROGRAM: Tr = Tr("games-add-choose-program");
    pub const ADD_CHOOSE_COVER: Tr = Tr("games-add-choose-cover");
    pub const ADD_PROGRAMS: Tr = Tr("games-add-programs");
    pub const ADD_IMAGES: Tr = Tr("games-add-images");
    pub const OPTIONS_REMOVE: Tr = Tr("games-options-remove");
    pub const REMOVED: Tr = Tr("games-removed");
}

/// The margin around the interface laid out `width` wide (lot G-13): `MARGIN` up to
/// `MARGIN_FROM` (1280 by 720, a Steam Deck), `MARGIN_WIDE` from `MARGIN_UP_TO` (1920 by 1080
/// laid out at 1600), in between on a straight line.
pub fn margin(width: f32) -> f32 {
    let t = ((width - MARGIN_FROM) / (MARGIN_UP_TO - MARGIN_FROM)).clamp(0.0, 1.0);
    (MARGIN + (MARGIN_WIDE - MARGIN) * t).round()
}

/// The room above a line of the home's tiles for its focused tile to grow by `FOCUS_SCALE`,
/// whole (lot G-13).
pub fn tile_lift() -> f32 {
    ((FOCUS_SCALE - 1.0) / 2.0 * TILE.1).ceil()
}

/// The height of the home's hero on a page `height` high: one shelf shows whole under it at
/// 1280 by 720, the second one peeks at 1920 by 1080.
pub fn hero_height(height: f32) -> f32 {
    (height * HERO_SHARE).round().clamp(HERO_MIN, HERO_MAX)
}

/// « 12,4 Go » (French), « 12.4 GB » (English).
pub fn bytes(value: u64) -> String {
    let gb = value as f64 / 1e9;
    if gb >= 1.0 {
        crate::t!(
            "games-gigabytes",
            value = format!("{gb:.1}").replace('.', decimal())
        )
    } else {
        let mb = (value as f64 / 1e6).max(0.1);
        crate::t!("games-megabytes", value = format!("{mb:.0}"))
    }
}

fn decimal() -> &'static str {
    match crate::i18n::language() {
        crate::i18n::Language::French => ",",
        crate::i18n::Language::English => ".",
    }
}

/// « Installation… 40 % »: a launcher being installed (lot G-11).
pub fn installing_launcher(percent: u8) -> String {
    crate::t!("games-installing-launcher-percent", percent = percent)
}

/// « 2 h 05 », « 12 min », « 40 s »: the time left of a download.
pub fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => crate::t!("games-seconds", value = seconds),
        60..3600 => crate::t!("games-minutes", value = seconds / 60),
        _ => crate::t!(
            "games-hours",
            hours = seconds / 3600,
            minutes = format!("{:02}", (seconds % 3600) / 60)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lot G-14e: a generated cover's ground is the same for a game every time, Star Citizen's
    /// and Minecraft's their own, and the name reads on every ground.
    #[test]
    fn generated_covers_keep_their_ground_and_their_name_reads() {
        assert_eq!(
            cover_grounds("lutris:celeste"),
            cover_grounds("lutris:celeste")
        );
        assert_ne!(
            cover_grounds("rsi:star-citizen"),
            cover_grounds("lutris:celeste")
        );
        assert_eq!(cover_grounds("prism:a"), cover_grounds("prism:b"));
        let luminance = |c: Color| {
            let lin = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
        };
        let ink = luminance(GENERATED_INK);
        for id in [
            "rsi:star-citizen",
            "prism:x",
            "a",
            "b",
            "c",
            "d",
            "e",
            "f",
            "g",
            "h",
        ] {
            let (top, bottom) = cover_grounds(id);
            for ground in [top, bottom] {
                let contrast = (ink + 0.05) / (luminance(ground) + 0.05);
                assert!(contrast >= 4.5, "{id}: {contrast}");
            }
        }
    }

    #[test]
    fn every_family_marks_its_buttons() {
        assert_eq!(face(Family::Xbox, Button::South), Face::Letters("A"));
        assert_eq!(face(Family::PlayStation, Button::South), Face::Cross);
        assert_eq!(face(Family::PlayStation, Button::East), Face::Circle);
        assert_eq!(face(Family::Nintendo, Button::South), Face::Letters("B"));
        assert_eq!(face(Family::Nintendo, Button::East), Face::Letters("A"));
        assert_eq!(face(Family::Xbox, Button::Start), Face::Lines);
        assert_eq!(face(Family::Xbox, Button::View), Face::Windows);
        assert_eq!(
            face(Family::Nintendo, Button::Triggers),
            Face::Letters("ZL ZR")
        );
        for shape in [
            Face::Cross,
            Face::Circle,
            Face::Square,
            Face::Triangle,
            Face::Lines,
            Face::Windows,
        ] {
            assert!(shape_svg(shape).is_some_and(|s| s.starts_with("<svg")));
        }
        assert!(shape_svg(Face::Letters("A")).is_none());
    }

    #[test]
    fn the_margin_grows_from_the_deck_to_the_television() {
        assert_eq!(
            margin(1280.0),
            MARGIN,
            "1280 by 720 and the Steam Deck keep theirs"
        );
        assert_eq!(margin(1152.0), MARGIN);
        assert_eq!(margin(1440.0), 56.0);
        assert_eq!(
            margin(1600.0),
            MARGIN_WIDE,
            "1920 by 1080, laid out at 1600"
        );
        assert_eq!(margin(1920.0), MARGIN_WIDE);
    }

    #[test]
    fn the_focus_springs_a_little_past_its_growth_and_settles() {
        let ratio = FOCUS_SPRING.damping_ratio();
        assert!(ratio > 0.7 && ratio < 1.0, "a slight overshoot: {ratio}");
        let grow = crate::motion::Animation::new(
            FOCUS_SPRING,
            1.0,
            f64::from(FOCUS_SCALE),
            Duration::ZERO,
        );
        let peak = (0..60)
            .map(|ms| grow.value(Duration::from_millis(ms * 5)))
            .fold(0.0, f64::max);
        assert!(peak > f64::from(FOCUS_SCALE) && peak < f64::from(FOCUS_SCALE) + 0.005);
        assert!(grow.is_done(Duration::from_millis(400), crate::motion::SCALE_PRECISION));
    }

    #[test]
    fn every_button_has_its_key() {
        crate::i18n::set_thread_language(Some(crate::i18n::Language::French));
        use Button::*;
        let caps: Vec<&str> = [
            South, East, West, North, Start, View, Shoulders, Triggers, Previous, Next,
        ]
        .map(|b| key_cap(b).get())
        .to_vec();
        assert_eq!(
            caps,
            [
                "Entrée",
                "Échap",
                "F2",
                "Ctrl F",
                "F10",
                "F3",
                "Tab",
                "Pg préc Pg suiv",
                "Maj Tab",
                "Tab"
            ]
        );
        crate::i18n::set_thread_language(None);
    }

    #[test]
    fn says_sizes_and_times() {
        crate::i18n::set_thread_language(Some(crate::i18n::Language::French));
        assert_eq!(bytes(12_400_000_000), "12,4 Go");
        assert_eq!(bytes(350_000_000), "350 Mo");
        assert_eq!(duration(40), "40 s");
        assert_eq!(duration(720), "12 min");
        assert_eq!(duration(7500), "2 h 05");
        crate::i18n::set_thread_language(Some(crate::i18n::Language::English));
        assert_eq!(bytes(12_400_000_000), "12.4 GB");
        crate::i18n::set_thread_language(None);
    }

    /// Lot UX-32d: a press of the game mode changes the fill, a step past the hover, in both
    /// themes, for every button the interface draws; a chosen choice says it too.
    #[cfg(feature = "iced")]
    #[test]
    fn a_press_of_the_game_mode_changes_the_fill() {
        use iced::Background;
        use iced::widget::button::{Status, Style};
        type Of = Box<dyn Fn(&iced::Theme, Status) -> Style>;
        let styles: Vec<(&str, Of)> = vec![
            ("action", Box::new(action(false))),
            ("danger", Box::new(danger(false))),
            ("row", Box::new(row(false))),
            ("panel_row", Box::new(panel_row(false))),
            ("key", Box::new(key(false))),
            ("back", Box::new(back(false))),
            ("tab", Box::new(tab(false, false))),
            ("choice", Box::new(choice(false, false))),
            ("chosen choice", Box::new(choice(true, false))),
            ("play", Box::new(play(false))),
        ];
        let mut same = Vec::new();
        for which in [crate::color::Theme::Dark, crate::color::Theme::Light] {
            let theme = crate::theme::theme_for(which);
            let p = crate::theme::palette(&theme);
            let fill = |style: &Of, status| match style(&theme, status).background {
                Some(Background::Color(c)) => {
                    let byte = |v: f32| (v * 255.0).round() as u8;
                    Color::rgba(byte(c.r), byte(c.g), byte(c.b), c.a).over(p.game)
                }
                _ => p.game,
            };
            for (name, style) in &styles {
                let hover = fill(style, Status::Hovered);
                let pressed = fill(style, Status::Pressed);
                if hover.contrast(pressed) < 1.04 {
                    same.push(format!("{which:?} {name}: {hover:?} and {pressed:?}"));
                }
            }
        }
        assert!(same.is_empty(), "{}", same.join("\n"));
    }
}
