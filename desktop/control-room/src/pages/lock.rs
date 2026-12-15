//! The Lock page: after how long without input the session locks (`lock.conf`), and the dynamic
//! lock (`dynamic-lock.conf`, lot DL-04, ADR 0074).

use desktop_config::dynamic_lock::Sensitivity;
use iced::Element;
use iced::widget::column;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};
use sherlock_ui::dynamic_lock as texts;
use sherlock_ui::metrics;

use crate::app::{App, Change, Delay, Message, Warning, delays, warnings};
use crate::dynamic_lock::{Level, Phone};
use crate::search::{Page, Setting};
use crate::settings::File;

impl App {
    pub(crate) fn lock(&self, width: f32) -> Vec<Element<'_, Message>> {
        let minutes = self.settings.lock.idle_minutes;
        let menu = match self.can_change(File::Lock) {
            true => self.dropdown(
                delays(minutes),
                Some(Delay(minutes)),
                |delay| Message::Set(Change::LockAfter(delay)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(Delay(minutes).to_string()).into(),
        };
        let row = self.row(
            Setting::LockAfter,
            width,
            t::LOCK_AFTER_HELP.get(),
            menu,
            false,
        );
        // « Prévenir avant de verrouiller » (lot D-25o): the screens darken first, with a
        // countdown; it means nothing when the session never locks.
        let seconds = self.settings.lock.warn_seconds;
        let warning = match self.can_change(File::Lock) && minutes > 0 {
            true => self.dropdown(
                warnings(seconds),
                Some(Warning(seconds)),
                |warning| Message::Set(Change::LockWarning(warning)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(Warning(seconds).to_string()).into(),
        };
        let warn = self.row(
            Setting::LockWarning,
            width,
            t::LOCK_WARNING_HELP.get(),
            warning,
            false,
        );
        vec![
            self.card(Some(t::AUTO_LOCK.get()), vec![row, warn]),
            self.dynamic_lock_card(width),
        ]
    }

    /// « Verrouillage dynamique » (lot DL-04, ADR 0074): the switch, the phone, the sensitivity
    /// and what the service says, with the phone's battery when BlueZ gives one.
    fn dynamic_lock_card(&self, width: f32) -> Element<'_, Message> {
        let config = &self.settings.dynamic_lock;
        let state = &self.dynamic_lock;
        let changeable = self.can_change(File::DynamicLock);
        let choices = state.choices();
        // Turned on without a phone chosen, it takes the first paired one (`App::handle`).
        let can_switch = changeable && (config.enabled || !choices.is_empty());
        let switch = ui::toggle(
            config.enabled,
            can_switch.then_some(|on| Message::Set(Change::DynamicLock(on, None))),
        );
        let mut rows = vec![self.row(
            Setting::DynamicLock,
            width,
            texts::SWITCH_HELP.get(),
            switch.into(),
            false,
        )];
        if state.phones.is_some() && choices.is_empty() {
            let note = column![
                ui::description(texts::NO_PHONE.get()),
                ui::secondary_button(
                    texts::OPEN_BLUETOOTH.get(),
                    Some(Message::Go(Page::Bluetooth))
                ),
            ]
            .spacing(metrics::GAP_ICON);
            rows.push(note.into());
            return self.card(Some(texts::APP.get()), rows);
        }
        if !config.enabled {
            return self.card(Some(texts::APP.get()), rows);
        }
        let chosen = choices
            .iter()
            .find(|p| Some(p.address) == config.phone)
            .cloned();
        let phone = match changeable {
            true => self.dropdown(
                choices,
                chosen,
                |p: Phone| Message::Set(Change::Phone(p.address)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(chosen.map(|p| p.name).unwrap_or_default()).into(),
        };
        rows.push(self.row(
            Setting::DynamicLockPhone,
            width,
            texts::PHONE_HELP.get(),
            phone,
            false,
        ));
        let level = Level(config.sensitivity);
        let sensitivity = match changeable {
            true => self.dropdown(
                Sensitivity::ALL.map(Level).to_vec(),
                Some(level),
                |l: Level| Message::Set(Change::Sensitivity(l.0)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(level.to_string()).into(),
        };
        rows.push(self.row(
            Setting::DynamicLockSensitivity,
            width,
            texts::SENSITIVITY_HELP.get(),
            sensitivity,
            false,
        ));
        let device = config.phone.and_then(|a| state.phone(a));
        let name = device.map(|d| d.name.as_str()).unwrap_or_default();
        let said = match &state.service {
            Some(key) => texts::state(key, name),
            None => Some(texts::STATE_STOPPED.get().to_owned()),
        };
        if let Some(said) = said {
            rows.push(ui::description(said).into());
        }
        if let Some(percent) = device.and_then(|d| d.battery) {
            rows.push(ui::description(texts::battery(percent)).into());
        }
        self.card(Some(texts::APP.get()), rows)
    }
}
