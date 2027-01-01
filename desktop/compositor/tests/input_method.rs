//! Input methods (lot Q-333), without a screen: an application with a text field and an input
//! method, each a Wayland client on its own socket pair.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        fs::{File, OpenOptions},
        io::Write as _,
        os::{fd::AsFd, unix::net::UnixStream},
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };

    use compositor::{State, lock::Programs};
    use smithay::{
        backend::input::KeyState,
        desktop::{PopupKind, PopupManager},
        input::keyboard::{Keycode, xkb},
        reexports::calloop::EventLoop,
        wayland::seat::WaylandFocus as _,
    };
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
        protocol::{
            wl_buffer::WlBuffer,
            wl_compositor::WlCompositor,
            wl_keyboard::{self, WlKeyboard},
            wl_registry,
            wl_seat::WlSeat,
            wl_shm::Format,
            wl_shm::WlShm,
            wl_shm_pool::WlShmPool,
            wl_surface::WlSurface,
        },
    };
    use wayland_protocols::{
        wp::text_input::zv3::client::{
            zwp_text_input_manager_v3::ZwpTextInputManagerV3,
            zwp_text_input_v3::{self, ZwpTextInputV3},
        },
        xdg::shell::client::{
            xdg_surface::{self, XdgSurface},
            xdg_toplevel::XdgToplevel,
            xdg_wm_base::{self, XdgWmBase},
        },
    };
    use wayland_protocols_misc::{
        zwp_input_method_v2::client::{
            zwp_input_method_keyboard_grab_v2::{self, ZwpInputMethodKeyboardGrabV2},
            zwp_input_method_manager_v2::ZwpInputMethodManagerV2,
            zwp_input_method_v2::{self, ZwpInputMethodV2},
            zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2,
        },
        zwp_virtual_keyboard_v1::client::{
            zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
            zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
        },
    };

    const KEY_A: u32 = 30;
    const BUDGET: Duration = Duration::from_secs(15);

    #[derive(Default)]
    struct Seen {
        globals: Vec<(u32, String, u32)>,
        configured: bool,
        /// Keys the application got, evdev codes, pressed ones.
        keys: Vec<u32>,
        /// The text field: has an input method, text it was given.
        entered: bool,
        text: String,
        /// The input method: active, how many states it got, keys it grabbed.
        active: bool,
        done: u32,
        grabbed: Vec<u32>,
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
            object: &XdgWmBase,
            event: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = event {
                object.pong(serial);
            }
        }
    }

    impl Dispatch<XdgSurface, ()> for Seen {
        fn event(
            seen: &mut Self,
            object: &XdgSurface,
            event: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = event {
                object.ack_configure(serial);
                seen.configured = true;
            }
        }
    }

    impl Dispatch<WlKeyboard, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &WlKeyboard,
            event: wl_keyboard::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_keyboard::Event::Key { key, state, .. } = event
                && state == WEnum::Value(wl_keyboard::KeyState::Pressed)
            {
                seen.keys.push(key);
            }
        }
    }

    impl Dispatch<ZwpTextInputV3, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &ZwpTextInputV3,
            event: zwp_text_input_v3::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                zwp_text_input_v3::Event::Enter { .. } => seen.entered = true,
                zwp_text_input_v3::Event::Leave { .. } => seen.entered = false,
                zwp_text_input_v3::Event::CommitString { text } => {
                    seen.text.push_str(&text.unwrap_or_default());
                }
                _ => {}
            }
        }
    }

    impl Dispatch<ZwpInputMethodV2, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &ZwpInputMethodV2,
            event: zwp_input_method_v2::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                zwp_input_method_v2::Event::Activate => seen.active = true,
                zwp_input_method_v2::Event::Deactivate => seen.active = false,
                zwp_input_method_v2::Event::Done => seen.done += 1,
                _ => {}
            }
        }
    }

    impl Dispatch<ZwpInputMethodKeyboardGrabV2, ()> for Seen {
        fn event(
            seen: &mut Self,
            _: &ZwpInputMethodKeyboardGrabV2,
            event: zwp_input_method_keyboard_grab_v2::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let zwp_input_method_keyboard_grab_v2::Event::Key { key, state, .. } = event
                && state == WEnum::Value(wl_keyboard::KeyState::Pressed)
            {
                seen.grabbed.push(key);
            }
        }
    }

    delegate_noop!(Seen: WlCompositor);
    delegate_noop!(Seen: ignore WlSeat);
    delegate_noop!(Seen: ignore WlSurface);
    delegate_noop!(Seen: ignore WlShm);
    delegate_noop!(Seen: WlShmPool);
    delegate_noop!(Seen: ignore WlBuffer);
    delegate_noop!(Seen: ignore XdgToplevel);
    delegate_noop!(Seen: ZwpTextInputManagerV3);
    delegate_noop!(Seen: ZwpInputMethodManagerV2);
    delegate_noop!(Seen: ignore ZwpInputPopupSurfaceV2);
    delegate_noop!(Seen: ZwpVirtualKeyboardManagerV1);
    delegate_noop!(Seen: ZwpVirtualKeyboardV1);

    struct Peer {
        conn: Connection,
        queue: EventQueue<Seen>,
        registry: wl_registry::WlRegistry,
        seen: Seen,
        files: Vec<File>,
    }

    impl Peer {
        fn new(stream: UnixStream) -> Self {
            let conn = Connection::from_socket(stream).unwrap();
            let queue = conn.new_event_queue();
            let registry = conn.display().get_registry(&queue.handle(), ());
            Self {
                conn,
                queue,
                registry,
                seen: Seen::default(),
                files: Vec::new(),
            }
        }

        fn sees(&self, interface: &str) -> bool {
            self.seen.globals.iter().any(|g| g.1 == interface)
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

        /// Gives `surface` a picture of `w` by `h`.
        fn draw(&mut self, surface: &WlSurface, w: i32, h: i32) {
            let file = shm_file(&vec![255; (w * h * 4) as usize]);
            let qh = self.queue.handle();
            let pool = self
                .bind::<WlShm>()
                .create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            self.files.push(file);
        }

        fn pump(&mut self) {
            let _ = self.conn.flush();
            if let Some(guard) = self.queue.prepare_read() {
                let _ = guard.read();
            }
            self.queue.dispatch_pending(&mut self.seen).unwrap();
        }
    }

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        app: Peer,
        ime: Peer,
        field: ZwpTextInputV3,
        method: ZwpInputMethodV2,
    }

    impl Harness {
        /// A window with a text field that has the keyboard, and an input method, active.
        fn start() -> Self {
            let event_loop = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((800, 600).into(), 1.0);
            state.set_lock_programs(Programs {
                client: Vec::new(),
                rescue: None,
                swaylock: None,
            });
            let (server, client) = UnixStream::pair().unwrap();
            state.insert_client(server);
            let app = Peer::new(client);
            let (server, client) = UnixStream::pair().unwrap();
            state.insert_input_method(server);
            let ime = Peer::new(client);
            // Both objects are made once the globals are known.
            let (mut event_loop, mut state, mut app, mut ime) = (event_loop, state, app, ime);
            let deadline = Instant::now() + BUDGET;
            while app.seen.globals.is_empty() || ime.seen.globals.is_empty() {
                assert!(Instant::now() < deadline, "no globals");
                turn(&mut event_loop, &mut state, &mut app, &mut ime);
            }
            let (qa, qi) = (app.queue.handle(), ime.queue.handle());
            let seat = app.bind::<WlSeat>();
            seat.get_keyboard(&qa, ());
            let field = app
                .bind::<ZwpTextInputManagerV3>()
                .get_text_input(&seat, &qa, ());
            let method = ime.bind::<ZwpInputMethodManagerV2>().get_input_method(
                &ime.bind::<WlSeat>(),
                &qi,
                (),
            );
            let mut h = Self {
                event_loop,
                state,
                app,
                ime,
                field,
                method,
            };

            let surface = h.app.bind::<WlCompositor>().create_surface(&qa, ());
            h.app
                .bind::<XdgWmBase>()
                .get_xdg_surface(&surface, &qa, ())
                .get_toplevel(&qa, ());
            surface.commit();
            h.wait("the configure", |h| h.app.seen.configured);
            h.app.draw(&surface, 400, 300);
            h.wait("the input method", |h| h.app.seen.entered);
            h.enable();
            h.wait("the activation", |h| h.ime.seen.active);
            h
        }

        fn enable(&self) {
            self.field.enable();
            self.field.set_cursor_rectangle(20, 30, 2, 16);
            self.field.commit();
        }

        fn pump(&mut self) {
            turn(
                &mut self.event_loop,
                &mut self.state,
                &mut self.app,
                &mut self.ime,
            );
        }

        fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
            let deadline = Instant::now() + BUDGET;
            while !done(self) {
                assert!(Instant::now() < deadline, "timed out waiting for: {what}");
                self.pump();
            }
        }

        /// Long enough for what must not come to come.
        fn settle(&mut self) {
            for _ in 0..40 {
                self.pump();
            }
        }

        fn press_a(&mut self) {
            for state in [KeyState::Pressed, KeyState::Released] {
                self.state.keyboard_key(Keycode::new(KEY_A + 8), state, 1);
            }
        }

        fn grab(&mut self) -> ZwpInputMethodKeyboardGrabV2 {
            let grab = self.method.grab_keyboard(&self.ime.queue.handle(), ());
            self.settle();
            grab
        }

        fn virtual_keyboard(&mut self) -> ZwpVirtualKeyboardV1 {
            let keyboard = self
                .ime
                .bind::<ZwpVirtualKeyboardManagerV1>()
                .create_virtual_keyboard(&self.ime.bind::<WlSeat>(), &self.ime.queue.handle(), ());
            let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
            let keymap = xkb::Keymap::new_from_names(
                &context,
                "",
                "",
                "us",
                "",
                None,
                xkb::KEYMAP_COMPILE_NO_FLAGS,
            )
            .unwrap();
            let mut text = keymap
                .get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1)
                .into_bytes();
            text.push(0);
            let file = shm_file(&text);
            keyboard.keymap(1, file.as_fd(), text.len() as u32);
            self.ime.files.push(file);
            keyboard
        }

        /// Where the candidates are, from the corner of the window.
        fn candidates(&self) -> Option<(i32, i32)> {
            let window = self.state.space.elements().next()?;
            let surface = window.wl_surface()?;
            PopupManager::popups_for_surface(&surface).find_map(|(popup, place)| {
                matches!(popup, PopupKind::InputMethod(_)).then_some((place.x, place.y))
            })
        }
    }

    fn turn(
        event_loop: &mut EventLoop<'static, State>,
        state: &mut State,
        app: &mut Peer,
        ime: &mut Peer,
    ) {
        let _ = (app.conn.flush(), ime.conn.flush());
        event_loop
            .dispatch(Some(Duration::from_millis(5)), state)
            .unwrap();
        state.refresh();
        app.pump();
        ime.pump();
    }

    fn shm_file(content: &[u8]) -> File {
        // The tests run side by side: one name each.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("input-method-{}-{n}", std::process::id()));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file.write_all(content).unwrap();
        file
    }

    #[test]
    fn an_application_cannot_read_the_keys_nor_type() {
        let h = Harness::start();
        assert!(h.app.sees("zwp_text_input_manager_v3"));
        for global in [
            "zwp_input_method_manager_v2",
            "zwp_virtual_keyboard_manager_v1",
        ] {
            assert!(!h.app.sees(global), "an application sees {global}");
            assert!(h.ime.sees(global), "the input method does not see {global}");
        }
    }

    #[test]
    fn the_input_method_reads_the_keys_and_gives_the_text() {
        let mut h = Harness::start();
        let grab = h.grab();
        h.press_a();
        h.wait("the grabbed key", |h| h.ime.seen.grabbed == [KEY_A]);
        h.method.commit_string("\u{65e5}\u{672c}".into());
        h.method.commit(h.ime.seen.done);
        h.wait("the text", |h| h.app.seen.text == "\u{65e5}\u{672c}");
        assert!(h.app.seen.keys.is_empty(), "the key went to both");
        // Released: the keys are the application's again.
        grab.release();
        h.settle();
        h.press_a();
        h.wait("the key", |h| h.app.seen.keys == [KEY_A]);
        assert_eq!(h.ime.seen.grabbed, [KEY_A]);
    }

    #[test]
    fn a_locked_session_gives_it_no_key_and_lets_it_type_nothing() {
        let mut h = Harness::start();
        let _grab = h.grab();
        let keyboard = h.virtual_keyboard();
        keyboard.key(1, KEY_A, 1);
        keyboard.key(2, KEY_A, 0);
        h.wait("the typed key", |h| h.app.seen.keys == [KEY_A]);

        h.state.lock_session();
        h.settle();
        assert!(!h.app.seen.entered, "the field kept its input method");
        // Asked again once locked, as a program that wants the password would.
        let _again = h.grab();
        h.press_a();
        keyboard.key(3, KEY_A, 1);
        keyboard.key(4, KEY_A, 0);
        h.settle();
        assert!(
            h.ime.seen.grabbed.is_empty(),
            "a key typed while locked was read"
        );
        assert_eq!(h.app.seen.keys, [KEY_A]);
    }

    #[test]
    fn the_candidates_follow_the_text_cursor() {
        let mut h = Harness::start();
        let qh = h.ime.queue.handle();
        let surface = h.ime.bind::<WlCompositor>().create_surface(&qh, ());
        h.method.get_input_popup_surface(&surface, &qh, ());
        h.ime.draw(&surface, 120, 40);
        h.wait("the candidates under the cursor", |h| {
            h.candidates() == Some((20, 46))
        });
        h.field.set_cursor_rectangle(60, 100, 2, 16);
        h.field.commit();
        h.wait("the candidates moved", |h| {
            h.candidates() == Some((60, 116))
        });
        // The field loses its input: the candidates go.
        h.field.disable();
        h.field.commit();
        h.wait("no candidates", |h| h.candidates().is_none());
    }

    #[test]
    fn a_wrong_value_does_not_end_the_session() {
        let mut h = Harness::start();
        let id = h.field.id();
        // `set_content_type` with values the protocol does not have.
        let request = zwp_text_input_v3::Request::SetContentType {
            hint: WEnum::Unknown(0x8000_0000),
            purpose: WEnum::Unknown(999),
        };
        h.app.conn.send_request(&h.field, request, None).unwrap();
        h.field.commit();
        h.settle();
        assert!(h.app.conn.protocol_error().is_none(), "{id}");
        h.method.commit_string("ok".into());
        h.method.commit(h.ime.seen.done);
        h.wait("the text", |h| h.app.seen.text == "ok");
    }
}
