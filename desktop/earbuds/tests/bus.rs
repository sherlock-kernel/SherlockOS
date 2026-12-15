//! The entries on the session bus (lot EB-03b): `org.sherlockos.Earbuds` served on a private bus,
//! read and asked by a client as the bar and Control Room will. Every device is fictitious.

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod common;

#[cfg(test)]
mod tests {
    use std::sync::PoisonError;

    use earbuds::bus::{self, Entry, Service};
    use earbuds::model::{Battery, Mode, State};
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
        assert_eq!(asked.try_recv(), Ok(Mode::NoiseCancellation));
        // Not offered, unknown device: refused, nothing sent.
        assert!(zbus::block_on(bus::set_mode(&client, DEVICE, Mode::Adaptive)).is_err());
        assert!(zbus::block_on(bus::set_mode(&client, "/nothing", Mode::Off)).is_err());
        assert!(asked.try_recv().is_err());

        // The device gone: its modes can no longer be asked.
        assert!(shared.lock().unwrap().remove(DEVICE));
        assert!(zbus::block_on(bus::devices(&client)).unwrap().is_empty());
        assert!(zbus::block_on(bus::set_mode(&client, DEVICE, Mode::Off)).is_err());
    }
}
