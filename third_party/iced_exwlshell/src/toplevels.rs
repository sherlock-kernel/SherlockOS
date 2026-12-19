//! The `xdg_toplevel` and the `wl_surface` of each window, by its iced id (SherlockOS patch,
//! `SHERLOCKOS.md`): an application that speaks a protocol of its own on the runtime's
//! connection (a drag that carries a window, `xdg_toplevel_drag_v1`) names its windows with
//! them, and finds which window a surface of an event is.

use std::sync::Mutex;

use exwlshellev::reexport::xdg_toplevel::XdgToplevel;
use iced_core::window::Id as IcedId;
use wayland_client::protocol::wl_surface::WlSurface;

struct Entry {
    id: IcedId,
    surface: WlSurface,
    toplevel: Option<XdgToplevel>,
}

static WINDOWS: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// Notes window `id`'s surface and toplevel (again: the first stays).
pub(crate) fn note(id: IcedId, surface: &WlSurface, toplevel: Option<XdgToplevel>) {
    let Ok(mut windows) = WINDOWS.lock() else {
        return;
    };
    if windows.iter().any(|entry| entry.id == id) {
        return;
    }
    windows.push(Entry {
        id,
        surface: surface.clone(),
        toplevel,
    });
}

/// Window `id` is gone.
pub(crate) fn forget(id: IcedId) {
    if let Ok(mut windows) = WINDOWS.lock() {
        windows.retain(|entry| entry.id != id);
    }
}

/// The surface and the toplevel of window `id`, once it has them (an `xdg_toplevel` window).
pub fn toplevel(id: IcedId) -> Option<(WlSurface, XdgToplevel)> {
    let windows = WINDOWS.lock().ok()?;
    let entry = windows.iter().find(|entry| entry.id == id)?;
    Some((entry.surface.clone(), entry.toplevel.clone()?))
}

/// The window whose surface is `surface`.
pub fn window_of(surface: &WlSurface) -> Option<IcedId> {
    let windows = WINDOWS.lock().ok()?;
    windows
        .iter()
        .find(|entry| entry.surface == *surface)
        .map(|entry| entry.id)
}
