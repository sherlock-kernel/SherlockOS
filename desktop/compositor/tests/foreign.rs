//! xdg-foreign (lot D-75): a program exports its window, another imports the handle and makes
//! its own window a dialog of it, as Zen and the portal's file picker do. The dialog shows over
//! its parent, centered on it, on the parent's workspace, not in the middle of the screen.
//!
//! Lot Q-316: the dialog belongs to its parent's application. The shell sees it as a window of
//! that application (one dock icon holding both windows, no Evidence icon), it stays above its
//! parent, takes the keyboard in its place when modal, minimizes, comes back and closes with
//! it. Without a parent, the portal's claim gives it to the application that asked.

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
    use shell_protocol::client::{
        sherlock_dialog_owner_v1::SherlockDialogOwnerV1,
        sherlock_shell_manager_v1::{self, SherlockShellManagerV1},
        sherlock_shell_toplevel_v1::{self, SherlockShellToplevelV1},
    };
    use smithay::{desktop::Window, reexports::calloop, utils::Rectangle};
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop, event_created_child,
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
            xdg_toplevel::{self, XdgToplevel},
            xdg_wm_base::{self, XdgWmBase},
        },
    };

    #[derive(Default)]
    struct Seen {
        globals: Vec<(u32, String, u32)>,
        /// Configures received, by xdg_surface.
        configured: Vec<u32>,
        handle: Option<String>,
        /// The windows the shell was told of: their app_id and title, by object.
        shell_windows: Vec<(SherlockShellToplevelV1, String, String)>,
        /// The xdg_toplevels asked to close.
        closed: Vec<u32>,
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

    impl Dispatch<XdgToplevel, ()> for Seen {
        fn event(
            seen: &mut Self,
            toplevel: &XdgToplevel,
            event: xdg_toplevel::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_toplevel::Event::Close = event {
                seen.closed.push(toplevel.id().protocol_id());
            }
        }
    }

    impl Dispatch<SherlockShellManagerV1, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &SherlockShellManagerV1,
            event: sherlock_shell_manager_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let sherlock_shell_manager_v1::Event::Toplevel { toplevel } = event {
                seen.shell_windows
                    .push((toplevel, String::new(), String::new()));
            }
        }

        event_created_child!(Seen, SherlockShellManagerV1, [
            sherlock_shell_manager_v1::EVT_TOPLEVEL_OPCODE => (SherlockShellToplevelV1, ()),
        ]);
    }

    impl Dispatch<SherlockShellToplevelV1, ()> for Seen {
        fn event(
            seen: &mut Self,
            proxy: &SherlockShellToplevelV1,
            event: sherlock_shell_toplevel_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            use sherlock_shell_toplevel_v1::Event;
            match event {
                Event::AppId { app_id } => {
                    if let Some(w) = seen.shell_windows.iter_mut().find(|w| w.0 == *proxy) {
                        w.1 = app_id;
                    }
                }
                Event::Title { title } => {
                    if let Some(w) = seen.shell_windows.iter_mut().find(|w| w.0 == *proxy) {
                        w.2 = title;
                    }
                }
                Event::Closed => seen.shell_windows.retain(|w| w.0 != *proxy),
                _ => {}
            }
        }
    }

    delegate_noop!(Seen: SherlockDialogOwnerV1);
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
        /// The application and the picker: two programs, two connections; the shell (the
        /// dock, and the portal's claim) on a third, through the shell socket.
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
            for i in 0..3 {
                let (server_side, client_side) = UnixStream::pair().unwrap();
                match i {
                    2 => h.state.insert_shell_client(server_side),
                    _ => h.state.insert_client(server_side),
                }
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
            let (surface, xdg, _) = self.named(client, "", "");
            (surface, xdg)
        }

        /// A toplevel of `client` with an app_id and a title, not shown yet.
        fn named(
            &mut self,
            client: usize,
            app_id: &str,
            title: &str,
        ) -> (WlSurface, XdgSurface, XdgToplevel) {
            let qh = self.clients[client].1.handle();
            let surface = self.bind::<WlCompositor>(client).create_surface(&qh, ());
            let xdg = self
                .bind::<XdgWmBase>(client)
                .get_xdg_surface(&surface, &qh, ());
            let toplevel = xdg.get_toplevel(&qh, ());
            if !app_id.is_empty() {
                toplevel.set_app_id(app_id.to_owned());
                toplevel.set_title(title.to_owned());
            }
            (surface, xdg, toplevel)
        }

        /// The windows the shell sees, by title: their app_id.
        fn shell_sees(&self) -> Vec<(String, String)> {
            let mut seen: Vec<(String, String)> = self.clients[2]
                .3
                .shell_windows
                .iter()
                .map(|w| (w.2.clone(), w.1.clone()))
                .collect();
            seen.sort();
            seen
        }

        /// Whether `above` is drawn above `below`.
        fn above(&self, above: &Window, below: &Window) -> bool {
            let order: Vec<&Window> = self.state.space.elements().collect();
            let at = |w: &Window| order.iter().position(|o| *o == w);
            at(above) > at(below)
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

    /// The application's window, exported: the window, its toplevel and its handle.
    fn application(h: &mut Harness, app_id: &str, title: &str) -> (Window, XdgToplevel, String) {
        let (surface, xdg, toplevel) = h.named(0, app_id, title);
        let window = h.show(0, &surface, &xdg, 700, 500);
        h.state.space.map_element(window.clone(), (40, 300), true);
        let qh = h.clients[0].1.handle();
        h.clients[0].3.handle = None;
        let _exported = h
            .bind::<ZxdgExporterV2>(0)
            .export_toplevel(&surface, &qh, ());
        h.turn_until("the handle", |h| h.clients[0].3.handle.is_some());
        let handle = h.clients[0].3.handle.clone().unwrap();
        (window, toplevel, handle)
    }

    /// The portal's claim of the picker's process, as `portal::owner::claim` makes it.
    fn claim(h: &mut Harness, parent: &str, caller: u32, app_id: &str, modal: bool) {
        let owner = h.bind::<SherlockDialogOwnerV1>(2);
        owner.claim(
            std::process::id(),
            parent.to_owned(),
            caller,
            app_id.to_owned(),
            u32::from(modal),
        );
        h.turn();
        // Kept alive with the connection, as the portal keeps it while the picker runs.
        std::mem::forget(owner);
    }

    #[test]
    fn a_file_picker_is_a_window_of_the_application_that_asked() {
        let mut h = Harness::start();
        let _manager = h.bind::<SherlockShellManagerV1>(2);
        let (window, app_toplevel, handle) = application(&mut h, "org.example.Notes", "Notes");
        // The portal claims the picker for the application, with the parent it was given.
        claim(&mut h, &format!("wayland:{handle}"), 0, "", true);
        // Evidence's picker imports the handle, as `evidence --choose` does.
        let (dialog, dialog_xdg, dialog_toplevel) =
            h.named(1, "evidence-picker", "Ouvrir un fichier");
        let qh = h.clients[1].1.handle();
        let imported = h.bind::<ZxdgImporterV2>(1).import_toplevel(handle, &qh, ());
        imported.set_parent_of(&dialog);
        let picker = h.show(1, &dialog, &dialog_xdg, 400, 300);
        h.turn_until("the shell told of both windows", |h| {
            h.shell_sees().len() == 2
        });

        // One application in the dock, holding both windows: no Evidence icon.
        assert_eq!(
            h.shell_sees(),
            [
                ("Notes".to_owned(), "org.example.Notes".to_owned()),
                (
                    "Ouvrir un fichier".to_owned(),
                    "org.example.Notes".to_owned()
                ),
            ]
        );
        // Above its parent, with the keyboard.
        assert!(h.above(&picker, &window));
        assert_eq!(h.state.focused_window().as_ref(), Some(&picker));

        // Modal: the parent clicked or brought back from the dock hands the keyboard to it.
        h.state.activate(&window);
        h.turn();
        assert_eq!(h.state.focused_window().as_ref(), Some(&picker));
        assert!(h.above(&picker, &window), "still above its parent");

        // Minimized with its parent, back with it.
        h.state.minimize(&window);
        h.turn();
        assert!(h.state.is_minimized(&window) && h.state.is_minimized(&picker));
        h.state.activate(&window);
        h.turn();
        assert!(!h.state.is_minimized(&window) && !h.state.is_minimized(&picker));
        assert_eq!(h.state.focused_window().as_ref(), Some(&picker));
        // Minimized from its own title bar: its parent goes along.
        h.state.minimize(&picker);
        h.turn();
        assert!(h.state.is_minimized(&window) && h.state.is_minimized(&picker));
        h.state.activate(&picker);
        h.turn();

        // The application's window closes: the picker is asked to close too.
        app_toplevel.destroy();
        let picker_id = dialog_toplevel.id().protocol_id();
        h.turn_until("the picker asked to close", |h| {
            h.clients[1].3.closed.contains(&picker_id)
        });
    }

    #[test]
    fn a_picker_without_parent_belongs_to_the_application_that_asked() {
        let mut h = Harness::start();
        let _manager = h.bind::<SherlockShellManagerV1>(2);
        let (window, _app_toplevel, _) = application(&mut h, "org.example.Notes", "Notes");
        // Another window, in front: not the one that asked.
        let (other, other_xdg, _other_toplevel) = h.named(0, "org.example.Other", "Autre");
        let other = h.show(0, &other, &other_xdg, 300, 200);
        h.state.space.map_element(other.clone(), (1200, 100), true);
        // A Flatpak gives no parent, and its process is its D-Bus proxy's: its app id names it.
        claim(&mut h, "", 0, "org.example.Notes", false);
        let (dialog, dialog_xdg, _dialog_toplevel) =
            h.named(1, "evidence-picker", "Ouvrir un fichier");
        let picker = h.show(1, &dialog, &dialog_xdg, 400, 300);
        h.turn_until("the shell told of the three windows", |h| {
            h.shell_sees().len() == 3
        });
        assert_eq!(
            h.shell_sees(),
            [
                ("Autre".to_owned(), "org.example.Other".to_owned()),
                ("Notes".to_owned(), "org.example.Notes".to_owned()),
                (
                    "Ouvrir un fichier".to_owned(),
                    "org.example.Notes".to_owned()
                ),
            ]
        );
        // Over the window it belongs to, not over the one in front.
        let center = |r: Rectangle<i32, smithay::utils::Logical>| r.loc.x + r.size.w / 2;
        let parent_rect = h.state.space.element_geometry(&window).unwrap();
        let picker_rect = h.state.space.element_geometry(&picker).unwrap();
        assert!(
            (center(picker_rect) - center(parent_rect)).abs() <= 2,
            "{picker_rect:?} over {parent_rect:?}"
        );
        // Not modal: its parent takes the keyboard, the picker stays above it.
        h.state.activate(&window);
        h.turn();
        assert_eq!(h.state.focused_window().as_ref(), Some(&window));
        assert!(h.above(&picker, &window));
    }
}
