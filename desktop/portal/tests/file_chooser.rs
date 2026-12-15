//! `org.freedesktop.impl.portal.FileChooser` on a private bus (its own `dbus-daemon`, nothing of
//! the user's session), called as `xdg-desktop-portal` calls it (lot D-75): the picker started
//! is a script that records what it was asked and answers like `evidence --choose`. The
//! request reaches it whole, its answer becomes the results, the frontend's `Close` stops it,
//! and a picker that cannot start hands the call to the other backend.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use portal::files::FileChooser;
    use zbus::zvariant::{OwnedValue, Value};

    const INTERFACE: &str = "org.freedesktop.impl.portal.FileChooser";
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
            let dir = std::env::temp_dir().join(format!("portal-{name}-{}", std::process::id()));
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

        fn connect(&self) -> zbus::blocking::Connection {
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .build()
                .unwrap()
        }

        /// The backend on this bus, its picker `picker`, `fallback` taking the calls it cannot.
        fn serve(&self, picker: &Path, fallback: Option<&str>) -> zbus::blocking::Connection {
            let mut chooser = FileChooser::new(picker.to_path_buf());
            chooser.fallback = fallback.map(str::to_owned);
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .name(BACKEND)
                .unwrap()
                .serve_at(PATH, chooser)
                .unwrap()
                .build()
                .unwrap()
        }

        /// A script in the bus's folder.
        fn script(&self, name: &str, body: &str) -> PathBuf {
            let path = self.dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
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

    fn call(
        client: &zbus::blocking::Connection,
        method: &str,
        handle: &str,
        options: Options,
    ) -> (u32, Options) {
        let handle = zbus::zvariant::ObjectPath::try_from(handle).unwrap();
        let reply = client
            .call_method(
                Some(BACKEND),
                PATH,
                Some(INTERFACE),
                method,
                &(
                    handle,
                    "app.zen_browser.zen",
                    "wayland:abc",
                    "File Upload",
                    options,
                ),
            )
            .unwrap();
        reply.body().deserialize().unwrap()
    }

    fn get<T: TryFrom<OwnedValue>>(results: &Options, key: &str) -> Option<T> {
        T::try_from(results.get(key)?.try_clone().ok()?).ok()
    }

    #[test]
    fn open_file_asks_the_picker_and_answers_its_files() {
        let bus = Bus::start("open");
        let asked = bus.dir.join("asked");
        let picker = bus.script(
            "picker",
            &format!(
                "[ \"$1\" = --choose ] || exit 3\ncat > '{}'\n\
                 printf 'uri\\tfile:///home/e/a%%20b.png\\nchoice\\tq\\tlow\\nfilter\\t0\\nwritable\\t0\\n'",
                asked.display()
            ),
        );
        let _backend = bus.serve(&picker, None);
        let client = bus.connect();
        let filter: (String, Vec<(u32, String)>) = ("Images".into(), vec![(0, "*.png".into())]);
        let choice = (
            "q".to_owned(),
            "Qualité".to_owned(),
            vec![
                ("high".to_owned(), "Haute".to_owned()),
                ("low".to_owned(), "Basse".to_owned()),
            ],
            "high".to_owned(),
        );
        let (response, results) = call(
            &client,
            "OpenFile",
            "/org/freedesktop/portal/desktop/request/1_2/t1",
            options(vec![
                ("filters", Value::from(vec![filter.clone()])),
                ("choices", Value::from(vec![choice])),
                ("current_folder", Value::from(b"/home/e\0".to_vec())),
            ]),
        );
        assert_eq!(response, 0);
        assert_eq!(
            get::<Vec<String>>(&results, "uris"),
            Some(vec!["file:///home/e/a%20b.png".to_owned()])
        );
        assert_eq!(
            get::<Vec<(String, String)>>(&results, "choices"),
            Some(vec![("q".to_owned(), "low".to_owned())])
        );
        assert_eq!(
            get::<(String, Vec<(u32, String)>)>(&results, "current_filter"),
            Some(filter)
        );
        assert_eq!(get::<bool>(&results, "writable"), Some(false));
        // The picker read the whole request.
        let request = file_chooser::Request::decode(&std::fs::read_to_string(&asked).unwrap());
        assert_eq!(request.app_id, "app.zen_browser.zen");
        assert_eq!(request.parent.as_deref(), Some("wayland:abc"));
        assert_eq!(request.title, "File Upload");
        assert_eq!(
            request.current_folder.as_deref(),
            Some(Path::new("/home/e"))
        );
        assert_eq!(request.choices[0].options[1].1, "Basse");
    }

    #[test]
    fn a_picker_closed_by_nothing_chosen_cancels_and_close_stops_it() {
        let bus = Bus::start("close");
        let nothing = bus.script("nothing", "cat >/dev/null");
        let backend = bus.serve(&nothing, None);
        let client = bus.connect();
        let (response, _) = call(
            &client,
            "SaveFile",
            "/org/freedesktop/portal/desktop/request/1_2/t2",
            Options::new(),
        );
        assert_eq!(response, 1, "cancelled");
        drop(backend);

        // A picker that waits for the user: the frontend's Close ends it, cancelled.
        let waits = bus.script("waits", "cat >/dev/null; exec sleep 30");
        let _backend = bus.serve(&waits, None);
        let handle = "/org/freedesktop/portal/desktop/request/1_2/t3";
        let address = bus.address.clone();
        let started = Instant::now();
        let caller = std::thread::spawn(move || {
            let client = zbus::blocking::connection::Builder::address(address.as_str())
                .unwrap()
                .build()
                .unwrap();
            call(&client, "OpenFile", handle, Options::new())
        });
        // The request is exported once the picker runs.
        let closed = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            client
                .call_method(
                    Some(BACKEND),
                    handle,
                    Some("org.freedesktop.impl.portal.Request"),
                    "Close",
                    &(),
                )
                .is_ok()
        });
        assert!(closed, "the request is there to close");
        let (response, _) = caller.join().unwrap();
        assert_eq!(response, 1);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the picker was stopped"
        );
    }

    /// The other backend, as GTK's would answer.
    struct Other;

    #[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
    impl Other {
        fn save_files(
            &self,
            _handle: zbus::zvariant::ObjectPath<'_>,
            app_id: String,
            _parent_window: String,
            _title: String,
            _options: Options,
        ) -> (u32, HashMap<String, OwnedValue>) {
            let uris = vec![format!("file:///from-the-other-backend/{app_id}")];
            let results = HashMap::from([(
                "uris".to_owned(),
                OwnedValue::try_from(Value::from(uris)).unwrap(),
            )]);
            (0, results)
        }
    }

    #[test]
    fn a_picker_that_cannot_start_hands_the_call_to_the_other_backend() {
        let bus = Bus::start("fallback");
        let _other = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name(OTHER)
            .unwrap()
            .serve_at(PATH, Other)
            .unwrap()
            .build()
            .unwrap();
        let _backend = bus.serve(Path::new("/nonexistent/evidence"), Some(OTHER));
        let client = bus.connect();
        let (response, results) = call(
            &client,
            "SaveFiles",
            "/org/freedesktop/portal/desktop/request/1_2/t4",
            options(vec![("files", Value::from(vec![b"a.txt\0".to_vec()]))]),
        );
        assert_eq!(response, 0);
        assert_eq!(
            get::<Vec<String>>(&results, "uris"),
            Some(vec![
                "file:///from-the-other-backend/app.zen_browser.zen".to_owned()
            ])
        );
        // Without another backend, the call fails.
        let bus = Bus::start("no-fallback");
        let _backend = bus.serve(Path::new("/nonexistent/evidence"), None);
        let (response, _) = call(
            &bus.connect(),
            "OpenFile",
            "/org/freedesktop/portal/desktop/request/1_2/t5",
            Options::new(),
        );
        assert_eq!(response, 2);
    }
}
