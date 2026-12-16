//! xdg-foreign (`zxdg_exporter_v2`, `zxdg_importer_v2`, lot D-75): an application gives a
//! handle of its window to another program, which puts its own window above it. The portal's
//! dialogs need it: Zen or Firefox export their window and hand the handle to
//! `xdg-desktop-portal` (`parent_window`, `wayland:<handle>`), and Evidence's file picker
//! imports it. Smithay records the parent of the picker's toplevel; the picker then opens over
//! its parent, on the parent's workspace, as a dialog of the same program would.
//!
//! Lot Q-316: a dialog belongs to the window it was opened for, as a sheet on macOS and an
//! owned window on Windows. Its owner is its xdg-shell parent (xdg-foreign, or set by its own
//! program), the window its X11 `WM_TRANSIENT_FOR` names, or the one a claim of the portal
//! gives (`shell::dialogs`: an X11 parent, `x11:<xid>`, or no parent at all). Found once, when
//! it shows, and kept: the shell sees the dialog as a window of its owner's application (no
//! Evidence icon in the dock for the file picker of Firefox), it stays above its owner,
//! minimizes, comes back and changes workspace with it, and closes when its owner closes. A
//! modal one (the portal's request, or `xdg_dialog_v1.set_modal`) keeps the keyboard from
//! its owner while it is open.

use smithay::{
    desktop::Window,
    utils::{IsAlive as _, Logical, Point, Rectangle, Size},
    wayland::{
        compositor::with_states,
        shell::xdg::{
            ToplevelSurface, XdgToplevelSurfaceData,
            dialog::{XdgDialogHandler, XdgDialogState},
        },
        xdg_foreign::{XdgForeignHandler, XdgForeignState},
    },
};

use crate::{State, is_override_redirect, shell::window_id, window_data};

/// How many owners deep a dialog may be: a dialog of a dialog of a window, and so on.
const DEPTH: usize = 8;

impl XdgForeignHandler for State {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.foreign
    }
}

smithay::delegate_xdg_foreign!(State);

/// `xdg_wm_dialog_v1`: GTK 4 says which of its dialogs are modal. The flag stays in the
/// toplevel's data, read by `State::is_modal`.
impl XdgDialogHandler for State {
    fn modal_changed(&mut self, toplevel: ToplevelSurface, is_modal: bool) {
        tracing::debug!(is_modal, "modal hint of a dialog");
        let _ = toplevel;
    }
}

smithay::delegate_xdg_dialog!(State);

/// Creates the `xdg_wm_dialog_v1` global, offered to every client.
pub(crate) fn create_dialog_global(dh: &smithay::reexports::wayland_server::DisplayHandle) {
    XdgDialogState::new::<State>(dh);
}

/// Whether the toplevel of `window` said it is modal (`xdg_dialog_v1.set_modal`).
fn hinted_modal(window: &Window) -> bool {
    window.toplevel().is_some_and(|toplevel| {
        with_states(toplevel.wl_surface(), |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| Some(data.lock().ok()?.modal))
                .unwrap_or(false)
        })
    })
}

/// The XID of a portal's `parent_window` of X11, `x11:<xid>` in hexadecimal.
pub fn x11_parent(parent: &str) -> Option<u32> {
    let xid = parent.strip_prefix("x11:")?.trim();
    let xid = xid
        .strip_prefix("0x")
        .or_else(|| xid.strip_prefix("0X"))
        .unwrap_or(xid);
    u32::from_str_radix(xid, 16).ok().filter(|x| *x != 0)
}

impl State {
    /// The window `window` is a dialog of (`xdg_toplevel.set_parent`, or set through
    /// xdg-foreign), when that window is on the screen.
    pub(crate) fn parent_of(&self, window: &Window) -> Option<Window> {
        let parent = window.toplevel()?.parent()?;
        let parent = self.window_for(&parent)?;
        (parent != *window && self.space.element_geometry(&parent).is_some()).then_some(parent)
    }

    /// The X11 window that `window` is transient for (`WM_TRANSIENT_FOR`), when it is on the
    /// screen.
    fn x11_parent_of(&self, window: &Window) -> Option<Window> {
        let id = window.x11_surface()?.is_transient_for()?;
        self.x11_window_by_id(id).filter(|parent| parent != window)
    }

    /// The X11 window of XID `id` in the space, menus aside.
    fn x11_window_by_id(&self, id: u32) -> Option<Window> {
        self.space
            .elements()
            .find(|w| {
                !is_override_redirect(w) && w.x11_surface().is_some_and(|s| s.window_id() == id)
            })
            .cloned()
    }

    /// The claim of the portal that gives `window`, if one does: the window is of the process
    /// claimed, and showed after the claim.
    fn claim_of(&self, window: &Window) -> Option<&crate::shell::Claim> {
        let pid = self.client_pid(window);
        let claim = self.claims().of(pid).filter(|_| pid != 0)?;
        (!claim.before.contains(&window_id(window))).then_some(claim)
    }

    /// The owner a claim gives `window`: the window of the parent given, else the most recently
    /// active window of the caller's process, else of the app id given, else the window active
    /// when the claim came.
    fn claimed_owner(&self, window: &Window) -> Option<Window> {
        let claim = self.claim_of(window)?;
        // Any shown window but the dialogs given by this same claim.
        let candidate = |w: &&Window| {
            *w != window
                && !is_override_redirect(w)
                && window_data(w).shown.get()
                && !(self.client_pid(w) == claim.pid && !claim.before.contains(&window_id(w)))
        };
        let latest = |keep: &dyn Fn(&Window) -> bool| {
            self.space
                .elements()
                .filter(candidate)
                .filter(|w| keep(w))
                .max_by_key(|w| window_data(w).focused_at.get())
                .cloned()
        };
        let app_id = claim.app_id.trim_end_matches(".desktop");
        x11_parent(&claim.parent)
            .and_then(|xid| self.x11_window_by_id(xid))
            .filter(|w| candidate(&w))
            .or_else(|| {
                let caller = claim.caller;
                (caller != 0)
                    .then(|| latest(&|w| self.client_pid(w) == caller))
                    .flatten()
            })
            .or_else(|| {
                (!app_id.is_empty())
                    .then(|| latest(&|w| crate::shell::app_id(w) == app_id))
                    .flatten()
            })
            .or_else(|| {
                let active = claim.active?;
                latest(&|w| window_id(w) == active)
            })
    }

    /// The window `window` belongs to, found now: its xdg-shell parent, its X11 parent, or the
    /// one a claim gives. Never itself nor one of its own dialogs.
    pub(crate) fn find_owner(&self, window: &Window) -> Option<Window> {
        let owner = self
            .parent_of(window)
            .or_else(|| self.x11_parent_of(window))
            .or_else(|| self.claimed_owner(window))?;
        let mut up = Some(owner.clone());
        for _ in 0..DEPTH {
            match up {
                Some(w) if w == *window => return None,
                Some(w) => up = self.owner_of(&w),
                None => break,
            }
        }
        Some(owner)
    }

    /// Makes `window` a dialog of the owner found for it, if any and not done yet. At its
    /// first content, before it is placed, and after each loop iteration for a parent set late.
    pub(crate) fn adopt(&self, window: &Window) {
        let data = window_data(window);
        if data.owner.borrow().is_some() {
            return;
        }
        let Some(owner) = self.find_owner(window) else {
            return;
        };
        let modal = self.claim_of(window).is_some_and(|c| c.modal);
        tracing::info!(
            dialog = %crate::shell::app_id(window),
            owner = %crate::shell::app_id(&owner),
            modal,
            "a dialog belongs to its window"
        );
        data.modal.set(modal);
        *data.owner.borrow_mut() = Some(owner);
    }

    /// The window `window` is a dialog of, while it lives (lot Q-316).
    pub(crate) fn owner_of(&self, window: &Window) -> Option<Window> {
        let owner = window_data(window).owner.borrow().clone()?;
        owner.alive().then_some(owner)
    }

    /// The window at the top of the owners of `window`: itself when it belongs to none. The
    /// shell sees `window` as a window of that one's application.
    pub(crate) fn root_owner(&self, window: &Window) -> Window {
        let mut root = window.clone();
        for _ in 0..DEPTH {
            match self.owner_of(&root) {
                Some(owner) => root = owner,
                None => break,
            }
        }
        root
    }

    /// The dialogs of `window`, directly.
    pub(crate) fn dialogs_of(&self, window: &Window) -> Vec<Window> {
        self.space
            .elements()
            .filter(|w| *w != window && self.owner_of(w).as_ref() == Some(window))
            .cloned()
            .collect()
    }

    /// `window` and its dialogs, theirs too, each owner before its dialogs.
    pub(crate) fn family(&self, window: &Window) -> Vec<Window> {
        let mut family = vec![window.clone()];
        let mut next = 0;
        while next < family.len() && family.len() < 64 {
            for dialog in self.dialogs_of(&family[next]) {
                if !family.contains(&dialog) {
                    family.push(dialog);
                }
            }
            next += 1;
        }
        family
    }

    /// Whether `window` keeps the keyboard from its owner: modal by the portal's claim, or by
    /// its own hint.
    pub(crate) fn is_modal(&self, window: &Window) -> bool {
        window_data(window).modal.get() || hinted_modal(window)
    }

    /// The window that takes the keyboard when `window` is given it: its modal dialog shown,
    /// the most recent, and that one's, if any; `window` otherwise.
    pub(crate) fn modal_front(&self, window: Window) -> Window {
        let mut front = window;
        for _ in 0..DEPTH {
            let dialog = self
                .dialogs_of(&front)
                .into_iter()
                .filter(|d| self.is_modal(d) && self.is_visible(d) && window_data(d).shown.get())
                .max_by_key(|d| window_data(d).focused_at.get());
            match dialog {
                Some(dialog) => front = dialog,
                None => break,
            }
        }
        front
    }

    /// Raises the family of `window`'s owners around it: the top owner, then each dialog above
    /// its owner, `window` and its own dialogs last. Only `window` is activated.
    pub(crate) fn raise_family(&mut self, window: &Window) {
        let root = self.root_owner(window);
        let family = self.family(&root);
        if family.len() < 2 {
            self.space.raise_element(window, true);
            return;
        }
        let own = self.family(window);
        for member in family.iter().filter(|m| !own.contains(m)) {
            self.space.raise_element(member, false);
        }
        for member in &own {
            self.space.raise_element(member, member == window);
        }
    }

    /// After each loop iteration: the dialogs shown find their owner, and those whose owner
    /// closed are asked to close.
    pub(crate) fn settle_dialogs(&mut self) {
        let windows: Vec<Window> = self
            .space
            .elements()
            .filter(|w| !is_override_redirect(w) && window_data(w).shown.get())
            .cloned()
            .collect();
        for window in &windows {
            let data = window_data(window);
            let owner = data.owner.borrow().clone();
            match owner {
                None => self.adopt(window),
                Some(owner) if !owner.alive() && !data.orphaned.replace(true) => {
                    tracing::info!(
                        dialog = %crate::shell::app_id(window),
                        "the window of a dialog closed: the dialog closes too"
                    );
                    Self::close(window);
                }
                Some(_) => {}
            }
        }
    }
}

/// Where a window of `size` goes over its parent `parent`: centered on it, kept inside `area`
/// (the work area) as far as it fits.
pub fn over_parent(
    parent: Rectangle<i32, Logical>,
    size: Size<i32, Logical>,
    area: Rectangle<i32, Logical>,
) -> Point<i32, Logical> {
    let x = parent.loc.x + (parent.size.w - size.w) / 2;
    let y = parent.loc.y + (parent.size.h - size.h) / 2;
    let max_x = area.loc.x + (area.size.w - size.w).max(0);
    let max_y = area.loc.y + (area.size.h - size.h).max(0);
    (x.clamp(area.loc.x, max_x), y.clamp(area.loc.y, max_y)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn an_x11_parent_is_read_in_hexadecimal() {
        assert_eq!(x11_parent("x11:3a00007"), Some(0x3a0_0007));
        assert_eq!(x11_parent("x11:0x1e00003"), Some(0x1e0_0003));
        assert_eq!(x11_parent("x11:0"), None);
        for other in ["", "wayland:abc", "x11:", "x11:zz", "x11:123456789"] {
            assert_eq!(x11_parent(other), None, "{other}");
        }
    }

    #[test]
    fn a_dialog_is_centered_on_its_parent_and_kept_on_the_screen() {
        let area = rect(0, 32, 1920, 1048);
        let size = Size::from((800, 600));
        // A parent on the right half: the dialog over it.
        assert_eq!(
            over_parent(rect(960, 32, 960, 1048), size, area),
            Point::from((1040, 256))
        );
        // A parent smaller than the dialog, in the top left corner: kept on the screen.
        assert_eq!(
            over_parent(rect(0, 40, 400, 300), size, area),
            Point::from((0, 32))
        );
        // A parent past the bottom right corner: the dialog stays inside the work area.
        assert_eq!(
            over_parent(rect(1700, 900, 600, 400), size, area),
            Point::from((1120, 480))
        );
    }
}
