//! A window carried by a drag (`xdg_toplevel_drag_v1`), without a screen: a tab torn off a
//! window becomes a new window that follows the pointer, and the drop goes to the window
//! beneath it. An ordinary client (not the shell's) on a socket pair, the pointer through
//! `State::pointer_motion` and `State::pointer_button`, as in the real session.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        fs::{File, OpenOptions},
        os::{fd::AsFd, unix::net::UnixStream},
        time::Duration,
    };

    use compositor::State;
    use smithay::{
        backend::input::ButtonState,
        reexports::{calloop::EventLoop, wayland_server::Resource as _},
        utils::{Logical, Point},
    };
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
        event_created_child,
        protocol::{
            wl_buffer::WlBuffer,
            wl_compositor::WlCompositor,
            wl_data_device::{self, WlDataDevice},
            wl_data_device_manager::{DndAction, WlDataDeviceManager},
            wl_data_offer::WlDataOffer,
            wl_data_source::WlDataSource,
            wl_pointer::{self, WlPointer},
            wl_registry,
            wl_seat::WlSeat,
            wl_shm::{Format, WlShm},
            wl_shm_pool::WlShmPool,
            wl_surface::WlSurface,
        },
    };
    use wayland_protocols::xdg::{
        shell::client::{
            xdg_surface::{self, XdgSurface},
            xdg_toplevel::XdgToplevel,
            xdg_wm_base::{self, XdgWmBase},
        },
        toplevel_drag::v1::client::{
            xdg_toplevel_drag_manager_v1::XdgToplevelDragManagerV1,
            xdg_toplevel_drag_v1::XdgToplevelDragV1,
        },
    };

    const BTN_LEFT: u32 = 0x110;
    const TAB: &str = "application/x-inquiry-tab";

    #[derive(Default)]
    struct Seen {
        globals: Vec<(u32, String, u32)>,
        configures: usize,
        pressed: Option<u32>,
        /// The surface of each `wl_data_device.enter`.
        entered: Vec<WlSurface>,
        dropped: bool,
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
                seen.configures += 1;
            }
        }
    }

    impl Dispatch<WlPointer, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &WlPointer,
            event: wl_pointer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_pointer::Event::Button {
                serial,
                state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                ..
            } = event
            {
                seen.pressed = Some(serial);
            }
        }
    }

    impl Dispatch<WlDataDevice, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &WlDataDevice,
            event: wl_data_device::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_data_device::Event::Enter {
                    serial,
                    surface,
                    id,
                    ..
                } => {
                    // The tab bar takes the tab.
                    if let Some(offer) = id {
                        offer.accept(serial, Some(TAB.into()));
                        offer.set_actions(DndAction::Move, DndAction::Move);
                    }
                    seen.entered.push(surface);
                }
                wl_data_device::Event::Drop => seen.dropped = true,
                _ => {}
            }
        }

        event_created_child!(Seen, WlDataDevice, [
            wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
        ]);
    }

    delegate_noop!(Seen: WlCompositor);
    delegate_noop!(Seen: ignore WlSurface);
    delegate_noop!(Seen: ignore WlSeat);
    delegate_noop!(Seen: ignore WlShm);
    delegate_noop!(Seen: WlShmPool);
    delegate_noop!(Seen: ignore WlBuffer);
    delegate_noop!(Seen: ignore XdgToplevel);
    delegate_noop!(Seen: WlDataDeviceManager);
    delegate_noop!(Seen: ignore WlDataSource);
    delegate_noop!(Seen: ignore WlDataOffer);
    delegate_noop!(Seen: XdgToplevelDragManagerV1);
    delegate_noop!(Seen: XdgToplevelDragV1);

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        conn: Connection,
        queue: EventQueue<Seen>,
        seen: Seen,
        registry: wl_registry::WlRegistry,
        files: Vec<File>,
    }

    impl Harness {
        /// One screen of 800 × 600, an ordinary client.
        fn start() -> Self {
            let event_loop = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((800, 600).into(), 1.0);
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
                seen: Seen::default(),
                registry,
                files: Vec::new(),
            };
            h.wait("the globals", |s, _| {
                s.globals.iter().any(|g| g.1 == "wl_shm")
            });
            h
        }

        fn qh(&self) -> QueueHandle<Seen> {
            self.queue.handle()
        }

        fn bind<I: Proxy + 'static>(&self) -> I
        where
            Seen: Dispatch<I, ()>,
        {
            let name = I::interface().name;
            let (id, _, version) = self.seen.globals.iter().find(|g| g.1 == name).unwrap();
            self.registry
                .bind(*id, (*version).min(I::interface().version), &self.qh(), ())
        }

        fn wait(&mut self, what: &str, done: impl Fn(&Seen, &State) -> bool) {
            for _ in 0..200 {
                let _ = self.conn.flush();
                self.event_loop
                    .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                    .unwrap();
                self.state.refresh();
                let _ = self.conn.flush();
                if let Some(guard) = self.queue.prepare_read() {
                    let _ = guard.read();
                }
                self.queue.dispatch_pending(&mut self.seen).unwrap();
                if done(&self.seen, &self.state) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        /// A toplevel, configured but without content yet.
        fn toplevel(&mut self) -> (WlSurface, XdgToplevel) {
            let qh = self.qh();
            let surface = self.bind::<WlCompositor>().create_surface(&qh, ());
            let toplevel = self
                .bind::<XdgWmBase>()
                .get_xdg_surface(&surface, &qh, ())
                .get_toplevel(&qh, ());
            let before = self.seen.configures;
            surface.commit();
            self.wait("the first configure", |s, _| s.configures > before);
            (surface, toplevel)
        }

        /// Gives `surface` its first content, 100 × 80.
        fn show(&mut self, surface: &WlSurface) {
            let qh = self.qh();
            let file = shm_file(100 * 80 * 4);
            let pool = self
                .bind::<WlShm>()
                .create_pool(file.as_fd(), 100 * 80 * 4, &qh, ());
            let buffer = pool.create_buffer(0, 100, 80, 400, Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            self.files.push(file);
        }
    }

    fn shm_file(size: u64) -> File {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("toplevel-drag-test-{}-{n}", std::process::id());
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

    /// Where the window of the client's `surface` is.
    fn location(state: &State, surface: &WlSurface) -> Option<Point<i32, Logical>> {
        let id = surface.id().protocol_id();
        let window = state.space.elements().find(|w| {
            w.toplevel()
                .is_some_and(|t| t.wl_surface().id().protocol_id() == id)
        })?;
        state.space.element_location(window)
    }

    /// A tab torn off window A: the new window B, attached before its first content, shows under
    /// the pointer, follows it, is not what the drag enters, and stays where it is dropped.
    #[test]
    fn a_window_carried_by_a_drag_follows_the_pointer_and_the_drop_goes_beneath_it() {
        let mut h = Harness::start();
        let qh = h.qh();
        let seat: WlSeat = h.bind();
        seat.get_pointer(&qh, ());
        let device = h
            .bind::<WlDataDeviceManager>()
            .get_data_device(&seat, &qh, ());
        let manager: XdgToplevelDragManagerV1 = h.bind();

        let (a, _a_toplevel) = h.toplevel();
        h.show(&a);
        h.wait("window A, centered", |_, s| {
            location(s, &a) == Some((350, 260).into())
        });

        // A press on A's tab, and a drag with a toplevel drag.
        h.state.pointer_motion((360.0, 270.0).into(), 1);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 2);
        h.wait("the press", |s, _| s.pressed.is_some());
        let source = h.bind::<WlDataDeviceManager>().create_data_source(&qh, ());
        source.offer(TAB.into());
        source.set_actions(DndAction::Move);
        let drag = manager.get_xdg_toplevel_drag(&source, &qh, ());
        device.start_drag(Some(&source), &a, None, h.seen.pressed.unwrap());
        h.wait("the drag", |_, s| s.dragging());

        // The tab leaves the window: B is attached, then shows under the pointer.
        let (b, b_toplevel) = h.toplevel();
        drag.attach(&b_toplevel, 10, 10);
        h.show(&b);
        h.wait("window B under the pointer", |_, s| {
            location(s, &b) == Some((350, 260).into())
        });

        // It follows the pointer.
        h.state.pointer_motion((600.0, 450.0).into(), 3);
        h.wait("window B followed", |_, s| {
            location(s, &b) == Some((590, 440).into())
        });

        // Back over A's tab bar, B covering it: the drag enters A, not B.
        h.seen.entered.clear();
        h.state.pointer_motion((380.0, 275.0).into(), 4);
        h.wait("the drag over A", |s, _| !s.entered.is_empty());
        assert_eq!(location(&h.state, &b), Some((370, 265).into()));
        assert!(h.seen.entered.iter().all(|s| *s == a), "entered B");

        // Dropped there, once A took the offer: B stays, unsnapped.
        for _ in 0..5 {
            h.wait("a turn", |_, _| true);
        }
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 5);
        h.wait("the drop on A", |s, st| s.dropped && !st.dragging());
        h.state.pointer_motion((700.0, 100.0).into(), 6);
        h.wait("a motion after the drop", |_, _| true);
        assert_eq!(location(&h.state, &b), Some((370, 265).into()));
        assert_eq!(location(&h.state, &a), Some((350, 260).into()));
    }

    /// Only one toplevel drag per data source.
    #[test]
    fn a_second_toplevel_drag_for_a_source_is_an_error() {
        let mut h = Harness::start();
        let qh = h.qh();
        let manager: XdgToplevelDragManagerV1 = h.bind();
        let source = h.bind::<WlDataDeviceManager>().create_data_source(&qh, ());
        let _first = manager.get_xdg_toplevel_drag(&source, &qh, ());
        let _second = manager.get_xdg_toplevel_drag(&source, &qh, ());
        let _ = h.conn.flush();
        for _ in 0..50 {
            h.event_loop
                .dispatch(Some(Duration::from_millis(5)), &mut h.state)
                .unwrap();
            let _ = h.conn.flush();
            if let Some(guard) = h.queue.prepare_read() {
                let _ = guard.read();
            }
            if h.queue.dispatch_pending(&mut h.seen).is_err() || h.conn.protocol_error().is_some() {
                break;
            }
        }
        let error = h.conn.protocol_error().expect("no protocol error");
        assert_eq!(error.object_interface, "xdg_toplevel_drag_manager_v1");
        assert_eq!(error.code, 0);
    }
}
