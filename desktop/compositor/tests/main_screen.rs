//! One main screen everywhere (lot G-04), on the author's desktop: an Apple screen on HDMI-A-2,
//! which the card lists first, and an Acer on DP-2 that the user made the main screen in Control
//! Room (`displays.conf`: the Acer at the origin, the Apple on its right).
//!
//! - The screens take their saved places whatever the order they come in, and the pointer, the
//!   bar, the dock and the notifications go to the Acer; the launcher to the pointer's screen.
//! - A bar created without a screen follows the main screen: unplugged, it goes to the screen
//!   left, without being closed; plugged in again at its saved place, the bar comes back to it.
//! - The login screen reads the copy the session handed it and never writes there; the session
//!   hands its `displays.conf` through `pkexec` when it starts and when it saves, never twice the
//!   same text.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        fs::{File, OpenOptions},
        os::{fd::AsFd, unix::net::UnixStream},
        path::{Path, PathBuf},
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use compositor::{
        State,
        displays::{LoginCopy, Setting, Wanted},
        output::Details,
    };
    use desktop_config::displays::Identity;
    use smithay::{
        desktop::layer_map_for_output,
        output::{Mode, Output, PhysicalProperties, Subpixel},
        reexports::calloop::EventLoop,
        utils::{Logical, Point},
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
    use wayland_protocols_wlr::layer_shell::v1::client::{
        zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
        zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
    };

    /// The author's `displays.conf`.
    const SAVED: &str = "# The screens met, one group each, written by the compositor (ADR 0025).

[screen]
make = ACR
model = HA240Y
serial = 2183143325
mode = 1920x1080@74.973
scale = 1
position = 0,0
transform = normal
enabled = true

[screen]
make = APP
model = Cinema
serial = 2A62736TUFZ
mode = 1680x1050@59.883
scale = 1
position = 1920,0
transform = normal
enabled = true
";

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("main-screen-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn state() -> (EventLoop<'static, State>, State) {
        let event_loop = EventLoop::try_new().unwrap();
        let state = State::new(&event_loop).unwrap();
        (event_loop, state)
    }

    /// A screen of the real session: its connector, its EDID names, its one mode.
    fn plug(state: &mut State, connector: &str, identity: [&str; 3], size: (i32, i32), mhz: i32) {
        let [make, model, serial] = identity;
        let output = Output::new(
            connector.into(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: make.into(),
                model: model.into(),
            },
        );
        let mode = Mode {
            size: size.into(),
            refresh: mhz,
        };
        output.change_current_state(Some(mode), None, None, None);
        let details = Details {
            identity: Identity::new(make, model, serial),
            modes: vec![mode],
            rotates: false,
            ..Details::default()
        };
        state.plug_screen(output, size.into(), 1.0, details);
    }

    const APPLE: [&str; 3] = ["APP", "Cinema", "2A62736TUFZ"];
    const ACER: [&str; 3] = ["ACR", "HA240Y", "2183143325"];

    /// The card's order: the Apple first.
    fn author_desktop(state: &mut State) {
        plug(state, "HDMI-A-2", APPLE, (1680, 1050), 59_883);
        plug(state, "DP-2", ACER, (1920, 1080), 74_973);
    }

    fn output(state: &State, name: &str) -> Output {
        state
            .space
            .outputs()
            .find(|o| o.name() == name)
            .cloned()
            .unwrap_or_else(|| panic!("no screen {name}"))
    }

    fn at(state: &State, name: &str) -> Point<i32, Logical> {
        state
            .space
            .output_geometry(&output(state, name))
            .unwrap()
            .loc
    }

    fn name(output: Option<Output>) -> Option<String> {
        output.map(|o| o.name())
    }

    fn pointer(state: &State) -> Point<f64, Logical> {
        state.seat.get_pointer().unwrap().current_location()
    }

    #[test]
    fn the_saved_main_screen_is_the_main_one_for_everything() {
        let dir = folder("everything");
        let path = dir.join("displays.conf");
        std::fs::write(&path, SAVED).unwrap();
        let (_event_loop, mut state) = state();
        state.remember_screens(Some(path.clone()));
        author_desktop(&mut state);
        assert_eq!(at(&state, "DP-2"), (0, 0).into());
        assert_eq!(at(&state, "HDMI-A-2"), (1920, 0).into());
        assert_eq!(name(state.main_screen()).as_deref(), Some("DP-2"));
        // The pointer starts on the Acer, though the Apple came first.
        assert_eq!(pointer(&state), (960.0, 540.0).into());
        for namespace in ["bar", "dock", "notifications", "launcher"] {
            assert_eq!(
                name(state.screen_for_layer(namespace)).as_deref(),
                Some("DP-2"),
                "{namespace}"
            );
        }
        // The pointer on the Apple: the launcher goes there, the bar and the others stay.
        state.pointer_motion((2500.0, 500.0).into(), 1);
        assert_eq!(
            name(state.screen_for_layer("launcher")).as_deref(),
            Some("HDMI-A-2")
        );
        for namespace in ["bar", "dock", "notifications"] {
            assert_eq!(
                name(state.screen_for_layer(namespace)).as_deref(),
                Some("DP-2"),
                "{namespace}"
            );
        }
        // A new window on the desktop goes to the pointer's screen.
        assert_eq!(name(state.placement_output()).as_deref(), Some("HDMI-A-2"));
        // Nothing was saved: the arrangement is the user's, as it was.
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SAVED);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unplugged_and_plugged_in_again_the_arrangement_stays() {
        let dir = folder("hotplug");
        let path = dir.join("displays.conf");
        std::fs::write(&path, SAVED).unwrap();
        let (_event_loop, mut state) = state();
        state.remember_screens(Some(path.clone()));
        author_desktop(&mut state);
        state.remove_screen(&output(&state, "DP-2"));
        assert_eq!(name(state.main_screen()).as_deref(), Some("HDMI-A-2"));
        // The pointer, on the screen gone, comes back on the one left.
        assert_eq!(pointer(&state), (1920.0 + 840.0, 525.0).into());
        plug(&mut state, "DP-2", ACER, (1920, 1080), 74_973);
        assert_eq!(at(&state, "DP-2"), (0, 0).into());
        assert_eq!(at(&state, "HDMI-A-2"), (1920, 0).into());
        assert_eq!(name(state.main_screen()).as_deref(), Some("DP-2"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SAVED);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_login_screen_reads_the_copy_and_writes_nothing() {
        let dir = folder("login");
        let copy = dir.join("copy.conf");
        std::fs::write(&copy, SAVED).unwrap();
        let (_event_loop, mut state) = state();
        state.read_screens(&copy);
        author_desktop(&mut state);
        assert_eq!(at(&state, "DP-2"), (0, 0).into());
        assert_eq!(name(state.main_screen()).as_deref(), Some("DP-2"));
        assert_eq!(pointer(&state), (960.0, 540.0).into());
        // A change and a save there write nothing.
        let wanted = Wanted {
            output: output(&state, "HDMI-A-2"),
            on: Some(Setting {
                position: Some((-1680, 0).into()),
                ..Setting::default()
            }),
        };
        state.apply_screens(&[wanted]).unwrap();
        state.save_screens();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), SAVED);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A stand-in for `pkexec`: keeps its arguments and its standard input, one file per call.
    fn fake_pkexec(dir: &Path) -> PathBuf {
        let program = dir.join("pkexec");
        let script = format!(
            "#!/bin/sh\nn=$(ls '{d}' | grep -c '^handed-')\nprintf '%s\\n' \"$*\" > '{d}/args'\n\
             cat > '{d}/handing'\nmv '{d}/handing' \"{d}/handed-$n\"\n",
            d = dir.display()
        );
        std::fs::write(&program, script).unwrap();
        let mut permissions = std::fs::metadata(&program).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        std::fs::set_permissions(&program, permissions).unwrap();
        program
    }

    fn handed(dir: &Path) -> Vec<String> {
        let mut found: Vec<(usize, String)> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| {
                let name = e.ok()?.file_name().into_string().ok()?;
                let n = name.strip_prefix("handed-")?.parse().ok()?;
                Some((n, std::fs::read_to_string(dir.join(&name)).ok()?))
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, text)| text).collect()
    }

    fn wait_for(dir: &Path, count: usize) -> Vec<String> {
        for _ in 0..300 {
            let texts = handed(dir);
            if texts.len() >= count {
                return texts;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{count} handing(s) awaited, {} seen", handed(dir).len());
    }

    #[test]
    fn the_session_hands_its_screens_to_the_login_screen() {
        let dir = folder("handing");
        let calls = dir.join("calls");
        std::fs::create_dir_all(&calls).unwrap();
        let path = dir.join("displays.conf");
        std::fs::write(&path, SAVED).unwrap();
        let copy = dir.join("copy.conf");
        let login = LoginCopy {
            pkexec: fake_pkexec(&calls).into_os_string(),
            helper: PathBuf::from("/usr/lib/sherlockos/sherlockos-login-screens"),
            copy: copy.clone(),
        };
        let (_event_loop, mut state) = state();
        state.remember_screens(Some(path.clone()));
        author_desktop(&mut state);
        // At start: the copy is missing, the file is handed.
        state.hand_screens_to_login_screen(login.clone());
        assert_eq!(wait_for(&calls, 1), [SAVED]);
        let args = std::fs::read_to_string(calls.join("args")).unwrap();
        assert_eq!(
            args.trim(),
            "--disable-internal-agent /usr/lib/sherlockos/sherlockos-login-screens"
        );
        // Saved: the screens written in the order they came (the Apple first here), handed
        // once; saved again unchanged, nothing new to hand.
        state.save_screens();
        let texts = wait_for(&calls, 2);
        assert!(texts[1].contains("position = 1920,0"), "{}", texts[1]);
        state.save_screens();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(handed(&calls).len(), 2);
        // Moved, then saved: handed again, as written.
        let wanted = Wanted {
            output: output(&state, "HDMI-A-2"),
            on: Some(Setting {
                position: Some((-1680, 0).into()),
                ..Setting::default()
            }),
        };
        state.apply_screens(&[wanted]).unwrap();
        state.save_screens();
        let texts = wait_for(&calls, 3);
        assert!(texts[2].contains("position = -1680,0"), "{}", texts[2]);
        // The next session finds the copy as its file: nothing handed.
        let after = dir.join("after");
        std::fs::create_dir_all(&after).unwrap();
        std::fs::write(&copy, SAVED).unwrap();
        let (_event_loop, mut next) = super::tests::state();
        next.remember_screens(Some(path.clone()));
        let login = LoginCopy {
            pkexec: fake_pkexec(&after).into_os_string(),
            ..login
        };
        std::fs::write(&path, SAVED).unwrap();
        next.hand_screens_to_login_screen(login);
        std::thread::sleep(Duration::from_millis(200));
        assert!(handed(&after).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A bar of the shell, on the shell socket.

    #[derive(Default)]
    struct Client {
        globals: Vec<(u32, String, u32)>,
        /// The sizes of the bar's configures, and whether it was closed.
        configures: Vec<(u32, u32)>,
        closed: bool,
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

    delegate_noop!(Client: WlCompositor);
    delegate_noop!(Client: ignore WlSurface);
    delegate_noop!(Client: ignore WlShm);
    delegate_noop!(Client: WlShmPool);
    delegate_noop!(Client: ignore WlBuffer);
    delegate_noop!(Client: ZwlrLayerShellV1);

    struct Shell {
        event_loop: EventLoop<'static, State>,
        state: State,
        conn: Connection,
        queue: EventQueue<Client>,
        client: Client,
    }

    impl Shell {
        fn pump_until(&mut self, what: &str, done: impl Fn(&Client, &State) -> bool) {
            for _ in 0..200 {
                self.conn.flush().unwrap();
                self.event_loop
                    .dispatch(Some(Duration::ZERO), &mut self.state)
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

        fn bind<I: Proxy + 'static>(&self) -> I
        where
            Client: Dispatch<I, ()>,
        {
            let registry = self.conn.display().get_registry(&self.queue.handle(), ());
            let name = I::interface().name;
            let (id, _, version) = self.client.globals.iter().find(|g| g.1 == name).unwrap();
            registry.bind(
                *id,
                (*version).min(I::interface().version),
                &self.queue.handle(),
                (),
            )
        }
    }

    fn shm_file(size: u64) -> File {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("compositor-main-screen-{}-{n}", std::process::id());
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

    /// The screen whose layer map holds the surface of `namespace`.
    fn screen_of(state: &State, namespace: &str) -> Option<String> {
        state
            .space
            .outputs()
            .find(|o| {
                layer_map_for_output(o)
                    .layers()
                    .any(|l| l.namespace() == namespace)
            })
            .map(Output::name)
    }

    #[test]
    fn the_bar_follows_the_main_screen() {
        let dir = folder("bar");
        let path = dir.join("displays.conf");
        std::fs::write(&path, SAVED).unwrap();
        let (event_loop, mut state) = state();
        state.remember_screens(Some(path.clone()));
        author_desktop(&mut state);
        // The pointer on the Apple when the bar starts (a bar started again after a crash).
        state.pointer_motion((2500.0, 500.0).into(), 1);
        let (server_side, client_side) = UnixStream::pair().unwrap();
        state.insert_shell_client(server_side);
        let conn = Connection::from_socket(client_side).unwrap();
        let queue = conn.new_event_queue();
        let mut shell = Shell {
            event_loop,
            state,
            conn,
            queue,
            client: Client::default(),
        };
        let qh = shell.queue.handle();
        shell.conn.display().get_registry(&qh, ());
        shell.pump_until("the globals", |c, _| {
            c.globals.iter().any(|g| g.1 == "zwlr_layer_shell_v1")
        });
        let compositor: WlCompositor = shell.bind();
        let layer_shell: ZwlrLayerShellV1 = shell.bind();
        let shm: WlShm = shell.bind();
        let surface = compositor.create_surface(&qh, ());
        let layer =
            layer_shell.get_layer_surface(&surface, None, Layer::Top, "bar".into(), &qh, ());
        layer.set_size(0, 36);
        layer.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
        layer.set_exclusive_zone(36);
        surface.commit();
        shell.pump_until("the bar's configure", |c, _| !c.configures.is_empty());
        assert_eq!(shell.client.configures.last(), Some(&(1920, 36)));
        assert_eq!(screen_of(&shell.state, "bar").as_deref(), Some("DP-2"));
        let bytes = 1920 * 36 * 4;
        let file = shm_file(bytes as u64);
        let pool = shm.create_pool(file.as_fd(), bytes, &qh, ());
        let buffer = pool.create_buffer(0, 1920, 36, 1920 * 4, Format::Argb8888, &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        shell.pump_until("the bar shown", |_, s| {
            s.work_area(&output(s, "DP-2"))
                .is_some_and(|a| a.loc.y >= 36)
        });

        // The Acer unplugged: the bar goes to the Apple, at its width, and is not closed.
        let acer = output(&shell.state, "DP-2");
        shell.state.remove_screen(&acer);
        shell.pump_until("the bar on the Apple", |c, _| {
            c.configures.last() == Some(&(1680, 36))
        });
        assert!(!shell.client.closed);
        assert_eq!(screen_of(&shell.state, "bar").as_deref(), Some("HDMI-A-2"));

        // Plugged in again: at its saved place, and the bar comes back to it.
        plug(&mut shell.state, "DP-2", ACER, (1920, 1080), 74_973);
        shell.pump_until("the bar on the Acer", |c, _| {
            c.configures.last() == Some(&(1920, 36))
        });
        assert!(!shell.client.closed);
        assert_eq!(screen_of(&shell.state, "bar").as_deref(), Some("DP-2"));
        assert_eq!(at(&shell.state, "DP-2"), (0, 0).into());
        assert_eq!(at(&shell.state, "HDMI-A-2"), (1920, 0).into());
        // The Apple's work area is whole again; the Acer's starts under the bar.
        let apple = shell.state.work_area(&output(&shell.state, "HDMI-A-2"));
        assert_eq!(apple.map(|a| a.loc.y), Some(0));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SAVED);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
