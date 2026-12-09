//! Steam's « Starting game » card stays hidden in the game mode, while a question of Steam still
//! shows (issue #939, `src/steam.rs`). The card is what the client maps while a game starts, as
//! read on the test laptop: a window of its web helper titled `Launching...`, typed
//! `_NET_WM_WINDOW_TYPE_NORMAL`, 600 × 286, centred. A toast typed as a utility window stays
//! hidden too, managed or override-redirect as Steam maps its toasts (issue #956), while a menu
//! of Steam, override-redirect, shows. The compositor runs in the game mode, with a real
//! XWayland.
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

    use compositor::State;
    use smithay::{desktop::Window, reexports::calloop::EventLoop};
    use x11rb::{
        connection::Connection,
        protocol::xproto::{
            AtomEnum, ConnectionExt, CreateWindowAux, PropMode, Window as XWindow, WindowClass,
        },
        rust_connection::RustConnection,
        wrapper::ConnectionExt as _,
    };

    const STEP_BUDGET: Duration = Duration::from_secs(15);
    const XWAYLAND_STARTUP_BUDGET: Duration = Duration::from_secs(120);
    const CARD: &str = "Launching...";
    const TOAST: &str = "notificationtoasts_10003_desktop";
    /// « Controller Disconnected », override-redirect as the client maps it (issue #956).
    const TOAST_ABOVE: &str = "notificationtoasts_10004_desktop";
    /// A menu of the question, override-redirect.
    const MENU: &str = "";
    const QUESTION: &str = "Steam Subscriber Agreement";

    /// A window of Steam's web helper titled `title`, of the window type `kind`, mapped;
    /// `above`: override-redirect.
    fn window(
        conn: &RustConnection,
        screen: usize,
        title: &str,
        kind: &str,
        above: bool,
    ) -> XWindow {
        let root = conn.setup().roots[screen].root;
        let white = conn.setup().roots[screen].white_pixel;
        let window = conn.generate_id().unwrap();
        let aux = CreateWindowAux::new()
            .background_pixel(white)
            .override_redirect(u32::from(above));
        conn.create_window(
            0,
            window,
            root,
            340,
            257,
            600,
            286,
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
            title.as_bytes(),
        )
        .unwrap();
        let atom = |name: &str| {
            conn.intern_atom(false, name.as_bytes())
                .unwrap()
                .reply()
                .unwrap()
                .atom
        };
        conn.change_property32(
            PropMode::REPLACE,
            window,
            atom("_NET_WM_WINDOW_TYPE"),
            AtomEnum::ATOM,
            &[atom(kind)],
        )
        .unwrap();
        conn.map_window(window).unwrap();
        conn.flush().unwrap();
        window
    }

    /// A fake Steam: at each step asked, the « Starting game » card and a toast, then a question.
    fn steam(display: u32, steps: mpsc::Receiver<()>) {
        let (conn, screen) = RustConnection::connect(Some(&format!(":{display}"))).unwrap();
        steps.recv().unwrap();
        window(&conn, screen, CARD, "_NET_WM_WINDOW_TYPE_NORMAL", false);
        window(&conn, screen, TOAST, "_NET_WM_WINDOW_TYPE_UTILITY", false);
        window(
            &conn,
            screen,
            TOAST_ABOVE,
            "_NET_WM_WINDOW_TYPE_UTILITY",
            true,
        );
        steps.recv().unwrap();
        window(&conn, screen, QUESTION, "_NET_WM_WINDOW_TYPE_DIALOG", false);
        steps.recv().unwrap();
        window(&conn, screen, MENU, "_NET_WM_WINDOW_TYPE_POPUP_MENU", true);
        // Open until the test is done.
        let _ = steps.recv();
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

    /// Issue #939: in the game mode, Steam's « Starting game » card and a toast typed as a
    /// utility window never show; a question of Steam mapped after them shows in front, with the
    /// keyboard. Issue #956: nor does a toast mapped override-redirect, as the client maps them;
    /// a menu of Steam does.
    #[test]
    fn the_starting_card_stays_hidden_and_a_question_shows() {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("compositor-steam-launch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: the only test of this binary, before any thread of it starts.
        unsafe {
            std::env::set_var("SHERLOCKOS_MODE", "game");
            std::env::set_var("XDG_RUNTIME_DIR", &dir);
        }
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((1280, 800).into(), 1.0);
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
        let (steps, receiver) = mpsc::channel();
        let client = thread::spawn(move || steam(display, receiver));
        let unseen = |s: &State| {
            assert!(shown(s, CARD).is_none(), "Steam's card shows");
            assert!(shown(s, TOAST).is_none(), "Steam's toast shows");
            assert!(
                shown(s, TOAST_ABOVE).is_none(),
                "Steam's override-redirect toast shows"
            );
        };

        // The card and the toast, then the question: the X server hands them over in that order,
        // so once the question shows, the card and the toast were decided.
        steps.send(()).unwrap();
        let at = Instant::now();
        h.run_until("a while with the card mapped", |s| {
            unseen(s);
            at.elapsed() > Duration::from_secs(1)
        });
        steps.send(()).unwrap();
        h.run_until("the question shown with the keyboard", |s| {
            unseen(s);
            shown(s, QUESTION).is_some_and(|w| s.focused_window() == Some(w))
        });
        unseen(&h.state);
        // A menu of Steam, override-redirect too, shows.
        steps.send(()).unwrap();
        h.run_until("Steam's menu shown", |s| {
            unseen(s);
            shown(s, MENU).is_some()
        });

        drop(steps);
        client.join().unwrap();
        h.state.shutdown();
        h.run_until("XWayland stopped", |_| {
            !Path::new(&format!("/tmp/.X11-unix/X{display}")).exists()
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
