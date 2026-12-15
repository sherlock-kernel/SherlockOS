//! « Bacs à sable » (lot L-18, ADR 0069): the sandboxes of `sandbox-engine`, microVMs made by
//! Podman and krun. « Nouveau bac à sable » opens the presets; one chosen, « Créer » makes it
//! with the preset's defaults, the advanced panel changes them. Each sandbox shows its state,
//! network, CPU and memory, live; its actions; its snapshots as a timeline. The shell opens in
//! Inquiry. Every request to the engine runs in a task, off the interface thread.

use std::collections::HashMap;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use iced::Task;
use sandbox_engine::spec::{self, Folder, Network, PRESETS, Preset, PresetNetwork};
use sandbox_engine::{Engine, Failure, Readiness, Sandbox, Snapshot, State, Usage};

use super::{App, Message};

/// The sizes offered by the advanced panel.
pub const CPUS: [u8; 5] = [1, 2, 4, 8, 16];
pub const MEMORIES: [u32; 6] = [512, 1024, 2048, 4096, 8192, 16_384];
pub const DISKS: [u32; 5] = [5, 10, 20, 50, 100];
/// The disk is read (`podman ps --size`, slow) one read in this many.
const SIZES_EVERY: u32 = 20;

/// A message of the sandboxes' section.
#[derive(Debug, Clone)]
pub enum Bac {
    /// The engine read: what it offers, the sandboxes, the usage of those running.
    Read(Box<Read>),
    /// « Nouveau bac à sable » and its form: the preset, the name, the advanced panel and its
    /// fields, the folder and the file from the portal's chooser; « Créer », « Annuler ».
    /// `NewFrom` opens it on a preset, from the empty list's tiles.
    New,
    NewFrom(&'static str),
    Preset(&'static str),
    Name(String),
    Advanced(bool),
    Cpus(u8),
    Memory(Mib),
    Disk(Gib),
    Network(NetworkChoice),
    Domains(String),
    Ports(String),
    Persistent(bool),
    ChooseFolder,
    FolderChosen(Result<Option<PathBuf>, String>),
    Writable(bool),
    NoFolder,
    ChooseFile,
    FileChosen(Result<Option<PathBuf>, String>),
    Create,
    Cancel,
    Created(String, Result<(), Failure>),
    /// An action on a sandbox, and the engine's answer.
    Do(String, Act),
    Done(String, Result<(), Failure>),
    /// « Supprimer », then its confirmation.
    AskRemove(String),
    CancelRemove,
    /// « Terminal » in Inquiry; an agent's install, in Inquiry too; a port in the browser.
    Shell(String),
    Install(String, &'static str),
    Browse(u16),
    /// « Instantanés »: the timeline opened or closed, read; its note, « Prendre », and a
    /// snapshot restored or cloned.
    Timeline(String),
    Snapshots(String, Result<Vec<Snapshot>, Failure>),
    Note(String),
    Snapshot(String),
    Restore(String, String),
    Clone(String, String),
}

/// What the engine answered on a read.
#[derive(Debug, Clone)]
pub struct Read {
    pub readiness: Readiness,
    pub list: Result<Vec<Sandbox>, Failure>,
    pub usage: Vec<(String, Usage)>,
    /// The sandboxes stopped for their disk.
    pub full: Vec<String>,
}

/// An action on a sandbox; the last three come from its timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Start,
    Stop,
    Freeze,
    Thaw,
    Remove,
    Snapshot,
    Restore,
    Clone,
}

/// A memory size of the advanced panel, shown as « 2 Gio ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mib(pub u32);

impl std::fmt::Display for Mib {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&sherlock_ui::lab::text::size_mib(u64::from(self.0)))
    }
}

/// A disk size of the advanced panel, shown as « 10 Gio ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gib(pub u32);

impl std::fmt::Display for Gib {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&sherlock_ui::lab::text::size_mib(u64::from(self.0) * 1024))
    }
}

/// The network of the form: « Coupé », « Ouvert », « Liste autorisée ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkChoice {
    Cut,
    Open,
    Allow,
}

impl NetworkChoice {
    pub const ALL: [Self; 3] = [Self::Cut, Self::Open, Self::Allow];
}

impl std::fmt::Display for NetworkChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use sherlock_ui::lab::text as t;
        f.write_str(match self {
            Self::Cut => t::SBX_NETWORK_CUT.get(),
            Self::Open => t::SBX_NETWORK_OPEN.get(),
            Self::Allow => t::SBX_NETWORK_ALLOW.get(),
        })
    }
}

/// The form of a new sandbox: a preset, then what it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub preset: &'static Preset,
    pub name: String,
    pub advanced: bool,
    pub cpus: u8,
    pub memory: u32,
    pub disk: u32,
    pub network: NetworkChoice,
    pub domains: String,
    pub ports: String,
    pub persistent: bool,
    pub folder: Option<PathBuf>,
    pub writable: bool,
    pub file: Option<PathBuf>,
    /// The engine is making it (pulling its image, starting its VM).
    pub creating: bool,
    /// Why it was not made.
    pub failed: Option<String>,
}

impl Form {
    /// The form of `preset`, its name free among `taken`.
    pub fn new(preset: &'static Preset, taken: &[String]) -> Self {
        let made = preset.spec("x");
        let (network, domains) = match &made.network {
            Network::Cut => (NetworkChoice::Cut, String::new()),
            Network::Open => (NetworkChoice::Open, String::new()),
            Network::Allow { domains } => (NetworkChoice::Allow, domains.join(", ")),
        };
        Self {
            preset,
            name: free_name(preset.id, taken),
            advanced: false,
            cpus: made.cpus,
            memory: made.memory_mib,
            disk: made.disk_gib,
            network,
            domains,
            ports: made
                .ports
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            persistent: !made.throwaway,
            folder: None,
            writable: preset.folder == Some(true),
            file: None,
            creating: false,
            failed: None,
        }
    }

    /// The spec it makes, or what is wrong with it, said.
    pub fn spec(&self) -> Result<spec::Spec, String> {
        let mut made = self.preset.spec(self.name.trim());
        made.cpus = self.cpus;
        made.memory_mib = self.memory;
        made.disk_gib = self.disk;
        made.throwaway = !self.persistent;
        made.network = match self.network {
            NetworkChoice::Cut => Network::Cut,
            NetworkChoice::Open => Network::Open,
            NetworkChoice::Allow => Network::Allow {
                domains: self
                    .domains
                    .split([',', ' ', '\n'])
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .map(str::to_owned)
                    .collect(),
            },
        };
        made.ports = Vec::new();
        for port in self
            .ports
            .split([',', ' '])
            .filter(|p| !p.trim().is_empty())
        {
            match port.trim().parse::<u16>() {
                Ok(port) if port > 0 => made.ports.push(port),
                _ => return Err(sandbox_engine::text::invalid(spec::Invalid::Ports)),
            }
        }
        made.folder = self.folder.clone().map(|host| Folder {
            host,
            writable: self.writable,
        });
        if self.preset.takes_file && self.file.is_none() {
            return Err(sherlock_ui::lab::text::SBX_FILE_NEEDED.get().to_owned());
        }
        made.check().map_err(sandbox_engine::text::invalid)?;
        Ok(made)
    }
}

/// `<preset>`, else `<preset>-2`, `-3`…: the first name not taken.
pub fn free_name(id: &str, taken: &[String]) -> String {
    let mut name = id.to_owned();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{id}-{n}");
        n += 1;
    }
    name
}

/// What a running sandbox uses, from two reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Live {
    pub last: Usage,
    /// Percent of one processor, once two reads were made.
    pub cpu: Option<f32>,
}

/// The sandboxes' section.
pub struct Sandboxes {
    pub engine: Engine,
    /// What the engine offers on this computer, once read.
    pub readiness: Option<Readiness>,
    /// The sandboxes, once read, or why they could not be.
    pub list: Option<Result<Vec<Sandbox>, Failure>>,
    pub live: HashMap<String, Live>,
    pub form: Option<Form>,
    /// The sandbox the engine is acting on, and what it does; the one that failed last, and
    /// why, said.
    pub busy: Option<(String, Act)>,
    pub failed: Option<(String, String)>,
    /// The sandbox whose « Supprimer » waits for its confirmation.
    pub confirm: Option<String>,
    /// The sandbox whose timeline is open, its snapshots once read, the note of the next.
    pub timeline: Option<String>,
    pub snapshots: Option<Result<Vec<Snapshot>, Failure>>,
    pub note: String,
    /// The sandboxes stopped for their disk, said on their row.
    pub full: Vec<String>,
    /// The sandbox whose terminal did not open.
    pub shell_failed: Option<String>,
    reading: bool,
    reads: u32,
}

impl Sandboxes {
    pub fn new(engine: Engine) -> Self {
        Self {
            engine,
            readiness: None,
            list: None,
            live: HashMap::new(),
            form: None,
            busy: None,
            failed: None,
            confirm: None,
            timeline: None,
            snapshots: None,
            note: String::new(),
            full: Vec::new(),
            shell_failed: None,
            reading: false,
            reads: 0,
        }
    }

    /// The sandboxes listed, when the engine could list them.
    pub fn listed(&self) -> Option<&[Sandbox]> {
        match &self.list {
            Some(Ok(list)) => Some(list),
            _ => None,
        }
    }

    pub fn get(&self, name: &str) -> Option<&Sandbox> {
        self.listed()?.iter().find(|s| s.name() == name)
    }

    /// The engine can make sandboxes (a microVM, or a container said as such).
    pub fn ready(&self) -> bool {
        matches!(self.readiness, Some(Readiness::Ready(_)))
    }

    /// Reads the engine off the interface thread, unless a read is under way.
    pub fn read(&mut self) -> Task<Message> {
        if self.reading {
            return Task::none();
        }
        self.reading = true;
        let sizes = self.reads.is_multiple_of(SIZES_EVERY);
        self.reads = self.reads.wrapping_add(1);
        let engine = self.engine.clone();
        Task::perform(
            async move {
                let readiness = engine.readiness();
                let list = match readiness {
                    Readiness::Ready(_) => engine.list(sizes),
                    _ => Ok(Vec::new()),
                };
                let mut full = Vec::new();
                let mut usage = Vec::new();
                if let Ok(list) = &list {
                    if sizes {
                        full = engine.enforce_disks(list);
                        let _ = engine.collect(list);
                    }
                    for running in list.iter().filter(|s| s.state == State::Running) {
                        if let Some(used) = engine.usage(running.name()) {
                            usage.push((running.name().to_owned(), used));
                        }
                    }
                }
                Read {
                    readiness,
                    list,
                    usage,
                    full,
                }
            },
            |read| Message::Sandbox(Bac::Read(Box::new(read))),
        )
    }

    /// Takes a read: the usage of each running sandbox against its last.
    fn take(&mut self, read: Read) {
        self.reading = false;
        self.readiness = Some(read.readiness);
        let mut live = HashMap::new();
        for (name, used) in read.usage {
            let cpu = self
                .live
                .get(&name)
                .filter(|before| before.last.at < used.at)
                .map(|before| used.cpu_percent(&before.last));
            live.insert(name, Live { last: used, cpu });
        }
        self.live = live;
        for name in read.full {
            if !self.full.contains(&name) {
                self.full.push(name);
            }
        }
        self.list = Some(read.list);
        // A sandbox gone takes its timeline and its confirmation with it.
        let gone = |name: &Option<String>| {
            name.as_ref().is_some_and(|n| {
                self.list
                    .as_ref()
                    .and_then(|l| l.as_ref().ok())
                    .is_some_and(|l| !l.iter().any(|s| s.name() == n))
            })
        };
        if gone(&self.timeline) {
            self.timeline = None;
            self.snapshots = None;
        }
        if gone(&self.confirm) {
            self.confirm = None;
        }
    }
}

impl App {
    pub(super) fn update_sandboxes(&mut self, message: Bac) -> Task<Message> {
        let s = &mut self.sandboxes;
        match message {
            Bac::Read(read) => s.take(*read),
            Bac::New | Bac::NewFrom(_) => {
                let preset = match message {
                    Bac::NewFrom(id) => spec::preset(id),
                    _ => PRESETS.first(),
                };
                if let (None, true, Some(preset)) = (&s.form, s.ready(), preset) {
                    let taken = names(s);
                    s.form = Some(Form::new(preset, &taken));
                }
            }
            Bac::Preset(id) => {
                let taken = names(s);
                if let (Some(form), Some(preset)) = (editing(s), spec::preset(id)) {
                    let advanced = form.advanced;
                    *form = Form {
                        advanced,
                        ..Form::new(preset, &taken)
                    };
                }
            }
            Bac::Name(name) => {
                if let Some(form) = editing(s) {
                    form.name = name.chars().take(spec::MAX_NAME + 1).collect();
                    form.failed = None;
                }
            }
            Bac::Advanced(open) => {
                if let Some(form) = s.form.as_mut() {
                    form.advanced = open;
                }
            }
            Bac::Cpus(cpus) => edit(s, |f| f.cpus = cpus),
            Bac::Memory(Mib(memory)) => edit(s, |f| f.memory = memory),
            Bac::Disk(Gib(disk)) => edit(s, |f| f.disk = disk),
            Bac::Network(network) => edit(s, |f| f.network = network),
            Bac::Domains(domains) => edit(s, |f| f.domains = domains),
            Bac::Ports(ports) => edit(s, |f| f.ports = ports),
            Bac::Persistent(persistent) => edit(s, |f| f.persistent = persistent),
            Bac::Writable(writable) => edit(s, |f| f.writable = writable),
            Bac::NoFolder => edit(s, |f| f.folder = None),
            Bac::ChooseFolder if editing(s).is_some() => {
                let start = self.home();
                return Task::perform(
                    crate::chooser::folder(
                        sherlock_ui::lab::text::SBX_CHOOSE_FOLDER.get().to_owned(),
                        start,
                    ),
                    |chosen| Message::Sandbox(Bac::FolderChosen(chosen)),
                );
            }
            Bac::FolderChosen(chosen) => {
                let home = self.home();
                if let Some(form) = editing(&mut self.sandboxes) {
                    match chosen {
                        Ok(Some(folder)) => match sandbox_engine::places::check(&folder, &home) {
                            Ok(_) => {
                                form.folder = Some(folder);
                                form.failed = None;
                            }
                            Err(refusal) => {
                                form.failed = Some(sandbox_engine::text::folder(&refusal))
                            }
                        },
                        Ok(None) => {}
                        Err(error) => tracing::warn!(%error, "the folder chooser did not answer"),
                    }
                }
            }
            Bac::ChooseFile if editing(s).is_some() => {
                let start = self.home();
                return Task::perform(
                    crate::chooser::file(
                        sherlock_ui::lab::text::SBX_CHOOSE_FILE.get().to_owned(),
                        start,
                    ),
                    |chosen| Message::Sandbox(Bac::FileChosen(chosen)),
                );
            }
            Bac::FileChosen(chosen) => match chosen {
                Ok(Some(file)) => edit(s, |f| {
                    f.file = Some(file);
                    f.failed = None;
                }),
                Ok(None) => {}
                Err(error) => tracing::warn!(%error, "the file chooser did not answer"),
            },
            Bac::Create => return self.create(),
            Bac::Cancel => s.form = s.form.take().filter(|f| f.creating),
            Bac::Created(name, made) => {
                match (made, s.form.as_mut()) {
                    (Ok(()), _) => s.form = None,
                    (Err(failure), Some(form)) => {
                        form.creating = false;
                        form.failed = Some(sandbox_engine::text::failure(&failure, &self.user));
                    }
                    (Err(failure), None) => {
                        s.failed = Some((name, sandbox_engine::text::failure(&failure, &self.user)))
                    }
                }
                return self.sandboxes.read();
            }
            Bac::AskRemove(name) if s.busy.is_none() => s.confirm = Some(name),
            Bac::CancelRemove => s.confirm = None,
            Bac::Do(name, act) => return self.act(name, act),
            Bac::Done(name, done) => {
                s.busy = None;
                s.confirm = None;
                if let Err(failure) = done {
                    s.failed = Some((name, sandbox_engine::text::failure(&failure, &self.user)));
                }
                if s.timeline.is_some() {
                    return Task::batch([self.read_snapshots(), self.sandboxes.read()]);
                }
                return self.sandboxes.read();
            }
            Bac::Shell(name) => self.shell(&name, None),
            Bac::Install(name, id) => {
                let command = self
                    .sandboxes
                    .get(&name)
                    .and_then(|s| spec::preset(s.spec.preset.as_deref()?))
                    .and_then(|p| p.installs.iter().find(|(i, _)| *i == id))
                    .map(|(_, command)| *command);
                if let Some(command) = command {
                    // The agent installed, its shell stays open to start it.
                    let then = format!(
                        "{command}; if command -v bash >/dev/null; then exec bash -l; fi; exec sh -l"
                    );
                    self.shell(&name, Some(&then));
                }
            }
            Bac::Browse(port) => browse(port),
            Bac::Timeline(name) => {
                if s.timeline.as_deref() == Some(name.as_str()) {
                    s.timeline = None;
                    s.snapshots = None;
                    return Task::none();
                }
                s.timeline = Some(name);
                s.snapshots = None;
                s.note.clear();
                return self.read_snapshots();
            }
            Bac::Snapshots(name, read) => {
                if s.timeline.as_deref() == Some(name.as_str()) {
                    s.snapshots = Some(read);
                }
            }
            Bac::Note(note) => s.note = note.chars().take(120).collect(),
            Bac::Snapshot(name) => {
                let note = std::mem::take(&mut s.note);
                return self.engine_task(name, Act::Snapshot, move |engine, name| {
                    engine.snapshot(name, &note).map(|_| ())
                });
            }
            Bac::Restore(name, tag) => {
                return self.engine_task(name, Act::Restore, move |engine, name| {
                    engine.restore(name, &tag)
                });
            }
            Bac::Clone(name, tag) => {
                let taken = names(&self.sandboxes);
                let new = free_name(&format!("{name}-2"), &taken);
                return self.engine_task(name, Act::Clone, move |engine, name| {
                    engine.clone_to(name, &new, Some(&tag)).map(|_| ())
                });
            }
            _ => {}
        }
        Task::none()
    }

    /// The home folder, where the choosers open.
    fn home(&self) -> PathBuf {
        self.sandboxes.engine.home.clone()
    }

    /// « Créer »: the form's spec made, its file copied in.
    fn create(&mut self) -> Task<Message> {
        let s = &mut self.sandboxes;
        let Some(form) = s.form.as_ref().filter(|f| !f.creating) else {
            return Task::none();
        };
        let made = form.spec();
        let file = form.file.clone();
        let taken = made.as_ref().is_ok_and(|m| s.get(&m.name).is_some());
        let Some(form) = s.form.as_mut() else {
            return Task::none();
        };
        let made = match made {
            Ok(made) if taken => {
                form.failed = Some(sandbox_engine::text::failure(
                    &Failure::Exists(made.name),
                    &self.user,
                ));
                return Task::none();
            }
            Ok(made) => made,
            Err(said) => {
                form.failed = Some(said);
                return Task::none();
            }
        };
        form.creating = true;
        form.failed = None;
        let engine = s.engine.clone();
        Task::perform(
            async move {
                let done = engine.create(&made, &mut |_| {}).and_then(|_| match &file {
                    Some(file) => engine.copy_in(&made.name, file).map(|_| ()),
                    None => Ok(()),
                });
                (made.name, done)
            },
            |(name, done)| Message::Sandbox(Bac::Created(name, done)),
        )
    }

    /// An action on `name`, when it fits its state and nothing else is under way; « Supprimer »
    /// once confirmed.
    fn act(&mut self, name: String, act: Act) -> Task<Message> {
        let s = &self.sandboxes;
        let Some(found) = s.get(&name) else {
            return Task::none();
        };
        let fits = match act {
            Act::Start => matches!(found.state, State::Stopped | State::Created),
            Act::Stop => matches!(found.state, State::Running | State::Frozen),
            Act::Freeze => found.state == State::Running,
            Act::Thaw => found.state == State::Frozen,
            Act::Remove => s.confirm.as_deref() == Some(name.as_str()),
            Act::Snapshot | Act::Restore | Act::Clone => false,
        };
        if !fits {
            return Task::none();
        }
        self.sandboxes.full.retain(|n| *n != name);
        self.engine_task(name, act, move |engine, name| match act {
            Act::Start => engine.start(name),
            Act::Stop => engine.stop(name),
            Act::Freeze => engine.freeze(name),
            Act::Thaw => engine.thaw(name),
            Act::Remove => engine.remove(name),
            Act::Snapshot | Act::Restore | Act::Clone => Ok(()),
        })
    }

    /// Runs `work` on `name` off the interface thread, the sandbox busy meanwhile.
    fn engine_task(
        &mut self,
        name: String,
        shown: Act,
        work: impl FnOnce(&Engine, &str) -> Result<(), Failure> + Send + 'static,
    ) -> Task<Message> {
        let s = &mut self.sandboxes;
        if s.busy.is_some() {
            return Task::none();
        }
        s.busy = Some((name.clone(), shown));
        s.failed = None;
        let engine = s.engine.clone();
        Task::perform(
            async move {
                let done = work(&engine, &name);
                (name, done)
            },
            |(name, done)| Message::Sandbox(Bac::Done(name, done)),
        )
    }

    /// The snapshots of the sandbox whose timeline is open.
    fn read_snapshots(&self) -> Task<Message> {
        let Some(name) = self.sandboxes.timeline.clone() else {
            return Task::none();
        };
        let engine = self.sandboxes.engine.clone();
        Task::perform(
            async move {
                let read = engine.snapshots(&name);
                (name, read)
            },
            |(name, read)| Message::Sandbox(Bac::Snapshots(name, read)),
        )
    }

    /// Opens `sherlockos-terminal --sandbox <name> -e sherlockos-sandbox shell <name>`, its tab
    /// tinted as a sandbox's (`docs/terminal.md`), in a process group of its own, reaped on a
    /// thread; with `command`, that command in the shell (an agent's install, then the agent).
    fn shell(&mut self, name: &str, command: Option<&str>) {
        let Some(found) = self
            .sandboxes
            .get(name)
            .filter(|s| s.state == State::Running)
        else {
            return;
        };
        let name = found.name().to_owned();
        let mut terminal = Command::new(&self.terminal);
        terminal.args([
            "--sandbox",
            &name,
            "-e",
            "sherlockos-sandbox",
            "shell",
            &name,
        ]);
        if let Some(command) = command {
            terminal.args(["--", "/bin/sh", "-c", command]);
        }
        terminal
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        sherlock_ui::gpu::for_child(&mut terminal);
        self.sandboxes.shell_failed = match terminal.process_group(0).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
                None
            }
            Err(error) => {
                tracing::warn!(%error, "the terminal did not start");
                Some(name)
            }
        };
    }
}

/// The names of the sandboxes listed.
fn names(s: &Sandboxes) -> Vec<String> {
    s.listed()
        .map(|l| l.iter().map(|s| s.name().to_owned()).collect())
        .unwrap_or_default()
}

/// The form, while it can be changed.
fn editing(s: &mut Sandboxes) -> Option<&mut Form> {
    s.form.as_mut().filter(|f| !f.creating)
}

fn edit(s: &mut Sandboxes, change: impl FnOnce(&mut Form)) {
    if let Some(form) = s.form.as_mut().filter(|f| !f.creating) {
        change(form);
        form.failed = None;
    }
}

/// « Ouvrir dans le navigateur »: the sandbox's port on the host's loopback, in the browser.
fn browse(port: u16) {
    let url = format!("http://127.0.0.1:{port}/");
    let mut open = Command::new("xdg-open");
    open.arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match open.process_group(0).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => tracing::warn!(%error, "xdg-open did not start"),
    }
}

/// The preset's network, said in a word.
pub fn preset_network(preset: &Preset) -> NetworkChoice {
    match preset.network {
        PresetNetwork::Cut => NetworkChoice::Cut,
        PresetNetwork::Open => NetworkChoice::Open,
        PresetNetwork::Allow(_) => NetworkChoice::Allow,
    }
}
