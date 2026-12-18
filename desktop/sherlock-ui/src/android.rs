//! Android phones through KDE Connect (ADR 0079): the texts of the service `sherlockos-android`.

use crate::i18n::Tr;

/// The pairing a phone asks: its title takes the phone's name (`android-pair-asked`), its body
/// the eight characters (`android-pair-asked-body`).
pub const PAIR_ACCEPT: Tr = Tr("android-pair-accept");
pub const PAIR_REFUSE: Tr = Tr("android-pair-refuse");
/// The keyring's item of the computer's key; a phone's takes its name (`android-keyring-phone`).
pub const KEYRING_OWN: Tr = Tr("android-keyring-own");

/// Files with the phone (lot AN-10): the notifications' titles and buttons. Those with the
/// phone's name: `android-sending`, `android-sent`, `android-send-failed`; with the file's:
/// `android-receive-failed-body`.
pub const RECEIVING: Tr = Tr("android-receiving");
pub const FILE_RECEIVED: Tr = Tr("android-file-received");
pub const TEXT_RECEIVED: Tr = Tr("android-text-received");
pub const LINK_RECEIVED: Tr = Tr("android-link-received");
pub const OPEN_LINK: Tr = Tr("android-open-link");
pub const SHOW_IN_EVIDENCE: Tr = Tr("android-show");
pub const RECEIVE_FAILED: Tr = Tr("android-receive-failed");
pub const SEND_FAILED_BODY: Tr = Tr("android-send-failed-body");
/// The name of a file the phone sent without one.
pub const FILE: Tr = Tr("android-file");

/// What an MMS without text shows in the list of conversations (lot AN-08).
pub const SMS_PHOTO: Tr = Tr("android-sms-photo");
pub const SMS_VIDEO: Tr = Tr("android-sms-video");
pub const SMS_AUDIO: Tr = Tr("android-sms-audio");
pub const SMS_ATTACHMENT: Tr = Tr("android-sms-attachment");

/// « 3 fichiers ».
pub fn files(count: usize) -> String {
    crate::t!("android-files", count = count)
}
/// A call of the Android phone that rings (lot AN-09): its button, and what it says once
/// pressed.
pub const CALL_SILENCE: Tr = Tr("android-call-silence");
pub const CALL_SILENCED: Tr = Tr("android-call-silenced");
