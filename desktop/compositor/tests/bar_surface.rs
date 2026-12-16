//! The bar always shows on a lit screen (lot Q-300): « des fois la barre du haut ne s'affiche
//! pas alors qu'elle est démarrée ».
//!
//! - Started before any screen, the bar waits for one instead of being closed (its program
//!   stopped, then started again by the session into the same void, five times, then given up).
//! - The last screen unplugged and plugged in again (a GPU or a connector probed again, a
//!   resume), the bar is parked, not closed, and comes back mapped on the top layer.
//! - No configure of the bar ever has a dimension of 0: exwlshellev never draws a surface of
//!   size 0 and waits forever.
//! - A fullscreen window that shows nothing does not hide the bar; leaving fullscreen, or a
//!   game minimizing itself, brings it in front again.
//! - The watchdog stops a bar that shows nothing on a lit screen, never one that shows or that
//!   has no screen to show on.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        fs::{File, OpenOptions},
        os::{fd::AsFd, unix::net::UnixStream},
        rc::Rc,
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use compositor::State;
    use smithay::{
        desktop::layer_map_for_output, output::Output, reexports::calloop::EventLoop,
        wayland::shell::wlr_layer::Layer as ServerLayer,
    };
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
        protocol::{
            wl_buffer::WlBuffer,
            wl_compositor::WlCompositor,
            wl_output::WlOutput,
            wl_registry,
            wl_shm::{Format, WlShm},
            wl_shm_pool::WlShmPool,
            wl_surface::WlSurface,
        },
    };
    use wayland_protocols::xdg::shell::client::{
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::XdgToplevel,
        xdg_wm_base::{self, XdgWmBase},
    };
    use wayland_protocols_wlr::layer_shell::v1::client::{
        zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
        zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
    };

    /// What a client received.
    #[derive(Default)]
    struct Client {
        globals: Vec<(u32, String, u32)>,
        /// The sizes of the bar's configures, in order.
        configures: Vec<(u32, u32)>,
        closed: bool,
        /// The window's xdg configure came.
        configured: bool,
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

    impl Dispatch<ZwlrLayerSurfaceV1, ()> for Client {
        fn event(
            client: &mut Self,
            layer: &ZwlrLayerSurfaceV1,
            event: zwlr_layer_surface_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                zwlr_layer_surface_v1::Event::Configure {
                    serial,
                    width,
                    height,
                } => {
                    layer.ack_configure(serial);
                    client.configures.push((width, height));
                }
                zwlr_layer_surface_v1::Event::Closed => client.closed = true,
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
                client.configured = true;
            }
        }
    }

    delegate_noop!(Client: WlCompositor);
    delegate_noop!(Client: ignore WlSurface);
    delegate_noop!(Client: ignore WlShm);
    delegate_noop!(Client: ignore WlOutput);
    delegate_noop!(Client: WlShmPool);
    delegate_noop!(Client: ignore WlBuffer);
    delegate_noop!(Client: ZwlrLayerShellV1);
    delegate_noop!(Client: ignore XdgToplevel);

    /// One side of a connection to the compositor.
    struct Side {
        conn: Connection,
        queue: EventQueue<Client>,
        client: Client,
        registry: wl_registry::WlRegistry,
        files: Vec<File>,
    }

    impl Side {
        fn new(stream: UnixStream) -> Self {
            let conn = Connection::from_socket(stream).unwrap();
            let queue = conn.new_event_queue();
            let registry = conn.display().get_registry(&queue.handle(), ());
            Self {
                conn,
                queue,
                client: Client::default(),
                registry,
                files: Vec::new(),
            }
        }

        fn bind<I: Proxy + 'static>(&self) -> I
        where
            Client: Dispatch<I, ()>,
        {
            let name = I::interface().name;
            let (id, _, version) = self.client.globals.iter().find(|g| g.1 == name).unwrap();
            self.registry.bind(
                *id,
                (*version).min(I::interface().version),
                &self.queue.handle(),
                (),
            )
        }

        fn draw(&mut self, surface: &WlSurface, w: i32, h: i32) {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("compositor-bar-surface-{}-{n}", std::process::id()));
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&path)
                .unwrap();
            std::fs::remove_file(&path).unwrap();
            file.set_len((w * h * 4) as u64).unwrap();
            let qh = self.queue.handle();
            let shm: WlShm = self.bind();
            let pool = shm.create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            self.files.push(file);
        }

        fn read(&mut self) {
            let _ = self.conn.flush();
            if let Some(guard) = self.queue.prepare_read() {
                let _ = guard.read();
            }
            let _ = self.queue.dispatch_pending(&mut self.client);
        }
    }

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        app: Side,
        shell: Side,
    }

    impl Harness {
        /// `screens` screens of 1280 × 800, an application and the shell connected.
        fn start(screens: usize) -> Self {
            let event_loop = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            for _ in 0..screens {
                state.add_output((1280, 800).into(), 1.0);
            }
            let (server, app) = UnixStream::pair().unwrap();
            state.insert_client(server);
            let (server, shell) = UnixStream::pair().unwrap();
            state.insert_shell_client(server);
            let mut h = Self {
                event_loop,
                state,
                app: Side::new(app),
                shell: Side::new(shell),
            };
            h.run_until("the globals", |h| {
                let sees = |s: &Side| s.client.globals.iter().any(|g| g.1 == "wl_shm");
                sees(&h.app)
                    && h.shell
                        .client
                        .globals
                        .iter()
                        .any(|g| g.1 == "zwlr_layer_shell_v1")
            });
            h
        }

        fn turn(&mut self) {
            self.app.conn.flush().ok();
            self.shell.conn.flush().ok();
            self.event_loop
                .dispatch(Some(Duration::from_millis(2)), &mut self.state)
                .unwrap();
            self.state.refresh();
            self.app.read();
            self.shell.read();
        }

        fn run_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
            for _ in 0..200 {
                self.turn();
                if done(self) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        fn turns(&mut self, count: usize) {
            for _ in 0..count {
                self.turn();
            }
        }

        /// The bar as the real one asks for it: the top layer, both sides and the top, 36 high,
        /// margins of 8 and 6, no screen named. Its first commit, without a buffer.
        fn bar(&mut self) -> (WlSurface, ZwlrLayerSurfaceV1) {
            let qh = self.shell.queue.handle();
            let compositor: WlCompositor = self.shell.bind();
            let layer_shell: ZwlrLayerShellV1 = self.shell.bind();
            let surface = compositor.create_surface(&qh, ());
            let bar =
                layer_shell.get_layer_surface(&surface, None, Layer::Top, "bar".into(), &qh, ());
            bar.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
            bar.set_size(0, 36);
            bar.set_margin(6, 8, 0, 8);
            bar.set_exclusive_zone(36);
            surface.commit();
            (surface, bar)
        }

        /// The bar drawn at the size of its last configure.
        fn draw_bar(&mut self, surface: &WlSurface) {
            let (w, h) = *self.shell.client.configures.last().unwrap();
            self.shell.draw(surface, w as i32, h as i32);
        }

        /// A window of the application, fullscreen; drawn if `drawn`.
        fn fullscreen_window(&mut self, drawn: bool) -> (XdgToplevel, WlSurface) {
            let qh = self.app.queue.handle();
            let compositor: WlCompositor = self.app.bind();
            let wm_base: XdgWmBase = self.app.bind();
            let surface = compositor.create_surface(&qh, ());
            let toplevel = wm_base
                .get_xdg_surface(&surface, &qh, ())
                .get_toplevel(&qh, ());
            toplevel.set_title("Jeu".into());
            toplevel.set_app_id("org.test.Game".into());
            toplevel.set_fullscreen(None);
            surface.commit();
            self.run_until("the window's configure", |h| h.app.client.configured);
            if drawn {
                self.app.draw(&surface, 1280, 800);
                self.run_until("the window drawn", |h| {
                    h.state.space.elements().any(|w| {
                        h.state.space.element_geometry(w).map(|g| g.size)
                            == Some((1280, 800).into())
                    })
                });
            } else {
                self.turns(10);
            }
            (toplevel, surface)
        }

        fn screen(&self) -> Output {
            self.state.space.outputs().next().cloned().unwrap()
        }
    }

    /// The bar is mapped on the top layer of `output`, with its buffer.
    fn bar_on_top(output: &Output) -> bool {
        layer_map_for_output(output)
            .layers_on(ServerLayer::Top)
            .any(|l| {
                l.namespace() == "bar"
                    && smithay::backend::renderer::utils::with_renderer_surface_state(
                        l.wl_surface(),
                        |s| s.buffer().is_some(),
                    )
                    .unwrap_or(false)
            })
    }

    /// The bar is drawn in front of the windows of `output`: mapped, on top, not covered.
    fn bar_in_front(state: &State, output: &Output) -> bool {
        bar_on_top(output) && state.fullscreen_on(output).is_none()
    }

    fn no_zero(configures: &[(u32, u32)]) {
        assert!(
            configures.iter().all(|(w, h)| *w > 0 && *h > 0),
            "a configure of 0: {configures:?}"
        );
    }

    #[test]
    fn the_bar_started_before_any_screen_waits_for_one() {
        let mut h = Harness::start(0);
        let (surface, _bar) = h.bar();
        h.turns(10);
        // Not closed: parked, with no configure yet (it has no size to be given).
        assert!(!h.shell.client.closed, "the bar was closed");
        assert!(h.shell.client.configures.is_empty());
        assert_eq!(h.state.parked_namespaces(), ["bar"]);
        // The screen comes: the bar is configured at its width, and shows once drawn.
        h.state.add_output((1280, 800).into(), 1.0);
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        assert_eq!(h.shell.client.configures.last(), Some(&(1264, 36)));
        h.draw_bar(&surface);
        let screen = h.screen();
        h.run_until("the bar shown", |h| bar_in_front(&h.state, &screen));
        assert!(h.state.parked_namespaces().is_empty());
        no_zero(&h.shell.client.configures);
    }

    #[test]
    fn the_last_screen_unplugged_and_plugged_in_again_the_bar_comes_back() {
        let mut h = Harness::start(1);
        let (surface, _bar) = h.bar();
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        h.draw_bar(&surface);
        let first = h.screen();
        h.run_until("the bar shown", |h| bar_in_front(&h.state, &first));
        // The only screen goes (its card probed again, a resume): the bar waits.
        h.state.remove_screen(&first);
        h.turns(10);
        assert!(!h.shell.client.closed, "the bar was closed");
        assert_eq!(h.state.parked_namespaces(), ["bar"]);
        // It comes back: the bar on its top layer again, with the buffer it had.
        h.state.add_output((1280, 800).into(), 1.0);
        let second = h.screen();
        h.run_until("the bar back", |h| bar_in_front(&h.state, &second));
        assert!(!h.shell.client.closed);
        // Another screen, of another width, after another void: configured at its width.
        h.state.remove_screen(&second);
        h.turns(5);
        h.state.add_output((1920, 1080).into(), 1.0);
        h.run_until("the bar at the new width", |h| {
            h.shell.client.configures.last() == Some(&(1904, 36))
        });
        h.draw_bar(&surface);
        let third = h.screen();
        h.run_until("the bar shown again", |h| bar_in_front(&h.state, &third));
        no_zero(&h.shell.client.configures);
        // The windows' area starts under it.
        let area = h.state.work_area(&third).unwrap();
        assert!(area.loc.y >= 36, "{area:?}");
    }

    #[test]
    fn a_bar_parked_before_its_first_commit_is_configured_at_its_first_commit() {
        let mut h = Harness::start(0);
        let qh = h.shell.queue.handle();
        let compositor: WlCompositor = h.shell.bind();
        let layer_shell: ZwlrLayerShellV1 = h.shell.bind();
        let surface = compositor.create_surface(&qh, ());
        let bar = layer_shell.get_layer_surface(&surface, None, Layer::Top, "bar".into(), &qh, ());
        h.turns(5);
        // The screen comes before the bar's first commit: nothing sent before it.
        h.state.add_output((1280, 800).into(), 1.0);
        h.turns(5);
        assert!(h.shell.client.configures.is_empty());
        bar.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
        bar.set_size(0, 36);
        bar.set_margin(6, 8, 0, 8);
        bar.set_exclusive_zone(36);
        surface.commit();
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        assert_eq!(h.shell.client.configures, [(1264, 36)]);
    }

    #[test]
    fn a_fullscreen_window_that_shows_nothing_leaves_the_bar_in_front() {
        let mut h = Harness::start(1);
        let (surface, _bar) = h.bar();
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        h.draw_bar(&surface);
        let screen = h.screen();
        h.run_until("the bar shown", |h| bar_in_front(&h.state, &screen));
        // Fullscreen, but nothing drawn yet (a game compiling its shaders): the bar stays.
        let (toplevel, window_surface) = h.fullscreen_window(false);
        assert!(bar_in_front(&h.state, &screen), "hidden behind nothing");
        // Drawn: the game covers the top layer, as it should.
        h.app.draw(&window_surface, 1280, 800);
        h.run_until("the game covers the bar", |h| {
            h.state.fullscreen_on(&screen).is_some()
        });
        // Leaving fullscreen: the bar in front again.
        toplevel.unset_fullscreen();
        window_surface.commit();
        h.run_until("the bar in front again", |h| {
            bar_in_front(&h.state, &screen)
        });
    }

    #[test]
    fn a_fullscreen_game_minimized_leaves_the_bar_in_front() {
        let mut h = Harness::start(1);
        let (surface, _bar) = h.bar();
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        h.draw_bar(&surface);
        let screen = h.screen();
        let (_toplevel, _window_surface) = h.fullscreen_window(true);
        h.run_until("the game covers the bar", |h| {
            h.state.fullscreen_on(&screen).is_some()
        });
        // A Proton game that loses the keyboard minimizes itself.
        let game = h.state.fullscreen_on(&screen).unwrap();
        h.state.minimize(&game);
        h.run_until("the bar in front again", |h| {
            bar_in_front(&h.state, &screen)
        });
    }

    /// The pids the watchdog asked to stop, with a patience of 0.
    fn watch(state: &mut State) -> Rc<RefCell<Vec<i32>>> {
        let stopped = Rc::new(RefCell::new(Vec::new()));
        let record = stopped.clone();
        state.set_bar_watchdog(
            Duration::ZERO,
            Duration::ZERO,
            Box::new(move |pid| {
                record.borrow_mut().push(pid);
                true
            }),
        );
        stopped
    }

    fn me() -> i32 {
        i32::try_from(std::process::id()).unwrap()
    }

    #[test]
    fn the_watchdog_stops_a_bar_that_shows_nothing_on_a_lit_screen() {
        let mut h = Harness::start(1);
        let stopped = watch(&mut h.state);
        let (_surface, _bar) = h.bar();
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        assert_eq!(h.state.bars_watched(), [me()]);
        // Configured, never drawn (its renderer stuck): stopped, once.
        h.state.check_bar();
        assert_eq!(*stopped.borrow(), [me()]);
        h.state.check_bar();
        assert_eq!(*stopped.borrow(), [me()]);
        assert!(h.state.bars_watched().is_empty());
    }

    #[test]
    fn the_watchdog_stops_a_bar_whose_surface_is_gone() {
        let mut h = Harness::start(1);
        let stopped = watch(&mut h.state);
        let (surface, bar) = h.bar();
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        h.draw_bar(&surface);
        let screen = h.screen();
        h.run_until("the bar shown", |h| bar_in_front(&h.state, &screen));
        h.state.check_bar();
        assert!(stopped.borrow().is_empty(), "a bar shown is left alone");
        // Its surface destroyed, its process still connected: stopped.
        bar.destroy();
        surface.destroy();
        h.run_until("the surface gone", |_| !bar_on_top(&screen));
        h.state.check_bar();
        assert_eq!(*stopped.borrow(), [me()]);
    }

    /// The bar holds two connections to the shell socket: its surfaces on one, the workspaces
    /// and windows on the other (lot Q-300b). Shown on the first, it is not stopped for the
    /// second, which has no surface: in CI's install journey, it was, every 16 s.
    #[test]
    fn the_watchdog_judges_the_bar_by_its_process_not_by_one_connection() {
        let mut h = Harness::start(1);
        let stopped = watch(&mut h.state);
        let (surface, _bar) = h.bar();
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        h.draw_bar(&surface);
        let screen = h.screen();
        h.run_until("the bar shown", |h| bar_in_front(&h.state, &screen));
        // Its second connection, known by the process's name, as the real bar's is.
        let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
        h.state.set_bar_process(comm.trim_end());
        let (server, other) = UnixStream::pair().unwrap();
        h.state.insert_shell_client(server);
        let mut other = Side::new(other);
        for _ in 0..10 {
            h.turn();
            other.read();
        }
        assert_eq!(h.state.bars_watched(), [me()], "one process, watched once");
        h.state.check_bar();
        h.state.check_bar();
        assert!(
            stopped.borrow().is_empty(),
            "stopped for its other connection"
        );
    }

    /// Before its first frame, the bar has the patience of a renderer starting (lavapipe on a
    /// loaded machine took 17 s in CI); once it has drawn, losing its surface is judged at once
    /// here (a patience of 0).
    #[test]
    fn the_watchdog_waits_for_the_first_frame_with_its_own_patience() {
        let mut h = Harness::start(1);
        let stopped = Rc::new(RefCell::new(Vec::new()));
        let record = stopped.clone();
        h.state.set_bar_watchdog(
            Duration::ZERO,
            Duration::from_secs(3600),
            Box::new(move |pid| {
                record.borrow_mut().push(pid);
                true
            }),
        );
        let (surface, bar) = h.bar();
        h.run_until("the bar's configure", |h| {
            !h.shell.client.configures.is_empty()
        });
        h.state.check_bar();
        assert!(stopped.borrow().is_empty(), "its first frame still coming");
        h.draw_bar(&surface);
        let screen = h.screen();
        h.run_until("the bar shown", |h| bar_in_front(&h.state, &screen));
        h.state.check_bar();
        assert!(stopped.borrow().is_empty());
        bar.destroy();
        surface.destroy();
        h.run_until("the surface gone", |_| !bar_on_top(&screen));
        h.state.check_bar();
        assert_eq!(*stopped.borrow(), [me()]);
    }

    #[test]
    fn the_watchdog_leaves_a_bar_without_a_screen_alone() {
        let mut h = Harness::start(0);
        let stopped = watch(&mut h.state);
        let (_surface, _bar) = h.bar();
        h.turns(10);
        h.state.check_bar();
        assert!(stopped.borrow().is_empty(), "nowhere to show");
        assert_eq!(h.state.bars_watched(), [me()]);
    }
}
