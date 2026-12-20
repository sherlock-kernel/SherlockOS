//! Tabs moved by hand, as in Chrome, Firefox and Safari: a tab held and dragged along the bar
//! takes its place among the others; dragged up or down out of the bar, it is torn off into a
//! window of its own that follows the pointer (`xdg_toplevel_drag_v1`, `dnd::carry`), and
//! dropped on the bar of another Inquiry window, it joins it. The only tab of a window carries
//! the window itself. « Déplacer vers une nouvelle fenêtre » in the tab's menu does the same
//! without the pointer. The tab keeps its panes, their shells, their scrollback and where they
//! were scrolled: the windows are one process (`windows`), and the tab moves from one window's
//! state to the other's, nothing is started again.

use iced::{Point, Task, window};
use sherlock_ui::metrics;
use sherlock_ui::terminal as look;

use crate::app::{App, Message, Tab};
use crate::help::Help;
use crate::pane::{Pane, PaneId};

/// How far past the bar, up or down, the pointer tears a tab off (logical pixels).
pub const TEAR: f32 = 28.0;
/// How far the pointer moves before a held tab is dragged rather than clicked.
pub const SLOP: f32 = 4.0;

/// A tab held with the pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct Press {
    /// Its place in the bar, which follows it as it is dragged along.
    pub index: usize,
    /// Where the pointer was when it was first heard, and where it is.
    from: Option<Point>,
    at: Option<Point>,
    /// It moved past `SLOP`: dragged, not clicked.
    pub dragging: bool,
}

/// A tab's right-click menu: the tab, and where in the bar it opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabMenu {
    pub index: usize,
    pub x: f32,
}

/// What a window asks of the windows (`windows`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Out {
    /// Ctrl + Shift + N.
    NewWindow,
    /// Tab `index` into a new window; carried by the pointer held at `grab` of it, when torn
    /// off by hand.
    Detach {
        index: usize,
        grab: Option<(f32, f32)>,
    },
    /// The window goes with the pointer, held at `grab` of it: its only tab dragged.
    CarryWindow { grab: (f32, f32) },
}

/// A tab between two windows: its panes and what the window kept about them.
pub struct Moved {
    tab: Tab,
    panes: Vec<Pane>,
    help: Vec<((PaneId, u64), Help)>,
    notified: Vec<(PaneId, std::time::Instant)>,
}

/// The window's surface between `top` and `bottom` holds the tab bar: where a tab carried over
/// it is dropped.
pub fn over_bar(y: f32) -> bool {
    y < metrics::TITLE_BAR_HEIGHT + look::TAB_BAR_HEIGHT + TEAR
}

impl App {
    /// The ids of a window beyond the first start at `base`: a pane or a tab moved from one
    /// window to another keeps its id, and meets none of its new window's.
    pub fn with_base(mut self, base: u64) -> Self {
        self.next = base + 1;
        self.tab_keys = base;
        self
    }

    /// The window closes; without a window (the tests), the program ends.
    pub(crate) fn close_window(&self) -> Task<Message> {
        match self.main {
            Some(id) => window::close(id),
            None => iced::exit(),
        }
    }

    /// The window's id on Wayland, once opened.
    pub fn window(&self) -> Option<window::Id> {
        self.main
    }

    /// Tab `index` pressed: it is shown at once, as in a browser, and is held.
    pub(crate) fn tab_pressed(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tab_menu = None;
        self.active = index;
        self.home.shown = false;
        self.after_focus_change();
        self.tab_press = Some(Press {
            index,
            from: None,
            at: None,
            dragging: false,
        });
    }

    /// The pointer moved while a tab is held: past the bar, the tab is torn off; the only tab
    /// carries its window.
    pub(crate) fn tab_pointer(&mut self, at: Point) {
        let alone = self.tabs.len() == 1 && !self.home.open;
        let Some(press) = &mut self.tab_press else {
            return;
        };
        let from = *press.from.get_or_insert(at);
        press.at = Some(at);
        if !press.dragging {
            if from.distance(at) < SLOP {
                return;
            }
            press.dragging = true;
        }
        let index = press.index;
        if alone {
            self.tab_press = None;
            self.outbox.push(Out::CarryWindow {
                grab: (from.x, from.y),
            });
            return;
        }
        let top = metrics::TITLE_BAR_HEIGHT;
        let bottom = top + look::TAB_BAR_HEIGHT;
        if at.y < top - TEAR || at.y > bottom + TEAR {
            self.tab_press = None;
            // Held where it was taken, in the new window whose first tab it is.
            let left = self.tab_places.borrow().get(&index).map_or(0.0, |b| b.x);
            let grab = ((from.x - left).max(0.0) + metrics::GAP_ICON, from.y);
            self.outbox.push(Out::Detach {
                index,
                grab: Some(grab),
            });
        }
    }

    /// The pointer over tab `index` while another is dragged that way: the dragged one takes
    /// its place.
    pub(crate) fn tab_hovered(&mut self, index: usize, on: bool) {
        let Some(press) = &mut self.tab_press else {
            return;
        };
        let (Some(at), true, true) = (press.at, press.dragging, on) else {
            return;
        };
        let from = press.index;
        if index == from || index >= self.tabs.len() || from >= self.tabs.len() {
            return;
        }
        // Once the pointer is past the middle of the tab, the way it goes: a wider neighbour
        // would otherwise come back at once under the pointer.
        let middle = self.tab_places.borrow().get(&index).map(|b| b.center_x());
        let past = middle.is_none_or(|middle| (index > from) == (at.x > middle));
        if !past {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(index, tab);
        press.index = index;
        self.active = index;
    }

    /// The right-click menu of tab `index`, under the pointer.
    pub(crate) fn open_tab_menu(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.menu = None;
        self.home.menu = None;
        self.tab_menu = Some(TabMenu {
            index,
            x: self.home.pointer,
        });
    }

    /// Tab `index` taken out of the window, with its panes and its Sherlock panel. The window
    /// is left without it, as when it closes, but nothing it holds ends.
    pub fn take_tab(&mut self, index: usize) -> Option<Moved> {
        if index >= self.tabs.len() {
            return None;
        }
        self.tab_press = None;
        self.tab_menu = None;
        // The panel shown is the tab's own: it goes with it, parked.
        if self.tabs[index].key == self.panel_tab {
            self.tabs[index].parked = self.panel.take();
            self.panel_tab = 0;
        }
        let tab = self.tabs.remove(index);
        let ids: Vec<PaneId> = tab.panes.iter().map(|(_, id)| *id).collect();
        let panes = ids.iter().filter_map(|id| self.panes.remove(id)).collect();
        let help = self
            .help
            .extract_if(|(pane, _), _| ids.contains(pane))
            .collect();
        let notified = self
            .notified
            .extract_if(|pane, _| ids.contains(pane))
            .collect();
        if !self.tabs.is_empty() {
            if self.active >= self.tabs.len() || self.active > index {
                self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
            }
            self.after_focus_change();
        } else if self.home.open {
            self.home.shown = true;
        }
        Some(Moved {
            tab,
            panes,
            help,
            notified,
        })
    }

    /// `moved` joins the window at `at` in its bar (the end without), shown.
    pub fn put_tab(&mut self, moved: Moved, at: Option<usize>) {
        let Moved {
            mut tab,
            panes,
            help,
            notified,
        } = moved;
        for pane in panes {
            self.panes.insert(pane.id, pane);
        }
        self.help.extend(help);
        self.notified.extend(notified);
        tab.hovered = sherlock_ui::animated::Level::default();
        let index = at.unwrap_or(self.tabs.len()).min(self.tabs.len());
        self.tabs.insert(index, tab);
        self.active = index;
        self.home.shown = false;
        self.after_focus_change();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::Launch;

    fn pane(id: PaneId) -> Pane {
        let size = crate::pane::GridSize {
            columns: 80,
            lines: 24,
        };
        Pane::detached(id, size, crate::grid::cell_size(look::FONT_SIZE))
    }

    fn app_with(tabs: usize) -> App {
        let mut app = App::new(Launch::default(), None);
        for id in 1..=tabs as PaneId {
            app.add_tab(pane(id));
        }
        app
    }

    #[test]
    fn a_tab_held_and_moved_past_the_bar_is_torn_off() {
        let mut app = app_with(2);
        app.tab_pressed(1);
        app.tab_pointer(Point::new(100.0, 55.0));
        app.tab_pointer(Point::new(102.0, 56.0));
        assert!(app.outbox.is_empty(), "within the slop, a click");
        app.tab_pointer(Point::new(110.0, 60.0));
        assert!(app.outbox.is_empty(), "still in the bar");
        app.tab_pointer(Point::new(120.0, 200.0));
        assert!(matches!(
            app.outbox.as_slice(),
            [Out::Detach {
                index: 1,
                grab: Some(_)
            }]
        ));
        assert!(app.tab_press.is_none());
    }

    #[test]
    fn the_only_tab_carries_its_window() {
        let mut app = app_with(1);
        app.tab_pressed(0);
        app.tab_pointer(Point::new(100.0, 55.0));
        app.tab_pointer(Point::new(120.0, 55.0));
        assert_eq!(
            app.outbox,
            vec![Out::CarryWindow {
                grab: (100.0, 55.0)
            }]
        );
    }

    #[test]
    fn a_tab_dragged_over_its_neighbour_takes_its_place() {
        let mut app = app_with(3);
        let keys: Vec<u64> = app.tabs.iter().map(|t| t.key).collect();
        {
            let mut places = app.tab_places.borrow_mut();
            for index in 0..3 {
                places.insert(
                    index,
                    iced::Rectangle::new(
                        Point::new(10.0 + 100.0 * index as f32, 40.0),
                        iced::Size::new(100.0, 38.0),
                    ),
                );
            }
        }
        app.tab_pressed(0);
        app.tab_pointer(Point::new(50.0, 55.0));
        app.tab_pointer(Point::new(130.0, 55.0));
        app.tab_hovered(1, true);
        assert_eq!(
            app.tabs[0].key, keys[0],
            "not past the middle of its neighbour yet"
        );
        app.tab_pointer(Point::new(170.0, 55.0));
        app.tab_hovered(1, true);
        let after: Vec<u64> = app.tabs.iter().map(|t| t.key).collect();
        assert_eq!(after, vec![keys[1], keys[0], keys[2]]);
        assert_eq!(app.active, 1);
        // Back over the tab it just passed, the pointer still going right: nothing moves.
        app.tab_hovered(0, true);
        let again: Vec<u64> = app.tabs.iter().map(|t| t.key).collect();
        assert_eq!(again, after);
    }

    #[test]
    fn a_tab_moves_between_windows_with_its_panes() {
        let mut from = app_with(2);
        let mut to = App::new(Launch::default(), None).with_base(1 << 32);
        to.add_tab(pane((1 << 32) + 1));
        let moved_id = *from.tabs[0].panes.iter().next().unwrap().1;
        let moved = from.take_tab(0).unwrap();
        assert_eq!(from.tabs.len(), 1);
        assert!(!from.panes.contains_key(&moved_id));
        to.put_tab(moved, Some(0));
        assert_eq!(to.tabs.len(), 2);
        assert_eq!(to.active, 0);
        assert!(to.panes.contains_key(&moved_id));
        assert!(to.focused().is_some_and(|p| p.id == moved_id));
    }
}
