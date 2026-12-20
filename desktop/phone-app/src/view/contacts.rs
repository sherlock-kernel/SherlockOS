//! « Contacts », as the iPhone's Contacts and Phone Link's: on the left the whole list at once,
//! by name under its section letter, with the index of the letters beside it and the search
//! above it that filters it as it is typed; on the right the contact chosen (the first shown
//! by default), its numbers with « Appeler » and « Message », its e-mail addresses. The
//! iPhone's contacts are read through PBAP, the Android phone's through KDE Connect; both are
//! held by their service in memory only.

use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::{Column, Space, button, column, container, operation, row, text};
use iced::{Alignment, Element, Length, Padding, Task};
use phone::bus::Part;
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::phone::app as t;
use sherlock_ui::{color, metrics, typography};

use super::{Which, avatar, centered, head, note};
use crate::app::{App, Message};
use crate::look;
use crate::service::{Kind, Person, Snapshot};

/// The id of the search field, and of the list's scroll area.
pub const SEARCH: &str = "phone-contacts-search";
pub const LIST: &str = "phone-contacts-list";

/// The index's letters, « # » last for the names that start with none.
pub const LETTERS: [char; 27] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S',
    'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '#',
];

/// A name's section letter: its first letter, without its accent, in capitals; « # » when it
/// starts with none of A to Z (a number, an emoji, another alphabet).
pub fn letter(name: &str) -> char {
    app_search::search::fold(name)
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .filter(char::is_ascii_uppercase)
        .unwrap_or('#')
}

/// The list scrolled back to its top: the search changed.
pub fn scroll_top() -> Task<Message> {
    operation::scroll_to(
        LIST,
        AbsoluteOffset {
            x: None,
            y: Some(0.0),
        },
    )
}

/// The list scrolled to the section of `shown[at]`, its letter at the top: each section's
/// letter and each row have a fixed height.
pub fn scroll_to(shown: &[(usize, &Person)], at: usize) -> Task<Message> {
    let mut headers = 0;
    let mut last = None;
    for (_, p) in &shown[..at] {
        let l = Some(letter(&p.name));
        if l != last {
            headers += 1;
            last = l;
        }
    }
    let y = headers as f32 * look::LETTER_HEIGHT + at as f32 * look::CONTACT_ROW;
    operation::scroll_to(
        LIST,
        AbsoluteOffset {
            x: None,
            y: Some(y),
        },
    )
}

impl App {
    pub(super) fn contacts<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        if s.contacts_count == 0
            && let Some(state) = self.part_state(s.contacts, Which::Contacts)
        {
            return state;
        }
        let rule = container(Space::new())
            .width(metrics::BORDER_WIDTH)
            .height(Length::Fill)
            .style(look::divider);
        row![self.contact_list(s), rule, self.contact_card(s)]
            .height(Length::Fill)
            .into()
    }

    /// The head with the count, the search, the list and its index.
    fn contact_list<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        let count = match s.kind {
            Kind::Iphone => sherlock_ui::t!("phone-app-contacts-count", count = s.contacts_count),
            Kind::Android => {
                sherlock_ui::t!("phone-app-android-contacts-count", count = s.contacts_count)
            }
        };
        let width = look::CONTACT_LIST_WIDTH - look::PAGE_PADDING.1;
        let search = ui::search_field(
            t::SEARCH.get(),
            &self.contacts_query,
            Some(Message::ContactsQuery),
            SEARCH,
            width,
        );
        let shown = self.shown_contacts();
        let chosen = self.contact_shown().map(|(at, _)| at);
        let body: Element<'a, Message> = match &self.contacts {
            None => container(ui::busy_line(t::READING.get()))
                .padding([metrics::GAP_ICON, metrics::GAP_TIGHT])
                .into(),
            Some(all) if all.is_empty() => container(ui::description(t::CONTACTS_NONE.get()))
                .padding([metrics::GAP_ICON, metrics::GAP_TIGHT])
                .into(),
            Some(_) if shown.is_empty() => container(ui::description(t::NO_CONTACT.get()))
                .padding([metrics::GAP_ICON, metrics::GAP_TIGHT])
                .into(),
            Some(_) => {
                let mut list = Column::new();
                let mut last = None;
                for (at, p) in &shown {
                    let l = letter(&p.name);
                    if last != Some(l) {
                        list = list.push(section(l));
                        last = Some(l);
                    }
                    list = list.push(contact_row(*at, p, chosen == Some(*at)));
                }
                let present: Vec<char> = shown.iter().map(|(_, p)| letter(&p.name)).collect();
                row![
                    sherlock_ui::scroll::scroll(list)
                        .id(LIST)
                        .width(Length::Fill)
                        .height(Length::Fill),
                    index(&present),
                ]
                .height(Length::Fill)
                .into()
            }
        };
        let (vertical, horizontal) = look::PAGE_PADDING;
        let all = column![head(t::CONTACTS.get(), Some(count), None), search, body]
            .spacing(metrics::GAP_INLINE)
            .height(Length::Fill);
        container(all)
            .width(look::CONTACT_LIST_WIDTH)
            .height(Length::Fill)
            .padding(Padding {
                top: vertical,
                right: horizontal / 4.0,
                bottom: vertical,
                left: horizontal / 2.0,
            })
            .into()
    }

    /// The contact shown: its avatar and name, « Appeler » and « Message » for its first
    /// number, then each number and each address; where the contacts come from under them.
    fn contact_card<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        let read_from = match s.kind {
            Kind::Iphone => t::CONTACTS_NOTE.get(),
            Kind::Android => t::ANDROID_CONTACTS_NOTE.get(),
        };
        let Some((_, person)) = self.contact_shown() else {
            let p = color::palette();
            let all = column![
                ui::icon(Icon::Person, look::EMPTY_GLYPH, p.text_tertiary),
                ui::description(read_from).align_x(Alignment::Center),
            ]
            .spacing(metrics::GAP_ICON)
            .align_x(Alignment::Center)
            .max_width(look::EMPTY_WIDTH);
            return centered(all);
        };
        let can_call = s.connected && s.calls == Part::On;
        let can_write = s.connected && s.messages == Part::On;
        let first = person.numbers.first();
        let call = first.filter(|_| can_call).map(|n| Message::Call(n.clone()));
        let write = first
            .filter(|_| can_write)
            .map(|n| Message::MessageTo(person.name.clone(), n.clone()));
        let mut actions = row![
            ui::primary_button(t::CALL.get(), call),
            ui::secondary_button(t::MESSAGE.get(), write),
        ]
        .spacing(metrics::GAP_ICON);
        if let Some(email) = person.emails.first() {
            actions = actions.push(ui::secondary_button(
                t::WRITE_EMAIL.get(),
                Some(Message::Email(email.clone())),
            ));
        }
        let top = column![
            avatar(&person.name, look::AVATAR_LARGE),
            text(person.name.as_str())
                .font(typography::ui_semibold())
                .size(typography::title_size())
                .align_x(Alignment::Center),
            actions,
        ]
        .spacing(metrics::GAP_ICON)
        .align_x(Alignment::Center)
        .width(Length::Fill);
        let mut fields = Column::new().spacing(metrics::GAP_TIGHT);
        for number in &person.numbers {
            let trailing = row![
                ui::icon_button(
                    Icon::Message,
                    t::MESSAGE.get(),
                    can_write.then(|| Message::MessageTo(person.name.clone(), number.clone())),
                ),
                ui::icon_button(
                    Icon::Phone,
                    t::CALL.get(),
                    can_call.then(|| Message::Call(number.clone())),
                ),
            ]
            .spacing(metrics::GAP_TIGHT);
            fields = fields.push(field(t::PHONE_LABEL.get(), number, trailing.into()));
        }
        for email in &person.emails {
            let trailing = ui::icon_button(
                Icon::Compose,
                t::WRITE_EMAIL.get(),
                Some(Message::Email(email.clone())),
            );
            fields = fields.push(field(t::EMAIL_LABEL.get(), email, trailing.into()));
        }
        let page = column![top, ui::card(fields).width(Length::Fill), note(read_from)]
            .spacing(look::PAGE_GAP)
            .max_width(look::CONTACT_CARD_WIDTH);
        let (vertical, horizontal) = look::PAGE_PADDING;
        container(sherlock_ui::scroll::scroll(
            container(page)
                .center_x(Length::Fill)
                .padding([vertical * 2.0, horizontal]),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

/// A section's letter over its contacts.
fn section<'a>(letter: char) -> Element<'a, Message> {
    container(ui::section_label(&letter.to_string()))
        .height(look::LETTER_HEIGHT)
        .padding([0.0, metrics::LIST_ROW_PADDING / 1.5])
        .align_y(Alignment::End)
        .into()
}

/// A contact of the list: its avatar, its name and its first number; the one shown veiled.
fn contact_row<'a>(at: usize, person: &'a Person, chosen: bool) -> Element<'a, Message> {
    let p = color::palette();
    let mut texts = column![
        ui::ellipsis(person.name.as_str())
            .font(typography::ui_medium())
            .width(Length::Fill)
    ];
    if let Some(number) = person.numbers.first() {
        texts = texts.push(
            ui::ellipsis(number.as_str())
                .size(typography::small_size())
                .color(p.text_secondary)
                .width(Length::Fill),
        );
    }
    let line = row![avatar(&person.name, look::CONTACT_AVATAR), texts]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .height(Length::Fill);
    let row = button(line)
        .width(Length::Fill)
        .height(look::CONTACT_ROW)
        .padding([0.0, metrics::LIST_ROW_PADDING / 1.5])
        .style(look::row(chosen))
        .on_press(Message::PickContact(at));
    ui::pressable(row, true)
}

/// The index on the list's right: every letter, those without a contact dimmed; a letter
/// jumps to its section, or to the next one.
fn index<'a>(present: &[char]) -> Element<'a, Message> {
    let p = color::palette();
    let mut letters = Column::new().align_x(Alignment::Center);
    for l in LETTERS {
        let tint = if present.contains(&l) {
            p.accent_text
        } else {
            p.text_tertiary
        };
        let key = button(
            text(l.to_string())
                .size(typography::badge_size())
                .font(typography::ui_semibold())
                .color(tint)
                .align_x(Alignment::Center)
                .width(Length::Fill),
        )
        .width(look::INDEX_WIDTH)
        .height(Length::Fill)
        .padding(0)
        .style(look::row(false))
        .on_press(Message::Letter(l));
        letters = letters.push(ui::pressable(key, true));
    }
    let letters = container(letters.height(Length::Fill)).max_height(look::INDEX_MAX_HEIGHT);
    container(letters).center_y(Length::Fill).into()
}

/// A number or an address of the card: what it is above it, its buttons on the right.
fn field<'a>(
    label: &'a str,
    value: &'a str,
    trailing: Element<'a, Message>,
) -> Element<'a, Message> {
    let p = color::palette();
    let texts = column![
        text(label)
            .size(typography::small_size())
            .color(p.text_secondary),
        ui::ellipsis(value)
            .font(typography::ui_medium())
            .width(Length::Fill),
    ]
    .spacing(metrics::GAP_TIGHT);
    row![texts.width(Length::Fill), trailing]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .padding([metrics::GAP_TIGHT * 2.0, 0.0])
        .into()
}
