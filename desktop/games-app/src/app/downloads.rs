//! « Téléchargements » (lot J-45): three groups, each shown when it has a row. « En cours »
//! (downloading, paused, checked), « À suivre » (waiting their turn, in Steam's queue or ours),
//! « Terminés » (installed since the interface started). A on a row opens the game's page; right
//! reaches the row's buttons.
//!
//! No global pause: it stopped Steam's client, and a game running with it (#864). A download is
//! paused or resumed only as Steam's own: « Reprendre » presses Steam's « Resume » on a download
//! Steam paused (`resume <appid>`, `install.rs`). Steam has no address that pauses one download,
//! so « Mettre en pause » is not offered.

use games::source::{Id, Listed, Status};
use iced::Task;
use sherlock_ui::games::{self as look, text as t};

use super::{App, Message, Quick, Tab, Target};

/// A group of « Téléchargements », in the order shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// « En cours »: downloading, paused, being checked.
    Running,
    /// « À suivre »: waiting its turn.
    Next,
    /// « Terminés »: installed since the interface started.
    Done,
}

impl App {
    /// The group of a download listed in `downloads`.
    fn group_of(&self, id: &Id) -> Group {
        match self.progress(id).map(|p| p.status) {
            None | Some(Status::Queued | Status::Installed) => Group::Next,
            Some(_) => Group::Running,
        }
    }

    /// The rows of « Téléchargements », by group, each group shown only when it has a row.
    pub fn download_groups(&self) -> Vec<(Group, Vec<&Listed>)> {
        let mut downloads = self.downloads();
        // A game asked for in our queue that Steam already lists: once.
        let mut seen = std::collections::HashSet::new();
        downloads.retain(|g| seen.insert(g.id.clone()));
        let of = |group| -> Vec<&Listed> {
            downloads
                .iter()
                .filter(|g| self.group_of(&g.id) == group)
                .copied()
                .collect()
        };
        let done: Vec<&Listed> = self
            .finished
            .iter()
            .rev()
            .filter(|(id, _)| self.progress(id).is_none() && !self.queued(id))
            .filter_map(|(id, _)| self.game(id).filter(|g| g.installed))
            .take(look::FINISHED_MAX)
            .collect();
        [
            (Group::Running, of(Group::Running)),
            (Group::Next, of(Group::Next)),
            (Group::Done, done),
        ]
        .into_iter()
        .filter(|(_, games)| !games.is_empty())
        .collect()
    }

    /// The parts of a row: the row itself (the game's page), then its buttons.
    pub fn download_row(&self, group: Group, id: &Id) -> Vec<Target> {
        let mut row = vec![Target::Open(id.clone())];
        match group {
            Group::Running => {
                let status = self.progress(id).map(|p| p.status);
                if status == Some(Status::Paused) && self.can_resume_in(id) {
                    row.push(Target::ResumeIn(id.clone()));
                }
                // An install that failed (lot G-08b): « Réessayer »; « Options » removes it.
                if matches!(status, Some(Status::Failed(_))) {
                    row.push(Target::Reinstall(id.clone()));
                }
                if matches!(status, Some(Status::Downloading | Status::Paused)) {
                    row.push(Target::CancelDownload(id.clone()));
                }
            }
            Group::Next => row.push(Target::CancelDownload(id.clone())),
            Group::Done => row.push(Target::Play(id.clone())),
        }
        row
    }

    /// The parts of « Téléchargements », one row of the screen per game; with nothing,
    /// « Ouvrir la bibliothèque ».
    pub(super) fn download_targets(&self) -> Vec<Vec<Target>> {
        let groups = self.download_groups();
        if groups.is_empty() {
            return vec![vec![Target::Tab(Tab::Library)]];
        }
        groups
            .iter()
            .flat_map(|(group, games)| games.iter().map(|g| self.download_row(*group, &g.id)))
            .collect()
    }

    /// A download under way, whose files go with « Annuler »: held, not pressed.
    pub fn under_way(&self, id: &Id) -> bool {
        matches!(
            self.progress(id).map(|p| p.status),
            Some(Status::Downloading | Status::Paused)
        )
    }

    /// Keeps the downloads that left Steam's list since the last look, at the time they left:
    /// « Terminés » shows those installed by then (a cancelled one is not).
    pub(super) fn note_finished(&mut self, now: &Quick) {
        let gone: Vec<Id> = self
            .quick
            .downloads
            .iter()
            .filter(|(id, p)| {
                matches!(
                    p.status,
                    Status::Downloading | Status::Queued | Status::Paused
                ) && !now.downloads.iter().any(|(d, _)| d == id)
            })
            .map(|(id, _)| id.clone())
            .collect();
        if gone.is_empty() {
            return;
        }
        let at = self.clock.clone().unwrap_or_else(crate::view::clock);
        for id in gone {
            self.finished.retain(|(f, _)| *f != id);
            self.finished.push((id, at.clone()));
        }
    }

    /// The time `id` left the downloads, « 21:12 ».
    pub fn finished_at(&self, id: &Id) -> Option<&str> {
        self.finished
            .iter()
            .rev()
            .find(|(f, _)| f == id)
            .map(|(_, at)| at.as_str())
    }
}

impl App {
    /// « Annuler »: a game waiting in our queue leaves it; a download is removed by its launcher.
    pub(super) fn cancel_download(&mut self, id: Id) -> Task<Message> {
        self.queue.retain(|q| *q != id);
        if self.progress(&id).is_none() {
            return Task::none();
        }
        let said = super::uninstall_said(self.source(&id));
        let failure = super::Failure::Launcher(self.launcher_of(&id));
        self.change(
            id,
            t::CANCEL.get().to_owned(),
            None,
            failure,
            move |s, id| s.uninstall(id).map(|()| said),
        )
    }
}
