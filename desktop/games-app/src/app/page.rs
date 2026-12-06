//! A game's page (lot J-41): what it offers in each of its states, the facts of « Sur cet
//! ordinateur » read when it opens, and « Options » (X, F2 or its button).

use std::path::PathBuf;

use games::source::{Id, Launched, Status};
use iced::Task;

use super::{App, Message, Screen, Sheet, Tab, Target};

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
        let options = (!self.option_targets(id).is_empty()).then(|| Target::Options(id.clone()));
        let favorite = Target::Favorite(id.clone());
        let cancel = Target::CancelDownload(id.clone());
        let downloads = Target::Tab(Tab::Downloads);
        let mut main = Vec::new();
        match self.progress(id).map(|p| p.status) {
            None if self.queued(id) => main.extend([downloads, cancel]),
            // TODO(J-44): « Revenir au jeu », and « Quitter le jeu » held.
            None if self.quick.running.as_ref() == Some(id) => {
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
            Some(Status::Queued | Status::Installed) => main.extend([downloads, cancel]),
            Some(Status::Downloading | Status::Paused) => {
                if can.pause {
                    main.push(if self.paused {
                        Target::Continue
                    } else {
                        Target::Pause
                    });
                }
                main.push(cancel);
            }
        }
        let mut rows = vec![main];
        if game.installed && can.logs && self.failed_launch(id).is_some() {
            rows.push(vec![Target::Sherlock(id.clone())]);
        }
        rows
    }

    /// What « Options » offers for `id`, as the source can do it.
    /// TODO(J-42): the rows of the « Options » panel; « Déplacer » and « Réparer » leave.
    pub(super) fn option_targets(&self, id: &Id) -> Vec<Target> {
        let can = self.capabilities(id);
        let mut targets = Vec::new();
        if self.playable(id) {
            let offered = [
                (can.verify, Target::Verify(id.clone())),
                (
                    can.relocate && self.full.libraries.len() > 1,
                    Target::Sheet(Sheet::Move),
                ),
                (can.compat_tools, Target::Sheet(Sheet::Proton)),
                (can.repair_prefix, Target::Sheet(Sheet::Repair)),
                (can.logs, Target::Sherlock(id.clone())),
            ];
            targets.extend(offered.into_iter().filter(|(ok, _)| *ok).map(|(_, t)| t));
        }
        if self
            .source(id)
            .and_then(|s| s.open_in_launcher(id))
            .is_some()
        {
            targets.push(Target::OpenIn(id.clone()));
        }
        let damaged = self.progress(id).map(|p| p.status) == Some(Status::Damaged);
        if can.uninstall && (self.playable(id) || damaged) {
            targets.push(Target::Sheet(Sheet::Uninstall));
        }
        targets
    }

    /// « Options » of `id`, over its page: X anywhere a game has the focus, or the page's
    /// button. TODO(J-42): the « Options » panel; until then a sheet of the actions that left
    /// the page.
    pub(super) fn open_options(&mut self, id: Id) -> Task<Message> {
        let shown = if self.screen == Screen::Game(id.clone()) {
            Task::none()
        } else {
            self.show(Screen::Game(id.clone()))
        };
        if let Some(place) = self.place_of(&Target::Options(id)) {
            self.focus = place;
            self.open_sheet(Sheet::Options);
        }
        shown
    }
}
