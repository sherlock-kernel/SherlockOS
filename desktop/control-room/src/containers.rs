//! The « Conteneurs » page's view of Docker (lot D-26s): the engine and its version, the
//! containers (running or not) with their image and state, the room their images, containers,
//! volumes and build cache take; a container started or stopped. Docker is read through the
//! workspace's client of its API (`docker-engine`, shared with the Lab); every request runs in
//! a task, off the interface thread.

use iced::Task;

pub use docker_engine::{Action, Container, DOCS, Disk, Engine, Paths, State, disk, read};

#[derive(Debug, Clone)]
pub enum Msg {
    /// The page opens: Docker and the room it takes, read.
    Open,
    /// Read again: `READ_EVERY` of the energy page passed.
    Tick,
    Read(Box<Engine>),
    Disk(Option<Disk>),
    /// « Démarrer » or « Arrêter » of the container `id`; Docker did it, or refused.
    Toggle(String),
    Toggled(String, bool),
    /// « Démarrer » the service; systemd took it, or polkit refused.
    StartService,
    ServiceStarted(bool),
}

/// The page's state.
#[derive(Debug, Default)]
pub struct Containers {
    pub paths: Paths,
    /// Nothing read yet.
    pub read: Option<Engine>,
    pub disk: Option<Disk>,
    /// The container being started or stopped: its buttons wait.
    pub busy: Option<String>,
    /// The container Docker refused to start or stop last: its line says so.
    pub failed: Option<String>,
    /// systemd or polkit refused to start the service.
    pub start_refused: bool,
    /// The service was asked to start and has not answered yet.
    pub starting: bool,
}

impl Containers {
    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Open => {
                self.failed = None;
                self.start_refused = false;
                return Task::batch([self.read(), self.read_disk()]);
            }
            Msg::Tick => {
                // A change of ours on its way shows itself once done.
                if self.busy.is_none() {
                    return self.read();
                }
            }
            Msg::Read(engine) => {
                let running = matches!(*engine, Engine::Running { .. });
                let was = matches!(self.read, Some(Engine::Running { .. }));
                self.read = Some(*engine);
                // Docker just answered: the room it takes, now that it can be asked.
                if running && !was && self.disk.is_none() {
                    return self.read_disk();
                }
            }
            Msg::Disk(disk) => self.disk = disk,
            Msg::Toggle(id) => {
                let Some(Engine::Running { containers, .. }) = &self.read else {
                    return Task::none();
                };
                let Some(container) = containers.iter().find(|c| c.id == id) else {
                    return Task::none();
                };
                if self.busy.is_some() {
                    return Task::none();
                }
                let action = match container.state.running() {
                    true => Action::Stop,
                    false => Action::Start,
                };
                self.busy = Some(id.clone());
                self.failed = None;
                let socket = self.paths.socket.clone();
                return Task::perform(
                    async move {
                        let done = docker_engine::act(&socket, &id, action).is_ok();
                        (id, done)
                    },
                    |(id, done)| Msg::Toggled(id, done),
                );
            }
            Msg::Toggled(id, done) => {
                self.busy = None;
                if !done {
                    self.failed = Some(id);
                }
                return self.read();
            }
            Msg::StartService => {
                self.start_refused = false;
                self.starting = true;
                let systemctl = self.paths.systemctl.clone();
                return Task::perform(
                    async move { docker_engine::start_service(&systemctl) },
                    Msg::ServiceStarted,
                );
            }
            Msg::ServiceStarted(done) => {
                self.start_refused = !done;
                self.starting = false;
                return self.read();
            }
        }
        Task::none()
    }

    fn read(&self) -> Task<Msg> {
        let paths = self.paths.clone();
        Task::perform(async move { read(&paths) }, |engine| {
            Msg::Read(Box::new(engine))
        })
    }

    fn read_disk(&self) -> Task<Msg> {
        let socket = self.paths.socket.clone();
        Task::perform(async move { disk(&socket) }, Msg::Disk)
    }
}
