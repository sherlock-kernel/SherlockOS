//! Podman, run as the user (rootless), one command at a time: its arguments given one by one,
//! never through a shell, its answer read whole, bounded in time.

use std::io::{Read, Write as _};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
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
    /// « Reprendre » on a sandbox that is not frozen (lot L-42).
    NotFrozen,
    /// Podman refused: its own message, first line.
    Refused(String),
    /// Podman did not answer in time; it was stopped.
    TimedOut,
    /// The guest in the sandbox did not answer, or refused.
    Guest(String),
    /// The VM stopped as it started: the last line it wrote.
    Exited(String),
    /// A file of the machine could not be read or written.
    Io(String),
    /// The file imported is no sandbox's export (lot L-29).
    NotExport,
    /// A model's build from a Dockerfile failed (lot L-36): why, as the user can act on it.
    Build(crate::build::BuildError),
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
        self.output(args, timeout).map(|(text, _)| text)
    }

    /// `run`, its standard error given too (`podman logs` writes a container's there).
    pub fn output<S: AsRef<str>>(
        &self,
        args: &[S],
        timeout: Duration,
    ) -> Result<(String, String), Failure> {
        let mut command = Command::new(&self.program);
        command
            .args(args.iter().map(AsRef::as_ref))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &self.env {
            command.env(key, value);
        }
        let begun = Instant::now();
        let mut child = spawn(&mut command)?;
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
                Ok(None) => thread::sleep(pause(begun)),
                Err(e) => return Err(Failure::Io(e.to_string())),
            }
        };
        let text = out.join().unwrap_or_default();
        let error = err.join().unwrap_or_default();
        trace(args, begun.elapsed());
        match status.success() {
            true => Ok((text, error)),
            false => Err(Failure::Refused(first_line(&error))),
        }
    }

    /// Pulls `image`, telling `progress` the bytes come and the bytes of all its layers, read
    /// from Podman's own bars: Podman draws them only on a terminal, so it is given one, wide
    /// enough for a bar per line.
    pub fn pull(
        &self,
        image: &str,
        timeout: Duration,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), Failure> {
        let io = |e: std::io::Error| Failure::Io(e.to_string());
        let (master, slave) = sandbox_guest::agent::open_pty(240, 60).map_err(io)?;
        let mut command = Command::new(&self.program);
        command
            .args(["pull", image])
            .stdin(Stdio::null())
            .stdout(Stdio::from(slave.try_clone().map_err(io)?))
            .stderr(Stdio::from(slave));
        for (key, value) in &self.env {
            command.env(key, value);
        }
        let begun = Instant::now();
        let mut child = spawn(&mut command)?;
        // The terminal's other side, closed here: the master reads its end once Podman is gone.
        drop(command);
        let (lines, read) = mpsc::channel();
        let reader = thread::spawn(move || {
            let mut master = std::fs::File::from(master);
            let mut buffer = [0u8; 4096];
            let mut pending = Vec::new();
            loop {
                match master.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => pending.extend_from_slice(&buffer[..n]),
                }
                while let Some(end) = pending.iter().position(|b| *b == b'\r' || *b == b'\n') {
                    let line: Vec<u8> = pending.drain(..=end).collect();
                    let _ = lines.send(String::from_utf8_lossy(&line).into_owned());
                }
            }
            let _ = lines.send(String::from_utf8_lossy(&pending).into_owned());
        });
        let deadline = begun + timeout;
        let mut bars = Bars::default();
        let mut said = (0, 0);
        let mut last_words = String::new();
        let mut take = |line: &str| {
            let line = plain(line);
            bars.read(&line);
            if line.starts_with("Error") {
                last_words = line;
            }
            if bars.sum() != said {
                said = bars.sum();
                progress(said.0, said.1);
            }
        };
        let status = loop {
            match read.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => take(&line),
                Err(mpsc::RecvTimeoutError::Disconnected) => thread::sleep(pause(begun)),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Failure::TimedOut);
                }
                Ok(None) => {}
                Err(e) => return Err(io(e)),
            }
        };
        // What Podman wrote as it ended: its last bars too.
        let _ = reader.join();
        for line in read.try_iter() {
            take(&line);
        }
        trace(&["pull", image], begun.elapsed());
        match status.success() {
            true => Ok(()),
            false => Err(Failure::Refused(first_line(&last_words))),
        }
    }
}

impl Podman {
    /// Runs `podman <args>`, each line it writes (output and errors, in their order) given to
    /// `line` as it comes; `timeout` at most. Its lines are its answer: a failure is said by
    /// the caller, from them.
    pub fn stream<S: AsRef<str>>(
        &self,
        args: &[S],
        timeout: Duration,
        line: &mut dyn FnMut(&str),
    ) -> Result<bool, Failure> {
        let io = |e: std::io::Error| Failure::Io(e.to_string());
        let (reader, writer) = std::io::pipe().map_err(io)?;
        let mut command = Command::new(&self.program);
        command
            .args(args.iter().map(AsRef::as_ref))
            .stdin(Stdio::null())
            .stdout(Stdio::from(writer.try_clone().map_err(io)?))
            .stderr(Stdio::from(writer));
        for (key, value) in &self.env {
            command.env(key, value);
        }
        let begun = Instant::now();
        let mut child = spawn(&mut command)?;
        // The pipe's writing ends, closed here: the reader ends once Podman is gone.
        drop(command);
        let (lines, read) = mpsc::channel();
        let reading = thread::spawn(move || {
            let mut reader = std::io::BufReader::new(reader);
            let mut bytes = Vec::new();
            loop {
                bytes.clear();
                match std::io::BufRead::read_until(&mut reader, b'\n', &mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let _ = lines.send(plain(&String::from_utf8_lossy(&bytes)));
                    }
                }
            }
        });
        let deadline = begun + timeout;
        let status = loop {
            match read.recv_timeout(Duration::from_millis(50)) {
                Ok(text) => line(&text),
                Err(mpsc::RecvTimeoutError::Disconnected) => thread::sleep(pause(begun)),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Failure::TimedOut);
                }
                Ok(None) => {}
                Err(e) => return Err(io(e)),
            }
        };
        let _ = reading.join();
        for text in read.try_iter() {
            line(&text);
        }
        trace(args, begun.elapsed());
        Ok(status.success())
    }
}

/// Starts the command; a program being written (an upgrade of Podman, a test's fake) is tried
/// again.
fn spawn(command: &mut Command) -> Result<Child, Failure> {
    let mut tries = 0;
    loop {
        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && tries < 20 => {
                tries += 1;
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Failure::PodmanMissing);
            }
            Err(e) => return Err(Failure::Io(e.to_string())),
        }
    }
}

/// How long to wait before looking at a command again: a quick one is seen at once, a long
/// one every 20 ms.
fn pause(begun: Instant) -> Duration {
    match begun.elapsed() < Duration::from_millis(200) {
        true => Duration::from_millis(2),
        false => Duration::from_millis(20),
    }
}

/// Podman's bars of a pull, by layer: the bytes come and the layer's size.
#[derive(Debug, Default)]
pub struct Bars {
    layers: Vec<(String, u64, u64)>,
}

impl Bars {
    /// Reads one line of Podman's output: `Copying blob 15bd0a17d3ab [==>---] 6.7MiB / 18.7MiB
    /// | 29 MiB/s`, `Copying blob 15bd0a17d3ab done`, `… skipped: already exists`.
    pub fn read(&mut self, line: &str) {
        let Some(rest) = line.trim().strip_prefix("Copying blob ") else {
            return;
        };
        let Some((id, rest)) = rest.split_once(' ') else {
            return;
        };
        let rest = rest.trim();
        let sizes = rest
            .rsplit_once(']')
            .map(|(_, after)| after.split('|').next().unwrap_or("").trim())
            .and_then(|sizes| sizes.split_once(" / "))
            .and_then(|(done, total)| Some((size(done)?, size(total)?)));
        let found = self.layers.iter().position(|(i, _, _)| i == id);
        match (sizes, found) {
            (Some((done, total)), Some(i)) => self.layers[i] = (id.to_owned(), done, total),
            (Some((done, total)), None) => self.layers.push((id.to_owned(), done, total)),
            (None, Some(i)) if rest.starts_with("done") || rest.contains("skipped") => {
                self.layers[i].1 = self.layers[i].2;
            }
            _ => {}
        }
    }

    /// The bytes come and the bytes of every layer seen.
    pub fn sum(&self) -> (u64, u64) {
        self.layers
            .iter()
            .fold((0, 0), |(d, t), (_, done, total)| (d + done, t + total))
    }
}

/// `6.7MiB`, `0.0b`, `1.2GiB`, `512.0KiB` in bytes.
pub fn size(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
    let (number, unit) = text.split_at(split);
    let number: f64 = number.parse().ok()?;
    let scale = match unit.trim() {
        "b" | "B" => 1u64,
        "KiB" | "kB" | "KB" => 1 << 10,
        "MiB" | "MB" => 1 << 20,
        "GiB" | "GB" => 1 << 30,
        "TiB" | "TB" => 1 << 40,
        _ => return None,
    };
    Some((number * scale as f64) as u64)
}

/// A line of a terminal without its escapes (`ESC [ … letter`) and controls.
pub fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if !c.is_control() {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

/// `SHERLOCKOS_SANDBOX_TRACE=1`: each command and how long it took, on the standard error (how
/// the time of a creation was found, lot L-21).
fn trace<S: AsRef<str>>(args: &[S], took: Duration) {
    if std::env::var_os("SHERLOCKOS_SANDBOX_TRACE").is_some_and(|v| v == "1") {
        let words: Vec<&str> = args.iter().map(AsRef::as_ref).take(3).collect();
        let _ = writeln!(
            std::io::stderr().lock(),
            "podman {} — {} ms",
            words.join(" "),
            took.as_millis()
        );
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

    #[test]
    fn a_pull_s_bars_are_summed_by_layer() {
        let mut bars = Bars::default();
        for line in [
            "Trying to pull docker.io/library/python:3-slim...",
            "Copying blob 15bd0a17d3ab [--------------] 0.0b / 18.7MiB",
            "Copying blob 40748add9f4f [=====>--------] 15.9MiB / 28.5MiB | 161.5 MiB/s",
            "Copying blob 15bd0a17d3ab [====>---------] 6.7MiB / 18.7MiB | 292.2 MiB/s",
            "Copying blob 0d036bf243e7 done   | ",
            "Copying config sha256:5b6d5318956d",
        ] {
            bars.read(&plain(line));
        }
        let mib = |n: f64| (n * 1_048_576.0) as u64;
        assert_eq!(bars.sum(), (mib(6.7) + mib(15.9), mib(18.7) + mib(28.5)));
        bars.read("Copying blob 40748add9f4f done   |");
        bars.read("Copying blob 15bd0a17d3ab skipped: already exists");
        assert_eq!(bars.sum(), (mib(18.7) + mib(28.5), mib(18.7) + mib(28.5)));
        assert_eq!(size("512.0KiB"), Some(512 * 1024));
        assert_eq!(size("1.5GiB"), Some(3 << 29));
        assert_eq!(size("12 parsecs"), None);
        assert_eq!(
            plain("\u{1b}[4A\u{1b}[JCopying blob 0d036bf243e7 done   |\r"),
            "Copying blob 0d036bf243e7 done   |"
        );
    }
}
