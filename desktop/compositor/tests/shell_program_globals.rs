//! Lot Q-287: Super + V opened nothing. The compositor started `sherlockos-clipboard`, which
//! opened its surface on the session's socket, where layer-shell is not offered (lot D-46), and
//! iced_exwlshell panicked: « We need layershell here ». The panel now connects as the launcher
//! does, with `shell_protocol::connect` (`clipboard_panel::wl_settings`, tested in its crate).
//!
//! This test follows the chain from the compositor's side: a real session's sockets
//! (`State::listen` in `XDG_RUNTIME_DIR`), Super + V pressed, and the program it starts, in the
//! environment the compositor gives it, connecting with `shell_protocol::connect`. That program
//! must find there what the panel needs (`wl_compositor`, `zwlr_layer_shell_v1`) and the
//! clipboard history; the session's socket must still not offer layer-shell.
//!
//! Three roles of this same test binary, as in `session_sockets.rs`: the test, the compositor
//! (its own process, whose environment the test sets) and the program Super + V starts.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use compositor::State;
    use smithay::{
        backend::input::KeyState, input::keyboard::Keycode, reexports::calloop::EventLoop,
    };

    const ROLE: &str = "Q287_ROLE";
    const OUT: &str = "Q287_OUT";
    const KEY_SUPER: u32 = 125 + 8;
    /// The key that types `v` in US, AZERTY and QWERTZ alike.
    const KEY_V: u32 = 47 + 8;

    /// What the panel needs on its connection, and the history it reads there.
    const SHELL_GLOBALS: [&str; 3] = [
        "wl_compositor",
        shell_protocol::LAYER_SHELL,
        "sherlock_clipboard_history_v1",
    ];

    /// The program Super + V starts: what it sees, written to `$Q287_OUT`.
    #[test]
    #[ignore = "run by super_v_starts_a_program_that_finds_layer_shell_on_its_connection"]
    fn panel_probe() {
        if std::env::var(ROLE).as_deref() != Ok("probe") {
            return;
        }
        let out = PathBuf::from(std::env::var_os(OUT).unwrap());
        let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
        let shell = shell_protocol::connect().expect("the panel's connection");
        let shell_missing = shell_protocol::missing_globals(&shell, &SHELL_GLOBALS).unwrap();
        let session = wayland_client::Connection::connect_to_env().expect("the session's socket");
        let session_missing =
            shell_protocol::missing_globals(&session, &[shell_protocol::LAYER_SHELL]).unwrap();
        let report = format!(
            "display {display}\nshell missing {shell_missing:?}\nsession missing {session_missing:?}\n"
        );
        // Written whole, then renamed: the compositor's side never reads half of it.
        let partial = out.with_extension("partial");
        std::fs::write(&partial, report).unwrap();
        std::fs::rename(&partial, &out).unwrap();
    }

    /// The compositor of a session: Super + V, then the loop until the program reported.
    #[test]
    #[ignore = "run by super_v_starts_a_program_that_finds_layer_shell_on_its_connection"]
    fn compositor_child() {
        if std::env::var(ROLE).as_deref() != Ok("compositor") {
            return;
        }
        let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        let out = PathBuf::from(std::env::var_os(OUT).unwrap());
        let mut event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((1280, 720).into(), 1.0);
        let name = state.listen(&event_loop).unwrap();
        // The panel's place: this binary again, as the probe.
        let program = dir.join("sherlockos-clipboard");
        let exe = std::env::current_exe().unwrap();
        let script = format!(
            "#!/bin/sh\n{ROLE}=probe exec '{}' --exact tests::panel_probe --ignored --test-threads=1\n",
            exe.display()
        );
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        state.set_clipboard_program(program);

        let mut time = 0;
        for (code, key) in [
            (KEY_SUPER, KeyState::Pressed),
            (KEY_V, KeyState::Pressed),
            (KEY_V, KeyState::Released),
            (KEY_SUPER, KeyState::Released),
        ] {
            time += 1;
            state.keyboard_key(Keycode::new(code), key, time);
        }
        let until = Instant::now() + Duration::from_secs(20);
        while !out.exists() && Instant::now() < until {
            event_loop
                .dispatch(Some(Duration::from_millis(10)), &mut state)
                .unwrap();
            state.refresh();
        }
        state.shutdown();
        let report = std::fs::read_to_string(&out).expect("the program of Super + V reported");
        assert_eq!(
            report,
            format!(
                "display {}\nshell missing []\nsession missing [\"{}\"]\n",
                name.to_string_lossy(),
                shell_protocol::LAYER_SHELL
            ),
            "the session's socket named in WAYLAND_DISPLAY, everything the panel needs on the \
             shell socket next to it, layer-shell still not on the session's own"
        );
    }

    #[test]
    fn super_v_starts_a_program_that_finds_layer_shell_on_its_connection() {
        let dir = std::env::temp_dir().join(format!("compositor-q287-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::compositor_child",
                "--ignored",
                "--test-threads=1",
            ])
            .env(ROLE, "compositor")
            .env(OUT, dir.join("report"))
            .env("XDG_RUNTIME_DIR", &dir)
            // Never the session the tests run in (lot Q-280).
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY")
            .env_remove("SHERLOCKOS_BIN")
            .status()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            status.success(),
            "the program of Super + V misses a global it needs"
        );
    }
}
