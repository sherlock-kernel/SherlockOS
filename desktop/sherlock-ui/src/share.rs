//! Files with Apple devices (ADR 0072, `docs/apple-devices.md`) and Android devices (ADR 0079,
//! `docs/android.md`): the texts of the sharing agent,
//! `sherlockos-share`, and of what shows it (the bar, Evidence, Control Room). Its sheets take
//! the password sheet's measures (`auth`) until lot UX-07 makes the sheet a component.

/// Whether « Envoyer à un appareil… » is offered (lots AD-06, AN-10 and AN-14): the sharing
/// agent's card can (`share_marker`, `$XDG_RUNTIME_DIR/sherlockos-share/available`), it sends
/// through Quick Share (`nearby` beside it, written while it runs), or a paired Android phone is
/// linked (`$XDG_RUNTIME_DIR/sherlockos-android/linked`). Read without waking anything.
pub fn send_offered(share_marker: &std::path::Path) -> bool {
    let phone = share_marker
        .parent()
        .and_then(std::path::Path::parent)
        .map(|runtime| runtime.join("sherlockos-android").join("linked"));
    share_marker.exists()
        || share_marker.with_file_name("nearby").exists()
        || phone.is_some_and(|phone| phone.exists())
}

/// Texts (`locales/<lang>/share.ftl`, ADR 0047).
pub mod text {
    use crate::i18n::Tr;

    /// The application the notifications come from.
    pub const APP: Tr = Tr("share-app");
    /// Files received: the summary, the button that shows them.
    pub fn received(count: usize) -> String {
        crate::t!("share-received", count = count)
    }
    pub const SHOW: Tr = Tr("share-show");
    /// Links received: the summary, and that they were not opened.
    pub fn links(count: usize) -> String {
        crate::t!("share-links", count = count)
    }
    pub const LINKS_NOT_OPENED: Tr = Tr("share-links-not-opened");
    /// More items than the notification lists.
    pub fn more(count: usize) -> String {
        crate::t!("share-more", count = count)
    }
    pub const FAILED: Tr = Tr("share-failed");
    pub const FAILED_BODY: Tr = Tr("share-failed-body");
    pub const NOT_STARTED: Tr = Tr("share-not-started");
    pub const NOT_STARTED_BODY: Tr = Tr("share-not-started-body");
    pub const INTERRUPTED: Tr = Tr("share-interrupted");
    pub const INTERRUPTED_BODY: Tr = Tr("share-interrupted-body");
    pub const WIFI_BACK: Tr = Tr("share-wifi-back");
    pub const WIFI_BACK_BODY: Tr = Tr("share-wifi-back-body");
    pub const WIFI_NOT_BACK: Tr = Tr("share-wifi-not-back");
    pub const WIFI_NOT_BACK_BODY: Tr = Tr("share-wifi-not-back-body");

    /// The sheet before a window that cuts the Wi-Fi, open for `minutes`.
    pub const CONFIRM_TITLE: Tr = Tr("share-confirm-title");
    pub fn confirm_body(minutes: u64) -> String {
        crate::t!("share-confirm-body", minutes = minutes)
    }
    pub const CANCEL: Tr = Tr("share-cancel");
    pub const ACTIVATE: Tr = Tr("share-activate");

    /// A request: who sends how many items; `sender` empty when the device gave no name.
    pub fn request_title(sender: &str, count: usize) -> String {
        let sender = if sender.is_empty() {
            SOMEONE.get()
        } else {
            sender
        };
        crate::t!("share-request-title", sender = sender, count = count)
    }
    pub const SOMEONE: Tr = Tr("share-request-someone");
    pub const WHERE: Tr = Tr("share-request-where");
    pub const NO_PREVIEW: Tr = Tr("share-no-preview");
    pub const REFUSE: Tr = Tr("share-refuse");
    pub const ACCEPT: Tr = Tr("share-accept");

    /// Stopping while a file is under way.
    pub const STOP_TITLE: Tr = Tr("share-stop-title");
    pub const STOP_BODY: Tr = Tr("share-stop-body");
    pub const CONTINUE: Tr = Tr("share-continue");
    pub const STOP: Tr = Tr("share-stop");

    /// The bar's tile and its line.
    pub const TILE: Tr = Tr("share-tile");
    pub const TILE_OFF: Tr = Tr("share-tile-off");
    pub const TILE_ASKING: Tr = Tr("share-tile-asking");
    pub const TILE_STARTING: Tr = Tr("share-tile-starting");
    pub fn tile_open(time: &str) -> String {
        crate::t!("share-tile-open", time = time)
    }
    pub const TILE_RECEIVING: Tr = Tr("share-tile-receiving");
    pub const TILE_RESTORING: Tr = Tr("share-tile-restoring");
    /// The bar's indicator while receiving is open; a click stops it.
    pub fn indicator(time: &str) -> String {
        crate::t!("share-indicator", time = time)
    }
    pub const INDICATOR_STARTING: Tr = Tr("share-indicator-starting");
    pub const INDICATOR_STOP: Tr = Tr("share-indicator-stop");
    /// The Wi-Fi's page and tile while a window cuts it.
    pub const WIFI_CUT: Tr = Tr("share-wifi-cut");
    pub const WIFI_CUT_SHORT: Tr = Tr("share-wifi-cut-short");

    /// Sending: the menus' entry, the picker, the progress, the notifications.
    pub const SEND_TO: Tr = Tr("share-send-to");
    pub fn send_title(count: usize) -> String {
        crate::t!("share-send-title", count = count)
    }
    pub const SEND_SEARCHING: Tr = Tr("share-send-searching");
    pub const SEND_NONE: Tr = Tr("share-send-none");
    pub const SEND_WIFI: Tr = Tr("share-send-wifi");
    pub const SEARCH_AGAIN: Tr = Tr("share-search-again");
    /// The Android phones in the picker (lot AN-10): looking for Apple devices would cut the
    /// Wi-Fi they need, so it waits for this button.
    pub const SEARCH_APPLE: Tr = Tr("share-search-apple");
    pub const SEARCH_APPLE_CUTS: Tr = Tr("share-search-apple-cuts");
    /// `name` empty when the device gave none.
    pub fn progress_title(name: &str) -> String {
        crate::t!("share-progress-title", name = named(name))
    }
    pub fn progress_waiting(name: &str) -> String {
        crate::t!("share-progress-waiting", name = named(name))
    }
    pub const PROGRESS_SENDING: Tr = Tr("share-progress-sending");
    pub fn sent(name: &str) -> String {
        crate::t!("share-sent", name = named(name))
    }
    pub const SENT_BODY: Tr = Tr("share-sent-body");
    pub fn declined(name: &str) -> String {
        crate::t!("share-declined", name = named(name))
    }
    pub const DECLINED_BODY: Tr = Tr("share-declined-body");
    pub const SEND_FAILED: Tr = Tr("share-send-failed");
    pub const SEND_FAILED_BODY: Tr = Tr("share-send-failed-body");
    pub const INDICATOR_SENDING: Tr = Tr("share-indicator-sending");

    /// Receiving from Android devices (lot AN-13): which devices when one card cannot do both.
    pub const CHOOSE_TITLE: Tr = Tr("share-choose-title");
    pub const CHOOSE_BODY: Tr = Tr("share-choose-body");
    pub const CHOOSE_ANDROID: Tr = Tr("share-choose-android");
    pub const CHOOSE_ANDROID_LINE: Tr = Tr("share-choose-android-line");
    pub const CHOOSE_APPLE: Tr = Tr("share-choose-apple");
    pub fn choose_apple_line(minutes: u64) -> String {
        crate::t!("share-choose-apple-line", minutes = minutes)
    }
    /// A Quick Share request: who sends (`sender` empty when hidden), its four digits.
    pub fn nearby_title(sender: &str, count: usize) -> String {
        let sender = if sender.is_empty() {
            NEARBY_SOMEONE.get()
        } else {
            sender
        };
        crate::t!("share-request-title", sender = sender, count = count)
    }
    pub const NEARBY_SOMEONE: Tr = Tr("share-nearby-someone");
    pub const CODE_CHECK: Tr = Tr("share-code-check");
    /// The QR code a phone scans to receive (lot AN-15).
    pub const CODE_ROW: Tr = Tr("share-code-row");
    pub const CODE_ROW_LINE: Tr = Tr("share-code-row-line");
    pub fn code_title(count: usize) -> String {
        crate::t!("share-code-title", count = count)
    }
    pub const CODE_HOW: Tr = Tr("share-code-how");
    pub const CODE_WAITING: Tr = Tr("share-code-waiting");
    pub const CODE_BACK: Tr = Tr("share-code-back");
    pub const TEXT_RECEIVED: Tr = Tr("share-text-received");
    pub const NO_ROOM: Tr = Tr("share-no-room");
    pub const NO_ROOM_BODY: Tr = Tr("share-no-room-body");

    /// A device's name, « Un appareil Apple » when it gave none.
    fn named(name: &str) -> &str {
        if name.is_empty() { SOMEONE.get() } else { name }
    }
}

/// The longest name of a request's item shown on one line, in characters.
pub const ITEM_LINE: usize = 48;
/// The items a request's sheet lists, at most; the others are counted.
pub const ITEMS_SHOWN: usize = 4;
/// The side of the preview on the sheet.
pub const PREVIEW: f32 = 128.0;
pub const PREVIEW_RADIUS: f32 = 10.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// Lot AN-14: Quick Share's marker offers the entry alone, as the card's and the phone's.
    #[test]
    fn sending_is_offered_by_any_of_the_three_markers() {
        let runtime = std::env::temp_dir().join(format!("share-offered-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&runtime);
        let share = runtime.join("sherlockos-share");
        std::fs::create_dir_all(&share).unwrap();
        let marker = share.join("available");
        assert!(!send_offered(&marker));
        std::fs::write(share.join("nearby"), b"").unwrap();
        assert!(send_offered(&marker));
        std::fs::remove_file(share.join("nearby")).unwrap();
        std::fs::write(&marker, b"").unwrap();
        assert!(send_offered(&marker));
        std::fs::remove_file(&marker).unwrap();
        std::fs::create_dir_all(runtime.join("sherlockos-android")).unwrap();
        std::fs::write(runtime.join("sherlockos-android").join("linked"), b"").unwrap();
        assert!(send_offered(&marker));
        let _ = std::fs::remove_dir_all(&runtime);
    }
}
