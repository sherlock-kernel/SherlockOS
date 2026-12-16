//! The `owly` processes: started so that they die with the agent, read on threads of their own,
//! stopped within a bound (ADR 0072, « Always giving the Wi-Fi back »).
//!
//! The kernel sends SIGTERM to a child when **the thread that started it** ends
//! (`PR_SET_PDEATHSIG`): start them from a thread that lives as long as the agent.

use std::io::{self, BufReader, Read, Write};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::card::{Report, Unable};
use crate::event::{self, Event};
use crate::lines::{LINE_MAX, Line, Lines};

/// Where the package puts the command.
pub const PROGRAM: &str = "/usr/bin/owly";

/// How long `owly doctor` may take: it may start `owlyd`.
pub const DOCTOR_LIMIT: Duration = Duration::from_secs(10);

/// Largest report of `owly doctor --json` read.
const REPORT_MAX: u64 = 1024 * 1024;

/// How often a stopping process is looked at.
const POLL: Duration = Duration::from_millis(20);

/// The `owly` command.
#[derive(Debug, Clone)]
pub struct Owly {
    program: PathBuf,
    wake: Option<Wake>,
}

/// Called by the reader threads each time a process says something: the one who reads the
/// items is woken at once instead of finding them at its next look.
#[derive(Clone)]
pub struct Wake(Arc<dyn Fn() + Send + Sync>);

impl Wake {
    fn call(&self) {
        (self.0)();
    }
}

impl std::fmt::Debug for Wake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wake")
    }
}

/// One thing read from a running `owly`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Event(Event),
    /// A line that was not an event, or too long; logged and skipped.
    Malformed,
    /// Its output closed: it ended, or is ending.
    Ended,
}

/// Why a process did not get ready.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("owly {0} did not get ready in time")]
    Late(&'static str),
    #[error("owly {0} ended before it was ready")]
    Ended(&'static str),
}

/// How a stop went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// It ended after SIGTERM, or had ended already.
    Exited,
    /// It had to be killed.
    Killed,
}

impl Owly {
    pub fn new(program: impl Into<PathBuf>) -> Owly {
        Owly {
            program: program.into(),
            wake: None,
        }
    }

    /// The same command, `wake` called each time one of its processes says something.
    pub fn with_wake(mut self, wake: impl Fn() + Send + Sync + 'static) -> Owly {
        self.wake = Some(Wake(Arc::new(wake)));
        self
    }

    /// The installed command, or `None` without the package: nothing is then offered.
    pub fn installed() -> Option<Owly> {
        Path::new(PROGRAM).exists().then(|| Owly::new(PROGRAM))
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        command
            .args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        die_with_parent(&mut command);
        command
    }

    /// What the card can do. Any failure to run it is `Unable::Service`; a report Owly gives
    /// with a failing exit status (something is missing) is read all the same.
    pub fn doctor(&self, limit: Duration) -> Report {
        let mut command = self.command(&["doctor", "--json"]);
        command.stderr(Stdio::null());
        let Ok(mut child) = command.spawn() else {
            return Report::unable(Unable::Service);
        };
        let Some(stdout) = child.stdout.take() else {
            return Report::unable(Unable::Service);
        };
        let (sender, report) = mpsc::channel();
        let reader = std::thread::Builder::new()
            .name("owly-doctor".into())
            .spawn(move || {
                let mut text = String::new();
                let read = stdout.take(REPORT_MAX).read_to_string(&mut text);
                let _ = sender.send(read.map(|_| text));
            });
        if reader.is_err() {
            terminate(&mut child, Duration::ZERO);
            return Report::unable(Unable::Service);
        }
        let text = report.recv_timeout(limit);
        terminate(&mut child, POLL);
        match text {
            Ok(Ok(text)) => Report::parse(&text),
            _ => Report::unable(Unable::Service),
        }
    }

    /// `owly radio up --json --for SECONDS`: the radio, given back by `owlyd` at `bound`
    /// whatever happens here.
    pub fn radio(&self, bound: Duration) -> io::Result<Running> {
        let seconds = bound.as_secs().max(1).to_string();
        Running::start(
            self.command(&["radio", "up", "--json", "--for", &seconds]),
            "radio",
            self.wake.clone(),
        )
    }

    /// `owly receive --json`, into `folder`, as `name`. Its input takes the answers.
    pub fn receive(&self, folder: &Path, name: &str) -> io::Result<Running> {
        let folder = format!("--dir={}", folder.display());
        let name = format!("--name={name}");
        let mut command = self.command(&["receive", "--json", &folder, &name]);
        command.stdin(Stdio::piped());
        Running::start(command, "receive", self.wake.clone())
    }

    /// `owly browse --json --seconds N`: the devices that answer, as they answer.
    pub fn browse(&self, seconds: u64) -> io::Result<Running> {
        let seconds = seconds.max(1).to_string();
        Running::start(
            self.command(&["browse", "--json", "--seconds", &seconds]),
            "browse",
            self.wake.clone(),
        )
    }

    /// `owly send --seconds N --to ID -- FILES`.
    pub fn send(&self, to: &str, seconds: u64, files: &[PathBuf]) -> io::Result<Sending> {
        let seconds = seconds.max(1).to_string();
        let to = format!("--to={to}");
        let mut command = self.command(&["send", "--seconds", &seconds, &to, "--"]);
        command.args(files).stderr(Stdio::piped());
        Sending::start(command, self.wake.clone())
    }
}

/// Milliseconds since `since`, for the logs.
fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// SIGTERM to the child when the thread that starts it ends, and so when the agent ends.
fn die_with_parent(command: &mut Command) {
    let parent = libc::pid_t::try_from(std::process::id()).unwrap_or(0);
    // SAFETY: the closure runs in the child between fork and exec. It only calls prctl(2) and
    // getppid(2), which are async-signal-safe, and builds its error from a raw errno without
    // allocating.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                return Err(io::Error::last_os_error());
            }
            // The parent may have died between fork and prctl: the signal would never come.
            if libc::getppid() != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

/// SIGTERM, a wait of `bound` at most, then SIGKILL; the child is always reaped.
fn terminate(child: &mut Child, bound: Duration) -> Stopped {
    if let Ok(Some(_)) = child.try_wait() {
        return Stopped::Exited;
    }
    if let Ok(pid) = libc::pid_t::try_from(child.id()) {
        // SAFETY: kill(2) with the pid of a child not yet reaped, so not reused.
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
    }
    if wait_within(child, bound).is_some() {
        return Stopped::Exited;
    }
    let _ = child.kill();
    let _ = child.wait();
    Stopped::Killed
}

fn wait_within(child: &mut Child, bound: Duration) -> Option<ExitStatus> {
    let until = Instant::now() + bound;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < until => std::thread::sleep(POLL),
            _ => return None,
        }
    }
}

/// A running `radio up`, `receive` or `browse`. Dropped, it is stopped as by `stop` with a
/// short bound: never left running.
pub struct Running {
    child: Child,
    input: Option<ChildStdin>,
    items: Receiver<Item>,
    what: &'static str,
    stopped: bool,
}

/// How long a dropped process is given to end.
const DROP_BOUND: Duration = Duration::from_secs(2);

impl Running {
    fn start(mut command: Command, what: &'static str, wake: Option<Wake>) -> io::Result<Running> {
        let started = Instant::now();
        let mut child = command.spawn()?;
        tracing::info!(what, pid = child.id(), "owly started");
        let input = child.stdin.take();
        let Some(stdout) = child.stdout.take() else {
            terminate(&mut child, Duration::ZERO);
            return Err(io::Error::other("no output"));
        };
        let (sender, items) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name(format!("owly-{what}"))
            .spawn(move || {
                for line in Lines::new(BufReader::new(stdout), LINE_MAX) {
                    let item = match line {
                        Ok(Line::Text(text)) => match event::parse(&text) {
                            Ok(Some(event)) => {
                                // One line per event, with the time since the start: where the
                                // time goes, in the journal.
                                tracing::info!(
                                    what,
                                    event = event.name(),
                                    after_ms = elapsed_ms(started),
                                    "owly said"
                                );
                                Item::Event(event)
                            }
                            Ok(None) => continue,
                            Err(error) => {
                                tracing::warn!(what, %error, "skipped");
                                Item::Malformed
                            }
                        },
                        Ok(Line::Overlong) => {
                            tracing::warn!(what, "skipped an overlong line");
                            Item::Malformed
                        }
                        Err(_) => break,
                    };
                    if sender.send(item).is_err() {
                        return;
                    }
                    if let Some(wake) = &wake {
                        wake.call();
                    }
                }
                tracing::info!(what, after_ms = elapsed_ms(started), "owly's output ended");
                let _ = sender.send(Item::Ended);
                if let Some(wake) = &wake {
                    wake.call();
                }
            });
        if let Err(error) = spawned {
            terminate(&mut child, Duration::ZERO);
            return Err(error);
        }
        Ok(Running {
            child,
            input,
            items,
            what,
            stopped: false,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// The next item, waiting `limit` at most.
    pub fn next(&self, limit: Duration) -> Option<Item> {
        match self.items.recv_timeout(limit) {
            Ok(item) => Some(item),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Item::Ended),
        }
    }

    /// Waits for `ready`, within `limit`. Other events before it are dropped: none comes before
    /// it.
    pub fn ready(&self, limit: Duration) -> Result<(), Failure> {
        let until = Instant::now() + limit;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.next(left) {
                Some(Item::Event(Event::Ready)) => return Ok(()),
                Some(Item::Ended) => return Err(Failure::Ended(self.what)),
                Some(_) => {}
                None => return Err(Failure::Late(self.what)),
            }
        }
    }

    /// Answers request `id` (the receiver only).
    pub fn answer(&mut self, id: u64, accept: bool) -> io::Result<()> {
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))?;
        input.write_all(event::answer(id, accept).as_bytes())?;
        input.flush()
    }

    /// Closes the receiver's input: the requests not answered are refused, and it stops.
    pub fn close_input(&mut self) {
        self.input = None;
    }

    /// Whether it has ended, without waiting.
    pub fn ended(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }

    /// Stops it: the input closed, SIGTERM, `bound` at most, then SIGKILL. Its output is never
    /// waited for: it may stay open after the process ended.
    pub fn stop(mut self, bound: Duration) -> Stopped {
        self.stopped = true;
        self.input = None;
        let asked = Instant::now();
        let stopped = terminate(&mut self.child, bound);
        tracing::info!(
            what = self.what,
            ?stopped,
            took_ms = elapsed_ms(asked),
            "owly stopped"
        );
        stopped
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if !self.stopped {
            self.input = None;
            terminate(&mut self.child, DROP_BOUND);
        }
    }
}

/// What `owly send` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Delivered,
    Declined,
    Failed(String),
}

/// One step of `owly send`, read from its output and its error output. The progress is an
/// indication: it comes from the error output, which is not an interface of Owly's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Accepted,
    Progress { sent: u64, total: u64 },
    Done(Outcome),
}

/// A running `owly send`.
pub struct Sending {
    child: Child,
    steps: Receiver<Step>,
    stopped: bool,
}

impl Sending {
    fn start(mut command: Command, wake: Option<Wake>) -> io::Result<Sending> {
        let started = Instant::now();
        let mut child = command.spawn()?;
        tracing::info!(pid = child.id(), "owly send started");
        let wake_err = wake.clone();
        let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
            terminate(&mut child, Duration::ZERO);
            return Err(io::Error::other("no output"));
        };
        let (sender, steps) = mpsc::channel();
        let progress = sender.clone();
        let threads = [
            std::thread::Builder::new()
                .name("owly-send-err".into())
                .spawn(move || {
                    let lines = Lines::split_on(BufReader::new(stderr), 4096, b"\r\n");
                    for line in lines.map_while(Result::ok) {
                        if let Line::Text(text) = line
                            && let Some(step) = progress_step(&text)
                        {
                            if step == Step::Accepted {
                                tracing::info!(
                                    after_ms = elapsed_ms(started),
                                    "owly send: accepted"
                                );
                            }
                            if progress.send(step).is_err() {
                                return;
                            }
                            if let Some(wake) = &wake_err {
                                wake.call();
                            }
                        }
                    }
                }),
            std::thread::Builder::new()
                .name("owly-send-out".into())
                .spawn(move || {
                    let mut outcome = None;
                    for line in Lines::new(BufReader::new(stdout), 4096).map_while(Result::ok) {
                        if let Line::Text(text) = line {
                            outcome = outcome_of(&text).or(outcome);
                        }
                    }
                    let outcome = outcome.unwrap_or(Outcome::Failed(String::new()));
                    tracing::info!(?outcome, after_ms = elapsed_ms(started), "owly send ended");
                    let _ = sender.send(Step::Done(outcome));
                    if let Some(wake) = &wake {
                        wake.call();
                    }
                }),
        ];
        if let Some(Err(error)) = threads.into_iter().find(Result::is_err) {
            terminate(&mut child, Duration::ZERO);
            return Err(error);
        }
        Ok(Sending {
            child,
            steps,
            stopped: false,
        })
    }

    /// The next step, waiting `limit` at most. After `Done`, nothing more comes.
    pub fn next(&self, limit: Duration) -> Option<Step> {
        match self.steps.recv_timeout(limit) {
            Ok(step) => Some(step),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Step::Done(Outcome::Failed(String::new()))),
        }
    }

    /// Stops it, as `Running::stop`.
    pub fn stop(mut self, bound: Duration) -> Stopped {
        self.stopped = true;
        terminate(&mut self.child, bound)
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        if !self.stopped {
            terminate(&mut self.child, DROP_BOUND);
        }
    }
}

/// A line of `owly send`'s error output: `accepted`, or `SENT / TOTAL bytes`.
fn progress_step(line: &str) -> Option<Step> {
    let line = line.trim();
    if line == "accepted" {
        return Some(Step::Accepted);
    }
    let (sent, total) = line.strip_suffix(" bytes")?.split_once(" / ")?;
    let (sent, total) = (sent.parse().ok()?, total.parse().ok()?);
    (sent <= total).then_some(Step::Progress { sent, total })
}

/// The last line of `owly send`'s output.
fn outcome_of(line: &str) -> Option<Outcome> {
    match line.trim() {
        "delivered" => Some(Outcome::Delivered),
        "declined" => Some(Outcome::Declined),
        other => other.strip_prefix("failed: ").map(|reason| {
            Outcome::Failed(crate::clean::cut(
                &crate::clean::strip(reason),
                crate::clean::LINK_MAX,
            ))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_progress_of_send_is_read_from_its_error_output() {
        assert_eq!(progress_step("accepted"), Some(Step::Accepted));
        assert_eq!(
            progress_step("1024 / 4096 bytes"),
            Some(Step::Progress {
                sent: 1024,
                total: 4096
            })
        );
        for odd in [
            "",
            "looking for a receiver for 30 s...",
            "5 / 4 bytes",
            "x / 4 bytes",
        ] {
            assert_eq!(progress_step(odd), None, "{odd}");
        }
    }

    #[test]
    fn the_outcome_of_send_is_its_last_line() {
        assert_eq!(outcome_of("delivered"), Some(Outcome::Delivered));
        assert_eq!(outcome_of("declined"), Some(Outcome::Declined));
        assert_eq!(
            outcome_of("failed: no receiver\u{7}"),
            Some(Outcome::Failed("no receiver".into()))
        );
        assert_eq!(outcome_of("sending to ..."), None);
    }
}
