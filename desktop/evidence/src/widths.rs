//! The widths of the columns, chosen by hand (lot E-46), as in the Finder, the Explorer and
//! Nautilus: an edge of a column is dragged, a double click on it fits the column to its
//! content, and the widths are remembered for each view, the list's and the columns'.
//!
//! In the list, the name takes the room the other columns leave: every edge between two
//! headers follows the pointer, the column on its right growing or shrinking, the name never
//! narrower than `NAME_MIN_WIDTH`. In the columns view, each column has its own edge, on its
//! right; Alt held while dragging gives every column the same width, as Option does in the
//! Finder. No iced here.

use sherlock_ui::evidence as more;
use sherlock_ui::metrics;

/// The narrowest each column after the name can be made: its header still reads.
pub const LIST_MIN: [f32; 4] = [96.0, 64.0, 72.0, 64.0];
/// The widest a column after the name can be made.
pub const LIST_MAX: f32 = 520.0;
/// A column of the columns view: the narrowest and the widest.
pub const MILLER_MIN: f32 = 150.0;
pub const MILLER_MAX: f32 = 720.0;
/// Columns of the columns view whose width is remembered, from the left.
pub const MILLER_POSITIONS: usize = 16;
/// The edge of a column of the columns view: as wide as a pointer can catch, its rule in the
/// middle.
pub const MILLER_HANDLE: f32 = 7.0;

/// The edge of a column, which the pointer catches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// In the list: the left edge of column `k` after the name (`layout::MODIFIED`…), so the
    /// first one is the name's right edge.
    List(usize),
    /// In the columns view: the right edge of the column at this position from the left.
    Miller(usize),
}

/// An edge being dragged: where the pointer took it, the width then, and how far it may go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resize {
    pub edge: Edge,
    pub from_x: f32,
    pub from_width: f32,
    pub min: f32,
    pub max: f32,
    /// Alt held: every column of the columns view takes the width.
    pub all: bool,
}

impl Resize {
    /// The width for the pointer at `x`: in the list the edge is on the column's left, in the
    /// columns view on its right.
    pub fn width_at(&self, x: f32) -> f32 {
        let moved = x - self.from_x;
        let width = match self.edge {
            Edge::List(_) => self.from_width - moved,
            Edge::Miller(_) => self.from_width + moved,
        };
        width.clamp(self.min, self.max.max(self.min)).round()
    }
}

/// The widths of both views.
#[derive(Debug, Clone, PartialEq)]
pub struct Widths {
    /// Modified, Size, Type, Git, as `metrics::LIST_COLUMNS`.
    pub list: [f32; 4],
    /// The columns of the columns view, from the left; the others keep `COLUMN_WIDTH`.
    pub miller: Vec<f32>,
}

impl Default for Widths {
    fn default() -> Self {
        Self {
            list: metrics::LIST_COLUMNS,
            miller: Vec::new(),
        }
    }
}

impl Widths {
    /// The width of the column at `position` of the columns view, its edge included.
    pub fn miller_at(&self, position: usize) -> f32 {
        self.miller
            .get(position)
            .copied()
            .unwrap_or(more::COLUMN_WIDTH)
    }

    /// The left of the column at `position`.
    pub fn miller_left(&self, position: usize) -> f32 {
        (0..position).map(|p| self.miller_at(p)).sum()
    }

    /// How many folders above the one shown fit in `room`, beside the folder shown and the
    /// column on its right: as many as fit whole, none at least.
    pub fn miller_room(&self, room: f32) -> usize {
        let mut above = 0;
        while above < MILLER_POSITIONS && self.miller_left(above + 1) + more::COLUMN_WIDTH <= room {
            above += 1;
        }
        above.saturating_sub(1)
    }

    pub fn set_miller(&mut self, position: usize, width: f32, all: bool) {
        let width = width.clamp(MILLER_MIN, MILLER_MAX).round();
        if all {
            self.miller = vec![width; MILLER_POSITIONS];
            return;
        }
        if position >= MILLER_POSITIONS {
            return;
        }
        if self.miller.len() <= position {
            self.miller.resize(position + 1, more::COLUMN_WIDTH);
        }
        self.miller[position] = width;
    }

    pub fn set_list(&mut self, column: usize, width: f32) {
        if let Some(w) = self.list.get_mut(column) {
            *w = width.clamp(LIST_MIN[column], LIST_MAX).round();
        }
    }

    /// The lines of the views file (`crate::views`): whole pixels, only what differs from
    /// the defaults.
    pub fn to_text(&self) -> String {
        let join = |widths: &[f32]| {
            widths
                .iter()
                .map(|w| (w.round() as u32).to_string())
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut text = String::new();
        if self.list != metrics::LIST_COLUMNS {
            text.push_str(&format!("list_columns={}\n", join(&self.list)));
        }
        let mut miller = self.miller.as_slice();
        while let [rest @ .., last] = miller
            && *last == more::COLUMN_WIDTH
        {
            miller = rest;
        }
        if !miller.is_empty() {
            text.push_str(&format!("miller_columns={}\n", join(miller)));
        }
        text
    }

    /// Reads a line of the views file, each width brought back between its bounds; false for
    /// a line that is not about widths.
    pub fn read_line(&mut self, line: &str) -> bool {
        let numbers = |value: &str| -> Option<Vec<f32>> {
            value
                .split(',')
                .take(MILLER_POSITIONS)
                .map(|w| w.trim().parse::<f32>().ok().filter(|w| w.is_finite()))
                .collect()
        };
        if let Some(value) = line.strip_prefix("list_columns=") {
            if let Some(list) = numbers(value).filter(|l| l.len() == 4) {
                for (k, w) in list.into_iter().enumerate() {
                    self.set_list(k, w);
                }
            }
            true
        } else if let Some(value) = line.strip_prefix("miller_columns=") {
            self.miller.clear();
            for (p, w) in numbers(value).unwrap_or_default().into_iter().enumerate() {
                self.set_miller(p, w, false);
            }
            true
        } else {
            false
        }
    }
}

/// The width that fits the widest of `contents` (already measured), between the bounds.
pub fn fit(contents: impl IntoIterator<Item = f32>, min: f32, max: f32) -> f32 {
    let widest = contents.into_iter().fold(0.0_f32, f32::max);
    widest.ceil().clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_edge_follows_the_pointer_within_its_bounds() {
        let resize = Resize {
            edge: Edge::List(1),
            from_x: 600.0,
            from_width: 96.0,
            min: LIST_MIN[1],
            max: 200.0,
            all: false,
        };
        // To the left, the column on the right of the edge grows; to the right, it shrinks.
        assert_eq!(resize.width_at(560.0), 136.0);
        assert_eq!(resize.width_at(620.0), 76.0);
        assert_eq!(resize.width_at(900.0), LIST_MIN[1]);
        assert_eq!(resize.width_at(0.0), 200.0);
    }

    #[test]
    fn a_miller_edge_is_on_the_right_of_its_column() {
        let resize = Resize {
            edge: Edge::Miller(0),
            from_x: 240.0,
            from_width: 240.0,
            min: MILLER_MIN,
            max: MILLER_MAX,
            all: false,
        };
        assert_eq!(resize.width_at(300.0), 300.0);
        assert_eq!(resize.width_at(0.0), MILLER_MIN);
    }

    #[test]
    fn the_columns_view_fits_its_columns_by_their_widths() {
        let mut widths = Widths::default();
        // As before (lot E-13b): a column each 240 pixels, two kept for the folder shown and
        // the one on its right.
        assert_eq!(widths.miller_room(1000.0), 2);
        assert_eq!(widths.miller_room(400.0), 0);
        widths.set_miller(0, 480.0, false);
        assert_eq!(widths.miller_left(1), 480.0);
        assert_eq!(widths.miller_room(1000.0), 1);
        widths.set_miller(3, 10_000.0, true);
        assert!(widths.miller.iter().all(|w| *w == MILLER_MAX));
    }

    #[test]
    fn the_widths_go_to_the_file_and_back() {
        assert_eq!(Widths::default().to_text(), "");
        let mut widths = Widths::default();
        widths.set_list(0, 210.0);
        widths.set_miller(1, 320.0, false);
        widths.set_miller(2, more::COLUMN_WIDTH, false);
        let text = widths.to_text();
        assert_eq!(text, "list_columns=210,96,120,84\nmiller_columns=240,320\n");
        let mut back = Widths::default();
        for line in text.lines() {
            assert!(back.read_line(line));
        }
        assert_eq!(back.list, widths.list);
        assert_eq!(back.miller_at(1), 320.0);
        assert_eq!(back.miller_at(2), more::COLUMN_WIDTH);
        // A file written by hand: out of bounds, brought back; three widths for four columns,
        // or words, change nothing.
        let mut odd = Widths::default();
        assert!(odd.read_line("list_columns=1,9999,120,84"));
        assert!(odd.read_line("miller_columns=5"));
        assert_eq!(odd.list[0], LIST_MIN[0]);
        assert_eq!(odd.list[1], LIST_MAX);
        assert_eq!(odd.miller, vec![MILLER_MIN]);
        let mut short = Widths::default();
        assert!(short.read_line("list_columns=1,2,3"));
        assert!(short.read_line("miller_columns=a,b"));
        assert_eq!(short, Widths::default());
        assert!(!short.read_line("size=72"));
    }

    #[test]
    fn a_fit_takes_the_widest_within_bounds() {
        assert_eq!(fit([10.0, 140.2, 90.0], 64.0, 520.0), 141.0);
        assert_eq!(fit([], 64.0, 520.0), 64.0);
        assert_eq!(fit([4000.0], 64.0, 520.0), 520.0);
    }
}
