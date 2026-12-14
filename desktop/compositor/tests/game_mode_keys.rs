//! Issue #878 (lot J-47): in the game mode, the desktop's shortcuts opened desktop windows the
//! mode cannot show (Super + Space started the launcher on the reference laptop). They now go
//! to the game; the lock's and Super + G still act.
//!
//! Lot J-55: Super alone, pressed then released with nothing in between, opens « Accès rapide »
//! as Super + G does (the launcher on the desktop, lot Q-269).
//!
//! Its own test binary: it runs the compositor in the game mode (`SHERLOCKOS_MODE=game`), set
//! before any thread starts.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use compositor::{State, lock::Programs};
    use smithay::{
        backend::input::KeyState, input::keyboard::Keycode, reexports::calloop::EventLoop,
    };

    const KEY_SUPER: u32 = 125 + 8;
    const KEY_SPACE: u32 = 57 + 8;
    const KEY_COMMA: u32 = 51 + 8;
    const KEY_F4: u32 = 62 + 8;
    const KEY_L: u32 = 38 + 8;
    const KEY_G: u32 = 34 + 8;

    /// A program that writes its name in `dir` when it starts.
    fn program(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        let mark = dir.join(format!("{name}.started"));
        std::fs::write(&path, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn started(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".started"))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_desktop_s_shortcuts_go_to_the_game_the_lock_s_still_act() {
        // SAFETY: set before the compositor and any other thread of this binary start.
        unsafe { std::env::set_var("SHERLOCKOS_MODE", "game") };
        let dir = std::env::temp_dir().join(format!("game-mode-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The Games interface, `sherlockos-games` in `SHERLOCKOS_BIN`: each start writes its
        // arguments, one line, outside `dir` so that `started` does not see it.
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let asked = std::env::temp_dir().join(format!("game-mode-asked-{}", std::process::id()));
        let _ = std::fs::remove_file(&asked);
        let games = bin.join("sherlockos-games");
        let script = format!("#!/bin/sh\necho \"$@\" >> '{}'\n", asked.display());
        std::fs::write(&games, script).unwrap();
        std::fs::set_permissions(&games, std::fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: as above, before any thread.
        unsafe { std::env::set_var("SHERLOCKOS_BIN", &bin) };

        let mut event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((1280, 720).into(), 1.0);
        state.set_launcher_program(program(&dir, "launcher"));
        state.set_applications_program(program(&dir, "applications"));
        state.set_settings_program(program(&dir, "settings"));
        state.set_lock_programs(Programs {
            client: vec![OsString::from("sleep"), OsString::from("5")],
            rescue: Some(vec![OsString::from("false")]),
            swaylock: None,
        });

        let mut time = 0;
        let mut keys = |state: &mut State, codes: &[u32]| {
            for (code, pressed) in codes
                .iter()
                .map(|c| (*c, true))
                .chain(codes.iter().rev().map(|c| (*c, false)))
            {
                time += 1;
                let key = if pressed {
                    KeyState::Pressed
                } else {
                    KeyState::Released
                };
                state.keyboard_key(Keycode::new(code), key, time);
            }
        };
        keys(&mut state, &[KEY_SUPER, KEY_SPACE]);
        keys(&mut state, &[KEY_F4]);
        keys(&mut state, &[KEY_SUPER, KEY_COMMA]);
        // The gesture key alone: the launcher on the desktop, « Accès rapide » here (lot J-55).
        keys(&mut state, &[KEY_SUPER]);
        assert!(!state.overview_open(), "no Mission Control");
        // Super + G as well: one start each, Super + G's G makes its Super not alone.
        keys(&mut state, &[KEY_SUPER, KEY_G]);

        // A started program would have written its mark by now.
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            event_loop
                .dispatch(Some(Duration::from_millis(20)), &mut state)
                .unwrap();
        }
        assert_eq!(started(&dir), Vec::<String>::new(), "nothing started");
        let asked_for = std::fs::read_to_string(&asked).unwrap_or_default();
        assert_eq!(
            asked_for.lines().collect::<Vec<_>>(),
            ["--quick-access", "--quick-access"],
            "Super alone and Super + G open « Accès rapide », once each"
        );
        let _ = std::fs::remove_file(&asked);

        keys(&mut state, &[KEY_SUPER, KEY_L]);
        assert!(state.is_locked(), "Super + L still locks");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
