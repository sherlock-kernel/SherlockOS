//! `org.freedesktop.impl.portal.RemoteDesktop` on a private bus (its own `dbus-daemon`, nothing
//! of the user's session), called as `xdg-desktop-portal` calls it for AnyDesk (lot RD-01): the
//! picker is a script that records what it was asked and answers like `sherlock-portal
//! --pick`, the input a recorder in the place of the compositor. Only the picker's word, or a
//! choice it said to remember, lets the application drive the pointer and the keyboard; the
//! devices not granted, a session closed, and a button that is not a mouse's drive nothing.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    use portal::picker::Request;
    use portal::remote::{Input, RemoteDesktop, Tools};
    use portal::screencast::{ScreenCast, Shares};
    use zbus::zvariant::{ObjectPath, OwnedValue, Value};

    const REMOTE: &str = "org.freedesktop.impl.portal.RemoteDesktop";
    const CAST: &str = "org.freedesktop.impl.portal.ScreenCast";
    const SESSION: &str = "org.freedesktop.impl.portal.Session";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const BACKEND: &str = "org.freedesktop.impl.portal.desktop.sherlockos";
    const APP: &str = "com.anydesk.Anydesk";

    type Options = HashMap<String, OwnedValue>;

    /// What the input was asked, in order.
    static SENT: Mutex<Vec<String>> = Mutex::new(Vec::new());

    struct Recorder;

    fn record(what: String) {
        SENT.lock().unwrap().push(what);
    }

    impl Input for Recorder {
        fn motion(&self, dx: f64, dy: f64) {
            record(format!("motion {dx} {dy}"));
        }
        fn motion_absolute(&self, output: &str, at: (f64, f64), size: (u32, u32)) {
            record(format!("absolute {output} {at:?} {size:?}"));
        }
        fn motion_window(&self, identifier: &str, at: (f64, f64), size: (u32, u32)) {
            record(format!("window {identifier} {at:?} {size:?}"));
        }
        fn button(&self, button: u32, pressed: bool) {
            record(format!("button {button:#x} {pressed}"));
        }
        fn scroll(&self, dx: f64, dy: f64) {
            record(format!("scroll {dx} {dy}"));
        }
        fn wheel(&self, horizontal: bool, steps: i32) {
            record(format!("wheel {horizontal} {steps}"));
        }
        fn key_state(&self, code: u32, pressed: bool) {
            record(format!("key {code} {pressed}"));
        }
        fn keysym_state(&self, keysym: u32, pressed: bool) {
            record(format!("keysym {keysym:#x} {pressed}"));
        }
        fn flush(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    fn recorder() -> Result<Box<dyn Input>, String> {
        Ok(Box::new(Recorder))
    }

    fn sent() -> Vec<String> {
        std::mem::take(&mut *SENT.lock().unwrap())
    }

    /// A private bus in a folder of its own, removed with the daemon on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start() -> Self {
            let dir =
                std::env::temp_dir().join(format!("portal-remote-desktop-{}", std::process::id()));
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

        /// The picker: records what it is asked, then runs `answer.sh`, which the test writes.
        fn picker(&self) -> PathBuf {
            let path = self.dir.join("picker");
            let script = format!(
                "#!/bin/sh\ncat > {0}/asked\nexec sh {0}/answer.sh\n",
                self.dir.display()
            );
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        fn answer(&self, body: &str) {
            let _ = std::fs::remove_file(self.dir.join("asked"));
            std::fs::write(self.dir.join("answer.sh"), body).unwrap();
        }

        fn asked(&self) -> Option<Request> {
            let text = std::fs::read_to_string(self.dir.join("asked")).ok()?;
            Some(Request::decode(&text))
        }

        /// The backend: the screen shares, the remote desktop and the bar's indicator.
        fn serve(&self) -> zbus::blocking::Connection {
            let sessions = Arc::new(Mutex::new(HashMap::new()));
            let tools = Tools {
                picker: self.picker(),
                input: recorder,
            };
            zbus::blocking::connection::Builder::address(self.address.as_str())
                .unwrap()
                .name(BACKEND)
                .unwrap()
                .serve_at(
                    PATH,
                    ScreenCast {
                        sessions: Arc::clone(&sessions),
                        tools: tools.clone(),
                    },
                )
                .unwrap()
                .serve_at(
                    PATH,
                    RemoteDesktop {
                        sessions: Arc::clone(&sessions),
                        tools,
                    },
                )
                .unwrap()
                .serve_at(
                    portal::screencast::SHARES_PATH,
                    Shares {
                        sessions: Arc::clone(&sessions),
                    },
                )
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

    fn options(pairs: Vec<(&str, Value<'_>)>) -> Options {
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_owned(), OwnedValue::try_from(v).unwrap()))
            .collect()
    }

    fn handle(n: u32) -> ObjectPath<'static> {
        ObjectPath::try_from(format!("/org/freedesktop/portal/desktop/request/1_1/r{n}")).unwrap()
    }

    fn session(n: u32) -> ObjectPath<'static> {
        ObjectPath::try_from(format!("/org/freedesktop/portal/desktop/session/1_1/s{n}")).unwrap()
    }

    /// A request of the frontend: its answer code and results.
    fn request(
        bus: &zbus::blocking::Connection,
        interface: &str,
        method: &str,
        body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
    ) -> (u32, Options) {
        let reply = bus
            .call_method(Some(BACKEND), PATH, Some(interface), method, body)
            .unwrap();
        reply.body().deserialize().unwrap()
    }

    /// A `Notify…` call of session `n`.
    fn notify(
        bus: &zbus::blocking::Connection,
        method: &str,
        body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
    ) {
        bus.call_method(Some(BACKEND), PATH, Some(REMOTE), method, body)
            .unwrap();
    }

    fn sharing(bus: &zbus::blocking::Connection) -> Vec<String> {
        let reply = bus
            .call_method(
                Some(BACKEND),
                portal::screencast::SHARES_PATH,
                Some(portal::screencast::SHARES_INTERFACE),
                "Sharing",
                &(),
            )
            .unwrap();
        reply.body().deserialize().unwrap()
    }

    /// CreateSession then SelectDevices of `devices`, `persist` and `restore` as options.
    fn open(
        bus: &zbus::blocking::Connection,
        n: u32,
        devices: u32,
        persist: u32,
        restore: Option<&OwnedValue>,
    ) {
        let created = request(
            bus,
            REMOTE,
            "CreateSession",
            &(handle(n), session(n), APP, Options::new()),
        );
        assert_eq!(created.0, 0);
        let mut asked = vec![
            ("types", Value::from(devices)),
            ("persist_mode", Value::from(persist)),
        ];
        if let Some(restore) = restore {
            asked.push(("restore_data", restore.try_clone().unwrap().into()));
        }
        let selected = request(
            bus,
            REMOTE,
            "SelectDevices",
            &(handle(n), session(n), APP, options(asked)),
        );
        assert_eq!(selected.0, 0);
    }

    fn start(bus: &zbus::blocking::Connection, n: u32) -> (u32, Options) {
        request(
            bus,
            REMOTE,
            "Start",
            &(handle(n), session(n), APP, "", Options::new()),
        )
    }

    #[test]
    fn anydesk_drives_the_desktop_only_once_allowed() {
        let bus = Bus::start();
        let _backend = bus.serve();
        let app = bus.connect();

        // What the backend offers: the keyboard and the pointer, no touch screen.
        let proxy = zbus::blocking::Proxy::new(&app, BACKEND, PATH, REMOTE).unwrap();
        let types: u32 = proxy.get_property("AvailableDeviceTypes").unwrap();
        assert_eq!(types, 3);

        // The user cancels: nothing granted, nothing driven.
        bus.answer("exit 0");
        open(&app, 1, 7, 0, None);
        assert_eq!(start(&app, 1).0, 1);
        notify(
            &app,
            "NotifyPointerMotion",
            &(session(1), Options::new(), 4.0, 2.0),
        );
        assert!(sent().is_empty());
        // The control refused: cancelled too.
        bus.answer("echo allow");
        open(&app, 2, 3, 0, None);
        assert_eq!(start(&app, 2).0, 1);

        // Allowed, and remembered: the picker was asked the devices (no touch screen), without
        // a screen to share, with « Se souvenir de ce choix ».
        bus.answer("printf 'allow\\ncontrol\\nremember\\n'");
        open(&app, 3, 7, 2, None);
        let (code, results) = start(&app, 3);
        assert_eq!(code, 0);
        let asked = bus.asked().expect("the picker asked");
        assert_eq!(asked.app_id, APP);
        assert_eq!((asked.devices, asked.persist, asked.cast), (3, true, false));
        assert_eq!(u32::try_from(&results["devices"]).unwrap(), 3);
        assert!(!bool::try_from(&results["clipboard_enabled"]).unwrap());
        assert_eq!(u32::try_from(&results["persist_mode"]).unwrap(), 2);
        assert!(!results.contains_key("streams"));
        let restore = results["restore_data"].try_clone().unwrap();
        assert_eq!(sharing(&app), [APP]);

        // The calls of the frontend reach the input; a button no mouse has, and a point of a
        // stream the session does not share, do not.
        let none = Options::new();
        notify(&app, "NotifyPointerMotion", &(session(3), &none, 1.5, -2.0));
        notify(
            &app,
            "NotifyPointerButton",
            &(session(3), &none, 0x110, 1u32),
        );
        notify(
            &app,
            "NotifyPointerButton",
            &(session(3), &none, 0x110, 0u32),
        );
        notify(
            &app,
            "NotifyPointerButton",
            &(session(3), &none, 0x14a, 1u32),
        );
        notify(&app, "NotifyPointerAxis", &(session(3), &none, 0.0, 12.5));
        notify(
            &app,
            "NotifyPointerAxisDiscrete",
            &(session(3), &none, 0u32, -2),
        );
        notify(
            &app,
            "NotifyKeyboardKeycode",
            &(session(3), &none, 30, 1u32),
        );
        notify(
            &app,
            "NotifyKeyboardKeycode",
            &(session(3), &none, 30, 0u32),
        );
        notify(
            &app,
            "NotifyKeyboardKeysym",
            &(session(3), &none, 0x61, 1u32),
        );
        notify(
            &app,
            "NotifyPointerMotionAbsolute",
            &(session(3), &none, 42u32, 10.0, 10.0),
        );
        assert_eq!(
            sent(),
            [
                "motion 1.5 -2",
                "button 0x110 true",
                "button 0x110 false",
                "scroll 0 12.5",
                "wheel false -2",
                "key 30 true",
                "key 30 false",
                "keysym 0x61 true",
            ]
        );

        // Closed: the indicator goes, nothing more is driven.
        let closed = app.call_method(Some(BACKEND), session(3), Some(SESSION), "Close", &());
        assert!(closed.is_ok());
        assert!(sharing(&app).is_empty());
        notify(&app, "NotifyPointerMotion", &(session(3), &none, 1.0, 1.0));
        assert!(sent().is_empty());

        // Remembered: not asked again, even with a picker that would fail.
        bus.answer("exit 1");
        open(&app, 4, 3, 2, Some(&restore));
        let (code, results) = start(&app, 4);
        assert_eq!(code, 0);
        assert!(bus.asked().is_none(), "the picker was not started");
        assert_eq!(u32::try_from(&results["devices"]).unwrap(), 3);
        notify(
            &app,
            "NotifyKeyboardKeycode",
            &(session(4), &none, 28, 1u32),
        );
        assert_eq!(sent(), ["key 28 true"]);

        // Only the keyboard granted: the pointer drives nothing.
        bus.answer("printf 'allow\\ncontrol\\n'");
        open(&app, 5, 1, 0, None);
        let (code, results) = start(&app, 5);
        assert_eq!(code, 0);
        assert_eq!(u32::try_from(&results["devices"]).unwrap(), 1);
        assert!(
            !results.contains_key("restore_data"),
            "not asked to remember"
        );
        notify(&app, "NotifyPointerMotion", &(session(5), &none, 1.0, 1.0));
        notify(
            &app,
            "NotifyKeyboardKeysym",
            &(session(5), &none, 0x41, 0u32),
        );
        assert_eq!(sent(), ["keysym 0x41 false"]);

        // More devices than remembered: asked again, and a picker that fails fails the call.
        bus.answer("exit 1");
        let keyboard_only = {
            let restore = portal::persist::Restore {
                devices: 1,
                ..portal::persist::Restore::default()
            };
            OwnedValue::try_from(restore.to_value()).unwrap()
        };
        open(&app, 6, 3, 2, Some(&keyboard_only));
        assert_eq!(start(&app, 6).0, 2);
        assert!(bus.asked().is_some(), "asked again");

        // The screens of a remote desktop are selected on the same session.
        open(&app, 7, 3, 0, None);
        let selected = request(
            &app,
            CAST,
            "SelectSources",
            &(
                handle(70),
                session(7),
                APP,
                options(vec![("types", Value::from(1u32))]),
            ),
        );
        assert_eq!(selected.0, 0);
        // A session of no one: refused.
        let unknown = request(
            &app,
            REMOTE,
            "SelectDevices",
            &(handle(80), session(99), APP, Options::new()),
        );
        assert_eq!(unknown.0, 2);
    }
}
