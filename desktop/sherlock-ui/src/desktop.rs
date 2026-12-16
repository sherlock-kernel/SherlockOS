//! Tokens of the desktop's icons (lot DK-01, `docs/desktop.md`): the files of the desktop
//! folder laid on a grid over the wallpaper, as the Finder's desktop. The labels sit on the
//! wallpaper, whatever its colour: white with a shadow in both themes, as macOS and Windows
//! draw them; a selected label is a pill of the accent.

use crate::color::Color;
use crate::metrics;

/// Side of an icon at the default size, as the Finder's 64.
pub const ICON_DEFAULT: f32 = 64.0;
/// Smallest and largest side Control Room offers (DK-04).
pub const ICON_MIN: f32 = 32.0;
pub const ICON_MAX: f32 = 128.0;
/// Size of a label's text at the default size, as the Finder's 12.
pub const LABEL_DEFAULT: f32 = 12.0;
pub const LABEL_MIN: f32 = 10.0;
pub const LABEL_MAX: f32 = 16.0;
/// Lines a label takes at rest; the whole name shows when the item is selected or under the
/// pointer.
pub const LABEL_LINES: usize = 2;
/// A line of a label, as a share of its text size.
pub const LABEL_LINE_HEIGHT: f32 = 1.3;

/// Room left free along the edges of the screen's work area.
pub const EDGE: f32 = metrics::LIST_ROW_PADDING;
/// Room around the icon inside its cell, at the top, and between the icon and its label.
pub const ICON_PADDING: f32 = metrics::MENU_PADDING;
/// What a cell adds to the icon's side in width: room for a label wider than the icon.
pub const CELL_EXTRA_WIDTH: f32 = 44.0;
/// Narrowest cell, so that a small icon keeps a readable label.
pub const CELL_MIN_WIDTH: f32 = 84.0;
/// Room below the label, before the next cell.
pub const CELL_BOTTOM: f32 = 8.0;
/// Corner of the square lit behind a selected or hovered icon.
pub const BACKDROP_RADIUS: f32 = metrics::BADGE_RADIUS;
/// Corner of the label's pill.
pub const LABEL_RADIUS: f32 = metrics::CHECKBOX_RADIUS;
/// Room inside the label's pill, around its text.
pub const LABEL_PADDING: [f32; 2] = [1.0, 5.0];
/// How far the shadow and the halo of a label reach around it.
pub const SHADOW_OFFSET: f32 = 1.0;

/// How far a press moves before it drags the icons under it, or draws a lasso.
pub const DRAG_THRESHOLD: f32 = 4.0;

/// A selected label's text, on the accent's pill.
pub const LABEL: Color = Color::rgb(255, 255, 255);

/// A label at rest: its text, the shadow below it and the lighter halo on its other sides.
/// The wallpapers have a variant per theme, dark or light: in the dark theme the text is white
/// over a dark shadow, in the light one dark over a white halo, legible on either wallpaper.
pub fn label_colors() -> (Color, Color, Color) {
    match crate::color::active() {
        crate::color::Theme::Dark => (LABEL, Color::rgba(0, 0, 0, 0.6), Color::rgba(0, 0, 0, 0.22)),
        crate::color::Theme::Light => (
            Color::rgb(28, 28, 30),
            Color::rgba(255, 255, 255, 0.8),
            Color::rgba(255, 255, 255, 0.5),
        ),
    }
}

/// The square behind an icon under the pointer, then behind a selected one.
pub const HOVER_BACKDROP: Color = Color::rgba(255, 255, 255, 0.12);
pub const SELECTED_BACKDROP: Color = Color::rgba(255, 255, 255, 0.22);
/// The edge of that square, which keeps it seen on a white wallpaper.
pub const BACKDROP_EDGE: Color = Color::rgba(0, 0, 0, 0.18);

/// The size of a cell for icons of `icon` and labels of `label`: the icon over its two lines.
pub fn cell(icon: f32, label: f32) -> (f32, f32) {
    let width = (icon + CELL_EXTRA_WIDTH).max(CELL_MIN_WIDTH);
    let height = ICON_PADDING * 3.0
        + icon
        + LABEL_LINES as f32 * label * LABEL_LINE_HEIGHT
        + 2.0 * LABEL_PADDING[0]
        + CELL_BOTTOM;
    (width.round(), height.round())
}

#[cfg(feature = "iced")]
pub use styles::*;

#[cfg(feature = "iced")]
mod styles {
    use iced::widget::container;
    use iced::{Background, Border, Theme};

    use super::*;
    use crate::color::palette;

    /// The square behind an icon: lit when selected, lighter under the pointer.
    pub fn backdrop(selected: bool) -> impl Fn(&Theme) -> container::Style {
        move |_| {
            let fill = if selected {
                SELECTED_BACKDROP
            } else {
                HOVER_BACKDROP
            };
            container::Style {
                background: Some(Background::Color(fill.into())),
                border: Border {
                    color: BACKDROP_EDGE.into(),
                    width: 1.0,
                    radius: BACKDROP_RADIUS.into(),
                },
                ..container::Style::default()
            }
        }
    }

    /// The pill of a selected label: the accent, the desktop's own window not being in front.
    pub fn label_pill(_: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette().blue.into())),
            border: Border {
                radius: LABEL_RADIUS.into(),
                ..Border::default()
            },
            ..container::Style::default()
        }
    }

    /// The ring of the item the keyboard is on.
    pub fn focus_ring(_: &Theme) -> container::Style {
        container::Style {
            border: Border {
                color: palette().focus_ring.into(),
                width: metrics::FOCUS_RING_WIDTH,
                radius: BACKDROP_RADIUS.into(),
            },
            ..container::Style::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_holds_its_icon_and_two_lines() {
        let (width, height) = cell(ICON_DEFAULT, LABEL_DEFAULT);
        assert_eq!(width, 108.0);
        assert!(height >= ICON_DEFAULT + 2.0 * LABEL_DEFAULT * LABEL_LINE_HEIGHT);
        // A small icon keeps a cell wide enough for its label.
        assert_eq!(cell(ICON_MIN, LABEL_MIN).0, CELL_MIN_WIDTH);
    }
}
