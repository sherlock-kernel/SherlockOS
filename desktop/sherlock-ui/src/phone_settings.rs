//! Control Room's « Téléphone » page (lot PL-08, ADR 0078): the guided set-up of Phone Link,
//! the state and the switch of each part, the iPhone's applications with « Muet »,
//! « Tout effacer » and iOS' limits. See `docs/phone.md`.

use crate::i18n::Tr;

/// The page, its sentence and its search words.
pub const PAGE: Tr = Tr("phone-settings-page");
pub const PAGE_ABOUT: Tr = Tr("phone-settings-page-about");
pub const WORDS: Tr = Tr("phone-settings-words");

// The guided set-up.
pub const SETUP: Tr = Tr("phone-settings-setup");
pub const STEP_CHOOSE: Tr = Tr("phone-settings-step-choose");
pub const STEP_CHOOSE_HELP: Tr = Tr("phone-settings-step-choose-help");
pub const NO_PHONE: Tr = Tr("phone-settings-no-phone");
pub const OPEN_BLUETOOTH: Tr = Tr("phone-settings-open-bluetooth");
pub const STEP_IPHONE: Tr = Tr("phone-settings-step-iphone");
pub const STEP_IPHONE_ASK: Tr = Tr("phone-settings-step-iphone-ask");
pub const STEP_LINK: Tr = Tr("phone-settings-step-link");
pub const STEP_LINK_HELP: Tr = Tr("phone-settings-step-link-help");
pub const STEP_DONE: Tr = Tr("phone-settings-step-done");
pub const STEP_TODO: Tr = Tr("phone-settings-step-todo");
pub const STEP_WAITING: Tr = Tr("phone-settings-step-waiting");

/// « Sur l'iPhone, ouvre Réglages › Bluetooth et touche ⓘ à côté de « computer »… ».
pub fn step_iphone_help(computer: &str) -> String {
    crate::t!("phone-settings-step-iphone-help", computer = computer)
}

// The phone and its parts.
pub const PHONE: Tr = Tr("phone-settings-phone");
pub const PHONE_HELP: Tr = Tr("phone-settings-phone-help");
pub const CONNECTED: Tr = Tr("phone-settings-connected");
pub const NOT_CONNECTED: Tr = Tr("phone-settings-not-connected");
pub const OPEN_APP: Tr = Tr("phone-settings-open-app");
pub const PARTS: Tr = Tr("phone-settings-parts");
pub const NOTIFICATIONS: Tr = Tr("phone-settings-notifications");
pub const MESSAGES: Tr = Tr("phone-settings-messages");
pub const CALLS: Tr = Tr("phone-settings-calls");
pub const CONTACTS: Tr = Tr("phone-settings-contacts");
/// The parts' names in the search, out of their card.
pub const NOTIFICATIONS_SEARCH: Tr = Tr("phone-settings-notifications-search");
pub const MESSAGES_SEARCH: Tr = Tr("phone-settings-messages-search");
pub const CALLS_SEARCH: Tr = Tr("phone-settings-calls-search");
pub const CONTACTS_SEARCH: Tr = Tr("phone-settings-contacts-search");
pub const STATE_OFF: Tr = Tr("phone-settings-state-off");
/// A switch on while the service does not answer.
pub const STATE_SWITCHED_ON: Tr = Tr("phone-settings-state-switched-on");
pub const STATE_WAITING: Tr = Tr("phone-settings-state-waiting");
pub const STATE_PAIRING: Tr = Tr("phone-settings-state-pairing");
pub const STATE_ON: Tr = Tr("phone-settings-state-on");
pub const STATE_UNAVAILABLE: Tr = Tr("phone-settings-state-unavailable");
pub const STATE_CALLS_UNAVAILABLE: Tr = Tr("phone-settings-state-calls-unavailable");
pub const STATE_CONTACTS_REFUSED: Tr = Tr("phone-settings-state-contacts-refused");
pub const STATE_REFUSED: Tr = Tr("phone-settings-state-refused");
pub const SERVICE_STOPPED: Tr = Tr("phone-settings-service-stopped");

/// « Actif. 312 contacts lus sur l'iPhone. »
pub fn contacts_on(count: u32) -> String {
    crate::t!("phone-settings-state-contacts-on", count = count)
}

// The iPhone's applications.
pub const APPS: Tr = Tr("phone-settings-apps");
pub const APPS_HELP: Tr = Tr("phone-settings-apps-help");
pub const APPS_NONE: Tr = Tr("phone-settings-apps-none");
pub const MUTE: Tr = Tr("phone-settings-mute");
pub const APP_SHOWN: Tr = Tr("phone-settings-app-shown");
pub const APP_MUTED: Tr = Tr("phone-settings-app-muted");

// « Tout effacer ».
/// The row's name, as the search finds it; its button is `CLEAR`.
pub const DATA: Tr = Tr("phone-settings-data");
pub const CLEAR: Tr = Tr("phone-settings-clear");
pub const CLEAR_HELP: Tr = Tr("phone-settings-clear-help");
pub const CLEAR_QUESTION: Tr = Tr("phone-settings-clear-question");
pub const CLEAR_CONFIRM: Tr = Tr("phone-settings-clear-confirm");
pub const CANCEL: Tr = Tr("phone-settings-cancel");
pub const CLEARED: Tr = Tr("phone-settings-cleared");

// iOS' limits (`docs/phone.md`, « What iOS gives, and what it does not »).
pub const LIMITS: Tr = Tr("phone-settings-limits");
pub const LIMIT_LINES: [Tr; 5] = [
    Tr("phone-settings-limit-messages"),
    Tr("phone-settings-limit-groups"),
    Tr("phone-settings-limit-notifications"),
    Tr("phone-settings-limit-calls"),
    Tr("phone-settings-limit-contacts"),
];
