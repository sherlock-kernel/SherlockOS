//! « Revenir au bureau ? » (lot J-48, issue #877). Leaving the game mode ends its programs: the
//! game running, Discord, Steam's downloads. « Revenir au bureau », from « Menu », « Accès
//! rapide » or a message screen, asks first when one of them would be lost: a game running is
//! closed only by holding A, as quitting it is; downloads and Discord by a plain press. With
//! nothing at stake, the mode is left at once. « Rester » is focused, and B or ≡ stay.

use std::time::{Duration, Instant};

use games::source::Status;
use iced::Task;
use sherlock_ui::games::text as t;

use super::{App, Message};
use crate::focus::Direction;
use crate::pad::Press;
use crate::quick;

/// How long a switch asked keeps a second one from starting: the compositor stops within a
/// second once it is asked.
const SWITCHING: Duration = Duration::from_secs(5);

/// The two answers, « Rester » first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Answer {
    #[default]
    Stay,
    Go,
}

/// What leaving would end, and the answer focused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leave {
    /// The name of the game running.
    pub game: Option<String>,
    /// Downloads under way.
    pub downloads: usize,
    /// Discord runs: a call would end.
    pub discord: bool,
    pub focus: Answer,
}

impl Leave {
    /// Whether anything would be lost.
    pub fn at_stake(&self) -> bool {
        self.game.is_some() || self.downloads > 0 || self.discord
    }

    /// A game would be closed: « Revenir au bureau » is held.
    pub fn held(&self) -> bool {
        self.game.is_some()
    }

    /// What the sheet says, one sentence a thing lost.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(game) = &self.game {
            lines.push(sherlock_ui::t!("games-leave-game", game = game.as_str()));
        }
        if self.downloads > 0 {
            lines.push(sherlock_ui::t!(
                "games-leave-downloads",
                count = self.downloads
            ));
        }
        if self.discord {
            lines.push(t::LEAVE_DISCORD.get().to_owned());
        }
        lines
    }
}

impl App {
    /// What leaving the mode now would end.
    pub fn at_stake(&self) -> Leave {
        let downloads = self
            .quick
            .downloads
            .iter()
            .filter(|(_, progress)| progress.status == Status::Downloading)
            .count();
        Leave {
            game: self.quick.running.as_ref().map(|id| self.name_of(id)),
            downloads,
            discord: self.discord_panel != quick::Panel::Closed,
            focus: Answer::Stay,
        }
    }

    /// « Revenir au bureau »: the question when something would be lost, the switch otherwise.
    pub(super) fn ask_desktop(&mut self) -> Task<Message> {
        if self
            .switching
            .is_some_and(|since| since.elapsed() < SWITCHING)
        {
            return Task::none();
        }
        let leave = self.at_stake();
        if !leave.at_stake() {
            return self.leave_now();
        }
        self.hold = None;
        self.leave = Some(leave);
        self.motion.focus_moved();
        Task::none()
    }

    /// Back to the desktop, whatever it ends: the question and the panels closed first.
    pub(super) fn leave_now(&mut self) -> Task<Message> {
        self.leave = None;
        self.hold = None;
        let close = if self.quick_window.is_some() {
            self.toggle_quick()
        } else {
            Task::none()
        };
        if self.account_menu.is_some() {
            let _ = self.close_accounts();
        }
        self.switching = Some(Instant::now());
        Task::batch([close, self.desktop()])
    }

    /// The controller or the keyboard on the question.
    pub(super) fn leave_press(&mut self, press: Press) -> Task<Message> {
        let Some(leave) = &mut self.leave else {
            return Task::none();
        };
        match press {
            Press::Move(Direction::Up) => leave.focus = Answer::Stay,
            Press::Move(Direction::Down) => leave.focus = Answer::Go,
            Press::Select => return self.answer_leave(None),
            Press::Back | Press::Erase | Press::Menu => self.leave = None,
            _ => {}
        }
        self.motion.focus_moved();
        Task::none()
    }

    /// An answer chosen, by a press (`None`: the focused one) or a click. « Revenir au bureau »
    /// is held when a game runs: its press only starts the hold.
    pub(super) fn answer_leave(&mut self, clicked: Option<Answer>) -> Task<Message> {
        let Some(leave) = &mut self.leave else {
            return Task::none();
        };
        if let Some(answer) = clicked {
            leave.focus = answer;
        }
        match leave.focus {
            Answer::Stay => {
                self.leave = None;
                Task::none()
            }
            Answer::Go if leave.held() => {
                if self.hold.is_none() {
                    self.hold = Some(Instant::now());
                    self.motion.now = Instant::now();
                }
                Task::none()
            }
            Answer::Go => self.leave_now(),
        }
    }
}
