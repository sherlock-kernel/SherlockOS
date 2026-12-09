//! The Lab's state: the section open and what Docker answered last. Every request to Docker
//! runs in a task, off the interface thread, and is read again every `shell::READ_EVERY` while
//! the window is open.

use std::time::Instant;

use docker_engine::sandbox::Change;
use docker_engine::{Action, Container, Engine, Failure, Paths};
use iced::{Event, Subscription, Task, event, window};
use sherlock_ui::color::{Theme, ThemeFade};
use sherlock_ui::lab::text as t;

mod containers;
mod sandboxes;
mod templates;
#[cfg(test)]
mod tests;
mod tools;

pub use containers::{LOGS, Logs};
pub use sandboxes::Form;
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
    /// « Journal » of a container: its logs opened, read, followed, closed.
    Logs(String),
    LogsRead(String, Result<Vec<String>, Failure>),
    Follow(bool),
    CloseLogs,
    /// « Nouveau bac à sable »: the form, its name and image, « Créer » and Docker's answer.
    NewSandbox,
    SandboxName(String),
    SandboxBase(&'static str),
    CreateSandbox,
    CancelSandbox,
    Created(Result<String, Failure>),
    /// A sandbox frozen, thawed, given or cut from the network, thrown away once confirmed
    /// (« Jeter », then its confirmation), and Docker's answer.
    Change(String, Change),
    AskThrowAway(String),
    CancelThrowAway,
    Changed(String, Result<(), Failure>),
    /// « Terminal »: a shell in the sandbox, in the terminal's window.
    Shell(String),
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
    /// The logs open in place of the list.
    pub logs: Option<Logs>,
    /// The form of a new sandbox, while open.
    pub form: Option<Form>,
    /// The sandbox whose « Jeter » waits for its confirmation; the one whose terminal did not
    /// open.
    pub confirm: Option<String>,
    pub shell_failed: Option<String>,
    /// The terminal that opens a sandbox's shell, and a project made.
    pub terminal: std::ffi::OsString,
    /// The templates' section: its form, the project made.
    pub projects: Projects,
    /// The tools' section: the project shown, its pins, the install.
    pub tools: Tools,
    /// A read under way: the tick waits for it.
    reading: bool,
    theme: ThemeFade,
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
            logs: None,
            form: None,
            confirm: None,
            shell_failed: None,
            terminal: "sherlockos-terminal".into(),
            projects: Projects::new(),
            tools: Tools::new(),
            reading: false,
            theme: ThemeFade::default(),
            main: None,
        };
        let read = app.read();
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

    /// The containers Docker listed, when it runs: the sandboxes, or the others.
    pub fn listed(&self, sandboxes: bool) -> Option<Vec<&Container>> {
        match &self.engine {
            Some(Engine::Running { containers, .. }) => Some(
                containers
                    .iter()
                    .filter(|c| c.sandbox == sandboxes)
                    .collect(),
            ),
            _ => None,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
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
            }
            Message::Tick => {
                let logs = self.follow_logs();
                // A change of ours on its way shows itself once done.
                if self.reading || self.busy.is_some() {
                    return logs;
                }
                return Task::batch([self.read(), logs]);
            }
            Message::Refresh if !self.reading => return self.read(),
            Message::Act(..)
            | Message::Acted(..)
            | Message::Logs(_)
            | Message::LogsRead(..)
            | Message::Follow(_)
            | Message::CloseLogs => return self.update_containers(message),
            Message::NewSandbox
            | Message::SandboxName(_)
            | Message::SandboxBase(_)
            | Message::CreateSandbox
            | Message::CancelSandbox
            | Message::Created(_)
            | Message::Change(..)
            | Message::AskThrowAway(_)
            | Message::CancelThrowAway
            | Message::Changed(..)
            | Message::Shell(_) => return self.update_sandboxes(message),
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
            Subscription::run_with((), crate::shell::ticks).map(|()| Message::Tick),
            window::close_events().map(Message::WindowClosed),
            self.tools.subscription(),
        ])
    }
}
