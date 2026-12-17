//! The grid of the desktop (lot DK-01): cells counted from the top left corner, as Windows' and
//! KDE's desktops fill them, a column downwards and then the next one to its right (lot Q-318:
//! the Finder's top right corner sent everything not moved by hand to the right). The cells
//! share the whole work area, so that the first column touches its left edge and the last one
//! its right edge. Pure logic, without iced's widgets: where each item goes, which item is under
//! the pointer, which ones a lasso crosses, where an arrow key leads.

use iced::{Point, Rectangle, Size};
use sherlock_ui::desktop as tokens;

/// A cell: its column counted from the left edge, its row from the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Slot {
    pub col: u16,
    pub row: u16,
}

impl Slot {
    pub const fn new(col: u16, row: u16) -> Self {
        Self { col, row }
    }
}

/// The grid laid over the work area of the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Where the cells go: the work area less `tokens::EDGE` all around, its width and height
    /// those of the cells, which share it (at most a pixel per cell left over).
    pub area: Rectangle,
    pub cell: Size,
    pub cols: u16,
    pub rows: u16,
    /// The icon's side, its label's text size.
    pub icon: f32,
    pub label: f32,
}

/// An arrow key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    Up,
    Down,
}

impl Grid {
    /// The grid of a surface of `size` for icons of `icon` and labels of `label`: as many cells
    /// as fit, each at least `tokens::cell`, sharing the room that is left between them, as
    /// KDE's desktop does; the cells in whole pixels, so that the icons stay sharp. At least one
    /// cell, even on a surface too small for one.
    pub fn new(size: Size, icon: f32, label: f32) -> Self {
        let (width, height) = tokens::cell(icon, label);
        let room = Size::new(
            (size.width - 2.0 * tokens::EDGE).max(width),
            (size.height - 2.0 * tokens::EDGE).max(height),
        );
        let count = |room: f32, side: f32| ((room / side).floor() as u16).max(1);
        let (cols, rows) = (count(room.width, width), count(room.height, height));
        let share = |room: f32, n: u16, side: f32| (room / f32::from(n)).floor().max(side);
        let cell = Size::new(
            share(room.width, cols, width),
            share(room.height, rows, height),
        );
        Self {
            area: Rectangle {
                x: tokens::EDGE,
                y: tokens::EDGE,
                width: f32::from(cols) * cell.width,
                height: f32::from(rows) * cell.height,
            },
            cell,
            cols,
            rows,
            icon,
            label,
        }
    }

    /// Cells in the grid.
    pub fn count(&self) -> usize {
        usize::from(self.cols) * usize::from(self.rows)
    }

    /// Whether `slot` lies in the grid.
    pub fn holds(&self, slot: Slot) -> bool {
        slot.col < self.cols && slot.row < self.rows
    }

    /// `slot` brought into the grid: the nearest cell of the grid.
    pub fn clamp(&self, slot: Slot) -> Slot {
        Slot::new(slot.col.min(self.cols - 1), slot.row.min(self.rows - 1))
    }

    /// The position of `slot` in the order cells fill: down a column, then the next column.
    pub fn order(&self, slot: Slot) -> usize {
        usize::from(slot.col) * usize::from(self.rows) + usize::from(slot.row)
    }

    /// The cell at `order` in the filling order.
    pub fn slot(&self, order: usize) -> Slot {
        let rows = usize::from(self.rows);
        let col = (order / rows).min(usize::from(self.cols) - 1);
        Slot::new(col as u16, (order % rows) as u16)
    }

    /// The top left corner of `slot` on the surface.
    pub fn origin(&self, slot: Slot) -> Point {
        self.origin_at(f32::from(slot.col), f32::from(slot.row))
    }

    /// The top left corner of a cell at column `col` and row `row`, which may fall between
    /// cells (lot DK-04, the grid off).
    pub fn origin_at(&self, col: f32, row: f32) -> Point {
        Point::new(
            self.area.x + col * self.cell.width,
            self.area.y + row * self.cell.height,
        )
    }

    /// The column and row, in cells, of a cell whose top left corner is at `origin`, kept on
    /// the grid: where an icon dropped there lies.
    pub fn spot_of(&self, origin: Point) -> (f32, f32) {
        let col = (origin.x - self.area.x) / self.cell.width;
        let row = (origin.y - self.area.y) / self.cell.height;
        (
            col.clamp(0.0, f32::from(self.cols - 1)),
            row.clamp(0.0, f32::from(self.rows - 1)),
        )
    }

    /// The cell under `point`, if it lies on the grid.
    pub fn slot_at(&self, point: Point) -> Option<Slot> {
        if point.x < self.area.x || point.y < self.area.y {
            return None;
        }
        let col = ((point.x - self.area.x) / self.cell.width).floor();
        let row = ((point.y - self.area.y) / self.cell.height).floor();
        let slot = Slot::new(col as u16, row as u16);
        (col.is_finite() && row.is_finite() && self.holds(slot)).then_some(slot)
    }

    /// The cell nearest to `point`, wherever it lies: on the screen's edge, past the grid,
    /// the cell along that edge. Where an icon dropped there lands.
    pub fn nearest_slot(&self, point: Point) -> Slot {
        let index = |at: f32, from: f32, side: f32, count: u16| {
            let i = ((at - from) / side).floor();
            if i.is_nan() {
                0
            } else {
                i.clamp(0.0, f32::from(count - 1)) as u16
            }
        };
        Slot::new(
            index(point.x, self.area.x, self.cell.width, self.cols),
            index(point.y, self.area.y, self.cell.height, self.rows),
        )
    }

    /// The square of the icon in `slot`, with the room of its backdrop.
    pub fn icon_box(&self, slot: Slot) -> Rectangle {
        self.icon_box_at(self.origin(slot))
    }

    /// The square of the icon of a cell whose top left corner is at `origin`.
    pub fn icon_box_at(&self, origin: Point) -> Rectangle {
        let side = self.icon + 2.0 * tokens::ICON_PADDING;
        Rectangle {
            x: origin.x + (self.cell.width - side) / 2.0,
            y: origin.y,
            width: side,
            height: side,
        }
    }

    /// The room of the label in `slot`, its lines at rest.
    pub fn label_box(&self, slot: Slot) -> Rectangle {
        self.label_box_at(self.origin(slot))
    }

    /// The room of the label of a cell whose top left corner is at `origin`.
    pub fn label_box_at(&self, origin: Point) -> Rectangle {
        let top = self.icon + 3.0 * tokens::ICON_PADDING;
        Rectangle {
            x: origin.x + 2.0,
            y: origin.y + top - tokens::ICON_PADDING,
            width: self.cell.width - 4.0,
            height: self.cell.height - top - tokens::CELL_BOTTOM + tokens::ICON_PADDING,
        }
    }

    /// Whether `point` is on the icon or on the label of `slot`: the rest of the cell is the
    /// desktop, where a press starts a lasso.
    pub fn hits(&self, slot: Slot, point: Point) -> bool {
        self.hits_at(self.origin(slot), point)
    }

    /// `hits`, for a cell whose top left corner is at `origin`.
    pub fn hits_at(&self, origin: Point, point: Point) -> bool {
        self.icon_box_at(origin).contains(point) || self.label_box_at(origin).contains(point)
    }

    /// Whether the icon or the label of `slot` meets `rect`, a lasso.
    pub fn meets(&self, slot: Slot, rect: Rectangle) -> bool {
        self.meets_at(self.origin(slot), rect)
    }

    /// `meets`, for a cell whose top left corner is at `origin`.
    pub fn meets_at(&self, origin: Point, rect: Rectangle) -> bool {
        rect.intersects(&self.icon_box_at(origin)) || rect.intersects(&self.label_box_at(origin))
    }
}

/// Where each item goes. `kept[i]` is the place kept for item `i`, if any: it keeps it when it
/// is free, else it takes the free cell nearest to it. The others take the first free cells in
/// the filling order, in their order. When the grid is full, the rest pile on its last cell.
pub fn place(grid: &Grid, kept: &[Option<Slot>]) -> Vec<Slot> {
    let mut taken = vec![false; grid.count()];
    let mut slots: Vec<Option<Slot>> = vec![None; kept.len()];
    // The places kept inside the grid first, then those of a larger screen brought in.
    for inside in [true, false] {
        for (i, place) in kept.iter().enumerate() {
            let Some(place) = place else { continue };
            if grid.holds(*place) != inside {
                continue;
            }
            if let Some(slot) = nearest_free(grid, &taken, grid.clamp(*place)) {
                taken[grid.order(slot)] = true;
                slots[i] = Some(slot);
            }
        }
    }
    let mut next = 0;
    slots
        .into_iter()
        .map(|slot| {
            slot.unwrap_or_else(|| {
                while next < taken.len() && taken[next] {
                    next += 1;
                }
                match taken.get_mut(next) {
                    Some(cell) => {
                        *cell = true;
                        grid.slot(next)
                    }
                    None => grid.slot(grid.count() - 1),
                }
            })
        })
        .collect()
}

/// The cells of `count` items laid one after the other in the filling order (« Ranger par »,
/// « Aligner »).
pub fn sequence(grid: &Grid, count: usize) -> Vec<Slot> {
    (0..count)
        .map(|i| grid.slot(i.min(grid.count() - 1)))
        .collect()
}

/// The free cell nearest to `target`, `target` itself when free; `None` when the grid is full.
pub fn nearest_free(grid: &Grid, taken: &[bool], target: Slot) -> Option<Slot> {
    let free = |slot: Slot| !taken.get(grid.order(slot)).copied().unwrap_or(true);
    if free(target) {
        return Some(target);
    }
    let reach = grid.cols.max(grid.rows);
    for ring in 1..=reach {
        let mut best: Option<(u32, Slot)> = None;
        let low = |v: u16| v.saturating_sub(ring);
        for col in low(target.col)..=target.col.saturating_add(ring).min(grid.cols - 1) {
            for row in low(target.row)..=target.row.saturating_add(ring).min(grid.rows - 1) {
                let slot = Slot::new(col, row);
                let (dc, dr) = (col.abs_diff(target.col), row.abs_diff(target.row));
                if dc.max(dr) != ring || !free(slot) {
                    continue;
                }
                let distance = u32::from(dc) * u32::from(dc) + u32::from(dr) * u32::from(dr);
                if best.is_none_or(|(d, s)| (distance, grid.order(slot)) < (d, grid.order(s))) {
                    best = Some((distance, slot));
                }
            }
        }
        if let Some((_, slot)) = best {
            return Some(slot);
        }
    }
    None
}

/// The cells after the items `moving` were dragged so that `lead`, one of them, lands on `to`:
/// each moves by the same number of cells, kept inside the grid; one that lands on another
/// item, or on a cell another moved item took, takes the free cell nearest to it. The others
/// stay.
pub fn moved(grid: &Grid, slots: &[Slot], moving: &[usize], lead: usize, to: Slot) -> Vec<Slot> {
    let Some(from) = slots.get(lead).copied() else {
        return slots.to_vec();
    };
    let (dc, dr) = (
        i32::from(to.col) - i32::from(from.col),
        i32::from(to.row) - i32::from(from.row),
    );
    let mut taken = vec![false; grid.count()];
    for (i, slot) in slots.iter().enumerate() {
        if !moving.contains(&i) && grid.holds(*slot) {
            taken[grid.order(*slot)] = true;
        }
    }
    let mut out = slots.to_vec();
    // The lead first, so that it lands where the pointer is.
    let order = std::iter::once(lead).chain(moving.iter().copied().filter(|&i| i != lead));
    for i in order {
        let Some(slot) = slots.get(i) else { continue };
        let shift =
            |v: u16, d: i32, max: u16| (i32::from(v) + d).clamp(0, i32::from(max) - 1) as u16;
        let target = Slot::new(
            shift(slot.col, dc, grid.cols),
            shift(slot.row, dr, grid.rows),
        );
        if let Some(free) = nearest_free(grid, &taken, target) {
            taken[grid.order(free)] = true;
            out[i] = free;
        }
    }
    out
}

/// The item an arrow leads to from item `from`, as the Finder's desktop: the nearest one in
/// that direction, those on the same line or column first. `None` at an edge.
pub fn step(slots: &[Slot], from: usize, arrow: Arrow) -> Option<usize> {
    let here = *slots.get(from)?;
    let (col, row) = (i32::from(here.col), i32::from(here.row));
    slots
        .iter()
        .enumerate()
        .filter(|&(i, slot)| i != from && *slot != here)
        .filter_map(|(i, slot)| {
            let (c, r) = (i32::from(slot.col), i32::from(slot.row));
            // Columns are counted from the left: going right is a larger column.
            let (ahead, aside) = match arrow {
                Arrow::Left => (col - c, r - row),
                Arrow::Right => (c - col, r - row),
                Arrow::Up => (row - r, c - col),
                Arrow::Down => (r - row, c - col),
            };
            (ahead > 0).then_some((aside.abs(), ahead, i))
        })
        .min()
        .map(|(_, _, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(cols: u16, rows: u16) -> Grid {
        let (w, h) = tokens::cell(64.0, 12.0);
        let size = Size::new(
            f32::from(cols) * w + 2.0 * tokens::EDGE,
            f32::from(rows) * h + 2.0 * tokens::EDGE,
        );
        let grid = Grid::new(size, 64.0, 12.0);
        assert_eq!((grid.cols, grid.rows), (cols, rows));
        grid
    }

    #[test]
    fn cells_fill_down_from_the_top_left() {
        let grid = grid(4, 3);
        assert_eq!(grid.slot(0), Slot::new(0, 0));
        assert_eq!(grid.slot(2), Slot::new(0, 2));
        assert_eq!(grid.slot(3), Slot::new(1, 0));
        let first = grid.origin(Slot::new(0, 0));
        let second = grid.origin(Slot::new(1, 0));
        assert!(first.x < second.x, "the first column is the leftmost");
        assert_eq!(
            first,
            Point::new(tokens::EDGE, tokens::EDGE),
            "in the corner"
        );
        assert_eq!(
            grid.slot_at(first + iced::Vector::new(5.0, 5.0)),
            Some(Slot::new(0, 0))
        );
        assert_eq!(
            grid.slot_at(Point::new(1.0, 1.0)),
            None,
            "the edge is no cell"
        );
    }

    /// The owner's screen, 16 December: 1920 × 1080 less the bar and the dock. Every cell can
    /// be reached, the first column against the left edge and the last one against the right
    /// edge; nothing is left over on one side (lot Q-318: 68 pixels on the left, wider than
    /// the margin, where no icon could go).
    #[test]
    fn the_cells_reach_every_edge_of_the_work_area() {
        for (size, icon, label) in [
            (Size::new(1920.0, 980.0), 64.0, 12.0),
            (Size::new(1920.0, 1080.0), 64.0, 12.0),
            (Size::new(2560.0, 1380.0), 96.0, 14.0),
            (Size::new(1366.0, 700.0), 32.0, 10.0),
            (Size::new(1280.0, 720.0), 128.0, 16.0),
        ] {
            let grid = Grid::new(size, icon, label);
            let (min_w, min_h) = tokens::cell(icon, label);
            assert!(grid.cell.width >= min_w && grid.cell.height >= min_h);
            assert_eq!(grid.cell.width.fract(), 0.0, "whole pixels");
            // From edge to edge: the room left after the last cell is under a pixel a cell.
            let right = size.width - tokens::EDGE - (grid.area.x + grid.area.width);
            let bottom = size.height - tokens::EDGE - (grid.area.y + grid.area.height);
            assert!(
                (0.0..f32::from(grid.cols)).contains(&right),
                "{size:?}: {right} px left on the right"
            );
            assert!(
                (0.0..f32::from(grid.rows)).contains(&bottom),
                "{size:?}: {bottom} px left at the bottom"
            );
            assert_eq!(grid.area.x, tokens::EDGE, "nothing left on the left");
            let last = Slot::new(grid.cols - 1, grid.rows - 1);
            // Each corner cell is under the pointer there, and an icon dropped past the edge of
            // the screen lands in the cell along it.
            let corners = [
                (
                    Point::new(tokens::EDGE + 1.0, tokens::EDGE + 1.0),
                    Slot::new(0, 0),
                ),
                (
                    Point::new(size.width - tokens::EDGE - right - 1.0, tokens::EDGE + 1.0),
                    Slot::new(grid.cols - 1, 0),
                ),
                (
                    Point::new(
                        tokens::EDGE + 1.0,
                        size.height - tokens::EDGE - bottom - 1.0,
                    ),
                    Slot::new(0, grid.rows - 1),
                ),
            ];
            for (point, slot) in corners {
                assert_eq!(grid.slot_at(point), Some(slot), "{size:?} {point:?}");
            }
            assert_eq!(grid.nearest_slot(Point::new(-40.0, -40.0)), Slot::new(0, 0));
            assert_eq!(grid.nearest_slot(Point::new(0.0, 500.0)).col, 0);
            assert_eq!(grid.nearest_slot(Point::new(size.width, size.height)), last);
            assert_eq!(
                grid.nearest_slot(Point::new(f32::NAN, 0.0)),
                Slot::new(0, 0)
            );
            let far = grid.origin(last);
            assert!(far.x + grid.cell.width <= size.width - tokens::EDGE);
            assert!(far.y + grid.cell.height <= size.height - tokens::EDGE);
            // A cell dropped at the left edge's own corner reads back as the first column.
            assert_eq!(grid.spot_of(Point::new(0.0, tokens::EDGE)), (0.0, 0.0));
        }
        let grid = Grid::new(Size::new(1920.0, 980.0), 64.0, 12.0);
        assert_eq!(grid.cols, 17, "as many columns as before");
    }

    #[test]
    fn kept_places_stay_and_the_others_fill_the_free_cells() {
        let grid = grid(3, 3);
        let kept = [None, Some(Slot::new(0, 0)), None, Some(Slot::new(2, 2))];
        let slots = place(&grid, &kept);
        assert_eq!(slots[1], Slot::new(0, 0));
        assert_eq!(slots[3], Slot::new(2, 2));
        assert_eq!(slots[0], Slot::new(0, 1), "the first free cell");
        assert_eq!(slots[2], Slot::new(0, 2));
        // Two items kept on one cell: the second takes the nearest free one.
        let slots = place(&grid, &[Some(Slot::new(1, 1)), Some(Slot::new(1, 1))]);
        assert_eq!(slots[0], Slot::new(1, 1));
        assert_ne!(slots[1], Slot::new(1, 1));
        assert_eq!(
            slots[1].col.abs_diff(1).max(slots[1].row.abs_diff(1)),
            1,
            "next to it"
        );
    }

    #[test]
    fn a_smaller_screen_brings_far_places_in_without_taking_kept_ones() {
        let grid = grid(3, 2);
        let kept = [Some(Slot::new(9, 9)), Some(Slot::new(2, 1))];
        let slots = place(&grid, &kept);
        assert_eq!(
            slots[1],
            Slot::new(2, 1),
            "a place inside the grid comes first"
        );
        assert!(grid.holds(slots[0]));
        assert_ne!(slots[0], slots[1]);
    }

    #[test]
    fn a_full_grid_piles_the_rest_on_its_last_cell() {
        let grid = grid(2, 2);
        let slots = place(&grid, &[None; 6]);
        assert_eq!(slots[3], grid.slot(3));
        assert_eq!(slots[4], grid.slot(3));
        assert_eq!(slots[5], grid.slot(3));
        // Thousands of items are placed at once.
        let grid = self::grid(16, 8);
        let start = std::time::Instant::now();
        let slots = place(&grid, &vec![None; 5000]);
        assert_eq!(slots.len(), 5000);
        assert!(start.elapsed() < std::time::Duration::from_millis(200));
    }

    #[test]
    fn a_group_moves_together_around_the_others() {
        let grid = grid(4, 4);
        let slots = vec![Slot::new(0, 0), Slot::new(0, 1), Slot::new(2, 1)];
        // Items 0 and 1 dragged by item 0 to (2, 0): item 1 would land on item 2.
        let out = moved(&grid, &slots, &[0, 1], 0, Slot::new(2, 0));
        assert_eq!(out[0], Slot::new(2, 0));
        assert_eq!(out[2], Slot::new(2, 1), "the other item stays");
        assert_ne!(out[1], Slot::new(2, 1));
        // Dragged past the edge: kept inside.
        let out = moved(&grid, &slots, &[1], 1, Slot::new(3, 3));
        assert_eq!(out[1], Slot::new(3, 3));
        let out = moved(&grid, &slots, &[0, 1], 1, Slot::new(0, 3));
        assert!(out.iter().all(|s| grid.holds(*s)));
    }

    #[test]
    fn arrows_go_to_the_nearest_item_their_way() {
        let slots = vec![
            Slot::new(0, 0),
            Slot::new(0, 1),
            Slot::new(1, 0),
            Slot::new(3, 2),
        ];
        assert_eq!(step(&slots, 0, Arrow::Down), Some(1));
        assert_eq!(step(&slots, 0, Arrow::Right), Some(2));
        assert_eq!(step(&slots, 0, Arrow::Left), None);
        assert_eq!(step(&slots, 0, Arrow::Up), None);
        assert_eq!(step(&slots, 2, Arrow::Left), Some(0));
        assert_eq!(
            step(&slots, 1, Arrow::Right),
            Some(2),
            "the nearest line first"
        );
        assert_eq!(step(&slots, 2, Arrow::Right), Some(3));
    }

    #[test]
    fn a_place_between_cells_reads_back_from_its_corner() {
        let grid = grid(4, 3);
        let origin = grid.origin_at(1.5, 0.25);
        assert_eq!(grid.spot_of(origin), (1.5, 0.25));
        assert_eq!(grid.origin_at(2.0, 1.0), grid.origin(Slot::new(2, 1)));
        // Past the edges: kept on the grid.
        assert_eq!(grid.spot_of(Point::new(9_000.0, 9_000.0)), (3.0, 2.0));
        assert_eq!(grid.spot_of(Point::new(-500.0, -10.0)), (0.0, 0.0));
        let icon = grid.icon_box_at(origin);
        assert!(grid.hits_at(origin, icon.center()));
    }

    #[test]
    fn a_press_hits_the_icon_or_its_label_and_not_the_room_between() {
        let grid = grid(3, 3);
        let slot = Slot::new(1, 1);
        let icon = grid.icon_box(slot);
        assert!(grid.hits(slot, icon.center()));
        let label = grid.label_box(slot);
        assert!(grid.hits(slot, label.center()));
        let origin = grid.origin(slot);
        assert!(!grid.hits(slot, origin + iced::Vector::new(1.0, 1.0)));
        assert!(grid.meets(slot, icon));
    }
}
