//! Phone Link (ADR 0078): the texts of `sherlockos-phone`'s notifications, of « Téléphone » and
//! of Control Room's « Téléphone » page. See `docs/phone.md`.

use crate::i18n::Tr;

/// The application named by a message's notification.
pub const MESSAGES: Tr = Tr("phone-messages");
/// The button of a message's notification, which opens its conversation.
pub const REPLY: Tr = Tr("phone-reply");
/// A message without a number.
pub const UNKNOWN: Tr = Tr("phone-unknown");
/// The application named by a call's notification.
pub const PHONE: Tr = Tr("phone-app");
/// A ringing call's notification.
pub const INCOMING_CALL: Tr = Tr("phone-incoming-call");
/// Its buttons.
pub const ANSWER: Tr = Tr("phone-answer");
pub const DECLINE: Tr = Tr("phone-decline");
/// A call without a number.
pub const HIDDEN_NUMBER: Tr = Tr("phone-hidden-number");

/// The texts of « Téléphone », the application (lot PL-07, `desktop/phone-app`).
pub mod app {
    use crate::i18n::Tr;

    /// The window's name, and its line in the title bar.
    pub const NAME: Tr = Tr("phone-app-name");
    pub const TAGLINE: Tr = Tr("phone-app-tagline");
    /// The window's buttons.
    pub const MINIMIZE: Tr = Tr("phone-app-minimize");
    pub const MAXIMIZE: Tr = Tr("phone-app-maximize");
    pub const CLOSE: Tr = Tr("phone-app-close");
    /// The sections, and their shortcuts in the tooltips.
    pub const MESSAGES: Tr = Tr("phone-app-messages");
    pub const CALLS: Tr = Tr("phone-app-calls");
    pub const CONTACTS: Tr = Tr("phone-app-contacts");
    pub const KEY_SECTIONS: [Tr; 3] = [
        Tr("phone-app-key-section-1"),
        Tr("phone-app-key-section-2"),
        Tr("phone-app-key-section-3"),
    ];
    /// Control Room's page, at the foot of the column and in the empty states.
    pub const SETTINGS: Tr = Tr("phone-app-settings");
    pub const OPEN_SETTINGS: Tr = Tr("phone-app-open-settings");
    /// The phone's card: its name and state. Its battery is the desktop's « Batteries »'.
    pub const IPHONE: Tr = Tr("phone-app-iphone");
    pub const READING: Tr = Tr("phone-app-reading");
    pub const CONNECTED: Tr = Tr("phone-app-connected");
    pub const NOT_CONNECTED: Tr = Tr("phone-app-not-connected");
    pub const STATE_ABSENT: Tr = Tr("phone-app-state-absent");
    pub const STATE_NO_PHONE: Tr = Tr("phone-app-state-no-phone");
    /// What keeps the phone away: no service, no phone chosen, the phone not connected.
    pub const ABSENT: Tr = Tr("phone-app-absent");
    pub const ABSENT_LINE: Tr = Tr("phone-app-absent-line");
    pub const NO_PHONE: Tr = Tr("phone-app-no-phone");
    pub const NO_PHONE_LINE: Tr = Tr("phone-app-no-phone-line");
    pub const AWAY_LINE: Tr = Tr("phone-app-away-line");
    /// The state of a part that does not work.
    pub const OFF_LINE: Tr = Tr("phone-app-off-line");
    pub const UNAVAILABLE_LINE: Tr = Tr("phone-app-unavailable-line");
    pub const MESSAGES_OFF: Tr = Tr("phone-app-messages-off");
    pub const CALLS_OFF: Tr = Tr("phone-app-calls-off");
    pub const CONTACTS_OFF: Tr = Tr("phone-app-contacts-off");
    pub const MESSAGES_UNAVAILABLE: Tr = Tr("phone-app-messages-unavailable");
    pub const CALLS_UNAVAILABLE: Tr = Tr("phone-app-calls-unavailable");
    pub const CALLS_UNAVAILABLE_LINE: Tr = Tr("phone-app-calls-unavailable-line");
    pub const CONTACTS_UNAVAILABLE: Tr = Tr("phone-app-contacts-unavailable");
    pub const CONTACTS_REFUSED: Tr = Tr("phone-app-contacts-refused");
    pub const CONTACTS_REFUSED_LINE: Tr = Tr("phone-app-contacts-refused-line");
    pub const MESSAGES_WAITING: Tr = Tr("phone-app-messages-waiting");
    pub const MESSAGES_WAITING_LINE: Tr = Tr("phone-app-messages-waiting-line");
    pub const CALLS_WAITING: Tr = Tr("phone-app-calls-waiting");
    pub const CALLS_WAITING_LINE: Tr = Tr("phone-app-calls-waiting-line");
    pub const CONTACTS_WAITING: Tr = Tr("phone-app-contacts-waiting");
    pub const CONTACTS_WAITING_LINE: Tr = Tr("phone-app-contacts-waiting-line");
    /// « Messages »: the list, the conversation, the reply.
    pub const NEW_MESSAGE: Tr = Tr("phone-app-new-message");
    pub const NO_CONVERSATION: Tr = Tr("phone-app-no-conversation");
    /// iOS' limits (docs/phone.md), said where they matter.
    pub const LIMITS_SHORT: Tr = Tr("phone-app-limits-short");
    pub const LIMITS: Tr = Tr("phone-app-limits");
    pub const LIMITS_THREAD: Tr = Tr("phone-app-limits-thread");
    pub const LIMITS_GROUP: Tr = Tr("phone-app-limits-group");
    pub const CHOOSE: Tr = Tr("phone-app-choose");
    pub const WRITE: Tr = Tr("phone-app-write");
    pub const SEND: Tr = Tr("phone-app-send");
    pub const SENDING: Tr = Tr("phone-app-sending");
    pub const SENT: Tr = Tr("phone-app-sent");
    pub const FAILED: Tr = Tr("phone-app-failed");
    pub const RETRY: Tr = Tr("phone-app-retry");
    pub const SEND_INVALID: Tr = Tr("phone-app-send-invalid");
    pub const SEND_SILENT: Tr = Tr("phone-app-send-silent");
    /// « Nouveau message »: the recipient.
    pub const TO: Tr = Tr("phone-app-to");
    pub const TO_PLACEHOLDER: Tr = Tr("phone-app-to-placeholder");
    pub const UNCHOOSE: Tr = Tr("phone-app-unchoose");
    pub const TYPE_NUMBER: Tr = Tr("phone-app-type-number");
    /// When a message came.
    pub const YESTERDAY: Tr = Tr("phone-app-yesterday");
    /// « Appels »: the keypad, the call under way.
    pub const CALL: Tr = Tr("phone-app-call");
    pub const NUMBER_PLACEHOLDER: Tr = Tr("phone-app-number-placeholder");
    pub const ERASE: Tr = Tr("phone-app-erase");
    pub const NO_HISTORY: Tr = Tr("phone-app-no-history");
    pub const DIAL_INVALID: Tr = Tr("phone-app-dial-invalid");
    pub const DIAL_SILENT: Tr = Tr("phone-app-dial-silent");
    pub const INCOMING: Tr = Tr("phone-app-incoming");
    pub const DIALING: Tr = Tr("phone-app-dialing");
    pub const ALERTING: Tr = Tr("phone-app-alerting");
    pub const ACTIVE: Tr = Tr("phone-app-active");
    pub const HELD: Tr = Tr("phone-app-held");
    pub const ENDED: Tr = Tr("phone-app-ended");
    pub const ANSWER: Tr = Tr("phone-app-answer");
    pub const DECLINE: Tr = Tr("phone-app-decline");
    pub const HANG_UP: Tr = Tr("phone-app-hang-up");
    pub const MUTE: Tr = Tr("phone-app-mute");
    pub const KEYPAD: Tr = Tr("phone-app-keypad");
    pub const AUDIO_HERE: Tr = Tr("phone-app-audio-here");
    pub const TONES: Tr = Tr("phone-app-tones");
    pub const SHOW_CALL: Tr = Tr("phone-app-show-call");
    pub const CALL_SILENT: Tr = Tr("phone-app-call-silent");
    /// « Contacts ».
    pub const SEARCH: Tr = Tr("phone-app-search");
    pub const CONTACTS_NOTE: Tr = Tr("phone-app-contacts-note");
    pub const NO_CONTACT: Tr = Tr("phone-app-no-contact");
    pub const CONTACTS_NONE: Tr = Tr("phone-app-contacts-none");
    pub const PHONE_LABEL: Tr = Tr("phone-app-phone-label");
    pub const EMAIL_LABEL: Tr = Tr("phone-app-email-label");
    pub const WRITE_EMAIL: Tr = Tr("phone-app-write-email");
    pub const MESSAGE: Tr = Tr("phone-app-message");

    /// The Android phone (lot AN-08): its words where the iPhone's say iOS' limits. The note
    /// of the phone away takes its name (`phone-app-android-away-note`).
    pub const TAGLINE_ANDROID: Tr = Tr("phone-app-tagline-android");
    pub const ANDROID_AWAY_LINE: Tr = Tr("phone-app-android-away-line");
    pub const ANDROID_MESSAGES_WAITING: Tr = Tr("phone-app-android-messages-waiting");
    pub const ANDROID_MESSAGES_WAITING_LINE: Tr = Tr("phone-app-android-messages-waiting-line");
    pub const ANDROID_CONTACTS_WAITING: Tr = Tr("phone-app-android-contacts-waiting");
    pub const ANDROID_CONTACTS_WAITING_LINE: Tr = Tr("phone-app-android-contacts-waiting-line");
    pub const ANDROID_CALLS: Tr = Tr("phone-app-android-calls");
    pub const ANDROID_CALLS_LINE: Tr = Tr("phone-app-android-calls-line");
    pub const ANDROID_NO_CONVERSATION: Tr = Tr("phone-app-android-no-conversation");
    pub const ANDROID_HISTORY: Tr = Tr("phone-app-android-history");
    pub const ANDROID_TYPE_NUMBER: Tr = Tr("phone-app-android-type-number");
    pub const ANDROID_CONTACTS_NOTE: Tr = Tr("phone-app-android-contacts-note");
    /// An MMS's file saved into « Téléchargements », and why it was not asked.
    pub const SAVE: Tr = Tr("phone-app-save");
    pub const SAVE_SILENT: Tr = Tr("phone-app-save-silent");
    /// The Android phone's calls since it was linked (lot AN-09), beside the keypad.
    pub const RECENT: Tr = Tr("phone-app-recent");
    pub const RECENT_NOTE: Tr = Tr("phone-app-recent-note");
    pub const RECENT_NONE: Tr = Tr("phone-app-recent-none");
    /// What a call of the session was.
    pub const MISSED: Tr = Tr("phone-app-missed");
    pub const RECEIVED: Tr = Tr("phone-app-received");
    pub const DIALLED: Tr = Tr("phone-app-dialled");
    /// The Android phone's call that rings: its ringer muted, then said so.
    pub const SILENCE: Tr = Tr("phone-app-silence");
    pub const SILENCED: Tr = Tr("phone-app-silenced");
    /// The Android phone's call under way, as KDE Connect says it.
    pub const ON_PHONE: Tr = Tr("phone-app-on-phone");
    /// KDE Connect cannot answer: how to.
    pub const ANSWER_ON_PHONE: Tr = Tr("phone-app-answer-on-phone");
}
