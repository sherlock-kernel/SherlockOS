//! Screenshots drawn for real, without a screen (lot D-35c): Mesa's software renderer
//! (llvmpipe), reached through an EGL device of its own, draws the scene of an 800 × 600 screen.
//! The keys go through `State::keyboard_key`, the area through the pointer, as the real session
//! sends them. The PNG goes into a pictures folder of the test's own, the notification to a fake
//! notification server on a private bus (its own `dbus-daemon`), the image into the clipboard of
//! the seat. Without Mesa's EGL the test has nothing to draw with: it says so, and fails on the
//! CI, which installs it. The frozen screens of the tool (lot D-78) are checked with a Wayland
//! client of the test's own, which plays the dock and a window.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use compositor::{
        State,
        capture::{self, Settings},
        render::Scene,
        wallpaper,
    };
    use sherlock_ui::color;
    use smithay::{
        backend::{
            egl::{EGLContext, EGLDevice, EGLDisplay},
            input::{ButtonState, KeyState},
            renderer::gles::GlesRenderer,
        },
        input::keyboard::Keycode,
        reexports::calloop::EventLoop,
        wayland::selection::data_device::current_data_device_selection_userdata,
    };

    // xkb codes: the evdev codes of linux/input-event-codes.h, plus 8.
    const PRINT: u32 = 99 + 8;
    const SHIFT: u32 = 42 + 8;
    const ESCAPE: u32 = 1 + 8;
    const ENTER: u32 = 28 + 8;
    const CTRL: u32 = 29 + 8;
    const C: u32 = 46 + 8;
    const TAB: u32 = 15 + 8;
    const BTN_LEFT: u32 = 0x110;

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

    /// Lends `renderer` to `state`, as a backend does: to draw and read back the screenshots,
    /// and to freeze the screens and windows when the tool opens (lot D-78).
    fn lend(state: &mut State, mut renderer: GlesRenderer) {
        let scene = Scene::new(&mut renderer).unwrap();
        let gpu = Rc::new(RefCell::new((
            scene,
            renderer,
            wallpaper::Textures::default(),
        )));
        let shared = gpu.clone();
        state.set_capturer(Box::new(move |state, target, _| {
            let mut gpu = shared.borrow_mut();
            let (scene, renderer, textures) = &mut *gpu;
            capture::image(scene, renderer, textures, state, target, None)
        }));
        state.set_screenshot_freezer(Box::new(move |state, target| {
            let mut gpu = gpu.borrow_mut();
            let (scene, renderer, textures) = &mut *gpu;
            capture::texture(scene, renderer, textures, state, target)
        }));
    }

    /// A private bus: its own `dbus-daemon`, socket in the test folder, killed on drop.
    struct Bus {
        daemon: Child,
        address: String,
        _served: Option<zbus::blocking::Connection>,
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            self._served = None;
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    type Sent = Arc<Mutex<Vec<(String, String, String)>>>;

    struct Notifications(Sent);

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Notifications {
        #[allow(clippy::too_many_arguments)]
        fn notify(
            &self,
            app: String,
            _replaces: u32,
            _icon: String,
            summary: String,
            body: String,
            _actions: Vec<String>,
            _hints: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
            _timeout: i32,
        ) -> u32 {
            let mut sent = self.0.lock().unwrap();
            sent.push((app, summary, body));
            sent.len() as u32
        }
    }

    fn bus(dir: &Path, sent: Sent) -> Bus {
        let config = dir.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>session</type><listen>unix:dir={}</listen>\
                 <auth>EXTERNAL</auth><policy context=\"default\">\
                 <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                 <allow own=\"*\"/></policy></busconfig>",
                dir.display()
            ),
        )
        .unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon (package dbus-daemon) is needed by these tests");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        let served = zbus::blocking::connection::Builder::address(address.as_str())
            .unwrap()
            .serve_at("/org/freedesktop/Notifications", Notifications(sent))
            .unwrap()
            .name("org.freedesktop.Notifications")
            .unwrap()
            .build()
            .unwrap();
        Bus {
            daemon,
            address,
            _served: Some(served),
        }
    }

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        dir: PathBuf,
        sent: Sent,
        _bus: Bus,
    }

    impl Harness {
        fn start(name: &str, renderer: GlesRenderer) -> Self {
            let dir =
                std::env::temp_dir().join(format!("screenshots-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let sent = Sent::default();
            let bus = bus(&dir, sent.clone());
            let event_loop = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((800, 600).into(), 1.0);
            lend(&mut state, renderer);
            state.enable_screenshots(Settings {
                pictures: Some(dir.join("pictures")),
                session_bus: Some(bus.address.clone()),
            });
            Self {
                event_loop,
                state,
                dir,
                sent,
                _bus: bus,
            }
        }

        fn key(&mut self, code: u32, state: KeyState) {
            self.state.keyboard_key(Keycode::new(code), state, 1);
        }

        fn run_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
            let end = Instant::now() + Duration::from_secs(20);
            while !done(self) {
                assert!(Instant::now() < end, "timed out waiting for: {what}");
                self.event_loop
                    .dispatch(Some(Duration::from_millis(10)), &mut self.state)
                    .unwrap();
            }
        }

        fn shots(&self) -> Vec<PathBuf> {
            let folder = self
                .dir
                .join("pictures")
                .join(sherlock_ui::screenshot::FOLDER.get());
            let mut shots: Vec<PathBuf> = std::fs::read_dir(folder)
                .map(|d| d.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            shots.sort();
            shots
        }

        fn clipboard(&self) -> Option<Arc<[u8]>> {
            current_data_device_selection_userdata(&self.state.seat)
                .and_then(|d| d.as_ref().and_then(|held| held.bytes("image/png")))
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn renderer_or_skip() -> Option<GlesRenderer> {
        let renderer = software_renderer();
        if renderer.is_none() {
            assert!(
                std::env::var_os("CI").is_none(),
                "the CI has Mesa's EGL (libegl-mesa0): its software device must be found"
            );
            eprintln!("no software EGL device (Mesa's llvmpipe): no screenshot is drawn");
        }
        renderer
    }

    #[test]
    fn print_screen_writes_the_screen_notifies_and_copies_it() {
        let Some(renderer) = renderer_or_skip() else {
            return;
        };
        let mut h = Harness::start("screen", renderer);
        h.key(PRINT, KeyState::Pressed);
        h.key(PRINT, KeyState::Released);
        h.run_until("the notification", |h| !h.sent.lock().unwrap().is_empty());
        let shots = h.shots();
        assert_eq!(shots.len(), 1, "{shots:?}");
        let image = image::open(&shots[0]).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (800, 600));
        // The desktop, its color or one of its discs, without a wallpaper: opaque everywhere.
        let palette = color::palette();
        let known: Vec<[u8; 3]> = std::iter::once(palette.desktop)
            .chain(palette.desktop_discs)
            .map(|c| [c.r, c.g, c.b])
            .collect();
        for (x, y) in [(2, 2), (400, 300), (797, 597)] {
            let p = image.get_pixel(x, y).0;
            assert_eq!(p[3], 255);
            let near = |k: &[u8; 3]| (0..3).all(|i| p[i].abs_diff(k[i]) <= 2);
            assert!(known.iter().any(near), "({x}, {y}): {p:?}");
        }
        let (app, summary, body) = h.sent.lock().unwrap()[0].clone();
        assert_eq!(app, sherlock_ui::screenshot::APP.get());
        assert_eq!(summary, sherlock_ui::screenshot::SAVED.get());
        let name = shots[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(body.starts_with(&name), "{body}");
        h.run_until("the clipboard", |h| h.clipboard().is_some());
        let png = h.clipboard().unwrap();
        assert_eq!(&*png, std::fs::read(&shots[0]).unwrap().as_slice());
        // Its thumbnail, in the bottom right corner once slid in (lot D-35e).
        std::thread::sleep(sherlock_ui::screenshot_tool::ENTER + Duration::from_millis(50));
        let thumb = h.state.thumbnail_rect().unwrap();
        let right = thumb.loc.x + thumb.size.w;
        let margin = f64::from(sherlock_ui::screenshot_tool::THUMBNAIL_MARGIN);
        assert!(
            thumb.loc.y > 300.0 && (800.0 - margin - right).abs() < 1.0,
            "{thumb:?}"
        );
        // Dragged to the right edge, it goes; short of it, it comes back.
        let middle = thumb.loc + thumb.size.downscale(2.0).to_point();
        h.state.pointer_motion(middle, 10);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 11);
        h.state
            .pointer_motion((middle.x + 20.0, middle.y + 2.0).into(), 12);
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 13);
        assert!(h.state.thumbnail_rect().is_some());
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 14);
        h.state
            .pointer_motion((middle.x + 150.0, middle.y).into(), 15);
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 16);
        assert!(h.state.thumbnail_rect().is_none());
    }

    #[test]
    fn sherlock_s_button_on_the_thumbnail_hands_the_file_to_his_application() {
        use std::os::unix::fs::PermissionsExt as _;
        let Some(renderer) = renderer_or_skip() else {
            return;
        };
        let mut h = Harness::start("ask", renderer);
        // A stand-in for Sherlock's application: it writes its arguments, nothing else.
        let asked = h.dir.join("asked");
        let program = h.dir.join("sherlock-app");
        let script = format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n", asked.display());
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        h.state.set_sherlock_app_program(program);
        h.key(PRINT, KeyState::Pressed);
        h.key(PRINT, KeyState::Released);
        h.run_until("the notification", |h| !h.sent.lock().unwrap().is_empty());
        let shot = h.shots().remove(0);
        std::thread::sleep(sherlock_ui::screenshot_tool::ENTER + Duration::from_millis(50));
        let thumb = h.state.thumbnail_rect().unwrap();
        let r = sherlock_ui::screenshot_tool::Rect::new(
            thumb.loc.x,
            thumb.loc.y,
            thumb.size.w,
            thumb.size.h,
        );
        let button = sherlock_ui::screenshot_tool::thumbnail_ask(&r);
        let at = (button.x + button.w / 2.0, button.y + button.h / 2.0);
        h.state.pointer_motion(at.into(), 10);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 11);
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 12);
        assert!(h.state.thumbnail_rect().is_none());
        h.run_until("Sherlock's application", |_| {
            std::fs::read_to_string(&asked).is_ok_and(|a| a.lines().count() == 2)
        });
        let args = std::fs::read_to_string(&asked).unwrap();
        let args: Vec<&str> = args.lines().collect();
        assert_eq!(args, ["--attach", shot.to_str().unwrap()]);
    }

    #[test]
    fn shift_print_screen_takes_the_area_drawn_with_the_mouse_on_enter() {
        let Some(renderer) = renderer_or_skip() else {
            return;
        };
        let mut h = Harness::start("area", renderer);
        // Escape gives up an area.
        h.key(SHIFT, KeyState::Pressed);
        h.key(PRINT, KeyState::Pressed);
        h.key(PRINT, KeyState::Released);
        h.key(SHIFT, KeyState::Released);
        assert!(h.state.picking_area());
        h.key(ESCAPE, KeyState::Pressed);
        h.key(ESCAPE, KeyState::Released);
        assert!(!h.state.picking_area());
        // Then one drawn from (100, 100) to (300, 250).
        h.key(SHIFT, KeyState::Pressed);
        h.key(PRINT, KeyState::Pressed);
        h.key(PRINT, KeyState::Released);
        h.key(SHIFT, KeyState::Released);
        h.state.pointer_motion((100.0, 100.0).into(), 2);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 3);
        h.state.pointer_motion((300.0, 250.0).into(), 4);
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 5);
        let picked = h.state.screenshot_area().unwrap();
        assert_eq!((picked.size.w, picked.size.h), (200.0, 150.0));
        // The area stays, to adjust, until Enter takes it (lot D-35e).
        assert!(h.state.picking_area());
        h.key(ENTER, KeyState::Pressed);
        h.key(ENTER, KeyState::Released);
        assert!(!h.state.picking_area());
        h.run_until("the notification", |h| !h.sent.lock().unwrap().is_empty());
        let shots = h.shots();
        assert_eq!(shots.len(), 1, "{shots:?}");
        let image = image::open(&shots[0]).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (200, 150));
    }

    #[test]
    fn ctrl_c_in_the_tool_copies_without_writing_a_file() {
        let Some(renderer) = renderer_or_skip() else {
            return;
        };
        let mut h = Harness::start("copy", renderer);
        let open = |h: &mut Harness| {
            h.key(SHIFT, KeyState::Pressed);
            h.key(PRINT, KeyState::Pressed);
            h.key(PRINT, KeyState::Released);
            h.key(SHIFT, KeyState::Released);
            assert!(h.state.picking_area());
        };
        let ctrl_c = |h: &mut Harness| {
            h.key(CTRL, KeyState::Pressed);
            h.key(C, KeyState::Pressed);
            h.key(C, KeyState::Released);
            h.key(CTRL, KeyState::Released);
        };
        // An area drawn from (100, 100) to (300, 250), then Ctrl + C (lot D-76).
        open(&mut h);
        h.state.pointer_motion((100.0, 100.0).into(), 2);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 3);
        h.state.pointer_motion((300.0, 250.0).into(), 4);
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 5);
        ctrl_c(&mut h);
        assert!(!h.state.picking_area());
        h.run_until("the notification", |h| !h.sent.lock().unwrap().is_empty());
        h.run_until("the clipboard", |h| h.clipboard().is_some());
        let png = h.clipboard().unwrap();
        let image = image::load_from_memory(&png).unwrap();
        assert_eq!((image.width(), image.height()), (200, 150));
        let (_, summary, _) = h.sent.lock().unwrap()[0].clone();
        assert_eq!(summary, sherlock_ui::screenshot_tool::COPIED.get());
        assert!(h.shots().is_empty(), "{:?}", h.shots());
        // Its thumbnail shows; a click on it has no file to open, and it goes.
        std::thread::sleep(sherlock_ui::screenshot_tool::ENTER + Duration::from_millis(50));
        let thumb = h.state.thumbnail_rect().unwrap();
        let middle = thumb.loc + thumb.size.downscale(2.0).to_point();
        h.state.pointer_motion(middle, 6);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 7);
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 8);
        assert!(h.state.thumbnail_rect().is_none());
        // The whole screen, by Tab to « Écran entier », then Ctrl + C.
        let to_screen = |h: &mut Harness| {
            for _ in 0..2 {
                h.key(TAB, KeyState::Pressed);
                h.key(TAB, KeyState::Released);
            }
            assert_eq!(
                h.state.screenshot_options().mode,
                sherlock_ui::screenshot_tool::Mode::Screen
            );
        };
        open(&mut h);
        to_screen(&mut h);
        ctrl_c(&mut h);
        assert!(!h.state.picking_area());
        h.run_until("the second notification", |h| {
            h.sent.lock().unwrap().len() == 2
        });
        h.run_until("the screen in the clipboard", |h| {
            h.clipboard()
                .and_then(|png| image::load_from_memory(&png).ok())
                .is_some_and(|i| (i.width(), i.height()) == (800, 600))
        });
        assert!(h.shots().is_empty(), "{:?}", h.shots());
        // Enter still saves the file.
        open(&mut h);
        to_screen(&mut h);
        h.key(ENTER, KeyState::Pressed);
        h.key(ENTER, KeyState::Released);
        h.run_until("the third notification", |h| {
            h.sent.lock().unwrap().len() == 3
        });
        assert_eq!(h.shots().len(), 1);
        let (_, summary, _) = h.sent.lock().unwrap()[2].clone();
        assert_eq!(summary, sherlock_ui::screenshot::SAVED.get());
    }

    /// The tool drawn for real over the desktop of a screen of `size` pixels at `scale`, at
    /// `stage`: « area », an area drawn from a third to two thirds of the screen; « menu », the
    /// same with the options menu open; « drawing », the area being drawn, with the loupe and
    /// its size; « keys », the pointer over « Capturer », its keys in a tooltip (lot D-76). The image of the screen, as the renderer shows it, before the tool opens and
    /// with it.
    fn board(
        size: (i32, i32),
        scale: f64,
        stage: &str,
    ) -> Option<(image::RgbaImage, image::RgbaImage)> {
        use compositor::capture::Target;
        use sherlock_ui::screenshot_tool::Control;
        let renderer = software_renderer()?;
        let mut event_loop: EventLoop<'static, State> = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        let output = state.add_output(size.into(), scale);
        let dir = std::env::temp_dir().join(format!("screenshots-board-{}", std::process::id()));
        state.enable_screenshots(Settings {
            pictures: Some(dir),
            session_bus: None,
        });
        lend(&mut state, renderer);
        let target = Target::Screen(output);
        let draw = |state: &mut State| {
            let shot = state.draw_target(&target)?;
            image::RgbaImage::from_raw(shot.width, shot.height, shot.rgba)
        };
        let before = draw(&mut state)?;
        let (w, h) = (f64::from(size.0) / scale, f64::from(size.1) / scale);
        state.pointer_motion((w / 3.0, h / 3.0).into(), 1);
        state.open_screenshot_tool();
        // The screen frozen once the key's event is handled (lot D-78).
        event_loop
            .dispatch(Some(Duration::from_millis(10)), &mut state)
            .unwrap();
        assert_eq!(state.frozen_screens(), 1);
        state.pointer_button(BTN_LEFT, ButtonState::Pressed, 2);
        state.pointer_motion((w * 2.0 / 3.0, h * 2.0 / 3.0).into(), 3);
        if stage != "drawing" {
            state.pointer_button(BTN_LEFT, ButtonState::Released, 4);
        }
        if stage == "menu" {
            let button = state.screenshot_control(Control::Options).unwrap();
            let center = button.loc + button.size.downscale(2.0).to_point();
            state.pointer_motion(center, 5);
            state.pointer_button(BTN_LEFT, ButtonState::Pressed, 6);
            state.pointer_button(BTN_LEFT, ButtonState::Released, 7);
        }
        if stage == "keys" {
            let button = state.screenshot_control(Control::Capture).unwrap();
            let center = button.loc + button.size.downscale(2.0).to_point();
            state.pointer_motion(center, 5);
        }
        // Past the time of the entry; the loupe read where the pointer went.
        std::thread::sleep(Duration::from_millis(400));
        event_loop
            .dispatch(Some(Duration::ZERO), &mut state)
            .unwrap();
        Some((before, draw(&mut state)?))
    }

    #[test]
    fn the_tool_draws_at_every_size() {
        if renderer_or_skip().is_none() {
            return;
        }
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        for (size, scale, stage) in [
            ((1920, 1080), 1.0, "area"),
            ((1920, 1080), 1.0, "menu"),
            ((1920, 1080), 1.0, "drawing"),
            ((1366, 768), 1.0, "menu"),
            ((1366, 768), 1.0, "drawing"),
            ((1920, 1080), 1.0, "keys"),
            ((640, 480), 1.0, "keys"),
            ((2560, 1600), 2.0, "area"),
            ((1920, 1200), 1.5, "menu"),
        ] {
            let (before, image) = board(size, scale, stage).unwrap();
            assert_eq!(image.dimensions(), (size.0 as u32, size.1 as u32));
            let name = format!("screenshot-tool-{}x{}@{scale}-{stage}.png", size.0, size.1);
            let path = out.join(name);
            image.save(&path).unwrap();
            eprintln!("{}", path.display());
            // Dimmed around the area, as it was inside it.
            let (w, h) = (size.0 as u32, size.1 as u32);
            let lum = |p: &image::Rgba<u8>| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
            let (x, y) = (w / 10, h / 10);
            let (dim, clear) = (image.get_pixel(x, y), before.get_pixel(x, y));
            assert!(lum(dim) * 3 < lum(clear) * 2, "{dim:?} against {clear:?}");
            let (x, y) = (w / 2, h / 2);
            let (inside, clear) = (image.get_pixel(x, y), before.get_pixel(x, y));
            assert!(
                lum(inside).abs_diff(lum(clear)) <= 6,
                "{inside:?} against {clear:?}"
            );
        }
    }

    /// A Wayland client of the test's own (lot D-78): it plays the dock, an anchored surface of
    /// the top layer along the bottom, and windows; it counts what its pointer hears.
    mod client {
        use std::{
            fs::{File, OpenOptions},
            io::Write as _,
            os::{fd::AsFd, unix::net::UnixStream},
            sync::atomic::{AtomicUsize, Ordering},
        };

        use wayland_client::{
            Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
            protocol::{
                wl_buffer::WlBuffer,
                wl_compositor::WlCompositor,
                wl_pointer::{self, WlPointer},
                wl_registry,
                wl_seat::WlSeat,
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

        use smithay::reexports::wayland_server::Resource as _;

        use super::Harness;

        pub const DOCK_HEIGHT: i32 = 76;
        // Plain colors of the test's own, to tell the surfaces apart on the images.
        pub const DOCK_COLOR: [u8; 3] = [0xF4, 0xEB, 0xE3];
        pub const WINDOW_COLOR: [u8; 3] = [0x40, 0x60, 0x80];

        #[derive(Default)]
        pub struct Seen {
            globals: Vec<(u32, String, u32)>,
            configures: usize,
            /// The protocol id of the surface the pointer is on.
            pub entered: Option<u32>,
            /// Every event of the pointer: enter, leave, motion, button, axis, frame.
            pub pointer_events: usize,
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

        impl Dispatch<WlPointer, ()> for Seen {
            fn event(
                seen: &mut Self,
                _: &WlPointer,
                event: wl_pointer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                seen.pointer_events += 1;
                match event {
                    wl_pointer::Event::Enter { surface, .. } => {
                        seen.entered = Some(surface.id().protocol_id());
                    }
                    wl_pointer::Event::Leave { .. } => seen.entered = None,
                    _ => {}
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

        impl Dispatch<ZwlrLayerSurfaceV1, ()> for Seen {
            fn event(
                seen: &mut Self,
                surface: &ZwlrLayerSurfaceV1,
                event: zwlr_layer_surface_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
                    surface.ack_configure(serial);
                    seen.configures += 1;
                }
            }
        }

        delegate_noop!(Seen: WlCompositor);
        delegate_noop!(Seen: ignore WlSurface);
        delegate_noop!(Seen: ignore WlSeat);
        delegate_noop!(Seen: ignore WlShm);
        delegate_noop!(Seen: WlShmPool);
        delegate_noop!(Seen: ignore WlBuffer);
        delegate_noop!(Seen: ignore XdgToplevel);
        delegate_noop!(Seen: ZwlrLayerShellV1);

        pub struct Client {
            conn: Connection,
            queue: EventQueue<Seen>,
            registry: wl_registry::WlRegistry,
            pub seen: Seen,
            files: Vec<File>,
        }

        impl Client {
            /// Connected to the compositor of `h`, with a pointer.
            pub fn connect(h: &mut Harness) -> Self {
                h.state.share_layer_shell();
                let (server_side, client_side) = UnixStream::pair().unwrap();
                h.state.insert_client(server_side);
                let conn = Connection::from_socket(client_side).unwrap();
                let queue = conn.new_event_queue();
                let registry = conn.display().get_registry(&queue.handle(), ());
                let mut c = Self {
                    conn,
                    queue,
                    registry,
                    seen: Seen::default(),
                    files: Vec::new(),
                };
                c.run_until(h, "the globals", |c, _| !c.seen.globals.is_empty());
                let _pointer = c.bind::<WlSeat>().get_pointer(&c.queue.handle(), ());
                c.settle(h);
                c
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

            /// Runs the compositor and the client until `done`.
            pub fn run_until(
                &mut self,
                h: &mut Harness,
                what: &str,
                mut done: impl FnMut(&Self, &Harness) -> bool,
            ) {
                for _ in 0..2000 {
                    let _ = self.conn.flush();
                    h.event_loop
                        .dispatch(Some(std::time::Duration::from_millis(2)), &mut h.state)
                        .unwrap();
                    h.state.refresh();
                    if let Some(guard) = self.queue.prepare_read() {
                        let _ = guard.read();
                    }
                    let _ = self.queue.dispatch_pending(&mut self.seen);
                    if done(self, h) {
                        return;
                    }
                }
                panic!("timed out waiting for: {what}");
            }

            /// A few turns of both.
            pub fn settle(&mut self, h: &mut Harness) {
                let mut turns = 0;
                self.run_until(h, "nothing", |_, _| {
                    turns += 1;
                    turns > 30
                });
            }

            pub fn draw(&mut self, surface: &WlSurface, size: (i32, i32), color: [u8; 3]) {
                self.paint(surface, size, |_, _| color);
            }

            /// Draws `surface` of `(w, h)` pixels, each of the color `pixel` gives for it.
            pub fn paint(
                &mut self,
                surface: &WlSurface,
                (w, h): (i32, i32),
                pixel: impl Fn(i32, i32) -> [u8; 3],
            ) {
                static NEXT: AtomicUsize = AtomicUsize::new(0);
                let n = NEXT.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir()
                    .join(format!("screenshots-client-{}-{n}", std::process::id()));
                let file = OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(&path)
                    .unwrap();
                std::fs::remove_file(&path).unwrap();
                // Argb8888 is stored blue, green, red, alpha.
                let pixels: Vec<u8> = (0..w * h)
                    .flat_map(|i| {
                        let [r, g, b] = pixel(i % w, i / w);
                        [b, g, r, 255]
                    })
                    .collect();
                (&file).write_all(&pixels).unwrap();
                let qh = self.queue.handle();
                let pool = self
                    .bind::<WlShm>()
                    .create_pool(file.as_fd(), w * h * 4, &qh, ());
                let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
                surface.attach(Some(&buffer), 0, 0);
                surface.damage_buffer(0, 0, w, h);
                surface.commit();
                self.files.push(file);
            }

            /// The dock: the top layer, along the bottom of the screen of `width`.
            pub fn dock(&mut self, h: &mut Harness, width: i32) -> WlSurface {
                let qh = self.queue.handle();
                let surface = self.bind::<WlCompositor>().create_surface(&qh, ());
                let dock = self.bind::<ZwlrLayerShellV1>().get_layer_surface(
                    &surface,
                    None,
                    Layer::Top,
                    "dock".into(),
                    &qh,
                    (),
                );
                dock.set_anchor(Anchor::Bottom | Anchor::Left | Anchor::Right);
                dock.set_size(0, DOCK_HEIGHT as u32);
                let before = self.seen.configures;
                surface.commit();
                self.run_until(h, "the dock configure", |c, _| c.seen.configures > before);
                self.draw(&surface, (width, DOCK_HEIGHT), DOCK_COLOR);
                self.settle(h);
                surface
            }

            /// A window of `size`, in `WINDOW_COLOR`, once shown.
            pub fn window(&mut self, h: &mut Harness, size: (i32, i32)) -> XdgToplevel {
                self.painted_window(h, size, |_, _| WINDOW_COLOR)
            }

            /// A window of `size`, each pixel of the color `pixel` gives for it, once shown.
            pub fn painted_window(
                &mut self,
                h: &mut Harness,
                size: (i32, i32),
                pixel: impl Fn(i32, i32) -> [u8; 3],
            ) -> XdgToplevel {
                let qh = self.queue.handle();
                let surface = self.bind::<WlCompositor>().create_surface(&qh, ());
                let xdg = self.bind::<XdgWmBase>().get_xdg_surface(&surface, &qh, ());
                let toplevel = xdg.get_toplevel(&qh, ());
                let before = self.seen.configures;
                surface.commit();
                self.run_until(h, "the window configure", |c, _| c.seen.configures > before);
                self.paint(&surface, size, pixel);
                let id = surface.id().protocol_id();
                self.run_until(h, "the window shown", |_, h| {
                    h.state.space.elements().any(|w| {
                        let shown = w.geometry().size.w > 0;
                        w.toplevel()
                            .is_some_and(|t| shown && t.wl_surface().id().protocol_id() == id)
                    })
                });
                self.settle(h);
                toplevel
            }
        }
    }

    /// The color of `(x, y)` of `image` is `color`, within 3.
    fn is(image: &image::RgbaImage, (x, y): (u32, u32), color: [u8; 3]) -> bool {
        let p = image.get_pixel(x, y).0;
        (0..3).all(|i| p[i].abs_diff(color[i]) <= 3)
    }

    /// Lot D-78: the tool takes what was on the screen when it opened. The dock goes and a
    /// window opens after Shift + Print Screen: the area taken still has the dock, and not the
    /// window. Then the window moves after the tool opened again: « Écran entier » has it where
    /// it was.
    #[test]
    fn the_tool_takes_the_screen_as_it_was_when_it_opened() {
        use client::{Client, DOCK_COLOR, DOCK_HEIGHT, WINDOW_COLOR};
        let Some(renderer) = renderer_or_skip() else {
            return;
        };
        let mut h = Harness::start("frozen", renderer);
        let mut c = Client::connect(&mut h);
        let dock = c.dock(&mut h, 800);
        let open = |h: &mut Harness, c: &mut Client| {
            h.key(SHIFT, KeyState::Pressed);
            h.key(PRINT, KeyState::Pressed);
            h.key(PRINT, KeyState::Released);
            h.key(SHIFT, KeyState::Released);
            assert!(h.state.picking_area());
            c.run_until(h, "the screen frozen", |_, h| h.state.frozen_screens() == 1);
        };
        open(&mut h, &mut c);
        // The scene changes under the tool: the dock goes, a window opens.
        dock.attach(None, 0, 0);
        dock.commit();
        let _window = c.window(&mut h, (300, 200));
        let window = h.state.space.elements().next().cloned().unwrap();
        let place = h.state.space.element_geometry(&window).unwrap();
        // The tool, its area and its handles over the frozen screen: no window drawn.
        let middle = place.loc + place.size.downscale(2).to_point();
        let output = h.state.space.outputs().next().cloned().unwrap();
        let shown = h.state.draw_target(&capture::Target::Screen(output));
        let shown = shown.unwrap();
        let shown = image::RgbaImage::from_raw(shown.width, shown.height, shown.rgba).unwrap();
        let (mx, my) = (middle.x as u32, middle.y as u32);
        assert!(
            !is(&shown, (mx, my), WINDOW_COLOR),
            "{:?}",
            shown.get_pixel(mx, my)
        );
        // The area from (10, 10) to (790, 590), taken with Enter.
        h.state.pointer_motion((10.0, 10.0).into(), 2);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 3);
        h.state.pointer_motion((790.0, 590.0).into(), 4);
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 5);
        h.key(ENTER, KeyState::Pressed);
        h.key(ENTER, KeyState::Released);
        c.run_until(&mut h, "the area written", |_, h| {
            !h.sent.lock().unwrap().is_empty()
        });
        let shots = h.shots();
        let area = image::open(&shots[0]).unwrap().to_rgba8();
        assert_eq!(area.dimensions(), (780, 580));
        // The dock, gone since, is there; the window, opened since, is not.
        let dock_y = (600 - DOCK_HEIGHT / 2 - 10) as u32;
        assert!(
            is(&area, (390, dock_y), DOCK_COLOR),
            "{:?}",
            area.get_pixel(390, dock_y)
        );
        let (ax, ay) = (mx - 10, my - 10);
        assert!(
            !is(&area, (ax, ay), WINDOW_COLOR),
            "{:?}",
            area.get_pixel(ax, ay)
        );
        // The textures of the frozen screen went with the tool.
        assert_eq!(h.state.frozen_screens(), 0);

        // The window shown (its opening runs from its first frame, which the test draws), the
        // tool opens again; then the window moves to the top left.
        let output = h.state.space.outputs().next().cloned().unwrap();
        h.state.draw_target(&capture::Target::Screen(output));
        std::thread::sleep(sherlock_ui::motion::WINDOW_OPEN + Duration::from_millis(100));
        open(&mut h, &mut c);
        h.state.space.map_element(window.clone(), (0, 0), false);
        c.settle(&mut h);
        let moved = h.state.space.element_geometry(&window).unwrap();
        assert!(!moved.contains(middle), "{moved:?}");
        // « Écran entier », by Tab, taken with Enter.
        for _ in 0..2 {
            h.key(TAB, KeyState::Pressed);
            h.key(TAB, KeyState::Released);
        }
        h.key(ENTER, KeyState::Pressed);
        h.key(ENTER, KeyState::Released);
        c.run_until(&mut h, "the screen written", |_, h| {
            h.sent.lock().unwrap().len() == 2
        });
        let shots = h.shots();
        assert_eq!(shots.len(), 2, "{shots:?}");
        let screens: Vec<_> = shots
            .iter()
            .map(|s| image::open(s).unwrap().to_rgba8())
            .filter(|i| i.dimensions() == (800, 600))
            .collect();
        assert_eq!(screens.len(), 1);
        let screen = &screens[0];
        // The window where it was when the tool opened, not where it went.
        assert!(
            is(screen, (mx, my), WINDOW_COLOR),
            "{:?}",
            screen.get_pixel(mx, my)
        );
        let inside = moved.loc + moved.size.downscale(2).to_point();
        let (ix, iy) = (inside.x as u32, inside.y as u32);
        assert!(
            !is(screen, (ix, iy), WINDOW_COLOR),
            "{:?}",
            screen.get_pixel(ix, iy)
        );
    }

    /// `taken` is `expected`, pixel for pixel (within 2 a channel), or the first pixel that is
    /// not.
    fn same_pixels(taken: &image::RgbaImage, expected: &capture::Image) -> Result<(), String> {
        let size = (expected.width, expected.height);
        if taken.dimensions() != size {
            return Err(format!("{:?} taken, {size:?} expected", taken.dimensions()));
        }
        let row = expected.width as usize;
        let differs = (taken.as_raw().chunks(4))
            .zip(expected.rgba.chunks(4))
            .position(|(a, b)| (0..4).any(|i| a[i].abs_diff(b[i]) > 2));
        match differs {
            Some(i) => Err(format!("first different pixel at {:?}", (i % row, i / row))),
            None => Ok(()),
        }
    }

    /// Lot Q-309: an area taken with Ctrl + C or with Enter is the pixels the tool outlined,
    /// nothing above, below or beside: on a screen right of the first and lower, at 1, 1.25,
    /// 1.5 and 2, and on the first screen. Under the area, a window of a pattern of its own;
    /// the area high on the screen, so that the same area counted from the bottom shows
    /// something else. Each image is compared with the screen as drawn just before the tool
    /// opened, cut where the area's corners fall.
    #[test]
    fn the_area_taken_is_the_area_outlined_at_every_scale_and_place() {
        use client::Client;
        use smithay::utils::{Logical, Point, Rectangle};
        // The screen the area is on (0, the first, at 1; 1, the second) and the second's scale.
        for (on, scale) in [(0, 1.25), (1, 1.0), (1, 1.25), (1, 1.5), (1, 2.0)] {
            let Some(renderer) = renderer_or_skip() else {
                return;
            };
            let case = format!("screen {on}, second at {scale}");
            let mut h = Harness::start(&format!("exact-{on}-{scale}"), renderer);
            let size = ((800.0 * scale) as i32, (600.0 * scale) as i32);
            let second = h.state.add_output(size.into(), scale);
            h.state.space.map_output(&second, (800, 240));
            let output = match on {
                0 => (h.state.space.outputs())
                    .find(|o| **o != second)
                    .cloned()
                    .unwrap(),
                _ => second.clone(),
            };
            let place = h.state.space.output_geometry(&output).unwrap().loc;
            let s = output.current_scale().fractional_scale();
            let at = |x: f64, y: f64| -> Point<f64, Logical> {
                (f64::from(place.x) + x, f64::from(place.y) + y).into()
            };
            // A window whose pixels are told apart by their place, under the area's bottom.
            let mut c = Client::connect(&mut h);
            let _window = c.painted_window(&mut h, (420, 300), |x, y| {
                [
                    (x % 256) as u8,
                    (y % 256) as u8,
                    ((x / 7 + y / 5) % 2 * 255) as u8,
                ]
            });
            let window = h.state.space.elements().next().cloned().unwrap();
            let window_at = (place.x + 120, place.y + 140);
            h.state.space.map_element(window, window_at, false);
            h.state.pointer_motion(at(700.0, 40.0), 1);
            h.state
                .draw_target(&capture::Target::Screen(output.clone()));
            std::thread::sleep(sherlock_ui::motion::WINDOW_OPEN + Duration::from_millis(100));
            c.settle(&mut h);
            // Drawn from the bottom right to the top left, its edges between pixels.
            let (x0, y0, x1, y1) = (91.3, 70.6, 471.7, 290.2);
            let px = |v: f64| (v * s).round() as i32;
            let expected = Rectangle::new(
                (px(x0), px(y0)).into(),
                (px(x1) - px(x0), px(y1) - px(y0)).into(),
            );
            // The screen as it shows, then the area drawn over it frozen, then `keys`.
            let take = |h: &mut Harness, c: &mut Client, keys: &[u32]| {
                h.state.pointer_motion(at(700.0, 40.0), 2);
                c.settle(h);
                let target = capture::Target::Screen(output.clone());
                let whole = h.state.draw_target(&target).unwrap();
                h.key(SHIFT, KeyState::Pressed);
                h.key(PRINT, KeyState::Pressed);
                h.key(PRINT, KeyState::Released);
                h.key(SHIFT, KeyState::Released);
                c.run_until(h, "the screens frozen", |_, h| {
                    h.state.frozen_screens() == 2
                });
                h.state.pointer_motion(at(x1, y1), 3);
                h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 4);
                h.state.pointer_motion(at(x0, y0), 5);
                h.state.pointer_button(BTN_LEFT, ButtonState::Released, 6);
                assert_eq!(h.state.screenshot_area_pixels(), Some(expected), "{case}");
                let sent = h.sent.lock().unwrap().len();
                for &key in keys {
                    h.key(key, KeyState::Pressed);
                }
                for &key in keys.iter().rev() {
                    h.key(key, KeyState::Released);
                }
                c.run_until(h, "the image taken", |_, h| {
                    h.sent.lock().unwrap().len() > sent
                });
                whole.crop(expected).unwrap()
            };
            // Ctrl + C: into the clipboard.
            let selected = take(&mut h, &mut c, &[CTRL, C]);
            h.run_until("the clipboard", |h| h.clipboard().is_some());
            let copied = image::load_from_memory(&h.clipboard().unwrap())
                .unwrap()
                .to_rgba8();
            same_pixels(&copied, &selected).unwrap_or_else(|e| panic!("Ctrl + C, {case}: {e}"));
            // Enter: into a file, the thumbnail of the first one in its corner by then.
            std::thread::sleep(sherlock_ui::screenshot_tool::ENTER + Duration::from_millis(50));
            let selected = take(&mut h, &mut c, &[ENTER]);
            let shots = h.shots();
            assert_eq!(shots.len(), 1, "{shots:?}");
            let saved = image::open(&shots[0]).unwrap().to_rgba8();
            same_pixels(&saved, &selected).unwrap_or_else(|e| panic!("Enter, {case}: {e}"));
            assert_eq!(saved, copied, "{case}");
        }
    }

    /// Lot D-78: while the tool is open, the dock hears nothing of the pointer, not even that
    /// it left: it hides on `wl_pointer.leave` only (`hide.pointer_out`), so it stays revealed.
    /// A click that takes the screen goes to no client, nor its release once the tool is
    /// gone. Once the tool has gone, the pointer is the clients' again.
    #[test]
    fn the_dock_stays_as_it_was_while_the_tool_is_open() {
        use client::Client;
        use wayland_client::Proxy as _;
        let Some(renderer) = renderer_or_skip() else {
            return;
        };
        let mut h = Harness::start("dock", renderer);
        let mut c = Client::connect(&mut h);
        let dock = c.dock(&mut h, 800);
        h.state.pointer_motion((400.0, 570.0).into(), 1);
        c.run_until(&mut h, "the pointer on the dock", |c, _| {
            c.seen.entered == Some(dock.id().protocol_id())
        });
        c.settle(&mut h);
        let heard = c.seen.pointer_events;
        // The tool opens; the pointer goes up the screen and draws an area there.
        h.key(SHIFT, KeyState::Pressed);
        h.key(PRINT, KeyState::Pressed);
        h.key(PRINT, KeyState::Released);
        h.key(SHIFT, KeyState::Released);
        c.run_until(&mut h, "the screen frozen", |_, h| {
            h.state.frozen_screens() == 1
        });
        h.state.pointer_motion((300.0, 100.0).into(), 2);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 3);
        h.state.pointer_motion((500.0, 300.0).into(), 4);
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 5);
        c.settle(&mut h);
        assert!(h.state.screenshot_area().is_some());
        assert_eq!(c.seen.entered, Some(dock.id().protocol_id()));
        assert_eq!(c.seen.pointer_events, heard, "the dock heard the pointer");
        // « Écran entier », taken by a press over the dock: neither it nor its release reaches
        // the dock.
        for _ in 0..2 {
            h.key(TAB, KeyState::Pressed);
            h.key(TAB, KeyState::Released);
        }
        h.state.pointer_motion((400.0, 570.0).into(), 6);
        h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 7);
        c.run_until(&mut h, "the screen taken", |_, h| !h.state.picking_area());
        h.state.pointer_button(BTN_LEFT, ButtonState::Released, 8);
        c.run_until(&mut h, "the notification", |_, h| {
            !h.sent.lock().unwrap().is_empty()
        });
        c.settle(&mut h);
        assert_eq!(c.seen.pointer_events, heard, "the dock heard the click");
        // The tool gone, the pointer leaving the dock is heard.
        h.state.pointer_motion((400.0, 100.0).into(), 9);
        c.run_until(&mut h, "the pointer off the dock", |c, _| {
            c.seen.entered.is_none()
        });
    }

    /// Lot D-78: how long the freeze takes on a 4K screen (3840 × 2160) with six windows and
    /// the dock, and the read back of an area, on the GPU of the machine when there is one
    /// (else Mesa's software renderer): `cargo test --release -p compositor --test screenshots
    /// -- --ignored --nocapture bench_freeze`.
    #[test]
    #[ignore = "a measure, not a check"]
    fn bench_freeze_at_4k() {
        use client::Client;
        let hardware = EGLDevice::enumerate().ok().and_then(|mut devices| {
            devices.find(|d| {
                !d.extensions()
                    .iter()
                    .any(|e| e == "EGL_MESA_device_software")
                    && d.try_get_render_node().ok().flatten().is_some()
            })
        });
        eprintln!(
            "device: {:?}",
            hardware.as_ref().map(|d| d.try_get_render_node())
        );
        let renderer = match hardware {
            Some(device) => {
                // SAFETY: the only EGL display of this test.
                let display = unsafe { EGLDisplay::new(device) }.unwrap();
                let context = EGLContext::new(&display).unwrap();
                // SAFETY: the context was just created and is used by this thread only.
                unsafe { GlesRenderer::new(context) }.unwrap()
            }
            None => software_renderer().unwrap(),
        };
        let event_loop = EventLoop::try_new().unwrap();
        let dir = std::env::temp_dir().join(format!("screenshots-bench-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sent = Sent::default();
        let bus = bus(&dir, sent.clone());
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((3840, 2160).into(), 1.0);
        lend(&mut state, renderer);
        state.enable_screenshots(Settings {
            pictures: Some(dir.join("pictures")),
            session_bus: Some(bus.address.clone()),
        });
        let mut h = Harness {
            event_loop,
            state,
            dir,
            sent,
            _bus: bus,
        };
        let mut c = Client::connect(&mut h);
        let _dock = c.dock(&mut h, 3840);
        let _windows: Vec<_> = (0..6)
            .map(|i| c.window(&mut h, (1200 + 200 * i, 900 + 100 * i)))
            .collect();
        let output = h.state.space.outputs().next().cloned().unwrap();
        for _ in 0..3 {
            h.state
                .draw_target(&capture::Target::Screen(output.clone()));
        }
        std::thread::sleep(sherlock_ui::motion::WINDOW_OPEN + Duration::from_millis(100));
        for round in 0..5 {
            h.state.pointer_motion((1000.0, 800.0).into(), 1);
            h.state.open_screenshot_tool();
            let start = Instant::now();
            h.event_loop
                .dispatch(Some(Duration::ZERO), &mut h.state)
                .unwrap();
            let freeze = start.elapsed();
            assert_eq!(h.state.frozen_screens(), 1);
            h.state.pointer_button(BTN_LEFT, ButtonState::Pressed, 2);
            h.state.pointer_motion((2000.0, 1500.0).into(), 3);
            h.state.pointer_button(BTN_LEFT, ButtonState::Released, 4);
            let start = Instant::now();
            h.key(ENTER, KeyState::Pressed);
            h.key(ENTER, KeyState::Released);
            h.event_loop
                .dispatch(Some(Duration::ZERO), &mut h.state)
                .unwrap();
            let area = start.elapsed();
            eprintln!("round {round}: freeze {freeze:?}, area of 1000 × 700 read back {area:?}");
            h.run_until("the notification", |h| h.sent.lock().unwrap().len() > round);
        }
    }
}
