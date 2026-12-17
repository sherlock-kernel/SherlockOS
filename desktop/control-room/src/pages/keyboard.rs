//! The Keyboard page: the layout, how a held key repeats, a field to try them, the keys X11
//! applications hear behind another window (Discord's push to talk, lot J-16b), Num Lock at the
//! start (lot D-80c), and the shortcuts of the desktop (`keyboard.conf`, read live by the compositor, lot D-26c).

use desktop_config::keyboard::{NumLock, X11Keys};
use iced::widget::{Column, row, space};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Change, LayoutChoice, Message};
use crate::search::Setting;
use crate::settings::File;

impl App {
    pub(crate) fn keyboard(&self, width: f32) -> Vec<Element<'_, Message>> {
        let kb = &self.settings.keyboard;
        let chosen = LayoutChoice::of(kb);
        let layout = match self.can_change(File::Keyboard) {
            true => self.dropdown(
                LayoutChoice::offered(),
                Some(chosen),
                |choice| Message::Set(Change::Layout(choice)),
                cr::LAYOUT_WIDTH,
            ),
            false => ui::description(chosen.to_string()).into(),
        };
        let delay = valued(
            ui::slider(
                self.repeat_delay(),
                self.enabled(File::Keyboard, |v| Message::Set(Change::RepeatDelay(v))),
            ),
            t::milliseconds(kb.repeat_delay),
        );
        let rate = valued(
            ui::slider(
                self.repeat_rate(),
                self.enabled(File::Keyboard, |v| Message::Set(Change::RepeatRate(v))),
            ),
            t::per_second(kb.repeat_rate),
        );
        let trial = ui::text_field(
            t::TRY_KEYS_PLACEHOLDER.get(),
            &self.trial,
            Some(Message::TryKeys),
        )
        .width(Length::Fill)
        .into();
        let x11_keys = [
            (t::X11_KEYS_NEVER, X11Keys::Never),
            (t::X11_KEYS_SAFE, X11Keys::Safe),
            (t::X11_KEYS_ALL, X11Keys::All),
        ]
        .map(|(label, keys)| {
            let pick = self.message(Change::X11Keys(keys));
            (label, keys == kb.x11_keys, pick)
        });
        let num_lock = [
            (t::NUM_LOCK_AUTO, NumLock::Auto),
            (t::NUM_LOCK_ON, NumLock::On),
            (t::NUM_LOCK_OFF, NumLock::Off),
        ]
        .map(|(label, numlock)| {
            let pick = self.message(Change::NumLock(numlock));
            (label, numlock == kb.numlock, pick)
        });
        let mut shortcuts = vec![self.row(
            Setting::Shortcuts,
            width,
            t::SHORTCUTS_HELP.get(),
            space().into(),
            false,
        )];
        shortcuts.extend(
            t::SHORTCUT_LIST
                .iter()
                .map(|(keys, action)| line(action.get(), keys.get())),
        );
        vec![
            self.card(
                Some(t::TYPING_CARD.get()),
                vec![
                    self.row(Setting::Layout, width, t::LAYOUT_HELP.get(), layout, true),
                    self.row(
                        Setting::RepeatDelay,
                        width,
                        t::REPEAT_DELAY_HELP.get(),
                        delay,
                        true,
                    ),
                    self.row(
                        Setting::RepeatRate,
                        width,
                        t::REPEAT_RATE_HELP.get(),
                        rate,
                        true,
                    ),
                    self.try_row(width, trial),
                ],
            ),
            self.card(
                None,
                vec![
                    self.row(
                        Setting::X11Keys,
                        width,
                        x11_keys_help(kb.x11_keys),
                        ui::segmented(x11_keys.to_vec()),
                        true,
                    ),
                    // Num Lock at the start, the login screen's too (lot D-80c).
                    self.row(
                        Setting::NumLock,
                        width,
                        num_lock_help(kb.numlock),
                        ui::segmented(num_lock.to_vec()),
                        true,
                    ),
                ],
            ),
            self.card(None, shortcuts),
        ]
    }

    /// The field where the keyboard is tried, under its name: no setting of the search.
    fn try_row<'a>(&self, width: f32, field: Element<'a, Message>) -> Element<'a, Message> {
        let label = Column::new()
            .push(ui::body(t::TRY_KEYS).font(typography::ui_medium()))
            .push(
                ui::body(t::TRY_KEYS_HELP)
                    .size(typography::small_size())
                    .color(color::palette().text_secondary),
            )
            .width(Length::Fill);
        let line: Element<'a, Message> = if width < cr::STACK_WIDTH {
            Column::new()
                .push(label)
                .push(field)
                .spacing(metrics::GAP_ICON)
                .into()
        } else {
            let field = iced::widget::container(field).width(cr::CONTROL_WIDTH);
            row![label, field]
                .spacing(metrics::GAP_ROW)
                .align_y(Alignment::Center)
                .into()
        };
        iced::widget::container(line)
            .padding([metrics::GAP_ICON, 0.0])
            .into()
    }
}

/// What the X11 applications hear with `keys`: `all` says that a password is heard too (ADR
/// 0064).
pub(crate) fn x11_keys_help(keys: X11Keys) -> &'static str {
    match keys {
        X11Keys::Never => t::X11_KEYS_NEVER_HELP.get(),
        X11Keys::Safe => t::X11_KEYS_SAFE_HELP.get(),
        X11Keys::All => t::X11_KEYS_ALL_HELP.get(),
    }
}

/// What « Verr. Num au démarrage » does with `numlock`.
pub(crate) fn num_lock_help(numlock: NumLock) -> &'static str {
    match numlock {
        NumLock::Auto => t::NUM_LOCK_AUTO_HELP.get(),
        NumLock::On => t::NUM_LOCK_ON_HELP.get(),
        NumLock::Off => t::NUM_LOCK_OFF_HELP.get(),
    }
}

/// A slider with its value on its right.
fn valued<'a>(slider: Element<'a, Message>, value: String) -> Element<'a, Message> {
    let value = ui::ellipsis(value)
        .size(typography::small_size())
        .color(color::palette().text_secondary);
    row![
        iced::widget::container(slider).width(Length::Fill),
        iced::widget::container(value).width(cr::VALUE_WIDTH),
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center)
    .into()
}

/// A line of a list that only tells: what is done on the left, cut with « … », how on the
/// right. The shortcuts here, the gestures that do not change on the touchpad page.
pub(crate) fn line<'a>(what: &'a str, how: &'a str) -> Element<'a, Message> {
    let p = color::palette();
    row![
        ui::ellipsis(what).color(p.text_primary).width(Length::Fill),
        ui::ellipsis(how)
            .font(typography::ui_medium())
            .color(p.text_secondary),
    ]
    .spacing(metrics::GAP_ROW)
    .align_y(Alignment::Center)
    .height(metrics::LIST_ROW_HEIGHT)
    .into()
}
