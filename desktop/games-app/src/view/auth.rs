//! The password polkit asks for in the game mode (lot J-60): a page over the screen, what is
//! asked and for whom, the field and the on-screen keyboard.

use iced::widget::{column, container};
use iced::{Length, Padding};
use sherlock_ui::games as look;
use sherlock_ui::games_settings::text as t;
use sherlock_ui::icon::Icon;

use super::{Part, muted, title};
use crate::app::App;
use crate::app::polkit::Auth;

impl App {
    /// The page, over the screen.
    pub(super) fn auth_layer<'a>(&'a self, auth: &'a Auth) -> Part<'a> {
        let mut sheet = column![
            title(t::AUTH_TITLE.get(), look::section_title_size()),
            muted(auth.asked.message.clone(), look::body_size()),
            muted(
                sherlock_ui::t!("games-settings-auth-user", user = auth.asked.user.as_str()),
                look::meta_size() + 1.0
            ),
        ]
        .spacing(look::TIGHT + 2.0)
        .width(look::KEYBOARD_WIDTH);
        let state = if auth.checking {
            Some(t::AUTH_CHECKING)
        } else if auth.asked.again {
            Some(t::AUTH_AGAIN)
        } else {
            None
        };
        if let Some(state) = state {
            sheet = sheet.push(muted(state.get(), look::meta_size() + 1.0).color(
                if auth.asked.again {
                    sherlock_ui::color::palette().amber_text
                } else {
                    sherlock_ui::color::palette().text_secondary
                },
            ));
        }
        let hints = self.hint_bar(self.auth_hints().into_iter().map(|(b, w)| (b, w.get())));
        let body = column![
            sheet,
            self.keys(&auth.keyboard, Some(Icon::Lock)),
            container(hints).padding(Padding {
                top: look::TIGHT,
                ..Padding::ZERO
            }),
        ]
        .spacing(look::SMALL_GAP);
        // A page of its own, as the settings' password: what is under it would cross its words.
        iced::widget::opaque(iced::widget::stack![
            container(
                iced::widget::Space::new()
                    .width(Length::Fill)
                    .height(Length::Fill)
            )
            .style(look::screen),
            self.backdrop(),
            container(body).center(Length::Fill),
        ])
    }

    /// Type, send, cancel.
    pub(crate) fn auth_hints(&self) -> Vec<(look::Button, sherlock_ui::i18n::Tr)> {
        use look::Button::*;
        use sherlock_ui::games::text as g;
        if self.input.now.marks() {
            vec![
                (South, g::HINT_SELECT),
                (Start, g::HINT_DONE),
                (East, t::AUTH_CANCEL),
            ]
        } else {
            vec![(South, g::HINT_DONE), (East, t::AUTH_CANCEL)]
        }
    }
}
