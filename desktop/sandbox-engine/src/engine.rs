//! The engine (ADR 0069): sandboxes made, listed, started, stopped, frozen, snapshotted,
//! restored, cloned and removed through rootless Podman, each a microVM of `krun` when the
//! machine has KVM, a container of `crun` otherwise (said). Podman keeps the state: a sandbox is
//! the container `sbx-<name>`, its network `sbx-<name>`, its proxy `sbx-<name>-proxy`, its
//! snapshots the images `localhost/sherlockos-sandbox/<name>:<tag>`.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use sandbox_guest::client::{self, Output, Session};
use sandbox_guest::wire::{self, Request};

use crate::podman::{COMMIT, Failure, PULL, Podman, QUICK};
use crate::spec::{FOLDER_INSIDE, Network, SUSPECT_INSIDE, Spec};
use crate::{Invalid, places};

/// The labels of a sandbox's container: it is one; its spec; its key; how it is isolated.
pub const LABEL: &str = "org.sherlockos.sandbox";
pub const LABEL_SPEC: &str = "org.sherlockos.sandbox.spec";
pub const LABEL_KEY: &str = "org.sherlockos.sandbox.key";
pub const LABEL_ISOLATION: &str = "org.sherlockos.sandbox.isolation";
/// The label of a proxy's container and of a sandbox's network: the sandbox's name.
pub const LABEL_PROXY: &str = "org.sherlockos.sandbox.proxy";
pub const LABEL_NETWORK: &str = "org.sherlockos.sandbox.network";
/// A snapshot's note, in its image.
pub const LABEL_NOTE: &str = "org.sherlockos.snapshot.note";
/// The guest's port in a sandbox: not one of the user's.
pub const GUEST_PORT: u16 = wire::PORT;
/// Where the guest is, in a sandbox.
pub const GUEST_INSIDE: &str = "/.sherlockos/guest";
/// The processes a sandbox's VMM may have.
pub const PIDS: u32 = 1024;
/// The repository of a sandbox's snapshots.
pub const SNAPSHOTS: &str = "localhost/sherlockos-sandbox";
/// How long a sandbox's guest has to answer once started.
const READY_WITHIN: Duration = Duration::from_secs(30);
/// The proxy's address on a sandbox's internal network: the last of its /24.
const PROXY_HOST: u8 = 254;

/// How a sandbox is isolated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isolation {
    /// A microVM of its own, its own kernel (krun).
    MicroVm,
    /// A rootless container (crun): the system's kernel shared. Why.
    Container(Fallback),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// `/dev/kvm` missing or closed.
    NoKvm,
    /// `krun` not installed.
    NoKrun,
}

impl Isolation {
    pub fn label(self) -> &'static str {
        match self {
            Self::MicroVm => "microvm",
            Self::Container(Fallback::NoKvm) => "container-nokvm",
            Self::Container(Fallback::NoKrun) => "container-nokrun",
        }
    }

    pub fn from_label(label: &str) -> Self {
        match label {
            "container-nokvm" => Self::Container(Fallback::NoKvm),
            "container-nokrun" => Self::Container(Fallback::NoKrun),
            _ => Self::MicroVm,
        }
    }

    fn runtime(self) -> &'static str {
        match self {
            Self::MicroVm => "krun",
            Self::Container(_) => "crun",
        }
    }
}

/// Whether sandboxes can be made here, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    Ready(Isolation),
    NoPodman,
    NoGuest,
    NoSubuid,
}

/// A sandbox's state, as Podman says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    /// « Figé »: paused, its memory kept.
    Frozen,
    Stopped,
    Created,
    Other,
}

/// A sandbox, as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sandbox {
    pub id: String,
    pub spec: Spec,
    pub state: State,
    pub isolation: Isolation,
    /// Each port of the sandbox and the host's port it is published on (`127.0.0.1`).
    pub ports: Vec<(u16, u16)>,
    /// When it was made and started, in seconds since 1970.
    pub created: i64,
    pub started: i64,
    /// What it wrote on its disk, when asked (`list(true)`).
    pub disk: Option<u64>,
    key: String,
}

impl Sandbox {
    pub fn name(&self) -> &str {
        &self.spec.name
    }

    /// The host's port of one of its ports.
    pub fn host_port(&self, port: u16) -> Option<u16> {
        self.ports.iter().find(|(p, _)| *p == port).map(|(_, h)| *h)
    }

    /// Its disk over its limit.
    pub fn disk_full(&self) -> bool {
        self.disk
            .is_some_and(|used| used > u64::from(self.spec.disk_gib) << 30)
    }

    /// Where its guest answers, and its key.
    fn guest(&self) -> Result<(SocketAddr, &[u8]), Failure> {
        if self.state != State::Running {
            return Err(Failure::State);
        }
        let port = self
            .host_port(wire::PORT)
            .ok_or_else(|| Failure::Guest("no published port".into()))?;
        Ok((
            SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            self.key.as_bytes(),
        ))
    }
}

/// A snapshot of a sandbox's disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub tag: String,
    pub reference: String,
    pub created: i64,
    pub note: String,
    pub size: u64,
}

/// What a sandbox used when last read: its CPU time, its memory (the VMM's, the VM's RAM
/// touched in it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub cpu_usec: u64,
    pub memory: u64,
    pub at: Instant,
}

impl Usage {
    /// The CPU used between two reads, in percent of one processor.
    pub fn cpu_percent(&self, before: &Usage) -> f32 {
        let micros = self.at.saturating_duration_since(before.at).as_micros() as f64;
        if micros <= 0.0 {
            return 0.0;
        }
        (self.cpu_usec.saturating_sub(before.cpu_usec) as f64 / micros * 100.0) as f32
    }
}

/// A step of a creation, said while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Pulling,
    Network,
    Creating,
    Starting,
}

/// The engine, and where it finds what it drives.
#[derive(Debug, Clone)]
pub struct Engine {
    pub podman: Podman,
    pub guest: PathBuf,
    pub kvm: PathBuf,
    pub krun: PathBuf,
    pub subuid: PathBuf,
    pub user: String,
    pub uid: u32,
    pub home: PathBuf,
    /// The proxy's empty root, kept here.
    pub data: PathBuf,
    pub cgroups: PathBuf,
    /// Podman may make cgroups: the limits of CPU, memory and processes, and « Figer ». Off
    /// only where it cannot (`SHERLOCKOS_SANDBOX_CGROUPS=0`: a container without the memory
    /// controller, the CI's own); the VM is still bounded by its size.
    pub limits: bool,
}

impl Engine {
    /// The engine of the session: the system's Podman and guest, the user's folders. Each can
    /// be changed by a variable (`SHERLOCKOS_SANDBOX_PODMAN`, `SHERLOCKOS_SANDBOX_GUEST`): the
    /// tests and the CI's microVM.
    pub fn system() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let home = var("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from);
        let data = var("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
        // SAFETY: getuid cannot fail and reads nothing.
        let uid = unsafe { libc::getuid() };
        Self {
            podman: Podman::new(
                var("SHERLOCKOS_SANDBOX_PODMAN")
                    .map_or_else(|| PathBuf::from("/usr/bin/podman"), PathBuf::from),
            ),
            guest: var("SHERLOCKOS_SANDBOX_GUEST").map_or_else(default_guest, PathBuf::from),
            kvm: PathBuf::from("/dev/kvm"),
            krun: PathBuf::from("/usr/bin/krun"),
            subuid: PathBuf::from("/etc/subuid"),
            user: var("USER")
                .and_then(|u| u.into_string().ok())
                .unwrap_or_default(),
            uid,
            home,
            data: data.join("sherlockos/sandboxes"),
            cgroups: PathBuf::from("/sys/fs/cgroup"),
            limits: var("SHERLOCKOS_SANDBOX_CGROUPS").is_none_or(|v| v != "0"),
        }
    }

    /// How sandboxes are isolated here.
    pub fn isolation(&self) -> Isolation {
        if !self.krun.exists() {
            return Isolation::Container(Fallback::NoKrun);
        }
        let kvm = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.kvm);
        match kvm {
            Ok(_) => Isolation::MicroVm,
            Err(_) => Isolation::Container(Fallback::NoKvm),
        }
    }

    /// Whether sandboxes can be made: Podman, the guest, the account's `subuid` range.
    pub fn readiness(&self) -> Readiness {
        if !self.podman.program.exists() {
            return Readiness::NoPodman;
        }
        if !self.guest.exists() {
            return Readiness::NoGuest;
        }
        if self.uid != 0 && !has_subuid(&self.subuid, &self.user, self.uid) {
            return Readiness::NoSubuid;
        }
        Readiness::Ready(self.isolation())
    }

    fn ready(&self) -> Result<Isolation, Failure> {
        match self.readiness() {
            Readiness::Ready(isolation) => Ok(isolation),
            Readiness::NoPodman => Err(Failure::PodmanMissing),
            Readiness::NoGuest => Err(Failure::GuestMissing),
            Readiness::NoSubuid => Err(Failure::NoSubuid),
        }
    }

    /// Every sandbox, with what each wrote on its disk when `sizes` (slower).
    pub fn list(&self, sizes: bool) -> Result<Vec<Sandbox>, Failure> {
        let mut args = vec!["ps", "-a", "--format", "json", "--filter"];
        let filter = format!("label={LABEL}");
        args.push(&filter);
        if sizes {
            args.push("--size");
        }
        let answer = self.podman.run(&args, QUICK)?;
        let mut sandboxes = parse_list(&answer);
        sandboxes.sort_by(|a, b| a.spec.name.cmp(&b.spec.name));
        Ok(sandboxes)
    }

    pub fn get(&self, name: &str) -> Result<Sandbox, Failure> {
        self.list(false)?
            .into_iter()
            .find(|s| s.spec.name == name)
            .ok_or_else(|| Failure::NotFound(name.to_owned()))
    }

    /// Makes the sandbox and starts it; `step` is told each step.
    pub fn create(&self, spec: &Spec, step: &mut dyn FnMut(Step)) -> Result<Sandbox, Failure> {
        let isolation = self.ready()?;
        let mut spec = spec.clone();
        spec.check().map_err(Failure::Invalid)?;
        if let Some(folder) = &mut spec.folder {
            folder.host = places::check(&folder.host, &self.home).map_err(Failure::Folder)?;
        }
        if self.exists(&container(&spec.name))? {
            return Err(Failure::Exists(spec.name.clone()));
        }
        if !self.exists_image(spec.runs())? {
            step(Step::Pulling);
            self.podman.run(&["pull", "-q", spec.runs()], PULL)?;
        }
        let service = match spec.run_image_command {
            true => self.image_command(spec.runs())?,
            false => Vec::new(),
        };
        step(Step::Network);
        let proxy = self.make_network(&spec)?;
        step(Step::Creating);
        let key = new_key()?;
        let args = create_args(
            &spec,
            isolation,
            &key,
            &self.guest,
            proxy,
            &service,
            self.limits,
        );
        if let Err(e) = self.podman.run(&args, QUICK) {
            self.drop_network(&spec.name);
            return Err(e);
        }
        step(Step::Starting);
        self.start(&spec.name)?;
        self.get(&spec.name)
    }

    /// Starts a stopped sandbox (its proxy first), and waits for its guest.
    pub fn start(&self, name: &str) -> Result<(), Failure> {
        if self.exists(&proxy(name))? {
            self.podman.run(&["start", &proxy(name)], QUICK)?;
        }
        self.podman.run(&["start", &container(name)], QUICK)?;
        self.wait_guest(name)
    }

    /// Waits until the sandbox's guest answers a command.
    pub fn wait_guest(&self, name: &str) -> Result<(), Failure> {
        let deadline = Instant::now() + READY_WITHIN;
        let mut last = Failure::Guest("not started".into());
        while Instant::now() < deadline {
            match self.get(name) {
                Ok(sandbox) if sandbox.state == State::Running => {
                    let (addr, key) = sandbox.guest()?;
                    let ready = client::run(
                        addr,
                        key,
                        &Request {
                            argv: vec!["/bin/sh".into(), "-c".into(), "true".into()],
                            ..Request::default()
                        },
                        b"",
                        64,
                        Duration::from_secs(5),
                    );
                    match ready {
                        Ok(output) if output.status.is_some() => return Ok(()),
                        Ok(_) => last = Failure::Guest("no answer".into()),
                        Err(e) => last = Failure::Guest(e.to_string()),
                    }
                }
                Ok(_) => last = Failure::State,
                Err(e) => return Err(e),
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err(last)
    }

    /// Stops it (its VM powered off), its proxy with it. A throwaway sandbox is deleted then.
    pub fn stop(&self, name: &str) -> Result<(), Failure> {
        let sandbox = self.get(name)?;
        if sandbox.state == State::Frozen {
            self.podman.run(&["unpause", &container(name)], QUICK)?;
        }
        self.podman
            .run(&["stop", "-t", "3", &container(name)], QUICK)?;
        if self.exists(&proxy(name))? {
            let _ = self.podman.run(&["stop", "-t", "1", &proxy(name)], QUICK);
        }
        if sandbox.spec.throwaway {
            self.remove(name)?;
        }
        Ok(())
    }

    /// « Figer »: the VM paused, its memory kept; and thawed.
    pub fn freeze(&self, name: &str) -> Result<(), Failure> {
        self.podman.run(&["pause", &container(name)], QUICK)?;
        Ok(())
    }

    pub fn thaw(&self, name: &str) -> Result<(), Failure> {
        self.podman.run(&["unpause", &container(name)], QUICK)?;
        Ok(())
    }

    /// Deletes it whole: its container, proxy, network and snapshots.
    pub fn remove(&self, name: &str) -> Result<(), Failure> {
        let _ = self
            .podman
            .run(&["rm", "-f", "-t", "1", &container(name)], QUICK)?;
        self.drop_network(name);
        for snapshot in self.snapshots_any(name)? {
            let _ = self.podman.run(&["rmi", "-f", &snapshot], QUICK);
        }
        Ok(())
    }

    /// A snapshot of its disk, with a note: the VM paused meanwhile.
    pub fn snapshot(&self, name: &str, note: &str) -> Result<Snapshot, Failure> {
        let sandbox = self.get(name)?;
        let taken = self.snapshots(name)?;
        let now = now();
        let mut tag = format!("s{now}");
        let mut n = 2;
        while taken.iter().any(|s| s.tag == tag) {
            tag = format!("s{now}-{n}");
            n += 1;
        }
        let reference = format!("{SNAPSHOTS}/{name}:{tag}");
        self.commit(&sandbox, &reference, note)?;
        self.snapshots(name)?
            .into_iter()
            .find(|s| s.tag == tag)
            .ok_or_else(|| Failure::Refused("snapshot not listed".into()))
    }

    fn commit(&self, sandbox: &Sandbox, reference: &str, note: &str) -> Result<(), Failure> {
        let change = format!("LABEL {LABEL_NOTE}=\"{}\"", clean_note(note));
        // Paused while it is copied, so the disk is whole; without cgroups it cannot be.
        let pause = match sandbox.state {
            State::Running if self.limits => "--pause=true",
            _ => "--pause=false",
        };
        self.podman.run(
            &[
                "commit",
                "-q",
                pause,
                "--change",
                &change,
                &container(&sandbox.spec.name),
                reference,
            ],
            COMMIT,
        )?;
        Ok(())
    }

    /// Its snapshots, the latest first.
    pub fn snapshots(&self, name: &str) -> Result<Vec<Snapshot>, Failure> {
        let filter = format!("reference={SNAPSHOTS}/{name}");
        let answer = self
            .podman
            .run(&["images", "--format", "json", "--filter", &filter], QUICK)?;
        let mut snapshots: Vec<Snapshot> = parse_images(&answer, name)
            .into_iter()
            .filter(|s| s.tag.starts_with('s'))
            .collect();
        snapshots.sort_by(|a, b| b.created.cmp(&a.created).then(b.tag.cmp(&a.tag)));
        Ok(snapshots)
    }

    /// Every image of its repository, inner ones too.
    fn snapshots_any(&self, name: &str) -> Result<Vec<String>, Failure> {
        let filter = format!("reference={SNAPSHOTS}/{name}");
        let answer = self
            .podman
            .run(&["images", "--format", "json", "--filter", &filter], QUICK)?;
        Ok(parse_images(&answer, name)
            .into_iter()
            .map(|s| s.reference)
            .collect())
    }

    /// Makes it again from one of its snapshots: its files as they were, the VM started anew
    /// when it ran.
    pub fn restore(&self, name: &str, tag: &str) -> Result<(), Failure> {
        let sandbox = self.get(name)?;
        let snapshot = self
            .snapshots(name)?
            .into_iter()
            .find(|s| s.tag == tag)
            .ok_or_else(|| Failure::NotFound(tag.to_owned()))?;
        let mut spec = sandbox.spec.clone();
        spec.base = Some(snapshot.reference);
        self.rebuild(&sandbox, spec)
    }

    /// Changes its settings (resources, network, folder, ports, lifetime), its disk kept.
    pub fn change(&self, name: &str, mut spec: Spec) -> Result<(), Failure> {
        let sandbox = self.get(name)?;
        spec.name = name.to_owned();
        spec.check().map_err(Failure::Invalid)?;
        if let Some(folder) = &mut spec.folder {
            folder.host = places::check(&folder.host, &self.home).map_err(Failure::Folder)?;
        }
        let reference = format!("{SNAPSHOTS}/{name}:disk-{}", now());
        self.commit(&sandbox, &reference, "")?;
        let old = sandbox.spec.runs().to_owned();
        spec.base = Some(reference);
        self.rebuild(&sandbox, spec)?;
        // The disk it ran before, when it was one of these, is the new one's parent now.
        if old.contains(":disk-") {
            let _ = self.podman.run(&["rmi", &old], QUICK);
        }
        Ok(())
    }

    /// The container made again with `spec`: its network and proxy too, when they change.
    fn rebuild(&self, sandbox: &Sandbox, spec: Spec) -> Result<(), Failure> {
        let isolation = self.ready()?;
        let name = sandbox.spec.name.clone();
        let was_running = matches!(sandbox.state, State::Running | State::Frozen);
        let service = match spec.run_image_command {
            true => self.image_command(&spec.image)?,
            false => Vec::new(),
        };
        self.podman
            .run(&["rm", "-f", "-t", "1", &container(&name)], QUICK)?;
        self.drop_network(&name);
        let proxy = self.make_network(&spec)?;
        let key = new_key()?;
        self.podman.run(
            &create_args(
                &spec,
                isolation,
                &key,
                &self.guest,
                proxy,
                &service,
                self.limits,
            ),
            QUICK,
        )?;
        match was_running {
            true => self.start(&name),
            false => Ok(()),
        }
    }

    /// A new sandbox from one of its snapshots, or from its disk now.
    pub fn clone_to(
        &self,
        name: &str,
        new_name: &str,
        tag: Option<&str>,
    ) -> Result<Sandbox, Failure> {
        let sandbox = self.get(name)?;
        let from = match tag {
            Some(tag) => {
                self.snapshots(name)?
                    .into_iter()
                    .find(|s| s.tag == tag)
                    .ok_or_else(|| Failure::NotFound(tag.to_owned()))?
                    .reference
            }
            None => self.snapshot(name, "")?.reference,
        };
        let mut spec = sandbox.spec.clone();
        spec.name = new_name.to_owned();
        spec.check().map_err(Failure::Invalid)?;
        let origin = format!("{SNAPSHOTS}/{new_name}:origin");
        self.podman.run(&["tag", &from, &origin], QUICK)?;
        spec.base = Some(origin);
        self.create(&spec, &mut |_| {})
    }

    /// Runs a command with pipes and gathers its output (the CLI's `run`, Sherlock's tools).
    pub fn run(
        &self,
        name: &str,
        request: &Request,
        input: &[u8],
        limit: usize,
        timeout: Duration,
    ) -> Result<Output, Failure> {
        let sandbox = self.get(name)?;
        let (addr, key) = sandbox.guest()?;
        client::run(addr, key, request, input, limit, timeout)
            .map_err(|e| Failure::Guest(e.to_string()))
    }

    /// Opens a command, a terminal's shell among them: its output read as it comes.
    pub fn session(&self, name: &str, request: &Request) -> Result<Session, Failure> {
        let sandbox = self.get(name)?;
        let (addr, key) = sandbox.guest()?;
        Session::open(addr, key, request).map_err(|e| Failure::Guest(e.to_string()))
    }

    /// Copies a file of the machine into `/suspect`: a copy, never a share.
    pub fn copy_in(&self, name: &str, file: &Path) -> Result<String, Failure> {
        let file_name = file
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.starts_with('-'))
            .ok_or_else(|| Failure::Io("not a file name".into()))?;
        if !file.is_file() {
            return Err(Failure::Io(format!("{} is not a file", file.display())));
        }
        let made = self.run(
            name,
            &Request {
                argv: vec!["mkdir".into(), "-p".into(), SUSPECT_INSIDE.into()],
                ..Request::default()
            },
            b"",
            1024,
            Duration::from_secs(10),
        )?;
        if made.status.map(|s| s.code()) != Some(0) {
            return Err(Failure::Guest(
                String::from_utf8_lossy(&made.stderr).into_owned(),
            ));
        }
        let inside = format!("{SUSPECT_INSIDE}/{file_name}");
        let source = file.to_string_lossy().into_owned();
        let target = format!("{}:{inside}", container(name));
        self.podman.run(&["cp", "--", &source, &target], QUICK)?;
        Ok(inside)
    }

    /// What it uses now, read from its cgroup.
    pub fn usage(&self, name: &str) -> Option<Usage> {
        let answer = self
            .podman
            .run(
                &[
                    "inspect",
                    "--format",
                    "{{.State.CgroupPath}}",
                    &container(name),
                ],
                QUICK,
            )
            .ok()?;
        read_usage(&self.cgroups, answer.trim())
    }

    /// Stops the sandboxes whose disk is over their limit (a soft limit, ADR 0069): their
    /// names.
    pub fn enforce_disks(&self, sandboxes: &[Sandbox]) -> Vec<String> {
        sandboxes
            .iter()
            .filter(|s| s.state == State::Running && s.disk_full())
            .filter(|s| {
                self.podman
                    .run(&["stop", "-t", "3", &container(&s.spec.name)], QUICK)
                    .is_ok()
            })
            .map(|s| s.spec.name.clone())
            .collect()
    }

    /// Takes away what sandboxes gone left: proxies, networks, a throwaway's snapshots.
    pub fn collect(&self, sandboxes: &[Sandbox]) -> Result<(), Failure> {
        let alive: Vec<&str> = sandboxes.iter().map(|s| s.spec.name.as_str()).collect();
        let filter = format!("label={LABEL_NETWORK}");
        let networks = self.podman.run(
            &[
                "network",
                "ls",
                "--format",
                "{{.Name}}",
                "--filter",
                &filter,
            ],
            QUICK,
        )?;
        for network in networks.lines().map(str::trim) {
            let Some(name) = network.strip_prefix("sbx-") else {
                continue;
            };
            if !alive.contains(&name) {
                self.drop_network(name);
            }
        }
        Ok(())
    }

    fn exists(&self, container: &str) -> Result<bool, Failure> {
        match self.podman.run(&["container", "exists", container], QUICK) {
            Ok(_) => Ok(true),
            Err(Failure::Refused(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn exists_image(&self, image: &str) -> Result<bool, Failure> {
        match self.podman.run(&["image", "exists", image], QUICK) {
            Ok(_) => Ok(true),
            Err(Failure::Refused(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The image's own command: its entrypoint, then its command.
    fn image_command(&self, image: &str) -> Result<Vec<String>, Failure> {
        let answer = self.podman.run(
            &[
                "image",
                "inspect",
                "--format",
                "{{json .Config.Entrypoint}}\n{{json .Config.Cmd}}",
                image,
            ],
            QUICK,
        )?;
        let mut command = Vec::new();
        for line in answer.lines() {
            if let Ok(Value::Array(parts)) = serde_json::from_str(line) {
                command.extend(parts.iter().filter_map(|p| p.as_str().map(str::to_owned)));
            }
        }
        Ok(command)
    }

    /// The sandbox's network, and its proxy when it has an allow-list: the proxy's address.
    fn make_network(&self, spec: &Spec) -> Result<Option<Ipv4Addr>, Failure> {
        let name = network(&spec.name);
        let label = format!("{LABEL_NETWORK}={}", spec.name);
        let mut args = vec!["network", "create", "--label", &label];
        if !matches!(spec.network, Network::Open) {
            // No route out; no name server, which would not answer for the outside anyway.
            args.extend(["--internal", "--disable-dns"]);
        }
        args.push(&name);
        self.podman.run(&args, QUICK)?;
        let Network::Allow { domains } = &spec.network else {
            return Ok(None);
        };
        let made = self.make_proxy(spec, domains);
        if made.is_err() {
            self.drop_network(&spec.name);
        }
        made.map(Some)
    }

    fn make_proxy(&self, spec: &Spec, domains: &[String]) -> Result<Ipv4Addr, Failure> {
        let subnet = self.podman.run(
            &[
                "network",
                "inspect",
                "--format",
                "{{range .Subnets}}{{.Subnet}} {{end}}",
                &network(&spec.name),
            ],
            QUICK,
        )?;
        let ip = proxy_address(&subnet)
            .ok_or_else(|| Failure::Refused(format!("no IPv4 /24 network: {subnet}")))?;
        let root = self.data.join("proxy-root");
        std::fs::create_dir_all(&root).map_err(|e| Failure::Io(e.to_string()))?;
        let mut args: Vec<String> = [
            "create",
            "--name",
            &proxy(&spec.name),
            "--label",
            &format!("{LABEL_PROXY}={}", spec.name),
            "--network",
            &format!("{}:ip={ip}", network(&spec.name)),
            "--network",
            "podman",
            "--read-only",
            "--cap-drop",
            "all",
            "--security-opt",
            "no-new-privileges",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let limits: &[&str] = match self.limits {
            true => &["--memory", "128m", "--pids-limit", "256"],
            false => &["--cgroups", "disabled"],
        };
        args.extend(limits.iter().map(|s| (*s).to_owned()));
        args.extend(
            [
                "-v",
                &format!("{}:/guest:ro", self.guest.display()),
                "--rootfs",
                &root.to_string_lossy(),
                "/guest",
                "proxy",
            ]
            .iter()
            .map(|s| (*s).to_owned()),
        );
        args.extend(domains.iter().cloned());
        self.podman.run(&args, QUICK)?;
        Ok(ip)
    }

    /// Removes its proxy and network, if there; what fails is let go (already gone).
    fn drop_network(&self, name: &str) {
        let _ = self
            .podman
            .run(&["rm", "-f", "-t", "1", &proxy(name)], QUICK);
        let _ = self
            .podman
            .run(&["network", "rm", "-f", &network(name)], QUICK);
    }
}

/// The names Podman knows a sandbox's parts by.
pub fn container(name: &str) -> String {
    format!("sbx-{name}")
}

pub fn network(name: &str) -> String {
    format!("sbx-{name}")
}

pub fn proxy(name: &str) -> String {
    format!("sbx-{name}-proxy")
}

/// `podman create`'s arguments for a sandbox: the guest as its entrypoint, its key, its
/// labels, its runtime and resources, its network, folder and ports.
pub fn create_args(
    spec: &Spec,
    isolation: Isolation,
    key: &str,
    guest: &Path,
    proxy: Option<Ipv4Addr>,
    service: &[String],
    limits: bool,
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut push = |items: &[&str]| args.extend(items.iter().map(|s| (*s).to_owned()));
    let label_spec = serde_json::to_string(spec).unwrap_or_default();
    let memory = format!("{}m", spec.memory_mib);
    let cpus = spec.cpus.to_string();
    push(&[
        "create",
        "--name",
        &container(&spec.name),
        "--hostname",
        &spec.name,
        "--label",
        &format!("{LABEL}=1"),
        "--label",
        &format!("{LABEL_SPEC}={label_spec}"),
        "--label",
        &format!("{LABEL_KEY}={key}"),
        "--label",
        &format!("{LABEL_ISOLATION}={}", isolation.label()),
        "--runtime",
        isolation.runtime(),
        "--security-opt",
        "no-new-privileges",
        // The host's own proxy settings are not the sandbox's.
        "--http-proxy=false",
        "--network",
        &network(&spec.name),
        "-p",
        &format!("127.0.0.1::{}", wire::PORT),
        "-v",
        &format!("{}:{GUEST_INSIDE}:ro", guest.display()),
        "--env",
        &format!("{}={key}", wire::KEY_VAR),
        "--entrypoint",
        GUEST_INSIDE,
    ]);
    match limits {
        true => push(&[
            "--cpus",
            &cpus,
            "--memory",
            &memory,
            "--memory-swap",
            &memory,
            "--pids-limit",
            &PIDS.to_string(),
        ]),
        false => push(&["--cgroups", "disabled"]),
    }
    if isolation == Isolation::MicroVm {
        push(&[
            "--annotation",
            &format!("krun.cpus={cpus}"),
            "--annotation",
            &format!("krun.ram_mib={}", spec.memory_mib),
        ]);
    }
    for port in &spec.ports {
        push(&["-p", &format!("127.0.0.1::{port}")]);
    }
    match proxy {
        Some(ip) => {
            let url = format!("http://{ip}:{}", wire::PROXY_PORT);
            for var in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
                push(&["--env", &format!("{var}={url}")]);
            }
            push(&[
                "--env",
                "NO_PROXY=localhost,127.0.0.1",
                "--env",
                "no_proxy=localhost,127.0.0.1",
            ]);
        }
        None => {
            // A snapshot taken under an allow-list keeps its variables in its image.
            for var in [
                "HTTP_PROXY",
                "HTTPS_PROXY",
                "http_proxy",
                "https_proxy",
                "NO_PROXY",
                "no_proxy",
            ] {
                push(&["--unsetenv", var]);
            }
        }
    }
    if let Some(folder) = &spec.folder {
        let mode = match folder.writable {
            true => "rw",
            false => "ro",
        };
        push(&[
            "-v",
            &format!("{}:{FOLDER_INSIDE}:{mode}", folder.host.display()),
            "--workdir",
            FOLDER_INSIDE,
        ]);
    }
    if spec.throwaway {
        push(&["--rm"]);
    }
    push(&[spec.runs(), "agent"]);
    if !service.is_empty() {
        push(&["--"]);
        args.extend(service.iter().cloned());
    }
    args
}

/// The sandboxes of `podman ps --format json`.
pub fn parse_list(answer: &str) -> Vec<Sandbox> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(answer) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let labels = item.get("Labels")?;
            let spec: Spec = serde_json::from_str(labels.get(LABEL_SPEC)?.as_str()?).ok()?;
            let key = labels.get(LABEL_KEY)?.as_str()?.to_owned();
            let isolation =
                Isolation::from_label(labels.get(LABEL_ISOLATION).and_then(Value::as_str)?);
            let state = match item.get("State").and_then(Value::as_str).unwrap_or("") {
                "running" => State::Running,
                "paused" => State::Frozen,
                "exited" | "stopped" => State::Stopped,
                "created" | "configured" | "initialized" => State::Created,
                _ => State::Other,
            };
            let ports = item
                .get("Ports")
                .and_then(Value::as_array)
                .map(|ports| {
                    ports
                        .iter()
                        .filter_map(|p| {
                            let inside = u16::try_from(p.get("container_port")?.as_u64()?).ok()?;
                            let host = u16::try_from(p.get("host_port")?.as_u64()?).ok()?;
                            Some((inside, host))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let disk = item
                .get("Size")
                .and_then(|s| s.get("rwSize").or_else(|| s.get("RwSize")))
                .and_then(Value::as_u64);
            Some(Sandbox {
                id: item.get("Id")?.as_str()?.to_owned(),
                spec,
                state,
                isolation,
                ports,
                created: item.get("Created").and_then(Value::as_i64).unwrap_or(0),
                started: item.get("StartedAt").and_then(Value::as_i64).unwrap_or(0),
                disk,
                key,
            })
        })
        .collect()
}

/// The images of a sandbox's repository in `podman images --format json`.
pub fn parse_images(answer: &str, name: &str) -> Vec<Snapshot> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(answer) else {
        return Vec::new();
    };
    let prefix = format!("{SNAPSHOTS}/{name}:");
    let mut snapshots = Vec::new();
    for item in &items {
        let names = item.get("Names").and_then(Value::as_array);
        for reference in names.into_iter().flatten().filter_map(Value::as_str) {
            let Some(tag) = reference.strip_prefix(&prefix) else {
                continue;
            };
            snapshots.push(Snapshot {
                tag: tag.to_owned(),
                reference: reference.to_owned(),
                created: item.get("Created").and_then(Value::as_i64).unwrap_or(0),
                note: item
                    .get("Labels")
                    .and_then(|l| l.get(LABEL_NOTE))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                size: item.get("Size").and_then(Value::as_u64).unwrap_or(0),
            });
        }
    }
    snapshots
}

/// The proxy's address in the network's /24: its last host.
pub fn proxy_address(subnets: &str) -> Option<Ipv4Addr> {
    subnets.split_whitespace().find_map(|subnet| {
        let (base, bits) = subnet.split_once('/')?;
        let base: Ipv4Addr = base.parse().ok()?;
        (bits == "24").then(|| {
            let [a, b, c, _] = base.octets();
            Ipv4Addr::new(a, b, c, PROXY_HOST)
        })
    })
}

/// A note as a label may hold it: one line, no quote nor backslash, 120 characters.
pub fn clean_note(note: &str) -> String {
    note.chars()
        .map(|c| match c {
            '"' | '\\' => '\'',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(120)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// What a cgroup used: its CPU time and memory.
pub fn read_usage(cgroups: &Path, path: &str) -> Option<Usage> {
    let path = path.trim_start_matches('/');
    if path.is_empty() || path.split('/').any(|c| c == "..") {
        return None;
    }
    let dir = cgroups.join(path);
    let stat = std::fs::read_to_string(dir.join("cpu.stat")).ok()?;
    let cpu_usec = stat
        .lines()
        .find_map(|l| l.strip_prefix("usage_usec "))
        .and_then(|v| v.trim().parse().ok())?;
    let memory = std::fs::read_to_string(dir.join("memory.current"))
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    Some(Usage {
        cpu_usec,
        memory,
        at: Instant::now(),
    })
}

/// The account has a range of subordinate ids (by name or by number).
pub fn has_subuid(file: &Path, user: &str, uid: u32) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    let uid = uid.to_string();
    text.lines().any(|line| {
        let owner = line.split(':').next().unwrap_or("");
        !owner.is_empty() && (owner == user || owner == uid)
    })
}

/// A sandbox's key: 32 hexadecimal digits from the kernel's random bytes.
pub fn new_key() -> Result<String, Failure> {
    let mut bytes = [0u8; 16];
    // SAFETY: getrandom writes at most `len` bytes into the buffer given.
    let got = unsafe { libc::getrandom(bytes.as_mut_ptr().cast(), bytes.len(), 0) };
    if got != bytes.len() as isize {
        return Err(Failure::Io("no random bytes".into()));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// The guest beside this program (a build of the workspace), or the system's.
fn default_guest() -> PathBuf {
    let system = PathBuf::from("/usr/lib/sherlockos/sherlockos-sandbox-guest");
    if system.exists() {
        return system;
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("sherlockos-sandbox-guest")))
        .filter(|p| p.exists())
        .unwrap_or(system)
}

/// Each sandbox's usage between two reads: its CPU in percent and its memory.
pub fn rates(
    before: &HashMap<String, Usage>,
    now: &HashMap<String, Usage>,
) -> HashMap<String, (f32, u64)> {
    now.iter()
        .map(|(name, usage)| {
            let cpu = before.get(name).map_or(0.0, |b| usage.cpu_percent(b));
            (name.clone(), (cpu, usage.memory))
        })
        .collect()
}

impl From<Invalid> for Failure {
    fn from(invalid: Invalid) -> Self {
        Self::Invalid(invalid)
    }
}
