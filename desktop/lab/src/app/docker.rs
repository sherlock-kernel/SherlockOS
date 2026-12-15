//! What Docker keeps besides the containers (lot L-20): « Images », « Volumes » and « Réseaux »
//! beside « Conteneurs », each removed or the unused ones pruned after a confirmation, an
//! image pulled; the running containers' processor and memory; the Compose projects started
//! and stopped again with `docker compose up -d` and `down`. Every request runs in a task.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use docker_engine::resources::{self, Removal, Resources, Stats};
use docker_engine::{Compose, Engine, Failure};
use iced::Task;

use super::{App, Message};

/// The shelf open in « Conteneurs ».
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shelf {
    #[default]
    Containers,
    Images,
    Volumes,
    Networks,
}

impl Shelf {
    pub const ALL: [Self; 4] = [
        Self::Containers,
        Self::Images,
        Self::Volumes,
        Self::Networks,
    ];
}

/// A message of Docker's shelves.
#[derive(Debug, Clone)]
pub enum Dock {
    Shelf(Shelf),
    /// Images, volumes and networks read, with the images' layers' room.
    Read(Option<Box<(Resources, u64)>>),
    /// The running containers' counters.
    Stats(Vec<(String, Stats)>),
    PullName(String),
    Pull,
    Pulled(String, Result<(), Failure>),
    /// « Supprimer » or a prune, asked then confirmed or not; Docker's answer.
    Ask(Removal),
    Cancel,
    Confirm,
    Removed(Removal, Result<u64, Failure>),
    /// A Compose project started (`true`) or stopped, and what Compose said.
    Compose(String, bool),
    Composed(String, Result<(), String>),
}

/// What was done last, said under the shelf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Pulled(String),
    Freed(u64),
    Removed,
    Failed(Failure),
    PullInvalid,
}

/// A container's processor, once read twice, and its memory and bound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    pub last: Stats,
    pub cpu: Option<f32>,
}

/// The state of the shelves.
#[derive(Debug, Default)]
pub struct Docker {
    pub shelf: Shelf,
    /// What `/system/df` and `/networks` gave last, and the images' layers' room.
    pub resources: Option<(Resources, u64)>,
    pub reading: bool,
    /// Running containers' usage, by id.
    pub usage: HashMap<String, Usage>,
    stats_reading: bool,
    pub pull: String,
    /// The image being pulled.
    pub pulling: Option<String>,
    /// The removal asked, waiting for its confirmation; then under way.
    pub confirm: Option<Removal>,
    pub removing: Option<Removal>,
    pub said: Option<Said>,
    /// Every Compose project seen since the Lab opened: one stopped with `down` has no
    /// container left but can be started again.
    pub projects: BTreeMap<String, Compose>,
    /// The project Compose works on, and what it refused last.
    pub composing: Option<String>,
    pub compose_failed: Option<(String, String)>,
    /// The `docker` program: Compose is its plugin.
    pub docker: PathBuf,
}

impl Docker {
    pub fn new() -> Self {
        Self {
            docker: PathBuf::from("docker"),
            ..Self::default()
        }
    }
}

/// A Compose project as the list shows it: its name, folder and files, and how many of its
/// containers run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project<'a> {
    pub name: &'a str,
    pub compose: &'a Compose,
    pub running: usize,
    pub total: usize,
}

impl App {
    pub(super) fn update_docker(&mut self, message: Dock) -> Task<Message> {
        // A new answer of Docker: its own words are folded again (lot UX-08).
        if matches!(message, Dock::Removed(..) | Dock::Composed(..)) {
            self.failure_details = false;
        }
        let d = &mut self.docker;
        match message {
            Dock::Shelf(shelf) => {
                d.shelf = shelf;
                d.confirm = None;
                d.said = None;
                if shelf != Shelf::Containers {
                    return self.read_resources();
                }
            }
            Dock::Read(found) => {
                d.reading = false;
                d.resources = found.map(|b| *b);
            }
            Dock::Stats(read) => {
                d.stats_reading = false;
                let mut usage = HashMap::new();
                for (id, stats) in read {
                    let cpu = d.usage.get(&id).and_then(|u| stats.cpu_since(&u.last));
                    usage.insert(id, Usage { last: stats, cpu });
                }
                d.usage = usage;
            }
            Dock::PullName(name) => {
                d.pull = name;
                if d.said == Some(Said::PullInvalid) {
                    d.said = None;
                }
            }
            Dock::Pull => {
                let reference = d.pull.trim().to_owned();
                if d.pulling.is_some() || reference.is_empty() {
                    return Task::none();
                }
                if !resources::valid_reference(&reference) {
                    d.said = Some(Said::PullInvalid);
                    return Task::none();
                }
                d.pulling = Some(reference.clone());
                d.said = None;
                let socket = self.paths.socket.clone();
                return Task::perform(
                    async move {
                        let done = resources::pull(&socket, &reference);
                        (reference, done)
                    },
                    |(reference, done)| Message::Docker(Dock::Pulled(reference, done)),
                );
            }
            Dock::Pulled(reference, done) => {
                d.pulling = None;
                d.said = Some(match done {
                    Ok(()) => {
                        d.pull.clear();
                        Said::Pulled(reference)
                    }
                    Err(failure) => Said::Failed(failure),
                });
                return self.read_resources();
            }
            Dock::Ask(removal) => {
                if d.removing.is_none() && removable(d.resources.as_ref(), &removal) {
                    d.confirm = Some(removal);
                    d.said = None;
                }
            }
            Dock::Cancel => d.confirm = None,
            Dock::Confirm => {
                let Some(removal) = d.confirm.take().filter(|_| d.removing.is_none()) else {
                    return Task::none();
                };
                d.removing = Some(removal.clone());
                let socket = self.paths.socket.clone();
                return Task::perform(
                    async move {
                        let done = resources::remove(&socket, &removal);
                        (removal, done)
                    },
                    |(removal, done)| Message::Docker(Dock::Removed(removal, done)),
                );
            }
            Dock::Removed(removal, done) => {
                d.removing = None;
                let prune = !matches!(
                    removal,
                    Removal::Image(_) | Removal::Volume(_) | Removal::Network(_)
                );
                d.said = Some(match done {
                    Ok(freed) if prune => Said::Freed(freed),
                    Ok(_) => Said::Removed,
                    Err(failure) => Said::Failed(failure),
                });
                return self.read_resources();
            }
            Dock::Compose(name, up) => {
                let Some(compose) = d.projects.get(&name).cloned() else {
                    return Task::none();
                };
                if d.composing.is_some() {
                    return Task::none();
                }
                d.composing = Some(name.clone());
                d.compose_failed = None;
                let docker = d.docker.clone();
                return Task::perform(
                    async move {
                        let done = compose_run(&docker, &name, &compose, up);
                        (name, done)
                    },
                    |(name, done)| Message::Docker(Dock::Composed(name, done)),
                );
            }
            Dock::Composed(name, done) => {
                d.composing = None;
                if let Err(message) = done {
                    d.compose_failed = Some((name, message));
                }
                return self.read();
            }
        }
        Task::none()
    }

    /// Images, volumes and networks read again, unless a read is under way.
    pub(super) fn read_resources(&mut self) -> Task<Message> {
        if self.docker.reading || !matches!(self.engine, Some(Engine::Running { .. })) {
            return Task::none();
        }
        self.docker.reading = true;
        let socket = self.paths.socket.clone();
        Task::perform(async move { resources::read(&socket) }, |found| {
            Message::Docker(Dock::Read(found.map(Box::new)))
        })
    }

    /// With each tick, while the containers are shown: the running ones' counters, read side
    /// by side; and the Compose projects of the last list remembered.
    pub(super) fn read_stats(&mut self) -> Task<Message> {
        let Some(Engine::Running { containers, .. }) = &self.engine else {
            return Task::none();
        };
        for c in containers {
            if let (Some(name), Some(compose)) = (&c.project, &c.compose) {
                self.docker.projects.insert(name.clone(), compose.clone());
            }
        }
        let shown = self.section == super::Section::Containers
            && self.docker.shelf == Shelf::Containers
            && self.logs.is_none();
        let running: Vec<String> = containers
            .iter()
            .filter(|c| c.state.running())
            .map(|c| c.id.clone())
            .collect();
        if !shown || self.docker.stats_reading || running.is_empty() {
            return Task::none();
        }
        self.docker.stats_reading = true;
        let socket = self.paths.socket.clone();
        Task::perform(
            async move {
                std::thread::scope(|scope| {
                    let reads: Vec<_> = running
                        .iter()
                        .map(|id| scope.spawn(|| resources::stats(&socket, id)))
                        .collect();
                    running
                        .iter()
                        .zip(reads)
                        .filter_map(|(id, read)| Some((id.clone(), read.join().ok()??)))
                        .collect()
                })
            },
            |read| Message::Docker(Dock::Stats(read)),
        )
    }

    /// The Compose projects: of the last list, and those seen before and stopped since.
    pub fn compose_projects(&self) -> Vec<Project<'_>> {
        let containers = match &self.engine {
            Some(Engine::Running { containers, .. }) => containers.as_slice(),
            _ => return Vec::new(),
        };
        self.docker
            .projects
            .iter()
            .map(|(name, compose)| {
                let mine = containers
                    .iter()
                    .filter(|c| c.project.as_deref() == Some(name.as_str()));
                let (running, total) = mine.fold((0, 0), |(r, t), c| {
                    (r + usize::from(c.state.running()), t + 1)
                });
                Project {
                    name,
                    compose,
                    running,
                    total,
                }
            })
            .collect()
    }
}

/// Whether `removal` may be asked: an image no container uses, a volume none mounts, a network
/// none is on and not Docker's own; a prune always.
fn removable(found: Option<&(Resources, u64)>, removal: &Removal) -> bool {
    let Some((found, _)) = found else {
        return false;
    };
    match removal {
        Removal::Image(id) => found
            .images
            .iter()
            .any(|i| i.id == *id && i.containers == 0),
        Removal::Volume(name) => found
            .volumes
            .iter()
            .any(|v| v.name == *name && v.containers == 0),
        Removal::Network(id) => found
            .networks
            .iter()
            .any(|n| n.id == *id && n.containers == 0 && !n.builtin),
        _ => true,
    }
}

/// `docker compose -p <name> --project-directory <dir> -f <file>… up -d` (or `down`), as
/// Compose ran for the project: done, or the last line Compose wrote.
pub(super) fn compose_run(
    docker: &std::path::Path,
    name: &str,
    compose: &Compose,
    up: bool,
) -> Result<(), String> {
    let plain = name
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b));
    if !plain {
        return Err(name.to_owned());
    }
    let mut command = Command::new(docker);
    command
        .args(["compose", "-p", name, "--project-directory"])
        .arg(&compose.dir);
    for file in &compose.files {
        command.arg("-f").arg(file);
    }
    match up {
        true => command.args(["up", "-d"]),
        false => command.arg("down"),
    };
    let output = command
        .current_dir(&compose.dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    match output.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or_default()
            .chars()
            .take(256)
            .collect()),
    }
}
