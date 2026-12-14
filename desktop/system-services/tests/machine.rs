//! Sleep and power off through logind (lot J-53), against a fake logind on a private bus started
//! by the test (never the machine's): the right method, never interactive, a refusal kept as
//! one. That the session locks before the sleep is the compositor's, tested in
//! `compositor/tests/session_lock.rs` (`before_the_sleep_the_session_locks_then_lets_the_machine_sleep`).

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    use system_services::Problem;
    use system_services::machine::{self, Machine};

    type Seen = Arc<Mutex<Vec<String>>>;

    struct Logind {
        seen: Seen,
        refuse: bool,
        can: String,
    }

    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl Logind {
        fn suspend(&self, interactive: bool) -> zbus::fdo::Result<()> {
            self.ask("Suspend", interactive)
        }

        fn can_suspend(&self) -> String {
            self.can.clone()
        }

        fn can_power_off(&self) -> String {
            "yes".into()
        }

        fn power_off(&self, interactive: bool) -> zbus::fdo::Result<()> {
            self.ask("PowerOff", interactive)
        }

        fn can_reboot(&self) -> String {
            "challenge".into()
        }

        fn reboot(&self, interactive: bool) -> zbus::fdo::Result<()> {
            self.ask("Reboot", interactive)
        }
    }

    impl Logind {
        fn ask(&self, method: &str, interactive: bool) -> zbus::fdo::Result<()> {
            self.seen
                .lock()
                .unwrap()
                .push(format!("{method} interactive={interactive}"));
            if self.refuse {
                return Err(zbus::fdo::Error::AccessDenied("not allowed".into()));
            }
            Ok(())
        }
    }

    struct Bus {
        daemon: Child,
        dir: std::path::PathBuf,
        seen: Seen,
        client: zbus::Connection,
        _logind: zbus::blocking::Connection,
    }

    impl Bus {
        fn start(name: &str, refuse: bool) -> Self {
            Self::with(name, refuse, "yes")
        }

        fn with(name: &str, refuse: bool, can: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("machine-{name}-{}", std::process::id()));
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
            let seen = Seen::default();
            let logind = zbus::blocking::connection::Builder::address(address.as_str())
                .unwrap()
                .serve_at(
                    "/org/freedesktop/login1",
                    Logind {
                        seen: seen.clone(),
                        refuse,
                        can: can.into(),
                    },
                )
                .unwrap()
                .name("org.freedesktop.login1")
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
                seen,
                client,
                _logind: logind,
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
    fn sleep_and_power_off_call_logind_without_asking_the_user() {
        let bus = Bus::start("calls", false);
        zbus::block_on(machine::run(&bus.client, Machine::Sleep)).unwrap();
        zbus::block_on(machine::run(&bus.client, Machine::PowerOff)).unwrap();
        zbus::block_on(machine::run(&bus.client, Machine::Reboot)).unwrap();
        assert_eq!(
            *bus.seen.lock().unwrap(),
            [
                "Suspend interactive=false",
                "PowerOff interactive=false",
                "Reboot interactive=false"
            ]
        );
    }

    #[test]
    fn a_refusal_is_an_error_not_a_silent_success() {
        let bus = Bus::start("refused", true);
        let error = zbus::block_on(machine::run(&bus.client, Machine::Sleep)).unwrap_err();
        assert!(matches!(error, Problem::Refused(_)), "{error:?}");
    }

    #[test]
    fn a_row_is_offered_unless_logind_says_na_or_no() {
        for (answer, offered) in [
            ("yes", true),
            ("challenge", true),
            ("na", false),
            ("no", false),
        ] {
            let bus = Bus::with(&format!("can-{answer}"), false, answer);
            let read = zbus::block_on(machine::offered(&bus.client, Machine::Sleep)).unwrap();
            assert_eq!(read, offered, "{answer}");
        }
        let bus = Bus::start("can-off", false);
        assert!(zbus::block_on(machine::offered(&bus.client, Machine::PowerOff)).unwrap());
        assert!(zbus::block_on(machine::offered(&bus.client, Machine::Reboot)).unwrap());
    }
}
