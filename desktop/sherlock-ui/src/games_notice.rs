//! What the Games interface says when something fails (lot J-40, `docs/design/game-mode-ux.md`
//! sections 5 and 6.13): the banner under the header, and one sentence for each thing that can
//! fail (`locales/<lang>/games-notice.ftl`). The raw error goes to the journal only.

use crate::i18n::Tr;

/// A banner: its least height, its corners, its icon, the room around its parts.
pub const BANNER_HEIGHT: f32 = 52.0;
pub const BANNER_RADIUS: f32 = 14.0;
pub const BANNER_ICON: f32 = 20.0;
pub const BANNER_GAP: f32 = 12.0;
/// Top, right, bottom, left.
pub const BANNER_PADDING: [f32; 4] = [8.0, 10.0, 8.0, 16.0];
/// Its action's button.
pub const BANNER_ACTION_HEIGHT: f32 = 36.0;
pub const BANNER_ACTION_RADIUS: f32 = 10.0;
pub const BANNER_ACTION_PADDING: [f32; 2] = [0.0, 16.0];

pub mod text {
    use super::Tr;

    // One sentence per failure, and what to do next (section 6.13).
    pub const LAUNCHER: Tr = Tr("games-notice-launcher");
    pub const OPEN: Tr = Tr("games-notice-open");
    pub const UNINSTALL: Tr = Tr("games-notice-uninstall");
    pub const VERIFY_BUSY: Tr = Tr("games-notice-verify-busy");
    pub const PROTON: Tr = Tr("games-notice-proton");
    pub const FIX: Tr = Tr("games-notice-fix");
    pub const QUIT: Tr = Tr("games-notice-quit");
    pub const DESKTOP: Tr = Tr("games-notice-desktop");
    pub const WRONG_PASSWORD: Tr = Tr("games-notice-wrong-password");
    pub const NETWORK_MANAGER: Tr = Tr("games-notice-network-manager");
    pub const SOUND: Tr = Tr("games-notice-sound");
    pub const BRIGHTNESS: Tr = Tr("games-notice-brightness");
    pub const BLUETOOTH: Tr = Tr("games-notice-bluetooth");
    pub const POWER: Tr = Tr("games-notice-power");
    pub const FRAME_LIMIT: Tr = Tr("games-notice-frame-limit");
    pub const DISCORD: Tr = Tr("games-notice-discord");
    pub const SLEEP: Tr = Tr("games-notice-sleep");
    pub const POWER_OFF: Tr = Tr("games-notice-power-off");
    pub const RESTART: Tr = Tr("games-notice-restart");
    pub const PORTAL: Tr = Tr("games-notice-portal");
    pub const ADD: Tr = Tr("games-notice-add");
    pub const CHOOSER: Tr = Tr("games-notice-chooser");
    pub const REMOVE: Tr = Tr("games-notice-remove");
    // The banners that stay while their cause lasts, and their actions.
    pub const STOPPED: Tr = Tr("games-notice-stopped");
    pub const OFFLINE: Tr = Tr("games-notice-offline");
    pub const OFFLINE_DOWNLOADS: Tr = Tr("games-notice-offline-downloads");
    pub const RELAUNCH: Tr = Tr("games-notice-relaunch");
    pub const CLOSE: Tr = Tr("games-notice-close");
    pub const WIFI: Tr = Tr("games-notice-wifi");
}

/// The looks, for the programs that draw with iced.
#[cfg(feature = "iced")]
mod style {
    use iced::widget::{button, container};
    use iced::{Background, Border, Theme, border};

    use super::*;
    use crate::theme::palette;

    /// A banner: the panel's colour across the page.
    pub fn banner(theme: &Theme) -> container::Style {
        let p = palette(theme);
        container::Style {
            background: Some(Background::Color(p.terminal_block.into())),
            text_color: Some(p.text_primary.into()),
            border: border::width(1.0)
                .color(p.card_border)
                .rounded(BANNER_RADIUS),
            ..container::Style::default()
        }
    }

    /// A banner's action: a plain button, ringed when focused.
    pub fn banner_action(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            let base = crate::games::action(focused)(theme, status);
            button::Style {
                border: Border {
                    radius: BANNER_ACTION_RADIUS.into(),
                    ..base.border
                },
                ..base
            }
        }
    }
}

#[cfg(feature = "iced")]
pub use style::*;
