//! Sherlock's sheet (lot J-51), after the board `JeuSherlock`: his face and his title, then
//! short lines stacked one after the other as he goes (his steps, each cause with its line of
//! journal, his verdict in his cream bubble, the fixes with what becomes of what they change),
//! a fix's own line while it runs and once it ended, the journal's end behind X, and the
//! sheet's hints at its foot.

use iced::widget::{Space, button, column, container, row, scrollable, stack, text};
use iced::{Alignment, Length};
use sherlock_ui::color::palette;
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::games_compat::{self as words, text as said};
use sherlock_ui::icon::Icon;
use sherlock_ui::typography;

use super::{Part, label, muted, pressing, title, when};
use crate::app::page::EARLY_END;
use crate::app::sherlock::{Case, JOURNAL, Phase};
use crate::app::{App, Message, Target};
use games::compat::{After, Diagnosis, Fix, Level, Verdict};

impl App {
    /// The sheet: its head, what the phase shows, its hints.
    pub(super) fn sherlock_sheet<'a>(&'a self, name: &str) -> Part<'a> {
        let Some(case) = &self.sherlock else {
            return Space::new().into();
        };
        let now = self.motion.now;
        let answering = case.found.is_some() && case.shown(now) > 0;
        let heading = if answering {
            sherlock_ui::t!("games-compat-read", game = name)
        } else {
            sherlock_ui::t!("games-compat-reading", game = name)
        };
        let body: Part<'a> = match (&case.found, answering) {
            _ if case.reading => self.journal(case),
            (Some(found), true) => self.sherlock_answer(case, found),
            _ => self.steps(case),
        };
        let parts = column![self.sherlock_head(case, heading), body, self.sheet_hints()]
            .spacing(look::SMALL_GAP);
        // Within the screen, its margin kept (issue #964): on a short screen the answer scrolls.
        let room = self.logical().height - 2.0 * look::TOP;
        container(parts)
            .id(crate::app::SHERLOCK_FRAME)
            .padding(look::SHEET_PADDING)
            .width(look::SHERLOCK_SHEET_WIDTH)
            .max_height(look::SHERLOCK_SHEET_HEIGHT.min(room))
            .style(look::sheet)
            .into()
    }

    /// His face, the title, and when the launch failed: « Dernier lancement : hier à 21:40,
    /// arrêté après 8 secondes. »
    fn sherlock_head<'a>(&self, case: &Case, heading: String) -> Part<'a> {
        let tile = sherlock_ui::app_icon::AppIcon::Sherlock.at(look::SHERLOCK_FACE, 2.0);
        let face = iced::widget::svg(iced::widget::svg::Handle::from_memory(tile.as_bytes()))
            .width(look::SHERLOCK_FACE)
            .height(look::SHERLOCK_FACE);
        let mut words = column![title(heading, look::section_title_size())].spacing(4);
        if let Some(line) = self.last_launch_line(case) {
            words = words.push(muted(line, look::body_size()));
        }
        row![face, words]
            .spacing(look::SMALL_GAP)
            .align_y(Alignment::Center)
            .into()
    }

    fn last_launch_line(&self, case: &Case) -> Option<String> {
        let launched = self.facts(&case.id)?.launched?;
        let (ran, _) = launched.ended.filter(|(ran, _)| *ran < EARLY_END)?;
        // The log's time is the machine's clock: back to seconds since 1970 for the day.
        let now = appearance_config::epoch_now();
        let offset = appearance_config::local(now).map_or(0, |tm| tm.tm_gmtoff);
        let day = when(u64::try_from(launched.at as i64 - offset).unwrap_or(0));
        let minutes = launched.at / 60;
        Some(sherlock_ui::t!(
            "games-compat-last-launch",
            when = lower_first(&day),
            time = format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60),
            seconds = ran
        ))
    }

    /// His steps, one after the other, the last one turning while he reads.
    fn steps<'a>(&self, case: &Case) -> Part<'a> {
        let steps = [t::STEP_LOG, t::STEP_TOOL, t::STEP_ANTICHEAT, t::STEP_PREFIX];
        let elapsed = self.motion.now.saturating_duration_since(case.since);
        let every = look::STEP_EVERY.as_millis().max(1);
        let shown = ((elapsed.as_millis() / every) as usize + 1).min(steps.len());
        let mut lines = column![].spacing(look::TIGHT);
        for (i, step) in steps.iter().enumerate().take(shown) {
            let mark = if i + 1 < shown {
                mark(Icon::Check, palette().accent)
            } else {
                sherlock_ui::component::spinner(look::QUICK_ICON)
            };
            lines = lines.push(line(mark, muted(step.get(), look::body_size()).into()));
        }
        lines.into()
    }

    /// His answer, one line more every `STEP_EVERY`: the causes, the verdict, then the fixes,
    /// or the line of the fix chosen.
    fn sherlock_answer<'a>(&'a self, case: &Case, found: &'a Diagnosis) -> Part<'a> {
        let mut left = case.shown(self.motion.now);
        let mut take = || {
            let shown = left > 0;
            left = left.saturating_sub(1);
            shown
        };
        let evidence = self.logical().height >= look::EVIDENCE_HEIGHT;
        let mut lines = column![].spacing(look::TIGHT + 2.0);
        for cause in &found.causes {
            if !take() {
                break;
            }
            let words = words::cause(cause.kind.key()).map_or("", |t| t.get());
            let said = label(words, look::body_size()).font(typography::ui_medium());
            lines = lines.push(line(mark(Icon::Warning, palette().amber), said.into()));
            if let (true, Some(evidence)) = (evidence, cause.evidence.first()) {
                lines = lines.push(
                    container(
                        sherlock_ui::component::ellipsis(evidence.as_str())
                            .font(typography::code())
                            .size(typography::code_size())
                            .width(Length::Fill),
                    )
                    .padding([look::TIGHT - 2.0, look::TIGHT + 2.0])
                    .width(Length::Fill)
                    .style(look::field),
                );
            }
        }
        if take() {
            lines = lines.push(self.verdict(found.verdict));
        }
        match &case.phase {
            Phase::Answer => {
                for (i, fix) in found.steps.iter().enumerate() {
                    if !take() {
                        break;
                    }
                    lines = lines.push(self.fix_row(i, fix));
                }
                if found.verdict != Verdict::Fixable {
                    lines = lines.push(self.sherlock_buttons());
                }
            }
            phase => {
                lines = lines.push(self.fix_line(found, phase));
                lines = lines.push(self.sherlock_buttons());
            }
        }
        scrollable(lines)
            .id(crate::app::SHERLOCK_SHEET)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .into()
    }

    /// His verdict in his cream bubble; an anti-cheat that refuses Linux in salmon.
    fn verdict<'a>(&self, verdict: Verdict) -> Part<'a> {
        let words = words::verdict(verdict.key()).map_or("", |t| t.get());
        if matches!(verdict, Verdict::Blocked { .. }) {
            let p = palette();
            return line(
                mark(Icon::Warning, p.salmon),
                label(words, look::body_size())
                    .color(p.salmon_text)
                    .font(typography::ui_medium())
                    .into(),
            );
        }
        container(label(words, look::sherlock_size()))
            .padding([look::TIGHT + 2.0, look::SMALL_GAP])
            .width(Length::Fill)
            .style(look::sherlock)
            .into()
    }

    /// A fix to choose: its words and what becomes of what it changes; the destructive one
    /// held, its frame filling.
    fn fix_row<'a>(&self, index: usize, fix: &Fix) -> Part<'a> {
        let target = Target::Fix(index);
        let focused = self.is_focused(&target);
        let words = words::fix(fix.key()).map_or("", |t| t.get());
        let after = muted(after_words(fix), look::meta_size()).wrapping(text::Wrapping::None);
        if fix.level() == Level::Destructive {
            return self.held_fix(focused, after);
        }
        pressing(
            self.shows_press(&target),
            button(
                row![label(words, look::body_size()).width(Length::Fill), after]
                    .spacing(look::SMALL_GAP)
                    .align_y(Alignment::Center),
            )
            .padding(look::CHOICE_PADDING)
            .width(Length::Fill)
            .on_press(Message::Activate(target)),
            look::row(focused),
        )
    }

    /// The destructive fix: held with the controller, the keyboard or the pointer.
    fn held_fix<'a>(&self, focused: bool, after: text::Text<'a>) -> Part<'a> {
        let held = self.held();
        let fill: Part<'a> = if held > 0.0 {
            let share = (held * 1000.0) as u16;
            row![
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::FillPortion(share.max(1)))
                    .style(look::hold_fill),
                Space::new()
                    .width(Length::FillPortion(1000 - share.min(999)))
                    .height(Length::Fill),
            ]
            .into()
        } else {
            Space::new().width(Length::Fill).height(Length::Fill).into()
        };
        let words = row![
            self.mark(look::Button::South),
            label(t::HOLD_PREFIX.get(), look::body_size())
                .font(typography::ui_semibold())
                .width(Length::Fill),
            after,
        ]
        .spacing(look::TIGHT + 2.0)
        .align_y(Alignment::Center);
        iced::widget::mouse_area(
            container(stack![
                fill,
                container(words)
                    .padding([0.0, look::CHOICE_PADDING])
                    .center_y(Length::Fill)
                    .width(Length::Fill)
            ])
            .width(Length::Fill)
            .height(look::PLAY_HEIGHT)
            .padding(look::RING)
            .clip(true)
            .style(look::held(focused)),
        )
        .on_press(Message::HoldStart)
        .on_release(Message::HoldEnd)
        .into()
    }

    /// The fix chosen, in one line: turning while it runs, then done, undone or failed, with
    /// the sentence that says what to do next.
    fn fix_line<'a>(&self, found: &Diagnosis, phase: &Phase) -> Part<'a> {
        let p = palette();
        let label_of = |i: &usize| {
            found
                .steps
                .get(*i)
                .and_then(|f| words::fix(f.key()))
                .map_or("", |t| t.get())
        };
        let (icon, words, state, sentence): (Part<'a>, &str, &str, Option<(&str, bool)>) =
            match phase {
                Phase::Running { fix, undo, .. } => (
                    sherlock_ui::component::spinner(look::QUICK_ICON),
                    label_of(fix),
                    if undo.is_some() {
                        said::UNDOING.get()
                    } else {
                        said::RUNNING.get()
                    },
                    None,
                ),
                Phase::Done { fix, .. } => (
                    mark(Icon::Check, p.accent),
                    label_of(fix),
                    "",
                    Some((said::DONE.get(), false)),
                ),
                Phase::Undone => (mark(Icon::Check, p.accent), said::UNDONE.get(), "", None),
                Phase::Failed { fix, undo } => {
                    let failed = match (undo, found.steps.get(*fix).is_some_and(Fix::partial)) {
                        (Some(_), _) => said::UNDO_FAILED,
                        (None, true) => said::FAILED_PARTLY,
                        (None, false) => said::FAILED,
                    };
                    (
                        mark(Icon::Warning, p.salmon),
                        label_of(fix),
                        "",
                        Some((failed.get(), true)),
                    )
                }
                Phase::Answer => return Space::new().into(),
            };
        let mut lines = column![line(
            icon,
            row![
                label(words, look::body_size())
                    .font(typography::ui_medium())
                    .width(Length::Fill),
                muted(state, look::meta_size()).wrapping(text::Wrapping::None),
            ]
            .spacing(look::SMALL_GAP)
            .align_y(Alignment::Center)
            .into()
        )]
        .spacing(look::TIGHT + 2.0);
        if let Some((sentence, error)) = sentence {
            let sentence = label(sentence, look::body_size());
            lines = lines.push(if error {
                sentence.color(p.salmon_text)
            } else {
                sentence
            });
        }
        lines.into()
    }

    /// The buttons of a phase side by side: « Jouer », « Annuler le correctif », « Voir le
    /// journal », « Réessayer », « Fermer ».
    fn sherlock_buttons<'a>(&self) -> Part<'a> {
        let mut buttons = row![].spacing(look::TIGHT + 2.0);
        for target in self.targets().into_iter().flatten() {
            let focused = self.is_focused(&target);
            let (words, main) = match &target {
                Target::Play(_) => (t::PLAY, true),
                Target::Undo => (said::UNDO, false),
                Target::Journal => (said::JOURNAL, false),
                Target::Fix(_) => (t::RETRY, true),
                _ => (t::HINT_CLOSE, false),
            };
            let style: super::Style = if main {
                Box::new(look::play(focused))
            } else {
                Box::new(look::action(focused))
            };
            buttons = buttons.push(pressing(
                self.shows_press(&target),
                button(label(words.get(), look::body_size()).font(typography::ui_semibold()))
                    .padding(look::ACTION_PADDING)
                    .on_press(Message::Activate(target)),
                style,
            ));
        }
        buttons.into()
    }

    /// X: the journal's last lines, in the code font, its end shown first.
    fn journal<'a>(&'a self, case: &'a Case) -> Part<'a> {
        let lines = case.journal.as_deref().unwrap_or_default();
        if lines.is_empty() {
            return muted(said::JOURNAL_EMPTY.get(), look::body_size()).into();
        }
        let column = lines.iter().fold(column![].spacing(2), |column, line| {
            column.push(
                text(line.as_str())
                    .font(typography::code())
                    .size(typography::code_size())
                    .line_height(iced::widget::text::LineHeight::Absolute(
                        typography::code_line_height().into(),
                    )),
            )
        });
        container(
            scrollable(container(column).padding([look::TIGHT, look::TIGHT + 2.0]))
                .id(JOURNAL)
                .anchor_bottom()
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .height(Length::Fill)
        .style(look::field)
        .into()
    }

    /// The sheet's hints at its foot: B and X clickable; A is the focused part's.
    fn sheet_hints<'a>(&self) -> Part<'a> {
        let hints = self.sherlock_hints();
        let mut bar = row![].spacing(look::HINT_GAP).align_y(Alignment::Center);
        for (i, hint) in hints.into_iter().enumerate() {
            let words = row![
                self.mark_of(hint.button, i == 0),
                muted(hint.words.get(), look::hint_size())
            ]
            .spacing(look::TIGHT)
            .align_y(Alignment::Center);
            let pressed = match hint.button {
                look::Button::East => Some(Target::Back),
                look::Button::West => Some(Target::Journal),
                _ => None,
            };
            bar = bar.push(match pressed {
                Some(target) => pressing(
                    self.shows_press(&target),
                    button(words).padding(0).on_press(Message::Activate(target)),
                    look::choice(false, false),
                ),
                None => Part::from(words),
            });
        }
        bar.into()
    }
}

/// « Annulable », « L'ancien est conservé », « Non annulable ».
fn after_words(fix: &Fix) -> &'static str {
    match fix.after() {
        After::Undoable => said::UNDOABLE.get(),
        After::KeptAside => said::KEPT_ASIDE.get(),
        After::Final => said::FINAL.get(),
    }
}

/// An icon of a line, in its colour.
fn mark<'a>(icon: Icon, color: sherlock_ui::color::Color) -> Part<'a> {
    sherlock_ui::component::icon(icon, look::QUICK_ICON, color).into()
}

/// One line of the sheet: its icon, then its words.
fn line<'a>(icon: Part<'a>, words: Part<'a>) -> Part<'a> {
    row![icon, words]
        .spacing(look::TIGHT + 2.0)
        .align_y(Alignment::Center)
        .into()
}

/// « Hier » as said inside a sentence: « hier ».
fn lower_first(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}
