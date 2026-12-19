//! A window carried by a drag (`xdg_toplevel_drag_v1`): a tab pulled out of Inquiry becomes a
//! window under the pointer, as Chrome and Firefox do on KWin and Mutter. The client starts a
//! drag (`dnd.rs`) with a source that has a toplevel drag, and attaches a toplevel to it: until
//! the drop or the cancel, that window's top left corner stays at the pointer less the offset
//! given, and it is left out of what is under the pointer, so that the drop lands on the window
//! beneath it (a tab bar it goes back into). Dropped, it stays where it is: no snapping.

use smithay::{
    desktop::Window,
    reexports::{
        wayland_protocols::xdg::toplevel_drag::v1::server::{
            xdg_toplevel_drag_manager_v1::{self as manager, XdgToplevelDragManagerV1},
            xdg_toplevel_drag_v1::{self as drag, XdgToplevelDragV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
            backend::ClientId, protocol::wl_data_source::WlDataSource,
        },
    },
    utils::{Logical, Point},
    wayland::shell::xdg::ToplevelSurface,
};

use crate::State;

/// Creates the `xdg_toplevel_drag_manager_v1` global, offered to every client.
pub(crate) fn create_global(dh: &DisplayHandle) {
    dh.create_global::<State, XdgToplevelDragManagerV1, ()>(1, ());
}

/// The toplevel drags of the clients, one per data source.
#[derive(Default)]
pub(crate) struct ToplevelDrags(Vec<Entry>);

struct Entry {
    resource: XdgToplevelDragV1,
    source: WlDataSource,
    /// The window carried, and its geometry's top left corner from the pointer.
    attached: Option<(ToplevelSurface, Point<i32, Logical>)>,
}

impl ToplevelDrags {
    /// The attached toplevel of `source`, still alive.
    fn attached(&self, source: &WlDataSource) -> Option<&(ToplevelSurface, Point<i32, Logical>)> {
        self.0
            .iter()
            .find(|e| e.source == *source)
            .and_then(|e| e.attached.as_ref())
            .filter(|(toplevel, _)| toplevel.alive())
    }
}

impl State {
    /// The window carried by the drag under way, and its offset from the pointer.
    fn carried(&self) -> Option<(Window, Point<i32, Logical>)> {
        let source = self.drag_source()?;
        let (toplevel, offset) = self.toplevel_drags.attached(source)?;
        Some((self.window_for(toplevel.wl_surface())?, *offset))
    }

    /// The window carried by the drag under way: nothing under the pointer is it.
    pub(crate) fn carried_window(&self) -> Option<Window> {
        self.carried().map(|(window, _)| window)
    }

    /// The drag started, or the pointer moved during it, to `location`: the carried window
    /// follows it.
    pub(crate) fn carry_window(&mut self, location: Point<f64, Logical>) {
        let Some((window, offset)) = self.carried() else {
            return;
        };
        let loc = location.to_i32_round() - offset;
        if self.space.element_location(&window) != Some(loc) {
            self.move_window(&window, loc, false);
        }
    }

    /// The drag started: the window attached comes to the front, under the pointer.
    pub(crate) fn toplevel_drag_started(&mut self, location: Point<f64, Logical>) {
        let Some(window) = self.carried_window() else {
            return;
        };
        tracing::debug!("a window is carried by the drag");
        if crate::has_buffer(&window) {
            self.focus(Some(window));
        }
        self.carry_window(location);
    }

    /// The first content of `window`: carried, it shows under the pointer rather than at the
    /// center. `true`: it was placed.
    pub(crate) fn carried_shown(&mut self, window: &Window) -> bool {
        if self.carried_window().as_ref() != Some(window) {
            return false;
        }
        let location = self
            .seat
            .get_pointer()
            .map(|p| p.current_location())
            .unwrap_or_default();
        self.carry_window(location);
        true
    }

    /// Attached during the drag: the window jumps under the pointer.
    fn toplevel_attached(&mut self) {
        let location = self.seat.get_pointer().map(|p| p.current_location());
        if let Some(location) = location {
            self.carry_window(location);
        }
    }
}

impl GlobalDispatch<XdgToplevelDragManagerV1, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<XdgToplevelDragManagerV1>,
        _: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<XdgToplevelDragManagerV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &XdgToplevelDragManagerV1,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            manager::Request::GetXdgToplevelDrag { id, data_source } => {
                let drags = &mut state.toplevel_drags.0;
                drags.retain(|e| e.resource.is_alive() && e.source.is_alive());
                if drags.iter().any(|e| e.source == data_source) {
                    resource.post_error(
                        manager::Error::InvalidSource,
                        "data source already used for a toplevel drag",
                    );
                    return;
                }
                let resource = data_init.init(id, ());
                drags.push(Entry {
                    resource,
                    source: data_source,
                    attached: None,
                });
            }
            manager::Request::Destroy => {}
            _ => {}
        }
    }
}

impl Dispatch<XdgToplevelDragV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &XdgToplevelDragV1,
        request: drag::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            drag::Request::Attach {
                toplevel,
                x_offset,
                y_offset,
            } => {
                let Some(toplevel) = state.xdg_shell_state.get_toplevel(&toplevel) else {
                    return;
                };
                let Some(entry) = state
                    .toplevel_drags
                    .0
                    .iter_mut()
                    .find(|e| e.resource == *resource)
                else {
                    return;
                };
                // Another window still shown is attached: the client must wait for its drag
                // to end. One that is not shown any more was detached by that.
                let busy = entry.attached.as_ref().is_some_and(|(other, _)| {
                    *other != toplevel
                        && other.alive()
                        && crate::layer::has_content(other.wl_surface())
                });
                if busy {
                    resource.post_error(
                        drag::Error::ToplevelAttached,
                        "a toplevel is already attached",
                    );
                    return;
                }
                tracing::debug!(x_offset, y_offset, "toplevel attached to a drag");
                entry.attached = Some((toplevel, Point::from((x_offset, y_offset))));
                state.toplevel_attached();
            }
            drag::Request::Destroy => {
                let source = state
                    .toplevel_drags
                    .0
                    .iter()
                    .find(|e| e.resource == *resource)
                    .map(|e| e.source.clone());
                if source.is_some() && source.as_ref() == state.drag_source() {
                    // The protocol's `ongoing_drag`: only said, the window stops following.
                    tracing::debug!("toplevel drag destroyed during its drag");
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, resource: &XdgToplevelDragV1, _: &()) {
        state.toplevel_drags.0.retain(|e| e.resource != *resource);
    }
}
