//! The Sound page: the output and the microphone to use, each with its volume, and whether the
//! applications may change the microphone's level (lot Q-296); the desktop's sounds, their
//! theme and each event (lot PZ-12, `sounds.conf`).

use iced::widget::{Column, container, row};
use iced::{Alignment, Element};
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};
use sherlock_ui::metrics;
use system_services::audio::Device;

use desktop_config::earbuds::CallMicrophone;

use crate::app::{self, App, Message, Sound};
use crate::search::Setting;
use crate::settings::File;
use crate::sound::{Change, Side};

impl App {
    pub(crate) fn sound(&self, width: f32) -> Vec<Element<'_, Message>> {
        let audio = match &self.sound {
            Sound::Ready(audio) => audio,
            Sound::Loading | Sound::Unavailable => {
                let note = match self.sound {
                    Sound::Loading => t::SOUND_LOADING,
                    _ => t::SOUND_UNAVAILABLE,
                };
                let note = container(ui::description(note)).padding([metrics::GAP_ICON, 0.0]);
                return vec![
                    self.card(None, vec![note.into()]),
                    self.desktop_sounds(width),
                ];
            }
        };
        vec![
            self.side(width, Device::Output, &audio.output),
            self.side(width, Device::Microphone, &audio.input),
            self.call_microphone(width, &audio.input),
            self.desktop_sounds(width),
        ]
    }

    /// « Sons du bureau » (lot PZ-12): on or off (off by default, the desktop as it was), the
    /// theme and « Écouter », then each event, waiting for the sounds to be on.
    fn desktop_sounds(&self, width: f32) -> Element<'_, Message> {
        use desktop_config::sounds::Event;
        let sounds = &self.settings.sounds;
        let on = ui::toggle(
            sounds.enabled,
            self.enabled(File::Sounds, |on| {
                Message::Set(app::Change::DesktopSounds(on))
            }),
        );
        let mut themes: Vec<SoundChoice> = std::iter::once(SoundChoice(None))
            .chain(
                installed_sound_themes()
                    .iter()
                    .map(|name| SoundChoice(Some(app::intern_name(name)))),
            )
            .collect();
        let chosen = SoundChoice(sounds.theme.as_deref().map(app::intern_name));
        if !themes.contains(&chosen) {
            themes.push(chosen);
        }
        let can = self.can_change(File::Sounds);
        let menu: Element<'_, Message> = match can {
            true => self.dropdown(
                themes,
                Some(chosen),
                |choice| Message::Set(app::Change::SoundTheme(choice.0)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(chosen.to_string()).into(),
        };
        let listen = ui::secondary_button(t::SOUND_TRY.get(), Some(Message::TrySound));
        let theme = row![listen, menu]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        let mut rows = vec![
            self.row(
                Setting::DesktopSounds,
                width,
                t::DESKTOP_SOUNDS_HELP.get(),
                on.into(),
                false,
            ),
            self.row(
                Setting::SoundTheme,
                width,
                t::SOUND_THEME_HELP.get(),
                theme.into(),
                false,
            ),
        ];
        for event in Event::ALL {
            let (help, change): (_, fn(bool) -> Message) = match event {
                Event::Notification => (t::SOUND_NOTIFICATION_HELP, |on| {
                    Message::Set(app::Change::SoundEvent(Event::Notification, on))
                }),
                Event::Volume => (t::SOUND_VOLUME_HELP, |on| {
                    Message::Set(app::Change::SoundEvent(Event::Volume, on))
                }),
                Event::Screenshot => (t::SOUND_SCREENSHOT_HELP, |on| {
                    Message::Set(app::Change::SoundEvent(Event::Screenshot, on))
                }),
                Event::Trash => (t::SOUND_TRASH_HELP, |on| {
                    Message::Set(app::Change::SoundEvent(Event::Trash, on))
                }),
            };
            let toggle = ui::toggle(
                *sounds.event(event),
                self.enabled(File::Sounds, change)
                    .filter(|_| sounds.enabled),
            );
            rows.push(self.row(
                Setting::SoundEvent(event),
                width,
                help.get(),
                toggle.into(),
                false,
            ));
        }
        self.card(None, rows)
    }

    /// « Micro pour les appels » (ADR 0073, lot EB-06): the computer's microphone, which keeps
    /// Bluetooth earbuds in listening quality, or the earbuds'. Without a microphone of the
    /// computer, no choice: why is said. The earbuds' service applies it (`earbuds.conf`).
    fn call_microphone<'a>(&'a self, width: f32, input: &'a Side) -> Element<'a, Message> {
        let own = input
            .devices
            .iter()
            .any(|endpoint| !endpoint.name.starts_with("bluez_"));
        if !own {
            let note = container(ui::description(t::CALL_MICROPHONE_NONE))
                .padding([metrics::GAP_ICON, 0.0]);
            return self.card(Some(t::CALL_MICROPHONE.get()), vec![note.into()]);
        }
        let current = self.settings.earbuds.call_microphone;
        let choose = |choice| self.message(app::Change::CallMicrophone(choice));
        let control = ui::segmented(vec![
            (
                t::CALL_MICROPHONE_COMPUTER.get(),
                current == CallMicrophone::Computer,
                choose(CallMicrophone::Computer),
            ),
            (
                t::CALL_MICROPHONE_EARBUDS.get(),
                current == CallMicrophone::Earbuds,
                choose(CallMicrophone::Earbuds),
            ),
        ]);
        let row = self.row(
            Setting::CallMicrophone,
            width,
            t::CALL_MICROPHONE_HELP.get(),
            control,
            true,
        );
        self.card(None, vec![row])
    }

    /// The card of one direction: its devices to choose from, then its volume.
    fn side<'a>(&'a self, width: f32, device: Device, side: &'a Side) -> Element<'a, Message> {
        let (title, which, help, volume) = match device {
            Device::Output => (
                t::OUTPUT,
                Setting::OutputDevice,
                t::OUTPUT_DEVICE_HELP,
                Setting::OutputVolume,
            ),
            Device::Microphone => (
                t::INPUT,
                Setting::InputDevice,
                t::INPUT_DEVICE_HELP,
                Setting::InputVolume,
            ),
        };
        if side.devices.is_empty() {
            let none = container(ui::description(t::NO_DEVICE)).padding([metrics::GAP_ICON, 0.0]);
            return self.card(Some(title.get()), vec![none.into()]);
        }
        let choices = side.devices.iter().map(|endpoint| {
            let chosen = endpoint.name == side.default;
            let choose = Change::Default(device, endpoint.name.clone());
            ui::radio(
                &endpoint.description,
                chosen,
                Some(Message::SetSound(choose)),
            )
            .into()
        });
        let choices = Column::with_children(choices).spacing(metrics::GAP_TIGHT);
        let slider = match device {
            Device::Output => ui::slider(
                side.volume,
                Some(|v| Message::SetSound(Change::Volume(Device::Output, v))),
            ),
            Device::Microphone => ui::slider(
                side.volume,
                Some(|v| Message::SetSound(Change::Volume(Device::Microphone, v))),
            ),
        };
        let mut rows = vec![
            self.row(which, width, help.get(), choices.into(), true),
            self.row(volume, width, t::VOLUME_HELP.get(), slider, true),
        ];
        // The applications kept off the microphone's level (lot Q-296).
        if device == Device::Microphone {
            let guard = ui::toggle(
                self.microphone_guard,
                Some(Message::MicrophoneGuard as fn(bool) -> Message),
            );
            rows.push(self.row(
                Setting::MicrophoneGuard,
                width,
                t::MICROPHONE_GUARD_HELP.get(),
                guard.into(),
                false,
            ));
        }
        self.card(Some(title.get()), rows)
    }
}

/// A sound theme in the dropdown: SherlockOS's (`None`) or an installed one (lot PZ-12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundChoice(pub Option<&'static str>);

impl std::fmt::Display for SoundChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.unwrap_or(t::SOUND_THEME_HOUSE.get()))
    }
}

/// The sound themes installed but SherlockOS's, read once.
fn installed_sound_themes() -> &'static [String] {
    static FOUND: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        let dirs = desktop_config::sounds::sound_dirs(|key| std::env::var_os(key));
        let mut names = desktop_config::sounds::installed_themes(&dirs);
        names.retain(|name| name != desktop_config::sounds::HOUSE_THEME);
        names
    })
}
