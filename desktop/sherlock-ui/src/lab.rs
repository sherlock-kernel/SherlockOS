//! The Lab (lot L-10): its sizes, styles and texts. The Labo board
//! (`docs/design/planches/Labo.dc.html`, `LaboClair.dc.html`) draws it: the sections on the
//! left over the card of Docker's engine, the section open on the right under its title. Only
//! the sections that do something are shown: « Conteneurs » first (lot L-11). See
//! `docs/lab.md`.

use crate::i18n::Tr;

/// Default size of the window.
pub const WINDOW: (f32, f32) = (1180.0, 720.0);
/// The sections' column, as the board draws it: its width and padding (vertical, horizontal).
pub const SIDEBAR_WIDTH: f32 = 208.0;
pub const SIDEBAR_PADDING: (f32, f32) = (16.0, 10.0);
/// The section open: its padding (vertical, horizontal), and the gap under its title.
pub const PAGE_PADDING: (f32, f32) = (22.0, 24.0);
pub const PAGE_GAP: f32 = 20.0;
/// The card of the engine at the foot of the sections: its padding and radius.
pub const ENGINE_PADDING: f32 = 12.0;
pub const ENGINE_RADIUS: f32 = 12.0;
/// The dot of a state: the engine's, a container's.
pub const DOT: f32 = 8.0;
/// The widest a notice of the engine grows.
pub const NOTICE_MAX_WIDTH: f32 = 560.0;

/// The texts of the Lab (`lab.ftl`).
pub mod text {
    use super::Tr;

    pub const APP_NAME: Tr = Tr("lab-name");
    pub const TAGLINE: Tr = Tr("lab-tagline");
    pub const MINIMIZE: Tr = Tr("lab-minimize");
    pub const MAXIMIZE: Tr = Tr("lab-maximize");
    pub const CLOSE: Tr = Tr("lab-close");
    pub const CONTAINERS: Tr = Tr("lab-containers");
    pub const CONTAINERS_LINE: Tr = Tr("lab-containers-line");
    /// Docker's engine: the card's title, its states, and what to do for each.
    pub const DOCKER: Tr = Tr("lab-docker");
    pub const DOCKER_READING: Tr = Tr("lab-docker-reading");
    pub const ENGINE_RUNNING: Tr = Tr("lab-engine-running");
    pub const ENGINE_ABSENT: Tr = Tr("lab-engine-absent");
    pub const ENGINE_STOPPED: Tr = Tr("lab-engine-stopped");
    pub const ENGINE_DENIED: Tr = Tr("lab-engine-denied");
    pub const DOCKER_ABSENT: Tr = Tr("lab-docker-absent");
    pub const DOCKER_ABSENT_LINE: Tr = Tr("lab-docker-absent-line");
    pub const DOCKER_STOPPED: Tr = Tr("lab-docker-stopped");
    pub const DOCKER_STOPPED_LINE: Tr = Tr("lab-docker-stopped-line");
    pub const DOCKER_DENIED: Tr = Tr("lab-docker-denied");
    pub const START_DOCKER: Tr = Tr("lab-start-docker");
    pub const STARTING: Tr = Tr("lab-starting");
    pub const START_REFUSED: Tr = Tr("lab-start-refused");

    /// « Docker 29.1.0 est en marche. »
    pub fn docker_running(version: &str) -> String {
        crate::t!("lab-docker-running", version = version)
    }

    /// What to do when the socket is closed to `user`: the group, and the login after.
    pub fn docker_denied_line(user: &str) -> String {
        crate::t!("lab-docker-denied-line", user = user)
    }
}

#[cfg(feature = "iced")]
pub use styles::*;

#[cfg(feature = "iced")]
mod styles {
    use iced::widget::container;
    use iced::{Background, Color, Theme, border};

    use crate::{metrics, theme};

    /// The card of the engine: the soft accent, as the board's « Docker natif ».
    pub fn engine(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.accent_soft.into())),
            border: border::width(metrics::BORDER_WIDTH)
                .color(p.accent_border)
                .rounded(super::ENGINE_RADIUS),
            text_color: Some(p.text_primary.into()),
            ..container::Style::default()
        }
    }

    /// A state's dot, in `tint`.
    pub fn dot(tint: Color) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(tint)),
            border: border::rounded(super::DOT / 2.0),
            ..container::Style::default()
        }
    }

    /// The hairline between the sections and the section open.
    pub fn divider(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.divider.into())),
            ..container::Style::default()
        }
    }
}
