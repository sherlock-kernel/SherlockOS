//! An X11 menu or dialog the application focuses itself keeps the focus (lot Q-283). Steam's
//! client (SDL3 under XWayland) shows its context menus as override-redirect popups, gives
//! them the X focus itself (`SetInputFocus`) and asks for them with `_NET_ACTIVE_WINDOW`;
//! a menu closes as soon as it loses the focus. The compositor took that request: the keyboard
//! left the main window, smithay set the X focus to `None` on the way, and the menu, which had
//! the focus already, saw a `FocusOut` and closed at once. A dialog shown the same way
//! (« Add a Non-Steam Game ») lost its focus for a moment too.
//!
//! An X11 client (x11rb) plays Steam: a main window, an override-redirect menu on it, then a
//! dialog, each focused by the client and asked for, as Steam does. Neither may see a
//! `FocusOut`, the menu stays mapped and the keyboard stays with the main window while it is
//! open. Each client runs in a thread of its own, the compositor's loop in the test's.
//!
//! It needs `Xwayland` on the machine, as `tests/xwayland.rs` does.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        rc::Rc,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    use compositor::State;
    use smithay::{desktop::Window, reexports::calloop::EventLoop};
    use x11rb::{
        connection::Connection as _,
        protocol::{
            Event,
            xproto::{
                AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask,
                InputFocus, MapState, NotifyDetail, NotifyMode, PropMode, Window as XWindow,
                WindowClass,
            },
        },
        rust_connection::RustConnection,
        wrapper::ConnectionExt as _,
    };

    const SCREEN: (i32, i32) = (1440, 900);
    const STEP: Duration = Duration::from_secs(10);
    const XWAYLAND_STARTUP: Duration = Duration::from_secs(120);
    /// How long the client watches its window once it focused it and asked for it: the
    /// compositor reads `_NET_ACTIVE_WINDOW` on a connection of its own, in its loop.
    const WATCH: Duration = Duration::from_millis(1500);
    const DIALOG: &str = "Add a Non-Steam Game";

    /// What the client saw on one window it focused and asked for.
    #[derive(Debug)]
    struct Seen {
        /// `FocusOut` events that take the focus away (not those of a grab, nor of a child).
        focus_lost: usize,
        /// Still mapped at the end.
        viewable: bool,
    }

    /// What the client tells the test.
    #[derive(Debug)]
    enum Report {
        /// The main window has the X focus.
        Ready,
        Menu(Seen),
        /// The dialog is mapped.
        DialogShown,
        Dialog(Seen),
    }

    /// Steam's client: its main window, its context menu, then its dialog. `go` tells it when
    /// the test is ready for the next step.
    fn steam_client(display: u32, report: mpsc::Sender<Report>, go: mpsc::Receiver<()>) {
        let (conn, screen) = RustConnection::connect(Some(&format!(":{display}"))).unwrap();
        let root = conn.setup().roots[screen].root;
        let white = conn.setup().roots[screen].white_pixel;
        let atom = |name: &[u8]| conn.intern_atom(false, name).unwrap().reply().unwrap().atom;
        let net_active_window = atom(b"_NET_ACTIVE_WINDOW");
        let wm_type = atom(b"_NET_WM_WINDOW_TYPE");
        let popup_menu = atom(b"_NET_WM_WINDOW_TYPE_POPUP_MENU");
        let net_wm_pid = atom(b"_NET_WM_PID");
        let create = |(x, y, w, h): (i16, i16, u16, u16), menu: bool| {
            let window = conn.generate_id().unwrap();
            let aux = CreateWindowAux::new()
                .background_pixel(white)
                .override_redirect(u32::from(menu))
                .event_mask(EventMask::FOCUS_CHANGE | EventMask::STRUCTURE_NOTIFY);
            conn.create_window(
                0,
                window,
                root,
                x,
                y,
                w,
                h,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &aux,
            )
            .unwrap();
            let class = b"steamwebhelper\0steam\0";
            conn.change_property8(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                class,
            )
            .unwrap();
            // Its process, as SDL writes it: the compositor lets an application that has the
            // keyboard bring its other windows forward.
            conn.change_property32(
                PropMode::REPLACE,
                window,
                net_wm_pid,
                AtomEnum::CARDINAL,
                &[std::process::id()],
            )
            .unwrap();
            window
        };
        let wait_mapped = |window: XWindow| {
            let deadline = Instant::now() + STEP;
            while Instant::now() < deadline {
                if let Some(Event::MapNotify(n)) = conn.poll_for_event().unwrap()
                    && n.window == window
                {
                    return;
                }
                thread::sleep(Duration::from_millis(2));
            }
            panic!("window {window} never mapped");
        };
        // As Steam's `k_EWindowBringToFrontAndForceOS`: the X focus on the window, then
        // `_NET_ACTIVE_WINDOW` from an application (source 1), then the events it gets.
        let focus_and_watch = |window: XWindow| {
            // What came before (the focus the compositor gave and took back) is not watched:
            // a round trip brings it all, then it goes.
            conn.get_input_focus().unwrap().reply().unwrap();
            while conn.poll_for_event().unwrap().is_some() {}
            conn.set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
                .unwrap();
            let event = ClientMessageEvent::new(32, window, net_active_window, [1, 0, 0, 0, 0]);
            conn.send_event(
                false,
                root,
                EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
                event,
            )
            .unwrap();
            conn.flush().unwrap();
            let mut focus_lost = 0;
            let deadline = Instant::now() + WATCH;
            while Instant::now() < deadline {
                match conn.poll_for_event().unwrap() {
                    Some(Event::FocusOut(out))
                        if out.event == window
                            && out.mode == NotifyMode::NORMAL
                            && out.detail != NotifyDetail::INFERIOR
                            && out.detail != NotifyDetail::POINTER =>
                    {
                        focus_lost += 1;
                    }
                    Some(_) => {}
                    None => thread::sleep(Duration::from_millis(2)),
                }
            }
            let attributes = conn.get_window_attributes(window).unwrap().reply().unwrap();
            Seen {
                focus_lost,
                viewable: attributes.map_state == MapState::VIEWABLE,
            }
        };

        // The main window, focused by the compositor once drawn.
        let main = create((0, 0, 800, 600), false);
        conn.map_window(main).unwrap();
        conn.flush().unwrap();
        let deadline = Instant::now() + STEP;
        while conn.get_input_focus().unwrap().reply().unwrap().focus != main {
            assert!(
                Instant::now() < deadline,
                "the main window never got the focus"
            );
            while conn.poll_for_event().unwrap().is_some() {}
            thread::sleep(Duration::from_millis(10));
        }
        report.send(Report::Ready).unwrap();
        go.recv().unwrap();

        // The context menu, under the place clicked, as SDL3 maps a popup menu.
        let menu = create((100, 60, 200, 150), true);
        conn.change_property32(
            PropMode::REPLACE,
            menu,
            AtomEnum::WM_TRANSIENT_FOR,
            AtomEnum::WINDOW,
            &[main],
        )
        .unwrap();
        conn.change_property32(
            PropMode::REPLACE,
            menu,
            wm_type,
            AtomEnum::ATOM,
            &[popup_menu],
        )
        .unwrap();
        conn.map_window(menu).unwrap();
        conn.flush().unwrap();
        wait_mapped(menu);
        report.send(Report::Menu(focus_and_watch(menu))).unwrap();
        go.recv().unwrap();
        // Closed, the focus back on the main window, as SDL hands it back.
        conn.unmap_window(menu).unwrap();
        conn.set_input_focus(InputFocus::PARENT, main, x11rb::CURRENT_TIME)
            .unwrap();
        conn.flush().unwrap();

        // The dialog (« Add a Non-Steam Game »): a managed window of its own. It shows with
        // the keyboard; the test gives the keyboard back to the main window, then Steam brings
        // its dialog forward again, as `steam://AddNonSteamGame` does.
        let dialog = create((0, 0, 500, 400), false);
        conn.change_property8(
            PropMode::REPLACE,
            dialog,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            DIALOG.as_bytes(),
        )
        .unwrap();
        conn.map_window(dialog).unwrap();
        conn.flush().unwrap();
        wait_mapped(dialog);
        report.send(Report::DialogShown).unwrap();
        go.recv().unwrap();
        report
            .send(Report::Dialog(focus_and_watch(dialog)))
            .unwrap();
        // Stays until the test is done.
        let _ = go.recv();
    }

    fn pump(event_loop: &mut EventLoop<'static, State>, state: &mut State, budget: Duration) {
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            event_loop
                .dispatch(Some(Duration::from_millis(5)), state)
                .unwrap();
            state.refresh();
        }
    }

    /// Runs the loop until the client reports.
    fn report(
        event_loop: &mut EventLoop<'static, State>,
        state: &mut State,
        reports: &mpsc::Receiver<Report>,
        what: &str,
    ) -> Report {
        let deadline = Instant::now() + STEP;
        while Instant::now() < deadline {
            event_loop
                .dispatch(Some(Duration::from_millis(5)), state)
                .unwrap();
            state.refresh();
            if let Ok(report) = reports.try_recv() {
                return report;
            }
        }
        panic!("timed out waiting for: {what}");
    }

    fn focused_title(state: &State) -> Option<(String, bool)> {
        let window: Window = state.focused_window()?;
        let surface = window.x11_surface()?;
        Some((surface.title(), surface.is_override_redirect()))
    }

    #[test]
    fn a_menu_or_a_dialog_steam_focuses_itself_keeps_the_focus() {
        let mut event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output(SCREEN.into(), 1.0);
        let wayland =
            std::env::temp_dir().join(format!("compositor-x11-focus-{}", std::process::id()));
        state.listen_at(wayland, &event_loop).unwrap();
        let started = Rc::new(Cell::new(None));
        let done = started.clone();
        state.set_first_x_display(compositor::TEST_X_DISPLAY);
        state
            .start_xwayland(&event_loop, move |_, display| done.set(Some(display)))
            .unwrap();
        let deadline = Instant::now() + XWAYLAND_STARTUP;
        while started.get().is_none() && Instant::now() < deadline {
            pump(&mut event_loop, &mut state, Duration::from_millis(20));
        }
        let display = started.get().flatten().expect("XWayland did not start");

        let (reported, reports) = mpsc::channel();
        let (go, went) = mpsc::channel();
        let client = thread::spawn(move || steam_client(display, reported, went));
        let ready = report(&mut event_loop, &mut state, &reports, "the main window");
        assert!(matches!(ready, Report::Ready), "{ready:?}");
        let main = focused_title(&state);

        // The menu keeps the X focus, stays mapped, and the keyboard stays with its window.
        go.send(()).unwrap();
        let menu = report(&mut event_loop, &mut state, &reports, "the menu");
        let Report::Menu(menu) = menu else {
            panic!("{menu:?}");
        };
        assert_eq!(
            menu.focus_lost, 0,
            "the menu lost the focus: Steam closes it"
        );
        assert!(menu.viewable, "the menu was unmapped");
        assert_eq!(
            focused_title(&state),
            main,
            "the menu took the keyboard from its window"
        );

        // The dialog shows with the keyboard; the main window takes it back, as a click on it
        // does.
        go.send(()).unwrap();
        let shown = report(&mut event_loop, &mut state, &reports, "the dialog shown");
        assert!(matches!(shown, Report::DialogShown), "{shown:?}");
        let title = || Some((DIALOG.to_owned(), false));
        let deadline = Instant::now() + STEP;
        while focused_title(&state) != title() {
            assert!(
                Instant::now() < deadline,
                "the dialog never got the keyboard"
            );
            pump(&mut event_loop, &mut state, Duration::from_millis(20));
        }
        let main_window = state
            .space
            .elements()
            .find(|w| w.x11_surface().is_some_and(|s| s.title().is_empty()))
            .cloned();
        state.focus(main_window);
        pump(&mut event_loop, &mut state, Duration::from_millis(200));
        assert_eq!(focused_title(&state), main);

        // Brought forward by Steam, it keeps the X focus it took, and has the keyboard.
        go.send(()).unwrap();
        let dialog = report(&mut event_loop, &mut state, &reports, "the dialog");
        let Report::Dialog(dialog) = dialog else {
            panic!("{dialog:?}");
        };
        assert_eq!(
            dialog.focus_lost, 0,
            "the dialog lost the focus for a moment"
        );
        assert!(dialog.viewable, "the dialog was unmapped");
        assert_eq!(focused_title(&state), title());

        drop(go);
        // The client ends once its connection is not needed: the loop answers it meanwhile.
        pump(&mut event_loop, &mut state, Duration::from_millis(100));
        client.join().unwrap();
    }
}
