//! The password sheet from end to end (lot UX-01): the real agent of the desktop session
//! (`auth_agent::run_with`, what `sherlockos-auth` runs) in front of the compositor, a stand-in
//! for polkit on a private bus started by the test (never the machine's) and a stand-in for its
//! helper.
//!
//! The test plays polkit: it waits for the agent to register for the session, then asks twice.
//! The first question is answered by the fingerprint reader the helper plays; the second is
//! taken back by polkit. Each time the compositor must see the sheet's surface come on the
//! shell socket, above everything, and go once the question is over.
//!
//! Three roles of this same test binary, as in the compositor's `shell_program_globals.rs`: the
//! test, the compositor (its own process, whose environment the test sets) and the agent the
//! compositor's process starts, drawn in software.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use compositor::State;
    use smithay::desktop::layer_map_for_output;
    use smithay::reexports::calloop::EventLoop;
    use system_services::admin::Helper;
    use system_services::agent;
    use zbus::zvariant::{OwnedValue, Value};

    const ROLE: &str = "UX01_ROLE";
    const AGENT_INTERFACE: &str = "org.freedesktop.PolicyKit1.AuthenticationAgent";
    /// How long each step may take on a loaded machine.
    const PATIENCE: Duration = Duration::from_secs(60);

    /// The agents registered: their bus names.
    type Registered = Arc<Mutex<Vec<String>>>;

    /// polkit's authority, as far as an agent needs it.
    struct Authority {
        registered: Registered,
    }

    #[zbus::interface(name = "org.freedesktop.PolicyKit1.Authority")]
    impl Authority {
        fn register_authentication_agent(
            &self,
            #[zbus(header)] header: zbus::message::Header<'_>,
            subject: (String, HashMap<String, OwnedValue>),
            _locale: String,
            path: String,
        ) -> zbus::fdo::Result<()> {
            assert_eq!(subject.0, "unix-session");
            assert_eq!(path, agent::PATH);
            let sender = header.sender().map(ToString::to_string).unwrap_or_default();
            self.registered.lock().unwrap().push(sender);
            Ok(())
        }
    }

    /// A private bus, and polkit's stand-in on it.
    struct Bus {
        daemon: Child,
        address: String,
        registered: Registered,
        polkit: zbus::blocking::Connection,
    }

    impl Bus {
        fn start(dir: &Path) -> Self {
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
                .expect("dbus-daemon (package dbus-daemon) is needed by this test");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            let address = address.trim().to_owned();
            let registered = Registered::default();
            let authority = Authority {
                registered: registered.clone(),
            };
            let polkit = zbus::blocking::connection::Builder::address(address.as_str())
                .unwrap()
                .serve_at("/org/freedesktop/PolicyKit1/Authority", authority)
                .unwrap()
                .name("org.freedesktop.PolicyKit1")
                .unwrap()
                .build()
                .unwrap();
            Self {
                daemon,
                address,
                registered,
                polkit,
            }
        }

        /// The bus name of the agent, once it registered.
        fn agent(&self) -> String {
            wait("the agent registered with polkit", || {
                self.registered.lock().unwrap().first().cloned()
            })
        }

        /// polkit's question `cookie`, on a thread: its answer once the agent ends it.
        fn begin(&self, agent: &str, cookie: &str) -> std::thread::JoinHandle<Result<(), String>> {
            let (address, agent, cookie) =
                (self.address.clone(), agent.to_owned(), cookie.to_owned());
            // The account the test runs as: the owner of its own process.
            let uid =
                std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap());
            std::thread::spawn(move || {
                let bus = zbus::blocking::connection::Builder::address(address.as_str())
                    .unwrap()
                    // The question stays open as long as the user takes.
                    .method_timeout(PATIENCE * 3)
                    .build()
                    .unwrap();
                let identity = ("unix-user", HashMap::from([("uid", Value::from(uid))]));
                bus.call_method(
                    Some(agent.as_str()),
                    agent::PATH,
                    Some(AGENT_INTERFACE),
                    "BeginAuthentication",
                    &(
                        "org.sherlockos.update.settings",
                        "Authentication is required to change the settings of the updates",
                        "",
                        HashMap::from([("polkit.subject-pid", std::process::id().to_string())]),
                        cookie.as_str(),
                        vec![identity],
                    ),
                )
                .map(drop)
                .map_err(|e| e.to_string())
            })
        }

        /// polkit takes the question `cookie` back.
        fn cancel(&self, agent: &str, cookie: &str) {
            self.polkit
                .call_method(
                    Some(agent),
                    agent::PATH,
                    Some(AGENT_INTERFACE),
                    "CancelAuthentication",
                    &(cookie,),
                )
                .unwrap();
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    /// Waits for `found` to give something, `PATIENCE` at most.
    fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
        let until = Instant::now() + PATIENCE;
        loop {
            if let Some(value) = found() {
                return value;
            }
            assert!(Instant::now() < until, "waited too long for: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_file(path: &Path) {
        wait(&format!("{}", path.display()), || {
            path.exists().then_some(())
        });
    }

    /// This test binary again, in another role.
    fn role(name: &str, test: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", test, "--ignored", "--test-threads=1"])
            .env(ROLE, name);
        command
    }

    /// The agent: what `sherlockos-auth` runs, its passwords handed to a stand-in for polkit's
    /// helper. PAM with a fingerprint reader: it tells to place a finger, takes it when the
    /// file `finger` is there, and asks for the password after ten seconds without one.
    #[test]
    #[ignore = "run by the_password_sheet_comes_for_polkits_question_and_goes_with_it"]
    fn sheet_agent() {
        if std::env::var(ROLE).as_deref() != Ok("agent") {
            return;
        }
        let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        let script = dir.join("helper");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nread cookie\necho \"$1 $cookie\" >> '{dir}/asked'\n\
                 echo 'PAM_TEXT_INFO Place your finger on the fingerprint reader'\n\
                 n=0\nwhile [ $n -lt 100 ]; do\n\
                 if [ -e '{dir}/finger' ]; then echo SUCCESS; exit 0; fi\n\
                 sleep 0.1\nn=$((n + 1))\ndone\n\
                 echo 'PAM_PROMPT_ECHO_OFF Password: '\nread password\necho FAILURE\n",
                dir = dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let agent = auth_agent::run_with(Helper::Program(script)).expect("the sheet runs");
        assert!(agent, "the program is the session's agent");
    }

    /// The compositor of a session without a screen, and the agent it starts. It writes
    /// `shown-N` when the sheet's surface comes for the Nth time and `gone-N` when it goes,
    /// until the file `stop` is there.
    #[test]
    #[ignore = "run by the_password_sheet_comes_for_polkits_question_and_goes_with_it"]
    fn sheet_compositor_child() {
        if std::env::var(ROLE).as_deref() != Ok("compositor") {
            return;
        }
        let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        let mut event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        // One screen and the frame callbacks, as `compositor --headless`: the sheet's
        // animations run on them.
        compositor::headless::init(&event_loop, &mut state, &[1.0]).unwrap();
        let name = state.listen(&event_loop).unwrap();
        let mut agent = role("agent", "tests::sheet_agent")
            .env("WAYLAND_DISPLAY", &name)
            // In software: no graphics card is asked anything by a test.
            .env("ICED_BACKEND", "tiny-skia")
            .spawn()
            .unwrap();
        let until = Instant::now() + PATIENCE * 4;
        let (mut shown, mut times) = (false, 0);
        while !dir.join("stop").exists() && Instant::now() < until {
            event_loop
                .dispatch(Some(Duration::from_millis(10)), &mut state)
                .unwrap();
            state.refresh();
            let outputs: Vec<_> = state.space.outputs().cloned().collect();
            let now = outputs.iter().any(|output| {
                layer_map_for_output(output)
                    .layers()
                    .any(|layer| layer.namespace() == auth_agent::NAMESPACE)
            });
            if now != shown {
                shown = now;
                times += usize::from(shown);
                let what = if shown { "shown" } else { "gone" };
                std::fs::write(dir.join(format!("{what}-{times}")), "").unwrap();
            }
        }
        let _ = agent.kill();
        let _ = agent.wait();
        state.shutdown();
        assert!(dir.join("stop").exists(), "the test never said to stop");
    }

    #[test]
    fn the_password_sheet_comes_for_polkits_question_and_goes_with_it() {
        let dir = std::env::temp_dir().join(format!("compositor-ux01-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let bus = Bus::start(&dir);
        let mut compositor = role("compositor", "tests::sheet_compositor_child")
            .env("XDG_RUNTIME_DIR", &dir)
            // polkit is on the system bus: the test's own.
            .env("DBUS_SYSTEM_BUS_ADDRESS", &bus.address)
            // Never the session bus of whoever runs the tests: the keyring's prompter
            // (lot UX-04) is served on the private bus too.
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("XDG_SESSION_ID", "c1")
            // Never the session the tests run in (lot Q-280).
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY")
            .env_remove("SHERLOCKOS_BIN")
            .spawn()
            .unwrap();
        let agent = bus.agent();
        assert!(
            !dir.join("shown-1").exists(),
            "no surface before any question"
        );

        // A question: the sheet comes, and stays as long as nobody answers.
        let first = bus.begin(&agent, "cookie-1");
        wait_for_file(&dir.join("shown-1"));
        assert!(!first.is_finished(), "the question waits for its answer");
        assert!(!dir.join("gone-1").exists());
        // The finger is taken: polkit has its answer without any password, the sheet goes.
        std::fs::write(dir.join("finger"), "").unwrap();
        assert_eq!(first.join().unwrap(), Ok(()));
        wait_for_file(&dir.join("gone-1"));
        std::fs::remove_file(dir.join("finger")).unwrap();

        // Another one, which polkit takes back (the application gave up): refused, and gone.
        let second = bus.begin(&agent, "cookie-2");
        wait_for_file(&dir.join("shown-2"));
        bus.cancel(&agent, "cookie-2");
        assert!(
            second.join().unwrap().is_err(),
            "a question taken back fails"
        );
        wait_for_file(&dir.join("gone-2"));
        // The same program is the keyring's prompter (lot UX-04): it has the name on the
        // session bus, which is this private bus here.
        let probe = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .build()
            .unwrap();
        let dbus = zbus::blocking::fdo::DBusProxy::new(&probe).unwrap();
        let prompter = zbus::names::BusName::try_from(system_services::prompter::NAME).unwrap();
        assert_eq!(
            dbus.name_has_owner(prompter).ok(),
            Some(true),
            "the keyring's prompter is served"
        );
        // The helper was started for each, for the account of the test, with its cookie.
        let asked = std::fs::read_to_string(dir.join("asked")).unwrap();
        let cookies: Vec<&str> = asked
            .lines()
            .filter_map(|line| line.split_whitespace().nth(1))
            .collect();
        assert_eq!(cookies, ["cookie-1", "cookie-2"], "{asked}");

        std::fs::write(dir.join("stop"), "").unwrap();
        let status = compositor.wait().unwrap();
        drop(bus);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(status.success(), "the compositor's side failed");
    }
}
