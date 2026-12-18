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
