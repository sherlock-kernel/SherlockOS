//! Keys for X11 applications that listen to the whole keyboard (lot J-16, ADR 0064). Discord
//! under XWayland takes its push to talk and its other keybinds from the X server (XInput2's raw
//! events, XRecord), which only hears the keys of its own windows: with a game, or any Wayland
//! window, in front, push to talk did nothing.
//!
//! While Discord has an X11 window, mapped or hidden in its tray, and the keyboard is not on a
//! window of XWayland, some keys also go to XWayland's `wl_keyboard`, without a `wl_keyboard.enter`
//! and without moving the X input focus: the X server records them, its raw events and XRecord
//! report them, and no window receives them, the X input focus being none (smithay's window
//! manager sets it so when an X11 window loses the keyboard). Which keys is `x11-keys` of
//! `keyboard.conf`: by default those that type no character, those held with Ctrl, Alt or Super,
//! and the mouse's side buttons; never what is typed. The release of a key goes where its press
//! went, so that no key stays down for the X server.

use desktop_config::keyboard::X11Keys;
use smithay::{
    backend::input::{ButtonState, KeyState},
    input::keyboard::{Keycode, Keysym, ModifiersState, xkb},
    reexports::wayland_server::{
        Client, Resource as _,
        protocol::{wl_keyboard, wl_pointer, wl_surface::WlSurface},
    },
    utils::SERIAL_COUNTER,
    wayland::seat::WaylandFocus as _,
    xwayland::X11Surface,
};

use crate::State;

/// What decides whether a key goes to XWayland too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// It types a character with the modifiers held, Enter, Tab, Backspace, Delete and Escape
    /// included, or it is a dead key or Compose, which start one.
    pub types: bool,
    /// Ctrl, Alt or Super is held. Not Shift nor AltGr: they type capitals and symbols.
    pub held: bool,
}

impl Key {
    /// The key whose symbol, with the modifiers applied, is `sym`.
    pub fn of(sym: Keysym, mods: &ModifiersState) -> Self {
        let raw = sym.raw();
        let dead = (Keysym::dead_grave.raw()..=Keysym::dead_greek.raw()).contains(&raw);
        Self {
            types: xkb::keysym_to_utf32(sym) != 0 || dead || sym == Keysym::Multi_key,
            held: mods.ctrl || mods.alt || mods.logo,
        }
    }
}

/// Whether a press of `key` goes to XWayland too, under `setting`.
pub fn forwards_key(setting: X11Keys, key: Key) -> bool {
    match setting {
        X11Keys::Never => false,
        X11Keys::Safe => !key.types || key.held,
        X11Keys::All => true,
    }
}

/// The first button past the wheel's: the side buttons, forward, back, task.
const BTN_SIDE: u32 = 0x113;
/// The first code of joysticks, past the mouse's buttons.
const BTN_JOYSTICK: u32 = 0x120;

/// Whether a press of the mouse button `button` goes to XWayland too. Never the left, right and
/// middle buttons, which click: only the side buttons, push to talk's usual ones.
pub fn forwards_button(setting: X11Keys, button: u32) -> bool {
    setting != X11Keys::Never && (BTN_SIDE..BTN_JOYSTICK).contains(&button)
}

/// XWayland's client, Discord's X11 windows, and the keys and buttons forwarded and still down.
#[derive(Debug, Default)]
pub struct Forwarding {
    xwayland: Option<Client>,
    listeners: Vec<X11Surface>,
    keys: Vec<Keycode>,
    buttons: Vec<u32>,
}

impl Forwarding {
    /// XWayland started (its client), or stopped (`None`).
    pub(crate) fn set_xwayland(&mut self, client: Option<Client>) {
        self.xwayland = client;
        self.keys.clear();
        self.buttons.clear();
    }

    /// An X11 window maps: Discord's are kept until they are destroyed, hidden in the tray too.
    pub(crate) fn note_window(&mut self, surface: &X11Surface) {
        self.listeners.retain(|s| s.alive());
        let names = [surface.class(), surface.instance()];
        if crate::game_panel::is_discord(names.iter().map(String::as_str))
            && !self.listeners.contains(surface)
        {
            self.listeners.push(surface.clone());
        }
    }

    /// An X11 window listens.
    fn listened(&self) -> bool {
        self.listeners.iter().any(|s| s.alive())
    }
}

/// Whether `surface` is XWayland's.
fn of_xwayland(surface: Option<&WlSurface>, xwayland: &Client) -> bool {
    surface.and_then(|s| s.client()).map(|c| c.id()) == Some(xwayland.id())
}

/// Moves `code` out of `down`; whether it was there.
fn take<T: PartialEq>(down: &mut Vec<T>, code: &T) -> bool {
    let len = down.len();
    down.retain(|c| c != code);
    down.len() < len
}

impl State {
    /// A key went to the window with the keyboard: XWayland gets it too if `key` says so (its
    /// press), or if it got its press (its release).
    pub(crate) fn forward_key_to_x11(
        &mut self,
        code: Keycode,
        state: KeyState,
        time: u32,
        key: Key,
    ) {
        let setting = self.keyboard_setting.config().x11_keys;
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let Some(xwayland) = self.x11_keys.xwayland.clone() else {
            return;
        };
        let focus = keyboard.current_focus();
        let to_xwayland = of_xwayland(
            focus.as_ref().and_then(|f| f.wl_surface()).as_deref(),
            &xwayland,
        );
        let send = match state {
            KeyState::Pressed => {
                let send = self.x11_keys.listened()
                    && !self.greeter
                    && !self.is_locked()
                    && !to_xwayland
                    && forwards_key(setting, key);
                if send {
                    self.x11_keys.keys.push(code);
                }
                send
            }
            // XWayland with the keyboard since: the release went to it the usual way.
            KeyState::Released => take(&mut self.x11_keys.keys, &code) && !to_xwayland,
        };
        if !send {
            return;
        }
        let (serial, key_state) = (
            SERIAL_COUNTER.next_serial(),
            wl_keyboard::KeyState::from(state),
        );
        for kbd in keyboard.client_keyboards(&xwayland) {
            kbd.key(serial.into(), time, code.raw().saturating_sub(8), key_state);
        }
    }

    /// A mouse button: XWayland gets it too if the setting forwards it and the pointer is not
    /// on one of its windows (its press), or if it got its press (its release).
    pub(crate) fn forward_button_to_x11(&mut self, button: u32, state: ButtonState, time: u32) {
        let setting = self.keyboard_setting.config().x11_keys;
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let Some(xwayland) = self.x11_keys.xwayland.clone() else {
            return;
        };
        let to_xwayland = of_xwayland(pointer.current_focus().as_ref(), &xwayland);
        let send = match state {
            ButtonState::Pressed => {
                let send = self.x11_keys.listened()
                    && !self.greeter
                    && !self.is_locked()
                    && !to_xwayland
                    && forwards_button(setting, button);
                if send {
                    self.x11_keys.buttons.push(button);
                }
                send
            }
            ButtonState::Released => take(&mut self.x11_keys.buttons, &button) && !to_xwayland,
        };
        if !send {
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        let button_state = wl_pointer::ButtonState::from(state);
        for ptr in pointer.client_pointers(&xwayland) {
            ptr.button(serial.into(), time, button, button_state);
            if ptr.version() >= 5 {
                ptr.frame();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(ctrl: bool, alt: bool, logo: bool, shift: bool) -> ModifiersState {
        ModifiersState {
            ctrl,
            alt,
            logo,
            shift,
            ..ModifiersState::default()
        }
    }

    #[test]
    fn what_types_is_told_apart_from_what_does_not() {
        let none = mods(false, false, false, false);
        for sym in [
            Keysym::a,
            Keysym::A,
            Keysym::eacute,
            Keysym::_1,
            Keysym::space,
            Keysym::Return,
            Keysym::BackSpace,
            Keysym::Tab,
            Keysym::KP_1,
            Keysym::EuroSign,
            Keysym::dead_circumflex,
            Keysym::Multi_key,
        ] {
            assert!(Key::of(sym, &none).types, "{sym:?}");
        }
        for sym in [
            Keysym::F1,
            Keysym::F13,
            Keysym::F24,
            Keysym::Control_L,
            Keysym::Alt_L,
            Keysym::Shift_L,
            Keysym::Super_L,
            Keysym::ISO_Level3_Shift,
            Keysym::Caps_Lock,
            Keysym::Scroll_Lock,
            Keysym::Pause,
            Keysym::Insert,
            Keysym::Home,
            Keysym::Left,
            Keysym::KP_End,
            Keysym::XF86_AudioMute,
        ] {
            assert!(!Key::of(sym, &none).types, "{sym:?}");
        }
    }

    #[test]
    fn safe_never_forwards_what_is_typed() {
        let typed = |ctrl, alt, logo, shift| Key::of(Keysym::a, &mods(ctrl, alt, logo, shift));
        let f13 = Key::of(Keysym::F13, &mods(false, false, false, false));
        let safe = X11Keys::Safe;
        assert!(forwards_key(safe, f13));
        assert!(!forwards_key(safe, typed(false, false, false, false)));
        assert!(
            !forwards_key(safe, typed(false, false, false, true)),
            "Shift types"
        );
        assert!(
            forwards_key(safe, typed(true, false, false, false)),
            "Ctrl + A"
        );
        assert!(
            forwards_key(safe, typed(false, true, false, false)),
            "Alt + A"
        );
        assert!(
            forwards_key(safe, typed(false, false, true, false)),
            "Super + A"
        );
        // AltGr + E types €: AltGr is not a held modifier.
        let euro = Key::of(Keysym::EuroSign, &ModifiersState::default());
        assert!(!forwards_key(safe, euro));
        assert!(!forwards_key(
            safe,
            Key::of(Keysym::Return, &ModifiersState::default())
        ));

        assert!(!forwards_key(X11Keys::Never, f13));
        assert!(forwards_key(
            X11Keys::All,
            typed(false, false, false, false)
        ));
    }

    #[test]
    fn only_the_side_buttons_of_the_mouse_are_forwarded() {
        for setting in [X11Keys::Safe, X11Keys::All] {
            assert!(!forwards_button(setting, 0x110), "left");
            assert!(!forwards_button(setting, 0x111), "right");
            assert!(!forwards_button(setting, 0x112), "middle");
            for side in 0x113..=0x117 {
                assert!(forwards_button(setting, side), "{side:#x}");
            }
            assert!(!forwards_button(setting, 0x120), "a joystick's");
        }
        assert!(!forwards_button(X11Keys::Never, 0x113));
    }
}
