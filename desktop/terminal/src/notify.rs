//! A long command that ends while the window is elsewhere says so (lot T-06), in the desktop's
//! notifications: « cargo build : réussi en 3 min 05 s », or its code. A click on it brings
//! Inquiry forward (the notification names `inquiry.desktop`) and shows the tab of the
//! command.
//!
//! Only a command of `LONG` or more, finished while the window had not the keyboard: what one
//! waits for, not each `ls`. The block's own text (the command) is the only thing sent, to the
//! session's notification service; nothing leaves the machine.

use std::time::Duration;

use iced::futures::channel::oneshot;

use crate::blocks::Block;
use crate::pane::PaneId;

/// From this long, a command's end is worth a notification.
pub const LONG: Duration = Duration::from_secs(10);
/// The command shown at most, in characters.
const COMMAND_CHARS: usize = 80;

/// What a notification says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub title: String,
    pub body: String,
    /// It failed.
    pub failed: bool,
}

/// Whether the end of `block` is worth telling: long, finished, while the window was elsewhere.
pub fn worth(block: &Block, window_focused: bool) -> bool {
    !window_focused && block.finished && block.duration >= LONG && !block.command.trim().is_empty()
}

/// What the notification of `block` says: its command, then its status.
pub fn said(block: &Block) -> Said {
    let mut command: String = block.command.lines().next().unwrap_or_default().to_owned();
    if command.chars().count() > COMMAND_CHARS {
        command = command.chars().take(COMMAND_CHARS - 1).collect::<String>() + "…";
    }
    let failed = block.code.is_some_and(|c| c != 0);
    let title = if failed {
        sherlock_ui::i18n::Tr("terminal-done-failed").get()
    } else {
        sherlock_ui::i18n::Tr("terminal-done-ok").get()
    };
    Said {
        title: title.to_owned(),
        body: format!(
            "{command}\n{}",
            sherlock_ui::terminal::status(block.code, true, block.duration)
        ),
        failed,
    }
}

/// The least time between two notifications a pane's programs ask for.
pub const PROGRAM_GAP: Duration = Duration::from_secs(3);

/// What a program's notification says: its title, else the terminal's name for it.
pub fn from_program(title: String, body: String) -> Said {
    let title = if title.is_empty() {
        sherlock_ui::i18n::Tr("terminal-program-notify")
            .get()
            .to_owned()
    } else {
        title
    };
    Said {
        title,
        body,
        failed: false,
    }
}

/// Sends `said` off the window's thread; the receiver gets the pane when the notification is
/// clicked, and is dropped when it closes otherwise.
pub fn send(said: Said, pane: PaneId) -> oneshot::Receiver<PaneId> {
    let (clicked, receiver) = oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("inquiry-notify".into())
        .spawn(move || match notify_and_wait(&said) {
            Ok(true) => {
                let _ = clicked.send(pane);
            }
            Ok(false) => {}
            Err(error) => tracing::info!(%error, "no notification"),
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "no notification");
    }
    receiver
}

/// Sends the notification through the desktop's shared sender (`system_services::notify`,
/// lot Q-286), then waits for its click (true) or its closing (false).
fn notify_and_wait(said: &Said) -> system_services::Result<bool> {
    zbus::block_on(async {
        let bus = zbus::Connection::session().await?;
        system_services::notify::send_clickable(
            &bus,
            sherlock_ui::terminal::text::APP_NAME.get(),
            &said.title,
            &said.body,
            sherlock_ui::i18n::Tr("terminal-done-show").get(),
            Some(crate::shell::APP_ID),
        )
        .await
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::Captured;

    fn block(command: &str, code: Option<i32>, seconds: u64) -> Block {
        Block {
            id: 1,
            command: command.into(),
            directory: None,
            branch: None,
            code,
            finished: true,
            duration: Duration::from_secs(seconds),
            output: Captured::default(),
            expanded: false,
        }
    }

    #[test]
    fn only_a_long_command_ended_elsewhere_is_told() {
        assert!(worth(&block("cargo build", Some(0), 30), false));
        assert!(!worth(&block("cargo build", Some(0), 30), true));
        assert!(!worth(&block("ls", Some(0), 1), false));
        assert!(!worth(&block("", Some(0), 30), false));
        let mut running = block("sleep 60", None, 30);
        running.finished = false;
        assert!(!worth(&running, false));
    }

    #[test]
    fn the_notification_says_the_command_and_its_status() {
        let ok = said(&block("cargo build --release", Some(0), 185));
        assert_eq!(ok.title, "Commande terminée");
        assert_eq!(ok.body, "cargo build --release\nréussi en 3 min 05 s");
        assert!(!ok.failed);
        let failed = said(&block("cargo test", Some(101), 42));
        assert_eq!(failed.title, "Commande en échec");
        assert!(
            failed.body.ends_with("code 101, après 42 s"),
            "{}",
            failed.body
        );
        assert!(failed.failed);
        let long = said(&block(&"x".repeat(200), Some(0), 12));
        assert_eq!(
            long.body.lines().next().unwrap().chars().count(),
            COMMAND_CHARS
        );
    }
}
