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
//!
//! Issue #976: under the Quick Access menu, an anchored surface with the keyboard, the game that
//! minimizes itself stays on the screen, iconic for X only, and plays again when the menu closes.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        fs::File,
        io::Write as _,
        os::{fd::AsFd as _, unix::net::UnixStream},
        path::Path,
        rc::Rc,
        sync::{Arc, Mutex, mpsc},
        thread,
        time::{Duration, Instant},
    };

    use compositor::{State, game_front};
    use smithay::{
        desktop::{Window, layer_map_for_output},
        reexports::calloop::EventLoop,
    };
    use wayland_client::{
        Connection as WlConnection, Dispatch, QueueHandle, delegate_noop,
        globals::{GlobalListContents, registry_queue_init},
        protocol::{
            wl_buffer::WlBuffer,
            wl_compositor::WlCompositor,
            wl_registry,
            wl_shm::{Format, WlShm},
            wl_shm_pool::WlShmPool,
            wl_surface::WlSurface,
        },
    };
    use wayland_protocols_wlr::layer_shell::v1::client::{
        zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
        zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
    };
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
        /// Since it was last minimized, it took the focus on a `WM_TAKE_FOCUS` that carried the
        /// server's time. Not the last message's time: smithay also sends one with
        /// `CurrentTime`, on its own connection to the X server, which orders the requests of
        /// one connection, not those of two, so it may come before or after the compositor's.
        focused_on_time: bool,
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
                            seen.focused_on_time |= time != 0;
                        }
                    }
                    _ => {}
                }
            }
            let state = match commands.recv_timeout(Duration::from_millis(5)) {
                Ok(Command::Iconify) => {
                    let mut seen = seen.lock().unwrap();
                    seen.minimized = true;
                    seen.focused_on_time = false;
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

    /// The Quick Access menu, as the Games interface opens it: the overlay layer along the right
    /// edge, the keyboard exclusive.
    const PANEL: &str = "sherlockos-quick-access";
    const PANEL_SIZE: (i32, i32) = (300, 600);

    #[derive(Default)]
    struct Panel {
        configured: bool,
    }

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Panel {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &WlConnection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<ZwlrLayerSurfaceV1, ()> for Panel {
        fn event(
            panel: &mut Self,
            surface: &ZwlrLayerSurfaceV1,
            event: zwlr_layer_surface_v1::Event,
            _: &(),
            _: &WlConnection,
            _: &QueueHandle<Self>,
        ) {
            if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
                surface.ack_configure(serial);
                panel.configured = true;
            }
        }
    }

    delegate_noop!(Panel: WlCompositor);
    delegate_noop!(Panel: ignore WlSurface);
    delegate_noop!(Panel: ignore WlShm);
    delegate_noop!(Panel: WlShmPool);
    delegate_noop!(Panel: ignore WlBuffer);
    delegate_noop!(Panel: ZwlrLayerShellV1);

    /// The panel, a Wayland client, drawn once; it closes (its connection ends) when `quit`
    /// speaks.
    fn panel_client(stream: UnixStream, quit: mpsc::Receiver<()>) {
        let conn = WlConnection::from_socket(stream).unwrap();
        let (globals, mut queue) = registry_queue_init::<Panel>(&conn).unwrap();
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
        let layer_shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ()).unwrap();
        let surface = compositor.create_surface(&qh, ());
        let layer =
            layer_shell.get_layer_surface(&surface, None, Layer::Overlay, PANEL.into(), &qh, ());
        layer.set_anchor(Anchor::Right);
        let (w, h) = PANEL_SIZE;
        layer.set_size(w as u32, h as u32);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        surface.commit();
        let mut panel = Panel::default();
        while !panel.configured {
            queue.blocking_dispatch(&mut panel).unwrap();
        }
        let path = std::env::temp_dir().join(format!("game-front-panel-{}", std::process::id()));
        let mut file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file.write_all(&vec![0x80; (w * h * 4) as usize]).unwrap();
        let pool = shm.create_pool(file.as_fd(), w * h * 4, &qh, ());
        let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, w, h);
        surface.commit();
        queue.roundtrip(&mut panel).unwrap();
        let _ = quit.recv();
        layer.destroy();
        surface.destroy();
        conn.flush().unwrap();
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
        in_front(state, window) && !seen.minimized && focus == seen.window && seen.focused_on_time
    }

    #[test]
    fn a_game_that_minimizes_itself_comes_back() {
        // SAFETY: set before any other thread of this test binary starts; its only test.
        unsafe { std::env::set_var("SHERLOCKOS_MODE", "game") };
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.share_layer_shell();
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

        // Lot G-14: a game of another launcher is asked for by its processes. The fake game is
        // this test's own X client: its process is this one.
        commands.send(Command::Iconify).unwrap();
        h.run_until("the game minimized once more", |s| s.is_minimized(&game));
        thread::sleep(game_front::BOUNCE_DELAY * 2);
        h.settle();
        assert!(h.state.is_minimized(&game));
        std::fs::write(&request, "pid 999999999\nexe other.exe\n").unwrap();
        h.state.game_front_tick(&runtime);
        h.settle();
        assert!(h.state.is_minimized(&game), "another game's processes");
        std::fs::write(&request, format!("pid {}\n", std::process::id())).unwrap();
        h.state.game_front_tick(&runtime);
        h.run_until("the game brought back by its processes", |s| {
            playing(s, &game, &seen, &x)
        });

        // Issue #976: the Quick Access menu opens over the game and takes the keyboard; the game
        // minimizes itself, as Wine does when it loses the keyboard. It stays on the screen under
        // the menu, without the keyboard, and is told normal again so that it draws (Proton draws
        // a minimized window black). Before the fix, it was minimized and the menu showed over
        // the Games interface, which « Capture » captured.
        let (server, stream) = UnixStream::pair().unwrap();
        h.state.insert_client(server);
        let (panel_quit, quit) = mpsc::channel();
        let panel = thread::spawn(move || panel_client(stream, quit));
        let output = h.state.space.outputs().next().unwrap().clone();
        h.run_until("the menu with the keyboard", |s| {
            let panel = layer_map_for_output(&output)
                .layers()
                .find(|l| l.namespace() == PANEL)
                .map(|l| l.wl_surface().clone());
            panel.is_some() && s.keyboard_focus() == panel
        });
        let before = seen.lock().unwrap().iconic_seen;
        commands.send(Command::Iconify).unwrap();
        h.run_until("the game told it is iconic under the menu", |s| {
            assert!(!s.is_minimized(&game), "the game left the screen");
            seen.lock().unwrap().iconic_seen > before
        });
        assert!(h.state.is_held(&game));
        assert_eq!(
            wm_state(&x, id, wm_state_atom),
            Some(3),
            "iconic for X first"
        );
        h.run_until("the game restored for itself under the menu", |s| {
            assert!(!s.is_minimized(&game), "the game left the screen");
            !seen.lock().unwrap().minimized
        });
        assert!(!h.state.is_held(&game));
        assert!(
            h.state.minimize_progress(&game, h.state.now()).is_none(),
            "no minimize effect"
        );
        assert_eq!(
            wm_state(&x, id, wm_state_atom),
            Some(1),
            "normal for X, drawn"
        );
        assert_ne!(
            h.state.focused_window().as_ref(),
            Some(&game),
            "the menu keeps the keyboard"
        );
        // It minimizes itself again under the same menu: it stays iconic, on the screen, no loop.
        let before = seen.lock().unwrap().iconic_seen;
        commands.send(Command::Iconify).unwrap();
        h.run_until("the game iconic again under the menu", |s| {
            assert!(!s.is_minimized(&game), "the game left the screen");
            seen.lock().unwrap().iconic_seen > before
        });
        thread::sleep(game_front::BOUNCE_DELAY * 2);
        h.settle();
        assert!(h.state.is_held(&game));
        assert!(seen.lock().unwrap().minimized, "not made normal twice");
        assert_eq!(wm_state(&x, id, wm_state_atom), Some(3));
        // The menu closes: the game plays again, normal for X, with the keyboard.
        panel_quit.send(()).unwrap();
        panel.join().unwrap();
        h.run_until("the game playing after the menu", |s| {
            playing(s, &game, &seen, &x)
        });
        assert!(!h.state.is_held(&game));
        assert_eq!(wm_state(&x, id, wm_state_atom), Some(1), "normal for X");

        drop(commands);
        client.join().unwrap();
        std::fs::remove_dir_all(&runtime).unwrap();
        h.state.shutdown();
        h.run_until("XWayland stopped", |_| {
            !Path::new(&format!("/tmp/.X11-unix/X{display}")).exists()
        });
    }
}
