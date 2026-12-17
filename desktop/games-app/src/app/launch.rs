//! The launch screen (lot J-44, issue #866): « Jouer » always opens it, over the screen it was
//! pressed on. The checks before the launch say there what they found (the sheet « Avant de
//! jouer » is gone); then the game is asked for, through the launcher's own client, and the
//! screen says what the launcher does until the game's processes are there. It leaves once
//! the game ran `EARLY_END`, or ends in one of the two failures: nothing after
//! `START_TIMEOUT`, or a game that closed at once. B cancels, and a game cancelled that starts
//! all the same is ended.

use std::time::{Duration, Instant};

use games::source::{self, Id, Starting, Status};
use iced::Task;
use sherlock_ui::games::{self as look, text as t};

use super::{App, Message, Picture, START_TIMEOUT, Target, Warning, spawn, steam_shown};
use crate::focus::Focus;
use crate::notice::{self, Failure};
use crate::pad::Press;
use crate::quick;

/// After this long without the game, the line says that the launch takes longer than usual.
pub const SLOW: Duration = Duration::from_secs(30);
/// A game that ends this soon after its processes started failed to launch.
pub const EARLY_END: Duration = Duration::from_secs(15);
/// After its processes started, when the card a game renders on is read: again while none is
/// found, as a game may show a launcher or a video before it draws (lot J-43).
const CARD_READS: [Duration; 3] = [
    Duration::from_secs(15),
    Duration::from_secs(30),
    Duration::from_secs(60),
];

/// A launch, from « Jouer » until the game ran `EARLY_END` or failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub id: Id,
    pub phase: Phase,
    /// When the game was asked for.
    pub since: Instant,
    /// When the launcher last said it was busy with it: the wait for the game starts again.
    pub heard: Instant,
    /// What the launcher does now, as read last.
    pub step: Option<Starting>,
    /// A question was read last time: one is shown once read twice in a row.
    pub asked: bool,
    /// The focus where « Jouer » was pressed: B and « Retour » give it back.
    pub from: Focus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// The checks before the launch found something: « Jouer quand même » or « Retour ».
    Checks(Vec<Warning>),
    /// Asked for, its processes not there yet.
    Starting,
    /// Its processes run since then.
    Running(Instant),
    /// Nothing after `START_TIMEOUT`.
    NotStarted,
    /// It closed this many seconds after its start.
    Ended(u64),
}

impl Launch {
    /// Whether the screen asks a choice: the checks and the two failures.
    pub fn choosing(&self) -> bool {
        matches!(
            self.phase,
            Phase::Checks(_) | Phase::NotStarted | Phase::Ended(_)
        )
    }

    /// Its buttons, the main one first.
    pub fn targets(&self) -> Vec<Vec<Target>> {
        let id = &self.id;
        match &self.phase {
            Phase::Checks(warnings) => {
                let mut row = vec![Target::PlayAnyway(id.clone())];
                if warnings.contains(&Warning::Damaged) {
                    row.push(Target::Verify(id.clone()));
                }
                row.push(Target::Back);
                vec![row]
            }
            Phase::NotStarted => vec![vec![
                Target::Play(id.clone()),
                Target::Sherlock(id.clone()),
                Target::Back,
            ]],
            Phase::Ended(_) => vec![vec![
                Target::Sherlock(id.clone()),
                Target::Play(id.clone()),
                Target::Back,
            ]],
            Phase::Starting | Phase::Running(_) => Vec::new(),
        }
    }
}

impl App {
    /// « Jouer »: the launch screen, with what the checks found, or the game asked for at once.
    pub(super) fn play(&mut self, id: Id) -> Task<Message> {
        // The game runs already: its window comes back in front (issue #916).
        if self.quick.running.as_ref() == Some(&id) {
            self.launch = None;
            self.back_to_game();
            return Task::none();
        }
        let warnings = self.ready(&id);
        let now = Instant::now();
        let from = match &self.launch {
            Some(launch) => launch.from,
            None => self.focus,
        };
        let checked = warnings.is_empty();
        self.launch = Some(Launch {
            id: id.clone(),
            phase: Phase::Checks(warnings),
            since: now,
            heard: now,
            step: None,
            asked: false,
            from,
        });
        self.cancelled = None;
        self.focus = Focus::default();
        self.motion.now = now;
        self.motion.screen_changed();
        self.motion.show_backdrop(Some(id.as_str().to_owned()));
        let picture = self.picture(&id, Picture::Backdrop);
        let launch = if checked {
            self.launch(id)
        } else {
            Task::none()
        };
        Task::batch([picture, launch])
    }

    /// What could go wrong if `id` started now: little room left where it saves, a dedicated
    /// card without its driver, files to verify.
    pub fn ready(&self, id: &Id) -> Vec<Warning> {
        let mut found = Vec::new();
        let library = self.source(id).and_then(|s| s.library_of(id));
        if let Some(space) = library
            .and_then(|l| self.full.libraries.iter().find(|x| x.path == l))
            .and_then(|l| l.space)
            && space.free < look::READY_SPACE
        {
            found.push(Warning::Space(space.free));
        }
        if self.cards.1.is_some() && !self.dedicated {
            found.push(Warning::Driver);
        }
        if self
            .progress(id)
            .is_some_and(|p| p.status == Status::Damaged)
        {
            found.push(Warning::Damaged);
        }
        found
    }

    /// Asks the game's launcher for it: through its own client when it has one (Steam's, with
    /// the dedicated card's variables and the game's journal), its program otherwise.
    pub(super) fn launch(&mut self, id: Id) -> Task<Message> {
        // A direct « Jouer »: Steam's windows hidden again.
        steam_shown(false);
        self.counter.apply(Some(&id));
        let Some(source) = self.source(&id) else {
            self.launch = None;
            return Task::none();
        };
        let launch = source.launch(&id);
        let failure = Failure::Launcher(source.name().to_owned());
        // The card chosen for the game, or in « Menu », given to it alone (issue #874), and
        // MangoHud when it is wanted for it (lot Q-321).
        let card = self.game_variables(&id);
        self.mangohud_in = card
            .iter()
            .any(|(name, _)| name == quick::MANGOHUD)
            .then(|| id.clone());
        let now = Instant::now();
        if let Some(shown) = &mut self.launch {
            shown.phase = Phase::Starting;
            shown.since = now;
            shown.heard = now;
            shown.step = None;
        }
        self.focus = Focus::default();
        let documents = self.documents.clone();
        let sources = self.sources.clone();
        Task::perform(
            async move {
                let Some(source) = source::source_of(&sources, &id) else {
                    return Err(notice::failed(failure, &format!("no source for {id}")));
                };
                // The prefix's Documents are the user's before the game reads them.
                if let Err(error) = source.before_launch(&id, &documents) {
                    tracing::warn!(%error, game = id.as_str(), "not ready before the launch");
                }
                let started = match source.start_game(&id, &card) {
                    Some(started) => started.map_err(|error| error.to_string()),
                    None => launch
                        .map_err(|error| error.to_string())
                        .and_then(|launch| spawn(&launch)),
                };
                started.map_err(|error| notice::failed(failure, &error))
            },
            |result: Result<(), Failure>| match result {
                Ok(()) => Message::Tick(Instant::now()),
                Err(reason) => Message::Done(Err(reason)),
            },
        )
    }

    /// The variables `id` is started with, given to it alone: in its launch options for Steam's
    /// games, on its process for a game added by hand. MangoHud's when its « Compteur de
    /// performances » is on or a frame limit is chosen, and only then (lot Q-321): given to
    /// Steam's client, its Vulkan layer hooked the swapchain of every game, the counter off.
    /// Then the card's, `CARD_MARK` last (lot J-43).
    pub(crate) fn game_variables(&self, id: &Id) -> Vec<(String, String)> {
        let card = self.gpu.given(id, self.saved.card);
        let mangohud = match &self.quick_places {
            Some(places) if self.mangohud_wanted(id) => quick::limiter_variables(places),
            _ => Vec::new(),
        };
        crate::offload::with_mangohud(mangohud, card)
    }

    /// Whether `id` starts with MangoHud: it can (`counter_offered`), and its counter is on or
    /// a frame limit is chosen in « Accès rapide ».
    pub(crate) fn mangohud_wanted(&self, id: &Id) -> bool {
        self.counter_offered(id)
            && (self.counter.on(id)
                || self
                    .counter
                    .mangohud
                    .as_deref()
                    .is_some_and(|file| quick::read_fps(file) > 0))
    }

    /// `id` runs, started without MangoHud: its counter shows at its next launch only.
    pub(crate) fn mangohud_later(&self, id: &Id) -> bool {
        self.quick.running.as_ref() == Some(id) && self.mangohud_in.as_ref() != Some(id)
    }

    /// Every second: the wait runs out, or the game ran long enough for the screen to leave.
    pub(super) fn launch_tick(&mut self, now: Instant) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        match launch.phase {
            Phase::Starting if now.saturating_duration_since(launch.heard) > START_TIMEOUT => {
                tracing::warn!(game = launch.id.as_str(), "the game did not start");
                launch.phase = Phase::NotStarted;
                self.focus = Focus::default();
                self.motion.screen_changed();
            }
            Phase::Running(at) if now.saturating_duration_since(at) > EARLY_END => {
                self.launch = None;
                self.focus = self.focus.clamp(&self.rows());
            }
            _ => {}
        }
    }

    /// What was read every second: the launcher's step, the game's processes there or gone.
    /// A game cancelled that starts all the same is ended.
    pub(super) fn launch_read(
        &mut self,
        before: Option<&Id>,
        running: Option<&Id>,
        step: Option<Starting>,
        now: Instant,
    ) -> Task<Message> {
        if let Some((id, at)) = &self.cancelled {
            if now.saturating_duration_since(*at) > START_TIMEOUT {
                self.cancelled = None;
            } else if running == Some(id) {
                tracing::info!(
                    game = id.as_str(),
                    "a launch cancelled started all the same"
                );
                let id = id.clone();
                self.cancelled = None;
                let failure = Failure::Quit(self.name_of(&id));
                return self.change(id, t::QUITTING.get().to_owned(), None, failure, |s, id| {
                    s.stop(id).map(|()| t::DONE)
                });
            }
        }
        let Some(launch) = &mut self.launch else {
            return Task::none();
        };
        match launch.phase {
            Phase::Starting if running == Some(&launch.id) => {
                launch.phase = Phase::Running(now);
                // Steam's last step read is over: a question caught in its log between asking
                // and its answer (on the laptop, `CreatingProcess`) never stays on the screen.
                launch.step = None;
                let id = launch.id.clone();
                return self.read_card(id);
            }
            Phase::Starting => {
                // A question or the shaders take the time the user or the launcher needs.
                if step.is_some() {
                    launch.heard = now;
                }
                // Steam asks itself and answers at once for some steps (`ShowInterstitials`,
                // `CreatingProcess` on the laptop): a question read once, a second ago or less,
                // is not said yet.
                let question = step == Some(Starting::Question);
                if !question || launch.asked {
                    launch.step = step;
                }
                launch.asked = question;
            }
            Phase::Running(at) if running.is_none() && before == Some(&launch.id) => {
                let seconds = now.saturating_duration_since(at).as_secs().max(1);
                tracing::warn!(game = launch.id.as_str(), seconds, "the game ended at once");
                launch.phase = Phase::Ended(seconds);
                self.focus = Focus::default();
                self.motion.screen_changed();
            }
            _ => {}
        }
        Task::none()
    }

    /// Reads the card the game `id` renders on from its processes, `CARD_READS` after they
    /// started, on a thread of its own: it comes back as `Message::CardSeen`. Nothing to read
    /// with one card.
    fn read_card(&self, id: Id) -> Task<Message> {
        if !self.gpu.choice() {
            return Task::none();
        }
        let sources = self.sources.clone();
        let (sender, receiver) = iced::futures::channel::oneshot::channel();
        let game = id.clone();
        let read = move || {
            for wait in CARD_READS {
                std::thread::sleep(wait);
                let pids = source::source_of(&sources, &id)?.processes(&id);
                if pids.is_empty() {
                    return None;
                }
                let proc = std::path::Path::new("/proc");
                let drm = std::path::Path::new("/sys/class/drm");
                let seen = crate::offload::used(proc, drm, &pids, crate::offload::nvidia_smi);
                tracing::info!(game = id.as_str(), ?seen, "the card the game renders on");
                if seen.is_some() {
                    return seen;
                }
            }
            None
        };
        let spawned = std::thread::Builder::new()
            .name("games-card".into())
            .spawn(move || sender.send(read()));
        if let Err(error) = spawned {
            tracing::warn!(%error, "the card the game renders on is not read");
            return Task::none();
        }
        Task::perform(async move { receiver.await.ok().flatten() }, move |seen| {
            Message::CardSeen(game.clone(), seen)
        })
    }

    /// The controller and the keys on the launch screen: the cross and A on its buttons, B
    /// cancels or goes back.
    pub(super) fn launch_press(&mut self, press: Press) -> Task<Message> {
        match press {
            Press::Move(direction) => {
                let moved = self.focus.moved(&self.rows(), direction);
                if moved != self.focus {
                    self.focus = moved;
                    self.motion.focus_moved();
                }
                Task::none()
            }
            Press::Select => match self.focused() {
                Some(target) => self.launch_chosen(target),
                None => Task::none(),
            },
            Press::Back | Press::Erase => self.leave_launch(),
            _ => Task::none(),
        }
    }

    /// A button of the launch screen.
    pub(super) fn launch_chosen(&mut self, target: Target) -> Task<Message> {
        match target {
            Target::PlayAnyway(id) => self.launch(id),
            Target::Play(id) => self.play(id),
            Target::Back => self.leave_launch(),
            Target::Verify(_) | Target::Sherlock(_) => {
                let left = self.leave_launch();
                Task::batch([left, self.activate(target)])
            }
            _ => Task::none(),
        }
    }

    /// B or « Retour »: back where « Jouer » was pressed. A launch under way is cancelled; a game
    /// already running is ended.
    pub(super) fn leave_launch(&mut self) -> Task<Message> {
        let Some(launch) = self.launch.take() else {
            return Task::none();
        };
        self.focus = launch.from.clamp(&self.rows());
        self.motion.screen_changed();
        let shown = self.focus_changed();
        match launch.phase {
            Phase::Starting => {
                tracing::info!(game = launch.id.as_str(), "launch cancelled");
                self.cancelled = Some((launch.id, Instant::now()));
                shown
            }
            Phase::Running(_) if self.quick.running.as_ref() == Some(&launch.id) => {
                Task::batch([shown, self.stop_game()])
            }
            _ => shown,
        }
    }
}
