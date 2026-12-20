//! `org.sherlockos.ICloud1` on a private bus (its own `dbus-daemon`, never the machine's), the
//! service running against the fake iCloud server.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud_agent::agent::{self, Agent};
    use icloud_agent::bus::{self, NAME, PATH};
    use icloud_agent::vault::Memory;
    use zbus::blocking::{Connection, Proxy};

    /// A private bus, killed on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start() -> Self {
            // One folder per bus: the tests run side by side.
            static BUSES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = BUSES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let dir =
                std::env::temp_dir().join(format!("icloud-agent-bus-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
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
            Self {
                daemon,
                address: address.trim().to_owned(),
                dir,
            }
        }

        fn builder(&self) -> zbus::blocking::connection::Builder<'static> {
            zbus::blocking::connection::Builder::address(self.address.as_str()).unwrap()
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Waits until the property `name` reads `wanted`.
    fn wait_for(proxy: &Proxy<'_>, name: &str, wanted: &str) {
        let start = Instant::now();
        loop {
            let value: String = proxy.get_property(name).unwrap();
            if value == wanted {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{name} is {value}, not {wanted}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn signed_in_through_the_bus_then_signed_out() {
        let bus = Bus::start();
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let vault = Arc::new(Memory::default());
        let endpoints = server.endpoints();
        let (sender, commands) = mpsc::channel::<agent::Command>();
        let builder = bus.builder();
        let serving = vault.clone();
        let service = std::thread::spawn(move || {
            let mut agent = Agent::new(endpoints, serving, "iCloud".to_owned(), None);
            let served = bus::serve(builder, sender, agent.status().clone())
                .unwrap()
                .unwrap();
            icloud_agent::run(
                &mut agent,
                &commands,
                Duration::from_secs(3600),
                Duration::from_secs(3600),
                &mut |status| served.publish(status),
                &mut |_| {},
            );
        });

        let client: Connection = bus.builder().build().unwrap();
        let proxy = Proxy::new(&client, NAME, PATH, NAME).unwrap();
        let start = Instant::now();
        while client
            .call_method(
                Some(NAME),
                PATH,
                Some("org.freedesktop.DBus.Peer"),
                "Ping",
                &(),
            )
            .is_err()
        {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the service is on the bus"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        wait_for(&proxy, "State", "signed-out");

        let _: () = proxy
            .call(
                "SignIn",
                &("ada@example.org", "correct horse battery staple"),
            )
            .unwrap();
        wait_for(&proxy, "State", "needs-code");
        let phones: Vec<(u32, String)> = proxy.get_property("Phones").unwrap();
        assert_eq!(phones.len(), 1);
        wait_for(&proxy, "CodeSent", "device");

        let _: () = proxy.call("SendCode", &("000000", 0u32)).unwrap();
        wait_for(&proxy, "Error", "wrong-code");
        let _: () = proxy.call("SendCode", &("123456", 0u32)).unwrap();
        wait_for(&proxy, "State", "ready");
        wait_for(&proxy, "AppleId", "ada@example.org");
        assert!(proxy.get_property::<bool>("Drive").unwrap());
        assert!(proxy.get_property::<bool>("Kept").unwrap());
        assert!(icloud_agent::vault::Vault::load(&vault).is_some());

        // A second service finds the name taken.
        let (other, _) = mpsc::channel();
        assert!(
            bus::serve(bus.builder(), other, Default::default())
                .unwrap()
                .is_none()
        );

        let _: () = proxy.call("SignOut", &()).unwrap();
        wait_for(&proxy, "State", "signed-out");
        wait_for(&proxy, "AppleId", "");
        assert!(icloud_agent::vault::Vault::load(&vault).is_none());
        assert!(server.state().logged_out);

        drop(proxy);
        drop(client);
        drop(bus);
        // The service ends with its bus; its thread is left to the process.
        drop(service);
    }

    #[test]
    fn adp_s_approval_through_the_bus() {
        let bus = Bus::start();
        let server = Server::start(Fake::new(vec![FakeAccount {
            two_factor: false,
            adp: true,
            ..FakeAccount::ada()
        }]));
        // The user takes a few polls to approve, and the device a few more to upload.
        {
            let mut fake = server.state();
            fake.consent.delay = 3;
            fake.consent.uploads = 2;
        }
        let vault = Arc::new(Memory::default());
        let endpoints = server.endpoints();
        let (sender, commands) = mpsc::channel::<agent::Command>();
        let builder = bus.builder();
        let serving = vault.clone();
        let service = std::thread::spawn(move || {
            let mut agent = Agent::new(endpoints, serving, "iCloud".to_owned(), None);
            let served = bus::serve(builder, sender, agent.status().clone())
                .unwrap()
                .unwrap();
            icloud_agent::run_with(
                &mut agent,
                &commands,
                [
                    Duration::from_secs(3600),
                    Duration::from_secs(3600),
                    Duration::from_millis(50),
                ],
                &mut |status| served.publish(status),
                &mut |_| {},
            );
        });

        let client: Connection = bus.builder().build().unwrap();
        let proxy = Proxy::new(&client, NAME, PATH, NAME).unwrap();
        let start = Instant::now();
        while client
            .call_method(
                Some(NAME),
                PATH,
                Some("org.freedesktop.DBus.Peer"),
                "Ping",
                &(),
            )
            .is_err()
        {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the service is on the bus"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let _: () = proxy
            .call(
                "SignIn",
                &("ada@example.org", "correct horse battery staple"),
            )
            .unwrap();
        wait_for(&proxy, "State", "blocked");
        wait_for(&proxy, "Error", "adp");

        let _: () = proxy.call("Approve", &()).unwrap();
        wait_for(&proxy, "State", "approving");
        // Error is its own property: it may reach the proxy just after State.
        wait_for(&proxy, "Error", "");
        // The service polls on its own until the cookies come.
        wait_for(&proxy, "State", "ready");
        assert!(proxy.get_property::<bool>("Drive").unwrap());
        assert_eq!(server.state().consent.notifications, 1);
        let kept = String::from_utf8(icloud_agent::vault::Vault::load(&vault).unwrap()).unwrap();
        assert!(kept.contains("X-APPLE-WEBAUTH-PCS-Documents"));

        // Apple ends the approval; « Réessayer » finds it over.
        server.state().consent.expire();
        let _: () = proxy.call("Retry", &()).unwrap();
        wait_for(&proxy, "Error", "adp-expired");
        wait_for(&proxy, "State", "blocked");

        drop(proxy);
        drop(client);
        drop(bus);
        drop(service);
    }

    #[test]
    fn the_calendars_through_the_bus() {
        use icloud_agent::dav::{self, Ask, Shared, Worker};
        use icloud_agent::dav_bus::{self, INTERFACE};
        use icloud_agent::status::{State, Status};
        let bus = Bus::start();
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let served = bus::serve(bus.builder(), mpsc::channel().0, Status::default())
            .unwrap()
            .unwrap();
        let zones: Arc<dyn icloud::ical::Zones + Send + Sync> = Arc::new(icloud::ical::Utc);
        let shared = Shared::new(zones.clone());
        let (sender, asks) = mpsc::channel::<Ask>();
        dav_bus::serve(&served.bus, sender.clone(), shared.clone()).unwrap();
        let mut worker = Worker::new(
            server.endpoints(),
            Arc::new(Memory::default()),
            String::new(),
            None,
            zones,
        );
        let connection = served.bus.clone();
        std::thread::spawn(move || {
            dav::run(&mut worker, &asks, &mut |data| {
                dav_bus::publish(&connection, &shared, data);
            });
        });
        sender
            .send(Ask::Account(Status {
                state: State::Ready,
                apple_id: "ada@example.org".to_owned(),
                ..Status::default()
            }))
            .unwrap();

        let client: Connection = bus.builder().build().unwrap();
        let proxy = Proxy::new(&client, NAME, PATH, INTERFACE).unwrap();
        wait_for(&proxy, "State", "off");
        // The account's password is not an app-specific one.
        let _: () = proxy
            .call("Connect", &("correct horse battery staple",))
            .unwrap();
        wait_for(&proxy, "Error", "wrong-password");
        let _: () = proxy
            .call("Connect", &(icloud::fake_dav::APP_PASSWORD,))
            .unwrap();
        wait_for(&proxy, "State", "ready");
        assert!(proxy.get_property::<u64>("Updated").unwrap() > 0);
        let calendars: Vec<(String, String, String)> = proxy.call("Calendars", &()).unwrap();
        let names: Vec<&str> = calendars.iter().map(|c| c.1.as_str()).collect();
        assert_eq!(names, ["Maison", "Travail"]);
        assert_eq!(calendars[0].2, "#34AADC");
        // The events of a week around 18 December 2026.
        let from = icloud::rrule::days_from_civil(2026, 12, 18) * 86_400;
        let events: Vec<(String, String, String, String, i64, i64, bool)> =
            proxy.call("Events", &(from, from + 7 * 86_400)).unwrap();
        let titles: Vec<&str> = events.iter().map(|e| e.2.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Dîner chez Léa",
                "Revue du budget",
                "Point d'équipe",
                "Congés",
                "Point d'équipe"
            ]
        );
        assert!(events[3].6, "Congés is a day's event");
        assert_eq!(events[0].0, calendars[0].0);
        // The contacts (lot IC-12), for the launcher, and their count, for Control Room.
        #[allow(clippy::type_complexity)]
        let contacts: Vec<(String, String, String, Vec<String>, Vec<String>)> =
            proxy.call("Contacts", &()).unwrap();
        let names: Vec<&str> = contacts.iter().map(|c| c.1.as_str()).collect();
        assert_eq!(names, ["Grace Hopper", "Léa Martin", "Marc Dubois"]);
        assert_eq!(contacts[1].3, ["lea.martin@example.org"]);
        assert_eq!(proxy.get_property::<u32>("ContactCount").unwrap(), 3);

        let _: () = proxy.call("Disconnect", &()).unwrap();
        wait_for(&proxy, "State", "off");
        let events: Vec<(String, String, String, String, i64, i64, bool)> =
            proxy.call("Events", &(from, from + 7 * 86_400)).unwrap();
        assert!(events.is_empty());
    }
}
