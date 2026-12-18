//! « Contacts »: the iPhone's contacts, read through PBAP and held by the service in memory,
//! searched by name or number, each with « Appeler » and « Message ».

use iced::widget::{Column, column, container, row, text};
use iced::{Alignment, Element, Length};
use phone::bus::Part;
use sherlock_ui::component as ui;
use sherlock_ui::phone::app as t;
use sherlock_ui::{color, metrics, typography};

use super::{Which, avatar, head, note};
use crate::app::{App, Message};
use crate::look;
use crate::service::{Kind, Snapshot};

/// The id of the search field.
pub const SEARCH: &str = "phone-contacts-search";

impl App {
    pub(super) fn contacts<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        if s.contacts_count == 0
            && let Some(state) = self.part_state(s.contacts, Which::Contacts)
        {
            return state;
        }
        let count = match s.kind {
            Kind::Iphone => sherlock_ui::t!("phone-app-contacts-count", count = s.contacts_count),
            Kind::Android => {
                sherlock_ui::t!("phone-app-android-contacts-count", count = s.contacts_count)
            }
        };
        let read_from = match s.kind {
            Kind::Iphone => t::CONTACTS_NOTE.get(),
            Kind::Android => t::ANDROID_CONTACTS_NOTE.get(),
        };
        let search = ui::search_field(
            t::SEARCH.get(),
            &self.contacts_query,
            Some(Message::ContactsQuery),
            SEARCH,
            280.0,
        );
        let head = head(t::CONTACTS.get(), Some(count), Some(search));
        let mut list = Column::new().spacing(metrics::GAP_TIGHT);
        let can_call = s.connected && s.calls == Part::On;
        let can_write = s.connected && s.messages == Part::On;
        match &self.contacts {
            None => list = list.push(ui::busy_line(t::READING.get())),
            Some(found) if found.is_empty() => {
                list = list.push(ui::description(t::NO_CONTACT.get()));
            }
            Some(found) => {
                for (name, number) in found {
                    list = list.push(contact_row(name, number, can_call, can_write));
                }
            }
        }
        let (vertical, horizontal) = look::PAGE_PADDING;
        container(
            column![
                head,
                note(read_from),
                sherlock_ui::scroll::scroll(list).height(Length::Fill)
            ]
            .spacing(look::PAGE_GAP)
            .max_width(760.0),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .padding([vertical, horizontal])
        .into()
    }
}

fn contact_row<'a>(
    name: &'a str,
    number: &'a str,
    can_call: bool,
    can_write: bool,
) -> Element<'a, Message> {
    let p = color::palette();
    let texts = column![
        ui::ellipsis(name)
            .font(typography::ui_medium())
            .width(Length::Fill),
        text(number)
            .size(typography::small_size())
            .color(p.text_secondary),
    ];
    let line = row![
        avatar(name, look::AVATAR),
        texts.width(Length::Fill),
        ui::secondary_button(
            t::MESSAGE.get(),
            can_write.then(|| Message::MessageTo(name.to_owned(), number.to_owned()))
        ),
        ui::secondary_button(
            t::CALL.get(),
            can_call.then(|| Message::Call(number.to_owned()))
        ),
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center);
    container(line)
        .width(Length::Fill)
        .height(look::ROW_HEIGHT)
        .padding([0.0, metrics::LIST_ROW_PADDING])
        .align_y(Alignment::Center)
        .into()
}
