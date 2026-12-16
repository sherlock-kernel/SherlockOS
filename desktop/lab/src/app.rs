//! The Lab's state: the section open, what Docker answered last, and the sandboxes of
//! `sandbox-engine`. Every request to Docker or to the engine runs in a task, off the
//! interface thread, and is read again every `shell::READ_EVERY` while the window is open.

use std::time::Instant;

use docker_engine::{Action, Container, Engine, Failure, Paths};
use iced::{Event, Subscription, Task, event, keyboard, window};
use sherlock_ui::color::{Theme, ThemeFade};
use sherlock_ui::lab::text as t;

mod containers;
pub(crate) mod docker;
#[cfg(test)]
mod keyboard_tests;
mod pages;
pub(crate) mod sandboxes;
mod templates;
#[cfg(test)]
mod tests;
mod tools;

pub use containers::{LOGS, Logs};
pub use docker::{Dock, Docker, Said, Shelf};
pub use sandboxes::{
    Act, Bac, Files, Form, Gib, Mib, NetworkChoice, Page, Sandboxes, Tab, Transfer,
};
pub use templates::{Opener, ProjectForm, Projects};
pub use tools::{Run, Tools};

/// A section of the Lab, in the order of its column. Only those that do something are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Sandboxes,
    Containers,
    Templates,
    Tools,
}

impl Section {
    pub const ALL: [Self; 4] = [
        Self::Sandboxes,
        Self::Containers,
        Self::Templates,
        Self::Tools,
    ];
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
    Open(Section),
    /// Docker read, and the tick that reads it again.
    Read(Box<Engine>),
    Tick,
    /// « Actualiser »: Docker read now.
    Refresh,
    /// « Démarrer », « Arrêter » or « Redémarrer » of a container, and Docker's answer.
    Act(String, Action),
    Acted(String, Result<(), Failure>),
    /// « Détails » under a refusal of Docker: its own words, shown or hidden (lot UX-08).
    FailureDetails,
    /// « Journal » of a container: its logs opened, read, followed, closed.
    Logs(String),
    LogsRead(String, Result<Vec<String>, Failure>),
    Follow(bool),
    CloseLogs,
    /// A container's « Terminal » (`docker exec` in Inquiry), « Détails » opened or closed and
    /// read, « Supprimer » asked then confirmed through `Act` (lot L-27).
    ContainerShell(String),
    Details(String),
    /// A value copied to the clipboard: a container's identifier (lot UX-33b). Its button
    /// says « Copié » itself.
    Copy(String),
    DetailsRead(String, Result<docker_engine::inspect::Inspect, Failure>),
    AskRemoveContainer(String),
    CancelRemoveContainer,
    /// « Images », « Volumes », « Réseaux » beside the containers, their usage and the
    /// Compose projects (`app/docker.rs`).
    Docker(Dock),
    /// « Bacs à sable »: the engine read, the form of a new one, a sandbox's actions and
    /// timeline (`app/sandboxes.rs`).
    Sandbox(Bac),
    /// « Modèles de projet »: « Créer » with the template's defaults, or its form first (name,
    /// parent folder from the portal's chooser), the project written; opened, or closed.
    Template(&'static str),
    Customize(&'static str),
    ProjectName(String),
    ChooseParent,
    ParentChosen(Result<Option<std::path::PathBuf>, String>),
    CreateProject,
    CancelProject,
    ProjectMade(
        &'static str,
        Result<crate::templates::Made, crate::templates::Failure>,
    ),
    OpenProject(Opener),
    CloseMade,
    /// « Outils »: the project chosen and read; a version pinned (its form, « Fixer »); the
    /// missing one installed, its output, « Annuler », « Fermer ».
    ChooseProject,
    ProjectChosen(Result<Option<std::path::PathBuf>, String>),
    ToolsRead(Box<crate::tools::Report>),
    EditPin(crate::tools::Tool),
    PinVersion(String),
    SetPin,
    CancelPin,
    Install(crate::tools::Tool),
    Installing(crate::tools::install::Event),
    CancelInstall,
    CloseInstall,
    /// « Démarrer Docker »: systemd took the start, or polkit refused it.
    StartDocker,
    DockerStarted(bool),
    Theme(Theme),
    Frame(Instant),
    Window(WindowAction),
    WindowClosed(window::Id),
    /// Tab and Shift + Tab: the focus moves, and what takes it is scrolled into view.
    Focus(sherlock_ui::focus::Direction),
    /// Escape: what is open in the section closes, as its « Annuler », « Fermer » or
    /// « Retour » would (`App::back`).
    Back,
    /// A shortcut held with Ctrl (lot L-38), done as its button would if it is shown.
    Shortcut(Shortcut),
}

/// What Ctrl and a key do (lot L-38), each also a button whose tooltip says the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// Ctrl + N: « Nouveau bac à sable », from any section.
    NewSandbox,
    /// Ctrl + T on a sandbox's page: its « Terminal ».
    Terminal,
    /// Ctrl + Page Down or Ctrl + Tab, Ctrl + Page Up or Ctrl + Shift + Tab: the tab of a
    /// sandbox's page after or before the one shown.
    Tab(sherlock_ui::focus::Direction),
}

/// The keys of the window (lot UX-09; until then the Lab took the pointer only): Tab and
/// Shift + Tab move the focus, Escape closes what is open. A letter typed is the field's,
/// unless held with Ctrl (lot L-38): Ctrl + 1 to 4 open the sections (the keys of the row of
/// digits, whatever the layout writes on them), Ctrl + N, Ctrl + T and Ctrl + Page Down or Up
/// are `Shortcut`s; F5 and Ctrl + R read everything again, as « Actualiser ».
pub fn key(event: keyboard::Event) -> Option<Message> {
    use keyboard::key::{Code, Named, Physical};
    use keyboard::{Event::KeyPressed, Key};
    use sherlock_ui::focus::Direction;
    let KeyPressed {
        key,
        modifiers,
        physical_key,
        ..
    } = &event
    else {
        return None;
    };
    let ctrl = modifiers.command();
    let way = if modifiers.shift() {
        Direction::Previous
    } else {
        Direction::Next
    };
    let section = |index: usize| Some(Message::Open(Section::ALL[index]));
    match (key, physical_key) {
        (Key::Named(Named::Escape), _) => Some(Message::Back),
        (Key::Named(Named::F5), _) => Some(Message::Refresh),
        (Key::Named(Named::Tab), _) if ctrl => Some(Message::Shortcut(Shortcut::Tab(way))),
        (Key::Named(Named::PageDown), _) if ctrl => {
            Some(Message::Shortcut(Shortcut::Tab(Direction::Next)))
        }
        (Key::Named(Named::PageUp), _) if ctrl => {
            Some(Message::Shortcut(Shortcut::Tab(Direction::Previous)))
        }
        (_, Physical::Code(Code::Digit1)) if ctrl => section(0),
        (_, Physical::Code(Code::Digit2)) if ctrl => section(1),
        (_, Physical::Code(Code::Digit3)) if ctrl => section(2),
        (_, Physical::Code(Code::Digit4)) if ctrl => section(3),
        (Key::Character(letter), _) if ctrl => match letter.to_lowercase().as_str() {
            "n" => Some(Message::Shortcut(Shortcut::NewSandbox)),
            "t" => Some(Message::Shortcut(Shortcut::Terminal)),
            "r" => Some(Message::Refresh),
            _ => None,
        },
        _ => sherlock_ui::focus::tab(event).map(Message::Focus),
    }
}

/// The application.
pub struct App {
    pub section: Section,
    pub paths: Paths,
    /// What Docker answered last: `None` until it did.
    pub engine: Option<Engine>,
    /// The service was asked to start and has not answered yet; polkit or systemd refused it.
    pub starting: bool,
    pub start_refused: bool,
    /// The account, named in what to do when Docker is closed to it.
    pub user: String,
    /// When Docker was read last, in seconds since 1970: the containers' uptimes count from it.
    pub now: i64,
    /// The container Docker is acting on: its buttons wait.
    pub busy: Option<String>,
    /// The container Docker did not act on last, and why: its row says so.
    pub failed: Option<(String, Failure)>,
    /// Docker's own words are unfolded under that row (« Détails », lot UX-08).
    pub failure_details: bool,
    /// The logs open in place of the list.
    pub logs: Option<Logs>,
    /// The container whose details are open under its row, and them once read (lot L-27);
    /// the one whose removal waits for its confirmation; the one whose terminal did not open.
    pub details: Option<(
        String,
        Option<Result<docker_engine::inspect::Inspect, Failure>>,
    )>,
    pub remove_ask: Option<String>,
    pub container_shell_failed: Option<String>,
    /// Docker's images, volumes and networks, the containers' usage, the Compose projects.
    pub docker: Docker,
    /// The sandboxes' section, on `sandbox-engine`.
    pub sandboxes: Sandboxes,
    /// The terminal that opens a sandbox's shell, and a project made.
    pub terminal: std::ffi::OsString,
    /// The templates' section: its form, the project made.
    pub projects: Projects,
    /// The tools' section: the project shown, its pins, the install.
    pub tools: Tools,
    /// A read under way: the tick waits for it.
    reading: bool,
    theme: ThemeFade,
    /// When the page shown took the place of another, and the instant of the last frame: it
    /// arrives (`app/pages.rs`, lot UX-11). `None` once it is in place.
    page_arrived: Option<Instant>,
    page_now: Instant,
    /// The window opened on Wayland.
    main: Option<window::Id>,
}

impl App {
    /// The Lab on the Docker of `paths`, read at once.
    pub fn new(paths: Paths) -> (Self, Task<Message>) {
        let mut app = Self {
            section: Section::Containers,
            paths,
            engine: None,
            starting: false,
            start_refused: false,
            user: std::env::var("USER")
                .ok()
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| "$USER".to_owned()),
            now: 0,
            busy: None,
            failed: None,
            failure_details: false,
            logs: None,
            details: None,
            remove_ask: None,
            container_shell_failed: None,
            docker: Docker::new(),
            sandboxes: Sandboxes::new(sandbox_engine::Engine::system()),
            terminal: "sherlockos-terminal".into(),
            projects: Projects::new(),
            tools: Tools::new(),
            reading: false,
            theme: ThemeFade::default(),
            page_arrived: None,
            page_now: Instant::now(),
            main: None,
        };
        let read = Task::batch([app.read(), app.sandboxes.read()]);
        (app, read)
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

    /// The containers Docker listed, when it runs; the sandboxes of the Docker of lot L-12
    /// among them, until they are removed.
    pub fn listed(&self) -> Option<Vec<&Container>> {
        match &self.engine {
            Some(Engine::Running { containers, .. }) => Some(containers.iter().collect()),
            _ => None,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let page = self.page_key();
        let task = self.update_one(message);
        self.page_changed(page);
        task
    }

    fn update_one(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Open(section) => {
                self.section = section;
                if section == Section::Tools {
                    return self.open_tools();
                }
            }
            Message::Read(engine) => {
                self.reading = false;
                self.now = appearance_config::epoch_now();
                self.engine = Some(*engine);
                return self.read_stats();
            }
            Message::Copy(text) => return iced::clipboard::write(text),
            Message::Tick => {
                let logs = self.follow_logs();
                // A change of ours on its way shows itself once done.
                let sandboxes = match self.sandboxes.busy {
                    None => self.sandboxes.read(),
                    Some(_) => Task::none(),
                };
                if self.reading || self.busy.is_some() {
                    return Task::batch([logs, sandboxes]);
                }
                return Task::batch([self.read(), logs, sandboxes]);
            }
            Message::Refresh if !self.reading => {
                let resources = match self.docker.shelf {
                    Shelf::Containers => Task::none(),
                    _ => self.read_resources(),
                };
                return Task::batch([self.read(), self.sandboxes.read(), resources]);
            }
            Message::Docker(message) => return self.update_docker(message),
            Message::Act(..)
            | Message::Acted(..)
            | Message::FailureDetails
            | Message::Logs(_)
            | Message::LogsRead(..)
            | Message::Follow(_)
            | Message::CloseLogs
            | Message::ContainerShell(_)
            | Message::Details(_)
            | Message::DetailsRead(..)
            | Message::AskRemoveContainer(_)
            | Message::CancelRemoveContainer => return self.update_containers(message),
            Message::Sandbox(message) => return self.update_sandboxes(message),
            Message::Template(_)
            | Message::Customize(_)
            | Message::ProjectName(_)
            | Message::ChooseParent
            | Message::ParentChosen(_)
            | Message::CreateProject
            | Message::CancelProject
            | Message::ProjectMade(..)
            | Message::OpenProject(_)
            | Message::CloseMade => return self.update_templates(message),
            Message::ChooseProject
            | Message::ProjectChosen(_)
            | Message::ToolsRead(_)
            | Message::EditPin(_)
            | Message::PinVersion(_)
            | Message::SetPin
            | Message::CancelPin
            | Message::Install(_)
            | Message::Installing(_)
            | Message::CancelInstall
            | Message::CloseInstall => return self.update_tools(message),
            Message::StartDocker => {
                if self.starting {
                    return Task::none();
                }
                self.starting = true;
                self.start_refused = false;
                let systemctl = self.paths.systemctl.clone();
                return Task::perform(
                    async move { docker_engine::start_service(&systemctl) },
                    Message::DockerStarted,
                );
            }
            Message::DockerStarted(done) => {
                self.starting = false;
                self.start_refused = !done;
                return self.read();
            }
            Message::Focus(direction) => return sherlock_ui::focus::advance_seen(direction),
            Message::Shortcut(shortcut) => {
                if let Some(message) = self.shortcut(shortcut) {
                    return self.update(message);
                }
            }
            Message::Back => {
                if let Some(close) = self.back() {
                    return self.update(close);
                }
            }
            Message::Theme(theme) => self.theme.set(theme, Instant::now()),
            Message::Frame(now) => {
                self.theme.tick(now);
                self.page_tick(now);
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

    /// What a shortcut stands for (lot L-38): the button it doubles, when that button is shown
    /// and can be pressed; nothing otherwise. Ctrl + N first opens « Bacs à sable » and closes
    /// a sandbox's page, as the list shows « Nouveau bac à sable ».
    pub fn shortcut(&mut self, shortcut: Shortcut) -> Option<Message> {
        let s = &self.sandboxes;
        match shortcut {
            Shortcut::NewSandbox => {
                if !(s.ready() && s.form.is_none() && s.listed().is_some()) {
                    return None;
                }
                self.section = Section::Sandboxes;
                if self.sandboxes.page.is_some() {
                    let _ = self.update(Message::Sandbox(Bac::Close));
                }
                Some(Message::Sandbox(Bac::New))
            }
            _ if self.section != Section::Sandboxes => None,
            Shortcut::Terminal => {
                let page = s.page.as_ref()?;
                let free = s.busy.is_none() && s.get(&page.name).is_some();
                free.then(|| Message::Sandbox(Bac::Shell(page.name.clone())))
            }
            Shortcut::Tab(direction) => {
                let page = s.page.as_ref()?;
                let count = Tab::ALL.len();
                let at = Tab::ALL.iter().position(|&tab| tab == page.tab)?;
                let to = match direction {
                    sherlock_ui::focus::Direction::Next => (at + 1) % count,
                    sherlock_ui::focus::Direction::Previous => (at + count - 1) % count,
                };
                Some(Message::Sandbox(Bac::Tab(Tab::ALL[to])))
            }
        }
    }

    /// What Escape stands for: the button that closes the innermost thing open in the section
    /// shown, one thing at a time. A confirmation first, then a sandbox's page, then the form.
    /// Nothing while nothing is open, and never the « Annuler » of an install that runs: a
    /// key pressed by habit does not throw away ten minutes of download.
    pub fn back(&self) -> Option<Message> {
        match self.section {
            Section::Containers => {
                if self.remove_ask.is_some() {
                    return Some(Message::CancelRemoveContainer);
                }
                if let Some((id, _)) = &self.details {
                    return Some(Message::Details(id.clone()));
                }
                self.logs.as_ref().map(|_| Message::CloseLogs)
            }
            Section::Sandboxes => {
                let s = &self.sandboxes;
                if s.confirm.is_some() {
                    return Some(Message::Sandbox(Bac::CancelRemove));
                }
                // The name of a model asked (lot L-30) before its page.
                if s.page.as_ref().is_some_and(|p| p.model_name.is_some()) {
                    return Some(Message::Sandbox(Bac::CancelModel));
                }
                // A sandbox's page closes back to the list; the form is the list's.
                if s.page.is_some() {
                    return Some(Message::Sandbox(Bac::Close));
                }
                s.form.as_ref().map(|_| Message::Sandbox(Bac::Cancel))
            }
            Section::Templates => {
                let p = &self.projects;
                if p.form.is_some() {
                    return Some(Message::CancelProject);
                }
                p.made.as_ref().map(|_| Message::CloseMade)
            }
            Section::Tools => {
                let t = &self.tools;
                if t.editing.is_some() {
                    return Some(Message::CancelPin);
                }
                let ended = t.run.is_some() && !t.running();
                ended.then_some(Message::CloseInstall)
            }
        }
    }

    /// Reads Docker off the interface thread, and when its running containers started.
    pub(crate) fn read(&mut self) -> Task<Message> {
        self.reading = true;
        let paths = self.paths.clone();
        Task::perform(
            async move {
                let mut engine = docker_engine::read(&paths);
                if let Engine::Running { containers, .. } = &mut engine {
                    docker_engine::started(&paths.socket, containers);
                }
                engine
            },
            |engine| Message::Read(Box::new(engine)),
        )
    }

    /// Whether files dropped on the window go somewhere now (lot L-33): the shell tells the
    /// clipboard's thread after each update, which accepts a drag from Evidence only then.
    pub fn takes_files(&self) -> bool {
        self.section == Section::Sandboxes && self.sandboxes.takes_files()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let appearance = match appearance_config::path() {
            Some(path) => {
                Subscription::run_with(path, crate::shell::appearance).map(Message::Theme)
            }
            None => Subscription::none(),
        };
        let frames = match self.theme.running() || self.page_arriving() {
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
        Subscription::batch([
            appearance,
            frames,
            close,
            Subscription::run_with((), crate::shell::ticks).map(|()| Message::Tick),
            window::close_events().map(Message::WindowClosed),
            Subscription::run(sherlock_ui::text_clipboard::dropped_files)
                .map(|files| Message::Sandbox(sandboxes::Bac::Dropped(files))),
            self.tools.subscription(),
        ])
    }
}
