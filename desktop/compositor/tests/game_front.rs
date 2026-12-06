//! Issue #916 (lot Q-229): in the game mode, a game's window that minimizes itself comes back.
//! A fake game behaves as Wine's window of Detroit did on the reference laptop: `WM_HINTS` with
//! `input` false and the initial state iconic, `WM_TAKE_FOCUS` in `WM_PROTOCOLS` (globally
//! active). It iconifies itself with `WM_CHANGE_STATE`, believes it is restored only when
//! `WM_STATE` becomes `NormalState`, and takes the X focus on `WM_TAKE_FOCUS` only then. Before
//! the fix, the compositor never wrote `WM_STATE` after the map: the game stayed minimized for
//! itself, never took the focus, and drew nothing.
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
        sync::{Arc, Mutex, mpsc},
        thread,
        time::{Duration, Instant},
    };

    use compositor::{State, game_front};
    use smithay::{desktop::Window, reexports::calloop::EventLoop};
    use x11rb::{
        connection::Connection,
        properties::{WmHints, WmHintsState},
        protocol::{
            Event,
            xproto::{
                Atom, AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask,
                InputFocus, PropMode, WindowClass,
            },
        },
        rust_connection::RustConnection,
        wrapper::ConnectionExt as _,
    };

    const STEP_BUDGET: Duration = Duration::from_secs(10);
    const XWAYLAND_STARTUP_BUDGET: Duration = Duration::from_secs(120);

    /// What the game does.
    enum Command {
        /// Minimizes itself, as Wine does (`WM_CHANGE_STATE` to `IconicState`).
        Iconify,
        /// Asks for its window back (`WM_CHANGE_STATE` to `NormalState`).
        Restore,
    }

    /// What the game believes, for the test.
    #[derive(Debug, Default)]
    struct Seen {
        window: u32,
        /// Minimized for itself (Wine's `WS_MINIMIZE`): it draws nothing.
        minimized: bool,
        /// How many times `WM_STATE` was seen iconic.
        iconic_seen: u32,
        /// The times of the `WM_TAKE_FOCUS` received.
        take_focus: Vec<u32>,
    }

    fn atom(conn: &RustConnection, name: &str) -> Atom {
        conn.intern_atom(false, name.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom
    }

    /// `WM_STATE` of `window`, if set.
    fn wm_state(conn: &RustConnection, window: u32, wm_state: Atom) -> Option<u32> {
        conn.get_property(false, window, wm_state, wm_state, 0, 2)
            .unwrap()
            .reply()
            .unwrap()
            .value32()
            .and_then(|mut values| values.next())
    }

    /// The fake game: a window covering the 800 × 600 screen, of Steam's class for app 70,
    /// globally active and starting iconic, as Wine's window is.
    fn game(display: u32, commands: mpsc::Receiver<Command>, seen: Arc<Mutex<Seen>>) {
        let (conn, screen) = RustConnection::connect(Some(&format!(":{display}"))).unwrap();
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id().unwrap();
        let aux = CreateWindowAux::new()
            .background_pixel(conn.setup().roots[screen].white_pixel)
            .event_mask(EventMask::PROPERTY_CHANGE);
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
        let mut hints = WmHints::new();
        hints.input = Some(false);
        hints.initial_state = Some(WmHintsState::Iconic);
        hints.set(&conn, window).unwrap();
        let protocols = atom(&conn, "WM_PROTOCOLS");
        let take_focus = atom(&conn, "WM_TAKE_FOCUS");
        let state_atom = atom(&conn, "WM_STATE");
        let change_state = atom(&conn, "WM_CHANGE_STATE");
        conn.change_property32(
            PropMode::REPLACE,
            window,
            protocols,
            AtomEnum::ATOM,
            &[take_focus],
        )
        .unwrap();
        {
            let mut seen = seen.lock().unwrap();
            seen.window = window;
            seen.minimized = true;
        }
        conn.map_window(window).unwrap();
        conn.flush().unwrap();
        loop {
            while let Some(event) = conn.poll_for_event().unwrap() {
                match event {
                    Event::PropertyNotify(notify)
                        if notify.window == window && notify.atom == state_atom =>
                    {
                        let state = wm_state(&conn, window, state_atom);
                        let mut seen = seen.lock().unwrap();
                        match state {
                            Some(3) => seen.iconic_seen += 1,
                            Some(1) => seen.minimized = false,
                            _ => {}
                        }
                    }
                    Event::ClientMessage(message)
                        if message.type_ == protocols
                            && message.data.as_data32()[0] == take_focus =>
                    {
                        let time = message.data.as_data32()[1];
                        let mut seen = seen.lock().unwrap();
                        seen.take_focus.push(time);
                        // Wine refuses the activation of a window minimized for it.
                        if !seen.minimized {
                            conn.set_input_focus(InputFocus::PARENT, window, time)
                                .unwrap();
                            conn.flush().unwrap();
                        }
                    }
                    _ => {}
                }
            }
            let state = match commands.recv_timeout(Duration::from_millis(5)) {
                Ok(Command::Iconify) => {
                    seen.lock().unwrap().minimized = true;
                    3
                }
                Ok(Command::Restore) => 1,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            };
            // ICCCM 4.1.4: 3 is IconicState, 1 NormalState.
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

    /// The game playing: in front for the compositor, restored for itself, with the X focus,
    /// taken on a `WM_TAKE_FOCUS` that carried the server's time.
    fn playing(state: &State, window: &Window, seen: &Mutex<Seen>, x: &RustConnection) -> bool {
        let seen = seen.lock().unwrap();
        let focus = x.get_input_focus().unwrap().reply().unwrap().focus;
        in_front(state, window)
            && !seen.minimized
            && focus == seen.window
            && seen.take_focus.last().is_some_and(|time| *time != 0)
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
        // The test's own look at the X server: the focus, `WM_STATE`.
        let (x, _) = RustConnection::connect(Some(&format!(":{display}"))).unwrap();
        let wm_state_atom = atom(&x, "WM_STATE");
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (commands, receiver) = mpsc::channel();
        let client = {
            let seen = seen.clone();
            thread::spawn(move || game(display, receiver, seen))
        };

        let window = |s: &State| {
            s.space
                .elements()
                .find(|w| w.x11_surface().is_some_and(|x| x.class() == "steam_app_70"))
                .cloned()
        };
        h.run_until("the game's window", |s| window(s).is_some());
        let game = window(&h.state).unwrap();
        // Mapped iconic, shown: normal for X, playing, with the focus.
        h.run_until("the game playing at its start", |s| {
            playing(s, &game, &seen, &x)
        });
        let id = seen.lock().unwrap().window;
        assert_eq!(wm_state(&x, id, wm_state_atom), Some(1));

        // It minimizes itself, with the keyboard, three times: iconic for X, then back by
        // itself, restored for itself, with the focus. It never leaves the screen meanwhile:
        // never minimized, no minimize nor restore effect, the keyboard kept (the flicker the
        // player saw at every start). Before the fix, it stayed minimized, then was minimized
        // and restored with both effects.
        let on_screen = |s: &State| {
            assert!(!s.is_minimized(&game), "the game left the screen");
            assert!(
                s.minimize_progress(&game, s.now()).is_none(),
                "a minimize or restore effect"
            );
            assert_eq!(
                s.focused_window().as_ref(),
                Some(&game),
                "the keyboard taken"
            );
        };
        for time in 1..=3 {
            let before = seen.lock().unwrap().iconic_seen;
            commands.send(Command::Iconify).unwrap();
            h.run_until(&format!("the game told it is iconic, time {time}"), |s| {
                on_screen(s);
                seen.lock().unwrap().iconic_seen > before
            });
            h.run_until(&format!("the game back by itself, time {time}"), |s| {
                on_screen(s);
                playing(s, &game, &seen, &x)
            });
        }
        // Never a loop: the fourth time, it is minimized as it asks.
        commands.send(Command::Iconify).unwrap();
        h.run_until("the game minimized for good", |s| s.is_minimized(&game));
        thread::sleep(game_front::BOUNCE_DELAY * 2);
        h.settle();
        assert!(h.state.is_minimized(&game), "a fourth time, left minimized");
        assert_eq!(wm_state(&x, id, wm_state_atom), Some(3), "iconic for X");
        assert!(seen.lock().unwrap().minimized);
        assert!(h.state.focused_window().is_none());

        // It asks to come back: in the game mode, over nothing of the player's, it is obeyed.
        commands.send(Command::Restore).unwrap();
        h.run_until("the game back by its own request", |s| {
            playing(s, &game, &seen, &x)
        });
        assert!(!h.state.needs_attention(&game));
        assert!(!game.x11_surface().unwrap().is_minimized(), "hidden for X");

        // Minimized again, it stays so until asked: the Games interface's « Revenir au jeu »
        // writes the app id in the request file, read with the game mode's other requests.
        commands.send(Command::Iconify).unwrap();
        h.run_until("the game minimized again", |s| s.is_minimized(&game));
        thread::sleep(game_front::BOUNCE_DELAY * 2);
        h.settle();
        assert!(h.state.is_minimized(&game));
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
            playing(s, &game, &seen, &x)
        });
        assert!(!game.x11_surface().unwrap().is_minimized(), "hidden for X");
        assert_eq!(wm_state(&x, id, wm_state_atom), Some(1), "normal for X");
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
