//! « Réduire les animations » and the windows (lot UX-02): with the setting on, or with
//! « Effets visuels : Aucun », a window is whole from its first frame and leaves nothing behind
//! when it closes. Before this lot only `--window-animations off` did it: the setting of
//! Control Room's Accessibility page left the opening and the closing as they were, against
//! what `docs/compositor.md` said.
//!
//! The setting is one switch for the whole process (`sherlock_ui::motion`): this test has a
//! file, and so a process, of its own.
//!
//! Lot UX-03 adds the rest of what the compositor moves: the workspaces, Mission Control, the
//! on-screen display, the arrival of the desktop. That test chooses for its thread only
//! (`motion::set_thread_still`), so the two do not disturb each other.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        fs::{File, OpenOptions},
        os::{fd::AsFd, unix::net::UnixStream},
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use compositor::State;
    use sherlock_ui::motion::{self, Effects};
    use smithay::reexports::calloop;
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

    const SIZE: (i32, i32) = (320, 200);

    #[derive(Default)]
    struct Seen {
        globals: Vec<(u32, String, u32)>,
        /// Configures of xdg surfaces acknowledged.
        configured: usize,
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
            _: &mut Self,
            wm_base: &XdgWmBase,
            event: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = event {
                wm_base.pong(serial);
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

    /// A client's window, shown.
    struct Shown {
        toplevel: XdgToplevel,
        xdg: XdgSurface,
        surface: WlSurface,
    }

    impl Shown {
        /// The client closes it.
        fn close(self) {
            self.toplevel.destroy();
            self.xdg.destroy();
            self.surface.destroy();
        }
    }

    struct Harness {
        event_loop: calloop::EventLoop<'static, State>,
        state: State,
        conn: Connection,
        queue: EventQueue<Seen>,
        registry: wl_registry::WlRegistry,
        seen: Seen,
        _files: Vec<File>,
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
        fn show(&mut self) -> Shown {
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
            Shown {
                toplevel,
                xdg,
                surface,
            }
        }

        /// How the window shown last is drawn now: its opacity and its scale.
        fn look(&self) -> (f32, f64) {
            let window = self.state.space.elements().last().unwrap();
            let visual = self.state.window_visual(window, self.state.now()).unwrap();
            (visual.opacity, visual.scale)
        }

        /// Closes `shown`, and returns how many closing windows are still drawn once it is
        /// gone from the space.
        fn close(&mut self, shown: Shown) -> usize {
            let windows = self.state.space.elements().count();
            shown.close();
            self.turn_until("the window gone", |h| {
                h.state.space.elements().count() < windows
            });
            self.state.closing_windows().0
        }
    }

    fn shm_file(size: u64) -> File {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("reduced-motion-{}-{n}", std::process::id());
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

    /// Lot UX-03: with « Réduire les animations » the workspaces do not slide, Mission
    /// Control is open or closed and never in between, the on-screen display does not
    /// stretch, and the desktop arrives whole. Each is seen moving first, so that the test
    /// would notice a state that never animates.
    #[test]
    fn with_reduced_motion_nothing_of_the_desktop_slides_nor_scales() {
        use compositor::arrival::{self, Part};
        use compositor::osd::{Edge, Level};
        use sherlock_ui::osd::Kind;
        let level = Level {
            kind: Kind::Volume,
            percent: 100,
            muted: false,
        };
        let mut h = Harness::start();
        h.state.set_workspace_count(3);
        let _window = h.show();
        std::thread::sleep(motion::WINDOW_OPEN * 2);
        h.turn();

        // Every effect: each of them is mid-way a moment after it starts.
        motion::set_thread_still(Some(false));
        h.state.activate_workspace_by(1);
        let now = h.state.now() + Duration::from_millis(30);
        assert!(h.state.workspaces_sliding(now));
        let view = h.state.workspace_view(now);
        assert!(view > 0.0 && view < 1.0, "sliding: {view}");
        h.state.activate_workspace_by(-1);
        h.state.toggle_overview();
        let now = h.state.now() + Duration::from_millis(30);
        assert!(h.state.overview_open() && h.state.overview_animating(now));
        let open = h.state.overview_progress(now);
        assert!(open > 0.0 && open < 1.0, "opening: {open}");
        h.state.toggle_overview();
        h.state.show_osd(level, Some(Edge::High));
        std::thread::sleep(Duration::from_millis(30));
        assert!(h.state.osd_stretch() > 0.0, "the pill stretches");
        let start = Duration::from_secs(5);
        let soon = start + Duration::from_millis(60);
        assert!(arrival::zoom(start, soon).is_some_and(|zoom| zoom > 1.0));
        assert!(arrival::progress(Part::Bar, start, soon).is_some_and(|p| p < 1.0));
        assert!(arrival::reappear_delay(3) > Duration::ZERO);
        std::thread::sleep(Duration::from_millis(900));
        h.turn();

        // « Réduire les animations »: at every instant, each is where it goes.
        motion::set_thread_still(Some(true));
        let instants = [0, 1, 16, 50, 200].map(Duration::from_millis);
        h.state.activate_workspace_by(1);
        for after in instants {
            let now = h.state.now() + after;
            assert!(!h.state.workspaces_sliding(now), "{after:?}");
            assert_eq!(h.state.workspace_view(now), 1.0, "{after:?}");
        }
        h.state.toggle_overview();
        for after in instants {
            let now = h.state.now() + after;
            assert!(!h.state.overview_animating(now), "{after:?}");
            assert_eq!(h.state.overview_progress(now), 1.0, "{after:?}");
        }
        h.state.toggle_overview();
        for after in instants {
            let now = h.state.now() + after;
            assert!(!h.state.overview_animating(now), "{after:?}");
            assert_eq!(h.state.overview_progress(now), 0.0, "{after:?}");
        }
        h.state.show_osd(level, Some(Edge::High));
        assert_eq!(h.state.osd_level(), Some(level));
        assert_eq!(h.state.osd_stretch(), 0.0, "the gauge at its end says it");
        for after in instants {
            assert_eq!(arrival::zoom(start, start + after), None);
            let bar = arrival::progress(Part::Bar, start, start + after);
            let dock = arrival::progress(Part::Dock, start, start + after);
            assert!(bar.is_none_or(|p| p == 1.0), "{bar:?}");
            assert!(dock.is_none_or(|p| p == 1.0), "{dock:?}");
        }
        assert_eq!(arrival::reappear_delay(3), Duration::ZERO);
        // The rings of the clicks are a mark the user asked for: they are still drawn.
        assert!(
            compositor::clicks::ring(Duration::from_millis(50)).is_some_and(|(s, o)| {
                s > compositor::clicks::ring(Duration::ZERO).unwrap().0 && o > 0.0
            })
        );
        motion::set_thread_still(None);
        h.state.shutdown();
    }

    #[test]
    fn with_reduced_motion_windows_open_and_close_at_once() {
        let mut h = Harness::start();

        // Every effect: a window opens small and transparent, and its last image stays
        // while it closes. What the two cases below must not do.
        motion::set_reduced(false);
        motion::set_effects(Effects::Full);
        assert!(h.state.window_animations());
        let shown = h.show();
        let (opacity, scale) = h.look();
        assert!(opacity < 1.0 && scale < 1.0, "opening: {opacity} {scale}");
        assert_eq!(h.close(shown), 1, "its last image closes");
        std::thread::sleep(motion::WINDOW_CLOSE * 2);
        h.turn();
        assert_eq!(h.state.closing_windows().0, 0);

        // « Réduire les animations ».
        motion::set_reduced(true);
        assert!(!h.state.window_animations());
        let shown = h.show();
        assert_eq!(h.look(), (1.0, 1.0), "whole from its first frame");
        assert_eq!(h.close(shown), 0, "gone at once");

        // « Effets visuels : Aucun », the animations not reduced.
        motion::set_reduced(false);
        motion::set_effects(Effects::None);
        assert!(!h.state.window_animations());
        let shown = h.show();
        assert_eq!(h.look(), (1.0, 1.0));
        assert_eq!(h.close(shown), 0);

        // Back to every effect: windows animate again, live.
        motion::set_effects(Effects::Full);
        let shown = h.show();
        let (opacity, scale) = h.look();
        assert!(opacity < 1.0 && scale < 1.0, "opening: {opacity} {scale}");
        assert_eq!(h.close(shown), 1);
        h.state.shutdown();
    }
}
