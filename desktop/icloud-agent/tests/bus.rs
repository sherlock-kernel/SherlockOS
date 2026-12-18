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
            let dir = std::env::temp_dir().join(format!("icloud-agent-bus-{}", std::process::id()));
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
}
