//! Issue #916 (lot Q-229): in the game mode, a game's window that minimizes itself comes back.
//! A fake game (an X11 window of class `steam_app_70` covering the screen) iconifies itself as
//! a Proton game does when it loses the keyboard; it comes back when it asks, and when the
//! Games interface asks through `$XDG_RUNTIME_DIR/sherlockos-game-front`.
//!
//! It needs `Xwayland` on the machine, as launching the compositor does (`docs/compositor.md`).
//! Its own test binary: it runs the compositor in the game mode (`SHERLOCKOS_MODE=game`), set
//! before any thread starts.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        path::Path,
        rc::Rc,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    use compositor::{State, game_front};
    use smithay::{desktop::Window, reexports::calloop::EventLoop};
    use x11rb::{
        connection::Connection,
        protocol::xproto::{
            AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask, PropMode,
            WindowClass,
        },
        rust_connection::RustConnection,
        wrapper::ConnectionExt as _,
    };

    const STEP_BUDGET: Duration = Duration::from_secs(10);
    const XWAYLAND_STARTUP_BUDGET: Duration = Duration::from_secs(120);

    /// What the game does.
    enum Command {
        /// Iconifies its window, as `XIconifyWindow` does (`WM_CHANGE_STATE` to `IconicState`).
        Iconify,
        /// Asks for its window back (`WM_CHANGE_STATE` to `NormalState`).
        Restore,
    }

    /// The fake game: a window covering the 800 × 600 screen, of Steam's class for app 70.
    fn game(display: u32, commands: mpsc::Receiver<Command>) {
        let (conn, screen) = RustConnection::connect(Some(&format!(":{display}"))).unwrap();
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id().unwrap();
        let aux = CreateWindowAux::new().background_pixel(conn.setup().roots[screen].white_pixel);
        conn.create_window(
            0,
            window,
            root,
            0,
            0,
            800,
            600,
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
            b"steam_app_70\0steam_app_70\0",
        )
        .unwrap();
        conn.map_window(window).unwrap();
        conn.flush().unwrap();
        let change_state = conn
            .intern_atom(false, b"WM_CHANGE_STATE")
            .unwrap()
            .reply()
            .unwrap()
            .atom;
        while let Ok(command) = commands.recv() {
            // ICCCM 4.1.4: 3 is IconicState, 1 NormalState.
            let state = match command {
                Command::Iconify => 3,
                Command::Restore => 1,
            };
            let event = ClientMessageEvent::new(32, window, change_state, [state, 0, 0, 0, 0]);
            let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
            conn.send_event(false, root, mask, event).unwrap();
            conn.flush().unwrap();
        }
    }

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
    }

    impl Harness {
        fn run_until(&mut self, what: &str, done: impl Fn(&State) -> bool) {
            self.run_within(STEP_BUDGET, what, done);
        }

        fn run_within(&mut self, budget: Duration, what: &str, done: impl Fn(&State) -> bool) {
            let deadline = Instant::now() + budget;
            while Instant::now() < deadline {
                self.event_loop
                    .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                    .unwrap();
                self.state.refresh();
                if done(&self.state) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        /// Runs the loop a moment: what was sent is handled, nothing else is awaited.
        fn settle(&mut self) {
            let end = Instant::now() + Duration::from_millis(300);
            while Instant::now() < end {
                self.event_loop
                    .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                    .unwrap();
                self.state.refresh();
            }
        }
    }

    /// The game's window in front: not minimized, fullscreen on the screen, with the keyboard.
    fn in_front(state: &State, window: &Window) -> bool {
        let output = state.space.outputs().next().unwrap();
        !state.is_minimized(window)
            && state.fullscreen_on(output).as_ref() == Some(window)
            && state.focused_window().as_ref() == Some(window)
    }

    #[test]
    fn a_game_that_minimizes_itself_comes_back() {
        // SAFETY: set before any other thread of this test binary starts; its only test.
        unsafe { std::env::set_var("SHERLOCKOS_MODE", "game") };
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((800, 600).into(), 1.0);
        let socket = std::env::temp_dir().join(format!("game-front-{}", std::process::id()));
        state.listen_at(socket, &event_loop).unwrap();
        let started = Rc::new(Cell::new(None));
        let done = started.clone();
        state.set_first_x_display(compositor::TEST_X_DISPLAY);
        state
            .start_xwayland(&event_loop, move |_, display| done.set(Some(display)))
            .unwrap();
        let mut h = Harness { event_loop, state };
        h.run_within(XWAYLAND_STARTUP_BUDGET, "XWayland startup", |_| {
            started.get().is_some()
        });
        let display = started.get().flatten().expect("XWayland did not start");
        let (commands, receiver) = mpsc::channel();
        let client = thread::spawn(move || game(display, receiver));

        let window = |s: &State| {
            s.space
                .elements()
                .find(|w| w.x11_surface().is_some_and(|x| x.class() == "steam_app_70"))
                .cloned()
        };
        h.run_until("the game's window", |s| window(s).is_some());
        let game = window(&h.state).unwrap();
        h.run_until("the game in front", |s| in_front(s, &game));

        // It loses the keyboard and minimizes itself: nothing else is shown.
        commands.send(Command::Iconify).unwrap();
        h.run_until("the game minimized", |s| s.is_minimized(&game));
        assert!(h.state.focused_window().is_none());
        // It asks to come back: in the game mode, over nothing of the player's, it is obeyed.
        // Before the fix, it only asked for attention, and stayed out of sight.
        commands.send(Command::Restore).unwrap();
        h.run_until("the game back by its own request", |s| in_front(s, &game));
        assert!(!h.state.needs_attention(&game));
        assert!(!game.x11_surface().unwrap().is_minimized(), "hidden for X");

        // Minimized again, it stays so until asked: the Games interface's « Revenir au jeu »
        // writes the app id in the request file, read with the game mode's other requests.
        commands.send(Command::Iconify).unwrap();
        h.run_until("the game minimized again", |s| s.is_minimized(&game));
        let runtime = std::env::temp_dir().join(format!("game-front-dir-{}", std::process::id()));
        std::fs::create_dir_all(&runtime).unwrap();
        let request = runtime.join(game_front::REQUEST_FILE);
        // Another game: nothing comes, and the request is used up.
        std::fs::write(&request, "71\n").unwrap();
        h.state.game_front_tick(&runtime);
        assert!(!request.exists(), "the request is read once");
        h.settle();
        assert!(h.state.is_minimized(&game), "another game's request");
        std::fs::write(&request, "70\n").unwrap();
        h.state.game_front_tick(&runtime);
        assert!(!request.exists());
        h.run_until("the game brought back by the interface", |s| {
            in_front(s, &game)
        });
        assert!(!game.x11_surface().unwrap().is_minimized(), "hidden for X");
        assert_eq!(
            h.state.space.element_geometry(&game).map(|g| g.size),
            Some((800, 600).into()),
            "fullscreen, the whole screen"
        );
        // No request, nothing happens.
        h.state.game_front_tick(&runtime);

        drop(commands);
        client.join().unwrap();
        std::fs::remove_dir_all(&runtime).unwrap();
        h.state.shutdown();
        h.run_until("XWayland stopped", |_| {
            !Path::new(&format!("/tmp/.X11-unix/X{display}")).exists()
        });
    }
}
