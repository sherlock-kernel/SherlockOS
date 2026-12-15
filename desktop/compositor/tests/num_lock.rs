//! Num Lock at the start (lot D-80b), against a fake state folder, a fake chassis and a fake
//! `pkexec` that writes what it was asked: never the machine's files nor its polkit. The keys go
//! through `State::keyboard_key` as the real session sends them.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use compositor::{State, num_lock::Places};
    use desktop_config::keyboard::{Config, NumLock};
    use smithay::{
        backend::input::KeyState, input::keyboard::Keycode, reexports::calloop::EventLoop,
    };

    const NUM_LOCK: u32 = 69 + 8;

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        dir: PathBuf,
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// A folder with a chassis (`chassis`), a memory (`memory`, when given), the login screen's
    /// copy (`copy`, when given) and a `pkexec` that appends its arguments to `asked`.
    fn places(dir: &Path, chassis: &str, memory: Option<&str>, copy: Option<&str>) -> Places {
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(dir.join("chassis_type"), chassis).unwrap();
        if let Some(memory) = memory {
            std::fs::write(dir.join("state/numlock"), memory).unwrap();
        }
        if let Some(copy) = copy {
            std::fs::write(dir.join("copy"), copy).unwrap();
        }
        let pkexec = dir.join("pkexec");
        let script = format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\n",
            dir.join("asked").display()
        );
        std::fs::write(&pkexec, script).unwrap();
        std::fs::set_permissions(&pkexec, std::fs::Permissions::from_mode(0o755)).unwrap();
        Places {
            memory: Some(dir.join("state/numlock")),
            login_copy: dir.join("copy"),
            chassis: dir.join("chassis_type"),
            hand: Some((pkexec.into_os_string(), PathBuf::from("/helper"))),
        }
    }

    fn start(name: &str, numlock: NumLock, place: impl Fn(&Path) -> Places) -> Harness {
        let dir = std::env::temp_dir().join(format!("num-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((1920, 1080).into(), 1.0);
        state.set_keyboard(Config {
            numlock,
            ..Config::default()
        });
        state.start_num_lock(place(&dir));
        Harness {
            event_loop,
            state,
            dir,
        }
    }

    impl Harness {
        fn num_lock(&self) -> bool {
            self.state.modifiers().num_lock
        }

        fn memory(&self) -> String {
            std::fs::read_to_string(self.dir.join("state/numlock")).unwrap_or_default()
        }

        fn asked(&self) -> String {
            std::fs::read_to_string(self.dir.join("asked")).unwrap_or_default()
        }

        /// Runs the event loop until `asked` says `what`, 10 s at most.
        fn wait_asked(&mut self, what: &str) {
            let end = Instant::now() + Duration::from_secs(10);
            while !self.asked().contains(what) {
                assert!(
                    Instant::now() < end,
                    "never asked: {what}; asked: {}",
                    self.asked()
                );
                self.event_loop
                    .dispatch(Some(Duration::from_millis(20)), &mut self.state)
                    .unwrap();
            }
        }

        fn tap(&mut self, code: u32) {
            self.state
                .keyboard_key(Keycode::new(code), KeyState::Pressed, 1);
            self.state
                .keyboard_key(Keycode::new(code), KeyState::Released, 2);
        }
    }

    #[test]
    fn automatic_takes_the_last_state_and_remembers_the_next() {
        // A desktop, Num Lock left on last time.
        let mut h = start("memory", NumLock::Auto, |d| {
            places(d, "3\n", Some("on\n"), None)
        });
        assert!(h.num_lock(), "the last state");
        assert_eq!(h.state.osd_shows(), 0, "no pill at the start");
        assert_eq!(
            h.state.keyboard_lights().and_then(|l| l.num),
            Some(true),
            "its LED lit"
        );
        // Turned off: remembered at once, handed to the login screen a little later, once.
        h.tap(NUM_LOCK);
        assert!(!h.num_lock());
        assert_eq!(h.memory(), "off\n");
        h.wait_asked("/helper off");
        assert_eq!(h.asked(), "--disable-internal-agent /helper off\n");
    }

    #[test]
    fn automatic_the_first_time_follows_the_machine() {
        // A laptop: off, and nothing waits for a keypad.
        let h = start("laptop", NumLock::Auto, |d| places(d, "10\n", None, None));
        assert!(!h.num_lock());
        // A desktop without a keyboard yet: off until a keypad comes (none in the tests).
        let h = start("desktop", NumLock::Auto, |d| places(d, "3\n", None, None));
        assert!(!h.num_lock());
    }

    #[test]
    fn the_setting_wins_over_the_memory() {
        let mut h = start("on", NumLock::On, |d| {
            places(d, "10\n", Some("off\n"), None)
        });
        assert!(h.num_lock(), "on, even on a laptop that had it off");
        assert_eq!(h.memory(), "on\n");
        h.wait_asked("/helper on");
        let h = start("off", NumLock::Off, |d| {
            places(d, "3\n", Some("on\n"), None)
        });
        assert!(!h.num_lock());
    }

    #[test]
    fn the_login_screen_starts_with_what_the_session_handed_it() {
        // greetd's user: its memory says off, the last session handed on.
        let h = start("greeter", NumLock::Auto, |d| Places {
            hand: None,
            ..places(d, "10\n", Some("off\n"), Some("on\n"))
        });
        assert!(h.num_lock(), "the copy first");
        // Nothing is handed from the login screen.
        assert_eq!(h.asked(), "");
    }

    #[test]
    fn nothing_is_handed_when_the_copy_already_says_it() {
        let mut h = start("same", NumLock::Auto, |d| {
            places(d, "3\n", Some("on\n"), Some("on\n"))
        });
        assert!(h.num_lock());
        // Off then on again within the wait: the copy already says on.
        h.tap(NUM_LOCK);
        h.tap(NUM_LOCK);
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            h.event_loop
                .dispatch(Some(Duration::from_millis(50)), &mut h.state)
                .unwrap();
        }
        assert_eq!(h.asked(), "");
        assert_eq!(h.memory(), "on\n");
    }
}
