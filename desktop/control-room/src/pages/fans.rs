//! The « Ventilateurs » page (lot Q-242): the speed of each fan, then the cooling mode when
//! `asusd` offers some. Shown in the sidebar only when `fans::read` found something
//! (`App::page_shown`).

use iced::Element;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::texts as t;

use crate::app::{App, Message};
use crate::fans::Msg;
use crate::search::Setting;

impl App {
    pub(crate) fn fans_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let Some(read) = self.fans.read.as_ref().filter(|_| self.fans.found()) else {
            return vec![self.card(None, vec![ui::description(t::FANS_NONE).into()])];
        };
        let mut cards = Vec::new();
        if !read.fans.is_empty() {
            let rows = read
                .fans
                .iter()
                .map(|fan| {
                    let lower = fan.label.to_lowercase();
                    let name = if lower.contains("cpu") {
                        t::FAN_CPU.get().to_owned()
                    } else if lower.contains("gpu") {
                        t::FAN_GPU.get().to_owned()
                    } else if fan.label.is_empty() {
                        t::fan_number(fan.number)
                    } else {
                        fan.label.clone()
                    };
                    let speed = ui::description(t::fan_rpm(fan.rpm)).into();
                    self.row(Setting::FanSpeed, width, name, speed, false)
                })
                .collect();
            cards.push(self.card(Some(t::FANS_SPEED_CARD.get()), rows));
        }
        if !read.modes.is_empty() {
            let choices: Vec<_> = read
                .modes
                .iter()
                .enumerate()
                .map(|(at, mode)| {
                    let label = match mode.as_str() {
                        "Quiet" => t::FAN_QUIET,
                        "Performance" => t::FAN_PERFORMANCE,
                        _ => t::FAN_BALANCED,
                    };
                    (
                        label.get(),
                        read.active == Some(at),
                        Some(Message::Fans(Msg::Mode(at))),
                    )
                })
                .collect();
            let help = match self.fans.refused {
                true => t::FAN_REFUSED.get(),
                false => t::FAN_MODE_HELP.get(),
            };
            let row = self.row(Setting::FanMode, width, help, ui::segmented(choices), true);
            cards.push(self.card(Some(t::FANS_MODE_CARD.get()), vec![row]));
        }
        cards
    }
}
