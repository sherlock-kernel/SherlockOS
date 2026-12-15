//! NetworkManager's secret agent of the session (lot UX-05), against a fake NetworkManager on
//! a private bus started by the test (never the machine's): it registers, a request becomes a
//! question and its answer goes back under its setting; a request without interaction, from
//! another program than NetworkManager, cancelled or taken back, gives no secret; and without
//! NetworkManager, or refused by it, nothing is left on the bus.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use futures::StreamExt;
    use futures::channel::mpsc::UnboundedReceiver;
    use system_services::agent::Event;
    use system_services::network;
    use system_services::network_agent::{self as agent, Settings};
    use system_services::secret::Secret;
    use zbus::zvariant::{ObjectPath, Value};

    const INTERFACE: &str = "org.freedesktop.NetworkManager.SecretAgent";
    const CONNECTION: &str = "/org/freedesktop/NetworkManager/Settings/4";

    /// Who registered with the fake, by its unique name, and under which identifier.
    type Registered = Arc<Mutex<Vec<(String, String)>>>;

    /// The fake's agent manager: who registered, under which name; refusing when told to.
    struct Manager {
        registered: Registered,
        refuses: bool,
    }

    #[zbus::interface(name = "org.freedesktop.NetworkManager.AgentManager")]
    impl Manager {
        fn register(
            &self,
            identifier: String,
            #[zbus(header)] header: zbus::message::Header<'_>,
        ) -> zbus::fdo::Result<()> {
            if self.refuses {
                return Err(zbus::fdo::Error::AccessDenied("no agent wanted".into()));
            }
            let sender = header.sender().map(ToString::to_string).unwrap_or_default();
            self.registered.lock().unwrap().push((sender, identifier));
            Ok(())
        }
    }

    struct Bus {
        daemon: Child,
        dir: std::path::PathBuf,
        address: String,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("nm-agent-{name}-{}", std::process::id()));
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
            Self {
                daemon,
                dir,
                address: address.trim().to_owned(),
            }
        }

        /// Another program of the bus. A call nobody answers ends after a moment: a
        /// connection that serves nothing does not answer at all.
        fn connect(&self) -> zbus::blocking::Connection {
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .method_timeout(Duration::from_secs(2))
                .build()
                .unwrap()
        }

        /// The fake NetworkManager: the name, and its agent manager.
        fn manager(&self, refuses: bool) -> (zbus::blocking::Connection, Registered) {
            let registered = Arc::new(Mutex::new(Vec::new()));
            let manager = Manager {
                registered: registered.clone(),
                refuses,
            };
            let connection = zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .serve_at(agent::AGENT_MANAGER_PATH, manager)
                .unwrap()
                .name(network::SERVICE)
                .unwrap()
                // A request that should be refused and is asked instead fails here, rather
                // than wait for an answer nobody gives.
                .method_timeout(Duration::from_secs(10))
                .build()
                .unwrap();
            (connection, registered)
        }

        /// The session's program: its connection, served as the agent.
        fn agent(
            &self,
        ) -> (
            zbus::Connection,
            system_services::Result<UnboundedReceiver<Event>>,
        ) {
            zbus::block_on(async {
                let bus = zbus::connection::Builder::address(self.address.as_str())
                    .unwrap()
                    .build()
                    .await
                    .unwrap();
                let served = agent::serve(&bus).await;
                (bus, served)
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

    type Sent = HashMap<&'static str, HashMap<&'static str, Value<'static>>>;

    /// A wired 802.1X connection saved as « Bureau ».
    fn wired() -> Sent {
        HashMap::from([(
            "connection",
            HashMap::from([
                ("id", Value::from("Bureau")),
                ("type", Value::from("802-3-ethernet")),
            ]),
        )])
    }

    /// A WPA network « Livebox-1A2B » saved as « Maison ».
    fn wifi() -> Sent {
        HashMap::from([
            (
                "connection",
                HashMap::from([
                    ("id", Value::from("Maison")),
                    ("type", Value::from("802-11-wireless")),
                ]),
            ),
            (
                "802-11-wireless",
                HashMap::from([("ssid", Value::from(b"Livebox-1A2B".to_vec()))]),
            ),
            (
                "802-11-wireless-security",
                HashMap::from([("key-mgmt", Value::from("wpa-psk"))]),
            ),
        ])
    }

    /// `GetSecrets` called by `caller` on the agent at `to`, in a thread: the call waits for
    /// the sheet's answer.
    fn get_secrets(
        caller: &zbus::blocking::Connection,
        to: &str,
        setting: &'static str,
        hints: &'static [&'static str],
        flags: u32,
    ) -> std::thread::JoinHandle<zbus::Result<Settings>> {
        get_secrets_of(caller, to, wired(), setting, hints, flags)
    }

    fn get_secrets_of(
        caller: &zbus::blocking::Connection,
        to: &str,
        connection: Sent,
        setting: &'static str,
        hints: &'static [&'static str],
        flags: u32,
    ) -> std::thread::JoinHandle<zbus::Result<Settings>> {
        let (caller, to) = (caller.clone(), to.to_owned());
        std::thread::spawn(move || {
            let path = ObjectPath::try_from(CONNECTION).unwrap();
            let body = (connection, path, setting, hints.to_vec(), flags);
            let reply = caller.call_method(
                Some(to.as_str()),
                agent::PATH,
                Some(INTERFACE),
                "GetSecrets",
                &body,
            )?;
            reply.body().deserialize::<Settings>()
        })
    }

    fn next(events: &mut UnboundedReceiver<Event>) -> Event {
        let wait = async_io::Timer::after(Duration::from_secs(10));
        zbus::block_on(async {
            futures::select! {
                event = events.next() => event.expect("the agent's events ended"),
                _ = futures::FutureExt::fuse(wait) => panic!("no event from the agent"),
            }
        })
    }

    /// Nothing more comes from the agent for a moment.
    fn quiet(events: &mut UnboundedReceiver<Event>) -> bool {
        std::thread::sleep(Duration::from_millis(150));
        events.try_recv().is_err()
    }

    fn error_name(result: zbus::Result<Settings>) -> String {
        match result {
            Err(zbus::Error::MethodError(name, ..)) => name.to_string(),
            other => panic!("not a refusal: {other:?}"),
        }
    }

    /// The user asked to connect, and may be asked.
    const ASK: u32 = agent::ALLOW_INTERACTION | agent::USER_REQUESTED;

    #[test]
    fn a_request_becomes_a_question_and_its_answer_goes_back_under_its_setting() {
        let bus = Bus::start("asks");
        let (manager, registered) = bus.manager(false);
        let (session, served) = bus.agent();
        let mut events = served.expect("the agent registers");
        let own = session.unique_name().unwrap().to_string();
        assert_eq!(
            *registered.lock().unwrap(),
            [(own.clone(), agent::IDENTIFIER.to_owned())]
        );
        let introspected = bus.connect().call_method(
            Some(own.as_str()),
            agent::PATH,
            Some("org.freedesktop.DBus.Introspectable"),
            "Introspect",
            &(),
        );
        let xml: String = introspected.unwrap().body().deserialize().unwrap();
        assert!(xml.contains(INTERFACE), "the agent is served");

        // A wired network's password: asked under the connection's name, answered under
        // its key.
        let call = get_secrets(&manager, &own, "802-1x", &[], ASK);
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        assert_eq!(asked.action, agent::ACTION_ENTERPRISE);
        assert_eq!(asked.details[agent::DETAIL_NETWORK], "Bureau");
        assert_eq!(asked.details[agent::DETAIL_SECRET], "password");
        assert!(!asked.again);
        asked.answer(Some(Secret::new("not-a-real-key".into())));
        let secrets = call.join().unwrap().expect("the secrets");
        let password = &secrets["802-1x"]["password"];
        assert_eq!(<&str>::try_from(password).unwrap(), "not-a-real-key");
        // The sheet is told the question is over, and nothing says « Autorisé ».
        assert_eq!(next(&mut events), Event::Done(asked.cookie.clone(), false));

        // The password before was refused: the question says so. A VPN's two secrets are
        // asked one after the other and go back in its own dictionary.
        let flags = ASK | agent::REQUEST_NEW;
        let call = get_secrets(&manager, &own, "vpn", &["password", "otp"], flags);
        let mut typed = Vec::new();
        for value in ["not-a-real-one", "000000"] {
            let Event::Asked(asked) = next(&mut events) else {
                panic!("a question was expected");
            };
            assert_eq!(asked.action, agent::ACTION_VPN);
            assert!(asked.again);
            assert_eq!(asked.details[agent::DETAIL_NETWORK], "Bureau");
            typed.push(asked.details[agent::DETAIL_SECRET].clone());
            asked.answer(Some(Secret::new(value.into())));
            assert!(matches!(next(&mut events), Event::Done(_, false)));
        }
        assert_eq!(typed, ["password", "otp"]);
        let secrets = call.join().unwrap().expect("the secrets");
        let vpn = secrets["vpn"]["secrets"].try_clone().unwrap();
        let vpn = <HashMap<String, String>>::try_from(vpn).unwrap();
        assert_eq!(vpn["password"], "not-a-real-one");
        assert_eq!(vpn["otp"], "000000");
    }

    #[test]
    fn nothing_is_asked_without_leave_nor_for_another_program() {
        let bus = Bus::start("refuses");
        let (manager, _registered) = bus.manager(false);
        let (session, served) = bus.agent();
        let mut events = served.expect("the agent registers");
        let own = session.unique_name().unwrap().to_string();

        let none = format!("{INTERFACE}.NoSecrets");
        // NetworkManager only looks for a secret kept: there is none, and no sheet.
        let call = get_secrets(&manager, &own, "vpn", &[], agent::USER_REQUESTED);
        assert_eq!(error_name(call.join().unwrap()), none);
        // NetworkManager tries alone (nobody asked to connect): the sheet never comes by
        // itself.
        let alone = agent::ALLOW_INTERACTION | agent::REQUEST_NEW;
        let call = get_secrets(&manager, &own, "vpn", &[], alone);
        assert_eq!(error_name(call.join().unwrap()), none);
        // A Wi-Fi network: its panel asks, and asks again when the password is refused.
        for (setting, flags) in [
            ("802-11-wireless-security", ASK),
            ("802-11-wireless-security", ASK | agent::REQUEST_NEW),
            ("802-1x", ASK),
        ] {
            let call = get_secrets_of(&manager, &own, wifi(), setting, &[], flags);
            assert_eq!(error_name(call.join().unwrap()), none, "{setting}");
        }
        // A setting the sheet has no question for.
        let call = get_secrets(&manager, &own, "wireguard", &[], ASK);
        assert_eq!(
            error_name(call.join().unwrap()),
            format!("{INTERFACE}.NoSecrets")
        );
        // Another program of the bus: refused, whatever it asks.
        let stranger = bus.connect();
        let call = get_secrets(&stranger, &own, "vpn", &[], ASK);
        assert_eq!(
            error_name(call.join().unwrap()),
            format!("{INTERFACE}.PermissionDenied")
        );
        for method in ["SaveSecrets", "DeleteSecrets"] {
            let path = ObjectPath::try_from(CONNECTION).unwrap();
            let refused = stranger.call_method(
                Some(own.as_str()),
                agent::PATH,
                Some(INTERFACE),
                method,
                &(wired(), path),
            );
            assert!(refused.is_err(), "{method}");
        }
        assert!(quiet(&mut events), "no question for any of them");
    }

    #[test]
    fn a_question_cancelled_or_taken_back_gives_no_secret() {
        let bus = Bus::start("cancels");
        let (manager, _registered) = bus.manager(false);
        let (session, served) = bus.agent();
        let mut events = served.expect("the agent registers");
        let own = session.unique_name().unwrap().to_string();

        // « Annuler » on the sheet.
        let call = get_secrets(&manager, &own, "vpn", &[], ASK);
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        asked.answer(None);
        assert_eq!(
            error_name(call.join().unwrap()),
            format!("{INTERFACE}.UserCanceled")
        );
        assert_eq!(next(&mut events), Event::Done(asked.cookie.clone(), false));

        // NetworkManager takes its request back: the sheet is told, which drops the question.
        let call = get_secrets(&manager, &own, "vpn", &[], ASK);
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        let path = ObjectPath::try_from(CONNECTION).unwrap();
        // A stranger cannot take it back.
        let stranger = bus.connect();
        let body = (path, "vpn");
        assert!(
            stranger
                .call_method(
                    Some(own.as_str()),
                    agent::PATH,
                    Some(INTERFACE),
                    "CancelGetSecrets",
                    &body
                )
                .is_err()
        );
        assert!(quiet(&mut events));
        manager
            .call_method(
                Some(own.as_str()),
                agent::PATH,
                Some(INTERFACE),
                "CancelGetSecrets",
                &body,
            )
            .unwrap();
        assert_eq!(next(&mut events), Event::Cancelled(asked.cookie.clone()));
        drop(asked);
        assert_eq!(
            error_name(call.join().unwrap()),
            format!("{INTERFACE}.AgentCanceled")
        );
    }

    /// The fail-safe: when the agent cannot register, nothing of it is on the bus, and
    /// NetworkManager is as without an agent.
    #[test]
    fn without_networkmanager_or_refused_by_it_nothing_is_left_on_the_bus() {
        // Asked by another program of the bus: does the session's serve the agent's interface?
        let served_at = |bus: &Bus, session: &zbus::Connection| {
            let own = session.unique_name().unwrap().to_string();
            let probe = bus.connect().call_method(
                Some(own.as_str()),
                agent::PATH,
                Some("org.freedesktop.DBus.Introspectable"),
                "Introspect",
                &(),
            );
            probe
                .ok()
                .and_then(|reply| reply.body().deserialize::<String>().ok())
                .is_some_and(|xml| xml.contains(INTERFACE))
        };
        // No NetworkManager on the bus.
        let bus = Bus::start("absent");
        let (session, served) = bus.agent();
        assert!(matches!(served, Err(system_services::Problem::Absent(_))));
        assert!(!served_at(&bus, &session));
        // NetworkManager refuses the agent.
        let bus = Bus::start("refused");
        let (_manager, registered) = bus.manager(true);
        let (session, served) = bus.agent();
        assert!(served.is_err());
        assert!(registered.lock().unwrap().is_empty());
        assert!(!served_at(&bus, &session));
    }

    /// NetworkManager started again: its new name is the one answered, and the agent is
    /// registered with it again.
    #[test]
    fn networkmanager_started_again_is_registered_with_again() {
        let bus = Bus::start("again");
        let (manager, _registered) = bus.manager(false);
        let (session, served) = bus.agent();
        let mut events = served.expect("the agent registers");
        let own = session.unique_name().unwrap().to_string();
        drop(manager);
        let (manager, registered) = bus.manager(false);
        let registered_again = || !registered.lock().unwrap().is_empty();
        for _ in 0..100 {
            if registered_again() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            *registered.lock().unwrap(),
            [(own.clone(), agent::IDENTIFIER.to_owned())]
        );
        let call = get_secrets(&manager, &own, "vpn", &[], ASK);
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        asked.answer(Some(Secret::new("not-a-real-key".into())));
        assert!(call.join().unwrap().is_ok());
    }
}
