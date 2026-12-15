//! The dynamic lock (ADR 0074): the texts of `sherlockos-dynamic-lock`'s notification, when the
//! phone moved away and the session is about to lock. See `docs/dynamic-lock.md`.

use crate::i18n::Tr;

/// The application named by the notification.
pub const APP: Tr = Tr("dynamic-lock-app");
/// The notification's title.
pub const LEAVING: Tr = Tr("dynamic-lock-leaving");
/// Its button, which keeps the session open.
pub const CANCEL: Tr = Tr("dynamic-lock-cancel");

/// « La session se verrouille dans 10 s. »
pub fn leaving_body(seconds: u64) -> String {
    crate::t!("dynamic-lock-leaving-body", seconds = seconds)
}
