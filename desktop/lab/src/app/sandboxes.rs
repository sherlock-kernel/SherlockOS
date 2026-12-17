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
use iced::futures::channel::mpsc;
use iced::futures::{StreamExt as _, stream};
use sandbox_engine::build::BuildStep;
use sandbox_engine::files::Entry;
use sandbox_engine::models::Model;
use sandbox_engine::spec::{self, Folder, Network, PRESETS, Preset, PresetNetwork};
use sandbox_engine::{Engine, Failure, Readiness, Sandbox, Snapshot, State, Step, Usage};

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
    /// A sandbox's variables and start command, in its settings (lot L-28).
    Variable(usize, String),
    AddVariable,
    RemoveVariable(usize),
    Command(String),
    /// An image of one's own in place of the preset's, in the new sandbox's form (lot L-31).
    Image(String),
    Persistent(bool),
    ChooseFolder,
    FolderChosen(Result<Option<PathBuf>, String>),
    Writable(bool),
    NoFolder,
    ChooseFile,
    FileChosen(Result<Option<PathBuf>, String>),
    Create,
    Cancel,
    /// A step of the creation under way (the image's download and its share), then its end.
    Step(String, Step),
    Created(String, Result<(), Failure>),
    /// The images on the machine, read; a preset's image prepared ahead (lot L-21): its
    /// download's share, its end; « Préparer tous les modèles ».
    Images(Result<Vec<String>, Failure>),
    /// The models of one's own (lot L-30): read with the images; a new sandbox from one;
    /// « Enregistrer comme modèle » on a sandbox's page, its name, saved; one removed.
    Models(Vec<Model>),
    FromModel(String),
    AskModel,
    ModelName(String),
    SaveModel,
    CancelModel,
    ModelSaved(String, Box<Result<Model, Failure>>),
    RemoveModel(String),
    ModelRemoved(Result<(), Failure>),
    /// A model built from a Dockerfile (lot L-36): the file chosen, each step as it starts,
    /// the model or why not.
    Dockerfile,
    DockerfileChosen(Result<Option<PathBuf>, String>),
    BuildStep(BuildStep),
    Built(Box<Result<Model, Failure>>),
    Preparing(&'static str, u64, u64),
    Prepared(&'static str, Result<(), Failure>),
    PrepareAll,
    /// An action on a sandbox, and the engine's answer.
    Do(String, Act),
    Done(String, Result<(), Failure>),
    /// « Plus » of a sandbox's actions, opened or closed (lot L-43): the actions past the
    /// first ones, « Supprimer » apart at the end.
    More(String),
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
    /// A sandbox's page (lot L-23): opened from its card, closed; its tab; its settings
    /// applied (the sandbox made again with them) or put back as they are. The fields of the
    /// settings are the form's messages, taken by the page while it is open.
    Open(String),
    Close,
    Tab(Tab),
    Apply,
    Revert,
    /// Its files (lot L-24): a folder opened and read; a file of the machine chosen and sent
    /// into the folder; an entry copied to the downloads folder.
    Dir(String),
    Listed(String, String, Result<Vec<Entry>, Failure>),
    Send,
    SendChosen(Result<Option<PathBuf>, String>),
    Sent(Result<String, Failure>),
    /// Files dropped on the window from Evidence (lot L-33), sent into the open folder; how
    /// many went, when more than one.
    Dropped(Vec<PathBuf>),
    SentMany(Result<usize, Failure>),
    Download(String),
    Downloaded(Result<PathBuf, Failure>),
    /// « Exporter » (lot L-29): the sandbox written to the downloads folder, and where.
    Export(String),
    Exported(String, Result<PathBuf, Failure>),
    /// « Importer… »: an export chosen in the portal, made again, and its name.
    Import,
    ImportChosen(Result<Option<PathBuf>, String>),
    Imported(Result<String, Failure>),
    /// Its journal (lot L-25), read as its tab opens and at each read while it is open.
    Logs(String, Result<Vec<sandbox_engine::logs::Line>, Failure>),
}

/// The files' tab of a page: the folder shown, its entries once read, a copy under way and
/// what the last one did, said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub dir: String,
    pub entries: Option<Result<Vec<Entry>, String>>,
    /// Each entry's second line (« Dossier », « Il y a 3 min · 4 Ko »), made as it is read.
    pub details: Vec<String>,
    pub copying: Option<Transfer>,
    pub said: Option<Result<String, String>>,
}

/// A model being built from a Dockerfile (lot L-36): its name, the step under way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Building {
    pub name: String,
    pub step: Option<BuildStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Send,
    Download,
}

/// The tabs of a sandbox's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Files,
    Logs,
    Snapshots,
    Settings,
}

impl Tab {
    pub const ALL: [Self; 5] = [
        Self::Overview,
        Self::Files,
        Self::Logs,
        Self::Snapshots,
        Self::Settings,
    ];
}

/// A sandbox's page: its name, its tab, its settings while they are changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub name: String,
    pub tab: Tab,
    pub settings: Option<Form>,
    pub files: Option<Files>,
    /// Its journal once read, or why not, said.
    pub logs: Option<Result<Vec<sandbox_engine::logs::Line>, String>>,
    /// « Enregistrer comme modèle » asked: the model's name being typed (lot L-30).
    pub model_name: Option<String>,
}

/// What the engine answered on a read.
#[derive(Debug, Clone)]
pub struct Read {
    pub readiness: Readiness,
    pub list: Result<Vec<Sandbox>, Failure>,
    pub usage: Vec<(String, Usage)>,
    /// The sandboxes stopped for their disk.
    pub full: Vec<String>,
    /// Each running sandbox's cgroup, by its container's id: asked of Podman once per start.
    pub cgroups: HashMap<String, String>,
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
    /// Stopped and started again; made again with its new settings (its page, lot L-23).
    Restart,
    Change,
    /// Copied as a new sandbox from its disk now (lot L-25).
    Duplicate,
    /// Written to a file (lot L-29).
    Export,
    /// Kept as a model of one's own (lot L-30).
    SaveModel,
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
    /// Its variables, `NAME=value` each, and its start command (lot L-28).
    pub variables: Vec<String>,
    pub command: String,
    /// The model of one's own it starts from, in place of the preset (lot L-30).
    pub model: Option<Model>,
    /// An image of one's own in place of the preset's, as Docker names it (lot L-31); empty,
    /// the preset's.
    pub image: String,
    /// The engine is making it (pulling its image, starting its VM), and its step.
    pub creating: bool,
    pub step: Option<Step>,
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
            variables: Vec::new(),
            command: String::new(),
            model: None,
            image: String::new(),
            creating: false,
            step: None,
            failed: None,
        }
    }

    /// The settings of a sandbox made, as its page changes them: its spec's sizes, network,
    /// ports and folder.
    pub fn of(sandbox: &Sandbox) -> Self {
        Self::of_spec(&sandbox.spec)
    }

    /// The form of a new sandbox from the model `model` (lot L-30): its settings, a free name.
    pub fn of_model(model: &Model, taken: &[String]) -> Self {
        Self {
            name: free_name(&model.id, taken),
            advanced: false,
            model: Some(model.clone()),
            ..Self::of_spec(&model.spec)
        }
    }

    fn of_spec(made: &spec::Spec) -> Self {
        let preset = made
            .preset
            .as_deref()
            .and_then(spec::preset)
            .unwrap_or(&PRESETS[0]);
        let (network, domains) = match &made.network {
            Network::Cut => (NetworkChoice::Cut, String::new()),
            Network::Open => (NetworkChoice::Open, String::new()),
            Network::Allow { domains } => (NetworkChoice::Allow, domains.join(", ")),
        };
        Self {
            name: made.name.clone(),
            advanced: true,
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
            folder: made.folder.as_ref().map(|f| f.host.clone()),
            writable: made.folder.as_ref().is_some_and(|f| f.writable),
            variables: made.env.clone(),
            command: made.command.clone().unwrap_or_default(),
            ..Self::new(preset, &[])
        }
    }

    /// The spec it makes, or what is wrong with it, said.
    pub fn spec(&self) -> Result<spec::Spec, String> {
        let mut base = match &self.model {
            Some(model) => spec::Spec {
                name: self.name.trim().to_owned(),
                ..model.spec.clone()
            },
            None => self.preset.spec(self.name.trim()),
        };
        // An image of one's own: its program is what the sandbox is for (a database, a
        // server), started beside the terminal unless a start command replaces it.
        if self.model.is_none() && !self.image.trim().is_empty() {
            base.image = spec::full_image(&self.image);
            base.base = None;
            base.run_image_command = true;
        }
        let made = self.apply(base)?;
        if self.preset.takes_file && self.file.is_none() {
            return Err(sherlock_ui::lab::text::SBX_FILE_NEEDED.get().to_owned());
        }
        made.check().map_err(sandbox_engine::text::invalid)?;
        Ok(made)
    }

    /// `made` with what the form says: its sizes, network, ports, folder and kind.
    pub fn apply(&self, mut made: spec::Spec) -> Result<spec::Spec, String> {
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
            git_read_only: false,
        });
        made.env = self
            .variables
            .iter()
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .collect();
        if !made.env.iter().all(|v| spec::valid_variable(v)) {
            return Err(sandbox_engine::text::invalid(spec::Invalid::Variables));
        }
        let command = self.command.trim();
        made.command = (!command.is_empty()).then(|| command.to_owned());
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
    /// The sandbox whose « Plus » menu is open (lot L-43).
    pub more: Option<String>,
    /// The sandbox whose page is open (lot L-23), and the one whose terminal opens once it
    /// started (« Terminal » on a stopped sandbox starts it first).
    pub page: Option<Page>,
    pub shell_after: Option<String>,
    /// The form was opened by a project's « Ouvrir dans un bac à sable »: its terminal opens
    /// once it is made (lot L-26).
    pub open_made: bool,
    /// The sandbox whose timeline is open, its snapshots once read, the note of the next.
    pub timeline: Option<String>,
    pub snapshots: Option<Result<Vec<Snapshot>, Failure>>,
    pub note: String,
    /// The sandboxes stopped for their disk, said on their row.
    pub full: Vec<String>,
    /// The sandbox whose terminal did not open.
    pub shell_failed: Option<String>,
    /// The images on the machine, once read (the presets' tiles say which are ready).
    pub images: Option<Vec<String>>,
    /// The preset whose image is prepared now, and its download (bytes come, bytes in all);
    /// the presets waiting; the last that failed, said.
    pub preparing: Option<(&'static str, u64, u64)>,
    pub queue: Vec<&'static Preset>,
    pub prepare_failed: Option<(&'static str, String)>,
    /// An import under way; the last export or import, said: where the file went, the name
    /// made, or why not (lot L-29).
    pub importing: bool,
    pub moved: Option<Result<String, String>>,
    /// The models of one's own, the latest first (lot L-30).
    pub models: Vec<Model>,
    /// A model built from a Dockerfile now, and its step; the last build that failed, said
    /// (lot L-36).
    pub building: Option<Building>,
    pub build_failed: Option<String>,
    /// The images were asked for, and the light presets queued, once, as the window opened.
    asked: bool,
    queued: bool,
    cgroups: HashMap<String, String>,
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
            more: None,
            page: None,
            shell_after: None,
            open_made: false,
            timeline: None,
            snapshots: None,
            note: String::new(),
            full: Vec::new(),
            shell_failed: None,
            images: None,
            preparing: None,
            queue: Vec::new(),
            prepare_failed: None,
            importing: false,
            moved: None,
            models: Vec::new(),
            building: None,
            build_failed: None,
            asked: false,
            queued: false,
            cgroups: HashMap::new(),
            reading: false,
            reads: 0,
        }
    }

    /// Whether a preset's image is on the machine, once the images were read.
    pub fn image_ready(&self, preset: &Preset) -> Option<bool> {
        let images = self.images.as_ref()?;
        Some(images.iter().any(|i| i == preset.image))
    }

    /// A pull of ours is under way: the slow reads wait.
    fn pulling(&self) -> bool {
        self.preparing.is_some() || self.form.as_ref().is_some_and(|f| f.creating)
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

    /// Whether files dropped on the window go somewhere now (lot L-33): a running sandbox's
    /// « Fichiers » shows a folder, and no copy is under way.
    pub fn takes_files(&self) -> bool {
        let Some(page) = &self.page else {
            return false;
        };
        page.tab == Tab::Files
            && page.files.as_ref().is_some_and(|f| f.copying.is_none())
            && self
                .get(&page.name)
                .is_some_and(|b| b.state == State::Running)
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
        // The disk's sizes (`podman ps --size`, which walks each sandbox's files) wait for a
        // pull to end.
        let sizes = self.reads.is_multiple_of(SIZES_EVERY) && !self.pulling();
        self.reads = self.reads.wrapping_add(1);
        let engine = self.engine.clone();
        let mut cgroups = self.cgroups.clone();
        Task::perform(
            async move {
                let readiness = engine.checked_readiness();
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
                    let running: Vec<&Sandbox> =
                        list.iter().filter(|s| s.state == State::Running).collect();
                    cgroups.retain(|id, _| running.iter().any(|s| s.id == *id));
                    for sandbox in running {
                        if !cgroups.contains_key(&sandbox.id)
                            && let Some(path) = engine.cgroup(sandbox.name())
                        {
                            cgroups.insert(sandbox.id.clone(), path);
                        }
                        let used = cgroups.get(&sandbox.id).and_then(|path| {
                            sandbox_engine::engine::read_usage(&engine.cgroups, path)
                        });
                        if let Some(used) = used {
                            usage.push((sandbox.name().to_owned(), used));
                        }
                    }
                }
                Read {
                    readiness,
                    list,
                    usage,
                    full,
                    cgroups,
                }
            },
            |read| Message::Sandbox(Bac::Read(Box::new(read))),
        )
    }

    /// Takes a read: the usage of each running sandbox against its last.
    fn take(&mut self, read: Read) {
        self.reading = false;
        self.readiness = Some(read.readiness);
        self.cgroups = read.cgroups;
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
        if gone(&self.page.as_ref().map(|p| p.name.clone())) {
            self.page = None;
        }
        // The settings shown again as they are, once applied.
        let fresh = match &self.page {
            Some(Page {
                name,
                tab: Tab::Settings,
                settings: None,
                ..
            }) => self.get(name).map(Form::of),
            _ => None,
        };
        if let (Some(page), Some(fresh)) = (self.page.as_mut(), fresh) {
            page.settings = Some(fresh);
        }
    }

    /// The fields being changed: the open page's settings, else the form's.
    fn fields(&mut self) -> Option<&mut Form> {
        match self.page.as_mut() {
            Some(page) => page.settings.as_mut(),
            None => self.form.as_mut(),
        }
        .filter(|f| !f.creating)
    }
}

impl App {
    pub(super) fn update_sandboxes(&mut self, message: Bac) -> Task<Message> {
        let s = &mut self.sandboxes;
        match message {
            Bac::Read(read) => {
                s.take(*read);
                // The journal open is read again with each read: live, every 3 s.
                let logs = self.read_journal();
                let s = &mut self.sandboxes;
                // The images read once the engine is known ready, as the window opens.
                if s.ready() && !s.asked {
                    s.asked = true;
                    return Task::batch([logs, self.read_images()]);
                }
                return logs;
            }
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
            Bac::Variable(at, variable) => edit(s, |f| {
                if let Some(v) = f.variables.get_mut(at) {
                    *v = variable;
                }
            }),
            Bac::AddVariable => edit(s, |f| {
                if f.variables.len() < spec::MAX_VARIABLES {
                    f.variables.push(String::new());
                }
            }),
            Bac::RemoveVariable(at) => edit(s, |f| {
                if at < f.variables.len() {
                    f.variables.remove(at);
                }
            }),
            Bac::Command(command) => edit(s, |f| f.command = command),
            Bac::Image(image) => edit(s, |f| f.image = image),
            Bac::Persistent(persistent) => edit(s, |f| f.persistent = persistent),
            Bac::Writable(writable) => edit(s, |f| f.writable = writable),
            Bac::NoFolder => edit(s, |f| f.folder = None),
            Bac::ChooseFolder if s.fields().is_some() => {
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
                if let Some(form) = self.sandboxes.fields() {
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
            Bac::Cancel => {
                s.form = s.form.take().filter(|f| f.creating);
                s.open_made &= s.form.is_some();
            }
            Bac::Step(name, step) => {
                if let Some(form) = s.form.as_mut().filter(|f| f.creating && f.name == name) {
                    form.step = Some(step);
                }
            }
            Bac::Images(images) => {
                s.images = images.ok();
                return self.queue_light();
            }
            Bac::Models(models) => s.models = models,
            Bac::FromModel(id) => {
                let taken = names(s);
                let Some(model) = s.models.iter().find(|m| m.id == id).cloned() else {
                    return Task::none();
                };
                let ready = s.ready();
                match s.form.as_mut() {
                    Some(form) if form.creating => {}
                    Some(form) => {
                        let advanced = form.advanced;
                        *form = Form {
                            advanced,
                            ..Form::of_model(&model, &taken)
                        };
                    }
                    None if ready => s.form = Some(Form::of_model(&model, &taken)),
                    None => {}
                }
            }
            Bac::AskModel => {
                s.more = None;
                if let Some(page) = s.page.as_mut() {
                    page.model_name = Some(page.name.clone());
                }
            }
            Bac::ModelName(name) => {
                if let Some(said) = s.page.as_mut().and_then(|p| p.model_name.as_mut()) {
                    *said = name
                        .chars()
                        .take(sandbox_engine::models::MAX_MODEL_NAME)
                        .collect();
                }
            }
            Bac::CancelModel => {
                if let Some(page) = s.page.as_mut() {
                    page.model_name = None;
                }
            }
            Bac::SaveModel => {
                let Some(page) = s.page.as_ref() else {
                    return Task::none();
                };
                let Some(model) = page.model_name.clone().filter(|n| !n.trim().is_empty()) else {
                    return Task::none();
                };
                if s.busy.is_some() {
                    return Task::none();
                }
                let name = page.name.clone();
                s.busy = Some((name.clone(), Act::SaveModel));
                s.failed = None;
                s.moved = None;
                let engine = s.engine.clone();
                return Task::perform(
                    async move {
                        let saved = engine.save_model(&name, &model);
                        (name, saved)
                    },
                    |(name, saved)| Message::Sandbox(Bac::ModelSaved(name, Box::new(saved))),
                );
            }
            Bac::ModelSaved(name, saved) => {
                s.busy = None;
                match *saved {
                    Ok(model) => {
                        s.moved = Some(Ok(sherlock_ui::lab::text::sbx_model_saved(&model.name)));
                        if let Some(page) = s.page.as_mut() {
                            page.model_name = None;
                        }
                        s.models.insert(0, model);
                    }
                    Err(failure) => {
                        s.failed =
                            Some((name, sandbox_engine::text::failure(&failure, &self.user)));
                    }
                }
            }
            Bac::RemoveModel(id) => {
                if s.form.as_ref().is_some_and(|f| f.creating) {
                    return Task::none();
                }
                s.form = None;
                s.models.retain(|m| m.id != id);
                let engine = s.engine.clone();
                return Task::perform(async move { engine.remove_model(&id) }, |done| {
                    Message::Sandbox(Bac::ModelRemoved(done))
                });
            }
            Bac::Dockerfile if s.building.is_none() => {
                let start = self.home();
                return Task::perform(
                    crate::chooser::file(
                        sherlock_ui::lab::text::SBX_DOCKERFILE_TITLE
                            .get()
                            .to_owned(),
                        start,
                    ),
                    |chosen| Message::Sandbox(Bac::DockerfileChosen(chosen)),
                );
            }
            Bac::DockerfileChosen(Ok(Some(file))) if s.building.is_none() => {
                let name = sandbox_engine::build::model_name(&file);
                s.building = Some(Building {
                    name: name.clone(),
                    step: None,
                });
                s.build_failed = None;
                s.moved = None;
                let engine = s.engine.clone();
                return on_thread(move |events| {
                    let built = engine.build_model(&file, &name, &mut |step| {
                        let _ = events.unbounded_send(Bac::BuildStep(step));
                    });
                    let _ = events.unbounded_send(Bac::Built(Box::new(built)));
                });
            }
            Bac::BuildStep(step) => {
                if let Some(building) = s.building.as_mut() {
                    building.step = Some(step);
                }
            }
            Bac::Built(built) => {
                s.building = None;
                match *built {
                    Ok(model) => {
                        s.moved = Some(Ok(sherlock_ui::lab::text::sbx_model_built(&model.name)));
                        let id = model.id.clone();
                        s.models.insert(0, model);
                        // Chosen in the form when it is open: the next sandbox is of it.
                        if s.form.as_ref().is_some_and(|f| !f.creating) {
                            return self.update_sandboxes(Bac::FromModel(id));
                        }
                    }
                    Err(failure) => {
                        s.build_failed = Some(sandbox_engine::text::failure(&failure, &self.user));
                    }
                }
            }
            Bac::ModelRemoved(done) => {
                if let Err(failure) = done {
                    s.moved = Some(Err(sandbox_engine::text::failure(&failure, &self.user)));
                }
                return self.read_images();
            }
            Bac::Preparing(id, done, total) => {
                if s.preparing.is_some_and(|(p, _, _)| p == id) {
                    s.preparing = Some((id, done, total));
                }
            }
            Bac::Prepared(id, done) => {
                s.preparing = None;
                if let Err(failure) = done {
                    s.prepare_failed =
                        Some((id, sandbox_engine::text::failure(&failure, &self.user)));
                }
                return Task::batch([self.read_images(), self.prepare_next()]);
            }
            Bac::PrepareAll => {
                if let Some(images) = &s.images {
                    for preset in s.engine.to_prepare(images, true) {
                        if !s.queue.contains(&preset)
                            && s.preparing.is_none_or(|(id, _, _)| id != preset.id)
                        {
                            s.queue.push(preset);
                        }
                    }
                }
                s.prepare_failed = None;
                return self.prepare_next();
            }
            Bac::Created(name, made) => {
                let open = std::mem::take(&mut s.open_made) && made.is_ok();
                match (made, s.form.as_mut()) {
                    (Ok(()), _) => s.form = None,
                    (Err(failure), Some(form)) => {
                        form.creating = false;
                        form.step = None;
                        form.failed = Some(sandbox_engine::text::failure(&failure, &self.user));
                    }
                    (Err(failure), None) => {
                        s.failed = Some((
                            name.clone(),
                            sandbox_engine::text::failure(&failure, &self.user),
                        ))
                    }
                }
                if open {
                    // In the project's folder, the language's tools at hand.
                    let then = format!(
                        "cd {}; if command -v bash >/dev/null; then exec bash -l; fi; exec sh -l",
                        spec::FOLDER_INSIDE
                    );
                    self.open_shell(&name, Some(&then));
                }
                return Task::batch([self.sandboxes.read(), self.read_images()]);
            }
            Bac::More(name) => {
                s.more = match s.more.as_deref() == Some(name.as_str()) {
                    true => None,
                    false => Some(name),
                }
            }
            Bac::AskRemove(name) if s.busy.is_none() => {
                s.more = None;
                s.confirm = Some(name)
            }
            Bac::CancelRemove => s.confirm = None,
            Bac::Do(name, act) => {
                s.more = None;
                return self.act(name, act);
            }
            Bac::Done(name, done) => {
                let act = s.busy.take().map(|(_, act)| act);
                s.confirm = None;
                let shell = s.shell_after.take().filter(|n| *n == name && done.is_ok());
                match done {
                    Err(failure) => {
                        let said = sandbox_engine::text::failure(&failure, &self.user);
                        match s.page.as_mut().and_then(|p| p.settings.as_mut()) {
                            Some(settings) if act == Some(Act::Change) => {
                                settings.failed = Some(said)
                            }
                            _ => s.failed = Some((name, said)),
                        }
                    }
                    // Applied: the settings read again from the sandbox made again.
                    Ok(()) if act == Some(Act::Change) => {
                        if let Some(page) = s.page.as_mut() {
                            page.settings = None;
                        }
                    }
                    Ok(()) => {}
                }
                if let Some(name) = shell {
                    self.open_shell(&name, None);
                }
                let s = &mut self.sandboxes;
                if s.timeline.is_some() {
                    return Task::batch([self.read_snapshots(), self.sandboxes.read()]);
                }
                return self.sandboxes.read();
            }
            Bac::Shell(name) => {
                // Chosen from « Plus »: the menu closes (lot L-43).
                s.more = None;
                // A stopped or frozen sandbox is started first, its terminal opened once it
                // runs: « Terminal » works at the first click.
                let first = match s.get(&name).map(|f| f.state) {
                    Some(State::Running) => {
                        self.shell(&name, None);
                        return Task::none();
                    }
                    Some(State::Frozen) => Act::Thaw,
                    Some(State::Stopped | State::Created) => Act::Start,
                    _ => return Task::none(),
                };
                if s.busy.is_none() {
                    s.shell_after = Some(name.clone());
                }
                return self.act(name, first);
            }
            Bac::Install(name, id) => {
                // Chosen from « Plus »: the menu closes (lot L-43).
                self.sandboxes.more = None;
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
                    if let Some(page) = s.page.as_mut() {
                        page.tab = Tab::Overview;
                    }
                    return Task::none();
                }
                // The snapshots are a tab of the sandbox's page.
                s.page = Some(Page {
                    name: name.clone(),
                    tab: Tab::Snapshots,
                    settings: None,
                    files: None,
                    logs: None,
                    model_name: None,
                });
                s.timeline = Some(name);
                s.snapshots = None;
                s.note.clear();
                return self.read_snapshots();
            }
            Bac::Open(name) if s.get(&name).is_some() => {
                s.page = Some(Page {
                    name,
                    tab: Tab::Overview,
                    settings: None,
                    files: None,
                    logs: None,
                    model_name: None,
                });
                s.timeline = None;
                s.snapshots = None;
            }
            Bac::Close => {
                s.page = None;
                s.timeline = None;
                s.snapshots = None;
            }
            Bac::Tab(tab) => {
                let Some(page) = s.page.as_mut() else {
                    return Task::none();
                };
                page.tab = tab;
                let name = page.name.clone();
                s.timeline = None;
                s.snapshots = None;
                match tab {
                    Tab::Overview => {}
                    Tab::Logs => return self.read_journal(),
                    Tab::Files => {
                        let start = match s.get(&name).and_then(|f| f.spec.folder.as_ref()) {
                            Some(_) => spec::FOLDER_INSIDE.to_owned(),
                            None => "/root".to_owned(),
                        };
                        let dir = s
                            .page
                            .as_ref()
                            .and_then(|p| p.files.as_ref())
                            .map_or(start, |f| f.dir.clone());
                        return self.open_dir(dir);
                    }
                    Tab::Snapshots => {
                        s.timeline = Some(name);
                        s.note.clear();
                        return self.read_snapshots();
                    }
                    Tab::Settings => {
                        let fresh = s.get(&name).map(Form::of);
                        if let Some(page) = s.page.as_mut()
                            && page.settings.is_none()
                        {
                            page.settings = fresh;
                        }
                    }
                }
            }
            Bac::Revert => {
                let fresh = s.page.as_ref().and_then(|p| s.get(&p.name)).map(Form::of);
                if let (Some(page), Some(fresh)) = (s.page.as_mut(), fresh) {
                    page.settings = Some(fresh);
                }
            }
            Bac::Apply => return self.apply_settings(),
            Bac::Dir(dir) => return self.open_dir(dir),
            Bac::Logs(name, read) => {
                let user = self.user.clone();
                if let Some(page) = s.page.as_mut().filter(|p| p.name == name) {
                    page.logs = Some(read.map_err(|f| sandbox_engine::text::failure(&f, &user)));
                }
            }
            Bac::Listed(name, dir, listed) => {
                let user = self.user.clone();
                let now = match self.now {
                    0 => appearance_config::epoch_now(),
                    now => now,
                };
                if let Some(files) = s
                    .page
                    .as_mut()
                    .filter(|p| p.name == name)
                    .and_then(|p| p.files.as_mut())
                    .filter(|f| f.dir == dir)
                {
                    files.details = listed
                        .iter()
                        .flatten()
                        .map(|entry| match entry.kind {
                            sandbox_engine::files::Kind::Folder => {
                                sherlock_ui::lab::text::SBX_FOLDER_ENTRY.get().to_owned()
                            }
                            _ => {
                                sherlock_ui::lab::text::sbx_taken(now - entry.modified, entry.size)
                            }
                        })
                        .collect();
                    files.entries =
                        Some(listed.map_err(|f| sandbox_engine::text::failure(&f, &user)));
                }
            }
            Bac::Send if s.page.as_ref().is_some_and(|p| p.files.is_some()) => {
                let start = self.home();
                return Task::perform(
                    crate::chooser::file(
                        sherlock_ui::lab::text::SBX_SEND_TITLE.get().to_owned(),
                        start,
                    ),
                    |chosen| Message::Sandbox(Bac::SendChosen(chosen)),
                );
            }
            Bac::SendChosen(Ok(Some(file))) => return self.send(vec![file]),
            Bac::Dropped(paths) if s.takes_files() && !paths.is_empty() => {
                return self.send(paths);
            }
            Bac::Dropped(_) => {}
            Bac::Export(name) => {
                // Chosen from « Plus »: the menu closes (lot L-43).
                s.more = None;
                if s.busy.is_some() || s.get(&name).is_none() {
                    return Task::none();
                }
                s.busy = Some((name.clone(), Act::Export));
                s.failed = None;
                s.moved = None;
                let (engine, home) = (s.engine.clone(), s.engine.home.clone());
                return Task::perform(
                    async move {
                        let folder = downloads(&home);
                        let file = sandbox_engine::files::free_path(
                            &folder,
                            &format!("{name}{}", sandbox_engine::archive::EXTENSION),
                        );
                        let done = engine.export(&name, &file).map(|()| file);
                        (name, done)
                    },
                    |(name, done)| Message::Sandbox(Bac::Exported(name, done)),
                );
            }
            Bac::Exported(name, done) => {
                s.busy = None;
                let user = self.user.clone();
                let said = match done {
                    Ok(file) => Ok(sherlock_ui::lab::text::sbx_exported(&self.home_path(&file))),
                    Err(failure) => Err(sandbox_engine::text::failure(&failure, &user)),
                };
                let s = &mut self.sandboxes;
                match said {
                    Ok(said) => s.moved = Some(Ok(said)),
                    Err(said) => s.failed = Some((name, said)),
                }
            }
            Bac::Import if !s.importing => {
                let start = downloads(&s.engine.home);
                return Task::perform(
                    crate::chooser::file(
                        sherlock_ui::lab::text::SBX_IMPORT_TITLE.get().to_owned(),
                        start,
                    ),
                    |chosen| Message::Sandbox(Bac::ImportChosen(chosen)),
                );
            }
            Bac::ImportChosen(Ok(Some(file))) if !s.importing => {
                s.importing = true;
                s.moved = None;
                let engine = s.engine.clone();
                return Task::perform(
                    async move { engine.import(&file).map(|made| made.spec.name) },
                    |made| Message::Sandbox(Bac::Imported(made)),
                );
            }
            Bac::Imported(made) => {
                s.importing = false;
                s.moved = Some(
                    made.map(|name| sherlock_ui::lab::text::sbx_imported(&name))
                        .map_err(|f| sandbox_engine::text::failure(&f, &self.user)),
                );
                return self.sandboxes.read();
            }
            Bac::SendChosen(Err(error))
            | Bac::ImportChosen(Err(error))
            | Bac::DockerfileChosen(Err(error)) => {
                tracing::warn!(%error, "the file chooser did not answer")
            }
            Bac::Download(path) => {
                let home = s.engine.home.clone();
                let Some((name, files)) = page_files(s) else {
                    return Task::none();
                };
                if files.copying.is_some() {
                    return Task::none();
                }
                files.copying = Some(Transfer::Download);
                files.said = None;
                let engine = s.engine.clone();
                return Task::perform(
                    async move {
                        let folder = downloads(&home);
                        engine.take(&name, &path, &folder)
                    },
                    |taken| Message::Sandbox(Bac::Downloaded(taken)),
                );
            }
            Bac::Sent(sent) => {
                return self.sent(sent.map(|path| sherlock_ui::lab::text::sbx_sent(&path)));
            }
            Bac::SentMany(sent) => {
                return self.sent(sent.map(sherlock_ui::lab::text::sbx_sent_many));
            }
            Bac::Downloaded(taken) => {
                let user = self.user.clone();
                let shown = taken.map(|path| self.home_path(&path));
                let Some((_, files)) = page_files(&mut self.sandboxes) else {
                    return Task::none();
                };
                files.copying = None;
                files.said = Some(
                    shown
                        .map(|path| sherlock_ui::lab::text::sbx_downloaded(&path))
                        .map_err(|f| sandbox_engine::text::failure(&f, &user)),
                );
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

    /// A path under the home folder written from `~`.
    pub fn home_path(&self, path: &std::path::Path) -> String {
        match path.strip_prefix(&self.sandboxes.engine.home) {
            Ok(inside) => format!("~/{}", inside.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// The open page's journal, read off the interface thread while its tab is open.
    fn read_journal(&self) -> Task<Message> {
        let Some(page) = self.sandboxes.page.as_ref().filter(|p| p.tab == Tab::Logs) else {
            return Task::none();
        };
        let name = page.name.clone();
        let engine = self.sandboxes.engine.clone();
        Task::perform(
            async move {
                let read = engine.logs(&name, sandbox_engine::logs::TAIL);
                (name, read)
            },
            |(name, read)| Message::Sandbox(Bac::Logs(name, read)),
        )
    }

    /// `paths` of the machine sent, one after the other, into the open folder of the page's
    /// files tab, off the interface thread: one copy at a time.
    fn send(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        let s = &mut self.sandboxes;
        let engine = s.engine.clone();
        let Some((name, files)) = page_files(s) else {
            return Task::none();
        };
        if files.copying.is_some() {
            return Task::none();
        }
        files.copying = Some(Transfer::Send);
        files.said = None;
        let dir = files.dir.clone();
        if let [file] = &paths[..] {
            let file = file.clone();
            return Task::perform(async move { engine.put(&name, &file, &dir) }, |sent| {
                Message::Sandbox(Bac::Sent(sent))
            });
        }
        Task::perform(
            async move {
                for file in &paths {
                    engine.put(&name, file, &dir)?;
                }
                Ok(paths.len())
            },
            |sent| Message::Sandbox(Bac::SentMany(sent)),
        )
    }

    /// A copy into the sandbox done: what it did, said; its folder read again.
    fn sent(&mut self, sent: Result<String, Failure>) -> Task<Message> {
        let user = self.user.clone();
        let Some((_, files)) = page_files(&mut self.sandboxes) else {
            return Task::none();
        };
        files.copying = None;
        let read = sent.is_ok();
        files.said = Some(sent.map_err(|f| sandbox_engine::text::failure(&f, &user)));
        if !read {
            return Task::none();
        }
        let dir = files.dir.clone();
        self.open_dir(dir)
    }

    /// The page's files tab on `dir`, read off the interface thread while the sandbox runs.
    fn open_dir(&mut self, dir: String) -> Task<Message> {
        let s = &mut self.sandboxes;
        let Some(page) = s.page.as_mut() else {
            return Task::none();
        };
        let name = page.name.clone();
        let files = page.files.get_or_insert_with(|| Files {
            dir: dir.clone(),
            entries: None,
            details: Vec::new(),
            copying: None,
            said: None,
        });
        if files.dir != dir {
            files.said = None;
        }
        files.dir = dir.clone();
        files.entries = None;
        let running = s.get(&name).is_some_and(|f| f.state == State::Running);
        if !running {
            return Task::none();
        }
        let engine = s.engine.clone();
        Task::perform(
            async move {
                let listed = engine.files(&name, &dir);
                (name, dir, listed)
            },
            |(name, dir, listed)| Message::Sandbox(Bac::Listed(name, dir, listed)),
        )
    }

    /// « Ouvrir dans un bac à sable » of a project made (lot L-26): « Bacs à sable » shown,
    /// the form of its language's preset filled (the project's name, its folder writable),
    /// then made at once; its terminal opens once it runs, in the project's folder.
    pub(super) fn project_sandbox(&mut self) -> Task<Message> {
        let Some(made) = self.projects.made.as_ref() else {
            return Task::none();
        };
        let Some(preset) = crate::templates::sandbox_preset(made.template).and_then(spec::preset)
        else {
            return Task::none();
        };
        let (name, folder) = (made.name.clone(), made.folder.clone());
        let s = &mut self.sandboxes;
        if !s.ready() || s.form.as_ref().is_some_and(|f| f.creating) {
            return Task::none();
        }
        let taken = names(s);
        let mut form = Form::new(preset, &taken);
        let named: String = name
            .chars()
            .map(|c| match c {
                'a'..='z' | '0'..='9' | '-' => c,
                _ => '-',
            })
            .take(spec::MAX_NAME - 2)
            .collect();
        let named = named.trim_end_matches('-');
        if !named.is_empty() {
            form.name = free_name(named, &taken);
        }
        form.folder = Some(folder);
        form.writable = true;
        s.form = Some(form);
        s.page = None;
        s.shell_after = None;
        s.open_made = true;
        self.section = super::Section::Sandboxes;
        self.create()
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
        form.step = None;
        form.failed = None;
        let engine = s.engine.clone();
        // The engine works on a thread of its own and tells each step as it comes: the form
        // shows the download's share and the VM starting, never a frozen « Création… ».
        on_thread(move |steps| {
            let name = made.name.clone();
            let mut told = None;
            let done = engine
                .create(&made, &mut |step| {
                    // A download's share once a percent, not at each of Podman's frames.
                    let shown = (std::mem::discriminant(&step), step.percent());
                    if told != Some(shown) {
                        told = Some(shown);
                        let _ = steps.unbounded_send(Bac::Step(name.clone(), step));
                    }
                })
                .and_then(|_| match &file {
                    Some(file) => engine.copy_in(&made.name, file).map(|_| ()),
                    None => Ok(()),
                });
            let _ = steps.unbounded_send(Bac::Created(name, done));
        })
    }

    /// The images on the machine, read off the interface thread.
    pub(super) fn read_images(&self) -> Task<Message> {
        if !self.sandboxes.ready() {
            return Task::none();
        }
        let engine = self.sandboxes.engine.clone();
        let models = engine.clone();
        Task::batch([
            Task::perform(async move { engine.images() }, |images| {
                Message::Sandbox(Bac::Images(images))
            }),
            Task::perform(async move { models.models() }, |models| {
                Message::Sandbox(Bac::Models(models))
            }),
        ])
    }

    /// Once, the images first read: the light presets' images missing or of an older version
    /// are prepared, one after the other, in the background.
    fn queue_light(&mut self) -> Task<Message> {
        let s = &mut self.sandboxes;
        let Some(images) = s.images.as_ref().filter(|_| !s.queued) else {
            return Task::none();
        };
        s.queued = true;
        s.queue = s.engine.to_prepare(images, false);
        self.prepare_next()
    }

    /// The next preset of the queue prepared, its download told as it goes.
    fn prepare_next(&mut self) -> Task<Message> {
        let s = &mut self.sandboxes;
        if s.preparing.is_some() || s.queue.is_empty() {
            return Task::none();
        }
        let preset = s.queue.remove(0);
        s.preparing = Some((preset.id, 0, 0));
        let engine = s.engine.clone();
        on_thread(move |said| {
            let mut shown = None;
            let done = engine.prepare(preset, &mut |done, total| {
                let percent = (total > 0).then(|| done.min(total) * 100 / total);
                if shown != Some(percent) {
                    shown = Some(percent);
                    let _ = said.unbounded_send(Bac::Preparing(preset.id, done, total));
                }
            });
            let _ = said.unbounded_send(Bac::Prepared(preset.id, done));
        })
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
            Act::Restart => matches!(found.state, State::Running | State::Frozen),
            Act::Duplicate => true,
            Act::Snapshot
            | Act::Restore
            | Act::Clone
            | Act::Change
            | Act::Export
            | Act::SaveModel => false,
        };
        let copy = free_name(&format!("{name}-2"), &names(s));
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
            Act::Restart => engine.stop(name).and_then(|()| engine.start(name)),
            Act::Duplicate => engine.clone_to(name, &copy, None).map(|_| ()),
            Act::Snapshot
            | Act::Restore
            | Act::Clone
            | Act::Change
            | Act::Export
            | Act::SaveModel => Ok(()),
        })
    }

    /// « Appliquer »: the page's settings checked, then the sandbox made again with them
    /// (`Engine::change`: its disk kept, started again if it ran).
    fn apply_settings(&mut self) -> Task<Message> {
        let s = &mut self.sandboxes;
        let Some(page) = s.page.as_ref() else {
            return Task::none();
        };
        let Some(sandbox) = s.get(&page.name) else {
            return Task::none();
        };
        let Some(settings) = page.settings.as_ref() else {
            return Task::none();
        };
        let made = settings.apply(sandbox.spec.clone()).and_then(|made| {
            made.check().map_err(sandbox_engine::text::invalid)?;
            Ok(made)
        });
        let same = made.as_ref().is_ok_and(|m| *m == sandbox.spec);
        let name = page.name.clone();
        let Some(settings) = s.page.as_mut().and_then(|p| p.settings.as_mut()) else {
            return Task::none();
        };
        let made = match made {
            Ok(_) if same => {
                settings.failed = Some(sherlock_ui::lab::text::SBX_SETTINGS_SAME.get().to_owned());
                return Task::none();
            }
            Ok(made) => made,
            Err(said) => {
                settings.failed = Some(said);
                return Task::none();
            }
        };
        settings.failed = None;
        self.engine_task(name, Act::Change, move |engine, name| {
            engine.change(name, made)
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
        if self
            .sandboxes
            .get(name)
            .is_some_and(|s| s.state == State::Running)
        {
            self.open_shell(name, command);
        }
    }

    /// The terminal opened on `name`, known running (or just started).
    fn open_shell(&mut self, name: &str, command: Option<&str>) {
        let name = name.to_owned();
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

/// Runs `work` on a thread of its own once the task runs (never in a test that only looks at
/// the task), each message it sends taken as it comes.
fn on_thread(work: impl FnOnce(&mpsc::UnboundedSender<Bac>) + Send + 'static) -> Task<Message> {
    let (sender, events) = mpsc::unbounded();
    let start = stream::once(async move {
        std::thread::spawn(move || work(&sender));
    })
    .filter_map(|()| async { None });
    Task::run(stream::select(start, events), Message::Sandbox)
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

/// The open page's sandbox and its files' tab.
fn page_files(s: &mut Sandboxes) -> Option<(String, &mut Files)> {
    let page = s.page.as_mut()?;
    let name = page.name.clone();
    Some((name, page.files.as_mut()?))
}

/// The downloads folder: `XDG_DOWNLOAD_DIR` of `~/.config/user-dirs.dirs`, else `~/Downloads`,
/// else the home folder itself. Reads a file: off the interface thread.
pub fn downloads(home: &std::path::Path) -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let named = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let value = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=")?;
                let value = value.trim().trim_matches('"');
                let path = match value.strip_prefix("$HOME") {
                    Some(rest) => home.join(rest.trim_start_matches('/')),
                    None => PathBuf::from(value),
                };
                (path.is_absolute() && path != home).then_some(path)
            })
        });
    named
        .into_iter()
        .chain([home.join("Downloads")])
        .find(|path| path.is_dir())
        .unwrap_or_else(|| home.to_owned())
}

/// A field changed: the open page's settings, else the form's.
fn edit(s: &mut Sandboxes, change: impl FnOnce(&mut Form)) {
    if let Some(form) = s.fields() {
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
