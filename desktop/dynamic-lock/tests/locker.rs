//! The locker against a fake logind on a private bus started by the test (its own
//! `dbus-daemon`, never the machine's system bus): it locks the session it is given, or the
//! caller's own, and calls nothing else; and no source of the crate can call anything that
//! would unlock a session (ADR 0074).

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex, PoisonError};

    use dynamic_lock::locker::{Locker, Logind};

    /// A private bus: its own `dbus-daemon`, socket in a folder of its own, killed on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("dynamic-lock-{name}-{}", std::process::id()));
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
            let stdout = daemon.stdout.take().unwrap();
            BufReader::new(stdout).read_line(&mut address).unwrap();
            Self {
                daemon,
                address: address.trim().to_owned(),
                dir,
            }
        }

        fn connect(&self) -> zbus::Connection {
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

    /// Every call logind got, by method and argument.
    type Calls = Arc<Mutex<Vec<(String, String)>>>;

    /// logind's manager, with the session methods a careless locker could call.
    struct Manager(Calls);

    impl Manager {
        fn note(&self, method: &str, argument: &str) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((method.to_owned(), argument.to_owned()));
        }
    }

    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl Manager {
        async fn lock_session(&self, id: String) {
            self.note("LockSession", &id);
        }
        async fn unlock_session(&self, id: String) {
            self.note("UnlockSession", &id);
        }
        async fn lock_sessions(&self) {
            self.note("LockSessions", "");
        }
        async fn unlock_sessions(&self) {
            self.note("UnlockSessions", "");
        }
        async fn activate_session(&self, id: String) {
            self.note("ActivateSession", &id);
        }
        async fn terminate_session(&self, id: String) {
            self.note("TerminateSession", &id);
        }
    }

    /// The fake logind, served on its own connection; its calls.
    fn logind(bus: &Bus) -> (zbus::Connection, Calls) {
        let calls = Calls::default();
        let served = zbus::block_on(async {
            zbus::connection::Builder::address(bus.address.as_str())
                .unwrap()
                .name("org.freedesktop.login1")
                .unwrap()
                .serve_at("/org/freedesktop/login1", Manager(calls.clone()))
                .unwrap()
                .build()
                .await
                .unwrap()
        });
        (served, calls)
    }

    fn calls(calls: &Calls) -> Vec<(String, String)> {
        calls.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    #[test]
    fn it_locks_the_session_given_and_calls_nothing_else() {
        let bus = Bus::start("given");
        let (_served, got) = logind(&bus);
        let locker = Logind::new(bus.connect(), Some("c7".into()));
        zbus::block_on(locker.lock()).unwrap();
        zbus::block_on(locker.lock()).unwrap();
        assert_eq!(
            calls(&got),
            [
                ("LockSession".to_owned(), "c7".to_owned()),
                ("LockSession".to_owned(), "c7".to_owned())
            ]
        );
    }

    #[test]
    fn without_a_session_id_it_locks_the_callers_own() {
        let bus = Bus::start("own");
        let (_served, got) = logind(&bus);
        zbus::block_on(Logind::new(bus.connect(), None).lock()).unwrap();
        assert_eq!(calls(&got), [("LockSession".to_owned(), String::new())]);
    }

    #[test]
    fn without_logind_the_lock_fails_and_says_so() {
        let bus = Bus::start("absent");
        let failed = zbus::block_on(Logind::new(bus.connect(), None).lock());
        assert!(failed.unwrap_err().to_string().contains("did not lock"));
    }

    /// Every `.rs` file under `dir`.
    fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }

    #[test]
    fn no_source_of_the_crate_can_unlock() {
        // What logind, the lock screen or the compositor offer to end a lock, or to hand the
        // session to someone: none of it may appear in the crate's code (its tests may).
        let forbidden = [
            "Unlock",
            "unlock",
            "SetLockedHint",
            "ActivateSession",
            "Activate\"",
            "TerminateSession",
            "sherlockos-locked\"",
            "remove_file",
            "ext_session_lock",
        ];
        let mut found = Vec::new();
        sources(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(found.len() >= 3, "{found:?}");
        for path in found {
            let text = std::fs::read_to_string(&path).unwrap();
            // The doc comments may say what is never done.
            let code: String = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            for word in forbidden {
                assert!(!code.contains(word), "{} contains {word:?}", path.display());
            }
        }
    }
}
