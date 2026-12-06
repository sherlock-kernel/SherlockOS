//! « Installer » (issue #897): our sheet first (the size, the free space, the library), then
//! Steam. With one library and room enough, the install is asked for unseen: a request in
//! `$XDG_RUNTIME_DIR/sherlockos-steam-install` lets the compositor answer Steam's dialog with
//! Return without showing it (`desktop/compositor/src/steam_install.rs`), and it writes back how
//! that went. With several libraries or no room, Steam's dialog shows and the player chooses
//! there.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use games::source::{Id, steam};
use sherlock_ui::games::text as t;

use super::{App, Sheet};

/// The file of the request, shared with the compositor.
pub const INSTALL_MARK: &str = "sherlockos-steam-install";

/// How long the compositor may take to answer: Steam's dialog may come up to 20 s after the
/// request, and is shown at the latest 6 s after it came.
pub const ANSWER_WAIT: Duration = Duration::from_secs(30);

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
    /// Not taken yet, or Return being pressed.
    Waiting,
    Accepted,
    Shown,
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
                true
            }
            Err(error) => {
                tracing::warn!(%error, "Steam's install dialog will show: no request");
                false
            }
        }
    }

    /// Reads how the compositor answered the request, every second: says it once it is known,
    /// or once it is late.
    pub(super) fn follow_install(&mut self) {
        let Some((appid, since)) = self.install_asked else {
            return;
        };
        let answer = self
            .install_mark
            .as_deref()
            .and_then(|p| read_answer(p, appid));
        let said = match answer {
            Some(Answer::Accepted) => t::INSTALL_STARTED,
            Some(Answer::Shown) => t::INSTALL_SHOWN,
            _ if since.elapsed() < ANSWER_WAIT => return,
            _ => t::INSTALL_NO_ANSWER,
        };
        self.notice = Some(said.get().to_owned());
        self.install_asked = None;
        if let Some(path) = &self.install_mark
            && let Err(error) = std::fs::remove_file(path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "the request of an install is not removed");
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
        "ask" | "pressed" => Some(Answer::Waiting),
        "accepted" => Some(Answer::Accepted),
        "shown" => Some(Answer::Shown),
        _ => None,
    }
}
