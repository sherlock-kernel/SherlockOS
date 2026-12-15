//! `org.freedesktop.impl.portal.Account` on a private bus (its own `dbus-daemon`, nothing of the
//! user's session nor of the system), called as `xdg-desktop-portal` calls it (lot UX-07b).
//! The sheet started is a script that records what it was asked and answers like
//! `sherlock-portal --ask`; AccountsService is a stand-in that knows one fictitious user.
//! Nothing of the user is told unless the sheet said its word; a sheet that cannot show, and
//! a user that cannot be read, go to the other backend; without one the call fails.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    use portal::access::{CANCELLED, FAILED, Request, SUCCESS};
    use portal::account::Account;
    use sherlock_ui::access::Kind;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    const INTERFACE: &str = "org.freedesktop.impl.portal.Account";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const BACKEND: &str = "org.freedesktop.impl.portal.desktop.sherlockos";
    const OTHER: &str = "org.freedesktop.impl.portal.desktop.test";
    const HANDLE: &str = "/org/freedesktop/portal/desktop/request/1_2/t1";
    const USER: &str = "/org/freedesktop/Accounts/User1000";

    type Options = HashMap<String, OwnedValue>;

    /// AccountsService's stand-in: whoever asks is its one user.
    struct Accounts;

    #[zbus::interface(name = "org.freedesktop.Accounts")]
    impl Accounts {
        fn find_user_by_id(&self, _id: i64) -> OwnedObjectPath {
            OwnedObjectPath::try_from(USER).unwrap()
        }
    }

    /// The user it knows.
    struct Known {
        name: String,
        real: String,
        icon: String,
    }

    #[zbus::interface(name = "org.freedesktop.Accounts.User")]
    impl Known {
        #[zbus(property)]
        fn user_name(&self) -> String {
            self.name.clone()
        }

        #[zbus(property)]
        fn real_name(&self) -> String {
            self.real.clone()
        }

        #[zbus(property)]
        fn icon_file(&self) -> String {
            self.icon.clone()
        }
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
                std::env::temp_dir().join(format!("portal-account-{name}-{}", std::process::id()));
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

        /// AccountsService's stand-in on this bus, knowing `real` (`name`) and its picture.
        fn accounts(&self, name: &str, real: &str, icon: &Path) -> zbus::blocking::Connection {
            let known = Known {
                name: name.to_owned(),
                real: real.to_owned(),
                icon: icon.display().to_string(),
            };
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .name("org.freedesktop.Accounts")
                .unwrap()
                .serve_at("/org/freedesktop/Accounts", Accounts)
                .unwrap()
                .serve_at(USER, known)
                .unwrap()
                .build()
                .unwrap()
        }

        /// The backend on this bus, its sheet `sheet`, `fallback` taking what it cannot ask;
        /// it looks for AccountsService on this bus, never on the system's.
        fn serve(&self, sheet: &Path, fallback: Option<&str>) -> zbus::blocking::Connection {
            let accounts = self.connect().inner().clone();
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .name(BACKEND)
                .unwrap()
                .serve_at(PATH, Account::new(sheet, fallback).on(accounts))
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

        /// A picture's file in the bus's folder, its name one an address must write around.
        fn picture(&self) -> PathBuf {
            let path = self.dir.join("ma photo.png");
            std::fs::write(&path, b"not a real picture").unwrap();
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

    /// `GetUserInformation` as the frontend calls it, the application giving `reason`.
    fn ask(client: &zbus::blocking::Connection, reason: &str) -> (u32, Options) {
        let handle = zbus::zvariant::ObjectPath::try_from(HANDLE).unwrap();
        let mut options = Options::new();
        if !reason.is_empty() {
            options.insert(
                String::from("reason"),
                OwnedValue::try_from(Value::from(reason)).unwrap(),
            );
        }
        let reply = client
            .call_method(
                Some(BACKEND),
                PATH,
                Some(INTERFACE),
                "GetUserInformation",
                &(handle, "org.example.Appels", "wayland:abc", options),
            )
            .unwrap();
        reply.body().deserialize().unwrap()
    }

    fn told(results: &Options, key: &str) -> Option<String> {
        let value = results.get(key)?;
        <&str>::try_from(value).ok().map(str::to_owned)
    }

    #[test]
    fn the_user_is_told_only_once_the_sheet_said_its_word() {
        let bus = Bus::start("tells");
        let picture = bus.picture();
        let _accounts = bus.accounts("camille", "Camille Martin", &picture);
        let sheet = bus.sheet("allows", "echo allow");
        let _backend = bus.serve(&sheet, None);
        let (response, results) = ask(&bus.connect(), "Pour ton profil");
        assert_eq!(response, SUCCESS);
        assert_eq!(told(&results, "id").as_deref(), Some("camille"));
        assert_eq!(told(&results, "name").as_deref(), Some("Camille Martin"));
        // The picture, as an address: the space of its name written around.
        let image = told(&results, "image").expect("the picture's address");
        assert!(image.starts_with("file:///"), "{image}");
        assert!(image.ends_with("/ma%20photo.png"), "{image}");
        // The sheet was started as the access sheet, and asked the account's question: who
        // asks, who would be told, and the application's own reason.
        let arg = std::fs::read_to_string(bus.dir.join("asked.arg")).unwrap();
        assert_eq!(arg.trim(), "--ask");
        let asked = bus.asked();
        assert_eq!(asked.app_id, "org.example.Appels");
        assert_eq!(asked.kind, Some(Kind::Account));
        assert_eq!(asked.subtitle, "Camille Martin (camille)");
        assert_eq!(asked.body, "Pour ton profil");

        // « Refuser », or a sheet that says anything else: refused, and nothing is told.
        for (name, body) in [("refuses", "true"), ("babbles", "echo yes; echo allow")] {
            let bus = Bus::start(name);
            let _accounts = bus.accounts("camille", "Camille Martin", &picture);
            let sheet = bus.sheet(name, body);
            let _backend = bus.serve(&sheet, None);
            let (response, results) = ask(&bus.connect(), "");
            assert_eq!(response, CANCELLED, "{name}");
            assert!(results.is_empty(), "{name}: {results:?}");
        }
    }

    #[test]
    fn an_account_without_a_full_name_or_a_picture_tells_what_it_has() {
        let bus = Bus::start("bare");
        // No full name, and a picture's file that is not there.
        let _accounts = bus.accounts("camille", "", &bus.dir.join("missing.png"));
        let sheet = bus.sheet("allows", "echo allow");
        let _backend = bus.serve(&sheet, None);
        let (response, results) = ask(&bus.connect(), "");
        assert_eq!(response, SUCCESS);
        assert_eq!(told(&results, "id").as_deref(), Some("camille"));
        assert_eq!(told(&results, "name").as_deref(), Some("camille"));
        assert!(!results.contains_key("image"), "{results:?}");
        let asked = bus.asked();
        assert_eq!(asked.subtitle, "camille");
        assert_eq!(asked.body, "");
    }

    /// The other backend, as GTK's would answer: it records who asked, and refuses.
    struct Other(Arc<Mutex<Vec<String>>>);

    #[zbus::interface(name = "org.freedesktop.impl.portal.Account")]
    impl Other {
        fn get_user_information(
            &self,
            _handle: zbus::zvariant::ObjectPath<'_>,
            app_id: String,
            _window: String,
            _options: Options,
        ) -> (u32, Options) {
            self.0.lock().unwrap().push(app_id);
            (CANCELLED, Options::new())
        }
    }

    #[test]
    fn what_the_sheet_cannot_ask_goes_to_the_other_backend_and_a_failure_tells_nothing() {
        let bus = Bus::start("fallback");
        let picture = bus.picture();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let _other = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name(OTHER)
            .unwrap()
            .serve_at(PATH, Other(asked.clone()))
            .unwrap()
            .build()
            .unwrap();
        // A user that cannot be read (no AccountsService on the bus): the other backend, the
        // sheet not even started.
        let allows = bus.sheet("allows", "echo allow");
        {
            let _backend = bus.serve(&allows, Some(OTHER));
            let (response, results) = ask(&bus.connect(), "");
            assert_eq!(response, CANCELLED);
            assert!(results.is_empty());
            assert!(!bus.dir.join("asked").exists(), "the sheet was started");
        }
        assert_eq!(*asked.lock().unwrap(), ["org.example.Appels"]);
        // A sheet that cannot start, and one that ends in failure after saying « allow »: the
        // other backend's answer is the answer, here a refusal.
        let accounts = bus.accounts("camille", "Camille Martin", &picture);
        let failing = bus.sheet("fails", "echo allow; exit 1");
        for sheet in [Path::new("/nonexistent/sheet"), failing.as_path()] {
            let _backend = bus.serve(sheet, Some(OTHER));
            let (response, results) = ask(&bus.connect(), "");
            assert_eq!(response, CANCELLED);
            assert!(results.is_empty(), "{results:?}");
        }
        assert_eq!(asked.lock().unwrap().len(), 3);
        // Without another backend the call fails, and still tells nothing.
        {
            let _backend = bus.serve(&failing, None);
            let (response, results) = ask(&bus.connect(), "");
            assert_eq!(response, FAILED);
            assert!(results.is_empty(), "{results:?}");
        }
        drop(accounts);
        let _backend = bus.serve(&allows, None);
        let (response, results) = ask(&bus.connect(), "");
        assert_eq!(response, FAILED);
        assert!(results.is_empty(), "{results:?}");
    }
}
