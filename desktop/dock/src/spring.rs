//! Spring-loading (lot D-81): during a drag and drop, the dock comes up at its edge and the icon
//! of an open application held under the drag brings its window forward, so that the drop lands
//! there, as macOS's Dock and Windows 11's taskbar do.
//!
//! - Any drag, from any application (X11 ones through the compositor, `dnd_x11.rs`): files,
//!   text, a picture. The dock hears of it as `wl_data_device` enters and moves on its surface
//!   (`dnd::Event::Dragged`), the band of a hidden dock included: it comes up as under the
//!   pointer (`hide::Hide::pointer_in`, `dock::REVEAL_DELAY`), and stays while the drag is over
//!   it.
//! - Resting `dock::SPRING_DELAY` on the icon of an application with a window, a ring fills
//!   around it (`dock::spring_ring`), then its most recent window comes forward with the
//!   keyboard, restored when it was minimized, and the ring flashes out. Still there, the ring
//!   fills again and brings the next window, the order of the first spring kept: a drag can
//!   reach any window of the application. An application with a single window springs once.
//! - Nothing may move (`motion::still`): the ring does not fill, its colour deepens instead, and
//!   it fades without growing.
//! - The drag leaving the dock, dropped, or cancelled with Escape (the compositor ends it, the
//!   dock hears it leave): everything stops, and the dock hides again as after the pointer.
//!
//! An application dragged from the Applications view (`dnd::MIME`) brings the dock up but
//! springs nothing: it is dropped among the icons to be pinned.

use std::time::Duration;

use dock_config::Position as Edge;
use iced::{Point, Task};
use sherlock_ui::dock;

use crate::app::{Dock, Message};
use crate::items::Target;
use crate::windows::{Request, Window};

/// The icon under the drag and the windows it brings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spring {
    over: Option<Over>,
    /// The icon that just sprang, and when: its ring flashes out.
    flash: Option<(Target, Duration)>,
    /// Where the drag is on the surface, the margin of the surface then, and whether it springs:
    /// a dock that slides under a drag held still is told nothing by the compositor, so the
    /// place is moved with the surface (`Dock::follow_drag`).
    at: Option<(Point, i32, bool)>,
}

#[derive(Debug, Clone, PartialEq)]
struct Over {
    target: Target,
    /// Since when the ring fills; `None` once spent (a single window brought).
    since: Option<Duration>,
    /// The windows it brings in turn, the most recent first, as they were at its first spring.
    order: Vec<u64>,
    turn: usize,
}

impl Spring {
    /// The drag is over `target`, an icon that may spring, or over none (`None`), at `now`. The
    /// same icon keeps its wait; another starts one.
    pub fn over(&mut self, target: Option<Target>, now: Duration) {
        match (target, &self.over) {
            (Some(target), Some(over)) if over.target == target => {}
            (Some(target), _) => {
                self.over = Some(Over {
                    target,
                    since: Some(now),
                    order: Vec::new(),
                    turn: 0,
                });
            }
            (None, _) => self.over = None,
        }
    }

    /// The drag left the dock, was dropped or cancelled: nothing springs, nothing flashes.
    pub fn stop(&mut self) {
        self.over = None;
        self.flash = None;
        self.at = None;
    }

    /// Time passes: the icon whose wait ended at `now`, which springs. Its ring starts filling
    /// again for the next window.
    pub fn tick(&mut self, now: Duration) -> Option<Target> {
        let over = self.over.as_mut()?;
        let since = over.since?;
        if now < since + dock::SPRING_DELAY {
            return None;
        }
        over.since = Some(now);
        self.flash = Some((over.target.clone(), now));
        Some(over.target.clone())
    }

    /// The window the icon that sprang brings now, among `windows` (the least recent first, as
    /// `Dock::windows_of` gives them): the most recent at the first spring, then each of the
    /// others in turn. With a single window, the icon is spent.
    pub fn next_window(&mut self, windows: &[Window]) -> Option<u64> {
        let over = self.over.as_mut()?;
        if over.order.is_empty() {
            over.order = windows.iter().rev().map(|w| w.id).collect();
        }
        let live: Vec<u64> = (over.order.iter())
            .copied()
            .filter(|id| windows.iter().any(|w| w.id == *id))
            .collect();
        if live.len() < 2 {
            over.since = None;
        }
        let id = *live.get(over.turn % live.len().max(1))?;
        over.turn += 1;
        Some(id)
    }

    /// The icon cannot spring after all (no window the dock can bring): it waits no more.
    pub fn spend(&mut self) {
        if let Some(over) = &mut self.over {
            over.since = None;
        }
    }

    /// How far the ring of `target` filled at `now`, from 0 to 1, while it waits.
    pub fn progress(&self, target: &Target, now: Duration) -> Option<f32> {
        let over = self.over.as_ref().filter(|o| &o.target == target)?;
        let since = over.since?;
        let waited = now.saturating_sub(since).as_secs_f32();
        Some((waited / dock::SPRING_DELAY.as_secs_f32()).clamp(0.0, 1.0))
    }

    /// How far the flash of `target` went at `now`, from 0 to 1, while it lasts.
    pub fn flash(&self, target: &Target, now: Duration) -> Option<f32> {
        let (_, at) = self.flash.as_ref().filter(|f| &f.0 == target)?;
        let t = now.saturating_sub(*at).as_secs_f32() / dock::SPRING_FLASH.as_secs_f32();
        (t < 1.0).then_some(t)
    }

    /// The icon under the drag, while it waits to spring.
    pub fn waiting(&self) -> Option<&Target> {
        (self.over.as_ref())
            .filter(|o| o.since.is_some())
            .map(|o| &o.target)
    }

    /// Frames are needed: a ring fills or flashes.
    pub fn running(&self, now: Duration) -> bool {
        self.waiting().is_some()
            || self
                .flash
                .as_ref()
                .is_some_and(|(_, at)| now < *at + dock::SPRING_FLASH)
    }
}

impl Dock {
    /// Something is dragged over the dock at `point` (`dnd::Event::Dragged`): the dock comes up
    /// as under the pointer, the icons grow, and the icon under it starts to wait when it may
    /// spring (`springs`: not an application dragged from the Applications view).
    pub fn dragged(&mut self, point: Point, springs: bool) -> Task<Message> {
        let now = self.clock();
        self.hide.pointer_in(now);
        let hide = self.apply_hide();
        let changed = self.hover(Some(point), now);
        let under = (springs && !self.hide.hidden())
            .then(|| self.layout(now).icon_for(point))
            .flatten()
            .filter(|&index| self.springs(index))
            .map(|index| self.items[index].target());
        if under.is_some() && self.spring.waiting() != under.as_ref() {
            tracing::debug!(icon = ?under, "a drag waits on an icon");
        }
        self.spring.over(under, now);
        self.spring.at = Some((point, self.margin(), springs));
        if changed {
            return Task::batch([hide, self.input_region()]);
        }
        hide
    }

    /// The surface slid under a drag held still (it came up for it): the drag's place on the
    /// surface moves with it, as the next motion would say, and its icon may spring.
    pub(crate) fn follow_drag(&mut self) -> Task<Message> {
        let Some((point, margin, springs)) = self.spring.at else {
            return Task::none();
        };
        let delta = (self.margin() - margin) as f32;
        if delta == 0.0 {
            return Task::none();
        }
        let point = match self.geometry.position {
            Edge::Bottom => Point::new(point.x, point.y + delta),
            Edge::Top => Point::new(point.x, point.y - delta),
            Edge::Left => Point::new(point.x - delta, point.y),
            Edge::Right => Point::new(point.x + delta, point.y),
        };
        self.dragged(point, springs)
    }

    /// The drag left the dock, was dropped or cancelled: nothing springs, and a dock that came
    /// up for it hides `HIDE_DELAY` later, as after the pointer.
    pub fn drag_gone(&mut self) -> Task<Message> {
        let now = self.clock();
        self.spring.stop();
        self.hide.pointer_out(now);
        let hide = self.apply_hide();
        if self.hover(None, now) {
            return Task::batch([hide, self.input_region()]);
        }
        hide
    }

    /// Whether icon `index` springs: its application has a window the dock can bring.
    pub fn springs(&self, index: usize) -> bool {
        self.windows
            .as_ref()
            .is_some_and(|w| w.controllable && !self.windows_of(index).is_empty())
    }

    /// The icon of `target` sprang: the next of its windows comes forward, with the keyboard,
    /// restored when it was minimized (`Request::Activate`).
    pub(crate) fn spring_open(&mut self, target: &Target) {
        let Some(index) = self.index_of(target) else {
            self.spring.spend();
            return;
        };
        let windows = self.windows_of(index);
        if !self.springs(index) {
            self.spring.spend();
            return;
        }
        let Some(id) = self.spring.next_window(&windows) else {
            self.spring.spend();
            return;
        };
        let Some(window) = windows.iter().find(|w| w.id == id) else {
            return;
        };
        tracing::info!(
            icon = %self.items[index].name,
            window = %window.title,
            minimized = window.minimized,
            "a drag held on the icon brings its window forward"
        );
        self.sources.control.send_to(Request::Activate, window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn window(id: u64, recency: u64) -> Window {
        Window {
            recency,
            ..Window::new(id, "editor", false)
        }
    }

    #[test]
    fn an_icon_springs_after_the_delay_and_another_starts_again() {
        let editor = Target::App(String::from("editor"));
        let files = Target::App(String::from("files"));
        let mut spring = Spring::default();
        spring.over(Some(editor.clone()), ms(0));
        assert_eq!(spring.progress(&editor, ms(0)), Some(0.0));
        assert!(spring.running(ms(0)));
        assert_eq!(spring.tick(dock::SPRING_DELAY - ms(1)), None);
        // Moving on the same icon keeps the wait.
        spring.over(Some(editor.clone()), ms(300));
        assert_eq!(spring.tick(dock::SPRING_DELAY), Some(editor.clone()));
        assert!(spring.flash(&editor, dock::SPRING_DELAY).is_some());
        // Another icon waits from the start.
        let t = dock::SPRING_DELAY + ms(10);
        spring.over(Some(files.clone()), t);
        assert_eq!(spring.progress(&editor, t), None);
        assert_eq!(spring.tick(t + dock::SPRING_DELAY - ms(1)), None);
        // Between the icons: nothing waits.
        spring.over(None, t + ms(100));
        assert_eq!(spring.tick(t + Duration::from_secs(5)), None);
        assert!(!spring.running(t + Duration::from_secs(5)));
    }

    #[test]
    fn the_most_recent_window_first_then_the_others_in_turn() {
        let mut spring = Spring::default();
        spring.over(Some(Target::App(String::from("editor"))), ms(0));
        // The least recent first, as the dock lists them.
        let windows = [window(1, 1), window(2, 2), window(3, 3)];
        assert!(spring.tick(dock::SPRING_DELAY).is_some());
        assert_eq!(spring.next_window(&windows), Some(3));
        // Each window brought becomes the most recent: the order of the first spring stays.
        let brought_2 = [window(1, 1), window(3, 4), window(2, 5)];
        assert!(spring.tick(2 * dock::SPRING_DELAY).is_some());
        assert_eq!(spring.next_window(&windows), Some(2));
        assert!(spring.tick(3 * dock::SPRING_DELAY).is_some());
        assert_eq!(spring.next_window(&brought_2), Some(1));
        // A window closed meanwhile is skipped.
        let closed_3 = [window(2, 5), window(1, 6)];
        assert!(spring.tick(4 * dock::SPRING_DELAY).is_some());
        assert_eq!(
            spring.next_window(&closed_3),
            Some(1),
            "round again, without 3"
        );
    }

    #[test]
    fn a_single_window_springs_once() {
        let mut spring = Spring::default();
        spring.over(Some(Target::App(String::from("editor"))), ms(0));
        assert!(spring.tick(dock::SPRING_DELAY).is_some());
        assert_eq!(spring.next_window(&[window(7, 1)]), Some(7));
        assert_eq!(spring.waiting(), None, "spent");
        assert_eq!(spring.tick(Duration::from_secs(10)), None);
    }

    #[test]
    fn stopping_ends_the_wait_and_the_flash() {
        let editor = Target::App(String::from("editor"));
        let mut spring = Spring::default();
        spring.over(Some(editor.clone()), ms(0));
        assert!(spring.tick(dock::SPRING_DELAY).is_some());
        spring.stop();
        assert_eq!(spring.flash(&editor, dock::SPRING_DELAY), None);
        assert!(!spring.running(dock::SPRING_DELAY));
    }
}
