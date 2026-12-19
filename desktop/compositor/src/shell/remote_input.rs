//! The pointer and the keyboard driven by a paired device (lot AN-11): `sherlock_remote_input_v1`,
//! offered to the clients of the shell socket only (ADR 0021). `sherlockos-android` sends what
//! the phone used as touchpad and keyboard does (ADR 0079); each request goes through the same
//! entry points as the machine's own mouse and keyboard (`pointer_relative_motion`,
//! `pointer_button`, `keyboard_key`), so the focus, the shortcuts and the pointer's constraints
//! apply as they do to them.
//!
//! The narrow path, checked here, never in the client:
//!
//! - nothing while the session is locked, nor while Sherlock's consent window is shown: a phone
//!   never unlocks the session nor answers for the user;
//! - the buttons of a mouse only (BTN_LEFT to BTN_TASK), released when the client goes;
//! - a step or a scroll of 2000 pixels at most on each axis;
//! - the keys of KDE Connect's list only (`KEYS`), each pressed and released at once, never
//!   held; never the session's keys (Control + Alt with F1 to F12, Backspace or Delete);
//! - a text typed with the keys of the layout in use (a character no key gives is left out),
//!   256 characters at most a request.
//!
//! Version 2 is the portal's RemoteDesktop (an application the user let control the desktop:
//! AnyDesk, RustDesk): the pointer to a point of a shared screen or window, any key of a
//! keyboard held and released (not the power keys, not the session's), a symbol by the key of
//! the layout that gives it, the wheel by steps. What a client holds is released when it goes.

use std::sync::Mutex;

use shell_protocol::remote_input::server::sherlock_remote_input_v1::{self, SherlockRemoteInputV1};
use smithay::{
    backend::input::{AxisSource, ButtonState, KeyState},
    input::{
        keyboard::{Keycode, xkb},
        pointer::AxisFrame,
    },
    reexports::wayland_server::{
        Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, backend::ClientId,
    },
    utils::{Logical, Point, Rectangle},
};

use crate::State;

const VERSION: u32 = 2;

/// Linux's codes of the buttons of a mouse: BTN_LEFT to BTN_TASK.
pub const BUTTONS: std::ops::RangeInclusive<u32> = 0x110..=0x117;
/// The highest key code of a keyboard taken from afar (KEY_MICMUTE).
pub const MAX_KEY: u32 = 248;
/// The keys never pressed from afar: power, sleep, wake up, suspend.
pub const POWER_KEYS: [u32; 4] = [116, 142, 143, 205];
/// The most steps of a wheel a request.
pub const MAX_WHEEL: i32 = 100;
/// The longest step or scroll a request, in logical pixels on each axis.
pub const MAX_STEP: f64 = 2000.0;
/// The most characters typed a request.
pub const MAX_TEXT: usize = 256;

/// Linux's key codes.
const KEY_ESC: u32 = 1;
const KEY_BACKSPACE: u32 = 14;
const KEY_TAB: u32 = 15;
const KEY_ENTER: u32 = 28;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_LEFTALT: u32 = 56;
const KEY_F1: u32 = 59;
const KEY_F10: u32 = 68;
const KEY_SCROLLLOCK: u32 = 70;
const KEY_F11: u32 = 87;
const KEY_F12: u32 = 88;
const KEY_SYSRQ: u32 = 99;
const KEY_RIGHTALT: u32 = 100;
const KEY_LINEFEED: u32 = 101;
const KEY_HOME: u32 = 102;
const KEY_UP: u32 = 103;
const KEY_PAGEUP: u32 = 104;
const KEY_LEFT: u32 = 105;
const KEY_RIGHT: u32 = 106;
const KEY_END: u32 = 107;
const KEY_DOWN: u32 = 108;
const KEY_PAGEDOWN: u32 = 109;
const KEY_INSERT: u32 = 110;
const KEY_DELETE: u32 = 111;
const KEY_LEFTMETA: u32 = 125;
const KEY_RIGHTCTRL: u32 = 97;

/// The keys a device may press: KDE Connect's special keys (`SpecialKeysMap` of
/// kdeconnect-kde's `plugins/mousepad`), and Insert.
pub const KEYS: [u32; 33] = [
    KEY_ESC,
    KEY_BACKSPACE,
    KEY_TAB,
    KEY_ENTER,
    KEY_LEFTCTRL,
    KEY_LEFTSHIFT,
    KEY_LEFTALT,
    KEY_LEFTMETA,
    KEY_SCROLLLOCK,
    KEY_SYSRQ,
    KEY_LINEFEED,
    KEY_HOME,
    KEY_UP,
    KEY_PAGEUP,
    KEY_LEFT,
    KEY_RIGHT,
    KEY_END,
    KEY_DOWN,
    KEY_PAGEDOWN,
    KEY_INSERT,
    KEY_DELETE,
    KEY_F1,
    KEY_F1 + 1,
    KEY_F1 + 2,
    KEY_F1 + 3,
    KEY_F1 + 4,
    KEY_F1 + 5,
    KEY_F1 + 6,
    KEY_F1 + 7,
    KEY_F1 + 8,
    KEY_F10,
    KEY_F11,
    KEY_F12,
];

/// The modifiers of the protocol, and the key each one is.
const MODIFIERS: [(u32, u32); 4] = [
    (1, KEY_LEFTSHIFT),
    (2, KEY_LEFTCTRL),
    (4, KEY_LEFTALT),
    (8, KEY_LEFTMETA),
];
const CTRL: u32 = 2;
const ALT: u32 = 4;

/// Whether `code` with `modifiers` is one of the session's keys: the console switch and the
/// way out, which only the machine's own keyboard may press.
pub fn is_session_key(code: u32, modifiers: u32) -> bool {
    let ctrl_alt = modifiers & CTRL != 0 && modifiers & ALT != 0;
    let function = (KEY_F1..=KEY_F10).contains(&code) || code == KEY_F11 || code == KEY_F12;
    ctrl_alt && (function || code == KEY_BACKSPACE || code == KEY_DELETE)
}

/// Whether a key of `code` may be held from afar (version 2).
pub fn is_keyboard_key(code: u32) -> bool {
    (1..=MAX_KEY).contains(&code) && !POWER_KEYS.contains(&code)
}

/// The modifiers of the protocol that the keys `held` make.
fn modifiers_of(held: &[u32]) -> u32 {
    let mut modifiers = 0;
    if held
        .iter()
        .any(|k| [KEY_LEFTCTRL, KEY_RIGHTCTRL].contains(k))
    {
        modifiers |= CTRL;
    }
    if held.iter().any(|k| [KEY_LEFTALT, KEY_RIGHTALT].contains(k)) {
        modifiers |= ALT;
    }
    modifiers
}

/// What a client pressed and did not release.
#[derive(Default)]
pub(crate) struct Held(Mutex<Pressed>);

#[derive(Default)]
pub(crate) struct Pressed {
    buttons: Vec<u32>,
    /// Keys by Linux's code.
    keys: Vec<u32>,
    /// Symbols: the keysym, its key, the modifiers pressed around it.
    syms: Vec<(u32, u32, Vec<u32>)>,
}

pub(super) fn create_global(dh: &DisplayHandle) {
    dh.create_global::<State, SherlockRemoteInputV1, ()>(VERSION, ());
}

/// Milliseconds and microseconds of the monotonic clock, as libinput stamps its events.
fn now() -> (u32, u64) {
    let time = smithay::reexports::rustix::time::clock_gettime(
        smithay::reexports::rustix::time::ClockId::Monotonic,
    );
    let us = u64::try_from(time.tv_sec).unwrap_or(0) * 1_000_000
        + u64::try_from(time.tv_nsec).unwrap_or(0) / 1000;
    (
        u32::try_from((us / 1000) & u64::from(u32::MAX)).unwrap_or(0),
        us,
    )
}

fn bounded(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(-MAX_STEP, MAX_STEP)
    } else {
        0.0
    }
}

/// The logical point of `area` at `(x, y)` of a frame `width` × `height` showing it, kept
/// inside.
pub fn position_in(
    area: Rectangle<f64, Logical>,
    (x, y): (f64, f64),
    (width, height): (u32, u32),
) -> Point<f64, Logical> {
    let fraction = |at: f64, of: u32| match at.is_finite() {
        true => (at / f64::from(of.max(1))).clamp(0.0, 1.0),
        false => 0.0,
    };
    // The last pixel's edge is outside: kept a little before it.
    let inside = |length: f64| (length - 0.01).max(0.0);
    Point::from((
        area.loc.x + inside(area.size.w).min(fraction(x, width) * area.size.w),
        area.loc.y + inside(area.size.h).min(fraction(y, height) * area.size.h),
    ))
}

impl State {
    /// Whether a paired device may drive the pointer and the keyboard now.
    fn remote_input_allowed(&self) -> bool {
        !self.is_locked() && !self.greeter && !self.consent_shown()
    }

    /// The pointer moves by `(dx, dy)`, as by the mouse.
    pub fn remote_motion(&mut self, dx: f64, dy: f64) {
        if !self.remote_input_allowed() {
            return;
        }
        let delta = Point::from((bounded(dx), bounded(dy)));
        let (time, utime) = now();
        self.pointer_relative_motion(delta, delta, utime, time);
    }

    /// A button pressed or released, as by the mouse. Returns whether it was taken.
    pub fn remote_button(&mut self, button: u32, pressed: bool) -> bool {
        // A release always passes: a button pressed before a lock is not left held.
        if !BUTTONS.contains(&button) || (pressed && !self.remote_input_allowed()) {
            return false;
        }
        let state = match pressed {
            true => ButtonState::Pressed,
            false => ButtonState::Released,
        };
        self.pointer_button(button, state, now().0);
        true
    }

    /// A scroll of `(dx, dy)` pixels, as with two fingers on a touchpad.
    pub fn remote_scroll(&mut self, dx: f64, dy: f64) {
        if !self.remote_input_allowed() || self.picking_area() {
            return;
        }
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        self.note_input();
        let mut frame = AxisFrame::new(now().0).source(AxisSource::Finger);
        for (axis, amount) in [
            (smithay::backend::input::Axis::Horizontal, bounded(dx)),
            (smithay::backend::input::Axis::Vertical, bounded(dy)),
        ] {
            if amount != 0.0 {
                frame = frame.value(axis, amount);
            }
        }
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// Presses then releases the xkb codes of `keys`, in order, then in reverse.
    fn press_around(&mut self, around: &[u32], key: u32) {
        let (time, _) = now();
        for code in around {
            self.keyboard_key(Keycode::new(code + 8), KeyState::Pressed, time);
        }
        self.keyboard_key(Keycode::new(key + 8), KeyState::Pressed, time);
        self.keyboard_key(Keycode::new(key + 8), KeyState::Released, time);
        for code in around.iter().rev() {
            self.keyboard_key(Keycode::new(code + 8), KeyState::Released, time);
        }
    }

    /// A key pressed and released with `modifiers` held. Returns whether it was taken.
    pub fn remote_key(&mut self, code: u32, modifiers: u32) -> bool {
        if !self.remote_input_allowed() || !KEYS.contains(&code) || is_session_key(code, modifiers)
        {
            return false;
        }
        let around: Vec<u32> = MODIFIERS
            .iter()
            .filter(|(bit, key)| modifiers & bit != 0 && *key != code)
            .map(|(_, key)| *key)
            .collect();
        self.press_around(&around, code);
        true
    }

    /// The pointer to `(x, y)` of a frame `size` pixels wide showing `area`, scaled to it and
    /// kept inside.
    fn remote_motion_in(
        &mut self,
        area: Rectangle<f64, Logical>,
        (x, y): (f64, f64),
        (width, height): (u32, u32),
    ) {
        if !self.remote_input_allowed() || width == 0 || height == 0 {
            return;
        }
        let point = position_in(area, (x, y), (width, height));
        self.pointer_motion(point, now().0);
    }

    /// The pointer to `(x, y)` of a frame `size` showing the screen `output`.
    pub fn remote_motion_absolute(&mut self, output: &str, at: (f64, f64), size: (u32, u32)) {
        let screen = self.space.outputs().find(|o| o.name() == output).cloned();
        let Some(area) = screen.and_then(|o| self.space.output_geometry(&o)) else {
            return;
        };
        self.remote_motion_in(area.to_f64(), at, size);
    }

    /// The pointer to `(x, y)` of a frame `size` showing the window of the foreign toplevel
    /// `identifier`.
    pub fn remote_motion_window(&mut self, identifier: &str, at: (f64, f64), size: (u32, u32)) {
        let window = self.listed_window(identifier);
        let Some(area) = window.and_then(|w| self.space.element_geometry(&w)) else {
            return;
        };
        self.remote_motion_in(area.to_f64(), at, size);
    }

    /// `steps` of a wheel on `axis` (0: vertical, 1: horizontal).
    pub fn remote_wheel(&mut self, axis: u32, steps: i32) {
        if !self.remote_input_allowed() || self.picking_area() || steps == 0 {
            return;
        }
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        self.note_input();
        let axis = match axis {
            1 => smithay::backend::input::Axis::Horizontal,
            _ => smithay::backend::input::Axis::Vertical,
        };
        let steps = steps.clamp(-MAX_WHEEL, MAX_WHEEL);
        let frame = AxisFrame::new(now().0)
            .source(AxisSource::Wheel)
            .value(axis, 15.0 * f64::from(steps))
            .v120(axis, 120 * steps);
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// A key of `code` pressed or released, `held` the keys this client holds. Returns whether
    /// it was taken.
    pub fn remote_key_state(&mut self, code: u32, pressed: bool, held: &mut Vec<u32>) -> bool {
        if pressed {
            let refused = !self.remote_input_allowed()
                || !is_keyboard_key(code)
                || is_session_key(code, modifiers_of(held))
                || held.contains(&code);
            if refused {
                return false;
            }
            held.push(code);
        } else {
            // Only a key this client holds is released.
            let Some(at) = held.iter().position(|k| *k == code) else {
                return false;
            };
            held.remove(at);
        }
        let state = match pressed {
            true => KeyState::Pressed,
            false => KeyState::Released,
        };
        self.keyboard_key(Keycode::new(code + 8), state, now().0);
        true
    }

    /// The key that gives `sym` pressed, with Shift or AltGr when its level asks, or released
    /// with them. Returns whether it was taken.
    pub(crate) fn remote_keysym_state(
        &mut self,
        sym: u32,
        pressed: bool,
        held: &mut Pressed,
    ) -> bool {
        let time = now().0;
        if !pressed {
            let Some(at) = held.syms.iter().position(|(s, _, _)| *s == sym) else {
                return false;
            };
            let (_, code, around) = held.syms.remove(at);
            self.keyboard_key(Keycode::new(code + 8), KeyState::Released, time);
            for key in around.iter().rev() {
                self.keyboard_key(Keycode::new(key + 8), KeyState::Released, time);
            }
            return true;
        }
        if !self.remote_input_allowed() || held.syms.iter().any(|(s, _, _)| *s == sym) {
            return false;
        }
        let Some((code, level)) = self.key_for(xkb::Keysym::new(sym)) else {
            tracing::debug!(sym, "remote input: no key gives the symbol");
            return false;
        };
        let all_held: Vec<u32> = (held.keys.iter())
            .chain(held.syms.iter().flat_map(|(_, c, a)| a.iter().chain([c])))
            .copied()
            .collect();
        if !is_keyboard_key(code) || is_session_key(code, modifiers_of(&all_held)) {
            return false;
        }
        let shift_held = [KEY_LEFTSHIFT, 54].iter().any(|k| all_held.contains(k));
        let mut around = Vec::new();
        if level & 1 != 0 && !shift_held {
            around.push(KEY_LEFTSHIFT);
        }
        if level & 2 != 0 && !all_held.contains(&KEY_RIGHTALT) {
            around.push(KEY_RIGHTALT);
        }
        for key in &around {
            self.keyboard_key(Keycode::new(key + 8), KeyState::Pressed, time);
        }
        self.keyboard_key(Keycode::new(code + 8), KeyState::Pressed, time);
        held.syms.push((sym, code, around));
        true
    }

    /// The Linux key code and the level that give `sym` in the layout in use.
    fn key_for(&mut self, sym: xkb::Keysym) -> Option<(u32, u32)> {
        let keyboard = self.seat.get_keyboard()?;
        keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().ok()?;
            let layout = xkb.active_layout().0;
            // SAFETY: the keymap is only read while the lock is held; no reference to it
            // outlives this closure.
            let keymap = unsafe { xkb.keymap() };
            let (min, max) = (keymap.min_keycode().raw(), keymap.max_keycode().raw());
            (0..4u32).find_map(|level| {
                (min.max(8)..=max).find_map(|raw| {
                    let key = Keycode::new(raw);
                    (level < keymap.num_levels_for_key(key, layout)
                        && keymap
                            .key_get_syms_by_level(key, layout, level)
                            .contains(&sym))
                    .then_some((raw - 8, level))
                })
            })
        })
    }

    /// `text` typed with the keys of the layout in use, `modifiers` held around each character.
    /// Returns the characters typed.
    pub fn remote_text(&mut self, text: &str, modifiers: u32) -> usize {
        if !self.remote_input_allowed() {
            return 0;
        }
        let mut typed = 0;
        for c in text.chars().take(MAX_TEXT) {
            let found = match c {
                '\n' | '\r' => Some((KEY_ENTER, 0)),
                '\t' => Some((KEY_TAB, 0)),
                c if c.is_control() => None,
                c => self.key_for(xkb::utf32_to_keysym(u32::from(c))),
            };
            let Some((code, level)) = found else {
                tracing::debug!("remote input: no key gives {c:?}");
                continue;
            };
            if is_session_key(code, modifiers) {
                continue;
            }
            let mut around: Vec<u32> = MODIFIERS
                .iter()
                .filter(|(bit, _)| modifiers & bit != 0)
                .map(|(_, key)| *key)
                .collect();
            // Level 2: Shift; 3: AltGr; 4: both.
            if level & 1 != 0 && !around.contains(&KEY_LEFTSHIFT) {
                around.push(KEY_LEFTSHIFT);
            }
            if level & 2 != 0 {
                around.push(KEY_RIGHTALT);
            }
            self.press_around(&around, code);
            typed += 1;
        }
        typed
    }
}

impl GlobalDispatch<SherlockRemoteInputV1, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<SherlockRemoteInputV1>,
        _: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, Held::default());
    }

    fn can_view(client: Client, _: &()) -> bool {
        super::is_shell_client(&client)
    }
}

impl Dispatch<SherlockRemoteInputV1, Held> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &SherlockRemoteInputV1,
        request: sherlock_remote_input_v1::Request,
        held: &Held,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use sherlock_remote_input_v1::Request;
        match request {
            Request::Motion { dx, dy } => state.remote_motion(dx, dy),
            Request::Button { button, pressed } => {
                let pressed = pressed != 0;
                if state.remote_button(button, pressed)
                    && let Ok(mut held) = held.0.lock()
                {
                    held.buttons.retain(|b| *b != button);
                    if pressed {
                        held.buttons.push(button);
                    }
                }
            }
            Request::Scroll { dx, dy } => state.remote_scroll(dx, dy),
            Request::Key { code, modifiers } => {
                if !state.remote_key(code, modifiers) {
                    tracing::info!(code, modifiers, "remote input: a key refused");
                }
            }
            Request::Text { text, modifiers } => {
                state.remote_text(&text, modifiers);
            }
            Request::MotionAbsolute {
                output,
                x,
                y,
                width,
                height,
            } => state.remote_motion_absolute(&output, (x, y), (width, height)),
            Request::MotionWindow {
                identifier,
                x,
                y,
                width,
                height,
            } => state.remote_motion_window(&identifier, (x, y), (width, height)),
            Request::KeyState { code, pressed } => {
                if let Ok(mut held) = held.0.lock()
                    && !state.remote_key_state(code, pressed != 0, &mut held.keys)
                    && pressed != 0
                {
                    tracing::info!(code, "remote input: a key refused");
                }
            }
            Request::KeysymState { keysym, pressed } => {
                if let Ok(mut held) = held.0.lock() {
                    state.remote_keysym_state(keysym, pressed != 0, &mut held);
                }
            }
            Request::Wheel { axis, steps } => state.remote_wheel(axis, steps),
            Request::Destroy => {}
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &SherlockRemoteInputV1, held: &Held) {
        // What a device that goes held is released.
        let pressed = held.0.lock().map(|mut h| std::mem::take(&mut *h));
        let mut pressed = pressed.unwrap_or_default();
        for button in std::mem::take(&mut pressed.buttons) {
            state.remote_button(button, false);
        }
        for code in pressed.keys.clone() {
            state.remote_key_state(code, false, &mut pressed.keys);
        }
        for sym in pressed.syms.iter().map(|(s, _, _)| *s).collect::<Vec<_>>() {
            state.remote_keysym_state(sym, false, &mut pressed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sessions_keys_are_never_pressed_from_afar() {
        assert!(is_session_key(KEY_F1 + 1, CTRL | ALT));
        assert!(is_session_key(KEY_F12, CTRL | ALT | 1));
        assert!(is_session_key(KEY_BACKSPACE, CTRL | ALT));
        assert!(is_session_key(KEY_DELETE, CTRL | ALT));
        assert!(!is_session_key(KEY_F1 + 3, ALT));
        assert!(!is_session_key(KEY_DELETE, CTRL));
        assert!(!is_session_key(KEY_BACKSPACE, 0));
        assert!(KEYS.iter().all(|k| *k != 0));
    }

    #[test]
    fn the_keys_of_a_keyboard_but_the_power_ones() {
        assert!(is_keyboard_key(30));
        assert!(is_keyboard_key(KEY_LEFTMETA));
        assert!(!is_keyboard_key(0));
        assert!(!is_keyboard_key(116), "power");
        assert!(!is_keyboard_key(205), "suspend");
        assert!(!is_keyboard_key(MAX_KEY + 1));
        assert_eq!(modifiers_of(&[KEY_RIGHTCTRL, KEY_RIGHTALT]), CTRL | ALT);
        assert_eq!(modifiers_of(&[KEY_LEFTSHIFT]), 0);
    }

    #[test]
    fn a_point_of_a_frame_is_scaled_to_its_area_and_kept_inside() {
        let area = Rectangle::new((1920.0, 0.0).into(), (1280.0, 800.0).into());
        // A frame in pixels at scale 2.
        let at = position_in(area, (1280.0, 400.0), (2560, 1600));
        assert_eq!((at.x, at.y), (1920.0 + 640.0, 200.0));
        let edge = position_in(area, (1e9, -5.0), (2560, 1600));
        assert!(edge.x < 1920.0 + 1280.0 && edge.x > 1920.0 + 1279.0);
        assert_eq!(edge.y, 0.0);
        let nan = position_in(area, (f64::NAN, 0.0), (2560, 1600));
        assert_eq!(nan.x, 1920.0);
    }
}
