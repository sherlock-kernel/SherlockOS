//! The saved Wi-Fi networks (lot UX-30) against a stand-in for NetworkManager's settings and
//! for polkit on a private bus started by the test (never the machine's): every Wi-Fi
//! connection listed in the order NetworkManager tries them, whether its network is around
//! or not; joined by itself or not, metered or not, each change sent back whole with only
//! its key changed; forgotten; its password read; and what is not a Wi-Fi network left alone.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    use system_services::{Problem, authority, network, saved_wifi};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    type Stored = HashMap<String, HashMap<String, OwnedValue>>;

    /// What the stand-in keeps: the connections by their path, and what was asked of it.
    #[derive(Default)]
    struct Kept {
        connections: Vec<(String, Stored)>,
        updates: Vec<(String, Stored)>,
        secrets_asked: Vec<(String, String)>,
        checks: Vec<(String, String, u32)>,
    }

    type Shared = Arc<Mutex<Kept>>;

    struct Settings(Shared);

    #[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
    impl Settings {
        fn list_connections(&self) -> Vec<OwnedObjectPath> {
            let kept = self.0.lock().unwrap();
            kept.connections
                .iter()
                .map(|(path, _)| OwnedObjectPath::try_from(path.as_str()).unwrap())
                .collect()
        }
    }

    struct Connection(Shared, String);

    #[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
    impl Connection {
        fn get_settings(&self) -> zbus::fdo::Result<Stored> {
            let kept = self.0.lock().unwrap();
            let found = kept.connections.iter().find(|(path, _)| *path == self.1);
            let (_, stored) =
                found.ok_or_else(|| zbus::fdo::Error::UnknownObject(self.1.clone()))?;
            Ok(stored
                .iter()
                .map(|(setting, keys)| {
                    let keys = keys
                        .iter()
                        .map(|(key, value)| (key.clone(), value.try_clone().unwrap()))
                        .collect();
                    (setting.clone(), keys)
                })
                .collect())
        }

        fn update(&self, settings: Stored) {
            let mut kept = self.0.lock().unwrap();
            let copy = |stored: &Stored| -> Stored {
                stored
                    .iter()
                    .map(|(setting, keys)| {
                        let keys = keys
                            .iter()
                            .map(|(key, value)| (key.clone(), value.try_clone().unwrap()))
                            .collect();
                        (setting.clone(), keys)
                    })
                    .collect()
            };
            kept.updates.push((self.1.clone(), copy(&settings)));
            if let Some(found) = kept
                .connections
                .iter_mut()
                .find(|(path, _)| *path == self.1)
            {
                found.1 = settings;
            }
        }

        fn delete(&self) {
            let mut kept = self.0.lock().unwrap();
            kept.connections.retain(|(path, _)| *path != self.1);
        }

        fn get_secrets(&self, setting: String) -> zbus::fdo::Result<Stored> {
            let mut kept = self.0.lock().unwrap();
            kept.secrets_asked.push((self.1.clone(), setting.clone()));
            let secret = match self.1.as_str() {
                HOME => Some(("psk", "mot de passe de la maison")),
                OLD => Some(("wep-key0", "abcde")),
                _ => None,
            };
            let mut secrets = Stored::new();
            let keys = secrets.entry(setting).or_default();
            if let Some((key, value)) = secret {
                keys.insert(
                    key.to_owned(),
                    OwnedValue::try_from(Value::from(value)).unwrap(),
                );
            }
            Ok(secrets)
        }
    }

    /// polkit's authority: says yes to the action it knows when `allow`, no otherwise.
    struct Authority(Shared, bool);

    #[zbus::interface(name = "org.freedesktop.PolicyKit1.Authority")]
    impl Authority {
        #[allow(clippy::type_complexity)]
        fn check_authorization(
            &self,
            subject: (String, HashMap<String, OwnedValue>),
            action: String,
            _details: HashMap<String, String>,
            flags: u32,
            _cancellation: String,
        ) -> zbus::fdo::Result<(bool, bool, HashMap<String, String>)> {
            let name = subject
                .1
                .get("name")
                .and_then(|name| name.try_clone().ok())
                .and_then(|name| String::try_from(name).ok())
                .unwrap_or_default();
            let mut kept = self.0.lock().unwrap();
            kept.checks
                .push((format!("{}:{name}", subject.0), action.clone(), flags));
            if action != authority::SHOW_WIFI_PASSWORD {
                return Err(zbus::fdo::Error::Failed(format!(
                    "Action {action} is not registered"
                )));
            }
            Ok((self.1, !self.1, HashMap::new()))
        }
    }

    const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
    const HOME: &str = "/org/freedesktop/NetworkManager/Settings/1";
    const CABLE: &str = "/org/freedesktop/NetworkManager/Settings/2";
    const STATION: &str = "/org/freedesktop/NetworkManager/Settings/3";
    const OLD: &str = "/org/freedesktop/NetworkManager/Settings/4";
    const OFFICE: &str = "/org/freedesktop/NetworkManager/Settings/5";

    fn stored(pairs: &[(&str, &str, Value<'_>)]) -> Stored {
        let mut stored = Stored::new();
        for (setting, key, value) in pairs {
            stored.entry((*setting).to_owned()).or_default().insert(
                (*key).to_owned(),
                OwnedValue::try_from(value.try_clone().unwrap()).unwrap(),
            );
        }
        stored
    }

    fn wifi(ssid: &str, extra: &[(&str, &str, Value<'_>)]) -> Stored {
        let mut all = vec![
            ("connection", "type", Value::from("802-11-wireless")),
            ("connection", "id", Value::from(ssid.to_owned())),
            (
                "802-11-wireless",
                "ssid",
                Value::from(ssid.as_bytes().to_vec()),
            ),
            ("802-11-wireless", "mode", Value::from("infrastructure")),
            ("ipv4", "method", Value::from("auto")),
        ];
        all.extend(
            extra
                .iter()
                .map(|(s, k, v)| (*s, *k, v.try_clone().unwrap())),
        );
        stored(&all)
    }

    /// The owner's machine, say: the home network (used last), a cable, the station's open
    /// network (never joined by itself), an old WEP network of low rank, the office's
    /// enterprise network of high rank.
    fn machine() -> Vec<(String, Stored)> {
        let security = "802-11-wireless-security";
        vec![
            (
                HOME.to_owned(),
                wifi(
                    "Maison",
                    &[
                        (security, "key-mgmt", Value::from("wpa-psk")),
                        ("connection", "timestamp", Value::from(1_797_300_000_u64)),
                    ],
                ),
            ),
            (
                CABLE.to_owned(),
                stored(&[
                    ("connection", "type", Value::from("802-3-ethernet")),
                    ("connection", "id", Value::from("Connexion filaire 1")),
                ]),
            ),
            (
                STATION.to_owned(),
                wifi(
                    "Gare SNCF",
                    &[
                        ("connection", "autoconnect", Value::from(false)),
                        ("connection", "timestamp", Value::from(1_790_000_000_u64)),
                    ],
                ),
            ),
            (
                OLD.to_owned(),
                wifi(
                    "Ancien",
                    &[
                        (security, "key-mgmt", Value::from("none")),
                        ("connection", "autoconnect-priority", Value::from(-10_i32)),
                        ("connection", "timestamp", Value::from(1_797_400_000_u64)),
                    ],
                ),
            ),
            (
                OFFICE.to_owned(),
                wifi(
                    "Bureau",
                    &[
                        (security, "key-mgmt", Value::from("wpa-eap")),
                        ("connection", "autoconnect-priority", Value::from(5_i32)),
                        ("connection", "metered", Value::from(1_i32)),
                    ],
                ),
            ),
        ]
    }

    struct Bus {
        daemon: Child,
        dir: std::path::PathBuf,
        client: zbus::Connection,
        kept: Shared,
        _service: zbus::blocking::Connection,
        _polkit: zbus::blocking::Connection,
    }

    impl Bus {
        fn start(name: &str, allow: bool) -> Self {
            let dir =
                std::env::temp_dir().join(format!("saved-wifi-{name}-{}", std::process::id()));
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
            let kept: Shared = Arc::new(Mutex::new(Kept {
                connections: machine(),
                ..Kept::default()
            }));
            let mut service = zbus::blocking::connection::Builder::address(address.as_str())
                .unwrap()
                .serve_at(SETTINGS, Settings(kept.clone()))
                .unwrap();
            for path in [HOME, CABLE, STATION, OLD, OFFICE] {
                service = service
                    .serve_at(path, Connection(kept.clone(), path.to_owned()))
                    .unwrap();
            }
            let service = service.name(network::SERVICE).unwrap().build().unwrap();
            let polkit = zbus::blocking::connection::Builder::address(address.as_str())
                .unwrap()
                .serve_at(
                    "/org/freedesktop/PolicyKit1/Authority",
                    Authority(kept.clone(), allow),
                )
                .unwrap()
                .name("org.freedesktop.PolicyKit1")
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
                kept,
                _service: service,
                _polkit: polkit,
            }
        }

        fn names(&self) -> Vec<String> {
            let list = zbus::block_on(saved_wifi::list(&self.client)).unwrap();
            list.into_iter().map(|n| n.ssid).collect()
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn of<T: TryFrom<OwnedValue>>(stored: &Stored, setting: &str, key: &str) -> Option<T> {
        let value = stored.get(setting)?.get(key)?.try_clone().ok()?;
        T::try_from(value).ok()
    }

    #[test]
    fn every_saved_wifi_network_is_listed_in_the_order_they_are_tried() {
        let bus = Bus::start("list", true);
        let list = zbus::block_on(saved_wifi::list(&bus.client)).unwrap();
        // The cable is not one. The rank first (Bureau 5, then 0, then Ancien -10); among
        // equals the one used last (Maison before the station).
        let names: Vec<&str> = list.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Bureau", "Maison", "Gare SNCF", "Ancien"]);
        let home = list.iter().find(|n| n.path == HOME).unwrap();
        assert!(home.auto && !home.metered && home.password);
        let office = list.iter().find(|n| n.path == OFFICE).unwrap();
        assert!(office.metered && !office.password && office.priority == 5);
        let station = list.iter().find(|n| n.path == STATION).unwrap();
        assert!(!station.auto && !station.password);
    }

    #[test]
    fn a_change_sends_the_whole_settings_back_with_its_key_alone_changed() {
        let bus = Bus::start("change", true);
        zbus::block_on(saved_wifi::set_auto(&bus.client, HOME, false)).unwrap();
        zbus::block_on(saved_wifi::set_metered(&bus.client, HOME, true)).unwrap();
        {
            let kept = bus.kept.lock().unwrap();
            assert_eq!(kept.updates.len(), 2);
            let (path, sent) = &kept.updates[1];
            assert_eq!(path, HOME);
            // Everything that was there is still there.
            assert_eq!(
                of::<String>(sent, "connection", "id").as_deref(),
                Some("Maison")
            );
            assert_eq!(
                of::<Vec<u8>>(sent, "802-11-wireless", "ssid").unwrap(),
                b"Maison"
            );
            assert_eq!(
                of::<String>(sent, "ipv4", "method").as_deref(),
                Some("auto")
            );
            assert_eq!(
                of::<String>(sent, "802-11-wireless-security", "key-mgmt").as_deref(),
                Some("wpa-psk")
            );
            assert_eq!(
                of::<u64>(sent, "connection", "timestamp"),
                Some(1_797_300_000)
            );
            // And the two keys.
            assert_eq!(of::<bool>(sent, "connection", "autoconnect"), Some(false));
            assert_eq!(of::<i32>(sent, "connection", "metered"), Some(1));
            // No secret is ever sent: NetworkManager keeps the ones it has.
            assert!(sent.values().all(|keys| !keys.contains_key("psk")));
        }
        let list = zbus::block_on(saved_wifi::list(&bus.client)).unwrap();
        let home = list.iter().find(|n| n.path == HOME).unwrap();
        assert!(!home.auto && home.metered);
        // Off again: joined by itself, and NetworkManager guesses whether it is metered.
        zbus::block_on(saved_wifi::set_auto(&bus.client, HOME, true)).unwrap();
        zbus::block_on(saved_wifi::set_metered(&bus.client, HOME, false)).unwrap();
        let kept = bus.kept.lock().unwrap();
        let (_, sent) = kept.updates.last().unwrap();
        assert_eq!(of::<bool>(sent, "connection", "autoconnect"), Some(true));
        assert_eq!(of::<i32>(sent, "connection", "metered"), Some(0));
    }

    #[test]
    fn a_network_is_forgotten_by_its_connection_and_a_cable_is_not_touched() {
        let bus = Bus::start("forget", true);
        zbus::block_on(saved_wifi::forget(&bus.client, STATION)).unwrap();
        assert_eq!(bus.names(), ["Bureau", "Maison", "Ancien"]);
        // What is not a Wi-Fi network is neither changed nor deleted from here.
        for refused in [
            zbus::block_on(saved_wifi::forget(&bus.client, CABLE)),
            zbus::block_on(saved_wifi::set_auto(&bus.client, CABLE, false)),
            zbus::block_on(saved_wifi::set_metered(&bus.client, CABLE, true)),
        ] {
            assert!(matches!(refused, Err(Problem::Failed(_))), "{refused:?}");
        }
        let kept = bus.kept.lock().unwrap();
        assert!(kept.updates.is_empty());
        assert!(kept.connections.iter().any(|(path, _)| path == CABLE));
    }

    #[test]
    fn a_password_is_read_from_the_security_setting_or_there_is_none() {
        let bus = Bus::start("password", true);
        let home = zbus::block_on(saved_wifi::password(&bus.client, HOME)).unwrap();
        assert_eq!(
            home.as_ref().map(|p| p.as_str()),
            Some("mot de passe de la maison")
        );
        // Never in what a log would print.
        assert!(!format!("{home:?}").contains("maison"));
        let old = zbus::block_on(saved_wifi::password(&bus.client, OLD)).unwrap();
        assert_eq!(old.as_ref().map(|p| p.as_str()), Some("abcde"));
        let office = zbus::block_on(saved_wifi::password(&bus.client, OFFICE)).unwrap();
        assert!(office.is_none());
        let kept = bus.kept.lock().unwrap();
        assert!(
            kept.secrets_asked
                .iter()
                .all(|(_, setting)| setting == "802-11-wireless-security")
        );
    }

    #[test]
    fn polkit_is_asked_for_this_program_with_a_question_allowed() {
        let bus = Bus::start("allowed", true);
        let allowed = zbus::block_on(authority::authorized(
            &bus.client,
            authority::SHOW_WIFI_PASSWORD,
        ));
        assert_eq!(allowed.ok(), Some(true));
        {
            let kept = bus.kept.lock().unwrap();
            let name = bus.client.unique_name().unwrap().to_string();
            assert_eq!(
                kept.checks,
                [(
                    format!("system-bus-name:{name}"),
                    String::from(authority::SHOW_WIFI_PASSWORD),
                    1
                )]
            );
        }
        // An action polkit does not know: an error, never a yes.
        let unknown = zbus::block_on(authority::authorized(&bus.client, "org.sherlockos.nothing"));
        assert!(unknown.is_err(), "{unknown:?}");
    }

    #[test]
    fn a_no_from_polkit_is_a_no() {
        let bus = Bus::start("denied", false);
        let allowed = zbus::block_on(authority::authorized(
            &bus.client,
            authority::SHOW_WIFI_PASSWORD,
        ));
        assert_eq!(allowed.ok(), Some(false));
    }
}
