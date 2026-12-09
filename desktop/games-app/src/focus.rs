//! Where the controller's focus is: each screen lays its focusable parts out in rows (the
//! header, the hero's buttons, the grid's lines…), and the directions move between them as the
//! eye expects: left and right inside a row, up and down to the nearest part of the next row.

/// A move of the controller's stick, its cross or the arrows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// The rows of a screen: the number of parts in each.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rows(pub Vec<usize>);

/// The focused part: its row and its place in the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Focus {
    pub row: usize,
    pub column: usize,
}

impl Focus {
    pub const fn at(row: usize, column: usize) -> Self {
        Self { row, column }
    }

    /// The focus kept inside `rows` after they changed (a game installed, a row gone).
    pub fn clamp(self, rows: &Rows) -> Self {
        let Some(last) = rows.0.iter().rposition(|&n| n > 0) else {
            return Self::default();
        };
        let mut row = self.row.min(last);
        while rows.0[row] == 0 && row > 0 {
            row -= 1;
        }
        let row = if rows.0[row] == 0 {
            rows.0.iter().position(|&n| n > 0).unwrap_or(0)
        } else {
            row
        };
        Self {
            row,
            column: self.column.min(rows.0[row].saturating_sub(1)),
        }
    }

    /// Where `direction` leads from here. Up and down keep the column as far as the next row
    /// allows, skipping empty rows; nothing moves past the edges.
    pub fn moved(self, rows: &Rows, direction: Direction) -> Self {
        let here = self.clamp(rows);
        let count = |row: usize| rows.0.get(row).copied().unwrap_or(0);
        match direction {
            Direction::Left => Self {
                column: here.column.saturating_sub(1),
                ..here
            },
            Direction::Right => Self {
                column: (here.column + 1).min(count(here.row).saturating_sub(1)),
                ..here
            },
            Direction::Up => (0..here.row)
                .rev()
                .find(|&r| count(r) > 0)
                .map_or(here, |row| Self {
                    row,
                    column: here.column.min(count(row) - 1),
                }),
            Direction::Down => {
                (here.row + 1..rows.0.len())
                    .find(|&r| count(r) > 0)
                    .map_or(here, |row| Self {
                        row,
                        column: here.column.min(count(row) - 1),
                    })
            }
        }
    }

    /// One screen of `count` rows down (`down`) or up inside the rows `within` (a grid, a
    /// list), stopping at its first and last rows (LT and RT, the page keys). Outside them,
    /// nothing moves.
    pub fn paged(
        self,
        rows: &Rows,
        within: std::ops::Range<usize>,
        down: bool,
        count: usize,
    ) -> Self {
        let here = self.clamp(rows);
        if !within.contains(&here.row) {
            return here;
        }
        let row = if down {
            (here.row + count.max(1)).min(within.end - 1)
        } else {
            here.row.saturating_sub(count.max(1)).max(within.start)
        };
        Self {
            row,
            column: here.column,
        }
        .clamp(rows)
    }

    /// The first or the last part of the rows `within` (Home and End), from inside them.
    pub fn edge(self, rows: &Rows, within: std::ops::Range<usize>, last: bool) -> Self {
        let here = self.clamp(rows);
        if !within.contains(&here.row) {
            return here;
        }
        if last {
            let row = within.end - 1;
            Self::at(row, rows.0.get(row).copied().unwrap_or(1).saturating_sub(1)).clamp(rows)
        } else {
            Self::at(within.start, 0).clamp(rows)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_inside_and_between_rows() {
        // The header (4), the hero's buttons (2), a grid of 8 in 6 columns.
        let rows = Rows(vec![4, 2, 6, 2]);
        let mut focus = Focus::at(2, 5);
        focus = focus.moved(&rows, Direction::Right);
        assert_eq!(focus, Focus::at(2, 5));
        focus = focus.moved(&rows, Direction::Down);
        assert_eq!(focus, Focus::at(3, 1));
        focus = focus.moved(&rows, Direction::Down);
        assert_eq!(focus, Focus::at(3, 1));
        focus = Focus::at(2, 4).moved(&rows, Direction::Up);
        assert_eq!(focus, Focus::at(1, 1));
        focus = focus.moved(&rows, Direction::Up);
        assert_eq!(focus, Focus::at(0, 1));
        assert_eq!(focus.moved(&rows, Direction::Up), focus);
        assert_eq!(
            Focus::at(0, 0).moved(&rows, Direction::Left),
            Focus::at(0, 0)
        );
    }

    #[test]
    fn skips_empty_rows_and_stays_inside() {
        let rows = Rows(vec![3, 0, 2]);
        assert_eq!(
            Focus::at(0, 2).moved(&rows, Direction::Down),
            Focus::at(2, 1)
        );
        assert_eq!(Focus::at(2, 0).moved(&rows, Direction::Up), Focus::at(0, 0));
        assert_eq!(Focus::at(9, 9).clamp(&rows), Focus::at(2, 1));
        assert_eq!(Focus::at(1, 0).clamp(&rows), Focus::at(0, 0));
        assert_eq!(Focus::at(1, 0).clamp(&Rows::default()), Focus::default());
        assert_eq!(Focus::at(0, 0).clamp(&Rows(vec![0, 1])), Focus::at(1, 0));
    }

    #[test]
    fn pages_through_a_grid_and_reaches_its_ends() {
        // The header, the hero, a grid of 6 lines (the last one short), the launchers.
        let rows = Rows(vec![4, 2, 6, 6, 6, 6, 6, 3, 2]);
        let grid = 2..8;
        let down = |f: Focus, n| f.paged(&rows, grid.clone(), true, n);
        let up = |f: Focus, n| f.paged(&rows, grid.clone(), false, n);
        assert_eq!(down(Focus::at(2, 4), 3), Focus::at(5, 4));
        assert_eq!(
            down(Focus::at(5, 4), 3),
            Focus::at(7, 2),
            "the last line, kept inside"
        );
        assert_eq!(
            down(Focus::at(7, 2), 3),
            Focus::at(7, 2),
            "nothing past the end"
        );
        assert_eq!(
            up(Focus::at(4, 1), 3),
            Focus::at(2, 1),
            "never above the grid"
        );
        assert_eq!(
            down(Focus::at(1, 0), 3),
            Focus::at(1, 0),
            "the hero: not a grid"
        );
        assert_eq!(
            Focus::at(4, 3).edge(&rows, grid.clone(), true),
            Focus::at(7, 2)
        );
        assert_eq!(
            Focus::at(4, 3).edge(&rows, grid.clone(), false),
            Focus::at(2, 0)
        );
        assert_eq!(Focus::at(8, 1).edge(&rows, grid, false), Focus::at(8, 1));
    }
}
