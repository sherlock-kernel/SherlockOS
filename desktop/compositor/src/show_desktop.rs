//! « Afficher le bureau » (lot DK-06): Super + D, or the hot corner, slides the windows of the
//! active workspace off the screens, each to the side it is nearer, as macOS's « Afficher le
//! bureau » moves them aside; the same keys or the corner again bring them back where they
//! were, and the keyboard to the window that had it. A window brought to the front meanwhile
//! (the dock, Alt + Tab, a window that opens) brings them all back, as on macOS.
//!
//! The windows are not moved in the space: they are drawn shifted (`State::workspace_shift`),
//! and take no click while aside, so the clients are told nothing and nothing is laid again.
//! Windows' « Afficher le bureau » minimizes them instead; moving them aside keeps each one's
//! place, size and order without a round trip through the dock.

use std::path::PathBuf;
use std::time::Duration;

use sherlock_ui::motion::{self, Animation};
use smithay::{
    desktop::Window,
    utils::{IsAlive, Logical, Point, Rectangle},
};

use crate::{State, is_override_redirect};

pub use desktop_config::desktop::HotCorner;

/// Past the edge of the screen: a window's shadow goes with it.
const AWAY: f64 = 64.0;
/// The pointer this close to the corner, in points: the corner is reached. A pointer stops at
/// the last pixel of the screen; one more allows a screen whose edge falls between pixels.
const CORNER: f64 = 2.0;
/// The pointer this far from the corner again: it may trigger it again.
const CORNER_LEAVE: f64 = 48.0;
/// How often `desktop.conf` is looked at again, for the corner.
const RELOAD_EVERY: Duration = Duration::from_secs(2);

/// The state of « Afficher le bureau ». No corner until `desktop.conf` is read
/// (`State::watch_hot_corner`): a compositor without a session has none.
#[derive(Default)]
pub(crate) struct ShowDesktop {
    /// The windows moved aside, with how far each goes when it is all the way aside.
    aside: Vec<(Window, f64)>,
    /// From 0, the windows in place, to 1, aside.
    progress: Option<Animation>,
    /// Whether the desktop is shown, or being shown.
    shown: bool,
    /// The window that had the keyboard: it has it again when they come back.
    focused: Option<Window>,
    /// The corner chosen in `desktop.conf`, the file, and whether the pointer left it since it
    /// last reached it.
    corner: Option<HotCorner>,
    file: Option<PathBuf>,
    away_from_corner: bool,
    /// The corner is acting: the pointer's focus found again meanwhile, from where it was
    /// before reaching the corner, is not a visit.
    toggling: bool,
}

/// How far `window`, at `rect` on `screen`, goes to be off it: to the left when its center is in
/// the left half, else to the right; negative to the left.
pub fn aside_shift(rect: Rectangle<i32, Logical>, screen: Rectangle<i32, Logical>) -> f64 {
    let center = f64::from(rect.loc.x) + f64::from(rect.size.w) / 2.0;
    let middle = f64::from(screen.loc.x) + f64::from(screen.size.w) / 2.0;
    if center < middle {
        -(f64::from(rect.loc.x + rect.size.w - screen.loc.x) + AWAY)
    } else {
        f64::from(screen.loc.x + screen.size.w - rect.loc.x) + AWAY
    }
}

/// Whether `pointer` is in `corner` of `screen`.
pub fn in_corner(
    corner: HotCorner,
    screen: Rectangle<i32, Logical>,
    pointer: Point<f64, Logical>,
) -> bool {
    near_corner(corner, screen, pointer, CORNER)
}

fn near_corner(
    corner: HotCorner,
    screen: Rectangle<i32, Logical>,
    pointer: Point<f64, Logical>,
    within: f64,
) -> bool {
    let (left, top) = (f64::from(screen.loc.x), f64::from(screen.loc.y));
    let (right, bottom) = (
        left + f64::from(screen.size.w),
        top + f64::from(screen.size.h),
    );
    let (x, y) = match corner {
        HotCorner::None => return false,
        HotCorner::TopLeft => (left, top),
        HotCorner::TopRight => (right, top),
        HotCorner::BottomLeft => (left, bottom),
        HotCorner::BottomRight => (right, bottom),
    };
    (pointer.x - x).abs() <= within && (pointer.y - y).abs() <= within
}

impl State {
    /// Reads the corner of `file` (`desktop.conf`), then again every `RELOAD_EVERY`.
    pub fn watch_hot_corner(
        &mut self,
        handle: &smithay::reexports::calloop::LoopHandle<'static, State>,
        file: Option<PathBuf>,
    ) -> Result<(), crate::Error> {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        self.show_desktop.file = file;
        self.read_hot_corner();
        handle
            .insert_source(Timer::from_duration(RELOAD_EVERY), |_, _, state| {
                state.read_hot_corner();
                TimeoutAction::ToDuration(RELOAD_EVERY)
            })
            .map_err(|err| err.error)?;
        Ok(())
    }

    fn read_hot_corner(&mut self) {
        let Some(file) = self.show_desktop.file.as_deref() else {
            return;
        };
        let config = desktop_config::desktop::Config::read(file).unwrap_or_default();
        self.show_desktop.corner = Some(config.corner);
    }

    /// The corner that shows the desktop, as `desktop.conf` would set it.
    pub fn set_hot_corner(&mut self, corner: HotCorner) {
        self.show_desktop.corner = Some(corner);
    }

    /// Whether the desktop is shown: the windows aside, or going there.
    pub fn desktop_shown(&self) -> bool {
        self.show_desktop.shown
    }

    /// Super + D or the corner: the windows go aside, or come back.
    pub fn toggle_desktop(&mut self) {
        match self.show_desktop.shown {
            true => self.windows_back(true),
            false => self.show_desktop(),
        }
    }

    /// The windows of the active workspace go off the screens.
    pub fn show_desktop(&mut self) {
        if self.show_desktop.shown || self.is_locked() || crate::mode_switch::in_game_mode() {
            return;
        }
        if self.overview_open() {
            self.close_overview();
        }
        let now = self.now();
        let windows: Vec<Window> = self
            .space
            .elements()
            .filter(|w| !is_override_redirect(w) && self.is_visible(w))
            .cloned()
            .collect();
        let aside: Vec<(Window, f64)> = windows
            .into_iter()
            .filter_map(|window| {
                let rect = self.space.element_geometry(&window)?;
                let output = self.window_output(&window)?;
                let screen = self.space.output_geometry(&output)?;
                Some((window, aside_shift(rect, screen)))
            })
            .collect();
        tracing::info!(windows = aside.len(), "the desktop is shown");
        let focused = self.focused_window();
        let state = &mut self.show_desktop;
        let from = state.progress.map_or(0.0, |p| p.value(now));
        state.progress = Some(Animation::new(motion::SNAP_SPRING, from, 1.0, now));
        state.aside = aside;
        state.shown = true;
        state.focused = focused;
        self.queue_redraw();
        self.focus(None);
        self.refresh_pointer_focus();
    }

    /// The windows come back where they were; with `refocus`, the keyboard goes back to the
    /// window that had it.
    pub(crate) fn windows_back(&mut self, refocus: bool) {
        if !self.show_desktop.shown {
            return;
        }
        let now = self.now();
        let state = &mut self.show_desktop;
        state.shown = false;
        let from = state.progress.map_or(1.0, |p| p.value(now));
        state.progress = Some(Animation::new(motion::SNAP_SPRING, from, 0.0, now));
        let focused = state.focused.take().filter(IsAlive::alive);
        tracing::info!("the windows are back");
        self.queue_redraw();
        if refocus && let Some(window) = focused.filter(|w| self.is_visible(w)) {
            self.focus(Some(window));
        }
        self.refresh_pointer_focus();
    }

    /// How far `window` is shifted at `now` by « Afficher le bureau ».
    pub fn desktop_shift(&self, window: &Window, now: Duration) -> f64 {
        let state = &self.show_desktop;
        let Some(progress) = state.progress else {
            return 0.0;
        };
        let Some((_, far)) = state.aside.iter().find(|(w, _)| w == window) else {
            return 0.0;
        };
        // At rest, exactly in place or aside: the spring's last fraction of a pixel aside.
        let done = match self.desktop_sliding(now) {
            false => f64::from(u8::from(state.shown)),
            true => progress.value(now),
        };
        far * done
    }

    /// Whether `window` is aside, or on its way there or back: it takes no click.
    pub fn is_aside(&self, window: &Window) -> bool {
        let now = self.now();
        let state = &self.show_desktop;
        state.aside.iter().any(|(w, _)| w == window) && (state.shown || self.desktop_sliding(now))
    }

    /// The windows are moving aside or back at `now`.
    pub(crate) fn desktop_sliding(&self, now: Duration) -> bool {
        !motion::still()
            && self
                .show_desktop
                .progress
                .is_some_and(|p| !p.is_done(now, motion::GEOMETRY_PRECISION / 4096.0))
    }

    /// The windows came back: forgets them. Called after each loop iteration.
    pub(crate) fn end_show_desktop(&mut self) {
        let now = self.now();
        let state = &mut self.show_desktop;
        if !state.shown && state.progress.is_some() && !self.desktop_sliding(now) {
            let state = &mut self.show_desktop;
            state.progress = None;
            state.aside.clear();
        }
    }

    /// The pointer moved to `pointer`: in the hot corner, the desktop shows, or the windows come
    /// back. It triggers once, until the pointer leaves the corner.
    pub(crate) fn hot_corner_motion(&mut self, pointer: Point<f64, Logical>) {
        let Some(corner) = self.show_desktop.corner.filter(|c| *c != HotCorner::None) else {
            return;
        };
        if self.show_desktop.toggling {
            return;
        }
        let Some(screen) = self
            .input_output_under(pointer)
            .and_then(|o| self.space.output_geometry(&o))
        else {
            return;
        };
        if !near_corner(corner, screen, pointer, CORNER_LEAVE) {
            self.show_desktop.away_from_corner = true;
            return;
        }
        if in_corner(corner, screen, pointer) && self.show_desktop.away_from_corner {
            self.show_desktop.away_from_corner = false;
            self.show_desktop.toggling = true;
            self.toggle_desktop();
            self.show_desktop.toggling = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn each_window_goes_off_the_side_it_is_nearer() {
        let screen = rect(0, 0, 1920, 1080);
        let left = aside_shift(rect(100, 100, 600, 400), screen);
        assert_eq!(left, -(700.0 + AWAY));
        let right = aside_shift(rect(1200, 100, 600, 400), screen);
        assert_eq!(right, 720.0 + AWAY);
        // A second screen at the right: its own edges.
        let screen = rect(1920, 0, 1280, 1024);
        assert_eq!(
            aside_shift(rect(2000, 0, 400, 300), screen),
            -(480.0 + AWAY)
        );
    }

    #[test]
    fn the_corner_is_reached_at_its_last_pixels_only() {
        let screen = rect(0, 0, 1920, 1080);
        let corner = HotCorner::BottomRight;
        assert!(in_corner(corner, screen, (1919.0, 1079.0).into()));
        assert!(!in_corner(corner, screen, (1900.0, 1079.0).into()));
        assert!(!in_corner(HotCorner::None, screen, (1919.0, 1079.0).into()));
        assert!(in_corner(HotCorner::TopLeft, screen, (0.0, 0.0).into()));
        assert!(near_corner(
            corner,
            screen,
            (1890.0, 1060.0).into(),
            CORNER_LEAVE
        ));
    }
}
