//! The application's state: the conversations of the list, the one open and its thread, the
//! field. Every call to the service runs off the interface thread; the conversation open is
//! followed by a subscription, its stored events then the live ones.

use iced::{Event, Subscription, Task, event, keyboard, window};
use serde_json::Value;
use sherlock_conversations::client::{Client, ClientError};
use sherlock_conversations::{Id, Source, Summary};
use sherlock_ui::animated::clock;
use sherlock_ui::i18n::Tr;
use sherlock_ui::sherlock_app::text as t;

use crate::conversations::{self, Followed};
use crate::instance::{self, Asked};
use crate::project::{Edit, Settings};
use crate::thread::Thread;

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
    /// The list read again, or the service's word for why not.
    Listed(Result<Vec<Summary>, String>),
    Open(Id),
    New,
    /// An event of the conversation open.
    Event(Value),
    /// The field's text set whole, and a key or a click in it (lot A-34: several lines).
    Compose(String),
    Edit(iced::widget::text_editor::Action),
    Send,
    /// The last request sent again, as it was (lot A-34).
    Retry,
    /// A conversation made for the first request, the request with it.
    Created(Result<Summary, String>, String),
    Asked(Result<(), String>, String),
    Stop,
    Stopped(Result<(), String>),
    /// The search of the list (lot A-28d3), and what the service found for that query.
    Search(String),
    Found(Result<Vec<(Summary, Option<String>)>, String>, String),
    /// Renaming the conversation open: started, its field, kept, and the service's answer.
    Rename,
    RenameInput(String),
    RenameDone,
    Renamed(Result<(), String>),
    /// Deleting it: asked, confirmed, and the service's answer.
    Delete,
    ConfirmDelete,
    Deleted(Result<(), String>),
    /// A file taken off the next request (lot A-28f).
    Remove(usize),
    /// A link of Sherlock's words clicked, and a code block's « Copier » (lot A-28d2).
    Link(String),
    Copy(String),
    /// A code block's « Insérer » (lot SH-04): the code in the field, at its end, never sent.
    Insert(String),
    /// A shell block's « Exécuter », shown only in Inquiry's panel, that asks before it runs
    /// (lot SH-09); the application has no shell and does nothing with it.
    Run(String),
    Window(WindowAction),
    WindowClosed(window::Id),
    Instance(Asked),
    /// The projects (lot A-28g).
    Project(Edit),
    /// The journal shown or hidden, read, and its filter: all of it or the conversation's
    /// (lot A-28e).
    Journal,
    JournalRead(Vec<crate::journal::Entry>),
    JournalAll(bool),
    /// A frame, while a part of the conversation comes in (lot A-31).
    Frame(std::time::Instant),
    /// The window's new size: below `FOLD_WIDTH` the list folds away (lot A-36).
    Resized(iced::Size),
    /// The list shown or hidden: over the conversation on a narrow window, folded away on a
    /// wide one (lot SH-02, Ctrl + B).
    Sidebar,
    /// The context panel shown or hidden (lot SH-02, Ctrl + Maj + P): the conversation's project,
    /// its plan, its files and the journal.
    Panel,
    /// The keys of the window (lot A-36).
    Key(Shortcut),
    /// A suggestion of the welcome put in the field; the notice under the field closed; a
    /// failure's button (lot A-38).
    Suggest(String),
    /// The conversation open pinned, or unpinned (lot A-37).
    Pin,
    Dismiss,
    Fix(crate::outside::Fix),
    /// Something dropped on the window (lot A-47): files attached, text written in the field.
    Dropped(crate::dnd::Drop),
    /// The theme of the appearance file, at start and on each change (lot A-50).
    Theme(sherlock_ui::color::Theme),
    /// An ended stream of steps opened or folded again, by its place (lot A-51).
    Fold(usize),
    /// A card of calls opened or closed (lot SH-05): the place of its stream, its index.
    Card(usize, usize),
    /// A row of the list under the pointer, or left (lot A-52): its actions show on it.
    Hover(String),
    Unhover(String),
    /// A row's actions held open by a right click, and one of them chosen.
    RowMenu(String),
    Row(String, RowAction),
    /// The settings shown or hidden, and the model chosen there or in the composer (lots A-53
    /// and SH-03).
    Settings,
    Model(desktop_config::sherlock::Model),
    /// Whether Claude Code is installed and logged in (lot SH-08c), and the check asked again.
    Setup(crate::setup::Setup),
    CheckSetup,
    /// The projects as a grid of cards, in place of the conversation (lot SH-08b).
    ProjectGrid,
    /// The user's MCP servers read for the settings (lot SH-08a).
    Servers(Vec<crate::servers::Server>),
    /// The mode « Agir » or « Expliquer » (lot SH-06a), and « Ctrl + Maj + E » that swaps it.
    Explain(bool),
    ToggleExplain,
    /// A mention with « @ » (lot SH-06b): the highlight moved in its list, an entry picked
    /// (the highlighted one when `None`).
    MentionMove(isize),
    MentionPick(Option<usize>),
    /// « Joindre des fichiers » (lot SH-03, Ctrl + O): the portal's file chooser asked, and the
    /// files it gave, attached as a drop's.
    Attach,
    Chosen(Result<Vec<std::path::PathBuf>, String>),
    /// The machine as the welcome's suggestions say it, read once off the interface thread.
    Machine(crate::welcome::Machine),
}

/// What a row of the list does to its conversation (lot A-52).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAction {
    /// Pinned, or unpinned.
    Pin,
    /// Opened, its new name typed in the header.
    Rename,
    /// Opened, its deletion asked in the header.
    Delete,
}

/// What a key of the window does (lot A-36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// « Échap »: closes what is open over the conversation (the new name, the question of a
    /// deletion, the journal, the list on a narrow window), else stops the request.
    Escape,
    /// Ctrl + K or Ctrl + F: the search of the list.
    Search,
    /// Ctrl + L: the field.
    Field,
    /// Ctrl + Maj + C: the last answer copied.
    CopyLast,
}

/// Whether the context panel shows, and how (lot SH-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelPlace {
    Hidden,
    /// Beside the conversation, which narrows.
    Beside,
    /// Over the conversation, on a veil: the window is too narrow for both.
    Over,
}

/// The application.
pub struct App {
    client: Option<Client>,
    pub list: Vec<Summary>,
    pub open: Option<Id>,
    pub thread: Thread,
    generation: u64,
    pub composer: String,
    /// The field itself, which writes `composer` (lot A-34): several lines, writable while
    /// Sherlock answers.
    pub field: iced::widget::text_editor::Content,
    /// A request handed to the service, not accepted yet.
    pub sending: bool,
    /// What went wrong last, under the field.
    pub notice: Option<Tr>,
    /// What a shortcut just did, said for a moment at the bottom of the window (lot UX-33).
    pub said: sherlock_ui::confirm::Notice,
    /// The search of the list, and what it found (`None` while it is empty).
    pub query: String,
    pub hits: Option<Vec<(Summary, Option<String>)>>,
    /// The new name being typed, while the conversation open is renamed.
    pub renaming: Option<String>,
    /// « Supprimer » pressed once: the next press deletes.
    pub confirm_delete: bool,
    /// The files attached to the next request (lot A-28f): they stay with the conversation.
    pub attached: Vec<String>,
    /// The projects (lot A-28g), the one chosen in the list, and the settings being written.
    pub projects: Vec<sherlock_conversations::projects::Project>,
    pub project: Option<String>,
    pub settings: Option<Settings>,
    /// Sherlock's data folder, where the projects' memories are.
    pub root: Option<std::path::PathBuf>,
    /// The journal, while it is shown, and whether all of it is; where it is read.
    pub journal: Option<Vec<crate::journal::Entry>>,
    pub journal_all: bool,
    pub journal_path: Option<std::path::PathBuf>,
    /// The window opened on Wayland.
    main: Option<window::Id>,
    /// The time of the last frame or event (`sherlock_ui::animated::clock`), and when the
    /// conversation open was opened: it fades in (lot A-31).
    pub now: std::time::Duration,
    pub opened: Option<std::time::Duration>,
    /// The window's width, and the list shown over the conversation when it is narrow
    /// (lot A-36).
    pub width: f32,
    pub sidebar: bool,
    /// The list folded away on a wide window (lot SH-02), and the context panel shown.
    pub collapsed: bool,
    pub panel: bool,
    /// The theme of the appearance file, faded from one to the other (lot A-50).
    theme: sherlock_ui::color::ThemeFade,
    /// The row of the list under the pointer, and the one whose actions a right click holds
    /// open (lot A-52), by the conversation's id.
    pub hovered: Option<String>,
    pub menu: Option<String>,
    /// Sherlock's settings, while they are shown in place of the conversation; the model
    /// chosen there, and the file that keeps it (lot A-53).
    pub prefs: bool,
    /// The projects' grid shown (lot SH-08b).
    pub grid: bool,
    /// Claude Code's state, as the welcome shows it (lot SH-08c).
    pub setup: crate::setup::Setup,
    /// The user's MCP servers as the settings list them (lot SH-08a), read when they open.
    pub servers: Vec<crate::servers::Server>,
    pub model: desktop_config::sherlock::Model,
    /// The next requests go in the mode « Expliquer » (lot SH-06a): only reads run.
    pub explain: bool,
    /// The mention with « @ » being written, and what it offers (lot SH-06b).
    pub mention: Option<crate::mention::Mention>,
    pub config_path: Option<std::path::PathBuf>,
    /// What the welcome knows of the machine (lot SH-03): nothing until it is read.
    pub machine: crate::welcome::Machine,
}

/// The service's word for a failure.
fn word(error: ClientError) -> String {
    match error {
        ClientError::Refused(word) => word,
        ClientError::Io(_) => "io".into(),
    }
}

/// What the window says for the service's word.
pub fn notice(word: &str) -> Tr {
    match word {
        "busy" => t::BUSY,
        "full" => t::FULL,
        "newer" => t::NEWER,
        _ => t::NO_SERVICE,
    }
}

impl App {
    /// The application on the service at `client`, the conversation `asked` open.
    pub fn new(client: Option<Client>, asked: Option<Asked>) -> (Self, Task<Message>) {
        let mut app = Self {
            client,
            list: Vec::new(),
            open: None,
            thread: Thread::default(),
            generation: 0,
            composer: String::new(),
            field: iced::widget::text_editor::Content::new(),
            sending: false,
            notice: None,
            said: sherlock_ui::confirm::Notice::new(),
            query: String::new(),
            hits: None,
            renaming: None,
            confirm_delete: false,
            attached: Vec::new(),
            projects: Vec::new(),
            project: None,
            settings: None,
            root: sherlock_conversations::default_root(),
            journal: None,
            journal_all: false,
            journal_path: crate::journal::path(),
            main: None,
            now: std::time::Duration::ZERO,
            opened: None,
            width: sherlock_ui::sherlock_app::WINDOW.0,
            sidebar: false,
            collapsed: false,
            panel: false,
            theme: sherlock_ui::color::ThemeFade::default(),
            hovered: None,
            menu: None,
            prefs: false,
            grid: false,
            setup: crate::setup::Setup::Unknown,
            servers: Vec::new(),
            model: desktop_config::sherlock::Model::default(),
            explain: false,
            mention: None,
            config_path: desktop_config::sherlock::config_file(|key| std::env::var_os(key)),
            machine: crate::welcome::Machine::default(),
        };
        app.model = app
            .config_path
            .as_deref()
            .and_then(|path| desktop_config::sherlock::Config::read(path).ok())
            .unwrap_or_default()
            .model;
        let opened = match asked {
            Some(Asked::Open(id)) => app.update(Message::Open(id)),
            Some(Asked::Attach(path)) => app.update(Message::Instance(Asked::Attach(path))),
            _ => Task::none(),
        };
        let listed = app_list(&app);
        let projects = app.list_projects();
        // The field has the keyboard from the start (lot A-36).
        let focus = iced::widget::operation::focus(crate::view::FIELD);
        // The welcome's suggestions from the machine (lot SH-03), read off the interface thread.
        let machine = Task::perform(
            async {
                let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
                crate::welcome::Machine::read(home.as_deref())
            },
            Message::Machine,
        );
        // Whether Claude Code can answer (lot SH-08c): its exit code only, never its output.
        let setup = Task::perform(crate::setup::check(), Message::Setup);
        (
            app,
            Task::batch([listed, projects, opened, focus, machine, setup]),
        )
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
        match self.open_summary() {
            Some(summary) if !summary.title.is_empty() => format!("{} — {name}", summary.title),
            _ => name.to_owned(),
        }
    }

    /// The conversation open, as the list has it.
    pub fn open_summary(&self) -> Option<&Summary> {
        let open = self.open.as_ref()?;
        self.list.iter().find(|s| s.id == open.as_str())
    }

    /// Calls the service off the interface thread; `done` makes the message of its result.
    pub(crate) fn call<T: Send + 'static>(
        &self,
        call: impl Fn(&Client) -> Result<T, ClientError> + Send + 'static,
        done: impl Fn(Result<T, String>) -> Message + Send + 'static,
    ) -> Task<Message> {
        let Some(client) = self.client.clone() else {
            return Task::done(done(Err("io".into())));
        };
        Task::perform(
            async move { conversations::with_service(&client, call).map_err(word) },
            done,
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Listed(Ok(list)) => {
                self.list = list;
                // The service answers again: its absence is no longer news (lot A-38).
                if self.notice == Some(t::NO_SERVICE) {
                    self.notice = None;
                }
            }
            Message::Listed(Err(why)) => self.notice = Some(notice(&why)),
            Message::Open(id) => {
                self.settings = None;
                self.prefs = false;
                if self.open.as_ref() != Some(&id) {
                    self.renaming = None;
                    self.confirm_delete = false;
                    self.attached.clear();
                    self.open = Some(id);
                    self.generation += 1;
                    self.thread = Thread::default();
                    self.notice = None;
                    self.now = clock();
                    self.opened = Some(self.now);
                }
                // A conversation chosen in the folded list closes it; the field has the keys.
                self.sidebar = false;
                return iced::widget::operation::focus(crate::view::FIELD);
            }
            Message::New => {
                self.settings = None;
                self.prefs = false;
                self.grid = false;
                self.attached.clear();
                self.renaming = None;
                self.confirm_delete = false;
                self.open = None;
                self.thread = Thread::default();
                self.notice = None;
                self.sidebar = false;
                return iced::widget::operation::focus(crate::view::FIELD);
            }
            Message::Event(event) => {
                // Only what comes live comes in; the stored events show at once.
                self.now = clock();
                let now = self.thread.live.then_some(self.now);
                self.thread.apply(&event, now);
                // Opened again: the files of its last request come back above the field.
                if event["event"] == "live" && self.attached.is_empty() {
                    self.attached = self.thread.attached.clone();
                }
                if !self.thread.live {
                    return Task::none();
                }
                // A decision of the broker shows in the journal open.
                let decided = matches!(event["event"].as_str(), Some("state" | "answer"));
                let journal = match decided && self.journal.is_some() {
                    true => self.read_journal(),
                    false => Task::none(),
                };
                let ends = matches!(
                    event["event"].as_str(),
                    Some("request" | "answer" | "failed" | "stopped")
                );
                let list = match ends {
                    true => app_list(self),
                    false => Task::none(),
                };
                return Task::batch([journal, list]);
            }
            Message::Compose(text) => {
                self.field = iced::widget::text_editor::Content::with_text(&text);
                self.composer = text;
                self.mention = None;
            }
            // Up in the empty field: the last request back in it, to change and send again
            // (lot A-47, as ChatGPT's).
            Message::Edit(iced::widget::text_editor::Action::Move(
                iced::widget::text_editor::Motion::Up,
            )) if self.composer.trim().is_empty() && self.thread.last_request().is_some() => {
                let last = self.thread.last_request().unwrap_or_default().to_owned();
                let _ = self.update(Message::Compose(last));
                self.field.perform(iced::widget::text_editor::Action::Move(
                    iced::widget::text_editor::Motion::DocumentEnd,
                ));
            }
            Message::Edit(action) => {
                let moved = !action.is_edit();
                self.field.perform(action);
                self.composer = self.field.text();
                // A click or the arrows away from the mention close it; writing opens it.
                match moved && self.mention.is_none() {
                    true => {}
                    false => self.mention = self.mention_here(),
                }
            }
            Message::MentionMove(step) => {
                if let Some(mention) = &mut self.mention {
                    mention.moved(step);
                }
            }
            Message::MentionPick(index) => return self.pick_mention(index),
            Message::Send => return self.send(),
            Message::Retry => return self.retry(),
            Message::Created(Ok(summary), text) => {
                let Some(id) = Id::parse(&summary.id) else {
                    return Task::none();
                };
                self.list.insert(0, summary);
                let _ = self.update(Message::Open(id.clone()));
                return self.ask(id, text);
            }
            Message::Created(Err(why), _) | Message::Asked(Err(why), _) => {
                self.sending = false;
                self.notice = Some(notice(&why));
            }
            Message::Asked(Ok(()), sent) => {
                self.sending = false;
                self.notice = None;
                // The field empties of the request sent, not of what was written since.
                if self.composer.trim() == sent {
                    let _ = self.update(Message::Compose(String::new()));
                }
            }
            Message::Stop => {
                if let Some(id) = self.open.clone() {
                    return self.call(move |c| c.stop(&id), Message::Stopped);
                }
            }
            Message::Stopped(_) => {}
            Message::Search(query) => {
                self.query = query.clone();
                if query.trim().is_empty() {
                    self.hits = None;
                    return Task::none();
                }
                let asked = query.clone();
                return self.call(
                    move |c| c.search(&asked),
                    move |found| Message::Found(found, query.clone()),
                );
            }
            // Only the answer to the query still typed counts.
            Message::Found(found, query) if query == self.query => match found {
                Ok(hits) => self.hits = Some(hits),
                Err(why) => self.notice = Some(notice(&why)),
            },
            Message::Found(..) => {}
            Message::Rename => {
                let title = self.open_summary().map(|s| s.title.clone());
                self.renaming = Some(title.unwrap_or_default());
                self.confirm_delete = false;
                return iced::widget::operation::focus(crate::view::RENAME);
            }
            Message::RenameInput(title) => {
                if self.renaming.is_some() {
                    self.renaming = Some(title);
                }
            }
            Message::RenameDone => {
                let (Some(title), Some(id)) = (self.renaming.take(), self.open.clone()) else {
                    return Task::none();
                };
                if title.trim().is_empty() {
                    return Task::none();
                }
                return self.call(move |c| c.rename(&id, &title), Message::Renamed);
            }
            Message::Settings => {
                self.grid = false;
                self.prefs = !self.prefs;
                self.sidebar = false;
                // The servers read each time the settings open: Control Room may have changed
                // them.
                if self.prefs {
                    return Task::perform(crate::servers::read(), Message::Servers);
                }
            }
            Message::Servers(servers) => self.servers = servers,
            Message::Setup(setup) => self.setup = setup,
            Message::ProjectGrid => {
                self.grid = !self.grid;
                self.prefs = false;
                self.sidebar = false;
            }
            Message::CheckSetup => {
                self.setup = crate::setup::Setup::Unknown;
                return Task::perform(crate::setup::check(), Message::Setup);
            }
            Message::Model(model) => {
                self.model = model;
                self.write_model(model);
            }
            Message::Explain(explain) => self.explain = explain,
            Message::ToggleExplain => self.explain = !self.explain,
            Message::Machine(machine) => self.machine = machine,
            Message::Attach => {
                // On the project's folder when the conversation has one, else the home folder.
                let start = self.base_folder();
                let title = t::ATTACH_TITLE.get().to_owned();
                return Task::perform(crate::chooser::files(title, start), Message::Chosen);
            }
            Message::Chosen(Ok(paths)) => {
                for path in &paths {
                    self.attach(path);
                }
                return iced::widget::operation::focus(crate::view::FIELD);
            }
            Message::Chosen(Err(why)) => {
                tracing::warn!(%why, "the file chooser did not answer");
                self.notice = Some(t::NO_CHOOSER);
            }
            Message::Hover(id) => self.hovered = Some(id),
            Message::Unhover(id) => {
                if self.hovered.as_ref() == Some(&id) {
                    self.hovered = None;
                }
            }
            Message::RowMenu(id) => {
                self.menu = match self.menu.as_ref() == Some(&id) {
                    true => None,
                    false => Some(id),
                };
            }
            Message::Row(id, action) => {
                self.menu = None;
                return self.row(&id, action);
            }
            Message::Card(place, index) => {
                if !self.thread.cards_open.remove(&(place, index)) {
                    self.thread.cards_open.insert((place, index));
                }
            }
            Message::Fold(place) => {
                if !self.thread.unfolded.remove(&place) {
                    self.thread.unfolded.insert(place);
                }
            }
            Message::Pin => {
                let Some(summary) = self.open_summary() else {
                    return Task::none();
                };
                let (Some(id), pinned) = (
                    sherlock_conversations::Id::parse(&summary.id),
                    !summary.pinned,
                ) else {
                    return Task::none();
                };
                return self.call(move |c| c.pin(&id, pinned), Message::Renamed);
            }
            Message::Delete => self.confirm_delete = true,
            Message::ConfirmDelete => {
                let Some(id) = self.open.clone() else {
                    return Task::none();
                };
                self.confirm_delete = false;
                return self.call(move |c| c.delete(&id), Message::Deleted);
            }
            Message::Deleted(Ok(())) => {
                let _ = self.update(Message::New);
                return self.refresh();
            }
            Message::Renamed(Ok(())) => return self.refresh(),
            Message::Renamed(Err(why)) | Message::Deleted(Err(why)) => {
                self.notice = Some(notice(&why));
            }
            Message::Link(url) => crate::outside::open_link(&url),
            Message::Copy(text) => crate::outside::copy(&text),
            Message::Run(_) => {}
            Message::Insert(code) => {
                use iced::widget::text_editor::{Action, Edit, Motion};
                self.field.perform(Action::Move(Motion::DocumentEnd));
                if !self.composer.trim().is_empty() {
                    self.field.perform(Action::Edit(Edit::Enter));
                }
                self.field
                    .perform(Action::Edit(Edit::Paste(std::sync::Arc::new(code))));
                self.composer = self.field.text();
                return iced::widget::operation::focus(crate::view::FIELD);
            }
            Message::Instance(Asked::Open(id)) => return self.update(Message::Open(id)),
            Message::Instance(Asked::New) => return self.update(Message::New),
            Message::Instance(Asked::Show) => {
                return iced::widget::operation::focus(crate::view::FIELD);
            }
            // The list shown stays so when the window widens then narrows again.
            Message::Resized(size) => self.width = size.width,
            Message::Sidebar => match self.narrow() {
                true => self.sidebar = !self.sidebar,
                false => self.collapsed = !self.collapsed,
            },
            Message::Key(key) => return self.shortcut(key),
            Message::Suggest(text) => {
                let _ = self.update(Message::Compose(text));
                // At the end of the words, to send or to finish.
                self.field.perform(iced::widget::text_editor::Action::Move(
                    iced::widget::text_editor::Motion::DocumentEnd,
                ));
                return iced::widget::operation::focus(crate::view::FIELD);
            }
            Message::Dismiss => self.notice = None,
            Message::Fix(fix) => fix.open(),
            Message::Instance(Asked::Attach(path)) => self.attach(&path),
            Message::Dropped(drop) => return self.dropped(drop.dropped),
            Message::Project(edit) => return self.edit(edit),
            // The journal is a section of the context panel (lot SH-02): asking for it shows
            // the panel, or hides it.
            Message::Journal | Message::Panel => return self.toggle_panel(),
            Message::JournalRead(entries) => {
                if self.journal.is_some() {
                    self.journal = Some(entries);
                }
            }
            Message::JournalAll(all) => self.journal_all = all,
            Message::Frame(at) => {
                self.theme.tick(at);
                self.now = sherlock_ui::animated::at(at);
            }
            Message::Theme(theme) => self.theme.set(theme, std::time::Instant::now()),
            Message::Remove(index) => {
                if index < self.attached.len() {
                    self.attached.remove(index);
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

    /// Sends the field: in the conversation open, or in a new one made for it.
    fn send(&mut self) -> Task<Message> {
        let text = self.composer.trim().to_owned();
        if text.is_empty() || self.sending || self.thread.running {
            return Task::none();
        }
        self.sending = true;
        match self.open.clone() {
            Some(id) => self.ask(id, text),
            // In the project chosen in the list, if one is.
            None => self.call(
                {
                    let project = self.project.clone();
                    move |c| c.create(Source::App, project.as_deref())
                },
                move |made| Message::Created(made, text.clone()),
            ),
        }
    }

    /// Whether the window is too narrow for the list beside the conversation (lot A-36).
    pub fn narrow(&self) -> bool {
        self.width < sherlock_ui::sherlock_app::FOLD_WIDTH
    }

    /// Whether the list stands beside the conversation: a wide window where it is not folded
    /// (lot SH-02).
    pub fn list_beside(&self) -> bool {
        !self.narrow() && !self.collapsed
    }

    /// Where the context panel is (lot SH-02): beside the conversation while the column keeps
    /// `MIN_COLUMN`, over it otherwise; only with a conversation open.
    pub fn panel_place(&self) -> PanelPlace {
        use sherlock_ui::sherlock_app::{MIN_COLUMN, PANEL_WIDTH, SIDEBAR_WIDTH};
        if !self.panel || self.open.is_none() || self.prefs || self.settings.is_some() {
            return PanelPlace::Hidden;
        }
        let list = match self.list_beside() {
            true => SIDEBAR_WIDTH,
            false => 0.0,
        };
        match self.width - list - PANEL_WIDTH >= MIN_COLUMN {
            true => PanelPlace::Beside,
            false => PanelPlace::Over,
        }
    }

    /// The room of the conversation's column: the window, less the list and the context
    /// panel when they stand beside it.
    pub fn column_width(&self) -> f32 {
        use sherlock_ui::sherlock_app::{PANEL_WIDTH, SIDEBAR_WIDTH};
        let list = match self.list_beside() {
            true => SIDEBAR_WIDTH,
            false => 0.0,
        };
        let panel = match self.panel_place() {
            PanelPlace::Beside => PANEL_WIDTH,
            _ => 0.0,
        };
        self.width - list - panel
    }

    /// Shows the context panel and reads the journal it holds, or hides it.
    fn toggle_panel(&mut self) -> Task<Message> {
        if self.close_panel() {
            return Task::none();
        }
        self.panel = true;
        self.journal = Some(Vec::new());
        self.read_journal()
    }

    /// Hides the context panel; whether it was shown.
    fn close_panel(&mut self) -> bool {
        self.journal = None;
        std::mem::take(&mut self.panel)
    }

    /// A key of the window (lot A-36).
    fn shortcut(&mut self, key: Shortcut) -> Task<Message> {
        match key {
            Shortcut::Escape => {
                // One thing at a time, the one over the others first.
                let closed = self.mention.take().is_some()
                    || std::mem::take(&mut self.grid)
                    || std::mem::take(&mut self.prefs)
                    || self.menu.take().is_some()
                    || self.renaming.take().is_some()
                    || std::mem::take(&mut self.confirm_delete)
                    || (self.panel_place() == PanelPlace::Over && self.close_panel())
                    || (self.narrow() && std::mem::take(&mut self.sidebar));
                match !closed && self.thread.running {
                    true => self.update(Message::Stop),
                    false => Task::none(),
                }
            }
            Shortcut::Search => {
                if self.narrow() {
                    self.sidebar = true;
                }
                iced::widget::operation::focus(crate::view::SEARCH)
            }
            Shortcut::Field => iced::widget::operation::focus(crate::view::FIELD),
            Shortcut::CopyLast => {
                let last = self
                    .thread
                    .parts
                    .iter()
                    .rposition(|part| matches!(part, crate::thread::Part::Request(_)));
                if let Some(from) = last {
                    let answer = self.thread.answer_after(from);
                    if !answer.is_empty() {
                        crate::outside::copy(&answer);
                        self.said.say(sherlock_ui::confirm::COPIED.get());
                    }
                }
                Task::none()
            }
        }
    }

    /// Sends the last request again, with the files of the conversation (« Réessayer »).
    /// `path` attached to the next request, once, `MAX_ATTACHMENTS` at most (lot A-28f).
    /// The folder mentions start from (lot SH-06b), as « Joindre des fichiers »: the project's
    /// folder when the conversation has one, else the home folder.
    pub fn base_folder(&self) -> std::path::PathBuf {
        self.open_summary()
            .and_then(|s| s.project.as_ref())
            .or(self.project.as_ref())
            .and_then(|id| self.projects.iter().find(|p| &p.id == id))
            .and_then(|p| p.folder.clone())
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from))
            .unwrap_or_else(|| "/".into())
    }

    /// The mention before the field's cursor, if any (lot SH-06b).
    fn mention_here(&self) -> Option<crate::mention::Mention> {
        let cursor = self.field.cursor();
        if cursor.selection.is_some() {
            return None;
        }
        let at = cursor.position;
        crate::mention::Mention::at(&self.composer, at.line, at.column, &self.base_folder())
    }

    /// The entry `index` (the highlighted one when `None`) written in place of the mention: a
    /// file attached, as one chosen with « Joindre des fichiers », and the mention ended; a
    /// folder entered, its entries offered.
    fn pick_mention(&mut self, index: Option<usize>) -> Task<Message> {
        use iced::widget::text_editor::{Action, Motion};
        let Some(mut mention) = self.mention.take() else {
            return Task::none();
        };
        if let Some(index) = index {
            mention.selected = index;
        }
        let Some(entry) = mention.chosen().cloned() else {
            return Task::none();
        };
        let (text, line, column) = crate::mention::replaced(&self.composer, &mention, &entry);
        if !entry.folder {
            self.attach(&entry.path);
        }
        let _ = self.update(Message::Compose(text));
        // The cursor after what was written: the line, then its bytes as characters.
        self.field.perform(Action::Move(Motion::DocumentStart));
        for _ in 0..line {
            self.field.perform(Action::Move(Motion::Down));
        }
        self.field.perform(Action::Move(Motion::Home));
        let written = self.composer.split('\n').nth(line).unwrap_or_default();
        for _ in written[..column.min(written.len())].chars() {
            self.field.perform(Action::Move(Motion::Right));
        }
        if entry.folder {
            self.mention = self.mention_here();
        }
        iced::widget::operation::focus(crate::view::FIELD)
    }

    fn attach(&mut self, path: &std::path::Path) {
        let path = path.display().to_string();
        if !self.attached.contains(&path)
            && self.attached.len() < sherlock_conversations::service::MAX_ATTACHMENTS
        {
            self.attached.push(path);
        }
    }

    /// A drop (lot A-47): its files attached to the next request, as « Continuer dans
    /// Sherlock » from Evidence does; its text written in the field where it ends; the field
    /// focused, to send.
    fn dropped(&mut self, dropped: crate::dropped::Dropped) -> Task<Message> {
        use iced::widget::text_editor::{Action, Edit, Motion};
        match dropped {
            crate::dropped::Dropped::Paths(paths) => {
                for path in &paths {
                    self.attach(path);
                }
            }
            crate::dropped::Dropped::Text(text) => {
                self.field.perform(Action::Move(Motion::DocumentEnd));
                if !self.composer.is_empty() && !self.composer.ends_with(char::is_whitespace) {
                    self.field.perform(Action::Edit(Edit::Insert(' ')));
                }
                self.field
                    .perform(Action::Edit(Edit::Paste(std::sync::Arc::new(text))));
                self.composer = self.field.text();
            }
        }
        iced::widget::operation::focus(crate::view::FIELD)
    }

    fn retry(&mut self) -> Task<Message> {
        if self.sending || self.thread.running {
            return Task::none();
        }
        let (Some(id), Some(text)) = (self.open.clone(), self.thread.last_request()) else {
            return Task::none();
        };
        self.ask(id, text.to_owned())
    }

    fn ask(&mut self, id: Id, text: String) -> Task<Message> {
        self.sending = true;
        let asked = text.clone();
        let attached = self.attached.clone();
        let explain = self.explain;
        self.call(
            move |c| c.ask_in(&id, &asked, &attached, explain),
            move |done| Message::Asked(done, text.clone()),
        )
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let followed = match (&self.client, &self.open) {
            (Some(client), Some(id)) => Subscription::run_with(
                Followed {
                    client: client.clone(),
                    id: id.clone(),
                    generation: self.generation,
                },
                conversations::follow,
            )
            .map(Message::Event),
            _ => Subscription::none(),
        };
        let keys = event::listen_with(|event, _, _| match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                shortcut(&key, modifiers)
            }
            Event::Window(window::Event::CloseRequested) => {
                Some(Message::Window(WindowAction::Close))
            }
            _ => None,
        });
        // Frames only while something comes in.
        let now = clock();
        let opening = self
            .opened
            .is_some_and(|at| !sherlock_ui::motion::Appear::PAGE.entered(now.saturating_sub(at)));
        let frames = match opening || self.thread.moving(now) || self.theme.running() {
            true => window::frames().map(Message::Frame),
            false => Subscription::none(),
        };
        let appearance = match appearance_config::path() {
            Some(path) => {
                Subscription::run_with(path, crate::shell::appearance).map(Message::Theme)
            }
            None => Subscription::none(),
        };
        Subscription::batch([
            appearance,
            followed,
            frames,
            keys,
            Subscription::run(instance::asked).map(Message::Instance),
            Subscription::run(crate::dnd::drops).map(Message::Dropped),
            window::resize_events().map(|(_, size)| Message::Resized(size)),
            window::close_events().map(Message::WindowClosed),
        ])
    }
}

/// What `key` with `modifiers` does in the window, if anything (lot A-36): Ctrl + N, Ctrl + K
/// or F, Ctrl + L, Ctrl + Maj + C, « Échap »; Ctrl + B and Ctrl + Maj + P (lot SH-02).
pub fn shortcut(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> Option<Message> {
    use keyboard::key::Named;
    if *key == keyboard::Key::Named(Named::Escape) {
        return Some(Message::Key(Shortcut::Escape));
    }
    if !modifiers.command() {
        return None;
    }
    let keyboard::Key::Character(c) = key.as_ref() else {
        return None;
    };
    match (c.to_lowercase().as_str(), modifiers.shift()) {
        ("n", false) => Some(Message::New),
        ("b", false) => Some(Message::Sidebar),
        ("o", false) => Some(Message::Attach),
        ("p", true) => Some(Message::Panel),
        ("e", true) => Some(Message::ToggleExplain),
        ("k" | "f", false) => Some(Message::Key(Shortcut::Search)),
        ("l", false) => Some(Message::Key(Shortcut::Field)),
        ("c", true) => Some(Message::Key(Shortcut::CopyLast)),
        _ => None,
    }
}

/// Reads the list again.
fn app_list(app: &App) -> Task<Message> {
    app.call(|c| c.list(), Message::Listed)
}

impl App {
    /// Reads the journal's end off the interface thread.
    fn read_journal(&self) -> Task<Message> {
        let Some(path) = self.journal_path.clone() else {
            return Task::none();
        };
        Task::perform(
            async move { crate::journal::read(&path) },
            Message::JournalRead,
        )
    }

    /// The entries of the journal shown: all of them, or those of the conversation open (its
    /// session in the journal).
    pub fn journal_shown(&self) -> Vec<&crate::journal::Entry> {
        let Some(entries) = &self.journal else {
            return Vec::new();
        };
        let open = self.open.as_ref().map(Id::as_str);
        entries
            .iter()
            .filter(|e| self.journal_all || (open.is_some() && e.session.as_deref() == open))
            .collect()
    }

    /// The conversations the list shows: those found, or all of them; only the project's
    /// when one is chosen. Each with the line found, if any.
    pub fn shown(&self) -> Vec<(&Summary, Option<&str>)> {
        let all: Vec<(&Summary, Option<&str>)> = match &self.hits {
            Some(hits) => hits.iter().map(|(s, e)| (s, e.as_deref())).collect(),
            None => self.list.iter().map(|s| (s, None)).collect(),
        };
        match &self.project {
            Some(project) => all
                .into_iter()
                .filter(|(s, _)| s.project.as_ref() == Some(project))
                .collect(),
            None => all,
        }
    }

    /// Reads the list again, and the search with it.
    pub(crate) fn refresh(&mut self) -> Task<Message> {
        let search = match self.query.trim().is_empty() {
            true => Task::none(),
            false => self.update(Message::Search(self.query.clone())),
        };
        Task::batch([app_list(self), search])
    }
}

impl App {
    /// A row's action on its conversation (lot A-52): pinned at once; renamed or deleted in
    /// the header, the conversation opened first, as a click on it would.
    fn row(&mut self, id: &str, action: RowAction) -> Task<Message> {
        let Some(parsed) = Id::parse(id) else {
            return Task::none();
        };
        match action {
            RowAction::Pin => {
                let pinned = self
                    .list
                    .iter()
                    .chain(self.hits.iter().flatten().map(|(s, _)| s))
                    .find(|s| s.id == id)
                    .is_some_and(|s| s.pinned);
                self.call(move |c| c.pin(&parsed, !pinned), Message::Renamed)
            }
            RowAction::Rename => {
                let open = self.update(Message::Open(parsed));
                Task::batch([open, self.update(Message::Rename)])
            }
            RowAction::Delete => {
                let open = self.update(Message::Open(parsed));
                self.confirm_delete = true;
                open
            }
        }
    }

    /// What the actions of the row of conversation `id` say, when they show: under the
    /// pointer, or held open by a right click (lot A-52; their words are tooltips).
    pub fn row_actions(&self, id: &str) -> Vec<&'static str> {
        let shown = self.hovered.as_deref() == Some(id) || self.menu.as_deref() == Some(id);
        if !shown {
            return Vec::new();
        }
        crate::view::row_actions(self.is_pinned(id))
            .into_iter()
            .map(|(_, label, _)| label)
            .collect()
    }

    /// Whether conversation `id` is pinned, as the list or the search has it.
    pub fn is_pinned(&self, id: &str) -> bool {
        self.list
            .iter()
            .chain(self.hits.iter().flatten().map(|(s, _)| s))
            .find(|s| s.id == id)
            .is_some_and(|s| s.pinned)
    }
}

impl App {
    /// The model kept in Sherlock's settings file (lot A-53): only that line changes, the
    /// rest as Control Room wrote it. `sherlockd` reads it at the next request.
    fn write_model(&mut self, model: desktop_config::sherlock::Model) {
        let Some(path) = self.config_path.clone() else {
            return;
        };
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let (mut config, _) = desktop_config::sherlock::Config::parse_lenient(&text);
        config.model = model;
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, config.write_into(&text)));
        if let Err(error) = written {
            tracing::warn!(%error, "cannot write Sherlock's settings");
            self.notice = Some(t::NO_SETTINGS);
        }
    }
}
