//! Drag and drop (lot DK-03). The desktop's items go out through Wayland, as Evidence's do: to
//! Evidence, the dock (its applications, its trash), any application that takes files, one of the
//! desktop's folders, or back onto the desktop, where they land under the pointer. Files dragged
//! in from anywhere land where they are dropped, or into the folder under the pointer, which
//! opens in Evidence when they stay over it.

use std::path::PathBuf;

use evidence::dnd::{Action as DndAction, Command, Event};
use evidence::listing::Kind;
use iced::{Point, Task};
use sherlock_ui::drag;

use crate::actions;
use crate::app::{Desktop, Message, Out, Over, Press};
use crate::commands::{EVIDENCE, Launch, after, session_program};

impl Desktop {
    /// The press on an item became a drag: the selection goes out through Wayland, the item
    /// pressed first, shown by the first ones as Evidence shows its drags.
    pub(crate) fn drag_out(&mut self, press: Option<Press>) -> Task<Message> {
        let Some((press, on)) = press.and_then(|p| Some((p.clone(), p.on?))) else {
            return Task::none();
        };
        let Some(link) = self.dnd.clone() else {
            return Task::none();
        };
        // The places stay on the desktop: the home folder or a disk is never moved (lot DK-04).
        let file = |i: usize| self.entries.get(i).is_some_and(|e| self.place(e).is_none());
        let mut chosen: Vec<usize> = match self.selection.contains(on) {
            true => self
                .selection
                .iter()
                .filter(|&i| i != on && file(i))
                .collect(),
            false => Vec::new(),
        };
        chosen.insert(0, on);
        let paths: Vec<PathBuf> = chosen
            .iter()
            .filter_map(|&i| self.entries.get(i))
            .map(|e| e.path.clone())
            .collect();
        let items = chosen
            .iter()
            .take(drag::STACK)
            .filter_map(|&i| self.entries.get(i))
            .map(|e| self.pictures.drag_item(e, self.face(e)))
            .collect();
        tracing::info!(files = paths.len(), "drag out of the desktop");
        link.send(Command::Drag(paths.clone(), items));
        self.hovered = None;
        self.out = Some(Out {
            lead: paths[0].clone(),
            paths,
            at: press.at,
            ended: false,
        });
        Task::none()
    }

    /// The action asked by the keys held: Alt or Ctrl+Shift link, Ctrl copies, else a move,
    /// which becomes a copy from another disk unless Shift forces it (`actions::bring`).
    pub fn drop_action(&self) -> DndAction {
        let m = self.modifiers;
        if m.alt() || m.control() && m.shift() {
            DndAction::Link
        } else if m.control() {
            DndAction::Copy
        } else {
            DndAction::Move
        }
    }

    /// Ctrl, Alt or Shift held or released while files are dragged over the desktop.
    pub(crate) fn prefer(&self) {
        if self.over.is_some()
            && let Some(link) = &self.dnd
        {
            link.send(Command::Prefer(self.drop_action()));
        }
    }

    /// Whether `path` is the trash shown on the desktop.
    pub fn is_trash(&self, path: &std::path::Path) -> bool {
        self.places
            .get(path)
            .is_some_and(crate::places::Place::is_trash)
    }

    /// The folder of the desktop under `at`, if it is not among the items dragged.
    pub fn folder_at(&self, at: Point) -> Option<PathBuf> {
        let entry = self.entries.get(self.item_at(at)?)?;
        let dragged = self
            .out
            .as_ref()
            .is_some_and(|out| out.paths.contains(&entry.path));
        (entry.kind == Kind::Folder && !dragged).then(|| entry.path.clone())
    }

    /// What the drag and drop thread says about drags.
    pub(crate) fn drag_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Over(x, y) => self.dragged_over(Point::new(x, y)),
            Event::Left => {
                self.over = None;
                Task::none()
            }
            Event::Dropped(x, y, action, paths) => self.dropped(Point::new(x, y), action, paths),
            Event::DragEnded(taken) => {
                // Kept for a drop on the desktop itself, whose files may be read after the end.
                if let Some(out) = &mut self.out {
                    out.ended = true;
                }
                tracing::debug!(taken, "drag out of the desktop over");
                match taken {
                    // Moved by another application: the folder shows it.
                    true => self.reread(),
                    false => Task::none(),
                }
            }
            Event::Pasted(_) | Event::Clipboard(_) => Task::none(),
        }
    }

    fn dragged_over(&mut self, at: Point) -> Task<Message> {
        let target = self.folder_at(at);
        let allowed = target.is_some() || self.sources.folder.is_some();
        let before = self.over.take();
        if let Some(link) = &self.dnd {
            if before.as_ref().map(|o| o.allowed) != Some(allowed) {
                link.send(Command::Accept(allowed));
            }
            if before.is_none() {
                link.send(Command::Prefer(self.drop_action()));
            }
        }
        let mut spring = Task::none();
        let hover = match before.filter(|o| o.target == target) {
            Some(o) => o.hover,
            None => {
                self.hovers += 1;
                let hover = self.hovers;
                if target.is_some() {
                    spring = after(drag::SPRING_DELAY, move || Message::Spring(hover));
                }
                hover
            }
        };
        self.over = Some(Over {
            at,
            target,
            allowed,
            hover,
        });
        spring
    }

    /// The files have stayed over the same folder: it opens in Evidence, under the pointer,
    /// where the drag goes on, as the Finder's spring-loaded folders. Not the trash, which
    /// takes them as they are.
    pub fn spring(&mut self, hover: u64) -> Task<Message> {
        let Some(folder) = self
            .over
            .as_ref()
            .filter(|o| o.hover == hover)
            .and_then(|o| o.target.clone())
            .filter(|t| !self.is_trash(t))
        else {
            return Task::none();
        };
        tracing::info!(?folder, "a folder of the desktop springs open");
        self.launch(Launch::new(
            EVIDENCE,
            session_program(EVIDENCE),
            vec![folder.into_os_string()],
        ))
    }

    fn dropped(&mut self, at: Point, action: DndAction, paths: Vec<PathBuf>) -> Task<Message> {
        let over = self.over.take();
        let out = self.out.take();
        let Some(desktop) = self.sources.folder.clone() else {
            return Task::none();
        };
        // Shift held forces a move, even from another disk.
        let forced = self.modifiers.shift();
        // The folder lit, if it is still there; else the one under the drop.
        let target = over
            .and_then(|o| o.target)
            .filter(|t| self.entries.iter().any(|e| e.path == *t))
            .or_else(|| self.folder_at(at));
        tracing::info!(
            files = paths.len(),
            ?action,
            ?target,
            "files dropped on the desktop"
        );
        // Dropped on the trash: they go to the trash, with « Annuler » (lot DK-04).
        if let Some(folder) = target.as_ref().filter(|t| self.is_trash(t)) {
            tracing::info!(?folder, "files dropped on the desktop's trash");
            let trash = self.sources.trash.clone();
            return Task::perform(
                async move { actions::trash(trash.as_ref(), &paths) },
                Message::Done,
            );
        }
        if let Some(folder) = target {
            let name = evidence::pathbar::visible(
                &folder
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
            .into_owned();
            return Task::perform(
                async move { actions::bring(action.into(), &paths, &folder, forced, Some(&name)) },
                Message::Done,
            );
        }
        // Its own items moved back onto the desktop: they land under the pointer.
        let same = |out: &Out| {
            let (mut a, mut b) = (out.paths.clone(), paths.clone());
            a.sort_unstable();
            b.sort_unstable();
            a == b
        };
        if let Some(out) = out.filter(|o| same(o) && action == DndAction::Move) {
            let index = |path: &PathBuf| self.entries.iter().position(|e| e.path == *path);
            let moving: Vec<usize> = out.paths.iter().filter_map(index).collect();
            return match index(&out.lead) {
                Some(lead) => self.land(lead, &moving, at - out.at),
                None => Task::none(),
            };
        }
        // From elsewhere, copied or linked: into the desktop's folder, from the cell under the
        // drop.
        self.place_at = self.grid.slot_at(at).or_else(|| {
            let area = self.grid.area;
            self.grid.slot_at(Point::new(
                at.x.clamp(area.x, area.x + area.width - 1.0),
                at.y.clamp(area.y, area.y + area.height - 1.0),
            ))
        });
        Task::perform(
            async move { actions::bring(action.into(), &paths, &desktop, forced, None) },
            Message::Done,
        )
    }
}
