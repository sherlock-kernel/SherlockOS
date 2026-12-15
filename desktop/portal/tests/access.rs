//! `org.freedesktop.impl.portal.Access` on a private bus (its own `dbus-daemon`, nothing of the
//! user's session), called as `xdg-desktop-portal` calls it (lot UX-07a): the sheet started is
//! a script that records what it was asked and answers like `sherlock-portal --ask`. Only the
//! sheet's own word allows; the frontend's `Close` stops it; a sheet that cannot show, and a
//! question with choices to tick, go to the other backend; without one the call fails, and
//! nothing is ever allowed by a failure.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use portal::access::{Access, CANCELLED, FAILED, Request, SUCCESS};
    use sherlock_ui::access::Kind;
    use zbus::zvariant::{OwnedValue, Value};

    const INTERFACE: &str = "org.freedesktop.impl.portal.Access";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const BACKEND: &str = "org.freedesktop.impl.portal.desktop.sherlockos";
    const OTHER: &str = "org.freedesktop.impl.portal.desktop.test";

    type Options = HashMap<String, OwnedValue>;

    /// A private bus in a folder of its own, removed with the daemon on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("portal-access-{name}-{}", std::process::id()));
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

        fn connect(&self) -> zbus::blocking::Connection {
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .build()
                .unwrap()
        }

        /// The backend on this bus, its sheet `sheet`, `fallback` taking what it cannot ask.
        fn serve(&self, sheet: &Path, fallback: Option<&str>) -> zbus::blocking::Connection {
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .name(BACKEND)
                .unwrap()
                .serve_at(PATH, Access::new(sheet, fallback))
                .unwrap()
                .build()
                .unwrap()
        }

        /// A script in the bus's folder, in the place of `sherlock-portal --ask`: it keeps
        /// what it was asked in `asked`, then does `body`.
        fn sheet(&self, name: &str, body: &str) -> PathBuf {
            let path = self.dir.join(name);
            let asked = self.dir.join("asked");
            let script = format!(
                "#!/bin/sh\necho \"$1\" > {0}.arg\ncat > {0}\n{body}\n",
                asked.display()
            );
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        /// What the sheet was asked.
        fn asked(&self) -> Request {
            Request::decode(&std::fs::read_to_string(self.dir.join("asked")).unwrap())
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn options(pairs: Vec<(&str, Value<'_>)>) -> Options {
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_owned(), OwnedValue::try_from(v).unwrap()))
            .collect()
    }

    /// `AccessDialog` as the frontend calls it for the microphone.
    fn ask(client: &zbus::blocking::Connection, handle: &str, options: Options) -> u32 {
        let handle = zbus::zvariant::ObjectPath::try_from(handle).unwrap();
        let reply = client
            .call_method(
                Some(BACKEND),
                PATH,
                Some(INTERFACE),
                "AccessDialog",
                &(
                    handle,
                    "org.example.Appels",
                    "wayland:abc",
                    "Turn On Microphone?",
                    "Appels wants to use your microphone.",
                    "Access can be changed at any time.",
                    options,
                ),
            )
            .unwrap();
        let (response, _results): (u32, Options) = reply.body().deserialize().unwrap();
        response
    }

    fn microphone() -> Options {
        options(vec![(
            "icon",
            Value::from("audio-input-microphone-symbolic"),
        )])
    }

    const HANDLE: &str = "/org/freedesktop/portal/desktop/request/1_2/t1";

    #[test]
    fn the_sheet_is_asked_and_only_its_own_word_allows() {
        let bus = Bus::start("asks");
        let sheet = bus.sheet("allows", "echo allow");
        let _backend = bus.serve(&sheet, None);
        let client = bus.connect();
        assert_eq!(ask(&client, HANDLE, microphone()), SUCCESS);
        // The sheet was started as the access sheet, with the question whole.
        let arg = std::fs::read_to_string(bus.dir.join("asked.arg")).unwrap();
        assert_eq!(arg.trim(), "--ask");
        let asked = bus.asked();
        assert_eq!(asked.app_id, "org.example.Appels");
        assert_eq!(asked.kind, Some(Kind::Microphone));
        assert_eq!(asked.title, "Turn On Microphone?");
        assert_eq!(asked.subtitle, "Appels wants to use your microphone.");
        // A question whose icon we do not know keeps the portal's words and labels.
        let other = options(vec![
            (
                "icon",
                Value::from("preferences-desktop-wallpaper-symbolic"),
            ),
            ("grant_label", Value::from("Set")),
            ("deny_label", Value::from("Keep")),
        ]);
        assert_eq!(ask(&client, HANDLE, other), SUCCESS);
        let asked = bus.asked();
        assert_eq!(asked.kind, None);
        assert_eq!((asked.allow.as_str(), asked.deny.as_str()), ("Set", "Keep"));

        // « Refuser », or a sheet that says anything else: refused.
        for (name, body) in [("refuses", "true"), ("babbles", "echo yes; echo allow")] {
            let bus = Bus::start(name);
            let sheet = bus.sheet(name, body);
            let _backend = bus.serve(&sheet, None);
            assert_eq!(
                ask(&bus.connect(), HANDLE, microphone()),
                CANCELLED,
                "{name}"
            );
        }
    }

    #[test]
    fn close_stops_the_sheet_and_the_question_is_refused() {
        let bus = Bus::start("close");
        // A sheet left open (the shell becomes the sleep: one process, as the real sheet).
        let sheet = bus.sheet("open", "exec sleep 30");
        let _backend = bus.serve(&sheet, None);
        let asking = {
            let client = bus.connect();
            std::thread::spawn(move || ask(&client, HANDLE, microphone()))
        };
        // Once the sheet runs, the application gives up.
        let started = Instant::now();
        while !bus.dir.join("asked").exists() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the sheet never ran"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let client = bus.connect();
        let closing = Instant::now();
        loop {
            let closed = client.call_method(
                Some(BACKEND),
                HANDLE,
                Some("org.freedesktop.impl.portal.Request"),
                "Close",
                &(),
            );
            if closed.is_ok() {
                break;
            }
            assert!(closing.elapsed() < Duration::from_secs(10), "{closed:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(asking.join().unwrap(), CANCELLED);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the sheet was stopped"
        );
    }

    /// The other backend, as GTK's would answer: it records what it was asked.
    struct Other(Arc<Mutex<Vec<String>>>);

    #[zbus::interface(name = "org.freedesktop.impl.portal.Access")]
    impl Other {
        #[allow(clippy::too_many_arguments)]
        fn access_dialog(
            &self,
            _handle: zbus::zvariant::ObjectPath<'_>,
            app_id: String,
            _parent_window: String,
            title: String,
            _subtitle: String,
            _body: String,
            _options: Options,
        ) -> (u32, Options) {
            self.0.lock().unwrap().push(format!("{app_id}: {title}"));
            (CANCELLED, Options::new())
        }
    }

    #[test]
    fn what_the_sheet_cannot_ask_goes_to_the_other_backend_and_is_never_allowed_by_a_failure() {
        let bus = Bus::start("fallback");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let _other = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name(OTHER)
            .unwrap()
            .serve_at(PATH, Other(asked.clone()))
            .unwrap()
            .build()
            .unwrap();
        // A sheet that cannot start, and one that ends in failure after saying « allow ».
        let failing = bus.sheet("fails", "echo allow; exit 1");
        for sheet in [Path::new("/nonexistent/sheet"), failing.as_path()] {
            let backend = bus.serve(sheet, Some(OTHER));
            // The other backend's answer is the answer: here, a refusal.
            assert_eq!(ask(&bus.connect(), HANDLE, microphone()), CANCELLED);
            drop(backend);
        }
        assert_eq!(asked.lock().unwrap().len(), 2);
        assert_eq!(
            asked.lock().unwrap()[0],
            "org.example.Appels: Turn On Microphone?"
        );
        // Choices to tick, which the sheet does not draw: the other backend, the sheet not
        // even started.
        let allows = bus.sheet("allows", "echo allow");
        let _ = std::fs::remove_file(bus.dir.join("asked"));
        let _backend = bus.serve(&allows, Some(OTHER));
        let choice = (
            "level",
            "Accuracy",
            vec![("exact", "Exact"), ("city", "City")],
            "city",
        );
        let with_choices = options(vec![("choices", Value::from(vec![choice]))]);
        assert_eq!(ask(&bus.connect(), HANDLE, with_choices), CANCELLED);
        assert_eq!(asked.lock().unwrap().len(), 3);
        assert!(!bus.dir.join("asked").exists(), "the sheet was not started");

        // Without another backend, the call fails: never a success.
        let bus = Bus::start("no-fallback");
        let failing = bus.sheet("fails", "echo allow; exit 1");
        for sheet in [Path::new("/nonexistent/sheet"), failing.as_path()] {
            let backend = bus.serve(sheet, None);
            assert_eq!(ask(&bus.connect(), HANDLE, microphone()), FAILED);
            drop(backend);
        }
    }
}
