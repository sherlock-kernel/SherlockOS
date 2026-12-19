//! The pointer and the keyboard driven by a paired device (lot AN-11): a service of the shell
//! (`shell_protocol::remote::RemoteInput`, as `sherlockos-android` uses it) moves the pointer,
//! clicks, scrolls and types; an application's window gets it as from the machine's own mouse
//! and keyboard. Refused: an application's client, a button or a key outside the lists, the
//! session's keys, anything while the session is locked.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        fs::OpenOptions,
        os::{fd::AsFd, unix::net::UnixStream},
        sync::mpsc,
        thread,
        time::Duration,
    };

    use compositor::{State, lock::Programs};
    use desktop_config::keyboard::Config;
    use shell_protocol::remote::{self, RemoteInput};
    use smithay::{reexports::calloop::EventLoop, utils::Point};
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
        protocol::{
            wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_keyboard, wl_keyboard::WlKeyboard,
            wl_pointer, wl_pointer::WlPointer, wl_registry, wl_seat::WlSeat, wl_shm::Format,
            wl_shm::WlShm, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
        },
    };
    use wayland_protocols::xdg::shell::client::{
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::XdgToplevel,
        xdg_wm_base::{self, XdgWmBase},
    };

    const GLOBAL: &str = "sherlock_remote_input_v1";
    const KEY_LEFTSHIFT: u32 = 42;
    const KEY_ENTER: u32 = 28;

    /// What the application saw.
    #[derive(Default)]
    struct App {
        globals: Vec<(u32, String, u32)>,
        configured: bool,
        /// Buttons: code, pressed.
        buttons: Vec<(u32, bool)>,
        /// Vertical scrolls.
        scrolls: Vec<f64>,
        /// Keys: Linux code, pressed.
        keys: Vec<(u32, bool)>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for App {
        fn event(
            app: &mut Self,
            _: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
            {
                app.globals.push((name, interface, version));
            }
        }
    }

    impl Dispatch<XdgWmBase, ()> for App {
        fn event(
            _: &mut Self,
            base: &XdgWmBase,
            event: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = event {
                base.pong(serial);
            }
        }
    }

    impl Dispatch<XdgSurface, ()> for App {
        fn event(
            app: &mut Self,
            surface: &XdgSurface,
            event: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = event {
                surface.ack_configure(serial);
                app.configured = true;
            }
        }
    }

    impl Dispatch<WlPointer, ()> for App {
        fn event(
            app: &mut Self,
            _: &WlPointer,
            event: wl_pointer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_pointer::Event::Button { button, state, .. } => {
                    let pressed = state == WEnum::Value(wl_pointer::ButtonState::Pressed);
                    app.buttons.push((button, pressed));
                }
                wl_pointer::Event::Axis {
                    axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                    value,
                    ..
                } => app.scrolls.push(value),
                _ => {}
            }
        }
    }

    impl Dispatch<WlKeyboard, ()> for App {
        fn event(
            app: &mut Self,
            _: &WlKeyboard,
            event: wl_keyboard::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_keyboard::Event::Key { key, state, .. } = event {
                let pressed = state == WEnum::Value(wl_keyboard::KeyState::Pressed);
                app.keys.push((key, pressed));
            }
        }
    }

    delegate_noop!(App: WlCompositor);
    delegate_noop!(App: ignore WlSurface);
    delegate_noop!(App: ignore WlSeat);
    delegate_noop!(App: ignore WlShm);
    delegate_noop!(App: WlShmPool);
    delegate_noop!(App: ignore WlBuffer);
    delegate_noop!(App: ignore XdgToplevel);

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        conn: Connection,
        queue: EventQueue<App>,
        app: App,
        registry: wl_registry::WlRegistry,
        _file: Option<std::fs::File>,
    }

    impl Harness {
        fn turn(&mut self) {
            let _ = self.conn.flush();
            self.event_loop
                .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                .unwrap();
            self.state.refresh();
            let _ = self.conn.flush();
            if let Some(guard) = self.queue.prepare_read() {
                let _ = guard.read();
            }
            self.queue.dispatch_pending(&mut self.app).unwrap();
        }

        fn turns(&mut self) {
            for _ in 0..10 {
                self.turn();
            }
        }

        fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
            for _ in 0..400 {
                self.turn();
                if done(self) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        fn bind<I: Proxy + 'static>(&self) -> I
        where
            App: Dispatch<I, ()>,
        {
            let name = I::interface().name;
            let (id, _, version) = self.app.globals.iter().find(|g| g.1 == name).unwrap();
            let version = (*version).min(I::interface().version);
            self.registry.bind(*id, version, &self.queue.handle(), ())
        }

        /// A window of 200 × 150 with the keyboard, its pointer and keyboard bound.
        fn window(&mut self) {
            let qh = self.queue.handle();
            let seat: WlSeat = self.bind();
            seat.get_pointer(&qh, ());
            seat.get_keyboard(&qh, ());
            let surface = self.bind::<WlCompositor>().create_surface(&qh, ());
            let base: XdgWmBase = self.bind();
            base.get_xdg_surface(&surface, &qh, ())
                .get_toplevel(&qh, ());
            surface.commit();
            self.until("the configure", |h| h.app.configured);
            let (w, h) = (200, 150);
            let path = std::env::temp_dir()
                .join(format!("compositor-remote-input-{}", std::process::id()));
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&path)
                .unwrap();
            std::fs::remove_file(&path).unwrap();
            file.set_len((w * h * 4) as u64).unwrap();
            let shm: WlShm = self.bind();
            let pool = shm.create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            self._file = Some(file);
            self.until("the window", |h| h.state.focused_window().is_some());
        }

        fn location(&self) -> Point<f64, smithay::utils::Logical> {
            self.state.seat.get_pointer().unwrap().current_location()
        }

        /// A service of the shell that drives the input: its first round trip needs the
        /// compositor's loop, which this thread runs.
        fn remote(&mut self, shell: bool) -> Result<RemoteInput, String> {
            let (server, client) = UnixStream::pair().unwrap();
            if shell {
                self.state.insert_shell_client(server);
            } else {
                self.state.insert_client(server);
            }
            let (sender, reply) = mpsc::channel();
            thread::spawn(move || {
                let conn = Connection::from_socket(client).unwrap();
                let _ = sender.send(RemoteInput::with_connection(conn).map_err(|e| e.to_string()));
            });
            for _ in 0..400 {
                self.turn();
                if let Ok(remote) = reply.try_recv() {
                    return remote;
                }
            }
            panic!("the remote never bound");
        }

        /// What `remote` asked, taken by the compositor, and the application told.
        fn send(&mut self, remote: &mut RemoteInput) {
            remote.flush().unwrap();
            self.turns();
        }

        fn keys(&mut self) -> Vec<(u32, bool)> {
            std::mem::take(&mut self.app.keys)
        }
    }

    fn tap(code: u32) -> [(u32, bool); 2] {
        [(code, true), (code, false)]
    }

    fn around(modifier: u32, code: u32) -> [(u32, bool); 4] {
        [
            (modifier, true),
            (code, true),
            (code, false),
            (modifier, false),
        ]
    }

    #[test]
    fn a_paired_device_drives_the_pointer_and_types_but_never_the_session() {
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((800, 600).into(), 1.0);
        // AZERTY, whatever this machine's layout.
        state.set_keyboard(Config {
            layout: Some("fr".into()),
            ..Config::default()
        });
        // No lock program: nothing is started, the session stays locked once locked.
        state.set_lock_programs(Programs {
            client: Vec::new(),
            rescue: None,
            swaylock: None,
        });
        let (server, client) = UnixStream::pair().unwrap();
        state.insert_client(server);
        let conn = Connection::from_socket(client).unwrap();
        let queue = conn.new_event_queue();
        let registry = conn.display().get_registry(&queue.handle(), ());
        let mut h = Harness {
            event_loop,
            state,
            conn,
            queue,
            app: App::default(),
            registry,
            _file: None,
        };
        h.until("the globals", |h| !h.app.globals.is_empty());
        // Only a client of the shell socket sees the global.
        assert!(h.app.globals.iter().all(|g| g.1 != GLOBAL));
        assert!(h.remote(false).is_err());
        h.window();
        let window = h.state.focused_window().unwrap();
        let origin = h.state.space.element_location(&window).unwrap().to_f64();
        h.state
            .pointer_motion(origin + Point::from((50.0, 50.0)), 1);
        h.turns();
        let mut remote = h.remote(true).unwrap();

        // The pointer moves by the step, a step too long is cut.
        let before = h.location();
        remote.motion(10.0, 5.0);
        h.send(&mut remote);
        assert_eq!(h.location(), before + Point::from((10.0, 5.0)));
        remote.motion(-1e12, 0.0);
        h.send(&mut remote);
        assert_eq!(h.location().y, before.y + 5.0);
        h.state
            .pointer_motion(origin + Point::from((50.0, 50.0)), 2);
        h.turns();

        // The buttons of a mouse, another refused.
        remote.button(remote::BTN_LEFT, true);
        remote.button(remote::BTN_LEFT, false);
        remote.button(0x118, true);
        remote.button(remote::BTN_RIGHT, true);
        remote.button(remote::BTN_RIGHT, false);
        h.send(&mut remote);
        assert_eq!(
            h.app.buttons,
            [(0x110, true), (0x110, false), (0x111, true), (0x111, false)]
        );
        remote.scroll(0.0, 30.0);
        h.send(&mut remote);
        assert_eq!(h.app.scrolls, [30.0]);

        // A key of the list with Shift held; one outside it, and the session's, refused.
        remote.key(KEY_ENTER, remote::SHIFT);
        remote.key(30, 0);
        remote.key(59 + 1, remote::CTRL | remote::ALT);
        remote.key(14, remote::CTRL | remote::ALT);
        h.send(&mut remote);
        assert_eq!(h.keys(), around(KEY_LEFTSHIFT, KEY_ENTER));

        // A text with the keys of the layout: AZERTY's a is Q, 1 is Shift and &, @ is AltGr
        // and « à », « é » its own key; a character no key gives is left out.
        remote.text("aA1@é🦊", 0);
        h.send(&mut remote);
        let mut want = Vec::new();
        want.extend(tap(16));
        want.extend(around(KEY_LEFTSHIFT, 16));
        want.extend(around(KEY_LEFTSHIFT, 2));
        want.extend(around(100, 11));
        want.extend(tap(3));
        assert_eq!(h.keys(), want);

        // A button held by a device that goes is released.
        remote.button(remote::BTN_LEFT, true);
        h.send(&mut remote);
        drop(remote);
        h.turns();
        assert_eq!(h.app.buttons[4..], [(0x110, true), (0x110, false)]);

        // Locked: nothing moves, nothing is typed.
        let mut remote = h.remote(true).unwrap();
        h.state.lock_session();
        assert!(h.state.is_locked());
        h.turns();
        let at = h.location();
        h.keys();
        remote.motion(40.0, 40.0);
        remote.key(KEY_ENTER, 0);
        remote.text("secret", 0);
        remote.button(remote::BTN_LEFT, true);
        h.send(&mut remote);
        assert_eq!(h.location(), at);
        assert!(h.keys().is_empty());
        h.state.shutdown();
    }

    /// Version 2, the portal's RemoteDesktop (AnyDesk): the pointer to a point of a shared
    /// screen, keys held and released, symbols typed by the layout's keys, the wheel by steps;
    /// never the session's keys nor the power keys, and what is held released when it goes.
    #[test]
    fn the_portal_drives_the_desktop_for_a_remote_desktop() {
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((800, 600).into(), 1.0);
        state.set_keyboard(Config {
            layout: Some("fr".into()),
            ..Config::default()
        });
        let (server, client) = UnixStream::pair().unwrap();
        state.insert_client(server);
        let conn = Connection::from_socket(client).unwrap();
        let queue = conn.new_event_queue();
        let registry = conn.display().get_registry(&queue.handle(), ());
        let mut h = Harness {
            event_loop,
            state,
            conn,
            queue,
            app: App::default(),
            registry,
            _file: None,
        };
        h.until("the globals", |h| !h.app.globals.is_empty());
        h.window();
        let mut remote = h.remote(true).unwrap();
        assert_eq!(remote.version(), 2);

        // The middle of a frame twice the screen's size: the middle of the screen. An unknown
        // screen, or a frame of no size, moves nothing.
        remote.motion_absolute("virtual-1", (800.0, 600.0), (1600, 1200));
        h.send(&mut remote);
        assert_eq!(h.location(), Point::from((400.0, 300.0)));
        remote.motion_absolute("HDMI-A-9", (0.0, 0.0), (1600, 1200));
        remote.motion_absolute("virtual-1", (0.0, 0.0), (0, 0));
        h.send(&mut remote);
        assert_eq!(h.location(), Point::from((400.0, 300.0)));
        // Out of the frame: at its edge.
        remote.motion_absolute("virtual-1", (-50.0, 9000.0), (800, 600));
        h.send(&mut remote);
        let at = h.location();
        assert_eq!(at.x, 0.0);
        assert!(at.y > 599.0 && at.y < 600.0, "{at:?}");

        // Over the window again, then the wheel.
        let window = h.state.focused_window().unwrap();
        let origin = h.state.space.element_location(&window).unwrap().to_f64();
        h.state
            .pointer_motion(origin + Point::from((50.0, 50.0)), 3);
        h.turns();
        remote.wheel(false, 2);
        h.send(&mut remote);
        assert_eq!(h.app.scrolls, [30.0]);

        // A key held then released; any key of the keyboard.
        h.keys();
        remote.key_state(30, true);
        h.send(&mut remote);
        assert_eq!(h.keys(), [(30, true)]);
        remote.key_state(30, false);
        h.send(&mut remote);
        assert_eq!(h.keys(), [(30, false)]);
        // Power, and the session's keys with Control and Alt held: refused.
        remote.key_state(116, true);
        remote.key_state(29, true);
        remote.key_state(56, true);
        remote.key_state(60, true);
        remote.key_state(111, true);
        remote.key_state(56, false);
        remote.key_state(29, false);
        h.send(&mut remote);
        assert_eq!(h.keys(), [(29, true), (56, true), (56, false), (29, false)]);

        // A symbol by the key of the layout: AZERTY's « A » is Shift and Q, held until
        // released; « @ » is AltGr and « à ».
        remote.keysym_state(0x41, true);
        h.send(&mut remote);
        assert_eq!(h.keys(), [(KEY_LEFTSHIFT, true), (16, true)]);
        remote.keysym_state(0x41, false);
        remote.keysym_state(0x40, true);
        remote.keysym_state(0x40, false);
        h.send(&mut remote);
        assert_eq!(
            h.keys(),
            [
                (16, false),
                (KEY_LEFTSHIFT, false),
                (100, true),
                (11, true),
                (11, false),
                (100, false)
            ]
        );

        // Held when the portal goes: released.
        remote.key_state(KEY_ENTER, true);
        remote.keysym_state(0x61, true);
        h.send(&mut remote);
        assert_eq!(h.keys(), [(KEY_ENTER, true), (16, true)]);
        drop(remote);
        h.turns();
        assert_eq!(h.keys(), [(KEY_ENTER, false), (16, false)]);
        h.state.shutdown();
    }
}
