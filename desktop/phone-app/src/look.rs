//! The sizes and styles of « Téléphone », on the kit's tokens: the Lab's window and column, the
//! bubbles of a conversation, the keys of the keypad.

use iced::widget::container;
use iced::{Border, Theme, border};
use sherlock_ui::color::Color;
use sherlock_ui::{metrics, theme};

/// Default size of the window.
pub const WINDOW: (f32, f32) = (1080.0, 720.0);
/// The sections' column: its width and padding (vertical, horizontal).
pub const SIDEBAR_WIDTH: f32 = metrics::SIDEBAR_WIDTH + metrics::GAP_ICON;
pub const SIDEBAR_PADDING: (f32, f32) = (16.0, 10.0);
/// The phone's card at the head of the column, and the dot of its state.
pub const PHONE_CARD_PADDING: f32 = metrics::GAP_INLINE;
pub const PHONE_GLYPH: f32 = 34.0;
pub const DOT: f32 = 8.0;
/// The list of conversations: its width, a row's height, the avatar of a person.
pub const LIST_WIDTH: f32 = 320.0;
pub const ROW_HEIGHT: f32 = 62.0;
pub const AVATAR: f32 = 38.0;
pub const AVATAR_LARGE: f32 = 88.0;
/// « Contacts »: the list's width, a row's height and its avatar, a section letter's height,
/// the index of the letters (its width, its tallest), the card's widest.
pub const CONTACT_LIST_WIDTH: f32 = 340.0;
pub const CONTACT_ROW: f32 = 52.0;
pub const CONTACT_AVATAR: f32 = 34.0;
pub const LETTER_HEIGHT: f32 = 28.0;
pub const INDEX_WIDTH: f32 = 18.0;
pub const INDEX_MAX_HEIGHT: f32 = 27.0 * 18.0;
pub const CONTACT_CARD_WIDTH: f32 = 520.0;
/// A page's padding (vertical, horizontal), and the gap under its head.
pub const PAGE_PADDING: (f32, f32) = (18.0, 20.0);
pub const PAGE_GAP: f32 = metrics::GAP_SECTION;
/// A bubble: its widest, its padding, its radius, the gap between two.
pub const BUBBLE_MAX_WIDTH: f32 = 440.0;
pub const BUBBLE_PADDING: (f32, f32) = (8.0, 12.0);
pub const BUBBLE_RADIUS: f32 = metrics::WINDOW_RADIUS;
pub const BUBBLE_GAP: f32 = metrics::STATUS_ICON_GAP;
/// The side of an MMS's picture in its bubble.
pub const THUMBNAIL: f32 = 160.0;
/// A moment written over the messages after this long without one, in seconds.
pub const STAMP_AFTER: i64 = 15 * 60;
/// A key of the keypad, and the keypad's gap.
pub const KEY: (f32, f32) = (76.0, 52.0);
pub const KEY_GAP: f32 = metrics::GAP_ICON;
pub fn key_size() -> f32 {
    sherlock_ui::typography::scaled(22.0)
}
/// The round buttons of a call (« Muet », « Clavier »…).
pub const CALL_BUTTON: f32 = 56.0;
/// The column of the call and of the keypad.
pub const CALL_WIDTH: f32 = 360.0;
/// The widest an empty state's lines grow.
pub const EMPTY_WIDTH: f32 = 460.0;
pub const EMPTY_GLYPH: f32 = 40.0;

fn palette(theme: &Theme) -> &'static sherlock_ui::color::Palette {
    theme::palette(theme)
}

fn filled(fill: Color, text: Color, radius: f32) -> container::Style {
    container::Style {
        text_color: Some(text.into()),
        background: Some(iced::Color::from(fill).into()),
        border: border::rounded(radius),
        ..container::Style::default()
    }
}

/// A message received: the card's fill.
pub fn bubble_in(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        border: Border {
            color: p.card_border.into(),
            width: metrics::BORDER_WIDTH,
            radius: BUBBLE_RADIUS.into(),
        },
        ..filled(p.card, p.text_primary, BUBBLE_RADIUS)
    }
}

/// A message sent: the accent, as the primary button.
pub fn bubble_out(theme: &Theme) -> container::Style {
    let p = palette(theme);
    filled(p.accent, p.text_on_accent, BUBBLE_RADIUS)
}

/// A message that did not leave: the accent dimmed under the salmon's border.
pub fn bubble_failed(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        border: Border {
            color: p.salmon.into(),
            width: metrics::BORDER_WIDTH,
            radius: BUBBLE_RADIUS.into(),
        },
        ..filled(p.neutral_soft, p.text_primary, BUBBLE_RADIUS)
    }
}

/// The dot of the phone's state.
pub fn dot(tint: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| filled(tint, tint, DOT / 2.0)
}

/// The count of unread messages: the accent, round.
pub fn unread(theme: &Theme) -> container::Style {
    let p = palette(theme);
    filled(p.accent, p.text_on_accent, 9.0)
}

/// The phone's card at the head of the column.
pub fn phone_card(theme: &Theme) -> container::Style {
    let p = palette(theme);
    filled(p.card, p.text_primary, metrics::CARD_RADIUS)
}

/// The phone's glyph in its tile, and the application's badge in the title bar.
pub fn phone_tile(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let p = palette(theme);
        filled(p.accent_soft, p.accent_text, radius)
    }
}

/// The strip of a call over the other sections.
pub fn call_strip(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        border: Border {
            color: p.accent_border.into(),
            width: metrics::BORDER_WIDTH,
            radius: metrics::CARD_RADIUS.into(),
        },
        ..filled(p.accent_soft, p.text_primary, metrics::CARD_RADIUS)
    }
}

/// A line of iOS' limits, or of the phone away: the inset's fill.
pub fn note(theme: &Theme) -> container::Style {
    let p = palette(theme);
    filled(p.inset, p.text_secondary, metrics::BREADCRUMB_RADIUS)
}

/// The divider between two panes.
pub fn divider(theme: &Theme) -> container::Style {
    let p = palette(theme);
    filled(p.divider, p.divider, 0.0)
}

/// A conversation of the list, the open one veiled.
pub fn row(
    selected: bool,
) -> impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |theme, status| {
        let p = palette(theme);
        let fill = match status {
            _ if selected => Some(p.selected_row),
            iced::widget::button::Status::Hovered => Some(p.hover),
            iced::widget::button::Status::Pressed => Some(p.pressed),
            _ => None,
        };
        iced::widget::button::Style {
            background: fill.map(|f| iced::Color::from(f).into()),
            text_color: p.text_primary.into(),
            border: border::rounded(metrics::LIST_ROW_RADIUS),
            ..iced::widget::button::Style::default()
        }
    }
}

/// A key of the keypad: the secondary button's look, rounder.
pub fn key(theme: &Theme, status: iced::widget::button::Status) -> iced::widget::button::Style {
    let p = palette(theme);
    let fill = match status {
        iced::widget::button::Status::Hovered => p.hover,
        iced::widget::button::Status::Pressed => p.pressed,
        _ => p.chip,
    };
    iced::widget::button::Style {
        background: Some(iced::Color::from(fill).into()),
        text_color: p.text_primary.into(),
        border: border::rounded(KEY.1 / 2.0),
        ..iced::widget::button::Style::default()
    }
}

/// A round button of a call, lit while what it does is on (« Muet »).
pub fn call_button(
    on: bool,
) -> impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |theme, status| {
        let p = palette(theme);
        let fill = match (on, status) {
            (true, iced::widget::button::Status::Hovered) => p.text_secondary,
            (true, _) => p.text_primary,
            (false, iced::widget::button::Status::Hovered) => p.hover,
            (false, iced::widget::button::Status::Pressed) => p.pressed,
            (false, _) => p.chip,
        };
        iced::widget::button::Style {
            background: Some(iced::Color::from(fill).into()),
            text_color: if on { p.window } else { p.text_primary }.into(),
            border: border::rounded(CALL_BUTTON / 2.0),
            ..iced::widget::button::Style::default()
        }
    }
}

/// The red of « Raccrocher » and « Refuser », filled: the salmon.
pub fn hang_up(theme: &Theme, status: iced::widget::button::Status) -> iced::widget::button::Style {
    let p = palette(theme);
    let fill = match status {
        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
            p.salmon_text
        }
        _ => p.salmon,
    };
    iced::widget::button::Style {
        background: Some(iced::Color::from(fill).into()),
        text_color: p.text_on_accent.into(),
        border: border::rounded(metrics::BUTTON_RADIUS),
        ..iced::widget::button::Style::default()
    }
}
