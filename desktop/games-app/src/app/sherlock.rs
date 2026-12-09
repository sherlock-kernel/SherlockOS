//! Sherlock's sheet (lot J-51, issue #873), after the board `JeuSherlock`: the same from its
//! three ways in (the launch screen after a failure, the game's page after a failed start,
//! « Demander à Sherlock » in « Options »). His steps come one line after the other while
//! `games::compat` reads the machine off the interface thread; then his answer, one line at a
//! time: each cause, his verdict, the fixes, each saying whether it can be undone.
//!
//! How a fix is agreed to (rule 9): nothing is changed before the user chooses one fix, with A
//! on its row once every line is shown, or by holding A for the destructive one. Its row then
//! says it runs and B does nothing until it ends; done, « Jouer », « Annuler le correctif » when
//! it can be undone (`compat::Undo`, read before the fix), and « Fermer ». X shows the end of
//! the game's journal, as the launcher's source bounds it.

use std::time::Instant;

use games::compat::{self, Diagnosis, Fix, Level, Undo, Verdict};
use games::source::{self, Id};
use iced::Task;
use sherlock_ui::games::{self as look, text as t};

use super::{App, Message, Sheet, Target};
use crate::focus::{Direction, Focus};
use crate::input::Hint;
use crate::notice::{self, Failure};
use crate::pad::Press;

/// The lines of the game's journal shown by « Voir le journal », the last ones, and how many
/// characters of each.
pub const JOURNAL_LINES: usize = 200;
const JOURNAL_WIDTH: usize = 400;
/// The journal's scrollable, which up, down and the triggers move.
pub const JOURNAL: &str = "games-sherlock-journal";

/// Sherlock asked about a game, until his sheet closes.
#[derive(Debug, Clone)]
pub struct Case {
    pub id: Id,
    /// When he was asked: his steps come one after the other from then.
    pub since: Instant,
    /// What he found, once read.
    pub found: Option<Diagnosis>,
    /// The end of the game's journal, read with the diagnosis.
    pub journal: Option<Vec<String>>,
    pub phase: Phase,
    /// X: the journal shown instead of his answer.
    pub reading: bool,
}

/// Where his answer is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// He reads, then answers: the causes, the verdict, the fixes to choose.
    Answer,
    /// A fix made, or undone, since then: B does nothing until it ends.
    Running {
        fix: usize,
        undo: Option<Undo>,
        since: Instant,
    },
    /// The fix made, and what undoes it.
    Done {
        fix: usize,
        undo: Option<Undo>,
    },
    Undone,
    /// The fix failed, or its undo (`undo` kept to try again).
    Failed {
        fix: usize,
        undo: Option<Undo>,
    },
}

impl Case {
    /// The lines of his answer: one per cause, his verdict, one per fix.
    pub fn lines(&self) -> usize {
        self.found
            .as_ref()
            .map_or(0, |found| found.causes.len() + 1 + found.steps.len())
    }

    /// When his answer starts to show: once found, and never before his steps are all shown.
    fn answer_at(&self) -> Instant {
        self.since + look::STEPS_SHOWN
    }

    /// How many lines of his answer show at `now`: one more each `STEP_EVERY`.
    pub fn shown(&self, now: Instant) -> usize {
        if self.found.is_none() || now < self.answer_at() {
            return 0;
        }
        let every = look::STEP_EVERY.as_millis().max(1);
        let lines = now.saturating_duration_since(self.answer_at()).as_millis() / every + 1;
        (lines as usize).min(self.lines())
    }

    /// Every line of his answer shows: only then can a fix be chosen.
    pub fn settled(&self, now: Instant) -> bool {
        self.found.is_some() && self.shown(now) >= self.lines()
    }

    /// The sheet moves: his steps, his answer coming, a fix's spinner.
    pub fn moving(&self, now: Instant) -> bool {
        !self.settled(now) || matches!(self.phase, Phase::Running { .. })
    }

    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running { .. })
    }

    /// Whether there are lines of the journal to show.
    pub fn has_journal(&self) -> bool {
        self.journal.as_ref().is_some_and(|lines| !lines.is_empty())
    }

    pub fn fix(&self, index: usize) -> Option<&Fix> {
        self.found.as_ref()?.steps.get(index)
    }
}

/// The end of the journal as shown: its last lines, each cut to a readable width.
pub fn journal_end(log: &[String]) -> Vec<String> {
    log[log.len().saturating_sub(JOURNAL_LINES)..]
        .iter()
        .map(|line| line.chars().take(JOURNAL_WIDTH).collect())
        .collect()
}

impl App {
    /// Asks Sherlock why `id` fails: its page, the sheet, the diagnosis and the journal's end
    /// read off the interface thread. Nothing is changed before a fix is chosen.
    pub(super) fn ask_sherlock(&mut self, id: Id) -> Task<Message> {
        let shown = if self.screen == super::Screen::Game(id.clone()) {
            Task::none()
        } else {
            self.show(super::Screen::Game(id.clone()))
        };
        self.sherlock = Some(Case {
            id: id.clone(),
            since: Instant::now(),
            found: None,
            journal: None,
            phase: Phase::Answer,
            reading: false,
        });
        self.motion.now = Instant::now();
        self.open_sheet(Sheet::Sherlock);
        let Some(places) = self.places.clone() else {
            return shown;
        };
        let sources = self.sources.clone();
        let diagnose = Task::perform(
            async move {
                let facts = match source::source_of(&sources, &id) {
                    Some(source) => compat::facts(source, &id, &places),
                    None => compat::Facts::default(),
                };
                let journal = facts.log.as_deref().map(journal_end);
                (id, Box::new(compat::judge(&facts)), journal)
            },
            |(id, found, journal)| Message::Diagnosed(id, found, journal),
        );
        Task::batch([shown, diagnose])
    }

    /// What Sherlock found about `id`, if he is still asked about it.
    pub(super) fn diagnosed(&mut self, id: Id, found: Diagnosis, journal: Option<Vec<String>>) {
        if let Some(case) = &mut self.sherlock
            && case.id == id
        {
            case.found = Some(found);
            case.journal = journal;
            if self.sheet == Some(Sheet::Sherlock) {
                self.focus = Focus::default();
            }
        }
    }

    /// The sheet's buttons by rows, from its phase: none while he reads or a fix runs.
    pub(super) fn sherlock_targets(&self) -> Vec<Vec<Target>> {
        let Some(case) = &self.sherlock else {
            return Vec::new();
        };
        let (Some(found), true) = (&case.found, case.settled(self.motion.now)) else {
            return Vec::new();
        };
        if case.reading {
            return Vec::new();
        }
        let play = Target::Play(case.id.clone());
        let journal = case.has_journal().then_some(Target::Journal);
        match &case.phase {
            Phase::Answer => match found.verdict {
                Verdict::Fixable => (0..found.steps.len())
                    .map(|i| vec![Target::Fix(i)])
                    .collect(),
                Verdict::NoJournal => vec![vec![play, Target::Back]],
                Verdict::Unknown | Verdict::NoFix => {
                    vec![journal.into_iter().chain([Target::Back]).collect()]
                }
                Verdict::Outside | Verdict::Blocked { .. } => vec![vec![Target::Back]],
            },
            Phase::Running { .. } => Vec::new(),
            Phase::Done { undo, .. } => {
                let undo = undo.as_ref().map(|_| Target::Undo);
                vec![
                    [play]
                        .into_iter()
                        .chain(undo)
                        .chain([Target::Back])
                        .collect(),
                ]
            }
            Phase::Undone => vec![vec![play, Target::Back]],
            Phase::Failed { fix, undo } => {
                let again = match undo {
                    Some(_) => Target::Undo,
                    None => Target::Fix(*fix),
                };
                vec![vec![again, Target::Back]]
            }
        }
    }

    /// The hints of the sheet, drawn in it: none while a fix runs, B only while he reads.
    pub(crate) fn sherlock_hints(&self) -> Vec<Hint> {
        use look::Button::{East, South, West};
        let Some(case) = &self.sherlock else {
            return Vec::new();
        };
        if case.running() {
            return Vec::new();
        }
        if case.reading {
            return vec![Hint {
                button: East,
                words: t::HINT_BACK,
            }];
        }
        let mut hints = Vec::new();
        let answering = case.phase == Phase::Answer;
        if let Some(target) = self.focused() {
            let words = match target {
                Target::Fix(_) if self.holding_needed() => t::HINT_HOLD,
                Target::Fix(_) if answering => sherlock_ui::games_compat::text::APPLY,
                _ => t::HINT_SELECT,
            };
            hints.push(Hint {
                button: South,
                words,
            });
        }
        hints.push(Hint {
            button: East,
            words: t::HINT_CLOSE,
        });
        if answering && case.has_journal() && case.settled(self.motion.now) {
            hints.push(Hint {
                button: West,
                words: sherlock_ui::games_compat::text::JOURNAL,
            });
        }
        hints
    }

    /// Whether the focused part is the destructive fix, held to be made.
    pub(super) fn sherlock_holding(&self) -> bool {
        let Some(case) = &self.sherlock else {
            return false;
        };
        let Some(Target::Fix(i)) = self.focused() else {
            return false;
        };
        case.phase == Phase::Answer && case.fix(i).is_some_and(|f| f.level() == Level::Destructive)
    }

    /// The controller and the keys on the sheet: B closes it, or leaves the journal, and does
    /// nothing while a fix runs; X shows the journal; up, down and the triggers scroll it.
    pub(super) fn sherlock_press(&mut self, press: Press) -> Task<Message> {
        let Some(case) = &mut self.sherlock else {
            return Task::none();
        };
        if case.running() {
            return Task::none();
        }
        if case.reading {
            // The journal is anchored at its end: a positive offset goes up, to older lines.
            let by = match press {
                Press::Move(Direction::Up) => look::JOURNAL_SCROLL,
                Press::Move(Direction::Down) => -look::JOURNAL_SCROLL,
                Press::PageUp => look::JOURNAL_SCROLL * 3.0,
                Press::PageDown => -look::JOURNAL_SCROLL * 3.0,
                Press::Back | Press::Erase | Press::Options => {
                    case.reading = false;
                    self.focus = Focus::default().clamp(&self.rows());
                    self.motion.focus_moved();
                    return Task::none();
                }
                _ => return Task::none(),
            };
            return iced::widget::operation::scroll_by(
                JOURNAL,
                iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: by },
            );
        }
        match press {
            Press::Back | Press::Erase => self.close_sherlock(),
            Press::Options => self.sherlock_chosen(Target::Journal),
            Press::Move(direction) => {
                let moved = self.focus.moved(&self.rows(), direction);
                if moved != self.focus {
                    self.focus = moved;
                    self.motion.focus_moved();
                }
                // On a short screen the answer scrolls to keep the row focused in sight (#964).
                self.scroll_sherlock()
            }
            Press::Select if self.holding_needed() => {
                if self.hold.is_none() {
                    self.hold = Some(Instant::now());
                    self.motion.now = Instant::now();
                }
                Task::none()
            }
            Press::Select => match self.focused() {
                Some(target) => self.sherlock_chosen(target),
                None => Task::none(),
            },
            _ => Task::none(),
        }
    }

    /// A part of the sheet chosen, by the controller, the keys or the pointer.
    pub(super) fn sherlock_chosen(&mut self, target: Target) -> Task<Message> {
        let Some(case) = &mut self.sherlock else {
            return Task::none();
        };
        if case.running() {
            return Task::none();
        }
        match target {
            Target::Journal => {
                if case.phase == Phase::Answer && case.has_journal() {
                    case.reading = true;
                    self.motion.focus_moved();
                }
                Task::none()
            }
            Target::Fix(index) => {
                let destructive = case
                    .fix(index)
                    .is_some_and(|f| f.level() == Level::Destructive);
                match (&case.phase, destructive) {
                    // Tried again: the destructive one is held again, from its row.
                    (Phase::Failed { .. }, true) => {
                        case.phase = Phase::Answer;
                        self.focus = Focus::at(index, 0).clamp(&self.rows());
                        Task::none()
                    }
                    // Never made by a press: only once held (`confirm`).
                    (Phase::Answer, true) => Task::none(),
                    _ => self.make_fix(index),
                }
            }
            Target::Undo => self.undo_fix(),
            Target::Play(id) => {
                let _ = self.close_sherlock();
                self.play(id)
            }
            Target::Back => self.close_sherlock(),
            _ => Task::none(),
        }
    }

    /// The sheet closed, on the part that opened it: never while a fix runs.
    fn close_sherlock(&mut self) -> Task<Message> {
        if self.sherlock.as_ref().is_some_and(Case::running) {
            return Task::none();
        }
        self.sherlock = None;
        self.close_sheet();
        self.motion.focus_moved();
        Task::none()
    }

    /// Makes the fix chosen, its row turned into its progress: what undoes it is read first.
    pub(super) fn make_fix(&mut self, index: usize) -> Task<Message> {
        let (Some(case), Some(places)) = (&mut self.sherlock, self.places.clone()) else {
            return Task::none();
        };
        let (Some(fix), true) = (case.fix(index).cloned(), case.settled(self.motion.now)) else {
            return Task::none();
        };
        let id = case.id.clone();
        case.phase = Phase::Running {
            fix: index,
            undo: None,
            since: Instant::now(),
        };
        self.focus = Focus::default();
        let failure = Failure::Fix(self.name_of(&id));
        let sources = self.sources.clone();
        tracing::info!(
            game = id.as_str(),
            fix = fix.id(),
            "fix chosen in Sherlock's sheet"
        );
        Task::perform(
            async move {
                let made = match source::source_of(&sources, &id) {
                    Some(source) => compat::make(source, &id, &fix, &places)
                        .map_err(|error| notice::failed(failure, &error)),
                    None => Err(notice::failed(failure, &format!("no source for {id}"))),
                };
                (id, made)
            },
            |(id, made)| Message::Fixed(id, made),
        )
    }

    /// « Annuler le correctif »: what the fix changed put back as it was read before.
    fn undo_fix(&mut self) -> Task<Message> {
        let (Some(case), Some(places)) = (&mut self.sherlock, self.places.clone()) else {
            return Task::none();
        };
        let (Phase::Done {
            fix,
            undo: Some(undo),
        }
        | Phase::Failed {
            fix,
            undo: Some(undo),
        }) = case.phase.clone()
        else {
            return Task::none();
        };
        let id = case.id.clone();
        case.phase = Phase::Running {
            fix,
            undo: Some(undo.clone()),
            since: Instant::now(),
        };
        self.focus = Focus::default();
        let failure = Failure::Fix(self.name_of(&id));
        let sources = self.sources.clone();
        Task::perform(
            async move {
                let undone = match source::source_of(&sources, &id) {
                    Some(source) => compat::undo(source, &id, &undo, &places)
                        .map_err(|error| notice::failed(failure, &error)),
                    None => Err(notice::failed(failure, &format!("no source for {id}"))),
                };
                (id, undone.map(|()| None))
            },
            |(id, undone)| Message::Fixed(id, undone),
        )
    }

    /// A fix, or its undo, ended: the sheet says so, the library read again.
    pub(super) fn fixed(&mut self, id: Id, result: Result<Option<Undo>, Failure>) -> Task<Message> {
        let Some(case) = &mut self.sherlock else {
            return Task::none();
        };
        let Phase::Running { fix, undo, .. } = case.phase.clone() else {
            return Task::none();
        };
        if case.id != id {
            return Task::none();
        }
        case.phase = match (result, undo) {
            (Ok(_), Some(_)) => Phase::Undone,
            (Ok(undo), None) => Phase::Done { fix, undo },
            (Err(_), undo) => Phase::Failed { fix, undo },
        };
        self.focus = Focus::default();
        self.motion.focus_moved();
        let facts = self.read_facts(id);
        Task::batch([self.load(), facts])
    }
}
