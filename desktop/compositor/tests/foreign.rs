//! xdg-foreign (lot D-75): a program exports its window, another imports the handle and makes
//! its own window a dialog of it, as Zen and the portal's file picker do. The dialog shows over
//! its parent, centered on it, on the parent's workspace, not in the middle of the screen.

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
    use smithay::{desktop::Window, reexports::calloop, utils::Rectangle};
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
    use wayland_protocols::xdg::{
        foreign::zv2::client::{
            zxdg_exported_v2::{self, ZxdgExportedV2},
            zxdg_exporter_v2::ZxdgExporterV2,
            zxdg_imported_v2::ZxdgImportedV2,
            zxdg_importer_v2::ZxdgImporterV2,
        },
        shell::client::{
            xdg_surface::{self, XdgSurface},
            xdg_toplevel::XdgToplevel,
            xdg_wm_base::{self, XdgWmBase},
        },
    };

    #[derive(Default)]
    struct Seen {
        globals: Vec<(u32, String, u32)>,
        /// Configures received, by xdg_surface.
        configured: Vec<u32>,
        handle: Option<String>,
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
                seen.configured.push(surface.id().protocol_id());
            }
        }
    }

    impl Dispatch<ZxdgExportedV2, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &ZxdgExportedV2,
            event: zxdg_exported_v2::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let zxdg_exported_v2::Event::Handle { handle } = event {
                seen.handle = Some(handle);
            }
        }
    }

    delegate_noop!(Seen: ignore XdgToplevel);
    delegate_noop!(Seen: WlCompositor);
    delegate_noop!(Seen: ignore WlSurface);
    delegate_noop!(Seen: ignore WlShm);
    delegate_noop!(Seen: WlShmPool);
    delegate_noop!(Seen: ignore WlBuffer);
    delegate_noop!(Seen: ZxdgExporterV2);
    delegate_noop!(Seen: ZxdgImporterV2);
    delegate_noop!(Seen: ignore ZxdgImportedV2);

    struct Harness {
        event_loop: calloop::EventLoop<'static, State>,
        state: State,
        /// The application and the picker: two programs, two connections.
        clients: Vec<(Connection, EventQueue<Seen>, wl_registry::WlRegistry, Seen)>,
        _files: Vec<File>,
    }

    impl Harness {
        fn start() -> Self {
            let event_loop = calloop::EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((1920, 1080).into(), 1.0);
            let mut h = Self {
                event_loop,
                state,
                clients: Vec::new(),
                _files: Vec::new(),
            };
            for _ in 0..2 {
                let (server_side, client_side) = UnixStream::pair().unwrap();
                h.state.insert_client(server_side);
                let conn = Connection::from_socket(client_side).unwrap();
                let queue = conn.new_event_queue();
                let registry = conn.display().get_registry(&queue.handle(), ());
                h.clients.push((conn, queue, registry, Seen::default()));
            }
            h.turn_until("the globals", |h| {
                h.clients.iter().all(|c| !c.3.globals.is_empty())
            });
            h
        }

        fn bind<I: Proxy + 'static>(&self, client: usize) -> I
        where
            Seen: Dispatch<I, ()>,
        {
            let (_, queue, registry, seen) = &self.clients[client];
            let name = I::interface().name;
            let (id, _, version) = seen
                .globals
                .iter()
                .find(|g| g.1 == name)
                .unwrap_or_else(|| panic!("{name} is offered"));
            registry.bind(
                *id,
                (*version).min(I::interface().version),
                &queue.handle(),
                (),
            )
        }

        fn turn(&mut self) {
            for (conn, ..) in &self.clients {
                let _ = conn.flush();
            }
            self.event_loop
                .dispatch(Some(Duration::from_millis(2)), &mut self.state)
                .unwrap();
            self.state.refresh();
            for (conn, queue, _, seen) in &mut self.clients {
                let _ = conn.flush();
                if let Some(guard) = queue.prepare_read() {
                    let _ = guard.read();
                }
                let _ = queue.dispatch_pending(seen);
            }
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

        /// A toplevel of `client`, not shown yet: its surface.
        fn toplevel(&mut self, client: usize) -> (WlSurface, XdgSurface) {
            let qh = self.clients[client].1.handle();
            let surface = self.bind::<WlCompositor>(client).create_surface(&qh, ());
            let xdg = self
                .bind::<XdgWmBase>(client)
                .get_xdg_surface(&surface, &qh, ());
            let _toplevel = xdg.get_toplevel(&qh, ());
            (surface, xdg)
        }

        /// Shows `surface` with a buffer of `w` × `h`, once configured: its window, once it
        /// has the keyboard.
        fn show(
            &mut self,
            client: usize,
            surface: &WlSurface,
            xdg: &XdgSurface,
            w: i32,
            h: i32,
        ) -> Window {
            let before: Vec<Window> = self.state.space.elements().cloned().collect();
            surface.commit();
            let id = xdg.id().protocol_id();
            self.turn_until("the first configure", |h| {
                h.clients[client].3.configured.contains(&id)
            });
            let qh = self.clients[client].1.handle();
            let file = shm_file((w * h * 4) as u64);
            let pool = self
                .bind::<WlShm>(client)
                .create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.damage_buffer(0, 0, w, h);
            surface.commit();
            self._files.push(file);
            self.turn_until("the window shown", |h| {
                h.state
                    .focused_window()
                    .is_some_and(|f| !before.contains(&f))
            });
            for _ in 0..10 {
                self.turn();
            }
            self.state.focused_window().unwrap()
        }
    }

    fn shm_file(size: u64) -> File {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("foreign-{}-{n}", std::process::id());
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

    #[test]
    fn a_dialog_of_another_programs_window_opens_centered_over_it() {
        let mut h = Harness::start();
        // The application's window, moved to the left of the screen.
        let (parent, parent_xdg) = h.toplevel(0);
        let window = h.show(0, &parent, &parent_xdg, 700, 500);
        h.state.space.map_element(window.clone(), (40, 300), true);
        let parent_rect = h.state.space.element_geometry(&window).unwrap();
        // It hands a handle of its window, as Zen does to the portal.
        let qh = h.clients[0].1.handle();
        let _exported = h
            .bind::<ZxdgExporterV2>(0)
            .export_toplevel(&parent, &qh, ());
        h.turn_until("the handle", |h| h.clients[0].3.handle.is_some());
        let handle = h.clients[0].3.handle.clone().unwrap();

        // The picker, another program, imports it before its window shows.
        let (dialog, dialog_xdg) = h.toplevel(1);
        let qh = h.clients[1].1.handle();
        let imported = h.bind::<ZxdgImporterV2>(1).import_toplevel(handle, &qh, ());
        imported.set_parent_of(&dialog);
        let dialog_window = h.show(1, &dialog, &dialog_xdg, 400, 300);
        let dialog_rect = h.state.space.element_geometry(&dialog_window).unwrap();
        let center = |r: Rectangle<i32, smithay::utils::Logical>| {
            (r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2)
        };
        let (px, py) = center(parent_rect);
        let (dx, dy) = center(dialog_rect);
        // Over its parent, not in the middle of the screen (960 across); the title bars the
        // compositor may draw shift it by a few pixels at most.
        assert!(
            (dx - px).abs() <= 2,
            "dialog {dialog_rect:?} over {parent_rect:?}"
        );
        assert!(
            (dy - py).abs() <= 40,
            "dialog {dialog_rect:?} over {parent_rect:?}"
        );
        assert_eq!(
            h.state.workspace_of(&dialog_window),
            h.state.workspace_of(&window)
        );
    }
}
