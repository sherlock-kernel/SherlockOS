//! « Afficher le bureau » (lot DK-06), without a screen or backend: a client opens windows,
//! Super + D and the hot corner move them aside and bring them back.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        fs::{File, OpenOptions},
        io::Write as _,
        os::{fd::AsFd, unix::net::UnixStream},
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use compositor::{State, show_desktop::HotCorner};
    use sherlock_ui::color::Color;
    use smithay::{
        backend::input::{ButtonState, KeyState},
        desktop::Window,
        input::keyboard::Keycode,
        reexports::calloop::EventLoop,
        utils::{Logical, Point},
    };
    use wayland_client::{
        Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop,
        protocol::{
            wl_buffer::WlBuffer,
            wl_compositor::WlCompositor,
            wl_keyboard::{self, WlKeyboard},
            wl_pointer::{self, WlPointer},
            wl_registry,
            wl_seat::WlSeat,
            wl_shm::{Format, WlShm},
            wl_shm_pool::WlShmPool,
            wl_surface::WlSurface,
        },
    };
    use wayland_protocols::xdg::decoration::zv1::client::{
        zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
        zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1,
    };
    use wayland_protocols::xdg::shell::client::{
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::{self, XdgToplevel},
        xdg_wm_base::{self, XdgWmBase},
    };

    #[derive(Default)]
    struct Client {
        globals: Vec<(u32, String, u32)>,
        configures: usize,
        /// Keys received: evdev code, pressed.
        keys: Vec<(u32, bool)>,
        /// Buttons received.
        buttons: usize,
        /// The pointer, then the keyboard, is on one of its surfaces.
        pointer_in: bool,
        keyboard_in: bool,
        /// The compositor asked a window to close.
        closes: usize,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for Client {
        fn event(
            client: &mut Self,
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
                client.globals.push((name, interface, version));
            }
        }
    }

    impl Dispatch<WlPointer, ()> for Client {
        fn event(
            client: &mut Self,
            _: &WlPointer,
            event: wl_pointer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_pointer::Event::Enter { .. } => client.pointer_in = true,
                wl_pointer::Event::Leave { .. } => client.pointer_in = false,
                wl_pointer::Event::Button { .. } => client.buttons += 1,
                _ => {}
            }
        }
    }

    impl Dispatch<WlKeyboard, ()> for Client {
        fn event(
            client: &mut Self,
            _: &WlKeyboard,
            event: wl_keyboard::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_keyboard::Event::Enter { .. } => client.keyboard_in = true,
                wl_keyboard::Event::Leave { .. } => client.keyboard_in = false,
                wl_keyboard::Event::Key { key, state, .. } => {
                    let pressed = state == WEnum::Value(wl_keyboard::KeyState::Pressed);
                    client.keys.push((key, pressed));
                }
                _ => {}
            }
        }
    }

    impl Dispatch<XdgWmBase, ()> for Client {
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

    impl Dispatch<XdgSurface, ()> for Client {
        fn event(
            client: &mut Self,
            surface: &XdgSurface,
            event: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = event {
                surface.ack_configure(serial);
                client.configures += 1;
            }
        }
    }

    impl Dispatch<XdgToplevel, ()> for Client {
        fn event(
            client: &mut Self,
            _: &XdgToplevel,
            event: xdg_toplevel::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_toplevel::Event::Close = event {
                client.closes += 1;
            }
        }
    }
    delegate_noop!(Client: ignore ZxdgToplevelDecorationV1);
    delegate_noop!(Client: ZxdgDecorationManagerV1);
    delegate_noop!(Client: WlCompositor);
    delegate_noop!(Client: ignore WlSurface);
    delegate_noop!(Client: ignore WlSeat);
    delegate_noop!(Client: ignore WlShm);
    delegate_noop!(Client: WlShmPool);
    delegate_noop!(Client: ignore WlBuffer);

    /// Shared memory filled with `fill`, without a file left on disk.
    fn shm_file(w: i32, h: i32, fill: Color) -> File {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("compositor-show-desktop-{}-{n}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        // Argb8888 is little-endian: blue, green, red, alpha.
        let pixel = [fill.b, fill.g, fill.r, 255];
        file.write_all(&pixel.repeat((w * h) as usize)).unwrap();
        file
    }

    const BTN_LEFT: u32 = 0x110;
    // xkb codes (evdev + 8): left Super, Tab, D.
    const KEY_SUPER: u32 = 133;
    const KEY_TAB: u32 = 23;
    const KEY_D: u32 = 40;

    /// A window of the client; its buffer lives as long as it does.
    struct Shown {
        _toplevel: XdgToplevel,
        _decoration: ZxdgToplevelDecorationV1,
        _file: File,
    }

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        conn: Connection,
        queue: EventQueue<Client>,
        client: Client,
        globals: Option<(WlCompositor, XdgWmBase, WlShm, ZxdgDecorationManagerV1)>,
    }

    impl Harness {
        /// Screens of `sizes` pixels side by side, a client connected.
        fn start(sizes: &[(i32, i32)]) -> Self {
            let event_loop = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            for size in sizes {
                state.add_output((*size).into(), 1.0);
            }
            let (server_side, client_side) = UnixStream::pair().unwrap();
            state.insert_client(server_side);
            let conn = Connection::from_socket(client_side).unwrap();
            let queue = conn.new_event_queue();
            let mut h = Self {
                event_loop,
                state,
                conn,
                queue,
                client: Client::default(),
                globals: None,
            };
            let qh = h.queue.handle();
            let registry = h.conn.display().get_registry(&qh, ());
            h.run_until("the globals", |c, _| {
                c.globals
                    .iter()
                    .any(|g| g.1 == "zxdg_decoration_manager_v1")
            });
            let bind = |name: &str| {
                let (id, _, version) = h.client.globals.iter().find(|g| g.1 == name).unwrap();
                (*id, *version)
            };
            let (c, w, s, d, seat) = (
                bind("wl_compositor"),
                bind("xdg_wm_base"),
                bind("wl_shm"),
                bind("zxdg_decoration_manager_v1"),
                bind("wl_seat"),
            );
            h.globals = Some((
                registry.bind(c.0, c.1.min(6), &qh, ()),
                registry.bind(w.0, w.1.min(6), &qh, ()),
                registry.bind(s.0, 1, &qh, ()),
                registry.bind(d.0, 1, &qh, ()),
            ));
            let seat: WlSeat = registry.bind(seat.0, seat.1.min(7), &qh, ());
            let _pointer = seat.get_pointer(&qh, ());
            let _keyboard = seat.get_keyboard(&qh, ());
            h.run_until("the seat", |_, _| true);
            h
        }

        fn run_until(&mut self, what: &str, done: impl Fn(&Client, &State) -> bool) {
            for _ in 0..200 {
                self.conn.flush().unwrap();
                self.event_loop
                    .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                    .unwrap();
                self.state.refresh();
                if let Some(guard) = self.queue.prepare_read() {
                    let _ = guard.read();
                }
                self.queue.dispatch_pending(&mut self.client).unwrap();
                if done(&self.client, &self.state) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        /// A few turns of the loop, for what the client has to read.
        fn sync(&mut self) {
            for _ in 0..4 {
                self.run_until("a turn", |_, _| true);
            }
        }

        /// A decorated window `title` of `w` × `h` filled with `fill`, its content moved to
        /// `at` in the space.
        fn open(&mut self, title: &str, (w, h): (i32, i32), fill: Color, at: (i32, i32)) -> Shown {
            let qh = self.queue.handle();
            let (compositor, wm_base, shm, manager) = self.globals.clone().unwrap();
            let surface = compositor.create_surface(&qh, ());
            let toplevel = wm_base
                .get_xdg_surface(&surface, &qh, ())
                .get_toplevel(&qh, ());
            toplevel.set_title(title.into());
            let decoration = manager.get_toplevel_decoration(&toplevel, &qh, ());
            let configures = self.client.configures;
            surface.commit();
            self.run_until("the first configure", |c, _| c.configures > configures);
            let file = shm_file(w, h, fill);
            let pool = shm.create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            let name = title.to_owned();
            self.run_until("the window", |_, s| find(s, &name).is_some());
            let window = self.window(title);
            self.state.space.map_element(window, at, false);
            Shown {
                _toplevel: toplevel,
                _decoration: decoration,
                _file: file,
            }
        }

        fn window(&self, title: &str) -> Window {
            find(&self.state, title).unwrap()
        }

        fn key(&mut self, code: u32, pressed: bool) {
            let state = if pressed {
                KeyState::Pressed
            } else {
                KeyState::Released
            };
            self.state.keyboard_key(Keycode::new(code), state, 10);
        }

        fn tap(&mut self, code: u32) {
            self.key(code, true);
            self.key(code, false);
        }

        fn button(&mut self, pressed: bool) {
            let state = if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            };
            self.state.pointer_button(BTN_LEFT, state, 20);
        }

        fn click(&mut self, at: Point<f64, Logical>) {
            self.state.pointer_motion(at, 20);
            self.button(true);
            self.button(false);
        }

        /// Long enough after now for every animation to have settled.
        fn later(&self) -> Duration {
            self.state.now() + Duration::from_secs(5)
        }

        fn focused_title(&self) -> Option<String> {
            State::title(&self.state.focused_window()?)
        }
    }

    fn find(state: &State, title: &str) -> Option<Window> {
        state
            .space
            .elements()
            .find(|w| State::title(w).as_deref() == Some(title))
            .cloned()
    }

    const FILL: Color = Color::rgb(0x15, 0x22, 0x38);

    /// Two windows on a screen of 1440 × 900, "Back" then "Front", which has the keyboard.
    fn two_windows() -> (Harness, Vec<Shown>) {
        let mut h = Harness::start(&[(1440, 900)]);
        let back = h.open("Back", (600, 400), FILL, (100, 200));
        let front = h.open("Front", (500, 350), FILL, (700, 300));
        h.sync();
        assert_eq!(h.focused_title().as_deref(), Some("Front"));
        (h, vec![back, front])
    }

    // Sherlock's consent window (lot A-11b, ADR 0031) shares this harness: a client with
    // windows, and a fake sherlockd on the consent socket.

    fn super_d(h: &mut Harness) {
        h.key(KEY_SUPER, true);
        h.tap(KEY_D);
        h.key(KEY_SUPER, false);
    }

    /// Super + D: each window slides off the side it is nearer, takes no click, and the
    /// keyboard leaves it; Super + D again brings them back where they were, the keyboard to
    /// the window that had it.
    #[test]
    fn super_d_moves_the_windows_aside_and_brings_them_back() {
        let (mut h, _shown) = two_windows();
        let back = h.window("Back");
        let front = h.window("Front");
        let before = (
            h.state.space.element_location(&back),
            h.state.space.element_location(&front),
        );
        super_d(&mut h);
        assert!(h.state.desktop_shown());
        assert!(h.state.focused_window().is_none());
        let later = h.later();
        let left = h.state.workspace_shift(&back, later).unwrap();
        let right = h.state.workspace_shift(&front, later).unwrap();
        assert!(left < -700.0, "Back goes left: {left}");
        assert!(right > 740.0, "Front goes right: {right}");
        // Nothing is moved in the space: the clients are told nothing.
        assert_eq!(h.state.space.element_location(&back), before.0);
        // A click where Front was reaches no window.
        let buttons = h.client.buttons;
        h.click((900.0, 450.0).into());
        h.sync();
        assert_eq!(h.client.buttons, buttons, "no window under the pointer");
        super_d(&mut h);
        assert!(!h.state.desktop_shown());
        assert_eq!(h.focused_title().as_deref(), Some("Front"));
        assert_eq!(h.state.workspace_shift(&front, h.later()), Some(0.0));
        h.state.refresh();
        assert_eq!(
            (
                h.state.space.element_location(&back),
                h.state.space.element_location(&front)
            ),
            before
        );
    }

    /// A window brought to the front while the desktop shows brings them all back, as on
    /// macOS; Mission Control too.
    #[test]
    fn a_window_activated_or_mission_control_brings_the_windows_back() {
        let (mut h, _shown) = two_windows();
        super_d(&mut h);
        let back = h.window("Back");
        h.state.activate(&back);
        assert!(!h.state.desktop_shown());
        assert_eq!(h.focused_title().as_deref(), Some("Back"));
        assert_eq!(
            h.state.workspace_shift(&h.window("Front"), h.later()),
            Some(0.0)
        );
        super_d(&mut h);
        assert!(h.state.desktop_shown());
        h.key(KEY_SUPER, true);
        h.tap(KEY_TAB);
        h.key(KEY_SUPER, false);
        assert!(h.state.overview_open());
        assert!(!h.state.desktop_shown());
    }

    /// The hot corner, bottom right by default: reached, the desktop shows; it triggers again
    /// only once the pointer left it, and then brings the windows back. Off, it does nothing.
    #[test]
    fn the_hot_corner_shows_the_desktop_once_per_visit() {
        let (mut h, _shown) = two_windows();
        h.state.set_hot_corner(HotCorner::BottomRight);
        h.state.pointer_motion((1000.0, 600.0).into(), 30);
        h.state.pointer_motion((1439.0, 899.0).into(), 31);
        assert!(h.state.desktop_shown());
        // Staying in the corner does nothing more.
        h.state.pointer_motion((1438.5, 899.0).into(), 32);
        assert!(h.state.desktop_shown());
        // Out, then back: the windows come back.
        h.state.pointer_motion((1200.0, 700.0).into(), 33);
        h.state.pointer_motion((1439.0, 899.0).into(), 34);
        assert!(!h.state.desktop_shown());
        h.state.set_hot_corner(HotCorner::None);
        h.state.pointer_motion((1200.0, 700.0).into(), 35);
        h.state.pointer_motion((1439.0, 899.0).into(), 36);
        assert!(!h.state.desktop_shown());
    }
}
