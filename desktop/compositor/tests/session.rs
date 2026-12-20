//! The start script of the real session (lot D-35b), run with fake programs: a fake compositor
//! that records what it is given and launches the shell part as the real one does, fake shell
//! programs, a fake keyring and polkit agent, and a fake `dbus-update-activation-environment`.
//! Everything runs under `env -i`, with a home and XDG folders of the test's own, and a `PATH`
//! that holds only the fakes and links to the few system tools the script needs: no real
//! service, bus, keyring or agent of the machine is ever reached.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/session/sherlockos-session");

    /// The system tools the script uses, linked into the test's `PATH`.
    const TOOLS: [&str; 14] = [
        "sh", "dirname", "readlink", "mkdir", "mv", "awk", "date", "wc", "cat", "sleep", "env",
        "kill", "rm", "grep",
    ];

    struct Session {
        dir: PathBuf,
    }

    fn write(path: &Path, body: &str) {
        std::fs::write(path, body).unwrap();
        let status = Command::new("chmod").arg("+x").arg(path).status().unwrap();
        assert!(status.success());
    }

    impl Session {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("session-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for sub in ["bin", "path", "home", "run", "out"] {
                std::fs::create_dir_all(dir.join(sub)).unwrap();
            }
            let o = dir.join("out");
            let o = o.display();
            // The compositor records its arguments and environment, then runs the shell part
            // with a display, long enough for the shell programs to start.
            write(
                &dir.join("bin/compositor"),
                &format!(
                    "#!/bin/sh\necho \"$@\" > '{o}/args'\nenv > '{o}/env'\n\
                     [ \"$1\" = --xwayland ] && shift && export DISPLAY=:9\n\
                     WAYLAND_DISPLAY=wayland-test \"$@\" &\nsleep 2\n"
                ),
            );
            for program in [
                "bar",
                "dock",
                "desktop-icons",
                "notifications",
                "sherlockos-autostart",
            ] {
                write(
                    &dir.join("bin").join(program),
                    &format!("#!/bin/sh\necho > '{o}/{program}'\nsleep 3\n"),
                );
            }
            let path = dir.join("path");
            for tool in TOOLS {
                let found = Command::new("sh")
                    .args(["-c", &format!("command -v {tool}")])
                    .output()
                    .unwrap();
                let found = String::from_utf8(found.stdout).unwrap();
                if found.trim().starts_with('/') {
                    std::os::unix::fs::symlink(found.trim(), path.join(tool)).unwrap();
                }
            }
            write(
                &path.join("dbus-update-activation-environment"),
                &format!("#!/bin/sh\necho \"$@\" > '{o}/activation'\n"),
            );
            Self { dir }
        }

        /// A fake program in the test's `PATH`.
        fn fake(&self, name: &str, body: &str) {
            write(&self.dir.join("path").join(name), body);
        }

        /// Runs the script with `vars`, and returns its log.
        fn run(&self, vars: &[(&str, String)]) -> String {
            let (status, log) = self.run_status(vars);
            assert!(status.success(), "{status}");
            log
        }

        /// Runs the script with `vars`, and returns how it ended and its log.
        fn run_status(&self, vars: &[(&str, String)]) -> (std::process::ExitStatus, String) {
            self.run_status_with(&[], vars)
        }

        /// The same, with `args` given to the script.
        fn run_status_with(
            &self,
            args: &[&str],
            vars: &[(&str, String)],
        ) -> (std::process::ExitStatus, String) {
            let d = &self.dir;
            let mut command = Command::new("env");
            command
                .arg("-i")
                .arg(format!("PATH={}", d.join("path").display()))
                .arg(format!("HOME={}", d.join("home").display()))
                .arg(format!("XDG_RUNTIME_DIR={}", d.join("run").display()))
                .arg(format!("SHERLOCKOS_BIN={}", d.join("bin").display()))
                .arg(format!("SHERLOCKOS_DATA={}", d.join("data").display()))
                .arg("SHERLOCKOS_SESSION_BUS=shared");
            for (key, value) in vars {
                command.arg(format!("{key}={value}"));
            }
            let status = command.arg("sh").arg(SCRIPT).args(args).status().unwrap();
            let log = d.join("home/.local/state/sherlockos/session.log");
            (status, std::fs::read_to_string(log).unwrap_or_default())
        }

        /// What a fake wrote in `out/<name>`. The fake `systemctl`'s
        /// `--user show-environment`, which every session asks (lot Q-294), is left out.
        fn out(&self, name: &str) -> String {
            let text = std::fs::read_to_string(self.dir.join("out").join(name)).unwrap_or_default();
            if name != "systemctl" {
                return text;
            }
            text.lines()
                .filter(|line| *line != "--user show-environment")
                .map(|line| format!("{line}\n"))
                .collect()
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn the_session_starts_xwayland_its_keyring_and_its_polkit_agent() {
        let s = Session::new("full");
        let o = s.dir.join("out");
        s.fake(
            "gnome-keyring-daemon",
            &format!(
                "#!/bin/sh\necho \"$@\" > '{}/keyring'\n\
                 echo GNOME_KEYRING_CONTROL=/run/test/keyring\n",
                o.display()
            ),
        );
        let agent = s.dir.join("agent");
        write(
            &agent,
            &format!("#!/bin/sh\necho > '{}/agent'\nsleep 3\n", o.display()),
        );
        let agents = format!(
            "/nowhere/polkit-kde-authentication-agent-1 {}",
            agent.display()
        );
        // The portals started before the session are started again with its environment
        // (lot D-28f), and the document portal is started (lot E-19): fakes that record
        // every call they get.
        for tool in ["pkill", "systemctl"] {
            s.fake(
                tool,
                &format!("#!/bin/sh\necho \"$@\" >> '{}/{tool}'\n", o.display()),
            );
        }
        let log = s.run(&[("SHERLOCKOS_POLKIT_AGENTS", agents)]);
        assert!(s.out("pkill").contains("-x"), "{log}");
        assert!(s.out("pkill").contains("sherlock-portal"), "{log}");
        let restarted = s.out("systemctl");
        assert_eq!(
            restarted.lines().collect::<Vec<_>>(),
            [
                "--user try-restart xdg-desktop-portal-gtk.service xdg-desktop-portal.service",
                "--user start xdg-document-portal.service"
            ]
        );
        assert_eq!(s.out("args").split_whitespace().next(), Some("--xwayland"));
        assert_eq!(s.out("keyring").trim(), "--start --components=secrets");
        let env = s.out("env");
        // The programs' folder is given, not added to the PATH (lot Q-39).
        let (bin, path) = (s.dir.join("bin"), s.dir.join("path"));
        assert!(
            env.lines()
                .any(|l| l == format!("SHERLOCKOS_BIN={}", bin.display())),
            "{env}"
        );
        assert!(
            env.lines().any(|l| l == format!("PATH={}", path.display())),
            "{env}"
        );
        assert!(
            env.contains("GNOME_KEYRING_CONTROL=/run/test/keyring"),
            "{env}"
        );
        assert!(log.contains("keyring: gnome-keyring-daemon"), "{log}");
        let started = format!("polkit agent: {}", agent.display());
        assert!(log.contains(&started), "{log}");
        assert!(o.join("agent").exists(), "{log}");
        assert!(o.join("bar").exists(), "{log}");
        assert!(o.join("sherlockos-autostart").exists(), "{log}");
        // The portals learn the name of the session and where its setting is.
        let activation = s.out("activation");
        assert!(activation.starts_with("--systemd "), "{activation}");
        for var in ["WAYLAND_DISPLAY", "XDG_CURRENT_DESKTOP", "XDG_DATA_DIRS"] {
            assert!(activation.contains(var), "{activation}");
        }
        assert!(env.contains("XDG_CURRENT_DESKTOP=SherlockOS"), "{env}");
        let data = format!("XDG_DATA_DIRS={}:", s.dir.join("data").display());
        assert!(env.contains(&data), "{env}");
        // Without our themes, no dconf database of the session is handed to the bus, and Qt
        // takes its dialogs from its own portal platform theme (lot D-55).
        assert!(!activation.contains("DCONF_PROFILE"), "{activation}");
        assert!(env.lines().any(|l| l == "GTK_USE_PORTAL=1"), "{env}");
        assert!(
            env.lines()
                .any(|l| l == "QT_QPA_PLATFORMTHEME=xdgdesktopportal"),
            "{env}"
        );
    }

    /// Lot D-55: the open and save dialogs come from the FileChooser portal in every toolkit,
    /// and the GTK portal that draws them, started by the bus, reads the dconf database of the
    /// session theme and speaks its language. On the shared bus, that database is taken back
    /// from the services when the session ends.
    #[test]
    fn the_portals_draw_the_dialogs_in_the_theme_and_language_of_the_session() {
        let s = Session::new("dialogs");
        let o = s.dir.join("out");
        let themes = s.dir.join("home/.local/share/sherlockos/themes");
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(themes.join("dconf-profile"), "user-db:sherlockos\n").unwrap();
        write(&themes.join("toolkit-theme"), "#!/bin/sh\nsleep 3\n");
        let config = s.dir.join("home/.config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("locale.conf"),
            "LANG=fr_FR.UTF-8\nLANGUAGE=fr\n",
        )
        .unwrap();
        s.fake(
            "systemctl",
            &format!("#!/bin/sh\necho \"$@\" >> '{}/systemctl'\n", o.display()),
        );
        s.run(&[]);
        let activation = s.out("activation");
        let names: Vec<&str> = activation.split_whitespace().collect();
        for name in ["DCONF_PROFILE", "LANG", "LANGUAGE", "XDG_CURRENT_DESKTOP"] {
            assert!(names.contains(&name), "{name} missing: {activation}");
        }
        // Variables the session does not set are not named.
        assert!(!names.contains(&"LC_TIME"), "{activation}");
        let env = s.out("env");
        let profile = format!("DCONF_PROFILE={}", themes.join("dconf-profile").display());
        for line in [
            profile.as_str(),
            "GTK_USE_PORTAL=1",
            "QT_QPA_PLATFORMTHEME=qt6ct",
        ] {
            assert!(env.lines().any(|l| l == line), "{line} missing:\n{env}");
        }
        let calls = s.out("systemctl");
        let calls: Vec<&str> = calls.lines().collect();
        assert_eq!(
            calls.first(),
            Some(&"--user try-restart xdg-desktop-portal-gtk.service xdg-desktop-portal.service")
        );
        assert_eq!(
            calls.last(),
            Some(&"--user unset-environment DCONF_PROFILE"),
            "{calls:?}"
        );
    }

    /// The shell's renderer choice, found in the session's environment or in the user's
    /// systemd manager, is removed from both; a value the user set alone stays (lot Q-294).
    #[test]
    fn the_shells_renderer_choice_never_reaches_the_session() {
        let s = Session::new("renderer");
        let o = s.dir.join("out");
        s.fake(
            "systemctl",
            &format!(
                "#!/bin/sh\necho \"$@\" >> '{}/systemctl'\n\
                 [ \"$2\" = show-environment ] && \
                 printf 'HOME=/h\\nSHERLOCKOS_SHELL_GPU=VK_DRIVER_FILES\\nVK_DRIVER_FILES=/r.json\\n'\n\
                 exit 0\n",
                o.display()
            ),
        );
        let log = s.run(&[
            ("SHERLOCKOS_SHELL_GPU", String::from("VK_DRIVER_FILES")),
            ("VK_DRIVER_FILES", String::from("/r.json")),
            ("vk_wsi_force_bgra8_unorm_first", String::from("true")),
            ("WGPU_POWER_PREF", String::from("low")),
            ("DRI_PRIME", String::from("1")),
        ]);
        let env = s.out("env");
        for name in [
            "SHERLOCKOS_SHELL_GPU",
            "VK_DRIVER_FILES",
            "vk_wsi_force_bgra8_unorm_first",
            "WGPU_POWER_PREF",
        ] {
            assert!(
                !env.lines().any(|l| l.starts_with(&format!("{name}="))),
                "{name} given to the compositor:\n{env}"
            );
        }
        assert!(env.lines().any(|l| l == "DRI_PRIME=1"), "{env}");
        assert!(
            s.out("systemctl").lines().any(|l| l
                == "--user unset-environment SHERLOCKOS_SHELL_GPU VK_DRIVER_FILES \
                    vk_wsi_force_bgra8_unorm_first WGPU_BACKEND WGPU_POWER_PREF"),
            "{log}"
        );

        // A user's own VK_DRIVER_FILES, without the mark: left as it is, everywhere.
        let s = Session::new("renderer-user");
        let o = s.dir.join("out");
        s.fake(
            "systemctl",
            &format!(
                "#!/bin/sh\necho \"$@\" >> '{}/systemctl'\n\
                 [ \"$2\" = show-environment ] && printf 'VK_DRIVER_FILES=/mine.json\\n'\n\
                 exit 0\n",
                o.display()
            ),
        );
        s.run(&[("VK_DRIVER_FILES", String::from("/mine.json"))]);
        assert!(
            s.out("env")
                .lines()
                .any(|l| l == "VK_DRIVER_FILES=/mine.json")
        );
        assert!(!s.out("systemctl").contains("unset-environment"));
    }

    /// A Qt platform theme the user chose stays (lot D-55).
    #[test]
    fn a_qt_platform_theme_set_before_the_session_stays() {
        let s = Session::new("qt-theme");
        s.run(&[("QT_QPA_PLATFORMTHEME", "kde".into())]);
        let env = s.out("env");
        assert!(
            env.lines().any(|l| l == "QT_QPA_PLATFORMTHEME=kde"),
            "{env}"
        );
    }

    /// The proxy of the old X11 tray (lot D-45b): started with XWayland's display when it is
    /// installed, left out when it is not, or when `SHERLOCKOS_XEMBED=0`.
    /// Lot I-07: the language and the regional formats Control Room wrote reach the programs
    /// of the session; a line a shell would read as more than a word, or another variable,
    /// does not.
    #[test]
    fn the_session_takes_its_language_and_formats_from_locale_conf() {
        let s = Session::new("locale");
        let config = s.dir.join("home/.config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("locale.conf"),
            "LANG=en_US.UTF-8\nLANGUAGE=en:fr\nLC_TIME=fr_FR.UTF-8\n\
             LC_NUMERIC=$(touch pwned)\nPATH=/nowhere\n# a comment\n",
        )
        .unwrap();
        s.run(&[]);
        let env = s.out("env");
        for line in ["LANG=en_US.UTF-8", "LANGUAGE=en:fr", "LC_TIME=fr_FR.UTF-8"] {
            assert!(env.lines().any(|l| l == line), "{line} missing:\n{env}");
        }
        assert!(!env.lines().any(|l| l.starts_with("LC_NUMERIC=")), "{env}");
        assert!(!env.lines().any(|l| l == "PATH=/nowhere"), "{env}");
        assert!(!s.dir.join("pwned").exists() && !s.dir.join("home/pwned").exists());
    }

    #[test]
    fn the_x11_tray_proxy_starts_when_it_is_installed() {
        let s = Session::new("xembed");
        let o = s.dir.join("out");
        s.fake(
            "xembedsniproxy",
            &format!(
                "#!/bin/sh\necho \"$DISPLAY\" > '{}/xembed'\nsleep 3\n",
                o.display()
            ),
        );
        let log = s.run(&[]);
        assert!(log.contains("X11 tray icons: "), "{log}");
        assert_eq!(s.out("xembed").trim(), ":9", "{log}");

        let off = Session::new("xembed-off");
        off.fake(
            "xembedsniproxy",
            &format!(
                "#!/bin/sh\necho > '{}/xembed'\n",
                off.dir.join("out").display()
            ),
        );
        let log = off.run(&[("SHERLOCKOS_XEMBED", String::from("0"))]);
        assert!(!log.contains("X11 tray icons"), "{log}");
        assert!(!off.dir.join("out/xembed").exists(), "{log}");

        // Not installed: nothing said, the shell starts.
        let none = Session::new("xembed-none");
        let log = none.run(&[]);
        assert!(!log.contains("X11 tray icons"), "{log}");
        assert!(none.dir.join("out/bar").exists(), "{log}");
    }

    /// Lot DL-03: the dynamic lock's service starts with the desktop session, when it is
    /// installed, and knows the lock mark; the game mode does not run it (ADR 0074).
    #[test]
    fn the_dynamic_lock_starts_with_the_desktop_only() {
        let script = |o: &std::path::Path| {
            format!(
                "#!/bin/sh\necho \"$SHERLOCKOS_LOCK_MARK\" > '{}/dynamic-lock'\nsleep 3\n",
                o.display()
            )
        };
        let s = Session::new("dynamic-lock");
        write(
            &s.dir.join("bin/sherlockos-dynamic-lock"),
            &script(&s.dir.join("out")),
        );
        let log = s.run(&[]);
        assert!(
            s.out("dynamic-lock").trim().ends_with("sherlockos-locked"),
            "{log}"
        );

        let game = Session::new("dynamic-lock-game");
        write(
            &game.dir.join("bin/sherlockos-dynamic-lock"),
            &script(&game.dir.join("out")),
        );
        write(
            &game.dir.join("bin/sherlockos-games"),
            "#!/bin/sh\nsleep 3\n",
        );
        let (status, log) = game.run_status_with(&["--game"], &[]);
        assert!(status.success(), "{log}");
        assert!(!game.dir.join("out/dynamic-lock").exists(), "{log}");
    }

    /// Lot A-28h: the conversations' service of Sherlock starts with the session, when it is
    /// installed.
    #[test]
    fn the_conversations_service_starts_with_the_session() {
        let s = Session::new("conversations");
        let o = s.dir.join("out");
        write(
            &s.dir.join("bin/sherlock-conversations"),
            &format!(
                "#!/bin/sh\necho \"$@\" > '{}/conversations'\nsleep 3\n",
                o.display()
            ),
        );
        let log = s.run(&[]);
        assert_eq!(s.out("conversations").trim(), "--serve", "{log}");
    }

    /// Lot EB-03: the earbuds' service starts with the desktop session, when it is installed.
    #[test]
    fn the_earbuds_service_starts_with_the_session() {
        let s = Session::new("earbuds");
        let o = s.dir.join("out");
        write(
            &s.dir.join("bin/sherlockos-earbuds"),
            &format!(
                "#!/bin/sh\necho started > '{}/earbuds'\nsleep 3\n",
                o.display()
            ),
        );
        let log = s.run(&[]);
        assert_eq!(s.out("earbuds").trim(), "started", "{log}");
    }

    /// Lot AN-03: the Android phones' service starts with the desktop session, when it is
    /// installed.
    #[test]
    fn the_android_service_starts_with_the_session() {
        let s = Session::new("android");
        let o = s.dir.join("out");
        write(
            &s.dir.join("bin/sherlockos-android"),
            &format!(
                "#!/bin/sh\necho started > '{}/android'\nsleep 3\n",
                o.display()
            ),
        );
        let log = s.run(&[]);
        assert_eq!(s.out("android").trim(), "started", "{log}");
    }

    /// Lot PL-03: Phone Link's service starts with the desktop session, when it is installed.
    #[test]
    fn the_phone_service_starts_with_the_session() {
        let s = Session::new("phone");
        let o = s.dir.join("out");
        write(
            &s.dir.join("bin/sherlockos-phone"),
            &format!(
                "#!/bin/sh\necho started > '{}/phone'\nsleep 3\n",
                o.display()
            ),
        );
        let log = s.run(&[]);
        assert_eq!(s.out("phone").trim(), "started", "{log}");
    }

    /// Lot IC-04: the iCloud service starts with the desktop session, when it is installed.
    #[test]
    fn the_icloud_service_starts_with_the_session() {
        let s = Session::new("icloud");
        let o = s.dir.join("out");
        write(
            &s.dir.join("bin/sherlockos-icloud"),
            &format!(
                "#!/bin/sh\necho started > '{}/icloud'\nsleep 3\n",
                o.display()
            ),
        );
        let log = s.run(&[]);
        assert_eq!(s.out("icloud").trim(), "started", "{log}");
    }

    /// A fake `dbus-send` that answers `NameHasOwner` for `name`: not held for the first `free`
    /// questions, held after, as when the bus starts its own instance of a service.
    fn bus_holds_after(s: &Session, name: &str, free: u32) {
        let o = s.dir.join("out");
        let o = o.display();
        s.fake(
            "dbus-send",
            &format!(
                "#!/bin/sh
case \"$*\" in *\"string:{name}\"*) ;; *) echo '   boolean false'; exit 0 ;; esac
                 n=$(cat '{o}/asked' 2>/dev/null || echo 0)
n=$((n + 1))
echo $n > '{o}/asked'
                 if [ $n -le {free} ]; then echo '   boolean false'; else echo '   boolean true'; fi
"
            ),
        );
    }

    /// The iCloud service writes a line in `out/icloud` each time it starts, and ends at once
    /// with status 0, as a second one that finds the first on the bus does.
    fn icloud_that_finds_the_first(s: &Session) {
        let o = s.dir.join("out");
        write(
            &s.dir.join("bin/sherlockos-icloud"),
            &format!(
                "#!/bin/sh
echo started >> '{}/icloud'
",
                o.display()
            ),
        );
    }

    /// The services the bus also starts (#1427): one the bus started before the session's loop
    /// is left to run, the session starts none of its own and logs no stop (run 50563343427:
    /// `icloud: already running` 5 times, then given up, and the journey failed).
    #[test]
    fn a_bus_service_the_bus_started_first_is_left_to_the_bus() {
        let s = Session::new("bus-first");
        bus_holds_after(&s, "org.sherlockos.ICloud1", 0);
        icloud_that_finds_the_first(&s);
        let log = s.run(&[]);
        assert_eq!(s.out("icloud"), "", "{log}");
        assert!(
            log.contains("sherlockos-icloud already runs on the bus (org.sherlockos.ICloud1)"),
            "{log}"
        );
        assert!(!log.contains("sherlockos-icloud stopped"), "{log}");
        assert!(!log.contains("sherlockos-icloud stopped 5 times"), "{log}");
    }

    /// The race: the session's instance starts, the bus' one won the name, the session's ends at
    /// once with status 0. Not a stop: never started again while the bus' instance runs.
    #[test]
    fn a_second_instance_that_finds_the_first_is_not_a_stop() {
        let s = Session::new("bus-race");
        bus_holds_after(&s, "org.sherlockos.ICloud1", 1);
        icloud_that_finds_the_first(&s);
        let log = s.run(&[]);
        assert_eq!(s.out("icloud"), "started\n", "{log}");
        assert!(!log.contains("sherlockos-icloud stopped"), "{log}");
        assert!(log.contains("already runs on the bus"), "{log}");
    }

    /// Without the name held, a service that ends is a stop as before: started again, and the
    /// four services the bus also starts are all kept with their name.
    #[test]
    fn a_bus_service_that_stops_alone_is_started_again() {
        let s = Session::new("bus-alone");
        bus_holds_after(&s, "org.sherlockos.ICloud1", u32::MAX);
        icloud_that_finds_the_first(&s);
        let log = s.run(&[]);
        assert!(s.out("icloud").lines().count() >= 2, "{log}");
        assert!(
            log.contains("sherlockos-icloud stopped (status 0)"),
            "{log}"
        );
        let script = std::fs::read_to_string(SCRIPT).unwrap();
        for (name, program, folder) in [
            ("org.sherlockos.Earbuds", "sherlockos-earbuds", "earbuds"),
            ("org.sherlockos.Phone", "sherlockos-phone", "phone"),
            (
                "org.sherlockos.ICloud1",
                "sherlockos-icloud",
                "icloud-agent",
            ),
            (
                "org.sherlockos.Android1",
                "sherlockos-android",
                "android-link",
            ),
        ] {
            assert!(
                script.contains(&format!("keep --bus {name} \"$0/{program}\"")),
                "{program} is kept with its name on the bus"
            );
            // The same name and program as the bus' .service file.
            let service = format!(
                "{}/../{folder}/session/{name}.service",
                env!("CARGO_MANIFEST_DIR")
            );
            let service = std::fs::read_to_string(&service).unwrap();
            assert!(service.contains(&format!("Name={name}\n")), "{service}");
            assert!(
                service.contains(&format!("Exec=/usr/lib/sherlockos/{program}\n")),
                "{service}"
            );
        }
    }

    /// Lot UX-01: the password is asked by SherlockOS's own sheet. `sherlockos-auth`, next to
    /// the script, comes before any other agent installed on the system.
    #[test]
    fn the_sessions_own_polkit_agent_comes_before_any_other() {
        let s = Session::new("own-agent");
        let o = s.dir.join("out");
        let own = s.dir.join("bin/sherlockos-auth");
        write(
            &own,
            &format!("#!/bin/sh\necho > '{}/auth'\nsleep 3\n", o.display()),
        );
        // Another agent in the PATH, as lxpolkit on a system that has one.
        s.fake(
            "lxpolkit",
            &format!("#!/bin/sh\necho > '{}/lxpolkit'\nsleep 3\n", o.display()),
        );
        let log = s.run(&[
            ("SHERLOCKOS_XWAYLAND", String::from("0")),
            ("SHERLOCKOS_AUTOSTART", String::from("0")),
        ]);
        let started = format!("polkit agent: {}", own.display());
        assert!(log.contains(&started), "{log}");
        assert!(o.join("auth").exists(), "{log}");
        assert!(!o.join("lxpolkit").exists(), "{log}");
    }

    #[test]
    fn without_agent_nor_keyring_the_session_says_so_and_goes_on() {
        let s = Session::new("bare");
        let log = s.run(&[
            (
                "SHERLOCKOS_POLKIT_AGENTS",
                String::from("/nowhere/agent absent-agent"),
            ),
            ("SHERLOCKOS_XWAYLAND", String::from("0")),
            ("SHERLOCKOS_AUTOSTART", String::from("0")),
            // No PAM service for the lock screen (lot D-25a).
            ("SHERLOCKOS_PAM_DIR", String::from("/nowhere/pam.d")),
        ]);
        assert!(log.contains("warning: no polkit agent installed"), "{log}");
        assert!(
            log.contains("warning: /nowhere/pam.d/sherlockos-lock is missing"),
            "{log}"
        );
        assert!(log.contains("keyring: none"), "{log}");
        assert!(!s.out("args").contains("--xwayland"), "{}", s.out("args"));
        assert!(s.dir.join("out/bar").exists(), "{log}");
        assert!(!s.dir.join("out/sherlockos-autostart").exists(), "{log}");
    }

    /// Lot J-23 (ADR 0062): `--game` starts our Games interface and nothing of the desktop; the
    /// programs learn the mode. The interface is the polkit agent: KDE's is not started (lot
    /// J-60).
    #[test]
    fn the_game_mode_starts_only_the_games_interface() {
        let s = Session::new("game");
        let o = s.dir.join("out");
        let agent = s.dir.join("agent");
        write(
            &agent,
            &format!("#!/bin/sh\necho > '{}/agent'\nsleep 3\n", o.display()),
        );
        write(
            &s.dir.join("bin/sherlockos-games"),
            &format!(
                "#!/bin/sh\necho \"$@\" > '{}/games'\nsleep 3\n",
                o.display()
            ),
        );
        let agents = agent.display().to_string();
        let (status, log) = s.run_status_with(&["--game"], &[("SHERLOCKOS_POLKIT_AGENTS", agents)]);
        assert!(status.success(), "{log}");
        assert_eq!(s.out("games").trim(), "--session", "{log}");
        for program in [
            "bar",
            "dock",
            "desktop-icons",
            "notifications",
            "sherlockos-autostart",
            "agent",
        ] {
            assert!(
                !s.dir.join("out").join(program).exists(),
                "{program}: {log}"
            );
        }
        let env = s.out("env");
        assert!(env.lines().any(|l| l == "SHERLOCKOS_MODE=game"), "{env}");
        assert!(log.contains("mode: game"), "{log}");
    }

    /// Without `sherlockos-games`, the game mode falls back on the desktop, and says so.
    #[test]
    fn the_game_mode_without_the_games_interface_falls_back_on_the_desktop() {
        let s = Session::new("game-missing");
        let (status, log) = s.run_status_with(&["--game"], &[]);
        assert!(status.success(), "{log}");
        assert!(log.contains("sherlockos-games is not installed"), "{log}");
        assert!(s.dir.join("out/bar").exists(), "{log}");
        assert!(s.out("env").lines().any(|l| l == "SHERLOCKOS_MODE=desktop"));
    }

    /// `sherlockos-mode` leaves the mode asked for in the next-mode file; the compositor stops;
    /// the script starts it again in that mode, once, and the session ends after it.
    #[test]
    fn a_requested_mode_restarts_the_compositor_in_that_mode() {
        let s = Session::new("switch");
        let o = s.dir.join("out");
        write(
            &s.dir.join("bin/sherlockos-games"),
            &format!("#!/bin/sh\necho > '{}/games'\nsleep 3\n", o.display()),
        );
        // The first run asks for the game mode and stops; the next ones only count themselves.
        write(
            &s.dir.join("bin/compositor"),
            &format!(
                "#!/bin/sh\necho \"$SHERLOCKOS_MODE\" >> '{o}/modes'\n\
                 [ \"$(wc -l < '{o}/modes')\" -eq 1 ] && echo game > \"$SHERLOCKOS_NEXT_MODE\"\n\
                 exit 0\n",
                o = o.display()
            ),
        );
        let (status, log) = s.run_status_with(&[], &[("SHERLOCKOS_XWAYLAND", String::from("0"))]);
        assert!(status.success(), "{log}");
        assert_eq!(s.out("modes"), "desktop\ngame\n", "{log}");
        assert!(log.contains("switching to the game mode"), "{log}");
        assert!(!s.dir.join("run/sherlockos-next-mode").exists());

        // A file that holds anything else ends the session, as without it.
        let bad = Session::new("switch-bad");
        write(
            &bad.dir.join("bin/compositor"),
            &format!(
                "#!/bin/sh\necho x >> '{o}/modes'\necho nonsense > \"$SHERLOCKOS_NEXT_MODE\"\n",
                o = bad.dir.join("out").display()
            ),
        );
        let (status, log) = bad.run_status_with(&[], &[("SHERLOCKOS_XWAYLAND", String::from("0"))]);
        assert!(status.success(), "{log}");
        assert_eq!(bad.out("modes"), "x\n", "{log}");
        assert!(!bad.dir.join("run/sherlockos-next-mode").exists());
    }

    /// Issue #875: the game scheduler the Games interface started for a game stops with the
    /// game mode, even when the interface ended without stopping it.
    #[test]
    fn the_game_scheduler_left_running_stops_with_the_mode() {
        let s = Session::new("scheduler");
        let o = s.dir.join("out");
        write(&s.dir.join("bin/sherlockos-games"), "#!/bin/sh\nsleep 3\n");
        // The game mode's run leaves the mark, as an interface killed during a game, and asks
        // for the desktop; the desktop's run ends the session.
        write(
            &s.dir.join("bin/compositor"),
            &format!(
                "#!/bin/sh\necho \"$SHERLOCKOS_MODE\" >> '{o}/modes'\n\
                 if [ \"$SHERLOCKOS_MODE\" = game ]; then\n\
                 : > \"$XDG_RUNTIME_DIR/sherlockos-game-scheduler\"\n\
                 echo desktop > \"$SHERLOCKOS_NEXT_MODE\"\nfi\nexit 0\n",
                o = o.display()
            ),
        );
        s.fake(
            "systemctl",
            &format!("#!/bin/sh\necho \"$@\" >> '{}/systemctl'\n", o.display()),
        );
        let (status, log) =
            s.run_status_with(&["--game"], &[("SHERLOCKOS_XWAYLAND", String::from("0"))]);
        assert!(status.success(), "{log}");
        assert_eq!(s.out("modes"), "game\ndesktop\n", "{log}");
        assert_eq!(
            s.out("systemctl"),
            "--no-ask-password stop sherlockos-game-scheduler.service\n",
            "{log}"
        );
        assert!(!s.dir.join("run/sherlockos-game-scheduler").exists());
    }

    /// The mode script: validates its argument, refuses while locked, writes the file whole.
    #[test]
    fn the_mode_script_writes_the_request_and_refuses_while_locked() {
        const MODE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/session/sherlockos-mode");
        let s = Session::new("mode-script");
        write(&s.dir.join("bin/sherlockos-games"), "#!/bin/sh\n");
        // The GTK portal backend is stopped by the switch, before the compositor goes (Q-224).
        s.fake(
            "systemctl",
            &format!(
                "#!/bin/sh\necho \"$@\" >> '{}/out/systemctl'\n",
                s.dir.display()
            ),
        );
        let next = s.dir.join("run/sherlockos-next-mode");
        let mark = s.dir.join("run/sherlockos-locked");
        let run = |args: &[&str], extra: &[String]| {
            Command::new("env")
                .arg("-i")
                .arg(format!("PATH={}", s.dir.join("path").display()))
                .arg(format!("SHERLOCKOS_BIN={}", s.dir.join("bin").display()))
                .arg(format!("XDG_RUNTIME_DIR={}", s.dir.join("run").display()))
                .args(extra)
                .arg("sh")
                .arg(MODE)
                .args(args)
                .output()
                .unwrap()
        };
        let session = [format!("SHERLOCKOS_NEXT_MODE={}", next.display())];
        assert_eq!(run(&["--current"], &[]).stdout, b"desktop\n");
        let game = [String::from("SHERLOCKOS_MODE=game")];
        assert_eq!(run(&["--current"], &game).stdout, b"game\n");
        // A wrong word, no word, or outside a session: nothing is written.
        assert!(!run(&["sleep"], &session).status.success());
        assert!(!run(&[], &session).status.success());
        assert!(!run(&["game"], &[]).status.success());
        assert!(!next.exists());
        // Already in that mode: nothing to restart.
        assert!(run(&["desktop"], &session).status.success());
        assert!(!next.exists());
        assert_eq!(
            s.out("systemctl"),
            "",
            "nothing stopped for a refused switch"
        );
        assert!(run(&["game"], &session).status.success());
        assert_eq!(std::fs::read_to_string(&next).unwrap(), "game\n");
        assert_eq!(
            s.out("systemctl"),
            "--user stop xdg-desktop-portal-gtk.service\n"
        );
        // Locked: refused, the file stays as it was.
        std::fs::remove_file(&next).unwrap();
        std::fs::write(&mark, "").unwrap();
        assert!(!run(&["game"], &session).status.success());
        assert!(!next.exists());
        assert_eq!(
            s.out("systemctl").lines().count(),
            1,
            "nothing stopped while locked"
        );
        std::fs::remove_file(&mark).unwrap();
        // The game mode not installed: refused.
        std::fs::remove_file(s.dir.join("bin/sherlockos-games")).unwrap();
        assert!(!run(&["game"], &session).status.success());
        assert!(!next.exists());
    }

    /// Issue #877: a program started outside the session's environment (no SHERLOCKOS_MODE)
    /// asked for the game mode while the session ran it: the request was written, and the
    /// game running was lost with the restart. The session's file says the mode: nothing is
    /// written, and the script says why.
    #[test]
    fn the_mode_running_asked_for_again_writes_nothing() {
        const MODE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/session/sherlockos-mode");
        let s = Session::new("mode-again");
        write(&s.dir.join("bin/sherlockos-games"), "#!/bin/sh\n");
        s.fake("systemctl", "#!/bin/sh\nexit 0\n");
        let next = s.dir.join("run/sherlockos-next-mode");
        std::fs::write(s.dir.join("run/sherlockos-current-mode"), "game\n").unwrap();
        let run = |args: &[&str]| {
            Command::new("env")
                .arg("-i")
                .arg(format!("PATH={}", s.dir.join("path").display()))
                .arg(format!("SHERLOCKOS_BIN={}", s.dir.join("bin").display()))
                .arg(format!("XDG_RUNTIME_DIR={}", s.dir.join("run").display()))
                .arg(format!("SHERLOCKOS_NEXT_MODE={}", next.display()))
                .arg("sh")
                .arg(MODE)
                .args(args)
                .output()
                .unwrap()
        };
        assert_eq!(run(&["--current"]).stdout, b"game\n");
        let again = run(&["game"]);
        assert!(again.status.success());
        assert!(!next.exists(), "nothing restarted");
        assert!(
            String::from_utf8_lossy(&again.stderr).contains("already in the game mode"),
            "says so"
        );
        assert!(run(&["desktop"]).status.success());
        assert_eq!(std::fs::read_to_string(&next).unwrap(), "desktop\n");
    }

    /// The session writes the mode it starts the compositor in, for `sherlockos-mode`.
    #[test]
    fn the_session_writes_the_mode_it_runs() {
        let s = Session::new("current-mode");
        let o = s.dir.join("out");
        write(
            &s.dir.join("bin/compositor"),
            &format!(
                "#!/bin/sh\ncat \"$SHERLOCKOS_CURRENT_MODE\" > '{}/current'\n",
                o.display()
            ),
        );
        let (status, log) = s.run_status_with(&[], &[("SHERLOCKOS_XWAYLAND", String::from("0"))]);
        assert!(status.success(), "{log}");
        assert_eq!(s.out("current"), "desktop\n", "{log}");
        assert!(
            !s.dir.join("run/sherlockos-current-mode").exists(),
            "removed at the end"
        );
    }

    /// The compositor stops while locked (lot D-25j): the logind session ends, instead of the
    /// console it was started from coming back. Unlocked, the session just ends.
    #[test]
    fn a_compositor_that_stops_while_locked_ends_the_logind_session() {
        let s = Session::new("locked");
        let o = s.dir.join("out");
        s.fake(
            "loginctl",
            &format!(
                "#!/bin/sh\n[ \"$1\" = terminate-session ] && echo \"$@\" >> '{}/loginctl'\nexit 0\n",
                o.display()
            ),
        );
        // A compositor that locks, then stops (or crashes) without unlocking.
        write(
            &s.dir.join("bin/compositor"),
            "#!/bin/sh\n: > \"$SHERLOCKOS_LOCK_MARK\"\nexit 0\n",
        );
        let vars = [
            ("XDG_SESSION_ID", String::from("7")),
            ("SHERLOCKOS_XWAYLAND", String::from("0")),
        ];
        let (status, log) = s.run_status(&vars);
        assert!(!status.success());
        assert_eq!(s.out("loginctl").trim(), "terminate-session 7", "{log}");
        assert!(log.contains("stopped while locked"), "{log}");
        assert!(!s.dir.join("run/sherlockos-locked").exists());

        // A mark left by a crash before is not taken for a lock: the compositor that locks and
        // unlocks leaves the session to end by itself.
        std::fs::remove_file(o.join("loginctl")).unwrap();
        std::fs::write(s.dir.join("run/sherlockos-locked"), "").unwrap();
        write(
            &s.dir.join("bin/compositor"),
            "#!/bin/sh\n: > \"$SHERLOCKOS_LOCK_MARK\"\nrm \"$SHERLOCKOS_LOCK_MARK\"\n",
        );
        let log = s.run(&vars);
        assert!(!o.join("loginctl").exists(), "{log}");
    }

    /// The microphone's guard (lot Q-296): copied from the session's data into the user's
    /// drop-ins of pipewire-pulse while missing or on, refreshed when it says on, never over a
    /// file that says off nor over the user's own.
    #[test]
    fn the_session_writes_the_microphones_guard_unless_turned_off() {
        const GUARD: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../system-services/pipewire/50-sherlockos-microphone.conf"
        );
        let rule = std::fs::read_to_string(GUARD).unwrap();
        let s = Session::new("guard");
        let data = s.dir.join("data/pipewire");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("50-sherlockos-microphone.conf"), &rule).unwrap();
        let file = s
            .dir
            .join("home/.config/pipewire/pipewire-pulse.conf.d/50-sherlockos-microphone.conf");
        let vars = [("SHERLOCKOS_XWAYLAND", String::from("0"))];
        let read = || std::fs::read_to_string(&file).unwrap_or_default();
        let log = s.run(&vars);
        assert_eq!(read(), rule, "{log}");
        // An older rule that says on: brought up to date.
        std::fs::write(&file, "# sherlockos-microphone-guard: on\nold\n").unwrap();
        s.run(&vars);
        assert_eq!(read(), rule);
        // Turned off in Control Room, or the user's own: left alone.
        for kept in [
            "# sherlockos-microphone-guard: off\n",
            "pulse.rules = [ ]\n",
        ] {
            std::fs::write(&file, kept).unwrap();
            s.run(&vars);
            assert_eq!(read(), kept);
        }
    }
}
