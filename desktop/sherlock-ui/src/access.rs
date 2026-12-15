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

/// « Ouvrir avec » (lot UX-07c): the side of an application's icon in the list, the room
/// around a row, a row's height with it, and the most rows shown before the list scrolls.
pub const CHOICE_ICON: f32 = 28.0;
pub const CHOICE_PADDING: f32 = 6.0;
pub const CHOICE_HEIGHT: f32 = CHOICE_ICON + 2.0 * CHOICE_PADDING;
pub const CHOICES_SHOWN: usize = 6;
/// The most applications the list holds.
pub const MAX_CHOICES: usize = 48;

/// The height of the list of `count` applications: every row up to `CHOICES_SHOWN`.
pub fn choices_height(count: usize) -> f32 {
    let rows = count.clamp(1, CHOICES_SHOWN) as f32;
    rows * CHOICE_HEIGHT + (rows - 1.0) * crate::metrics::GAP_TIGHT
}

/// Where the list scrolls to for the row `selected` of `count` to show, about its middle.
pub fn choices_scroll(selected: usize, count: usize) -> f32 {
    let step = CHOICE_HEIGHT + crate::metrics::GAP_TIGHT;
    let shown = choices_height(count);
    let all = count as f32 * step - crate::metrics::GAP_TIGHT;
    (selected as f32 * step - (shown - CHOICE_HEIGHT) / 2.0).clamp(0.0, (all - shown).max(0.0))
}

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
    /// « Ouvrir avec »: the application that opens a file or a link, asked through the
    /// portal's `AppChooser` (lot UX-07c). Its own backend names it.
    Open,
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
            Self::Open => "open",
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
            Self::Open,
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
            Self::Open => Icon::Grid,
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
            Kind::Open => Some(Tr("access-open")),
            Kind::Other => None,
        }
    }

    /// The label of the button that says yes: « Partager » for the account's information,
    /// « Autoriser » for the rest.
    pub fn allow(kind: Kind) -> Tr {
        match kind {
            Kind::Account => Tr("access-share"),
            Kind::Open => Tr("access-open-action"),
            _ => ALLOW,
        }
    }

    /// The label of the button that says no: « Annuler » for a choice, « Refuser » for a
    /// permission.
    pub fn deny(kind: Kind) -> Tr {
        match kind {
            Kind::Open => Tr("access-cancel"),
            _ => DENY,
        }
    }

    /// « Choisis l'application qui ouvre « rapport.pdf ». », or the same without a name.
    pub fn open_what(name: &str) -> String {
        match name.is_empty() {
            true => Tr("access-needed-open-plain").get().to_owned(),
            false => crate::t!("access-needed-open", name = name),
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
            // What is opened is named, not who asks: `open_what`.
            Kind::Open | Kind::Other => None,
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
            Kind::Open,
            Kind::Other,
        ] {
            assert_eq!(Kind::named(kind.name()), kind);
        }
        // No icon of the portal means the account: its own backend names it.
        assert_eq!(Kind::of("avatar-default-symbolic"), Kind::Other);
        assert_eq!(Kind::named("anything"), Kind::Other);
    }

    #[test]
    fn the_list_of_applications_grows_to_six_rows_then_scrolls_to_the_chosen_one() {
        let step = CHOICE_HEIGHT + crate::metrics::GAP_TIGHT;
        assert_eq!(choices_height(1), CHOICE_HEIGHT);
        assert_eq!(choices_height(3), 3.0 * step - crate::metrics::GAP_TIGHT);
        assert_eq!(choices_height(40), choices_height(CHOICES_SHOWN));
        // A list that shows whole never scrolls.
        for selected in 0..6 {
            assert_eq!(choices_scroll(selected, 6), 0.0);
        }
        // A longer one: the first rows at the top, the last at the bottom, never beyond.
        assert_eq!(choices_scroll(0, 20), 0.0);
        let end = 20.0 * step - crate::metrics::GAP_TIGHT - choices_height(20);
        assert_eq!(choices_scroll(19, 20), end);
        let middle = choices_scroll(10, 20);
        assert!(middle > 0.0 && middle < end, "{middle}");
        // The chosen row is inside what shows.
        assert!(10.0 * step >= middle && 11.0 * step <= middle + choices_height(20) + 1.0);
    }
}
