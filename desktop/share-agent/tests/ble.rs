//! Lot AN-13: the receiving window's BLE advertisement for Quick Share, against a fake BlueZ on
//! a private bus of its own (its own `dbus-daemon`): never the machine's Bluetooth.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use share_agent::beacon::{BLE_DATA, BLE_PATH, BLE_SERVICE, Ble};
    use share_agent::nearby::Beacon as _;
    use zbus::message::Header;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};

    /// A private bus, killed on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Bus {
            let dir = std::env::temp_dir().join(format!("share-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("a folder");
            let config = dir.join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<busconfig><type>session</type><listen>unix:dir={}</listen>\
                     <auth>EXTERNAL</auth><policy context=\"default\">\
                     <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                     <allow own=\"*\"/></policy></busconfig>",
                    dir.display()
                ),
            )
            .expect("written");
            let mut daemon = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon is needed by these tests");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().expect("its output"))
                .read_line(&mut address)
                .expect("its address");
            Bus {
                daemon,
                address: address.trim().to_owned(),
                dir,
            }
        }

        fn connect(&self) -> zbus::blocking::Connection {
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .expect("an address")
                .method_timeout(Duration::from_secs(2))
                .build()
                .expect("connected")
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// What the fake BlueZ was asked.
    #[derive(Debug, Default)]
    struct Seen {
        /// The advertisements registered, with the properties read back.
        registered: Vec<(String, HashMap<String, OwnedValue>)>,
        unregistered: Vec<String>,
    }

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(PoisonError::into_inner)
    }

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

    struct Advertising(Arc<Mutex<Seen>>);

    #[zbus::interface(name = "org.bluez.LEAdvertisingManager1")]
    impl Advertising {
        async fn register_advertisement(
            &self,
            #[zbus(header)] header: Header<'_>,
            #[zbus(connection)] connection: &zbus::Connection,
            path: OwnedObjectPath,
            _options: HashMap<String, OwnedValue>,
        ) -> zbus::fdo::Result<()> {
            let sender = header.sender().map(|s| s.to_owned());
            let reply = connection
                .call_method(
                    sender,
                    path.as_str(),
                    Some("org.freedesktop.DBus.Properties"),
                    "GetAll",
                    &("org.bluez.LEAdvertisement1",),
                )
                .await?;
            let all: HashMap<String, OwnedValue> = reply.body().deserialize()?;
            lock(&self.0).registered.push((path.to_string(), all));
            Ok(())
        }

        fn unregister_advertisement(&self, path: OwnedObjectPath) {
            lock(&self.0).unregistered.push(path.to_string());
        }
    }

    /// A fake BlueZ on `bus`: `/`'s object manager, an adapter at `/org/bluez/hci0`.
    fn bluez(bus: &Bus, powered: bool) -> (zbus::blocking::Connection, Arc<Mutex<Seen>>) {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let connection = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .expect("an address")
            .serve_at("/", zbus::fdo::ObjectManager)
            .expect("served")
            .serve_at("/org/bluez/hci0", Adapter { powered })
            .expect("served")
            .serve_at("/org/bluez/hci0", Advertising(seen.clone()))
            .expect("served")
            .name("org.bluez")
            .expect("named")
            .build()
            .expect("built");
        (connection, seen)
    }

    /// The window advertises Quick Share's service data as a broadcast, for its length only, and
    /// withdraws it when it ends.
    #[test]
    fn the_window_advertises_quick_share_over_ble_and_withdraws_it() {
        let bus = Bus::start("ble");
        let (_bluez, seen) = bluez(&bus, true);
        let ble = Ble::start_on(bus.connect(), Duration::from_secs(600)).expect("advertised");
        {
            let seen = lock(&seen);
            assert_eq!(seen.registered.len(), 1, "{seen:?}");
            let (path, properties) = &seen.registered[0];
            assert_eq!(path, BLE_PATH);
            let kind = String::try_from(properties["Type"].try_clone().expect("a copy"));
            assert_eq!(kind.as_deref(), Ok("broadcast"));
            let timeout = u16::try_from(&properties["Timeout"]);
            assert_eq!(timeout, Ok(600));
            let data: HashMap<String, OwnedValue> =
                HashMap::try_from(properties["ServiceData"].try_clone().expect("a copy"))
                    .expect("a dictionary");
            let bytes =
                Vec::<u8>::try_from(data[BLE_SERVICE].try_clone().expect("a copy")).expect("bytes");
            assert_eq!(bytes, BLE_DATA);
        }
        Box::new(ble).stop();
        assert_eq!(lock(&seen).unregistered, [BLE_PATH]);
    }

    /// Bluetooth off, or no BlueZ: nothing is advertised, and nothing fails.
    #[test]
    fn without_a_powered_adapter_nothing_is_advertised() {
        let bus = Bus::start("ble-off");
        let (_bluez, seen) = bluez(&bus, false);
        assert!(Ble::start_on(bus.connect(), Duration::from_secs(600)).is_none());
        assert!(lock(&seen).registered.is_empty());
        let empty = Bus::start("ble-none");
        assert!(Ble::start_on(empty.connect(), Duration::from_secs(600)).is_none());
    }
}
