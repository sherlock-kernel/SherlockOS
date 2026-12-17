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

/// How long the toast of an action that can be undone stays (lot DK-02): long enough to read it
/// and reach « Annuler », as GNOME's.
pub const TOAST_SHOWN: std::time::Duration = std::time::Duration::from_secs(6);
/// Width of that toast, and its room from the bottom of the desktop's area.
pub const TOAST_WIDTH: f32 = 380.0;
pub const TOAST_HEIGHT: f32 = metrics::TOOLBAR_HEIGHT;
pub const TOAST_MARGIN: f32 = 2.0 * metrics::PREVIEW_GAP;
/// The question asked before a launcher not allowed yet runs (lot Q-318), in the middle of the
/// screen: its width and height, the application's icon at its side.
pub const ASK_WIDTH: f32 = 440.0;
pub const ASK_HEIGHT: f32 = 196.0;
pub const ASK_ICON: f32 = 48.0;
/// Characters of the command shown at most: the rest is cut with an ellipsis.
pub const ASK_COMMAND_CHARS: usize = 40;
/// The field that renames an item, under its icon: wider than the cell, as the Finder's.
pub const RENAME_EXTRA_WIDTH: f32 = CELL_EXTRA_WIDTH - 2.0 * metrics::GAP_TIGHT;

/// The desktop's words (`locales/<lang>/desktop.ftl`).
pub mod text {
    use crate::i18n::Tr;

    pub const NEW_DOCUMENT: Tr = Tr("desktop-new-document");
    pub const NEW_TEXT: Tr = Tr("desktop-new-text");
    /// The name of a new document: « Nouveau document », then « Nouveau document 2 »…
    pub fn new_document_name(n: usize) -> String {
        match n {
            0 | 1 => crate::t!("desktop-new-document-name"),
            n => crate::t!("desktop-new-document-numbered", n = n),
        }
    }
    pub const ARRANGE_BY: Tr = Tr("desktop-arrange-by");
    pub const ARRANGE_NAME: Tr = Tr("desktop-arrange-name");
    pub const ARRANGE_KIND: Tr = Tr("desktop-arrange-kind");
    pub const ARRANGE_DATE: Tr = Tr("desktop-arrange-date");
    pub const ARRANGE_SIZE: Tr = Tr("desktop-arrange-size");
    pub const ALIGN: Tr = Tr("desktop-align");
    pub const SHOW_IN_EVIDENCE: Tr = Tr("desktop-show-in-evidence");
    pub const CHANGE_WALLPAPER: Tr = Tr("desktop-change-wallpaper");
    pub const DISPLAY_SETTINGS: Tr = Tr("desktop-display-settings");
    /// Control Room's « Bureau » page, last in the desktop's menu (lot DK-04).
    pub const DESKTOP_SETTINGS: Tr = Tr("desktop-settings");
    /// The home folder among the places shown on the desktop (lot DK-04).
    pub const HOME: Tr = Tr("desktop-home");
    pub const SELECT_ALL: Tr = Tr("desktop-select-all");
    pub const NO_APPLICATION: Tr = Tr("desktop-no-application");
    pub const GET_INFO: Tr = Tr("desktop-get-info");
    pub const UNDO: Tr = Tr("desktop-undo");
    pub const UNDONE: Tr = Tr("desktop-undone");
    pub const NO_TRASH: Tr = Tr("desktop-no-trash");
    /// A launcher not allowed yet (lot Q-318): the question, and the items' menu's switch.
    pub const LAUNCHER_BODY: Tr = Tr("desktop-launcher-body");
    pub const LAUNCHER_ALLOW: Tr = Tr("desktop-launcher-allow");
    pub const LAUNCHER_CANCEL: Tr = Tr("desktop-launcher-cancel");
    pub const ALLOW_LAUNCHING: Tr = Tr("desktop-allow-launching");
    /// « Lancer « Steam » ? »
    pub fn launcher_title(name: &str) -> String {
        crate::t!("desktop-launcher-title", name = name)
    }

    /// Items put in the trash: « « notes.txt » placé dans la Corbeille. », or their count.
    pub fn trashed(count: usize, name: &str) -> String {
        crate::t!("desktop-trashed", count = count, name = name)
    }
    /// Items pasted, moved or copied onto the desktop.
    pub fn moved(count: usize, name: &str) -> String {
        crate::t!("desktop-moved", count = count, name = name)
    }
    pub fn copied(count: usize, name: &str) -> String {
        crate::t!("desktop-copied", count = count, name = name)
    }
    /// Items dropped on a folder of the desktop (lot DK-03).
    pub fn moved_into(count: usize, name: &str, folder: &str) -> String {
        crate::t!(
            "desktop-moved-into",
            count = count,
            name = name,
            folder = folder
        )
    }
    pub fn copied_into(count: usize, name: &str, folder: &str) -> String {
        crate::t!(
            "desktop-copied-into",
            count = count,
            name = name,
            folder = folder
        )
    }
    pub fn linked_into(count: usize, name: &str, folder: &str) -> String {
        crate::t!(
            "desktop-linked-into",
            count = count,
            name = name,
            folder = folder
        )
    }
    /// Items copied or cut to the clipboard.
    pub fn items_copied(count: usize) -> String {
        crate::t!("desktop-items-copied", count = count)
    }
    pub fn items_cut(count: usize) -> String {
        crate::t!("desktop-items-cut", count = count)
    }
    /// An action that failed, with the reason.
    pub fn failed(reason: &str) -> String {
        crate::t!("desktop-failed", reason = reason)
    }
    pub fn open_failed(name: &str) -> String {
        crate::t!("desktop-open-failed", name = name)
    }
}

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

/// The mark of an item new on the desktop (lot DK-05): a dot of the accent at the top right of
/// its picture, as macOS marks a new application in Launchpad, kept until it is selected or
/// opened; a ring of the accent around it as it lands, fading over `NEW_PULSE`.
pub const NEW_DOT: f32 = metrics::GAP_INLINE;
pub const NEW_PULSE: std::time::Duration = std::time::Duration::from_millis(1600);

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

    /// The field of a rename on the wallpaper: opaque, so that the name reads on any picture,
    /// its edge the focus ring's colour (lot DK-02).
    pub fn rename_field(
        theme: &Theme,
        status: iced::widget::text_input::Status,
    ) -> iced::widget::text_input::Style {
        let base = crate::theme::text_field(theme, status);
        let p = palette();
        iced::widget::text_input::Style {
            background: Background::Color(p.window.into()),
            border: Border {
                color: p.focus_ring.into(),
                width: metrics::FOCUS_RING_WIDTH,
                radius: LABEL_RADIUS.into(),
            },
            ..base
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

    /// The dot of a new item (lot DK-05): the accent, edged with the labels' halo so that it
    /// reads on any wallpaper.
    pub fn new_dot(_: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(palette().blue_bright.into())),
            border: Border {
                color: label_colors().2.into(),
                width: 1.5,
                radius: (NEW_DOT / 2.0).into(),
            },
            ..container::Style::default()
        }
    }

    /// The ring around a new item as it lands, at `opacity`.
    pub fn new_ring(opacity: f32) -> impl Fn(&Theme) -> container::Style {
        move |_| {
            let blue = palette().blue_bright;
            container::Style {
                border: Border {
                    color: Color {
                        a: blue.a * opacity,
                        ..blue
                    }
                    .into(),
                    width: metrics::FOCUS_RING_WIDTH,
                    radius: BACKDROP_RADIUS.into(),
                },
                ..container::Style::default()
            }
        }
    }

    /// A folder the dragged files would go into (lot DK-03): lit as a selected item, ringed
    /// with the accent, as the Finder darkens it.
    pub fn drop_target(_: &Theme) -> container::Style {
        container::Style {
            background: Some(Background::Color(SELECTED_BACKDROP.into())),
            border: Border {
                color: palette().blue.into(),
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
