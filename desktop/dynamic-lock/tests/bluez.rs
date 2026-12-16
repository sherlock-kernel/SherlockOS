//! The BlueZ watcher against a fake BlueZ on a private bus: the phone found by its address, its
//! link going and its reason, the adapter turned off. Every device is fictitious.

#[cfg(test)]
mod common;

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::{self, Receiver};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use desktop_config::dynamic_lock::Address;
    use dynamic_lock::bluez::{self, Phone, Seen};
    use dynamic_lock::presence::{Adapter as Power, Lost};
    use zbus::object_server::SignalEmitter;

    use crate::common::Bus;

    const ADAPTER: &str = "/org/bluez/hci0";
    const PHONE_PATH: &str = "/org/bluez/hci0/dev_00_11_22_AA_BB_CC";
    const PHONE: Address = Address([0x00, 0x11, 0x22, 0xAA, 0xBB, 0xCC]);

    struct Adapter {
        powered: bool,
    }

    #[zbus::interface(name = "org.bluez.Adapter1")]
    impl Adapter {
        #[zbus(property)]
        fn powered(&self) -> bool {
            self.powered
        }
    }

    struct Handset {
        connected: bool,
    }

    #[zbus::interface(name = "org.bluez.Device1")]
    impl Handset {
        #[zbus(property)]
        fn name(&self) -> String {
            String::from("Téléphone de test")
        }

        #[zbus(property)]
        fn icon(&self) -> String {
            String::from("phone")
        }

        #[zbus(property)]
        fn paired(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn connected(&self) -> bool {
            self.connected
        }

        #[zbus(signal)]
        async fn disconnected(
            emitter: &SignalEmitter<'_>,
            reason: &str,
            message: &str,
        ) -> zbus::Result<()>;
    }

    fn bluez(bus: &mut Bus) -> zbus::blocking::Connection {
        let connection = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .serve_at("/", zbus::fdo::ObjectManager)
            .unwrap()
            .serve_at(ADAPTER, Adapter { powered: true })
            .unwrap()
            .serve_at(PHONE_PATH, Handset { connected: true })
            .unwrap()
            .build()
            .unwrap();
        connection.request_name("org.bluez").unwrap();
        bus.served.push(connection.clone());
        connection
    }

    fn next(seen: &Receiver<Seen>) -> Seen {
        seen.recv_timeout(Duration::from_secs(10))
            .expect("the watcher said nothing")
    }

    fn watch(bus: &Bus, held: bool) -> Receiver<Seen> {
        let (sender, seen) = mpsc::channel();
        bluez::watch(
            bus.connect(),
            Arc::new(Mutex::new(Some(PHONE))),
            Arc::new(AtomicBool::new(held)),
            sender,
        );
        seen
    }

    #[test]
    fn the_phone_is_seen_then_its_link_ends_with_its_reason() {
        let mut bus = Bus::start("bluez-reason");
        let served = bluez(&mut bus);
        let seen = watch(&bus, true);
        assert_eq!(
            next(&seen),
            Seen::Phone(Phone {
                adapter: Power::Ready,
                index: Some(0),
                path: Some(PHONE_PATH.to_owned()),
                paired: true,
                connected: true,
            })
        );
        // Out of range: BlueZ's reason, then the property.
        let server = served.object_server();
        let phone = server.interface::<_, Handset>(PHONE_PATH).unwrap();
        zbus::block_on(Handset::disconnected(
            phone.signal_emitter(),
            "org.bluez.Reason.Timeout",
            "Connection timeout",
        ))
        .unwrap();
        assert_eq!(next(&seen), Seen::Lost(Lost::Away));
        phone.get_mut().connected = false;
        zbus::block_on(phone.get_mut().connected_changed(phone.signal_emitter())).unwrap();
        match next(&seen) {
            Seen::Phone(phone) => assert!(!phone.connected && phone.paired),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn local_is_the_users_while_the_channel_is_held() {
        let mut bus = Bus::start("bluez-local");
        let served = bluez(&mut bus);
        let seen = watch(&bus, true);
        assert!(matches!(next(&seen), Seen::Phone(_)));
        let server = served.object_server();
        let phone = server.interface::<_, Handset>(PHONE_PATH).unwrap();
        for (reason, lost) in [
            ("org.bluez.Reason.Local", Lost::ByUser),
            ("org.bluez.Reason.Authentication", Lost::Forgotten),
            ("org.bluez.Reason.Remote", Lost::Away),
        ] {
            zbus::block_on(Handset::disconnected(phone.signal_emitter(), reason, "")).unwrap();
            assert_eq!(next(&seen), Seen::Lost(lost));
        }
    }

    #[test]
    fn the_adapter_off_and_bluez_gone() {
        let mut bus = Bus::start("bluez-off");
        let served = bluez(&mut bus);
        let seen = watch(&bus, false);
        assert!(matches!(next(&seen), Seen::Phone(_)));
        {
            let server = served.object_server();
            let adapter = server.interface::<_, Adapter>(ADAPTER).unwrap();
            adapter.get_mut().powered = false;
            zbus::block_on(adapter.get_mut().powered_changed(adapter.signal_emitter())).unwrap();
        }
        match next(&seen) {
            Seen::Phone(phone) => assert_eq!(phone.adapter, Power::Off),
            other => panic!("{other:?}"),
        }
        // BlueZ stops: its name is released, read again, the adapter is missing.
        bus.served.clear();
        drop(served);
        assert_eq!(next(&seen), Seen::Phone(Phone::missing()));
    }
}
