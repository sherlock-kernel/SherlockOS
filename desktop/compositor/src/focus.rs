//! Keyboard target: the surface of a Wayland window, or an X11 window.
//!
//! An X11 window does not get the keyboard through its Wayland surface alone: the window
//! manager must also give it the focus on the X side (`SetInputFocus` or `WM_TAKE_FOCUS`), which
//! `X11Surface` does. Hence this type, instead of `WlSurface`.

use std::borrow::Cow;

use smithay::{
    backend::input::KeyState,
    input::{
        Seat,
        keyboard::{KeyboardTarget, KeysymHandle, ModifiersState},
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{IsAlive, Serial},
    wayland::seat::WaylandFocus,
    xwayland::X11Surface,
};

use crate::State;

/// What has the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyboardFocus {
    /// Main surface of an xdg-shell window.
    Wayland(WlSurface),
    /// Managed X11 window, served by XWayland.
    X11(X11Surface),
}

impl IsAlive for KeyboardFocus {
    fn alive(&self) -> bool {
        match self {
            Self::Wayland(surface) => surface.alive(),
            Self::X11(surface) => surface.alive(),
        }
    }
}

impl WaylandFocus for KeyboardFocus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        match self {
            Self::Wayland(surface) => Some(Cow::Borrowed(surface)),
            Self::X11(surface) => surface.wl_surface().map(Cow::Owned),
        }
    }
}

impl KeyboardTarget<State> for KeyboardFocus {
    fn enter(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        keys: Vec<KeysymHandle<'_>>,
        serial: Serial,
    ) {
        match self {
            Self::Wayland(surface) => KeyboardTarget::enter(surface, seat, data, keys, serial),
            Self::X11(surface) => KeyboardTarget::enter(surface, seat, data, keys, serial),
        }
        data.leave_text_input_if_locked();
    }

    /// smithay sets the X focus to `None` when an X11 window loses the keyboard. From one X11
    /// window to another that takes it with `SetInputFocus`, that step is skipped (lot Q-283):
    /// the new window gets the X focus straight away. A window the application focused itself
    /// (Steam's dialog, as it shows it) otherwise saw a `FocusOut` then a `FocusIn`, and a menu
    /// or a dialog that closes when it loses the focus closed.
    fn leave(&self, seat: &Seat<State>, data: &mut State, serial: Serial) {
        match self {
            Self::Wayland(surface) => KeyboardTarget::leave(surface, seat, data, serial),
            Self::X11(surface) if data.x11_handover && takes_focus_input(surface) => {
                if let Some(surface) = surface.wl_surface() {
                    KeyboardTarget::leave(&surface, seat, data, serial);
                }
            }
            Self::X11(surface) => KeyboardTarget::leave(surface, seat, data, serial),
        }
    }

    fn key(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        key: KeysymHandle<'_>,
        state: KeyState,
        serial: Serial,
        time: u32,
    ) {
        match self {
            Self::Wayland(surface) => {
                KeyboardTarget::key(surface, seat, data, key, state, serial, time);
            }
            Self::X11(surface) => {
                KeyboardTarget::key(surface, seat, data, key, state, serial, time)
            }
        }
    }

    fn modifiers(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        modifiers: ModifiersState,
        serial: Serial,
    ) {
        match self {
            Self::Wayland(surface) => {
                KeyboardTarget::modifiers(surface, seat, data, modifiers, serial);
            }
            Self::X11(surface) => KeyboardTarget::modifiers(surface, seat, data, modifiers, serial),
        }
    }
}

/// Whether `surface` takes the keyboard by `SetInputFocus` (ICCCM 4.1.7: its `WM_HINTS` input
/// field set or absent): smithay then sets the X focus on it when it gets the keyboard, and it
/// had its Wayland surface entered.
pub(crate) fn takes_focus_input(surface: &X11Surface) -> bool {
    surface
        .hints()
        .and_then(|hints| hints.input)
        .unwrap_or(true)
}
