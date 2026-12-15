//! What leaves the window (lot A-28d2): a link of Sherlock's words, opened by the session's
//! browser on a click only, and a code block copied. Never through a shell.

use std::io::Write;
use std::process::{Command, Stdio};

pub use sherlock_ui::sherlock::markdown::openable;

/// Opens `url` with `xdg-open`, when it is openable.
pub fn open_link(url: &str) {
    if !openable(url) {
        tracing::info!("a link that is not of the web left closed");
        return;
    }
    // In a systemd scope of its own, its output in the user's journal (lot D-53), with the
    // environment the application started with, not its renderer choice (lot Q-294).
    let mut command = mime_apps::launch::command("xdg-open", "xdg-open");
    sherlock_ui::gpu::for_child(&mut command);
    let started = command.arg(url).stdin(Stdio::null()).spawn();
    match started {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => tracing::warn!(%error, "the link cannot be opened"),
    }
}

/// What a failure's button opens (lot A-38): Control Room's network page, a terminal running
/// Claude Code for the user to log in (Sherlock never logs in in their place), Claude Code's
/// installation page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    Network,
    Login,
    Install,
    /// Sherlock's page of Control Room, from the settings (lot A-53).
    Settings,
}

/// Claude Code's installation page, as the launcher's sentence names it.
pub const INSTALL_PAGE: &str = "https://code.claude.com/docs/en/setup";

impl Fix {
    /// The program and its arguments; `None` for the page, opened as a link.
    pub fn command(self) -> Option<(&'static str, &'static [&'static str])> {
        match self {
            Fix::Network => Some(("control-room", &["--page", "network"])),
            Fix::Login => Some(("sherlockos-terminal", &["-e", "claude"])),
            Fix::Install => None,
            Fix::Settings => Some(("control-room", &["--page", "sherlock"])),
        }
    }

    /// Opens it, in a systemd scope of its own; never through a shell.
    pub fn open(self) {
        let Some((program, args)) = self.command() else {
            open_link(INSTALL_PAGE);
            return;
        };
        let mut command = mime_apps::launch::command(program, program);
        sherlock_ui::gpu::for_child(&mut command);
        let started = command.args(args).stdin(Stdio::null()).spawn();
        match started {
            Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
            Err(error) => tracing::warn!(%error, program, "the fix cannot be opened"),
        }
    }
}

/// Copies `text` with `wl-copy`, which keeps offering it once the window is closed, as the
/// launcher does.
pub fn copy(text: &str) {
    let started = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(error) => {
            tracing::warn!(%error, "nothing copied: wl-copy is missing");
            return;
        }
    };
    let text = text.to_owned();
    drop(std::thread::spawn(move || {
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(text.as_bytes());
        }
        child.wait()
    }));
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_web_and_mail_open() {
        for yes in ["https://archlinux.org", "HTTP://x.y", "mailto:a@b.c"] {
            assert!(super::openable(yes), "{yes}");
        }
        for no in [
            "file:///etc/passwd",
            "javascript:x",
            "/usr/bin/x",
            "https://a\nb",
        ] {
            assert!(!super::openable(no), "{no}");
        }
    }
}
