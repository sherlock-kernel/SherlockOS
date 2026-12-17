//! Anchored surfaces (`zwlr_layer_shell_v1`): the bar, the dock, the launcher and the
//! notifications are separate programs anchored to a screen edge (ADR 0005).
//!
//! Only the clients of the shell socket see the global (ADR 0021, lot D-46): an application on
//! the session's socket, a Flatpak one included, cannot put a surface over every window and
//! take the keyboard with it, so it cannot imitate the lock screen or a password dialog.
//!
//! Each screen has its layer map (smithay's `LayerMap`), which places its surfaces from their
//! anchors and margins and keeps what their exclusive zones leave to windows: the work area.
//! Background and bottom surfaces are drawn under the windows, top and overlay ones above.
//!
//! Values from clients are checked before smithay places anything: a surface whose size,
//! margins or exclusive zone do not fit its screen is closed (see `check_reserves`).

use std::cell::Cell;

use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    desktop::{LayerSurface, PopupKind, WindowSurfaceType, layer_map_for_output},
    output::Output,
    reexports::{
        wayland_protocols_wlr::layer_shell::v1::server::{
            zwlr_layer_shell_v1::ZwlrLayerShellV1,
            zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, Resource,
            backend::ClientId,
            delegate_dispatch, delegate_global_dispatch,
            protocol::{wl_output::WlOutput, wl_surface::WlSurface},
        },
    },
    utils::IsAlive,
    utils::{Logical, Point, Rectangle, Size},
    wayland::shell::{
        wlr_layer::{
            Anchor, ExclusiveZone, KeyboardInteractivity, Layer, LayerSurface as WlrLayerSurface,
            LayerSurfaceCachedState, WlrLayerShellGlobalData, WlrLayerShellHandler,
            WlrLayerShellState, WlrLayerSurfaceUserData,
        },
        xdg::PopupSurface,
    },
};

use crate::{State, focus::KeyboardFocus, input::Hit, window_data};

/// Marks a bar, a dock or a notifications' surface that the compositor put on the main screen
/// (`MAIN_SCREEN_LAYERS`): it follows that screen (`State::follow_main_screen`).
struct FollowsMainScreen;

impl WlrLayerShellHandler for State {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    /// A surface without a screen of its own goes to the one `screen_for_layer` gives: the
    /// main screen for the bar, the dock and the notifications, which then follow it (lot
    /// G-04), the one under the pointer for the others. It is placed at its first commit, when
    /// its anchors and size are known.
    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        output: Option<WlOutput>,
        _layer: Layer,
        namespace: String,
    ) {
        // The bar's process is watched from its first surface (lot Q-300).
        if namespace == "bar"
            && let Some(client) = surface.wl_surface().client()
        {
            self.watch_bar_client(&client);
        }
        let output_named = output.as_ref().and_then(Output::from_resource);
        let follows = output_named.is_none()
            && crate::projection::MAIN_SCREEN_LAYERS.contains(&namespace.as_str());
        let Some(output) = output_named
            .clone()
            .or_else(|| self.screen_for_layer(&namespace))
        else {
            // No screen lit yet, or none left (lot Q-300): the bar, the dock and the
            // notifications wait for one rather than being closed, which would only stop
            // their program and have the session start it again into the same void.
            if follows {
                let layer = LayerSurface::new(surface, namespace);
                layer.user_data().insert_if_missing(|| FollowsMainScreen);
                tracing::info!(
                    namespace = layer.namespace(),
                    "anchored surface parked: no screen lit yet"
                );
                self.parked_layers.push(layer);
            } else {
                tracing::info!(namespace, "anchored surface closed: no screen for it");
                surface.send_close();
            }
            return;
        };
        tracing::debug!(namespace, output = output.name(), "anchored surface");
        let layer = LayerSurface::new(surface, namespace);
        if follows {
            layer.user_data().insert_if_missing(|| FollowsMainScreen);
        }
        let mapped = layer_map_for_output(&output).map_layer(&layer);
        if let Err(err) = mapped {
            tracing::warn!("anchored surface refused: {err}");
        }
    }

    /// A menu of an anchored surface (the menus of the bar). It is kept inside the screen.
    fn new_popup(&mut self, parent: WlrLayerSurface, popup: PopupSurface) {
        let Some((output, layer)) = self.layer_for(parent.wl_surface()) else {
            return;
        };
        let Some(area) = self.space.output_geometry(&output) else {
            return;
        };
        // The target is the screen, seen from the parent surface.
        let target = Rectangle::new(area.loc - layer, area.size);
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        let surface = surface.wl_surface();
        self.unmapped_layers
            .retain(|(l, _)| l.wl_surface() != surface);
        self.parked_layers.retain(|l| l.wl_surface() != surface);
        if let Some((output, _)) = self.layer_for(surface) {
            let mut map = layer_map_for_output(&output);
            let layer = map
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .cloned();
            if let Some(layer) = layer {
                map.unmap_layer(&layer);
            }
            drop(map);
            self.reflow(&output);
        }
        // The keyboard goes back to a window if this surface had it.
        let had_keyboard = self
            .keyboard_focus()
            .is_none_or(|focus| !focus.alive() || &focus == surface);
        if had_keyboard {
            self.focus(self.top_window());
        }
    }
}

impl State {
    /// Screen of an anchored surface, and its place in the space.
    pub(crate) fn layer_for(&self, surface: &WlSurface) -> Option<(Output, Point<i32, Logical>)> {
        self.space.outputs().find_map(|output| {
            let map = layer_map_for_output(output);
            let layer = map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)?;
            let loc = map.layer_geometry(layer)?.loc - layer.bbox().loc;
            Some((
                output.clone(),
                loc + self.space.output_geometry(output)?.loc,
            ))
        })
    }

    /// An anchored surface committed. Its values are checked, then its screen places it again
    /// and it gets its first configure. A null buffer unmaps it until its next commit, which
    /// maps it again with a new configure. When the exclusive zone changes, maximized and
    /// snapped windows follow, and the keyboard follows what the surface accepts.
    pub(crate) fn layer_commit(&mut self, surface: &WlSurface) -> bool {
        // Parked, without a screen (lot Q-300): configured once it has one.
        if let Some(layer) = self
            .parked_layers
            .iter()
            .find(|l| l.wl_surface() == surface)
        {
            layer.user_data().insert_if_missing(|| CommittedParked);
            return true;
        }
        let (output, layer, remapped) = match self.layer_for(surface) {
            Some((output, _)) => {
                let map = layer_map_for_output(&output);
                let layer = map
                    .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                    .cloned();
                drop(map);
                let Some(layer) = layer else {
                    return false;
                };
                (output, layer, false)
            }
            None => {
                let Some(i) = self
                    .unmapped_layers
                    .iter()
                    .position(|(l, _)| l.wl_surface() == surface)
                else {
                    return false;
                };
                let (layer, output) = self.unmapped_layers.swap_remove(i);
                (output, layer, true)
            }
        };
        let Some(screen) = self.space.output_geometry(&output) else {
            return true;
        };
        let mut map = layer_map_for_output(&output);
        let before = map.non_exclusive_zone();
        let others = map
            .layers()
            .filter(|l| *l != &layer)
            .map(LayerSurface::cached_state);
        let checked = check_reserves(others.chain([layer.cached_state()]), screen.size);
        let shown = layer.user_data().get_or_insert(|| Cell::new(false));
        let content = has_content(surface);
        let arrives = content && !shown.get();
        if let Err(reason) = checked {
            tracing::warn!(
                namespace = layer.namespace(),
                reason,
                "anchored surface refused"
            );
            map.unmap_layer(&layer);
            layer.layer_surface().send_close();
        } else if shown.get() && !content {
            // A null buffer: unmapped, until its next commit.
            shown.set(false);
            map.unmap_layer(&layer);
            self.unmapped_layers.push((layer.clone(), output.clone()));
        } else {
            shown.set(content);
            if remapped && let Err(err) = map.map_layer(&layer) {
                tracing::warn!("anchored surface: {err}");
            }
            map.arrange();
            for moved in neutral_after_exclusive(&mut map) {
                if moved != layer && sized(&moved) {
                    moved.layer_surface().send_pending_configure();
                }
            }
            if !sized(&layer) {
                // Never a configure of 0 × 0 (lot Q-300): the client would wait for a size
                // forever. The next arrangement gives it one.
                tracing::warn!(
                    namespace = layer.namespace(),
                    screen = output.name(),
                    "anchored surface: no size for it yet, its configure waits"
                );
            } else if remapped {
                layer.layer_surface().send_configure();
            } else {
                layer.layer_surface().send_pending_configure();
            }
        }
        let zone_changed = before != map.non_exclusive_zone();
        drop(map);
        if arrives && shown.get() {
            self.layer_arrives(layer.namespace());
        }
        if zone_changed {
            self.reflow(&output);
        }
        // An exclusive keyboard surface takes the keyboard, a surface that no longer wants it
        // (or is gone) gives it back.
        let focused = self.keyboard_focus().as_ref() == Some(surface);
        if (self.exclusive_layer().as_ref() == Some(surface) && !focused)
            || (focused && !self.layer_wants_keyboard(surface))
        {
            self.focus(self.focused_window().or_else(|| self.top_window()));
        }
        true
    }

    /// The bar, the dock and the notifications placed on the main screen go to the new main
    /// screen when another one becomes it (lot G-04): the main one plugged in again, « En faire
    /// l'écran principal » in Control Room, the main one switched off. Moved, not closed: the
    /// client is told its new screen (`wl_surface.enter`) and its new size, and draws again.
    /// Those that named their screen stay on it.
    pub(crate) fn follow_main_screen(&mut self) {
        let Some(main) = self.main_screen() else {
            return;
        };
        self.unpark_layers(&main);
        let others: Vec<Output> = self
            .space
            .outputs()
            .filter(|o| **o != main)
            .cloned()
            .collect();
        let mut left = Vec::new();
        for output in others {
            if self.move_following_layers(&output, &main) {
                left.push(output);
            }
        }
        if left.is_empty() {
            return;
        }
        self.reflow(&main);
        for output in left {
            self.reflow(&output);
        }
        self.queue_redraw();
    }

    /// Moves the surfaces that follow the main screen from `from` to `to`, those waiting for
    /// their next commit too; whether one moved.
    pub(crate) fn move_following_layers(&mut self, from: &Output, to: &Output) -> bool {
        let follows = |layer: &LayerSurface| layer.user_data().get::<FollowsMainScreen>().is_some();
        for (layer, output) in &mut self.unmapped_layers {
            if follows(layer) && output == from {
                *output = to.clone();
            }
        }
        let mut map = layer_map_for_output(from);
        let moving: Vec<LayerSurface> = map.layers().filter(|l| follows(l)).cloned().collect();
        for layer in &moving {
            map.unmap_layer(layer);
        }
        drop(map);
        if moving.is_empty() {
            return false;
        }
        let mut map = layer_map_for_output(to);
        for layer in moving {
            tracing::info!(
                namespace = layer.namespace(),
                from = from.name(),
                to = to.name(),
                "an anchored surface follows the main screen"
            );
            if let Err(err) = map.map_layer(&layer) {
                tracing::warn!("anchored surface: {err}");
                continue;
            }
            // Before its first content, its next commit configures it (`layer_commit`).
            let shown = layer.user_data().get::<Cell<bool>>().is_some_and(Cell::get);
            if shown {
                layer.layer_surface().send_pending_configure();
            }
        }
        map.arrange();
        true
    }

    /// The last screen goes (lot Q-300): the surfaces that follow the main screen on `from`,
    /// those waiting for their next commit too, are parked until a screen comes, rather than
    /// closed. Whether one was.
    pub(crate) fn park_following_layers(&mut self, from: &Output) -> bool {
        let follows = |layer: &LayerSurface| layer.user_data().get::<FollowsMainScreen>().is_some();
        let waiting: Vec<LayerSurface> = self
            .unmapped_layers
            .iter()
            .filter(|(l, o)| o == from && follows(l))
            .map(|(l, _)| l.clone())
            .collect();
        self.unmapped_layers
            .retain(|(l, o)| !(o == from && follows(l)));
        let mut map = layer_map_for_output(from);
        let moving: Vec<LayerSurface> = map.layers().filter(|l| follows(l)).cloned().collect();
        for layer in &moving {
            map.unmap_layer(layer);
        }
        drop(map);
        for layer in moving.iter().chain(&waiting) {
            tracing::info!(
                namespace = layer.namespace(),
                from = from.name(),
                "anchored surface parked: no screen left"
            );
        }
        let parked = !(moving.is_empty() && waiting.is_empty());
        self.parked_layers.extend(moving);
        self.parked_layers.extend(waiting);
        parked
    }

    /// A screen is lit again (lot Q-300): the parked surfaces go to the main screen, `main`.
    /// One that committed already is configured at once; the others at their first commit.
    pub(crate) fn unpark_layers(&mut self, main: &Output) {
        let parked: Vec<LayerSurface> = std::mem::take(&mut self.parked_layers)
            .into_iter()
            .filter(IsAlive::alive)
            .collect();
        if parked.is_empty() {
            return;
        }
        let mut map = layer_map_for_output(main);
        let mut placed = Vec::new();
        for layer in parked {
            if let Err(err) = map.map_layer(&layer) {
                tracing::warn!("anchored surface: {err}");
                continue;
            }
            tracing::info!(
                namespace = layer.namespace(),
                screen = main.name(),
                "anchored surface back on a screen"
            );
            placed.push(layer);
        }
        map.arrange();
        for layer in &placed {
            let committed = layer.user_data().get::<CommittedParked>().is_some()
                || configured_once(layer.wl_surface());
            if committed && sized(layer) {
                layer.layer_surface().send_pending_configure();
            }
        }
        drop(map);
        self.reflow(main);
        self.queue_redraw();
    }

    /// The parked surfaces (lot Q-300), by namespace: for the tests.
    pub fn parked_namespaces(&self) -> Vec<String> {
        self.parked_layers
            .iter()
            .map(|l| l.namespace().to_owned())
            .collect()
    }

    /// Maximized, fullscreen and snapped windows of `output` take its new geometry, Wayland
    /// or X11, including those still waiting for their first content: a window maximized at
    /// startup, before the bar arrives, must not stay under it.
    pub(crate) fn reflow(&mut self, output: &Output) {
        let windows: Vec<_> = self
            .space
            .elements()
            .filter(|w| window_data(w).restore.get().is_some())
            .filter(|w| self.window_output(w).as_ref() == Some(output))
            .cloned()
            .collect();
        for window in windows {
            self.rearrange_on(&window, Some(output.clone()), |_, _| {});
        }
        // A floating window that a new exclusive zone covers comes down under it: its title
        // bar stays reachable (lot C-01).
        let floating: Vec<_> = self
            .space
            .elements()
            .filter(|w| window_data(w).restore.get().is_none())
            .filter(|w| self.window_output(w).as_ref() == Some(output))
            .cloned()
            .collect();
        for window in floating {
            let Some(rect) = self.space.element_geometry(&window) else {
                continue;
            };
            let center = rect.loc.to_f64() + rect.size.to_f64().downscale(2.0).to_point();
            let loc = self.below_top_bar(&window, rect.loc, center);
            if loc != rect.loc {
                self.move_window(&window, loc, false);
            }
        }
    }

    /// The anchored surface that keeps the keyboard: exclusive keyboard, on the overlay or top
    /// layer, with content. The one of the screen under the pointer first: the login screen
    /// has one on each screen, and shows its form on the pointer's (lot Q-61).
    pub(crate) fn exclusive_layer(&self) -> Option<WlSurface> {
        let pointer = self.pointer_output();
        let others = self
            .space
            .outputs()
            .filter(|o| Some(*o) != pointer.as_ref());
        pointer.iter().chain(others).find_map(|output| {
            let map = layer_map_for_output(output);
            [Layer::Overlay, Layer::Top].into_iter().find_map(|layer| {
                map.layers_on(layer)
                    .rev()
                    .find(|l| {
                        l.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive
                            && has_content(l.wl_surface())
                    })
                    .map(|l| l.wl_surface().clone())
            })
        })
    }

    /// The anchored surface accepts the keyboard, exclusive or on demand.
    fn layer_wants_keyboard(&self, surface: &WlSurface) -> bool {
        self.space.outputs().any(|output| {
            layer_map_for_output(output)
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .is_some_and(LayerSurface::can_receive_keyboard_focus)
        })
    }

    /// The anchored surface lies on `layer`.
    fn is_on_layer(&self, surface: &WlSurface, layer: Layer) -> bool {
        self.space.outputs().any(|output| {
            layer_map_for_output(output)
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .is_some_and(|l| l.layer() == layer)
        })
    }

    /// The anchored surface is the bar or the dock, the strips along the edges of the screen
    /// that a window can slide under (namespaces of `arrival::Part`). Layer-shell is offered on
    /// the shell socket only (lot D-46): no other client can take these names.
    pub(crate) fn is_edge_strip(&self, surface: &WlSurface) -> bool {
        self.space.outputs().any(|output| {
            layer_map_for_output(output)
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .is_some_and(|layer| crate::arrival::Part::of(layer.namespace()).is_some())
        })
    }

    /// The anchored surface has the layer-shell namespace `namespace`. Layer-shell is offered
    /// on the shell socket only (lot D-46): no other client can take the shell's names.
    pub(crate) fn is_anchored_named(&self, surface: &WlSurface, namespace: &str) -> bool {
        self.space.outputs().any(|output| {
            layer_map_for_output(output)
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .is_some_and(|layer| layer.namespace() == namespace)
        })
    }

    /// A click on an anchored surface, `hit` being the surface under the pointer: it gets the
    /// keyboard if it accepts it, unless another one keeps it. A click in one of its menus
    /// gives the keyboard to that menu (lot Q-51): a client such as the bar reads the keys of
    /// the surface that has the focus, and the Wi-Fi password field is in its panel, a popup.
    pub(crate) fn click_layer(&mut self, surface: &WlSurface, hit: &WlSurface) {
        // The desktop's icons, under the windows (lot DK-01): a click there is a click on the
        // desktop, which leaves every window inactive, as before they covered it.
        if self.is_on_layer(surface, Layer::Background) && self.exclusive_layer().is_none() {
            self.focus(None);
        }
        if !self.layer_wants_keyboard(surface) || self.exclusive_layer().is_some() {
            return;
        }
        let target = self.popup_of(hit).unwrap_or_else(|| surface.clone());
        self.set_keyboard_focus(Some(KeyboardFocus::Wayland(target)));
    }

    /// The popup `hit` belongs to (itself, or the popup its subsurface hangs from), if any.
    fn popup_of(&self, hit: &WlSurface) -> Option<WlSurface> {
        let mut root = hit.clone();
        while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
            root = parent;
        }
        self.popups.find_popup(&root).map(|_| root)
    }

    /// Anchored surface of `layers` under `pos`, with the surface hit and its origin.
    pub(crate) fn layer_hit(&self, pos: Point<f64, Logical>, layers: &[Layer]) -> Option<Hit> {
        let output = &self.input_output_under(pos)?;
        let origin = self.space.output_geometry(output)?.loc;
        let map = layer_map_for_output(output);
        let local = pos - origin.to_f64();
        layers.iter().find_map(|layer| {
            let surface = map.layer_under(*layer, local)?;
            let loc = map.layer_geometry(surface)?.loc - surface.bbox().loc;
            let (hit, offset) =
                surface.surface_under(local - loc.to_f64(), WindowSurfaceType::ALL)?;
            Some(Hit::Layer(
                surface.wl_surface().clone(),
                hit,
                (origin + loc + offset).to_f64(),
            ))
        })
    }
}

impl State {
    /// The menu (xdg_popup) of a bottom or background anchored surface under `pos`: drawn in
    /// front of the windows (`render::push_low_popups`, lot DK-02), it takes the pointer there.
    pub(crate) fn low_popup_hit(&self, pos: Point<f64, Logical>) -> Option<Hit> {
        let output = &self.input_output_under(pos)?;
        let origin = self.space.output_geometry(output)?.loc;
        let map = layer_map_for_output(output);
        let local = pos - origin.to_f64();
        [Layer::Bottom, Layer::Background].iter().find_map(|layer| {
            map.layers_on(*layer).rev().find_map(|surface| {
                let loc = map.layer_geometry(surface)?.loc - surface.bbox().loc;
                let (hit, offset) =
                    surface.surface_under(local - loc.to_f64(), WindowSurfaceType::POPUP)?;
                Some(Hit::Layer(
                    surface.wl_surface().clone(),
                    hit,
                    (origin + loc + offset).to_f64(),
                ))
            })
        })
    }
}

/// Maps again, after the last surface that reserves a zone, the surfaces with a neutral zone
/// mapped before it (lot DK-01), and returns them. Smithay arranges the surfaces in the order
/// they were mapped, each in the room the zones before it left: the desktop's icons, which
/// start with the bar and the dock and take the room they leave, would otherwise lie under
/// them when they map first.
fn neutral_after_exclusive(map: &mut smithay::desktop::LayerMap) -> Vec<LayerSurface> {
    let layers: Vec<LayerSurface> = map.layers().cloned().collect();
    let zone = |layer: &LayerSurface| layer.cached_state().exclusive_zone;
    let Some(last) = layers
        .iter()
        .rposition(|l| matches!(zone(l), ExclusiveZone::Exclusive(_)))
    else {
        return Vec::new();
    };
    let early: Vec<LayerSurface> = layers[..last]
        .iter()
        .filter(|l| zone(l) == ExclusiveZone::Neutral)
        .cloned()
        .collect();
    for layer in &early {
        map.unmap_layer(layer);
        if let Err(err) = map.map_layer(layer) {
            tracing::warn!("anchored surface: {err}");
        }
    }
    early
}

/// Checks the anchored surfaces of a screen of `screen` points before smithay places them:
/// no size beyond 2^31 (it would turn negative), no margin larger than the screen, and the
/// exclusive zones with their margins, summed along each axis, fit in the screen. Everything
/// smithay then computes stays within a few times the screen size: nothing can overflow.
fn check_reserves(
    states: impl Iterator<Item = LayerSurfaceCachedState>,
    screen: Size<i32, Logical>,
) -> Result<(), &'static str> {
    let (width, height) = (i64::from(screen.w), i64::from(screen.h));
    let (mut across, mut down) = (0_i64, 0_i64);
    for state in states {
        if state.size.w < 0 || state.size.h < 0 {
            return Err("size out of bounds");
        }
        let m = state.margin;
        let margin = |side: Anchor, value: i32| {
            if state.anchor.contains(side) {
                i64::from(value).abs()
            } else {
                0
            }
        };
        let all = [m.top, m.right, m.bottom, m.left];
        if all.iter().any(|v| i64::from(*v).abs() > width.max(height)) {
            return Err("margin larger than the screen");
        }
        let ExclusiveZone::Exclusive(amount) = state.exclusive_zone else {
            continue;
        };
        let amount = i64::from(amount);
        let a = state.anchor;
        let (left, right) = (margin(Anchor::LEFT, m.left), margin(Anchor::RIGHT, m.right));
        let (top, bottom) = (margin(Anchor::TOP, m.top), margin(Anchor::BOTTOM, m.bottom));
        // The same cases, in the same order, as smithay's `LayerMap::arrange`.
        if a.contains(Anchor::TOP | Anchor::BOTTOM)
            || a.contains(Anchor::LEFT) != a.contains(Anchor::RIGHT)
        {
            across += amount + left + right;
        } else if a.contains(Anchor::LEFT | Anchor::RIGHT)
            || a.intersects(Anchor::TOP | Anchor::BOTTOM)
        {
            down += amount + top + bottom;
        }
    }
    if across > width || down > height {
        return Err("exclusive zone larger than the screen");
    }
    Ok(())
}

/// A parked surface committed (lot Q-300): it is configured as soon as it has a screen.
struct CommittedParked;

/// The surface's next configure has a size in both directions: a configure of 0 means « choose
/// your size », which a bar asking for the screen's width cannot (lot Q-300).
fn sized(layer: &LayerSurface) -> bool {
    layer
        .layer_surface()
        .with_pending_state(|state| state.size)
        .is_some_and(|size| size.w > 0 && size.h > 0)
}

/// The surface was configured at least once.
fn configured_once(surface: &WlSurface) -> bool {
    smithay::wayland::compositor::with_states(surface, |states| {
        states
            .data_map
            .get::<smithay::wayland::shell::wlr_layer::LayerSurfaceData>()
            .and_then(|data| data.lock().ok().map(|a| a.initial_configure_sent))
            .unwrap_or(false)
    })
}

/// The surface has a buffer: it shows something.
pub(crate) fn has_content(surface: &WlSurface) -> bool {
    with_renderer_surface_state(surface, |state| state.buffer().is_some()).unwrap_or(false)
}

/// Menu with an outside click pending: the root surface it belongs to, and its first popup.
/// A click on a surface of another client closes the whole chain (`xdg_popup.popup_done`).
pub(crate) struct PopupGrab {
    pub root: WlSurface,
    pub popup: PopupKind,
}

delegate_dispatch!(State: [ZwlrLayerShellV1: ()] => WlrLayerShellState);
delegate_global_dispatch!(State: [ZwlrLayerShellV1: WlrLayerShellGlobalData] => WlrLayerShellState);

/// Requests of a layer surface go to smithay, as `delegate_layer_shell!` would send them, but
/// a size beyond 2^31 is refused first: smithay turns it into a negative size and asserts
/// against it. The protocol has an error for it (`invalid_size`), which ends the client.
impl Dispatch<ZwlrLayerSurfaceV1, WlrLayerSurfaceUserData> for State {
    fn request(
        state: &mut Self,
        client: &Client,
        resource: &ZwlrLayerSurfaceV1,
        request: zwlr_layer_surface_v1::Request,
        data: &WlrLayerSurfaceUserData,
        dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_layer_surface_v1::Request::SetSize { width, height } = &request
            && (i32::try_from(*width).is_err() || i32::try_from(*height).is_err())
        {
            tracing::warn!(width, height, "anchored surface: size out of bounds");
            resource.post_error(
                zwlr_layer_surface_v1::Error::InvalidSize,
                "size beyond 2^31",
            );
            return;
        }
        <WlrLayerShellState as Dispatch<_, _, Self>>::request(
            state, client, resource, request, data, dh, data_init,
        );
    }

    fn destroyed(
        state: &mut Self,
        client: ClientId,
        resource: &ZwlrLayerSurfaceV1,
        data: &WlrLayerSurfaceUserData,
    ) {
        <WlrLayerShellState as Dispatch<_, _, Self>>::destroyed(state, client, resource, data);
    }
}
