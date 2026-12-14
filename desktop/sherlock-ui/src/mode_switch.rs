//! Super + G on the desktop (lot J-48, issue #877): the game mode closes every window of the
//! desktop. With windows open, a first press asks, in a notification, and the switch waits: a
//! second press within `CONFIRM`, or the notification's button, makes it.

use std::time::Duration;

/// How long a second Super + G confirms the switch once asked.
pub const CONFIRM: Duration = Duration::from_secs(8);

pub mod text {
    use crate::i18n::Tr;

    pub const APP: Tr = Tr("compositor-game-mode-app");
    pub const TITLE: Tr = Tr("compositor-game-mode-title");
    pub const GO: Tr = Tr("compositor-game-mode-go");
}

/// What the notification says of the `count` windows that would close.
pub fn closing(count: usize) -> String {
    crate::t!("compositor-game-mode-body", count = count)
}
