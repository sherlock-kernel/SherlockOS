//! What the window shows at its width (lot E-05): the name of a file always keeps
//! `NAME_MIN_WIDTH`. When the room runs short, the Git column folds first, then Type, the
//! preview, Size, Modified, and last the sidebar, as the Finder and Nautilus give up their
//! panes. No iced here.

use sherlock_ui::evidence as more;
use sherlock_ui::metrics;

/// The columns after the name, in the order of `metrics::LIST_COLUMNS`.
pub const MODIFIED: usize = 0;
pub const SIZE: usize = 1;
pub const KIND: usize = 2;
pub const LAST: usize = 3;

/// The panes and columns shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Panes {
    pub sidebar: bool,
    pub preview: bool,
    /// Modified (or Deleted), Size, Type, Git (or Origin).
    pub columns: [bool; 4],
    /// The local pane of the two panes, left of the listing, its rule included (lot E-39):
    /// half the room beside the sidebar.
    pub local: f32,
    /// The widths of the columns after the name, chosen by hand or not (lot E-46).
    pub widths: [f32; 4],
}

/// What folds, in turn, while the name lacks room.
#[derive(Debug, Clone, Copy)]
enum Fold {
    Column(usize),
    Preview,
    Sidebar,
}

const ORDER: [Fold; 6] = [
    Fold::Column(LAST),
    Fold::Column(KIND),
    Fold::Preview,
    Fold::Column(SIZE),
    Fold::Column(MODIFIED),
    Fold::Sidebar,
];

impl Panes {
    /// The panes for a window `width` wide. `preview`: the preview is wanted (Space).
    /// `pinned`: it was asked for at this width, so it stays and the rest folds instead.
    /// `widths`: the columns after the name (lot E-46).
    pub fn at(width: f32, preview: bool, pinned: bool, widths: [f32; 4]) -> Self {
        Self::fold(width, preview, pinned, false, widths)
    }

    /// The panes beside the local pane of the two panes (lot E-39): no preview, the listing
    /// and the local pane share the room right of the sidebar.
    pub fn dual(width: f32, widths: [f32; 4]) -> Self {
        Self::fold(width, false, false, true, widths)
    }

    fn fold(width: f32, preview: bool, pinned: bool, dual: bool, widths: [f32; 4]) -> Self {
        let mut panes = Self {
            sidebar: true,
            preview,
            columns: [true; 4],
            local: 0.0,
            widths,
        };
        for fold in ORDER {
            if dual {
                panes.local = ((width - panes.sidebar_width()) / 2.0).floor();
            }
            if panes.name_width(width) >= more::NAME_MIN_WIDTH {
                break;
            }
            match fold {
                Fold::Column(i) => panes.columns[i] = false,
                Fold::Preview if !pinned => panes.preview = false,
                Fold::Preview => {}
                Fold::Sidebar => panes.sidebar = false,
            }
        }
        if dual {
            panes.local = ((width - panes.sidebar_width()) / 2.0).floor();
        }
        panes
    }

    /// Width left of the listing: the sidebar, and the local pane of the two panes.
    pub fn left_width(&self) -> f32 {
        self.sidebar_width() + self.local
    }

    /// Width of the sidebar with its rule, as laid out.
    pub fn sidebar_width(&self) -> f32 {
        if self.sidebar {
            metrics::SIDEBAR_WIDTH + metrics::BORDER_WIDTH
        } else {
            0.0
        }
    }

    /// Width of the preview with its rule, as laid out.
    pub fn preview_width(&self) -> f32 {
        if self.preview {
            metrics::PREVIEW_WIDTH + metrics::BORDER_WIDTH
        } else {
            0.0
        }
    }

    /// Room left for the name of a row (its icon apart) in a window `width` wide.
    pub fn name_width(&self, width: f32) -> f32 {
        let columns: f32 = self
            .widths
            .iter()
            .zip(self.columns)
            .filter(|(_, shown)| *shown)
            .map(|(w, _)| w + metrics::LIST_COLUMN_GAP)
            .sum();
        width
            - self.left_width()
            - self.preview_width()
            - 2.0 * (metrics::LIST_PADDING + metrics::LIST_ROW_PADDING)
            - metrics::LIST_ICON
            - metrics::GAP_ICON
            - columns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: [f32; 4] = metrics::LIST_COLUMNS;

    #[test]
    fn the_name_keeps_its_room_at_every_width() {
        for width in [720.0, 800.0, 944.0, 1100.0, 1366.0, 1920.0, 3840.0] {
            let panes = Panes::at(width, true, false, W);
            assert!(
                panes.name_width(width) >= more::NAME_MIN_WIDTH,
                "{width}: {panes:?}"
            );
        }
    }

    #[test]
    fn panes_fold_in_order() {
        let wide = Panes::at(1920.0, true, false, W);
        assert_eq!(
            (wide.sidebar, wide.preview, wide.columns),
            (true, true, [true; 4])
        );
        // Half a 1080p screen: the preview and two columns go, the name and the dates stay.
        let half = Panes::at(944.0, true, false, W);
        assert_eq!(
            (half.sidebar, half.preview, half.columns),
            (true, false, [true, true, false, false])
        );
        // The smallest window keeps the sidebar and the date.
        let small = Panes::at(720.0, true, false, W);
        assert_eq!(
            (small.sidebar, small.preview, small.columns),
            (true, false, [true, false, false, false])
        );
        // A preview asked for at that width stays: the columns fold instead.
        let pinned = Panes::at(944.0, true, true, W);
        assert!(pinned.preview && pinned.sidebar);
        assert_eq!(pinned.columns, [false; 4]);
        // Without the preview, the columns come back sooner.
        assert!(Panes::at(1100.0, false, false, W).columns[KIND]);
    }

    #[test]
    fn the_two_panes_share_the_room_beside_the_sidebar() {
        // A laptop: the sidebar stays, the listing keeps its dates and sizes.
        let laptop = Panes::dual(1366.0, W);
        assert!(laptop.sidebar && !laptop.preview);
        assert_eq!(
            laptop.local,
            ((1366.0 - laptop.sidebar_width()) / 2.0).floor()
        );
        assert_eq!(laptop.columns, [true, true, false, false]);
        // The smallest window gives up the sidebar, then the columns.
        let small = Panes::dual(720.0, W);
        assert!(!small.sidebar);
        assert_eq!(small.local, 360.0);
        assert!(small.name_width(720.0) >= more::NAME_MIN_WIDTH);
    }
}
