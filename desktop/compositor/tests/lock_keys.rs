//! The lock keys (lot D-80a): Caps Lock, Num Lock and Scroll Lock through `State::keyboard_key`,
//! as the real session sends them. A key that locks or unlocks shows its pill once, with its
//! state, and the LEDs given to the keyboards follow; the start of the session and a new keymap
//! show nothing, and a new keymap keeps the locks.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use compositor::{State, osd::Level};
    use desktop_config::keyboard::Config;
    use sherlock_ui::osd::Kind;
    use smithay::{
        backend::input::KeyState, input::keyboard::Keycode, reexports::calloop::EventLoop,
    };

    // xkb codes: the evdev codes of linux/input-event-codes.h, plus 8.
    const CAPS_LOCK: u32 = 58 + 8;
    const NUM_LOCK: u32 = 69 + 8;
    const SCROLL_LOCK: u32 = 70 + 8;
    const KEY_A: u32 = 30 + 8;

    fn tap(state: &mut State, code: u32) {
        state.keyboard_key(Keycode::new(code), KeyState::Pressed, 1);
        state.keyboard_key(Keycode::new(code), KeyState::Released, 2);
    }

    fn lock(kind: Kind, on: bool) -> Option<Level> {
        Some(compositor::lock_keys::level(kind, on))
    }

    fn session() -> (EventLoop<'static, State>, State) {
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((1920, 1080).into(), 1.0);
        (event_loop, state)
    }

    #[test]
    fn a_lock_key_shows_its_state_once_and_lights_the_keyboards() {
        let (_event_loop, mut state) = session();
        // Nothing at the start of the session.
        assert_eq!(state.osd_level(), None);
        assert_eq!(state.osd_shows(), 0);

        tap(&mut state, CAPS_LOCK);
        assert_eq!(state.osd_level(), lock(Kind::CapsLock, true));
        assert_eq!(state.osd_shows(), 1, "a press and its release: one pill");
        assert_eq!(state.keyboard_lights().and_then(|l| l.caps), Some(true));
        assert!(state.modifiers().caps_lock);

        // A letter changes no lock: no pill again.
        tap(&mut state, KEY_A);
        assert_eq!(state.osd_shows(), 1);

        tap(&mut state, CAPS_LOCK);
        assert_eq!(state.osd_level(), lock(Kind::CapsLock, false));
        assert_eq!(state.osd_shows(), 2);
        assert_eq!(state.keyboard_lights().and_then(|l| l.caps), Some(false));

        tap(&mut state, NUM_LOCK);
        assert_eq!(state.osd_level(), lock(Kind::NumLock, true));
        assert_eq!(state.keyboard_lights().and_then(|l| l.num), Some(true));
        tap(&mut state, NUM_LOCK);
        assert_eq!(state.osd_level(), lock(Kind::NumLock, false));
        assert_eq!(state.osd_shows(), 4);
    }

    #[test]
    fn scroll_lock_shows_when_the_keymap_lights_it() {
        let (_event_loop, mut state) = session();
        let lit = state.seat_leds().scroll.is_some();
        tap(&mut state, SCROLL_LOCK);
        // xkeyboard-config gives Scroll Lock a LED, which its key does not always lock: a pill
        // only when it changed.
        let changed = state.seat_leds().scroll == Some(true);
        assert_eq!(
            state.osd_level(),
            if changed {
                lock(Kind::ScrollLock, true)
            } else {
                None
            },
            "lit: {lit}"
        );
    }

    /// Lot D-80d: the password fields read Caps Lock in the runtime folder, written at each
    /// change before the key reaches the window.
    #[test]
    fn the_password_fields_are_told_the_locks() {
        use sherlock_ui::caps_lock::{CapsLock, Locks, read};
        let (_event_loop, mut state) = session();
        let dir = std::env::temp_dir().join(format!("lock-keys-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sherlockos-lock-keys");
        state.tell_lock_keys(Some(file.clone()));
        assert_eq!(read(&file), Locks::default(), "written at once");
        let mut caps = CapsLock::at(Some(file.clone()));
        state.keyboard_key(Keycode::new(CAPS_LOCK), KeyState::Pressed, 1);
        assert!(caps.refresh() && caps.on(), "on at the press");
        state.keyboard_key(Keycode::new(CAPS_LOCK), KeyState::Released, 2);
        tap(&mut state, NUM_LOCK);
        assert_eq!(
            read(&file),
            Locks {
                caps: true,
                num: true
            }
        );
        tap(&mut state, CAPS_LOCK);
        assert!(caps.refresh() && !caps.on());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_keymap_keeps_the_locks_and_shows_nothing() {
        let (_event_loop, mut state) = session();
        tap(&mut state, CAPS_LOCK);
        tap(&mut state, NUM_LOCK);
        let shows = state.osd_shows();
        // The layout changed in Control Room: xkb takes a new keymap.
        state.set_keyboard(Config {
            layout: Some("us".into()),
            ..Config::default()
        });
        assert_eq!(state.osd_shows(), shows, "no pill for a new keymap");
        let mods = state.modifiers();
        assert!(mods.caps_lock && mods.num_lock, "{mods:?}");
        let lights = state.keyboard_lights().unwrap();
        assert_eq!((lights.caps, lights.num), (Some(true), Some(true)));
        // And they still unlock with their key.
        tap(&mut state, CAPS_LOCK);
        assert_eq!(state.osd_level(), lock(Kind::CapsLock, false));
    }
}
