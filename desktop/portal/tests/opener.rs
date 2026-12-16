//! `org.freedesktop.impl.portal.AppChooser` on a private bus (its own `dbus-daemon`, nothing
//! of the user's session), called as `xdg-desktop-portal` calls it (lot UX-07c). The sheet
//! started is a script that records what it was asked and answers like
//! `sherlock-portal --ask`; the applications are fictitious ones, never the machine's.
//! Only an application of the list is chosen, and only by the sheet's word; a sheet that
//! cannot show, and a list of which nothing is installed, go to the other backend.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    use portal::access::{CANCELLED, Choice, FAILED, Request, SUCCESS};
    use portal::opener::AppChooser;
    use sherlock_ui::access::Kind;
    use zbus::zvariant::{OwnedValue, Value};

    const INTERFACE: &str = "org.freedesktop.impl.portal.AppChooser";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const BACKEND: &str = "org.freedesktop.impl.portal.desktop.sherlockos";
    const OTHER: &str = "org.freedesktop.impl.portal.desktop.test";
    const HANDLE: &str = "/org/freedesktop/portal/desktop/request/1_2/t1";

    type Options = HashMap<String, OwnedValue>;

    /// The applications this machine is said to have: two of the three the tests offer.
    fn known(ids: &[String]) -> Vec<Choice> {
        ids.iter()
            .filter_map(|id| {
                let (name, icon) = match id.as_str() {
                    "org.gnome.Evince" => ("Visionneur de documents", "/icons/evince.svg"),
                    "firefox" => ("Firefox", ""),
                    _ => return None,
                };
                Some(Choice {
                    id: id.clone(),
                    name: name.to_owned(),
                    icon: icon.to_owned(),
                })
            })
            .collect()
    }

    /// A private bus in a folder of its own, removed with the daemon on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("portal-opener-{name}-{}", std::process::id()));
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

        /// The backend on this bus, its sheet `sheet`, `fallback` taking what it cannot ask;
        /// it knows the fictitious applications, never the machine's.
        fn serve(&self, sheet: &Path, fallback: Option<&str>) -> zbus::blocking::Connection {
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .name(BACKEND)
                .unwrap()
                .serve_at(PATH, AppChooser::new(sheet, fallback).knowing(known))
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

    /// `ChooseApplication` as the frontend calls it for a file: `choices` offered, `last`
    /// chosen the time before.
    fn ask(client: &zbus::blocking::Connection, choices: &[&str], last: &str) -> (u32, Options) {
        let handle = zbus::zvariant::ObjectPath::try_from(HANDLE).unwrap();
        let mut options = Options::new();
        let mut put = |key: &str, text: &str| {
            options.insert(
                key.to_owned(),
                OwnedValue::try_from(Value::from(text)).unwrap(),
            );
        };
        put("content_type", "application/pdf");
        put("filename", "rapport.pdf");
        put("uri", "file:///home/camille/rapport.pdf");
        if !last.is_empty() {
            put("last_choice", last);
        }
        let reply = client
            .call_method(
                Some(BACKEND),
                PATH,
                Some(INTERFACE),
                "ChooseApplication",
                &(
                    handle,
                    "org.example.Appels",
                    "wayland:abc",
                    choices.to_vec(),
                    options,
                ),
            )
            .unwrap();
        reply.body().deserialize().unwrap()
    }

    fn chosen(results: &Options) -> Option<String> {
        let value = results.get("choice")?;
        <&str>::try_from(value).ok().map(str::to_owned)
    }

    const OFFERED: [&str; 3] = ["org.gnome.Evince", "org.example.Absent", "firefox"];

    #[test]
    fn the_application_chosen_is_one_of_the_list_and_the_sheet_s_word() {
        let bus = Bus::start("chooses");
        let sheet = bus.sheet("opens", "echo 'open firefox'");
        let _backend = bus.serve(&sheet, None);
        let (response, results) = ask(&bus.connect(), &OFFERED, "firefox");
        assert_eq!(response, SUCCESS);
        assert_eq!(chosen(&results).as_deref(), Some("firefox"));
        // The sheet was started as the access sheet and asked « Ouvrir avec »: what is
        // opened by its name, the applications this machine has in the portal's order with
        // their names and icons, the last choice.
        let arg = std::fs::read_to_string(bus.dir.join("asked.arg")).unwrap();
        assert_eq!(arg.trim(), "--ask");
        let asked = bus.asked();
        assert_eq!(asked.app_id, "org.example.Appels");
        assert_eq!(asked.kind, Some(Kind::Open));
        assert_eq!(asked.subtitle, "rapport.pdf");
        assert_eq!(asked.chosen, "firefox");
        let listed: Vec<(&str, &str, &str)> = asked
            .choices
            .iter()
            .map(|c| (c.id.as_str(), c.name.as_str(), c.icon.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                (
                    "org.gnome.Evince",
                    "Visionneur de documents",
                    "/icons/evince.svg"
                ),
                ("firefox", "Firefox", ""),
            ]
        );

        // « Annuler », the word of a permission, an application that was not offered or that
        // is not installed, more than one word: nothing is chosen.
        for (name, body) in [
            ("cancels", "true"),
            ("allows", "echo allow"),
            ("another", "echo 'open org.example.Autre'"),
            ("absent", "echo 'open org.example.Absent'"),
            ("babbles", "echo 'open firefox'; echo 'open firefox'"),
        ] {
            let bus = Bus::start(name);
            let sheet = bus.sheet(name, body);
            let _backend = bus.serve(&sheet, None);
            let (response, results) = ask(&bus.connect(), &OFFERED, "");
            assert_eq!(response, CANCELLED, "{name}");
            assert!(results.is_empty(), "{name}: {results:?}");
        }
    }

    /// The other backend, as GTK's would answer: it records what it was offered, and cancels.
    struct Other(Arc<Mutex<Vec<Vec<String>>>>);

    #[zbus::interface(name = "org.freedesktop.impl.portal.AppChooser")]
    impl Other {
        fn choose_application(
            &self,
            _handle: zbus::zvariant::ObjectPath<'_>,
            _app_id: String,
            _window: String,
            choices: Vec<String>,
            _options: Options,
        ) -> (u32, Options) {
            self.0.lock().unwrap().push(choices);
            (CANCELLED, Options::new())
        }
    }

    #[test]
    fn what_the_sheet_cannot_ask_goes_to_the_other_backend_and_a_failure_chooses_nothing() {
        let bus = Bus::start("fallback");
        let offered = Arc::new(Mutex::new(Vec::new()));
        let _other = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name(OTHER)
            .unwrap()
            .serve_at(PATH, Other(offered.clone()))
            .unwrap()
            .build()
            .unwrap();
        // A sheet that cannot show: the other backend is asked, with the whole list.
        let fails = bus.sheet("fails", "echo 'open firefox'; exit 1");
        {
            let _backend = bus.serve(&fails, Some(OTHER));
            let (response, results) = ask(&bus.connect(), &OFFERED, "");
            assert_eq!(response, CANCELLED);
            assert!(results.is_empty());
            assert_eq!(offered.lock().unwrap().len(), 1);
            assert_eq!(offered.lock().unwrap()[0], OFFERED);
        }
        // None of the applications is installed here: the other backend, the sheet not even
        // started.
        let _ = std::fs::remove_file(bus.dir.join("asked"));
        let opens = bus.sheet("opens", "echo 'open firefox'");
        {
            let _backend = bus.serve(&opens, Some(OTHER));
            let (response, _) = ask(&bus.connect(), &["org.example.Absent"], "");
            assert_eq!(response, CANCELLED);
            assert_eq!(offered.lock().unwrap().len(), 2);
            assert!(!bus.dir.join("asked").exists(), "the sheet was started");
        }
        // Without another backend, both fail, and nothing is chosen.
        {
            let _backend = bus.serve(&fails, None);
            let (response, results) = ask(&bus.connect(), &OFFERED, "");
            assert_eq!(response, FAILED);
            assert!(results.is_empty());
            let (response, _) = ask(&bus.connect(), &["org.example.Absent"], "");
            assert_eq!(response, FAILED);
        }
        assert_eq!(offered.lock().unwrap().len(), 2);
    }
}
