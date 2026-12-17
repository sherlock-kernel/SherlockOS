//! Launcher state, messages, update and view.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::futures::channel::oneshot;
use iced::keyboard::{self, key::Named};
use iced::widget::{
    Space, button, column, container, mouse_area, operation, row, stack, svg, text, text_input,
};
use iced::window::{self, Id};
use iced::{Alignment, Element, Event, Length, Padding, Subscription, Task, event};
use iced_exwlshell::reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize};
use iced_exwlshell::shell::{ShellEvent, ShellReceiver};
use iced_exwlshell::to_layer_message;
use sherlock_ui::animated::reveal;
use sherlock_ui::component as ui;
use sherlock_ui::dock::text as dock_texts;
use sherlock_ui::icon::Icon;
use sherlock_ui::launcher::{self as look, Glyph, text as texts};
use sherlock_ui::logo::Logo;
use sherlock_ui::motion::{self, Animation, Appear, Pose};
use sherlock_ui::surface::{Elevation, shadowed};
use sherlock_ui::{color, metrics, typography};

use crate::service::{self, Inbox, Request};
use crate::source::{self, Action, Command, Hit, Section, Source, Tile};
use crate::startup;
use crate::system::{NoSession, Session};

/// What brings an open window forward and puts an item of the clipboard's history back on
/// the clipboard (lot A-55).
pub trait Desktop: Send + Sync {
    fn activate(&self, window: u64);
    fn put_back(&self, item: u32);
}

/// Neither: the default, and the tests that do not watch them.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoDesktop;

impl Desktop for NoDesktop {
    fn activate(&self, _: u64) {}
    fn put_back(&self, _: u32) {}
}

/// The session's: the dock's control of the windows, the compositor's clipboard history.
#[derive(Debug, Clone, Copy, Default)]
pub struct SessionDesktop;

impl Desktop for SessionDesktop {
    fn activate(&self, window: u64) {
        crate::open_windows::activate(window);
    }

    fn put_back(&self, item: u32) {
        crate::clips::put_back(item);
    }
}

/// Id of the search field, to give it the keyboard.
pub const QUERY: &str = "query";
/// Sherlock's answers in the panel: a link opens, a code block is not copied there.
impl sherlock_ui::sherlock::markdown::Actions for Message {
    fn link(url: String) -> Self {
        Message::Link(url)
    }

    fn copy(_code: String) -> Option<Self> {
        None
    }
}

/// Id of the field of the panel « Demande à Sherlock » (lot A-19).
pub const REQUEST: &str = "sherlock-request";

/// The model of Sherlock, once read (not in `Message`'s `Debug`).
#[derive(Clone)]
pub struct Mascot(pub Option<Arc<sherlock_3d::Model>>);

/// Whether Sherlock shows in his panel: `panel` of `sherlock.conf` at `path` (lot A-24c), on
/// without the file or without a path; a file that cannot be read keeps him there too.
pub fn panel_mascot(path: Option<&std::path::Path>) -> bool {
    path.is_none_or(|path| desktop_config::sherlock::Config::read(path).map_or(true, |c| c.panel))
}

impl std::fmt::Debug for Mascot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Mascot")
    }
}

/// The keys the launcher acts on, whatever has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Escape,
    /// Hands the query over to Sherlock (lot A-19).
    Tab,
    /// Ctrl + K: the selected result's actions, or back from them (lot A-46).
    Actions,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    Surface(Id),
    Query(String),
    Key(Key),
    /// A result clicked, by its place in the list.
    Pick(usize),
    /// A source has more to say (the files, once walked): search again.
    Refresh,
    /// The height of Sherlock's conversation, as its scroll area reads it: the panel fits it.
    SherlockContent(f32),
    /// A right click on a result, by its place in the list: its actions (lot A-46).
    Menu(usize),
    /// A request of a client of the resident service (lot P-02).
    Service(Request),
    /// A click beside the panel: it closes, and the click goes no further.
    Dismiss,
    /// A click on the panel, beside its results: nothing.
    Inside,
    Frame(Instant),
    /// The sources rebuilt for a new opening.
    Reloaded(Reloaded),
    /// The theme of the appearance file changed.
    Theme(color::Theme),
    /// The logical size of the screen the surface is on, from iced_exwlshell (L-1).
    Screen(Option<(i32, i32)>),
    /// An icon drawn by the worker thread (`raster::drawn`): it shows at the next frame.
    IconDrawn,
    /// An event of a request, from the conversations' service (lots A-19, A-28h), then the
    /// end of its following.
    Sherlock(serde_json::Value),
    SherlockEnded,
    /// « Continuer dans Sherlock »: the conversation goes on in the application (lots A-28h, A-31).
    ContinueInApp,
    /// A link of Sherlock's answer clicked (lot A-31c).
    Link(String),
    /// The field of the next request, typed in.
    Request(String),
    /// Enter in that field.
    Submit,
    /// Sherlock's model, read on the pool.
    Mascot(Mascot),
    /// `panel` of `sherlock.conf`, read as the panel opens (lot A-24c).
    PanelMascot(bool),
    /// Sherlock's single state, followed while his mascot shows in the panel (lot A-24e).
    Published(sherlock_state::State),
    /// The journal shown, or the conversation again (lot A-19d); all its entries or the
    /// conversation's; its entries, read on the pool.
    ShowJournal,
    JournalAll(bool),
    Journal(Vec<crate::journal::Entry>),
}

/// Sources and what tells when their files are walked, as `crate::sources` gives them.
pub type Sources = (Vec<Box<dyn Source>>, oneshot::Receiver<usize>);

/// What rebuilds the sources at each opening of a resident launcher, off the interface's
/// thread: the applications installed or removed meanwhile, the files walked again.
pub type Reload = Arc<dyn Fn() -> Sources + Send + Sync>;

/// Sources rebuilt, handed once to `update`.
#[derive(Clone)]
pub struct Reloaded(Arc<Mutex<Option<Sources>>>);

impl Reloaded {
    /// `sources`, as the reload of a resident launcher hands them (and the tests).
    pub fn new(sources: Sources) -> Self {
        Self(Arc::new(Mutex::new(Some(sources))))
    }
}

/// A result's actions, open (lot A-46): the results they replace, and the one selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub prior: Vec<Section>,
    pub selected: usize,
}

impl std::fmt::Debug for Reloaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reloaded")
    }
}

/// What starts a program, given the activation token of the click when one came:
/// `launch::spawn_with`, or a recorder in tests.
pub type Spawn =
    Arc<dyn Fn(&Command, Option<&str>) -> Result<u32, crate::launch::LaunchError> + Send + Sync>;

/// How the calculator's result is copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clipboard {
    /// `wl-copy`: it keeps offering the text once the launcher is closed, so the launcher
    /// closes as after any start.
    WlCopy(OsString),
    /// iced's clipboard: a Wayland selection lives as long as its program, so the launcher
    /// stays open, the result marked « Copié », until Escape.
    Toolkit,
}

impl Clipboard {
    /// `wl-copy` when it is installed.
    pub fn detect() -> Self {
        if mime_apps::entry::is_executable("wl-copy") {
            Self::WlCopy("wl-copy".into())
        } else {
            Self::Toolkit
        }
    }
}

/// An item of the list, a section label or a result, at its place (lots P-02d, A-56). An item
/// never travels across the others: one that is new, or whose place changed, arrives in its own
/// slot as `motion::Appear::ROW` says, and nothing it draws leaves that slot.
#[derive(Debug, Clone)]
struct Place {
    /// The section and the title, unique in the list.
    key: String,
    /// Its top in the list.
    top: f32,
    /// When it starts to arrive, maybe a little later than the change (`motion::stagger`);
    /// none once it is at rest.
    arrives: Option<Duration>,
}

/// An item of the list as it is drawn (`Launcher::drawn`).
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    /// The section and the title, unique in the list.
    pub key: String,
    /// The result's rank, none for a section's label.
    pub hit: Option<usize>,
    /// Its slot: its top in the list and its height. Nothing it draws leaves it.
    pub top: f32,
    pub height: f32,
    /// How it looks in its slot, its tile and its words together.
    pub pose: Pose,
}

/// What an item of the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The label of the section of this place.
    Label(usize),
    /// The result of this place in the list.
    Hit(usize),
}

pub struct Launcher {
    sources: Vec<Box<dyn Source>>,
    spawn: Spawn,
    session: Arc<dyn Session>,
    /// What brings a window forward and puts a copy back (lot A-55).
    desktop: Arc<dyn Desktop>,
    clipboard: Clipboard,
    /// The result waiting for its confirmation (« Se déconnecter », « Redémarrer »,
    /// « Éteindre »), and when it was armed.
    armed: Option<(usize, Instant)>,
    /// The result just copied with iced's clipboard.
    pub copied: Option<usize>,
    pub query: String,
    pub sections: Vec<Section>,
    /// The chosen result, in the order of the list, sections one after the other.
    pub selected: usize,
    surface: Option<Id>,
    /// Asked to close: after a start, or on Escape.
    pub closing: bool,
    /// A result's actions, shown in place of the results (lot A-46): what to come back to.
    pub actions: Option<Opened>,
    /// The dock's configuration file, where the menu pins.
    dock_file: Option<std::path::PathBuf>,
    /// The resident service's requests; `None`: the program ends when the launcher closes.
    service: Option<Inbox>,
    reload: Option<Reload>,
    /// The sources were built for the opening to come: no reload needed.
    fresh: bool,
    /// The sources are to be built again once the panel is open.
    reload_due: bool,
    /// How far the panel is shown, 0 to 1: its opacity and scale.
    presence: Animation,
    origin: Instant,
    /// Time of the last event, from `origin`: the moment the panel draws.
    now: Duration,
    /// The surface covers the screen, the panel at its place: a click beside it closes the
    /// launcher. Only on the GPU, whose surfaces have alpha (ADR 0018).
    pub full: bool,
    /// The small surface drawn once at the start of the service, so that the renderer, its
    /// pipelines and the fonts are ready before the first opening; the frames seen since.
    warming: Option<(Id, u8)>,
    frames: startup::Frames,
    /// The surface is hidden but kept (`park`).
    parked: bool,
    /// The panel's height as drawn, following the rows; the rows, their places; the selection
    /// veil, by its top in the list (lot P-02d), and the row it arrived with, whose look it
    /// takes while that row arrives (lot A-56).
    drawn: Animation,
    places: Vec<Place>,
    highlight: Animation,
    veil_with: Option<String>,
    /// Logical size of the screen the panel is on, once known (L-1), and the side of the dock's
    /// icons, read in its configuration when the screen is learnt: the panel keeps clear of it.
    screen: Option<(f32, f32)>,
    dock_icon: f32,
    /// What tells the screen of the surface.
    screens: Option<ShellReceiver>,
    /// The panel « Demande à Sherlock » shows instead of the results (lot A-19); its
    /// conversation, the field of the next request, Sherlock's service and his model.
    pub sherlock: bool,
    pub conversation: crate::sherlock::Conversation,
    pub request: String,
    /// The conversations' service of the session (lot A-28h); none without a runtime folder.
    conversations: Option<sherlock_conversations::client::Client>,
    /// Where Sherlock's state is published (lot A-24): `listening` while the panel waits for a
    /// request. None in the tests.
    state: Option<std::path::PathBuf>,
    mascot: Option<Mascot>,
    /// `sherlock.conf` (lot A-24c), and whether Sherlock shows in his panel (`panel`), read
    /// each time the panel opens. None in the tests: shown.
    pub presences: Option<std::path::PathBuf>,
    pub panel_mascot: bool,
    /// Sherlock's state as last read, while the panel follows it (lot A-24e).
    pub published: sherlock_state::State,
    /// The journal's entries while it shows, newest first, and whether all show.
    pub journal: Option<Vec<crate::journal::Entry>>,
    pub journal_all: bool,
    /// The height of the conversation in Sherlock's panel, once its scroll area told it.
    sherlock_content: Option<f32>,
    journal_path: Option<std::path::PathBuf>,
    /// The events of the request running reach the panel through this task: a new
    /// conversation drops it, and the request goes on in the service (lot A-40).
    asking: Option<iced::task::Handle>,
    /// Where the applications started are kept (lot A-45); none in the tests unless given.
    recents_path: Option<std::path::PathBuf>,
}

impl Launcher {
    pub fn new(sources: Vec<Box<dyn Source>>, spawn: Spawn) -> Self {
        Self {
            sources,
            spawn,
            session: Arc::new(NoSession),
            desktop: Arc::new(NoDesktop),
            clipboard: Clipboard::Toolkit,
            armed: None,
            copied: None,
            query: String::new(),
            sections: Vec::new(),
            selected: 0,
            surface: None,
            closing: false,
            actions: None,
            dock_file: dock_config::path(),
            service: None,
            reload: None,
            fresh: true,
            reload_due: false,
            presence: opening(Duration::ZERO),
            origin: Instant::now(),
            now: Duration::ZERO,
            full: false,
            warming: None,
            frames: startup::Frames::default(),
            parked: false,
            drawn: still(look::panel_height(0, 0)),
            places: Vec::new(),
            highlight: veil_at(0.0),
            veil_with: None,
            screen: None,
            dock_icon: sherlock_ui::metrics::DOCK_ICON,
            screens: None,
            sherlock: false,
            conversation: crate::sherlock::Conversation::default(),
            request: String::new(),
            conversations: sherlock_conversations::client::Client::of_session(),
            state: None,
            mascot: None,
            presences: None,
            panel_mascot: true,
            published: sherlock_state::State::Rest,
            journal: None,
            journal_all: false,
            sherlock_content: None,
            journal_path: crate::journal::path(),
            asking: None,
            recents_path: None,
        }
    }

    /// Keeps the applications started in `path` (lot A-45): the session's file, or a test's.
    /// The panel as it opens with nothing typed: « Reprendre la conversation » and « Récents »
    /// (lot A-54). A resident launcher computes them again at each `show`; one started by a key
    /// opens with them.
    pub fn idle(mut self) -> Self {
        if self.query.trim().is_empty() {
            self.sections = self.idle_sections();
        }
        self
    }

    pub fn with_recents(mut self, path: Option<std::path::PathBuf>) -> Self {
        self.recents_path = path;
        self
    }

    /// Reads the journal at `path` instead of the user's (the tests).
    pub fn with_journal(mut self, path: std::path::PathBuf) -> Self {
        self.journal_path = Some(path);
        self
    }

    /// Reads the journal on the pool.
    fn read_journal(&self) -> Task<Message> {
        let Some(path) = self.journal_path.clone() else {
            return Task::done(Message::Journal(Vec::new()));
        };
        Task::perform(async move { crate::journal::read(&path) }, Message::Journal)
    }

    /// Asks the conversations' service at `client` instead of the session's (the tests: one
    /// of their own, answered by a fake sherlockd, or none).
    pub fn with_conversations(
        mut self,
        client: Option<sherlock_conversations::client::Client>,
    ) -> Self {
        self.conversations = client;
        self
    }

    /// The launcher, told of the screen of its surface by `screens`.
    pub fn with_screens(mut self, screens: ShellReceiver) -> Self {
        self.screens = Some(screens);
        self
    }

    /// The launcher on a screen of this logical size (tests; `Message::Screen` otherwise).
    pub fn with_screen(mut self, size: (f32, f32)) -> Self {
        self.screen = Some(size);
        self
    }

    /// Where the panel goes on its screen, and how many results it shows (L-1): the board's
    /// panel until the screen is known.
    pub fn fit(&self) -> look::Fit {
        self.screen
            .map_or_else(look::Fit::default, |size| look::fit(size, self.dock_icon))
    }

    /// A resident launcher (lot P-02): hidden at first, shown and hidden by the requests of
    /// `inbox`, its sources rebuilt by `reload` at each opening.
    pub fn resident(mut self, inbox: Inbox, reload: Reload) -> Self {
        self.service = Some(inbox);
        self.reload = Some(reload);
        self.closing = true;
        self.presence = Animation::new(look::OPEN_SPRING, 0.0, 0.0, Duration::ZERO);
        self
    }

    /// Publishes Sherlock's state at `path` (lot A-24).
    pub fn publishing(mut self, path: Option<std::path::PathBuf>) -> Self {
        self.state = path;
        self
    }

    /// Reads whether Sherlock shows in his panel from `path`, `sherlock.conf` (lot A-24c).
    pub fn with_presences(mut self, path: Option<std::path::PathBuf>) -> Self {
        self.presences = path;
        self
    }

    /// Sherlock is listening (its panel waits for a request) or back at rest, unless a request
    /// runs: then sherlockd says what it does. Written off the interface thread.
    fn listening(&self, open: bool) -> Task<Message> {
        let Some(path) = self.state.clone().filter(|_| !self.conversation.running()) else {
            return Task::none();
        };
        let state = if open {
            sherlock_state::State::Listening
        } else {
            sherlock_state::State::Rest
        };
        Task::perform(
            async move {
                if let Err(error) = sherlock_state::publish(&path, state) {
                    tracing::debug!(%error, "state not published");
                }
            },
            |()| Message::Refresh,
        )
        .discard()
    }

    /// Whether the launcher is resident.
    pub fn is_resident(&self) -> bool {
        self.service.is_some()
    }

    /// Whether the panel is shown, or opening: not hidden nor closing.
    pub fn shown(&self) -> bool {
        self.surface.is_some() && !self.closing && !self.parked
    }

    /// How far the panel is shown at the last event.
    pub fn presence(&self) -> f64 {
        self.presence.value(self.now)
    }

    /// Whether something still moves: frames are asked for only that long.
    pub fn animating(&self) -> bool {
        self.warming.is_some()
            || (self.surface.is_some()
                && !self.parked
                && (!self.presence.is_done(self.now, look::OPEN_PRECISION)
                    || self.list_moving(self.now)
                    || (self.sherlock && self.conversation.appearing(self.now))))
    }

    /// The rows move, appear, the panel's height or the selection follow them.
    fn list_moving(&self, now: Duration) -> bool {
        let moving = |a: &Animation| !a.is_done(now, look::LIST_PRECISION);
        moving(&self.drawn)
            || moving(&self.highlight)
            || self.places.iter().any(|p| p.arrives.is_some())
    }

    /// Height of the panel as drawn at the last event.
    pub fn drawn_height(&self) -> f32 {
        self.drawn.value(self.now) as f32
    }

    /// The items of the list in order, with their key and their top in the list.
    fn items(&self) -> Vec<(String, f32, Kind)> {
        let mut items = Vec::new();
        let (mut top, mut index) = (0.0, 0);
        for (place, section) in self.sections.iter().enumerate() {
            items.push((section.title.to_owned(), top, Kind::Label(place)));
            top += look::label_height();
            let mut seen: Vec<&str> = Vec::new();
            for hit in &section.hits {
                // Two results of a section may share a title: told apart by their rank.
                let twin = seen.iter().filter(|t| **t == hit.title).count();
                seen.push(&hit.title);
                let key = format!("{}\u{1f}{}\u{1f}{twin}", section.title, hit.title);
                items.push((key, top, Kind::Hit(index)));
                top += look::ROW_HEIGHT;
                index += 1;
            }
        }
        items
    }

    /// The results changed (lot A-56): an item still at its place stays as it is; a new one,
    /// or one whose place changed, arrives in its slot, one after the other
    /// (`motion::stagger`); the panel's height follows; the selection veil goes with the
    /// selected row.
    fn place(&mut self, now: Duration) {
        // Hidden, opening or closing: the list is at its place at once, the panel's own motion
        // shows it (lot Q-320).
        if self.list_settles(now) {
            self.settle_list();
            return;
        }
        let items = self.items();
        let selected = self.selected_item(&items);
        let before = std::mem::take(&mut self.places);
        let mut arriving = 0;
        for (key, top, _) in &items {
            let kept = before
                .iter()
                .find(|p| p.key == *key && (p.top - top).abs() < 0.5);
            let place = match kept {
                Some(kept) => kept.clone(),
                None => {
                    let arrives = now + motion::stagger(arriving);
                    arriving += 1;
                    Place {
                        key: key.clone(),
                        top: *top,
                        arrives: Some(arrives),
                    }
                }
            };
            self.places.push(place);
        }
        self.follow_height(now);
        let Some((key, top)) = selected else {
            return;
        };
        // The veil is its row's: there at once under it, arriving with it when it arrives,
        // never sliding over rows that are themselves arriving, nor showing on an empty slot.
        // Only the arrows slide it (`slide_selection`).
        let arrives = self
            .places
            .iter()
            .any(|p| p.key == key && p.arrives.is_some());
        self.highlight = veil_at(top);
        self.veil_with = arrives.then_some(key);
    }

    /// The key and the top of the selected result in the list.
    fn selected_item(&self, items: &[(String, f32, Kind)]) -> Option<(String, f32)> {
        items
            .iter()
            .find(|(_, _, kind)| *kind == Kind::Hit(self.selected))
            .map(|(key, top, _)| (key.clone(), *top))
    }

    /// The selection moved: its veil slides to its row.
    fn slide_selection(&mut self) {
        let now = self.clock();
        if let Some((_, top)) = self.selected_item(&self.items()) {
            toward(&mut self.highlight, motion::spring::BRISK, now, top);
        }
    }

    /// How the item `key` looks at the last event: at rest, or arriving in its slot.
    fn pose(&self, key: &str) -> Pose {
        self.places
            .iter()
            .find(|p| p.key == key)
            .and_then(|p| p.arrives)
            .map_or(Pose::REST, |arrives| {
                // Not started yet: not there yet.
                match self.now.checked_sub(arrives) {
                    Some(elapsed) => Appear::ROW.entering(elapsed),
                    None => Appear::ROW.entering(Duration::ZERO),
                }
            })
    }

    /// What the list draws at the last event: each item in its slot, and how it looks there
    /// (lot A-56). For the tests of its motion.
    pub fn drawn(&self) -> Vec<Drawn> {
        self.items()
            .into_iter()
            .map(|(key, top, kind)| {
                let (hit, height) = match kind {
                    Kind::Label(_) => (None, look::label_height()),
                    Kind::Hit(index) => (Some(index), look::ROW_HEIGHT),
                };
                let pose = self.pose(&key);
                Drawn {
                    key,
                    hit,
                    top,
                    height,
                    pose,
                }
            })
            .collect()
    }

    /// The selection veil as drawn: its top in the list and its look; none without a result.
    pub fn veil(&self) -> Option<(f32, Pose)> {
        self.hits().next()?;
        Some((self.highlight.value(self.now) as f32, self.veil_pose()))
    }

    /// How the selection veil looks: as the row it arrived with, else at rest.
    fn veil_pose(&self) -> Pose {
        self.veil_with
            .as_deref()
            .map_or(Pose::REST, |key| self.pose(key))
    }

    /// Everything at its place at once, as the panel opens: each item at rest in its slot,
    /// the panel at its height, the veil under the selected row (lot Q-320). Before, the places
    /// were forgotten and the veil put at the list's top, on the first section's label: the
    /// first batch of results after the opening (the sources rebuilt, the files walked) made
    /// every row arrive again and the veil come down to its row.
    fn settle_list(&mut self) {
        let items = self.items();
        self.places = items
            .iter()
            .map(|(key, top, _)| Place {
                key: key.clone(),
                top: *top,
                arrives: None,
            })
            .collect();
        self.drawn = still(self.height());
        let top = self.selected_item(&items).map_or(0.0, |(_, top)| top);
        self.highlight = veil_at(top);
        self.veil_with = None;
    }

    /// Whether what changes in the list is at its place at once: while the panel is hidden,
    /// opening or closing, its own motion shows the list, which never moves inside it.
    fn list_settles(&self, now: Duration) -> bool {
        !self.shown() || !self.presence.is_done(now, look::OPEN_PRECISION)
    }

    /// The panel heads for its height: at once while the list settles (`list_settles`).
    fn follow_height(&mut self, now: Duration) {
        let height = self.height();
        if self.list_settles(now) {
            self.drawn = still(height);
        } else {
            toward(&mut self.drawn, look::LIST_SPRING, now, height);
        }
    }

    /// The time of the clock, never before the last event's.
    fn clock(&mut self) -> Duration {
        self.now = self.now.max(self.origin.elapsed());
        self.now
    }

    /// Opens the small surface that readies the renderer (see `warming`).
    pub fn warm_up(&mut self) -> Task<Message> {
        let (id, task) = Message::layershell_open(crate::warm_surface(crate::NAMESPACE));
        self.warming = Some((id, 0));
        task
    }

    /// Pins to the dock in the file at `path` instead of the user's (the tests).
    pub fn with_dock_file(mut self, path: std::path::PathBuf) -> Self {
        self.dock_file = Some(path);
        self
    }

    /// Runs the system commands with `session`; without one, they are refused.
    pub fn with_session(mut self, session: Arc<dyn Session>) -> Self {
        self.session = session;
        self
    }

    pub fn with_desktop(mut self, desktop: Arc<dyn Desktop>) -> Self {
        self.desktop = desktop;
        self
    }

    pub fn with_clipboard(mut self, clipboard: Clipboard) -> Self {
        self.clipboard = clipboard;
        self
    }

    /// The result waiting for its confirmation.
    pub fn armed(&self) -> Option<usize> {
        self.armed.map(|(index, _)| index)
    }

    /// Every result, in the order of the list.
    pub fn hits(&self) -> impl Iterator<Item = &Hit> {
        self.sections.iter().flat_map(|s| s.hits.iter())
    }

    /// Height of the panel as it is now: the search row, then the sections, or one line
    /// saying nothing matches.
    pub fn height(&self) -> f32 {
        if self.sherlock {
            // The whole conversation's panel, less on a short screen.
            let room = self.screen.map_or(f32::MAX, |(_, h)| {
                h - self.fit().top - look::dock_room(self.dock_icon) - look::SCREEN_GUTTER
            });
            // Down to what the conversation takes, once its area has said it: the header, the
            // conversation, the field, and the panel's padding and border around them.
            let wanted = self
                .sherlock_content
                .filter(|_| self.journal.is_none())
                .map_or(look::sherlock::HEIGHT, |content| {
                    look::sherlock::HEADER_HEIGHT
                        + content
                        + look::SEARCH_HEIGHT
                        + 2.0 * (look::PADDING + metrics::BORDER_WIDTH)
                });
            return wanted
                .min(look::sherlock::HEIGHT)
                .min(room)
                .max(look::panel_height(0, 3));
        }
        let rows = self.hits().count();
        if rows == 0 && !self.query.trim().is_empty() {
            return look::panel_height(0, 1);
        }
        look::panel_height(self.sections.len(), rows)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let frames = if self.animating() {
            window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        };
        let service = match &self.service {
            Some(inbox) => {
                Subscription::run_with(inbox.clone(), Inbox::stream).map(Message::Service)
            }
            None => Subscription::none(),
        };
        let screens = self
            .screens
            .as_ref()
            .map_or_else(Subscription::none, |events| {
                events.listen().filter_map(on_screen)
            });
        // Sherlock's state, only while his mascot shows in the panel (lot A-24e).
        let published = match &self.state {
            Some(path) if self.sherlock && self.panel_mascot => {
                Subscription::run_with(path.clone(), |path: &std::path::PathBuf| {
                    crate::sherlock::follow_state(path)
                })
                .map(Message::Published)
            }
            _ => Subscription::none(),
        };
        Subscription::batch([
            event::listen_with(on_event),
            frames,
            service,
            screens,
            published,
            Subscription::run(crate::appearance).map(Message::Theme),
            sherlock_ui::raster::drawn().map(|()| Message::IconDrawn),
        ])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        // What the user did not do leaves the menu as it is.
        match message {
            Message::Frame(at) => return self.frame(at),
            Message::Reloaded(sources) => return self.reloaded(&sources),
            Message::Theme(theme) => {
                color::set_active(theme);
                return Task::none();
            }
            Message::Screen(size) => return self.screen_changed(size),
            Message::IconDrawn => return Task::none(),
            Message::Sherlock(event) => {
                let now = self.clock();
                // The answer stays in the panel; « Continuer dans Sherlock » takes the
                // conversation on in the application (lot A-31, ADR 0058 section 6).
                self.conversation.apply(&event, now);
                self.conversation.type_in(now);
                return Task::none();
            }
            // A link of Sherlock's answer (lot A-31c): the web or mail only, by its browser.
            Message::Link(url) => {
                if !sherlock_ui::sherlock::markdown::openable(&url) {
                    tracing::info!("a link that is not of the web left closed");
                    return Task::none();
                }
                let command = Command {
                    program: "xdg-open".into(),
                    args: vec![url.into()],
                    dir: None,
                    app: None,
                };
                return self.start(&command);
            }
            Message::ContinueInApp => {
                if let Some(id) = self.conversation.id.clone() {
                    return self.continue_in_app(&id);
                }
                return Task::none();
            }
            Message::SherlockEnded => {
                let now = self.clock();
                self.conversation.closed(now);
                // What it did is in the journal now.
                if self.journal.is_some() {
                    return self.read_journal();
                }
                return Task::none();
            }
            Message::ShowJournal => {
                if self.journal.take().is_none() {
                    self.journal = Some(Vec::new());
                    return self.read_journal();
                }
                return operation::focus(REQUEST);
            }
            Message::JournalAll(all) => {
                self.journal_all = all;
                return Task::none();
            }
            Message::Journal(entries) => {
                if self.journal.is_some() {
                    self.journal = Some(entries);
                }
                return Task::none();
            }
            Message::Mascot(mascot) => {
                self.mascot = Some(mascot);
                return Task::none();
            }
            Message::PanelMascot(shown) => {
                self.panel_mascot = shown;
                return self.load_mascot();
            }
            Message::Published(state) => {
                self.published = state;
                return Task::none();
            }
            Message::Request(request) => {
                self.request = request;
                return Task::none();
            }
            Message::Submit => {
                let request = std::mem::take(&mut self.request);
                return self.ask_sherlock(request.trim());
            }
            Message::Key(Key::Enter) if self.sherlock => {
                let request = std::mem::take(&mut self.request);
                return self.ask_sherlock(request.trim());
            }
            Message::Key(Key::Escape) if self.sherlock => return self.leave_sherlock(),
            Message::Key(Key::Up | Key::Down | Key::Tab) if self.sherlock => return Task::none(),
            // A question from the search starts a conversation of its own (lot A-40).
            Message::Key(Key::Tab) if !self.query.trim().is_empty() => {
                let query = self.query.trim().to_owned();
                self.new_conversation();
                return self.open_sherlock(&query);
            }
            // An empty search: Tab brings the last conversation back, while it is recent.
            Message::Key(Key::Tab) if self.resumable() => return self.open_sherlock(""),
            Message::Key(Key::Tab) => return Task::none(),
            _ => {}
        }
        // A result's actions (lot A-46): Ctrl + K or a right click; Escape or Ctrl + K come back
        // to the results.
        match message {
            Message::Menu(index) if self.actions.is_none() => return self.open_actions(index),
            Message::Menu(_) => return Task::none(),
            Message::Key(Key::Actions) if self.actions.is_some() => return self.close_actions(),
            Message::Key(Key::Actions) => return self.open_actions(self.selected),
            Message::Key(Key::Escape) if self.actions.is_some() => return self.close_actions(),
            // The rows are the actions': the files walked change nothing until they close.
            Message::Refresh if self.actions.is_some() => return Task::none(),
            _ => {}
        }
        match message {
            Message::Surface(id) if self.warming.is_some_and(|(w, _)| w == id) => {}
            Message::Surface(id) => {
                self.surface = Some(id);
                // The opening starts with the surface's first frame.
                if !self.closing {
                    let now = self.clock();
                    self.presence = opening(now);
                }
                return operation::focus(QUERY);
            }
            // Super or Super + Space over Sherlock's panel: a new search, not a closing (lot
            // A-40); the conversation stays one key away.
            Message::Service(Request::Toggle) if self.shown() && self.sherlock => {
                return self.leave_sherlock();
            }
            Message::Service(Request::Toggle) if self.shown() => return self.close(),
            Message::Service(Request::Toggle) => return self.show(),
            Message::Service(Request::Hide) if self.shown() => return self.close(),
            // An alert's « Sherlock peut s'en occuper » (lot A-22): the panel, its request
            // written in the field, waiting for the user to send it.
            // A click on Sherlock's head in the bar (lot A-24c), or on Sherlock in the dock (lot
            // D-21o): his panel, as it was left; a second click closes it.
            Message::Service(Request::Sherlock) if self.shown() && self.sherlock => {
                return self.close();
            }
            // Sherlock's key over a search being typed: the query goes to him, as Tab does
            // (lot A-42).
            Message::Service(Request::Sherlock)
                if self.shown() && !self.query.trim().is_empty() =>
            {
                let query = self.query.trim().to_owned();
                self.new_conversation();
                return self.open_sherlock(&query);
            }
            Message::Service(Request::Sherlock) => {
                let shown = if self.shown() {
                    Task::none()
                } else {
                    self.show()
                };
                // As it was left, unless it is old: then a new one (lot A-40).
                if !self.resumable() {
                    self.new_conversation();
                }
                return shown.chain(self.open_sherlock(""));
            }
            Message::Service(Request::Ask(request)) => {
                let shown = if self.shown() {
                    Task::none()
                } else {
                    self.show()
                };
                // An alert's request is a conversation of its own (lot A-40).
                self.new_conversation();
                let opened = self.open_sherlock("");
                self.request = request;
                return shown.chain(opened);
            }
            Message::Dismiss if !self.closing => return self.close(),
            Message::Query(query) => {
                let before = self.height();
                self.query = query;
                self.selected = 0;
                return self.search(before);
            }
            Message::SherlockContent(height) => {
                if !self.sherlock
                    || self
                        .sherlock_content
                        .is_some_and(|h| (h - height).abs() < 0.5)
                {
                    return Task::none();
                }
                let before = self.height();
                self.sherlock_content = Some(height);
                if (self.height() - before).abs() < 0.5 {
                    return Task::none();
                }
                let now = self.clock();
                self.place(now);
                return self.resize();
            }
            Message::Refresh => {
                let before = self.height();
                return self.search(before);
            }
            Message::Key(Key::Down) => {
                let last = self.hits().count().saturating_sub(1);
                self.selected = (self.selected + 1).min(last);
                self.armed = None;
                self.slide_selection();
            }
            Message::Key(Key::Up) => {
                self.selected = self.selected.saturating_sub(1);
                self.armed = None;
                self.slide_selection();
            }
            Message::Key(Key::Enter) => return self.choose(self.selected),
            Message::Key(Key::Escape) => return self.close(),
            Message::Pick(index) => return self.choose(index),
            _ => {}
        }
        Task::none()
    }

    /// Asks the sources again for the query; the panel follows the number of rows, `before`
    /// being its height as drawn. The selected result stays selected wherever the new results
    /// put it, unless it is the first row, which stays the best match's (lot Q-320): a late
    /// batch (the files walked, the sources rebuilt) never moves the selection to another
    /// result. A new query starts from the first row.
    fn search(&mut self, before: f32) -> Task<Message> {
        let kept = (self.selected > 0)
            .then(|| self.selected_item(&self.items()))
            .flatten()
            .map(|(key, _)| key);
        self.actions = None;
        self.sections = source::search(
            &self.sources,
            &self.query,
            look::SECTION_RESULTS,
            self.fit().results,
        );
        if self.sections.is_empty() && self.query.trim().is_empty() {
            self.sections = self.idle_sections();
        }
        let items = self.items();
        let found = kept.and_then(|kept| {
            items.iter().find_map(|(key, _, kind)| match kind {
                Kind::Hit(index) if *key == kept => Some(*index),
                _ => None,
            })
        });
        self.selected =
            found.unwrap_or_else(|| self.selected.min(self.hits().count().saturating_sub(1)));
        self.armed = None;
        self.copied = None;
        let now = self.clock();
        self.place(now);
        if self.height() != before {
            return self.resize();
        }
        Task::none()
    }

    /// The actions of result `index` in place of the results (lot A-46): « Ouvrir », the
    /// dock for an application, then the result's own. A result without any keeps the list.
    fn open_actions(&mut self, index: usize) -> Task<Message> {
        let Some(hit) = self.hits().nth(index).cloned() else {
            return Task::none();
        };
        // The result itself first, as it was: Enter does what it did.
        let mut rows = vec![Hit {
            title: hit.title.clone(),
            subtitle: Some(texts::OPEN.get().to_owned()),
            tile: hit.tile.clone(),
            action: hit.action.clone(),
            app: hit.app.clone(),
            actions: Vec::new(),
        }];
        if let (Some(id), Some(path)) = (&hit.app, self.dock_file.as_deref()) {
            let pinned = dock::pins::is_pinned(path, id);
            let label = if pinned {
                dock_texts::UNPIN
            } else {
                dock_texts::KEEP
            };
            rows.push(Hit {
                title: label.get().to_owned(),
                subtitle: None,
                tile: Tile::Glyph(sherlock_ui::launcher::Glyph::Pin),
                action: Action::Pin(id.clone(), !pinned),
                app: None,
                actions: Vec::new(),
            });
        }
        rows.extend(hit.actions);
        if rows.len() < 2 || hit.action == Action::Disabled && rows.len() < 3 {
            return Task::none();
        }
        let before = self.height();
        let prior = std::mem::replace(
            &mut self.sections,
            vec![Section {
                title: texts::ACTIONS.get(),
                hits: rows,
            }],
        );
        self.actions = Some(Opened {
            prior,
            selected: index,
        });
        self.selected = 0;
        self.armed = None;
        self.copied = None;
        self.relaid(before)
    }

    /// Back from the actions to the results as they were.
    fn close_actions(&mut self) -> Task<Message> {
        let Some(opened) = self.actions.take() else {
            return Task::none();
        };
        let before = self.height();
        self.sections = opened.prior;
        self.selected = opened.selected.min(self.hits().count().saturating_sub(1));
        self.armed = None;
        self.copied = None;
        self.relaid(before)
    }

    /// The rows changed: they arrive in their places, the panel follows its new height.
    fn relaid(&mut self, before: f32) -> Task<Message> {
        let now = self.clock();
        self.place(now);
        if self.height() != before {
            return self.resize();
        }
        Task::none()
    }

    /// Keeps application `id` in the dock, or takes it out: the dock reads its file again at
    /// once.
    fn pin(&self, id: &str, pinned: bool) {
        let Some(path) = self.dock_file.as_deref() else {
            return;
        };
        match dock::pins::set(path, id, pinned) {
            Ok(_) => tracing::info!(id, pinned, "dock"),
            Err(error) => tracing::error!(%error, "cannot write the dock's file"),
        }
    }

    /// Fades the panel out; then the surface goes, or the program ends when it is not resident.
    fn close(&mut self) -> Task<Message> {
        if !self.closing {
            self.closing = true;
            let now = self.clock();
            toward(&mut self.presence, look::OPEN_SPRING, now, 0.0);
            if self.sherlock {
                return self.listening(false);
            }
        }
        Task::none()
    }

    /// Shows the panel again, its search empty, as a new launcher would be.
    fn show(&mut self) -> Task<Message> {
        let now = self.clock();
        // The frames of this opening only.
        self.frames = startup::Frames::default();
        self.query.clear();
        // Sherlock's panel never shows again by itself: an opening is a search (lot A-40).
        self.sherlock = false;
        self.journal = None;
        self.journal_all = false;
        self.sherlock_content = None;
        self.sections = self.idle_sections();
        self.selected = 0;
        self.armed = None;
        self.copied = None;
        self.actions = None;
        self.closing = false;
        self.settle_list();
        toward(&mut self.presence, look::OPEN_SPRING, now, 1.0);
        let mut tasks = vec![hide_other(service::APPLICATIONS)];
        // Read again once the panel is open, so that the reading never delays the opening.
        self.reload_due = !std::mem::replace(&mut self.fresh, false);
        match self.surface {
            Some(id) if self.parked => {
                // The opening starts from nothing, now.
                self.presence = opening(now);
                tasks.push(self.unpark(id));
            }
            // Still fading out: it comes back from where it is.
            Some(_) => tasks.push(operation::focus(QUERY)),
            None => {
                // A surface over the whole screen once the renderer is known to have alpha.
                self.full = sherlock_ui::surface::gpu_drawn() == Some(true);
                let settings = if self.full {
                    crate::screen_surface()
                } else {
                    crate::panel_surface(self.height(), self.fit())
                };
                let (id, task) = Message::layershell_open(settings);
                self.surface = Some(id);
                tasks.push(task);
            }
        }
        Task::batch(tasks)
    }

    /// Takes the sources rebuilt for this opening.
    fn reloaded(&mut self, sources: &Reloaded) -> Task<Message> {
        let Some((sources, walked)) = sources.0.lock().ok().and_then(|mut s| s.take()) else {
            return Task::none();
        };
        self.sources = sources;
        let before = self.height();
        let task = self.search(before);
        Task::batch([task, Task::perform(walked, |_| Message::Refresh)])
    }

    /// A frame: the time moves on; the surface goes once the panel faded out.
    fn frame(&mut self, at: Instant) -> Task<Message> {
        self.now = self.now.max(at.saturating_duration_since(self.origin));
        self.conversation.type_in(self.now);
        self.frames.tick(at);
        if let Some((id, seen)) = self.warming {
            // Drawn once: the renderer is ready, the surface can go.
            if seen >= 1 {
                self.warming = None;
                startup::step("renderer ready", Duration::ZERO);
                return Task::done(Message::RemoveWindow(id));
            }
            self.warming = Some((id, seen + 1));
        }
        let now = self.now;
        for place in &mut self.places {
            if place
                .arrives
                .is_some_and(|a| now >= a && Appear::ROW.entered(now - a))
            {
                place.arrives = None;
            }
        }
        let done = self.presence.is_done(self.now, look::OPEN_PRECISION);
        if done && !self.list_moving(now) {
            self.frames
                .report(if self.closing { "close" } else { "open" });
        }
        if done
            && !self.closing
            && std::mem::take(&mut self.reload_due)
            && let Some(reload) = self.reload.clone()
        {
            return Task::perform(async move { reload() }, |sources| {
                Message::Reloaded(Reloaded::new(sources))
            });
        }
        if !(self.closing && done) {
            return Task::none();
        }
        if !self.is_resident() {
            return iced::exit();
        }
        match self.surface {
            Some(id) if self.full => self.park(id),
            Some(id) => {
                self.surface = None;
                Task::done(Message::RemoveWindow(id))
            }
            None => Task::none(),
        }
    }

    /// Hides the surface without removing it: one transparent pixel in a corner, under the
    /// windows, without the keyboard. Its renderer keeps what it drew (the glyphs, the shaped
    /// texts, the layout): a new surface took 60 ms more to show its first frame. Only for the
    /// surface over the screen, drawn on the GPU with alpha; the panel's own surface goes.
    fn park(&mut self, id: Id) -> Task<Message> {
        self.parked = true;
        // The field let go: its caret would blink, and draw the surface again, while hidden.
        let unfocus = iced::advanced::widget::operate(
            iced::advanced::widget::operation::focusable::unfocus(),
        );
        Task::batch([
            unfocus,
            Task::done(Message::KeyboardInteractivityChange {
                id,
                keyboard_interactivity: KeyboardInteractivity::None,
            }),
            Task::done(Message::LayerChange {
                id,
                layer: Layer::Background,
            }),
            Task::done(Message::LayoutChange {
                id,
                anchor: Anchor::Top | Anchor::Left,
                size: LayerSize::px(1, 1),
            }),
        ])
    }

    /// Brings the parked surface back over the screen, with the keyboard.
    fn unpark(&mut self, id: Id) -> Task<Message> {
        self.parked = false;
        let screen = crate::screen_surface();
        Task::batch([
            Task::done(Message::LayoutChange {
                id,
                anchor: screen.anchor,
                size: screen.size,
            }),
            Task::done(Message::LayerChange {
                id,
                layer: screen.layer,
            }),
            Task::done(Message::KeyboardInteractivityChange {
                id,
                keyboard_interactivity: screen.keyboard_interactivity,
            }),
            operation::focus(QUERY),
        ])
    }

    /// Runs result `index`; the launcher closes once it is done.
    fn choose(&mut self, index: usize) -> Task<Message> {
        // A second Enter, or Enter then a click, before the exit is handled starts nothing.
        if self.closing {
            return Task::none();
        }
        let Some(hit) = self.hits().nth(index) else {
            return Task::none();
        };
        let (action, app) = (hit.action.clone(), hit.app.clone());
        match action {
            Action::Start(command) => {
                if let Some(app) = app {
                    self.learn(app);
                }
                self.start(&command)
            }
            Action::Ask(request) => {
                self.new_conversation();
                self.open_sherlock(&request)
            }
            Action::Resume => self.open_sherlock(""),
            Action::Draft(request) => {
                self.new_conversation();
                let opened = self.open_sherlock("");
                self.request = request;
                opened
            }
            Action::Pin(id, keep) => {
                self.pin(&id, keep);
                self.close_actions()
            }
            Action::Copy(value) => self.copy(index, value),
            Action::Window(id) => {
                self.desktop.activate(id);
                self.close()
            }
            Action::PutBack(id) => {
                self.desktop.put_back(id);
                self.close()
            }
            Action::Session(power) if power.needs_confirmation() => match self.armed {
                // Confirmed by a new press, not too soon: a double click or a key bounce
                // arms, never confirms (a held Enter never gets here, see `on_event`).
                Some((armed, at)) if armed == index && at.elapsed() >= look::CONFIRM_DELAY => {
                    self.run_session(power)
                }
                Some((armed, _)) if armed == index => Task::none(),
                _ => {
                    self.armed = Some((index, Instant::now()));
                    Task::none()
                }
            },
            Action::Session(power) => self.run_session(power),
            Action::Disabled => Task::none(),
        }
    }

    /// Application `app` started from here: kept in the recents' file, off the interface's
    /// thread (lot A-45).
    fn learn(&self, app: String) {
        let Some(path) = self.recents_path.clone() else {
            return;
        };
        let spawned = std::thread::Builder::new()
            .name("launcher-recents".into())
            .spawn(move || {
                let mut recents = crate::recents::Recents::read(&path);
                recents.record(&app, crate::recents::now());
                if let Err(error) = recents.write(&path) {
                    tracing::warn!(%error, "cannot write the launcher's recents");
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "cannot write the launcher's recents");
        }
    }

    fn run_session(&mut self, power: crate::source::Power) -> Task<Message> {
        match self.session.run(power) {
            Ok(()) => {
                tracing::info!(?power, "session command");
                self.close()
            }
            Err(error) => {
                tracing::error!(%error, "cannot run the session command");
                self.armed = None;
                Task::none()
            }
        }
    }

    fn copy(&mut self, index: usize, value: String) -> Task<Message> {
        match &self.clipboard {
            Clipboard::WlCopy(program) => {
                // `--`: the value is never read as an option.
                let command = Command {
                    program: program.clone(),
                    args: vec!["--".into(), value.into()],
                    dir: None,
                    app: None,
                };
                self.start(&command)
            }
            Clipboard::Toolkit => {
                self.copied = Some(index);
                iced::clipboard::write(value)
            }
        }
    }

    /// Starts `command` once the compositor gave the activation token of the click (lot Q-52):
    /// an application already open that gets the launch brings its window forward with it.
    /// The launcher closes meanwhile; a start that fails is only logged.
    fn start(&mut self, command: &Command) -> Task<Message> {
        let (spawn, command) = (Arc::clone(&self.spawn), command.clone());
        let start = move |token: Option<String>| match spawn(&command, token.as_deref()) {
            Ok(pid) => tracing::info!(program = ?command.program, pid, "started"),
            Err(error) => tracing::error!(%error, "cannot start the result"),
        };
        let ask = match self.surface {
            Some(id) => Task::done(Message::RequestActivationToken {
                id,
                sink: crate::launch::after_token(start),
            }),
            None => {
                start(None);
                Task::none()
            }
        };
        ask.chain(self.close())
    }

    /// Sherlock's model, read on the pool the first time he shows in the panel.
    fn load_mascot(&self) -> Task<Message> {
        if self.mascot.is_some() || !self.panel_mascot {
            return Task::none();
        }
        let presences = self.presences.clone();
        Task::perform(
            async move {
                // Dressed for the date, unless `seasons = off` (lot M-02).
                let date = desktop_config::sherlock::seasons(presences.as_deref())
                    .then(sherlock_3d::season::today)
                    .flatten();
                Mascot(sherlock_3d::locate::open(date).map(Arc::new))
            },
            Message::Mascot,
        )
    }

    /// Opens the panel « Demande à Sherlock » (lot A-19), and hands it `request` when there is
    /// one. Sherlock's model is read on the pool the first time.
    fn open_sherlock(&mut self, request: &str) -> Task<Message> {
        self.sherlock = true;
        self.sherlock_content = None;
        // The state is read again as the panel follows it: nothing of a former opening shows.
        self.published = sherlock_state::State::Rest;
        self.actions = None;
        // Opened with the panel: at its height at once.
        let now = self.clock();
        self.follow_height(now);
        // Whether Sherlock shows there, read off the interface thread each time; his model
        // then, once, only when he does.
        let presences = self.presences.clone();
        let mascot = Task::perform(
            async move { panel_mascot(presences.as_deref()) },
            Message::PanelMascot,
        );
        let asked = self.ask_sherlock(request);
        let listening = self.listening(true);
        Task::batch([
            self.resize(),
            mascot,
            asked,
            listening,
            operation::focus(REQUEST),
        ])
    }

    /// Hands `request` to Sherlock, unless empty or one already runs.
    fn ask_sherlock(&mut self, request: &str) -> Task<Message> {
        if request.is_empty() || self.conversation.running() {
            return Task::none();
        }
        let now = self.clock();
        match self
            .conversation
            .ask(self.conversations.as_ref(), request, now)
        {
            Some(events) => {
                let (task, handle) = Task::run(events, Message::Sherlock)
                    .chain(Task::done(Message::SherlockEnded))
                    .abortable();
                self.asking = Some(handle.abort_on_drop());
                task
            }
            None => Task::none(),
        }
    }

    /// Opens conversation `id` in Sherlock's application, given the activation token of the
    /// last press when the compositor grants one: `sherlock-app --open <id>`, which hands it to
    /// the application already open, if any. The launcher closes; the request keeps running in
    /// the service.
    fn continue_in_app(&mut self, id: &sherlock_conversations::Id) -> Task<Message> {
        let command = Command {
            program: crate::sherlock::app_program().into_os_string(),
            args: vec!["--open".into(), id.as_str().into()],
            dir: None,
            app: Some(String::from(crate::sherlock::APP_ID)),
        };
        self.start(&command)
    }

    /// Back to a new search, its field empty and focused, the conversation kept: « Reprendre
    /// la conversation » under the field, or Tab, brings it back (lot A-40).
    fn leave_sherlock(&mut self) -> Task<Message> {
        let before = self.height();
        self.sherlock = false;
        self.journal = None;
        self.query.clear();
        self.selected = 0;
        self.armed = None;
        self.copied = None;
        let rest = self.listening(false);
        let searched = self.search(before);
        let now = self.clock();
        self.follow_height(now);
        Task::batch([searched, self.resize(), rest, operation::focus(QUERY)])
    }

    /// Whether the panel's conversation can be brought back: it has a request, and it runs or
    /// ended less than `look::RESUME_FOR` ago. An older one is the application's history.
    pub fn resumable(&mut self) -> bool {
        let now = self.clock();
        self.conversation.exchanges.last().is_some_and(|last| {
            last.ended
                .is_none_or(|ended| now.saturating_sub(ended) < look::RESUME_FOR)
        })
    }

    /// The sections of an empty search: « Reprendre la conversation » while there is one to
    /// bring back, then the applications started last (lot A-45), as many as the panel holds.
    fn idle_sections(&mut self) -> Vec<Section> {
        let mut sections = self.resume_section();
        let taken: usize = sections.iter().map(|s| s.hits.len()).sum();
        let room = self.fit().results.saturating_sub(taken);
        sections.extend(source::recent(&self.sources, room));
        sections
    }

    /// « Reprendre la conversation » while there is one to bring back, nothing otherwise.
    fn resume_section(&mut self) -> Vec<Section> {
        if !self.resumable() {
            return Vec::new();
        }
        let request = self
            .conversation
            .exchanges
            .last()
            .map(|e| e.request.lines().next().unwrap_or_default().to_owned())
            .unwrap_or_default();
        vec![Section {
            title: texts::SHERLOCK.get(),
            hits: vec![Hit {
                title: texts::RESUME.get().to_owned(),
                subtitle: Some(texts::resume_line(&request)),
                tile: Tile::Sherlock,
                action: Action::Resume,
                app: None,
                actions: Vec::new(),
            }],
        }]
    }

    /// Forgets the panel's conversation for a new one: its events stop reaching the panel,
    /// a request still running goes on in the service, and the application keeps it all.
    fn new_conversation(&mut self) {
        self.asking = None;
        self.conversation = crate::sherlock::Conversation::default();
        self.request.clear();
        self.journal = None;
        self.sherlock_content = None;
    }

    /// Tells the compositor the new height of the surface, when it is the panel alone.
    fn resize(&self) -> Task<Message> {
        let Some(id) = self.surface.filter(|_| !self.full) else {
            return Task::none();
        };
        let settings = crate::surface(self.height(), self.fit());
        Task::batch([
            Task::done(Message::LayoutChange {
                id,
                anchor: settings.anchor,
                size: settings.size,
            }),
            Task::done(Message::MarginChange {
                id,
                margin: settings.margin,
            }),
        ])
    }

    /// The screen of the surface, or its size, changed: the panel takes its place and its
    /// number of results there.
    fn screen_changed(&mut self, size: Option<(i32, i32)>) -> Task<Message> {
        let size = size
            .filter(|(w, h)| *w > 0 && *h > 0)
            .map(|(w, h)| (w as f32, h as f32));
        if size.is_none() || size == self.screen {
            return Task::none();
        }
        let before = self.height();
        self.screen = size;
        self.dock_icon = dock_icon(self.dock_file.as_deref());
        let resize = self.resize();
        if self.query.trim().is_empty() {
            return resize;
        }
        Task::batch([resize, self.search(before)])
    }

    pub fn view(&self, id: Id) -> Element<'_, Message> {
        if self.warming.is_some_and(|(w, _)| w == id) {
            return view_warm_up();
        }
        let started = Instant::now();
        let view = if self.full {
            self.view_screen()
        } else {
            self.view_moving()
        };
        startup::first(&FIRST_VIEW, "first view");
        tracing::trace!(took_ms = startup::millis(started.elapsed()), "view");
        view
    }

    /// The panel at its opacity and scale of the moment.
    fn view_moving(&self) -> Element<'_, Message> {
        let shown = self.presence() as f32;
        let scale = look::OPEN_SCALE + (1.0 - look::OPEN_SCALE) * shown;
        // Built faded, so that what takes its color when it is built (the titles, the icons)
        // fades with what takes it when it is drawn (lot A-56).
        let panel = color::with_opacity(shown, || self.view_panel());
        reveal(panel)
            .opacity(shown.clamp(0.0, 1.0))
            .scale(scale, (0.5, 0.0))
            .into()
    }

    /// The whole screen: the panel at its place, and around it what closes the launcher on a
    /// click, which goes no further, as Spotlight does.
    pub fn view_screen(&self) -> Element<'_, Message> {
        let panel = mouse_area(self.view_moving())
            .on_press(Message::Inside)
            .on_right_press(Message::Inside);
        let placed = container(panel)
            .padding(Padding {
                top: self.fit().top,
                ..Padding::ZERO
            })
            .center_x(Length::Fill);
        let beside = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Message::Dismiss)
            .on_right_press(Message::Dismiss)
            .on_middle_press(Message::Dismiss);
        stack![beside, placed]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    pub fn view_panel(&self) -> Element<'_, Message> {
        if self.sherlock {
            let content = crate::sherlock::view(
                &self.conversation,
                self.panel_mascot
                    .then(|| self.mascot.as_ref().and_then(|m| m.0.clone())),
                self.published,
                self.now,
                crate::sherlock::Field {
                    text: &self.request,
                    on_input: Box::new(Message::Request),
                    on_submit: Message::Submit,
                    id: iced::widget::Id::new(REQUEST),
                    on_continue: Message::ContinueInApp,
                    on_content: Box::new(Message::SherlockContent),
                },
                crate::sherlock::Journal {
                    entries: self.journal.as_deref(),
                    all: self.journal_all,
                    toggle: Message::ShowJournal,
                    filter: Box::new(Message::JournalAll),
                },
            );
            let panel = container(content)
                .width(self.fit().width)
                .height(self.drawn_height())
                .padding(look::PADDING + metrics::BORDER_WIDTH)
                .clip(true)
                .style(look::panel);
            return sherlock_ui::glass::glass(panel, look::RADIUS).into();
        }
        let p = color::palette();
        let field = text_input(texts::PLACEHOLDER.get(), &self.query)
            .id(QUERY)
            .on_input(Message::Query)
            .size(look::query_size())
            .padding(0)
            .style(look::query);
        let search = row![
            ui::icon(Icon::Search, look::SEARCH_ICON, p.accent_text),
            field,
            key_cap(texts::ESCAPE.get(), false),
        ]
        .spacing(look::GAP)
        .align_y(Alignment::Center)
        .padding([0.0, look::SEARCH_PADDING])
        .height(look::SEARCH_HEIGHT);
        let divider = container(Space::new())
            .width(Length::Fill)
            .height(metrics::BORDER_WIDTH)
            .style(look::divider);
        let mut list = column![search, divider];
        let items = self.items();
        for (key, _, kind) in &items {
            let pose = self.pose(key);
            let item = color::with_opacity(pose.opacity, || match kind {
                Kind::Label(place) => {
                    let section = self.sections.get(*place)?;
                    let (top, side, bottom) = look::SECTION_PADDING;
                    Some(
                        container(ui::section_label(section.title))
                            .padding(iced::Padding {
                                top,
                                right: side,
                                bottom,
                                left: side,
                            })
                            .into(),
                    )
                }
                Kind::Hit(index) => self
                    .hits()
                    .nth(*index)
                    .map(|hit| self.view_hit(hit, *index)),
            });
            let Some(item) = item else {
                continue;
            };
            // One motion for the whole row, its tile and its words together, kept in its slot.
            list = list.push(reveal(item).pose(pose).clip_margin(0.0));
        }
        if items.is_empty() && !self.query.trim().is_empty() {
            let nothing = ui::body(texts::NOTHING.get()).color(p.text_secondary);
            list = list.push(
                container(nothing)
                    .height(look::ROW_HEIGHT)
                    .padding([0.0, look::ROW_PADDING])
                    .center_y(look::ROW_HEIGHT),
            );
        }
        // The selection, a veil sliding under the rows. The list stays the stack's second layer
        // with or without results: a tree that changed shape would rebuild the search field and
        // drop its focus at the first letter (lot Q-45).
        let veil: Element<'_, Message> = if self.hits().next().is_some() {
            let above = look::SEARCH_HEIGHT + metrics::BORDER_WIDTH;
            column![
                Space::new().height(above + self.highlight.value(self.now) as f32),
                reveal(
                    container(Space::new())
                        .width(Length::Fill)
                        .height(look::ROW_HEIGHT)
                        .style(look::selection)
                )
                .pose(self.veil_pose())
                .clip_margin(0.0),
            ]
            // The first layer gives the stack its size: the whole panel, not the veil's rows.
            .height(Length::Fill)
            .into()
        } else {
            Space::new().width(Length::Fill).height(Length::Fill).into()
        };
        let content = stack![veil, list];
        let panel = container(content)
            .width(self.fit().width)
            .height(self.drawn_height())
            .padding(look::PADDING + metrics::BORDER_WIDTH)
            .clip(true)
            .style(look::panel);
        // The blur behind its glass (lot D-37b).
        sherlock_ui::glass::glass(panel, look::RADIUS).into()
    }

    /// The line under a result: its own, or what its first Enter or copy did.
    fn subtitle<'a>(&self, hit: &'a Hit, index: usize) -> Option<&'a str> {
        if self.armed() == Some(index) {
            Some(texts::CONFIRM.get())
        } else if self.copied == Some(index) {
            Some(texts::COPIED.get())
        } else {
            hit.subtitle.as_deref()
        }
    }

    /// How far the selection veil is on result `index`: 1 on it, 0 a row away or more.
    fn veil_reached(&self, index: usize) -> f32 {
        let Some(top) = self
            .items()
            .iter()
            .find(|(_, _, kind)| *kind == Kind::Hit(index))
            .map(|(_, top, _)| *top)
        else {
            return 0.0;
        };
        let away = (self.highlight.value(self.now) as f32 - top).abs();
        (1.0 - away / look::ROW_HEIGHT).clamp(0.0, 1.0)
    }

    fn view_hit<'a>(&self, hit: &'a Hit, index: usize) -> Element<'a, Message> {
        let selected = index == self.selected;
        // « Demander à Sherlock » reads as any other result: Sherlock's tile tells it apart, the
        // cream row of the board stood out too much on the glass (UI-03).
        let sherlock = hit.tile == Tile::Sherlock;
        let p = color::palette();
        let (title_font, title_color, line_color) = if sherlock {
            (typography::ui_semibold(), p.text_primary, p.text_secondary)
        } else {
            (typography::ui_medium(), p.text_primary, p.text_secondary)
        };
        // One line each, ending with « … » when too long: a long file name or path never
        // wraps in its row nor pushes the key cap out (L-2).
        let mut words = column![
            ui::ellipsis(hit.title.as_str())
                .font(title_font)
                .color(title_color)
                .width(Length::Fill)
        ]
        .width(Length::Fill);
        if let Some(subtitle) = self.subtitle(hit, index) {
            words = words.push(
                ui::ellipsis(subtitle)
                    .size(typography::small_size())
                    .color(line_color)
                    .width(Length::Fill),
            );
        }
        let mut line = row![tile(&hit.tile, &hit.title), words]
        .spacing(look::GAP)
        // The whole height of the row, so that a result without a second line has its tile and
        // its title in the middle of the row, not at its top (Q-21).
        .height(Length::Fill)
        .align_y(Alignment::Center);
        // Its actions, Ctrl + K away (lot A-46), then Enter.
        let more = !hit.actions.is_empty() || hit.app.is_some();
        // The keys of the selected row show as the veil reaches it (lot A-56).
        let reached = self.veil_reached(index);
        if selected && more && self.actions.is_none() {
            line = line.push(faded(reached, || key_cap(texts::ACTIONS_KEY.get(), true)));
        }
        if selected && hit.action != Action::Disabled {
            line = line.push(faded(reached, || key_cap(texts::ENTER.get(), true)));
        }
        let row = button(line)
            .on_press(Message::Pick(index))
            .width(Length::Fill)
            .height(look::ROW_HEIGHT)
            .padding([0.0, look::ROW_PADDING]);
        // The selection is the veil sliding under the rows (`view_panel`).
        // It sinks under a press, as the kit's controls do (lot UX-32c): seen while the button
        // is down, before the launcher closes on its release.
        let row = ui::pressable(row.style(look::row(false)), true);
        if more && self.actions.is_none() {
            mouse_area(row).on_right_press(Message::Menu(index)).into()
        } else {
            row
        }
    }
}

/// The screen of the surface, from iced_exwlshell's events.
fn on_screen(event: ShellEvent) -> Option<Message> {
    match event {
        ShellEvent::WindowOutputChanged { output, .. } => {
            Some(Message::Screen(output.and_then(|o| o.info.logical_size)))
        }
        _ => None,
    }
}

/// The side of the dock's icons at rest, from its configuration file; the default without one.
fn dock_icon(path: Option<&std::path::Path>) -> f32 {
    path.and_then(|path| dock_config::DockConfig::load(path).ok())
        .map_or(sherlock_ui::metrics::DOCK_ICON, |(config, _)| {
            config.icon_size
        })
}

/// Set once the first view is built, for the log of the start.
static FIRST_VIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the surface that readies the renderer draws: text in the interface fonts and an icon,
/// so that the fonts and the SVG renderer are loaded too, and whether the GPU draws
/// (`Elevation::Flat` learns it).
pub fn view_warm_up<'a, M: 'a>() -> Element<'a, M> {
    let p = color::palette();
    let content = row![
        ui::icon(Icon::Search, look::SEARCH_ICON, p.accent_text),
        text(texts::PLACEHOLDER.get()).size(look::query_size()),
        ui::body(texts::APPLICATIONS.get()).font(typography::ui_medium()),
        ui::section_label(texts::FILES.get()),
    ];
    shadowed(content, 0.0, Elevation::Flat).into()
}

/// Asks the resident service `name` to hide, if it runs: another overlay of the shell opens.
pub fn hide_other<M: Send + 'static>(name: &'static str) -> Task<M> {
    let Some(dir) = crate::instance::runtime_dir() else {
        return Task::none();
    };
    Task::future(async move {
        // Nobody listening is the usual case: nothing to hide.
        let _ = service::send(&service::socket(&dir, name), Request::Hide);
    })
    .discard()
}

/// The tile left of a result: an application's icon or initial, a glyph, or Sherlock.
fn tile<'a>(tile: &Tile, title: &str) -> Element<'a, Message> {
    match tile {
        // In a box of the tile's size, as every other tile: icons centred, titles aligned (UI-03).
        // Smooth edges on the GPU (UI-05), at its optical size, as in the dock (D-77).
        // Its opacity, the row's: an image takes no color, it is given its opacity (lot A-56).
        Tile::App(Some(path)) => container(
            sherlock_ui::raster::app_icon(&icon_handle(path), look::APP_ICON)
                .opacity(color::opacity()),
        )
        .center(look::TILE)
        .into(),
        Tile::App(None) => {
            let initial = title
                .chars()
                .next()
                .and_then(|c| c.to_uppercase().next())
                .unwrap_or('?');
            container(
                text(initial.to_string())
                    .font(typography::ui_semibold())
                    .size(look::tile_letter_size()),
            )
            .center(look::TILE)
            .style(look::tile)
            .into()
        }
        Tile::Glyph(glyph) => {
            let stroke = look::Colors::of(color::palette()).glyph_tile(*glyph).1;
            container(
                svg(glyph_handle(*glyph))
                    .width(look::TILE_GLYPH)
                    .height(look::TILE_GLYPH)
                    .opacity(color::icon_opacity(stroke))
                    .style(move |_, _| svg::Style {
                        color: Some(stroke.into()),
                    }),
            )
            .center(look::TILE)
            .style(look::glyph_tile(*glyph))
            .into()
        }
        Tile::Sherlock => container(ui::logo(Logo::Color, look::TILE))
            .center(look::TILE)
            .into(),
        // The emoji font's own colors (lot A-55); several code points make one.
        Tile::Emoji(emoji) => container(
            text(emoji.clone())
                .size(look::TILE_EMOJI_SIZE)
                .shaping(text::Shaping::Advanced),
        )
        .center(look::TILE)
        .into(),
    }
}

/// The SVG of a glyph, built once.
fn glyph_handle(glyph: Glyph) -> svg::Handle {
    static HANDLES: std::sync::OnceLock<Vec<svg::Handle>> = std::sync::OnceLock::new();
    let all = HANDLES.get_or_init(|| {
        Glyph::ALL
            .iter()
            .map(|g| svg::Handle::from_memory(g.svg().into_bytes()))
            .collect()
    });
    Glyph::ALL
        .iter()
        .position(|g| *g == glyph)
        .and_then(|i| all.get(i))
        .cloned()
        .unwrap_or_else(|| svg::Handle::from_memory(glyph.svg().into_bytes()))
}

/// An icon file, SVG or PNG: `sherlock_ui::raster` reads it, with its bounds (no file named
/// inside an SVG is read), and draws it.
pub fn icon_handle(path: &Path) -> svg::Handle {
    svg::Handle::from_path(path)
}

/// A key name in its cap, on the search row or on the selected result (`in_row`).
fn key_cap<'a>(name: &'a str, in_row: bool) -> Element<'a, Message> {
    let (vertical, side) = if in_row {
        look::KEY_PADDING_ROW
    } else {
        look::KEY_PADDING
    };
    container(text(name).size(look::key_size()))
        .padding([vertical, side])
        .style(look::key(in_row))
        .into()
}

/// The arrows, Enter and Escape, even when the search field took them. A held Enter repeats
/// nothing: every Enter is a new press, so a key held down never confirms a session command.
pub fn on_event(event: Event, _: event::Status, _: Id) -> Option<Message> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        repeat,
        modifiers,
        ..
    }) = event
    else {
        return None;
    };
    let key = match key {
        keyboard::Key::Character(c) if modifiers.control() && c.as_str() == "k" => Key::Actions,
        keyboard::Key::Named(Named::ArrowUp) => Key::Up,
        keyboard::Key::Named(Named::ArrowDown) => Key::Down,
        keyboard::Key::Named(Named::Enter) if !repeat => Key::Enter,
        keyboard::Key::Named(Named::Escape) => Key::Escape,
        keyboard::Key::Named(Named::Tab) => Key::Tab,
        _ => return None,
    };
    Some(Message::Key(key))
}

/// `build` faded to `opacity`, what it colors when built and when drawn alike.
fn faded<'a>(opacity: f32, build: impl FnOnce() -> Element<'a, Message>) -> Element<'a, Message> {
    reveal(color::with_opacity(opacity, build))
        .opacity(opacity)
        .into()
}

/// The selection veil at rest on `top`: it follows the keyboard on the spring of what follows
/// the pointer and the selection (`motion::spring::BRISK`).
fn veil_at(top: f32) -> Animation {
    Animation::new(
        motion::spring::BRISK,
        f64::from(top),
        f64::from(top),
        Duration::ZERO,
    )
}

/// The panel opening from nothing at `now`; open at once while nothing may move.
fn opening(now: Duration) -> Animation {
    let from = if motion::still() { 1.0 } else { 0.0 };
    Animation::new(look::OPEN_SPRING, from, 1.0, now)
}

/// `animation` heading for `to` from where it is; there at once while nothing may move
/// (« Réduire les animations »).
fn toward(animation: &mut Animation, spring: motion::Spring, now: Duration, to: f32) {
    if motion::still() {
        *animation = Animation::new(spring, f64::from(to), f64::from(to), now);
    } else {
        animation.retarget(now, f64::from(to));
    }
}

/// An animation at rest on `value`.
fn still(value: f32) -> Animation {
    Animation::new(
        look::LIST_SPRING,
        f64::from(value),
        f64::from(value),
        Duration::ZERO,
    )
}
