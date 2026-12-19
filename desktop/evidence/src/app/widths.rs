//! The edges of the columns dragged, double-clicked to fit, and the menu's « Ajuster la largeur
//! des colonnes » and « Largeur des colonnes par défaut » (lot E-46). The widths are kept in
//! the views file (`crate::views`) when a drag ends.

use iced::Task;
use sherlock_ui::ellipsis;
use sherlock_ui::evidence as more;
use sherlock_ui::{metrics, typography};

use super::{App, Message};
use crate::listing::{Entry, Kind};
use crate::views::ViewMode;
use crate::widths::{self, Edge, Resize, Widths};

/// Items measured at most for a fit: the widest of a huge folder is found among its first.
const FIT_SAMPLE: usize = 2000;

impl App {
    /// The pointer took an edge: the width it may reach is decided now, so that the name
    /// keeps its room while the edge moves.
    pub(super) fn grab_edge(&mut self, edge: Edge) {
        self.menu = None;
        let x = self.pointer.x;
        let resize = match edge {
            Edge::List(k) if k < 4 => {
                let room = (self.name_room() - more::NAME_MIN_WIDTH).max(0.0);
                let from = self.view_memory.widths.list[k];
                Resize {
                    edge,
                    from_x: x,
                    from_width: from,
                    min: widths::LIST_MIN[k],
                    max: (from + room).min(widths::LIST_MAX),
                    all: false,
                }
            }
            Edge::List(_) => return,
            Edge::Miller(position) => Resize {
                edge,
                from_x: x,
                from_width: self.view_memory.widths.miller_at(position),
                min: widths::MILLER_MIN,
                max: widths::MILLER_MAX,
                all: self.modifiers.alt(),
            },
        };
        self.resizing = Some(resize);
    }

    /// The pointer moved with an edge held: the column follows it.
    pub(super) fn drag_edge(&mut self) {
        let Some(resize) = self.resizing else {
            return;
        };
        let width = resize.width_at(self.pointer.x);
        self.set_width(resize.edge, width, resize.all);
    }

    /// The button went up: the widths are kept, the columns view reads the folders that now
    /// fit.
    pub(super) fn release_edge(&mut self) -> Task<Message> {
        if self.resizing.take().is_none() {
            return Task::none();
        }
        Task::batch([self.save_views(), self.load_columns()])
    }

    fn set_width(&mut self, edge: Edge, width: f32, all: bool) {
        match edge {
            Edge::List(k) => self.view_memory.widths.set_list(k, width),
            Edge::Miller(position) => self.view_memory.widths.set_miller(position, width, all),
        }
    }

    /// A double click on an edge: the column takes the width of its widest item.
    pub(super) fn fit_edge(&mut self, edge: Edge) -> Task<Message> {
        self.resizing = None;
        match edge {
            Edge::List(k) if k < 4 => {
                let room = (self.name_room() - more::NAME_MIN_WIDTH).max(0.0);
                let max = (self.view_memory.widths.list[k] + room).min(widths::LIST_MAX);
                let fitted = widths::fit(self.list_contents(k), widths::LIST_MIN[k], max);
                self.view_memory.widths.set_list(k, fitted);
            }
            Edge::List(_) => return Task::none(),
            Edge::Miller(position) => {
                let fitted = widths::fit(
                    self.miller_contents(position),
                    widths::MILLER_MIN,
                    widths::MILLER_MAX,
                );
                self.view_memory.widths.set_miller(position, fitted, false);
            }
        }
        Task::batch([self.save_views(), self.load_columns()])
    }

    /// « Ajuster la largeur des colonnes »: every column of the view to its content, as the
    /// Explorer's « Ajuster toutes les colonnes ».
    pub(super) fn fit_columns(&mut self) -> Task<Message> {
        match self.view_mode {
            ViewMode::Columns => {
                for position in 0..=self.column_dirs.len() {
                    let fitted = widths::fit(
                        self.miller_contents(position),
                        widths::MILLER_MIN,
                        widths::MILLER_MAX,
                    );
                    self.view_memory.widths.set_miller(position, fitted, false);
                }
            }
            ViewMode::List => {
                let shown = self.panes().columns;
                for k in (0..4).filter(|k| shown[*k]) {
                    let room = (self.name_room() - more::NAME_MIN_WIDTH).max(0.0);
                    let max = (self.view_memory.widths.list[k] + room).min(widths::LIST_MAX);
                    let fitted = widths::fit(self.list_contents(k), widths::LIST_MIN[k], max);
                    self.view_memory.widths.set_list(k, fitted);
                }
            }
            _ => return Task::none(),
        }
        Task::batch([self.save_views(), self.load_columns()])
    }

    /// « Largeur par défaut »: the view's columns as Evidence first laid them out.
    pub(super) fn reset_columns(&mut self) -> Task<Message> {
        match self.view_mode {
            ViewMode::Columns => self.view_memory.widths.miller.clear(),
            ViewMode::List => self.view_memory.widths.list = Widths::default().list,
            _ => return Task::none(),
        }
        Task::batch([self.save_views(), self.load_columns()])
    }

    /// The columns of the view can be sized: the list and the columns view.
    pub fn sizable_columns(&self) -> bool {
        matches!(self.view_mode, ViewMode::List | ViewMode::Columns)
    }

    /// Room for the name of a row, as the panes give it at this width.
    fn name_room(&self) -> f32 {
        self.panes().name_width(self.panes_width())
    }

    /// The widths a list column's items take: its header, and each item's label.
    fn list_contents(&self, k: usize) -> Vec<f32> {
        let in_trash = self.location == super::Location::Trash;
        let label = crate::view::list_header_label(k, in_trash);
        let header = ellipsis::width(
            &label.to_uppercase(),
            typography::ui_semibold(),
            typography::column_header_size(),
        ) + metrics::GAP_TIGHT
            + metrics::ICON_SIZE_TINY;
        let body = |text: &str| ellipsis::width(text, typography::ui(), typography::ui_size());
        let items = self.entries.iter().take(FIT_SAMPLE);
        let mut contents: Vec<f32> = match k {
            0 => items.map(|e| body(&e.labels.date)).collect(),
            1 => items.map(|e| body(&e.labels.size)).collect(),
            2 => items.map(|e| body(&e.labels.kind)).collect(),
            _ => items
                .filter_map(|e| match (&e.origin, e.git) {
                    (Some(origin), _) => Some(body(&self.origin_label(origin))),
                    (None, Some(status)) => {
                        let (label, _) = crate::view::git_badge(status);
                        let (_, side) = metrics::BADGE_PADDING;
                        Some(
                            ellipsis::width(label, typography::ui(), typography::badge_size())
                                + 2.0 * side,
                        )
                    }
                    (None, None) => None,
                })
                .collect(),
        };
        contents.push(header);
        // A pixel more: a measured width rounds the other way once laid out.
        contents.iter().map(|w| w + 1.0).collect()
    }

    /// The widths a column of the columns view takes: its folder's name in the header, and
    /// each item's line with its icon, its marks and the chevron of a folder.
    fn miller_contents(&self, position: usize) -> Vec<f32> {
        let side = 2.0 * metrics::LIST_ROW_PADDING + widths::MILLER_HANDLE;
        let entries: &[Entry] = match self.column_dirs.get(position) {
            Some(column) => &column.entries,
            None if position == self.column_dirs.len() => &self.entries,
            None => &[],
        };
        let mut contents: Vec<f32> = entries
            .iter()
            .take(FIT_SAMPLE)
            .map(|e| {
                let name = ellipsis::width(
                    &crate::pathbar::visible(&e.name),
                    typography::ui_medium(),
                    typography::ui_size(),
                );
                let chevron = match e.kind {
                    Kind::Folder => metrics::GAP_ICON + metrics::ICON_SIZE,
                    _ => 0.0,
                };
                let marks = if e.tags.is_empty() {
                    0.0
                } else {
                    metrics::GAP_ICON + more::TAG_DOT * e.tags.len().min(3) as f32
                };
                metrics::LIST_ICON + metrics::GAP_ICON + name + chevron + marks + side + 1.0
            })
            .collect();
        if let Some(dir) = self.miller_dir(position) {
            let name = crate::view::folder_name(&dir);
            contents.push(
                ellipsis::width(&name, typography::ui_semibold(), typography::ui_size()) + side,
            );
        }
        contents
    }

    /// The folder of the column at `position` of the columns view.
    fn miller_dir(&self, position: usize) -> Option<std::path::PathBuf> {
        match self.column_dirs.get(position) {
            Some(column) => Some(column.dir.clone()),
            None if position == self.column_dirs.len() => match &self.location {
                super::Location::Folder(dir) => Some(dir.clone()),
                super::Location::Trash => None,
            },
            None => None,
        }
    }
}
