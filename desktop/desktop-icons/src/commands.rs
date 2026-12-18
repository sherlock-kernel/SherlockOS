//! The desktop's actions and menus (lot DK-02): opening, « Ouvrir avec », renaming in place,
//! the trash with its toast and « Annuler », the clipboard shared with Evidence, new folders and
//! documents, the menus in popups, and the programs started from them. The state is in
//! `app.rs`, the drawing in `view.rs`, the work on the disk in `actions.rs`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use evidence::dnd::{Command as Dnd, Event as DndEvent};
use evidence::listing::{Entry, Kind};
use evidence::transfer::Mode;
use iced::futures::channel::oneshot;
use iced::widget::operation;
use iced::window::Id;
use iced::{Padding, Point, Task};
use iced_exwlshell::actions::IcedNewPopupSettings;
use iced_exwlshell::reexport::{PixelSize, PopupAnchor, PopupGravity, Position};
use sherlock_ui::desktop as tokens;
use sherlock_ui::metrics;
use sherlock_ui::surface::Elevation;

use crate::actions::{self, Done};
use crate::app::{Asking, Desktop, Message, OpenMenu, OpenSub, Renaming, Toast};
use crate::launchers::{self, Launcher};
use crate::menu::{self, Action, Line, Sub};

/// The text field of a rename.
pub const RENAME: &str = "desktop-rename";
/// Evidence, the file manager the desktop belongs to.
pub const EVIDENCE: &str = "evidence";
/// Control Room, for the wallpaper and the screens.
pub const CONTROL_ROOM: &str = "control-room";
/// The sharing agent, and the file that says it can send (lot AD-06), as Evidence finds them.
pub const SHARE_COMMAND: &str = "/usr/lib/sherlockos/sherlockos-share";
/// Most files sent at once, as Evidence's.
pub const SHARE_FILES_MAX: usize = 100;
/// How long a toast without « Annuler » stays: a word said, as Evidence's notices.
pub const SAID: Duration = Duration::from_millis(2500);
/// What Evidence opens on the trash with, as the dock asks it (lot D-21j).
pub const TRASH_URI: &str = "trash:///";

/// What a program started from the desktop is: its desktop id (the journal's name of its
/// scope), the program and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub id: String,
    pub program: OsString,
    pub args: Vec<OsString>,
    /// The folder it starts in: a launcher's `Path`, else the desktop's.
    pub dir: Option<PathBuf>,
}

impl Launch {
    pub(crate) fn new(id: &str, program: impl Into<OsString>, args: Vec<OsString>) -> Self {
        Self {
            id: id.to_owned(),
            program: program.into(),
            args,
            dir: None,
        }
    }
}

/// A program of the session: beside the session's programs (`SHERLOCKOS_BIN`), else in the
/// `PATH`, as the dock finds Evidence.
pub fn session_program(name: &str) -> OsString {
    std::env::var_os("SHERLOCKOS_BIN")
        .map(|dir| Path::new(&dir).join(name))
        .filter(|path| path.is_file())
        .map_or_else(|| OsString::from(name), PathBuf::into_os_string)
}

impl Desktop {
    /// The selected items, in the grid's order.
    pub fn selected_entries(&self) -> Vec<&Entry> {
        self.selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .collect()
    }

    fn selected(&self) -> Vec<PathBuf> {
        self.selected_entries()
            .into_iter()
            .map(|e| e.path.clone())
            .collect()
    }

    /// The files selected, the places left out: those are never renamed, copied, cut, sent
    /// nor put in the trash (lot DK-04).
    fn selected_files(&self) -> Vec<PathBuf> {
        self.selected_entries()
            .into_iter()
            .filter(|e| self.place(e).is_none())
            .map(|e| e.path.clone())
            .collect()
    }

    /// The places selected.
    fn selected_places(&self) -> Vec<(Entry, crate::places::Place)> {
        self.selected_entries()
            .into_iter()
            .filter_map(|e| Some((e.clone(), self.place(e)?.clone())))
            .collect()
    }

    /// The MIME type the selection shares, if all its items have the same.
    fn selected_type(&self) -> Option<String> {
        let catalog = self.catalog.as_ref()?;
        let mut types = self
            .selected_entries()
            .into_iter()
            .map(|e| catalog.mime.type_of(&e.path, e.kind == Kind::Folder));
        let first = types.next()?;
        types.all(|t| t == first).then_some(first)
    }

    // ---- Opening ----

    /// Opens the selection, as a double click or Enter: the folders in Evidence, the files with
    /// their default application, those sharing one in one launch.
    pub fn open_selected(&mut self) -> Task<Message> {
        let entries: Vec<Entry> = self.selected_entries().into_iter().cloned().collect();
        let mut launches: Vec<Launch> = Vec::new();
        let mut by_app: Vec<(String, Vec<PathBuf>)> = Vec::new();
        let mut launches_read: Vec<Task<Message>> = Vec::new();
        for entry in &entries {
            if launchers::is_launcher(entry) {
                // A launcher starts its application, once allowed (lot Q-318): read again here,
                // off the interface thread, so that what is asked about is what runs.
                let path = entry.path.clone();
                let locales = locales();
                launches_read.push(Task::perform(
                    async move {
                        let launcher = launchers::read(&path, &locales).map(Box::new);
                        (path, launcher)
                    },
                    |(path, launcher)| Message::LauncherOpened(path, launcher),
                ));
                continue;
            }
            if entry.kind == Kind::Folder {
                // The trash opens on Evidence's own view of it, as the dock's (lot DK-04).
                let target = match self.place(entry) {
                    Some(place) if place.is_trash() => OsString::from(TRASH_URI),
                    _ => entry.path.clone().into_os_string(),
                };
                launches.push(Launch::new(
                    EVIDENCE,
                    session_program(EVIDENCE),
                    vec![target],
                ));
                continue;
            }
            let default = self.catalog.as_ref().and_then(|catalog| {
                let mime = catalog.mime.type_of(&entry.path, false);
                catalog.default_for(&mime).map(|app| app.id.clone())
            });
            match default {
                Some(id) => match by_app.iter_mut().find(|(app, _)| *app == id) {
                    Some((_, paths)) => paths.push(entry.path.clone()),
                    None => by_app.push((id, vec![entry.path.clone()])),
                },
                None if evidence::preview::is_program(&entry.path) => {
                    // A program or a launcher is never run by a double click (audit I-14).
                    self.say(sherlock_ui::desktop::text::open_failed(&entry.name), false);
                }
                None => launches.push(Launch::new(
                    "xdg-open",
                    "xdg-open",
                    vec![entry.path.clone().into_os_string()],
                )),
            }
        }
        for (id, paths) in by_app {
            if let Some(launch) = self.app_launch(&id, &paths) {
                launches.push(launch);
            }
        }
        let started: Vec<Task<Message>> = launches.into_iter().map(|l| self.launch(l)).collect();
        Task::batch(started.into_iter().chain(launches_read))
    }

    /// The launch of the application `id` on `paths`.
    fn app_launch(&self, id: &str, paths: &[PathBuf]) -> Option<Launch> {
        let catalog = self.catalog.as_ref()?;
        let app = catalog.application(id)?;
        let (program, args) = catalog.command(app, paths)?;
        Some(Launch::new(&app.id, program, args))
    }

    /// Starts a program off the interface thread, with an activation token of the desktop's
    /// surface: the window it opens comes forward. In the tests (`Sources::launch` off), it is
    /// only written down.
    pub fn launch(&mut self, launch: Launch) -> Task<Message> {
        if !self.sources.launch {
            self.launched.push(launch);
            return Task::none();
        }
        let mut command = mime_apps::launch::command(&launch.id, &launch.program);
        command.args(&launch.args);
        match launch.dir.as_ref().filter(|dir| dir.is_dir()) {
            Some(dir) => {
                command.current_dir(dir);
            }
            None => {
                if let Some(folder) = &self.sources.folder {
                    command.current_dir(folder);
                }
            }
        }
        sherlock_ui::gpu::for_child(&mut command);
        let (ask, token) = self.activation_token();
        ask.chain(Task::perform(
            async move {
                let token = match token {
                    Some(token) => token.await.ok().filter(|t| t.len() <= 256),
                    None => None,
                };
                if let Some(token) = token {
                    command
                        .env("XDG_ACTIVATION_TOKEN", &token)
                        .env("DESKTOP_STARTUP_ID", &token);
                }
                match command.spawn() {
                    Ok(mut child) => {
                        std::thread::spawn(move || child.wait());
                        true
                    }
                    Err(error) => {
                        tracing::warn!(%error, "launch failed");
                        false
                    }
                }
            },
            Message::Launched,
        ))
    }

    /// Asks the compositor for an activation token for the desktop's surface.
    fn activation_token(&self) -> (Task<Message>, Option<oneshot::Receiver<String>>) {
        let Some(id) = self.surface else {
            return (Task::none(), None);
        };
        let (sender, token) = oneshot::channel();
        let sender = std::sync::Mutex::new(Some(sender));
        let sink = iced_exwlshell::reexport::ActivationTokenSink::callback(move |state| {
            use iced_exwlshell::reexport::XdgActivationTokenV1State;
            let taken = sender.lock().ok().and_then(|mut s| s.take());
            if let (Some(sender), XdgActivationTokenV1State::Ready(token)) = (taken, state) {
                let _ = sender.send(token.token().to_owned());
            }
        });
        (
            Task::done(Message::RequestActivationToken { id, sink }),
            Some(token),
        )
    }

    // ---- Renaming ----

    /// F2: the item under the keyboard's cursor renamed in place, its name selected without
    /// its extension.
    pub fn start_rename(&mut self) -> Task<Message> {
        let Some(index) = self
            .selection
            .cursor()
            .or_else(|| self.selection.iter().next())
        else {
            return Task::none();
        };
        let Some(entry) = self.entries.get(index).cloned() else {
            return Task::none();
        };
        if self.place(&entry).is_some() {
            return Task::none();
        }
        self.selection.only(index);
        let stem = match (entry.kind, entry.name.rfind('.')) {
            (Kind::File, Some(dot)) if dot > 0 => entry.name[..dot].chars().count(),
            _ => entry.name.chars().count(),
        };
        self.renaming = Some(Renaming {
            path: entry.path.clone(),
            text: entry.name.clone(),
        });
        Task::batch([
            operation::focus(RENAME),
            operation::select_range(RENAME, 0, stem),
        ])
    }

    /// Enter, or a click elsewhere: the name typed is given, unless it did not change.
    pub fn finish_rename(&mut self) -> Task<Message> {
        let Some(Renaming { path, text }) = self.renaming.take() else {
            return Task::none();
        };
        let unchanged = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy() == text);
        if unchanged || text.trim().is_empty() {
            return Task::none();
        }
        Task::perform(async move { actions::rename(&path, &text) }, Message::Done)
    }

    // ---- The trash and undo ----

    /// Delete: the selection to the trash, a toast with « Annuler ».
    pub fn trash_selected(&mut self) -> Task<Message> {
        let paths = self.selected_files();
        if paths.is_empty() {
            return Task::none();
        }
        let trash = self.sources.trash.clone();
        Task::perform(
            async move { actions::trash(trash.as_ref(), &paths) },
            Message::Done,
        )
    }

    /// Ctrl+Z, or « Annuler » in the toast: the last step undone; Ctrl+Shift+Z does it again.
    pub fn undo(&mut self, redo: bool) -> Task<Message> {
        let step = match redo {
            false => self.history.undo.pop(),
            true => self.history.redo.pop(),
        };
        let Some(step) = step else {
            return Task::none();
        };
        self.toast_gone();
        let trash = self.sources.trash.clone();
        Task::perform(
            async move { actions::undo(&step, trash.as_ref()) },
            move |result| Message::Undone(result, redo),
        )
    }

    /// An operation is done: undoable, its items selected once the folder is read again, a new
    /// item renamed at once, said in a toast.
    pub fn done(&mut self, result: Result<Done, String>) -> Task<Message> {
        let done = match result {
            Ok(done) => done,
            Err(error) => {
                self.say(error, false);
                return Task::none();
            }
        };
        let undoable = done.step.is_some();
        if let Some(step) = done.step {
            self.history.done(step);
        }
        let mut save = Task::none();
        if let Some((from, to)) = &done.renamed {
            self.positions.rename(from, to);
            save = self.save();
        }
        // A new item goes where the menu was opened, files dropped where they were dropped,
        // as on macOS: the free cells nearest to it, the others staying (lot DK-03).
        if let Some(slot) = self.place_at.take() {
            let shape = crate::positions::shape(&self.grid);
            let grid = self.grid;
            let mut taken = vec![false; grid.count()];
            for (entry, cell) in self.entries.iter().zip(&self.slots) {
                if grid.holds(*cell) && !done.select.contains(&entry.path) {
                    taken[grid.order(*cell)] = true;
                }
            }
            for path in &done.select {
                let free = crate::grid::nearest_free(&grid, &taken, grid.clamp(slot));
                if let (Some(name), Some(free)) = (path.file_name(), free) {
                    taken[grid.order(free)] = true;
                    self.positions.put(&shape, name, free);
                }
            }
        }
        if let Some(said) = done.said {
            self.say(said, undoable);
        }
        self.rename_after = done
            .rename_now
            .then(|| done.select.first().cloned())
            .flatten();
        self.select_after = done.select;
        Task::batch([save, self.reread(), self.sync_popups()])
    }

    /// A step undone or redone.
    pub fn undone(
        &mut self,
        result: Result<(evidence::undo::Step, Vec<PathBuf>), String>,
        redo: bool,
    ) -> Task<Message> {
        match result {
            Ok((back, shown)) => {
                match redo {
                    false => self.history.undone(back),
                    true => self.history.redone(back),
                }
                self.select_after = shown;
                if !redo {
                    self.say(sherlock_ui::desktop::text::UNDONE.get().to_owned(), false);
                }
                Task::batch([self.reread(), self.sync_popups()])
            }
            Err(error) => {
                self.say(error, false);
                self.sync_popups()
            }
        }
    }

    // ---- The clipboard ----

    /// Ctrl+C or Ctrl+X: the selection to the clipboard of the session, which Evidence and
    /// the other file managers paste.
    pub fn clip(&mut self, mode: Mode) -> Task<Message> {
        let paths = self.selected_files();
        if paths.is_empty() {
            return Task::none();
        }
        if let Some(link) = &self.dnd {
            link.send(Dnd::Clip(mode, paths.clone()));
        }
        let said = match mode {
            Mode::Copy => sherlock_ui::desktop::text::items_copied(paths.len()),
            Mode::Cut => sherlock_ui::desktop::text::items_cut(paths.len()),
        };
        self.clipboard = Some((mode, paths));
        self.say(said, false);
        self.sync_popups()
    }

    /// Ctrl+V: the files of the session's clipboard, which may come from Evidence or another
    /// application; the desktop's own without a link to it.
    pub fn paste(&mut self) -> Task<Message> {
        if let Some(link) = &self.dnd {
            link.send(Dnd::Paste);
            return Task::none();
        }
        self.paste_own()
    }

    fn paste_own(&mut self) -> Task<Message> {
        match self.clipboard.clone() {
            Some((mode, paths)) => self.paste_files(mode, paths),
            None => Task::none(),
        }
    }

    fn paste_files(&mut self, mode: Mode, paths: Vec<PathBuf>) -> Task<Message> {
        let Some(dest) = self.sources.folder.clone() else {
            return Task::none();
        };
        // A cut item is pasted once.
        if mode == Mode::Cut {
            self.clipboard = None;
        }
        Task::perform(
            async move { actions::paste(mode, &paths, &dest) },
            Message::Done,
        )
    }

    /// What the clipboard's thread says.
    pub fn dnd_event(&mut self, event: DndEvent) -> Task<Message> {
        match event {
            DndEvent::Pasted(Some((mode, paths))) => return self.paste_files(mode, paths),
            DndEvent::Pasted(None) => return self.paste_own(),
            DndEvent::Clipboard(files) => self.session_files = files,
            drag => return self.drag_event(drag),
        }
        Task::none()
    }

    // ---- New items ----

    fn create(
        &mut self,
        make: impl FnOnce(&Path) -> Result<Done, String> + Send + 'static,
    ) -> Task<Message> {
        let Some(dir) = self.sources.folder.clone() else {
            return Task::none();
        };
        Task::perform(async move { make(&dir) }, Message::Done)
    }

    // ---- The toast ----

    /// Says `text` at the bottom of the screen, with « Annuler » when it can be undone.
    pub fn say(&mut self, text: String, undo: bool) {
        self.toasts += 1;
        let popup = self.toast.as_ref().and_then(|t| t.popup);
        self.toast = Some(Toast {
            text,
            undo,
            number: self.toasts,
            popup,
        });
    }

    fn toast_gone(&mut self) {
        if let Some(toast) = &mut self.toast {
            toast.undo = false;
        }
    }

    /// The toast `number` has been shown long enough.
    pub fn toast_expired(&mut self, number: u64) -> Task<Message> {
        if self.toast.as_ref().is_some_and(|t| t.number == number) {
            let popup = self.toast.take().and_then(|t| t.popup);
            if let Some(id) = popup {
                return Task::done(Message::RemoveWindow(id));
            }
        }
        Task::none()
    }

    // ---- The menus ----

    /// A right click, the menu key or Shift+F10 at `at`: the items' menu on an item (selected
    /// alone if it was not), the desktop's menu beside them.
    pub fn open_menu(&mut self, at: Point, on: Option<usize>) -> Task<Message> {
        let close = self.close_menu();
        let finish = self.finish_rename();
        let lines = match on {
            Some(i) => {
                if !self.selection.contains(i) {
                    self.selection.only(i);
                }
                let places = self.selected_places();
                if places.is_empty() {
                    self.applications = self.open_with_applications();
                    menu::items(&self.items_can())
                } else {
                    let count = self.selection.len();
                    let all = |f: fn(&crate::places::Place) -> bool| {
                        places.len() == count && places.iter().all(|(_, p)| f(p))
                    };
                    menu::places(&menu::PlacesCan {
                        count,
                        disks: all(|p| matches!(p, crate::places::Place::Disk { .. })),
                        servers: all(|p| matches!(p, crate::places::Place::Server(_))),
                        info: count == 1 && !places[0].1.is_trash(),
                    })
                }
            }
            None => {
                self.selection.clear();
                self.templates = actions::templates(self.sources.templates.as_deref());
                menu::desktop(&menu::DesktopCan {
                    paste: self.clipboard.is_some() || self.session_files,
                    arranged: self.config.arrange,
                    items: !self.entries.is_empty(),
                    icons: self.config.icons,
                })
            }
        };
        self.menu = Some(OpenMenu {
            at,
            on_items: on.is_some(),
            lines,
            lit: None,
            sub: None,
            popup: None,
            slot: self.grid.slot_at(at),
            motion: evidence::menu::MenuMotion::opening(self.now()),
        });
        Task::batch([close, finish, self.sync_popups()])
    }

    /// What the items' menu offers for the selection.
    pub fn items_can(&self) -> menu::ItemsCan {
        let entries = self.selected_entries();
        let files = entries.iter().all(|e| e.kind != Kind::Folder);
        let share_marker = self.sources.share_marker.as_ref();
        menu::ItemsCan {
            count: entries.len(),
            applications: self.applications.len(),
            share: files
                && !entries.is_empty()
                && entries.len() <= SHARE_FILES_MAX
                && Path::new(SHARE_COMMAND).exists()
                && share_marker.is_some_and(|m| sherlock_ui::share::send_offered(m)),
            ask: evidence::ask::offered(entries.iter().map(|e| (e.kind, e.path.as_path()))),
            trash: self.sources.trash.is_some(),
            launcher: match entries.as_slice() {
                [one] => self.is_allowed(one),
                _ => None,
            },
        }
    }

    /// The applications of « Ouvrir avec » for the selection, the default first.
    fn open_with_applications(&self) -> Vec<mime_apps::DesktopEntry> {
        match (self.selected_type(), &self.catalog) {
            (Some(mime), Some(catalog)) => catalog
                .handlers(&mime)
                .into_iter()
                .take(metrics::OPEN_WITH_MAX)
                .cloned()
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The lines of `sub` now.
    pub fn sub_lines(&self, sub: Sub) -> Vec<Line> {
        let names: Vec<String> = self.applications.iter().map(|a| a.name.clone()).collect();
        let templates: Vec<String> = self
            .templates
            .iter()
            .map(|p| actions::template_label(p))
            .collect();
        let ask = self.items_can().ask;
        menu::submenu(sub, &names, &templates, &ask, self.config.arrange)
    }

    /// The pointer came over line `index` of the menu (`sub` false) or of its submenu: it is
    /// lit, and a submenu's line opens its submenu.
    pub fn menu_hover(&mut self, in_sub: bool, index: usize) -> Task<Message> {
        let Some(menu) = &mut self.menu else {
            return Task::none();
        };
        if in_sub {
            if let Some(sub) = &mut menu.sub {
                sub.lit = Some(index);
            }
            return Task::none();
        }
        menu.lit = Some(index);
        let wanted = match menu.lines.get(index) {
            Some(Line::Submenu {
                sub, enabled: true, ..
            }) => Some(*sub),
            _ => None,
        };
        self.show_sub(wanted, index)
    }

    fn show_sub(&mut self, wanted: Option<Sub>, from: usize) -> Task<Message> {
        let lines = wanted.map(|sub| self.sub_lines(sub));
        let Some(menu) = &mut self.menu else {
            return Task::none();
        };
        if menu.sub.as_ref().map(|s| s.sub) == wanted {
            return Task::none();
        }
        let mut tasks = Vec::new();
        if let Some(id) = menu.sub.take().and_then(|s| s.popup) {
            tasks.push(Task::done(Message::RemoveWindow(id)));
        }
        if let (Some(sub), Some(lines)) = (wanted, lines) {
            menu.sub = Some(OpenSub {
                sub,
                lines,
                lit: None,
                popup: None,
                from,
            });
        }
        tasks.push(self.sync_popups());
        Task::batch(tasks)
    }

    /// A line chosen, with the pointer or Enter.
    pub fn menu_pick(&mut self, action: Action) -> Task<Message> {
        let slot = self.menu.as_ref().and_then(|m| m.slot);
        let on_items = self.menu.as_ref().is_some_and(|m| m.on_items);
        let close = self.close_menu();
        let task = match action {
            Action::Open => self.open_selected(),
            Action::OpenWith(index) => {
                let paths = self.selected();
                let id = self.applications.get(index).map(|a| a.id.clone());
                match id.and_then(|id| self.app_launch(&id, &paths)) {
                    Some(launch) => self.launch(launch),
                    None => Task::none(),
                }
            }
            Action::Rename => self.start_rename(),
            Action::AllowLaunching => self.toggle_allowed(),
            Action::Copy => self.clip(Mode::Copy),
            Action::Cut => self.clip(Mode::Cut),
            Action::Trash => self.trash_selected(),
            Action::Share => {
                let mut args: Vec<OsString> = vec!["--send".into(), "--".into()];
                args.extend(
                    self.selected_files()
                        .into_iter()
                        .map(PathBuf::into_os_string),
                );
                self.launch(Launch::new("sherlockos-share", SHARE_COMMAND, args))
            }
            Action::Ask(about) => {
                if let Some(request) = about.request(&self.selected_files()) {
                    sherlock_ui::ask::ask_at(sherlock_ui::ask::session_socket(), request);
                }
                Task::none()
            }
            Action::ShowInEvidence => {
                let args = match (on_items, self.selected().first()) {
                    (true, Some(first)) => vec!["--select".into(), first.clone().into()],
                    _ => self
                        .sources
                        .folder
                        .clone()
                        .map(|f| vec![f.into_os_string()])
                        .unwrap_or_default(),
                };
                self.launch(Launch::new(EVIDENCE, session_program(EVIDENCE), args))
            }
            // The trash has no information of its own in Evidence.
            Action::GetInfo => match self
                .selected_entries()
                .first()
                .filter(|e| !self.place(e).is_some_and(crate::places::Place::is_trash))
                .map(|e| e.path.clone())
            {
                Some(first) => {
                    let args = vec!["--properties".into(), first.clone().into()];
                    self.launch(Launch::new(EVIDENCE, session_program(EVIDENCE), args))
                }
                None => Task::none(),
            },
            Action::NewFolder => {
                self.place_at = slot;
                self.create(actions::new_folder)
            }
            Action::NewText => {
                self.place_at = slot;
                self.create(actions::new_text)
            }
            Action::NewFromTemplate(index) => match self.templates.get(index).cloned() {
                Some(template) => {
                    self.place_at = slot;
                    self.create(move |dir| actions::new_from_template(&template, dir))
                }
                None => Task::none(),
            },
            Action::Paste => self.paste(),
            Action::Arrange(arrange) => self.arrange(arrange),
            Action::Align => self.align(),
            Action::SelectAll => {
                self.selection.all(self.entries.len());
                Task::none()
            }
            Action::Wallpaper => self.control_room("appearance"),
            Action::Displays => self.control_room("displays"),
            Action::DesktopSettings => self.control_room("desktop"),
            Action::Eject => self.eject_selected(),
            Action::Disconnect => self.disconnect_selected(),
        };
        Task::batch([close, task])
    }

    /// « Éjecter »: the disks selected ejected, or unmounted when they cannot be, off the
    /// interface thread, as Evidence's sidebar does; their icons go once UDisks says so.
    fn eject_selected(&mut self) -> Task<Message> {
        use evidence::devices::DeviceSource;
        let disks: Vec<(String, bool)> = self
            .selected_places()
            .into_iter()
            .filter_map(|(_, place)| match place {
                crate::places::Place::Disk { id, ejectable, .. } => Some((id, ejectable)),
                _ => None,
            })
            .collect();
        if disks.is_empty() {
            return Task::none();
        }
        Task::perform(
            async move {
                let udisks = evidence::udisks::UDisks::system();
                let mut ejected = false;
                for (id, ejectable) in disks {
                    let done = match ejectable {
                        true => udisks.eject(&id),
                        false => udisks.unmount(&id),
                    };
                    done.map_err(|error| error.to_string())?;
                    ejected |= ejectable;
                }
                let said = match ejected {
                    true => sherlock_ui::texts::evidence::EJECTED.get(),
                    false => sherlock_ui::texts::evidence::UNMOUNTED.get(),
                };
                Ok(Some(said.to_owned()))
            },
            Message::PlaceDone,
        )
    }

    /// « Se déconnecter »: the servers selected unmounted, as Evidence's sidebar does.
    fn disconnect_selected(&mut self) -> Task<Message> {
        let servers: Vec<evidence::remote::Address> = self
            .selected_places()
            .into_iter()
            .filter_map(|(_, place)| match place {
                crate::places::Place::Server(address) => Some(address),
                _ => None,
            })
            .collect();
        if servers.is_empty() {
            return Task::none();
        }
        Task::perform(
            async move {
                for address in &servers {
                    evidence::remote::unmount(address).map_err(|error| error.to_string())?;
                }
                Ok(None)
            },
            Message::PlaceDone,
        )
    }

    fn control_room(&mut self, page: &str) -> Task<Message> {
        let args = vec!["--page".into(), page.into()];
        self.launch(Launch::new(
            CONTROL_ROOM,
            session_program(CONTROL_ROOM),
            args,
        ))
    }

    /// The keys of an open menu: up and down through its lines, right into a submenu, left
    /// out of it, Enter chooses, Escape closes.
    pub fn menu_key(&mut self, key: crate::app::KeyPress) -> Task<Message> {
        use crate::app::KeyPress;
        use crate::grid::Arrow;
        let Some(menu) = &mut self.menu else {
            return Task::none();
        };
        let in_sub = menu.sub.as_ref().is_some_and(|s| s.lit.is_some());
        match key {
            KeyPress::Arrow(arrow @ (Arrow::Up | Arrow::Down)) => {
                let step = if arrow == Arrow::Down { 1 } else { -1 };
                match (&mut menu.sub, in_sub) {
                    (Some(sub), true) => sub.lit = menu::step(&sub.lines, sub.lit, step),
                    _ => {
                        menu.lit = menu::step(&menu.lines, menu.lit, step);
                        if let Some(id) = menu.sub.take().and_then(|s| s.popup) {
                            return Task::done(Message::RemoveWindow(id));
                        }
                    }
                }
            }
            KeyPress::Arrow(Arrow::Right) if !in_sub => {
                let Some(lit) = menu.lit else {
                    return Task::none();
                };
                if let Some(Line::Submenu {
                    sub, enabled: true, ..
                }) = menu.lines.get(lit)
                {
                    let sub = *sub;
                    let opened = self.show_sub(Some(sub), lit);
                    if let Some(open) = self.menu.as_mut().and_then(|m| m.sub.as_mut()) {
                        open.lit = menu::step(&open.lines, None, 1);
                    }
                    return opened;
                }
            }
            KeyPress::Arrow(Arrow::Left) if in_sub => {
                if let Some(sub) = &mut menu.sub {
                    sub.lit = None;
                }
                return self.show_sub(None, 0);
            }
            KeyPress::Open => {
                let lines = match (&menu.sub, in_sub) {
                    (Some(sub), true) => (&sub.lines, sub.lit),
                    _ => (&menu.lines, menu.lit),
                };
                return match lines.1.and_then(|i| lines.0.get(i)) {
                    Some(Line::Action {
                        action,
                        enabled: true,
                        ..
                    }) => {
                        let action = *action;
                        self.menu_pick(action)
                    }
                    Some(Line::Submenu {
                        sub, enabled: true, ..
                    }) => {
                        let (sub, lit) = (*sub, menu.lit.unwrap_or(0));
                        self.show_sub(Some(sub), lit)
                    }
                    _ => Task::none(),
                };
            }
            KeyPress::Escape | KeyPress::Menu => return self.close_menu(),
            _ => {}
        }
        Task::none()
    }

    /// Closes the menu and its popups.
    pub fn close_menu(&mut self) -> Task<Message> {
        let Some(menu) = self.menu.take() else {
            return Task::none();
        };
        let mut ids: Vec<Id> = menu.sub.and_then(|s| s.popup).into_iter().collect();
        ids.extend(menu.popup);
        Task::batch(
            ids.into_iter()
                .map(|id| Task::done(Message::RemoveWindow(id))),
        )
    }

    /// The compositor closed a popup: a click outside the menu, which closes it.
    pub fn popup_closed(&mut self, id: Id) {
        if self.menu.as_ref().is_some_and(|m| m.popup == Some(id)) {
            self.menu = None;
        } else if let Some(menu) = &mut self.menu
            && menu.sub.as_ref().is_some_and(|s| s.popup == Some(id))
        {
            menu.sub = None;
        }
        if self.toast.as_ref().is_some_and(|t| t.popup == Some(id)) {
            self.toast = None;
        }
        // A click beside the question: no.
        if self.asking.as_ref().is_some_and(|a| a.popup == Some(id)) {
            self.asking = None;
        }
    }

    /// Opens the popups the menu and the toast need, once the surface exists: the menu at the
    /// point clicked, flipped by the compositor at the screen's edges; its submenu beside its
    /// line; the toast at the bottom, without taking the keyboard.
    pub fn sync_popups(&mut self) -> Task<Message> {
        let Some(surface) = self.surface else {
            return Task::none();
        };
        let margins = Elevation::Menu.margins();
        let mut tasks = Vec::new();
        if let Some(menu) = &mut self.menu {
            if menu.popup.is_none() {
                let width = metrics::context_menu_width();
                let height = menu::height(&menu.lines);
                let anchor = evidence::app::popup::menu_anchor(menu.at, margins);
                if let Some(settings) = popup_settings(surface, (width, height), margins, anchor) {
                    let id = Id::unique();
                    menu.popup = Some(id);
                    tasks.push(Task::done(Message::NewPopUp { settings, id }));
                    tasks.push(input_region(id, (width, height), margins));
                }
            }
            if let (Some(parent), Some(sub)) = (menu.popup, &mut menu.sub)
                && sub.popup.is_none()
            {
                let row_top = menu::top_of(&menu.lines, sub.from);
                let anchor = evidence::app::popup::submenu_anchor(margins, row_top, margins);
                let width = sub_width(sub.sub);
                let height = menu::height(&sub.lines);
                if let Some(settings) = popup_settings(parent, (width, height), margins, anchor) {
                    let settings = settings
                        .anchor(PopupAnchor::TopRight)
                        .gravity(PopupGravity::BottomRight);
                    let id = Id::unique();
                    sub.popup = Some(id);
                    tasks.push(Task::done(Message::NewPopUp { settings, id }));
                    tasks.push(input_region(id, (width, height), margins));
                }
            }
        }
        if let Some(asking) = &mut self.asking
            && asking.popup.is_none()
        {
            // In the middle of the screen, the keyboard taken: Escape says no.
            let (width, height) = (tokens::ASK_WIDTH, tokens::ASK_HEIGHT);
            let at = Point::new(
                ((self.size.width - width) / 2.0).max(0.0),
                ((self.size.height - height) / 2.0).max(0.0),
            );
            let anchor = evidence::app::popup::menu_anchor(at, margins);
            if let Some(settings) = popup_settings(surface, (width, height), margins, anchor) {
                let id = Id::unique();
                asking.popup = Some(id);
                tasks.push(Task::done(Message::NewPopUp { settings, id }));
                tasks.push(input_region(id, (width, height), margins));
            }
        }
        if let Some(toast) = &mut self.toast
            && toast.popup.is_none()
        {
            let (width, height) = (tokens::TOAST_WIDTH, tokens::TOAST_HEIGHT);
            let at = Point::new(
                (self.size.width - width) / 2.0,
                self.size.height - height - tokens::TOAST_MARGIN,
            );
            let anchor = evidence::app::popup::menu_anchor(at, margins);
            if let Some(settings) = popup_settings(surface, (width, height), margins, anchor) {
                let id = Id::unique();
                toast.popup = Some(id);
                tasks.push(Task::done(Message::NewPopUp {
                    settings: settings.grab(false),
                    id,
                }));
                tasks.push(input_region(id, (width, height), margins));
            }
        }
        if let Some(toast) = &self.toast {
            let (number, shown) = (
                toast.number,
                if toast.undo {
                    tokens::TOAST_SHOWN
                } else {
                    SAID
                },
            );
            tasks.push(after(shown, move || Message::ToastExpired(number)));
        }
        Task::batch(tasks)
    }
}

/// The width of a submenu's box.
pub fn sub_width(sub: Sub) -> f32 {
    match sub {
        Sub::OpenWith => metrics::open_with_width(),
        _ => metrics::context_submenu_width(),
    }
}

/// A popup holding a box of `size`, its shadow's `margins` around it, anchored at `anchor`.
fn popup_settings(
    parent: Id,
    (width, height): (f32, f32),
    margins: Padding,
    (x, y, w, h): (i32, i32, u32, u32),
) -> Option<IcedNewPopupSettings> {
    let size = PixelSize::try_px(
        (width + margins.left + margins.right).ceil() as u32,
        (height + margins.top + margins.bottom).ceil() as u32,
    )?;
    let rect = PixelSize::try_px(w, h)?;
    Some(
        IcedNewPopupSettings::new(parent, size, Position::new(x, y), rect)
            .anchor(PopupAnchor::TopLeft)
            .gravity(PopupGravity::BottomRight),
    )
}

/// Clicks reach the box only, not the shadow around it.
fn input_region(id: Id, (width, height): (f32, f32), margins: Padding) -> Task<Message> {
    let (x, y) = (margins.left as i32, margins.top as i32);
    let (w, h) = (width.ceil() as i32, height.ceil() as i32);
    let callback = iced_exwlshell::actions::RegionActionCB::new(move |region| {
        if let Err(error) = region.add(x, y, w, h) {
            tracing::warn!(%error, "cannot limit a popup's input region");
        }
    });
    Task::done(Message::SetInputRegion { id, callback })
}

/// `message` after `delay`, from a sleeping thread: the interface's runtime has no timer.
pub fn after(delay: Duration, message: impl FnOnce() -> Message + Send + 'static) -> Task<Message> {
    let (sender, receiver) = oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("desktop-timer".into())
        .spawn(move || {
            std::thread::sleep(delay);
            let _ = sender.send(());
        });
    if spawned.is_err() {
        return Task::none();
    }
    Task::perform(async move { receiver.await.ok() }, move |_| message())
}

/// The catalog of applications and associations, read off the interface thread.
pub fn load_catalog(dirs: mime_apps::Dirs) -> Task<Message> {
    let desktops: Vec<String> = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(str::to_lowercase)
        .collect();
    let locales = locales();
    Task::perform(
        async move { Arc::new(mime_apps::Catalog::load(dirs, &desktops, &locales)) },
        Message::Catalog,
    )
}

/// Locales to try for the applications' names, as Evidence's: `fr_FR`, then `fr`.
pub fn locales() -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let base = raw.split(['.', '@']).next().unwrap_or_default().to_owned();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return Vec::new();
    }
    match base.split_once('_') {
        Some((language, _)) => vec![base.clone(), language.to_owned()],
        None => vec![base],
    }
}

impl Desktop {
    /// The folder read again at once after an operation: its items selected, renamed.
    pub fn reread(&mut self) -> Task<Message> {
        self.read_folder()
    }

    /// The items to select after a read, and the one to rename, taken.
    pub fn after_read(&mut self) -> Task<Message> {
        if self.select_after.is_empty() {
            return Task::none();
        }
        let wanted = std::mem::take(&mut self.select_after);
        let indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| wanted.contains(&e.path))
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            // Not in this read yet: the next one.
            self.select_after = wanted;
            return Task::none();
        }
        self.selection.set(indices.iter().copied());
        if let Some(&first) = indices.first() {
            self.selection.point(first);
        }
        match self.rename_after.take() {
            Some(path) if self.entries.iter().any(|e| e.path == path) => self.start_rename(),
            other => {
                self.rename_after = other;
                Task::none()
            }
        }
    }
}

// ---- Launchers (lot Q-318) ----

impl Desktop {
    /// The name shown under an item: a launcher's application name, else its file's name.
    pub fn shown_name<'a>(&'a self, entry: &'a Entry) -> &'a str {
        match self.launchers.get(&entry.path) {
            Some((_, Some(launcher))) => launcher.name(),
            _ => &entry.name,
        }
    }

    /// The launcher an item is, as last read, if it is one.
    pub fn launcher_of(&self, entry: &Entry) -> Option<&Launcher> {
        self.launchers.get(&entry.path)?.1.as_ref()
    }

    /// Reads the launchers of the folder not read since they last changed, off the interface
    /// thread; those gone are forgotten.
    pub(crate) fn read_launchers(&mut self) -> Task<Message> {
        let present: std::collections::HashSet<&PathBuf> =
            self.files.iter().map(|e| &e.path).collect();
        self.launchers.retain(|path, _| present.contains(path));
        let wanted: Vec<(PathBuf, Option<std::time::SystemTime>)> = self
            .files
            .iter()
            .filter(|e| launchers::is_launcher(e))
            .filter(|e| {
                self.launchers
                    .get(&e.path)
                    .is_none_or(|(modified, _)| *modified != e.modified)
            })
            .map(|e| (e.path.clone(), e.modified))
            .collect();
        if wanted.is_empty() {
            return Task::none();
        }
        for (path, modified) in &wanted {
            // Known while it is read: not asked again meanwhile; the name it had stays.
            let before = self.launchers.remove(path).and_then(|(_, l)| l);
            self.launchers.insert(path.clone(), (*modified, before));
        }
        let locales = locales();
        Task::perform(
            async move { launchers::read_all(wanted, &locales) },
            Message::Launchers,
        )
    }

    /// The launchers read: their names show.
    pub fn take_launchers(&mut self, read: launchers::Read) {
        for (path, modified, launcher) in read {
            if let Some(known) = self.launchers.get_mut(&path)
                && known.0 == modified
            {
                known.1 = launcher;
            }
        }
    }

    /// A launcher double-clicked, read again: started when allowed, asked about otherwise.
    pub fn launcher_opened(&mut self, path: PathBuf, launcher: Option<Launcher>) -> Task<Message> {
        let Some(launcher) = launcher else {
            // No application: a launcher of a link, or a file named as a launcher. As a
            // program, it never runs (audit I-14).
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.say(sherlock_ui::desktop::text::open_failed(&name), false);
            return self.sync_popups();
        };
        if self.allowed.contains(&launcher) {
            return self.start_launcher(&launcher);
        }
        let close = self.close_asking();
        self.asking = Some(Asking {
            path,
            launcher,
            popup: None,
        });
        Task::batch([close, self.sync_popups()])
    }

    /// The question answered: allowed, the launcher is remembered and starts.
    pub fn answer_launcher(&mut self, allow: bool) -> Task<Message> {
        let Some(asking) = self.asking.clone() else {
            return Task::none();
        };
        let close = self.close_asking();
        if !allow {
            return close;
        }
        self.allowed.allow(&asking.launcher);
        let save = self.save_allowed();
        let start = self.start_launcher(&asking.launcher);
        Task::batch([close, save, start])
    }

    /// « Autoriser le lancement » in the items' menu: the launcher selected allowed, or no
    /// longer.
    pub fn toggle_allowed(&mut self) -> Task<Message> {
        let Some(launcher) = self
            .selected_entries()
            .first()
            .and_then(|e| self.launcher_of(e))
            .cloned()
        else {
            return Task::none();
        };
        if self.allowed.contains(&launcher) {
            self.allowed.forbid(&launcher);
        } else {
            self.allowed.allow(&launcher);
        }
        self.save_allowed()
    }

    /// Whether the launcher of `entry`, as last read, is allowed to run.
    pub fn is_allowed(&self, entry: &Entry) -> Option<bool> {
        self.launcher_of(entry).map(|l| self.allowed.contains(l))
    }

    /// Starts the application of `launcher`, in a terminal when it asks for one, from its own
    /// folder when it names one.
    fn start_launcher(&mut self, launcher: &Launcher) -> Task<Message> {
        let entry = &launcher.entry;
        let runnable = entry
            .try_exec
            .as_deref()
            .is_none_or(mime_apps::entry::is_executable);
        let command = match &self.catalog {
            Some(catalog) => catalog.command(entry, &[]),
            None if !entry.terminal => entry.command(&[]),
            None => None,
        };
        match command.filter(|_| runnable) {
            Some((program, args)) => {
                let mut launch = Launch::new(&entry.id, program, args);
                launch.dir = entry.working_dir.clone();
                self.launch(launch)
            }
            None => {
                self.say(sherlock_ui::desktop::text::open_failed(&entry.name), false);
                self.sync_popups()
            }
        }
    }

    /// Writes the launchers allowed, off the interface thread.
    fn save_allowed(&self) -> Task<Message> {
        let Some(path) = self.sources.allowed.clone() else {
            return Task::none();
        };
        let allowed = self.allowed.clone();
        Task::perform(
            async move {
                if let Err(error) = launchers::save(&path, &allowed) {
                    tracing::warn!(%error, ?path, "the launchers allowed are not kept");
                }
            },
            |()| Message::AllowedSaved,
        )
    }

    /// The question gone, and its popup.
    fn close_asking(&mut self) -> Task<Message> {
        match self.asking.take().and_then(|a| a.popup) {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }
}
