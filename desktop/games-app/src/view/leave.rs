//! « Revenir au bureau ? » (lot J-48), after section 6.8 of the game mode's design: the sheet
//! over the interface, or over « Accès rapide » in its own surface. What would be lost, one
//! sentence each, « Rester » focused, then « Revenir au bureau », held when a game runs.

use iced::widget::{Space, button, column, container, mouse_area, opaque, stack};
use iced::{Element, Length};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::typography;

use super::{label, muted, pressing, title};
use crate::app::leave::{Answer, Leave};
use crate::app::{App, Message};

type Part<'a> = Element<'a, Message>;

impl App {
    /// The sheet, centred over the dimmed screen; a click on the dimmed part stays.
    pub(super) fn leave_layer<'a>(&'a self, leave: &Leave) -> Part<'a> {
        let rings = self.input.now.rings();
        let mut parts = column![title(t::LEAVE_TITLE.get(), look::section_title_size())]
            .spacing(look::TIGHT + 4.0);
        for line in leave.lines() {
            parts = parts.push(muted(line, look::body_size()));
        }
        let choice = |words: &'static str, answer: Answer| {
            let focused = rings && leave.focus == answer;
            let style: super::Style = if answer == Answer::Stay {
                Box::new(look::play(focused))
            } else {
                Box::new(look::action(focused))
            };
            pressing(
                focused && self.just_selected(),
                button(label(words, look::body_size()).font(typography::ui_semibold()))
                    .padding(look::CHOICE_PADDING)
                    .width(Length::Fill)
                    .on_press(Message::Leave(answer)),
                style,
            )
        };
        parts = parts.push(choice(t::LEAVE_STAY.get(), Answer::Stay));
        parts = parts.push(if leave.held() {
            self.held_confirm(None, rings && leave.focus == Answer::Go, t::HOLD_DESKTOP)
        } else {
            choice(t::BACK_TO_DESKTOP.get(), Answer::Go)
        });
        let veil = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(look::scrim),
        )
        .on_press(Message::Leave(Answer::Stay));
        let sheet = container(parts)
            .padding(look::SHEET_PADDING)
            .width(look::SHEET_WIDTH)
            .style(look::sheet);
        stack![veil, container(opaque(sheet)).center(Length::Fill)].into()
    }
}
