//! What the interface says unasked (lot J-40): the banner of a failure or of a cause that
//! lasts, and the line of a result.

use iced::Task;
use sherlock_ui::games_notice::text as t;

use super::{App, Message, Screen, Tab, Target};
use crate::notice::{Banner, Failure, Tone};

impl App {
    /// Says `words` where the interface says a result (`notice`).
    pub(crate) fn say(&mut self, words: String) -> Task<Message> {
        self.notice = Some(words);
        Task::none()
    }

    /// Says `failure`: on the line of a result when it needs no answer, in a banner otherwise.
    pub(crate) fn fail(&mut self, failure: Failure) -> Task<Message> {
        if failure.passing() {
            return self.say(failure.sentence());
        }
        self.failure = Some(failure);
        Task::none()
    }

    /// The banner of the screen shown: what failed last; else the launcher stopped once « Plus
    /// tard » was chosen (design 6.12); else no network, on « Accueil » and « Téléchargements ».
    pub fn banner(&self) -> Option<Banner> {
        if !matches!(
            self.screen,
            Screen::Tab(_) | Screen::Game(_) | Screen::Controllers
        ) {
            return None;
        }
        if let Some(failure) = &self.failure {
            return Some(Banner {
                tone: Tone::Error,
                words: failure.sentence(),
                action: Target::Dismiss,
                label: t::CLOSE.get().to_owned(),
            });
        }
        if self.down_later
            && let Some((launcher, _)) = self.trouble()
        {
            return Some(Banner {
                tone: Tone::Warning,
                words: sherlock_ui::t!("games-notice-stopped", launcher = launcher),
                action: Target::Retry,
                label: sherlock_ui::t!("games-notice-relaunch", launcher = launcher),
            });
        }
        let offline = match self.screen {
            Screen::Tab(Tab::Home) => t::OFFLINE,
            Screen::Tab(Tab::Downloads) => t::OFFLINE_DOWNLOADS,
            _ => return None,
        };
        (self.quick.online == Some(false)).then(|| Banner {
            tone: Tone::Warning,
            words: offline.get().to_owned(),
            action: Target::QuickAccess,
            label: t::WIFI.get().to_owned(),
        })
    }
}
