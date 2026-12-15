//! The file picker of the portal, the real `evidence --choose`, against the compositor without
//! a screen (lot D-75): the request on its standard input, its window shown with its own app
//! id and title, a file chosen with the keyboard, the answer on its standard output; closed by
//! the compositor, it answers nothing and says it was shown.

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use compositor::State;
    use smithay::backend::input::KeyState;
    use smithay::desktop::Window;
    use smithay::input::keyboard::Keycode;
    use smithay::reexports::calloop::EventLoop;

    const KEY_DOWN: u32 = 116;
    const KEY_ENTER: u32 = 36;

    struct Bench {
        event_loop: EventLoop<'static, State>,
        state: State,
        picker: Child,
        folder: PathBuf,
        log: PathBuf,
        tmp: PathBuf,
        time: u32,
    }

    impl Bench {
        /// The compositor, and the picker asked to open a file in a folder holding two.
        fn start(name: &str) -> Self {
            let tmp =
                std::env::temp_dir().join(format!("evidence-picker-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp);
            let (home, runtime) = (tmp.join("home"), tmp.join("run"));
            let folder = home.join("Documents");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::create_dir_all(&runtime).unwrap();
            std::fs::write(folder.join("a.txt"), "a").unwrap();
            std::fs::write(folder.join("b.png"), "b").unwrap();
            let event_loop: EventLoop<'static, State> = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((1440, 900).into(), 1.0);
            let socket = runtime.join("wayland-test");
            state.listen_at(socket.clone(), &event_loop).unwrap();
            let log = tmp.join("picker.log");
            let mut picker = Command::new(env!("CARGO_BIN_EXE_evidence"))
                .arg("--choose")
                .env_clear()
                .env("HOME", &home)
                .env("XDG_RUNTIME_DIR", &runtime)
                .env("WAYLAND_DISPLAY", &socket)
                .env("PATH", "/usr/bin:/bin")
                .env("LANG", "fr_FR.UTF-8")
                .env("RUST_LOG", "info")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(std::fs::File::create(&log).unwrap())
                .spawn()
                .unwrap();
            let request = file_chooser::Request {
                app_id: "app.zen_browser.zen".into(),
                filters: vec![file_chooser::Filter {
                    name: "Textes".into(),
                    rules: vec![file_chooser::Rule::Glob("*.txt".into())],
                }],
                current_folder: Some(folder.clone()),
                ..file_chooser::Request::default()
            };
            let mut stdin = picker.stdin.take().unwrap();
            stdin.write_all(request.encode().as_bytes()).unwrap();
            drop(stdin);
            let mut bench = Self {
                event_loop,
                state,
                picker,
                folder,
                log,
                tmp,
                time: 0,
            };
            bench.wait("the picker's window", |b| b.window().is_some());
            bench
        }

        fn turn(&mut self) {
            self.event_loop
                .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                .unwrap();
            self.state.refresh();
        }

        fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
            let start = Instant::now();
            while !done(self) {
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "timed out: {what}\n{}",
                    std::fs::read_to_string(&self.log).unwrap_or_default()
                );
                self.turn();
            }
        }

        /// The picker's window, once it shows something and has the keyboard.
        fn window(&self) -> Option<Window> {
            let window = self.state.focused_window()?;
            let titled = State::title(&window).as_deref() == Some("Ouvrir un fichier");
            let drawn = self
                .state
                .space
                .element_geometry(&window)
                .is_some_and(|r| r.size.w > 0);
            (titled && drawn).then_some(window)
        }

        fn key(&mut self, code: u32) {
            for state in [KeyState::Pressed, KeyState::Released] {
                self.time += 1;
                self.state
                    .keyboard_key(Keycode::new(code), state, self.time);
                for _ in 0..5 {
                    self.turn();
                }
            }
        }

        /// Runs the compositor until the picker ends: its status and what it answered.
        fn finish(&mut self) -> (bool, String) {
            let start = Instant::now();
            loop {
                if let Some(status) = self.picker.try_wait().unwrap() {
                    let mut answer = String::new();
                    self.picker
                        .stdout
                        .take()
                        .unwrap()
                        .read_to_string(&mut answer)
                        .unwrap();
                    return (status.success(), answer);
                }
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "the picker did not end\n{}",
                    std::fs::read_to_string(&self.log).unwrap_or_default()
                );
                self.turn();
            }
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = self.picker.kill();
            let _ = self.picker.wait();
            self.state.shutdown();
            let _ = std::fs::remove_dir_all(&self.tmp);
        }
    }

    #[test]
    fn a_file_chosen_with_the_keyboard_is_answered() {
        let mut bench = Bench::start("choose");
        let window = bench.window().unwrap();
        assert_eq!(
            window
                .toplevel()
                .and_then(
                    |t| smithay::wayland::compositor::with_states(t.wl_surface(), |s| {
                        s.data_map
                            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                            .and_then(|d| d.lock().ok()?.app_id.clone())
                    })
                ),
            Some("evidence-picker".to_owned())
        );
        // Let it list the folder: the filter leaves `a.txt` alone; Down selects it, Enter
        // chooses it.
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1500) {
            bench.turn();
        }
        bench.key(KEY_DOWN);
        bench.key(KEY_ENTER);
        let (success, answer) = bench.finish();
        assert!(success);
        assert!(file_chooser::was_shown(&answer));
        let answer = file_chooser::Answer::decode(&answer).expect("a file chosen");
        assert_eq!(
            answer.uris,
            [file_chooser::file_uri(&bench.folder.join("a.txt"))]
        );
        assert!(answer.writable);
    }

    #[test]
    fn closed_by_the_compositor_it_answers_nothing() {
        let mut bench = Bench::start("close");
        let window = bench.window().unwrap();
        window.toplevel().unwrap().send_close();
        let (_, answer) = bench.finish();
        // Nothing chosen, and the window was seen: whatever its status (the runtime destroys
        // the surface before the application hears of it, and the drag and drop thread may
        // fall over it on the way out), the portal takes it as cancelled and opens nothing
        // else.
        assert!(file_chooser::Answer::decode(&answer).is_none(), "{answer}");
        assert!(file_chooser::was_shown(&answer), "{answer}");
    }
}
