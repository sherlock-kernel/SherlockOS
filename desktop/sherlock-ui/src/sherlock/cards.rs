//! Sherlock's calls as cards (lot SH-05, `docs/design/sherlock-v2.md`): the calls of a request
//! that follow each other with the same tool make one card (« Je lis ~/a.txt et 2 autres »),
//! with its state, its duration and a chevron; opened, each call shows its sentence and the
//! start of what it gave back. A call that waits for the consent is an amber card that says
//! where the question is, without any control: the consent window stays the compositor's
//! (ADR 0031). The application, Inquiry and Evidence draw them; the launcher keeps its stream.

use super::steps::{Line, State, Steps};

/// The lines of output shown on an opened card, at most.
pub const MAX_OUTPUT_LINES: usize = 12;

/// The lines of a diff shown on an opened card, at most (lot SH-07).
pub const MAX_DIFF_LINES: usize = 60;

/// What a line of an output is, for its colour (lot SH-07): a diff's lines added, taken off,
/// and the « @@ » that place them; any other line plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Added,
    Gone,
    Place,
}

/// The kind of `line` of `output`, a diff when one of its lines starts with « @@ ».
pub fn kinds(output: &str) -> Vec<(&str, Kind)> {
    let diff = output.lines().any(|l| l.starts_with("@@"));
    output
        .lines()
        .map(|line| {
            let kind = match line.as_bytes().first() {
                _ if !diff => Kind::Plain,
                Some(b'+') => Kind::Added,
                Some(b'-') => Kind::Gone,
                Some(b'@') if line.starts_with("@@") => Kind::Place,
                _ => Kind::Plain,
            };
            (line, kind)
        })
        .collect()
}

/// A card: the calls it holds, by their places in `Steps::lines`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub lines: Vec<usize>,
}

impl Card {
    /// Its state at `now`: waiting or running when one of its calls is, else failed or refused
    /// when one was, else stopped, else done.
    pub fn state(&self, steps: &Steps, now: std::time::Duration) -> State {
        let states: Vec<State> = self
            .lines
            .iter()
            .map(|&i| steps.lines[i].shown(now))
            .collect();
        for wanted in [
            State::Waiting,
            State::Running,
            State::Refused,
            State::Failed,
            State::Stopped,
        ] {
            if states.contains(&wanted) {
                return wanted;
            }
        }
        State::Done
    }

    /// Its duration in seconds: from its first call's start to its last call's end, once
    /// every call ended.
    pub fn seconds(&self, steps: &Steps) -> Option<i64> {
        let lines: Vec<&Line> = self.lines.iter().map(|&i| &steps.lines[i]).collect();
        let start = lines.iter().filter_map(|l| l.started).min()?;
        let ends: Option<Vec<i64>> = lines.iter().map(|l| l.ended).collect();
        let end = ends?.into_iter().max()?;
        Some((end - start).max(0))
    }

    /// Its sentence: its first call's, « et 2 autres » after when it holds more.
    pub fn sentence(&self, steps: &Steps) -> String {
        let first = self
            .lines
            .first()
            .map(|&i| steps.lines[i].text.clone())
            .unwrap_or_default();
        match self.lines.len() {
            0 | 1 => first,
            n => crate::t!("sherlock-steps-and-more", sentence = first, count = n - 1),
        }
    }

    /// Whether opening it shows more than its sentence.
    pub fn opens(&self, steps: &Steps) -> bool {
        self.lines.len() > 1
            || self.lines.iter().any(|&i| {
                steps.lines[i]
                    .output
                    .as_deref()
                    .is_some_and(|o| !o.is_empty())
            })
    }
}

/// The cards of `steps`: its calls (the steps of the plan no call took are the plan's, not
/// cards), those that follow each other with the same tool together, except a call that
/// waits for the consent, which is always a card of its own.
pub fn cards(steps: &Steps) -> Vec<Card> {
    let mut cards: Vec<Card> = Vec::new();
    let mut last_tool: Option<&str> = None;
    for (place, line) in steps.lines.iter().enumerate() {
        if line.id.is_none() {
            continue;
        }
        let alone = line.state == State::Waiting;
        match cards.last_mut() {
            Some(card)
                if !alone
                    && last_tool == Some(line.tool.as_str())
                    && !line.tool.is_empty()
                    && card
                        .lines
                        .last()
                        .is_some_and(|&i| steps.lines[i].state != State::Waiting) =>
            {
                card.lines.push(place);
            }
            _ => cards.push(Card { lines: vec![place] }),
        }
        last_tool = Some(line.tool.as_str());
    }
    cards
}

/// A duration as a card says it: « moins d'1 s », « 3 s », « 2 min 5 s ».
pub fn duration(seconds: i64) -> String {
    match seconds {
        ..=0 => crate::t!("sherlock-steps-under-second"),
        1..=59 => crate::t!("sherlock-steps-seconds", count = seconds),
        _ => crate::t!(
            "sherlock-steps-minutes",
            minutes = seconds / 60,
            seconds = seconds % 60
        ),
    }
}

/// The start of an output, as an opened card shows it: `MAX_OUTPUT_LINES` lines at most, a
/// diff's `MAX_DIFF_LINES`.
pub fn excerpt(output: &str) -> (String, bool) {
    let lines: Vec<&str> = output.lines().collect();
    let max = match lines.iter().any(|l| l.starts_with("@@")) {
        true => MAX_DIFF_LINES,
        false => MAX_OUTPUT_LINES,
    };
    let cut = lines.len() > max;
    (lines[..lines.len().min(max)].join("\n"), cut)
}

#[cfg(feature = "iced")]
pub use view::view;

#[cfg(feature = "iced")]
mod view {
    use std::time::Duration;

    use iced::widget::{Column, Space, button, column, container, row, text};
    use iced::{Alignment, Background, Element, Length, Theme, border};

    use super::super::steps::{self, State, Steps};
    use super::Card;
    use crate::component as ui;
    use crate::icon::Icon;
    use crate::{color, metrics, theme, typography};

    /// The cards of `steps` at `now`; `opened` says whether the card at an index is open,
    /// `toggle` makes the message that opens or closes it.
    /// A diff's lines, each in the colour of its kind (lot SH-07).
    fn diff_lines<'a, M: 'a>(shown: &str) -> Element<'a, M> {
        let p = color::palette();
        let spans: Vec<iced::widget::text::Span<'a, ()>> = super::kinds(shown)
            .into_iter()
            .enumerate()
            .map(|(i, (line, kind))| {
                let colour = match kind {
                    super::Kind::Plain => p.text_code,
                    super::Kind::Added => p.accent_text,
                    super::Kind::Gone => p.salmon_text,
                    super::Kind::Place => p.text_tertiary,
                };
                let end = if i == 0 { "" } else { "\n" };
                iced::widget::span(format!("{end}{line}")).color(colour)
            })
            .collect();
        iced::widget::rich_text(spans)
            .font(typography::code())
            .size(typography::code_small_size())
            .wrapping(text::Wrapping::WordOrGlyph)
            .into()
    }

    pub fn view<'a, M: Clone + 'a>(
        steps: &'a Steps,
        now: Duration,
        opened: impl Fn(usize) -> bool,
        toggle: impl Fn(usize) -> M,
    ) -> Element<'a, M> {
        let mut cards = Column::new().spacing(super::super::steps::LINE_GAP * 6.0);
        for (index, card) in super::cards(steps).into_iter().enumerate() {
            let born = card.lines.iter().filter_map(|&i| steps.lines[i].born).min();
            let t = steps::arrived(born, now);
            let shown = self::card(steps, &card, now, opened(index), toggle(index));
            cards = cards.push(
                crate::animated::reveal(shown)
                    .opacity(t)
                    .offset(0.0, steps::APPEAR_OFFSET * (1.0 - t)),
            );
        }
        cards.width(Length::Fill).into()
    }

    fn mark<'a, M: 'a>(state: State) -> Element<'a, M> {
        let p = color::palette();
        match state {
            State::Running => ui::spinner(steps::MARK),
            State::Waiting => ui::icon(Icon::Lock, steps::MARK, p.amber_text).into(),
            State::Done => ui::icon(Icon::Check, steps::MARK, p.accent_text).into(),
            State::Failed | State::Refused => {
                ui::icon(Icon::Close, steps::MARK, p.salmon_text).into()
            }
            State::Stopped | State::Planned => {
                ui::icon(Icon::Close, steps::MARK, p.text_tertiary).into()
            }
        }
    }

    fn card<'a, M: Clone + 'a>(
        steps: &'a Steps,
        card: &Card,
        now: Duration,
        open: bool,
        toggle: M,
    ) -> Element<'a, M> {
        let p = color::palette();
        let state = card.state(steps, now);
        let mut head = row![
            container(mark(state)).center(steps::MARK_BOX),
            crate::ellipsis::ellipsis(card.sentence(steps))
                .size(steps::text_size())
                .color(match state {
                    State::Done | State::Stopped => p.text_secondary,
                    _ => p.text_primary,
                })
                .width(Length::Fill),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if let Some(word) = state.word() {
            let tint = match state {
                State::Waiting => p.amber_text,
                State::Failed | State::Refused => p.salmon_text,
                _ => p.text_tertiary,
            };
            head = head.push(
                text(word)
                    .size(steps::word_size())
                    .font(typography::ui_semibold())
                    .color(tint),
            );
        }
        if let Some(seconds) = card.seconds(steps) {
            head = head.push(
                text(super::duration(seconds))
                    .size(steps::word_size())
                    .color(p.text_tertiary),
            );
        }
        let opens = card.opens(steps) && state != State::Waiting;
        if opens {
            let chevron = match open {
                true => Icon::ChevronDown,
                false => Icon::Chevron,
            };
            head = head.push(ui::icon(chevron, steps::MARK, p.text_tertiary));
        }
        let head = container(head)
            .height(steps::LINE_HEIGHT)
            .align_y(Alignment::Center);
        let head: Element<'a, M> = match opens {
            true => button(head)
                .padding(0)
                .width(Length::Fill)
                .style(|_, _| button::Style::default())
                .on_press(toggle)
                .into(),
            false => head.into(),
        };
        let mut inside = column![head].width(Length::Fill);
        // Where the question is: the system's own window (lot A-35), never a button here.
        if state == State::Waiting {
            inside = inside.push(
                container(
                    text(steps::text::WAITING_LINE.get())
                        .size(steps::note_size())
                        .color(p.text_secondary)
                        .wrapping(text::Wrapping::WordOrGlyph),
                )
                .padding(iced::Padding {
                    left: steps::MARK_BOX + metrics::GAP_ICON,
                    bottom: steps::NOTE_PADDING,
                    ..iced::Padding::ZERO
                }),
            );
        }
        if open && opens {
            for &place in &card.lines {
                let line = &steps.lines[place];
                if card.lines.len() > 1 {
                    inside = inside.push(
                        row![
                            container(mark(line.shown(now))).center(steps::MARK_BOX),
                            crate::ellipsis::ellipsis(line.text.as_str())
                                .size(steps::note_size())
                                .color(p.text_secondary)
                                .width(Length::Fill),
                        ]
                        .spacing(metrics::GAP_ICON)
                        .align_y(Alignment::Center),
                    );
                }
                if let Some(output) = line.output.as_deref().filter(|o| !o.is_empty()) {
                    let (shown, cut) = super::excerpt(output);
                    // A diff's lines in their colours (lot SH-07): added in green, taken off
                    // in salmon, their places quiet; any other output as plain text.
                    let diff = super::kinds(&shown)
                        .iter()
                        .any(|(_, k)| *k != super::Kind::Plain);
                    let words: Element<'a, M> = match diff {
                        true => diff_lines(&shown),
                        false => text(shown)
                            .font(typography::code())
                            .size(typography::code_small_size())
                            .color(p.text_code)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .into(),
                    };
                    let mut block = column![words];
                    if cut {
                        block = block.push(
                            text("…")
                                .font(typography::code())
                                .size(typography::code_small_size())
                                .color(p.text_tertiary),
                        );
                    }
                    inside = inside.push(
                        container(
                            // The room of Sherlock's code blocks, so a diff does not touch
                            // its edges (lot SH-07).
                            container(block)
                                .padding([
                                    crate::sherlock_app::CODE_PADDING / 2.0,
                                    crate::sherlock_app::CODE_PADDING,
                                ])
                                .width(Length::Fill)
                                .style(theme::code_block),
                        )
                        .padding(iced::Padding {
                            left: steps::MARK_BOX + metrics::GAP_ICON,
                            top: 2.0,
                            bottom: steps::NOTE_PADDING,
                            right: 0.0,
                        }),
                    );
                }
            }
            inside = inside.push(Space::new().height(2.0));
        }
        container(inside)
            .padding([0.0, steps::LINE_PADDING])
            .width(Length::Fill)
            .style(move |theme| style(theme, state == State::Waiting))
            .into()
    }

    /// A card: the quiet block of the stream, amber while it waits for the consent.
    fn style(theme: &Theme, waiting: bool) -> container::Style {
        let p = theme::palette(theme);
        let (fill, edge) = match waiting {
            true => (p.card.mix(p.amber, steps::WAITING_TINT), p.amber),
            false => (p.neutral_soft, p.card_border),
        };
        container::Style {
            background: Some(Background::Color(fill.into())),
            border: border::width(metrics::BORDER_WIDTH)
                .color(edge)
                .rounded(steps::BLOCK_RADIUS),
            ..container::Style::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn calls_of_one_tool_are_one_card_and_a_wait_is_alone() {
        crate::i18n::set_thread_language(Some(crate::i18n::Language::French));
        let mut steps = Steps::default();
        let read = |id: &str, path: &str, at: i64| {
            json!({"event": "step", "id": id, "tool": "lire_fichier",
                "summary": format!("{{\"chemin\":\"{path}\"}}"), "state": "waiting", "at": at})
        };
        for (event, done) in [
            (read("a", "~/a.txt", 100), Some(101)),
            (read("b", "~/b.txt", 101), Some(102)),
            (read("c", "~/c.txt", 102), Some(103)),
        ] {
            steps.apply(&event, None);
            let id = event["id"].clone();
            steps.apply(
                &json!({"event": "state", "id": id, "state": "done", "at": done,
                    "output": "ligne 1\nligne 2"}),
                None,
            );
        }
        steps.apply(
            &json!({"event": "step", "id": "d", "tool": "redemarrer_conteneur",
                "summary": "{\"conteneur\":\"front-next\"}", "state": "waiting", "at": 104}),
            None,
        );
        let cards = cards(&steps);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].lines, [0, 1, 2]);
        assert_eq!(cards[0].sentence(&steps), "Je lis ~/a.txt et 2 autres");
        assert_eq!(cards[0].seconds(&steps), Some(3));
        assert!(cards[0].opens(&steps));
        let now = std::time::Duration::from_secs(10);
        assert_eq!(cards[0].state(&steps, now), State::Done);
        assert_eq!(cards[1].state(&steps, now), State::Waiting);
        assert_eq!(cards[1].seconds(&steps), None, "not ended");
        assert_eq!(duration(0), "moins d'1\u{a0}s");
        assert_eq!(duration(3), "3\u{a0}s");
        assert_eq!(duration(125), "2\u{a0}min 5\u{a0}s");
        crate::i18n::set_thread_language(None);
    }

    #[test]
    fn an_output_is_cut_to_its_first_lines() {
        let long: String = (0..30).map(|i| format!("{i}\n")).collect();
        let (shown, cut) = excerpt(&long);
        assert!(cut);
        assert_eq!(shown.lines().count(), MAX_OUTPUT_LINES);
        assert_eq!(excerpt("a\nb"), ("a\nb".to_owned(), false));
    }

    /// Lot SH-07: a diff keeps more lines, each told apart for its colour; an output that is
    /// not a diff keeps its « - » lines plain.
    #[test]
    fn a_diff_s_lines_are_told_apart() {
        let diff = format!(
            "Fichier écrit : \"a\"\n@@ -1,1 +1,1 @@\n-un\n+deux\n{}",
            " x\n".repeat(30)
        );
        let (shown, cut) = excerpt(&diff);
        assert!(!cut && shown.lines().count() == 34);
        let kinds: Vec<Kind> = kinds(&shown).into_iter().map(|(_, k)| k).take(5).collect();
        assert_eq!(
            kinds,
            [
                Kind::Plain,
                Kind::Place,
                Kind::Gone,
                Kind::Added,
                Kind::Plain
            ]
        );
        assert_eq!(kinds_of("- une liste\n+ rien"), [Kind::Plain, Kind::Plain]);
    }

    fn kinds_of(output: &str) -> Vec<Kind> {
        kinds(output).into_iter().map(|(_, k)| k).collect()
    }
}
