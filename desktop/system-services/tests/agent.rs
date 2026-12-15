//! The session's polkit agent of the game mode (lot J-60), against a fake polkit on a private
//! bus started by the test (never the machine's) and a fake helper: it registers for the
//! session, hands each question to the interface, sends the password typed to the helper, asks
//! again after a wrong one, and gives up when cancelled, by the user or by polkit.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::os::unix::fs::PermissionsExt as _;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    use futures::StreamExt as _;
    use system_services::admin::Helper;
    use system_services::agent::{self, Event};
    use system_services::secret::Secret;
    use zbus::zvariant::{OwnedValue, Value};

    type Seen = Arc<Mutex<Vec<String>>>;

    struct Authority {
        seen: Seen,
    }

    #[zbus::interface(name = "org.freedesktop.PolicyKit1.Authority")]
    impl Authority {
        fn register_authentication_agent(
            &self,
            subject: (String, HashMap<String, OwnedValue>),
            _locale: String,
            path: String,
        ) -> zbus::fdo::Result<()> {
            let session = subject
                .1
                .get("session-id")
                .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
                .unwrap_or_default();
            let mut seen = self.seen.lock().unwrap();
            if seen.iter().any(|s| s.starts_with("register")) {
                return Err(zbus::fdo::Error::Failed("an agent is there".into()));
            }
            seen.push(format!("register {} {session} {path}", subject.0));
            Ok(())
        }
    }

    struct Bus {
        daemon: Child,
        dir: std::path::PathBuf,
        address: String,
        seen: Seen,
        _polkit: zbus::blocking::Connection,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("agent-{name}-{}", std::process::id()));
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
            let polkit = zbus::blocking::connection::Builder::address(address.as_str())
                .unwrap()
                .serve_at(
                    "/org/freedesktop/PolicyKit1/Authority",
                    Authority { seen: seen.clone() },
                )
                .unwrap()
                .name("org.freedesktop.PolicyKit1")
                .unwrap()
                .build()
                .unwrap();
            Self {
                daemon,
                dir,
                address,
                seen,
                _polkit: polkit,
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

        /// A helper that takes `juste` only, and writes what it was given.
        fn helper(&self) -> Helper {
            let script = self.dir.join("helper");
            std::fs::write(
                &script,
                format!(
                    "#!/bin/sh\nread cookie\necho \"$1 $cookie\" >> {}/asked\n\
                     echo 'PAM_PROMPT_ECHO_OFF Password: '\nread password\n\
                     if [ \"$password\" = juste ]; then echo SUCCESS; else echo FAILURE; fi\n",
                    self.dir.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            Helper::Program(script)
        }

        /// A helper as PAM with a fingerprint reader: it tells to place a finger, then takes
        /// the finger when the file `finger` is there, else asks for the password `juste`.
        fn helper_with_reader(&self) -> Helper {
            let script = self.dir.join("helper-reader");
            std::fs::write(
                &script,
                format!(
                    "#!/bin/sh\nread cookie\necho \"$1 $cookie\" >> {dir}/asked\n\
                     echo 'PAM_TEXT_INFO Place your finger on the fingerprint reader'\n\
                     if [ -e {dir}/finger ]; then echo SUCCESS; exit 0; fi\n\
                     echo 'PAM_ERROR_MSG Verification timed out'\n\
                     echo 'PAM_PROMPT_ECHO_OFF Mot de passe\\302\\240: '\nread password\n\
                     if [ \"$password\" = juste ]; then echo SUCCESS; else echo FAILURE; fi\n",
                    dir = self.dir.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            Helper::Program(script)
        }

        /// polkit's question, on a thread: its answer once the agent ends it.
        fn begin_on(
            &self,
            agent: &zbus::Connection,
            cookie: &str,
        ) -> std::thread::JoinHandle<Result<(), String>> {
            let address = self.address.clone();
            let destination = agent.unique_name().unwrap().to_string();
            let cookie = cookie.to_owned();
            // SAFETY: getuid cannot fail.
            let uid = unsafe { libc::getuid() };
            std::thread::spawn(move || {
                let bus = zbus::blocking::connection::Builder::address(address.as_str())
                    .unwrap()
                    .build()
                    .unwrap();
                let identity = ("unix-user", HashMap::from([("uid", Value::from(uid))]));
                bus.call_method(
                    Some(destination.as_str()),
                    agent::PATH,
                    Some("org.freedesktop.PolicyKit1.AuthenticationAgent"),
                    "BeginAuthentication",
                    &(
                        "org.example.do",
                        "Authentication is required",
                        "system-software-update",
                        HashMap::from([
                            ("polkit.caller-pid", "1"),
                            ("polkit.subject-pid", "4242"),
                            ("unit", "cups.service\n\u{202E}"),
                            ("verb", "restart"),
                            ("secret", "kept away"),
                        ]),
                        cookie.as_str(),
                        vec![identity],
                    ),
                )
                .map(drop)
                .map_err(|e| e.to_string())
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

    #[test]
    fn a_question_is_answered_with_the_password_typed_after_a_wrong_one() {
        let bus = Bus::start("answer");
        let client = bus.connect();
        let mut events = zbus::block_on(agent::serve(&client, "c2", bus.helper())).unwrap();
        assert_eq!(
            bus.seen.lock().unwrap()[0],
            format!("register unix-session c2 {}", agent::PATH)
        );
        // A second agent for the session is refused.
        let other = bus.connect();
        assert!(zbus::block_on(agent::serve(&other, "c2", bus.helper())).is_err());

        let question = bus.begin_on(&client, "cookie-1");
        let Some(Event::Asked(asked)) = zbus::block_on(events.next()) else {
            panic!("asked");
        };
        assert_eq!(asked.cookie, "cookie-1");
        assert_eq!(asked.message, "Authentication is required");
        assert!(!asked.again);
        // The application that asks: the process the action is for, not pid 1 that relays it.
        assert_eq!(asked.subject, Some(4242));
        assert_eq!(asked.icon, "system-software-update");
        // Only the details shown are kept, cleaned.
        assert_eq!(
            asked.details.iter().collect::<Vec<_>>(),
            [
                (&"unit".to_owned(), &"cups.service".to_owned()),
                (&"verb".to_owned(), &"restart".to_owned())
            ]
        );
        asked.answer(Some(Secret::new("faux".into())));
        let Some(Event::Asked(asked)) = zbus::block_on(events.next()) else {
            panic!("asked again");
        };
        assert!(asked.again, "a wrong password is asked again");
        asked.answer(Some(Secret::new("juste".into())));
        assert_eq!(
            zbus::block_on(events.next()),
            Some(Event::Done("cookie-1".into(), true))
        );
        assert!(question.join().unwrap().is_ok());
        let asked = std::fs::read_to_string(bus.dir.join("asked")).unwrap();
        assert_eq!(asked.lines().count(), 2);
        assert!(asked.lines().all(|l| l.ends_with(" cookie-1")));
    }

    #[test]
    fn a_question_cancelled_by_the_user_or_by_polkit_fails() {
        let bus = Bus::start("cancel");
        let client = bus.connect();
        let mut events = zbus::block_on(agent::serve(&client, "c3", bus.helper())).unwrap();
        let question = bus.begin_on(&client, "cookie-2");
        let Some(Event::Asked(asked)) = zbus::block_on(events.next()) else {
            panic!("asked");
        };
        asked.answer(None);
        assert_eq!(
            zbus::block_on(events.next()),
            Some(Event::Done("cookie-2".into(), false))
        );
        assert!(question.join().unwrap().is_err());

        let question = bus.begin_on(&client, "cookie-3");
        let Some(Event::Asked(_)) = zbus::block_on(events.next()) else {
            panic!("asked");
        };
        let polkit = bus.connect();
        zbus::block_on(polkit.call_method(
            Some(client.unique_name().unwrap().to_string().as_str()),
            agent::PATH,
            Some("org.freedesktop.PolicyKit1.AuthenticationAgent"),
            "CancelAuthentication",
            &("cookie-3",),
        ))
        .unwrap();
        assert_eq!(
            zbus::block_on(events.next()),
            Some(Event::Cancelled("cookie-3".into()))
        );
        assert!(question.join().unwrap().is_err());
        assert!(!bus.dir.join("asked").exists(), "the helper never ran");
    }

    /// The desktop's agent (lot UX-01): the helper runs while the question shows.
    #[test]
    fn a_conversing_question_tells_what_pam_says_and_takes_the_password_when_asked() {
        use system_services::agent::Said;
        let bus = Bus::start("converse");
        let client = bus.connect();
        let helper = bus.helper_with_reader();
        let mut events = zbus::block_on(agent::serve_conversing(&client, "c4", helper)).unwrap();
        let question = bus.begin_on(&client, "cookie-4");
        let mut next = || zbus::block_on(events.next()).unwrap();
        let Event::Asked(asked) = next() else {
            panic!("asked");
        };
        assert!(!asked.again);
        // PAM's words, before anything is typed: the reader, then its time out.
        assert_eq!(next(), Event::Said("cookie-4".into(), Said::Fingerprint));
        assert_eq!(
            next(),
            Event::Said(
                "cookie-4".into(),
                Said::Error("Verification timed out".into())
            )
        );
        asked.answer(Some(Secret::new("faux".into())));
        let Event::Asked(asked) = next() else {
            panic!("asked again");
        };
        assert!(asked.again, "a wrong password is asked again");
        assert_eq!(next(), Event::Said("cookie-4".into(), Said::Fingerprint));
        asked.answer(Some(Secret::new("juste".into())));
        // The words of the second helper, then the end.
        let mut last = next();
        while matches!(last, Event::Said(..)) {
            last = next();
        }
        assert_eq!(last, Event::Done("cookie-4".into(), true));
        assert!(question.join().unwrap().is_ok());
        let asked = std::fs::read_to_string(bus.dir.join("asked")).unwrap();
        assert_eq!(asked.lines().count(), 2, "one helper for each try");
    }

    #[test]
    fn a_finger_is_enough_and_a_cancelled_conversation_stops_its_helper() {
        use system_services::agent::Said;
        let bus = Bus::start("finger");
        let client = bus.connect();
        let helper = bus.helper_with_reader();
        let mut events = zbus::block_on(agent::serve_conversing(&client, "c5", helper)).unwrap();
        // The finger is on the reader: no password is ever asked.
        std::fs::write(bus.dir.join("finger"), "").unwrap();
        let question = bus.begin_on(&client, "cookie-5");
        let mut next = || zbus::block_on(events.next()).unwrap();
        let Event::Asked(_) = next() else {
            panic!("asked");
        };
        assert_eq!(next(), Event::Said("cookie-5".into(), Said::Fingerprint));
        assert_eq!(next(), Event::Done("cookie-5".into(), true));
        assert!(question.join().unwrap().is_ok());
        std::fs::remove_file(bus.dir.join("finger")).unwrap();

        // Cancelled while PAM waits for the password: the question fails.
        let question = bus.begin_on(&client, "cookie-6");
        let Event::Asked(asked) = next() else {
            panic!("asked");
        };
        asked.answer(None);
        let mut last = next();
        while matches!(last, Event::Said(..)) {
            last = next();
        }
        assert_eq!(last, Event::Done("cookie-6".into(), false));
        assert!(question.join().unwrap().is_err());
    }
}
