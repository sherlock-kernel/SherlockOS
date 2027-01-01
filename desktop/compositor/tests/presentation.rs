//! `wp_presentation` (lot Q-331), without a screen: a Wayland client on a socket pair asks when
//! its picture is shown, and is answered by the virtual screen's frames.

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
    use smithay::reexports::calloop::EventLoop;
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
        protocol::{
            wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_output::WlOutput, wl_registry,
            wl_shm::Format, wl_shm::WlShm, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
        },
    };
    use wayland_protocols::{
        wp::presentation_time::client::{
            wp_presentation::{self, WpPresentation},
            wp_presentation_feedback::{self, WpPresentationFeedback},
        },
        xdg::shell::client::{
            xdg_surface::{self, XdgSurface},
            xdg_toplevel::XdgToplevel,
            xdg_wm_base::{self, XdgWmBase},
        },
    };

    const BUDGET: Duration = Duration::from_secs(15);
    const CLOCK_MONOTONIC: u32 = 1;

    /// What a feedback was told, by the number it was asked with.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Answer {
        Presented { at: Duration, refresh: u32 },
        Discarded,
    }

    #[derive(Default)]
    struct Seen {
        globals: Vec<(u32, String, u32)>,
        configured: bool,
        clock: Option<u32>,
        answers: Vec<(u32, Answer)>,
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
                seen.configured = true;
            }
        }
    }

    impl Dispatch<WpPresentation, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &WpPresentation,
            event: wp_presentation::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wp_presentation::Event::ClockId { clk_id } = event {
                seen.clock = Some(clk_id);
            }
        }
    }

    impl Dispatch<WpPresentationFeedback, u32> for Seen {
        fn event(
            seen: &mut Self,
            _: &WpPresentationFeedback,
            event: wp_presentation_feedback::Event,
            number: &u32,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            let answer = match event {
                wp_presentation_feedback::Event::Presented {
                    tv_sec_hi,
                    tv_sec_lo,
                    tv_nsec,
                    refresh,
                    ..
                } => Answer::Presented {
                    at: Duration::new((u64::from(tv_sec_hi) << 32) | u64::from(tv_sec_lo), tv_nsec),
                    refresh,
                },
                wp_presentation_feedback::Event::Discarded => Answer::Discarded,
                _ => return,
            };
            seen.answers.push((*number, answer));
        }
    }

    delegate_noop!(Seen: WlCompositor);
    delegate_noop!(Seen: ignore WlSurface);
    delegate_noop!(Seen: ignore WlOutput);
    delegate_noop!(Seen: ignore WlShm);
    delegate_noop!(Seen: WlShmPool);
    delegate_noop!(Seen: ignore WlBuffer);
    delegate_noop!(Seen: ignore XdgToplevel);

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        conn: Connection,
        queue: EventQueue<Seen>,
        registry: wl_registry::WlRegistry,
        seen: Seen,
    }

    impl Harness {
        /// One virtual screen of 60 Hz, its frames sent if `frames`, and a client.
        fn start(frames: bool) -> Self {
            let event_loop = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            if frames {
                compositor::headless::init(&event_loop, &mut state, &[1.0]).unwrap();
            } else {
                state.add_output((1440, 900).into(), 1.0);
            }
            let (server_side, client_side) = UnixStream::pair().unwrap();
            state.insert_client(server_side);
            let conn = Connection::from_socket(client_side).unwrap();
            let queue = conn.new_event_queue();
            let registry = conn.display().get_registry(&queue.handle(), ());
            let mut harness = Self {
                event_loop,
                state,
                conn,
                queue,
                registry,
                seen: Seen::default(),
            };
            harness.wait("the globals", |seen| !seen.globals.is_empty());
            harness
        }

        fn pump(&mut self) {
            let _ = self.conn.flush();
            self.event_loop
                .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                .unwrap();
            self.state.refresh();
            if let Some(guard) = self.queue.prepare_read() {
                let _ = guard.read();
            }
            self.queue.dispatch_pending(&mut self.seen).unwrap();
        }

        fn wait(&mut self, what: &str, done: impl Fn(&Seen) -> bool) {
            let deadline = Instant::now() + BUDGET;
            while !done(&self.seen) {
                assert!(Instant::now() < deadline, "timed out waiting for: {what}");
                self.pump();
            }
        }

        fn bind<I: Proxy + 'static>(&self) -> I
        where
            Seen: Dispatch<I, ()>,
        {
            let name = I::interface().name;
            let (id, _, version) = self.seen.globals.iter().find(|g| g.1 == name).unwrap();
            let version = (*version).min(I::interface().version);
            self.registry.bind(*id, version, &self.queue.handle(), ())
        }

        /// A window ready for its first picture, and a buffer for it.
        fn window(&mut self) -> (WlSurface, WlBuffer, File) {
            let qh = self.queue.handle();
            let surface = self.bind::<WlCompositor>().create_surface(&qh, ());
            self.bind::<XdgWmBase>()
                .get_xdg_surface(&surface, &qh, ())
                .get_toplevel(&qh, ());
            surface.commit();
            self.wait("the configure", |seen| seen.configured);
            let (w, h) = (100, 80);
            let file = shm_file((w * h * 4) as u64);
            let pool = self
                .bind::<WlShm>()
                .create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
            (surface, buffer, file)
        }

        /// Commits a picture and asks, as `number`, when it is shown.
        fn show(&self, time: &WpPresentation, surface: &WlSurface, buffer: &WlBuffer, number: u32) {
            time.feedback(surface, &self.queue.handle(), number);
            surface.attach(Some(buffer), 0, 0);
            surface.damage(0, 0, i32::MAX, i32::MAX);
            surface.commit();
        }
    }

    fn shm_file(size: u64) -> File {
        // The tests run side by side: one name each.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("presentation-{}-{n}", std::process::id()));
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

    #[test]
    fn a_client_learns_when_its_picture_is_shown() {
        let mut h = Harness::start(true);
        let time: WpPresentation = h.bind();
        h.wait("the clock", |seen| seen.clock.is_some());
        assert_eq!(h.seen.clock, Some(CLOCK_MONOTONIC));
        let (surface, buffer, _file) = h.window();
        h.show(&time, &surface, &buffer, 1);
        h.wait("the first answer", |seen| !seen.answers.is_empty());
        h.show(&time, &surface, &buffer, 2);
        h.wait("the second answer", |seen| seen.answers.len() == 2);
        let [
            (1, Answer::Presented { at: first, refresh }),
            (2, Answer::Presented { at: second, .. }),
        ] = h.seen.answers[..]
        else {
            panic!("not shown: {:?}", h.seen.answers);
        };
        assert!(!first.is_zero() && second > first, "{first:?}, {second:?}");
        assert_eq!(refresh, 16_666_666, "60 Hz, in nanoseconds");
    }

    #[test]
    fn a_picture_replaced_before_any_frame_is_discarded() {
        let mut h = Harness::start(false);
        let time: WpPresentation = h.bind();
        let (surface, buffer, _file) = h.window();
        h.show(&time, &surface, &buffer, 1);
        h.show(&time, &surface, &buffer, 2);
        h.wait("the answer", |seen| !seen.answers.is_empty());
        for _ in 0..10 {
            h.pump();
        }
        assert_eq!(
            h.seen.answers,
            [(1, Answer::Discarded)],
            "no frame was shown"
        );
    }
}
