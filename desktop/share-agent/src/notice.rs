//! The notifications of the agent (ADR 0072): files received, which a click shows in Evidence;
//! links received, shown as text and never opened; a transfer that failed or was interrupted;
//! receiving that could not start; the Wi-Fi back, or not.

use std::path::{Path, PathBuf};

use owly_session::clean;
use owly_session::window::Notice;
use sherlock_ui::share::text;

/// The names a notification lists, at most; the others are counted.
pub const NAMES_SHOWN: usize = 3;

/// Evidence, which shows a file in its folder, selected (as the launcher's « Afficher dans
/// Evidence »).
pub const EVIDENCE: &str = "evidence";

/// What a notification says, and what a click on it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub summary: String,
    pub body: String,
    /// The file Evidence shows on a click.
    pub opens: Option<PathBuf>,
}

/// The files that are really in `folder`: what `owly` names elsewhere is not shown nor opened.
pub fn in_folder(paths: &[PathBuf], folder: &Path) -> Vec<PathBuf> {
    let folder = folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf());
    paths
        .iter()
        .filter(|path| {
            path.canonicalize()
                .is_ok_and(|real| real.parent() == Some(folder.as_path()) && real.is_file())
        })
        .cloned()
        .collect()
}

/// A list of names for a body, escaped, the ones past `NAMES_SHOWN` counted.
fn names(names: &[String]) -> String {
    let mut lines: Vec<String> = names
        .iter()
        .take(NAMES_SHOWN)
        .map(|name| clean::markup(name))
        .collect();
    if names.len() > NAMES_SHOWN {
        lines.push(text::more(names.len() - NAMES_SHOWN));
    }
    lines.join("\n")
}

/// What `notice` says; `None` when there is nothing to say (files that are not in the folder).
pub fn said(notice: &Notice, folder: &Path) -> Option<Said> {
    let plain = |summary: &str, body: &str| Said {
        summary: summary.to_owned(),
        body: body.to_owned(),
        opens: None,
    };
    Some(match notice {
        Notice::Received(paths) => {
            let files = in_folder(paths, folder);
            let shown: Vec<String> = files
                .iter()
                .map(|path| clean::file_name(&path.to_string_lossy()))
                .collect();
            if shown.is_empty() {
                return None;
            }
            Said {
                summary: text::received(shown.len()),
                body: names(&shown),
                opens: files.first().cloned(),
            }
        }
        Notice::Links(links) => {
            let shown: Vec<String> = links.iter().map(|link| clean::link(link)).collect();
            if shown.is_empty() {
                return None;
            }
            Said {
                summary: text::links(shown.len()),
                body: format!("{}\n{}", names(&shown), text::LINKS_NOT_OPENED.get()),
                opens: None,
            }
        }
        Notice::Failed => plain(text::FAILED.get(), text::FAILED_BODY.get()),
        Notice::NotStarted => plain(text::NOT_STARTED.get(), text::NOT_STARTED_BODY.get()),
        Notice::Interrupted => plain(text::INTERRUPTED.get(), text::INTERRUPTED_BODY.get()),
        Notice::WifiBack(true) => plain(text::WIFI_BACK.get(), text::WIFI_BACK_BODY.get()),
        Notice::WifiBack(false) => plain(text::WIFI_NOT_BACK.get(), text::WIFI_NOT_BACK_BODY.get()),
    })
}

/// What the end of a sending says; nothing when the user cancelled it.
pub fn sent(ended: &crate::outgoing::Ended) -> Option<Said> {
    use crate::outgoing::Ended;
    let (summary, body) = match ended {
        Ended::Delivered(name) => (text::sent(&clean::markup(name)), text::SENT_BODY.get()),
        Ended::Declined(name) => (
            text::declined(&clean::markup(name)),
            text::DECLINED_BODY.get(),
        ),
        Ended::Failed => (
            text::SEND_FAILED.get().to_owned(),
            text::SEND_FAILED_BODY.get(),
        ),
        // Cancelled: nothing to say; handed to the phone's service, it tells how it goes.
        Ended::Cancelled | Ended::Handed => return None,
    };
    Some(Said {
        summary,
        body: body.to_owned(),
        opens: None,
    })
}

/// The longest text received shown in a notification, in characters.
pub const TEXT_SHOWN: usize = 400;

/// A text an Android device sent through Quick Share (lot AN-13): shown, escaped and cut.
pub fn text(text: &str) -> Said {
    Said {
        summary: text::TEXT_RECEIVED.get().to_owned(),
        body: clean::markup(&clean::cut(&clean::strip(text), TEXT_SHOWN)),
        opens: None,
    }
}

/// Files refused for want of room on the disk, the sender told.
pub fn no_room() -> Said {
    Said {
        summary: text::NO_ROOM.get().to_owned(),
        body: text::NO_ROOM_BODY.get().to_owned(),
        opens: None,
    }
}

/// Sends `said`, off the agent's thread. A click on files received shows the first in Evidence.
pub fn send(said: Said) {
    let _ = std::thread::Builder::new()
        .name(String::from("share-notice"))
        .spawn(move || {
            let app = text::APP.get();
            tracing::info!(opens = said.opens.is_some(), "notification: sent");
            let sent = zbus::block_on(async {
                let bus = zbus::Connection::session().await?;
                match &said.opens {
                    Some(_) => {
                        system_services::notify::send_clickable(
                            &bus,
                            app,
                            &said.summary,
                            &said.body,
                            text::SHOW.get(),
                            Some(EVIDENCE),
                        )
                        .await
                    }
                    None => system_services::notify::send(&bus, app, &said.summary, &said.body)
                        .await
                        .map(|_| false),
                }
                .map_err(|error| zbus::Error::Failure(error.to_string()))
            });
            match sent {
                Ok(true) => {
                    if let Some(file) = &said.opens {
                        let mut evidence = std::process::Command::new(EVIDENCE);
                        evidence.arg(file).stdin(std::process::Stdio::null());
                        // Evidence chooses its own renderer: the agent's choice is not passed on.
                        sherlock_ui::gpu::for_child(&mut evidence);
                        let started = evidence.spawn();
                        match started {
                            // Reaped from a thread of its own: Evidence lives on.
                            Ok(mut child) => {
                                let _ = std::thread::spawn(move || child.wait());
                            }
                            Err(error) => tracing::warn!(%error, "Evidence did not start"),
                        }
                    }
                }
                Ok(false) => {}
                Err(error) => tracing::warn!(%error, "no notification"),
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("share-notice-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        dir
    }

    #[test]
    fn files_received_are_listed_and_the_first_opens() {
        let dir = folder("files");
        let mut paths = Vec::new();
        for name in ["a.jpg", "b <i>.jpg", "c.jpg", "d.jpg", "e.jpg"] {
            let path = dir.join(name);
            std::fs::write(&path, b"x").expect("written");
            paths.push(path);
        }
        let said = said(&Notice::Received(paths.clone()), &dir).expect("said");
        assert_eq!(said.opens.as_deref(), Some(paths[0].as_path()));
        let lines: Vec<&str> = said.body.lines().collect();
        assert_eq!(lines.len(), NAMES_SHOWN + 1);
        assert_eq!(lines[1], "b &lt;i&gt;.jpg", "markup escaped");
    }

    #[test]
    fn a_file_outside_the_folder_is_neither_shown_nor_opened() {
        let dir = folder("inside");
        let elsewhere = folder("elsewhere").join("x.jpg");
        std::fs::write(&elsewhere, b"x").expect("written");
        let sneaky = dir.join("..").join(
            elsewhere
                .strip_prefix(dir.parent().expect("parent"))
                .expect("sibling"),
        );
        assert_eq!(said(&Notice::Received(vec![elsewhere.clone()]), &dir), None);
        assert_eq!(said(&Notice::Received(vec![sneaky]), &dir), None);
        assert_eq!(
            said(&Notice::Received(vec![dir.join("missing")]), &dir),
            None
        );
    }

    #[test]
    fn links_are_shown_as_text_and_never_opened() {
        let said = said(
            &Notice::Links(vec![String::from("https://example.org/<b>")]),
            Path::new("/nowhere"),
        )
        .expect("said");
        assert_eq!(said.opens, None);
        assert!(said.body.starts_with("https://example.org/&lt;b&gt;"));
    }

    #[test]
    fn the_end_of_a_sending_is_told_unless_cancelled() {
        use crate::outgoing::Ended;
        assert_eq!(sent(&Ended::Cancelled), None);
        let said = sent(&Ended::Declined(String::from("<b>"))).expect("said");
        assert!(said.summary.contains("&lt;b&gt;"));
        assert!(sent(&Ended::Delivered(String::new())).is_some());
        assert!(sent(&Ended::Failed).is_some());
    }

    /// Lot AN-13: a text from an Android device, escaped, its control characters gone, cut.
    #[test]
    fn a_text_received_is_shown_escaped_and_cut() {
        let said = text("Rendez-vous <b>ici</b>\u{1b}[31m");
        assert_eq!(said.opens, None);
        assert!(said.body.contains("&lt;b&gt;ici"), "{}", said.body);
        assert!(!said.body.contains('\u{1b}'));
        let long = text(&"a".repeat(TEXT_SHOWN * 2));
        assert!(long.body.chars().count() <= TEXT_SHOWN + 1);
        assert!(!no_room().body.is_empty());
    }

    #[test]
    fn every_other_notice_says_something() {
        for notice in [
            Notice::Failed,
            Notice::NotStarted,
            Notice::Interrupted,
            Notice::WifiBack(true),
            Notice::WifiBack(false),
        ] {
            let said = said(&notice, Path::new("/nowhere")).expect("said");
            assert!(!said.summary.is_empty() && !said.body.is_empty());
            assert_eq!(said.opens, None);
        }
    }
}
