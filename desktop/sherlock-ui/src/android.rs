//! Android phones through KDE Connect (ADR 0079): the texts of the service `sherlockos-android`.

use crate::i18n::Tr;

/// The pairing a phone asks: its title takes the phone's name (`android-pair-asked`), its body
/// the eight characters (`android-pair-asked-body`).
pub const PAIR_ACCEPT: Tr = Tr("android-pair-accept");
pub const PAIR_REFUSE: Tr = Tr("android-pair-refuse");
/// The keyring's item of the computer's key; a phone's takes its name (`android-keyring-phone`).
pub const KEYRING_OWN: Tr = Tr("android-keyring-own");
