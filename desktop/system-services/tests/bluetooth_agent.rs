//! The session's Bluetooth agent (lot UX-06), against a fake BlueZ on a private bus started
//! by the test (never the machine's): it registers as the default agent; a code to confirm,
//! to type or shown becomes a question of the sheet and its answer goes back to BlueZ; the
//! device accepted is trusted once paired; a pairing without a code, a service of a device
//! that is not paired, another program of the bus and a device refused a moment ago get no
//! question; BlueZ's `Cancel` takes the question back; and without BlueZ, or refused by it,
//! nothing is left on the bus. Every device is fictitious.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use futures::StreamExt;
    use futures::channel::mpsc::UnboundedReceiver;
    use system_services::agent::Event;
    use system_services::bluetooth;
    use system_services::bluetooth_agent as agent;
    use system_services::secret::Secret;
    use zbus::zvariant::{ObjectPath, OwnedObjectPath};

    const INTERFACE: &str = "org.bluez.Agent1";
    const KEYBOARD: &str = "/org/bluez/hci0/dev_AA_BB_CC_00_00_01";
    const PHONE: &str = "/org/bluez/hci0/dev_AA_BB_CC_00_00_02";

    /// What the fake's agent manager was asked, in order: `register <path> <capability>`,
    /// `default <path>`, `unregister <path>`, each after the caller's unique name.
    type Calls = Arc<Mutex<Vec<String>>>;

    struct Manager {
        calls: Calls,
        /// Refuses the registration, or only to make the agent the default one.
        refuses: Option<&'static str>,
    }

    #[zbus::interface(name = "org.bluez.AgentManager1")]
    impl Manager {
        fn register_agent(
            &self,
            agent: OwnedObjectPath,
            capability: String,
            #[zbus(header)] header: zbus::message::Header<'_>,
        ) -> zbus::fdo::Result<()> {
            if self.refuses == Some("register") {
                return Err(zbus::fdo::Error::AccessDenied("no agent wanted".into()));
            }
            let sender = header.sender().map(ToString::to_string).unwrap_or_default();
            let mut calls = self.calls.lock().unwrap();
            calls.push(format!("{sender} register {agent} {capability}"));
            Ok(())
        }

        fn request_default_agent(
            &self,
            agent: OwnedObjectPath,
            #[zbus(header)] header: zbus::message::Header<'_>,
        ) -> zbus::fdo::Result<()> {
            if self.refuses == Some("default") {
                return Err(zbus::fdo::Error::AccessDenied("not the default".into()));
            }
            let sender = header.sender().map(ToString::to_string).unwrap_or_default();
            self.calls
                .lock()
                .unwrap()
                .push(format!("{sender} default {agent}"));
            Ok(())
        }

        fn unregister_agent(
            &self,
            agent: OwnedObjectPath,
            #[zbus(header)] header: zbus::message::Header<'_>,
        ) {
            let sender = header.sender().map(ToString::to_string).unwrap_or_default();
            self.calls
                .lock()
                .unwrap()
                .push(format!("{sender} unregister {agent}"));
        }
    }

    /// The fake's adapter: not pairable, as BlueZ leaves it without `AlwaysPairable`.
    struct Adapter(Arc<Mutex<bool>>);

    #[zbus::interface(name = "org.bluez.Adapter1")]
    impl Adapter {
        #[zbus(property)]
        fn pairable(&self) -> bool {
            *self.0.lock().unwrap()
        }

        #[zbus(property)]
        fn set_pairable(&mut self, pairable: bool) {
            *self.0.lock().unwrap() = pairable;
        }
    }

    /// A device of the fake: what it says of itself, and whether it is paired and trusted.
    struct Gadget {
        alias: &'static str,
        address: &'static str,
        paired: Arc<Mutex<bool>>,
        trusted: Arc<Mutex<bool>>,
    }

    #[zbus::interface(name = "org.bluez.Device1")]
    impl Gadget {
        #[zbus(property)]
        fn alias(&self) -> String {
            self.alias.to_owned()
        }

        #[zbus(property)]
        fn address(&self) -> String {
            self.address.to_owned()
        }

        #[zbus(property)]
        fn paired(&self) -> bool {
            *self.paired.lock().unwrap()
        }

        #[zbus(property)]
        fn trusted(&self) -> bool {
            *self.trusted.lock().unwrap()
        }

        #[zbus(property)]
        fn set_trusted(&mut self, trusted: bool) {
            *self.trusted.lock().unwrap() = trusted;
        }
    }

    struct Bus {
        daemon: Child,
        dir: std::path::PathBuf,
        address: String,
    }

    /// The fake BlueZ: its connection, what its agent manager was asked, and the two devices'
    /// states (the keyboard's, then the phone's): paired, trusted.
    struct Bluez {
        connection: zbus::blocking::Connection,
        calls: Calls,
        keyboard: (Arc<Mutex<bool>>, Arc<Mutex<bool>>),
        phone: (Arc<Mutex<bool>>, Arc<Mutex<bool>>),
        /// The adapter's `Pairable`.
        pairable: Arc<Mutex<bool>>,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("bt-agent-{name}-{}", std::process::id()));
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

        /// Another program of the bus. A call nobody answers ends after a moment.
        fn connect(&self) -> zbus::blocking::Connection {
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .method_timeout(Duration::from_secs(2))
                .build()
                .unwrap()
        }

        /// The fake BlueZ: a keyboard not paired yet, and a phone paired but not trusted.
        fn bluez(&self, refuses: Option<&'static str>) -> Bluez {
            let calls = Calls::default();
            let manager = Manager {
                calls: calls.clone(),
                refuses,
            };
            let state = |paired| (Arc::new(Mutex::new(paired)), Arc::new(Mutex::new(false)));
            let (keyboard, phone) = (state(false), state(true));
            let gadget = |alias, address, state: &(Arc<Mutex<bool>>, Arc<Mutex<bool>>)| Gadget {
                alias,
                address,
                paired: state.0.clone(),
                trusted: state.1.clone(),
            };
            let pairable = Arc::new(Mutex::new(false));
            let connection = zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .serve_at("/", zbus::fdo::ObjectManager)
                .unwrap()
                .serve_at(agent::AGENT_MANAGER_PATH, manager)
                .unwrap()
                .serve_at("/org/bluez/hci0", Adapter(pairable.clone()))
                .unwrap()
                .serve_at(
                    KEYBOARD,
                    gadget("Clavier de test\u{202e}\n", "AA:BB:CC:00:00:01", &keyboard),
                )
                .unwrap()
                .serve_at(PHONE, gadget("Téléphone de test", "AA:BB:CC:00:00:02", &phone))
                .unwrap()
                .name(bluetooth::SERVICE)
                .unwrap()
                // A request that should be refused and is asked instead fails here, rather
                // than wait for an answer nobody gives.
                .method_timeout(Duration::from_secs(10))
                .build()
                .unwrap();
            Bluez {
                connection,
                calls,
                keyboard,
                phone,
                pairable,
            }
        }

        /// The session's program: its connection, and the agent's questions.
        fn agent(&self) -> (zbus::Connection, UnboundedReceiver<Event>) {
            zbus::block_on(async {
                let bus = zbus::connection::Builder::address(self.address.as_str())
                    .unwrap()
                    .build()
                    .await
                    .unwrap();
                let events = agent::serve(&bus).await.expect("the name is followed");
                (bus, events)
            })
        }

        /// Whether the program at `session` serves the agent, asked by another program.
        fn served(&self, session: &zbus::Connection) -> bool {
            let own = session.unique_name().unwrap().to_string();
            let probe = self.connect().call_method(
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
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// A call of BlueZ to the agent, in a thread: some wait for the sheet's answer.
    fn call<B>(
        caller: &zbus::blocking::Connection,
        to: &str,
        method: &'static str,
        body: B,
    ) -> std::thread::JoinHandle<zbus::Result<zbus::Message>>
    where
        B: zbus::export::serde::Serialize + zbus::zvariant::DynamicType + Send + 'static,
    {
        let (caller, to) = (caller.clone(), to.to_owned());
        std::thread::spawn(move || {
            caller.call_method(
                Some(to.as_str()),
                agent::PATH,
                Some(INTERFACE),
                method,
                &body,
            )
        })
    }

    fn device(path: &'static str) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(path)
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

    fn error_name(result: zbus::Result<zbus::Message>) -> String {
        match result {
            Err(zbus::Error::MethodError(name, ..)) => name.to_string(),
            other => panic!("not a refusal: {other:?}"),
        }
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        for _ in 0..200 {
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("never: {what}");
    }

    const YES: fn() -> Option<Secret> = || Some(Secret::new(String::new()));

    #[test]
    fn a_code_to_confirm_or_to_type_is_a_question_and_the_device_accepted_is_trusted() {
        let bus = Bus::start("asks");
        let bluez = bus.bluez(None);
        let (session, mut events) = bus.agent();
        let own = session.unique_name().unwrap().to_string();
        // The default agent, with the bar's capability.
        assert_eq!(
            *bluez.calls.lock().unwrap(),
            [
                format!("{own} register {} KeyboardDisplay", agent::PATH),
                format!("{own} default {}", agent::PATH),
            ]
        );
        assert!(bus.served(&session));
        // With the agent there to ask, the adapter takes pairings (an iPhone's LE bonding for
        // ANCS among them): BlueZ left it not pairable.
        assert!(*bluez.pairable.lock().unwrap(), "the adapter made pairable");

        // The keyboard asks to pair and both sides show a code.
        let asking = call(
            &bluez.connection,
            &own,
            "RequestConfirmation",
            (device(KEYBOARD), 42u32),
        );
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        assert_eq!(asked.action, agent::ACTION_CONFIRM);
        assert_eq!(asked.details[agent::DETAIL_CODE], "000042");
        // The name is the device's word: on one line, without what hides.
        assert_eq!(asked.details[agent::DETAIL_DEVICE], "Clavier de test");
        assert_eq!(asked.details[agent::DETAIL_ADDRESS], "AA:BB:CC:00:00:01");
        assert!(
            !*bluez.keyboard.1.lock().unwrap(),
            "nothing before the click"
        );
        asked.answer(YES());
        asking.join().unwrap().expect("confirmed");
        assert_eq!(next(&mut events), Event::Done(asked.cookie.clone(), false));
        // Trusted once BlueZ says it is paired, not before.
        std::thread::sleep(Duration::from_millis(700));
        assert!(!*bluez.keyboard.1.lock().unwrap(), "not paired yet");
        *bluez.keyboard.0.lock().unwrap() = true;
        until("the keyboard is trusted", || {
            *bluez.keyboard.1.lock().unwrap()
        });

        // A passkey BlueZ asks for: drawn here, typed on the device, and the one answered.
        *bluez.keyboard.0.lock().unwrap() = false;
        let asking = call(
            &bluez.connection,
            &own,
            "RequestPasskey",
            (device(KEYBOARD),),
        );
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        assert_eq!(asked.action, agent::ACTION_TYPE);
        let shown = asked.details[agent::DETAIL_CODE].clone();
        assert!(
            shown.len() == 6 && shown.chars().all(|c| c.is_ascii_digit()),
            "{shown}"
        );
        asked.answer(YES());
        let reply = asking.join().unwrap().expect("a passkey");
        let passkey: u32 = reply.body().deserialize().unwrap();
        assert_eq!(format!("{passkey:06}"), shown);
        assert!(matches!(next(&mut events), Event::Done(_, false)));

        // The same for an old device's PIN.
        let asking = call(
            &bluez.connection,
            &own,
            "RequestPinCode",
            (device(KEYBOARD),),
        );
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        let shown = asked.details[agent::DETAIL_CODE].clone();
        asked.answer(YES());
        let reply = asking.join().unwrap().expect("a PIN");
        assert_eq!(reply.body().deserialize::<String>().unwrap(), shown);
    }

    #[test]
    fn a_code_the_device_asks_for_is_shown_until_the_pairing_ends() {
        let bus = Bus::start("shows");
        let bluez = bus.bluez(None);
        let (session, mut events) = bus.agent();
        let own = session.unique_name().unwrap().to_string();
        let show = |entered: u16| {
            call(
                &bluez.connection,
                &own,
                "DisplayPasskey",
                (device(KEYBOARD), 123_456u32, entered),
            )
            .join()
            .unwrap()
            .expect("shown")
        };
        // BlueZ does not wait: the method returns, the question stays.
        show(0);
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        assert_eq!(asked.action, agent::ACTION_SHOW);
        assert_eq!(asked.details[agent::DETAIL_CODE], "123456");
        // Repeated at each key typed on the device: the same question, not another.
        show(1);
        show(2);
        assert!(quiet(&mut events));
        // Paired: nothing left to type, the sheet is told.
        *bluez.keyboard.0.lock().unwrap() = true;
        assert_eq!(next(&mut events), Event::Done(asked.cookie.clone(), false));
        drop(asked);

        // Another code shown, a PIN this time, that BlueZ takes back.
        *bluez.keyboard.0.lock().unwrap() = false;
        call(
            &bluez.connection,
            &own,
            "DisplayPinCode",
            (device(KEYBOARD), "4071"),
        )
        .join()
        .unwrap()
        .expect("shown");
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        assert_eq!(asked.details[agent::DETAIL_CODE], "4071");
        call(&bluez.connection, &own, "Cancel", ())
            .join()
            .unwrap()
            .expect("cancelled");
        assert_eq!(next(&mut events), Event::Cancelled(asked.cookie.clone()));
        // « Fermer » on a third one ends it too.
        call(
            &bluez.connection,
            &own,
            "DisplayPasskey",
            (device(KEYBOARD), 7u32, 0u16),
        )
        .join()
        .unwrap()
        .expect("shown");
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        asked.answer(None);
        assert_eq!(next(&mut events), Event::Done(asked.cookie.clone(), false));
        // A PIN that is not one is not shown.
        let odd = call(
            &bluez.connection,
            &own,
            "DisplayPinCode",
            (device(KEYBOARD), "12\u{202e}34"),
        );
        assert_eq!(error_name(odd.join().unwrap()), "org.bluez.Error.Rejected");
        assert!(quiet(&mut events));
    }

    #[test]
    fn what_nobody_could_check_and_who_is_not_bluez_get_no_question() {
        let bus = Bus::start("refuses");
        let bluez = bus.bluez(None);
        let (session, mut events) = bus.agent();
        let own = session.unique_name().unwrap().to_string();
        let rejected = "org.bluez.Error.Rejected";
        // A pairing without a code: refused, always.
        let asking = call(
            &bluez.connection,
            &own,
            "RequestAuthorization",
            (device(KEYBOARD),),
        );
        assert_eq!(error_name(asking.join().unwrap()), rejected);
        // A service of a device that is not paired; a service that is not a UUID; a device
        // BlueZ does not know.
        let audio = "0000110b-0000-1000-8000-00805f9b34fb";
        for (path, uuid) in [
            (KEYBOARD, audio),
            (PHONE, "audio\u{202e}"),
            ("/org/bluez/hci0/dev_none", audio),
        ] {
            let asking = call(
                &bluez.connection,
                &own,
                "AuthorizeService",
                (device(path), uuid),
            );
            assert_eq!(
                error_name(asking.join().unwrap()),
                rejected,
                "{path} {uuid}"
            );
        }
        // Another program of the bus, whatever it calls.
        let stranger = bus.connect();
        let asking = call(
            &stranger,
            &own,
            "RequestConfirmation",
            (device(PHONE), 1u32),
        );
        assert_eq!(error_name(asking.join().unwrap()), rejected);
        let asking = call(&stranger, &own, "AuthorizeService", (device(PHONE), audio));
        assert_eq!(error_name(asking.join().unwrap()), rejected);
        let asking = call(&stranger, &own, "Cancel", ());
        assert_eq!(error_name(asking.join().unwrap()), rejected);
        assert!(quiet(&mut events), "no question for any of them");
        assert!(!*bluez.phone.1.lock().unwrap() && !*bluez.keyboard.1.lock().unwrap());
    }

    #[test]
    fn a_service_of_a_paired_device_is_allowed_by_a_click_and_a_refusal_holds_a_moment() {
        let bus = Bus::start("service");
        let bluez = bus.bluez(None);
        let (session, mut events) = bus.agent();
        let own = session.unique_name().unwrap().to_string();
        let audio = "0000110B-0000-1000-8000-00805F9B34FB";
        let authorize = || {
            call(
                &bluez.connection,
                &own,
                "AuthorizeService",
                (device(PHONE), audio),
            )
        };
        let asking = authorize();
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        assert_eq!(asked.action, agent::ACTION_SERVICE);
        assert_eq!(asked.details[agent::DETAIL_DEVICE], "Téléphone de test");
        assert_eq!(
            asked.details[agent::DETAIL_SERVICE],
            "0000110b-0000-1000-8000-00805f9b34fb"
        );
        asked.answer(YES());
        asking.join().unwrap().expect("allowed");
        assert!(matches!(next(&mut events), Event::Done(_, false)));
        // Allowed this time: the device is not trusted for it.
        std::thread::sleep(Duration::from_millis(700));
        assert!(!*bluez.phone.1.lock().unwrap());

        // « Annuler »: refused, and the device that insists is refused without a question.
        let asking = authorize();
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        asked.answer(None);
        assert_eq!(
            error_name(asking.join().unwrap()),
            "org.bluez.Error.Rejected"
        );
        assert!(matches!(next(&mut events), Event::Done(_, false)));
        let asking = authorize();
        assert_eq!(
            error_name(asking.join().unwrap()),
            "org.bluez.Error.Rejected"
        );
        let asking = call(
            &bluez.connection,
            &own,
            "RequestConfirmation",
            (device(PHONE), 5u32),
        );
        assert_eq!(
            error_name(asking.join().unwrap()),
            "org.bluez.Error.Rejected"
        );
        assert!(quiet(&mut events));

        // A question BlueZ takes back gives « Canceled », and the sheet is told.
        let asking = call(
            &bluez.connection,
            &own,
            "RequestConfirmation",
            (device(KEYBOARD), 9u32),
        );
        let Event::Asked(asked) = next(&mut events) else {
            panic!("a question was expected");
        };
        call(&bluez.connection, &own, "Cancel", ())
            .join()
            .unwrap()
            .expect("cancelled");
        assert_eq!(next(&mut events), Event::Cancelled(asked.cookie.clone()));
        drop(asked);
        assert_eq!(
            error_name(asking.join().unwrap()),
            "org.bluez.Error.Canceled"
        );
    }

    /// The fail-safe: when the agent cannot register, nothing of it is on the bus, and BlueZ
    /// is as without a default agent.
    #[test]
    fn refused_by_bluez_nothing_is_left_on_the_bus() {
        for refuses in ["register", "default"] {
            let bus = Bus::start(refuses);
            let bluez = bus.bluez(Some(refuses));
            let (session, _events) = bus.agent();
            let own = session.unique_name().unwrap().to_string();
            assert!(!bus.served(&session), "{refuses}");
            assert!(
                !*bluez.pairable.lock().unwrap(),
                "not pairable without an agent"
            );
            let calls = bluez.calls.lock().unwrap().clone();
            match refuses {
                "register" => assert!(calls.is_empty(), "{calls:?}"),
                // Registered, then not made the default one: unregistered.
                _ => assert_eq!(
                    calls,
                    [
                        format!("{own} register {} KeyboardDisplay", agent::PATH),
                        format!("{own} unregister {}", agent::PATH),
                    ]
                ),
            }
        }
    }

    /// BlueZ that starts after the session, or again: the agent is registered with it then.
    #[test]
    fn bluez_that_starts_later_or_again_is_registered_with() {
        let bus = Bus::start("later");
        let (session, mut events) = bus.agent();
        let own = session.unique_name().unwrap().to_string();
        assert!(!bus.served(&session), "nothing without BlueZ");
        for _ in 0..2 {
            let bluez = bus.bluez(None);
            until("the agent is the default one", || {
                bluez.calls.lock().unwrap().len() == 2
            });
            assert!(bus.served(&session));
            let asking = call(
                &bluez.connection,
                &own,
                "RequestConfirmation",
                (device(KEYBOARD), 1u32),
            );
            let Event::Asked(asked) = next(&mut events) else {
                panic!("a question was expected");
            };
            asked.answer(YES());
            asking.join().unwrap().expect("confirmed");
            assert!(matches!(next(&mut events), Event::Done(_, false)));
            // BlueZ stops: its agent goes with it.
            drop(bluez);
            until("the agent is gone", || !bus.served(&session));
        }
    }
}
