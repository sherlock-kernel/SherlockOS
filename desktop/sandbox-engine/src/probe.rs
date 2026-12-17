//! Whether krun really makes microVMs here (lot L-41): a probe VM, booted once and kept until
//! the packages it ran on change. `krun` installed and `/dev/kvm` open were not enough: with
//! libkrun 1.19.8 beside Arch's libkrunfw 6 (lot L-40) every sandbox failed, and the Lab still
//! said « microVM ». When the probe fails, sandboxes are made with `crun`, said « Isolation
//! réduite », with the probe's cause.
//!
//! The probe is the smallest sandbox: no image (a folder of the engine's as its root), the
//! guest on its published port, asked one command. It proves what a sandbox needs: the VM boots
//! with libkrunfw's kernel, and a listen of the guest answers through TSI. Its verdict is kept in
//! `<data>/probe` with the fingerprint of what it ran on: krun, libkrun and libkrunfw, Podman, the
//! guest, the running kernel. A new fingerprint, after an update, probes again.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use sandbox_guest::client;
use sandbox_guest::wire::{self, Request};

use crate::engine::{Engine, GUEST_INSIDE, new_key};
use crate::podman::{Failure, QUICK};

/// The file of the verdict and the probe's root, in the engine's folder.
const VERDICT: &str = "probe";
const ROOT: &str = "probe-root";
/// How long the probe's guest has to answer once its VM runs.
const ANSWER_WITHIN: Duration = Duration::from_secs(20);

/// Why the probe VM failed, as the user can act on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeFailure {
    /// libkrun did not find or load its kernel, libkrunfw: the pair does not match.
    Kernel(String),
    /// The VM ran, but its guest never answered on its port: the network of the VM (TSI).
    Silent,
    /// The VM stopped as it started: its last line.
    Exited(String),
    /// Podman refused to run it: its message.
    Refused(String),
}

impl ProbeFailure {
    /// From what Podman or the VM wrote.
    pub fn from_message(message: &str) -> Self {
        let message = message.trim();
        if message.to_ascii_lowercase().contains("libkrunfw") {
            Self::Kernel(message.to_owned())
        } else {
            Self::Refused(message.to_owned())
        }
    }

    /// One line of the verdict's file: its kind, a tab, its detail.
    fn encode(&self) -> String {
        let (kind, detail) = match self {
            Self::Kernel(d) => ("kernel", d.as_str()),
            Self::Silent => ("silent", ""),
            Self::Exited(d) => ("exited", d.as_str()),
            Self::Refused(d) => ("refused", d.as_str()),
        };
        let detail: String = detail
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(300)
            .collect();
        format!("{kind}\t{detail}")
    }

    fn decode(line: &str) -> Option<Self> {
        let (kind, detail) = line.split_once('\t').unwrap_or((line, ""));
        let detail = detail.to_owned();
        Some(match kind {
            "kernel" => Self::Kernel(detail),
            "silent" => Self::Silent,
            "exited" => Self::Exited(detail),
            "refused" => Self::Refused(detail),
            _ => return None,
        })
    }

    /// What it wrote, when there is something to show.
    pub fn detail(&self) -> &str {
        match self {
            Self::Kernel(d) | Self::Exited(d) | Self::Refused(d) => d,
            Self::Silent => "",
        }
    }
}

/// A probe's verdict, as kept: what it ran on, and its failure if it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub fingerprint: String,
    pub failure: Option<ProbeFailure>,
}

impl Verdict {
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let fingerprint = lines.next()?.strip_prefix("fingerprint ")?.to_owned();
        let failure = match lines.next()? {
            "ok" => None,
            line => Some(ProbeFailure::decode(line.strip_prefix("failed ")?)?),
        };
        Some(Self {
            fingerprint,
            failure,
        })
    }

    pub fn write(&self) -> String {
        let result = match &self.failure {
            None => "ok".to_owned(),
            Some(failure) => format!("failed {}", failure.encode()),
        };
        format!("fingerprint {}\n{result}\n", self.fingerprint)
    }
}

/// The last failure read or found in this process, for the advice beside « Isolation réduite »
/// (`text::fallback_advice`).
static LAST: std::sync::Mutex<Option<ProbeFailure>> = std::sync::Mutex::new(None);

pub fn last_failure() -> Option<ProbeFailure> {
    LAST.lock().ok().and_then(|last| last.clone())
}

fn remember(failure: Option<&ProbeFailure>) {
    if let Ok(mut last) = LAST.lock() {
        *last = failure.cloned();
    }
}

/// One file's part of a fingerprint: its path, where it leads, its size and time.
fn mark(path: &Path) -> String {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    match std::fs::metadata(&target) {
        Ok(meta) => {
            let time = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            format!(
                "{}={}:{}:{time}",
                path.display(),
                target.display(),
                meta.len()
            )
        }
        Err(_) => format!("{}=-", path.display()),
    }
}

impl Engine {
    /// What the probe runs on: krun, Podman, the guest, libkrun's and libkrunfw's files, the
    /// running kernel. Any change, an update's, probes again.
    pub fn fingerprint(&self) -> String {
        let mut parts = vec![
            mark(&self.krun),
            mark(&self.podman.program),
            mark(&self.guest),
        ];
        let mut libraries: Vec<_> = std::fs::read_dir(&self.libs)
            .map(|dir| {
                dir.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("libkrun"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        libraries.sort();
        parts.extend(libraries.iter().map(|p| mark(p)));
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        parts.push(format!("kernel={}", kernel.trim()));
        parts.join(" ")
    }

    /// The verdict kept, if it is about what is installed now.
    pub fn verdict(&self) -> Option<Verdict> {
        let text = std::fs::read_to_string(self.data.join(VERDICT)).ok()?;
        let verdict = Verdict::parse(&text)?;
        (verdict.fingerprint == self.fingerprint()).then_some(verdict)
    }

    /// The failure of the probe kept for what is installed now, if it failed; remembered for
    /// the advice.
    pub(crate) fn probe_failed(&self) -> Option<ProbeFailure> {
        let failure = self.verdict().and_then(|v| v.failure);
        remember(failure.as_ref());
        failure
    }

    /// Whether krun makes microVMs here: the verdict kept, or a probe VM now when there is none
    /// for what is installed (`again`: a probe now in any case). One probe at a time on the
    /// machine; the verdict is kept.
    pub fn probe(&self, again: bool) -> Result<(), ProbeFailure> {
        if !again && let Some(verdict) = self.verdict() {
            remember(verdict.failure.as_ref());
            return verdict.failure.map_or(Ok(()), Err);
        }
        let io = |e: std::io::Error| ProbeFailure::Refused(e.to_string());
        std::fs::create_dir_all(&self.data).map_err(io)?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.data.join("probe.lock"))
            .map_err(io)?;
        // SAFETY: flock on a descriptor this function owns; it waits, nothing else.
        unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&lock), libc::LOCK_EX) };
        // Probed meanwhile by the one that held the lock.
        if !again && let Some(verdict) = self.verdict() {
            remember(verdict.failure.as_ref());
            return verdict.failure.map_or(Ok(()), Err);
        }
        let fingerprint = self.fingerprint();
        let result = self.boot_probe();
        let verdict = Verdict {
            fingerprint,
            failure: result.clone().err(),
        };
        let path = self.data.join(VERDICT);
        let partial = path.with_extension("new");
        if std::fs::write(&partial, verdict.write()).is_ok() {
            let _ = std::fs::rename(&partial, &path);
        }
        remember(verdict.failure.as_ref());
        result
    }

    /// The probe VM: run, asked one command through its published port, removed.
    fn boot_probe(&self) -> Result<(), ProbeFailure> {
        let root = self.data.join(ROOT);
        let io = |e: std::io::Error| ProbeFailure::Refused(e.to_string());
        for folder in ["dev", "proc", "sys", "tmp", ".sherlockos"] {
            std::fs::create_dir_all(root.join(folder)).map_err(io)?;
        }
        let inside = root.join(GUEST_INSIDE.trim_start_matches('/'));
        if !inside.exists() {
            std::fs::write(&inside, "").map_err(io)?;
        }
        let name = format!("sbx-probe-{}", std::process::id());
        let _ = self.podman.run(&["rm", "--force", "-t", "0", &name], QUICK);
        let key = new_key().map_err(|e| ProbeFailure::Refused(format!("{e:?}")))?;
        let mut args: Vec<String> = [
            "run",
            "--detach",
            "--name",
            &name,
            "--runtime",
            "krun",
            "--security-opt",
            "no-new-privileges",
            "--http-proxy=false",
            "-p",
            &format!("127.0.0.1::{}", wire::PORT),
            "-v",
            &format!("{}:{GUEST_INSIDE}:ro", self.guest.display()),
            "--env",
            &format!("{}={key}", wire::KEY_VAR),
            "--entrypoint",
            GUEST_INSIDE,
            "--annotation",
            "krun.cpus=1",
            "--annotation",
            "krun.ram_mib=256",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        if !self.limits {
            args.extend(["--cgroups".to_owned(), "disabled".to_owned()]);
        }
        args.extend([
            "--rootfs".to_owned(),
            root.display().to_string(),
            "agent".to_owned(),
        ]);
        let result = match self.podman.run(&args, QUICK) {
            Ok(_) => self.ask_probe(&name, key.as_bytes()),
            Err(failure) => Err(match failure {
                Failure::Refused(message) => ProbeFailure::from_message(&message),
                Failure::TimedOut => ProbeFailure::Silent,
                other => ProbeFailure::Refused(format!("{other:?}")),
            }),
        };
        let _ = self.podman.run(&["rm", "--force", "-t", "0", &name], QUICK);
        result
    }

    /// Asks the probe's guest one command until it answers, the VM still running.
    fn ask_probe(&self, name: &str, key: &[u8]) -> Result<(), ProbeFailure> {
        let port = self
            .podman
            .run(&["port", name, &format!("{}/tcp", wire::PORT)], QUICK)
            .ok()
            .and_then(|answer| {
                let line = answer.lines().next()?.trim().to_owned();
                line.rsplit_once(':')?.1.parse::<u16>().ok()
            });
        let deadline = Instant::now() + ANSWER_WITHIN;
        let mut read = Instant::now();
        loop {
            if let Some(port) = port {
                // The guest itself, with no word: it answers with its usage and status 2,
                // which is an answer. The probe's root has nothing else to run.
                let asked = client::run(
                    SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
                    key,
                    &Request {
                        argv: vec![GUEST_INSIDE.into()],
                        ..Request::default()
                    },
                    b"",
                    1024,
                    Duration::from_secs(3),
                );
                if asked.is_ok_and(|output| output.status.is_some()) {
                    return Ok(());
                }
            }
            if Instant::now() >= deadline {
                return Err(ProbeFailure::Silent);
            }
            std::thread::sleep(Duration::from_millis(100));
            if read.elapsed() >= Duration::from_secs(1) || port.is_none() {
                read = Instant::now();
                let running = self
                    .podman
                    .run(&["inspect", "--format", "{{.State.Running}}", name], QUICK)
                    .is_ok_and(|answer| answer.trim() == "true");
                if !running {
                    // The VM's own words are on Podman's standard error.
                    let words = self
                        .podman
                        .output(&["logs", "--tail", "20", name], QUICK)
                        .map(|(out, err)| out + &err)
                        .unwrap_or_default();
                    let kernel = words
                        .lines()
                        .find(|l| l.to_ascii_lowercase().contains("libkrunfw"));
                    let last = words.lines().rev().map(str::trim).find(|l| !l.is_empty());
                    return Err(match (kernel, last) {
                        (Some(line), _) => ProbeFailure::Kernel(line.trim().to_owned()),
                        (None, Some(line)) => ProbeFailure::Exited(line.to_owned()),
                        (None, None) => ProbeFailure::Exited(String::new()),
                    });
                }
            }
        }
    }
}
