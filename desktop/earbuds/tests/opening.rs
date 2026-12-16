//! The case opening against a fake BlueZ and a fake notification daemon on a private bus
//! (lot EB-07b): the monitor registered, a device found becomes « Connecter », a click connects.

#[allow(clippy::unwrap_used, clippy::expect_used)]
mod common;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use zbus::message::Header;
    use zbus::object_server::SignalEmitter;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    use super::common::Bus;

    #[derive(Default)]
    struct Seen {
        monitor: Option<(String, String)>,
        notified: Vec<(String, String, Vec<String>)>,
        connected: Vec<String>,
    }

    struct Manager(Arc<Mutex<Seen>>);

    #[zbus::interface(name = "org.bluez.AdvertisementMonitorManager1")]
    impl Manager {
        fn register_monitor(&self, root: OwnedObjectPath, #[zbus(header)] header: Header<'_>) {
            let sender = header.sender().unwrap().to_string();
            self.0.lock().unwrap().monitor = Some((sender, root.to_string()));
        }
    }

    struct Device {
        seen: Arc<Mutex<Seen>>,
        path: String,
        address: String,
        data: Vec<u8>,
        paired: bool,
    }

    #[zbus::interface(name = "org.bluez.Device1")]
    impl Device {
        fn connect(&self) {
            self.seen.lock().unwrap().connected.push(self.path.clone());
        }
        #[zbus(property)]
        fn address(&self) -> String {
            self.address.clone()
        }
        #[zbus(property)]
        fn alias(&self) -> String {
            String::from("AirPods de Dorian")
        }
        #[zbus(property)]
        fn paired(&self) -> bool {
            self.paired
        }
        #[zbus(property)]
        fn connected(&self) -> bool {
            false
        }
        #[zbus(property, name = "RSSI")]
        fn rssi(&self) -> i16 {
            -70
        }
        #[zbus(property)]
        fn manufacturer_data(&self) -> HashMap<u16, OwnedValue> {
            let mut data = HashMap::new();
            if !self.data.is_empty() {
                data.insert(
                    0x004C,
                    OwnedValue::try_from(Value::from(self.data.clone())).unwrap(),
                );
            }
            data
        }
    }

    struct Notifications(Arc<Mutex<Seen>>);

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Notifications {
        #[allow(clippy::too_many_arguments)]
        fn notify(
            &self,
            _app: String,
            _replaces: u32,
            _icon: String,
            summary: String,
            body: String,
            actions: Vec<String>,
            _hints: HashMap<String, OwnedValue>,
            _timeout: i32,
        ) -> u32 {
            let mut seen = self.0.lock().unwrap();
            seen.notified.push((summary, body, actions));
            seen.notified.len() as u32
        }

        #[zbus(signal)]
        async fn action_invoked(
            emitter: &SignalEmitter<'_>,
            id: u32,
            key: &str,
        ) -> zbus::Result<()>;
    }

    fn wait(seen: &Arc<Mutex<Seen>>, done: impl Fn(&Seen) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(&seen.lock().unwrap()) {
            assert!(Instant::now() < deadline, "timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The specification's key (Bluetooth Core, Vol 3, Part H, D.7), as AAP gives it.
    fn key() -> [u8; 16] {
        let mut irk = [
            0xec, 0x02, 0x34, 0xa3, 0x57, 0xc8, 0xad, 0x05, 0x34, 0x10, 0x10, 0xa6, 0x0a, 0x39,
            0x7d, 0x9b,
        ];
        irk.reverse();
        irk
    }

    #[test]
    fn a_case_opening_offers_connecter_and_the_click_connects() {
        sherlock_ui::i18n::set_language(sherlock_ui::i18n::Language::French);
        let bus = Bus::start("opening");
        let seen = Arc::new(Mutex::new(Seen::default()));
        let bluez = bus.connect();
        let paired = "/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5";
        let case = "/org/bluez/hci0/dev_70_81_94_0D_FB_AA";
        let mut open = vec![
            0x07, 0x19, 0x01, 0x24, 0x20, 0x75, 0x78, 0x65, 0x01, 0x00, 0x04,
        ];
        open.extend([0u8; 16]);
        zbus::block_on(async {
            let server = bluez.object_server();
            server.at("/", zbus::fdo::ObjectManager).await.unwrap();
            server
                .at("/org/bluez/hci0", Manager(seen.clone()))
                .await
                .unwrap();
            let pair = Device {
                seen: seen.clone(),
                path: paired.to_owned(),
                address: String::from("A0:B1:C2:D3:E4:F5"),
                data: Vec::new(),
                paired: true,
            };
            server.at(paired, pair).await.unwrap();
            let heard = Device {
                seen: seen.clone(),
                path: case.to_owned(),
                address: String::from("70:81:94:0D:FB:AA"),
                data: open,
                paired: false,
            };
            server.at(case, heard).await.unwrap();
            bluez.request_name("org.bluez").await.unwrap();
        });
        let daemon = bus.connect();
        zbus::block_on(async {
            daemon
                .object_server()
                .at(
                    "/org/freedesktop/Notifications",
                    Notifications(seen.clone()),
                )
                .await
                .unwrap();
            daemon
                .request_name("org.freedesktop.Notifications")
                .await
                .unwrap();
        });
        let keys =
            std::env::temp_dir().join(format!("earbuds-opening-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&keys);
        earbuds::keys::keep(&keys, "A0:B1:C2:D3:E4:F5", &key()).unwrap();
        let system = bus.connect();
        let session = bus.connect();
        let kept = keys.clone();
        std::thread::spawn(move || {
            zbus::block_on(earbuds::opening::run(system, session, Some(kept)));
        });
        wait(&seen, |s| s.monitor.is_some());
        let (service, root) = seen.lock().unwrap().monitor.clone().unwrap();
        assert_eq!(root, earbuds::monitor::ROOT);
        // BlueZ finds the case: « Connecter », with the batteries.
        zbus::block_on(async {
            bluez
                .call_method(
                    Some(service.as_str()),
                    earbuds::monitor::MONITOR,
                    Some("org.bluez.AdvertisementMonitor1"),
                    "DeviceFound",
                    &(OwnedObjectPath::try_from(case).unwrap(),),
                )
                .await
                .unwrap();
        });
        wait(&seen, |s| !s.notified.is_empty());
        let (summary, body, actions) = seen.lock().unwrap().notified[0].clone();
        assert_eq!(summary, "AirPods de Dorian");
        assert!(body.contains("Gauche 80\u{202F}%"), "{body}");
        assert_eq!(
            actions,
            vec![String::from("connect"), String::from("Connecter")]
        );
        // The click: BlueZ connects the paired device, not the address heard.
        zbus::block_on(async {
            let emitter = SignalEmitter::new(&daemon, "/org/freedesktop/Notifications").unwrap();
            Notifications::action_invoked(&emitter, 1, "connect")
                .await
                .unwrap();
        });
        wait(&seen, |s| !s.connected.is_empty());
        assert_eq!(seen.lock().unwrap().connected, vec![paired.to_owned()]);
        let _ = std::fs::remove_dir_all(&keys);
    }
}
