//! iCloud (ADR 0077): the texts of the session service `sherlockos-icloud`, of Control Room's
//! « Compte Apple » and of Evidence's iCloud places. See `docs/icloud.md`.

use crate::i18n::Tr;

/// The application named by the service's notifications.
pub const APP: Tr = Tr("icloud-app");
/// The label of the session's item in the keyring (Seahorse shows it).
pub const KEYRING_LABEL: Tr = Tr("icloud-keyring-label");
/// The notification when the kept session cannot be renewed.
pub const NEEDS_PASSWORD: Tr = Tr("icloud-needs-password");
pub const NEEDS_PASSWORD_BODY: Tr = Tr("icloud-needs-password-body");
/// Its action.
pub const OPEN: Tr = Tr("icloud-open");

/// The folders of « Photos iCloud » (lot IC-09), as the Photos app names its library and its
/// media types.
pub const PHOTOS_LIBRARY: Tr = Tr("icloud-photos-library");
pub const PHOTOS_FAVORITES: Tr = Tr("icloud-photos-favorites");
pub const PHOTOS_VIDEOS: Tr = Tr("icloud-photos-videos");
pub const PHOTOS_LIVE: Tr = Tr("icloud-photos-live");
pub const PHOTOS_SCREENSHOTS: Tr = Tr("icloud-photos-screenshots");
pub const PHOTOS_PANORAMAS: Tr = Tr("icloud-photos-panoramas");
pub const PHOTOS_SLOW_MOTION: Tr = Tr("icloud-photos-slow-motion");
pub const PHOTOS_TIME_LAPSE: Tr = Tr("icloud-photos-time-lapse");
pub const PHOTOS_BURSTS: Tr = Tr("icloud-photos-bursts");
pub const PHOTOS_ALBUMS: Tr = Tr("icloud-photos-albums");
/// The photos Apple gives no date.
pub const PHOTOS_UNDATED: Tr = Tr("icloud-photos-undated");

/// The name of `month` (1 to 12), in a folder of « Photothèque ».
pub fn photos_month(month: u32) -> String {
    crate::t!("icloud-photos-month", month = month)
}

/// `icloud::Error::Indexing`: iCloud Photos is still indexing the library.
pub const ERROR_INDEXING: Tr = Tr("icloud-error-indexing");
