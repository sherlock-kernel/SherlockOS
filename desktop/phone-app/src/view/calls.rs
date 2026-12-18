//! « Appels »: the call under way, or the keypad. iOS gives no call history: the keypad says
//! so under it.

use iced::widget::{Column, Row, button, column, container, row, text};
use iced::{Alignment, Element, Length};
use phone::bus::Part;
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::phone::app as t;
use sherlock_ui::{color, metrics, typography};

use super::{Which, avatar, centered, hang_up_button, note};
use crate::app::{App, Message};
use crate::look;
use crate::service::{Ask, Call, Kind, Refusal, Snapshot};

/// The id of the keypad's number field.
pub const NUMBER: &str = "phone-number";

/// The keys of a phone, and the letters under them.
const KEYS: [(char, &str); 12] = [
    ('1', ""),
    ('2', "ABC"),
    ('3', "DEF"),
    ('4', "GHI"),
    ('5', "JKL"),
    ('6', "MNO"),
    ('7', "PQRS"),
    ('8', "TUV"),
    ('9', "WXYZ"),
    ('*', ""),
    ('0', "+"),
    ('#', ""),
];

impl App {
    pub(super) fn calls<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        if let Some(call) = self.current_call() {
            return self.call_view(s, call);
        }
        if let Some(state) = self.part_state(s.calls, Which::Calls) {
            return state;
        }
        self.dial_pad(s)
    }

    /// The keypad: the number, the contacts it matches, the keys, « Appeler ».
    fn dial_pad<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        let p = color::palette();
        let field = ui::text_field(
            t::NUMBER_PLACEHOLDER.get(),
            &self.dialled,
            Some(Message::Dialled as fn(String) -> Message),
        )
        .id(NUMBER)
        .size(typography::scaled(20.0))
        .align_x(Alignment::Center)
        .on_submit_maybe(
            self.can_dial(s)
                .then(|| Message::Call(self.dialled.clone())),
        )
        .width(Length::Fill);
        let erase = ui::icon_button(
            Icon::Back,
            t::ERASE.get(),
            (!self.dialled.is_empty()).then_some(Message::Erase),
        );
        let number = row![field, erase]
            .spacing(metrics::GAP_TIGHT * 3.0)
            .align_y(Alignment::Center);
        let mut found = Column::new().spacing(metrics::GAP_TIGHT);
        for (name, number) in self.dial_found.iter().take(3) {
            let line = row![
                ui::ellipsis(name.as_str())
                    .font(typography::ui_medium())
                    .width(Length::Fill),
                text(number.as_str())
                    .size(typography::small_size())
                    .color(p.text_secondary),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .height(Length::Fill);
            found = found.push(ui::pressable(
                button(line)
                    .width(Length::Fill)
                    .height(32.0)
                    .padding([0.0, metrics::LIST_ROW_PADDING])
                    .style(look::row(false))
                    .on_press(Message::Dialled(number.clone())),
                true,
            ));
        }
        let call = button(
            row![
                ui::icon(Icon::Phone, metrics::ICON_SIZE, p.text_on_accent),
                ui::body(t::CALL.get()).font(typography::ui_semibold())
            ]
            .spacing(metrics::GAP_TIGHT * 4.0)
            .align_y(Alignment::Center),
        )
        .padding([14.0, 28.0])
        .style(sherlock_ui::theme::primary)
        .on_press_maybe(
            self.can_dial(s)
                .then(|| Message::Call(self.dialled.clone())),
        );
        let mut all = column![
            number,
            container(found).height(3.0 * 32.0 + 2.0 * metrics::GAP_TIGHT),
            self.keys(Message::Key),
            container(ui::pressable(call, self.can_dial(s))).center_x(Length::Fill),
        ]
        .spacing(metrics::GAP_INLINE)
        .align_x(Alignment::Center)
        .width(look::CALL_WIDTH);
        if let Some(failure) = &self.failure
            && let Ask::Dial(_) = failure.ask
        {
            all = all.push(ui::warning(match failure.refusal {
                Refusal::Invalid => t::DIAL_INVALID.get(),
                Refusal::Silent => t::DIAL_SILENT.get(),
            }));
        }
        if s.kind == Kind::Iphone {
            all = all.push(note(t::NO_HISTORY.get()));
        }
        centered(all)
    }

    fn can_dial(&self, s: &Snapshot) -> bool {
        s.connected
            && s.calls == Part::On
            && phone::number::dialable(&self.dialled).is_some_and(|n| !n.is_empty())
    }

    /// The twelve keys, each sending `key` of its character.
    fn keys(&self, key: fn(char) -> Message) -> Element<'_, Message> {
        let p = color::palette();
        let mut rows = Column::new().spacing(look::KEY_GAP);
        for line in KEYS.chunks(3) {
            let mut keys = Row::new().spacing(look::KEY_GAP * 2.0);
            for (digit, letters) in line {
                let face = column![
                    text(digit.to_string())
                        .font(typography::ui_medium())
                        .size(look::key_size()),
                    text(*letters)
                        .size(typography::scaled(9.5))
                        .font(typography::ui_semibold())
                        .color(p.text_tertiary),
                ]
                .align_x(Alignment::Center);
                keys = keys.push(ui::pressable(
                    button(container(face).center(Length::Fill))
                        .width(look::KEY.0)
                        .height(look::KEY.1)
                        .padding(0)
                        .style(look::key)
                        .on_press(key(*digit)),
                    true,
                ));
            }
            rows = rows.push(keys);
        }
        rows.into()
    }

    /// The call shown: who, its state or duration, and its buttons.
    fn call_view<'a>(&'a self, s: &'a Snapshot, call: &'a Call) -> Element<'a, Message> {
        let p = color::palette();
        let mut who = column![
            avatar(&call.title, look::AVATAR_LARGE),
            text(call.title.as_str())
                .font(typography::title())
                .size(typography::title_small_size() + 5.0),
        ]
        .spacing(metrics::GAP_INLINE)
        .align_x(Alignment::Center);
        if !call.number.is_empty() && call.number != call.title {
            who = who.push(ui::description(call.number.as_str()));
        }
        who = who.push(
            text(self.call_state(call))
                .size(typography::system_size())
                .color(p.accent_text),
        );
        let mut all = column![who]
            .spacing(metrics::GAP_ROW * 1.5)
            .align_x(Alignment::Center)
            .width(look::CALL_WIDTH);
        if call.state.rings() {
            all = all.push(
                row![
                    hang_up_button(t::DECLINE.get(), Message::Hangup(call.path.clone())),
                    ui::primary_button(t::ANSWER.get(), Some(Message::Answer(call.path.clone()))),
                ]
                .spacing(metrics::GAP_ROW),
            );
        } else {
            let mut buttons = Row::new().spacing(metrics::GAP_ROW * 1.5);
            buttons = buttons.push(round(
                if s.muted {
                    Icon::MicrophoneMuted
                } else {
                    Icon::Microphone
                },
                t::MUTE.get(),
                s.muted,
                Message::Mute(!s.muted),
            ));
            buttons = buttons.push(round(
                Icon::Dialpad,
                t::KEYPAD.get(),
                self.keypad,
                Message::Keypad,
            ));
            if !s.audio_here {
                buttons = buttons.push(round(
                    Icon::Sound,
                    t::AUDIO_HERE.get(),
                    false,
                    Message::AudioHere,
                ));
            }
            all = all.push(buttons);
            if self.keypad {
                let tones = if self.tones.is_empty() {
                    text(t::TONES.get()).color(p.text_tertiary)
                } else {
                    text(self.tones.as_str()).size(look::key_size())
                };
                all = all.push(
                    column![tones, self.keys(Message::Tone)]
                        .spacing(metrics::GAP_ICON)
                        .align_x(Alignment::Center),
                );
            }
            all = all.push(hang_up_button(
                t::HANG_UP.get(),
                Message::Hangup(call.path.clone()),
            ));
        }
        // The other calls: one waiting, one held.
        for other in s.live_calls().filter(|c| c.path != call.path) {
            let mut line = row![
                column![
                    ui::ellipsis(other.title.as_str())
                        .font(typography::ui_medium())
                        .width(Length::Fill),
                    ui::description(self.call_state(other)),
                ]
                .width(Length::Fill)
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
            if other.state.rings() {
                line = line.push(ui::primary_button(
                    t::ANSWER.get(),
                    Some(Message::Answer(other.path.clone())),
                ));
            }
            line = line.push(hang_up_button(
                t::HANG_UP.get(),
                Message::Hangup(other.path.clone()),
            ));
            all = all.push(ui::card(line).width(Length::Fill));
        }
        if let Some(failure) = &self.failure
            && !matches!(
                failure.ask,
                Ask::Send { .. } | Ask::MarkRead(_) | Ask::Retry(_) | Ask::SaveAttachment { .. }
            )
        {
            all = all.push(ui::warning(t::CALL_SILENT.get()));
        }
        centered(all)
    }
}

/// A round button of a call with its label under it.
fn round<'a>(glyph: Icon, label: &'a str, on: bool, on_press: Message) -> Element<'a, Message> {
    let p = color::palette();
    let tint = if on { p.window } else { p.text_primary };
    let button = button(container(ui::icon(glyph, 22.0, tint)).center(Length::Fill))
        .width(look::CALL_BUTTON)
        .height(look::CALL_BUTTON)
        .padding(0)
        .style(look::call_button(on))
        .on_press(on_press.clone());
    // The label takes the click too, as under a phone's buttons.
    let label = iced::widget::mouse_area(
        text(label)
            .size(typography::small_size())
            .color(p.text_secondary),
    )
    .on_press(on_press)
    .interaction(iced::mouse::Interaction::Pointer);
    column![ui::pressable(button, true), label]
        .spacing(metrics::GAP_TIGHT * 3.0)
        .align_x(Alignment::Center)
        .width(look::CALL_BUTTON + 40.0)
        .into()
}
