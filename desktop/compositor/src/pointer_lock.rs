//! Pointer lock and confinement (`zwp_pointer_constraints_v1`) and relative motion
//! (`zwp_relative_pointer_manager_v1`), lot Q-279: what games that look around with the mouse
//! need. A native Wayland client (Wine's Wayland driver) asks for them itself; XWayland asks
//! for them on behalf of X11 programs that grab, confine or warp the pointer, its warps
//! emulated by a lock and a cursor position hint.
//!
//! Every motion of the mouse reaches the surface with the pointer as relative motion, with
//! libinput's accelerated and unaccelerated deltas. Locked, the pointer does not move; confined,
//! it stays in the region, clamped to its nearest point. A constraint holds only while its
//! window has the pointer and the keyboard (or nothing has the keyboard), and nothing of the
//! shell is over it: the lock screen, Mission Control, a panel or the launcher with the
//! keyboard, a move, a drag, Sherlock's consent, the projection chooser, a screenshot area. It
//! drops at once when one of those comes (`unlocked`, `unconfined`), and comes back when its
//! window has the pointer and the keyboard again, the pointer inside its region, unless it was
//! a oneshot one, which the protocol ends there. As in smithay's anvil, a constraint is
//! activated only with the pointer inside its region.

use smithay::{
    delegate_pointer_constraints, delegate_relative_pointer,
    desktop::{Window, utils::bbox_from_surface_tree},
    input::pointer::{PointerHandle, RelativeMotionEvent},
    reexports::wayland_server::{DisplayHandle, protocol::wl_surface::WlSurface},
    utils::{Logical, Point, Rectangle},
    wayland::{
        compositor::{
            RectangleKind, RegionAttributes, SubsurfaceCachedState, get_parent, with_states,
        },
        pointer_constraints::{
            PointerConstraint, PointerConstraintsHandler, PointerConstraintsState,
            with_pointer_constraint,
        },
        relative_pointer::RelativePointerManagerState,
    },
};

use crate::{State, input::Hit, is_override_redirect};

/// The two globals, offered to every client, XWayland included.
pub struct PointerLock {
    _constraints: PointerConstraintsState,
    _relative: RelativePointerManagerState,
}

impl PointerLock {
    pub fn new(dh: &DisplayHandle) -> Self {
        Self {
            _constraints: PointerConstraintsState::new::<State>(dh),
            _relative: RelativePointerManagerState::new::<State>(dh),
        }
    }
}

/// The constraint in effect on the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    /// The pointer does not move: only relative motion reaches the client.
    Locked,
    /// The pointer stays in a region of the surface.
    Confined,
}

/// The active constraint: its surface, kind and region (surface coordinates).
struct Active {
    surface: WlSurface,
    kind: Constraint,
    region: Option<RegionAttributes>,
}

impl PointerConstraintsHandler for State {
    fn new_constraint(&mut self, _surface: &WlSurface, _pointer: &PointerHandle<Self>) {
        self.refresh_pointer_constraint();
    }

    /// The client draws its cursor there (XWayland's emulated warps): the pointer is put there,
    /// kept on the surface, so that it is where the client shows it once the lock ends.
    fn cursor_position_hint(
        &mut self,
        surface: &WlSurface,
        pointer: &PointerHandle<Self>,
        location: Point<f64, Logical>,
    ) {
        let active =
            with_pointer_constraint(surface, pointer, |c| c.is_some_and(|c| c.is_active()));
        if !active {
            return;
        }
        let Some(origin) = self.focus_origin(surface) else {
            return;
        };
        let bounds = bbox_from_surface_tree(surface, (0, 0));
        pointer.set_location(origin + clamp_into(location, bounds));
    }
}

delegate_pointer_constraints!(State);
delegate_relative_pointer!(State);

/// `point` brought inside `rect`, both in the same coordinates. An empty rectangle leaves it.
fn clamp_into(point: Point<f64, Logical>, rect: Rectangle<i32, Logical>) -> Point<f64, Logical> {
    if rect.size.w <= 0 || rect.size.h <= 0 {
        return point;
    }
    let x = point.x.clamp(
        f64::from(rect.loc.x),
        f64::from(rect.loc.x + rect.size.w - 1),
    );
    let y = point.y.clamp(
        f64::from(rect.loc.y),
        f64::from(rect.loc.y + rect.size.h - 1),
    );
    (x, y).into()
}

impl State {
    /// The constraint in effect on the pointer, if any.
    pub fn pointer_constraint(&self) -> Option<Constraint> {
        self.active_constraint().map(|a| a.kind)
    }

    /// The pointer is locked: it does not move, and what follows its place (the edges of a
    /// covered screen, a still pointer, shake to find) ignores it.
    pub fn pointer_locked(&self) -> bool {
        self.pointer_constraint() == Some(Constraint::Locked)
    }

    fn active_constraint(&self) -> Option<Active> {
        let pointer = self.seat.get_pointer()?;
        let surface = pointer.current_focus()?;
        let (kind, region) = with_pointer_constraint(&surface, &pointer, |c| {
            let c = c.filter(|c| c.is_active())?;
            let kind = match &*c {
                PointerConstraint::Locked(_) => Constraint::Locked,
                PointerConstraint::Confined(_) => Constraint::Confined,
            };
            Some((kind, c.region().cloned()))
        })?;
        Some(Active {
            surface,
            kind,
            region,
        })
    }

    /// The window of `surface`, or of the surface it is a subsurface of, and the place of
    /// `surface`'s origin in the space.
    fn constrained_window(&self, surface: &WlSurface) -> Option<(Window, Point<f64, Logical>)> {
        let mut offset = Point::<i32, Logical>::default();
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            offset += with_states(&root, |states| {
                states
                    .cached_state
                    .get::<SubsurfaceCachedState>()
                    .current()
                    .location
            });
            root = parent;
        }
        let window = self.window_for(&root)?;
        let loc = self.space.element_location(&window)? - window.geometry().loc + offset;
        Some((window, loc.to_f64()))
    }

    /// The origin of `surface` in the space: as the pointer found it if it is under the
    /// pointer, else from its window.
    fn focus_origin(&self, surface: &WlSurface) -> Option<Point<f64, Logical>> {
        let location = self.seat.get_pointer()?.current_location();
        match self.hit(location) {
            Some(Hit::Surface(_, hit, origin) | Hit::Layer(_, hit, origin)) if hit == *surface => {
                Some(origin)
            }
            _ => self.constrained_window(surface).map(|(_, origin)| origin),
        }
    }

    /// A constraint of `surface` may hold: nothing of the shell is over its window, and its
    /// window has the keyboard, or nothing has it. A menu of an X11 program (override-redirect)
    /// holds it while that program's window has the keyboard.
    fn constraint_allowed(&self, surface: &WlSurface) -> bool {
        if self.is_locked()
            || self.greeter
            || self.gesture_active()
            || self.dragging()
            || self.consent_shown()
            || self.projection_open()
            || self.picking_area()
            || self.overview_open()
        {
            return false;
        }
        let Some((window, _)) = self.constrained_window(surface) else {
            return false;
        };
        if self
            .seat
            .get_keyboard()
            .and_then(|k| k.current_focus())
            .is_none()
        {
            return true;
        }
        match self.focused_window() {
            Some(focused) if focused == window => true,
            Some(focused) => {
                is_override_redirect(&window)
                    && focused.x11_surface().is_some()
                    && window.x11_surface().is_some()
            }
            // A surface of the shell has the keyboard: a panel, the launcher, the lock.
            None => false,
        }
    }

    /// The constraint of the surface with the pointer follows what may hold it: deactivated
    /// when its window loses the keyboard or the shell comes over it, activated when it may
    /// hold and the pointer is inside its region. Once at each turn of the loop, after each
    /// motion and at each new constraint. Leaving the surface deactivates it (smithay).
    pub(crate) fn refresh_pointer_constraint(&mut self) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let Some(surface) = pointer.current_focus() else {
            return;
        };
        // Nothing asked on that surface: the usual case, without a hit test.
        let Some(active) =
            with_pointer_constraint(&surface, &pointer, |c| c.map(|c| c.is_active()))
        else {
            return;
        };
        let allowed = self.constraint_allowed(&surface);
        if active == allowed {
            return;
        }
        let local = self
            .focus_origin(&surface)
            .map(|origin| (pointer.current_location() - origin).to_i32_round());
        with_pointer_constraint(&surface, &pointer, |c| {
            let Some(c) = c else {
                return;
            };
            if active {
                tracing::debug!("pointer constraint deactivated");
                c.deactivate();
            } else if let Some(local) = local
                && c.region().is_none_or(|r| r.contains(local))
            {
                tracing::debug!(
                    locked = matches!(&*c, PointerConstraint::Locked(_)),
                    "pointer constraint activated"
                );
                c.activate();
            }
        });
    }

    /// The mouse moved by `delta` (accelerated) and `unaccel` (as the device gave it), at
    /// `utime` microseconds and `time` milliseconds: relative motion to the surface with the
    /// pointer, then the pointer moves, kept on the screens, unless a constraint holds it.
    /// Entry point of libinput's relative motion, and of the tests.
    pub fn pointer_relative_motion(
        &mut self,
        delta: Point<f64, Logical>,
        unaccel: Point<f64, Logical>,
        utime: u64,
        time: u32,
    ) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        // A view or a panel that came since the last motion drops the constraint first.
        self.refresh_pointer_constraint();
        let from = pointer.current_location();
        let focus = pointer
            .current_focus()
            .and_then(|s| Some((s.clone(), self.focus_origin(&s)?)));
        pointer.relative_motion(
            self,
            focus.clone(),
            &RelativeMotionEvent {
                delta,
                delta_unaccel: unaccel,
                utime,
            },
        );
        let active = self.active_constraint();
        if let Some(Active {
            kind: Constraint::Locked,
            ..
        }) = active
        {
            self.note_input();
            if self.input_wakes() {
                self.screens_on();
            }
            pointer.frame(self);
            return;
        }
        let areas: Vec<_> = (self.space.outputs())
            .filter_map(|o| self.space.output_geometry(o))
            .collect();
        let mut to = crate::udev::clamp_pointer(from, delta, &areas);
        if let (Some(active), Some((_, origin))) = (active, focus) {
            to = self.confine(&active, origin, from, to);
        }
        self.pointer_motion(to, time);
    }

    /// Where a pointer confined by `active`, whose surface has its origin at `origin`, goes
    /// from `from` towards `to`: `to` if it is inside, else the nearest point inside, else
    /// nowhere.
    fn confine(
        &self,
        active: &Active,
        origin: Point<f64, Logical>,
        from: Point<f64, Logical>,
        to: Point<f64, Logical>,
    ) -> Point<f64, Logical> {
        let inside = |p: Point<f64, Logical>| {
            let local = (p - origin).to_i32_round();
            active.region.as_ref().is_none_or(|r| r.contains(local))
                && matches!(
                    self.hit(p),
                    Some(Hit::Surface(_, s, _) | Hit::Layer(_, s, _)) if s == active.surface
                )
        };
        if inside(to) {
            return to;
        }
        let rects: Vec<Rectangle<i32, Logical>> = match &active.region {
            Some(region) => (region.rects.iter())
                .filter(|(kind, _)| matches!(kind, RectangleKind::Add))
                .map(|(_, rect)| *rect)
                .collect(),
            None => vec![bbox_from_surface_tree(&active.surface, (0, 0))],
        };
        let distance = |p: Point<f64, Logical>| (p.x - to.x).hypot(p.y - to.y);
        (rects.into_iter())
            .map(|rect| origin + clamp_into(to - origin, rect))
            .chain([(to.x, from.y).into(), (from.x, to.y).into()])
            .filter(|p| inside(*p))
            .min_by(|a, b| distance(*a).total_cmp(&distance(*b)))
            .unwrap_or(from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_clamped_into_a_rectangle() {
        let rect = Rectangle::new((10, 20).into(), (50, 40).into());
        assert_eq!(clamp_into((0.0, 0.0).into(), rect), (10.0, 20.0).into());
        assert_eq!(clamp_into((100.0, 100.0).into(), rect), (59.0, 59.0).into());
        assert_eq!(clamp_into((30.5, 25.0).into(), rect), (30.5, 25.0).into());
        let empty = Rectangle::new((10, 20).into(), (0, 0).into());
        assert_eq!(clamp_into((0.0, 0.0).into(), empty), (0.0, 0.0).into());
    }
}
