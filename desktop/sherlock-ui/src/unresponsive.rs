//! A window that stopped answering (lot UX-16b): the compositor pings an application after an
//! input reaches it; without an answer for `TIMEOUT`, its windows are dimmed and the one in
//! front carries a card, « Attendre » and « Forcer à quitter », as GNOME does. Drawn by the
//! compositor. No board draws it: the measures are choices of the lot, those of the bubble of
//! a screen plugged in (`projection`) where they meet.

use std::time::Duration;

use crate::color::{Color, Palette};

/// Time an application has to answer a ping sent after an input, as GNOME's default
/// (`check-alive-timeout`, 5 s).
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// At most one ping in this time: input comes in bursts.
pub const PING_EVERY: Duration = Duration::from_secs(1);
/// After « Attendre », the card comes back once the application stayed silent this long more.
pub const WAIT: Duration = Duration::from_secs(10);

/// The card: its width, padding and radius (its height follows its lines); the title, the sentence under it, the buttons.
pub const CARD_WIDTH: f32 = 400.0;
pub const PADDING: f32 = 20.0;
pub const RADIUS: f32 = crate::metrics::PANEL_RADIUS;
/// The title's size and line, at the text size of the moment (lot PZ-06).
pub fn title_size() -> f32 {
    crate::typography::card_title_size()
}
pub fn title_line() -> f32 {
    crate::typography::scaled(20.0)
}
/// The sentence's size and line.
pub fn body_size() -> f32 {
    crate::typography::ui_size()
}
pub fn body_line() -> f32 {
    crate::typography::scaled(17.0)
}
pub const BUTTON_HEIGHT: f32 = 30.0;
pub const BUTTON_GAP: f32 = crate::metrics::BUTTON_STACK_GAP;
/// A button's padding on each side of its label.
pub const BUTTON_PADDING: f32 = crate::metrics::CHIP_PADDING;
/// The window's title in the card, at most this many characters.
pub const NAME: usize = 40;
/// How much the window under the card is dimmed, and how fast the veil and the card come.
pub const VEIL: f32 = 0.45;
pub const FADE: Duration = Duration::from_millis(200);

/// The two buttons, from left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Wait,
    ForceQuit,
}

impl Button {
    pub const ALL: [Self; 2] = [Self::Wait, Self::ForceQuit];

    pub fn label(self) -> &'static str {
        match self {
            Self::Wait => text::WAIT.get(),
            Self::ForceQuit => text::FORCE_QUIT.get(),
        }
    }
}

pub mod text {
    use crate::i18n::Tr;

    pub const BODY: Tr = Tr("compositor-unresponsive-body");
    pub const WAIT: Tr = Tr("compositor-unresponsive-wait");
    pub const FORCE_QUIT: Tr = Tr("compositor-unresponsive-force-quit");

    /// « « Nébuleuse » ne répond pas », the window's title cut at `super::NAME` characters;
    /// « Cette fenêtre ne répond pas » without one.
    pub fn title(name: Option<&str>) -> String {
        let name: String = name
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        let name = name.trim();
        if name.is_empty() {
            return crate::t!("compositor-unresponsive-title-unnamed");
        }
        let mut cut: String = name.chars().take(super::NAME).collect();
        if name.chars().count() > super::NAME {
            cut = format!("{}…", cut.trim_end());
        }
        crate::t!("compositor-unresponsive-title", name = cut)
    }
}

/// The colors of the card and of the veil in a palette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// The glass, nearly opaque, as the projection's bubble.
    pub card: Color,
    pub border: Color,
    pub title: Color,
    pub body: Color,
    pub button: Color,
    pub button_hover: Color,
    pub on_button: Color,
    /// « Forcer à quitter »: destructive, the kit's danger button.
    pub on_danger: Color,
    /// Over the window that does not answer.
    pub veil: Color,
}

impl Colors {
    pub const fn of(palette: &Palette) -> Self {
        Self {
            card: Color {
                a: 0.96,
                ..palette.menu_glass
            },
            border: palette.menu_border,
            title: palette.text_primary,
            body: palette.text_secondary,
            button: palette.chip,
            button_hover: palette.chip_hover,
            on_button: palette.text_primary,
            on_danger: palette.salmon_text,
            veil: palette.shadow_base,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_reads_in_both_themes() {
        for p in [&Palette::DARK, &Palette::LIGHT] {
            let c = Colors::of(p);
            let button = c.button.over(c.card.over(p.window));
            assert!(c.title.contrast(c.card.over(p.window)) >= 4.5, "{p:?}");
            assert!(c.body.contrast(c.card.over(p.window)) >= 4.5, "{p:?}");
            assert!(c.on_button.contrast(button) >= 4.5, "{p:?}");
            assert!(c.on_danger.contrast(button) >= 4.5, "{p:?}");
            let hovered = c.button_hover.over(c.card.over(p.window));
            assert!(c.on_button.contrast(hovered) >= 4.5, "{p:?}");
            assert!(c.on_danger.contrast(hovered) >= 4.5, "{p:?}");
        }
    }

    #[test]
    fn the_title_names_the_window_and_stays_short() {
        crate::i18n::set_language(crate::i18n::Language::French);
        assert_eq!(
            text::title(Some("Nébuleuse")),
            "«\u{a0}Nébuleuse\u{a0}» ne répond pas"
        );
        assert_eq!(text::title(None), "Cette fenêtre ne répond pas");
        assert_eq!(text::title(Some(" \n")), "Cette fenêtre ne répond pas");
        let long = "Un titre de fenêtre bien trop long pour tenir sur la carte";
        let title = text::title(Some(long));
        assert!(title.contains("…"), "{title}");
        assert!(title.chars().count() < long.chars().count() + 20, "{title}");
    }
}
