//! xdg-foreign (`zxdg_exporter_v2`, `zxdg_importer_v2`, lot D-75): an application gives a
//! handle of its window to another program, which puts its own window above it. The portal's
//! dialogs need it: Zen or Firefox export their window and hand the handle to
//! `xdg-desktop-portal` (`parent_window`, `wayland:<handle>`), and Evidence's file picker
//! imports it. Smithay records the parent of the picker's toplevel; the picker then opens over
//! its parent, on the parent's workspace, as a dialog of the same program would.

use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle, Size},
    wayland::xdg_foreign::{XdgForeignHandler, XdgForeignState},
};

use crate::State;

impl XdgForeignHandler for State {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.foreign
    }
}

smithay::delegate_xdg_foreign!(State);

impl State {
    /// The window `window` is a dialog of (`xdg_toplevel.set_parent`, or set through
    /// xdg-foreign), when that window is on the screen.
    pub(crate) fn parent_of(&self, window: &Window) -> Option<Window> {
        let parent = window.toplevel()?.parent()?;
        let parent = self.window_for(&parent)?;
        (parent != *window && self.space.element_geometry(&parent).is_some()).then_some(parent)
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
