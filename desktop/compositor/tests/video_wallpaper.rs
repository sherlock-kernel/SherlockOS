//! Video wallpapers (lot PZ-13): the player's window is the wallpaper's image, never a window of
//! the desktop; drawn with the wallpaper's placement, faded in over the still; its frame
//! callbacks sent while it plays, and none while the screens are dark, where the player is told
//! to pause. The player here is the test's own client, on the connections the compositor gives
//! mpv; `the_real_player_plays_a_generated_video` runs mpv itself on a video made by ffmpeg,
//! when both are installed (the CI installs them).

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        fs::{File, OpenOptions},
        io::{Read as _, Write as _},
        os::{fd::AsFd, unix::net::UnixStream},
        path::{Path, PathBuf},
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };

    use compositor::{State, capture, power::Then, render::Scene, wallpaper};
    use smithay::{
        backend::{
            egl::{EGLContext, EGLDevice, EGLDisplay},
            renderer::gles::GlesRenderer,
        },
        output::Output,
        reexports::calloop,
    };
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
        protocol::{
            wl_buffer::WlBuffer,
            wl_callback::{self, WlCallback},
            wl_compositor::WlCompositor,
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

    const SCREEN: (i32, i32) = (640, 400);

    #[derive(Default)]
    struct Seen {
        globals: Vec<(u32, String, u32)>,
        configured: bool,
        done: usize,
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

    impl Dispatch<WlCallback, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &WlCallback,
            event: wl_callback::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_callback::Event::Done { .. } = event {
                seen.done += 1;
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

    delegate_noop!(Seen: WlCompositor);
    delegate_noop!(Seen: ignore WlSurface);
    delegate_noop!(Seen: ignore WlShm);
    delegate_noop!(Seen: WlShmPool);
    delegate_noop!(Seen: ignore WlBuffer);
    delegate_noop!(Seen: ignore XdgToplevel);

    /// A renderer on Mesa's software device, if there is one.
    fn software_renderer() -> Option<GlesRenderer> {
        let software = |d: &EGLDevice| {
            d.extensions()
                .iter()
                .any(|e| e == "EGL_MESA_device_software")
        };
        let device = EGLDevice::enumerate().ok()?.find(software)?;
        // SAFETY: nothing else in this test creates EGL displays, so none of them can be
        // terminated behind smithay's back.
        let display = unsafe { EGLDisplay::new(device) }.ok()?;
        let context = EGLContext::new(&display).ok()?;
        // SAFETY: the context was just created and is used by this thread only.
        unsafe { GlesRenderer::new(context) }.ok()
    }

    fn shm_file(pixels: &[u8]) -> File {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("video-wallpaper-{}-{n}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file.write_all(pixels).unwrap();
        file
    }

    struct Harness {
        event_loop: calloop::EventLoop<'static, State>,
        state: State,
        output: Output,
        conn: Connection,
        queue: EventQueue<Seen>,
        registry: wl_registry::WlRegistry,
        seen: Seen,
        ipc: UnixStream,
        _files: Vec<File>,
        /// Another client, an application's window (lot PZ-14).
        app: Option<App>,
    }

    struct App {
        conn: Connection,
        queue: EventQueue<Seen>,
        registry: wl_registry::WlRegistry,
        seen: Seen,
    }

    fn bind<I: Proxy + 'static>(
        registry: &wl_registry::WlRegistry,
        seen: &Seen,
        queue: &EventQueue<Seen>,
    ) -> I
    where
        Seen: Dispatch<I, ()>,
    {
        let name = I::interface().name;
        let (id, _, version) = seen.globals.iter().find(|g| g.1 == name).unwrap();
        registry.bind(
            *id,
            (*version).min(I::interface().version),
            &queue.handle(),
            (),
        )
    }

    impl Harness {
        /// The compositor, one screen, and the test's player on the connections it is given.
        fn start() -> Self {
            let event_loop = calloop::EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            let output = state.add_output(SCREEN.into(), 1.0);
            let (server_side, client_side) = UnixStream::pair().unwrap();
            let (ipc_server, ipc) = UnixStream::pair().unwrap();
            ipc.set_nonblocking(true).unwrap();
            state.insert_video_player(server_side, ipc_server);
            let conn = Connection::from_socket(client_side).unwrap();
            let queue = conn.new_event_queue();
            let registry = conn.display().get_registry(&queue.handle(), ());
            let mut h = Self {
                event_loop,
                state,
                output,
                conn,
                queue,
                registry,
                seen: Seen::default(),
                ipc,
                _files: Vec::new(),
                app: None,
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

        /// One turn of the loop and of the client, then a frame of the screen.
        fn turn(&mut self) {
            let _ = self.conn.flush();
            self.event_loop
                .dispatch(Some(Duration::from_millis(2)), &mut self.state)
                .unwrap();
            self.state.refresh();
            self.state.send_frames(&self.output);
            let _ = self.conn.flush();
            if let Some(guard) = self.queue.prepare_read() {
                let _ = guard.read();
            }
            let _ = self.queue.dispatch_pending(&mut self.seen);
            if let Some(app) = self.app.as_mut() {
                let _ = app.conn.flush();
                if let Some(guard) = app.queue.prepare_read() {
                    let _ = guard.read();
                }
                let _ = app.queue.dispatch_pending(&mut app.seen);
            }
        }

        /// An application's window, fullscreen if asked, shown with a frame of its own.
        fn open_window(&mut self, fullscreen: bool) -> XdgToplevel {
            let (server_side, client_side) = UnixStream::pair().unwrap();
            self.state.insert_client(server_side);
            let conn = Connection::from_socket(client_side).unwrap();
            let queue = conn.new_event_queue();
            let registry = conn.display().get_registry(&queue.handle(), ());
            self.app = Some(App {
                conn,
                queue,
                registry,
                seen: Seen::default(),
            });
            self.turn_until("the application's globals", |h| {
                !h.app.as_ref().unwrap().seen.globals.is_empty()
            });
            let app = self.app.as_ref().unwrap();
            let qh = app.queue.handle();
            let surface =
                bind::<WlCompositor>(&app.registry, &app.seen, &app.queue).create_surface(&qh, ());
            let toplevel = bind::<XdgWmBase>(&app.registry, &app.seen, &app.queue)
                .get_xdg_surface(&surface, &qh, ())
                .get_toplevel(&qh, ());
            if fullscreen {
                toplevel.set_fullscreen(None);
            }
            surface.commit();
            self.turn_until("the application's configure", |h| {
                h.app.as_ref().unwrap().seen.configured
            });
            let app = self.app.as_ref().unwrap();
            let pixels = vec![255u8; 64 * 64 * 4];
            let file = shm_file(&pixels);
            let pool = bind::<WlShm>(&app.registry, &app.seen, &app.queue).create_pool(
                file.as_fd(),
                64 * 64 * 4,
                &app.queue.handle(),
                (),
            );
            let buffer =
                pool.create_buffer(0, 64, 64, 64 * 4, Format::Argb8888, &app.queue.handle(), ());
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            self._files.push(file);
            self.turn_until("the application's window", |h| {
                h.state.space.elements().count() == 1
            });
            toplevel
        }

        fn turn_until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
            for _ in 0..1000 {
                self.turn();
                if done(self) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        /// A frame of 160 × 100 pixels, red above and green below, on `surface`.
        fn attach(&mut self, surface: &WlSurface) {
            let (w, h) = (160, 100);
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                // Argb8888, little endian: blue, green, red, alpha.
                let pixel = if y < h / 2 {
                    [0, 0, 255, 255]
                } else {
                    [0, 255, 0, 255]
                };
                for _ in 0..w {
                    pixels.extend_from_slice(&pixel);
                }
            }
            let file = shm_file(&pixels);
            let qh = self.queue.handle();
            let pool = self
                .bind::<WlShm>()
                .create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.damage_buffer(0, 0, w, h);
            self._files.push(file);
        }

        /// What the player was told on its socket so far.
        fn told(&mut self) -> String {
            let mut text = Vec::new();
            let mut buffer = [0u8; 1024];
            while let Ok(n) = self.ipc.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                text.extend_from_slice(&buffer[..n]);
            }
            String::from_utf8(text).unwrap()
        }
    }

    #[test]
    fn the_players_window_is_the_wallpaper_and_waits_while_the_screens_are_dark() {
        let mut h = Harness::start();
        let qh = h.queue.handle();
        let surface = h.bind::<WlCompositor>().create_surface(&qh, ());
        let _toplevel = h
            .bind::<XdgWmBase>()
            .get_xdg_surface(&surface, &qh, ())
            .get_toplevel(&qh, ());
        surface.commit();
        h.turn_until("the first configure", |h| h.seen.configured);
        h.attach(&surface);
        let _callback = surface.frame(&qh, ());
        surface.commit();
        h.turn_until("the first frame callback", |h| h.seen.done > 0);
        // Never a window: no focus, nothing in the space, nothing for the dock.
        assert!(h.state.focused_window().is_none());
        assert_eq!(h.state.space.elements().count(), 0);
        assert!(h.state.video.surface().is_some());
        assert!(h.told().contains("disable_event"));

        // The screens go dark: the player is told to pause, and gets no frame callback.
        h.state.screens_off(Then::Stay);
        h.turn();
        assert!(h.told().contains(r#"["set_property","pause",true]"#));
        let done = h.seen.done;
        let _callback = surface.frame(&qh, ());
        surface.commit();
        for _ in 0..20 {
            h.turn();
        }
        assert_eq!(h.seen.done, done, "a frame callback while paused");
        // Back: it plays again, and its frame comes.
        h.state.screens_on();
        h.turn_until("playing again", |h| {
            h.state.power_phase() == compositor::power::Phase::On
        });
        h.turn_until("the frame callback after the pause", |h| h.seen.done > done);
        assert!(h.told().contains(r#"["set_property","pause",false]"#));

        // Drawn as the wallpaper: cover on the screen of the same proportions, red above and
        // green below, once faded in over the still.
        let Some(mut renderer) = software_renderer() else {
            assert!(
                std::env::var_os("CI").is_none(),
                "the CI has Mesa's EGL (libegl-mesa0): its software device must be found"
            );
            eprintln!("no software EGL device (Mesa's llvmpipe): nothing drawn");
            return;
        };
        let scene = Scene::new(&mut renderer).unwrap();
        let mut textures = wallpaper::Textures::default();
        let now = h.state.now();
        let mut shot = |state: &mut State, at: Duration| {
            let frame =
                capture::screen_at(&scene, &mut renderer, &mut textures, state, &h.output, at)
                    .unwrap();
            image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba).unwrap()
        };
        shot(&mut h.state, now);
        let picture = shot(&mut h.state, now + Duration::from_secs(1));
        let at = |x: u32, y: u32| picture.get_pixel(x, y).0;
        let near = |p: [u8; 4], q: [u8; 3]| p[..3].iter().zip(q).all(|(a, b)| a.abs_diff(b) < 8);
        assert!(near(at(320, 100), [255, 0, 0]), "{:?}", at(320, 100));
        assert!(near(at(320, 300), [0, 255, 0]), "{:?}", at(320, 300));
        assert!(near(at(5, 5), [255, 0, 0]), "{:?}", at(5, 5));
    }

    /// Lot PZ-14: a fullscreen window over the only screen pauses the video, and it plays again
    /// once the window leaves fullscreen.
    #[test]
    fn a_fullscreen_window_pauses_the_video() {
        let mut h = Harness::start();
        let qh = h.queue.handle();
        let surface = h.bind::<WlCompositor>().create_surface(&qh, ());
        let _toplevel = h
            .bind::<XdgWmBase>()
            .get_xdg_surface(&surface, &qh, ())
            .get_toplevel(&qh, ());
        surface.commit();
        h.turn_until("the first configure", |h| h.seen.configured);
        h.attach(&surface);
        surface.commit();
        h.turn();
        let _ = h.told();
        let window = h.open_window(true);
        h.turn_until("covered", |h| h.state.screens_covered());
        h.turn();
        assert!(h.told().contains(r#"["set_property","pause",true]"#));
        window.unset_fullscreen();
        h.turn_until("uncovered", |h| !h.state.screens_covered());
        h.turn();
        assert!(h.told().contains(r#"["set_property","pause",false]"#));
    }

    /// The first program of `PATH` named `name`.
    /// mpv's version, `(0, 42)` from « mpv v0.42.0 ».
    fn mpv_version() -> Option<(u32, u32)> {
        let out = std::process::Command::new("mpv")
            .arg("--version")
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let version = text.split_whitespace().nth(1)?.trim_start_matches('v');
        let mut parts = version.split(['.', '-', '+']);
        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
    }

    fn which(name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
    }

    /// A video of 2 seconds, 160 × 100, a test pattern that moves, made by ffmpeg in `dir`.
    pub fn generated_video(dir: &Path) -> Option<PathBuf> {
        let ffmpeg = which("ffmpeg")?;
        let video = dir.join("pattern.webm");
        let made = std::process::Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc2=size=160x100:rate=25:duration=2"])
            .args(["-c:v", "libvpx-vp9", "-b:v", "200k", "-an"])
            .arg(&video)
            .status()
            .ok()?;
        made.success().then_some(video)
    }

    #[test]
    fn the_real_player_plays_a_generated_video() {
        // In `/tmp`, which the sandbox replaces with its own: the video must still be seen.
        let dir = std::env::temp_dir().join(format!("video-wallpaper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = which("mpv").and_then(|_| generated_video(&dir));
        let Some(video) = video else {
            assert!(
                std::env::var_os("CI").is_none(),
                "the CI installs mpv and ffmpeg: the real player must be tried"
            );
            eprintln!("no mpv or no ffmpeg: the real player is not tried");
            return;
        };
        let event_loop = calloop::EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        let output = state.add_output(SCREEN.into(), 1.0);
        let conf = dir.join("wallpaper.conf");
        std::fs::write(&conf, format!("video = {}\n", video.display())).unwrap();
        state.wallpaper =
            wallpaper::Wallpaper::start(&event_loop.handle(), Some(conf), Vec::new()).unwrap();
        state.sync_video();
        let mut event_loop = event_loop;
        let started = Instant::now();
        let mut commits = 0;
        let mut last = None;
        // mpv 0.37 (Ubuntu 24.04's, the CI's) shows its first frame in the compositor, then
        // no other in this harness, which draws nothing; SherlockOS ships Arch's, 0.40 and
        // later, which must play on.
        let wanted = if mpv_version().is_some_and(|v| v < (0, 40)) {
            1
        } else {
            5
        };
        while started.elapsed() < Duration::from_secs(20) && commits < wanted {
            event_loop
                .dispatch(Some(Duration::from_millis(10)), &mut state)
                .unwrap();
            state.refresh();
            state.send_frames(&output);
            let commit = state.video.surface().map(|surface| {
                smithay::backend::renderer::utils::with_renderer_surface_state(surface, |s| {
                    s.current_commit()
                })
            });
            if let Some(Some(commit)) = commit
                && last != Some(commit)
            {
                last = Some(commit);
                commits += 1;
            }
        }
        assert!(commits >= wanted, "mpv's frames: {commits} in 20 s");
        assert!(state.focused_window().is_none());
        // The setting goes back to a picture: the player goes.
        std::fs::write(dir.join("wallpaper.conf"), "wallpaper = ring\n").unwrap();
        state.wallpaper.check();
        state.sync_video();
        assert!(state.video.surface().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The processor time, in seconds, of the process `pid` and its threads so far.
    fn cpu_seconds(pid: u32) -> f64 {
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            return 0.0;
        };
        let Some(end) = stat.rfind(')') else {
            return 0.0;
        };
        // After the name: state, then 11 fields, then utime and stime (fields 14 and 15), in
        // ticks of 100 a second (USER_HZ on Linux).
        let fields: Vec<&str> = stat[end + 1..].split_whitespace().collect();
        let ticks = |i: usize| {
            fields
                .get(i)
                .and_then(|f| f.parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        (ticks(11) + ticks(12)) / 100.0
    }

    /// The processes named `name` among the descendants of this process: mpv, under bubblewrap.
    fn descendants_named(name: &str) -> Vec<u32> {
        let me = std::process::id();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter(|pid| {
                let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
                comm.trim() == name && compositor::video::descends_from(*pid, me)
            })
            .collect()
    }

    /// The GPU's load, in percent, and its video decoder's, when the driver says them: NVIDIA's
    /// `nvidia-smi`, or AMD's `gpu_busy_percent`.
    fn gpu_load() -> Option<String> {
        let smi = std::process::Command::new("nvidia-smi")
            .args([
                "--query-gpu=utilization.gpu,utilization.decoder",
                "--format=csv,noheader,nounits",
            ])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
        smi.or_else(|| {
            let cards = std::fs::read_dir("/sys/class/drm").ok()?;
            cards.flatten().find_map(|card| {
                let busy = card.path().join("device/gpu_busy_percent");
                std::fs::read_to_string(busy)
                    .ok()
                    .map(|b| b.trim().to_owned())
            })
        })
    }

    /// A renderer on the machine's GPU: the first EGL device that is not Mesa's software one.
    fn hardware_renderer() -> Option<GlesRenderer> {
        let hardware = |d: &EGLDevice| {
            !d.extensions()
                .iter()
                .any(|e| e == "EGL_MESA_device_software")
        };
        let device = EGLDevice::enumerate().ok()?.find(hardware)?;
        // SAFETY: nothing else in this test creates EGL displays.
        let display = unsafe { EGLDisplay::new(device) }.ok()?;
        let context = EGLContext::new(&display).ok()?;
        // SAFETY: the context was just created and is used by this thread only.
        unsafe { GlesRenderer::new(context) }.ok()
    }

    /// Lot PZ-14: what a video wallpaper costs, playing then paused, measured on the machine's
    /// GPU: a 10-second H.264 video at 1080p then 2160p, 30 frames a second, made by ffmpeg,
    /// played by mpv in its sandbox, the screen of its size drawn at 60 Hz off screen. Prints the
    /// processor time of mpv and of the compositor, the frames, and the GPU's load when its
    /// driver gives it; `docs/compositor.md` keeps the figures.
    #[test]
    #[ignore = "measures the machine: cargo test -p compositor --test video_wallpaper -- --ignored --nocapture measure"]
    fn measure_the_cost_of_a_video_wallpaper() {
        // Without the GPU's EGL (a driver updated but not loaded yet), Mesa's software one: the
        // compositor's figures are then the processor's drawing, not the GPU's.
        let (mut renderer, drawn_by) = match hardware_renderer() {
            Some(renderer) => (renderer, "GPU"),
            None => match software_renderer() {
                Some(renderer) => (renderer, "llvmpipe"),
                None => {
                    eprintln!("no EGL device: nothing measured");
                    return;
                }
            },
        };
        println!("compositor drawn by: {drawn_by}");
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("video-bench");
        std::fs::create_dir_all(&dir).unwrap();
        let fps = std::env::var("SHERLOCKOS_BENCH_FPS").ok();
        println!(
            "| Video | Screen draws at most | State | mpv, % of a core | Compositor, % of a core | Frames of the video | GPU % (load, decoder) |"
        );
        println!("| --- | --- | --- | ---: | ---: | ---: | --- |");
        for (w, h) in [(1920, 1080), (3840, 2160)] {
            let video = dir.join(format!("bench-{h}.mp4"));
            if !video.exists() {
                let made = std::process::Command::new("ffmpeg")
                    .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
                    .arg("-i")
                    .arg(format!("testsrc2=size={w}x{h}:rate=30:duration=10"))
                    .args([
                        "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p",
                    ])
                    .arg(&video)
                    .status()
                    .unwrap();
                assert!(made.success());
            }
            let mut event_loop: calloop::EventLoop<'static, State> =
                calloop::EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            let output = state.add_output((w, h).into(), 1.0);
            let conf = dir.join(format!("wallpaper-{h}.conf"));
            let mut text = format!("video = {}\n", video.display());
            if let Some(fps) = &fps {
                text.push_str(&format!("video-fps = {fps}\n"));
            }
            std::fs::write(&conf, text).unwrap();
            state.wallpaper =
                wallpaper::Wallpaper::start(&event_loop.handle(), Some(conf), Vec::new()).unwrap();
            // Plugged in: the battery rule plays.
            state.set_video_power_supplies(dir.join("no-power-supplies"));
            state.sync_video();
            let scene = Scene::new(&mut renderer).unwrap();
            let mut textures = wallpaper::Textures::default();
            let mut run = |state: &mut State, seconds: u64| {
                let mpv = descendants_named("mpv");
                let mpv_before: f64 = mpv.iter().map(|p| cpu_seconds(*p)).sum();
                let me_before = cpu_seconds(std::process::id());
                let mut commits = 0;
                let mut last = None;
                let mut next_frame = Instant::now();
                let mut drawn = None;
                let started = Instant::now();
                let mut loads = Vec::new();
                while started.elapsed() < Duration::from_secs(seconds) {
                    event_loop
                        .dispatch(Some(Duration::from_millis(1)), state)
                        .unwrap();
                    state.refresh();
                    // A frame at the next blank of a 60 Hz screen, when something changed: the
                    // real session draws on damage.
                    if Instant::now() >= next_frame && drawn != Some(state.redraw_epoch()) {
                        drawn = Some(state.redraw_epoch());
                        next_frame = Instant::now() + Duration::from_micros(16_667);
                        let now = state.now();
                        capture::screen_texture(
                            &scene,
                            &mut renderer,
                            &mut textures,
                            state,
                            &output,
                            now,
                        );
                        state.send_frames(&output);
                        let commit = state.video.surface().and_then(|surface| {
                            smithay::backend::renderer::utils::with_renderer_surface_state(
                                surface,
                                |s| s.current_commit(),
                            )
                        });
                        if commit.is_some() && commit != last {
                            last = commit;
                            commits += 1;
                        }
                    }
                    if loads.len() < (started.elapsed().as_secs() as usize) {
                        loads.push(gpu_load().unwrap_or_else(|| "n/a".into()));
                    }
                }
                let elapsed = started.elapsed().as_secs_f64();
                let mpv_after: f64 = mpv.iter().map(|p| cpu_seconds(*p)).sum();
                let me_after = cpu_seconds(std::process::id());
                let share = |a: f64, b: f64| 100.0 * (b - a) / elapsed;
                (
                    share(mpv_before, mpv_after),
                    share(me_before, me_after),
                    commits,
                    loads.get(loads.len() / 2).cloned().unwrap_or_default(),
                )
            };
            // Its first frame, then a few seconds to settle.
            run(&mut state, 3);
            let shown = fps.clone().unwrap_or_else(|| "native".into());
            let (mpv, me, frames, gpu) = run(&mut state, 10);
            println!(
                "| {h}p30 H.264 | {shown} | playing | {mpv:.1} | {me:.1} | {frames} | {gpu} |"
            );
            state.screens_off(Then::Stay);
            run(&mut state, 2);
            let (mpv, me, frames, gpu) = run(&mut state, 10);
            println!("| {h}p30 H.264 | {shown} | paused | {mpv:.1} | {me:.1} | {frames} | {gpu} |");
            state.stop_video_player();
        }
    }
}
