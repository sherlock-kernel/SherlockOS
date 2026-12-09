//! Discord's push to talk under XWayland (lot J-16): while Discord has an X11 window and the
//! keyboard is elsewhere, the keys that type nothing and those held with Ctrl reach the X server,
//! never what is typed. The X server's own record of the keys down (`QueryKeymap`) shows what it
//! got, as XInput2's raw events and XRecord, which Discord reads, would.
//!
//! It needs `Xwayland` on the machine, as launching the compositor does (`docs/compositor.md`).

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        path::Path,
        rc::Rc,
        thread,
        time::{Duration, Instant},
    };

    use compositor::State;
    use desktop_config::keyboard::{Config, X11Keys};
    use smithay::{
        backend::input::KeyState, input::keyboard::Keycode, reexports::calloop::EventLoop,
    };
    use x11rb::{
        connection::Connection,
        protocol::xproto::{AtomEnum, ConnectionExt, CreateWindowAux, PropMode, WindowClass},
        rust_connection::RustConnection,
        wrapper::ConnectionExt as _,
    };

    // xkb codes: F13, left Ctrl, and the key of A on AZERTY (Q on QWERTY): a letter on every
    // layout.
    const KEY_F13: u8 = 191;
    const KEY_CTRL: u8 = 37;
    const KEY_LETTER: u8 = 24;
    const STEP_BUDGET: Duration = Duration::from_secs(10);
    const XWAYLAND_STARTUP_BUDGET: Duration = Duration::from_secs(120);

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        time: u32,
    }

    impl Harness {
        fn turn(&mut self) {
            self.event_loop
                .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                .unwrap();
            self.state.refresh();
        }

        fn run_until(&mut self, budget: Duration, what: &str, done: impl Fn(&State) -> bool) {
            let deadline = Instant::now() + budget;
            while Instant::now() < deadline {
                self.turn();
                if done(&self.state) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        fn key(&mut self, code: u8, state: KeyState) {
            self.time += 10;
            let time = self.time;
            self.state
                .keyboard_key(Keycode::new(code.into()), state, time);
        }

        /// The keys the X server has down. The query runs beside the loop: the X server may wait
        /// on the compositor before it answers.
        fn keys_down(&mut self, conn: &RustConnection) -> [u8; 32] {
            thread::scope(|scope| {
                let query = scope.spawn(|| conn.query_keymap().unwrap().reply().unwrap().keys);
                while !query.is_finished() {
                    self.turn();
                }
                query.join().unwrap()
            })
        }

        /// Waits until the X server has `code` down (`true`) or up.
        fn wait_key(&mut self, conn: &RustConnection, code: u8, down: bool) {
            let deadline = Instant::now() + STEP_BUDGET;
            while Instant::now() < deadline {
                if is_down(&self.keys_down(conn), code) == down {
                    return;
                }
            }
            panic!("key {code} never {}", if down { "down" } else { "up" });
        }
    }

    fn is_down(keys: &[u8; 32], code: u8) -> bool {
        keys[usize::from(code / 8)] & (1 << (code % 8)) != 0
    }

    /// Opens a managed window of class `class`.
    fn open(conn: &RustConnection, class: &[u8]) {
        let window = conn.generate_id().unwrap();
        let screen = &conn.setup().roots[0];
        let aux = CreateWindowAux::new().background_pixel(screen.white_pixel);
        conn.create_window(
            0,
            window,
            screen.root,
            0,
            0,
            200,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &aux,
        )
        .unwrap();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            class,
        )
        .unwrap();
        conn.map_window(window).unwrap();
        conn.flush().unwrap();
    }

    /// Whether a window of class `class` is shown, with the keyboard.
    fn focused(state: &State, class: &str) -> bool {
        state
            .focused_window()
            .and_then(|w| w.x11_surface().map(|s| s.class() == class))
            .unwrap_or(false)
    }

    #[test]
    fn discord_hears_push_to_talk_never_what_is_typed() {
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((800, 600).into(), 1.0);
        let socket =
            std::env::temp_dir().join(format!("compositor-x11-keys-{}", std::process::id()));
        state.listen_at(socket, &event_loop).unwrap();
        let started = Rc::new(Cell::new(None));
        let done = started.clone();
        state.set_first_x_display(compositor::TEST_X_DISPLAY);
        state
            .start_xwayland(&event_loop, move |_, display| done.set(Some(display)))
            .unwrap();
        let mut h = Harness {
            event_loop,
            state,
            time: 0,
        };
        h.run_until(XWAYLAND_STARTUP_BUDGET, "XWayland startup", |_| {
            started.get().is_some()
        });
        let display = started.get().flatten().expect("XWayland did not start");
        let (conn, _) = RustConnection::connect(Some(&format!(":{display}"))).unwrap();

        // Another X11 application, then nothing with the keyboard: no Discord, nothing goes.
        open(&conn, b"other\0other\0");
        h.run_until(STEP_BUDGET, "the other window", |s| focused(s, "other"));
        h.state.focus(None);
        h.key(KEY_F13, KeyState::Pressed);
        h.turn();
        assert!(!is_down(&h.keys_down(&conn), KEY_F13), "without Discord");
        h.key(KEY_F13, KeyState::Released);

        // Discord's window, the keyboard taken from it as a game would.
        open(&conn, b"discord\0discord\0");
        h.run_until(STEP_BUDGET, "Discord's window", |s| focused(s, "discord"));
        h.state.focus(None);

        // What is typed does not go; F13 does, and its release with it.
        h.key(KEY_LETTER, KeyState::Pressed);
        h.key(KEY_F13, KeyState::Pressed);
        h.wait_key(&conn, KEY_F13, true);
        assert!(!is_down(&h.keys_down(&conn), KEY_LETTER), "a letter typed");
        h.key(KEY_LETTER, KeyState::Released);
        h.key(KEY_F13, KeyState::Released);
        h.wait_key(&conn, KEY_F13, false);

        // Ctrl + the letter goes, both keys.
        h.key(KEY_CTRL, KeyState::Pressed);
        h.key(KEY_LETTER, KeyState::Pressed);
        h.wait_key(&conn, KEY_LETTER, true);
        assert!(is_down(&h.keys_down(&conn), KEY_CTRL));
        // Ctrl let go first: the letter's release goes where its press went.
        h.key(KEY_CTRL, KeyState::Released);
        h.key(KEY_LETTER, KeyState::Released);
        h.wait_key(&conn, KEY_LETTER, false);
        assert!(!is_down(&h.keys_down(&conn), KEY_CTRL));

        // `x11-keys = never`: nothing goes.
        h.state.set_keyboard(Config {
            x11_keys: X11Keys::Never,
            ..Config::default()
        });
        h.key(KEY_F13, KeyState::Pressed);
        h.key(KEY_CTRL, KeyState::Pressed);
        h.turn();
        let keys = h.keys_down(&conn);
        assert!(!is_down(&keys, KEY_F13), "never, F13");
        assert!(!is_down(&keys, KEY_CTRL), "never, Ctrl");
        h.key(KEY_CTRL, KeyState::Released);
        h.key(KEY_F13, KeyState::Released);

        drop(conn);
        h.state.shutdown();
        h.run_until(STEP_BUDGET, "XWayland stopped", |_| {
            !Path::new(&format!("/tmp/.X11-unix/X{display}")).exists()
        });
    }
}
