//! The launch screen (lot J-44, boards `JeuLancement` and `JeuLancementEchec`): over the game's
//! picture, blurred, its title and one state line, read from the launcher; what the checks
//! before the launch found, with « Jouer quand même »; the two failures, with « Réessayer » and
//! « Demander à Sherlock ». The hints at the bottom, in the middle.

use std::time::Instant;

use games::source::Starting;
use iced::widget::{Space, button, column, container, row, stack};
use iced::{Alignment, Length, Padding};
use sherlock_ui::component::{icon, spinner};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::icon::Icon;
use sherlock_ui::typography;

use super::{Part, Style, label, muted, pressing, title};
use crate::app::launch::{Launch, Phase, SLOW};
use crate::app::{App, Message, START_SECONDS, Target, Warning};

impl App {
    pub(super) fn launch_view<'a>(&'a self, launch: &'a Launch) -> Part<'a> {
        let name = self.game(&launch.id).map_or("", |g| g.name.as_str());
        let launcher = self.source(&launch.id).map_or("Steam", |s| s.name());
        let colors = sherlock_ui::color::palette();
        let mut parts = column![]
            .spacing(look::SMALL_GAP)
            .align_x(Alignment::Center)
            .max_width(look::SHEET_WIDTH);
        match &launch.phase {
            Phase::Checks(warnings) => {
                parts = parts.push(title(name, look::hero_title_size()));
                for warning in warnings {
                    let words = match warning {
                        Warning::Space(free) => {
                            sherlock_ui::t!("games-ready-space", free = look::bytes(*free))
                        }
                        Warning::Driver => t::READY_DRIVER.get().to_owned(),
                        Warning::Damaged => t::READY_DAMAGED.get().to_owned(),
                    };
                    parts = parts.push(
                        row![
                            icon(Icon::Warning, look::QUICK_ICON, colors.amber_text),
                            label(words, look::body_size()).color(colors.amber_text)
                        ]
                        .spacing(look::TIGHT + 2.0)
                        .align_y(Alignment::Center),
                    );
                }
            }
            Phase::Starting | Phase::Running(_) => {
                parts = parts.push(title(name, look::hero_title_size()));
                let step = match launch.phase {
                    Phase::Starting => launch.step,
                    _ => None,
                };
                let waited = Instant::now().saturating_duration_since(launch.since);
                let (line, more): (String, Option<String>) = match step {
                    Some(Starting::Question) => {
                        parts = parts.push(
                            row![
                                icon(Icon::Warning, look::QUICK_ICON, colors.amber_text),
                                label(
                                    sherlock_ui::t!("games-launch-question", launcher = launcher),
                                    look::body_size()
                                )
                                .font(typography::ui_semibold())
                                .color(colors.amber_text)
                            ]
                            .spacing(look::TIGHT + 2.0)
                            .align_y(Alignment::Center),
                        );
                        parts = parts.push(muted(
                            sherlock_ui::t!("games-launch-question-line", launcher = launcher),
                            look::body_size(),
                        ));
                        return self.launch_frame(parts);
                    }
                    Some(Starting::Shaders(done)) => (
                        match done {
                            Some(percent) => sherlock_ui::t!(
                                "games-launch-shaders-done",
                                launcher = launcher,
                                percent = sherlock_ui::strings::percent(percent)
                            ),
                            None => sherlock_ui::t!("games-launch-shaders", launcher = launcher),
                        },
                        Some(sherlock_ui::t!(
                            "games-launch-shaders-line",
                            launcher = launcher
                        )),
                    ),
                    Some(Starting::Cloud) => (
                        sherlock_ui::t!("games-launch-cloud", launcher = launcher),
                        None,
                    ),
                    Some(Starting::Launcher) => (
                        sherlock_ui::t!("games-launch-launcher", launcher = launcher),
                        None,
                    ),
                    None if waited > SLOW => (t::LAUNCH_SLOW.get().to_owned(), None),
                    None => (t::LAUNCH_STARTING.get().to_owned(), None),
                };
                parts = parts.push(
                    row![spinner(look::QUICK_ICON), label(line, look::body_size())]
                        .spacing(look::TIGHT + 2.0)
                        .align_y(Alignment::Center),
                );
                if let Some(more) = more {
                    parts = parts.push(muted(more, look::body_size()).align_x(Alignment::Center));
                }
                return self.launch_frame(parts);
            }
            Phase::NotStarted | Phase::Ended(_) => {
                let (heading, line) = match launch.phase {
                    Phase::Ended(seconds) => (
                        sherlock_ui::t!("games-launch-failed", game = name),
                        sherlock_ui::t!("games-launch-ended", seconds = seconds),
                    ),
                    _ => (
                        sherlock_ui::t!("games-launch-not-started", game = name),
                        sherlock_ui::t!(
                            "games-launch-not-started-line",
                            launcher = launcher,
                            seconds = START_SECONDS
                        ),
                    ),
                };
                parts = parts
                    .push(icon(Icon::Warning, look::EMPTY_ICON, colors.salmon_text))
                    .push(title(heading, typography::title_size()).align_x(Alignment::Center))
                    .push(muted(line, look::body_size()).align_x(Alignment::Center));
            }
        }
        let mut buttons = row![].spacing(look::SMALL_GAP);
        for (i, target) in launch.targets().into_iter().flatten().enumerate() {
            buttons = buttons.push(self.launch_button(target, i == 0));
        }
        parts = parts.push(Space::new().height(look::TIGHT)).push(buttons);
        self.launch_frame(parts)
    }

    /// A button of the launch screen, the first one the main one.
    fn launch_button<'a>(&self, target: Target, main: bool) -> Part<'a> {
        let words = match &target {
            Target::PlayAnyway(_) => t::PLAY_ANYWAY,
            Target::Verify(_) => t::VERIFY,
            Target::Play(_) => t::RETRY,
            Target::Sherlock(_) => t::ASK_SHERLOCK,
            _ => t::BACK,
        };
        let focused = self.is_focused(&target);
        let style: Style = if main {
            Box::new(look::play(focused))
        } else {
            Box::new(look::action(focused))
        };
        pressing(
            self.shows_press(&target),
            button(label(words.get(), look::play_size()).font(typography::ui_semibold()))
                .height(look::PLAY_HEIGHT)
                .padding(look::PLAY_PADDING)
                .on_press(Message::Activate(target)),
            style,
        )
    }

    /// The screen around `parts`: the game's picture blurred, the hints at the bottom.
    fn launch_frame<'a>(&'a self, parts: iced::widget::Column<'a, Message>) -> Part<'a> {
        let hints = self.hint_bar(self.hints().into_iter().map(|h| (h.button, h.words.get())));
        let body = column![
            container(parts).center(Length::Fill),
            container(hints)
                .center_x(Length::Fill)
                .height(look::FOOTER_HEIGHT),
        ]
        .padding(Padding {
            top: look::TOP,
            bottom: look::TOP,
            left: self.margin(),
            right: self.margin(),
        });
        stack![
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(look::screen),
            self.backdrop(),
            body,
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}
