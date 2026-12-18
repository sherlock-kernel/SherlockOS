//! The Bluetooth page (lot D-26o): the switch, the paired devices (connect, disconnect, rename,
//! forget), the devices around found by the scan that runs while the page is open (pair), and
//! the agent's question while a device pairs.

use desktop_config::dynamic_lock::Address;
use iced::widget::{Column, column, container, row, space, text};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::control_room::texts as t;
use sherlock_ui::dynamic_lock as dl;
use sherlock_ui::earbuds as look;
use sherlock_ui::panels::{self, Glyph, text as words};
use sherlock_ui::{color, ellipsis::ellipsis, metrics, rows, typography};
use system_services::bluetooth::{Asked, Bluetooth, Device, Kind};

use crate::app::{App, Change, Message};
use crate::bluetooth::{Msg, Read};
use crate::search::Setting;
use crate::settings::File;
use crate::view::{busy_line, error_line};

fn bt(message: Msg) -> Message {
    Message::Bluetooth(message)
}

impl App {
    pub(crate) fn bluetooth_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let state = &self.bluetooth;
        let read = match &state.read {
            Read::Ready(read) => read,
            other => {
                let note = match other {
                    Read::Loading => t::BLUETOOTH_LOADING,
                    _ => t::BLUETOOTH_UNAVAILABLE,
                };
                let note = container(ui::description(note)).padding([metrics::GAP_ICON, 0.0]);
                return vec![self.card(None, vec![note.into()])];
            }
        };
        let switch = ui::toggle(read.powered, Some(|on| bt(Msg::Power(on))));
        let mut first = vec![self.row(
            Setting::Bluetooth,
            width,
            t::BLUETOOTH_SWITCH_HELP.get(),
            switch.into(),
            false,
        )];
        if let Some(failure) = &state.failure {
            first.push(error_line(failure.as_str()));
        }
        let mut cards = vec![self.card(None, first)];
        cards.push(self.batteries_card(width));
        cards.push(self.earbuds_card(width));
        if !read.powered {
            let note =
                container(ui::description(t::BLUETOOTH_OFF_NOTE)).padding([metrics::GAP_ICON, 0.0]);
            cards.push(self.card(None, vec![note.into()]));
            return cards;
        }
        if let Some(question) = self.question(read) {
            cards.push(question);
        }
        let (paired, found): (Vec<&Device>, Vec<&Device>) =
            read.devices.iter().partition(|d| d.paired);
        // A device found opens its place, one that is gone closes it (lot UX-12).
        let now = self.now();
        let paired: Vec<(&String, &Device)> = paired.into_iter().map(keyed).collect();
        let found: Vec<(&String, &Device)> = found.into_iter().map(keyed).collect();
        let mut mine: Vec<Element<'_, Message>> = state
            .mine
            .drawn(paired, now)
            .iter()
            .map(|row| rows::slot(row, self.paired(row.value)))
            .collect();
        if mine.is_empty() {
            mine.push(ui::description(t::NO_PAIRED).into());
        }
        cards.push(self.card(Some(t::MY_DEVICES.get()), mine));
        let apple_found = found.iter().any(|(_, d)| d.apple);
        let mut around: Vec<Element<'_, Message>> = state
            .around
            .drawn(found, now)
            .iter()
            .map(|row| rows::slot(row, self.found(row.value)))
            .collect();
        if around.is_empty() {
            around.push(ui::description(t::NOTHING_NEARBY).into());
        }
        // The beacons left out (lot Q-284): said, so that a device heard by `bluetoothctl` and
        // missing here is explained; and how to put AirPods in pairing mode when Apple's are.
        if read.beacons.count > 0 {
            around.push(ui::description(t::beacons(read.beacons.count)).into());
        }
        if read.beacons.apple && !apple_found {
            around.push(ui::description(t::BEACONS_APPLE).into());
        }
        let searching = state.scanning.is_some().then(|| {
            row![
                ui::body(t::NEARBY)
                    .size(typography::card_title_size())
                    .font(typography::ui_semibold()),
                space::horizontal(),
                busy_line(t::SEARCHING),
            ]
            .align_y(Alignment::Center)
        });
        match searching {
            Some(head) => {
                around.insert(0, head.into());
                cards.push(self.card(None, around));
            }
            None => cards.push(self.card(Some(t::NEARBY.get()), around)),
        }
        cards
    }

    /// A paired device: its glyph, its name, its state and battery, then « Connecter » or
    /// « Déconnecter », « Renommer » and « Oublier »; the name field or the question to forget
    /// under it when asked.
    fn paired<'a>(&'a self, device: &'a Device) -> Element<'a, Message> {
        let state = &self.bluetooth;
        let busy = state.busy.as_deref() == Some(device.path.as_str());
        let line = if busy {
            String::new()
        } else {
            let line = words::device_line(device.connected, device.battery);
            // How sound goes to a headset (lot PH-04c): « Haute qualité (AAC) », « Appel (mSBC) ».
            let line = match device.connected {
                true => words::with_link(line, link(&state.links, &device.path)),
                false => line,
            };
            // The phone the dynamic lock watches says so (lot DL-05): its link is kept.
            let watched = self.settings.dynamic_lock.phone_watched();
            match watched.is_some() && watched == Address::of_path(&device.path) {
                true if line.is_empty() => dl::WATCHED.get().to_owned(),
                true => format!("{line} · {}", dl::WATCHED.get()),
                false => line,
            }
        };
        let path = device.path.clone();
        let action = if device.connected {
            t::DISCONNECT
        } else {
            t::CONNECT
        };
        let free = state.busy.is_none();
        let buttons = row![
            ui::secondary_button(action.get(), free.then(|| bt(Msg::Device(path.clone())))),
            ui::secondary_button(t::RENAME.get(), Some(bt(Msg::Rename(path.clone())))),
            ui::secondary_button(t::FORGET.get(), Some(bt(Msg::Forget(path.clone())))),
        ]
        .spacing(metrics::GAP_TIGHT * 3.0);
        // Earbuds the service talks to are earbuds, whatever BlueZ calls them (lot PH-04b).
        let glyph = match state.earbuds(&device.path) {
            Some(_) => Glyph::Earbuds,
            None => glyph(device.kind),
        };
        let mut lines = column![device_head(glyph, device, line)].spacing(metrics::GAP_ICON);
        // Earbuds the session service talks to (lot EB-04b): their batteries and mode.
        if device.connected
            && let Some(earbuds) = self.earbuds(device)
        {
            lines = lines.push(earbuds);
        }
        lines = lines.push(buttons);
        // Its address, to read and to copy (lot UX-33b).
        if let Some(address) = Address::of_path(&device.path) {
            lines = lines.push(Self::copy_line(
                t::BLUETOOTH_ADDRESS.get(),
                address.to_string(),
            ));
        }
        if busy {
            lines = lines.push(busy_line(words::CONNECTING.get()));
        }
        if let Some((renamed, name)) = &state.renaming
            && *renamed == device.path
        {
            let field = ui::text_field(t::DEVICE_NAME.get(), name, Some(|n| bt(Msg::Name(n))))
                .on_submit(bt(Msg::ConfirmRename(true)))
                .width(Length::Fill);
            lines = lines.push(
                row![
                    field,
                    ui::primary_button(t::OK.get(), Some(bt(Msg::ConfirmRename(true)))),
                    ui::secondary_button(t::CANCEL.get(), Some(bt(Msg::ConfirmRename(false)))),
                ]
                .spacing(metrics::GAP_TIGHT * 3.0)
                .align_y(Alignment::Center),
            );
        }
        if state.forgetting.as_deref() == Some(device.path.as_str()) {
            lines = lines.push(
                column![
                    ui::description(words::forget_question(&device.name)),
                    row![
                        ui::danger_button(t::FORGET.get(), Some(bt(Msg::ConfirmForget(true)))),
                        ui::secondary_button(t::CANCEL.get(), Some(bt(Msg::ConfirmForget(false)))),
                    ]
                    .spacing(metrics::GAP_TIGHT * 3.0),
                ]
                .spacing(metrics::GAP_TIGHT * 2.0),
            );
        }
        container(lines).padding([metrics::GAP_ICON, 0.0]).into()
    }

    /// The batteries of the earbuds at `device`, then « Mode d'écoute » and its modes with
    /// their full names; nothing when the service does not talk to them.
    fn earbuds<'a>(&'a self, device: &'a Device) -> Option<Element<'a, Message>> {
        let state = &self.bluetooth;
        let earbuds = state.earbuds(&device.path)?;
        let parts = parts(earbuds);
        if parts.is_empty() && earbuds.modes.is_empty() {
            return None;
        }
        let mut block = column![].spacing(metrics::GAP_ICON);
        if !parts.is_empty() {
            block = block.push(look::batteries(&parts));
        }
        if !earbuds.modes.is_empty() {
            let asked = state
                .asking
                .as_ref()
                .filter(|(path, _)| *path == device.path)
                .map(|(_, mode)| *mode);
            let current = asked.or(earbuds.mode).and_then(shown);
            let offered: Vec<look::Mode> = earbuds.modes.iter().filter_map(|m| shown(*m)).collect();
            let path = device.path.clone();
            let choose = move |mode: look::Mode| bt(Msg::Mode(path.clone(), mode));
            block = block.push(
                column![
                    ui::description(look::LISTENING_MODE.get()),
                    look::modes(&offered, current, false, choose),
                ]
                .spacing(metrics::GAP_TIGHT * 2.0),
            );
        }
        if state.mode_failed.as_deref() == Some(device.path.as_str()) {
            block = block.push(error_line(look::MODE_FAILED.get()));
        }
        Some(block.into())
    }

    /// « Batteries » (lot PH-03): every connected device's level, as the bar's popup, and
    /// « Prévenir quand un appareil est presque vide », which the bar reads live.
    fn batteries_card(&self, width: f32) -> Element<'_, Message> {
        let devices = &self.bluetooth.batteries;
        let list: Element<'_, Message> = if devices.is_empty() {
            ui::description(sherlock_ui::earbuds::BATTERIES_NONE.get()).into()
        } else {
            let rows: Vec<sherlock_ui::earbuds::DeviceRow> = devices
                .iter()
                .map(|d| {
                    let parts: Vec<(&str, u8, bool)> = d
                        .levels
                        .iter()
                        .map(|l| (l.part.id(), l.percent, l.charging))
                        .collect();
                    sherlock_ui::earbuds::DeviceRow::of(d.kind.id(), &d.name, &parts)
                })
                .collect();
            sherlock_ui::earbuds::devices(&rows)
        };
        let switch = ui::toggle(
            self.settings.bar.low_battery,
            self.enabled(File::Bar, |on| Message::Set(Change::LowBattery(on))),
        );
        let row = self.row(
            Setting::LowBattery,
            width,
            sherlock_ui::earbuds::BATTERIES_WARN_HELP.get(),
            switch.into(),
            false,
        );
        let list = container(list).padding([metrics::GAP_ICON, 0.0]);
        self.card(
            Some(sherlock_ui::earbuds::BATTERIES.get()),
            vec![list.into(), row],
        )
    }

    /// « Mettre en pause quand tu retires un écouteur » (ADR 0073): the earbuds' service reads
    /// it at each change of wear, so the switch counts at once.
    fn earbuds_card(&self, width: f32) -> Element<'_, Message> {
        let on = self.settings.earbuds.pause_on_removal;
        let switch = ui::toggle(
            on,
            self.enabled(File::Earbuds, |on| Message::Set(Change::PauseOnRemoval(on))),
        );
        let row = self.row(
            Setting::PauseOnRemoval,
            width,
            t::PAUSE_ON_REMOVAL_HELP.get(),
            switch.into(),
            false,
        );
        self.card(None, vec![row])
    }

    /// A device around: its glyph and its name, « Appairer ».
    fn found<'a>(&'a self, device: &'a Device) -> Element<'a, Message> {
        let state = &self.bluetooth;
        let busy = state.busy.as_deref() == Some(device.path.as_str());
        let pair = state
            .busy
            .is_none()
            .then(|| bt(Msg::Device(device.path.clone())));
        let control: Element<'_, Message> = if busy {
            busy_line(words::PAIRING.get())
        } else {
            ui::secondary_button(t::PAIR.get(), pair).into()
        };
        row![
            container(device_head(glyph(device.kind), device, String::new())).width(Length::Fill),
            control,
        ]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center)
        .padding([metrics::GAP_ICON, 0.0])
        .into()
    }

    /// The agent's question while a device pairs: its code, « Confirmer » and « Annuler ».
    fn question<'a>(&'a self, read: &'a Bluetooth) -> Option<Element<'a, Message>> {
        let state = &self.bluetooth;
        let (asked, _) = state.asked.as_ref()?;
        let name = state
            .busy
            .as_deref()
            .and_then(|path| read.devices.iter().find(|d| d.path == path))
            .map_or("", |d| d.name.as_str());
        let (line, code, confirm) = match asked {
            Asked::Confirm(code) => (words::confirm_code(name), code, true),
            Asked::Type(code) => (words::type_code(name), code, true),
            Asked::Show(code) => (words::type_code(name), code, false),
        };
        let code = text(code.as_str())
            .font(typography::title())
            .size(panels::code_size());
        let mut buttons = row![].spacing(metrics::GAP_TIGHT * 3.0);
        if confirm {
            buttons = buttons.push(ui::primary_button(
                t::CONFIRM.get(),
                Some(bt(Msg::Answer(true))),
            ));
        }
        buttons = buttons.push(ui::secondary_button(
            t::CANCEL.get(),
            Some(bt(Msg::Answer(false))),
        ));
        let lines = Column::new()
            .push(ui::body(line))
            .push(code)
            .push(buttons)
            .spacing(metrics::GAP_ICON);
        Some(self.card(None, vec![lines.into()]))
    }
}

/// The link of the device at `path`, as the panels' texts name it.
pub(crate) fn link(
    links: &[system_services::audio::Link],
    path: &str,
) -> Option<(words::Link, Option<&'static str>)> {
    use system_services::audio::Profile;
    let link = system_services::audio::link_of(links, path)?;
    let kind = match link.profile {
        Profile::Listening => words::Link::Listening,
        Profile::Call => words::Link::Call,
        Profile::LeAudio => words::Link::LeAudio,
    };
    Some((kind, link.codec))
}

/// The glyph of a kind of device, its name (« … » when too long) and `line` under it.
fn device_head<'a>(glyph: Glyph, device: &'a Device, line: String) -> Element<'a, Message> {
    let p = color::palette();
    let mut texts = column![ellipsis(device.name.as_str()).font(typography::ui_medium())];
    if !line.is_empty() {
        texts = texts.push(
            ellipsis(line)
                .size(typography::small_size())
                .color(p.text_secondary),
        );
    }
    row![
        panels::glyph(glyph, p.text_secondary),
        texts.width(Length::Fill)
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center)
    .into()
}

/// The parts whose battery is known, in the order they show.
fn parts(state: &earbuds::State) -> Vec<(look::Part, u8, bool)> {
    state
        .batteries
        .known()
        .filter_map(|(id, b)| Some((look::Part::from_id(id)?, b.level, b.charging)))
        .collect()
}

/// The same mode, as the screen names it (the earbuds' bus gives both their names).
fn shown(mode: earbuds::Mode) -> Option<look::Mode> {
    look::Mode::from_id(mode.id())
}

/// The glyph of a kind of device, as in the bar and the batteries' list (lot PH-04b).
fn glyph(kind: Kind) -> Glyph {
    look::glyph_of(system_services::batteries::Kind::of_bluetooth(kind).id())
}

/// A device with the key of its row: its BlueZ path.
fn keyed(device: &Device) -> (&String, &Device) {
    (&device.path, device)
}
