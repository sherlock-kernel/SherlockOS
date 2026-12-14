//! The view's categories (lot UI-15): the table of correspondence lives in `sherlock-ui`, shared
//! with the store (ADR 0065, lot ST-04). The view never uses `Category::Games`: its games are
//! the Games app's (ADR 0062).

pub use sherlock_ui::categories::*;
