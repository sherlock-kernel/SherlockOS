//! The desktop's state, messages and update (lot DK-01). The view is in `view.rs`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use evidence::listing::Entry;
use evidence::selection::{Click, Selection};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::image::Handle;
use iced::window::Id;
use iced::{Point, Rectangle, Size, Subscription, Task, Vector, mouse, window};
use iced_exwlshell::to_layer_message;
use sherlock_ui::click::DoubleClick;
use sherlock_ui::color::{Theme, ThemeFade};
use sherlock_ui::desktop as tokens;
use sherlock_ui::folder::Folder;
use sherlock_ui::motion::{self, Appear};

use crate::grid::{self, Arrow, Grid, Slot};
use crate::items::{self, Arrange};
use crate::label;
use crate::pictures::{self, Found, Pictures};
use crate::positions::{self, Positions};

/// How long typed letters add up to one name to go to, as Evidence's type-ahead.
pub const TYPE_AHEAD: Duration = Duration::from_secs(1);

/// Where the desktop reads and keeps its things.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    /// The desktop folder; none when the home folder is unknown.
    pub folder: Option<PathBuf>,
    /// The file of the icons' places; none keeps them in memory (tests).
    pub positions: Option<PathBuf>,
    /// The freedesktop cache of thumbnails; none makes them in memory only (tests).
    pub thumbnails: Option<PathBuf>,
    pub home: Option<PathBuf>,
    /// The faces of the user's folders (Documents, Downloads…), as Evidence draws them.
    pub faces: Vec<(PathBuf, Folder)>,
}

impl Sources {
    /// The session's.
    pub fn session() -> Self {
        let home = std::env::home_dir();
        let user_dirs = home.as_deref().and_then(evidence::places::read_user_dirs);
        Self {
            folder: home
                .as_deref()
                .map(|home| items::folder(home, user_dirs.as_deref())),
            positions: positions::file(|key| std::env::var_os(key)),
            thumbnails: home.as_deref().map(pictures::cache),
            faces: home
                .as_deref()
                .map(|home| evidence::places::faces(home, user_dirs.as_deref()))
                .unwrap_or_default(),
            home,
        }
    }
}

/// A press of the left button, until it is released.
#[derive(Debug, Clone, PartialEq)]
pub struct Press {
    pub at: Point,
    /// The item pressed, by its index; none on the desktop itself.
    pub on: Option<usize>,
    /// The pointer went past the threshold: the items move, or a lasso is drawn.
    pub dragging: bool,
    /// A press on a selected item without a modifier selects it alone at the release, unless
    /// it became a drag: a group is dragged whole.
    pub alone_at_release: bool,
    /// The selection when a lasso started, kept with Ctrl or Shift.
    pub base: Selection,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    /// The layer surface exists.
    Surface(Id),
    /// Its size, from the compositor.
    Resized(Size),
    /// The desktop folder read, with the number of the read.
    Read(u64, Result<Arc<Vec<Entry>>, String>),
    /// Something changed in the desktop folder.
    Changed,
    Finder(Arc<pictures::Finder>),
    Pictures(Found),
    Thumbnail(pictures::Key, Option<Handle>),
    Pointer(Pointer),
    Key(KeyPress),
    Modifiers(keyboard::Modifiers),
    Frame(Instant),
    Theme(Theme),
    /// The places' file written.
    Saved,
}

/// A pointer event on the desktop's surface, in its coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointer {
    Moved(Point),
    Left,
    Pressed(mouse::Button),
    Released(mouse::Button),
}

/// A key the desktop answers.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyPress {
    Arrow(Arrow),
    Home,
    End,
    All,
    Escape,
    Letter(String),
}

/// The desktop.
pub struct Desktop {
    pub sources: Sources,
    pub surface: Option<Id>,
    pub size: Size,
    pub grid: Grid,
    /// The icons' side and their labels' text size.
    pub icon: f32,
    pub label: f32,
    /// The items, in the order their cells fill.
    pub entries: Vec<Entry>,
    /// The cell of each item.
    pub slots: Vec<Slot>,
    pub positions: Positions,
    pub selection: Selection,
    /// The keyboard moved the selection last: the item it is on shows its ring.
    pub keyboard: bool,
    pub hovered: Option<usize>,
    pub pointer: Point,
    pub press: Option<Press>,
    pub modifiers: keyboard::Modifiers,
    pub pictures: Pictures,
    /// When each item that arrived while the desktop was shown came: it fades in.
    pub arrived: HashMap<PathBuf, Duration>,
    /// Items gone, drawn while they fade out: what they were, their cell, when they left.
    pub leaving: Vec<(Entry, Slot, Duration)>,
    pub labels: RefCell<label::Cache>,
    pub theme: ThemeFade,
    double: DoubleClick<usize>,
    typed: (String, Duration),
    read: u64,
    /// The first read is in: what comes afterwards arrives.
    shown: bool,
    start: Instant,
    /// The clock of the tests, which do not wait.
    pub clock: Option<Duration>,
}

impl Desktop {
    pub fn new(sources: Sources) -> Self {
        let positions = sources
            .positions
            .as_deref()
            .map(positions::read)
            .unwrap_or_default();
        let size = Size::new(1280.0, 800.0);
        let (icon, label) = (tokens::ICON_DEFAULT, tokens::LABEL_DEFAULT);
        Self {
            sources,
            surface: None,
            size,
            grid: Grid::new(size, icon, label),
            icon,
            label,
            entries: Vec::new(),
            slots: Vec::new(),
            positions,
            selection: Selection::default(),
            keyboard: false,
            hovered: None,
            pointer: Point::ORIGIN,
            press: None,
            modifiers: keyboard::Modifiers::default(),
            pictures: Pictures::default(),
            arrived: HashMap::new(),
            leaving: Vec::new(),
            labels: RefCell::new(label::Cache::default()),
            theme: ThemeFade::default(),
            double: DoubleClick::default(),
            typed: (String::new(), Duration::ZERO),
            read: 0,
            shown: false,
            start: Instant::now(),
            clock: None,
        }
    }

    /// The first tasks: the folder read, the types and the theme's pictures.
    pub fn boot(&mut self) -> Task<Message> {
        let finder = match self.sources.home.clone() {
            Some(home) => Task::perform(
                async move { Arc::new(pictures::Finder::load(&home)) },
                Message::Finder,
            ),
            None => Task::none(),
        };
        Task::batch([self.read_folder(), finder])
    }

    /// The time since the desktop started.
    pub fn now(&self) -> Duration {
        self.clock.unwrap_or_else(|| self.start.elapsed())
    }

    fn read_folder(&mut self) -> Task<Message> {
        let Some(dir) = self.sources.folder.clone() else {
            return Task::none();
        };
        self.read += 1;
        let read = self.read;
        Task::perform(
            async move {
                items::read(&dir)
                    .map(Arc::new)
                    .map_err(|err| err.to_string())
            },
            move |result| Message::Read(read, result),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Surface(id) => {
                self.surface = Some(id);
                return window::size(id).map(Message::Resized);
            }
            Message::Resized(size) if size.width > 1.0 && size.height > 1.0 => {
                self.size = size;
                return self.relayout();
            }
            Message::Resized(_) => {}
            Message::Read(read, _) if read != self.read => {}
            Message::Read(_, Err(error)) => {
                tracing::warn!(%error, folder = ?self.sources.folder, "desktop folder unreadable");
            }
            Message::Read(_, Ok(entries)) => {
                self.take(entries.as_ref().clone());
                return self.relayout();
            }
            Message::Changed => return self.read_folder(),
            Message::Finder(finder) => {
                self.pictures.finder = Some(finder.clone());
                let folders =
                    Task::perform(async move { pictures::folders(&finder) }, Message::Pictures);
                return Task::batch([folders, self.picture_tasks()]);
            }
            Message::Pictures(found) => {
                self.pictures.found(found);
                return self.picture_tasks();
            }
            Message::Thumbnail(key, handle) => {
                self.pictures.made(key, handle);
                return self.picture_tasks();
            }
            Message::Pointer(pointer) => return self.pointer(pointer),
            Message::Key(key) => return self.key(key),
            Message::Modifiers(modifiers) => self.modifiers = modifiers,
            Message::Frame(now) => {
                self.theme.tick(now);
                let at = self.now();
                self.arrived
                    .retain(|_, born| !Appear::ROW.entered(at.saturating_sub(*born)));
                self.leaving
                    .retain(|(_, _, left)| !Appear::ROW.left(at.saturating_sub(*left)));
            }
            Message::Theme(theme) => self.theme.set(theme, Instant::now()),
            Message::Saved => {}
            _ => {}
        }
        Task::none()
    }

    /// Takes the items read: those new since the last read arrive, those gone leave.
    fn take(&mut self, entries: Vec<Entry>) {
        let now = self.now();
        let selected: HashSet<PathBuf> = self.selected_paths().into_iter().collect();
        let cursor = self
            .selection
            .cursor()
            .and_then(|i| self.entries.get(i))
            .map(|e| e.path.clone());
        if self.shown && !motion::still() {
            let before: HashSet<&PathBuf> = self.entries.iter().map(|e| &e.path).collect();
            let after: HashSet<&PathBuf> = entries.iter().map(|e| &e.path).collect();
            for (i, entry) in self.entries.iter().enumerate() {
                if !after.contains(&entry.path) {
                    let slot = self.slots.get(i).copied().unwrap_or(Slot::new(0, 0));
                    self.leaving.push((entry.clone(), slot, now));
                }
            }
            let mut arriving = 0;
            for entry in &entries {
                if !before.contains(&entry.path) {
                    self.arrived
                        .insert(entry.path.clone(), now + motion::stagger(arriving));
                    arriving += 1;
                }
            }
            self.leaving.retain(|(e, _, _)| !after.contains(&e.path));
        }
        self.shown = true;
        self.entries = entries;
        // The selection follows the items by their paths.
        self.reselect(&selected, cursor.as_ref());
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        self.selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .map(|e| e.path.clone())
            .collect()
    }

    fn reselect(&mut self, selected: &HashSet<PathBuf>, cursor: Option<&PathBuf>) {
        let indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| selected.contains(&e.path))
            .map(|(i, _)| i)
            .collect();
        let mut selection = Selection::default();
        if let Some(i) = cursor.and_then(|c| self.entries.iter().position(|e| &e.path == c)) {
            selection.point(i);
        }
        let cursor = selection.cursor();
        selection.set(indices);
        if let Some(i) = cursor {
            selection.point(i);
        }
        self.selection = selection;
        self.hovered = None;
    }

    /// Lays the items on the grid: in the order chosen with « Ranger par », else each at the
    /// place it keeps; the items in the order their cells fill, the places written back when
    /// they changed.
    pub fn relayout(&mut self) -> Task<Message> {
        self.grid = Grid::new(self.size, self.icon, self.label);
        let shape = positions::shape(&self.grid);
        let selected: HashSet<PathBuf> = self.selected_paths().into_iter().collect();
        let cursor = self
            .selection
            .cursor()
            .and_then(|i| self.entries.get(i))
            .map(|e| e.path.clone());
        let slots = match self.positions.arranged {
            Some(arrange) => {
                arrange.sort(&mut self.entries);
                grid::sequence(&self.grid, self.entries.len())
            }
            None => {
                let kept: Vec<Option<Slot>> = self
                    .entries
                    .iter()
                    .map(|e| {
                        e.path
                            .file_name()
                            .and_then(|name| self.positions.kept(&shape, name))
                    })
                    .collect();
                grid::place(&self.grid, &kept)
            }
        };
        // The items in the order their cells fill: Shift+click takes a range in that order.
        let mut both: Vec<(Entry, Slot)> = std::mem::take(&mut self.entries)
            .into_iter()
            .zip(slots)
            .collect();
        let grid = self.grid;
        both.sort_by_key(|(_, slot)| grid.order(*slot));
        (self.entries, self.slots) = both.into_iter().unzip();
        self.reselect(&selected, cursor.as_ref());
        Task::batch([self.keep_places(), self.picture_tasks()])
    }

    /// Writes the places when they changed.
    fn keep_places(&mut self) -> Task<Message> {
        let shape = positions::shape(&self.grid);
        let mut next = self.positions.clone();
        next.set(
            &shape,
            self.entries
                .iter()
                .zip(&self.slots)
                .filter_map(|(e, s)| Some((e.path.file_name()?, *s))),
        );
        let changed = self.entries.iter().zip(&self.slots).any(|(e, s)| {
            e.path
                .file_name()
                .is_some_and(|name| self.positions.kept(&shape, name) != Some(*s))
        });
        if !changed && next.arranged == self.positions.arranged {
            return Task::none();
        }
        self.positions = next;
        self.save()
    }

    /// The types of the items not typed yet, and the thumbnails of those shown.
    fn picture_tasks(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        if let Some(finder) = self.pictures.finder.clone() {
            let paths = self.pictures.untyped(&self.entries);
            if !paths.is_empty() {
                self.pictures.busy = true;
                let known = self.pictures.known();
                tasks.push(Task::perform(
                    async move { pictures::find(&finder, paths, &known) },
                    Message::Pictures,
                ));
            }
        }
        // One per cell: the items piled on the last cell of a full grid show one picture.
        let shown = self.shown_items();
        let cache = self.sources.thumbnails.clone();
        for key in self
            .pictures
            .to_make(shown.iter().map(|&i| &self.entries[i]))
        {
            let cache = cache.clone();
            tasks.push(Task::perform(
                async move {
                    let handle = evidence::thumbs::thumbnail(&key.0, key.1, cache.as_deref());
                    (key, handle)
                },
                |(key, handle)| Message::Thumbnail(key, handle),
            ));
        }
        Task::batch(tasks)
    }

    /// The items drawn: one per cell, the last of those piled on one.
    pub fn shown_items(&self) -> Vec<usize> {
        let mut last: HashMap<Slot, usize> = HashMap::new();
        for (i, slot) in self.slots.iter().enumerate() {
            last.insert(*slot, i);
        }
        let mut shown: Vec<usize> = last.into_values().collect();
        shown.sort_unstable();
        shown
    }

    /// The item under `point`: on its icon or its label.
    pub fn item_at(&self, point: Point) -> Option<usize> {
        let slot = self.grid.slot_at(point)?;
        if !self.grid.hits(slot, point) {
            return None;
        }
        self.slots.iter().rposition(|s| *s == slot)
    }

    /// Where an item is drawn, with the drag's offset when it is being moved.
    pub fn drag_offset(&self) -> Option<Vector> {
        let press = self.press.as_ref()?;
        (press.dragging && press.on.is_some()).then(|| self.pointer - press.at)
    }

    /// The lasso being drawn.
    pub fn lasso(&self) -> Option<Rectangle> {
        let press = self.press.as_ref()?;
        (press.dragging && press.on.is_none()).then(|| rect(press.at, self.pointer))
    }

    fn pointer(&mut self, pointer: Pointer) -> Task<Message> {
        match pointer {
            Pointer::Moved(at) => {
                self.pointer = at;
                self.hovered = self.item_at(at);
                let Some(press) = self.press.as_mut() else {
                    return Task::none();
                };
                let moved = at - press.at;
                if !press.dragging && moved.x.hypot(moved.y) > tokens::DRAG_THRESHOLD {
                    press.dragging = true;
                    press.alone_at_release = false;
                }
                if press.dragging && press.on.is_none() {
                    let lasso = rect(press.at, at);
                    let mut selection = press.base.clone();
                    let crossed: Vec<usize> = self
                        .slots
                        .iter()
                        .enumerate()
                        .filter(|(_, slot)| self.grid.meets(**slot, lasso))
                        .map(|(i, _)| i)
                        .collect();
                    let base: Vec<usize> = selection.iter().collect();
                    selection.set(base.into_iter().chain(crossed.iter().copied()));
                    if let Some(&last) = crossed.last() {
                        selection.point(last);
                    }
                    self.selection = selection;
                }
            }
            Pointer::Left => self.hovered = None,
            Pointer::Pressed(mouse::Button::Left) => {
                self.keyboard = false;
                let at = self.pointer;
                let on = self.item_at(at);
                let (ctrl, shift) = (self.modifiers.control(), self.modifiers.shift());
                let mut alone_at_release = false;
                match on {
                    Some(i) => {
                        if self.double.press(i, (at.x, at.y), self.now()) {
                            // Opening comes with the actions (lot DK-02).
                            tracing::debug!(item = i, "double click");
                        }
                        if !ctrl && !shift && self.selection.contains(i) {
                            alone_at_release = self.selection.len() > 1;
                            self.selection.point(i);
                        } else {
                            self.selection.click(i, Click::new(ctrl, shift));
                        }
                    }
                    None if !ctrl && !shift => self.selection.clear(),
                    None => {}
                }
                self.press = Some(Press {
                    at,
                    on,
                    dragging: false,
                    alone_at_release,
                    base: self.selection.clone(),
                });
            }
            Pointer::Released(mouse::Button::Left) => {
                let Some(press) = self.press.take() else {
                    return Task::none();
                };
                match press.on {
                    Some(lead) if press.dragging => {
                        return self.drop_moved(lead, self.pointer - press.at);
                    }
                    Some(i) if press.alone_at_release => self.selection.only(i),
                    _ => {}
                }
            }
            Pointer::Pressed(_) | Pointer::Released(_) => {}
        }
        Task::none()
    }

    /// The selected items, dragged by `lead` by `offset`, land on the grid: the places are
    /// the user's from now on, « Ranger par » left.
    fn drop_moved(&mut self, lead: usize, offset: Vector) -> Task<Message> {
        let Some(from) = self.slots.get(lead).copied() else {
            return Task::none();
        };
        let center = self.grid.icon_box(from).center() + offset;
        let to = self.grid.slot_at(center).unwrap_or_else(|| {
            // Dropped on the edge of the screen: the nearest cell.
            let area = self.grid.area;
            let inside = Point::new(
                center.x.clamp(area.x, area.x + area.width - 1.0),
                center.y.clamp(area.y, area.y + area.height - 1.0),
            );
            self.grid.slot_at(inside).unwrap_or(from)
        });
        let moving: Vec<usize> = self.selection.iter().collect();
        let slots = grid::moved(&self.grid, &self.slots, &moving, lead, to);
        self.fix_places(slots)
    }

    /// The items at `slots` from now on, the user's places: « Ranger par » left, the places
    /// written at once.
    fn fix_places(&mut self, slots: Vec<Slot>) -> Task<Message> {
        self.positions.arranged = None;
        let shape = positions::shape(&self.grid);
        self.positions.set(
            &shape,
            self.entries
                .iter()
                .zip(&slots)
                .filter_map(|(e, s)| Some((e.path.file_name()?, *s))),
        );
        let save = self.save();
        Task::batch([save, self.relayout()])
    }

    /// Writes the places, off the interface thread.
    fn save(&self) -> Task<Message> {
        let Some(path) = self.sources.positions.clone() else {
            return Task::none();
        };
        let positions = self.positions.clone();
        Task::perform(
            async move {
                if let Err(error) = positions::save(&path, &positions) {
                    tracing::warn!(%error, ?path, "the places of the desktop's icons are not kept");
                }
            },
            |()| Message::Saved,
        )
    }

    /// « Ranger par »: the items in that order, kept so until one is moved by hand.
    pub fn arrange(&mut self, arrange: Arrange) -> Task<Message> {
        self.positions.arranged = Some(arrange);
        let laid = self.relayout();
        Task::batch([laid, self.save()])
    }

    /// « Aligner »: the items packed in the order their cells fill, from the first cell.
    pub fn align(&mut self) -> Task<Message> {
        let slots = grid::sequence(&self.grid, self.entries.len());
        self.fix_places(slots)
    }

    fn key(&mut self, key: KeyPress) -> Task<Message> {
        let count = self.entries.len();
        if count == 0 {
            return Task::none();
        }
        self.keyboard = true;
        let shift = self.modifiers.shift();
        let go = |selection: &mut Selection, i: usize| match shift {
            true => selection.extend_to(i),
            false => selection.only(i),
        };
        match key {
            KeyPress::Arrow(arrow) => {
                let next = match self.selection.cursor() {
                    Some(from) => grid::step(&self.slots, from, arrow),
                    None => Some(0),
                };
                if let Some(i) = next {
                    go(&mut self.selection, i);
                }
            }
            KeyPress::Home => go(&mut self.selection, 0),
            KeyPress::End => go(&mut self.selection, count - 1),
            KeyPress::All => self.selection.all(count),
            KeyPress::Escape => self.selection.clear(),
            KeyPress::Letter(letter) => {
                let now = self.now();
                if now.saturating_sub(self.typed.1) > TYPE_AHEAD {
                    self.typed.0.clear();
                }
                self.typed = (format!("{}{}", self.typed.0, letter.to_lowercase()), now);
                if let Some(i) = self.typed_item() {
                    self.selection.only(i);
                }
            }
        }
        Task::none()
    }

    /// The first item, by name, whose name starts with what was typed, case and accents aside.
    fn typed_item(&self) -> Option<usize> {
        let typed = fold(&self.typed.0);
        let mut by_name: Vec<usize> = (0..self.entries.len()).collect();
        by_name.sort_by(|&a, &b| items::by_name(&self.entries[a], &self.entries[b]));
        by_name
            .into_iter()
            .find(|&i| fold(&self.entries[i].name).starts_with(&typed))
    }

    /// Whether the desktop needs frames: an arrival, a departure, a theme's fade.
    pub fn animating(&self) -> bool {
        !self.arrived.is_empty() || !self.leaving.is_empty() || self.theme.running()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let frames = if self.animating() {
            window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        };
        let events = iced::event::listen_with(on_event)
            .with(self.surface)
            .filter_map(|(surface, (id, message))| {
                (Some(id) == surface || matches!(message, Message::Modifiers(_))).then_some(message)
            });
        let watch = match &self.sources.folder {
            Some(dir) => Subscription::run_with(evidence::watch::Watched(dir.clone()), |watched| {
                evidence::watch::changes(watched)
            })
            .map(|_| Message::Changed),
            None => Subscription::none(),
        };
        let appearance = match appearance_config::path() {
            Some(path) => Subscription::run_with(path, |path| appearance(path)).map(Message::Theme),
            None => Subscription::none(),
        };
        Subscription::batch([frames, events, watch, appearance])
    }

    /// When the item at `i` arrived, if it is still arriving.
    pub fn arrival(&self, entry: &Entry) -> Option<Duration> {
        self.arrived
            .get(&entry.path)
            .map(|born| self.now().saturating_sub(*born))
    }

    /// The face of a folder of the desktop, as Evidence draws it.
    pub fn face(&self, entry: &Entry) -> Folder {
        evidence::places::face(&self.sources.faces, &entry.path)
    }
}

/// The rectangle between two points.
fn rect(a: Point, b: Point) -> Rectangle {
    Rectangle {
        x: a.x.min(b.x),
        y: a.y.min(b.y),
        width: (a.x - b.x).abs(),
        height: (a.y - b.y).abs(),
    }
}

/// A name in lower case without its accents, for the type-ahead.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// The events of the surfaces, with the surface they happened on.
fn on_event(event: iced::Event, status: iced::event::Status, id: Id) -> Option<(Id, Message)> {
    use iced::Event;
    let message = match event {
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Message::Pointer(Pointer::Moved(position))
        }
        Event::Mouse(mouse::Event::CursorLeft) => Message::Pointer(Pointer::Left),
        Event::Mouse(mouse::Event::ButtonPressed(button)) => {
            Message::Pointer(Pointer::Pressed(button))
        }
        Event::Mouse(mouse::Event::ButtonReleased(button)) => {
            Message::Pointer(Pointer::Released(button))
        }
        Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
            Message::Modifiers(modifiers)
        }
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            text,
            ..
        }) if status == iced::event::Status::Ignored => {
            Message::Key(key_press(&key, modifiers, text.as_deref())?)
        }
        Event::Window(window::Event::Resized(size) | window::Event::Opened { size, .. }) => {
            Message::Resized(size)
        }
        _ => return None,
    };
    Some((id, message))
}

/// What a key does on the desktop.
pub fn key_press(
    key: &Key,
    modifiers: keyboard::Modifiers,
    text: Option<&str>,
) -> Option<KeyPress> {
    let press = match key.as_ref() {
        Key::Named(Named::ArrowLeft) => KeyPress::Arrow(Arrow::Left),
        Key::Named(Named::ArrowRight) => KeyPress::Arrow(Arrow::Right),
        Key::Named(Named::ArrowUp) => KeyPress::Arrow(Arrow::Up),
        Key::Named(Named::ArrowDown) => KeyPress::Arrow(Arrow::Down),
        Key::Named(Named::Home) => KeyPress::Home,
        Key::Named(Named::End) => KeyPress::End,
        Key::Named(Named::Escape) => KeyPress::Escape,
        Key::Character("a") if modifiers.command() => KeyPress::All,
        _ if modifiers.command() || modifiers.alt() || modifiers.logo() => return None,
        _ => {
            let text = text?.trim();
            if text.is_empty() || text.chars().any(char::is_control) {
                return None;
            }
            KeyPress::Letter(text.to_owned())
        }
    };
    Some(press)
}

/// The themes of the appearance file, as the dock follows them.
fn appearance(path: &std::path::Path) -> iced::futures::channel::mpsc::UnboundedReceiver<Theme> {
    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
    let follow = appearance_config::follow_themes(path.to_path_buf(), move |theme| {
        sender.unbounded_send(theme).is_ok()
    });
    if let Err(error) = follow {
        tracing::warn!(%error, "the desktop will not follow the appearance file");
    }
    receiver
}
