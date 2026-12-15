//! Supplies' state (lot ST-04): the section open, the search, the catalog once loaded and the
//! icons drawn. The catalog is loaded, and the icons looked up and drawn, in tasks, off the
//! interface thread.

use std::collections::HashSet;
use std::time::Instant;

use app_catalog::{Bounds, Locations};
use iced::{Event, Subscription, Task, event, keyboard, window};
use icon_theme::Lookup;
use sherlock_ui::categories::Category;
use sherlock_ui::color::{Theme, ThemeFade};
use sherlock_ui::motion::{Appear, Pose};
use sherlock_ui::store::{self as look, text as t};

use crate::icons::{self, Drawn, Icons, Wanted};
use crate::sandbox::Sandbox;
use crate::screenshots;
use crate::settings::Settings;
use crate::sheet::{Reading, Sheet};
use crate::shelf::{Scope, Shelf};
use crate::system::Paths;

mod act;
pub use act::{PATIENCE, TICK};

/// Flathub's catalog is refreshed when it is older than a day (ADR 0065, « Offline »).
pub const REFRESH_AFTER: std::time::Duration = std::time::Duration::from_secs(24 * 3600);
/// Its age is said past a week.
pub const OLD_AFTER: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);
#[cfg(test)]
mod apply_tests;
#[cfg(test)]
mod keyboard_tests;
#[cfg(test)]
mod tests;

/// A section of the column on the left, in its order: « Découvrir », the categories that hold
/// an application, « Installées », « Mises à jour ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Discover,
    Category(Category),
    Installed,
    Updates,
}

impl Section {
    /// What its page lists; `None` for a page that lists no application.
    pub fn scope(self) -> Option<Scope> {
        match self {
            Self::Discover | Self::Updates => None,
            Self::Category(category) => Some(Scope::Category(category)),
            Self::Installed => Some(Scope::Installed),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Drag,
    Minimize,
    Maximize,
    Close,
}

#[iced_exwlshell::to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    /// The catalog, loaded and folded for the search.
    Loaded(Box<Shelf>),
    Open(Section),
    /// The search field's text: a search over every application.
    Search(String),
    /// « Afficher plus »: the next cards of the list.
    More,
    /// Icons looked up and drawn.
    Drawn(Drawn),
    /// A card clicked: the sheet of the application of this id.
    OpenSheet(String),
    /// « Retour »: the page under the sheet again.
    CloseSheet,
    /// Escape (lot UX-09): what is open closes, one thing at a time: the plan asked, then
    /// the sheet, then the search.
    Back,
    /// Ctrl + F: the search field takes the keyboard.
    FocusSearch,
    /// Tab and Shift + Tab: the focus moves.
    Focus(sherlock_ui::focus::Direction),
    /// An arrow on a card or a tile: the focus goes so many stops, to the cell the arrow
    /// points at (lot UX-09, `focus::grid_step`).
    Step(sherlock_ui::focus::Direction, usize),
    /// The source the sheet shows and installs from: its place in the offers.
    Choose(usize),
    /// The sandbox of a Flatpak read, for the application of this id.
    SandboxRead(String, Option<Sandbox>),
    /// A screenshot drawn, by its address.
    ShotDrawn(String, Option<screenshots::Drawn>),
    /// « Charger les captures d'écran ».
    ShowScreenshots(bool),
    /// The homepage of the sheet, in the default browser.
    OpenHomepage(String),
    /// The plan of an offer of an application (its id, its offer), and a Flatpak's data with
    /// its size for a removal (lot ST-05b).
    Planned(
        String,
        usize,
        Result<crate::plan::Plan, crate::plan::PlanError>,
        Option<(std::path::PathBuf, u64)>,
    ),
    /// « Installer » or « Retirer »: the plan shown under the button.
    Ask,
    /// « Annuler ».
    Cancel,
    /// The removal's box: its data deleted too.
    DeleteData(bool),
    /// NetworkManager's answer: online.
    Online(bool),
    /// The plan confirmed: its unit started.
    Confirm,
    /// systemd's answer to `StartUnit`.
    Unit(Result<(), crate::apply::StartError>),
    /// Time to read the run's state again.
    Tick,
    /// The removed Flatpak's data deleted, or not.
    DataDeleted(bool),
    /// What « Mises à jour » shows, read (lot ST-06).
    UpdatesRead(Box<crate::updates::Updates>),
    /// NetworkManager's answer: online.
    Connectivity(bool),
    /// Flathub's catalog refreshed, or not.
    Refreshed(bool),
    /// « Ajouter dans Control Room » of a module.
    OpenModules,
    /// The applications put forward and the modules, read (lot ST-06b).
    DiscoverRead(Box<crate::discover::Discover>),
    /// « Retirer » of « Installées »: the sheet open, its plan asked.
    RemoveApp(String),
    /// « Ouvrir Control Room » of « Mises à jour », and whether it started.
    OpenUpdates,
    Started(bool),
    Theme(Theme),
    Frame(Instant),
    Window(WindowAction),
    WindowClosed(window::Id),
}

/// The application.
pub struct App {
    pub section: Section,
    pub query: String,
    /// The catalog, `None` while it loads.
    pub shelf: Option<Shelf>,
    /// The applications the page lists, by their place in the shelf.
    pub results: Vec<usize>,
    /// How many of them are shown: `look::PAGE` more with each « Afficher plus ».
    pub shown: usize,
    pub icons: Icons,
    /// Control Room did not start.
    pub open_failed: bool,
    /// The sheet open over the page.
    pub sheet: Option<Sheet>,
    /// The application `--app` asked, opened once the catalog is there.
    pub asked: Option<String>,
    pub settings: Settings,
    pub paths: Paths,
    /// What « Découvrir » shows above the categories.
    pub discover: crate::discover::Discover,
    /// « Découvrir »'s cards: the applications put forward found in the catalog, then the
    /// latest released, by their place in the shelf.
    pub featured: Vec<usize>,
    pub recent: Vec<usize>,
    /// « Mises à jour », once read.
    pub updates: Option<crate::updates::Updates>,
    /// As NetworkManager says; online until it says otherwise.
    pub online: bool,
    /// Flathub's catalog refreshed once already, or asked.
    refreshed: bool,
    /// Where icons are looked for by name.
    lookup: Option<Lookup>,
    /// The system's root and the home, where installed Flatpaks are read.
    root: std::path::PathBuf,
    home: Option<std::path::PathBuf>,
    /// The catalogs, read again once an application is installed or removed.
    locations: Locations,
    /// The icons asked and not yet drawn.
    drawing: HashSet<String>,
    theme: ThemeFade,
    main: Option<window::Id>,
    /// When the page shown took the place of another (a section, a sheet opened or closed):
    /// it arrives as every page of the desktop does (`motion::Appear::PAGE`, lot UX-02).
    /// `None` once it is in place.
    arrived: Option<Instant>,
    /// The instant of the last frame, which the page's arrival is drawn at.
    now: Instant,
}

/// What a key asks of the window (lot UX-09): Escape goes back, Ctrl + F goes to the search
/// field, Tab and Shift + Tab move the focus. Any other key is the focused field's.
pub fn key(event: keyboard::Event) -> Option<Message> {
    use keyboard::Key;
    use keyboard::key::Named;
    match &event {
        keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            ..
        } => Some(Message::Back),
        keyboard::Event::KeyPressed {
            key: Key::Character(letter),
            modifiers,
            ..
        } if modifiers.command() && letter.as_str() == "f" => Some(Message::FocusSearch),
        _ => sherlock_ui::focus::tab(event).map(Message::Focus),
    }
}

impl App {
    /// Supplies on the catalogs of `locations`, loaded at once.
    pub fn new(
        locations: Locations,
        lookup: Option<Lookup>,
        paths: Paths,
    ) -> (Self, Task<Message>) {
        let app = Self {
            sheet: None,
            asked: None,
            discover: Default::default(),
            featured: Vec::new(),
            recent: Vec::new(),
            updates: None,
            online: true,
            refreshed: false,
            settings: Settings::read(paths.settings.as_deref()),
            paths,
            root: locations.root.clone(),
            home: locations.home.clone(),
            locations: locations.clone(),
            section: Section::Discover,
            query: String::new(),
            shelf: None,
            results: Vec::new(),
            shown: look::PAGE,
            icons: Icons::new(),
            open_failed: false,
            lookup,
            drawing: HashSet::new(),
            theme: ThemeFade::default(),
            main: None,
            arrived: None,
            now: Instant::now(),
        };
        let locale = crate::locale();
        let load = Task::perform(
            async move {
                Shelf::new(app_catalog::load_catalog(
                    &locations,
                    &Bounds::default(),
                    &locale,
                ))
            },
            |shelf| Message::Loaded(Box::new(shelf)),
        );
        (app, load)
    }

    /// Opens the window on Wayland (`shell::run`).
    pub fn open_window(
        &mut self,
        settings: iced_exwlshell::actions::IcedXdgWindowSettings,
    ) -> Task<Message> {
        let (id, open) = Message::base_window_open(settings);
        self.main = Some(id);
        open
    }

    pub fn title(&self) -> String {
        t::APP_NAME.get().to_owned()
    }

    /// Whether the page shows the search's results rather than its section.
    pub fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Loaded(shelf) => {
                for error in &shelf.errors {
                    tracing::warn!(%error, "a catalog could not be read");
                }
                tracing::info!(applications = shelf.entries().len(), "catalog loaded");
                self.shelf = Some(*shelf);
                let listed = self.list();
                // A sheet open is planned again: what is installed changed.
                if let Some(sheet) = &mut self.sheet {
                    sheet.plan = None;
                    sheet.data = None;
                }
                let replanned = self.plan_sheet();
                let checked = self.check_connectivity();
                let opened = match self.asked.take() {
                    Some(id) => self.open_sheet(&id),
                    None => replanned,
                };
                let paths = self.paths.clone();
                let discover =
                    Task::perform(async move { crate::discover::read(&paths) }, |read| {
                        Message::DiscoverRead(Box::new(read))
                    });
                return Task::batch([listed, opened, checked, self.read_updates(), discover]);
            }
            Message::Open(section) => {
                if self.section != section || self.sheet.is_some() || self.searching() {
                    self.turn_page();
                }
                self.section = section;
                self.query.clear();
                self.sheet = None;
                let read = match section {
                    Section::Updates => self.read_updates(),
                    _ => Task::none(),
                };
                return Task::batch([self.list(), read]);
            }
            Message::UpdatesRead(updates) => self.updates = Some(*updates),
            Message::Connectivity(online) => {
                let back = online && !self.online;
                self.online = online;
                let stale = self.shelf.as_ref().is_some_and(|shelf| {
                    crate::updates::older_than(shelf.flathub_updated, REFRESH_AFTER)
                });
                let mut tasks = Vec::new();
                if online && stale && !self.refreshed {
                    self.refreshed = true;
                    let paths = self.paths.clone();
                    tasks.push(Task::perform(
                        async move { crate::updates::refresh_flathub(&paths) },
                        Message::Refreshed,
                    ));
                }
                if back {
                    // The screenshots and Flathub's updates, which waited for the network.
                    if let Some(sheet) = &mut self.sheet {
                        sheet.shots.clear();
                    }
                    tasks.push(self.read_sheet());
                    tasks.push(self.read_updates());
                }
                return Task::batch(tasks);
            }
            Message::Refreshed(true) => return self.reload(),
            Message::Refreshed(false) => {}
            Message::RemoveApp(id) => {
                let opened = self.open_sheet(&id);
                return Task::batch([opened, self.ask()]);
            }
            Message::Search(query) => {
                self.query = query;
                self.sheet = None;
                return self.list();
            }
            Message::OpenSheet(id) => return self.open_sheet(&id),
            Message::CloseSheet => {
                if self.sheet.take().is_some() {
                    self.turn_page();
                }
            }
            Message::Back => {
                if let Some(sheet) = &mut self.sheet {
                    if matches!(sheet.action, crate::sheet::Action::Asked) {
                        // « Annuler »'s: the plan asked folds back, the sheet stays.
                        sheet.action = crate::sheet::Action::Idle;
                    } else {
                        self.sheet = None;
                        self.turn_page();
                    }
                } else if self.searching() {
                    self.query.clear();
                    self.turn_page();
                    return self.list();
                }
            }
            Message::FocusSearch => {
                return iced::widget::operation::focus(crate::view::SEARCH);
            }
            Message::Focus(direction) => return sherlock_ui::focus::advance_seen(direction),
            Message::Step(direction, steps) => {
                return sherlock_ui::focus::advance_by(direction, steps);
            }
            Message::Choose(offer) => return self.choose(offer),
            Message::SandboxRead(id, sandbox) => {
                if let Some(sheet) = self.sheet.as_mut().filter(|s| s.id == id) {
                    sheet.sandbox = Some(sandbox.into());
                }
            }
            Message::ShotDrawn(url, drawn) => {
                if let Some(sheet) = &mut self.sheet
                    && let Some((_, shot)) = sheet.shots.iter_mut().find(|(u, _)| *u == url)
                {
                    *shot = drawn.into();
                }
            }
            Message::ShowScreenshots(on) => {
                self.settings.screenshots = on;
                self.settings.write(self.paths.settings.as_deref());
                return self.read_sheet();
            }
            Message::Planned(id, offer, plan, data) => return self.planned(id, offer, plan, data),
            Message::Ask => return self.ask(),
            Message::Cancel => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.action = crate::sheet::Action::Idle;
                }
            }
            Message::DeleteData(on) => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.delete_data = on;
                }
            }
            Message::Online(online) => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.offline = !online;
                }
            }
            Message::Confirm => return self.confirm(),
            Message::Unit(started) => self.unit(started),
            Message::Tick => return self.tick(),
            Message::DataDeleted(deleted) => {
                if let Some(sheet) = self.sheet.as_mut().filter(|_| !deleted) {
                    sheet.action = crate::sheet::Action::Failed(crate::sheet::Problem::DataKept);
                }
            }
            Message::OpenHomepage(url) => {
                // Spawned, never waited for here: the browser is not the store's.
                crate::system::open(&self.paths.open, &url);
            }
            Message::More => {
                self.shown += look::PAGE;
                return self.draw_icons();
            }
            Message::Drawn(drawn) => {
                for (id, handle) in drawn {
                    self.drawing.remove(&id);
                    self.icons.insert(id, handle);
                }
            }
            Message::OpenUpdates => {
                self.open_failed = false;
                return Task::perform(
                    async { crate::shell::open_control_room("updates") },
                    Message::Started,
                );
            }
            Message::OpenModules => {
                self.open_failed = false;
                return Task::perform(
                    async { crate::shell::open_control_room("modules") },
                    Message::Started,
                );
            }
            Message::DiscoverRead(discover) => {
                self.discover = *discover;
                return self.list();
            }
            Message::Started(started) => self.open_failed = !started,
            Message::Theme(theme) => self.theme.set(theme, Instant::now()),
            Message::Frame(now) => {
                self.theme.tick(now);
                self.now = now;
                if self.page_pose().is_rest() {
                    self.arrived = None;
                }
            }
            Message::WindowClosed(id) if self.main == Some(id) => return iced::exit(),
            Message::WindowClosed(_) => {}
            Message::Window(action) => {
                let Some(id) = self.main else {
                    return Task::none();
                };
                return match action {
                    WindowAction::Drag => window::drag(id),
                    WindowAction::Minimize => window::minimize(id, true),
                    WindowAction::Maximize => window::toggle_maximize(id),
                    WindowAction::Close => iced::exit(),
                };
            }
            _ => {}
        }
        Task::none()
    }

    /// The application of the sheet open, and its sheet.
    pub fn sheet_app(&self) -> Option<(&crate::shelf::Entry, &Sheet)> {
        let sheet = self.sheet.as_ref()?;
        let shelf = self.shelf.as_ref()?;
        Some((shelf.get(shelf.position(&sheet.id)?)?, sheet))
    }

    /// Opens the sheet of `id` (an AppStream id, or a desktop id from `--app`), and reads what it
    /// shows. Nothing when the catalog has no such application.
    fn open_sheet(&mut self, id: &str) -> Task<Message> {
        let Some(shelf) = &self.shelf else {
            self.asked = Some(id.to_owned());
            return Task::none();
        };
        let Some(entry) = shelf.locate(id).and_then(|place| shelf.get(place)) else {
            tracing::warn!(%id, "no application of the catalog has this id");
            return Task::none();
        };
        self.sheet = Some(Sheet::new(&entry.app, &self.settings));
        self.turn_page();
        self.read_sheet()
    }

    /// Shows the offer `offer` of the sheet's application, and keeps the choice of Flathub.
    fn choose(&mut self, offer: usize) -> Task<Message> {
        let Some((entry, _)) = self.sheet_app() else {
            return Task::none();
        };
        let Some(chosen) = entry.app.offers.get(offer) else {
            return Task::none();
        };
        let flathub = matches!(chosen.component.source, app_catalog::Source::Flathub);
        let id = entry.id().to_owned();
        self.settings.choose_flathub(&id, flathub);
        self.settings.write(self.paths.settings.as_deref());
        if let Some(sheet) = &mut self.sheet {
            sheet.offer = offer;
            sheet.sandbox = None;
            sheet.plan = None;
            sheet.data = None;
            sheet.action = crate::sheet::Action::Idle;
        }
        self.read_sheet()
    }

    /// Reads, off the interface thread, what the sheet shows and has not read: its Flatpak's
    /// sandbox, its screenshots (when they are loaded).
    fn read_sheet(&mut self) -> Task<Message> {
        let Some((entry, sheet)) = self.sheet_app() else {
            return Task::none();
        };
        let mut tasks = Vec::new();
        let offer = entry.app.offers.get(sheet.offer);
        let bundle = offer
            .filter(|o| matches!(o.component.source, app_catalog::Source::Flathub))
            .and_then(|o| o.component.bundle.clone());
        let read_sandbox = sheet.sandbox.is_none() && bundle.is_some();
        let fetch = self.settings.screenshots && self.online && sheet.shots.is_empty();
        let shots: Vec<String> = match fetch {
            true => {
                let components: Vec<_> = entry.app.offers.iter().map(|o| &o.component).collect();
                screenshots::chosen(&components)
                    .into_iter()
                    .map(|image| image.url)
                    .collect()
            }
            false => Vec::new(),
        };
        let id = entry.id().to_owned();
        if let (true, Some(bundle)) = (read_sandbox, bundle) {
            let (paths, root, home) = (self.paths.clone(), self.root.clone(), self.home.clone());
            let id = id.clone();
            tasks.push(Task::perform(
                async move { crate::sandbox::read(&paths, &root, home.as_deref(), &bundle) },
                move |sandbox| Message::SandboxRead(id.clone(), sandbox),
            ));
        }
        for url in &shots {
            let (paths, url) = (self.paths.clone(), url.clone());
            tasks.push(Task::perform(
                {
                    let url = url.clone();
                    async move { screenshots::fetch(&paths, &url) }
                },
                move |drawn| Message::ShotDrawn(url.clone(), drawn),
            ));
        }
        if let Some(sheet) = &mut self.sheet {
            if read_sandbox {
                sheet.sandbox = Some(Reading::Asked);
            }
            sheet
                .shots
                .extend(shots.into_iter().map(|url| (url, Reading::Asked)));
        }
        tasks.push(self.plan_sheet());
        Task::batch(tasks)
    }

    /// Asks NetworkManager whether the computer is online.
    fn check_connectivity(&self) -> Task<Message> {
        let paths = self.paths.clone();
        Task::perform(
            async move { crate::apply::online(&paths) },
            Message::Connectivity,
        )
    }

    /// Reads what « Mises à jour » shows, when it is the section.
    fn read_updates(&self) -> Task<Message> {
        if self.section != Section::Updates {
            return Task::none();
        }
        let (paths, online) = (self.paths.clone(), self.online);
        Task::perform(
            async move { crate::updates::read_updates(&paths, online) },
            |updates| Message::UpdatesRead(Box::new(updates)),
        )
    }

    /// Lists the page again after the section, the search or the catalog changed, from its
    /// first cards.
    fn list(&mut self) -> Task<Message> {
        self.shown = look::PAGE;
        self.results = match (&self.shelf, self.section.scope()) {
            (Some(shelf), _) if self.searching() => shelf.find(&self.query, Scope::All),
            (Some(shelf), Some(scope)) => shelf.find("", scope),
            _ => Vec::new(),
        };
        // « Installées » lists them all, with their icons.
        if self.section == Section::Installed && !self.searching() {
            self.shown = self.results.len();
        }
        // « Découvrir »: its cards, whose icons are drawn as any page's.
        self.featured.clear();
        self.recent.clear();
        if let (Section::Discover, false, Some(shelf)) =
            (self.section, self.searching(), &self.shelf)
        {
            let mut featured: Vec<usize> = Vec::new();
            for id in &self.discover.featured {
                if let Some(index) = shelf.locate(id).filter(|i| !featured.contains(i)) {
                    featured.push(index);
                }
            }
            featured.truncate(look::FEATURED);
            self.recent = shelf
                .recent(look::FEATURED + featured.len())
                .into_iter()
                .filter(|index| !featured.contains(index))
                .take(look::FEATURED)
                .collect();
            self.featured = featured;
            self.results = [&self.featured[..], &self.recent[..]].concat();
            self.shown = self.results.len();
        }
        self.draw_icons()
    }

    /// The cards shown, by their place in the shelf.
    pub fn cards(&self) -> &[usize] {
        &self.results[..self.results.len().min(self.shown)]
    }

    /// Draws the icons of the cards shown that are not drawn yet.
    fn draw_icons(&mut self) -> Task<Message> {
        let Some(shelf) = &self.shelf else {
            return Task::none();
        };
        let wanted: Vec<Wanted> = self
            .cards()
            .iter()
            .filter_map(|&index| shelf.get(index))
            .filter(|entry| {
                !self.icons.contains_key(entry.id()) && !self.drawing.contains(entry.id())
            })
            .map(Wanted::of)
            .collect();
        if wanted.is_empty() {
            return Task::none();
        }
        self.drawing.extend(wanted.iter().map(|w| w.id.clone()));
        let lookup = self.lookup.clone();
        let side = sherlock_ui::raster::raster_side(look::CARD_ICON);
        Task::perform(
            async move { icons::draw(wanted, lookup, side) },
            Message::Drawn,
        )
    }

    /// The page shown takes the place of another: it arrives from now.
    fn turn_page(&mut self) {
        let now = Instant::now();
        self.now = now;
        // Nothing to wait for when nothing may move: no frame is asked.
        self.arrived = (!Appear::PAGE.entered(std::time::Duration::ZERO)).then_some(now);
    }

    /// How the page is drawn at the last frame: on its way in, or at rest. At rest at once
    /// under « Réduire les animations ».
    pub fn page_pose(&self) -> Pose {
        self.arrived.map_or(Pose::REST, |at| {
            Appear::PAGE.entering(self.now.saturating_duration_since(at))
        })
    }

    /// Frames are needed: the theme fades, or a page arrives.
    pub fn animating(&self) -> bool {
        self.theme.running() || self.arrived.is_some()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let appearance = match appearance_config::path() {
            Some(path) => {
                Subscription::run_with(path, crate::shell::appearance).map(Message::Theme)
            }
            None => Subscription::none(),
        };
        let frames = match self.animating() {
            true => window::frames().map(Message::Frame),
            false => Subscription::none(),
        };
        let close = event::listen_with(|event, _, _| match event {
            Event::Window(window::Event::CloseRequested) => {
                Some(Message::Window(WindowAction::Close))
            }
            Event::Keyboard(event) => key(event),
            _ => None,
        });
        let follow = match self.following() {
            true => Subscription::run(crate::shell::ticks).map(|()| Message::Tick),
            false => Subscription::none(),
        };
        Subscription::batch([
            follow,
            appearance,
            frames,
            close,
            window::close_events().map(Message::WindowClosed),
        ])
    }
}
