//! The window's state: the tabs, each a grid of panes, the panes' terminals, the search, the
//! right-click menu and Sherlock's panel; and how every message changes them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Direction as Way, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use iced::futures::channel::mpsc::UnboundedSender;
use iced::widget::pane_grid::{self, Axis};
use iced::{Subscription, Task, window};
use serde_json::Value;
use sherlock_conversations::client::Client;
use sherlock_conversations::{Id, Source};
use sherlock_ui::animated::{self, Level};
use sherlock_ui::color::{Theme, ThemeFade};
use sherlock_ui::terminal::{self as look, text as t};

use crate::grid::{GridEvent, Highlights};
use crate::input::{Action, Direction};
use crate::pane::{GridSize, Launch, Note, Pane, PaneId};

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
    /// The channel the panes tell the window through, once its subscription runs.
    Ready(UnboundedSender<(PaneId, Note)>),
    Note(PaneId, Note),
    Grid(PaneId, GridEvent),
    Action(Action),
    /// A tab clicked, or its close button.
    SelectTab(usize),
    CloseTab(usize),
    /// The pointer over a tab, or off it: its cross shows.
    HoverTab(usize, bool),
    /// The split between two panes dragged.
    Resized(pane_grid::ResizeEvent),
    /// What the clipboard held, to paste into the pane with the keyboard.
    Pasted(Option<String>),
    /// The right-click menu's entries, and its closing.
    Menu(MenuAction),
    CloseMenu,
    /// The search: its field, the previous or next match, its closing.
    SearchInput(String),
    SearchNext(bool),
    CloseSearch,
    /// Sherlock's answer: the conversation made and asked, its events, the panel closed.
    Asked(Result<Id, String>),
    Event(Value),
    ClosePanel,
    /// The title bar's Sherlock button, Ctrl + Maj + S (lot SH-09): the tab's panel shown or
    /// hidden, its field taking the keyboard.
    TogglePanel,
    /// The panel's field: typed, sent, clicked (it takes the keyboard from the pane).
    PanelInput(String),
    PanelSubmit,
    PanelFocus,
    /// « Échap » in the panel's field: the keyboard goes back to the pane.
    PanelLeave,
    /// « Joindre la dernière commande »: the user's consent to what the panel sends with his
    /// question, off at first.
    PanelContext(bool),
    /// The passage chosen with « Demander à Sherlock », taken off the next question (lot SH-09).
    PanelUnquote,
    /// A shell block's « Exécuter »: the panel asks first; « Lancer » runs it in the tab.
    RunAsked(String),
    RunConfirmed,
    RunCancelled,
    /// A question sent in the panel's conversation: done, or refused with its word.
    Followed(Result<(), String>),
    OpenInSherlock,
    OpenLink(String),
    CopyText(String),
    /// A code block's « Insérer » in Sherlock's panel (lot SH-04): typed on the prompt of the
    /// pane with the keyboard, pasted, never run.
    InsertCommand(String),
    Theme(Theme),
    Frame(Instant),
    /// The window's new size, where the menu must fit.
    WindowSize(iced::Size),
    Window(WindowAction),
    WindowClosed(window::Id),
    /// A message of the shown conversation that asks for nothing here.
    Nothing,
    /// What a pane's folder holds, read off the window's thread.
    Context(PaneId, Box<crate::context::Context>),
    /// A block: text selected in its output, its buttons, Sherlock's under it.
    OutputSelected((PaneId, u64), String),
    /// A click on a folder's pill: the folder opens in the file manager (lot T-07b).
    OpenFolder(PaneId, std::path::PathBuf),
    /// Ctrl+click on a link of a finished block's output (lot T-07b).
    OutputLink(PaneId, crate::row_links::Target),
    Block(PaneId, u64, BlockAction),
    /// A recipe of the sidebar or the palette, run in a new block.
    RunRecipe(String),
    /// « Ouvrir un terminal dedans »: a new tab in a container of the project.
    OpenContainer(String),
    /// The palette, the history and the question to Sherlock.
    PaletteInput(String),
    PaletteMove(i32),
    PaletteSubmit,
    PaletteChoose(usize),
    ClosePalette,
    /// The menus in the bar: served, or an entry clicked.
    MenuBar(crate::menubar::Event),
    /// Files or text dropped on the window (lot T-03).
    Dropped(crate::dnd::Drop),
    /// The saved SSH hosts: their palette, form and key card (lot T-05).
    Hosts(crate::hosts::HostMsg),
    /// « Serveurs », the home of remote machines (lot T-17).
    Home(crate::servers::HomeMsg),
    /// The files of the tab's host, beside its terminal (lot T-22).
    Files(crate::files_panel::FilesMsg),
    /// A notification of a long command clicked: its pane is shown (lot T-06).
    ShowPane(PaneId),
    /// A tab pressed: it is shown, and may be dragged along the bar or out of it.
    TabPress(usize),
    /// The pointer and the button's release while a tab is held, in the window.
    TabPointer(iced::Point),
    TabRelease,
    /// A tab's right-click menu, its entries, its closing.
    TabMenu(usize),
    CloseTabMenu,
    /// « Déplacer vers une nouvelle fenêtre ».
    MoveTabToWindow(usize),
    /// What window `.0` saw: an event of a listening subscription, which hears every window,
    /// for this one only.
    Seen(window::Id, Box<Message>),
    /// A message of window `.0`'s view or subscriptions, for the windows (`windows`).
    In(window::Id, Box<Message>),
    /// What the thread of the drags tells the windows (`dnd::Told`).
    Told(crate::dnd::Told),
}

/// What a block's buttons do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockAction {
    /// A click on its header: the block becomes the chosen one (lot T-09).
    Choose,
    Copy,
    Rerun,
    Fold,
    Fix,
    Explain,
    /// Runs Sherlock's command: the user's own click.
    RunFix,
    Dismiss,
    /// « Désactiver » on the card that explains the commands asked in words (lot T-15).
    TurnOff,
}

/// What the overlay at the top asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteMode {
    Commands,
    History,
    Ask,
    /// The saved SSH hosts (lot T-05).
    Hosts,
    /// The snippets (lot T-20).
    Snippets,
}

/// The overlay: its mode, what is typed, the entry chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub mode: PaletteMode,
    pub query: String,
    pub chosen: usize,
}

/// An entry of the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Action(Action, &'static str, Option<&'static str>),
    Recipe(String, Option<String>),
    History(String),
    /// A saved host, and the two entries after them.
    Host(Box<remote_hosts::Host>),
    NewHost,
    ImportHosts,
    /// A snippet, and its place in the store (lot T-20).
    Snippet(usize, Box<remote_hosts::Snippet>),
}

impl Entry {
    pub fn label(&self) -> String {
        match self {
            Self::Action(_, label, _) => (*label).to_owned(),
            Self::Recipe(command, _) => look::palette_recipe(command),
            Self::History(command) => command.clone(),
            Self::Host(host) => host.name.clone(),
            Self::NewHost => crate::hosts::text::NEW.get().to_owned(),
            Self::ImportHosts => crate::hosts::text::IMPORT.get().to_owned(),
            Self::Snippet(_, snippet) => snippet.name.clone(),
        }
    }
}

/// An entry of the right-click menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAction {
    Copy,
    Paste,
    SelectAll,
    OpenLink(String),
    CopyLink(String),
    SplitRight,
    SplitDown,
    Search,
    Explain,
    /// The selection, joined to a question in the tab's panel (lot SH-09).
    AskSherlock,
    ClosePane,
}

/// The right-click menu: where it opens in the window, the link under the pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub at: iced::Point,
    pub link: Option<String>,
    /// Something is selected: « Demander à Sherlock » joins it (lot SH-09).
    pub selection: bool,
}

/// A tab: its panes, the one with the keyboard, and the pointer over it (its cross fades in).
pub struct Tab {
    pub panes: pane_grid::State<PaneId>,
    pub focus: pane_grid::Pane,
    pub hovered: Level,
    /// What tells it apart while tabs come and go (lot SH-09).
    pub key: u64,
    /// Its Sherlock panel while another tab is shown (lot SH-09).
    pub parked: Option<Panel>,
    /// What is typed in one pane goes to all (lot T-23).
    pub broadcast: bool,
}

/// The search of the pane with the keyboard.
pub struct Search {
    pub query: String,
    regex: Option<RefCell<RegexSearch>>,
    /// The match chosen, in the grid.
    pub current: Option<Match>,
    /// Matches found in the whole scrollback, for the count.
    pub count: usize,
}

/// Sherlock's panel: the conversation asked about the last error, followed.
pub struct Panel {
    pub id: Option<Id>,
    pub thread: sherlock_app::thread::Thread,
    pub generation: u64,
    /// The block it is about; a fix's conversation is followed without the panel shown, its
    /// command then proposed in the block.
    pub origin: Option<(PaneId, u64)>,
    pub fix: bool,
    /// Shown beside the panes (a fix's conversation is followed hidden, lot SH-09).
    pub shown: bool,
    /// The question being typed, and whether the field has the keyboard rather than the pane.
    pub field: String,
    pub typing: bool,
    /// The last command and its output go with the question: the user's choice, each time.
    pub context: bool,
    /// A passage of the pane the user chose to join, bounded and masked (lot SH-09).
    pub quote: Option<String>,
    /// A command of Sherlock's that the user asked to run, waiting for « Lancer ».
    pub confirm: Option<String>,
    /// The requests the conversation had when a fix was asked in it (lot SH-09c): only the
    /// answer to the fix's own request is read for its command.
    pub fix_after: usize,
}

impl Panel {
    /// A panel for a new conversation, shown or not.
    pub fn new(generation: u64, origin: Option<(PaneId, u64)>, fix: bool) -> Self {
        Self {
            id: None,
            thread: sherlock_app::thread::Thread::default(),
            generation,
            origin,
            fix,
            shown: !fix,
            field: String::new(),
            typing: false,
            context: false,
            quote: None,
            confirm: None,
            fix_after: 0,
        }
    }
}

/// The window.
pub struct App {
    pub(crate) notes: Option<UnboundedSender<(PaneId, Note)>>,
    pub panes: HashMap<PaneId, Pane>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub(crate) next: PaneId,
    /// The size of the cells' text, at the text size as designed: Ctrl + plus and minus move
    /// it, `shown_size` gives it at the text size of « Apparence » (lot PZ-06).
    pub font_size: f32,
    /// What the first pane runs (`-e`), and where.
    pub(crate) launch: Launch,
    pub menu: Option<Menu>,
    /// The overlay that just opened and when: it arrives (`arrive`, lot UX-11). Kept once it
    /// is in place: it is then drawn at rest.
    pub overlay_arrived: Option<(crate::arrive::Overlay, Instant)>,
    pub search: Option<Search>,
    /// The Sherlock panel of the tab shown; each tab keeps its own (lot SH-09).
    pub panel: Option<Panel>,
    /// The key of the tab `panel` belongs to, and the next key of a tab.
    pub(crate) panel_tab: u64,
    pub(crate) tab_keys: u64,
    pub(crate) client: Option<Client>,
    pub notice: Option<String>,
    /// What a shortcut or a menu entry just did, said for a moment at the bottom of the
    /// window (lot UX-33): « Copié ».
    pub said: sherlock_ui::confirm::Notice,
    theme: ThemeFade,
    pub(crate) main: Option<window::Id>,
    /// The window's size, in logical pixels.
    pub size: iced::Size,
    /// The project's sidebar is wanted (shown when the window is wide enough).
    pub sidebar: bool,
    pub palette: Option<Palette>,
    pub history: crate::history::History,
    /// The last text selected in a block's output, for « Copier ».
    pub selected: Option<String>,
    /// Sherlock under the failed blocks, by pane and block.
    pub help: HashMap<(PaneId, u64), crate::help::Help>,
    /// The menus served in the bar, to tell them the sidebar's state.
    pub(crate) menubar: Option<crate::menubar::MenuBar>,
    /// The time the prompt shows, fixed: for the captures. The machine's otherwise.
    pub clock: Option<String>,
    /// Where each pane was drawn, for a drop (`place`).
    pub places: crate::place::Places,
    /// The heights of the blocks at the last layout, for the keyboard's moves (lot T-09).
    pub heights: crate::place::Heights,
    /// Where the choices that last are kept (lot T-12); none in the tests.
    pub prefs_path: Option<std::path::PathBuf>,
    /// `#` at the prompt asks Sherlock for a command (lot T-10): on by default when Sherlock's
    /// service is there, unless the user turned it off (lot T-15).
    pub words: bool,
    /// The choices the user made, kept in `inquiry.conf` (lot T-15): only those are written.
    pub prefs: crate::prefs::Prefs,
    /// When each pane last showed a program's notification (lot T-06b).
    pub(crate) notified: HashMap<PaneId, std::time::Instant>,
    /// The saved SSH hosts (lot T-05), read when first wanted.
    pub hosts: crate::hosts::Hosts,
    /// « Serveurs », their home in a tab of its own (lot T-17).
    pub home: crate::servers::Home,
    /// The panel of the tab's host's files (lot T-22).
    pub files: crate::files_panel::Files,
    /// The panes told to broadcast, by tab (lot T-23).
    pub broadcast_told: crate::broadcast::Told,
    /// Where each tab was drawn in the bar, for a tab dropped on it.
    pub tab_places: crate::place::TabPlaces,
    /// The tab held, and its right-click menu.
    pub tab_press: Option<crate::tabs::Press>,
    pub tab_menu: Option<crate::tabs::TabMenu>,
    /// Where a tab carried over the bar would go.
    pub tab_slot: Option<usize>,
    /// What the window asks of the windows (`windows`): another window, a tab torn off.
    pub outbox: Vec<crate::tabs::Out>,
}

/// The id of the palette's field, for the focus.
pub const PALETTE_FIELD: &str = "palette";

/// The id of Sherlock's panel's field, for the focus (lot SH-09).
pub const PANEL_FIELD: &str = "sherlock-panel";

/// The id of the search's field, for the focus.
pub const SEARCH_FIELD: &str = "search";

/// The size a pane starts with, before its first layout.
const FIRST_SIZE: GridSize = GridSize {
    columns: 80,
    lines: 24,
};

impl App {
    /// The size the cells' text is drawn at: the zoom of Ctrl + plus and minus, at the text size
    /// chosen on « Apparence » (lot PZ-06).
    pub fn shown_size(&self) -> f32 {
        sherlock_ui::typography::scaled(self.font_size)
    }

    /// The window; its first pane comes with the channel of the panes (`Message::Ready`).
    pub fn new(launch: Launch, client: Option<Client>) -> Self {
        Self {
            notes: None,
            panes: HashMap::new(),
            tabs: Vec::new(),
            active: 0,
            next: 1,
            font_size: look::FONT_SIZE,
            launch,
            menu: None,
            overlay_arrived: None,
            search: None,
            panel: None,
            panel_tab: 0,
            tab_keys: 0,
            client,
            notice: None,
            said: sherlock_ui::confirm::Notice::new(),
            theme: ThemeFade::default(),
            main: None,
            size: iced::Size::new(look::WINDOW.0, look::WINDOW.1),
            sidebar: true,
            palette: None,
            history: crate::history::History::default(),
            selected: None,
            help: HashMap::new(),
            clock: None,
            menubar: None,
            places: crate::place::Places::default(),
            heights: crate::place::Heights::default(),
            prefs_path: None,
            words: false,
            prefs: crate::prefs::Prefs::default(),
            notified: HashMap::new(),
            hosts: crate::hosts::Hosts::default(),
            home: crate::servers::Home::default(),
            files: crate::files_panel::Files::default(),
            broadcast_told: Vec::new(),
            tab_places: RefCell::default(),
            tab_press: None,
            tab_menu: None,
            tab_slot: None,
            outbox: Vec::new(),
        }
    }

    /// Loads the user's shell history, for the suggestions and Ctrl + R.
    pub fn load_history(&mut self) {
        let shell = crate::integration::Shell::of(&crate::integration::user_shell());
        if let Some(kind) = shell.history() {
            self.history = crate::history::History::load(kind);
        }
    }

    pub fn menubar_state(&self) -> crate::menubar::State {
        crate::menubar::State {
            sidebar: self.sidebar,
            ligatures: crate::paint::ligatures(),
            words: self.words,
        }
    }

    /// Keeps the choices that last (lot T-12), and shows them in the menus.
    fn save_prefs(&self) {
        if let Some(path) = &self.prefs_path
            && let Err(error) = crate::prefs::save(path, self.prefs)
        {
            tracing::warn!(%error, "the choices are not kept");
        }
        self.sync_menubar();
    }

    /// Whether Sherlock's service can be asked: Inquiry runs in a session that has one.
    pub fn has_sherlock(&self) -> bool {
        self.client.is_some()
    }

    /// The choices of `inquiry.conf` applied (lot T-15): the ligatures, and the commands asked
    /// in words, on unless turned off, when Sherlock is there.
    pub fn apply_prefs(&mut self, prefs: crate::prefs::Prefs) {
        self.prefs = prefs;
        crate::paint::set_ligatures(prefs.ligatures());
        self.words = prefs.words() && self.has_sherlock();
    }

    /// The commands asked in words, turned on or off by the user: kept as a choice.
    fn set_words(&mut self, on: bool) {
        self.words = on;
        self.prefs.words = Some(on);
        if !on {
            self.help
                .retain(|(_, block), _| *block != crate::help::PROMPT);
        }
        self.save_prefs();
    }

    /// Enter on `# some words` at the prompt (lot T-10): the line is emptied and Sherlock asked
    /// for one command, which shows above the prompt and is typed only on « Insérer ». Nothing
    /// is sent before that Enter. The first time, a card says what goes where and waits for
    /// « Demander » (lot T-15).
    fn ask_words(&mut self) -> Task<Message> {
        let Some(pane) = self.focused().filter(|_| self.words) else {
            return Task::none();
        };
        if !self.prefs.words_explained() {
            if pane
                .typed()
                .is_some_and(|(typed, _)| crate::help::words(&typed).is_some())
            {
                let id = pane.id;
                self.help
                    .insert((id, crate::help::PROMPT), crate::help::Help::Explained);
            }
            return Task::none();
        }
        let Some(words) = pane
            .typed()
            .and_then(|(typed, _)| crate::help::words(&typed).map(str::to_owned))
        else {
            return Task::none();
        };
        let id = pane.id;
        let folder = pane
            .folder()
            .map(|f| crate::context::tilde(&f))
            .unwrap_or_default();
        pane.write(&b"\x05\x15"[..]);
        let request = format!(
            "{}\n\n{} {}\n{}",
            t::WORDS_REQUEST.get(),
            sherlock_ui::i18n::Tr("terminal-words-asked").get(),
            words,
            sherlock_ui::t!("terminal-ask-context", folder = folder),
        );
        let origin = (id, crate::help::PROMPT);
        self.help.insert(origin, crate::help::Help::Asking);
        self.ask_sherlock(request, Some(origin), true)
    }

    pub(crate) fn sync_menubar(&self) {
        if let Some(menubar) = &self.menubar {
            menubar.update(self.menubar_state());
        }
    }

    /// The sidebar shows: wanted, room for it, and a project with recipes or containers.
    pub fn sidebar_shown(&self) -> bool {
        let project = self.focused().is_some_and(|pane| {
            pane.context.recipes.is_some() || !pane.context.services.is_empty()
        });
        self.sidebar && project && self.size.width >= look::SIDEBAR_FROM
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
        let name = t::APP_NAME.get();
        match self.focused().and_then(Pane::label) {
            Some(label) => format!("{label} — {name}"),
            None => name.to_owned(),
        }
    }

    /// The pane with the keyboard.
    pub fn focused(&self) -> Option<&Pane> {
        let tab = self.tabs.get(self.active)?;
        self.panes.get(tab.panes.get(tab.focus)?)
    }

    fn focused_id(&self) -> Option<PaneId> {
        self.focused().map(|p| p.id)
    }

    /// Adds `pane` in a new tab, made active: what the tests draw.
    pub fn add_tab(&mut self, pane: Pane) {
        let (panes, focus) = pane_grid::State::new(pane.id);
        self.next = self.next.max(pane.id + 1);
        self.panes.insert(pane.id, pane);
        self.tab_keys += 1;
        self.tabs.push(Tab {
            panes,
            focus,
            hovered: Level::default(),
            key: self.tab_keys,
            parked: None,
            broadcast: false,
        });
        self.active = self.tabs.len() - 1;
        self.home.shown = false;
        self.sync_panel();
    }

    /// The panel follows the tab shown (lot SH-09): the one of the tab left is parked in it,
    /// the one of the tab shown comes back, read again from its stored events; a closed tab's
    /// goes with it.
    pub(crate) fn sync_panel(&mut self) {
        let Some(key) = self.tabs.get(self.active).map(|tab| tab.key) else {
            return;
        };
        if key == self.panel_tab {
            return;
        }
        let left = self.panel.take();
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == self.panel_tab) {
            tab.parked = left;
        }
        self.panel_tab = key;
        self.panel = self.tabs[self.active].parked.take().map(|mut panel| {
            panel.thread = sherlock_app::thread::Thread::default();
            panel.generation += 1;
            panel.typing = false;
            panel
        });
    }

    /// The tab's panel shown or hidden; shown, its field takes the keyboard (lot SH-09).
    fn toggle_panel(&mut self) -> Task<Message> {
        match &mut self.panel {
            Some(panel) if panel.shown => {
                panel.shown = false;
                panel.typing = false;
                return Task::none();
            }
            Some(panel) => {
                panel.shown = true;
                panel.typing = true;
            }
            None => {
                let mut panel = Panel::new(0, None, false);
                panel.typing = true;
                self.panel = Some(panel);
            }
        }
        iced::widget::operation::focus(PANEL_FIELD)
    }

    /// The question typed in the panel, sent: in its conversation when there is one, else in
    /// a new one. With it, only what the user chose to join: the folder, and the last command
    /// and its output (secrets masked) when « Joindre la dernière commande » is on.
    fn panel_submit(&mut self) -> Task<Message> {
        let Some(panel) = &mut self.panel else {
            return Task::none();
        };
        let question = panel.field.trim().to_owned();
        if question.is_empty() {
            return Task::none();
        }
        panel.field.clear();
        let context = std::mem::take(&mut panel.context);
        let quote = panel.quote.take();
        let id = panel.id.clone();
        let mut request = self.question(&question, context);
        if let Some(quote) = quote {
            request.push_str("\n\n");
            request.push_str(&crate::explain::quoted(&quote));
        }
        let Some(id) = id else {
            let task = self.ask_sherlock(request, None, false);
            if let Some(panel) = &mut self.panel {
                panel.typing = true;
            }
            return task;
        };
        // The user's own question: its answer is not a fix for a block.
        if let Some(panel) = &mut self.panel {
            panel.fix = false;
        }
        self.follow_up(id, request)
    }

    /// `request` asked in the conversation `id` of the tab's panel, followed there.
    fn follow_up(&mut self, id: Id, request: String) -> Task<Message> {
        let Some(client) = self.client.clone() else {
            return Task::done(Message::Followed(Err("io".into())));
        };
        Task::perform(
            async move {
                sherlock_app::conversations::with_service(&client, |c| c.ask(&id, &request))
                    .map(|_| ())
                    .map_err(|error| match error {
                        sherlock_conversations::client::ClientError::Refused(word) => word,
                        sherlock_conversations::client::ClientError::Io(_) => "io".into(),
                    })
            },
            Message::Followed,
        )
    }

    /// The last command of the pane with the keyboard and its output: its last block, else
    /// read between the prompts of the classic grid.
    pub fn last_block(&self) -> Option<crate::explain::Last> {
        let pane = self.focused()?;
        let block = pane
            .session
            .blocks
            .iter()
            .rev()
            .find(|b| !b.command.is_empty());
        match block {
            Some(block) => Some(crate::explain::Last {
                command: block.command.clone(),
                output: block.output.text().lines().map(str::to_owned).collect(),
            }),
            None => crate::explain::last(&*pane.term.lock()).filter(|l| !l.command.is_empty()),
        }
    }

    /// What is selected in the pane with the keyboard.
    fn selection(&self) -> Option<String> {
        self.focused()
            .and_then(|p| p.term.lock().selection_to_string())
            .or_else(|| self.selected.clone())
            .filter(|s| !s.trim().is_empty())
    }

    /// Right click › « Demander à Sherlock » (lot SH-09): the selection, bounded and its
    /// secrets masked, joins the next question of the tab's panel, which shows with its field.
    /// The user chose it, and can take it off before sending.
    fn ask_selection(&mut self) -> Task<Message> {
        let Some(selection) = self.selection() else {
            return Task::none();
        };
        let lines: Vec<String> = selection.lines().map(str::to_owned).collect();
        let quote = crate::explain::masked(&crate::explain::bounded_head(&lines)).join("\n");
        let panel = self.panel.get_or_insert_with(|| Panel::new(0, None, false));
        panel.quote = Some(quote);
        panel.shown = true;
        panel.typing = true;
        iced::widget::operation::focus(PANEL_FIELD)
    }

    /// The last command, as the panel's choice names it.
    pub fn last_command(&self) -> Option<String> {
        self.last_block().map(|last| last.command)
    }

    /// A question to Sherlock, its folder, and the last command and its output when `context`.
    pub fn question(&self, question: &str, context: bool) -> String {
        let folder = self
            .focused()
            .and_then(Pane::folder)
            .map(|f| crate::context::tilde(&f))
            .unwrap_or_default();
        let mut request = format!(
            "{}\n\n{} {}\n{}",
            t::ASK_REQUEST.get(),
            sherlock_ui::i18n::Tr("terminal-ask-question").get(),
            question.trim(),
            sherlock_ui::t!("terminal-ask-context", folder = folder),
        );
        if context && let Some(last) = self.last_block() {
            request.push_str("\n\n");
            request.push_str(&crate::explain::request_as("", &last));
        }
        request
    }

    /// Adds `pane` beside the pane with the keyboard, which it takes.
    pub fn add_split(&mut self, pane: Pane, axis: Axis) {
        let id = pane.id;
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return self.add_tab(pane);
        };
        self.next = self.next.max(id + 1);
        if let Some((new, _)) = tab.panes.split(axis, tab.focus, id) {
            tab.focus = new;
            self.panes.insert(id, pane);
        }
    }

    /// A new terminal, beside the folder of the pane with the keyboard; `launch` for the first.
    fn spawn(&mut self, first: bool) -> Option<Pane> {
        let notes = self.notes.clone()?;
        let launch = if first {
            self.launch.clone()
        } else {
            Launch {
                command: Vec::new(),
                directory: self.focused().and_then(Pane::folder),
                inside: None,
                read_back: false,
            }
        };
        let size = self.focused().map_or(FIRST_SIZE, Pane::size);
        let cell = crate::grid::cell_size(self.shown_size());
        let id = self.next;
        self.next += 1;
        match Pane::spawn(id, &launch, size, cell, notes) {
            Ok(pane) => Some(pane),
            Err(error) => {
                tracing::error!(%error, "the shell cannot start");
                self.notice = Some(t::NO_SHELL.get().to_owned());
                None
            }
        }
    }

    fn new_tab(&mut self) {
        let first = self.tabs.is_empty() && self.panes.is_empty();
        if let Some(pane) = self.spawn(first) {
            self.add_tab(pane);
        }
    }

    fn split(&mut self, axis: Axis) {
        if let Some(pane) = self.spawn(false) {
            self.add_split(pane, axis);
        }
    }

    /// Closes pane `id`; its tab with its last pane; the window with the last tab.
    fn close_pane(&mut self, id: PaneId) -> Task<Message> {
        self.panes.remove(&id);
        let found = self
            .tabs
            .iter()
            .position(|tab| tab.panes.iter().any(|(_, p)| *p == id));
        let Some(index) = found else {
            return Task::none();
        };
        let tab = &mut self.tabs[index];
        let grid_pane = tab.panes.iter().find(|(_, p)| **p == id).map(|(g, _)| *g);
        if tab.panes.len() > 1
            && let Some(grid_pane) = grid_pane
            && let Some((_, sibling)) = tab.panes.close(grid_pane)
        {
            if tab.focus == grid_pane {
                tab.focus = sibling;
            }
            return Task::none();
        }
        self.close_tab(index)
    }

    fn close_tab(&mut self, index: usize) -> Task<Message> {
        if index >= self.tabs.len() {
            return Task::none();
        }
        let tab = self.tabs.remove(index);
        for (_, id) in tab.panes.iter() {
            self.panes.remove(id);
        }
        if self.tabs.is_empty() {
            // « Serveurs » stays open: the window with it.
            if self.home.open {
                self.home.shown = true;
                return Task::none();
            }
            return self.close_window();
        }
        if self.active >= self.tabs.len() || self.active > index {
            self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
        }
        self.after_focus_change();
        Task::none()
    }

    fn focus_pane(&mut self, id: PaneId) {
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if let Some((grid_pane, _)) = tab.panes.iter().find(|(_, p)| **p == id) {
                tab.focus = *grid_pane;
                self.active = index;
            }
        }
        self.after_focus_change();
    }

    /// A drop: typed in the pane of the active tab under the pointer (else the one with the
    /// keyboard), which takes the keyboard. Files as their quoted paths, text as it is; between
    /// the brackets of a paste when the program asked for them (`Pane::paste`).
    fn dropped(&mut self, drop: &crate::dnd::Drop) -> Task<Message> {
        // Files dropped on the host's files are sent there (lot T-22).
        if self.files_drop_at(drop.at.0)
            && let crate::dropped::Dropped::Paths(paths) = &drop.dropped
        {
            return self.files_update(crate::files_panel::FilesMsg::Upload(paths.clone()));
        }
        self.dropped_on_pane(drop);
        Task::none()
    }

    fn dropped_on_pane(&mut self, drop: &crate::dnd::Drop) {
        let at = iced::Point::new(drop.at.0, drop.at.1);
        let shown: Vec<PaneId> = self
            .tabs
            .get(self.active)
            .map(|tab| tab.panes.iter().map(|(_, id)| *id).collect())
            .unwrap_or_default();
        let target = crate::place::pane_at(&self.places, at)
            .filter(|id| shown.contains(id))
            .or_else(|| self.focused_id());
        let Some(id) = target else {
            return;
        };
        self.focus_pane(id);
        let Some(pane) = self.panes.get(&id) else {
            return;
        };
        // Alt held (lot T-07b): at a prompt with nothing typed, `cd` to the folder.
        if drop.asked
            && let Some(folder) = crate::dropped::cd_target(&drop.dropped)
            && pane.session.at_prompt()
            && pane.typed().is_some_and(|(typed, _)| typed.is_empty())
        {
            pane.run(&crate::dropped::cd_command(&folder));
            return;
        }
        pane.paste(&crate::dropped::typed(&drop.dropped));
    }

    /// The search and the menu belong to the pane that had the keyboard.
    pub(crate) fn after_focus_change(&mut self) {
        if let Some(search) = &mut self.search {
            search.current = None;
        }
        self.menu = None;
        self.sync_panel();
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let overlay = self.overlay_open();
        let task = self.update_one(message);
        self.overlay_changed(overlay);
        // The files' panel follows the tab with the keyboard (lot T-22).
        let follow = self.files_follow();
        // A tab that broadcasts: its panes, as they are now (lot T-23).
        self.sync_broadcast();
        Task::batch([task, follow])
    }

    fn update_one(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Ready(notes) => {
                self.notes = Some(notes);
                // A host's tab asked on the command line instead of this machine's (lot T-25).
                if self.tabs.is_empty()
                    && let Some(task) = self.start_host()
                {
                    return task;
                }
                if self.tabs.is_empty() {
                    self.new_tab();
                }
            }
            Message::Note(id, note) => return self.note(id, note),
            Message::Grid(id, event) => return self.grid(id, event),
            Message::Action(action) => return self.action(action),
            Message::SelectTab(index) if index < self.tabs.len() => {
                self.active = index;
                self.home.shown = false;
                self.after_focus_change();
            }
            Message::SelectTab(_) => {}
            Message::CloseTab(index) => return self.close_tab(index),
            Message::Resized(pane_grid::ResizeEvent { split, ratio }) => {
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    tab.panes.resize(split, ratio);
                }
            }
            Message::Pasted(Some(text)) => {
                if let Some(pane) = self.focused() {
                    // Pasted with the keyboard: to every pane of a tab that broadcasts.
                    let bracketed = pane
                        .mode()
                        .contains(alacritty_terminal::term::TermMode::BRACKETED_PASTE);
                    pane.keyed(crate::input::pasted(&text, bracketed).into_bytes());
                }
            }
            Message::Pasted(None) => {}
            Message::Dropped(drop) => return self.dropped(&drop),
            Message::Hosts(message) => return self.hosts_update(message),
            Message::Home(message) => return self.home_update(message),
            Message::Files(message) => return self.files_update(message),
            Message::ShowPane(id) => {
                if self.panes.contains_key(&id) {
                    self.focus_pane(id);
                }
            }
            Message::Menu(action) => {
                self.menu = None;
                return self.menu_action(action);
            }
            Message::CloseMenu => self.menu = None,
            Message::SearchInput(query) => self.search_for(query),
            Message::SearchNext(forward) => self.search_next(forward),
            Message::CloseSearch => {
                self.search = None;
                if let Some(pane) = self.focused() {
                    pane.term.lock().scroll_display(Scroll::Bottom);
                }
            }
            Message::Asked(Ok(id)) => {
                if let Some(panel) = &mut self.panel {
                    panel.id = Some(id);
                    panel.generation += 1;
                }
            }
            Message::Asked(Err(word)) => {
                self.fix_not_coming();
                self.panel = None;
                self.notice = Some(sherlock_app::app::notice(&word).get().to_owned());
            }
            Message::Event(event) => {
                if let Some(panel) = &mut self.panel {
                    panel.thread.apply(&event, None);
                }
                self.fix_answered();
            }
            Message::ClosePanel => self.panel = None,
            Message::TogglePanel => return self.toggle_panel(),
            Message::PanelInput(field) => {
                if let Some(panel) = &mut self.panel {
                    panel.field = field;
                    panel.typing = true;
                }
            }
            Message::PanelSubmit => return self.panel_submit(),
            Message::PanelFocus => {
                if let Some(panel) = &mut self.panel {
                    panel.typing = true;
                }
                return iced::widget::operation::focus(PANEL_FIELD);
            }
            Message::PanelLeave => {
                // « Échap » takes back a command waiting for « Lancer » before the field.
                if let Some(panel) = &mut self.panel
                    && panel.confirm.take().is_none()
                {
                    panel.typing = false;
                }
            }
            Message::PanelContext(on) => {
                if let Some(panel) = &mut self.panel {
                    panel.context = on;
                }
            }
            Message::PanelUnquote => {
                if let Some(panel) = &mut self.panel {
                    panel.quote = None;
                }
            }
            Message::RunAsked(command) => {
                // The panel takes the keyboard: « Ctrl + Entrée » is « Lancer », « Échap » is « Annuler ».
                if let Some(panel) = &mut self.panel {
                    panel.confirm = Some(command);
                    panel.typing = true;
                }
            }
            Message::RunCancelled => {
                if let Some(panel) = &mut self.panel {
                    panel.confirm = None;
                }
            }
            Message::RunConfirmed => {
                if let Some(command) = self.panel.as_mut().and_then(|p| p.confirm.take()) {
                    self.run_command(&command);
                }
            }
            Message::Followed(Ok(())) => {}
            Message::Followed(Err(word)) => {
                self.fix_not_coming();
                if let Some(panel) = &mut self.panel {
                    panel.fix = false;
                }
                self.notice = Some(sherlock_app::app::notice(&word).get().to_owned());
            }
            Message::OpenInSherlock => {
                if let Some(id) = self.panel.as_ref().and_then(|p| p.id.clone()) {
                    open_in_sherlock(&id);
                }
            }
            Message::OpenLink(url) => sherlock_app::outside::open_link(&url),
            Message::CopyText(text) => return iced::clipboard::write(text),
            Message::InsertCommand(code) => {
                if let Some(pane) = self.focused() {
                    pane.paste(&code);
                }
            }
            Message::Theme(theme) => self.theme.set(theme, Instant::now()),
            Message::WindowSize(size) => self.size = size,
            Message::Frame(now) => {
                self.theme.tick(now);
                let now = animated::at(now);
                for tab in &mut self.tabs {
                    tab.hovered.tick(now);
                }
            }
            Message::HoverTab(index, on) => {
                self.tab_hovered(index, on);
                if let Some(tab) = self.tabs.get_mut(index) {
                    tab.hovered
                        .set(on, animated::clock(), sherlock_ui::motion::FADE);
                }
            }
            Message::WindowClosed(id) if self.main == Some(id) => return iced::exit(),
            Message::WindowClosed(_) | Message::Nothing | Message::In(..) | Message::Told(_) => {}
            Message::Seen(id, message) => {
                if self.main == Some(id) {
                    return self.update_one(*message);
                }
            }
            Message::TabPress(index) => self.tab_pressed(index),
            Message::TabPointer(at) => self.tab_pointer(at),
            Message::TabRelease => self.tab_press = None,
            Message::TabMenu(index) => self.open_tab_menu(index),
            Message::CloseTabMenu => self.tab_menu = None,
            Message::MoveTabToWindow(index) => {
                self.tab_menu = None;
                if self.tabs.len() > 1 && index < self.tabs.len() {
                    self.outbox
                        .push(crate::tabs::Out::Detach { index, grab: None });
                }
            }
            Message::Context(id, context) => {
                if let Some(pane) = self.panes.get_mut(&id) {
                    pane.context = *context;
                }
            }
            Message::OpenFolder(id, folder) => {
                if self.panes.get(&id).is_some_and(|p| p.inside.is_none()) && folder.is_dir() {
                    crate::files::open(&folder);
                }
            }
            Message::OutputLink(id, target) => match target {
                crate::row_links::Target::Url(url) => self.open_link(id, &url),
                crate::row_links::Target::Path(path) => {
                    let here = self.panes.get(&id).is_some_and(|p| p.inside.is_none());
                    if let Some(path) = here.then(|| crate::files::path_target(path)).flatten() {
                        crate::files::open(&path);
                    }
                }
            },
            Message::OutputSelected(_, text) => {
                self.selected = Some(text.clone());
                return iced::clipboard::write_primary(text);
            }
            Message::Block(id, block, action) => return self.block_action(id, block, action),
            Message::RunRecipe(command) => self.run_command(&command),
            Message::OpenContainer(container) => self.open_container(&container),
            Message::PaletteInput(query) => {
                if let Some(palette) = &mut self.palette {
                    palette.query = query;
                    palette.chosen = 0;
                }
            }
            Message::PaletteMove(step) => {
                let count = self.palette_entries().len();
                if let Some(palette) = &mut self.palette
                    && count > 0
                {
                    let chosen = palette.chosen as i32 + step;
                    palette.chosen = chosen.rem_euclid(count as i32) as usize;
                }
            }
            Message::PaletteSubmit => {
                let chosen = self.palette.as_ref().map_or(0, |p| p.chosen);
                return self.palette_choose(chosen);
            }
            Message::PaletteChoose(index) => return self.palette_choose(index),
            Message::ClosePalette => self.palette = None,
            Message::MenuBar(crate::menubar::Event::Ready(menubar)) => {
                menubar.update(self.menubar_state());
                self.menubar = Some(menubar);
            }
            Message::MenuBar(crate::menubar::Event::Click(action)) => {
                let task = self.action(action);
                self.sync_menubar();
                return task;
            }
            Message::Window(action) => {
                let Some(id) = self.main else {
                    return Task::none();
                };
                return match action {
                    WindowAction::Drag => window::drag(id),
                    WindowAction::Minimize => window::minimize(id, true),
                    WindowAction::Maximize => window::toggle_maximize(id),
                    WindowAction::Close => window::close(id),
                };
            }
            _ => {}
        }
        Task::none()
    }

    fn note(&mut self, id: PaneId, note: Note) -> Task<Message> {
        let Some(pane) = self.panes.get_mut(&id) else {
            return Task::none();
        };
        match note {
            Note::Wakeup => pane.woken(),
            Note::Title(title) => pane.title = Some(title),
            Note::ResetTitle => pane.title = None,
            Note::Copy(text, true) => return iced::clipboard::write_primary(text),
            Note::Copy(text, false) => return iced::clipboard::write(text),
            Note::Bell => {}
            Note::Notify(title, body) => return self.program_notify(id, title, body),
            Note::Block(event) => return self.block_event(id, event),
            // A shell that ends well takes its pane with it; one that fails stays, its code shown
            // (the end of the reading that follows changes nothing).
            Note::Exited(_) if pane.exited.is_some() => {}
            Note::Exited(code) if code.unwrap_or(0) == 0 => return self.close_pane(id),
            Note::Exited(code) => {
                let line = format!("\r\n\x1b[2m{}\x1b[0m", look::exited(code.unwrap_or(1)));
                pane.feed(line.as_bytes());
                pane.exited = Some(code);
            }
        }
        Task::none()
    }

    /// A notification a program asked for (lot T-06b): from this machine or through `ssh`,
    /// shown when the window or the pane is elsewhere, one every few seconds a pane at most.
    fn program_notify(&mut self, id: PaneId, title: String, body: String) -> Task<Message> {
        let seen = crate::dnd::focused() && self.focused().is_some_and(|p| p.id == id);
        let now = std::time::Instant::now();
        let recent = self
            .notified
            .get(&id)
            .is_some_and(|at| now.duration_since(*at) < crate::notify::PROGRAM_GAP);
        if seen || recent {
            return Task::none();
        }
        self.notified.insert(id, now);
        let said = crate::notify::from_program(title, body);
        let clicked = crate::notify::send(said, id);
        Task::perform(async move { clicked.await.ok() }, |pane| match pane {
            Some(pane) => Message::ShowPane(pane),
            None => Message::Nothing,
        })
    }

    fn grid(&mut self, id: PaneId, event: GridEvent) -> Task<Message> {
        match event {
            GridEvent::Focus => {
                // A click in a pane gives it the keyboard back from the panel's field and from
                // the files (lots SH-09, T-22).
                if let Some(panel) = &mut self.panel {
                    panel.typing = false;
                }
                self.files.keys = false;
                self.focus_pane(id);
            }
            GridEvent::Resize(size, cell) => {
                if let Some(pane) = self.panes.get_mut(&id) {
                    pane.resize(size, cell);
                }
            }
            GridEvent::Shortcut(action) => return self.action(action),
            GridEvent::Selected(text) => return iced::clipboard::write_primary(text),
            GridEvent::Menu(at, link) => {
                let selection = self.selection().is_some();
                self.menu = Some(Menu {
                    at,
                    link,
                    selection,
                });
            }
            GridEvent::Open(url) => self.open_link(id, &url),
        }
        Task::none()
    }

    /// Opens a link of pane `id`: the web and mail with the browser, a `file://` of this
    /// machine as `files` says (lot T-07).
    fn open_link(&self, id: PaneId, url: &str) {
        if !url.starts_with("file://") {
            return sherlock_app::outside::open_link(url);
        }
        // Another machine's file, in a pane of ssh or of a container, is not ours.
        let here = self.panes.get(&id).is_some_and(|p| p.inside.is_none());
        if let Some(path) = here.then(|| crate::files::target(url)).flatten() {
            crate::files::open(&path);
        }
    }

    /// Moves the chosen block of pane `id` one command up or down (lot T-09), and scrolls its
    /// list to show it at the top, or to its end for the prompt.
    fn choose_block(&mut self, id: PaneId, up: bool) -> Task<Message> {
        use crate::place::Spot;
        let Some(pane) = self.panes.get_mut(&id) else {
            return Task::none();
        };
        if !pane.session.integrated {
            return Task::none();
        }
        let index = pane.session.choose(up);
        let offset = index.map_or(0.0, |index| {
            let heights = self.heights.borrow();
            let height = |spot| heights.get(&(id, spot)).copied().unwrap_or(0.0);
            let mut list: Vec<f32> = pane
                .session
                .blocks
                .iter()
                .map(|b| height(Spot::Block(b.id)))
                .collect();
            if pane.session.running.is_some() {
                list.push(height(Spot::Running));
            }
            crate::place::offset_for(
                &list,
                index,
                look::BLOCK_GAP,
                look::BLOCK_GAP,
                height(Spot::Area),
                look::BLOCK_GAP,
            )
        });
        iced::widget::operation::scroll_to(
            crate::view::blocks_id(id),
            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: offset },
        )
    }

    fn action(&mut self, action: Action) -> Task<Message> {
        self.menu = None;
        match action {
            Action::NewTab => self.new_tab(),
            Action::NewWindow => self.outbox.push(crate::tabs::Out::NewWindow),
            Action::ClosePane => {
                if let Some(id) = self.focused_id() {
                    return self.close_pane(id);
                }
            }
            Action::Copy => {
                if let Some(text) = self
                    .focused()
                    .and_then(|p| p.term.lock().selection_to_string())
                    .or_else(|| self.selected.clone())
                    // Nothing selected, a block chosen (lot T-09): its output.
                    .or_else(|| {
                        let session = &self.focused()?.session;
                        Some(session.block(session.chosen?)?.output.text())
                    })
                {
                    return self.copied(text);
                }
            }
            Action::Paste => return iced::clipboard::read().map(Message::Pasted),
            Action::PastePrimary => return iced::clipboard::read_primary().map(Message::Pasted),
            Action::Search => {
                if self.search.is_none() {
                    self.search = Some(Search {
                        query: String::new(),
                        regex: None,
                        current: None,
                        count: 0,
                    });
                }
                return iced::widget::operation::focus(SEARCH_FIELD);
            }
            Action::SplitRight => self.split(Axis::Vertical),
            Action::SplitDown => self.split(Axis::Horizontal),
            Action::NextTab | Action::PreviousTab if !self.tabs.is_empty() => {
                let count = self.tabs.len();
                self.active = if action == Action::NextTab {
                    (self.active + 1) % count
                } else {
                    (self.active + count - 1) % count
                };
                self.after_focus_change();
            }
            Action::NextTab | Action::PreviousTab => {}
            Action::Tab(index) if index < self.tabs.len() => {
                self.active = index;
                self.after_focus_change();
            }
            Action::Tab(_) => {}
            Action::Focus(direction) => {
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    let way = match direction {
                        Direction::Left => pane_grid::Direction::Left,
                        Direction::Right => pane_grid::Direction::Right,
                        Direction::Up => pane_grid::Direction::Up,
                        Direction::Down => pane_grid::Direction::Down,
                    };
                    if let Some(next) = tab.panes.adjacent(tab.focus, way) {
                        tab.focus = next;
                    }
                }
            }
            Action::ScrollPage(pages) => {
                if let Some(pane) = self.focused() {
                    let page = pane.size().lines.saturating_sub(1).max(1) as i32;
                    pane.scroll(pages * page);
                }
            }
            Action::ScrollTop | Action::ScrollBottom => {
                if let Some(pane) = self.focused() {
                    let to = if action == Action::ScrollTop {
                        Scroll::Top
                    } else {
                        Scroll::Bottom
                    };
                    pane.term.lock().scroll_display(to);
                }
            }
            Action::ClearHistory => {
                if let Some(pane) = self.focused() {
                    pane.clear_history();
                }
            }
            Action::SelectAll => {
                if let Some(pane) = self.focused() {
                    let mut term = pane.term.lock();
                    let start = Point::new(term.topmost_line(), Column(0));
                    let end = Point::new(term.bottommost_line(), term.last_column());
                    let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);
                    selection.update(end, Side::Right);
                    term.selection = Some(selection);
                }
            }
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => {
                let (low, high) = look::FONT_SIZE_RANGE;
                self.font_size = match action {
                    Action::ZoomIn => (self.font_size + look::FONT_SIZE_STEP).min(high),
                    Action::ZoomOut => (self.font_size - look::FONT_SIZE_STEP).max(low),
                    _ => look::FONT_SIZE,
                };
            }
            Action::Explain => return self.explain(),
            Action::Palette => return self.open_palette(PaletteMode::Commands),
            Action::History => return self.open_palette(PaletteMode::History),
            // The question to Sherlock is the panel's (lot SH-09), no longer the palette's.
            Action::Ask => return self.toggle_panel(),
            // « Serveurs » (lot T-17); the quick connect is still the palette's.
            Action::Hosts => return self.home_update(crate::servers::HomeMsg::Open),
            Action::QuickConnect => {
                self.hosts.ensure_loaded();
                return self.open_palette(PaletteMode::Hosts);
            }
            Action::Snippets => {
                self.hosts.ensure_loaded();
                if self.hosts.store.snippets.is_empty() {
                    // None yet: the page that makes them.
                    self.home.section = crate::servers::Section::Snippets;
                    return self.home_update(crate::servers::HomeMsg::Open);
                }
                return self.open_palette(PaletteMode::Snippets);
            }
            Action::Broadcast => return self.toggle_broadcast(),
            Action::Files => {
                return self.files_update(crate::files_panel::FilesMsg::Toggle);
            }
            Action::ToggleLigatures => {
                let on = !crate::paint::ligatures();
                crate::paint::set_ligatures(on);
                self.prefs.ligatures = Some(on);
                self.save_prefs();
            }
            Action::ToggleWords => self.set_words(!self.words),
            Action::Words => return self.ask_words(),
            Action::ToggleSidebar => {
                self.sidebar = !self.sidebar;
                self.sync_menubar();
            }
            Action::CopyOutput => {
                let block = self.focused().and_then(|p| p.session.chosen_or_last());
                if let Some(text) = block.map(|block| block.output.text()) {
                    return self.copied(text);
                }
            }
            Action::Rerun => {
                let command = self
                    .focused()
                    .and_then(|p| p.session.chosen_or_last())
                    .map(|b| b.command.clone());
                if let Some(command) = command {
                    self.run_command(&command);
                }
            }
            Action::PreviousBlock | Action::NextBlock => {
                if let Some(id) = self.focused_id() {
                    return self.choose_block(id, action == Action::PreviousBlock);
                }
            }
        }
        Task::none()
    }

    /// Copies `text` and says so: for what has no button left on screen to say it (a
    /// shortcut, a menu entry, the palette).
    fn copied(&mut self, text: String) -> Task<Message> {
        self.said.say(sherlock_ui::confirm::COPIED.get());
        iced::clipboard::write(text)
    }

    fn menu_action(&mut self, action: MenuAction) -> Task<Message> {
        match action {
            MenuAction::Copy => self.action(Action::Copy),
            MenuAction::Paste => self.action(Action::Paste),
            MenuAction::SelectAll => self.action(Action::SelectAll),
            MenuAction::OpenLink(url) => {
                if let Some(id) = self.focused_id() {
                    self.open_link(id, &url);
                }
                Task::none()
            }
            MenuAction::CopyLink(url) => self.copied(url),
            MenuAction::SplitRight => self.action(Action::SplitRight),
            MenuAction::SplitDown => self.action(Action::SplitDown),
            MenuAction::Search => self.action(Action::Search),
            MenuAction::Explain => self.action(Action::Explain),
            MenuAction::AskSherlock => self.ask_selection(),
            MenuAction::ClosePane => self.action(Action::ClosePane),
        }
    }

    /// A new query: a literal text, case ignored when it has no capital; the first match
    /// above the bottom chosen.
    fn search_for(&mut self, query: String) {
        let Some(search) = &mut self.search else {
            return;
        };
        search.query = query;
        search.current = None;
        search.count = 0;
        search.regex = None;
        if search.query.is_empty() {
            return;
        }
        let escaped = regex_escaped(&search.query);
        let pattern = if search.query.chars().any(char::is_uppercase) {
            escaped
        } else {
            format!("(?i){escaped}")
        };
        search.regex = RegexSearch::new(&pattern).ok().map(RefCell::new);
        self.count_matches();
        self.search_next(false);
    }

    fn count_matches(&mut self) {
        let term = self.focused_pane_term();
        let (Some(search), Some(pane)) = (&mut self.search, term) else {
            return;
        };
        let Some(regex) = &search.regex else {
            return;
        };
        let term = pane.lock();
        let start = Point::new(term.topmost_line(), Column(0));
        let end = Point::new(term.bottommost_line(), term.last_column());
        let mut regex = regex.borrow_mut();
        search.count = RegexIter::new(start, end, Way::Right, &*term, &mut regex)
            .take(MAX_COUNT)
            .count();
    }

    fn focused_pane_term(
        &self,
    ) -> Option<
        std::sync::Arc<
            alacritty_terminal::sync::FairMutex<alacritty_terminal::Term<crate::pane::Listener>>,
        >,
    > {
        self.focused().map(|p| std::sync::Arc::clone(&p.term))
    }

    /// The match after (or before) the one chosen; from the bottom the first time. The view
    /// scrolls to show it.
    fn search_next(&mut self, forward: bool) {
        let Some(term) = self.focused_pane_term() else {
            return;
        };
        let Some(search) = &mut self.search else {
            return;
        };
        let Some(regex) = &search.regex else {
            return;
        };
        let mut term = term.lock();
        let mut regex = regex.borrow_mut();
        let (origin, way) = match (&search.current, forward) {
            (Some(current), true) => (*current.end(), Way::Right),
            (Some(current), false) => (*current.start(), Way::Left),
            (None, _) => (
                Point::new(term.bottommost_line(), term.last_column()),
                Way::Left,
            ),
        };
        let origin = match way {
            Way::Right => origin.add(&*term, alacritty_terminal::index::Boundary::Grid, 1),
            Way::Left => origin.sub(&*term, alacritty_terminal::index::Boundary::Grid, 1),
        };
        let side = if way == Way::Right {
            Side::Left
        } else {
            Side::Right
        };
        search.current = term.search_next(&mut regex, origin, way, side, None);
        if let Some(found) = &search.current {
            term.scroll_to_point(*found.start());
        }
    }

    /// The matches on the screen of the pane with the keyboard, for the grid to paint.
    pub fn highlights(&self) -> Option<Highlights> {
        let search = self.search.as_ref()?;
        let regex = search.regex.as_ref()?;
        let pane = self.focused()?;
        let term = pane.term.lock();
        let offset = term.grid().display_offset() as i32;
        let top = Point::new(alacritty_terminal::index::Line(-offset), Column(0));
        let bottom = Point::new(
            alacritty_terminal::index::Line(term.screen_lines() as i32 - 1 - offset),
            term.last_column(),
        );
        let mut regex = regex.borrow_mut();
        let matches = RegexIter::new(top, bottom, Way::Right, &*term, &mut regex)
            .take(MAX_COUNT)
            .collect();
        Some(Highlights {
            matches,
            current: search.current.clone(),
        })
    }

    /// « Expliquer la dernière erreur »: the last command and its output, to Sherlock.
    fn explain(&mut self) -> Task<Message> {
        // Among blocks, the last one that ran a command; on a classic grid, read between prompts.
        let block = self.focused().and_then(|pane| {
            let block = pane
                .session
                .blocks
                .iter()
                .rev()
                .find(|b| !b.command.is_empty())?;
            Some((pane.id, block.id))
        });
        if let Some((pane, block)) = block {
            return self.block_action(pane, block, BlockAction::Explain);
        }
        let last = self
            .focused()
            .and_then(|pane| crate::explain::last(&*pane.term.lock()));
        let Some(last) = last else {
            self.notice = Some(t::EXPLAIN_NOTHING.get().to_owned());
            return Task::none();
        };
        let request = crate::explain::request(&last);
        self.ask_sherlock(request, None, false)
    }

    /// Sends `request` to Sherlock as a new conversation, followed in the panel; `origin` is the
    /// block it is about, `fix` when his command is to be proposed in the block.
    fn ask_sherlock(
        &mut self,
        request: String,
        origin: Option<(PaneId, u64)>,
        fix: bool,
    ) -> Task<Message> {
        self.notice = None;
        // The tab's conversation goes on (lot SH-09c): « Expliquer », « Corriger » and `#` ask
        // in it, so the panel keeps all that was said in the tab. A new one only without it,
        // or while it still answers.
        if let Some(panel) = self.panel.as_mut().filter(|p| !p.thread.running)
            && let Some(id) = panel.id.clone()
        {
            panel.fix_after = requests(&panel.thread);
            panel.origin = origin;
            panel.fix = fix;
            panel.shown |= !fix;
            return self.follow_up(id, request);
        }
        let generation = self.panel.as_ref().map_or(0, |p| p.generation + 1);
        self.panel = Some(Panel::new(generation, origin, fix));
        let Some(client) = self.client.clone() else {
            return Task::done(Message::Asked(Err("io".into())));
        };
        Task::perform(
            async move {
                sherlock_app::conversations::with_service(&client, |c| {
                    let made = c.create(Source::App, None)?;
                    let id = Id::parse(&made.id).ok_or_else(|| {
                        sherlock_conversations::client::ClientError::Refused("unknown".into())
                    })?;
                    c.ask(&id, &request)?;
                    Ok(id)
                })
                .map_err(|error| match error {
                    sherlock_conversations::client::ClientError::Refused(word) => word,
                    sherlock_conversations::client::ClientError::Io(_) => "io".into(),
                })
            },
            Message::Asked,
        )
    }

    /// A mark of a pane's shell: its blocks follow; at each prompt its folder is read again.
    fn block_event(&mut self, id: PaneId, event: crate::blocks::BlockEvent) -> Task<Message> {
        use crate::blocks::BlockEvent;
        let Some(pane) = self.panes.get_mut(&id) else {
            return Task::none();
        };
        let prompt = matches!(event, BlockEvent::Prompt);
        if let BlockEvent::Started { command, .. } = &event {
            self.history.push(command);
        }
        let branch = pane.branch();
        let mut told = Task::none();
        if let Some(block) = pane.session.apply(event, branch) {
            // A command ran: the one asked in words at the prompt is out of date.
            self.help.remove(&(id, crate::help::PROMPT));
            // A long command ended while the window was elsewhere: a notification (lot T-06).
            if crate::notify::worth(block, crate::dnd::focused()) {
                let clicked = crate::notify::send(crate::notify::said(block), id);
                told = Task::perform(async move { clicked.await.ok() }, |pane| match pane {
                    Some(pane) => Message::ShowPane(pane),
                    None => Message::Nothing,
                });
            }
            if let Some(code) = block.code
                && let Some(help) =
                    crate::help::first_word(&block.command, &block.output.text(), code)
            {
                self.help.insert((id, block.id), help);
            }
        }
        if !prompt {
            return told;
        }
        if let Some(command) = pane.pending.take() {
            pane.run(&command);
        }
        Task::batch([told, self.refresh_context(id)])
    }

    /// Reads what the folder of pane `id` holds, off the window's thread.
    fn refresh_context(&self, id: PaneId) -> Task<Message> {
        let Some(folder) = self.panes.get(&id).and_then(Pane::folder) else {
            return Task::none();
        };
        Task::perform(
            async move { Box::new(crate::context::read(&folder)) },
            move |context| Message::Context(id, context),
        )
    }

    fn block_action(&mut self, id: PaneId, block: u64, action: BlockAction) -> Task<Message> {
        let Some(pane) = self.panes.get_mut(&id) else {
            return Task::none();
        };
        if action == BlockAction::Choose {
            // A second click on the chosen one gives the keyboard back to the prompt.
            let chosen = &mut pane.session.chosen;
            *chosen = (*chosen != Some(block)).then_some(block);
            return Task::none();
        }
        if block == crate::help::PROMPT {
            // The first card (lot T-15): « Demander » asks, and the card is not shown again;
            // « Désactiver » turns the requests off, the line left for the shell.
            if matches!(
                self.help.get(&(id, block)),
                Some(crate::help::Help::Explained)
            ) {
                self.help.remove(&(id, block));
                match action {
                    BlockAction::RunFix => {
                        self.prefs.words_explained = Some(true);
                        self.save_prefs();
                        return self.ask_words();
                    }
                    BlockAction::TurnOff => self.set_words(false),
                    _ => {}
                }
                return Task::none();
            }
            // His command asked in words: typed on the line, never run (lot T-10).
            if let (BlockAction::RunFix, Some(crate::help::Help::Proposed { command, .. })) =
                (action, self.help.get(&(id, block)))
            {
                pane.write(&b"\x05\x15"[..]);
                pane.paste(command);
            }
            self.help.remove(&(id, block));
            return Task::none();
        }
        let Some(found) = pane.session.block_mut(block) else {
            return Task::none();
        };
        match action {
            BlockAction::Choose => {}
            BlockAction::Fold => found.expanded = !found.expanded,
            BlockAction::Copy => {
                let text = if found.command.is_empty() {
                    found.output.text()
                } else {
                    format!("$ {}\n{}", found.command, found.output.text())
                };
                return iced::clipboard::write(text);
            }
            BlockAction::Rerun => {
                let command = found.command.clone();
                self.run_command(&command);
            }
            BlockAction::Explain | BlockAction::Fix => {
                let last = crate::explain::Last {
                    command: found.command.clone(),
                    output: found.output.text().lines().map(str::to_owned).collect(),
                };
                let fix = action == BlockAction::Fix;
                let what = if fix {
                    t::FIX_REQUEST.get()
                } else {
                    t::EXPLAIN_REQUEST.get()
                };
                if fix {
                    self.help.insert((id, block), crate::help::Help::Asking);
                }
                let request = crate::explain::request_as(what, &last);
                return self.ask_sherlock(request, Some((id, block)), fix);
            }
            BlockAction::RunFix => {
                if let Some(crate::help::Help::Proposed { command, .. }) =
                    self.help.get(&(id, block)).cloned()
                {
                    self.help.insert((id, block), crate::help::Help::Dismissed);
                    self.run_command(&command);
                }
            }
            BlockAction::Dismiss => {
                self.help.insert((id, block), crate::help::Help::Dismissed);
            }
            BlockAction::TurnOff => {}
        }
        Task::none()
    }

    /// Sherlock answered a fix: his command shows in the block, waiting for « Lancer ».
    /// A fix asked for is not coming: the block says so, the prompt's card goes.
    fn fix_not_coming(&mut self) {
        if let Some(origin) = self.panel.as_ref().filter(|p| p.fix).and_then(|p| p.origin) {
            if origin.1 == crate::help::PROMPT {
                self.help.remove(&origin);
            } else {
                self.help.insert(origin, crate::help::Help::NoFix);
            }
        }
    }

    fn fix_answered(&mut self) {
        let Some(panel) = &self.panel else {
            return;
        };
        let (Some(origin), true) = (panel.origin, panel.fix) else {
            return;
        };
        if panel.thread.running || requests(&panel.thread) <= panel.fix_after {
            return;
        }
        // What came after the fix's request, the last one.
        let parts = &panel.thread.parts;
        let from = parts
            .iter()
            .rposition(|part| matches!(part, sherlock_app::thread::Part::Request(_)))
            .unwrap_or(0);
        let said = parts[from..].iter().rev().find_map(|part| match part {
            sherlock_app::thread::Part::Said(text) => Some(text.clone()),
            _ => None,
        });
        let failed = parts[from..]
            .iter()
            .any(|part| matches!(part, sherlock_app::thread::Part::Failed(_)));
        let Some(said) = said else {
            if failed {
                self.help.insert(origin, crate::help::Help::NoFix);
                if let Some(panel) = &mut self.panel {
                    panel.fix = false;
                }
            }
            return;
        };
        let help = match crate::help::proposed(&said) {
            Some(command) => crate::help::Help::Proposed {
                destructive: crate::help::destructive(&command),
                command,
            },
            None => crate::help::Help::NoFix,
        };
        self.help.insert(origin, help);
        // Read once: what he says next in the conversation is not this block's fix.
        if let Some(panel) = &mut self.panel {
            panel.fix = false;
        }
    }

    /// Runs `command` in the pane with the keyboard, as a new block; in a new tab when a
    /// command runs there already.
    fn run_command(&mut self, command: &str) {
        let busy = self
            .focused()
            .is_none_or(|p| p.session.running.is_some() || !p.session.integrated);
        if !busy {
            if let Some(pane) = self.focused() {
                pane.run(command);
            }
            return;
        }
        if let Some(mut pane) = self.spawn(false) {
            pane.pending = Some(command.to_owned());
            self.add_tab(pane);
        }
    }

    /// A new tab with a shell in container `name` of the project.
    fn open_container(&mut self, name: &str) {
        let launch = Launch {
            command: ["docker", "exec", "-it", name, "sh"]
                .map(str::to_owned)
                .to_vec(),
            directory: self.focused().and_then(Pane::folder),
            inside: Some(crate::pane::Inside::Container(name.to_owned())),
            read_back: false,
        };
        self.open_tab(&launch);
    }

    /// A new tab running `launch`, made active.
    pub fn open_tab(&mut self, launch: &Launch) {
        let Some(notes) = self.notes.clone() else {
            return;
        };
        let size = self.focused().map_or(FIRST_SIZE, Pane::size);
        let cell = crate::grid::cell_size(self.shown_size());
        let id = self.next;
        self.next += 1;
        match Pane::spawn(id, launch, size, cell, notes) {
            Ok(pane) => self.add_tab(pane),
            Err(error) => tracing::warn!(%error, "no terminal for the new tab"),
        }
    }

    fn open_palette(&mut self, mode: PaletteMode) -> Task<Message> {
        self.menu = None;
        self.palette = Some(Palette {
            mode,
            query: String::new(),
            chosen: 0,
        });
        iced::widget::operation::focus(PALETTE_FIELD)
    }

    /// The palette's entries for what is typed: the project's recipes and the window's actions,
    /// or the history; none for a question to Sherlock.
    pub fn palette_entries(&self) -> Vec<Entry> {
        let Some(palette) = &self.palette else {
            return Vec::new();
        };
        let query = palette.query.to_lowercase();
        match palette.mode {
            PaletteMode::Ask => Vec::new(),
            PaletteMode::Hosts => {
                let mut entries: Vec<Entry> = self
                    .hosts
                    .store
                    .ordered()
                    .into_iter()
                    .filter(|h| h.matches(&palette.query))
                    .map(|h| Entry::Host(Box::new(h.clone())))
                    .collect();
                entries.push(Entry::NewHost);
                entries.push(Entry::ImportHosts);
                entries
            }
            PaletteMode::Snippets => {
                let alias = self.focused_alias();
                let snippets = &self.hosts.store.snippets;
                crate::snippets::offered(snippets, alias.as_deref(), &palette.query)
                    .into_iter()
                    .map(|i| Entry::Snippet(i, Box::new(snippets[i].clone())))
                    .collect()
            }
            PaletteMode::History => self
                .history
                .search(&palette.query, 60)
                .into_iter()
                .map(|c| Entry::History(c.to_owned()))
                .collect(),
            PaletteMode::Commands => {
                let mut entries: Vec<Entry> = Vec::new();
                if let Some(found) = self.focused().and_then(|p| p.context.recipes.as_ref()) {
                    entries.extend(
                        found
                            .recipes
                            .iter()
                            .map(|r| Entry::Recipe(r.command(), r.description.clone())),
                    );
                }
                let actions = [
                    (
                        Action::Hosts,
                        crate::servers::text::TITLE.get(),
                        Some(sherlock_ui::i18n::Tr("terminal-key-hosts").get()),
                    ),
                    (Action::QuickConnect, crate::hosts::text::ACTION.get(), None),
                    (
                        Action::Snippets,
                        crate::snippets::text::ACTION.get(),
                        Some(sherlock_ui::i18n::Tr("terminal-key-snippets").get()),
                    ),
                    (
                        Action::Broadcast,
                        crate::broadcast::text::ACTION.get(),
                        Some(sherlock_ui::i18n::Tr("terminal-key-broadcast").get()),
                    ),
                    (
                        Action::Files,
                        crate::files_panel::text::ACTION.get(),
                        Some(sherlock_ui::i18n::Tr("terminal-key-files").get()),
                    ),
                    (
                        Action::Ask,
                        t::ACTION_ASK.get(),
                        Some(look::keys::ASK.get()),
                    ),
                    (Action::Rerun, t::ACTION_RERUN.get(), None),
                    (
                        Action::PreviousBlock,
                        t::ACTION_PREVIOUS_BLOCK.get(),
                        Some(sherlock_ui::i18n::Tr("terminal-key-previous-block").get()),
                    ),
                    (Action::CopyOutput, t::ACTION_COPY_OUTPUT.get(), None),
                    (
                        Action::Explain,
                        t::EXPLAIN.get(),
                        Some(look::keys::EXPLAIN.get()),
                    ),
                    (
                        Action::History,
                        t::ACTION_HISTORY.get(),
                        Some(look::keys::HISTORY.get()),
                    ),
                    (
                        Action::Search,
                        t::SEARCH.get(),
                        Some(look::keys::SEARCH.get()),
                    ),
                    (
                        Action::NewTab,
                        t::NEW_TAB.get(),
                        Some(look::keys::NEW_TAB.get()),
                    ),
                    (
                        Action::NewWindow,
                        t::ACTION_NEW_WINDOW.get(),
                        Some(look::keys::NEW_WINDOW.get()),
                    ),
                    (
                        Action::SplitRight,
                        t::SPLIT_RIGHT.get(),
                        Some(look::keys::SPLIT_RIGHT.get()),
                    ),
                    (
                        Action::SplitDown,
                        t::SPLIT_DOWN.get(),
                        Some(look::keys::SPLIT_DOWN.get()),
                    ),
                    (
                        Action::ToggleSidebar,
                        t::ACTION_SIDEBAR.get(),
                        Some(look::keys::SIDEBAR.get()),
                    ),
                    (Action::ToggleLigatures, t::LIGATURES.get(), None),
                    (Action::ToggleWords, t::WORDS.get(), None),
                    (
                        Action::ClearHistory,
                        t::CLEAR.get(),
                        Some(look::keys::CLEAR.get()),
                    ),
                    (Action::ZoomIn, t::ACTION_ZOOM_IN.get(), None),
                    (Action::ZoomOut, t::ACTION_ZOOM_OUT.get(), None),
                    (Action::ZoomReset, t::ACTION_ZOOM_RESET.get(), None),
                ];
                entries.extend(
                    actions
                        .into_iter()
                        .map(|(action, label, keys)| Entry::Action(action, label, keys)),
                );
                entries
                    .into_iter()
                    .filter(|e| query.is_empty() || e.label().to_lowercase().contains(&query))
                    .collect()
            }
        }
    }

    fn palette_choose(&mut self, index: usize) -> Task<Message> {
        let Some(palette) = self.palette.clone() else {
            return Task::none();
        };
        if palette.mode == PaletteMode::Ask {
            self.palette = None;
            if palette.query.trim().is_empty() {
                return Task::none();
            }
            return self.ask_free(&palette.query);
        }
        let entry = self.palette_entries().into_iter().nth(index);
        self.palette = None;
        match entry {
            Some(Entry::Action(action, ..)) => self.action(action),
            Some(Entry::Recipe(command, _)) => {
                self.run_command(&command);
                Task::none()
            }
            // From the history, the command waits on the line: the user runs it.
            Some(Entry::History(command)) => {
                if let Some(pane) = self.focused() {
                    pane.write(format!("\x05\x15{command}").into_bytes());
                }
                Task::none()
            }
            Some(Entry::Host(host)) => {
                self.hosts_update(crate::hosts::HostMsg::Connect(host.alias.clone()))
            }
            Some(Entry::NewHost) => self.hosts_update(crate::hosts::HostMsg::Edit(None)),
            Some(Entry::ImportHosts) => self.hosts_update(crate::hosts::HostMsg::Import),
            // Waits on the line: the user runs it.
            Some(Entry::Snippet(index, _)) => self.insert_snippet(index),
            None => Task::none(),
        }
    }

    /// Ctrl + Shift + S: a question to Sherlock, with the folder and the last block.
    fn ask_free(&mut self, question: &str) -> Task<Message> {
        let request = self.question(question, true);
        self.ask_sherlock(request, None, false)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let followed = match (&self.client, &self.panel) {
            (
                Some(client),
                Some(Panel {
                    id: Some(id),
                    generation,
                    ..
                }),
            ) => Subscription::run_with(
                sherlock_app::conversations::Followed {
                    client: client.clone(),
                    id: id.clone(),
                    generation: *generation,
                },
                sherlock_app::conversations::follow,
            )
            .map(Message::Event),
            _ => Subscription::none(),
        };
        let now = animated::clock();
        let crosses = self.tabs.iter().any(|tab| {
            let mut hovered = tab.hovered;
            hovered.tick(now)
        });
        let frames = if self.theme.running() || crosses || self.overlay_arriving(Instant::now()) {
            window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        };
        let palette_keys = if self.palette.is_some() {
            iced::event::listen_with(|event, _, window| {
                seen(
                    window,
                    match event {
                        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                            key,
                            location,
                            text,
                            ..
                        }) => {
                            use iced::keyboard::key::Named;
                            // With Num Lock on, 2 and 8 of the keypad type in the field, not move.
                            match crate::input::keypad(&key, location, text.as_deref()) {
                                iced::keyboard::Key::Named(Named::ArrowDown) => {
                                    Some(Message::PaletteMove(1))
                                }
                                iced::keyboard::Key::Named(Named::ArrowUp) => {
                                    Some(Message::PaletteMove(-1))
                                }
                                iced::keyboard::Key::Named(Named::Escape) => {
                                    Some(Message::ClosePalette)
                                }
                                _ => None,
                            }
                        }
                        _ => None,
                    },
                )
            })
        } else {
            Subscription::none()
        };
        // An identity's form closes with Escape (lot T-18).
        let identity_keys = if self.home.keys.editor.is_some() && self.hosts.editor.is_none() {
            iced::event::listen_with(|event, _, window| {
                seen(
                    window,
                    match event {
                        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                            ..
                        }) => Some(Message::Home(crate::servers::HomeMsg::Keys(
                            crate::keys::KeysMsg::Identity(crate::keys::IdMsg::Close),
                        ))),
                        _ => None,
                    },
                )
            })
        } else if self.home.snippet.is_some() {
            // A snippet's form too (lot T-20).
            iced::event::listen_with(|event, _, window| {
                seen(
                    window,
                    match event {
                        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                            ..
                        }) => Some(Message::Home(crate::servers::HomeMsg::Snippet(
                            crate::snippets::SnippetMsg::Close,
                        ))),
                        _ => None,
                    },
                )
            })
        } else {
            Subscription::none()
        };
        // The host's form and key card close with Escape (lot T-05).
        let host_keys = if self.hosts.editor.is_some() || self.hosts.prompt.is_some() {
            iced::event::listen_with(|event, _, window| {
                seen(
                    window,
                    match event {
                        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                            ..
                        }) => Some(Message::Hosts(crate::hosts::HostMsg::CloseEditor)),
                        _ => None,
                    },
                )
            })
        } else {
            Subscription::none()
        };
        // « Échap » in the panel's field gives the keyboard back to the pane (lot SH-09).
        let panel_keys = if self
            .panel
            .as_ref()
            .is_some_and(|p| p.shown && (p.typing || p.confirm.is_some()))
        {
            iced::event::listen_with(|event, _, window| {
                seen(
                    window,
                    match event {
                        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                            ..
                        }) => Some(Message::PanelLeave),
                        // « Lancer » from the keyboard (does nothing without a command waiting).
                        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter),
                            modifiers,
                            ..
                        }) if modifiers.control() => Some(Message::RunConfirmed),
                        _ => None,
                    },
                )
            })
        } else {
            Subscription::none()
        };
        // « Serveurs » takes the arrows, Enter and Escape when nothing is over it (lot T-17).
        let home_keys = if self.home.shown
            && self.palette.is_none()
            && self.hosts.editor.is_none()
            && self.hosts.prompt.is_none()
            && self.home.keys.editor.is_none()
            && self.home.snippet.is_none()
        {
            iced::event::listen_with(|event, status, window| {
                seen(
                    window,
                    (move || {
                        use crate::servers::HomeMsg;
                        // The search field's own keys stay its own (its caret's arrows).
                        if status == iced::event::Status::Captured {
                            return None;
                        }
                        use iced::keyboard::key::Named;
                        let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                            key, ..
                        }) = event
                        else {
                            return None;
                        };
                        let message = match key {
                            iced::keyboard::Key::Named(Named::ArrowLeft) => HomeMsg::Move(-1),
                            iced::keyboard::Key::Named(Named::ArrowRight) => HomeMsg::Move(1),
                            iced::keyboard::Key::Named(Named::ArrowUp) => HomeMsg::Move(-2),
                            iced::keyboard::Key::Named(Named::ArrowDown) => HomeMsg::Move(2),
                            iced::keyboard::Key::Named(Named::Enter) => HomeMsg::Submit,
                            iced::keyboard::Key::Named(Named::Escape) => HomeMsg::Hide,
                            _ => return None,
                        };
                        Some(Message::Home(message))
                    })(),
                )
            })
        } else {
            Subscription::none()
        };
        // The files' panel takes the arrows, Enter, Backspace and Escape while it has the
        // keyboard (lot T-22); its new folder's field keeps its own.
        let files_keys = if self.files.shown && self.files.keys && self.palette.is_none() {
            iced::event::listen_with(|event, status, window| {
                seen(
                    window,
                    (move || {
                        use crate::files_panel::FilesMsg;
                        if status == iced::event::Status::Captured {
                            return None;
                        }
                        use iced::keyboard::key::Named;
                        let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                            key,
                            modifiers,
                            ..
                        }) = event
                        else {
                            return None;
                        };
                        let bare = !(modifiers.control() || modifiers.alt() || modifiers.logo());
                        let message = match key {
                            iced::keyboard::Key::Named(Named::ArrowUp) => FilesMsg::Move(-1),
                            iced::keyboard::Key::Named(Named::ArrowDown) => FilesMsg::Move(1),
                            iced::keyboard::Key::Named(Named::Enter) => FilesMsg::OpenChosen,
                            iced::keyboard::Key::Named(Named::Backspace) => FilesMsg::Up,
                            iced::keyboard::Key::Named(Named::Escape) => FilesMsg::Release,
                            iced::keyboard::Key::Character(c) if bare && c.as_str() == "e" => {
                                FilesMsg::Evidence
                            }
                            _ => return None,
                        };
                        Some(Message::Files(message))
                    })(),
                )
            })
        } else {
            Subscription::none()
        };
        // The tab held: the pointer, wherever it goes, until the button is released.
        let tab_pointer = if self.tab_press.is_some() {
            iced::event::listen_with(|event, _, window| {
                use iced::mouse::{Button, Event as Mouse};
                let message = match event {
                    iced::Event::Mouse(Mouse::CursorMoved { position }) => {
                        Message::TabPointer(position)
                    }
                    iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)) => Message::TabRelease,
                    _ => return None,
                };
                Some(Message::Seen(window, Box::new(message)))
            })
        } else {
            Subscription::none()
        };
        Subscription::batch([
            tab_pointer,
            palette_keys,
            host_keys,
            panel_keys,
            home_keys,
            files_keys,
            identity_keys,
            followed,
            frames,
        ])
    }
}

/// An event a listening subscription heard in `window`, for that window only: the
/// subscription hears every window of the program.
fn seen(window: window::Id, message: Option<Message>) -> Option<Message> {
    message.map(|message| Message::Seen(window, Box::new(message)))
}

/// Matches counted at most: past it, the count says « 999 ».
const MAX_COUNT: usize = 999;

/// `text` as a regular expression that matches it literally.
pub fn regex_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The conversation in Sherlock's application, where it goes on.
fn open_in_sherlock(id: &Id) {
    let mut command = std::process::Command::new("sherlock-app");
    sherlock_ui::gpu::for_child(&mut command);
    let started = command
        .args(["--open", id.as_str()])
        .stdin(std::process::Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => tracing::warn!(%error, "Sherlock's application does not start"),
    }
}

/// The requests of a conversation.
fn requests(thread: &sherlock_app::thread::Thread) -> usize {
    thread
        .parts
        .iter()
        .filter(|part| matches!(part, sherlock_app::thread::Part::Request(_)))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_is_searched_literally() {
        assert_eq!(regex_escaped("a.b (c)"), "a\\.b \\(c\\)");
        assert_eq!(regex_escaped("é"), "é");
    }
}
