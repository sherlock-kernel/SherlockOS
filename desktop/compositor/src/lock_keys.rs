//! The lock keys (lot D-80a): Caps Lock, Num Lock and Scroll Lock. xkb keeps their state for the
//! whole seat, whichever keyboard typed them. smithay says when it changes
//! (`SeatHandler::led_state_changed`) but lights no LED: the compositor gives that state to every
//! keyboard libinput has, those plugged in later and those found again after a console switch
//! included, so that the LEDs of all of them say the same. A real change, a key that locks or
//! unlocks, shows in the on-screen display of the media keys; the start of the session and a new
//! keymap show nothing. A new keymap (the layout changed in Control Room) keeps the locks as
//! they were: xkb starts it with none. See `docs/media-keys.md`.

use std::path::PathBuf;

use sherlock_ui::{caps_lock::Locks, osd::Kind};
use smithay::{
    input::keyboard::{KeyboardTarget, Layout, LedState, ModifiersState},
    reexports::input::{self, DeviceCapability},
    utils::SERIAL_COUNTER,
};

use crate::{State, osd::Level};

/// The keyboards whose LEDs follow xkb's, and what they were given last.
#[derive(Default)]
pub struct LockKeys {
    keyboards: Vec<input::Device>,
    /// The LEDs given last; `None` until a first change or keyboard.
    lit: Option<LedState>,
    /// A new keymap is being given: xkb drops the locks for an instant, then they are set back;
    /// the LEDs never see that instant.
    reloading: bool,
    /// `$XDG_RUNTIME_DIR/sherlockos-lock-keys`, where the password fields read Caps Lock (lot
    /// D-80d), and what it says.
    file: Option<PathBuf>,
    written: Option<Locks>,
}

impl LockKeys {
    /// The keyboards libinput has.
    pub(crate) fn keyboards(&self) -> &[input::Device] {
        &self.keyboards
    }
}

/// The lock a key changed, from the LEDs before it and after it: Caps Lock first, then Num Lock,
/// then Scroll Lock, if a key changed several at once. A LED the keymap does not have (`None`)
/// never changes.
pub fn changed(before: LedState, after: LedState) -> Option<(Kind, bool)> {
    [
        (Kind::CapsLock, before.caps, after.caps),
        (Kind::NumLock, before.num, after.num),
        (Kind::ScrollLock, before.scroll, after.scroll),
    ]
    .into_iter()
    .find_map(|(kind, before, after)| match (before, after) {
        (Some(before), Some(after)) if before != after => Some((kind, after)),
        _ => None,
    })
}

/// What the pill shows for a lock: on, or off (`muted`, as the microphone's).
pub fn level(kind: Kind, on: bool) -> Level {
    Level {
        kind,
        percent: if on { 100 } else { 0 },
        muted: !on,
    }
}

impl State {
    /// xkb's LEDs changed (smithay's `led_state_changed`): every keyboard lights them.
    pub(crate) fn leds_changed(&mut self, leds: LedState) {
        if !self.lock_keys.reloading {
            self.light_keyboards(leds);
        }
    }

    fn light_keyboards(&mut self, leds: LedState) {
        self.lock_keys.lit = Some(leds);
        let led = input::Led::from(leds);
        for device in &mut self.lock_keys.keyboards {
            device.led_update(led);
        }
        self.write_locks();
    }

    /// Tells the password fields the locks in `file` from now on (lot D-80d): iced does not say
    /// whether Caps Lock is on. Written now, then at each change, before the key reaches the
    /// window.
    pub fn tell_lock_keys(&mut self, file: Option<PathBuf>) {
        self.lock_keys.file = file;
        self.lock_keys.written = None;
        self.write_locks();
    }

    fn write_locks(&mut self) {
        let Some(file) = &self.lock_keys.file else {
            return;
        };
        let mods = self.modifiers();
        let locks = Locks {
            caps: mods.caps_lock,
            num: mods.num_lock,
        };
        if self.lock_keys.written == Some(locks) {
            return;
        }
        // A file renamed into place: a reader never sees half of it.
        let tmp = file.with_extension("new");
        let written =
            std::fs::write(&tmp, locks.to_text()).and_then(|()| std::fs::rename(&tmp, file));
        match written {
            Ok(()) => self.lock_keys.written = Some(locks),
            Err(err) => tracing::warn!("lock keys not written in {}: {err}", file.display()),
        }
    }

    /// The LEDs the keyboards were given last (the tests).
    pub fn keyboard_lights(&self) -> Option<LedState> {
        self.lock_keys.lit
    }

    /// xkb's LEDs now.
    pub fn seat_leds(&self) -> LedState {
        self.seat
            .get_keyboard()
            .map(|keyboard| keyboard.led_state())
            .unwrap_or_default()
    }

    /// xkb's modifiers now, the locks among them.
    pub fn modifiers(&self) -> ModifiersState {
        self.seat
            .get_keyboard()
            .map(|keyboard| keyboard.modifier_state())
            .unwrap_or_default()
    }

    /// A libinput device came: a keyboard takes the LEDs at once, and follows them.
    pub(crate) fn keyboard_added(&mut self, device: &input::Device) {
        if !device.has_capability(DeviceCapability::Keyboard) {
            return;
        }
        let mut device = device.clone();
        if let Some(keyboard) = self.seat.get_keyboard() {
            device.led_update(keyboard.led_state().into());
        }
        self.lock_keys.keyboards.push(device);
    }

    pub(crate) fn keyboard_removed(&mut self, device: &input::Device) {
        self.lock_keys.keyboards.retain(|d| d != device);
    }

    /// The session is active again: every keyboard takes the LEDs again, whatever another
    /// session or the console left on them.
    pub(crate) fn relight_keyboards(&mut self) {
        if let Some(keyboard) = self.seat.get_keyboard() {
            self.light_keyboards(keyboard.led_state());
        }
    }

    /// A key went through xkb: a lock it changed shows, with what it is now. Nested, the
    /// session around shows its own.
    pub(crate) fn lock_key_typed(&mut self, before: LedState) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        if let Some((kind, on)) = changed(before, keyboard.led_state()) {
            tracing::debug!(?kind, on, "lock key");
            if !self.nested {
                self.show_osd(level(kind, on), None);
            }
            if kind == Kind::NumLock {
                self.num_lock_moved();
            }
        }
    }

    /// Runs `apply`, which gives xkb a new keymap, and sets the locks back as they were
    /// before: no LED goes out, no pill shows.
    pub(crate) fn keeping_locks<R>(&mut self, apply: impl FnOnce(&mut Self) -> R) -> R {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return apply(self);
        };
        let before = keyboard.modifier_state();
        self.lock_keys.reloading = true;
        let result = apply(self);
        self.lock_keys.reloading = false;
        self.set_locks(before.caps_lock, before.num_lock);
        result
    }

    /// Sets Caps Lock and Num Lock: xkb, the client that has the keyboard, the LEDs.
    pub fn set_locks(&mut self, caps: bool, num: bool) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let mut mods = keyboard.modifier_state();
        if (mods.caps_lock, mods.num_lock) != (caps, num) {
            // smithay's `set_modifier_state` goes back to the first layout and tells no one:
            // the layout in use is set again, and the client that has the keyboard hears the
            // new modifiers.
            let layout = keyboard.with_xkb_state(self, |context| {
                context
                    .xkb()
                    .lock()
                    .map(|xkb| xkb.active_layout())
                    .unwrap_or_default()
            });
            mods.caps_lock = caps;
            mods.num_lock = num;
            keyboard.set_modifier_state(mods);
            if layout != Layout::default() {
                keyboard.with_xkb_state(self, |mut context| context.set_layout(layout));
            }
            if let Some(focus) = keyboard.current_focus() {
                let seat = self.seat.clone();
                let mods = keyboard.modifier_state();
                focus.modifiers(&seat, self, mods, SERIAL_COUNTER.next_serial());
            }
        }
        self.light_keyboards(keyboard.led_state());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leds(caps: bool, num: bool) -> LedState {
        LedState {
            num: Some(num),
            caps: Some(caps),
            scroll: Some(false),
        }
    }

    #[test]
    fn a_lock_that_changes_is_shown_with_its_state() {
        assert_eq!(changed(leds(false, true), leds(false, true)), None);
        assert_eq!(
            changed(leds(false, true), leds(true, true)),
            Some((Kind::CapsLock, true))
        );
        assert_eq!(
            changed(leds(true, true), leds(true, false)),
            Some((Kind::NumLock, false))
        );
        // Caps Lock first when a key changed both.
        assert_eq!(
            changed(leds(false, false), leds(true, true)),
            Some((Kind::CapsLock, true))
        );
        // A LED the keymap lacks never changes.
        let none = LedState::default();
        assert_eq!(changed(none, leds(true, true)), None);
        assert!(!level(Kind::NumLock, true).muted && level(Kind::NumLock, false).muted);
    }
}
