//! A window that stopped answering (lot UX-16b): after a key, the compositor pings the
//! application; without an answer within the time given, the window is dimmed and carries its
//! card; « Attendre » hides the card, and the answer, whenever it comes, takes everything away.
//! The client is in this process: « Forcer à quitter » would only refuse to kill it, so it is
//! not pressed here.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        fs::{File, OpenOptions},
        os::{fd::AsFd, unix::net::UnixStream},
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };

    use compositor::State;
    use sherlock_ui::unresponsive::Button;
    use smithay::{
        backend::input::{ButtonState, KeyState},
        input::keyboard::Keycode,
        reexports::calloop,
    };
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
        protocol::{
            wl_buffer::WlBuffer,
            wl_compositor::WlCompositor,
            wl_registry,
            wl_shm::{Format, WlShm},
            wl_shm_pool::WlShmPool,
            wl_surface::WlSurface,
        },
    };
    use wayland_protocols::xdg::shell::client::{
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::{self, XdgToplevel},
        xdg_wm_base::{self, XdgWmBase},
    };

    const SIZE: (i32, i32) = (640, 400);
    /// The time to answer, short for the test.
    const TIMEOUT: Duration = Duration::from_millis(300);
    // xkb codes: the evdev codes plus 8.
    const KEY_A: u32 = 30 + 8;
    const BTN_LEFT: u32 = 0x110;

    #[derive(Default)]
    struct Seen {
        globals: Vec<(u32, String, u32)>,
        /// Configures of xdg surfaces acknowledged.
        configured: usize,
        /// The client's loop is stuck: pings wait, unanswered.
        stuck: bool,
        pings: Vec<(XdgWmBase, u32)>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for Seen {
        fn event(
            seen: &mut Self,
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
                seen.globals.push((name, interface, version));
            }
        }
    }

    impl Dispatch<XdgWmBase, ()> for Seen {
        fn event(
            seen: &mut Self,
            wm_base: &XdgWmBase,
            event: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = event {
                match seen.stuck {
                    true => seen.pings.push((wm_base.clone(), serial)),
                    false => wm_base.pong(serial),
                }
            }
        }
    }

    impl Dispatch<XdgSurface, ()> for Seen {
        fn event(
            seen: &mut Self,
            surface: &XdgSurface,
            event: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = event {
                surface.ack_configure(serial);
                seen.configured += 1;
            }
        }
    }

    impl Dispatch<XdgToplevel, ()> for Seen {
        fn event(
            _: &mut Self,
            _: &XdgToplevel,
            _: xdg_toplevel::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    delegate_noop!(Seen: WlCompositor);
    delegate_noop!(Seen: ignore WlSurface);
    delegate_noop!(Seen: ignore WlShm);
    delegate_noop!(Seen: WlShmPool);
    delegate_noop!(Seen: ignore WlBuffer);

    struct Harness {
        event_loop: calloop::EventLoop<'static, State>,
        state: State,
        conn: Connection,
        queue: EventQueue<Seen>,
        registry: wl_registry::WlRegistry,
        seen: Seen,
        _files: Vec<File>,
        _kept: Vec<(XdgToplevel, XdgSurface)>,
    }

    impl Harness {
        /// The desktop's compositor and one screen, a client connected.
        fn start() -> Self {
            let event_loop = calloop::EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((1280, 720).into(), 1.0);
            let (server_side, client_side) = UnixStream::pair().unwrap();
            state.insert_client(server_side);
            let conn = Connection::from_socket(client_side).unwrap();
            let queue = conn.new_event_queue();
            let registry = conn.display().get_registry(&queue.handle(), ());
            let mut h = Self {
                event_loop,
                state,
                conn,
                queue,
                registry,
                seen: Seen::default(),
                _files: Vec::new(),
                _kept: Vec::new(),
            };
            h.turn_until("the globals", |h| !h.seen.globals.is_empty());
            h
        }

        fn bind<I: Proxy + 'static>(&self) -> I
        where
            Seen: Dispatch<I, ()>,
        {
            let name = I::interface().name;
            let (id, _, version) = self.seen.globals.iter().find(|g| g.1 == name).unwrap();
            self.registry.bind(
                *id,
                (*version).min(I::interface().version),
                &self.queue.handle(),
                (),
            )
        }

        /// One turn of the loop and of the client.
        fn turn(&mut self) {
            let _ = self.conn.flush();
            self.event_loop
                .dispatch(Some(Duration::from_millis(2)), &mut self.state)
                .unwrap();
            self.state.refresh();
            let _ = self.conn.flush();
            if let Some(guard) = self.queue.prepare_read() {
                let _ = guard.read();
            }
            let _ = self.queue.dispatch_pending(&mut self.seen);
        }

        fn turn_until(&mut self, what: &str, mut done: impl FnMut(&Self) -> bool) {
            for _ in 0..500 {
                self.turn();
                if done(self) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        /// A window of the client, shown with its first buffer.
        fn show(&mut self) -> WlSurface {
            let qh = self.queue.handle();
            let windows = self.state.space.elements().count();
            let configured = self.seen.configured;
            let surface = self.bind::<WlCompositor>().create_surface(&qh, ());
            let xdg = self.bind::<XdgWmBase>().get_xdg_surface(&surface, &qh, ());
            let toplevel = xdg.get_toplevel(&qh, ());
            surface.commit();
            self.turn_until("the first configure", |h| h.seen.configured > configured);
            let (w, h) = SIZE;
            let file = shm_file((w * h * 4) as u64);
            let pool = self
                .bind::<WlShm>()
                .create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.damage_buffer(0, 0, w, h);
            surface.commit();
            self._files.push(file);
            self.turn_until("the window shown", |h| {
                let now = h.state.now();
                let mut elements = h.state.space.elements();
                h.state.space.elements().count() > windows
                    && elements.all(|w| h.state.window_visual(w, now).is_some())
            });
            self._kept.push((toplevel, xdg));
            surface
        }
    }

    fn shm_file(size: u64) -> File {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("unresponsive-{}-{n}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file.set_len(size).unwrap();
        file
    }

    impl Harness {
        /// A key typed: it goes to the window that has the keyboard.
        fn key(&mut self) {
            self.state
                .keyboard_key(Keycode::new(KEY_A), KeyState::Pressed, 0);
            self.state
                .keyboard_key(Keycode::new(KEY_A), KeyState::Released, 0);
        }

        /// A click at `at`.
        fn click(&mut self, at: smithay::utils::Point<f64, smithay::utils::Logical>) {
            self.state.pointer_motion(at, 0);
            self.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 0);
            self.state
                .pointer_button(BTN_LEFT, ButtonState::Released, 0);
        }

        /// Turns the loop for `time`.
        fn run(&mut self, time: Duration) {
            let end = Instant::now() + time;
            while Instant::now() < end {
                self.turn();
            }
        }
    }

    #[test]
    fn a_window_that_does_not_answer_is_dimmed_and_asks_what_to_do() {
        let mut h = Harness::start();
        h.state.set_unresponsive_timeout(TIMEOUT);
        let _surface = h.show();
        let window = h.state.space.elements().next().unwrap().clone();
        // Answering: a key pings it, the answer comes, nothing shows.
        h.key();
        h.run(TIMEOUT * 2);
        assert!(h.state.unresponsive_since(&window).is_none());
        // Stuck: the next key pings it, and nothing answers.
        h.seen.stuck = true;
        h.run(Duration::from_millis(1100));
        h.key();
        h.turn_until("the ping", |h| !h.seen.pings.is_empty());
        assert!(
            h.state.unresponsive_since(&window).is_none(),
            "not before the time to answer"
        );
        h.run(TIMEOUT + Duration::from_millis(50));
        assert!(
            h.state.unresponsive_since(&window).is_some(),
            "late: dimmed"
        );
        let card = h.state.unresponsive_card(&window).expect("its card");
        assert!(card.title[0].contains("ne répond pas"), "{:?}", card.title);
        // The card is in the window.
        let whole = h.state.space.element_geometry(&window).unwrap().to_f64();
        assert!(card.rect.loc.x > whole.loc.x && card.rect.loc.y > whole.loc.y - 40.0);
        // « Attendre »: the card goes, the window stays dimmed.
        let (_, wait) = card
            .buttons
            .iter()
            .find(|(b, _)| *b == Button::Wait)
            .unwrap();
        h.click(wait.loc + wait.size.downscale(2.0).to_point());
        h.turn();
        assert!(
            h.state.unresponsive_card(&window).is_none(),
            "« Attendre » hides it"
        );
        assert!(h.state.unresponsive_since(&window).is_some());
        // The answer comes: the window is itself again.
        h.seen.stuck = false;
        for (wm_base, serial) in std::mem::take(&mut h.seen.pings) {
            wm_base.pong(serial);
        }
        h.turn_until("the answer", |h| {
            h.state.unresponsive_since(&window).is_none()
        });
        assert!(h.state.unresponsive_card(&window).is_none());
    }
}
