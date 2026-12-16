//! The two panes, as Transmit's (lot E-39): a server opened from the « Serveurs » page shows a
//! local folder on the left and the server's on the right. The right one is the listing
//! itself, with everything it does; the left one is a compact list of its own (names and
//! sizes, folders first), read off the interface thread. Files dragged from one to the other
//! are copied, and F6 copies what the active pane has chosen into the other's folder; Tab goes
//! from one pane to the other.

use std::path::{Path, PathBuf};

use iced::Task;
use iced::keyboard::Modifiers;
use iced::keyboard::key::{Key, Named};
use iced::widget::{operation, scrollable};

use super::{App, Location, Message};
use crate::dnd::Action;
use crate::listing::{self, Entry, Kind};

/// The local pane: its folder, what it holds, the row chosen, and whether it has the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub chosen: Option<usize>,
    pub active: bool,
    /// The folder could not be read: said in place of its items.
    pub unreadable: bool,
    /// The item to choose once the folder is read: the folder just left.
    pending: Option<PathBuf>,
    /// How far its rows are scrolled, and the height they show.
    pub scroll: (f32, f32),
}

#[derive(Debug, Clone)]
pub enum SideMessage {
    /// The toolbar's button, « Deux volets »: the local pane comes or goes.
    Toggle,
    /// A folder read, for the pane showing it.
    Read(PathBuf, Option<Vec<Entry>>),
    /// A press on a row: it is chosen, and may become a drag.
    Press(usize),
    /// A double click on a row: a folder opens in the pane, a file in its application.
    Open(usize),
    /// A segment of the pane's path, or its parent.
    Go(PathBuf),
    /// A click on the pane's background: it takes the keyboard.
    Activate,
    /// Its rows scrolled: how far, and the height they show.
    Scrolled(f32, f32),
    /// F6: what the active pane chose goes into the other's folder, copied.
    CopyAcross,
}

/// The id of the local pane's rows, scrolled to keep the chosen one in view.
pub const SIDE_ROWS: &str = "side-rows";

/// The id of the local pane, where a drop lands in its folder.
pub fn side_id() -> iced::advanced::widget::Id {
    iced::advanced::widget::Id::new("side-pane")
}

/// The folder's items as the pane lists them: folders first, then by name.
fn arrange(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by(|a, b| {
        (b.kind == Kind::Folder)
            .cmp(&(a.kind == Kind::Folder))
            .then_with(|| listing::natural(&a.name, &b.name))
    });
    entries
}

impl App {
    /// Whether the two panes are shown: the « Serveurs » page puts them aside.
    pub(crate) fn dual(&self) -> bool {
        self.side.is_some() && self.remote.page.is_none()
    }

    /// The local folder the left pane starts at: the one shown when it is local, else the last
    /// local one of the history, else home.
    pub(crate) fn local_start(&self) -> PathBuf {
        let local = |location: &Location| match location {
            Location::Folder(dir) if !crate::remote::is_remote(dir) => Some(dir.clone()),
            _ => None,
        };
        local(&self.location)
            .or_else(|| self.history.iter().rev().find_map(local))
            .unwrap_or_else(|| self.config.home.clone())
    }

    /// Reads the left pane's folder again, off the interface thread.
    pub(crate) fn side_read(&self) -> Task<Message> {
        let Some(side) = &self.side else {
            return Task::none();
        };
        let dir = side.dir.clone();
        let hidden = self.show_hidden;
        Task::perform(
            async move {
                let entries = listing::read_dir(&dir, hidden).ok().map(arrange);
                (dir, entries)
            },
            |(dir, entries)| Message::Side(SideMessage::Read(dir, entries)),
        )
    }

    /// The left pane shows `dir`.
    pub(crate) fn side_open(&mut self, dir: PathBuf) -> Task<Message> {
        let active = self.side.as_ref().is_some_and(|s| s.active);
        self.side = Some(Side {
            dir,
            entries: Vec::new(),
            chosen: None,
            active,
            unreadable: false,
            pending: None,
            scroll: (0.0, 0.0),
        });
        self.side_read()
    }

    /// A server's folder is shown: opened from the « Serveurs » page, the local pane comes
    /// beside it (`Servers::two_panes`).
    pub(super) fn show_server_folder(&mut self, folder: PathBuf) -> Task<Message> {
        let side = std::mem::take(&mut self.remote.two_panes)
            .then(|| self.local_start())
            .filter(|_| self.side.is_none());
        let go = self.go(Location::Folder(folder));
        match side {
            Some(dir) => Task::batch([go, self.side_open(dir)]),
            None => go,
        }
    }

    pub(super) fn side_message(&mut self, message: SideMessage) -> Task<Message> {
        match message {
            SideMessage::Toggle => {
                if self.side.take().is_some() {
                    return Task::none();
                }
                // The « Serveurs » page gives way to the files.
                self.remote.page = None;
                let start = self.local_start();
                return self.side_open(start);
            }
            SideMessage::Read(dir, entries) => {
                let Some(side) = self.side.as_mut().filter(|s| s.dir == dir) else {
                    return Task::none();
                };
                // The row chosen stays on its item when the folder is read again.
                let chosen = side.pending.take().or_else(|| {
                    side.chosen
                        .and_then(|i| side.entries.get(i))
                        .map(|e| e.path.clone())
                });
                side.unreadable = entries.is_none();
                side.entries = entries.unwrap_or_default();
                side.chosen = chosen.and_then(|p| side.entries.iter().position(|e| e.path == p));
            }
            SideMessage::Press(index) => {
                self.side_activate(true);
                if let Some(side) = &mut self.side {
                    side.chosen = Some(index);
                }
                self.dnd_press_side(index);
            }
            SideMessage::Open(index) => {
                self.dnd_forget();
                return self.side_enter(index);
            }
            SideMessage::Go(dir) => {
                self.side_activate(true);
                return self.side_open(dir);
            }
            SideMessage::Activate => self.side_activate(true),
            SideMessage::Scrolled(offset, height) => {
                if let Some(side) = &mut self.side {
                    side.scroll = (offset, height);
                }
            }
            SideMessage::CopyAcross => return self.copy_across(),
        }
        Task::none()
    }

    /// The left pane takes the keyboard, or gives it back to the listing.
    pub(super) fn side_activate(&mut self, active: bool) {
        if let Some(side) = &mut self.side {
            side.active = active;
        }
    }

    /// Enter on a row of the left pane: a folder opens there, a file in its application.
    fn side_enter(&mut self, index: usize) -> Task<Message> {
        let Some(entry) = self.side.as_ref().and_then(|s| s.entries.get(index)) else {
            return Task::none();
        };
        let path = entry.path.clone();
        match entry.kind {
            Kind::Folder => self.side_open(path),
            _ => self.open_blind(path),
        }
    }

    /// The keys while the left pane has the keyboard. `None`: the listing's own handling.
    pub(super) fn side_key(&mut self, key: &Key, modifiers: Modifiers) -> Option<Task<Message>> {
        let side = self.side.as_mut().filter(|s| s.active)?;
        let last = side.entries.len().checked_sub(1);
        let task = match key.as_ref() {
            Key::Named(Named::ArrowDown) => {
                side.chosen = last.map(|last| side.chosen.map_or(0, |c| (c + 1).min(last)));
                Task::none()
            }
            Key::Named(Named::ArrowUp) if modifiers.alt() => self.side_up(),
            Key::Named(Named::ArrowUp) => {
                side.chosen = last.map(|last| side.chosen.map_or(last, |c| c.saturating_sub(1)));
                Task::none()
            }
            Key::Named(Named::Home) => {
                side.chosen = last.map(|_| 0);
                Task::none()
            }
            Key::Named(Named::End) => {
                side.chosen = last;
                Task::none()
            }
            Key::Named(Named::Enter) => match side.chosen {
                Some(index) => self.side_enter(index),
                None => Task::none(),
            },
            Key::Named(Named::Backspace) => self.side_up(),
            Key::Named(Named::ArrowLeft) => self.side_up(),
            Key::Named(Named::ArrowRight) => match side.chosen {
                Some(index)
                    if side
                        .entries
                        .get(index)
                        .is_some_and(|e| e.kind == Kind::Folder) =>
                {
                    self.side_enter(index)
                }
                _ => Task::none(),
            },
            Key::Named(Named::Escape) => {
                side.chosen = None;
                Task::none()
            }
            Key::Named(Named::F5) => self.side_read(),
            Key::Named(Named::Tab) if !modifiers.command() => {
                side.active = false;
                Task::none()
            }
            Key::Named(Named::F6) => self.copy_across(),
            // The other keys (Ctrl+…, the menus) are the window's.
            _ if modifiers.command() => return None,
            _ => Task::none(),
        };
        Some(Task::batch([task, self.side_follow()]))
    }

    /// The local pane scrolls to keep its chosen row in view.
    fn side_follow(&self) -> Task<Message> {
        let Some((chosen, (offset, height))) = self
            .side
            .as_ref()
            .and_then(|s| s.chosen.map(|c| (c, s.scroll)))
        else {
            return Task::none();
        };
        let row = sherlock_ui::metrics::LIST_ROW_HEIGHT;
        let top = sherlock_ui::metrics::LIST_TOP_GAP + chosen as f32 * row;
        let y = if top < offset {
            top
        } else if height > 0.0 && top + row > offset + height {
            top + row - height
        } else {
            return Task::none();
        };
        operation::scroll_to(SIDE_ROWS, scrollable::AbsoluteOffset { x: 0.0, y })
    }

    /// The left pane shows its folder's parent, the folder it left chosen.
    fn side_up(&mut self) -> Task<Message> {
        let Some(side) = &self.side else {
            return Task::none();
        };
        let Some(parent) = side.dir.parent().map(Path::to_path_buf) else {
            return Task::none();
        };
        let from = side.dir.clone();
        let task = self.side_open(parent);
        if let Some(side) = &mut self.side {
            side.pending = Some(from);
        }
        task
    }

    /// F6, or « Copier dans l'autre volet »: the items chosen in the active pane are copied
    /// into the other's folder, asking first about the names taken there (`bring`).
    pub(super) fn copy_across(&mut self) -> Task<Message> {
        let Some(side) = &self.side else {
            return Task::none();
        };
        let (paths, dest) = if side.active {
            let Location::Folder(dest) = &self.location else {
                return Task::none();
            };
            let chosen = side.chosen.and_then(|i| side.entries.get(i));
            (chosen.map(|e| vec![e.path.clone()]), dest.clone())
        } else {
            (Some(self.selected_paths()), side.dir.clone())
        };
        match paths.filter(|p| !p.is_empty()) {
            Some(paths) => self.bring(dest, Action::Copy, paths, false),
            None => Task::none(),
        }
    }
}
