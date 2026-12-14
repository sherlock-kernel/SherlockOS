//! Pointer lock and confinement, and relative motion (lot Q-279): a Wayland client locks or
//! confines the pointer to its window and gets the mouse's relative motion, as a game that
//! looks around with the mouse does; the constraint drops when the window loses the pointer or
//! the keyboard to another window, a surface of the shell, Mission Control or the lock screen,
//! and comes back with them; the dock does not come over a locked fullscreen window. Then an
//! X11 program confines the pointer through XWayland.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        fs::{File, OpenOptions},
        os::{fd::AsFd, unix::net::UnixStream},
        path::Path,
        rc::Rc,
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        thread,
        time::{Duration, Instant},
    };

    use compositor::{State, pointer_lock::Constraint, render::Item};
    use smithay::{
        desktop::{Window, layer_map_for_output},
        reexports::{
            calloop::EventLoop, wayland_server::protocol::wl_surface::WlSurface as Server,
        },
        utils::{Logical, Point},
        wayland::seat::WaylandFocus,
    };
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
        protocol::{
            wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_keyboard::WlKeyboard,
            wl_output::WlOutput, wl_pointer, wl_pointer::WlPointer, wl_region::WlRegion,
            wl_registry, wl_seat::WlSeat, wl_shm::Format, wl_shm::WlShm, wl_shm_pool::WlShmPool,
            wl_surface::WlSurface,
        },
    };
    use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1::ExtSessionLockManagerV1, ext_session_lock_v1::ExtSessionLockV1,
    };
    use wayland_protocols::wp::pointer_constraints::zv1::client::{
        zwp_confined_pointer_v1::{self, ZwpConfinedPointerV1},
        zwp_locked_pointer_v1::{self, ZwpLockedPointerV1},
        zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1},
    };
    use wayland_protocols::wp::relative_pointer::zv1::client::{
        zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
        zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
    };
    use wayland_protocols::xdg::shell::client::{
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::{self, XdgToplevel},
        xdg_wm_base::{self, XdgWmBase},
    };
    use wayland_protocols_wlr::layer_shell::v1::client::{
        zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
        zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
    };

    /// What a client saw.
    #[derive(Default)]
    struct Client {
        globals: Vec<(u32, String, u32)>,
        /// Last size configured for a window, and whether a configure came.
        size: (i32, i32),
        configured: bool,
        layer_configured: bool,
        entered: bool,
        /// Absolute motions received.
        motions: usize,
        /// `locked`, `unlocked`, `confined`, `unconfined`, in order.
        constraint: Vec<&'static str>,
        /// Relative motions: delta and unaccelerated delta.
        relative: Vec<(f64, f64, f64, f64)>,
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

    impl Dispatch<XdgToplevel, ()> for Client {
        fn event(
            client: &mut Self,
            _: &XdgToplevel,
            event: xdg_toplevel::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_toplevel::Event::Configure { width, height, .. } = event {
                client.size = (width, height);
            }
        }
    }

    impl Dispatch<ZwlrLayerSurfaceV1, ()> for Client {
        fn event(
            client: &mut Self,
            surface: &ZwlrLayerSurfaceV1,
            event: zwlr_layer_surface_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
                surface.ack_configure(serial);
                client.layer_configured = true;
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
                wl_pointer::Event::Enter { .. } => client.entered = true,
                wl_pointer::Event::Leave { .. } => client.entered = false,
                wl_pointer::Event::Motion { .. } => client.motions += 1,
                _ => {}
            }
        }
    }

    impl Dispatch<ZwpLockedPointerV1, ()> for Client {
        fn event(
            client: &mut Self,
            _: &ZwpLockedPointerV1,
            event: zwp_locked_pointer_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            client.constraint.push(match event {
                zwp_locked_pointer_v1::Event::Locked => "locked",
                _ => "unlocked",
            });
        }
    }

    impl Dispatch<ZwpConfinedPointerV1, ()> for Client {
        fn event(
            client: &mut Self,
            _: &ZwpConfinedPointerV1,
            event: zwp_confined_pointer_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            client.constraint.push(match event {
                zwp_confined_pointer_v1::Event::Confined => "confined",
                _ => "unconfined",
            });
        }
    }

    impl Dispatch<ZwpRelativePointerV1, ()> for Client {
        fn event(
            client: &mut Self,
            _: &ZwpRelativePointerV1,
            event: zwp_relative_pointer_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let zwp_relative_pointer_v1::Event::RelativeMotion {
                dx,
                dy,
                dx_unaccel,
                dy_unaccel,
                ..
            } = event
            {
                client.relative.push((dx, dy, dx_unaccel, dy_unaccel));
            }
        }
    }

    delegate_noop!(Client: WlCompositor);
    delegate_noop!(Client: ignore WlSurface);
    delegate_noop!(Client: ignore WlSeat);
    delegate_noop!(Client: ignore WlKeyboard);
    delegate_noop!(Client: ignore WlOutput);
    delegate_noop!(Client: ignore WlShm);
    delegate_noop!(Client: WlShmPool);
    delegate_noop!(Client: WlRegion);
    delegate_noop!(Client: ignore WlBuffer);
    delegate_noop!(Client: ZwlrLayerShellV1);
    delegate_noop!(Client: ZwpPointerConstraintsV1);
    delegate_noop!(Client: ZwpRelativePointerManagerV1);
    delegate_noop!(Client: ExtSessionLockManagerV1);
    delegate_noop!(Client: ignore ExtSessionLockV1);

    /// One connection to the compositor.
    struct Side {
        conn: Connection,
        queue: EventQueue<Client>,
        client: Client,
        registry: wl_registry::WlRegistry,
        /// Buffer files, alive as long as their buffers.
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

        fn qh(&self) -> QueueHandle<Client> {
            self.queue.handle()
        }

        fn sees(&self, interface: &str) -> bool {
            self.client.globals.iter().any(|g| g.1 == interface)
        }

        fn bind<I: Proxy + 'static>(&self) -> I
        where
            Client: Dispatch<I, ()>,
        {
            let name = I::interface().name;
            let (id, _, version) = self.client.globals.iter().find(|g| g.1 == name).unwrap();
            let version = (*version).min(I::interface().version);
            self.registry.bind(*id, version, &self.queue.handle(), ())
        }

        fn read(&mut self) {
            let _ = self.conn.flush();
            if let Some(guard) = self.queue.prepare_read() {
                // Nothing to read is not an error: try again on the next turn.
                let _ = guard.read();
            }
            let _ = self.queue.dispatch_pending(&mut self.client);
        }

        /// A buffer of `w` × `h` attached and committed on `surface`.
        fn draw(&mut self, surface: &WlSurface, w: i32, h: i32) {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "compositor-pointer-lock-test-{}-{n}",
                std::process::id()
            ));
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
            let pool = shm.create_pool(file.as_fd(), w * h * 4, &self.qh(), ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &self.qh(), ());
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            self.files.push(file);
        }
    }

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        /// The game, an ordinary client, with its pointer.
        app: Side,
        pointer: Option<WlPointer>,
        constraints: Option<ZwpPointerConstraintsV1>,
        /// A client of the shell socket: the dock, a panel.
        shell: Side,
        time: u32,
    }

    impl Harness {
        /// One screen of 800 × 600, the game's client with its pointer and relative pointer,
        /// and a shell client.
        fn start() -> Self {
            let event_loop = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((800, 600).into(), 1.0);
            let (server, stream) = UnixStream::pair().unwrap();
            state.insert_client(server);
            let app = Side::new(stream);
            let (server, stream) = UnixStream::pair().unwrap();
            state.insert_shell_client(server);
            let shell = Side::new(stream);
            let mut h = Self {
                event_loop,
                state,
                pointer: None,
                constraints: None,
                app,
                shell,
                time: 0,
            };
            h.run_until("the globals", |h| {
                h.app.sees("zwp_pointer_constraints_v1")
                    && h.app.sees("zwp_relative_pointer_manager_v1")
                    && h.shell.sees("zwlr_layer_shell_v1")
            });
            let qh = h.app.qh();
            let seat: WlSeat = h.app.bind();
            let pointer = seat.get_pointer(&qh, ());
            let _keyboard = seat.get_keyboard(&qh, ());
            let relative: ZwpRelativePointerManagerV1 = h.app.bind();
            relative.get_relative_pointer(&pointer, &qh, ());
            h.pointer = Some(pointer);
            h.constraints = Some(h.app.bind());
            h
        }

        /// The game locks the pointer to `surface`.
        fn lock(&self, surface: &WlSurface, lifetime: Lifetime) -> ZwpLockedPointerV1 {
            let (constraints, pointer) = (self.constraints.as_ref(), self.pointer.as_ref());
            constraints.unwrap().lock_pointer(
                surface,
                pointer.unwrap(),
                None,
                lifetime,
                &self.app.qh(),
                (),
            )
        }

        /// The game confines the pointer to `region` of `surface`.
        fn confine(&self, surface: &WlSurface, region: &WlRegion) -> ZwpConfinedPointerV1 {
            let (constraints, pointer) = (self.constraints.as_ref(), self.pointer.as_ref());
            constraints.unwrap().confine_pointer(
                surface,
                pointer.unwrap(),
                Some(region),
                Lifetime::Persistent,
                &self.app.qh(),
                (),
            )
        }

        fn turn(&mut self) {
            let _ = self.app.conn.flush();
            let _ = self.shell.conn.flush();
            self.event_loop
                .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                .unwrap();
            self.state.refresh();
            self.app.read();
            self.shell.read();
        }

        fn turns(&mut self) {
            for _ in 0..5 {
                self.turn();
            }
        }

        fn run_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
            for _ in 0..400 {
                self.turn();
                if done(self) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        fn tick(&mut self) -> u32 {
            self.time += 10;
            self.time
        }

        /// The mouse moves by (`dx`, `dy`), unaccelerated twice that.
        fn mouse(&mut self, dx: f64, dy: f64) {
            let time = self.tick();
            self.state.pointer_relative_motion(
                (dx, dy).into(),
                (dx * 2.0, dy * 2.0).into(),
                u64::from(time) * 1000,
                time,
            );
            self.turns();
        }

        fn location(&self) -> Point<f64, Logical> {
            self.state.seat.get_pointer().unwrap().current_location()
        }

        fn pointer_focus(&self) -> Option<Server> {
            self.state.seat.get_pointer().unwrap().current_focus()
        }

        /// A window of the game's client, drawn at `w` × `h`, or fullscreen at the size the
        /// compositor gives; it has the keyboard.
        fn window(&mut self, w: i32, h: i32, fullscreen: bool) -> (WlSurface, Window) {
            let qh = self.app.qh();
            let compositor: WlCompositor = self.app.bind();
            let wm_base: XdgWmBase = self.app.bind();
            let surface = compositor.create_surface(&qh, ());
            let toplevel = wm_base
                .get_xdg_surface(&surface, &qh, ())
                .get_toplevel(&qh, ());
            if fullscreen {
                toplevel.set_fullscreen(None);
            }
            self.app.client.configured = false;
            let before: Vec<Window> = self.state.space.elements().cloned().collect();
            surface.commit();
            self.run_until("the first configure", |h| h.app.client.configured);
            let (w, h) = match fullscreen {
                true => self.app.client.size,
                false => (w, h),
            };
            self.app.draw(&surface, w, h);
            self.run_until("the window shown", |h| {
                h.state
                    .focused_window()
                    .is_some_and(|w| !before.contains(&w))
            });
            let window = self.state.focused_window().unwrap();
            (surface, window)
        }

        /// The origin of `window`'s surface in the space.
        fn origin(&self, window: &Window) -> Point<f64, Logical> {
            (self.state.space.element_location(window).unwrap() - window.geometry().loc).to_f64()
        }

        /// The constraint's events since the last call, a repeated one once: smithay sends
        /// `unlocked` again when the pointer leaves a surface whose lock the compositor already
        /// deactivated (Mission Control, the lock screen take the pointer after the keyboard).
        fn events(&mut self) -> Vec<&'static str> {
            let mut events = std::mem::take(&mut self.app.client.constraint);
            events.dedup();
            events
        }
    }

    fn server_surface(window: &Window) -> Server {
        window.wl_surface().unwrap().into_owned()
    }

    /// A window under the pointer locks it: the pointer stays, the client gets the mouse's
    /// relative motion, accelerated and not, and no absolute motion. Released, the pointer
    /// moves again.
    #[test]
    fn a_locked_pointer_stays_and_the_client_gets_relative_motion() {
        let mut h = Harness::start();
        let (surface, window) = h.window(200, 150, false);
        let time = h.tick();
        h.state.pointer_motion((400.0, 300.0).into(), time);
        h.run_until("the pointer on the window", |h| h.app.client.entered);
        assert_eq!(h.state.pointer_constraint(), None);

        let locked = h.lock(&surface, Lifetime::Persistent);
        h.run_until("locked", |h| !h.app.client.constraint.is_empty());
        assert_eq!(h.events(), ["locked"]);
        assert_eq!(h.state.pointer_constraint(), Some(Constraint::Locked));
        assert!(h.state.pointer_locked());

        let motions = h.app.client.motions;
        h.mouse(10.0, 5.0);
        h.mouse(-3.0, 40.0);
        assert_eq!(
            h.app.client.relative,
            [(10.0, 5.0, 20.0, 10.0), (-3.0, 40.0, -6.0, 80.0)]
        );
        assert_eq!(h.app.client.motions, motions, "no absolute motion");
        assert_eq!(h.location(), (400.0, 300.0).into());
        assert_eq!(h.pointer_focus(), Some(server_surface(&window)));

        // Released: the pointer moves, and the relative motion goes on.
        locked.destroy();
        h.turns();
        assert_eq!(h.state.pointer_constraint(), None);
        h.mouse(10.0, 5.0);
        assert_eq!(h.location(), (410.0, 305.0).into());
        assert!(h.app.client.motions > motions);
        assert_eq!(h.app.client.relative.len(), 3);
    }

    /// A confinement starts once the pointer is inside its region, and keeps the pointer there,
    /// clamped to the nearest point inside; the relative motion goes on.
    #[test]
    fn a_confined_pointer_is_clamped_to_its_region() {
        let mut h = Harness::start();
        let (surface, window) = h.window(200, 150, false);
        let origin = h.origin(&window);
        let time = h.tick();
        // Outside the region, in the window.
        h.state
            .pointer_motion(origin + Point::from((150.0, 100.0)), time);
        h.run_until("the pointer on the window", |h| h.app.client.entered);
        let qh = h.app.qh();
        let compositor: WlCompositor = h.app.bind();
        let region = compositor.create_region(&qh, ());
        region.add(10, 10, 50, 40);
        let _confined = h.confine(&surface, &region);
        h.turns();
        assert_eq!(h.state.pointer_constraint(), None, "outside its region");
        assert!(h.events().is_empty());

        let time = h.tick();
        h.state
            .pointer_motion(origin + Point::from((20.0, 20.0)), time);
        h.run_until("confined", |h| !h.app.client.constraint.is_empty());
        assert_eq!(h.events(), ["confined"]);
        assert_eq!(h.state.pointer_constraint(), Some(Constraint::Confined));

        h.mouse(1000.0, 1000.0);
        assert_eq!(h.location(), origin + Point::from((59.0, 49.0)));
        h.mouse(-1000.0, 0.0);
        assert_eq!(h.location(), origin + Point::from((10.0, 49.0)));
        h.mouse(5.0, -4.0);
        assert_eq!(h.location(), origin + Point::from((15.0, 45.0)));
        assert_eq!(h.app.client.relative.len(), 3);
        assert_eq!(h.pointer_focus(), Some(server_surface(&window)));
    }

    /// A lock holds only while its window has the pointer and the keyboard, nothing of the
    /// shell over it: another window, Mission Control, a panel of the shell with the keyboard
    /// and the lock screen each drop it; it comes back with them (persistent lifetime).
    #[test]
    fn a_lock_drops_with_the_focus_and_comes_back() {
        let mut h = Harness::start();
        let (surface, game) = h.window(300, 200, false);
        let time = h.tick();
        h.state.pointer_motion((400.0, 300.0).into(), time);
        h.run_until("the pointer on the window", |h| h.app.client.entered);
        let _locked = h.lock(&surface, Lifetime::Persistent);
        h.run_until("locked", |h| !h.app.client.constraint.is_empty());
        assert_eq!(h.events(), ["locked"]);
        let locked = |h: &Harness| h.state.pointer_constraint() == Some(Constraint::Locked);

        // Another window opens over it and takes the keyboard.
        let (_other, _) = h.window(300, 200, false);
        h.run_until("unlocked by another window", |h| !locked(h));
        assert_eq!(h.events(), ["unlocked"]);
        // The game is given the keyboard back: it rises under the pointer.
        h.state.focus(Some(game.clone()));
        h.run_until("locked again", locked);
        assert_eq!(h.events(), ["locked"]);
        let motions = h.app.client.motions;

        // Mission Control.
        h.state.open_overview();
        h.run_until("unlocked by Mission Control", |h| !locked(h));
        assert_eq!(h.events(), ["unlocked"]);
        h.state.close_overview();
        h.run_until("locked after Mission Control", locked);
        assert_eq!(h.events(), ["locked"]);

        // A panel of the shell with the keyboard (Quick Access, the launcher).
        let qh_shell = h.shell.qh();
        let compositor: WlCompositor = h.shell.bind();
        let layer_shell: ZwlrLayerShellV1 = h.shell.bind();
        let panel_surface = compositor.create_surface(&qh_shell, ());
        let panel = layer_shell.get_layer_surface(
            &panel_surface,
            None,
            Layer::Top,
            "panel".into(),
            &qh_shell,
            (),
        );
        panel.set_anchor(Anchor::Top | Anchor::Right);
        panel.set_size(200, 100);
        panel.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        panel_surface.commit();
        h.run_until("the panel configured", |h| h.shell.client.layer_configured);
        h.shell.draw(&panel_surface, 200, 100);
        h.run_until("unlocked by a panel", |h| !locked(h));
        assert_eq!(h.events(), ["unlocked"]);
        // Locked out, the mouse moves the pointer.
        h.mouse(1.0, 0.0);
        assert_eq!(h.location(), (401.0, 300.0).into());
        assert!(h.app.client.motions > motions);
        panel.destroy();
        panel_surface.destroy();
        h.run_until("locked after the panel", locked);
        assert_eq!(h.events(), ["locked"]);

        // The lock screen.
        let (server, stream) = UnixStream::pair().unwrap();
        h.state.insert_lock_program(server);
        let mut locker = Side::new(stream);
        for _ in 0..400 {
            h.turn();
            locker.read();
            if locker.sees("ext_session_lock_manager_v1") {
                break;
            }
        }
        let _wm_base: XdgWmBase = locker.bind();
        let manager: ExtSessionLockManagerV1 = locker.bind();
        let session = manager.lock(&locker.qh(), ());
        for _ in 0..400 {
            h.turn();
            locker.read();
            if h.state.is_locked() && !locked(&h) {
                break;
            }
        }
        assert!(h.state.is_locked());
        assert_eq!(h.events(), ["unlocked"]);
        // Only a locked frame shown confirms the lock, which may then be undone (lot D-24e).
        for _ in 0..400 {
            h.turn();
            locker.read();
            if h.state.curtain_lowering(h.state.now()).is_none() {
                break;
            }
        }
        let output = h.state.outputs()[0].clone();
        h.state.lock_frame_shown(&output);
        assert!(h.state.lock_confirmed());
        session.unlock_and_destroy();
        for _ in 0..400 {
            h.turn();
            locker.read();
            if !h.state.is_locked() && locked(&h) {
                break;
            }
        }
        assert!(locked(&h), "locked after the lock screen");
        assert_eq!(h.events(), ["locked"]);
    }

    /// A oneshot lock ends with the focus: it does not come back.
    #[test]
    fn a_oneshot_lock_does_not_come_back() {
        let mut h = Harness::start();
        let (surface, _) = h.window(300, 200, false);
        let time = h.tick();
        h.state.pointer_motion((400.0, 300.0).into(), time);
        h.run_until("the pointer on the window", |h| h.app.client.entered);
        let _locked = h.lock(&surface, Lifetime::Oneshot);
        h.run_until("locked", |h| !h.app.client.constraint.is_empty());
        h.state.open_overview();
        h.run_until("unlocked", |h| h.app.client.constraint.len() == 2);
        h.state.close_overview();
        for _ in 0..40 {
            h.turn();
        }
        assert_eq!(h.events(), ["locked", "unlocked"]);
        assert_eq!(h.state.pointer_constraint(), None);
    }

    /// Where `surface` is drawn among the items of the screen, front first.
    fn drawn(state: &State, surface: &Server) -> Option<usize> {
        let output = state.space.outputs().next().unwrap().clone();
        let view = state.views()[0].1;
        let (items, _) =
            compositor::render::items(state, (&output, &view), None, false, state.now());
        items.iter().position(|item| match item {
            Item::Surface { surface: s, .. } | Item::Window { surface: s, .. } => s == surface,
            _ => false,
        })
    }

    /// A fullscreen game locks the pointer, and its cursor position hint puts it against the
    /// bottom edge, where the hidden dock waits: the dock does not come over the game, and the
    /// band of the dock does not take the pointer. Released, the pointer is where the client
    /// drew it.
    #[test]
    fn the_dock_stays_hidden_under_a_locked_fullscreen_game() {
        let mut h = Harness::start();
        let qh_shell = h.shell.qh();
        let compositor: WlCompositor = h.shell.bind();
        let layer_shell: ZwlrLayerShellV1 = h.shell.bind();
        let dock_surface = compositor.create_surface(&qh_shell, ());
        let dock = layer_shell.get_layer_surface(
            &dock_surface,
            None,
            Layer::Top,
            "dock".into(),
            &qh_shell,
            (),
        );
        dock.set_anchor(Anchor::Bottom | Anchor::Left | Anchor::Right);
        dock.set_size(0, 76);
        dock.set_exclusive_zone(-1);
        dock.set_margin(0, 0, 2 - 76, 0);
        dock_surface.commit();
        h.run_until("the dock configured", |h| h.shell.client.layer_configured);
        h.shell.draw(&dock_surface, 800, 76);
        h.turns();

        let (surface, game) = h.window(0, 0, true);
        h.run_until("the game fullscreen", |h| {
            h.state.space.element_geometry(&game).map(|g| g.size) == Some((800, 600).into())
        });
        let output = h.state.space.outputs().next().unwrap().clone();
        assert!(h.state.fullscreen_on(&output).is_some());
        let dock_server = layer_map_for_output(&output)
            .layers()
            .next()
            .unwrap()
            .wl_surface()
            .clone();
        let game_server = server_surface(&game);
        let time = h.tick();
        h.state.pointer_motion((400.0, 300.0).into(), time);
        h.run_until("the pointer on the game", |h| h.app.client.entered);

        let locked = h.lock(&surface, Lifetime::Persistent);
        h.run_until("locked", |h| !h.app.client.constraint.is_empty());
        locked.set_cursor_position_hint(400.0, 599.0);
        surface.commit();
        h.run_until("the hint", |h| h.location() == (400.0, 599.0).into());

        // Downwards, for longer than the rest that brings the dock out.
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(400) {
            h.mouse(0.0, 30.0);
        }
        assert_eq!(h.location(), (400.0, 599.0).into());
        assert_eq!(h.pointer_focus(), Some(game_server.clone()));
        assert!(h.state.pointer_locked());
        let (game_at, dock_at) = (drawn(&h.state, &game_server), drawn(&h.state, &dock_server));
        assert!(
            dock_at.is_none_or(|dock| game_at.is_some_and(|game| game < dock)),
            "the dock came over the game: {game_at:?} {dock_at:?}"
        );

        // Released: the pointer is where the client drew its cursor.
        locked.destroy();
        h.turns();
        assert_eq!(h.state.pointer_constraint(), None);
        assert_eq!(h.location(), (400.0, 599.0).into());
    }

    // XWayland.

    use x11rb::{
        CURRENT_TIME, NONE,
        connection::Connection as _,
        protocol::xproto::{
            ConnectionExt as _, CreateWindowAux, EventMask, GrabMode, GrabStatus, WindowClass,
        },
        rust_connection::RustConnection,
    };

    /// An X11 program: a 200 × 100 window, then, when asked, a grab of the pointer confined to
    /// it, as a game or a remote desktop viewer does. It sends back the grab's status.
    fn x11_client(display: u32, grab: mpsc::Receiver<()>, status: mpsc::Sender<bool>) {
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
            200,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &aux,
        )
        .unwrap();
        conn.map_window(window).unwrap();
        conn.flush().unwrap();
        while grab.recv().is_ok() {
            let reply = conn
                .grab_pointer(
                    false,
                    window,
                    EventMask::POINTER_MOTION,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                    window,
                    NONE,
                    CURRENT_TIME,
                )
                .unwrap()
                .reply()
                .unwrap();
            status.send(reply.status == GrabStatus::SUCCESS).unwrap();
        }
    }

    /// XWayland sees the globals and asks for them itself: an X11 program that confines the
    /// pointer to its window gets it confined there on the Wayland side, the pointer kept in
    /// the window.
    #[test]
    fn an_x11_program_confines_the_pointer_through_xwayland() {
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((800, 600).into(), 1.0);
        let socket = std::env::temp_dir().join(format!(
            "compositor-xwayland-pointer-lock-{}",
            std::process::id()
        ));
        state.listen_at(socket, &event_loop).unwrap();
        let started = Rc::new(Cell::new(None));
        let done = started.clone();
        state.set_first_x_display(compositor::TEST_X_DISPLAY);
        state
            .start_xwayland(&event_loop, move |_, display| done.set(Some(display)))
            .unwrap();
        let mut event_loop = event_loop;
        let mut run_until =
            |state: &mut State, budget: u64, what: &str, done: &dyn Fn(&State) -> bool| {
                let deadline = Instant::now() + Duration::from_secs(budget);
                while Instant::now() < deadline {
                    event_loop
                        .dispatch(Some(Duration::from_millis(5)), state)
                        .unwrap();
                    state.refresh();
                    if done(state) {
                        return;
                    }
                }
                panic!("timed out waiting for: {what}");
            };
        // XWayland starts a whole X server: as the XWayland tests, a long budget.
        run_until(&mut state, 120, "XWayland startup", &|_| {
            started.get().is_some()
        });
        let display = started.get().flatten().expect("XWayland did not start");
        let (grab, grabs) = mpsc::channel();
        let (status_sender, status) = mpsc::channel();
        let client = thread::spawn(move || x11_client(display, grabs, status_sender));
        let x11 = |s: &State| {
            s.space
                .elements()
                .find(|w| w.x11_surface().is_some())
                .cloned()
        };
        run_until(&mut state, 10, "the X11 window with the keyboard", &|s| {
            x11(s).is_some_and(|w| s.focused_window() == Some(w))
        });
        let window = x11(&state).unwrap();
        let rect = state.space.element_geometry(&window).unwrap().to_f64();
        let center = rect.loc + Point::from((rect.size.w / 2.0, rect.size.h / 2.0));
        state.pointer_motion(center, 1);
        let surface = window.wl_surface().unwrap().into_owned();
        run_until(&mut state, 10, "the pointer on the X11 window", &|s| {
            s.seat.get_pointer().unwrap().current_focus().as_ref() == Some(&surface)
        });

        grab.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let granted = loop {
            run_until(&mut state, 1, "a turn", &|_| true);
            if let Ok(granted) = status.try_recv() {
                break granted;
            }
            assert!(Instant::now() < deadline, "no answer to the grab");
        };
        assert!(granted, "the X server refused the grab");
        run_until(&mut state, 10, "the pointer confined", &|s| {
            s.pointer_constraint() == Some(Constraint::Confined)
        });
        // The mouse pushes far past the window: the pointer stays in it.
        for i in 0..5 {
            state.pointer_relative_motion((500.0, 400.0).into(), (500.0, 400.0).into(), 0, 2 + i);
            run_until(&mut state, 1, "a turn", &|_| true);
        }
        let at = state.seat.get_pointer().unwrap().current_location();
        assert!(rect.contains(at), "{at:?} out of {rect:?}");
        assert_eq!(state.pointer_constraint(), Some(Constraint::Confined));

        drop(grab);
        client.join().unwrap();
        state.shutdown();
        run_until(&mut state, 10, "XWayland stopped", &|_| {
            !Path::new(&format!("/tmp/.X11-unix/X{display}")).exists()
        });
    }
}
