//! Drag and drop and the clipboard of files, on the side of the application (lot E-03): a press
//! on an item that becomes a drag out of the window (lot E-21: anywhere on its row or tile, never
//! a lasso, which starts on the background only), files dropped on the window (moved,
//! or copied with Ctrl) into the folder under the pointer or the one shown, the folder that
//! lights up and opens when the pointer rests on it, and Ctrl + C, X and V with the other
//! applications. The Wayland side is in `crate::dnd`.

use std::path::PathBuf;
use std::time::Instant;

use iced::{Point, Task};
use sherlock_ui::{color, drag};

use super::{App, Clip, Location, Message};
use crate::dnd::{self, Action, Command, Event, Link};
use crate::listing::Kind;
use crate::selection::Click;
use crate::transfer::Mode;

/// The application's share of drag and drop.
#[derive(Default)]
pub(crate) struct Dnd {
    link: Option<Link>,
    /// A press on an item, where it was, and the click that waits for the release (pressed on
    /// a selected item, whose selection a drag carries whole).
    press: Option<(Point, Option<(usize, Click)>)>,
    /// A drag started here, with what it carries.
    out: Option<Vec<PathBuf>>,
    /// A press on a row of the local pane, where it was, and its item (lot E-39); the drag it
    /// becomes copies into the other pane.
    side_press: Option<(Point, PathBuf)>,
    from_side: bool,
    /// Files dragged over the window.
    pub(crate) over: Option<Over>,
    /// The sidebar's places and where they are, asked when a drag starts or comes in (lot
    /// E-19): a drop on one goes into it, or to the trash.
    pub(crate) places: Vec<(Place, iced::Rectangle)>,
    /// The session's clipboard holds files, of Evidence or of another application: « Coller »
    /// is offered (lot E-25).
    pub(crate) session_files: bool,
}

/// A place outside the listing that takes a drop: a folder of the sidebar (a favourite, a
/// device mounted) or of the path bar, the trash, a tab (lot E-27).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Folder(PathBuf),
    Trash,
    Tab(usize),
}

/// The id of a place's row in the sidebar: a favourite by its index, the trash.
pub fn place_id(favorite: Option<usize>) -> iced::advanced::widget::Id {
    match favorite {
        Some(i) => iced::advanced::widget::Id::from(format!("place-{i}")),
        None => iced::advanced::widget::Id::new("place-trash"),
    }
}

/// The id of a segment of the path bar, by its index in `App::breadcrumb` (lot E-27).
pub fn crumb_id(index: usize) -> iced::advanced::widget::Id {
    iced::advanced::widget::Id::from(format!("crumb-{index}"))
}

/// The id of a tab, by its index (lot E-27).
pub fn tab_id(index: usize) -> iced::advanced::widget::Id {
    iced::advanced::widget::Id::from(format!("tab-{index}"))
}

/// The id of a device of the sidebar, by its index among the volumes (lot E-27).
pub fn device_id(index: usize) -> iced::advanced::widget::Id {
    iced::advanced::widget::Id::from(format!("device-{index}"))
}

/// Finds the places' rows in the window.
struct FindPlaces {
    /// Each id, with the place it is.
    ids: Vec<(iced::advanced::widget::Id, Place)>,
    found: Vec<(Place, iced::Rectangle)>,
}

impl iced::advanced::widget::Operation<Vec<(Place, iced::Rectangle)>> for FindPlaces {
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(
            &mut dyn iced::advanced::widget::Operation<Vec<(Place, iced::Rectangle)>>,
        ),
    ) {
        operate(self);
    }

    fn container(&mut self, id: Option<&iced::advanced::widget::Id>, bounds: iced::Rectangle) {
        let Some(id) = id else {
            return;
        };
        if let Some((_, place)) = self.ids.iter().find(|(known, _)| known == id) {
            self.found.push((place.clone(), bounds));
        }
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<Vec<(Place, iced::Rectangle)>> {
        iced::advanced::widget::operation::Outcome::Some(self.found.clone())
    }
}

/// Files dragged over the window.
pub(crate) struct Over {
    /// The folder under the pointer, if a drop there is allowed, and since when. By its path,
    /// not its index: the folder shown may be read again while the files hover, and an index
    /// would then name another item (lot E-25).
    pub(crate) target: Option<PathBuf>,
    /// The sidebar's place under the pointer.
    pub(crate) place: Option<Place>,
    pub(crate) since: Instant,
    /// A drop lands somewhere: in that folder, or in the folder shown.
    pub(crate) allowed: bool,
    /// Where the pointer is, for the scroll at the listing's edges (lot E-27).
    pub(crate) at: Point,
    /// Since when the place is under the pointer, and whether it already sprang open.
    pub(crate) place_since: Instant,
    pub(crate) sprung: bool,
    /// The blink before a spring held at full light: captures, after `App::settle`, do not
    /// depend on how long the machine took to draw them.
    pub(crate) steady: bool,
}

impl Dnd {
    /// `false`: no thread to send to (not on Wayland).
    fn send(&self, command: Command) -> bool {
        match &self.link {
            Some(link) => {
                link.send(command);
                true
            }
            None => false,
        }
    }
}

impl App {
    /// Asks where the places that take a drop are: the sidebar's favourites, mounted devices and
    /// trash, the path bar's segments, the tabs.
    pub(super) fn find_places(&self) -> Task<Message> {
        let mut ids: Vec<_> = self
            .config
            .favorites
            .iter()
            .enumerate()
            .map(|(i, p)| (place_id(Some(i)), Place::Folder(p.path.clone())))
            .collect();
        ids.push((place_id(None), Place::Trash));
        for (i, (_, location)) in self.breadcrumb().into_iter().enumerate() {
            let place = match location {
                Location::Folder(dir) => Place::Folder(dir),
                Location::Trash => Place::Trash,
            };
            ids.push((crumb_id(i), place));
        }
        for (i, volume) in self.volumes.iter().enumerate() {
            if let Some(point) = &volume.mount_point {
                ids.push((device_id(i), Place::Folder(point.clone())));
            }
        }
        if self.tabs.list.len() > 1 {
            ids.extend((0..self.tabs.list.len()).map(|i| (tab_id(i), Place::Tab(i))));
        }
        // The local pane of the two panes takes a drop into its folder (lot E-39).
        if let Some(side) = self.side.as_ref().filter(|_| self.dual()) {
            ids.push((super::side_id(), Place::Folder(side.dir.clone())));
        }
        iced::advanced::widget::operate(FindPlaces {
            ids,
            found: Vec::new(),
        })
        .map(Message::PlaceBounds)
    }

    /// The folder a place stands for: a tab's is the folder it shows.
    fn place_dir(&self, place: &Place) -> Option<PathBuf> {
        match place {
            Place::Folder(dir) => Some(dir.clone()),
            Place::Trash => None,
            Place::Tab(i) => match self.tab_list().get(*i)? {
                Location::Folder(dir) => Some(dir.clone()),
                Location::Trash => None,
            },
        }
    }

    /// Whether a drop on `place` lands: not in the folder the files come from, not a folder
    /// into itself; the trash takes anything but the trash's own items.
    fn place_takes(&self, place: &Place) -> bool {
        match self.place_dir(place) {
            // The trash, or a tab showing it.
            None => true,
            // Photos iCloud is read only (lot IC-09).
            Some(dir) if crate::icloud::is_photos(&dir) => false,
            Some(dir) => self.dnd.out.as_ref().is_none_or(|out| {
                !out.iter()
                    .all(|p| p.parent() == Some(dir.as_path()) || dir.starts_with(p))
            }),
        }
    }

    /// How lit a place is under a drop, between 0 and 1, blinking before it springs open.
    pub(crate) fn place_light(&self, place: &Place) -> Option<f32> {
        let over = self.dnd.over.as_ref()?;
        if over.place.as_ref() != Some(place) || !over.allowed {
            return None;
        }
        if over.sprung || *place == Place::Trash {
            return Some(1.0);
        }
        Some(match over.steady {
            true => 1.0,
            false => spring_light(over.place_since),
        })
    }

    /// The sidebar's place under `at`.
    fn place_at(&self, at: Point) -> Option<Place> {
        self.dnd
            .places
            .iter()
            .find(|(_, bounds)| bounds.contains(at))
            .map(|(place, _)| place.clone())
    }

    /// The drag and drop thread started with the connection, taken as the application is built:
    /// a press on a row right after the window shows, before its `Opened` comes back, already
    /// may become a drag (lot Q-87).
    pub(super) fn dnd_early(&mut self) -> Task<Message> {
        let Some((link, events)) = dnd::early() else {
            return Task::none();
        };
        self.dnd.link = Some(link);
        Task::run(events, Message::Dnd)
    }

    /// The window's Wayland handles: the thread gets the window's surface, or starts on them.
    pub(super) fn dnd_ready(&mut self, handles: Option<dnd::Handles>) -> Task<Message> {
        if self.dnd.link.is_some() {
            if let Some(handles) = handles {
                self.dnd.send(Command::Surface(handles));
            }
            return Task::none();
        }
        let Some((link, events)) = handles.and_then(dnd::start) else {
            tracing::info!("no drag and drop with the other applications (not on Wayland)");
            return Task::none();
        };
        self.dnd.link = Some(link);
        Task::run(events, Message::Dnd)
    }

    /// A press on the item `index`, anywhere on its row or tile: moved past `drag::THRESHOLD`,
    /// it takes the item, with the selection if it is part of it (lot E-21). `true`: its click
    /// waits for the release, as in the Finder: pressed on an item of a multiple selection, or
    /// with Ctrl on a selected item, a drag carries the selection whole, and a click without a
    /// move selects the item alone, or takes it out.
    pub(super) fn dnd_press(&mut self, index: usize, how: Click) -> bool {
        let wait = self.selection.contains(index)
            && match how {
                Click::Only => self.selection.len() > 1,
                Click::Toggle => true,
                Click::Range | Click::AddRange => false,
            };
        self.dnd.press = Some((self.pointer, wait.then_some((index, how))));
        wait
    }

    /// A press on the row `index` of the local pane: moved far enough, it drags its item.
    pub(super) fn dnd_press_side(&mut self, index: usize) {
        let path = self
            .side
            .as_ref()
            .and_then(|s| s.entries.get(index))
            .map(|e| e.path.clone());
        self.dnd.side_press = path.map(|p| (self.pointer, p));
    }

    /// The press is forgotten: the item opened (a double click).
    pub(super) fn dnd_forget(&mut self) {
        self.dnd.press = None;
        self.dnd.side_press = None;
    }

    /// The left button went up: a press kept for a drag was a click after all.
    pub(super) fn dnd_release(&mut self) {
        self.dnd.side_press = None;
        if let Some((_, Some((index, how)))) = self.dnd.press.take() {
            self.selection.click(index, how);
        }
    }

    /// The pointer moved: a press on an item far enough becomes a drag of what is selected.
    pub(super) fn dnd_moved(&mut self) {
        if let Some((at, path)) = self.dnd.side_press.clone() {
            let (dx, dy) = (self.pointer.x - at.x, self.pointer.y - at.y);
            if dx.hypot(dy) > drag::THRESHOLD {
                self.dnd.side_press = None;
                self.drag_side(path);
            }
            return;
        }
        let Some((at, _)) = self.dnd.press else {
            return;
        };
        let (dx, dy) = (self.pointer.x - at.x, self.pointer.y - at.y);
        if dx.hypot(dy) <= drag::THRESHOLD {
            return;
        }
        self.dnd.press = None;
        self.lasso = None;
        if !matches!(self.location, Location::Folder(_)) {
            tracing::info!("drag not started: the trash's items are not dragged out");
            return;
        }
        let selected: Vec<_> = self
            .selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .collect();
        if selected.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = selected.iter().map(|e| e.path.clone()).collect();
        let items = self.drag_items(&selected);
        self.drag_out(paths, items, false);
    }

    /// A row of the local pane dragged: its item, copied where it lands (lot E-39).
    fn drag_side(&mut self, path: PathBuf) {
        let Some(entry) = self
            .side
            .as_ref()
            .and_then(|s| s.entries.iter().find(|e| e.path == path))
        else {
            return;
        };
        let items = self.drag_items(&[entry]);
        self.drag_out(vec![path], items, true);
    }

    /// The pictures under the pointer of a drag: the first items, stacked.
    fn drag_items(&self, selected: &[&crate::listing::Entry]) -> Vec<crate::drag_image::Item> {
        selected
            .iter()
            .take(drag::STACK)
            .map(|e| crate::drag_image::Item {
                glyph: self.type_glyph(e),
                type_icon: match e.kind {
                    Kind::Folder => self
                        .folder_icon(crate::places::face(&self.config.faces, &e.path))
                        .map(|(path, _)| path.clone()),
                    _ => self.type_icons.found(e).map(|(path, _)| path.clone()),
                },
                folder: (e.kind == Kind::Folder)
                    .then(|| crate::places::face(&self.config.faces, &e.path)),
                tint: match e.kind {
                    Kind::Folder => color::palette().blue_light,
                    _ => color::palette().text_secondary,
                },
                photo: e.is_image().then(|| e.path.clone()),
            })
            .collect()
    }

    /// The drag goes to the drag and drop thread; `from_side`: it starts in the local pane.
    fn drag_out(
        &mut self,
        paths: Vec<PathBuf>,
        items: Vec<crate::drag_image::Item>,
        from_side: bool,
    ) {
        tracing::info!(files = paths.len(), from_side, "drag out");
        if self.dnd.send(Command::Drag(paths.clone(), items)) {
            self.dnd.out = Some(paths);
            self.dnd.from_side = from_side;
        } else {
            tracing::warn!(
                "drag not started: no drag and drop thread (not on Wayland, or it did not start)"
            );
        }
    }

    /// Ctrl held or released during a drop over the window: copy or move.
    pub(super) fn dnd_modifiers(&mut self) {
        if self.dnd.over.is_some() {
            self.dnd.send(Command::Prefer(self.drop_action()));
        }
    }

    /// The action asked by the keys held over Evidence's own drag: Alt or Ctrl+Shift link (lot
    /// E-26), Ctrl copies, else a move, which becomes a copy across disks unless Shift forces it
    /// (`bring`). During another window's drag, the compositor reads the keys instead.
    fn drop_action(&self) -> Action {
        let m = self.modifiers;
        // Out of Photos iCloud, which is read only, a photo is copied (lot IC-09).
        let read_only = self
            .dnd
            .out
            .as_ref()
            .is_some_and(|out| out.iter().any(|p| crate::icloud::is_photos(p)));
        if m.alt() || m.control() && m.shift() {
            Action::Link
        } else if m.control() || read_only {
            Action::Copy
        } else {
            Action::Move
        }
    }

    /// The selection goes to the clipboard of the session too, for the other applications.
    pub(super) fn dnd_clip(&mut self, mode: Clip, paths: &[PathBuf]) {
        let mode = match mode {
            Clip::Copy => Mode::Copy,
            Clip::Cut => Mode::Cut,
        };
        self.dnd.send(Command::Clip(mode, paths.to_vec()));
    }

    /// Ctrl + V: the files of the session's clipboard, which may come from another application.
    /// `false`: no thread to ask, the clipboard of Evidence is pasted.
    pub(super) fn dnd_paste(&mut self) -> bool {
        matches!(self.location, Location::Folder(_)) && self.dnd.send(Command::Paste)
    }

    /// The folder row under `at` (window coordinates), if any.
    fn folder_at(&self, at: Point) -> Option<usize> {
        let (x, y) = self.in_list(at);
        let top = sherlock_ui::metrics::LIST_TOP_GAP;
        if x < 0.0 || y < top || at.y < self.list_origin().y {
            return None;
        }
        let index = self.item_at(x, y)?;
        let entry = self.entries.get(index)?;
        let dragged = self
            .dnd
            .out
            .as_ref()
            .is_some_and(|out| out.contains(&entry.path));
        (entry.kind == Kind::Folder && !dragged).then_some(index)
    }

    /// The folder under `at`, by its path.
    fn folder_path_at(&self, at: Point) -> Option<PathBuf> {
        self.folder_at(at)
            .and_then(|i| self.entries.get(i))
            .map(|e| e.path.clone())
    }

    /// Where a drop on the folder `target` (or on the folder shown) lands.
    fn drop_dir(&self, target: Option<&PathBuf>) -> Option<PathBuf> {
        let dir = match target {
            Some(dir) => Some(dir.clone()),
            None => match &self.location {
                Location::Folder(dir) => Some(dir.clone()),
                Location::Trash => None,
            },
        };
        // Nothing lands in Photos iCloud, which is read only (lot IC-09).
        dir.filter(|dir| !crate::icloud::is_photos(dir))
    }

    pub(super) fn dnd_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Over(x, y) => {
                let at = Point::new(x, y);
                let place = self.place_at(at);
                let target = self.folder_path_at(at).filter(|_| place.is_none());
                // The places are found again at each motion: a spring may have opened another
                // folder, whose path bar has other segments (lot E-27).
                let find = self.find_places();
                // Dropped back in the folder they come from, the files would not move; with
                // Ctrl, they are duplicated there, as in the other file managers (lot E-25).
                let here = self.drop_dir(None);
                let home = target.is_none()
                    && self.drop_action() != Action::Copy
                    && self
                        .dnd
                        .out
                        .as_ref()
                        .is_some_and(|out| out.iter().all(|p| p.parent() == here.as_deref()));
                let allowed = match &place {
                    Some(place) => self.place_takes(place),
                    None => !home && self.drop_dir(target.as_ref()).is_some(),
                };
                let before = self.dnd.over.take();
                let changed = before.as_ref().map(|o| (o.target.clone(), o.allowed));
                if changed.as_ref() != Some(&(target.clone(), allowed)) {
                    tracing::debug!(
                        x,
                        y,
                        ?target,
                        ?place,
                        allowed,
                        "files dragged over the window"
                    );
                    if changed.as_ref().map(|c| c.1) != Some(allowed) {
                        self.dnd.send(Command::Accept(allowed));
                    }
                    if changed.is_none() {
                        self.dnd.send(Command::Prefer(self.drop_action()));
                    }
                }
                let now = Instant::now();
                let since = match &before {
                    Some(o) if o.target == target => o.since,
                    _ => now,
                };
                let (place_since, sprung) = match &before {
                    Some(o) if o.place == place => (o.place_since, o.sprung),
                    _ => (now, false),
                };
                self.dnd.over = Some(Over {
                    target,
                    place,
                    since,
                    allowed,
                    at,
                    place_since,
                    sprung,
                    steady: before.as_ref().is_some_and(|o| o.steady),
                });
                return find;
            }
            Event::Left => self.dnd.over = None,
            Event::Dropped(x, y, action, paths) => {
                let over = self.dnd.over.take();
                // From where it lands: the drag's `leave` may come before the files are read.
                let place = self.place_at(Point::new(x, y));
                tracing::info!(
                    files = paths.len(),
                    ?action,
                    ?place,
                    "files dropped on the window"
                );
                // Shift held over Evidence's own drag forces a move, even across disks.
                let forced = self.modifiers.shift();
                // From one pane of the two to the other, files are copied, as in Transmit
                // (lot E-39); Shift still moves them.
                let side_place = self
                    .side
                    .as_ref()
                    .filter(|_| self.dual())
                    .map(|s| Place::Folder(s.dir.clone()));
                let across = self.dnd.out.is_some()
                    && !forced
                    && match &place {
                        Some(place) => !self.dnd.from_side && side_place.as_ref() == Some(place),
                        None => self.dnd.from_side,
                    };
                let action = match across {
                    true => Action::Copy,
                    false => action,
                };
                if let Some(place) = place {
                    if !self.place_takes(&place) {
                        return Task::none();
                    }
                    return match self.place_dir(&place) {
                        // The trash, or a tab showing it.
                        None => self.trash_paths(paths),
                        Some(dir) => self.bring(dir, action, paths, forced),
                    };
                }
                // The folder lit, if it is still listed; else the one under the drop.
                let target = over
                    .and_then(|o| o.target)
                    .filter(|t| self.entries.iter().any(|e| e.path == *t))
                    .or_else(|| self.folder_path_at(Point::new(x, y)));
                let Some(dest) = self.drop_dir(target.as_ref()) else {
                    return Task::none();
                };
                return self.bring(dest, action, paths, forced);
            }
            Event::DragEnded(taken) => {
                self.dnd.out = None;
                self.dnd.from_side = false;
                // Moved by another application: the listing shows it.
                if taken {
                    return self.load(&[]);
                }
            }
            Event::Pasted(Some((mode, paths))) => {
                let Some(dest) = self.drop_dir(None) else {
                    return Task::none();
                };
                let action = match mode {
                    Mode::Copy => Action::Copy,
                    Mode::Cut => {
                        // A cut item is pasted only once.
                        self.clipboard = None;
                        Action::Move
                    }
                };
                // Cut by the user: moved wherever they are.
                return self.bring(dest, action, paths, true);
            }
            Event::Pasted(None) => return self.paste(),
            Event::Clipboard(files) => self.dnd.session_files = files,
        }
        Task::none()
    }

    /// Copies or moves `paths` into `dest` as Ctrl+V does (lot E-25): the names already taken
    /// there are looked for first, off the interface thread, and the user chooses « Remplacer »,
    /// « Garder les deux » or « Ignorer »; then the transfer shows its progress, can be stopped,
    /// and is undone by Ctrl+Z. A move across disks is a copy, unless `forced` (Shift, or files
    /// cut by the user): the four other file managers do the same.
    pub(super) fn bring(
        &mut self,
        dest: PathBuf,
        action: Action,
        paths: Vec<PathBuf>,
        forced: bool,
    ) -> Task<Message> {
        let paths: Vec<PathBuf> = paths
            .into_iter()
            // Moved or linked where they are, nothing happens; a folder never goes into itself.
            .filter(|p| action == Action::Copy || p.parent() != Some(dest.as_path()))
            .filter(|p| action == Action::Link || !dest.starts_with(p))
            .collect();
        if paths.is_empty() {
            return Task::none();
        }
        if action == Action::Link {
            // Links taken nothing from where they point: undone, they go to the trash.
            return self.make_links(paths, dest);
        }
        Task::perform(
            async move {
                let moving = action == Action::Move
                    && (forced || !crate::transfer_job::crosses_disks(&paths, &dest));
                let names = crate::transfer_job::taken(&paths, &dest);
                (paths, dest, moving, names)
            },
            |(paths, dest, moving, names)| Message::Taken(paths, dest, moving, names),
        )
    }

    /// Links in `dest` to `paths`, off the interface thread, undone by Ctrl+Z (lot E-26).
    fn make_links(&mut self, paths: Vec<PathBuf>, dest: PathBuf) -> Task<Message> {
        let text = sherlock_ui::texts::evidence::linking(paths.len());
        self.spawn_step(text, move || {
            super::made(crate::ops::link_into(&paths, &dest)?)
        })
    }

    /// The folder under a drop has waited long enough: it opens (spring-loaded folders). So do a
    /// folder of the sidebar or of the path bar, and a tab shows itself (lot E-27), as in the
    /// Finder.
    pub(super) fn dnd_spring(&mut self) -> Task<Message> {
        let Some(over) = self.dnd.over.as_mut() else {
            return Task::none();
        };
        if let Some(place) = over.place.clone() {
            if over.sprung || !over.allowed || over.place_since.elapsed() < drag::SPRING_DELAY {
                return Task::none();
            }
            over.sprung = true;
            return match place {
                Place::Folder(dir) => self.update(Message::Go(Location::Folder(dir))),
                Place::Tab(i) if i != self.tabs.active => self.switch_tab(i),
                _ => Task::none(),
            };
        }
        if over.since.elapsed() < drag::SPRING_DELAY {
            return Task::none();
        }
        let Some(dir) = over.target.take() else {
            return Task::none();
        };
        over.since = Instant::now();
        self.update(Message::Go(Location::Folder(dir)))
    }

    /// A folder or a place lit under a drop: the frames tick for its spring.
    pub(super) fn dnd_waiting(&self) -> bool {
        self.dnd.over.as_ref().is_some_and(|o| {
            o.target.is_some()
                || o.place
                    .as_ref()
                    .is_some_and(|p| *p != Place::Trash && !o.sprung)
        })
    }

    /// How lit the drop target is, between 0 and 1: steady, then blinking before it opens.
    pub(crate) fn drop_light(&self) -> Option<(Option<usize>, f32)> {
        let over = self
            .dnd
            .over
            .as_ref()
            .filter(|o| o.allowed && o.place.is_none())?;
        let Some(target) = over
            .target
            .as_ref()
            .and_then(|t| self.entries.iter().position(|e| e.path == *t))
        else {
            return Some((None, 1.0));
        };
        let light = match over.steady {
            true => 1.0,
            false => spring_light(over.since),
        };
        Some((Some(target), light))
    }

    /// Where files hover over the listing, for its scroll at the edges (lot E-27).
    pub(super) fn dnd_hover(&self) -> Option<Point> {
        self.dnd
            .over
            .as_ref()
            .filter(|o| o.place.is_none())
            .map(|o| o.at)
    }
}

/// How lit a target under a drop is, `since` it is under the pointer: steady, then blinking
/// before it springs open.
fn spring_light(since: Instant) -> f32 {
    let waited = since.elapsed().as_secs_f32();
    let delay = drag::SPRING_DELAY.as_secs_f32();
    let blinking = delay * 0.6;
    if waited < blinking {
        1.0
    } else {
        let t = ((waited - blinking) / (delay - blinking)).min(1.0) * drag::SPRING_BLINKS as f32;
        0.5 + 0.5 * (t * std::f32::consts::TAU).cos()
    }
}

#[cfg(test)]
impl App {
    /// A drag and drop thread of the test: the commands sent to it come out of the receiver.
    pub(crate) fn dnd_for_tests(&mut self) -> std::sync::mpsc::Receiver<Command> {
        let (link, received) = Link::for_tests();
        self.dnd.link = Some(link);
        received
    }
}
