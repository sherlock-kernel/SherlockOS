//! What the dock says through a desktop notification (issue #948): an application it started
//! that failed before its first window came. The icon stops bouncing and the notification says
//! which one and why, as the compositor confirms a screenshot: the dock may be hidden, and the
//! notification stays in the history.

use std::sync::mpsc;
use std::time::Duration;

use sherlock_ui::dock::text;

use crate::launch::Failure;

/// A notification: its title and its body.
pub type Notice = (String, String);

/// How long the notification server has to answer one.
const LIMIT: Duration = Duration::from_secs(2);
/// The notices waiting for the server: more are dropped.
const QUEUE: usize = 8;

/// What is said when the application `name` failed with `failure`.
pub fn said(name: &str, failure: Failure) -> Notice {
    let body = match failure {
        Failure::NotStarted => text::NOT_STARTED_MISSING.get().to_owned(),
        Failure::Exited(Some(code)) => text::not_started_exited(code),
        Failure::Exited(None) => text::NOT_STARTED_KILLED.get().to_owned(),
    };
    (text::not_started(name), body)
}

/// A thread of its own that sends the notices on the session bus, its connection made again
/// after an error (a bus or a server that restarted is found again).
pub fn notifier() -> Option<mpsc::SyncSender<Notice>> {
    let (sender, notices) = mpsc::sync_channel::<Notice>(QUEUE);
    let spawned = std::thread::Builder::new()
        .name(String::from("dock-notify"))
        .spawn(move || {
            let mut bus: Option<zbus::Connection> = None;
            while let Ok((title, body)) = notices.recv() {
                let sent = zbus::block_on(async {
                    if bus.is_none() {
                        let builder = zbus::connection::Builder::session()?;
                        bus = Some(builder.method_timeout(LIMIT).build().await?);
                    }
                    match &bus {
                        Some(bus) => {
                            let app = text::DOCK.get();
                            system_services::notify::send(bus, app, &title, &body)
                                .await
                                .map_err(|p| zbus::Error::Failure(p.to_string()))
                        }
                        None => Ok(0),
                    }
                });
                if let Err(error) = sent {
                    tracing::warn!(%error, "the dock's notification");
                    bus = None;
                }
            }
        });
    match spawned {
        Ok(_) => Some(sender),
        Err(error) => {
            tracing::warn!(%error, "no thread for the dock's notifications");
            None
        }
    }
}
