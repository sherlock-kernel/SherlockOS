//! A game's page (lot J-41): what it offers in each of its states, the facts of « Sur cet
//! ordinateur » read when it opens, and « Options » (X, F2 or its button).

use std::path::PathBuf;

use games::source::{Id, Launched, Status};
use iced::Task;

use super::{App, Message, Tab, Target};

/// A start that ended sooner than this failed (the design's launch screen, 6.7): seconds.
pub const EARLY_END: u64 = 15;

/// The facts of « Sur cet ordinateur » that are read off the interface's thread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The library the game is installed in.
    pub library: Option<PathBuf>,
    /// Its last start, as its launcher logged it.
    pub launched: Option<Launched>,
}

impl App {
    /// Reads the facts of `id`'s page: they come back as `Message::Facts`.
    pub(super) fn read_facts(&self, id: Id) -> Task<Message> {
        let sources = self.sources.clone();
        Task::perform(
            async move {
                let facts = games::source::source_of(&sources, &id)
                    .map(|s| Facts {
                        library: s.library_of(&id),
                        launched: s.last_launch(&id),
                    })
                    .unwrap_or_default();
                (id, Box::new(facts))
            },
            |(id, facts)| Message::Facts(id, facts),
        )
    }

    /// The facts of `id`, once read for its page.
    pub fn facts(&self, id: &Id) -> Option<&Facts> {
        self.facts
            .as_ref()
            .filter(|(of, _)| of == id)
            .map(|(_, f)| f)
    }

    /// How many seconds the last start of `id` lasted, when it ended too soon: it failed.
    pub fn failed_launch(&self, id: &Id) -> Option<u64> {
        let (ran, _) = self.facts(id)?.launched?.ended?;
        (ran < EARLY_END).then_some(ran)
    }

    /// The parts of a page, by rows: the main action and the others of its state, then
    /// « Demander à Sherlock » under « Sur cet ordinateur » after a failed start. The back
    /// button is not in the focus path: B is what it does.
    pub fn game_targets(&self, id: &Id) -> Vec<Vec<Target>> {
        let Some(game) = self.game(id) else {
            return vec![Vec::new()];
        };
        let can = self.capabilities(id);
        // « Options »: the panel of lot J-42, which always holds the favourite.
        let options = Some(Target::Options(id.clone()));
        let favorite = Target::Favorite(id.clone());
        let cancel = Target::CancelDownload(id.clone());
        let downloads = Target::Tab(Tab::Downloads);
        let mut main = Vec::new();
        match self.progress(id).map(|p| p.status) {
            None if self.queued(id) => main.extend([downloads, cancel]),
            // « Revenir au jeu » (issue #916); « Quitter le jeu » held is J-44's.
            None if self.quick.running.as_ref() == Some(id) => {
                main.push(Target::Play(id.clone()));
                main.extend(options);
                main.push(favorite);
            }
            None => {
                if game.installed && can.launch {
                    main.push(Target::Play(id.clone()));
                } else if !game.installed && can.install {
                    main.push(Target::Install(id.clone()));
                }
                main.extend(options);
                main.push(favorite);
            }
            Some(Status::Damaged) => {
                if can.verify {
                    main.push(Target::Verify(id.clone()));
                }
                main.extend(options);
            }
            Some(Status::Validating | Status::Uninstalling) => {}
            // Its install failed (lot G-08b): « Réessayer », and « Options » to remove it.
            Some(Status::Failed(_)) => {
                main.push(Target::Reinstall(id.clone()));
                main.extend(options);
            }
            Some(Status::Queued | Status::Installed) => main.extend([downloads, cancel]),
            // Paused or resumed only as Steam's own (lot J-45): « Reprendre » on a download
            // Steam paused, or left without its manifest (issue #913); no « Mettre en pause », Steam has no address for it.
            Some(Status::Paused) if self.can_resume_in(id) => {
                main.extend([Target::ResumeIn(id.clone()), cancel]);
            }
            Some(Status::Downloading | Status::Paused) => main.push(cancel),
        }
        let mut rows = vec![main];
        if game.installed && can.logs && self.failed_launch(id).is_some() {
            rows.push(vec![Target::Sherlock(id.clone())]);
        }
        rows
    }
}
