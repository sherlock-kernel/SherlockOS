//! « Installer » (issue #897): our sheet first (the size, the free space, the library), then
//! Steam. With one library and room enough, the install is asked for unseen: a request in
//! `$XDG_RUNTIME_DIR/sherlockos-steam-install` lets the compositor press Steam's button without
//! showing it (`desktop/compositor/src/steam_install.rs`), and it writes back how that went. With
//! several libraries or no room, Steam's dialog shows and the player chooses there.
//!
//! « Reprendre » (issue #913), for a download Steam paused or left without its manifest:
//! `resume <appid>`, then Steam's page of the game, whose « Resume » the compositor presses.
//!
//! What is said follows the compositor's answer, and a pressed button is trusted only once
//! Steam's manifests show the download.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use games::source::{Id, steam};
use sherlock_ui::games::text as t;

use super::{App, Sheet};

/// The file of the request, shared with the compositor.
pub const INSTALL_MARK: &str = "sherlockos-steam-install";

/// How long the compositor may take to answer: it takes the request within 20 s and looks for
/// Steam's button for 40 s (Steam may have to start).
pub const ANSWER_WAIT: Duration = Duration::from_secs(65);

/// How long after the button pressed Steam's manifests may take to show the download.
pub const DOWNLOAD_WAIT: Duration = Duration::from_secs(20);

/// The file holds one short line.
const MARK_MAX: u64 = 64;

/// What the install sheet offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// One library with room: « Installer », and Steam's dialog is answered unseen.
    Unseen,
    /// Several libraries, or none read: Steam's dialog asks which one.
    Libraries,
    /// One library without room enough for the game: Steam's dialog shows.
    NoRoom,
}

/// The compositor's line in the request's file, by its word, for the game `appid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Not taken yet, or its button being looked for.
    Waiting,
    /// Steam's button pressed.
    Accepted,
    /// Steam's window shown to the player.
    Shown,
    /// No window of Steam came.
    Missed,
}

impl App {
    /// « Installer »: our sheet, over the game's page.
    pub(super) fn open_install(&mut self, id: Id) -> iced::Task<super::Message> {
        let shown = if self.screen == super::Screen::Game(id.clone()) {
            iced::Task::none()
        } else {
            self.show(super::Screen::Game(id))
        };
        self.open_sheet(Sheet::Install);
        shown
    }

    /// What the install of `id` offers, from the libraries and the game's size.
    pub fn install_choice(&self, id: &Id) -> Choice {
        let [library] = self.full.libraries.as_slice() else {
            return Choice::Libraries;
        };
        let needed = self.game(id).and_then(|g| g.size);
        match (needed, library.space) {
            (Some(needed), Some(space)) if needed > space.free => Choice::NoRoom,
            _ => Choice::Unseen,
        }
    }

    /// Writes the request for `id` when its install goes unseen, just before Steam is asked:
    /// whether it was written.
    pub(super) fn ask_unseen(&mut self, id: &Id) -> bool {
        let (Some(appid), Some(path)) = (steam::appid(id), self.install_mark.clone()) else {
            return false;
        };
        if self.install_choice(id) != Choice::Unseen {
            return false;
        }
        match write_mark(&path, &format!("ask {appid}\n")) {
            Ok(()) => {
                self.install_asked = Some((appid, Instant::now()));
                self.install_resume = false;
                self.install_accepted = None;
                true
            }
            Err(error) => {
                tracing::warn!(%error, "Steam's install dialog will show: no request");
                false
            }
        }
    }

    /// Whether « Reprendre » can take `id`'s download up again in its launcher, unseen.
    pub(super) fn can_resume_in(&self, id: &Id) -> bool {
        steam::appid(id).is_some() && self.install_mark.is_some()
    }

    /// « Reprendre »: the request, then Steam's page of the game, whose « Resume » the
    /// compositor presses. Steam's windows stay hidden: no file of Steam shown.
    pub(super) fn resume_in(&mut self, id: Id) -> iced::Task<super::Message> {
        let (Some(appid), Some(path)) = (steam::appid(&id), self.install_mark.clone()) else {
            return iced::Task::none();
        };
        let Some(launch) = self.source(&id).and_then(|s| s.open_in_launcher(&id)) else {
            return iced::Task::none();
        };
        if let Err(error) = write_mark(&path, &format!("resume {appid}\n")) {
            tracing::warn!(%error, "the download is not taken up again: no request");
            return iced::Task::none();
        }
        self.install_asked = Some((appid, Instant::now()));
        self.install_resume = true;
        self.install_accepted = None;
        self.notice = Some(t::RESUME_STARTING.get().to_owned());
        let failure = crate::notice::Failure::Launcher(self.launcher_of(&id));
        super::run(launch.program, launch.args, failure)
    }

    /// Reads how the compositor answered the request, every second: says it once it is known,
    /// or once it is late. A button pressed is said once Steam's manifests show the download.
    pub(super) fn follow_install(&mut self) {
        let Some((appid, since)) = self.install_asked else {
            return;
        };
        let answer = self
            .install_mark
            .as_deref()
            .and_then(|p| read_answer(p, appid));
        let resume = self.install_resume;
        let said = match answer {
            Some(Answer::Accepted) => {
                let accepted = *self.install_accepted.get_or_insert_with(Instant::now);
                if self.download_runs(appid) {
                    if resume {
                        t::RESUME_STARTED
                    } else {
                        t::INSTALL_STARTED
                    }
                } else if accepted.elapsed() < DOWNLOAD_WAIT {
                    return;
                } else {
                    t::INSTALL_NOT_STARTED
                }
            }
            Some(Answer::Shown) if resume => t::RESUME_SHOWN,
            Some(Answer::Shown) => t::INSTALL_SHOWN,
            Some(Answer::Missed) => t::INSTALL_NO_ANSWER,
            _ if since.elapsed() < ANSWER_WAIT => return,
            _ => t::INSTALL_NO_ANSWER,
        };
        self.notice = Some(said.get().to_owned());
        self.install_asked = None;
        self.install_accepted = None;
        if let Some(path) = &self.install_mark
            && let Err(error) = std::fs::remove_file(path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "the request of an install is not removed");
        }
    }

    /// Whether Steam's manifests show `appid` downloading (or done): queued, running, checked;
    /// for a resume, no longer paused.
    fn download_runs(&self, appid: u32) -> bool {
        let id = steam::id(appid);
        match self.progress(&id).map(|p| p.status) {
            Some(games::steam::Status::Paused) => false,
            Some(_) => true,
            None => self.game(&id).is_some_and(|g| g.installed),
        }
    }
}

/// Where the request's file is, if the session has a runtime folder.
pub fn mark_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join(INSTALL_MARK))
}

/// Writes `line` whole: the compositor reads the old line or the new one.
fn write_mark(path: &Path, line: &str) -> std::io::Result<()> {
    let next = path.with_extension("new");
    std::fs::write(&next, line)?;
    std::fs::rename(&next, path)
}

/// The compositor's answer for `appid` in `path`; none for another game or a file not ours.
pub fn read_answer(path: &Path, appid: u32) -> Option<Answer> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MARK_MAX + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MARK_MAX {
        return None;
    }
    let (word, game) = text.trim().split_once(' ')?;
    if game.parse::<u32>().ok()? != appid {
        return None;
    }
    match word {
        "ask" | "resume" | "pressed" => Some(Answer::Waiting),
        "accepted" => Some(Answer::Accepted),
        "shown" => Some(Answer::Shown),
        "missed" => Some(Answer::Missed),
        _ => None,
    }
}
