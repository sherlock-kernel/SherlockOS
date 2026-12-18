//! The server on a private session bus, started for each test with its own configuration (no
//! service activation, nothing of the user's session): `Notify`, replacement, closing,
//! expiry, actions, Do not disturb, urgency, and the name already taken.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{self, Receiver};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use notifications::bring::Target;
    use notifications::core::{Core, Event, Sink};
    use notifications::history;
    use notifications::layout;
    use notifications::origin::Resolver;
    use notifications::server::{self, INTERFACE, NAME, PATH};
    use notifications_config::{Follower, NotificationsConfig};
    use sherlock_ui::notifications as ui;
    use zbus::blocking::{Connection, MessageIterator, connection};
    use zbus::zvariant::Value;

    /// A private bus: its own `dbus-daemon`, socket in a folder of its own, killed on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("notifications-{name}-{}", std::process::id()));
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
            let stdout = daemon.stdout.take().unwrap();
            BufReader::new(stdout).read_line(&mut address).unwrap();
            Self {
                daemon,
                address: address.trim().to_owned(),
                dir,
            }
        }

        fn connect(&self) -> Connection {
            connection::Builder::address(self.address.as_str())
                .unwrap()
                .build()
                .unwrap()
        }

        /// The daemon on this bus, its events, and the path of its settings file. Its
        /// applications are found among the fixtures of `fixtures` (none by default), never the
        /// session's.
        fn serve(&self) -> (Arc<Core>, Receiver<Event>, PathBuf) {
            self.serve_with(Fixtures::default().resolver(&self.dir))
        }

        fn serve_with(&self, origins: Resolver) -> (Arc<Core>, Receiver<Event>, PathBuf) {
            let (sender, events) = mpsc::channel();
            let sender = Mutex::new(sender);
            let sink: Sink = Box::new(move |event| {
                let _ = sender.lock().unwrap().send(event);
            });
            let settings = self.dir.join("notifications.conf");
            let core = Core::new(sink, Some(Follower::new(settings.clone())));
            core.set_origins(origins);
            let builder = connection::Builder::address(self.address.as_str()).unwrap();
            let served = server::start(builder, &core).unwrap();
            // The connection lives as long as the core: leaked for the test.
            std::mem::forget(served.expect("the name is free on a private bus"));
            (core, events, settings)
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// `Notify` from a client.
    fn notify(
        client: &Connection,
        replaces: u32,
        summary: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        timeout: i32,
    ) -> u32 {
        let body = &(
            "test",
            replaces,
            "",
            summary,
            "<b>Corps</b>",
            actions,
            hints,
            timeout,
        );
        let reply = client
            .call_method(Some(NAME), PATH, Some(INTERFACE), "Notify", body)
            .unwrap();
        reply.body().deserialize().unwrap()
    }

    fn urgency(level: u8) -> HashMap<&'static str, Value<'static>> {
        HashMap::from([("urgency", Value::U8(level))])
    }

    /// The signals of the server, as `(member, id, argument)`.
    fn signals(client: &Connection) -> Receiver<(String, u32, String)> {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(INTERFACE)
            .unwrap()
            .build();
        let iterator = MessageIterator::for_match_rule(rule, client, None).unwrap();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            for message in iterator.flatten() {
                let header = message.header();
                let member = header.member().map(|m| m.to_string()).unwrap_or_default();
                let body = message.body();
                let parsed = match member.as_str() {
                    "NotificationClosed" => body
                        .deserialize::<(u32, u32)>()
                        .map(|(i, r)| (i, r.to_string())),
                    _ => body.deserialize::<(u32, String)>(),
                };
                if let Ok((id, argument)) = parsed
                    && sender.send((member, id, argument)).is_err()
                {
                    return;
                }
            }
        });
        receiver
    }

    fn next(signals: &Receiver<(String, u32, String)>) -> (String, u32, String) {
        signals
            .recv_timeout(Duration::from_secs(5))
            .expect("a signal")
    }

    fn shown(events: &Receiver<Event>) -> Vec<(u32, String)> {
        events
            .try_iter()
            .filter_map(|event| match event {
                Event::Show(note) => Some((note.id, note.summary.clone())),
                Event::Close(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_notification_shows_then_closes() {
        let bus = Bus::start("close");
        let (core, events, _) = bus.serve();
        let client = bus.connect();
        let signals = signals(&client);
        let id = notify(&client, 0, "Build terminé", &[], HashMap::new(), 0);
        assert_eq!(id, 1);
        assert_eq!(shown(&events), [(1, String::from("Build terminé"))]);
        client
            .call_method(
                Some(NAME),
                PATH,
                Some(INTERFACE),
                "CloseNotification",
                &(id,),
            )
            .unwrap();
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("3"))
        );
        assert!(matches!(events.try_recv(), Ok(Event::Close(1))));
        assert!(core.open(id).is_none());
        // Closing it again, or an id never given: the empty error of the specification.
        for id in [id, 99] {
            let closed = client.call_method(
                Some(NAME),
                PATH,
                Some(INTERFACE),
                "CloseNotification",
                &(id,),
            );
            assert!(closed.is_err());
        }

        let reply = client
            .call_method(Some(NAME), PATH, Some(INTERFACE), "GetCapabilities", &())
            .unwrap();
        let capabilities: Vec<String> = reply.body().deserialize().unwrap();
        assert!(
            ["actions", "body", "body-markup"]
                .iter()
                .all(|c| capabilities.iter().any(|x| x == c))
        );
        let reply = client
            .call_method(
                Some(NAME),
                PATH,
                Some(INTERFACE),
                "GetServerInformation",
                &(),
            )
            .unwrap();
        let info: (String, String, String, String) = reply.body().deserialize().unwrap();
        assert_eq!(
            (info.0.as_str(), info.1.as_str(), info.3.as_str()),
            ("notifications", "SherlockOS", "1.2")
        );
    }

    #[test]
    fn replaces_id_updates_the_same_bubble() {
        let bus = Bus::start("replace");
        let (core, events, _) = bus.serve();
        let client = bus.connect();
        let id = notify(&client, 0, "Copie : 10 %", &[], HashMap::new(), 0);
        let again = notify(&client, id, "Copie : 90 %", &[], HashMap::new(), 0);
        assert_eq!(again, id);
        assert_eq!(core.shown(), [id]);
        assert_eq!(
            shown(&events),
            [
                (id, String::from("Copie : 10 %")),
                (id, String::from("Copie : 90 %"))
            ]
        );
        // An id this daemon never gave is not taken over.
        assert_eq!(notify(&client, 77, "Autre", &[], HashMap::new(), 0), id + 1);
    }

    #[test]
    fn notifications_expire_except_critical_ones() {
        let bus = Bus::start("expire");
        let (core, events, _) = bus.serve();
        let client = bus.connect();
        let signals = signals(&client);
        let critical = notify(&client, 0, "Batterie faible", &[], urgency(2), 100);
        let id = notify(&client, 0, "Court", &[], HashMap::new(), 100);
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("1"))
        );
        assert!(
            events
                .try_iter()
                .any(|e| matches!(e, Event::Close(i) if i == id))
        );
        assert!(core.open(critical).is_some_and(|n| n.timeout.is_none()));
        // Without a timeout from the application: the default one.
        let default = notify(&client, 0, "Défaut", &[], urgency(1), -1);
        assert_eq!(
            core.open(default).and_then(|n| n.timeout),
            Some(ui::DEFAULT_TIMEOUT)
        );
        std::thread::sleep(Duration::from_millis(300));
        assert!(core.open(critical).is_some());
    }

    #[test]
    fn actions_are_invoked_then_close() {
        let bus = Bus::start("actions");
        let (core, _events, _) = bus.serve();
        let client = bus.connect();
        let signals = signals(&client);
        let actions = ["default", "Ouvrir", "restart", "Relancer"];
        let id = notify(
            &client,
            0,
            "front-next s'est arrêté",
            &actions,
            HashMap::new(),
            0,
        );
        core.invoke(id, "nothing");
        core.invoke(id, "restart");
        assert_eq!(
            next(&signals),
            (String::from("ActionInvoked"), id, String::from("restart"))
        );
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("2"))
        );
        // A click on the bubble runs its default action, after the activation token of the
        // click when the compositor gave one (`ActivationToken`, lot Q-52).
        let id = notify(&client, 0, "Clic", &actions, HashMap::new(), 0);
        core.click_activated(id, Some("click-token"));
        assert_eq!(
            next(&signals),
            (
                String::from("ActivationToken"),
                id,
                String::from("click-token")
            )
        );
        assert_eq!(
            next(&signals),
            (String::from("ActionInvoked"), id, String::from("default"))
        );
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("2"))
        );
        // Without one, a click only closes it.
        let id = notify(&client, 0, "Sans action", &[], HashMap::new(), 0);
        core.click(id);
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("2"))
        );
        // A resident notification stays after its action.
        let hints = HashMap::from([("resident", Value::Bool(true))]);
        let id = notify(&client, 0, "Résidente", &actions, hints, 0);
        core.invoke(id, "restart");
        assert_eq!(
            next(&signals),
            (String::from("ActionInvoked"), id, String::from("restart"))
        );
        assert!(core.open(id).is_some());
    }

    #[test]
    fn do_not_disturb_hides_all_but_critical_and_keeps_the_history() {
        let bus = Bus::start("dnd");
        let (core, events, settings) = bus.serve();
        let client = bus.connect();
        let signals = signals(&client);
        NotificationsConfig {
            do_not_disturb: true,
            until: None,
        }
        .save(&settings)
        .unwrap();
        let quiet = notify(&client, 0, "Silencieuse", &[], urgency(1), 0);
        let low = notify(&client, 0, "Basse", &[], urgency(0), 0);
        let critical = notify(&client, 0, "Critique", &[], urgency(2), 0);
        assert_eq!(shown(&events), [(critical, String::from("Critique"))]);
        assert_eq!(core.shown(), [critical]);
        let history: Vec<u32> = core.history().iter().map(|n| n.id).collect();
        assert_eq!(history, [critical, low, quiet]);
        // Hidden ones are not kept open: closed by the daemon (reason 4), even without a timeout.
        let mut closed = vec![next(&signals), next(&signals)];
        closed.sort();
        let reason = |id| (String::from("NotificationClosed"), id, String::from("4"));
        assert_eq!(closed, [reason(quiet), reason(low)]);
        assert!(core.open(quiet).is_none() && core.open(low).is_none());
        // Read again at once: the next notification shows.
        NotificationsConfig {
            do_not_disturb: false,
            until: None,
        }
        .save(&settings)
        .unwrap();
        // An end already past (D-23e): Do not disturb holds no more.
        NotificationsConfig {
            do_not_disturb: true,
            until: Some(1),
        }
        .save(&settings)
        .unwrap();
        let after = notify(&client, 0, "Après", &[], urgency(1), 0);
        assert_eq!(shown(&events), [(after, String::from("Après"))]);
    }

    #[test]
    fn an_application_cannot_take_over_the_notification_of_another() {
        let bus = Bus::start("owner");
        let (core, _events, _) = bus.serve();
        let first = bus.connect();
        let second = bus.connect();
        let id = notify(
            &first,
            0,
            "À supprimer ?",
            &["delete", "Supprimer"],
            HashMap::new(),
            0,
        );
        // The second one names it: a new notification, the first one untouched.
        let other = notify(
            &second,
            id,
            "Leurre",
            &["delete", "Ouvrir"],
            HashMap::new(),
            0,
        );
        assert_ne!(other, id);
        let kept = core.open(id).unwrap();
        assert_eq!(kept.summary, "À supprimer ?");
        assert_eq!(kept.actions[0].1, "Supprimer");
        // Nor can it close it.
        let closed = second.call_method(
            Some(NAME),
            PATH,
            Some(INTERFACE),
            "CloseNotification",
            &(id,),
        );
        assert!(closed.is_err());
        assert!(core.open(id).is_some());
        // Its owner still can replace it.
        assert_eq!(
            notify(&first, id, "Mise à jour", &[], HashMap::new(), 0),
            id
        );
    }

    #[test]
    fn a_second_daemon_does_not_take_the_name() {
        let bus = Bus::start("taken");
        let other = bus.connect();
        other.request_name(NAME).unwrap();
        let sink: Sink = Box::new(|_| {});
        let core = Core::new(sink, None);
        let builder = connection::Builder::address(bus.address.as_str()).unwrap();
        assert!(server::start(builder, &core).unwrap().is_none());
    }

    /// `List` of the history interface.
    fn history(client: &Connection) -> Vec<history::Entry> {
        let reply = client
            .call_method(
                Some(NAME),
                history::PATH,
                Some(history::INTERFACE),
                "List",
                &(),
            )
            .unwrap();
        reply.body().deserialize().unwrap()
    }

    /// `Changed` of the history interface, one `()` per signal.
    fn changes(client: &Connection) -> Receiver<()> {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(history::INTERFACE)
            .unwrap()
            .member("Changed")
            .unwrap()
            .build();
        let iterator = MessageIterator::for_match_rule(rule, client, None).unwrap();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            for _ in iterator.flatten() {
                if sender.send(()).is_err() {
                    return;
                }
            }
        });
        receiver
    }

    #[test]
    fn the_history_interface_lists_clears_and_runs_actions() {
        let bus = Bus::start("history");
        let (core, _events, _) = bus.serve();
        let client = bus.connect();
        let signals = signals(&client);
        let changed = changes(&client);
        let first = notify(&client, 0, "Build terminé", &[], HashMap::new(), 0);
        changed.recv_timeout(Duration::from_secs(5)).unwrap();
        let actions = ["restart", "Relancer", "logs", "Voir les logs"];
        let second = notify(&client, 0, "front-next", &actions, urgency(2), 0);
        changed.recv_timeout(Duration::from_secs(5)).unwrap();

        // Newest first, the body as plain text, the actions of the open one.
        let list = history(&client);
        assert_eq!(list.len(), 2);
        let (id, app, summary, body, actions, open, received, ..) = &list[0];
        let (critical, icon) = (&list[0].7, &list[0].8);
        assert_eq!(
            (*id, app.as_str(), summary.as_str(), icon.as_str()),
            (second, "Test", "front-next", "")
        );
        assert_eq!(body, "Corps");
        assert_eq!(
            actions[0],
            (String::from("restart"), String::from("Relancer"))
        );
        assert!(*open && *critical && *received > 1_700_000_000);
        assert_eq!(list[1].0, first);
        assert!(!list[1].7);

        // An action from the centre: `ActionInvoked`, then it closes and stays in the history.
        let invoke = |id: u32, key: &str| {
            client.call_method(
                Some(NAME),
                history::PATH,
                Some(history::INTERFACE),
                "InvokeAction",
                &(id, key),
            )
        };
        invoke(second, "logs").unwrap();
        assert_eq!(
            next(&signals),
            (String::from("ActionInvoked"), second, String::from("logs"))
        );
        assert_eq!(
            next(&signals),
            (
                String::from("NotificationClosed"),
                second,
                String::from("2")
            )
        );
        changed.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!history(&client)[0].5, "closed: no more actions");
        // Closed, or a key it does not have: refused.
        assert!(invoke(second, "logs").is_err());
        assert!(invoke(first, "nothing").is_err());

        // From the centre with the click's activation token (lot Q-52d): `ActivationToken`
        // first. A token too long is not passed on, the action still runs.
        let actions = ["open", "Ouvrir"];
        let invoke_activated = |id: u32, key: &str, token: &str| {
            client.call_method(
                Some(NAME),
                history::PATH,
                Some(history::INTERFACE),
                "InvokeActivated",
                &(id, key, token),
            )
        };
        for token in [String::from("centre-token"), "x".repeat(257)] {
            let id = notify(&client, 0, "Rapport", &actions, HashMap::new(), 0);
            changed.recv_timeout(Duration::from_secs(5)).unwrap();
            invoke_activated(id, "open", &token).unwrap();
            if token.len() <= 256 {
                assert_eq!(
                    next(&signals),
                    (String::from("ActivationToken"), id, token.clone())
                );
            }
            assert_eq!(
                next(&signals),
                (String::from("ActionInvoked"), id, String::from("open"))
            );
            assert_eq!(
                next(&signals),
                (String::from("NotificationClosed"), id, String::from("2"))
            );
            changed.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(invoke_activated(id, "open", "late").is_err());
        }

        // « Tout effacer »: the history goes, the open notification stays on screen.
        client
            .call_method(
                Some(NAME),
                history::PATH,
                Some(history::INTERFACE),
                "Clear",
                &(),
            )
            .unwrap();
        changed.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(history(&client).is_empty());
        assert!(core.open(first).is_some());
    }

    /// What the core asked to bring forward (lot Q-286).
    fn recorder(core: &Core) -> Receiver<Target> {
        let (sender, receiver) = mpsc::channel();
        let sender = Mutex::new(sender);
        core.set_bring(Box::new(move |target: &Target| {
            let _ = sender.lock().unwrap().send(target.clone());
        }));
        receiver
    }

    fn brought(targets: &Receiver<Target>) -> Target {
        targets
            .recv_timeout(Duration::from_secs(5))
            .expect("brought forward")
    }

    /// The signals of a notification go to its application alone, and a click brings the
    /// application forward before it hears of it (lot Q-286): its window when it has one, else
    /// it starts, with the click's token, when the click runs no action of its own.
    #[test]
    fn a_click_brings_the_application_forward_and_its_signals_go_to_it_alone() {
        let bus = Bus::start("bring");
        let (core, _events, _) = bus.serve();
        let targets = recorder(&core);
        let client = bus.connect();
        let signals = signals(&client);
        let other = bus.connect();
        let overheard = signals_of(&other);
        let firefox = HashMap::from([("desktop-entry", Value::from("org.mozilla.firefox"))]);
        let id = notify(
            &client,
            0,
            "Message",
            &["default", "Ouvrir"],
            firefox.clone(),
            0,
        );
        core.click_activated(id, Some("click-token"));
        let target = brought(&targets);
        assert_eq!(target.desktop_entry.as_deref(), Some("org.mozilla.firefox"));
        assert_eq!(target.app_name, "test");
        // The application runs, since it asked for a click: its window only, and the token is
        // the application's, to use as it likes.
        assert!(!target.launch && target.token.is_none());
        for expected in [
            ("ActivationToken", "click-token"),
            ("ActionInvoked", "default"),
            ("NotificationClosed", "2"),
        ] {
            let (member, got, argument) = next(&signals);
            assert_eq!(
                (member.as_str(), got, argument.as_str()),
                (expected.0, id, expected.1)
            );
        }
        // No default action: the window, or the application started with the token.
        let id = notify(&client, 0, "Sans action", &[], firefox.clone(), 0);
        core.click_activated(id, Some("token-2"));
        let target = brought(&targets);
        assert!(target.launch);
        assert_eq!(target.token.as_deref(), Some("token-2"));
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("2"))
        );
        // A button runs the application's action, and brings nothing forward.
        let id = notify(&client, 0, "Bouton", &["reply", "Répondre"], firefox, 0);
        core.invoke(id, "reply");
        assert_eq!(next(&signals).0, "ActionInvoked");
        assert_eq!(next(&signals).0, "NotificationClosed");
        assert!(targets.try_recv().is_err());
        // Another program of the session heard none of it.
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(overheard.try_iter().count(), 0);
    }

    /// The signals of `org.freedesktop.Notifications` that reach `client`, whoever they are
    /// addressed to: what an ordinary program's match rule gets.
    fn signals_of(client: &Connection) -> Receiver<String> {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(INTERFACE)
            .unwrap()
            .build();
        let iterator = MessageIterator::for_match_rule(rule, client, None).unwrap();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            for message in iterator.flatten() {
                let member = message.header().member().map(|m| m.to_string());
                if sender.send(member.unwrap_or_default()).is_err() {
                    return;
                }
            }
        });
        receiver
    }

    /// `Open` of the history: a notification of the centre does what its bubble did, even once
    /// it closed, while its application is still on the bus; gone, the application starts.
    #[test]
    fn a_click_in_the_centre_takes_the_user_to_the_application_even_once_closed() {
        let bus = Bus::start("open");
        let (core, _events, _) = bus.serve();
        let targets = recorder(&core);
        let client = bus.connect();
        let signals = signals(&client);
        let centre = bus.connect();
        let open = |id: u32, token: &str| {
            centre.call_method(
                Some(NAME),
                history::PATH,
                Some(history::INTERFACE),
                "Open",
                &(id, token),
            )
        };
        let thunderbird =
            HashMap::from([("desktop-entry", Value::from("org.mozilla.Thunderbird"))]);
        let actions = ["default", "Ouvrir"];
        // Expired, its application still running.
        let id = notify(&client, 0, "Courrier", &actions, thunderbird.clone(), 1);
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("1"))
        );
        open(id, "centre-token").unwrap();
        let target = brought(&targets);
        assert!(!target.launch);
        assert_eq!(
            target.desktop_entry.as_deref(),
            Some("org.mozilla.Thunderbird")
        );
        assert_eq!(
            next(&signals),
            (
                String::from("ActivationToken"),
                id,
                String::from("centre-token")
            )
        );
        assert_eq!(
            next(&signals),
            (String::from("ActionInvoked"), id, String::from("default"))
        );
        // Still open: as a click on its bubble.
        let id = notify(&client, 0, "Ouverte", &actions, thunderbird.clone(), 0);
        open(id, "").unwrap();
        assert!(!brought(&targets).launch);
        assert_eq!(next(&signals).0, "ActionInvoked");
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("2"))
        );
        // Its application gone: started again, with the token.
        let gone = bus.connect();
        let id = notify(&gone, 0, "Partie", &actions, thunderbird, 0);
        drop(gone);
        // Its connection closed before the click.
        std::thread::sleep(Duration::from_millis(200));
        core.close(id);
        open(id, "late-token").unwrap();
        let target = brought(&targets);
        assert!(target.launch);
        assert_eq!(target.token.as_deref(), Some("late-token"));
        // An id the history does not have.
        assert!(open(999, "").is_err());
    }

    /// Desktop files, icons and processes of a test, in the bus's folder (lot Q-292).
    #[derive(Default)]
    struct Fixtures {
        /// Discord's and Firefox's desktop files, Discord's icon.
        apps: bool,
        /// `/.flatpak-info` in the root of the test's process: a Flatpak sender.
        flatpak_info: Option<&'static str>,
        /// The cgroup of the test's process.
        cgroup: Option<&'static str>,
    }

    impl Fixtures {
        fn resolver(&self, dir: &std::path::Path) -> Resolver {
            let data = dir.join("data");
            let proc = dir.join("proc");
            let _ = std::fs::remove_dir_all(&data);
            let _ = std::fs::remove_dir_all(&proc);
            let applications = data.join("applications");
            std::fs::create_dir_all(&applications).unwrap();
            if self.apps {
                std::fs::write(
                    applications.join("com.discordapp.Discord.desktop"),
                    "[Desktop Entry]\nType=Application\nName=Discord\n\
                     Exec=/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=discord \
                     com.discordapp.Discord\nIcon=com.discordapp.Discord\n\
                     StartupWMClass=discord\n",
                )
                .unwrap();
                std::fs::write(
                    applications.join("org.mozilla.firefox.desktop"),
                    "[Desktop Entry]\nType=Application\nName=Firefox Web Browser\n\
                     Name[fr]=Navigateur web Firefox\nExec=/usr/lib/firefox/firefox %u\n\
                     Icon=org.mozilla.firefox\n",
                )
                .unwrap();
                let icons = data.join("icons/hicolor");
                std::fs::create_dir_all(icons.join("scalable/apps")).unwrap();
                std::fs::write(
                    icons.join("index.theme"),
                    "[Icon Theme]\nName=Hicolor\nDirectories=scalable/apps\n\n[scalable/apps]\n\
                     Size=48\nType=Scalable\nMinSize=16\nMaxSize=512\n",
                )
                .unwrap();
                std::fs::write(
                    icons.join("scalable/apps/com.discordapp.Discord.svg"),
                    "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
                )
                .unwrap();
            }
            let own = proc.join(std::process::id().to_string());
            std::fs::create_dir_all(own.join("root")).unwrap();
            if let Some(info) = self.flatpak_info {
                std::fs::write(own.join("root/.flatpak-info"), info).unwrap();
            }
            if let Some(cgroup) = self.cgroup {
                std::fs::write(own.join("cgroup"), cgroup).unwrap();
            }
            Resolver::new(vec![data], vec![String::from("fr")], proc, Vec::new())
        }
    }

    /// `Notify` with the application name `app` and the hints `hints`.
    fn notify_as(
        client: &Connection,
        app: &str,
        summary: &str,
        hints: HashMap<&str, Value<'_>>,
    ) -> u32 {
        let body = &(
            app,
            0_u32,
            "",
            summary,
            "",
            Vec::<&str>::new(),
            hints,
            0_i32,
        );
        let reply = client
            .call_method(Some(NAME), PATH, Some(INTERFACE), "Notify", body)
            .unwrap();
        reply.body().deserialize().unwrap()
    }

    fn hint(entry: &str) -> HashMap<&'static str, Value<'static>> {
        HashMap::from([("desktop-entry", Value::from(entry.to_owned()))])
    }

    /// The name and icon a notification shows, and the entry a click brings forward.
    fn shown_as(core: &Core, id: u32) -> (String, bool, Option<String>) {
        let note = core.open(id).expect("open");
        use notifications::model::Icon;
        let icon = matches!(
            note.origin.icon,
            Icon::Svg(_) | Icon::Png(_) | Icon::Pixels { .. }
        );
        (
            note.app().to_owned(),
            icon,
            note.app_entry().map(str::to_owned),
        )
    }

    /// An empty application name, or `Electron`, with the `desktop-entry` hint: the desktop
    /// file's name, in the user's language, and its icon (lot Q-292).
    #[test]
    fn the_desktop_entry_hint_names_the_application_of_an_empty_or_generic_name() {
        let bus = Bus::start("origin-hint");
        let fixtures = Fixtures {
            apps: true,
            ..Fixtures::default()
        };
        let (core, _events, _) = bus.serve_with(fixtures.resolver(&bus.dir));
        let client = bus.connect();
        let discord = String::from("com.discordapp.Discord");
        let id = notify_as(&client, "", "Salut", hint("com.discordapp.Discord"));
        assert_eq!(
            shown_as(&core, id),
            (String::from("Discord"), true, Some(discord.clone()))
        );
        // Electron's name and the short hint Chromium derives from the program.
        let id = notify_as(&client, "Electron", "Re", hint("discord"));
        assert_eq!(
            shown_as(&core, id),
            (String::from("Discord"), true, Some(discord.clone()))
        );
        // A generic hint says nothing; a known name does, in the user's language.
        let id = notify_as(
            &client,
            "Firefox Web Browser",
            "Téléchargement",
            hint("electron"),
        );
        let shown = shown_as(&core, id);
        assert_eq!(shown.0, "Navigateur web Firefox");
        assert_eq!(shown.2.as_deref(), Some("org.mozilla.firefox"));
        // The centre lists them under the same names, with the icon of the desktop file.
        let list = history(&client);
        assert_eq!(
            (list[2].1.as_str(), list[2].8.as_str()),
            ("Discord", "com.discordapp.Discord")
        );
        assert_eq!(list[1].1, "Discord");
        assert_eq!(list[0].1, "Navigateur web Firefox");
    }

    /// A Flatpak sending with an empty name and no hint (Discord from Flathub): its process
    /// says which application it is, by `/.flatpak-info` in its root or by its cgroup.
    #[test]
    fn a_flatpak_sender_without_a_name_is_its_application() {
        let bus = Bus::start("origin-flatpak");
        let fixtures = Fixtures {
            apps: true,
            flatpak_info: Some(
                "[Application]\nname=com.discordapp.Discord\nruntime=runtime/org.freedesktop.Platform/x86_64/24.08\n",
            ),
            ..Fixtures::default()
        };
        let (core, _events, _) = bus.serve_with(fixtures.resolver(&bus.dir));
        let client = bus.connect();
        let id = notify_as(&client, "", "Salut", HashMap::new());
        assert_eq!(
            shown_as(&core, id),
            (
                String::from("Discord"),
                true,
                Some(String::from("com.discordapp.Discord"))
            )
        );
        // `Electron` as its name changes nothing.
        let id = notify_as(&client, "electron", "Re", HashMap::new());
        assert_eq!(shown_as(&core, id).0, "Discord");
    }

    #[test]
    fn a_flatpak_known_by_its_cgroup_alone_is_named_after_its_id() {
        let bus = Bus::start("origin-cgroup");
        let fixtures = Fixtures {
            cgroup: Some(
                "0::/user.slice/user-1000.slice/user@1000.service/app.slice/\
                 app-flatpak-com.discordapp.Discord-12345.scope\n",
            ),
            ..Fixtures::default()
        };
        let (core, _events, _) = bus.serve_with(fixtures.resolver(&bus.dir));
        let client = bus.connect();
        let id = notify_as(&client, "", "Salut", HashMap::new());
        // No desktop file in the fixtures: the last part of its id, its icon looked up by it.
        assert_eq!(
            shown_as(&core, id),
            (
                String::from("Discord"),
                false,
                Some(String::from("com.discordapp.Discord"))
            )
        );
        let list = history(&client);
        assert_eq!(list[0].8, "com.discordapp.Discord");
    }

    /// Nothing tells who sent it: « Application », and an empty name for the centre.
    #[test]
    fn an_unknown_sender_is_still_an_application() {
        let bus = Bus::start("origin-unknown");
        let fixtures = Fixtures {
            apps: true,
            ..Fixtures::default()
        };
        let (core, _events, _) = bus.serve_with(fixtures.resolver(&bus.dir));
        let client = bus.connect();
        for app in ["", "Electron", "notify-send"] {
            let id = notify_as(&client, app, "?", HashMap::new());
            let (name, icon, entry) = shown_as(&core, id);
            assert_eq!(name, sherlock_ui::notifications::text::UNKNOWN_APP.get());
            assert!(!icon && entry.is_none());
        }
        assert!(history(&client).iter().all(|entry| entry.1.is_empty()));
        // An unknown name of its own is kept, written sensibly.
        let id = notify_as(&client, "spotify", "Titre", HashMap::new());
        assert_eq!(shown_as(&core, id).0, "Spotify");
    }

    /// Notifications of one application, however each named it, pile up under its name, in the
    /// bubbles and in the centre.
    #[test]
    fn notifications_of_one_application_group_under_its_name() {
        let bus = Bus::start("origin-group");
        let fixtures = Fixtures {
            apps: true,
            flatpak_info: Some("[Application]\nname=com.discordapp.Discord\n"),
            ..Fixtures::default()
        };
        let (core, _events, _) = bus.serve_with(fixtures.resolver(&bus.dir));
        // The portal's backend (a hint, no name) and the application itself (no hint).
        let portal = bus.connect();
        let app = bus.connect();
        let ids = [
            notify_as(&portal, "", "Un", hint("com.discordapp.Discord")),
            notify_as(&app, "", "Deux", HashMap::new()),
            notify_as(&app, "Electron", "Trois", hint("discord")),
        ];
        let apps: Vec<String> = ids
            .iter()
            .rev()
            .map(|&id| core.open(id).unwrap().app().to_owned())
            .collect();
        assert_eq!(apps, ["Discord", "Discord", "Discord"]);
        // One pile: the two older ones behind the newest.
        let piles = layout::piles(&apps, |_| false);
        assert_eq!(piles[0].others, 2);
        assert!(piles[1].behind && piles[2].behind);
        let list = history(&bus.connect());
        assert!(list.iter().all(|entry| entry.1 == "Discord"));
    }

    /// Lot AN-04b: KDE's `inline-reply`. The server says it can; the text typed in the bubble
    /// goes back to the application in `NotificationReplied`, cleaned and bounded, then the
    /// notification closes as after a button. Nothing is sent without the action, nor an empty
    /// text; the centre, which has no field, does not list the action.
    #[test]
    fn a_reply_typed_in_the_bubble_goes_back_to_the_application() {
        let bus = Bus::start("reply");
        let (core, _events, _) = bus.serve();
        let client = bus.connect();
        let signals = signals(&client);
        let reply = client
            .call_method(Some(NAME), PATH, Some(INTERFACE), "GetCapabilities", &())
            .unwrap();
        let capabilities: Vec<String> = reply.body().deserialize().unwrap();
        assert!(capabilities.iter().any(|c| c == "inline-reply"));
        let hints = HashMap::from([(
            "x-kde-reply-placeholder-text",
            Value::from("Répondre à Maman…"),
        )]);
        let id = notify(
            &client,
            0,
            "Maman",
            &["action-0", "Marquer comme lu", "inline-reply", "Répondre"],
            hints,
            0,
        );
        let note = core.open(id).unwrap();
        let texts = note.reply.as_ref().expect("a reply field");
        assert_eq!(
            (texts.label.as_str(), texts.placeholder.as_str()),
            ("Répondre", "Répondre à Maman…")
        );
        let listed = history(&client);
        assert!(listed[0].4.iter().all(|(key, _)| key != "inline-reply"));
        assert!(listed[0].4.iter().any(|(key, _)| key == "action-0"));
        assert!(!core.reply(id, "  \n "), "nothing to send");
        assert!(core.reply(id, " J'arrive\u{7} dans 10 min "));
        assert_eq!(
            next(&signals),
            (
                String::from("NotificationReplied"),
                id,
                String::from("J'arrive dans 10 min")
            )
        );
        assert_eq!(
            next(&signals),
            (String::from("NotificationClosed"), id, String::from("2"))
        );
        assert!(core.open(id).is_none());
        // Without the action, nothing: no field, no signal.
        let other = notify(&client, 0, "Sans réponse", &[], HashMap::new(), 0);
        assert!(core.open(other).unwrap().reply.is_none());
        assert!(!core.reply(other, "non"));
        // A long reply is cut on a character.
        let long = notify(&client, 0, "Long", &["inline-reply", ""], HashMap::new(), 0);
        assert!(core.reply(long, &"é".repeat(5000)));
        let (member, _, text) = next(&signals);
        assert_eq!(member, "NotificationReplied");
        assert!(text.len() <= notifications::model::MAX_REPLY_BYTES && text.starts_with('é'));
    }
}
