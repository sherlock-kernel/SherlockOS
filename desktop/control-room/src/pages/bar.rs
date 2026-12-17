//! The « Barre » page (lot D-26s): what the top bar shows beside its icons, the date, the
//! seconds, the battery's percentage and the earbuds' battery (lot EB-10), in `[Bar]` of
//! `bar.conf`, which the bar follows live. Lot PZ-07 adds the clock's hours (24, 12 or the
//! region's), the icons shown (network, Bluetooth, sound, battery, Sherlock's head, the
//! notification area) and the bar's glass (translucent, tinted, opaque). Sherlock's head is
//! `bar` of `sherlock.conf`, the same switch as « Dans la barre » on « Sherlock ». The icons
//! kept from the notification area are dragged in the bar itself (said in a note).

use dock_config::bar::{BarGlass, ClockFormat};
use iced::Element;
use iced::widget::container;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::texts as t;
use sherlock_ui::metrics;

use crate::app::{App, Change, Message, Presence};
use crate::search::Setting;
use crate::settings::File;

impl App {
    pub(crate) fn bar_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let bar = self.settings.bar;
        let switch = |on: bool, change: fn(bool) -> Message| -> Element<'_, Message> {
            ui::toggle(on, self.enabled(File::Bar, change)).into()
        };
        let hours = [
            (t::BAR_CLOCK_REGION, ClockFormat::Region),
            (t::BAR_CLOCK_24, ClockFormat::TwentyFour),
            (t::BAR_CLOCK_12, ClockFormat::Twelve),
        ]
        .map(|(label, c)| (label, bar.clock == c, self.message(Change::BarClock(c))));
        let clock = vec![
            self.row(
                Setting::BarDate,
                width,
                t::BAR_DATE_HELP.get(),
                switch(bar.show_date, |on| Message::Set(Change::BarDate(on))),
                false,
            ),
            self.row(
                Setting::BarSeconds,
                width,
                t::BAR_SECONDS_HELP.get(),
                switch(bar.show_seconds, |on| Message::Set(Change::BarSeconds(on))),
                false,
            ),
            self.row(
                Setting::BarClock,
                width,
                t::BAR_CLOCK_HELP.get(),
                ui::segmented(hours.to_vec()),
                true,
            ),
        ];
        let sherlock = ui::toggle(
            self.settings.sherlock.bar,
            self.enabled(File::Sherlock, |on| {
                Message::Set(Change::Presence(Presence::Bar(on)))
            }),
        );
        let icons = vec![
            self.row(
                Setting::BarNetwork,
                width,
                t::BAR_NETWORK_HELP.get(),
                switch(bar.show_network, |on| Message::Set(Change::BarNetwork(on))),
                false,
            ),
            self.row(
                Setting::BarBluetooth,
                width,
                t::BAR_BLUETOOTH_HELP.get(),
                switch(bar.show_bluetooth, |on| {
                    Message::Set(Change::BarBluetooth(on))
                }),
                false,
            ),
            self.row(
                Setting::BarSound,
                width,
                t::BAR_SOUND_HELP.get(),
                switch(bar.show_sound, |on| Message::Set(Change::BarSound(on))),
                false,
            ),
            self.row(
                Setting::BarBattery,
                width,
                t::BAR_BATTERY_HELP.get(),
                switch(bar.show_battery, |on| Message::Set(Change::BarBattery(on))),
                false,
            ),
            self.row(
                Setting::BarSherlock,
                width,
                t::BAR_SHERLOCK_HELP.get(),
                sherlock.into(),
                false,
            ),
            self.row(
                Setting::BarTray,
                width,
                t::BAR_TRAY_HELP.get(),
                switch(bar.show_tray, |on| Message::Set(Change::BarTray(on))),
                false,
            ),
        ];
        let battery = vec![
            self.row(
                Setting::BarPercent,
                width,
                t::BAR_PERCENT_HELP.get(),
                switch(bar.battery_percent, |on| {
                    Message::Set(Change::BarPercent(on))
                }),
                false,
            ),
            // Lot EB-10: the connected earbuds' level among the indicators.
            self.row(
                Setting::BarEarbuds,
                width,
                t::BAR_EARBUDS_HELP.get(),
                switch(bar.earbuds_battery, |on| {
                    Message::Set(Change::BarEarbuds(on))
                }),
                false,
            ),
        ];
        let glass = [
            (t::BAR_GLASS_CLEAR, BarGlass::Translucent),
            (t::BAR_GLASS_TINTED, BarGlass::Tinted),
            (t::BAR_GLASS_SOLID, BarGlass::Opaque),
        ]
        .map(|(label, g)| (label, bar.glass == g, self.message(Change::BarGlass(g))));
        let look = vec![self.row(
            Setting::BarGlass,
            width,
            t::BAR_GLASS_HELP.get(),
            ui::segmented(glass.to_vec()),
            true,
        )];
        let note = container(ui::description(t::BAR_NOTE)).padding([metrics::GAP_ICON, 0.0]);
        vec![
            self.card(Some(t::CLOCK_CARD.get()), clock),
            self.card(Some(t::BAR_ICONS_CARD.get()), icons),
            self.card(Some(t::BATTERY_CARD.get()), battery),
            self.card(Some(t::BAR_LOOK_CARD.get()), look),
            self.card(None, vec![note.into()]),
        ]
    }
}
