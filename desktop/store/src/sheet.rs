//! An application's sheet (lot ST-05): which of its sources it shows and installs from, and what
//! is read for it off the interface thread: its Flatpak's sandbox, its screenshots.

use app_catalog::{App, Source};

use crate::sandbox::Sandbox;
use crate::screenshots::Drawn;
use crate::settings::Settings;

/// Something read for the sheet.
#[derive(Debug, Clone)]
pub enum Reading<T> {
    /// Asked, not there yet.
    Asked,
    Read(T),
    /// It could not be read.
    Missing,
}

impl<T> From<Option<T>> for Reading<T> {
    fn from(read: Option<T>) -> Self {
        match read {
            Some(read) => Self::Read(read),
            None => Self::Missing,
        }
    }
}

/// The sheet open.
#[derive(Debug, Clone)]
pub struct Sheet {
    /// The application's AppStream id.
    pub id: String,
    /// The offer shown: its place in the application's `offers`.
    pub offer: usize,
    /// What the Flatpak's sandbox lets it reach; none for a package.
    pub sandbox: Option<Reading<Sandbox>>,
    /// The screenshots, by their address, in their order.
    pub shots: Vec<(String, Reading<Drawn>)>,
}

impl Sheet {
    /// The sheet of `app`, on the offer `default_offer` chooses.
    pub fn new(app: &App, settings: &Settings) -> Self {
        Self {
            id: app.id().to_owned(),
            offer: default_offer(app, settings),
            sandbox: None,
            shots: Vec::new(),
        }
    }
}

/// The offer a sheet opens on: the one installed; else Flathub when the user chose it for this
/// application; else the first that can be installed, Arch first (ADR 0065); else the first.
pub fn default_offer(app: &App, settings: &Settings) -> usize {
    let place = |wanted: fn(&Source) -> bool| {
        app.offers
            .iter()
            .position(|offer| wanted(&offer.component.source))
    };
    if let Some(installed) = app.offers.iter().position(|o| o.installed.is_some()) {
        return installed;
    }
    if settings.flathub.contains(app.id())
        && let Some(flathub) = place(|s| matches!(s, Source::Flathub))
    {
        return flathub;
    }
    place(|s| !matches!(s, Source::SherlockOs)).unwrap_or(0)
}

/// The offers one can choose between on a sheet: Arch's and Flathub's, when it has both and
/// neither is installed (the installed one is the sheet's).
pub fn choices(app: &App) -> Vec<usize> {
    if app.installed().is_some() {
        return Vec::new();
    }
    let choices: Vec<usize> = app
        .offers
        .iter()
        .enumerate()
        .filter(|(_, o)| !matches!(o.component.source, Source::SherlockOs))
        .map(|(place, _)| place)
        .collect();
    if choices.len() > 1 {
        choices
    } else {
        Vec::new()
    }
}
