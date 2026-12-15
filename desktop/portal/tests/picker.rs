//! The picker, the real `sherlock-portal --pick`, against the compositor without a screen (lot
//! Q-233). The portal and its picker keep the session's `WAYLAND_DISPLAY`, the ordinary socket,
//! where the compositor hides the anchored surfaces since lot D-46: the picker must open its
//! window on the shell socket next to it. Before Q-233 it asked the ordinary socket and the
//! runtime panicked (« We need layershell here »): Discord's « Écran » shared nothing. Without any
//! layer shell, it ends with an error that says why, not a panic.
//!
//! The access sheet, the real `sherlock-portal --ask` (lot UX-07a), opens the same way and is
//! tried the same way: shown on the overlay through the shell socket; without a layer shell
//! it ends in failure, which is what hands its question to GTK's backend.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use compositor::State;
    use smithay::desktop::layer_map_for_output;
    use smithay::reexports::calloop::EventLoop;

    /// What the portal writes the picker: Discord asks for a screen, the one there is.
    const REQUEST: &str = "app\tcom.example.Chat\nselect\t1\t0\t1\nscreen\tHEADLESS-1\tTest\n";

    /// What the portal writes the access sheet: a fictitious application asks for the
    /// microphone.
    const ASKED: &str = "app\torg.example.Appels\nkind\tmicrophone\ntitle\tTurn On Microphone?\n";

    /// The compositor and the picker it shows.
    struct Bench {
        event_loop: EventLoop<'static, State>,
        state: State,
        picker: Child,
        log: PathBuf,
    }

    impl Bench {
        /// A compositor with one screen; `shell` false takes its shell socket away, as a
        /// compositor that has none. The picker gets the session's environment: the ordinary
        /// socket in `WAYLAND_DISPLAY`.
        fn start(name: &str, shell: bool) -> Self {
            Self::start_with(name, shell, "--pick", REQUEST)
        }

        /// The same with the program run as `mode` and written `request`.
        fn start_with(name: &str, shell: bool, mode: &str, request: &str) -> Self {
            let tmp =
                std::env::temp_dir().join(format!("portal-picker-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp);
            let (home, runtime) = (tmp.join("home"), tmp.join("run"));
            std::fs::create_dir_all(&home).unwrap();
            std::fs::create_dir_all(&runtime).unwrap();
            let event_loop: EventLoop<'static, State> = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((1280, 800).into(), 1.0);
            let socket = runtime.join("wayland-test");
            state.listen_at(socket.clone(), &event_loop).unwrap();
            let shell_socket = shell_protocol::socket_path(&socket);
            assert!(
                shell_socket.exists(),
                "the compositor opens its shell socket"
            );
            if !shell {
                std::fs::remove_file(&shell_socket).unwrap();
            }
            let log = tmp.join("picker.log");
            let picker = picker(&home, &runtime, &log, mode, request);
            Self {
                event_loop,
                state,
                picker,
                log,
            }
        }

        fn turn(&mut self) {
            self.event_loop
                .dispatch(Some(Duration::from_millis(5)), &mut self.state)
                .unwrap();
            self.state.refresh();
        }

        /// Turns until `done`, or panics after 30 s with the picker's log.
        fn wait(&mut self, what: &str, done: impl Fn(&mut Self) -> bool) {
            let start = Instant::now();
            while !done(self) {
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "timed out: {what}\n{}",
                    self.log()
                );
                self.turn();
            }
        }

        fn exited(&mut self) -> bool {
            self.picker.try_wait().unwrap().is_some()
        }

        /// The namespaces of the anchored surfaces on the screen.
        fn layers(&self) -> Vec<String> {
            let output = self.state.space.outputs().next().unwrap();
            layer_map_for_output(output)
                .layers()
                .map(|layer| layer.namespace().to_owned())
                .collect()
        }

        fn log(&self) -> String {
            std::fs::read_to_string(&self.log).unwrap_or_default()
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = self.picker.kill();
            let _ = self.picker.wait();
            self.state.shutdown();
        }
    }

    /// `sherlock-portal <mode>` with `request` on its standard input.
    fn picker(home: &Path, runtime: &Path, log: &Path, mode: &str, request: &str) -> Child {
        let out = std::fs::File::create(log).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_sherlock-portal"))
            .arg(mode)
            .env_clear()
            .env("HOME", home)
            .env("XDG_RUNTIME_DIR", runtime)
            .env("WAYLAND_DISPLAY", "wayland-test")
            .env("PATH", "/usr/bin:/bin")
            .env("RUST_LOG", "info")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(out)
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(request.as_bytes())
            .unwrap();
        child
    }

    /// The case of the issue: the session's `WAYLAND_DISPLAY` names the ordinary socket. The
    /// picker shows over the screen, on the overlay, and stays there waiting for the user.
    #[test]
    fn the_picker_shows_on_the_shell_socket() {
        let mut bench = Bench::start("shows", true);
        bench.wait("the picker's surface", |b| {
            assert!(!b.exited(), "the picker stopped:\n{}", b.log());
            b.layers().iter().any(|n| n == portal::chooser::NAMESPACE)
        });
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(500) {
            bench.turn();
        }
        assert!(!bench.exited(), "the picker waits:\n{}", bench.log());
        assert!(!bench.log().contains("panicked"), "{}", bench.log());
    }

    /// A compositor without a shell socket offers no layer shell: the picker ends at once in
    /// failure, says why, and does not panic.
    #[test]
    fn without_a_layer_shell_the_picker_fails_and_says_why() {
        let mut bench = Bench::start("none", false);
        bench.wait("the picker to end", Bench::exited);
        let status = bench.picker.wait().unwrap();
        let log = bench.log();
        assert!(!log.contains("panicked"), "{log}");
        assert_eq!(status.code(), Some(1), "{log}");
        assert!(log.contains("zwlr_layer_shell_v1"), "{log}");
        assert!(bench.layers().is_empty());
    }

    /// Lot UX-07a: the access sheet shows over the screen, on the overlay, and stays there
    /// waiting for the user: nothing is answered by itself.
    #[test]
    fn the_access_sheet_shows_on_the_shell_socket_and_waits() {
        let mut bench = Bench::start_with("asks", true, "--ask", ASKED);
        bench.wait("the sheet's surface", |b| {
            assert!(!b.exited(), "the sheet stopped:\n{}", b.log());
            b.layers().iter().any(|n| n == portal::asker::NAMESPACE)
        });
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1200) {
            bench.turn();
        }
        assert!(!bench.exited(), "the sheet waits:\n{}", bench.log());
        assert!(!bench.log().contains("panicked"), "{}", bench.log());
    }

    /// Without a layer shell the sheet ends in failure and says why: the portal then hands
    /// the question to GTK's backend, and nothing is allowed.
    #[test]
    fn without_a_layer_shell_the_access_sheet_fails_and_allows_nothing() {
        use std::io::Read as _;
        let mut bench = Bench::start_with("asks-none", false, "--ask", ASKED);
        bench.wait("the sheet to end", Bench::exited);
        let status = bench.picker.wait().unwrap();
        let log = bench.log();
        assert!(!log.contains("panicked"), "{log}");
        assert_eq!(status.code(), Some(1), "{log}");
        assert!(log.contains("zwlr_layer_shell_v1"), "{log}");
        let mut said = String::new();
        let _ = bench
            .picker
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut said);
        assert_eq!(said, "", "nothing on its standard output");
        assert!(bench.layers().is_empty());
    }
}
