//! The AUR packages the user installed himself (ADR 0067, `docs/aur.md`), in the « Mises à
//! jour » page: what `sherlockos-update aur check` found (his state file), the diff of each
//! recipe since the installed version, its maintainer; then, once he confirmed, the plan
//! (`sherlockos-update aur plan`), the dependencies and the install by root's
//! `sherlockos-aur@.service` (polkit asks the administrator's password), the build by his own
//! `sherlockos-aur-build@.service`. Nothing is built before he confirms. Every read and call runs
//! off the interface thread.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use iced::Task;

/// Where the state, the cache and root's run are, and the programs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// The check's state, `$XDG_STATE_HOME/sherlockos/aur/state`.
    pub state: PathBuf,
    /// The bases' folders, `~/.cache/sherlockos/aur`.
    pub cache: PathBuf,
    /// Root's progress and result, `/var/lib/sherlockos-update/aur/run`.
    pub run: PathBuf,
    /// Root's automatic run (AU-04): what it updated, what waits and why.
    pub automatic: PathBuf,
    /// `sherlockos-update`.
    pub program: OsString,
    pub systemctl: OsString,
}

impl Default for Paths {
    fn default() -> Self {
        let home =
            std::env::var_os("HOME").map_or_else(|| PathBuf::from("/nonexistent"), PathBuf::from);
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/state"));
        Self {
            state: state.join("sherlockos/aur/state"),
            cache: home.join(".cache/sherlockos/aur"),
            run: PathBuf::from("/var/lib/sherlockos-update/aur/run"),
            automatic: PathBuf::from("/var/lib/sherlockos-update/aur/automatic"),
            program: OsString::from("/usr/lib/sherlockos/sherlockos-update"),
            systemctl: OsString::from("systemctl"),
        }
    }
}

/// How the last check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No foreign package: the AUR was not asked.
    None,
    UpToDate,
    Available,
    Offline,
    RateLimited,
    Error,
}

/// An AUR package with a new version.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub installed: String,
    pub version: String,
    pub base: String,
    /// None: orphaned.
    pub maintainer: Option<String>,
    /// The maintainer approved or first seen, when another one maintains it now.
    pub previous: Option<String>,
    pub commit: Option<String>,
    pub new_hosts: Vec<String>,
    pub out_of_date: bool,
    /// The installed version is not in the recipe's history: the whole recipe is shown.
    pub history_missing: bool,
    pub diff_cut: bool,
    /// The recipe's repository was not reached: nothing to read, nothing to build.
    pub diff_missing: bool,
}

impl Package {
    pub fn orphan(&self) -> bool {
        self.maintainer.is_none()
    }
    /// The maintainer changed: the confirmation waits for the box.
    pub fn maintainer_changed(&self) -> bool {
        self.previous.is_some()
    }
}

/// What the check left.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub outcome: Option<Outcome>,
    /// The last answer of the AUR, seconds since the epoch.
    pub checked: Option<i64>,
    /// `yay` or `paru` when one is installed.
    pub helper: Option<String>,
    pub packages: Vec<Package>,
    /// AUR packages up to date.
    pub current: usize,
    /// Foreign packages the AUR does not know.
    pub unknown: Vec<String>,
    /// What the automatic option left for the user: the base, the version, why.
    pub waiting: Vec<(String, String, Waiting)>,
}

/// Why the automatic option left an update to the user (`reason=` of root's run).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    Maintainer,
    Flagged,
    Hosts,
    Dependencies,
    Recipe,
    Build,
    Install,
}

/// Root's automatic run: its `waiting` lines.
pub fn parse_automatic(text: &str) -> Vec<(String, String, Waiting)> {
    text.lines()
        .take(MOST_LINES)
        .filter_map(|line| {
            let rest = line.strip_prefix("waiting ")?;
            let get = |key: &str| {
                rest.split(' ')
                    .filter_map(|w| w.split_once('='))
                    .find(|(k, _)| *k == key)
                    .and_then(|(_, v)| clean(v))
            };
            let why = match get("reason")?.as_str() {
                "maintainer" => Waiting::Maintainer,
                "flagged" => Waiting::Flagged,
                "hosts" => Waiting::Hosts,
                "dependencies" => Waiting::Dependencies,
                "recipe" => Waiting::Recipe,
                "build" => Waiting::Build,
                _ => Waiting::Install,
            };
            Some((get("base")?, get("version")?, why))
        })
        .collect()
}

/// Lines read of the state, and of a plan.
const MOST_LINES: usize = 4096;
/// Lines of a diff drawn.
pub const DIFF_LINES: usize = 4000;
/// Characters of a diff's line drawn.
const DIFF_COLUMNS: usize = 200;

/// A value as the scripts write them: no space, no control.
fn clean(value: &str) -> Option<String> {
    (!value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control))
        .then(|| value.to_owned())
}

/// The state file of `sherlockos-update aur check`.
pub fn parse_state(text: &str) -> State {
    let mut state = State::default();
    for line in text.lines().take(MOST_LINES) {
        let mut words = line.split(' ');
        let first = words.next().unwrap_or_default();
        let pairs = || {
            line.split(' ')
                .skip(1)
                .filter_map(|w| w.split_once('='))
                .collect::<Vec<_>>()
        };
        let get = |pairs: &[(&str, &str)], key: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .and_then(|(_, v)| clean(v))
        };
        match first {
            "package" => {
                let pairs = pairs();
                let (Some(name), Some(installed), Some(version), Some(base)) = (
                    get(&pairs, "name"),
                    get(&pairs, "installed"),
                    get(&pairs, "version"),
                    get(&pairs, "base"),
                ) else {
                    continue;
                };
                let flags = get(&pairs, "flags").unwrap_or_default();
                let flag = |f: &str| flags.split(',').any(|x| x == f);
                state.packages.push(Package {
                    name,
                    installed,
                    version,
                    base,
                    maintainer: get(&pairs, "maintainer").filter(|m| m != "-"),
                    previous: flag("maintainer-changed")
                        .then(|| get(&pairs, "previous"))
                        .flatten(),
                    commit: get(&pairs, "commit"),
                    new_hosts: get(&pairs, "newhosts")
                        .map(|h| h.split(',').take(10).map(str::to_owned).collect())
                        .unwrap_or_default(),
                    out_of_date: flag("outofdate"),
                    history_missing: flag("history-missing"),
                    diff_cut: flag("diff-cut"),
                    diff_missing: flag("diff-missing"),
                });
            }
            "current" => state.current += 1,
            "unknown" => {
                if let Some(name) = get(&pairs(), "name") {
                    state.unknown.push(name);
                }
            }
            _ => {
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                match key {
                    "result" => {
                        state.outcome = match value {
                            "none" => Some(Outcome::None),
                            "up-to-date" => Some(Outcome::UpToDate),
                            "available" => Some(Outcome::Available),
                            "offline" => Some(Outcome::Offline),
                            "rate-limited" => Some(Outcome::RateLimited),
                            "error" => Some(Outcome::Error),
                            _ => None,
                        }
                    }
                    "checked" => state.checked = crate::updates::utc(value),
                    "helper" => state.helper = clean(value),
                    _ => {}
                }
            }
        }
    }
    state
}

/// A line of a diff, by what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A file: its name.
    File,
    /// Where a change is, `@@ … @@`.
    Hunk,
    Added,
    Removed,
    Context,
}

/// The diff of a recipe, as `git diff` writes it: a line per file named, the hunks, the lines
/// added and removed; the lines cut to a width, at most `DIFF_LINES`.
pub fn parse_diff(text: &str) -> Vec<(Kind, String)> {
    // A tab has no glyph: four spaces.
    let cut = |line: &str| {
        line.replace('\t', "    ")
            .chars()
            .take(DIFF_COLUMNS)
            .collect::<String>()
    };
    let mut lines = Vec::new();
    for line in text.lines() {
        if lines.len() >= DIFF_LINES {
            break;
        }
        let entry = if let Some(rest) = line.strip_prefix("diff --git a/") {
            let name = rest.split(" b/").next().unwrap_or(rest);
            (Kind::File, cut(name))
        } else if line.starts_with("index ")
            || line.starts_with("--- ")
            || line.starts_with("+++ ")
            || line.starts_with("new file mode")
            || line.starts_with("deleted file mode")
            || line.starts_with("similarity ")
            || line.starts_with("\\ No newline")
        {
            continue;
        } else if line.starts_with("@@") {
            (Kind::Hunk, cut(line))
        } else if line.starts_with('+') {
            (Kind::Added, cut(line))
        } else if line.starts_with('-') {
            (Kind::Removed, cut(line))
        } else {
            (Kind::Context, cut(line))
        };
        lines.push(entry);
    }
    lines
}

/// Why a plan cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The check no longer lists an update of it.
    Unknown,
    /// The recipe's repository was not reached.
    NoRecipe,
    Arch,
    /// None of its packages is installed.
    Nothing,
    /// `makepkg` or `fakeroot` is missing.
    BaseDevel,
    /// A dependency is an AUR package with its own update: that one first.
    AurFirst(String),
    /// A dependency is in the AUR and not installed.
    AurDependency(String),
    /// The system's update first: a dependency would be a partial upgrade.
    Outdated,
}

/// What `sherlockos-update aur plan` says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub base: String,
    pub refused: Option<Refusal>,
    pub version: String,
    /// The packages from the repositories it brings: name and version.
    pub dependencies: Vec<(String, String)>,
    /// Bytes downloaded for them.
    pub download: u64,
    pub keys: usize,
    pub fingerprint: Option<String>,
    pub deps_unit: Option<String>,
    pub build_unit: Option<String>,
    pub install_unit: Option<String>,
}

/// A unit's name as the plan writes them, and nothing else.
fn unit_name(value: &str, prefix: &str) -> Option<String> {
    (value.starts_with(prefix)
        && value.ends_with(".service")
        && value.len() < 256
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@-_.:\\".contains(c)))
    .then(|| value.to_owned())
}

pub fn parse_plan(text: &str) -> Plan {
    let mut plan = Plan::default();
    let mut refused = None;
    let (mut first, mut dependency) = (String::new(), String::new());
    for line in text.lines().take(MOST_LINES) {
        if let Some(rest) = line.strip_prefix("install ") {
            let words: Vec<&str> = rest.split(' ').collect();
            if let [_, name, version, _] = words.as_slice() {
                plan.dependencies
                    .push(((*name).to_owned(), (*version).to_owned()));
            }
            continue;
        }
        if line.starts_with("key ") {
            plan.keys += 1;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "base" => plan.base = clean(value).unwrap_or_default(),
            "version" => plan.version = clean(value).unwrap_or_default(),
            "refused" => refused = Some(value.to_owned()),
            "first" => first = value.to_owned(),
            "dependency" => dependency = value.to_owned(),
            "download" => plan.download = value.parse().unwrap_or(0),
            "fingerprint" => {
                plan.fingerprint = (value.len() == 16
                    && value.chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| value.to_owned())
            }
            "deps_unit" => plan.deps_unit = unit_name(value, "sherlockos-aur@deps-"),
            "build_unit" => plan.build_unit = unit_name(value, "sherlockos-aur-build@"),
            "install_unit" => plan.install_unit = unit_name(value, "sherlockos-aur@install-"),
            _ => {}
        }
    }
    plan.refused = refused.map(|r| match r.as_str() {
        "unknown" => Refusal::Unknown,
        "no-recipe" => Refusal::NoRecipe,
        "arch" => Refusal::Arch,
        "nothing" => Refusal::Nothing,
        "base-devel" => Refusal::BaseDevel,
        "aur-first" => Refusal::AurFirst(first.clone()),
        "aur-dependency" => Refusal::AurDependency(dependency.clone()),
        _ => Refusal::Outdated,
    });
    // Without its units, a plan cannot be applied.
    if plan.refused.is_none() && (plan.build_unit.is_none() || plan.install_unit.is_none()) {
        plan.refused = Some(Refusal::NoRecipe);
    }
    plan
}

/// Where an update of a base is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// The plan is being made.
    Planning,
    /// The plan, shown: what it brings, the confirmation.
    Planned(Plan),
    /// The dependencies from the repositories, by root's unit.
    Dependencies(Plan),
    /// The build, by the user's unit.
    Building(Plan),
    /// The install, by root's unit.
    Installing(Plan),
    Done,
    Failed(Failure),
}

/// Why an update stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The plan could not be made.
    Plan,
    /// polkit said no, or its window was dismissed; or systemd did not start the unit.
    Refused,
    Dependencies(String),
    Build(String),
    Install(String),
}

/// A key of a `key=value` file.
fn value_of(text: &str, key: &str) -> Option<String> {
    text.lines()
        .take(64)
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| *k == key)
        .map(|(_, v)| v.chars().take(300).collect())
        .last()
}

/// What the units say of the stage under way: the next stage, or the same.
pub fn progress(paths: &Paths, stage: &Stage) -> Stage {
    match stage {
        Stage::Dependencies(plan) | Stage::Installing(plan) => {
            let install = matches!(stage, Stage::Installing(_));
            let unit = match install {
                true => plan.install_unit.as_deref(),
                false => plan.deps_unit.as_deref(),
            }
            .unwrap_or_default();
            let fingerprint = unit
                .rsplit('-')
                .next()
                .unwrap_or_default()
                .trim_end_matches(".service");
            let run = std::fs::read_to_string(&paths.run).unwrap_or_default();
            let ours = value_of(&run, "base").as_deref() == Some(plan.base.as_str())
                && value_of(&run, "action").as_deref()
                    == Some(if install { "install" } else { "deps" })
                && value_of(&run, "fingerprint").as_deref() == Some(fingerprint);
            let failure = |reason: String| match install {
                true => Failure::Install(reason),
                false => Failure::Dependencies(reason),
            };
            match value_of(&run, "result").as_deref() {
                Some("done") if ours => match install {
                    true => Stage::Done,
                    false => Stage::Building(plan.clone()),
                },
                Some("failed") if ours => {
                    Stage::Failed(failure(value_of(&run, "reason").unwrap_or_default()))
                }
                // The unit failed before it wrote anything.
                _ if unit_state(paths, false, unit) == "failed" => {
                    Stage::Failed(failure(String::new()))
                }
                _ => stage.clone(),
            }
        }
        Stage::Building(plan) => {
            let status = std::fs::read_to_string(paths.cache.join(&plan.base).join("status"))
                .unwrap_or_default();
            let ours = value_of(&status, "fingerprint") == plan.fingerprint;
            match value_of(&status, "result").as_deref() {
                Some("built") if ours => Stage::Installing(plan.clone()),
                Some("failed") if ours => Stage::Failed(Failure::Build(
                    value_of(&status, "reason").unwrap_or_default(),
                )),
                _ if unit_state(paths, true, plan.build_unit.as_deref().unwrap_or_default())
                    == "failed" =>
                {
                    Stage::Failed(Failure::Build(String::new()))
                }
                _ => stage.clone(),
            }
        }
        _ => stage.clone(),
    }
}

/// The unit to start for a stage, and whether it is the user's.
pub fn unit_of(stage: &Stage) -> Option<(bool, String)> {
    match stage {
        Stage::Dependencies(plan) => plan.deps_unit.clone().map(|u| (false, u)),
        Stage::Building(plan) => plan.build_unit.clone().map(|u| (true, u)),
        Stage::Installing(plan) => plan.install_unit.clone().map(|u| (false, u)),
        _ => None,
    }
}

/// The first stage after the confirmation: the dependencies when there are some.
pub fn first_stage(plan: Plan) -> Stage {
    match plan.deps_unit.is_some() && !plan.dependencies.is_empty() {
        true => Stage::Dependencies(plan),
        false => Stage::Building(plan),
    }
}

fn run(program: &OsString, args: &[&str]) -> Option<(Option<i32>, String)> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| tracing::warn!(%error, ?args, "not started"))
        .ok()?;
    let out =
        String::from_utf8_lossy(&output.stdout[..output.stdout.len().min(1 << 20)]).into_owned();
    Some((output.status.code(), out))
}

/// `systemctl [--user] is-active UNIT`.
fn unit_state(paths: &Paths, user: bool, unit: &str) -> String {
    let mut args = vec!["is-active", unit];
    if user {
        args.insert(0, "--user");
    }
    run(&paths.systemctl, &args)
        .map(|(_, out)| out.trim().to_owned())
        .unwrap_or_default()
}

/// Starts the unit, without waiting for its end: root's ask the administrator's password first.
pub fn start(paths: &Paths, user: bool, unit: &str) -> bool {
    let mut args = vec!["start", "--no-block", unit];
    if user {
        args.insert(0, "--user");
    }
    matches!(run(&paths.systemctl, &args), Some((Some(0), _)))
}

/// The plan of the base's update, as the user.
pub fn plan(paths: &Paths, base: &str) -> Option<Plan> {
    match run(&paths.program, &["aur", "plan", base])? {
        (Some(0), out) => Some(parse_plan(&out)),
        _ => None,
    }
}

/// The check, asked now: false when it could not run.
pub fn check_now(paths: &Paths) -> bool {
    matches!(
        run(&paths.program, &["aur", "check", "--now"]),
        Some((Some(0 | 10 | 69 | 75), _))
    )
}

pub fn read(paths: &Paths) -> Option<State> {
    let text = std::fs::read(&paths.state).ok()?;
    let text = String::from_utf8_lossy(&text[..text.len().min(1 << 20)]).into_owned();
    let mut state = parse_state(&text);
    let automatic = std::fs::read(&paths.automatic).unwrap_or_default();
    state.waiting = parse_automatic(&String::from_utf8_lossy(
        &automatic[..automatic.len().min(1 << 20)],
    ));
    Some(state)
}

/// The diff the check left for the base.
pub fn read_diff(paths: &Paths, base: &str) -> Vec<(Kind, String)> {
    let path: &Path = &paths.cache.join(base).join("diff");
    let text = std::fs::read(path).unwrap_or_default();
    parse_diff(&String::from_utf8_lossy(&text[..text.len().min(1 << 20)]))
}

/// The section's view: the state read, the diff open, the update under way.
#[derive(Debug, Default)]
pub struct View {
    pub paths: Paths,
    pub read: Option<State>,
    /// The base whose diff is shown, and its lines.
    pub open: Option<(String, Vec<(Kind, String)>)>,
    /// The update of one base: where it is.
    pub flow: Option<(String, Stage)>,
    /// « J'ai lu les changements du nouveau mainteneur », for the flow's base.
    pub acknowledged: bool,
    pub checking: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Tick,
    Read(Box<Option<State>>),
    /// Shows or hides a base's diff.
    Toggle(String),
    Diff(String, Vec<(Kind, String)>),
    Acknowledge(bool),
    /// « Mettre à jour… »: the plan.
    Plan(String),
    Planned(String, Option<Box<Plan>>),
    /// « Construire et installer »: the stages, one after the other.
    Confirm,
    Cancel,
    /// A stage's unit started, or refused.
    Started(bool),
    /// The stage read again.
    Progress(Box<Stage>),
    Check,
    Checked(bool),
}

impl View {
    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Tick => {
                let paths = self.paths.clone();
                let read = Task::perform(async move { read(&paths) }, |r| Msg::Read(Box::new(r)));
                let Some((_, stage)) = &self.flow else {
                    return read;
                };
                if unit_of(stage).is_none() {
                    return read;
                }
                let (paths, stage) = (self.paths.clone(), stage.clone());
                let next = Task::perform(async move { progress(&paths, &stage) }, |s| {
                    Msg::Progress(Box::new(s))
                });
                return Task::batch([read, next]);
            }
            Msg::Read(read) => self.read = *read,
            Msg::Toggle(base) => {
                if self.open.as_ref().is_some_and(|(open, _)| *open == base) {
                    self.open = None;
                    return Task::none();
                }
                self.open = Some((base.clone(), Vec::new()));
                let paths = self.paths.clone();
                return Task::perform(
                    async move {
                        let lines = read_diff(&paths, &base);
                        (base, lines)
                    },
                    |(base, lines)| Msg::Diff(base, lines),
                );
            }
            Msg::Diff(base, lines) => {
                if self.open.as_ref().is_some_and(|(open, _)| *open == base) {
                    self.open = Some((base, lines));
                }
            }
            Msg::Acknowledge(on) => self.acknowledged = on,
            Msg::Plan(base) => {
                if self.busy() {
                    return Task::none();
                }
                self.acknowledged = false;
                self.flow = Some((base.clone(), Stage::Planning));
                let paths = self.paths.clone();
                return Task::perform(
                    async move {
                        let plan = plan(&paths, &base).map(Box::new);
                        (base, plan)
                    },
                    |(base, plan)| Msg::Planned(base, plan),
                );
            }
            Msg::Planned(base, plan) => {
                if self
                    .flow
                    .as_ref()
                    .is_some_and(|(b, s)| *b == base && *s == Stage::Planning)
                {
                    let stage = match plan {
                        Some(plan) => Stage::Planned(*plan),
                        None => Stage::Failed(Failure::Plan),
                    };
                    self.flow = Some((base, stage));
                }
            }
            Msg::Confirm => {
                let Some((base, Stage::Planned(plan))) = &self.flow else {
                    return Task::none();
                };
                let changed = self
                    .read
                    .as_ref()
                    .and_then(|s| s.packages.iter().find(|p| p.base == *base))
                    .is_some_and(Package::maintainer_changed);
                if plan.refused.is_some() || (changed && !self.acknowledged) {
                    return Task::none();
                }
                let stage = first_stage(plan.clone());
                self.flow = Some((base.clone(), stage));
                return self.start_stage();
            }
            Msg::Cancel => {
                if !self.running() {
                    self.flow = None;
                    self.acknowledged = false;
                }
            }
            Msg::Started(ok) => {
                if !ok && let Some((_, stage)) = &mut self.flow {
                    *stage = Stage::Failed(Failure::Refused);
                }
            }
            Msg::Progress(next) => {
                let Some((_, stage)) = &mut self.flow else {
                    return Task::none();
                };
                // Only a stage under way moves; the same stage read again changes nothing.
                if unit_of(stage).is_none() || *stage == *next {
                    return Task::none();
                }
                *stage = *next;
                if matches!(stage, Stage::Done) {
                    return self.update(Msg::Check);
                }
                return self.start_stage();
            }
            Msg::Check => {
                if self.checking {
                    return Task::none();
                }
                self.checking = true;
                let paths = self.paths.clone();
                return Task::perform(async move { check_now(&paths) }, Msg::Checked);
            }
            Msg::Checked(_) => {
                self.checking = false;
                return self.update(Msg::Tick);
            }
        }
        Task::none()
    }

    /// Starts the unit of the stage under way.
    fn start_stage(&self) -> Task<Msg> {
        let Some((user, unit)) = self.flow.as_ref().and_then(|(_, s)| unit_of(s)) else {
            return Task::none();
        };
        let paths = self.paths.clone();
        Task::perform(async move { start(&paths, user, &unit) }, Msg::Started)
    }

    /// A unit runs: nothing else is asked meanwhile.
    pub fn running(&self) -> bool {
        self.flow
            .as_ref()
            .is_some_and(|(_, s)| unit_of(s).is_some())
    }

    /// A plan is made or a unit runs.
    pub fn busy(&self) -> bool {
        self.running()
            || self
                .flow
                .as_ref()
                .is_some_and(|(_, s)| *s == Stage::Planning)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = "checked=2026-12-14T09:00:00Z\ntried=2026-12-14T09:00:00Z\nresult=available\ncount=2\nhelper=yay\n\
package name=claude-desktop installed=1.0-1 version=1.1-1 base=claude-desktop maintainer=alice flags=- commit=0123456789012345678901234567890123456789 newhosts=evil.example.net\n\
package name=libthing installed=1.0-1 version=1.1-1 base=libthing maintainer=mallory flags=maintainer-changed,outofdate previous=alice commit=0123456789012345678901234567890123456789\n\
package name=orphaned installed=1-1 version=2-1 base=orphaned maintainer=- flags=orphan,history-missing\n\
current name=yay-bin installed=12.4-1 base=yay-bin maintainer=bob flags=-\n\
unknown name=oldlib installed=2.0-1\n";

    #[test]
    fn the_state_of_the_check_is_read() {
        let state = parse_state(STATE);
        assert_eq!(state.outcome, Some(Outcome::Available));
        assert!(state.checked.is_some());
        assert_eq!(state.helper.as_deref(), Some("yay"));
        assert_eq!(state.packages.len(), 3);
        assert_eq!(state.current, 1);
        assert_eq!(state.unknown, ["oldlib"]);
        let claude = &state.packages[0];
        assert_eq!(
            (claude.installed.as_str(), claude.version.as_str()),
            ("1.0-1", "1.1-1")
        );
        assert_eq!(claude.new_hosts, ["evil.example.net"]);
        assert!(!claude.maintainer_changed() && !claude.orphan());
        let changed = &state.packages[1];
        assert!(changed.maintainer_changed() && changed.out_of_date);
        assert_eq!(changed.previous.as_deref(), Some("alice"));
        let orphan = &state.packages[2];
        assert!(orphan.orphan() && orphan.history_missing && orphan.commit.is_none());
        // A line without its fields is left out.
        assert!(parse_state("package name=x\n").packages.is_empty());
    }

    #[test]
    fn what_the_automatic_option_left_is_read() {
        let waiting = parse_automatic(
            "checked=2026-12-14T05:00:00Z\nupdated base=yay-bin version=12.5-1\n\
             waiting base=libthing version=2.2-1 reason=maintainer\nwaiting base=x version=1-1\n",
        );
        assert_eq!(
            waiting,
            [(
                "libthing".to_owned(),
                "2.2-1".to_owned(),
                Waiting::Maintainer
            )]
        );
    }

    #[test]
    fn a_diff_is_read_by_kinds() {
        let diff = "diff --git a/PKGBUILD b/PKGBUILD\nindex 1..2 100644\n--- a/PKGBUILD\n+++ b/PKGBUILD\n\
@@ -1,3 +1,3 @@\n pkgname=x\n-pkgver=1.0\n+pkgver=1.1\n";
        let lines = parse_diff(diff);
        let kinds: Vec<Kind> = lines.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            kinds,
            [
                Kind::File,
                Kind::Hunk,
                Kind::Context,
                Kind::Removed,
                Kind::Added
            ]
        );
        assert_eq!(lines[0].1, "PKGBUILD");
        let long = format!("+{}\n", "x".repeat(500)).repeat(DIFF_LINES + 10);
        let lines = parse_diff(&long);
        assert_eq!(lines.len(), DIFF_LINES);
        assert_eq!(lines[0].1.chars().count(), DIFF_COLUMNS);
    }

    #[test]
    fn a_plan_is_read_and_its_refusals() {
        let plan = parse_plan(
            "base=claude-desktop\ncommit=0123\nmaintainer=alice\nversion=2.0-1\npackage claude-desktop 2.0-1 x86_64\n\
dep electron33\ninstall extra electron33 33.2-1 50000\ndownload=50000\nkey ABC\nfingerprint=0123456789abcdef\n\
deps_fingerprint=fedcba9876543210\ndeps_unit=sherlockos-aur@deps-dorian-claude\\x2ddesktop-fedcba9876543210.service\n\
build_unit=sherlockos-aur-build@claude\\x2ddesktop.service\n\
install_unit=sherlockos-aur@install-dorian-claude\\x2ddesktop-0123456789abcdef.service\n",
        );
        assert_eq!(plan.refused, None);
        assert_eq!(
            plan.dependencies,
            [("electron33".to_owned(), "33.2-1".to_owned())]
        );
        assert_eq!((plan.download, plan.keys), (50000, 1));
        assert!(matches!(first_stage(plan.clone()), Stage::Dependencies(_)));
        let first = parse_plan("base=app2\nrefused=aur-first\nfirst=libthing\n");
        assert_eq!(first.refused, Some(Refusal::AurFirst("libthing".into())));
        let outdated = parse_plan("base=x\nrefused=outdated\nnewer=glibc\n");
        assert_eq!(outdated.refused, Some(Refusal::Outdated));
        // A unit of another name is not started.
        let odd = parse_plan(
            "base=x\nfingerprint=0123456789abcdef\nbuild_unit=evil.service\ninstall_unit=sherlockos-aur@install-a-b-0123456789abcdef.service\n",
        );
        assert_eq!(odd.refused, Some(Refusal::NoRecipe));
        let alone = parse_plan(
            "base=x\nfingerprint=0123456789abcdef\nbuild_unit=sherlockos-aur-build@x.service\ninstall_unit=sherlockos-aur@install-a-x-0123456789abcdef.service\n",
        );
        assert!(matches!(first_stage(alone), Stage::Building(_)));
    }
}
