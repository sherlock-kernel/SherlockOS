//! The « Appareils Apple » page (lot AD-07, ADR 0072): receiving opened or stopped, what the
//! card can and whether the Wi-Fi is cut meanwhile, the name the devices see, who can send, and
//! where the files go. Shown in the sidebar only while the sharing agent says the card can
//! (`App::page_shown`); every change is the agent's, as from the quick settings.

use std::time::SystemTime;

use iced::Element;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::texts as t;

use crate::app::{App, Message};
use crate::apple::Msg;
use crate::search::Setting;

impl App {
    pub(crate) fn apple_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let Some(read) = self.apple.read.as_ref().filter(|_| self.apple.found()) else {
            return vec![self.card(None, vec![ui::description(t::APPLE_NONE).into()])];
        };
        let status = if read.busy() {
            match read.left(SystemTime::now()) {
                Some(left) => t::apple_open(left.div_ceil(60)),
                None => t::APPLE_BUSY.get().to_owned(),
            }
        } else {
            t::APPLE_CLOSED.get().to_owned()
        };
        let button = match read.busy() {
            true => ui::secondary_button(t::APPLE_STOP.get(), Some(Message::Apple(Msg::Stop))),
            false => ui::primary_button(
                t::APPLE_RECEIVE_NOW.get(),
                Some(Message::Apple(Msg::Receive)),
            ),
        };
        let wifi = match read.card.as_str() {
            "ready-wifi-cut" => t::APPLE_WIFI_CUT.get(),
            _ => t::APPLE_WIFI_KEPT.get(),
        };
        let receive = vec![
            self.row(Setting::AppleReceive, width, status, button.into(), false),
            ui::description(wifi).into(),
        ];
        let this = vec![
            self.row(
                Setting::AppleName,
                width,
                t::APPLE_NAME_HELP.get(),
                ui::description(self.apple.name.as_str()).into(),
                false,
            ),
            self.row(
                Setting::AppleWho,
                width,
                t::APPLE_WHO_HELP.get(),
                ui::description(t::APPLE_EVERYONE.get()).into(),
                false,
            ),
            self.row(
                Setting::AppleFolder,
                width,
                t::APPLE_FOLDER_HELP.get(),
                // « Bureau » when the owner chose it on « Bureau » (lot DK-05).
                ui::description(match self.settings.desktop.airdrop_on_desktop {
                    true => t::APPLE_DESKTOP.get(),
                    false => t::APPLE_DOWNLOADS.get(),
                })
                .into(),
                false,
            ),
        ];
        vec![
            self.card(Some(t::APPLE_RECEIVE_CARD.get()), receive),
            self.card(Some(t::APPLE_THIS_CARD.get()), this),
        ]
    }
}
