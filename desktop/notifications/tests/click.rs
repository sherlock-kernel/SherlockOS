//! A click on a notification, end to end without a screen (lot Q-286): a test application on a
//! private session bus sends a notification with a default action and its `desktop-entry`; a
//! fake compositor serves the shell protocol with the application's windows. The click brings
//! the application's window forward through the shell protocol (`bring::activate_on`), then the
//! application hears `ActivationToken` and `ActionInvoked`. The real compositor's side, the token
//! and the `activate` request raising a window that has no keyboard, is
//! `compositor/tests/shell.rs`, `a_click_on_a_notification_brings_its_application_forward…`.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use notifications::bring::{self, Names, Target};
    use notifications::core::{Core, Sink};
    use notifications::server::{self, INTERFACE, NAME, PATH};
    use shell_protocol::server::sherlock_shell_manager_v1::SherlockShellManagerV1;
    use shell_protocol::server::sherlock_shell_toplevel_v1::{
        self as toplevel, SherlockShellToplevelV1,
    };
    use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
    use wayland_server::{Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New};
    use zbus::blocking::{Connection, MessageIterator, connection};
    use zbus::zvariant::Value;

    /// The windows of the fake compositor (`app_id`, activated, minimized), and the
    /// `activate` requests it got, by `app_id` and place in the list.
    struct Compositor {
        windows: Vec<(&'static str, bool, bool)>,
        toplevels: Vec<(usize, SherlockShellToplevelV1)>,
        activated: Arc<Mutex<Vec<(String, usize)>>>,
    }

    impl GlobalDispatch<SherlockShellManagerV1, ()> for Compositor {
        fn bind(
            state: &mut Self,
            display: &DisplayHandle,
            client: &Client,
            resource: New<SherlockShellManagerV1>,
            _: &(),
            init: &mut DataInit<'_, Self>,
        ) {
            let manager = init.init(resource, ());
            for (index, (app_id, active, minimized)) in state.windows.iter().enumerate() {
                let toplevel = client
                    .create_resource::<SherlockShellToplevelV1, (), Self>(display, 10, ())
                    .unwrap();
                manager.toplevel(&toplevel);
                toplevel.id(index as u32 + 1);
                toplevel.app_id(String::from(*app_id));
                let mut flags = Vec::new();
                if *active {
                    flags.extend((toplevel::State::Activated as u32).to_ne_bytes());
                }
                if *minimized {
                    flags.extend((toplevel::State::Minimized as u32).to_ne_bytes());
                }
                toplevel.state(flags);
                state.toplevels.push((index, toplevel));
            }
            manager.done();
        }
    }

    impl Dispatch<SherlockShellManagerV1, ()> for Compositor {
        fn request(
            _: &mut Self,
            _: &Client,
            _: &SherlockShellManagerV1,
            _: <SherlockShellManagerV1 as wayland_server::Resource>::Request,
            _: &(),
            _: &DisplayHandle,
            _: &mut DataInit<'_, Self>,
        ) {
        }
    }

    impl Dispatch<SherlockShellToplevelV1, ()> for Compositor {
        fn request(
            state: &mut Self,
            _: &Client,
            resource: &SherlockShellToplevelV1,
            request: toplevel::Request,
            _: &(),
            _: &DisplayHandle,
            _: &mut DataInit<'_, Self>,
        ) {
            if let toplevel::Request::Activate = request
                && let Some((index, _)) = state.toplevels.iter().find(|(_, t)| t == resource)
            {
                let app_id = state.windows[*index].0.to_owned();
                let mut activated = state
                    .activated
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                activated.push((app_id, *index));
            }
        }
    }

    struct NoData;

    impl ClientData for NoData {
        fn initialized(&self, _: ClientId) {}
        fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
    }

    /// The fake compositor on a thread; each `connect` is a new client of its shell socket.
    struct Fake {
        clients: Mutex<Sender<UnixStream>>,
        activated: Arc<Mutex<Vec<(String, usize)>>>,
    }

    impl Fake {
        fn start(windows: Vec<(&'static str, bool, bool)>) -> Arc<Self> {
            let activated = Arc::new(Mutex::new(Vec::new()));
            let (clients, incoming) = mpsc::channel::<UnixStream>();
            let shared = Arc::clone(&activated);
            std::thread::spawn(move || {
                let mut display = Display::<Compositor>::new().unwrap();
                display
                    .handle()
                    .create_global::<Compositor, SherlockShellManagerV1, ()>(10, ());
                let mut state = Compositor {
                    windows,
                    toplevels: Vec::new(),
                    activated: shared,
                };
                loop {
                    match incoming.try_recv() {
                        Ok(stream) => {
                            let _ = display.handle().insert_client(stream, Arc::new(NoData));
                        }
                        Err(mpsc::TryRecvError::Disconnected) => return,
                        Err(mpsc::TryRecvError::Empty) => {}
                    }
                    let _ = display.dispatch_clients(&mut state);
                    let _ = display.flush_clients();
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
            Arc::new(Self {
                clients: Mutex::new(clients),
                activated,
            })
        }

        fn connect(&self) -> wayland_client::Connection {
            let (ours, theirs) = UnixStream::pair().unwrap();
            self.clients.lock().unwrap().send(theirs).unwrap();
            wayland_client::Connection::from_socket(ours).unwrap()
        }

        fn activated(&self) -> Vec<(String, usize)> {
            self.activated
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    /// A private session bus, killed on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("notif-{name}-{}", std::process::id()));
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

        fn connect(&self) -> Connection {
            connection::Builder::address(self.address.as_str())
                .unwrap()
                .build()
                .unwrap()
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// The test application: what it hears of its notifications, with the `activate` requests
    /// the compositor had got by then.
    fn listen(app: &Connection, fake: &Arc<Fake>) -> Receiver<(String, String, usize)> {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(INTERFACE)
            .unwrap()
            .build();
        let iterator = MessageIterator::for_match_rule(rule, app, None).unwrap();
        let (sender, receiver) = mpsc::channel();
        let fake = Arc::clone(fake);
        std::thread::spawn(move || {
            for message in iterator.flatten() {
                let member = message.header().member().map(|m| m.to_string());
                let body = message.body();
                let argument = match body.deserialize::<(u32, String)>() {
                    Ok((_, argument)) => argument,
                    Err(_) => body
                        .deserialize::<(u32, u32)>()
                        .map(|(_, reason)| reason.to_string())
                        .unwrap_or_default(),
                };
                let seen = (member.unwrap_or_default(), argument, fake.activated().len());
                if sender.send(seen).is_err() {
                    return;
                }
            }
        });
        receiver
    }

    #[test]
    fn a_click_raises_the_window_of_the_application_then_runs_its_default_action() {
        let fake = Fake::start(vec![
            ("org.test.Mail", false, false),
            ("evidence", true, false),
            ("org.test.Mail", false, true),
        ]);
        let bus = Bus::start("click");
        let sink: Sink = Box::new(|_| {});
        let core = Core::new(sink, None);
        let served = server::start(
            connection::Builder::address(bus.address.as_str()).unwrap(),
            &core,
        );
        std::mem::forget(served.unwrap().unwrap());
        let shell = Arc::clone(&fake);
        core.set_bring(Box::new(move |target: &Target| {
            let names = Names::of(target, None);
            bring::activate_on(&shell.connect(), &names).unwrap();
        }));

        let app = bus.connect();
        let heard = listen(&app, &fake);
        let hints = HashMap::from([("desktop-entry", Value::from("org.test.Mail.desktop"))]);
        let body = &(
            "Mail",
            0u32,
            "",
            "Nouveau message",
            "De : Watson",
            ["default", "Ouvrir"].as_slice(),
            hints,
            0i32,
        );
        let reply = app
            .call_method(Some(NAME), PATH, Some(INTERFACE), "Notify", body)
            .unwrap();
        let id: u32 = reply.body().deserialize().unwrap();
        core.click_activated(id, Some("click-token"));

        let next = || heard.recv_timeout(Duration::from_secs(5)).unwrap();
        // Its window shown first came forward, not the minimized one nor another application's,
        // before the application heard of the click.
        let (member, argument, activated) = next();
        assert_eq!(
            (member.as_str(), argument.as_str()),
            ("ActivationToken", "click-token")
        );
        assert_eq!(activated, 1);
        assert_eq!(fake.activated(), [(String::from("org.test.Mail"), 0)]);
        let (member, argument, _) = next();
        assert_eq!(
            (member.as_str(), argument.as_str()),
            ("ActionInvoked", "default")
        );
        let (member, argument, _) = next();
        assert_eq!(
            (member.as_str(), argument.as_str()),
            ("NotificationClosed", "2")
        );

        // An application with no window open: nothing to bring forward.
        let names = Names::of(
            &Target {
                desktop_entry: Some(String::from("org.test.Absent")),
                ..Target::default()
            },
            None,
        );
        assert_eq!(bring::activate_on(&fake.connect(), &names), Ok(false));
        assert_eq!(fake.activated().len(), 1);
    }
}
