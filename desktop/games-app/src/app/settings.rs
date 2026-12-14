//! « Paramètres » of the game mode (lot J-59, `crate::settings`): opened, read every second
//! while it shows, driven by the controller, and what its rows ask done off the interface
//! thread. From « Menu » it covers the interface; from « Accès rapide » it shows in that
//! surface, over a game too, and B on its sections gives the panel back.

use std::time::Instant;

use iced::Task;
use sherlock_ui::games_settings::text as t;
use system_services::audio::{Device, Mixer, Pactl};
use system_services::machine::Machine;
use system_services::network::{self, Network, Outcome};

use super::{App, Message};
use crate::focus::Direction;
use crate::input::Input;
use crate::notice::{self, Failure};
use crate::osk::{self, Keyboard};
use crate::pad::Press;
use crate::settings::{self, Ask, Item, Origin, Section, Settings};

/// The vibration that tells which controller is which: half a second, both motors.
const IDENTIFY: (u16, u16, u16) = (500, 48_000, 24_000);

/// What a change of the page came to.
#[derive(Debug, Clone)]
pub enum Done {
    /// Nothing to say: the page is read again.
    Quiet,
    /// A sentence under the rows.
    Said(String),
    /// A network joined, or not, by its name.
    Joined(Network, Outcome),
    Failed(Failure),
}

impl App {
    /// Whether « Paramètres » takes the presses: opened from « Menu » and « Accès rapide »
    /// closed, or opened from « Accès rapide » while it is open.
    pub fn settings_active(&self) -> bool {
        match &self.settings {
            Some(s) if s.from == Origin::Quick => self.menu.is_some(),
            Some(_) => self.menu.is_none(),
            None => false,
        }
    }

    /// The page opened on `section`'s rows, or on the sections; read at once.
    pub(crate) fn open_settings(
        &mut self,
        from: Origin,
        section: Option<Section>,
    ) -> Task<Message> {
        let mut page = Settings::new(from, section);
        page.pads = self.pads_listed();
        page.status = self.settings.take().map(|s| s.status).unwrap_or_default();
        // Opened on a section (« Plus de réglages »): on its rows.
        if let Some(section) = section {
            page.show(section);
            page.pane = crate::settings::Pane::Rows;
        }
        self.settings = Some(page);
        self.hold = None;
        self.motion.screen_changed();
        self.read_settings()
    }

    /// The controllers plugged in, by their event device and name.
    fn pads_listed(&self) -> Vec<(String, String)> {
        self.controllers
            .iter()
            .map(|c| (c.device.clone(), c.name.clone()))
            .collect()
    }

    /// What the page shows, read off the interface thread.
    pub(crate) fn read_settings(&self) -> Task<Message> {
        if self.settings.is_none() {
            return Task::none();
        }
        let home = self.quick_places.as_ref().map(|p| p.home.clone());
        Task::perform(
            async move { Box::new(settings::read(home).await) },
            Message::SettingsRead,
        )
    }

    /// The page read: the focus kept on its row.
    pub(crate) fn settings_read(&mut self, status: settings::Status) {
        let pads = self.pads_listed();
        if let Some(page) = &mut self.settings {
            page.pads = pads;
            page.read(status);
        }
    }

    /// The page closed: back to « Menu » on its row, or to « Accès rapide ».
    pub(crate) fn close_settings(&mut self) -> Task<Message> {
        let Some(page) = self.settings.take() else {
            return Task::none();
        };
        self.hold = None;
        self.motion.panel_opened();
        match page.from {
            Origin::Menu => {
                let open = self.open_accounts();
                let row = self.account_targets().iter().position(|row| {
                    row.first() == Some(&super::Target::Account(super::accounts::Action::Settings))
                });
                if let Some(row) = row {
                    self.focus = crate::focus::Focus::at(row, 0);
                }
                open
            }
            Origin::Quick => Task::none(),
        }
    }

    /// A press while the page takes them.
    pub(crate) fn settings_press(&mut self, press: Press) -> Task<Message> {
        let physical = self.input.now == Input::Keyboard;
        let Some(page) = &mut self.settings else {
            return Task::none();
        };
        if let Some((keyboard, network)) = &mut page.keyboard {
            let outcome = match press {
                Press::Move(direction) => {
                    keyboard.focus = keyboard.focus.moved(&Keyboard::rows(), direction);
                    return Task::none();
                }
                // A physical keyboard types the password: Enter joins.
                Press::Select if physical => osk::Outcome::Done,
                Press::Select => match keyboard.key(keyboard.focus) {
                    Some(key) => keyboard.press(key),
                    None => osk::Outcome::Typed,
                },
                Press::Options | Press::Erase => keyboard.press(osk::Key::Backspace),
                Press::Search => keyboard.press(osk::Key::Space),
                Press::Menu => osk::Outcome::Done,
                Press::Back => {
                    page.keyboard = None;
                    return Task::none();
                }
                _ => osk::Outcome::Typed,
            };
            if outcome == osk::Outcome::Done {
                let (password, network) = (keyboard.text.clone(), network.clone());
                page.keyboard = None;
                return self.join(network, Some(password));
            }
            return Task::none();
        }
        let ask = match press {
            Press::Move(direction) => {
                let ask = page.moved(direction);
                self.motion.focus_moved();
                return Task::batch([self.settings_ask(ask), self.settings_scroll()]);
            }
            Press::Select if page.holds() => {
                if self.hold.is_none() {
                    self.hold = Some(Instant::now());
                    self.motion.now = Instant::now();
                }
                Ask::Nothing
            }
            Press::Select => page.select(),
            Press::Back | Press::Erase => page.back(),
            Press::Previous | Press::Next => {
                page.next_section(press == Press::Next);
                self.motion.focus_moved();
                Ask::Nothing
            }
            Press::Menu => Ask::Close,
            _ => Ask::Nothing,
        };
        self.settings_ask(ask)
    }

    /// The rows scrolled so that the focused one shows: as far down as it is in them.
    fn settings_scroll(&self) -> Task<Message> {
        let Some(page) = &self.settings else {
            return Task::none();
        };
        let rows = page.rows().len().saturating_sub(1).max(1);
        let y = page.row.min(rows) as f32 / rows as f32;
        iced::widget::operation::snap_to(
            crate::view::SETTINGS_LIST,
            iced::widget::scrollable::RelativeOffset { x: 0.0, y },
        )
    }

    /// A row clicked, or its value moved by the pointer (`up`).
    pub(crate) fn settings_at(&mut self, item: Item, up: Option<bool>) -> Task<Message> {
        let Some(page) = &mut self.settings else {
            return Task::none();
        };
        page.keyboard = None;
        page.point(&item);
        let ask = match up {
            Some(up) => page.moved(if up {
                Direction::Right
            } else {
                Direction::Left
            }),
            // Held with the pointer, from its press to its release.
            None if page.holds() => {
                if self.hold.is_none() {
                    self.hold = Some(Instant::now());
                    self.motion.now = Instant::now();
                }
                Ask::Nothing
            }
            None => page.select(),
        };
        self.settings_ask(ask)
    }

    /// Does what the page asked.
    fn settings_ask(&mut self, ask: Ask) -> Task<Message> {
        let Some(page) = &mut self.settings else {
            return Task::none();
        };
        match ask {
            Ask::Nothing | Ask::Hold => Task::none(),
            Ask::Close => self.close_settings(),
            Ask::Join(network, true) => {
                page.line = None;
                page.keyboard = Some((Keyboard::new("", true), network));
                Task::none()
            }
            Ask::Join(network, false) => self.join(network, None),
            Ask::Enterprise(ssid) => {
                page.line = Some(sherlock_ui::t!(
                    "games-settings-enterprise-line",
                    network = ssid.as_str()
                ));
                Task::none()
            }
            Ask::Portal(portal) => self.open_portal(&portal.page),
            Ask::Rumble(device) => {
                crate::pad::rumble(Some(&device), IDENTIFY.0, IDENTIFY.1, IDENTIFY.2);
                Task::none()
            }
            Ask::Pair => {
                let _ = self.close_settings();
                let _ = self.close_accounts();
                self.account_menu = None;
                let open = self.open_controllers();
                Task::batch([open, self.pick(super::controllers::Pick::Open)])
            }
            Ask::FirstSteps => {
                let _ = self.close_settings();
                self.account_action(super::accounts::Action::FirstSteps)
            }
            Ask::Sleep => {
                let _ = self.close_settings();
                self.account_menu = None;
                self.machine_now(Machine::Sleep, Failure::Sleep)
            }
            change => settings_task(change),
        }
    }

    /// Joins `network`, the page saying so until it is joined.
    fn join(&mut self, network: Network, password: Option<String>) -> Task<Message> {
        if let Some(page) = &mut self.settings {
            page.line = Some(t::JOINING.get().to_owned());
        }
        Task::perform(
            async move {
                let joined = crate::quick::join(network.clone(), password).await;
                match joined {
                    Ok(outcome) => Done::Joined(network, outcome),
                    Err(failure) => Done::Failed(failure),
                }
            },
            Message::SettingsDone,
        )
    }

    /// A change of the page done: said under its rows, the password asked again when it was
    /// refused, the page read again.
    pub(crate) fn settings_done(&mut self, done: Done) -> Task<Message> {
        let read = self.read_settings();
        let Some(page) = &mut self.settings else {
            return read;
        };
        page.line = match done {
            Done::Quiet => None,
            Done::Said(words) => Some(words),
            Done::Joined(network, Outcome::Joined) => Some(sherlock_ui::t!(
                "games-settings-joined",
                network = network.ssid.as_str()
            )),
            Done::Joined(network, Outcome::WrongPassword) => {
                let words = Failure::WrongPassword(network.ssid.clone()).sentence();
                page.keyboard = Some((Keyboard::new("", true), network));
                Some(words)
            }
            Done::Joined(_, _) => Some(sherlock_ui::games::text::NOT_JOINED.get().to_owned()),
            Done::Failed(failure) => Some(failure.sentence()),
        };
        read
    }

    /// « Redémarrer » or « Éteindre » held to its end.
    pub(crate) fn settings_held(&mut self) -> Task<Message> {
        let item = self.settings.as_ref().and_then(Settings::focused);
        let (machine, failure) = match item {
            Some(Item::Restart) => (Machine::Reboot, Failure::Restart),
            Some(Item::PowerOff) => (Machine::PowerOff, Failure::PowerOff),
            _ => return Task::none(),
        };
        self.settings = None;
        self.account_menu = None;
        self.machine_now(machine, failure)
    }

    /// The login page of a captive portal, in the browser: a window of the game mode, which
    /// « Fenêtres » of « Accès rapide » brings back. The page closes, so that the window shows.
    pub(crate) fn open_portal(&mut self, page: &str) -> Task<Message> {
        let Some(program) = self
            .quick_places
            .as_ref()
            .and_then(|p| p.program(crate::quick::BROWSER))
        else {
            return self.fail(Failure::Portal);
        };
        let opened = super::run(program, vec![page.to_owned()], Failure::Portal);
        let close = match self.settings.as_ref().map(|s| s.from) {
            Some(Origin::Quick) => {
                self.settings = None;
                self.toggle_quick()
            }
            Some(Origin::Menu) => {
                self.settings = None;
                Task::none()
            }
            None => Task::none(),
        };
        let said = self.say(t::PORTAL_OPENED.get().to_owned());
        Task::batch([opened, close, said])
    }
}

/// A change of the system, off the interface thread; its failure said in words, the raw error
/// in the journal (issue #872).
fn settings_task(ask: Ask) -> Task<Message> {
    let failure = match ask {
        Ask::Wifi(_) | Ask::Forget(_) => Failure::NetworkManager,
        Ask::Brightness(_) => Failure::Brightness,
        Ask::Profile(_) => Failure::Power,
        _ => Failure::Sound,
    };
    let forgetting = matches!(ask, Ask::Forget(_));
    Task::perform(
        async move {
            match change(ask).await {
                Ok(()) if forgetting => Done::Said(t::FORGOTTEN.get().to_owned()),
                Ok(()) => Done::Quiet,
                Err(error) if forgetting => {
                    tracing::warn!(%error, "the network is not forgotten");
                    Done::Said(t::FORGET_FAILED.get().to_owned())
                }
                Err(error) => Done::Failed(notice::failed(failure, &error)),
            }
        },
        Message::SettingsDone,
    )
}

async fn change(ask: Ask) -> Result<(), String> {
    let failed = |e: system_services::Problem| e.to_string();
    let pactl = Pactl::default();
    let bus = || async {
        system_services::bus::system_for_actions()
            .await
            .map_err(|e| e.to_string())
    };
    match ask {
        Ask::Wifi(on) => network::enable(&bus().await?, on).await.map_err(failed),
        Ask::Forget(ssid) => network::forget(&bus().await?, &ssid).await.map_err(failed),
        Ask::Volume(percent) => Mixer::find().set_volume(u16::from(percent)).map_err(failed),
        Ask::Mute(muted) => Mixer::find().mute(Device::Output, muted).map_err(failed),
        Ask::Output(name) => pactl
            .set_default_moving(Device::Output, &name)
            .map_err(failed),
        Ask::MicrophoneVolume(percent) => {
            pactl.mute(Device::Microphone, false).map_err(failed)?;
            pactl
                .set_volume_of(Device::Microphone, percent)
                .map_err(failed)
        }
        Ask::MicrophoneMute(muted) => pactl.mute(Device::Microphone, muted).map_err(failed),
        Ask::Input(name) => pactl
            .set_default_moving(Device::Microphone, &name)
            .map_err(failed),
        Ask::Brightness(percent) => {
            use system_services::backlight;
            let light = backlight::find(std::path::Path::new(backlight::SYSFS)).map_err(failed)?;
            backlight::set(&bus().await?, &light, percent)
                .await
                .map_err(failed)
        }
        Ask::Profile(profile) => {
            use system_services::power;
            let bus = bus().await?;
            let state = power::read(&bus).await.map_err(failed)?;
            power::choose(&bus, &state, profile).await.map_err(failed)
        }
        _ => Ok(()),
    }
}
