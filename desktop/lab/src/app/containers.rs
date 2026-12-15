//! « Conteneurs » (lot L-11): a container started, stopped or restarted, and its logs read,
//! followed and closed. Every request runs in a task, off the interface thread.

use docker_engine::{Action, Engine};
use iced::Task;
use iced::widget::{operation, scrollable};
use sherlock_ui::lab::LOG_TAIL;

use super::{App, Message};

/// The id of the logs' scroll area: followed, it is kept at its end.
pub const LOGS: &str = "logs";

/// The logs of a container, open in place of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logs {
    pub id: String,
    pub name: String,
    /// Its last lines, or why Docker gave none; `None` until the first read.
    pub lines: Option<Result<Vec<String>, docker_engine::Failure>>,
    /// Read again with each tick, the end kept in sight.
    pub follow: bool,
    /// A read under way.
    pub reading: bool,
}

impl App {
    pub(super) fn update_containers(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Act(id, action) => {
                let Some(container) = self.container(&id) else {
                    return Task::none();
                };
                let fits = match action {
                    Action::Start => !container.state.running(),
                    Action::Stop | Action::Restart => container.state.running(),
                };
                if self.busy.is_some() || !fits {
                    return Task::none();
                }
                self.busy = Some(id.clone());
                self.failed = None;
                self.failure_details = false;
                let socket = self.paths.socket.clone();
                Task::perform(
                    async move {
                        let done = docker_engine::act(&socket, &id, action);
                        (id, done)
                    },
                    |(id, done)| Message::Acted(id, done),
                )
            }
            Message::Acted(id, done) => {
                self.busy = None;
                if let Err(failure) = done {
                    self.failed = Some((id, failure));
                    self.failure_details = false;
                }
                self.read()
            }
            Message::FailureDetails => {
                self.failure_details = !self.failure_details;
                Task::none()
            }
            Message::Logs(id) => {
                let Some(container) = self.container(&id) else {
                    return Task::none();
                };
                self.logs = Some(Logs {
                    id,
                    name: container.name.clone(),
                    lines: None,
                    follow: container.state.running(),
                    reading: false,
                });
                self.read_logs()
            }
            Message::LogsRead(id, lines) => {
                let Some(logs) = self.logs.as_mut().filter(|l| l.id == id) else {
                    return Task::none();
                };
                logs.reading = false;
                logs.lines = Some(lines);
                match logs.follow {
                    true => operation::snap_to(LOGS, scrollable::RelativeOffset::END),
                    false => Task::none(),
                }
            }
            Message::Follow(on) => {
                let Some(logs) = self.logs.as_mut() else {
                    return Task::none();
                };
                logs.follow = on;
                match on {
                    true => self.read_logs(),
                    false => Task::none(),
                }
            }
            Message::CloseLogs => {
                self.logs = None;
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// The container `id` of the last list.
    fn container(&self, id: &str) -> Option<&docker_engine::Container> {
        match &self.engine {
            Some(Engine::Running { containers, .. }) => containers.iter().find(|c| c.id == id),
            _ => None,
        }
    }

    /// The logs open read again, when followed: on each tick.
    pub(super) fn follow_logs(&mut self) -> Task<Message> {
        match &self.logs {
            Some(logs) if logs.follow => self.read_logs(),
            _ => Task::none(),
        }
    }

    /// The last `LOG_TAIL` lines of the logs open, unless a read is under way.
    fn read_logs(&mut self) -> Task<Message> {
        let Some(logs) = self.logs.as_mut().filter(|l| !l.reading) else {
            return Task::none();
        };
        logs.reading = true;
        let id = logs.id.clone();
        let socket = self.paths.socket.clone();
        Task::perform(
            async move {
                let lines = docker_engine::logs(&socket, &id, LOG_TAIL);
                (id, lines)
            },
            |(id, lines)| Message::LogsRead(id, lines),
        )
    }
}
