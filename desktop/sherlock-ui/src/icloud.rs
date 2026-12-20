//! iCloud (ADR 0077): the texts of the session service `sherlockos-icloud`, of Control Room's
//! « Compte Apple » and of Evidence's iCloud places. See `docs/icloud.md`.

use crate::i18n::Tr;

/// The application named by the service's notifications.
pub const APP: Tr = Tr("icloud-app");
/// The label of the session's item in the keyring (Seahorse shows it).
pub const KEYRING_LABEL: Tr = Tr("icloud-keyring-label");
/// The label of the app-specific password's item in the keyring (lot IC-11).
pub const KEYRING_DAV_LABEL: Tr = Tr("icloud-keyring-dav-label");
/// The notification when the kept session cannot be renewed.
pub const NEEDS_PASSWORD: Tr = Tr("icloud-needs-password");
pub const NEEDS_PASSWORD_BODY: Tr = Tr("icloud-needs-password-body");
/// Its action.
pub const OPEN: Tr = Tr("icloud-open");

// Control Room › Appareils Apple › « Compte Apple » (lot IC-05).

pub const ACCOUNT: Tr = Tr("icloud-account");
pub const ACCOUNT_ABOUT: Tr = Tr("icloud-account-about");
/// The search words of the card.
pub const ACCOUNT_WORDS: Tr = Tr("icloud-account-words");
pub const APPLE_ID: Tr = Tr("icloud-apple-id");
pub const PASSWORD: Tr = Tr("icloud-password");
pub const SIGN_IN: Tr = Tr("icloud-sign-in");
pub const SIGNING_IN: Tr = Tr("icloud-signing-in");
pub const PASSWORD_NOTE: Tr = Tr("icloud-password-note");
pub const CODE: Tr = Tr("icloud-code");
pub const CODE_DEVICE: Tr = Tr("icloud-code-device");
pub const CODE_CHOOSE: Tr = Tr("icloud-code-choose");
pub const CHECK_CODE: Tr = Tr("icloud-check-code");
pub const CANCEL: Tr = Tr("icloud-cancel");
pub const SIGNED_IN: Tr = Tr("icloud-signed-in");
pub const IN_EVIDENCE: Tr = Tr("icloud-in-evidence");
pub const OFFLINE: Tr = Tr("icloud-offline");
pub const SESSION_ENDED: Tr = Tr("icloud-session-ended");
pub const SIGN_OUT: Tr = Tr("icloud-sign-out");
pub const SIGN_OUT_ASK: Tr = Tr("icloud-sign-out-ask");
pub const RETRY: Tr = Tr("icloud-retry");
pub const NOT_RUNNING: Tr = Tr("icloud-not-running");
pub const STARTING: Tr = Tr("icloud-starting");
pub const NOT_KEPT: Tr = Tr("icloud-not-kept");

// ADP's approval on a trusted device (lot IC-10).

/// « Demander l'approbation sur l'iPhone ».
pub const APPROVE: Tr = Tr("icloud-approve");
/// The approval awaited: « Approuve la demande sur ton iPhone… », and what to do there.
pub const APPROVING: Tr = Tr("icloud-approving");
pub const APPROVING_NOTE: Tr = Tr("icloud-approving-note");
/// The other way out: ADP turned off.
pub const ADP_OFF: Tr = Tr("icloud-adp-off");

/// Whether an error of the service is ADP's, which the approval answers.
pub fn is_adp(id: &str) -> bool {
    matches!(id, "adp" | "adp-denied" | "adp-expired")
}

// « Calendriers et contacts » (lot IC-11).

pub const CALENDARS: Tr = Tr("icloud-calendars");
/// The search words of the row.
pub const CALENDARS_WORDS: Tr = Tr("icloud-calendars-words");
pub const CALENDARS_ABOUT: Tr = Tr("icloud-calendars-about");
/// The button that opens Apple's page of app-specific passwords.
pub const CALENDARS_CREATE: Tr = Tr("icloud-calendars-create");
pub const CALENDARS_FIELD: Tr = Tr("icloud-calendars-field");
pub const CALENDARS_CONNECT: Tr = Tr("icloud-calendars-connect");
pub const CALENDARS_CONNECTING: Tr = Tr("icloud-calendars-connecting");
pub const CALENDARS_READY: Tr = Tr("icloud-calendars-ready");
pub const CALENDARS_OFFLINE: Tr = Tr("icloud-calendars-offline");
pub const CALENDARS_DISCONNECT: Tr = Tr("icloud-calendars-disconnect");
/// Apple's page where app-specific passwords are made (« Connexion et sécurité »).
pub const APP_PASSWORDS_PAGE: &str = "https://account.apple.com/account/manage/section/security";

/// A calendar's colour as the service gives it (`#RRGGBB`), for its dot.
#[cfg(feature = "iced")]
pub fn calendar_color(hex: &str) -> Option<iced::Color> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some(iced::Color::from_rgb8(byte(0)?, byte(2)?, byte(4)?))
}

/// « Connecté, 2 calendriers ».
pub fn calendars_count(count: usize) -> String {
    crate::t!("icloud-calendars-count", count = count)
}

/// « Connecté, 3 calendriers · 214 contacts » (lot IC-12); the calendars alone without contacts.
pub fn calendars_and_contacts(calendars: usize, contacts: u32) -> String {
    match contacts {
        0 => calendars_count(calendars),
        _ => format!(
            "{} · {}",
            calendars_count(calendars),
            crate::t!("icloud-contacts-count", count = contacts)
        ),
    }
}

/// What an error of the calendars says (`dav::Data::error`); `None` for none.
pub fn calendars_error(id: &str) -> Option<&'static str> {
    match id {
        "wrong-password" => Some(Tr("icloud-calendars-error-wrong-password").get()),
        "revoked" => Some(Tr("icloud-calendars-error-revoked").get()),
        other => error(other),
    }
}

/// « Saisis le code à six chiffres envoyé par SMS au •• 42. »
pub fn code_sms(number: &str) -> String {
    crate::t!("icloud-code-sms", number = number)
}

/// The button that sends the code to `number` by text message.
pub fn sms_to(number: &str) -> String {
    crate::t!("icloud-sms-to", number = number)
}

/// What an error of the service (`icloud::Error::id`) says; `None` for none, or for one the
/// state already says (`needs-password`).
pub fn error(id: &str) -> Option<&'static str> {
    let text = match id {
        "wrong-password" => Tr("icloud-error-wrong-password"),
        "wrong-code" => Tr("icloud-error-wrong-code"),
        "code-expired" => Tr("icloud-error-code-expired"),
        "too-many-attempts" => Tr("icloud-error-too-many-attempts"),
        "locked" => Tr("icloud-error-locked"),
        "security-key" => Tr("icloud-error-security-key"),
        "refused" => Tr("icloud-error-refused"),
        "offline" => Tr("icloud-error-offline"),
        "terms" => Tr("icloud-error-terms"),
        "web-access-off" => Tr("icloud-error-web-access-off"),
        "adp" => Tr("icloud-error-adp"),
        "adp-denied" => Tr("icloud-error-adp-denied"),
        "adp-expired" => Tr("icloud-error-adp-expired"),
        "indexing" => ERROR_INDEXING,
        "not-signing-in" => Tr("icloud-error-not-signing-in"),
        "" | "needs-password" => return None,
        _ => Tr("icloud-error-unexpected"),
    };
    Some(text.get())
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_of_the_service_is_said() {
        for id in [
            "wrong-password",
            "wrong-code",
            "code-expired",
            "too-many-attempts",
            "locked",
            "security-key",
            "refused",
            "offline",
            "terms",
            "web-access-off",
            "adp",
            "adp-denied",
            "adp-expired",
            "not-signing-in",
            "unexpected",
            "something-new",
        ] {
            let said = error(id).unwrap_or_default();
            assert!(
                !said.is_empty() && !said.starts_with("icloud-"),
                "{id}: {said}"
            );
        }
        assert_eq!(error(""), None);
        for id in [
            "wrong-password",
            "revoked",
            "refused",
            "offline",
            "unexpected",
        ] {
            let said = calendars_error(id).unwrap_or_default();
            assert!(!said.is_empty() && !said.starts_with("icloud-"), "{id}");
        }
        assert_ne!(calendars_error("wrong-password"), error("wrong-password"));
        assert_eq!(calendars_error(""), None);
        assert_eq!(error("needs-password"), None);
        assert!(is_adp("adp-expired") && !is_adp("web-access-off"));
        for text in [APPROVE, APPROVING, APPROVING_NOTE, ADP_OFF] {
            assert!(!text.get().starts_with("icloud-"));
        }
    }
}
