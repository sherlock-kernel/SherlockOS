//! Steam's install dialog and a paused download's « Resume », answered without showing Steam
//! (issues #897 and #913, `src/steam_install.rs`). A fake Steam draws its buttons as the real
//! client does (measured on it: a gradient « Install » beside a grey « Cancel », a gradient
//! « Resume » on a game's page) and, like it, takes no Return: only a click inside the button
//! does something. The compositor runs in the game mode, with a real XWayland.
//!
//! A test binary of its own: it sets the process's mode and runtime folder, which the other tests
//! must not see.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        path::{Path, PathBuf},
        rc::Rc,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    use compositor::{
        State,
        steam_install::{self, Mark},
    };
    use smithay::{desktop::Window, reexports::calloop::EventLoop};
    use x11rb::{
        connection::Connection,
        protocol::{
            Event,
            xproto::{
                AtomEnum, ChangeGCAux, ConnectionExt, CreateGCAux, CreateWindowAux, EventMask,
                PropMode, Rectangle as XRect, Window as XWindow, WindowClass,
            },
        },
        rust_connection::RustConnection,
        wrapper::ConnectionExt as _,
    };

    const STEP_BUDGET: Duration = Duration::from_secs(15);
    const XWAYLAND_STARTUP_BUDGET: Duration = Duration::from_secs(120);

    /// Steam's colours, as measured on its client (`src/steam_click.rs`).
    const PAGE: (u8, u8, u8) = (27, 40, 56);
    const DIALOG: (u8, u8, u8) = (37, 40, 46);
    const CANCEL: (u8, u8, u8) = (61, 68, 80);
    const TEXT: (u8, u8, u8) = (255, 255, 255);
    const FROM: (f32, f32, f32) = (57.0, 153.0, 236.0);
    const TO: (f32, f32, f32) = (35.0, 94.0, 207.0);

    /// The dialog's buttons, in its window or in the library's: (x, y, w, h).
    const INSTALL: (i16, i16, u16, u16) = (200, 320, 180, 32);
    const CANCEL_AT: (i16, i16, u16, u16) = (394, 320, 180, 32);
    /// A game's page's « Resume ».
    const RESUME: (i16, i16, u16, u16) = (60, 300, 160, 45);

    /// What the test asks of the fake Steam.
    enum Ask {
        /// Its install dialog as a window of its own; whether a click on « Install » closes it.
        Dialog(bool),
        /// Its library window (titled `Steam`, hidden in the game mode).
        Library,
        /// The install dialog drawn inside the library.
        Modal,
        /// A game's page with « Resume » in the library.
        Page,
        /// Closes the dialog of its own.
        Close,
    }

    /// What the fake Steam tells the test.
    #[derive(Debug, PartialEq, Eq)]
    enum Got {
        Key,
        /// A click, and whether it was on the button drawn.
        Click(bool),
    }

    /// What a window of the fake Steam draws.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Drawn {
        Dialog,
        Page,
        PageResume,
        PageModal,
    }

    fn pixel((r, g, b): (u8, u8, u8)) -> u32 {
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
    }

    fn fill(conn: &RustConnection, window: XWindow, gc: u32, colour: (u8, u8, u8), r: XRect) {
        conn.change_gc(gc, &ChangeGCAux::new().foreground(pixel(colour)))
            .unwrap();
        conn.poly_fill_rectangle(window, gc, &[r]).unwrap();
    }

    fn rect((x, y, width, height): (i16, i16, u16, u16)) -> XRect {
        XRect {
            x,
            y,
            width,
            height,
        }
    }

    /// Steam's primary button: its gradient, column by column, and a text in its middle.
    fn primary(
        conn: &RustConnection,
        window: XWindow,
        gc: u32,
        (x, y, w, h): (i16, i16, u16, u16),
    ) {
        for column in 0..w {
            let t = f32::from(column) / f32::from(w);
            let mix = |a: f32, b: f32| (a + (b - a) * t).round() as u8;
            let colour = (mix(FROM.0, TO.0), mix(FROM.1, TO.1), mix(FROM.2, TO.2));
            let at = x + i16::try_from(column).unwrap();
            fill(conn, window, gc, colour, rect((at, y, 1, h)));
        }
        let text = (x + i16::try_from(w / 3).unwrap(), y + 10, w / 3, h - 20);
        fill(conn, window, gc, TEXT, rect(text));
    }

    fn draw(conn: &RustConnection, window: XWindow, gc: u32, drawn: Drawn) {
        let whole = rect((0, 0, 1000, 700));
        match drawn {
            Drawn::Dialog => {
                fill(conn, window, gc, DIALOG, whole);
                primary(conn, window, gc, INSTALL);
                fill(conn, window, gc, CANCEL, rect(CANCEL_AT));
            }
            Drawn::Page => fill(conn, window, gc, PAGE, whole),
            Drawn::PageResume => {
                fill(conn, window, gc, PAGE, whole);
                primary(conn, window, gc, RESUME);
            }
            Drawn::PageModal => {
                fill(conn, window, gc, (7, 8, 9), whole);
                fill(conn, window, gc, DIALOG, rect((150, 100, 500, 300)));
                primary(conn, window, gc, INSTALL);
                fill(conn, window, gc, CANCEL, rect(CANCEL_AT));
            }
        }
        conn.flush().unwrap();
    }

    fn inside((x, y, w, h): (i16, i16, u16, u16), at: (i16, i16)) -> bool {
        at.0 >= x && at.0 < x + w as i16 && at.1 >= y && at.1 < y + h as i16
    }

    fn window(conn: &RustConnection, screen: usize, title: &[u8], (w, h): (u16, u16)) -> XWindow {
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id().unwrap();
        let aux = CreateWindowAux::new()
            .background_pixel(pixel(PAGE))
            .event_mask(EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::KEY_PRESS);
        conn.create_window(
            0,
            window,
            root,
            0,
            0,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &aux,
        )
        .unwrap();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"steamwebhelper\0steam\0",
        )
        .unwrap();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title,
        )
        .unwrap();
        conn.map_window(window).unwrap();
        conn.flush().unwrap();
        window
    }

    /// A fake Steam: its dialog of its own and its library, drawn as Steam draws them, reporting
    /// every key and click, and answering only a click inside the button drawn.
    fn steam(display: u32, asks: mpsc::Receiver<Ask>, got: mpsc::Sender<Got>) {
        let (conn, screen) = RustConnection::connect(Some(&format!(":{display}"))).unwrap();
        let root = conn.setup().roots[screen].root;
        let gc = conn.generate_id().unwrap();
        conn.create_gc(gc, root, &CreateGCAux::new()).unwrap();
        let mut dialog: Option<(XWindow, bool)> = None;
        let mut library: Option<(XWindow, Drawn)> = None;
        loop {
            while let Some(event) = conn.poll_for_event().unwrap() {
                match event {
                    Event::Expose(e) => {
                        if let Some((w, _)) = dialog.filter(|(w, _)| *w == e.window) {
                            draw(&conn, w, gc, Drawn::Dialog);
                        }
                        if let Some((w, drawn)) = library.filter(|(w, _)| *w == e.window) {
                            draw(&conn, w, gc, drawn);
                        }
                    }
                    Event::KeyPress(_) => got.send(Got::Key).unwrap(),
                    Event::ButtonPress(e) => {
                        let at = (e.event_x, e.event_y);
                        if let Some((w, closes)) = dialog.filter(|(w, _)| *w == e.event) {
                            let hit = inside(INSTALL, at);
                            got.send(Got::Click(hit)).unwrap();
                            if hit && closes {
                                conn.destroy_window(w).unwrap();
                                conn.flush().unwrap();
                                dialog = None;
                            }
                        }
                        if let Some((w, drawn)) = library.filter(|(w, _)| *w == e.event) {
                            let button = match drawn {
                                Drawn::PageModal => INSTALL,
                                _ => RESUME,
                            };
                            let hit = inside(button, at) && drawn != Drawn::Page;
                            got.send(Got::Click(hit)).unwrap();
                            if hit {
                                // The dialog goes; « Resume » becomes « Pause », a page without
                                // the button for this fake.
                                library = Some((w, Drawn::Page));
                                draw(&conn, w, gc, Drawn::Page);
                            }
                        }
                    }
                    _ => {}
                }
            }
            match asks.recv_timeout(Duration::from_millis(5)) {
                Ok(Ask::Dialog(closes)) => {
                    let w = window(&conn, screen, b"Install", (600, 400));
                    dialog = Some((w, closes));
                }
                Ok(Ask::Library) => {
                    let w = window(&conn, screen, b"Steam", (1000, 700));
                    library = Some((w, Drawn::Page));
                }
                Ok(Ask::Modal | Ask::Page) if library.is_none() => panic!("no library"),
                Ok(Ask::Modal) => {
                    let (w, _) = library.unwrap();
                    library = Some((w, Drawn::PageModal));
                    draw(&conn, w, gc, Drawn::PageModal);
                }
                Ok(Ask::Page) => {
                    let (w, _) = library.unwrap();
                    library = Some((w, Drawn::PageResume));
                    draw(&conn, w, gc, Drawn::PageResume);
                }
                Ok(Ask::Close) => {
                    if let Some((w, _)) = dialog.take() {
                        conn.destroy_window(w).unwrap();
                        conn.flush().unwrap();
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
    }

    impl Harness {
        fn run_within(&mut self, budget: Duration, what: &str, done: impl Fn(&State) -> bool) {
            let deadline = Instant::now() + budget;
            while Instant::now() < deadline {
                self.event_loop
                    .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                    .unwrap();
                self.state.refresh();
                if done(&self.state) {
                    return;
                }
            }
            panic!("timed out waiting for: {what}");
        }

        fn run_until(&mut self, what: &str, done: impl Fn(&State) -> bool) {
            self.run_within(STEP_BUDGET, what, done);
        }
    }

    /// The window of Steam titled `title` in the space.
    fn shown(state: &State, title: &str) -> Option<Window> {
        state
            .space
            .elements()
            .find(|w| {
                w.x11_surface()
                    .is_some_and(|x| x.class() == "steam" && x.title() == title)
            })
            .cloned()
    }

    fn read(path: &Path) -> Option<Mark> {
        steam_install::read(path).map(|(mark, _)| mark)
    }

    /// Issues #897 and #913: in the game mode, the install dialog asked for, as a window of its
    /// own (under the hidden library or not) or inside the hidden library, and a game's « Resume » are pressed with a click and
    /// never show; a dialog that takes no click shows in front after a while; one not asked
    /// for shows at once and gets nothing; the library shows while the file of Steam shown is
    /// there.
    #[test]
    fn steams_buttons_asked_for_are_clicked_unseen() {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("compositor-steam-install-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: the only test of this binary, before any thread of it starts.
        unsafe {
            std::env::set_var("SHERLOCKOS_MODE", "game");
            std::env::set_var("XDG_RUNTIME_DIR", &dir);
        }
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((1280, 800).into(), 1.0);
        let mark = dir.join(steam_install::INSTALL_FILE);
        state.steam_install_file = Some(mark.clone());
        state.listen_at(dir.join("wayland"), &event_loop).unwrap();
        let started = Rc::new(Cell::new(None));
        let done = started.clone();
        state.set_first_x_display(compositor::TEST_X_DISPLAY);
        state
            .start_xwayland(&event_loop, move |_, display| done.set(Some(display)))
            .unwrap();
        let mut h = Harness { event_loop, state };
        h.run_within(XWAYLAND_STARTUP_BUDGET, "XWayland startup", |_| {
            started.get().is_some()
        });
        let display = started.get().flatten().expect("XWayland did not start");
        let (asks, receiver) = mpsc::channel();
        let (got_sent, got) = mpsc::channel();
        let client = thread::spawn(move || steam(display, receiver, got_sent));
        let unseen = |s: &State| {
            assert!(shown(s, "Install").is_none(), "Steam's dialog shows");
            assert!(shown(s, "Steam").is_none(), "Steam's library shows");
        };

        // 1. The dialog of its own, asked for: a click on « Install », never a key, never shown.
        steam_install::write(&mark, Mark::Ask(70)).unwrap();
        asks.send(Ask::Dialog(true)).unwrap();
        h.run_until("the dialog accepted", |s| {
            unseen(s);
            read(&mark) == Some(Mark::Accepted(70))
        });
        assert_eq!(got.try_iter().collect::<Vec<_>>(), [Got::Click(true)]);

        // 2. Steam maps its library (hidden) just after its dialog, over it in the X server's
        // stack, as the real client did on the reference laptop: the dialog is raised, then
        // clicked, never shown.
        steam_install::write(&mark, Mark::Ask(72)).unwrap();
        asks.send(Ask::Dialog(true)).unwrap();
        asks.send(Ask::Library).unwrap();
        h.run_until("the dialog under the library accepted", |s| {
            unseen(s);
            read(&mark) == Some(Mark::Accepted(72))
        });
        assert_eq!(got.try_iter().collect::<Vec<_>>(), [Got::Click(true)]);

        // 3. The library open (hidden): the dialog drawn inside it is accepted the same way.
        steam_install::write(&mark, Mark::Ask(75)).unwrap();
        asks.send(Ask::Modal).unwrap();
        h.run_until("the dialog in the library accepted", |s| {
            unseen(s);
            read(&mark) == Some(Mark::Accepted(75))
        });
        assert_eq!(got.try_iter().collect::<Vec<_>>(), [Got::Click(true)]);

        // 4. A paused game: « Resume » on its page, pressed once.
        steam_install::write(&mark, Mark::Resume(90)).unwrap();
        asks.send(Ask::Page).unwrap();
        h.run_until("Resume pressed", |s| {
            unseen(s);
            read(&mark) == Some(Mark::Accepted(90))
        });
        assert_eq!(got.try_iter().collect::<Vec<_>>(), [Got::Click(true)]);

        // 5. A dialog that takes no click: shown in front, with the keyboard, after its clicks.
        steam_install::write(&mark, Mark::Ask(80)).unwrap();
        asks.send(Ask::Dialog(false)).unwrap();
        h.run_within(
            Duration::from_secs(30),
            "the dialog shown as a last resort",
            |s| shown(s, "Install").is_some_and(|w| s.focused_window() == Some(w)),
        );
        assert_eq!(read(&mark), Some(Mark::Shown(80)));
        let clicks = got.try_iter().collect::<Vec<_>>();
        assert!(!clicks.is_empty() && clicks.iter().all(|g| *g == Got::Click(true)));
        asks.send(Ask::Close).unwrap();
        h.run_until("the dialog closed", |s| shown(s, "Install").is_none());

        // 6. Not asked for (the request was answered): shown at once, nothing pressed.
        asks.send(Ask::Dialog(true)).unwrap();
        h.run_until("the dialog shown with the keyboard", |s| {
            shown(s, "Install").is_some_and(|w| s.focused_window() == Some(w))
        });
        let at = Instant::now();
        h.run_until("a while", |_| at.elapsed() > Duration::from_secs(2));
        assert!(shown(&h.state, "Install").is_some());
        assert_eq!(
            got.try_iter().count(),
            0,
            "pressed in a dialog not asked for"
        );
        asks.send(Ask::Close).unwrap();
        h.run_until("the dialog closed", |s| shown(s, "Install").is_none());

        // 7. « Ouvrir dans Steam »: the library shows while the file is there, then hides.
        let opened = dir.join("sherlockos-steam-shown");
        std::fs::write(&opened, b"").unwrap();
        h.run_until("the library shown", |s| {
            shown(s, "Steam").is_some_and(|w| s.focused_window() == Some(w))
        });
        std::fs::remove_file(&opened).unwrap();
        h.run_until("the library hidden again", |s| shown(s, "Steam").is_none());

        drop(asks);
        client.join().unwrap();
        h.state.shutdown();
        h.run_until("XWayland stopped", |_| {
            !Path::new(&format!("/tmp/.X11-unix/X{display}")).exists()
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
