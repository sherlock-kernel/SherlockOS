//! The « Ventilateurs » page (lot Q-242): the speed of each fan, the curve the chip says it
//! follows, and the kernel's power profile with a way to its page. Read-only: the profile is
//! changed in « Énergie », its one control. Shown in the sidebar only when a fan was found
//! (`App::page_shown`).

use iced::Element;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::texts as t;

use crate::app::{App, Message};
use crate::search::{Page, Setting};

impl App {
    pub(crate) fn fans_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let Some(read) = self.fans.read.as_ref().filter(|_| self.fans.found()) else {
            return vec![self.card(None, vec![ui::description(t::FANS_NONE).into()])];
        };
        let mut cards = Vec::new();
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

        if let Some(profile) = &read.profile {
            let label = match profile.as_str() {
                "low-power" | "quiet" | "cool" => t::PROFILE_SAVER.get().to_owned(),
                "balanced" => t::PROFILE_BALANCED.get().to_owned(),
                "balanced-performance" | "performance" => t::PROFILE_PERFORMANCE.get().to_owned(),
                other => other.to_owned(),
            };
            let control = iced::widget::row![
                ui::description(label),
                ui::secondary_button(t::FAN_PROFILE_OPEN.get(), Some(Message::Go(Page::Energy))),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into();
            let row = self.row(
                Setting::FanProfile,
                width,
                t::FAN_PROFILE_HELP.get(),
                control,
                true,
            );
            cards.push(self.card(Some(t::FANS_COOLING_CARD.get()), vec![row]));
        }

        if !read.curves.is_empty() {
            let rows = read
                .curves
                .iter()
                .map(|curve| {
                    let points = curve
                        .points
                        .iter()
                        .map(|(temp, percent)| t::fan_point(*temp, *percent))
                        .collect::<Vec<_>>()
                        .join("  ");
                    let help = match curve.custom {
                        true => t::FAN_CURVE_CUSTOM.get(),
                        false => t::FAN_CURVE_FIRMWARE.get(),
                    };
                    let help = format!("{} {help}", t::fan_curve_of(curve.number));
                    let control = ui::description(points).into();
                    self.row(Setting::FanCurve, width, help, control, true)
                })
                .collect();
            cards.push(self.card(Some(t::FANS_CURVE_CARD.get()), rows));
        }
        cards
    }
}
