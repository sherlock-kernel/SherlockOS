//! « Appels »: the call under way, or the keypad. iOS gives no call history: the keypad says
//! so under it. The Android phone's calls of the session are listed beside the keypad (lot
//! AN-09); its own call, as KDE Connect says it, is answered on the phone, « Couper la
//! sonnerie » here.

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
use crate::service::{Ask, Call, Kind, Recent, RecentKind, Refusal, Snapshot};
use crate::when;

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
        let pad = match self.part_state(s.calls, Which::Calls) {
            Some(state) => state,
            None => self.dial_pad(s),
        };
        if s.kind == Kind::Iphone {
            return pad;
        }
        let rule = container(iced::widget::Space::new())
            .width(metrics::BORDER_WIDTH)
            .height(Length::Fill)
            .style(look::divider);
        row![self.recent_list(s), rule, pad]
            .height(Length::Fill)
            .into()
    }

    /// The Android phone's calls since it was linked, the most recent first.
    fn recent_list<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        let mut list = Column::new().spacing(metrics::GAP_TIGHT);
        for call in &s.recent {
            list = list.push(self.recent_row(s, call));
        }
        let body: Element<'a, Message> = if s.recent.is_empty() {
            container(ui::description(t::RECENT_NONE.get()))
                .padding([metrics::GAP_ICON, metrics::GAP_TIGHT])
                .into()
        } else {
            sherlock_ui::scroll::scroll(list)
                .height(Length::Fill)
                .into()
        };
        let (vertical, horizontal) = look::PAGE_PADDING;
        container(
            column![
                super::head(t::RECENT.get(), None, None),
                note(t::RECENT_NOTE.get()),
                body
            ]
            .spacing(metrics::GAP_INLINE)
            .height(Length::Fill),
        )
        .width(look::LIST_WIDTH)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: vertical,
            right: horizontal / 2.0,
            bottom: vertical,
            left: horizontal / 2.0,
        })
        .into()
    }

    /// A call of the session: who, missed or answered or dialled and when, « Appeler » when the
    /// phone dials from here, a click writes to the number.
    fn recent_row<'a>(&'a self, s: &'a Snapshot, call: &'a Recent) -> Element<'a, Message> {
        let p = color::palette();
        let now = when::civil(self.epoch, self.offset_at(self.epoch));
        let time = when::label(when::civil(call.time, self.offset_at(call.time)), now);
        let (words, tint) = match call.kind {
            RecentKind::Missed => (t::MISSED.get(), p.salmon_text),
            RecentKind::Incoming => (t::RECEIVED.get(), p.text_secondary),
            RecentKind::Outgoing => (t::DIALLED.get(), p.text_secondary),
        };
        let missed = call.kind == RecentKind::Missed;
        let top = row![
            ui::ellipsis(call.title().to_owned())
                .font(typography::ui_medium())
                .color(if missed {
                    p.salmon_text
                } else {
                    p.text_primary
                })
                .width(Length::Fill),
            text(time)
                .size(typography::small_size())
                .color(p.text_tertiary),
        ]
        .spacing(metrics::GAP_TIGHT * 3.0)
        .align_y(Alignment::Center);
        let bottom = row![
            ui::icon(Icon::Phone, 14.0, tint),
            text(words).size(typography::small_size()).color(tint),
        ]
        .spacing(metrics::GAP_TIGHT * 2.0)
        .align_y(Alignment::Center);
        let mut line = row![
            avatar(call.title(), look::AVATAR),
            column![top, bottom]
                .spacing(metrics::GAP_TIGHT)
                .width(Length::Fill),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let dial = !call.number.is_empty() && s.calls == Part::On && s.connected;
        if dial {
            line = line.push(ui::icon_button(
                Icon::Phone,
                t::CALL.get(),
                Some(Message::Call(call.number.clone())),
            ));
        }
        let row = button(line)
            .width(Length::Fill)
            .padding([metrics::GAP_TIGHT * 4.0, metrics::LIST_ROW_PADDING])
            .style(look::row(false))
            .on_press_maybe(
                (!call.number.is_empty())
                    .then(|| Message::MessageTo(call.title().to_owned(), call.number.clone())),
            );
        ui::pressable(row, !call.number.is_empty())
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
        if call.on_handset() {
            // KDE Connect's: answered on the phone; its ringer muted from here.
            if call.state.rings() {
                all = all.push(silence_button(s, call));
                all = all.push(note(t::ANSWER_ON_PHONE.get()));
            }
        } else if call.state.rings() {
            all = all.push(
                row![
                    hang_up_button(t::DECLINE.get(), Message::Hangup(call.path.clone())),
                    ui::primary_button(t::ANSWER.get(), Some(Message::Answer(call.path.clone()))),
                ]
                .spacing(metrics::GAP_ROW),
            );
            if s.kind == Kind::Android && !s.handset.is_empty() {
                all = all.push(silence_button(s, call));
            }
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
            if other.on_handset() {
                if s.silenceable(other) {
                    line = line.push(ui::secondary_button(
                        t::SILENCE.get(),
                        Some(Message::Silence),
                    ));
                }
            } else {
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
            }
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

/// « Couper la sonnerie », or « Sonnerie coupée » once pressed.
fn silence_button<'a>(s: &Snapshot, call: &Call) -> Element<'a, Message> {
    if s.silenceable(call) {
        ui::secondary_button(t::SILENCE.get(), Some(Message::Silence)).into()
    } else {
        ui::description(t::SILENCED.get()).into()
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
