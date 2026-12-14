//! « Bacs à sable » (lot L-12, ADR 0010): a sandbox made from the form, frozen, thawed, given
//! the network or cut from it, thrown away once confirmed; its shell opened in the terminal.
//! Every request to Docker runs in a task, off the interface thread.

use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};

use docker_engine::State;
use docker_engine::sandbox::{self, BASES, Change};
use iced::Task;

use super::{App, Message};

/// The form of a new sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub name: String,
    pub base: &'static str,
    /// Docker is making it (and pulling its image, when missing).
    pub creating: bool,
    /// Why Docker did not make it.
    pub failed: Option<docker_engine::Failure>,
}

impl Form {
    /// The name already taken by a container, when it is.
    pub fn taken(&self, app: &App) -> bool {
        app.listed(true)
            .into_iter()
            .chain(app.listed(false))
            .flatten()
            .any(|c| c.name == self.name)
    }
}

impl App {
    pub(super) fn update_sandboxes(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::NewSandbox => {
                self.form.get_or_insert(Form {
                    name: String::new(),
                    base: BASES[0],
                    creating: false,
                    failed: None,
                });
            }
            Message::SandboxName(name) => {
                if let Some(form) = self.form.as_mut().filter(|f| !f.creating) {
                    form.name = name.chars().take(sandbox::MAX_NAME + 1).collect();
                }
            }
            Message::SandboxBase(base) => {
                if let Some(form) = self.form.as_mut().filter(|f| !f.creating) {
                    form.base = base;
                }
            }
            Message::CreateSandbox => {
                let Some(form) = self.form.clone() else {
                    return Task::none();
                };
                if form.creating || !sandbox::valid_name(&form.name) || form.taken(self) {
                    return Task::none();
                }
                self.form = Some(Form {
                    creating: true,
                    failed: None,
                    ..form.clone()
                });
                let socket = self.paths.socket.clone();
                return Task::perform(
                    async move { sandbox::create(&socket, &form.name, form.base) },
                    Message::Created,
                );
            }
            Message::CancelSandbox => self.form = self.form.take().filter(|f| f.creating),
            Message::Created(made) => {
                match (made, self.form.as_mut()) {
                    (Ok(_), _) => self.form = None,
                    (Err(failure), Some(form)) => {
                        form.creating = false;
                        form.failed = Some(failure);
                    }
                    (Err(_), None) => {}
                }
                return self.read();
            }
            Message::AskThrowAway(id) if self.busy.is_none() => self.confirm = Some(id),
            Message::CancelThrowAway => self.confirm = None,
            Message::Change(id, change) => return self.change(id, change),
            Message::Changed(id, done) => {
                self.busy = None;
                self.confirm = None;
                if let Err(failure) = done {
                    self.failed = Some((id, failure));
                }
                return self.read();
            }
            Message::Shell(id) => self.shell(&id),
            _ => {}
        }
        Task::none()
    }

    /// Sends `change` to Docker when it fits the sandbox's state, nothing else is under way,
    /// and, to throw it away, once confirmed.
    fn change(&mut self, id: String, change: Change) -> Task<Message> {
        let Some(found) = self.sandbox(&id) else {
            return Task::none();
        };
        let fits = match change {
            Change::Freeze => found.state == State::Running,
            Change::Thaw => found.state == State::Paused,
            Change::OpenNetwork => !found.networked,
            Change::CutNetwork => found.networked,
            Change::ThrowAway => self.confirm.as_deref() == Some(id.as_str()),
        };
        if self.busy.is_some() || !fits {
            return Task::none();
        }
        self.busy = Some(id.clone());
        self.failed = None;
        let socket = self.paths.socket.clone();
        Task::perform(
            async move {
                let done = sandbox::change(&socket, &id, change);
                (id, done)
            },
            |(id, done)| Message::Changed(id, done),
        )
    }

    /// The sandbox `id` of the last list.
    fn sandbox(&self, id: &str) -> Option<&docker_engine::Container> {
        self.listed(true)?.into_iter().find(|c| c.id == id)
    }

    /// Opens `sherlockos-terminal --sandbox <name> -e docker exec -it <id> sh`, its tab named
    /// after the sandbox (`docs/terminal.md`), in a process group of its own, reaped on a
    /// thread. Only a running sandbox, with Docker's own id: nothing typed reaches the command.
    fn shell(&mut self, id: &str) {
        let Some(found) = self.sandbox(id).filter(|c| c.state == State::Running) else {
            return;
        };
        let name = found.name.clone();
        let mut command = Command::new(&self.terminal);
        command
            .args(["--sandbox", &name, "-e", "docker", "exec", "-it", id, "sh"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        sherlock_ui::gpu::for_child(&mut command);
        self.shell_failed = match command.process_group(0).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
                None
            }
            Err(error) => {
                tracing::warn!(%error, "the terminal did not start");
                Some(id.to_owned())
            }
        };
    }
}
