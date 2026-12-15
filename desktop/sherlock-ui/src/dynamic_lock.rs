//! The dynamic lock (ADR 0074): the texts of `sherlockos-dynamic-lock`'s notification, when the
//! phone moved away and the session is about to lock, and of Control Room's « Verrouillage »
//! page (lot DL-04). See `docs/dynamic-lock.md`.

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

// Control Room › Verrouillage (lot DL-04).

pub const SWITCH: Tr = Tr("dynamic-lock-switch");
pub const SWITCH_HELP: Tr = Tr("dynamic-lock-switch-help");
pub const PHONE: Tr = Tr("dynamic-lock-phone");
pub const PHONE_HELP: Tr = Tr("dynamic-lock-phone-help");
pub const NO_PHONE: Tr = Tr("dynamic-lock-no-phone");
pub const OPEN_BLUETOOTH: Tr = Tr("dynamic-lock-open-bluetooth");
pub const SENSITIVITY: Tr = Tr("dynamic-lock-sensitivity");
pub const SENSITIVITY_HELP: Tr = Tr("dynamic-lock-sensitivity-help");
pub const LOW: Tr = Tr("dynamic-lock-low");
pub const MEDIUM: Tr = Tr("dynamic-lock-medium");
pub const HIGH: Tr = Tr("dynamic-lock-high");
pub const STATE_BLUETOOTH_OFF: Tr = Tr("dynamic-lock-state-bluetooth-off");
pub const STATE_NO_ADAPTER: Tr = Tr("dynamic-lock-state-no-adapter");
pub const STATE_STOPPED: Tr = Tr("dynamic-lock-state-stopped");
/// After the line of the phone the dynamic lock watches, on the Bluetooth page (lot DL-05).
pub const WATCHED: Tr = Tr("dynamic-lock-watched");
/// The search words of the page's settings.
pub const WORDS: Tr = Tr("dynamic-lock-words");

/// The service's state (`org.sherlockos.DynamicLock1.State`) said with the phone's name; `None`
/// for a state this version does not know.
pub fn state(key: &str, phone: &str) -> Option<String> {
    Some(match key {
        "near" => crate::t!("dynamic-lock-state-near", phone = phone),
        "weak" => crate::t!("dynamic-lock-state-weak", phone = phone),
        "out-of-range" => crate::t!("dynamic-lock-state-out-of-range", phone = phone),
        "waiting" => crate::t!("dynamic-lock-state-waiting", phone = phone),
        "leaving" => crate::t!("dynamic-lock-state-leaving", phone = phone),
        "not-paired" => crate::t!("dynamic-lock-state-not-paired", phone = phone),
        "forgotten" => crate::t!("dynamic-lock-state-forgotten", phone = phone),
        "disconnected" => crate::t!("dynamic-lock-state-disconnected", phone = phone),
        "bluetooth-off" => STATE_BLUETOOTH_OFF.get().to_owned(),
        "no-adapter" => STATE_NO_ADAPTER.get().to_owned(),
        _ => return None,
    })
}

/// « Batterie du téléphone : 80 % ».
pub fn battery(percent: u8) -> String {
    crate::t!("dynamic-lock-battery", percent = percent)
}
