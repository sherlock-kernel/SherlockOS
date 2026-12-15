//! Podman, run as the user (rootless), one command at a time: its arguments given one by one,
//! never through a shell, its answer read whole, bounded in time.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Why Podman did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Podman is not installed (the Development module is not).
    PodmanMissing,
    /// The guest program is not installed.
    GuestMissing,
    /// The account has no `subuid` range: rootless Podman cannot run.
    NoSubuid,
    /// No sandbox of that name.
    NotFound(String),
    /// A sandbox of that name already exists.
    Exists(String),
    /// The spec or the folder is refused, before anything was asked.
    Invalid(crate::Invalid),
    Folder(crate::places::Refusal),
    /// It does not fit the sandbox's state (a stopped sandbox's shell).
    State,
    /// Podman refused: its own message, first line.
    Refused(String),
    /// Podman did not answer in time; it was stopped.
    TimedOut,
    /// The guest in the sandbox did not answer, or refused.
    Guest(String),
    /// A file of the machine could not be read or written.
    Io(String),
}

/// Podman's program, and what its children are given (a test's fake reads its folder there).
#[derive(Debug, Clone)]
pub struct Podman {
    pub program: PathBuf,
    pub env: Vec<(String, String)>,
}

/// How long the common commands, a pull, a commit may take.
pub const QUICK: Duration = Duration::from_secs(60);
pub const PULL: Duration = Duration::from_secs(30 * 60);
pub const COMMIT: Duration = Duration::from_secs(10 * 60);

impl Podman {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            env: Vec::new(),
        }
    }

    /// Runs `podman <args>` and gives its standard output.
    pub fn run<S: AsRef<str>>(&self, args: &[S], timeout: Duration) -> Result<String, Failure> {
        let mut command = Command::new(&self.program);
        command
            .args(args.iter().map(AsRef::as_ref))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &self.env {
            command.env(key, value);
        }
        // A program being written (an upgrade of Podman, a test's fake) is tried again.
        let mut tries = 0;
        let mut child = loop {
            match command.spawn() {
                Ok(child) => break child,
                Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && tries < 20 => {
                    tries += 1;
                    thread::sleep(Duration::from_millis(10));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(Failure::PodmanMissing);
                }
                Err(e) => return Err(Failure::Io(e.to_string())),
            }
        };
        let mut stdout = child.stdout.take();
        let mut stderr = child.stderr.take();
        let out = thread::spawn(move || {
            let mut text = String::new();
            if let Some(stdout) = stdout.as_mut() {
                let _ = stdout.read_to_string(&mut text);
            }
            text
        });
        let err = thread::spawn(move || {
            let mut text = String::new();
            if let Some(stderr) = stderr.as_mut() {
                let _ = stderr.read_to_string(&mut text);
            }
            text
        });
        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Failure::TimedOut);
                }
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(Failure::Io(e.to_string())),
            }
        };
        let text = out.join().unwrap_or_default();
        let error = err.join().unwrap_or_default();
        match status.success() {
            true => Ok(text),
            false => Err(Failure::Refused(first_line(&error))),
        }
    }
}

/// Podman's message, its first line that says something, without its « Error: », bounded.
pub fn first_line(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("time="))
        .unwrap_or("");
    let line = line.strip_prefix("Error: ").unwrap_or(line);
    line.chars().filter(|c| !c.is_control()).take(300).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn podman_s_message_is_its_first_line() {
        assert_eq!(
            first_line("time=\"x\" level=warning msg=\"y\"\nError: no such container sbx-a\nmore"),
            "no such container sbx-a"
        );
        assert_eq!(first_line(""), "");
        assert_eq!(first_line(&"é".repeat(400)).chars().count(), 300);
    }

    #[test]
    fn a_missing_program_and_a_slow_one_are_told_apart() {
        let missing = Podman::new("/nonexistent/podman");
        assert_eq!(missing.run(&["ps"], QUICK), Err(Failure::PodmanMissing));
        let slow = Podman::new("/bin/sleep");
        assert_eq!(
            slow.run(&["5"], Duration::from_millis(100)),
            Err(Failure::TimedOut)
        );
        let refused = Podman::new("/bin/sh");
        assert_eq!(
            refused.run(&["-c", "echo 'Error: nope' >&2; exit 125"], QUICK),
            Err(Failure::Refused("nope".into()))
        );
        assert_eq!(
            Podman::new("/bin/echo").run(&["a", "b"], QUICK),
            Ok("a b\n".into())
        );
    }
}
