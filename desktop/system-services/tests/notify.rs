//! `notify::send_clickable` against a fake notification daemon on a private bus (lot Q-286):
//! its default action and desktop entry are sent, a click comes back as `true`, a notification
//! closed without one as `false`, and the signals of another notification are not taken for its
//! own.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use system_services::notify::{self, PATH, SERVICE};
    use zbus::blocking::{Connection, connection};
    use zbus::message::Header;
    use zbus::zvariant::OwnedValue;

    /// The actions and the desktop entry of a `Notify` the fake daemon got.
    type Got = (Vec<String>, Option<String>);

    /// What the fake daemon got, and what it answers each `Notify` with: the signals it then
    /// sends to the caller, `(member, id, key or reason)`.
    struct Daemon {
        bus: Arc<Mutex<Option<Connection>>>,
        got: mpsc::Sender<Got>,
        then: Vec<(&'static str, u32, &'static str)>,
    }

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Daemon {
        #[allow(clippy::too_many_arguments)]
        fn notify(
            &self,
            _app: String,
            _replaces: u32,
            _icon: String,
            _summary: String,
            _body: String,
            actions: Vec<String>,
            hints: HashMap<String, OwnedValue>,
            _timeout: i32,
            #[zbus(header)] header: Header<'_>,
        ) -> u32 {
            let entry = hints
                .get("desktop-entry")
                .and_then(|v| String::try_from(v.try_clone().ok()?).ok());
            let _ = self.got.send((actions, entry));
            let to = header.sender().map(|s| s.to_string()).unwrap_or_default();
            let bus = self.bus.lock().unwrap().clone().unwrap();
            let then = self.then.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                for (member, id, argument) in then {
                    let sent = if member == "NotificationClosed" {
                        let reason: u32 = argument.parse().unwrap();
                        bus.emit_signal(Some(to.as_str()), PATH, SERVICE, member, &(id, reason))
                    } else {
                        bus.emit_signal(Some(to.as_str()), PATH, SERVICE, member, &(id, argument))
                    };
                    sent.unwrap();
                }
            });
            7
        }
    }

    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("notify-{name}-{}", std::process::id()));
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

        /// The fake daemon, answering with `then`; what it got comes on the receiver.
        fn serve(
            &self,
            then: Vec<(&'static str, u32, &'static str)>,
        ) -> (Connection, mpsc::Receiver<Got>) {
            let (got, received) = mpsc::channel();
            let shared = Arc::new(Mutex::new(None));
            let daemon = Daemon {
                bus: Arc::clone(&shared),
                got,
                then,
            };
            let bus = connection::Builder::address(self.address.as_str())
                .unwrap()
                .serve_at(PATH, daemon)
                .unwrap()
                .name(SERVICE)
                .unwrap()
                .build()
                .unwrap();
            *shared.lock().unwrap() = Some(bus.clone());
            (bus, received)
        }

        fn client(&self) -> zbus::Connection {
            zbus::block_on(async {
                zbus::connection::Builder::address(self.address.as_str())
                    .unwrap()
                    .build()
                    .await
                    .unwrap()
            })
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn send(client: &zbus::Connection) -> bool {
        zbus::block_on(notify::send_clickable(
            client,
            "Réseau",
            "Connexion requise",
            "La page s’ouvre.",
            "Ouvrir la page de connexion",
            Some("firefox"),
        ))
        .unwrap()
    }

    #[test]
    fn a_click_on_the_notification_comes_back_to_its_sender() {
        let bus = Bus::start("clicked");
        // Another notification's signals first: not this one's.
        let (_daemon, got) = bus.serve(vec![
            ("ActionInvoked", 3, "default"),
            ("NotificationClosed", 3, "2"),
            ("ActivationToken", 7, "token"),
            ("ActionInvoked", 7, "default"),
        ]);
        let client = bus.client();
        assert!(send(&client));
        let (actions, entry) = got.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(actions, ["default", "Ouvrir la page de connexion"]);
        assert_eq!(entry.as_deref(), Some("firefox"));
    }

    #[test]
    fn a_notification_closed_without_a_click_comes_back_as_such() {
        let bus = Bus::start("closed");
        let (_daemon, _got) = bus.serve(vec![("NotificationClosed", 7, "1")]);
        assert!(!send(&bus.client()));
    }
}
