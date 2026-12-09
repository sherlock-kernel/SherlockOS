//! The toast (lot J-40, design section 5): at the bottom in the middle, above the hints, a
//! result that needs no answer. It never takes the focus.

use iced::widget::{Space, container};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::games as look;

use super::label;
use crate::app::{App, Message};

type Part<'a> = Element<'a, Message>;

impl App {
    /// The toast shown now, `above` the bottom of the window.
    pub(super) fn toast_part(&self, above: f32) -> Option<Part<'_>> {
        let words = self.notice.as_deref()?;
        let toast = container(label(words, look::BODY_SIZE).align_x(Alignment::Center))
            .padding(look::TOAST_PADDING)
            .max_width(look::TOAST_WIDTH)
            .style(look::toast);
        Some(
            container(toast)
                .align_bottom(Length::Fill)
                .center_x(Length::Fill)
                .padding(Padding {
                    bottom: above,
                    ..Padding::ZERO
                })
                .into(),
        )
    }

    /// The surface of a toast over a game: the strip at the bottom of the screen, see-through,
    /// the toast in it.
    pub fn toast_view(&self) -> Part<'_> {
        self.toast_part(look::TOP)
            .unwrap_or_else(|| Space::new().into())
    }
}
