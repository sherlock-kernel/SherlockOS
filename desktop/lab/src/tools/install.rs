//! The install of a pinned version: `rustup toolchain install <version>` or
//! `mise install <tool>@<version>`, run as the user in the project's folder, never through a
//! shell nor as root. Its output is read line by line, bounded, and sent to the window; the
//! window going away (« Annuler ») stops it.

use std::ffi::OsString;
use std::io::Read;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use iced::futures::Stream;
use iced::futures::channel::mpsc::{self, UnboundedSender};

use super::{Env, Tool, valid_version};

/// The longest line kept, in bytes; longer ones are cut.
pub const MAX_LINE: usize = 500;
/// How often the run looks whether it was cancelled, and how long a cancelled one is given to
/// stop before it is killed.
const POLL: Duration = Duration::from_millis(100);
const GRACE: Duration = Duration::from_secs(3);

/// A command to run: its program, its arguments, its folder. `id` tells two runs apart.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Job {
    pub id: u64,
    pub program: OsString,
    pub args: Vec<String>,
    pub folder: PathBuf,
}

impl Job {
    /// The install of `version` of `tool` in `folder`; `None` for a version refused.
    pub fn new(id: u64, env: &Env, tool: Tool, version: &str, folder: PathBuf) -> Option<Self> {
        if !valid_version(version) {
            return None;
        }
        let (program, args) = match tool.mise() {
            None => (
                &env.rustup,
                vec!["toolchain".into(), "install".into(), version.into()],
            ),
            Some(name) => (
                &env.mise,
                vec!["install".into(), format!("{name}@{version}")],
            ),
        };
        Some(Self {
            id,
            program: program.clone(),
            args,
            folder,
        })
    }
}

/// What a run sends: a line of its output, then how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Line(String),
    Ended(End),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Done,
    /// Its exit code; `None` when killed by a signal or not started.
    Failed(Option<i32>),
    /// The program is not on the machine.
    Missing,
    Cancelled,
}

/// Runs `job` on a thread of its own; the stream ends with `Event::Ended`.
pub fn run(job: &Job) -> impl Stream<Item = Event> + use<> {
    let (sender, receiver) = mpsc::unbounded();
    let fallback = sender.clone();
    let job = job.clone();
    let started = std::thread::Builder::new()
        .name("lab-install".into())
        .spawn(move || {
            let end = execute(&job, &sender);
            let _ = sender.unbounded_send(Event::Ended(end));
        });
    if let Err(error) = started {
        tracing::warn!(%error, "the install did not start");
        let _ = fallback.unbounded_send(Event::Ended(End::Failed(None)));
    }
    receiver
}

fn execute(job: &Job, sender: &UnboundedSender<Event>) -> End {
    let mut command = Command::new(&job.program);
    command
        .args(&job.args)
        .current_dir(&job.folder)
        // Plain lines: no colors for a pipe.
        .env("NO_COLOR", "1")
        .env("CLICOLOR", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return End::Missing,
        Err(error) => {
            tracing::warn!(%error, "the install did not start");
            return End::Failed(None);
        }
    };
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|p| Box::new(p) as _),
        child.stderr.take().map(|p| Box::new(p) as _),
    ];
    let readers: Vec<_> = pipes
        .into_iter()
        .flatten()
        .map(|pipe| {
            let sender = sender.clone();
            std::thread::spawn(move || {
                lines(pipe, |line| {
                    sender.unbounded_send(Event::Line(line)).is_ok()
                })
            })
        })
        .collect();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // Every line before the end.
                for reader in readers {
                    let _ = reader.join();
                }
                return match status.success() {
                    true => End::Done,
                    false => End::Failed(status.code()),
                };
            }
            Ok(None) if sender.is_closed() => {
                stop(&mut child);
                return End::Cancelled;
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(error) => {
                tracing::warn!(%error, "the install was lost");
                stop(&mut child);
                return End::Failed(None);
            }
        }
    }
}

/// Asks the run's process group to stop (`kill -TERM -<group>`: what it started goes too),
/// then kills it after `GRACE`.
fn stop(child: &mut Child) {
    let group = format!("-{}", child.id());
    let _ = Command::new("kill")
        .args(["-s", "TERM", "--", &group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let deadline = Instant::now() + GRACE;
    while Instant::now() < deadline {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(POLL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Reads `pipe` to its end and gives `send` each line, a carriage return ending one as a new
/// line does (progress), each cut at `MAX_LINE` bytes, without its terminal's escapes. Stops
/// once `send` says nobody listens.
pub fn lines(mut pipe: impl Read, mut send: impl FnMut(String) -> bool) {
    let mut line = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = match pipe.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for &byte in &chunk[..n] {
            if matches!(byte, b'\n' | b'\r') {
                if !line.is_empty() && !send(clean(&line)) {
                    return;
                }
                line.clear();
            } else if line.len() < MAX_LINE {
                line.push(byte);
            }
        }
    }
    if !line.is_empty() {
        send(clean(&line));
    }
}

/// A line without its escape sequences (`ESC [ … letter`) nor control characters.
fn clean(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_is_cut_into_clean_bounded_lines() {
        let long = "x".repeat(MAX_LINE * 3);
        let input = format!("info: syncing\r 10 %\r 100 %\n\u{1b}[1;32mdone\u{1b}[0m\n\n{long}");
        let mut got = Vec::new();
        lines(input.as_bytes(), |line| {
            got.push(line);
            true
        });
        assert_eq!(got[..4], ["info: syncing", " 10 %", " 100 %", "done"]);
        assert_eq!(got[4].len(), MAX_LINE);
        assert_eq!(got.len(), 5);
    }

    #[test]
    fn a_job_takes_a_checked_version_as_one_argument() {
        let env = Env {
            rustup: "rustup".into(),
            mise: "mise".into(),
            rustup_home: "/r".into(),
            mise_data: "/m".into(),
        };
        let rust = Job::new(1, &env, Tool::Rust, "1.85", "/p".into()).unwrap();
        assert_eq!(rust.args, ["toolchain", "install", "1.85"]);
        let java = Job::new(2, &env, Tool::Java, "temurin-21", "/p".into()).unwrap();
        assert_eq!(
            (java.program.to_str(), &java.args[..]),
            (
                Some("mise"),
                &["install".to_owned(), "java@temurin-21".to_owned()][..]
            )
        );
        assert!(Job::new(3, &env, Tool::Node, "--yes", "/p".into()).is_none());
        assert!(Job::new(3, &env, Tool::Node, "22; rm -rf ~", "/p".into()).is_none());
    }
}
