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
}
