//! The entries on the session bus (lot EB-03b): `org.sherlockos.Earbuds` served on a private bus,
//! read and asked by a client as the bar and Control Room will. Every device is fictitious.

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod common;

#[cfg(test)]
mod tests {
    use std::sync::PoisonError;

    use earbuds::bus::{self, Entry, Service};
    use earbuds::driver::Command;
    use earbuds::model::{Battery, HoldAction, Mode, ModeSet, Setting, Settings, State, Step};
    use futures::StreamExt;

    use super::common::Bus;

    const DEVICE: &str = "/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5";

    #[test]
    fn entries_are_read_and_modes_go_to_their_device() {
        let bus = Bus::start("bus");
        let server = bus.connect();
        let client = bus.connect();
        // Not served yet: no earbuds, no error.
        assert!(zbus::block_on(bus::devices(&client)).unwrap().is_empty());
        let mut signals = zbus::block_on(bus::changes(&client)).unwrap();

        let shared = bus::Shared::default();
        let (commands, asked) = std::sync::mpsc::channel();
        {
            let mut published = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let mut state = State::default();
            state.batteries.left = Battery::new(64, true);
            state.confirm_mode(Mode::Transparency, &[Mode::Off, Mode::NoiseCancellation]);
            assert!(published.put(Entry::of(DEVICE, bus::APPLE, &state)));
            assert!(!published.put(Entry::of(DEVICE, bus::APPLE, &state)));
            published.commands(DEVICE, commands);
        }
        zbus::block_on(async {
            server
                .object_server()
                .at(bus::PATH, Service(shared.clone()))
                .await
                .unwrap();
            server.request_name(bus::NAME).await.unwrap();
        });
        // The service's arrival is heard.
        assert!(zbus::block_on(signals.next()).is_some());

        let entries = zbus::block_on(bus::devices(&client)).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].state().batteries.left, Battery::new(64, true));
        assert_eq!(entries[0].state().mode, Some(Mode::Transparency));

        zbus::block_on(bus::set_mode(&client, DEVICE, Mode::NoiseCancellation)).unwrap();
        assert_eq!(asked.try_recv(), Ok(Command::Mode(Mode::NoiseCancellation)));
        // Not offered, unknown device: refused, nothing sent.
        assert!(zbus::block_on(bus::set_mode(&client, DEVICE, Mode::Adaptive)).is_err());
        assert!(zbus::block_on(bus::set_mode(&client, "/nothing", Mode::Off)).is_err());
        assert!(asked.try_recv().is_err());

        // The device gone: its modes can no longer be asked.
        assert!(shared.lock().unwrap().remove(DEVICE));
        assert!(zbus::block_on(bus::devices(&client)).unwrap().is_empty());
        assert!(zbus::block_on(bus::set_mode(&client, DEVICE, Mode::Off)).is_err());
    }

    /// Lot PH-04d: AirPods' own settings read beside the entries, and asked of their device;
    /// an unknown key, a value out of bounds, a device unknown or gone refused with nothing sent.
    #[test]
    fn settings_are_read_and_go_to_their_device() {
        let bus = Bus::start("settings");
        let server = bus.connect();
        let client = bus.connect();
        // Not served yet: no settings, no error.
        assert!(zbus::block_on(bus::settings(&client)).unwrap().is_empty());

        let shared = bus::Shared::default();
        let (commands, asked) = std::sync::mpsc::channel();
        let reported = Settings {
            ear_detection: Some(true),
            press_speed: Some(Step::Default),
            long_press: ModeSet::from_bits(0x06),
            hold_actions: Some((HoldAction::NoiseControl, HoldAction::NoiseControl)),
            ..Settings::default()
        };
        {
            let mut published = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let mut state = State::default();
            state.confirm_mode(
                Mode::Transparency,
                &[Mode::Off, Mode::NoiseCancellation, Mode::Transparency],
            );
            assert!(published.put(Entry::of(DEVICE, bus::APPLE, &state)));
            assert!(published.put_settings(DEVICE, reported));
            assert!(!published.put_settings(DEVICE, reported));
            published.commands(DEVICE, commands);
        }
        zbus::block_on(async {
            server
                .object_server()
                .at(bus::PATH, Service(shared.clone()))
                .await
                .unwrap();
            server.request_name(bus::NAME).await.unwrap();
        });
        let settings = zbus::block_on(bus::settings(&client)).unwrap();
        assert_eq!(settings, vec![(String::from(DEVICE), reported)]);
        // `Devices()` is what it was.
        let entries = zbus::block_on(bus::devices(&client)).unwrap();
        assert_eq!(entries[0].mode, "transparency");

        let set =
            |key: &str, value: u32| zbus::block_on(bus::set_setting(&client, DEVICE, key, value));
        set(bus::keys::EAR_DETECTION, 0).unwrap();
        set(bus::keys::HOLD_DURATION, 2).unwrap();
        set(bus::keys::LONG_PRESS_MODES, 0x07).unwrap();
        set(bus::keys::HOLD_RIGHT, 1).unwrap();
        let sent: Vec<Command> = asked.try_iter().collect();
        assert_eq!(
            sent,
            vec![
                Command::Setting(Setting::EarDetection(false)),
                Command::Setting(Setting::HoldDuration(Step::Most)),
                Command::Setting(Setting::LongPress(ModeSet::of(&[
                    Mode::Off,
                    Mode::NoiseCancellation,
                    Mode::Transparency,
                ]))),
                Command::Setting(Setting::HoldActions {
                    left: HoldAction::NoiseControl,
                    right: HoldAction::Siri,
                }),
            ]
        );
        // Refused, nothing sent: an unknown key, values out of bounds, one mode only, a mode
        // not offered, conversation awareness never reported, a device unknown.
        assert!(set("volume", 1).is_err());
        assert!(set(bus::keys::EAR_DETECTION, 2).is_err());
        assert!(set(bus::keys::PRESS_SPEED, 3).is_err());
        assert!(set(bus::keys::LONG_PRESS_MODES, 0x02).is_err());
        assert!(set(bus::keys::LONG_PRESS_MODES, 0x0A).is_err());
        assert!(set(bus::keys::CONVERSATION_AWARENESS, 1).is_err());
        assert!(
            zbus::block_on(bus::set_setting(
                &client,
                "/nothing",
                bus::keys::EAR_DETECTION,
                1
            ))
            .is_err()
        );
        assert!(asked.try_recv().is_err());

        // The device gone: no settings, none asked.
        assert!(shared.lock().unwrap().remove(DEVICE));
        assert!(zbus::block_on(bus::settings(&client)).unwrap().is_empty());
        assert!(set(bus::keys::EAR_DETECTION, 1).is_err());
    }
}
