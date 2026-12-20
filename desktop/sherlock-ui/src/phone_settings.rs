//! Control Room's « Téléphone » page (lot PL-08, ADR 0078): the guided set-up of Phone Link,
//! the state and the switch of each part, the iPhone's applications with « Muet »,
//! « Tout effacer » and iOS' limits. See `docs/phone.md`. The Android branch (lot AN-05,
//! ADR 0079): KDE Connect's set-up, the phones nearby, the paired phone. See `docs/android.md`.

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
/// Notifications: the iPhone bonded over classic Bluetooth only, what to do on it.
pub const STATE_CLASSIC: Tr = Tr("phone-settings-state-classic");
/// Notifications: linked over LE, the iPhone's switch awaited.
pub const STATE_ALLOW: Tr = Tr("phone-settings-state-allow");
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

// Android phones (lot AN-05, ADR 0079): the branch of the page for a phone with KDE Connect.
pub const BRANCH_IPHONE: Tr = Tr("phone-settings-branch-iphone");
pub const BRANCH_ANDROID: Tr = Tr("phone-settings-branch-android");
pub const ANDROID: Tr = Tr("phone-settings-android");
pub const ANDROID_HELP: Tr = Tr("phone-settings-android-help");
pub const ANDROID_STEP_INSTALL: Tr = Tr("phone-settings-android-step-install");
pub const ANDROID_STEP_INSTALL_HELP: Tr = Tr("phone-settings-android-step-install-help");
pub const ANDROID_FDROID: Tr = Tr("phone-settings-android-fdroid");
pub const ANDROID_PLAY: Tr = Tr("phone-settings-android-play");
pub const ANDROID_STEP_OPEN: Tr = Tr("phone-settings-android-step-open");
pub const ANDROID_NEARBY_NONE: Tr = Tr("phone-settings-android-nearby-none");
pub const ANDROID_PAIR: Tr = Tr("phone-settings-android-pair");
pub const ANDROID_REQUESTED: Tr = Tr("phone-settings-android-requested");
pub const ANDROID_ASKED: Tr = Tr("phone-settings-android-asked");
pub const ANDROID_ACCEPT: Tr = Tr("phone-settings-android-accept");
pub const ANDROID_REFUSE: Tr = Tr("phone-settings-android-refuse");
pub const ANDROID_ADD_ADDRESS: Tr = Tr("phone-settings-android-add-address");
pub const ANDROID_ADDRESS_HELP: Tr = Tr("phone-settings-android-address-help");
pub const ANDROID_ADDRESS: Tr = Tr("phone-settings-android-address");
pub const ANDROID_ADDRESS_ADD: Tr = Tr("phone-settings-android-address-add");
pub const ANDROID_ADDRESS_SENT: Tr = Tr("phone-settings-android-address-sent");
pub const ANDROID_ADDRESS_WRONG: Tr = Tr("phone-settings-android-address-wrong");
pub const ANDROID_STEP_CODE: Tr = Tr("phone-settings-android-step-code");
pub const ANDROID_STEP_CODE_HELP: Tr = Tr("phone-settings-android-step-code-help");
pub const ANDROID_OPEN_NETWORK: Tr = Tr("phone-settings-android-open-network");
pub const ANDROID_PORT_BUSY: Tr = Tr("phone-settings-android-port-busy");
pub const ANDROID_KEYRING_LOCKED: Tr = Tr("phone-settings-android-keyring-locked");
pub const ANDROID_KEYRING_MISSING: Tr = Tr("phone-settings-android-keyring-missing");
pub const ANDROID_STOPPED: Tr = Tr("phone-settings-android-stopped");
pub const ANDROID_LINKED: Tr = Tr("phone-settings-android-linked");
pub const ANDROID_UNLINKED: Tr = Tr("phone-settings-android-unlinked");
pub const ANDROID_SIGNAL_MOBILE: Tr = Tr("phone-settings-android-signal-mobile");
pub const ANDROID_RING: Tr = Tr("phone-settings-android-ring");
pub const ANDROID_RING_SEARCH: Tr = Tr("phone-settings-android-ring-search");
pub const ANDROID_RING_HELP: Tr = Tr("phone-settings-android-ring-help");
pub const ANDROID_RUNG: Tr = Tr("phone-settings-android-rung");
pub const ANDROID_FORGET: Tr = Tr("phone-settings-android-forget");
pub const ANDROID_FORGET_SEARCH: Tr = Tr("phone-settings-android-forget-search");
pub const ANDROID_FORGET_HELP: Tr = Tr("phone-settings-android-forget-help");
pub const ANDROID_FORGET_CONFIRM: Tr = Tr("phone-settings-android-forget-confirm");
pub const ANDROID_FAILED: Tr = Tr("phone-settings-android-failed");
pub const CLIPBOARD: Tr = Tr("phone-settings-clipboard");
pub const CLIPBOARD_SEARCH: Tr = Tr("phone-settings-clipboard-search");
pub const ANDROID_WAITING: Tr = Tr("phone-settings-android-waiting");
pub const ANDROID_NOTIFICATIONS_ON: Tr = Tr("phone-settings-android-notifications-on");
pub const ANDROID_MESSAGES_ON: Tr = Tr("phone-settings-android-messages-on");
pub const ANDROID_CALLS_ON: Tr = Tr("phone-settings-android-calls-on");
pub const ANDROID_CLIPBOARD_ON: Tr = Tr("phone-settings-android-clipboard-on");
pub const ANDROID_APPS: Tr = Tr("phone-settings-android-apps");
pub const ANDROID_APPS_HELP: Tr = Tr("phone-settings-android-apps-help");

/// « Ouvre KDE Connect… Tu peux aussi toucher « computer » dans KDE Connect. »
pub fn android_step_open_help(computer: &str) -> String {
    crate::t!("phone-settings-android-step-open-help", computer = computer)
}

/// « Code : 1A2B3C4D ».
pub fn android_code(code: &str) -> String {
    crate::t!("phone-settings-android-code", code = code)
}

/// « LTE · 3 barres sur 4 ».
pub fn android_signal(network: &str, bars: u8) -> String {
    let network = match network.is_empty() {
        true => ANDROID_SIGNAL_MOBILE.get(),
        false => network,
    };
    crate::t!(
        "phone-settings-android-signal",
        network = network,
        bars = u32::from(bars)
    )
}

/// « Oublier « Galaxy S24 » ? … ».
pub fn android_forget_question(phone: &str) -> String {
    crate::t!("phone-settings-android-forget-question", phone = phone)
}

// Samsung's extras (lot AN-16, ADR 0079).
pub const ANDROID_SCREEN: Tr = Tr("phone-settings-android-screen");
pub const ANDROID_SCREEN_HELP: Tr = Tr("phone-settings-android-screen-help");
pub const ANDROID_SCREEN_SHOW: Tr = Tr("phone-settings-android-screen-show");
pub const ANDROID_SCREEN_WIRELESS: Tr = Tr("phone-settings-android-screen-wireless");
pub const ANDROID_SCREEN_WIRELESS_HELP: Tr = Tr("phone-settings-android-screen-wireless-help");
pub const ANDROID_SCREEN_DEVELOPER: Tr = Tr("phone-settings-android-screen-developer");
pub const ANDROID_SCREEN_MISSING: Tr = Tr("phone-settings-android-screen-missing");
pub const ANDROID_SCREEN_SHOWN: Tr = Tr("phone-settings-android-screen-shown");
pub const ANDROID_SAMSUNG: Tr = Tr("phone-settings-android-samsung");
pub const ANDROID_LIMITS: Tr = Tr("phone-settings-android-limits");
pub const ANDROID_LIMIT_LINES: [Tr; 5] = [
    Tr("phone-settings-android-limit-flow"),
    Tr("phone-settings-android-limit-apps"),
    Tr("phone-settings-android-limit-dex"),
    Tr("phone-settings-android-limit-notes"),
    Tr("phone-settings-android-limit-google"),
];
