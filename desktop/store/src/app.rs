//! Supplies' state (lot ST-04): the section open, the search, the catalog once loaded and the
//! icons drawn. The catalog is loaded, and the icons looked up and drawn, in tasks, off the
//! interface thread.

use std::collections::HashSet;
use std::time::Instant;

use app_catalog::{Bounds, Locations};
use iced::{Event, Subscription, Task, event, window};
use icon_theme::Lookup;
use sherlock_ui::categories::Category;
use sherlock_ui::color::{Theme, ThemeFade};
use sherlock_ui::store::{self as look, text as t};

use crate::icons::{self, Drawn, Icons, Wanted};
use crate::shelf::{Scope, Shelf};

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
    /// Where icons are looked for by name.
    lookup: Option<Lookup>,
    /// The icons asked and not yet drawn.
    drawing: HashSet<String>,
    theme: ThemeFade,
    main: Option<window::Id>,
}

impl App {
    /// Supplies on the catalogs of `locations`, loaded at once.
    pub fn new(locations: Locations, lookup: Option<Lookup>) -> (Self, Task<Message>) {
        let app = Self {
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
                return self.list();
            }
            Message::Open(section) => {
                self.section = section;
                self.query.clear();
                return self.list();
            }
            Message::Search(query) => {
                self.query = query;
                return self.list();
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
                return Task::perform(async { crate::shell::open_updates() }, Message::Started);
            }
            Message::Started(started) => self.open_failed = !started,
            Message::Theme(theme) => self.theme.set(theme, Instant::now()),
            Message::Frame(now) => {
                self.theme.tick(now);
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

    /// Lists the page again after the section, the search or the catalog changed, from its
    /// first cards.
    fn list(&mut self) -> Task<Message> {
        self.shown = look::PAGE;
        self.results = match (&self.shelf, self.section.scope()) {
            (Some(shelf), _) if self.searching() => shelf.find(&self.query, Scope::All),
            (Some(shelf), Some(scope)) => shelf.find("", scope),
            _ => Vec::new(),
        };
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

    pub fn subscription(&self) -> Subscription<Message> {
        let appearance = match appearance_config::path() {
            Some(path) => {
                Subscription::run_with(path, crate::shell::appearance).map(Message::Theme)
            }
            None => Subscription::none(),
        };
        let frames = match self.theme.running() {
            true => window::frames().map(Message::Frame),
            false => Subscription::none(),
        };
        let close = event::listen_with(|event, _, _| match event {
            Event::Window(window::Event::CloseRequested) => {
                Some(Message::Window(WindowAction::Close))
            }
            _ => None,
        });
        Subscription::batch([
            appearance,
            frames,
            close,
            window::close_events().map(Message::WindowClosed),
        ])
    }
}
