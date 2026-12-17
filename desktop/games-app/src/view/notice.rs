//! The banner (lot J-40, design sections 5 and 6.13): under the header, across the page, its
//! icon in its tone, its sentence, its action.

use iced::widget::{button, container, row};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::games as look;
use sherlock_ui::games_notice as notice;
use sherlock_ui::icon::Icon;
use sherlock_ui::typography;

use super::{label, pressing};
use crate::app::{App, Message};
use crate::notice::Tone;

type Part<'a> = Element<'a, Message>;

impl App {
    /// The banner shown now, if any: its icon in its tone, its sentence, its action's button.
    pub(super) fn banner_part(&self) -> Option<Part<'_>> {
        let banner = self.banner()?;
        let palette = sherlock_ui::color::palette();
        let ink = match banner.tone {
            Tone::Warning => palette.amber_text,
            Tone::Error => palette.salmon_text,
        };
        let focused = self.banner_focus && self.input.now.rings();
        let action = pressing(
            self.shows_press(&banner.action),
            button(
                container(label(banner.label, look::meta_size()).font(typography::ui_semibold()))
                    .center_y(Length::Fill),
            )
            .height(notice::BANNER_ACTION_HEIGHT)
            .padding(notice::BANNER_ACTION_PADDING)
            .on_press(Message::Activate(banner.action)),
            notice::banner_action(focused),
        );
        let [top, right, bottom, left] = notice::BANNER_PADDING;
        Some(
            container(
                row![
                    sherlock_ui::component::icon(Icon::Warning, notice::BANNER_ICON, ink),
                    label(banner.words, look::body_size()).width(Length::Fill),
                    action,
                ]
                .spacing(notice::BANNER_GAP)
                .align_y(Alignment::Center),
            )
            .padding(Padding {
                top,
                right,
                bottom,
                left,
            })
            .center_y(Length::Shrink)
            .width(Length::Fill)
            .style(notice::banner)
            .into(),
        )
    }
}
