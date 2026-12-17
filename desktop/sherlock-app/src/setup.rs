//! Whether Claude Code can answer (lot SH-08c), as sherlockd checks it before a request: the
//! exit code of `claude auth status` alone, its output (which names the account) never read,
//! no key in its environment. The welcome shows the steps left; the user logs in, never
//! Sherlock.

use std::process::{Command, Stdio};
use std::time::Duration;

/// How long `claude auth status` may take.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Claude Code's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    /// Not checked yet, or the check did not say: the welcome as usual.
    Unknown,
    /// The `claude` program is not there.
    Missing,
    /// Installed, not logged in.
    LoggedOut,
    Ready,
}

impl Setup {
    /// The state an exit code says: 0 logged in, 1 not; any other, nothing known.
    pub fn of(code: Option<i32>) -> Self {
        match code {
            Some(0) => Self::Ready,
            Some(1) => Self::LoggedOut,
            _ => Self::Unknown,
        }
    }
}

/// Runs `claude auth status` off the interface thread.
pub async fn check() -> Setup {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(run());
    });
    // Past the delay the thread is left to end by itself.
    receive.recv_timeout(TIMEOUT).unwrap_or(Setup::Unknown)
}

fn run() -> Setup {
    let status = Command::new("claude")
        .args(["auth", "status"])
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match status {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Setup::Missing,
        Err(_) => Setup::Unknown,
        Ok(status) => Setup::of(status.code()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_code_alone_says_the_state() {
        assert_eq!(Setup::of(Some(0)), Setup::Ready);
        assert_eq!(Setup::of(Some(1)), Setup::LoggedOut);
        assert_eq!(Setup::of(Some(2)), Setup::Unknown);
        assert_eq!(Setup::of(None), Setup::Unknown);
    }
}
