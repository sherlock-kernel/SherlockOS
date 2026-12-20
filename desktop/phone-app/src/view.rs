//! The window: its title bar, the column with the phone (or the two phones, the one shown
//! chosen there) and the sections, the section open on the right; a call that rings shows over
//! every section.

use iced::widget::{Column, Space, column, container, mouse_area, row, space, text};
use iced::{Alignment, Element, Length, Padding};
use phone::bus::Part;
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::phone::app as t;
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, Message, Section, Service, WindowAction};
use crate::look;
use crate::service::{Call, CallState, Kind, Snapshot};

mod calls;
pub mod contacts;
mod messages;

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Self::Messages => t::MESSAGES.get(),
            Self::Calls => t::CALLS.get(),
            Self::Contacts => t::CONTACTS.get(),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Messages => Icon::Message,
            Self::Calls => Icon::Phone,
            Self::Contacts => Icon::Person,
        }
    }
}

/// What the window can show of the phone.
enum Reach<'a> {
    Reading,
    Absent,
    NoPhone,
    /// The phone, connected or not.
    Phone(&'a Snapshot),
}

impl App {
    /// The window of the Wayland daemon: there is only one.
    pub fn view_window(&self, _window: iced::window::Id) -> Element<'_, Message> {
        self.view()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let rule = container(Space::new())
            .width(metrics::BORDER_WIDTH)
            .height(Length::Fill)
            .style(look::divider);
        let body = row![self.sidebar(), rule, self.page()].height(Length::Fill);
        container(column![self.title_bar(), body])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::window)
            .into()
    }

    fn reach(&self) -> Reach<'_> {
        if self.kind == Kind::Android
            && let Some(android) = self.android.as_deref()
        {
            return Reach::Phone(android);
        }
        match &self.service {
            Service::Reading => Reach::Reading,
            Service::Absent => Reach::Absent,
            Service::Ready(s) if s.phone.is_empty() && s.address.is_empty() => Reach::NoPhone,
            Service::Ready(s) => Reach::Phone(s),
        }
    }

    fn title_bar(&self) -> Element<'_, Message> {
        let badge = container(ui::icon(
            Icon::Phone,
            metrics::ICON_SIZE_SMALL,
            color::palette().accent_text,
        ))
        .center(metrics::APP_BADGE)
        .style(look::phone_tile(metrics::APP_BADGE_RADIUS));
        let controls = ui::window_controls(
            [t::MINIMIZE.get(), t::MAXIMIZE.get(), t::CLOSE.get()],
            [
                Message::Window(WindowAction::Minimize),
                Message::Window(WindowAction::Maximize),
                Message::Window(WindowAction::Close),
            ],
        );
        let line = row![
            badge,
            ui::body(t::NAME.get()).font(typography::ui_semibold()),
            ui::ellipsis(self.tagline()).color(color::palette().text_tertiary),
            space::horizontal(),
            controls,
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let (left, right) = metrics::TITLE_BAR_PADDING;
        let bar = container(line)
            .width(Length::Fill)
            .height(metrics::TITLE_BAR_HEIGHT)
            .padding(Padding {
                left,
                right,
                ..Padding::ZERO
            })
            .align_y(Alignment::Center)
            .style(theme::title_bar);
        mouse_area(bar)
            .on_press(Message::Window(WindowAction::Drag))
            .on_double_click(Message::Window(WindowAction::Maximize))
            .into()
    }

    /// The phone's card, the sections, the settings at the foot.
    fn sidebar(&self) -> Element<'_, Message> {
        let snapshot = self.snapshot();
        let mut sections = Column::new().spacing(metrics::GAP_TIGHT);
        for (section, key) in Section::ALL.into_iter().zip(t::KEY_SECTIONS) {
            let count = snapshot.and_then(|s| match section {
                Section::Messages => (s.unread() > 0).then(|| s.unread().to_string()),
                Section::Calls => {
                    let live = s.live_calls().count();
                    (live > 0).then(|| live.to_string())
                }
                Section::Contacts => (s.contacts_count > 0).then(|| s.contacts_count.to_string()),
            });
            sections = sections.push(
                ui::nav_item(
                    section.icon(),
                    section.label(),
                    count,
                    self.section == section,
                    Some(Message::Open(section)),
                )
                .tooltip(key.get()),
            );
        }
        let settings = ui::nav_item(
            Icon::Arrange,
            t::SETTINGS.get(),
            None,
            false,
            Some(Message::OpenSettings),
        );
        let (vertical, horizontal) = look::SIDEBAR_PADDING;
        let side = column![self.phone_cards(), sections, space::vertical(), settings]
            .spacing(metrics::GAP_SECTION);
        container(side)
            .width(look::SIDEBAR_WIDTH)
            .height(Length::Fill)
            .padding([vertical, horizontal])
            .style(theme::sidebar)
            .into()
    }

    /// The title bar's line: the phone shown's.
    fn tagline(&self) -> &'static str {
        match self.snapshot().map(|s| s.kind) {
            Some(Kind::Android) => t::TAGLINE_ANDROID.get(),
            _ => t::TAGLINE.get(),
        }
    }

    /// The phone's card; with two phones (an iPhone and an Android phone), a card each, the one
    /// shown highlighted and the other a button that shows it.
    fn phone_cards(&self) -> Element<'_, Message> {
        let phones = self.phones();
        if phones.len() < 2 {
            return self.phone_card();
        }
        let p = color::palette();
        let mut cards = Column::new().spacing(metrics::GAP_TIGHT);
        for phone in phones {
            let (state, tint) = if phone.connected {
                (t::CONNECTED.get(), p.accent)
            } else {
                (t::NOT_CONNECTED.get(), p.text_tertiary)
            };
            let body = card_body(phone.name().to_owned(), state, tint);
            let shown = phone.kind == self.kind;
            let card = container(body)
                .width(Length::Fill)
                .padding(look::PHONE_CARD_PADDING);
            let card: Element<'_, Message> = if shown {
                card.style(look::phone_card).into()
            } else {
                ui::pressable(
                    iced::widget::button(card)
                        .width(Length::Fill)
                        .padding(0)
                        .style(look::row(false))
                        .on_press(Message::Show(phone.kind)),
                    true,
                )
            };
            cards = cards.push(card);
        }
        cards.into()
    }

    /// The phone's name and whether it is linked. Its battery is the desktop's « Batteries »'.
    fn phone_card(&self) -> Element<'_, Message> {
        let p = color::palette();
        let (name, state, tint): (String, &str, color::Color) = match self.reach() {
            Reach::Reading => (
                t::IPHONE.get().to_owned(),
                t::READING.get(),
                p.text_tertiary,
            ),
            Reach::Absent => (t::IPHONE.get().to_owned(), t::STATE_ABSENT.get(), p.amber),
            Reach::NoPhone => (
                t::IPHONE.get().to_owned(),
                t::STATE_NO_PHONE.get(),
                p.text_tertiary,
            ),
            Reach::Phone(s) => {
                let name = s.name().to_owned();
                if s.connected {
                    (name, t::CONNECTED.get(), p.accent)
                } else {
                    (name, t::NOT_CONNECTED.get(), p.text_tertiary)
                }
            }
        };
        container(card_body(name, state, tint))
            .width(Length::Fill)
            .padding(look::PHONE_CARD_PADDING)
            .style(look::phone_card)
            .into()
    }

    /// The section open, under the strip of a call that rings elsewhere, or what keeps the
    /// phone away.
    fn page(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match self.reach() {
            Reach::Reading => centered(ui::busy_line(t::READING.get())),
            Reach::Absent => empty(
                Icon::Warning,
                t::ABSENT.get().to_owned(),
                t::ABSENT_LINE.get(),
                true,
            ),
            Reach::NoPhone => empty(
                Icon::Phone,
                t::NO_PHONE.get().to_owned(),
                t::NO_PHONE_LINE.get(),
                true,
            ),
            Reach::Phone(s) if !s.connected && nothing_held(s) => {
                let (glyph, line) = match s.kind {
                    Kind::Iphone => (Icon::Bluetooth, t::AWAY_LINE.get()),
                    Kind::Android => (Icon::Phone, t::ANDROID_AWAY_LINE.get()),
                };
                empty(
                    glyph,
                    sherlock_ui::t!("phone-app-away", phone = phone_name(s)),
                    line,
                    true,
                )
            }
            Reach::Phone(s) => {
                let section = match self.section {
                    Section::Messages => self.messages(s),
                    Section::Calls => self.calls(s),
                    Section::Contacts => self.contacts(s),
                };
                let mut page = Column::new();
                if !s.connected {
                    let away = match s.kind {
                        Kind::Iphone => {
                            sherlock_ui::t!("phone-app-away-note", phone = phone_name(s))
                        }
                        Kind::Android => {
                            sherlock_ui::t!("phone-app-android-away-note", phone = phone_name(s))
                        }
                    };
                    page = page.push(container(note(away)).padding(Padding {
                        top: look::PAGE_PADDING.0,
                        right: look::PAGE_PADDING.1,
                        bottom: 0.0,
                        left: look::PAGE_PADDING.1,
                    }));
                }
                if self.section != Section::Calls
                    && let Some(call) = self.current_call()
                {
                    page = page.push(container(self.call_strip(call)).padding(Padding {
                        top: look::PAGE_PADDING.0,
                        right: look::PAGE_PADDING.1,
                        bottom: 0.0,
                        left: look::PAGE_PADDING.1,
                    }));
                }
                page.push(section).height(Length::Fill).into()
            }
        };
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// A call seen from another section: « Répondre » and « Refuser » while it rings, back to
    /// it and « Raccrocher » once it is under way.
    fn call_strip<'a>(&'a self, call: &'a Call) -> Element<'a, Message> {
        let s = self.snapshot();
        let silence = s.is_some_and(|s| s.silenceable(call));
        let (what, buttons): (String, Element<'a, Message>) = if call.on_handset() {
            // KDE Connect's call: answered on the phone, its ringer muted from here.
            let mut buttons = row![ui::secondary_button(
                t::SHOW_CALL.get(),
                Some(Message::Open(Section::Calls))
            )]
            .spacing(metrics::GAP_ICON);
            if silence {
                buttons =
                    buttons.push(ui::primary_button(t::SILENCE.get(), Some(Message::Silence)));
            }
            (self.call_state(call), buttons.into())
        } else if call.state.rings() {
            (
                t::INCOMING.get().to_owned(),
                row![
                    hang_up_button(t::DECLINE.get(), Message::Hangup(call.path.clone())),
                    ui::primary_button(t::ANSWER.get(), Some(Message::Answer(call.path.clone()))),
                ]
                .spacing(metrics::GAP_ICON)
                .into(),
            )
        } else {
            (
                self.call_state(call),
                row![
                    ui::secondary_button(t::SHOW_CALL.get(), Some(Message::Open(Section::Calls))),
                    hang_up_button(t::HANG_UP.get(), Message::Hangup(call.path.clone())),
                ]
                .spacing(metrics::GAP_ICON)
                .into(),
            )
        };
        let p = color::palette();
        let line = row![
            ui::icon(Icon::Phone, metrics::ICON_SIZE, p.accent_text),
            column![
                ui::ellipsis(call.title.clone())
                    .font(typography::ui_semibold())
                    .width(Length::Fill),
                ui::description(what),
            ]
            .width(Length::Fill),
            buttons,
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        container(line)
            .width(Length::Fill)
            .padding([10.0, 14.0])
            .style(look::call_strip)
            .into()
    }

    /// What a call is doing, in words: its duration once active.
    pub(crate) fn call_state(&self, call: &Call) -> String {
        if call.on_handset()
            && call.state == CallState::Active
            && self.duration(&call.path).is_none()
        {
            return t::ON_PHONE.get().to_owned();
        }
        match call.state {
            CallState::Incoming | CallState::Waiting => t::INCOMING.get().to_owned(),
            CallState::Dialing => t::DIALING.get().to_owned(),
            CallState::Alerting => t::ALERTING.get().to_owned(),
            CallState::Held => t::HELD.get().to_owned(),
            CallState::Disconnected => t::ENDED.get().to_owned(),
            CallState::Active => self
                .duration(&call.path)
                .map(|d| crate::when::duration(d.as_secs()))
                .unwrap_or_else(|| t::ACTIVE.get().to_owned()),
        }
    }

    /// The empty state of a part that does not work, or `None` when it does.
    fn part_state(&self, part: Part, which: Which) -> Option<Element<'_, Message>> {
        let android = self.snapshot().is_some_and(|s| s.kind == Kind::Android);
        let (glyph, title, line, settings) = match (part, which) {
            (Part::On, _) => return None,
            // KDE Connect cannot dial: HFP's phone is another, or none.
            (_, Which::Calls) if android => (
                Icon::Bluetooth,
                t::ANDROID_CALLS.get(),
                t::ANDROID_CALLS_LINE.get(),
                true,
            ),
            (Part::Waiting | Part::Pairing | Part::Classic | Part::Allow, Which::Messages)
                if android =>
            {
                (
                    Icon::Message,
                    t::ANDROID_MESSAGES_WAITING.get(),
                    t::ANDROID_MESSAGES_WAITING_LINE.get(),
                    false,
                )
            }
            (Part::Waiting | Part::Pairing | Part::Classic | Part::Allow, Which::Contacts)
                if android =>
            {
                (
                    Icon::Person,
                    t::ANDROID_CONTACTS_WAITING.get(),
                    t::ANDROID_CONTACTS_WAITING_LINE.get(),
                    false,
                )
            }
            (Part::Off, _) => (which.icon(), which.off(), t::OFF_LINE.get(), true),
            (Part::Unavailable, Which::Calls) => (
                Icon::Warning,
                t::CALLS_UNAVAILABLE.get(),
                t::CALLS_UNAVAILABLE_LINE.get(),
                false,
            ),
            (Part::Unavailable, _) => (
                Icon::Warning,
                which.unavailable(),
                t::UNAVAILABLE_LINE.get(),
                false,
            ),
            (Part::Refused, _) => (
                Icon::Warning,
                t::CONTACTS_REFUSED.get(),
                t::CONTACTS_REFUSED_LINE.get(),
                true,
            ),
            (Part::Waiting | Part::Pairing | Part::Classic | Part::Allow, Which::Messages) => (
                Icon::Message,
                t::MESSAGES_WAITING.get(),
                t::MESSAGES_WAITING_LINE.get(),
                true,
            ),
            (Part::Waiting | Part::Pairing | Part::Classic | Part::Allow, Which::Calls) => (
                Icon::Phone,
                t::CALLS_WAITING.get(),
                t::CALLS_WAITING_LINE.get(),
                false,
            ),
            (Part::Waiting | Part::Pairing | Part::Classic | Part::Allow, Which::Contacts) => (
                Icon::Person,
                t::CONTACTS_WAITING.get(),
                t::CONTACTS_WAITING_LINE.get(),
                true,
            ),
        };
        Some(empty(glyph, title.to_owned(), line, settings))
    }
}

/// The three parts the window shows.
#[derive(Clone, Copy)]
enum Which {
    Messages,
    Calls,
    Contacts,
}

impl Which {
    fn icon(self) -> Icon {
        match self {
            Self::Messages => Icon::Message,
            Self::Calls => Icon::Phone,
            Self::Contacts => Icon::Person,
        }
    }

    fn off(self) -> &'static str {
        match self {
            Self::Messages => t::MESSAGES_OFF.get(),
            Self::Calls => t::CALLS_OFF.get(),
            Self::Contacts => t::CONTACTS_OFF.get(),
        }
    }

    fn unavailable(self) -> &'static str {
        match self {
            Self::Messages => t::MESSAGES_UNAVAILABLE.get(),
            Self::Calls => t::CALLS_UNAVAILABLE.get(),
            Self::Contacts => t::CONTACTS_UNAVAILABLE.get(),
        }
    }
}

/// The phone's name, else its address.
fn phone_name(s: &Snapshot) -> String {
    s.name().to_owned()
}

/// A phone's glyph, name and state.
fn card_body<'a>(name: String, state: &'a str, tint: color::Color) -> Element<'a, Message> {
    let p = color::palette();
    let glyph = container(ui::icon(Icon::Phone, 18.0, p.accent_text))
        .center(look::PHONE_GLYPH)
        .style(look::phone_tile(look::PHONE_GLYPH / 2.0));
    let dot = container(Space::new())
        .width(look::DOT)
        .height(look::DOT)
        .style(look::dot(tint));
    let state = row![dot, ui::description(state)]
        .spacing(metrics::GAP_TIGHT * 3.0)
        .align_y(Alignment::Center);
    let texts = column![
        ui::ellipsis(name)
            .font(typography::ui_semibold())
            .width(Length::Fill),
        state
    ]
    .spacing(metrics::GAP_TIGHT);
    row![glyph, texts]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .into()
}

/// Nothing of the phone to show: no conversation, no call.
fn nothing_held(s: &Snapshot) -> bool {
    s.conversations.is_empty() && s.live_calls().next().is_none()
}

/// `content` in the middle of the page.
fn centered<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .center(Length::Fill)
        .padding(look::PAGE_PADDING.1)
        .into()
}

/// An empty state: a glyph in its tile, a title, what to do, and Control Room's page when it
/// is where to do it.
fn empty<'a>(glyph: Icon, title: String, line: &'a str, settings: bool) -> Element<'a, Message> {
    let p = color::palette();
    let tile = container(ui::icon(glyph, 24.0, p.accent_text))
        .center(look::EMPTY_GLYPH + 16.0)
        .style(look::phone_tile((look::EMPTY_GLYPH + 16.0) / 2.0));
    let mut all = column![
        tile,
        text(title)
            .font(typography::ui_semibold())
            .size(typography::card_title_size())
            .align_x(Alignment::Center),
        ui::description(line).align_x(Alignment::Center),
    ]
    .spacing(metrics::GAP_ICON)
    .align_x(Alignment::Center)
    .max_width(look::EMPTY_WIDTH);
    if settings {
        all = all.push(Space::new().height(metrics::GAP_TIGHT * 2.0));
        all = all.push(ui::secondary_button(
            t::OPEN_SETTINGS.get(),
            Some(Message::OpenSettings),
        ));
    }
    centered(all)
}

/// A line of iOS' limits, or of the phone away: an icon and the words, on the inset.
fn note<'a>(words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    let p = color::palette();
    container(
        row![
            ui::icon(
                Icon::Information,
                metrics::ICON_SIZE_SMALL,
                p.text_secondary
            ),
            text(words)
                .size(typography::small_size())
                .color(p.text_secondary)
                .width(Length::Fill),
        ]
        .spacing(metrics::GAP_TIGHT * 4.0)
        .align_y(Alignment::Start),
    )
    .width(Length::Fill)
    .padding([8.0, 10.0])
    .style(look::note)
    .into()
}

/// « Raccrocher », « Refuser »: filled salmon.
fn hang_up_button<'a>(label: &'a str, on_press: Message) -> Element<'a, Message> {
    let button = iced::widget::button(
        container(ui::body(label).font(typography::ui_semibold())).center_y(Length::Fill),
    )
    .height(metrics::BUTTON_HEIGHT)
    .padding([0.0, metrics::BUTTON_PADDING])
    .style(look::hang_up)
    .on_press(on_press);
    ui::pressable(button, true)
}

/// A person's initials in a round tile; a number gets the person's glyph.
fn avatar<'a>(name: &str, side: f32) -> Element<'a, Message> {
    let p = color::palette();
    let initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphabetic()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    let inside: Element<'a, Message> = if initials.is_empty() {
        ui::icon(Icon::Person, side * 0.45, p.text_secondary).into()
    } else {
        text(initials)
            .font(typography::ui_semibold())
            .size(side * 0.38)
            .color(p.text_secondary)
            .into()
    };
    container(inside)
        .center(side)
        .style(theme::avatar(side))
        .into()
}

/// A page's head: its title and what follows on the right.
fn head<'a>(
    title: &'a str,
    line: Option<String>,
    trailing: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut texts = column![
        text(title)
            .font(typography::ui_semibold())
            .size(typography::card_title_size())
    ]
    .spacing(metrics::GAP_TIGHT);
    if let Some(line) = line {
        texts = texts.push(ui::description(line));
    }
    let mut line = row![texts.width(Length::Fill)].align_y(Alignment::Center);
    if let Some(trailing) = trailing {
        line = line.push(trailing);
    }
    line.into()
}
