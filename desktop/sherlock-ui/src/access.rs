//! The access sheet (lot UX-07a): what an application is allowed when it asks for the
//! microphone, the camera, the speakers or the position through the portal
//! (`org.freedesktop.impl.portal.Access`). Until this lot GTK's backend drew that question in
//! a GTK dialog; the portal (`sherlock-portal --ask`) now draws it as the password sheet is
//! drawn: a sheet of glass over a veil, who asks, what, and two buttons.
//!
//! Its measures are the password sheet's (`auth`). See `docs/portal.md`.

use std::time::Duration;

use crate::icon::Icon;

pub use crate::auth::{
    CLOSE, CLOSE_SCALE, GAP, ICON, LOCK_GLYPH as GLYPH, OPEN_SCALE, OPEN_SPRING, PADDING,
    PRECISION, ROOM, TITLE_GAP, WIDTH,
};

/// How long the sheet shows before its buttons answer: a click or a key already on its way
/// when it appears allows nothing and refuses nothing (the consent window's delay).
pub const ARMING: Duration = crate::consent::ARMING;

/// The longest text shown of what the portal says itself, in characters.
pub const MAX_TEXT: usize = 300;

/// What is asked, told from the icon the portal names: its own sentences come in the words
/// and the voice of another project, ours are used for what we know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Microphone,
    Camera,
    Speakers,
    Location,
    /// The user's name and picture, asked through the portal's `Account` (lot UX-07b). No
    /// icon of the portal says it: the account backend names it itself.
    Account,
    /// Anything else: the portal's own title and text are shown.
    Other,
}

impl Kind {
    /// From the name of the icon `xdg-desktop-portal` gives with its question.
    pub fn of(icon: &str) -> Self {
        match icon.trim_end_matches("-symbolic") {
            "audio-input-microphone" => Self::Microphone,
            "camera-web" | "camera-video" | "camera-photo" => Self::Camera,
            "audio-speakers" => Self::Speakers,
            "find-location" | "location-services-active" => Self::Location,
            _ => Self::Other,
        }
    }

    /// The name the portal's picker and its sheet give each other.
    pub fn name(self) -> &'static str {
        match self {
            Self::Microphone => "microphone",
            Self::Camera => "camera",
            Self::Speakers => "speakers",
            Self::Location => "location",
            Self::Account => "account",
            Self::Other => "other",
        }
    }

    pub fn named(name: &str) -> Self {
        [
            Self::Microphone,
            Self::Camera,
            Self::Speakers,
            Self::Location,
            Self::Account,
        ]
        .into_iter()
        .find(|kind| kind.name() == name)
        .unwrap_or(Self::Other)
    }

    /// The glyph in the disc at the top of the sheet.
    pub fn glyph(self) -> Icon {
        match self {
            Self::Microphone => Icon::Microphone,
            Self::Camera => Icon::Video,
            Self::Speakers => Icon::Sound,
            Self::Location => Icon::Globe,
            Self::Account => Icon::Person,
            Self::Other => Icon::Shield,
        }
    }
}

/// Texts (`locales/<lang>/access.ftl`, ADR 0047).
pub mod text {
    use super::Kind;
    use crate::i18n::Tr;

    pub const ALLOW: Tr = Tr("access-allow");
    pub const DENY: Tr = Tr("access-deny");
    /// When the application gives no name.
    pub const SOME_APP: Tr = Tr("access-some-app");
    /// The title of a question the portal gives none for.
    pub const TITLE: Tr = Tr("access-title");

    /// Our title for `kind`; none for a question we have no words for.
    pub fn title(kind: Kind) -> Option<Tr> {
        match kind {
            Kind::Microphone => Some(Tr("access-microphone")),
            Kind::Camera => Some(Tr("access-camera")),
            Kind::Speakers => Some(Tr("access-speakers")),
            Kind::Location => Some(Tr("access-location")),
            Kind::Account => Some(Tr("access-account")),
            Kind::Other => None,
        }
    }

    /// The label of the button that says yes: « Partager » for the account's information,
    /// « Autoriser » for the rest.
    pub fn allow(kind: Kind) -> Tr {
        match kind {
            Kind::Account => Tr("access-share"),
            _ => ALLOW,
        }
    }

    /// « Sera partagé : Camille Martin (camille) »: who the application is told.
    pub fn shared(name: &str) -> String {
        crate::t!("access-account-shared", name = name)
    }

    /// What the application says it asks for, in its own words, said as its own.
    pub fn reason(reason: &str) -> String {
        crate::t!("access-account-reason", reason = reason)
    }

    /// Our sentence for `kind`, naming the application.
    pub fn needed(kind: Kind, app: &str) -> Option<String> {
        match kind {
            Kind::Microphone => Some(crate::t!("access-needed-microphone", app = app)),
            Kind::Camera => Some(crate::t!("access-needed-camera", app = app)),
            Kind::Speakers => Some(crate::t!("access-needed-speakers", app = app)),
            Kind::Location => Some(crate::t!("access-needed-location", app = app)),
            Kind::Account => Some(crate::t!("access-needed-account", app = app)),
            Kind::Other => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_comes_from_the_icon_the_portal_names() {
        assert_eq!(
            Kind::of("audio-input-microphone-symbolic"),
            Kind::Microphone
        );
        assert_eq!(Kind::of("camera-web-symbolic"), Kind::Camera);
        assert_eq!(Kind::of("audio-speakers-symbolic"), Kind::Speakers);
        assert_eq!(Kind::of("find-location-symbolic"), Kind::Location);
        assert_eq!(Kind::of(""), Kind::Other);
        assert_eq!(Kind::of("preferences-desktop-wallpaper"), Kind::Other);
        for kind in [
            Kind::Microphone,
            Kind::Camera,
            Kind::Speakers,
            Kind::Location,
            Kind::Account,
            Kind::Other,
        ] {
            assert_eq!(Kind::named(kind.name()), kind);
        }
        // No icon of the portal means the account: its own backend names it.
        assert_eq!(Kind::of("avatar-default-symbolic"), Kind::Other);
        assert_eq!(Kind::named("anything"), Kind::Other);
    }
}
