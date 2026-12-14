//! What the Wi-Fi device says of the network it is on (lot J-59, the game mode's
//! « Paramètres »), against a fake NetworkManager on a private bus started by the test (never
//! the machine's): its address and prefix, its gateway, its band; nothing while it is on none.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    use system_services::network;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    const DEVICE: &str = "/org/freedesktop/NetworkManager/Devices/3";
    const POINT: &str = "/org/freedesktop/NetworkManager/AccessPoint/7";
    const CONFIG: &str = "/org/freedesktop/NetworkManager/IP4Config/2";

    struct Device {
        connected: bool,
    }

    #[zbus::interface(name = "org.freedesktop.NetworkManager.Device")]
    impl Device {
        #[zbus(property)]
        fn ip4_config(&self) -> OwnedObjectPath {
            let path = if self.connected { CONFIG } else { "/" };
            OwnedObjectPath::try_from(path).unwrap()
        }
    }

    struct Wireless {
        connected: bool,
    }

    #[zbus::interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
    impl Wireless {
        #[zbus(property)]
        fn active_access_point(&self) -> OwnedObjectPath {
            let path = if self.connected { POINT } else { "/" };
            OwnedObjectPath::try_from(path).unwrap()
        }
    }

    struct Point;

    #[zbus::interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
    impl Point {
        #[zbus(property)]
        fn frequency(&self) -> u32 {
            5180
        }
    }

    struct Config;

    #[zbus::interface(name = "org.freedesktop.NetworkManager.IP4Config")]
    impl Config {
        #[zbus(property)]
        fn address_data(&self) -> Vec<HashMap<String, OwnedValue>> {
            let address = |text: &str, prefix: u32| {
                HashMap::from([
                    (
                        "address".to_owned(),
                        OwnedValue::try_from(Value::from(text)).unwrap(),
                    ),
                    (
                        "prefix".to_owned(),
                        OwnedValue::try_from(Value::from(prefix)).unwrap(),
                    ),
                ])
            };
            vec![address("192.168.1.20", 24), address("10.0.0.2", 8)]
        }

        #[zbus(property)]
        fn gateway(&self) -> String {
            "192.168.1.1".into()
        }
    }

    struct Bus {
        daemon: Child,
        dir: std::path::PathBuf,
        client: zbus::Connection,
        _service: zbus::blocking::Connection,
    }

    impl Bus {
        fn start(name: &str, connected: bool) -> Self {
            let dir = std::env::temp_dir().join(format!("network-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let config = dir.join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<busconfig><type>system</type><listen>unix:dir={}</listen>\
                     <auth>EXTERNAL</auth><policy context=\"default\">\
                     <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                     <allow own=\"*\"/></policy></busconfig>",
                    dir.display()
                ),
            )
            .unwrap();
            let mut daemon = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon (package dbus-daemon) is needed by these tests");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            let address = address.trim().to_owned();
            let service = zbus::blocking::connection::Builder::address(address.as_str())
                .unwrap()
                .serve_at(DEVICE, Device { connected })
                .unwrap()
                .serve_at(DEVICE, Wireless { connected })
                .unwrap()
                .serve_at(POINT, Point)
                .unwrap()
                .serve_at(CONFIG, Config)
                .unwrap()
                .name(network::SERVICE)
                .unwrap()
                .build()
                .unwrap();
            let client = zbus::block_on(async {
                zbus::connection::Builder::address(address.as_str())
                    .unwrap()
                    .build()
                    .await
                    .unwrap()
            });
            Self {
                daemon,
                dir,
                client,
                _service: service,
            }
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn the_network_joined_is_told_by_its_address_gateway_and_band() {
        let bus = Bus::start("joined", true);
        let details = zbus::block_on(network::details(&bus.client, DEVICE)).unwrap();
        assert_eq!(details.address.as_deref(), Some("192.168.1.20/24"));
        assert_eq!(details.gateway.as_deref(), Some("192.168.1.1"));
        assert_eq!(details.frequency, Some(5180));
    }

    #[test]
    fn a_device_on_no_network_has_no_details() {
        let bus = Bus::start("alone", false);
        let details = zbus::block_on(network::details(&bus.client, DEVICE)).unwrap();
        assert_eq!(details, network::Details::default());
    }
}
