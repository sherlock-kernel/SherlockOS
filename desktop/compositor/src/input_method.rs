//! Input methods and on-screen keyboards (lot Q-333): Chinese, Japanese and Korean are typed
//! through a program (Fcitx 5) that reads the keys, shows its candidates next to the text cursor
//! and gives the text to the application (`text-input-v3`, `input-method-v2`,
//! `virtual-keyboard-v1`).
//!
//! Such a program reads everything typed, and types in any window:
//!
//! - its globals are shown to the programs of [`PROGRAMS`] alone, known by the file they run,
//!   never by their name: an application in a sandbox cannot pass for one. Not at the login
//!   screen;
//! - while the session is locked it gets no key and types nothing. The keys go straight to the
//!   lock program, whose field has no input method.
//!
//! The application's side (`text-input-v3`) is open to all. smithay unwraps the values of two of
//! its requests: a wrong one is dropped here, before it can end the session.

use std::{
    os::{linux::fs::MetadataExt, unix::net::UnixStream},
    sync::Arc,
};

use smithay::{
    delegate_input_method_manager,
    desktop::{PopupKind, PopupManager, find_popup_root_surface, utils::bbox_from_surface_tree},
    reexports::{
        wayland_protocols::wp::text_input::zv3::server::{
            zwp_text_input_manager_v3::ZwpTextInputManagerV3,
            zwp_text_input_v3::{self, ZwpTextInputV3},
        },
        wayland_protocols_misc::zwp_virtual_keyboard_v1::server::{
            zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
            zwp_virtual_keyboard_v1::{self, ZwpVirtualKeyboardV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, backend::ClientId, delegate_dispatch,
            delegate_global_dispatch, protocol::wl_surface::WlSurface,
        },
    },
    utils::{Logical, Point, Rectangle, Size},
    wayland::{
        input_method::{InputMethodHandler, InputMethodManagerState, PopupSurface},
        text_input::{TextInputManagerState, TextInputSeat, TextInputUserData},
        virtual_keyboard::{
            VirtualKeyboardManagerGlobalData, VirtualKeyboardManagerState, VirtualKeyboardUserData,
        },
    },
};

use crate::{ClientState, State};

/// The programs that may read the keys and type: Arch's Fcitx 5 and Squeekboard.
const PROGRAMS: [&str; 2] = ["/usr/bin/fcitx5", "/usr/bin/squeekboard"];

/// The globals.
pub(crate) struct InputMethods {
    _text_input: TextInputManagerState,
    _input_method: InputMethodManagerState,
    _virtual_keyboard: VirtualKeyboardManagerState,
}

impl InputMethods {
    pub(crate) fn new(dh: &DisplayHandle) -> Self {
        Self {
            _text_input: TextInputManagerState::new::<State>(dh),
            _input_method: InputMethodManagerState::new::<State, _>(dh, may_type),
            _virtual_keyboard: VirtualKeyboardManagerState::new::<State, _>(dh, may_type),
        }
    }
}

/// Whether `client` sees the globals of an input method: given when it connected.
fn may_type(client: &Client) -> bool {
    client
        .get_data::<ClientState>()
        .is_some_and(|data| data.input_method)
}

/// Whether the process at the other end of `stream` runs one of [`PROGRAMS`].
pub(crate) fn is_input_method(stream: &UnixStream) -> bool {
    let Ok(peer) = rustix::net::sockopt::socket_peercred(stream) else {
        return false;
    };
    let exe = format!("/proc/{}/exe", peer.pid.as_raw_nonzero());
    PROGRAMS.iter().any(|program| same_file(&exe, program))
}

/// The same file, and not the same path: a sandbox has a `/usr/bin` of its own.
fn same_file(a: &str, b: &str) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => (a.st_dev(), a.st_ino()) == (b.st_dev(), b.st_ino()),
        _ => false,
    }
}

/// Where a window of candidates of `size` goes, for a text cursor at `cursor`: under it, above
/// when there is no room under it, inside `screen`. All seen from the same origin.
fn place(
    cursor: Rectangle<i32, Logical>,
    size: Size<i32, Logical>,
    screen: Rectangle<i32, Logical>,
) -> Point<i32, Logical> {
    let (right, bottom) = (screen.loc.x + screen.size.w, screen.loc.y + screen.size.h);
    let under = cursor.loc.y + cursor.size.h;
    let above = cursor.loc.y - size.h;
    let y = if under + size.h > bottom && above >= screen.loc.y {
        above
    } else {
        under
    };
    let x = cursor.loc.x.min(right - size.w).max(screen.loc.x);
    (x, y).into()
}

impl State {
    /// Plugs in `stream` as an input method, what `insert_client` does for [`PROGRAMS`] (the
    /// tests, whose client runs in their own process).
    pub fn insert_input_method(&mut self, stream: UnixStream) {
        let data = Arc::new(ClientState {
            input_method: true,
            ..ClientState::default()
        });
        if let Err(err) = self.display_handle.insert_client(stream, data) {
            tracing::warn!("input method refused: {err}");
        }
    }

    /// No input method reads the keys any more: the session locks, or is locked.
    pub(crate) fn release_input_method(&mut self) {
        if let Some(keyboard) = self.seat.get_keyboard()
            && keyboard.is_grabbed()
        {
            keyboard.unset_grab(self);
        }
    }

    /// The surface that just got the keyboard has no input method while the session is locked.
    pub(crate) fn leave_text_input_if_locked(&self) {
        if self.is_locked() {
            let text_input = self.seat.text_input();
            text_input.leave();
            text_input.set_focus(None);
        }
    }

    /// The origin of `surface`, which takes text, in the space, and its screen.
    fn text_surface(
        &self,
        surface: &WlSurface,
    ) -> Option<(Point<i32, Logical>, Rectangle<i32, Logical>)> {
        let popup = self.popups.find_popup(surface);
        let (root, offset) = match &popup {
            Some(popup) => {
                let offset = crate::popup_anim::offset_in_root(surface)?;
                (
                    find_popup_root_surface(popup).ok()?,
                    offset - popup.geometry().loc,
                )
            }
            None => (surface.clone(), Point::default()),
        };
        let (output, origin) = if let Some(window) = self.window_for(&root) {
            let place = self.space.element_geometry(&window)?.loc;
            // A menu is placed from the window's geometry, its surface from its own corner.
            let corner = match popup {
                Some(_) => Point::default(),
                None => window.geometry().loc,
            };
            (self.window_output(&window)?, place - corner)
        } else {
            self.layer_for(&root)?
        };
        Some((origin + offset, self.space.output_geometry(&output)?))
    }

    /// Puts the candidates next to the text cursor: when they come, when they change size and
    /// when the cursor moves.
    pub(crate) fn place_candidates(&mut self, popup: &PopupSurface) {
        let Some(parent) = popup.get_parent().map(|parent| parent.surface.clone()) else {
            return;
        };
        let Some((origin, mut screen)) = self.text_surface(&parent) else {
            return;
        };
        screen.loc -= origin;
        let size = bbox_from_surface_tree(popup.wl_surface(), (0, 0)).size;
        popup.set_location(place(popup.text_input_rectangle(), size, screen));
        self.queue_redraw();
    }
}

impl InputMethodHandler for State {
    fn new_popup(&mut self, surface: PopupSurface) {
        self.place_candidates(&surface);
        if let Err(err) = self.popups.track_popup(PopupKind::InputMethod(surface)) {
            tracing::warn!("candidates refused: {err}");
        }
    }

    fn dismiss_popup(&mut self, surface: PopupSurface) {
        if let Some(parent) = surface.get_parent().map(|parent| parent.surface.clone()) {
            // The window may be gone already, and its menus with it.
            let _ = PopupManager::dismiss_popup(&parent, &PopupKind::InputMethod(surface));
        }
        self.queue_redraw();
    }

    fn popup_repositioned(&mut self, surface: PopupSurface) {
        self.place_candidates(&surface);
    }

    /// The part of `parent` its menus are placed from.
    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        if let Some(window) = self.window_for(parent) {
            return window.geometry();
        }
        self.popups
            .find_popup(parent)
            .map(|popup| popup.geometry())
            .unwrap_or_default()
    }
}

delegate_input_method_manager!(State);

// What `delegate_text_input_manager!` and `delegate_virtual_keyboard_manager!` write, but the
// requests of a text input and of a virtual keyboard, which pass here first.
delegate_global_dispatch!(State: [ZwpTextInputManagerV3: ()] => TextInputManagerState);
delegate_dispatch!(State: [ZwpTextInputManagerV3: ()] => TextInputManagerState);
delegate_global_dispatch!(State: [
    ZwpVirtualKeyboardManagerV1: VirtualKeyboardManagerGlobalData
] => VirtualKeyboardManagerState);
delegate_dispatch!(State: [ZwpVirtualKeyboardManagerV1: ()] => VirtualKeyboardManagerState);

impl Dispatch<ZwpTextInputV3, TextInputUserData> for State {
    fn request(
        state: &mut Self,
        client: &Client,
        resource: &ZwpTextInputV3,
        request: zwp_text_input_v3::Request,
        data: &TextInputUserData,
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let valid = match &request {
            zwp_text_input_v3::Request::SetTextChangeCause { cause } => cause.into_result().is_ok(),
            zwp_text_input_v3::Request::SetContentType { hint, purpose } => {
                hint.into_result().is_ok() && purpose.into_result().is_ok()
            }
            _ => true,
        };
        if !valid {
            tracing::debug!(?request, "text input: a value the protocol does not have");
            return;
        }
        <TextInputManagerState as Dispatch<ZwpTextInputV3, TextInputUserData, Self>>::request(
            state, client, resource, request, data, dh, init,
        );
    }

    fn destroyed(
        state: &mut Self,
        client: ClientId,
        resource: &ZwpTextInputV3,
        data: &TextInputUserData,
    ) {
        <TextInputManagerState as Dispatch<ZwpTextInputV3, TextInputUserData, Self>>::destroyed(
            state, client, resource, data,
        );
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, VirtualKeyboardUserData<Self>> for State {
    fn request(
        state: &mut Self,
        client: &Client,
        resource: &ZwpVirtualKeyboardV1,
        request: zwp_virtual_keyboard_v1::Request,
        data: &VirtualKeyboardUserData<Self>,
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let types = matches!(
            request,
            zwp_virtual_keyboard_v1::Request::Key { .. }
                | zwp_virtual_keyboard_v1::Request::Modifiers { .. }
        );
        if types && state.is_locked() {
            tracing::debug!("virtual keyboard: nothing is typed while the session is locked");
            return;
        }
        <VirtualKeyboardManagerState as Dispatch<
            ZwpVirtualKeyboardV1,
            VirtualKeyboardUserData<Self>,
            Self,
        >>::request(state, client, resource, request, data, dh, init);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn the_candidates_go_under_the_cursor_or_above_it() {
        let screen = rect(-100, -100, 1920, 1080);
        let size = Size::from((300, 200));
        assert_eq!(place(rect(50, 40, 2, 20), size, screen), (50, 60).into());
        // At the bottom of the screen: above.
        assert_eq!(place(rect(50, 900, 2, 20), size, screen), (50, 700).into());
        // At its right edge: brought back inside.
        assert_eq!(
            place(rect(1800, 40, 2, 20), size, screen),
            (1520, 60).into()
        );
    }

    #[test]
    fn candidates_larger_than_the_screen_start_at_its_edge() {
        let place = place(
            rect(50, 40, 2, 20),
            Size::from((500, 500)),
            rect(0, 0, 400, 300),
        );
        assert_eq!(place, (0, 60).into());
    }

    #[test]
    fn a_program_is_known_by_its_file() {
        assert!(same_file("/proc/self/exe", "/proc/self/exe"));
        assert!(!same_file("/proc/self/exe", "/"));
        assert!(!same_file("/proc/self/exe", "/nonexistent"));
        // This test is no input method, whatever it says.
        let (stream, _other) = UnixStream::pair().unwrap();
        assert!(!is_input_method(&stream));
    }
}
