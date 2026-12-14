//! An application's sheet (lot ST-05): which of its sources it shows and installs from, and what
//! is read for it off the interface thread: its Flatpak's sandbox, its screenshots.

use app_catalog::{App, Source};

use crate::apply::{Failure, Step};
use crate::plan::{Plan, PlanError, Verb};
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
    /// The plan of the offer shown (lot ST-05b): to install it, or to remove it when it is
    /// installed. None for what the store never installs nor removes.
    pub plan: Option<Reading<Result<Plan, PlanError>>>,
    /// A removed Flatpak's data, `~/.var/app/<id>`, and its size, when there is any.
    pub data: Option<(std::path::PathBuf, u64)>,
    /// The box's label, with the data's size.
    pub data_label: String,
    /// The removal's box: delete its data too. Unchecked.
    pub delete_data: bool,
    /// NetworkManager says the computer is offline.
    pub offline: bool,
    pub action: Action,
}

/// Where the sheet's installation or removal is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Idle,
    /// « Installer » or « Retirer » clicked: the plan shown under it, to confirm.
    Asked,
    /// Confirmed: the unit asked of systemd, polkit asking the password.
    Starting(Running),
    /// The unit started: its run followed in the state.
    Running(Running),
    /// Over, as the verb says.
    Done(Verb),
    Failed(Problem),
}

/// A run followed: what it is, and the state as it was before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub verb: Verb,
    /// `<source>:<id>`.
    pub target: String,
    pub fingerprint: String,
    pub unit: String,
    /// When the state was written before: a run of this plan writes it again.
    pub before: Option<String>,
    pub step: Option<Step>,
    /// Reads of the state without a word of this run.
    pub silent: u32,
}

/// What went wrong, for the sheet to say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// polkit said no: the password was not given.
    Denied,
    /// The unit could not be asked of systemd.
    NotStarted,
    /// The unit never wrote its state.
    Lost,
    /// The run failed.
    Run(Failure),
    /// Done, but the data could not be deleted.
    DataKept,
}

impl Sheet {
    /// The sheet of `app`, on the offer `default_offer` chooses.
    pub fn new(app: &App, settings: &Settings) -> Self {
        Self {
            id: app.id().to_owned(),
            offer: default_offer(app, settings),
            sandbox: None,
            shots: Vec::new(),
            plan: None,
            data: None,
            data_label: String::new(),
            delete_data: false,
            offline: false,
            action: Action::Idle,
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

/// The verb of the sheet's button for `offer`: remove it when it is installed in the system,
/// install it otherwise; none for our own programs and a user's own Flatpak (which
/// `sherlockos-update` does not touch).
pub fn verb(offer: &app_catalog::Offer) -> Option<Verb> {
    match (&offer.component.source, offer.installed) {
        (Source::SherlockOs, _) | (_, Some(app_catalog::Installation::User)) => None,
        (_, Some(_)) => Some(Verb::Remove),
        (_, None) => Some(Verb::Add),
    }
}
