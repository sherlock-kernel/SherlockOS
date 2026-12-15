//! Evidence as the file picker of the session (lot D-75, `docs/portal.md`): `evidence --choose`
//! reads what the portal asks on its standard input (`file_chooser::Request`), shows the same
//! window as Evidence (its sidebar, its places, its views, its search) with a bar below the
//! listing (the name to save under, the application's filters and choices, « Ouvrir en lecture
//! seule », « Annuler » and the button that accepts), then writes the answer on its standard
//! output and quits. Closing the window, « Annuler » or Escape answer nothing: cancelled.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use file_chooser::{Answer, Mode, Request};
use iced::Task;
use iced::widget::operation;
use sherlock_ui::texts::evidence as t;

use super::{App, Config, Location, Message};
use crate::listing::{Entry, Kind};

/// The field of the name to save under.
pub const PICK_NAME: &str = "pick-name";

/// What the picker asks and what the user chose so far.
#[derive(Debug, Clone)]
pub struct Picking {
    pub request: Request,
    /// The filter shown, an index of the request's filters.
    pub filter: Option<usize>,
    /// The value of each of the application's choices, in their order.
    pub values: Vec<String>,
    /// « Ouvrir en lecture seule »: the application gets the files without the right to write.
    pub read_only: bool,
    /// The name to save under.
    pub name: String,
    /// The file a save would replace, asked about.
    pub replace: Option<PathBuf>,
    /// The label of the button that accepts (`accept_label`).
    pub accept: String,
    /// The answer given: `Some(None)` cancelled. The program then quits.
    pub answered: Option<Option<Answer>>,
    /// The answer goes to the standard output (the program); the tests read `answered`.
    pub print: bool,
    /// `file_chooser::SHOWN` written.
    pub shown: bool,
}

impl Picking {
    pub fn new(request: Request) -> Self {
        let values = request.choices.iter().map(|c| c.initial()).collect();
        let name = request
            .current_name
            .clone()
            .or_else(|| {
                let file = request.current_file.as_ref()?;
                Some(file.file_name()?.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        let filter = request
            .current_filter
            .or((!request.filters.is_empty()).then_some(0));
        let mut picking = Self {
            request,
            filter,
            values,
            read_only: false,
            name,
            replace: None,
            accept: String::new(),
            answered: None,
            print: true,
            shown: false,
        };
        picking.accept = picking.accept_label();
        picking
    }

    pub fn mode(&self) -> Mode {
        self.request.mode
    }

    /// Folders are chosen: to open, or to save several files in.
    pub fn wants_folders(&self) -> bool {
        self.request.directory || self.mode() == Mode::SaveFiles
    }

    /// The title of the window: the application's, else one that says what is asked.
    pub fn title(&self) -> String {
        if !self.request.title.trim().is_empty() {
            return self.request.title.clone();
        }
        match (self.mode(), self.request.directory, self.request.multiple) {
            (Mode::Save, ..) => t::PICK_SAVE_TITLE.get().to_owned(),
            (Mode::SaveFiles, ..) => t::PICK_SAVE_FILES_TITLE.get().to_owned(),
            (Mode::Open, true, _) => t::PICK_FOLDER_TITLE.get().to_owned(),
            (Mode::Open, false, true) => t::PICK_OPEN_MANY_TITLE.get().to_owned(),
            (Mode::Open, false, false) => t::PICK_OPEN_TITLE.get().to_owned(),
        }
    }

    /// The label of the button that accepts: the application's, else « Ouvrir », « Choisir »
    /// or « Enregistrer ».
    pub fn accept_label(&self) -> String {
        if let Some(label) = &self.request.accept_label {
            let label = file_chooser::without_mnemonic(label);
            if !label.trim().is_empty() {
                return label;
            }
        }
        match (self.mode(), self.request.directory) {
            (Mode::Save | Mode::SaveFiles, _) => t::PICK_SAVE.get().to_owned(),
            (Mode::Open, true) => t::PICK_CHOOSE.get().to_owned(),
            (Mode::Open, false) => t::PICK_OPEN.get().to_owned(),
        }
    }

    /// The answer with the files `uris`.
    fn answer(&self, uris: Vec<String>) -> Answer {
        let choices = self
            .request
            .choices
            .iter()
            .zip(&self.values)
            .map(|(c, v)| (c.id.clone(), v.clone()))
            .collect();
        Answer {
            uris,
            choices,
            filter: self.filter,
            writable: self.mode() != Mode::Open || !self.read_only,
        }
    }
}

/// The request on the standard input, bounded.
pub fn read_request() -> Request {
    let mut text = String::new();
    let _ = std::io::stdin()
        .lock()
        .take(file_chooser::MAX_REQUEST)
        .read_to_string(&mut text);
    Request::decode(&text)
}

/// Where the picker opens: the folder asked for, else the folder of the file saved again,
/// else the home folder.
pub fn start_folder(request: &Request, home: &Path) -> PathBuf {
    let folder = request.current_folder.clone().filter(|f| f.is_dir());
    let of_file = || {
        let parent = request.current_file.as_ref()?.parent()?;
        parent.is_dir().then(|| parent.to_path_buf())
    };
    folder
        .or_else(of_file)
        .unwrap_or_else(|| home.to_path_buf())
}

/// What the picker's bar sends.
#[derive(Debug, Clone)]
pub enum PickMessage {
    Name(String),
    /// Enter in the name's field.
    NameSubmit,
    Filter(usize),
    /// A choice of the application, its new value.
    Choice(usize, String),
    ReadOnly(bool),
    Accept,
    Cancel,
    /// The answer to « Le remplacer ? ».
    Replace(bool),
}

impl App {
    /// Evidence as a picker for `request`: the window opens on the folder asked for, the file
    /// saved again selected, the name's field focused with the name chosen up to its extension.
    pub fn picker(mut config: Config, request: Request) -> (Self, Task<Message>) {
        config.start = start_folder(&request, &config.home);
        config.start_trash = false;
        config.open = None;
        let selected = request.current_file.clone();
        let (mut app, task) = App::new(config);
        let picking = Picking::new(request);
        let save = picking.mode() == Mode::Save;
        let name_len = picking.name.len();
        app.picking = Some(picking);
        // The listing takes the width; the preview stays one click away.
        app.show_preview = false;
        app.pending = selected.into_iter().collect();
        let focus = if save {
            // The name up to its extension, ready to be typed over, as GTK and the Finder do.
            let stem = app
                .picking
                .as_ref()
                .map(|p| stem_len(&p.name))
                .unwrap_or(name_len);
            Task::batch([
                operation::focus(PICK_NAME),
                operation::select_range(PICK_NAME, 0, stem),
            ])
        } else {
            Task::none()
        };
        (app, Task::batch([task, focus]))
    }

    /// Whether `entry` shows in the picker: folders always, to go through them; files unless
    /// folders are chosen, if the filter shown takes them.
    pub(crate) fn pick_shows(&self, entry: &Entry) -> bool {
        let Some(picking) = &self.picking else {
            return true;
        };
        if entry.kind == Kind::Folder {
            return true;
        }
        if picking.wants_folders() {
            return false;
        }
        let Some(filter) = picking.filter.and_then(|i| picking.request.filters.get(i)) else {
            return true;
        };
        let types = match (&self.catalog, filter.needs_types()) {
            (Some(catalog), true) => {
                let mime = catalog.mime.type_of(&entry.path, false);
                catalog.mime.ancestors(&mime)
            }
            // The types are read off the interface thread: until then every file shows.
            (None, true) => return true,
            (_, false) => Vec::new(),
        };
        filter.accepts(&entry.name, &types)
    }

    /// Whether the button that accepts may be pressed now.
    pub fn pick_can_accept(&self) -> bool {
        let Some(picking) = &self.picking else {
            return false;
        };
        if self.location == Location::Trash {
            return false;
        }
        match picking.mode() {
            Mode::Save => !picking.name.trim().is_empty(),
            Mode::SaveFiles => true,
            Mode::Open if picking.request.directory => true,
            Mode::Open => !self.selection.is_empty(),
        }
    }

    pub(crate) fn pick(&mut self, message: PickMessage) -> Task<Message> {
        let Some(picking) = self.picking.as_mut() else {
            return Task::none();
        };
        match message {
            PickMessage::Name(name) => picking.name = name,
            PickMessage::NameSubmit | PickMessage::Accept => return self.pick_accept(),
            PickMessage::Filter(index) => {
                if index < picking.request.filters.len() {
                    picking.filter = Some(index);
                    self.refilter();
                }
            }
            PickMessage::Choice(index, value) => {
                if let Some(slot) = picking.values.get_mut(index) {
                    *slot = value;
                }
            }
            PickMessage::ReadOnly(on) => picking.read_only = on,
            PickMessage::Cancel => return self.pick_finish(None),
            PickMessage::Replace(true) => {
                let target = picking.replace.take();
                if let Some(target) = target {
                    let answer = picking.answer(vec![file_chooser::file_uri(&target)]);
                    return self.pick_finish(Some(answer));
                }
            }
            PickMessage::Replace(false) => {
                picking.replace = None;
                return operation::focus(PICK_NAME);
            }
        }
        Task::none()
    }

    /// A single click on a file while saving: its name goes into the field, to save over it.
    pub(crate) fn pick_clicked(&mut self) {
        let Some(entry) = self.single() else {
            return;
        };
        if entry.kind == Kind::Folder {
            return;
        }
        let name = entry.name.clone();
        if let Some(picking) = self.picking.as_mut()
            && picking.mode() == Mode::Save
        {
            picking.name = name;
        }
    }

    /// Enter or a double click in the listing: a folder opens, a file is chosen.
    pub(crate) fn pick_open(&mut self) -> Task<Message> {
        let Some(entry) = self.selection.focus().and_then(|i| self.entries.get(i)) else {
            return Task::none();
        };
        if entry.kind == Kind::Folder {
            let path = entry.path.clone();
            return self.go(Location::Folder(path));
        }
        match self.picking.as_ref().map(Picking::mode) {
            Some(Mode::Open) => self.pick_accept(),
            Some(Mode::Save) => {
                self.pick_clicked();
                self.pick_accept()
            }
            _ => Task::none(),
        }
    }

    /// The button that accepts: the files chosen, the folder, or where to save.
    pub(crate) fn pick_accept(&mut self) -> Task<Message> {
        if !self.pick_can_accept() {
            return Task::none();
        }
        let Some(picking) = self.picking.as_ref() else {
            return Task::none();
        };
        let Some(here) = self.current_dir() else {
            return Task::none();
        };
        let selected: Vec<&Entry> = self
            .selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .collect();
        let focus = self.selection.focus().and_then(|i| self.entries.get(i));
        let multiple = picking.request.multiple;
        match picking.mode() {
            Mode::Open if picking.request.directory => {
                let mut folders: Vec<PathBuf> = selected
                    .iter()
                    .filter(|e| e.kind == Kind::Folder)
                    .map(|e| e.path.clone())
                    .collect();
                if !multiple {
                    folders = focus
                        .filter(|e| e.kind == Kind::Folder)
                        .map(|e| e.path.clone())
                        .into_iter()
                        .collect();
                }
                // No folder selected: the folder shown.
                if folders.is_empty() {
                    folders.push(here);
                }
                let uris = folders.iter().map(|p| file_chooser::file_uri(p)).collect();
                let answer = picking.answer(uris);
                self.pick_finish(Some(answer))
            }
            Mode::Open => {
                let files: Vec<PathBuf> = match multiple {
                    true => selected
                        .iter()
                        .filter(|e| e.kind == Kind::File)
                        .map(|e| e.path.clone())
                        .collect(),
                    false => focus
                        .filter(|e| e.kind == Kind::File)
                        .map(|e| e.path.clone())
                        .into_iter()
                        .collect(),
                };
                if files.is_empty() {
                    // Only folders selected: the one with the cursor opens, as in GTK.
                    if let Some(folder) = focus.filter(|e| e.kind == Kind::Folder) {
                        let path = folder.path.clone();
                        return self.go(Location::Folder(path));
                    }
                    return Task::none();
                }
                let uris = files.iter().map(|p| file_chooser::file_uri(p)).collect();
                let answer = picking.answer(uris);
                self.pick_finish(Some(answer))
            }
            Mode::Save => {
                let typed = picking.name.trim().to_owned();
                let target = resolve_name(&here, &typed, self.config.home.as_path());
                if target.is_dir() {
                    // A folder's name, typed: it opens, the name is typed again there.
                    if let Some(picking) = self.picking.as_mut() {
                        picking.name.clear();
                    }
                    return self.go(Location::Folder(target));
                }
                if target.parent().is_none_or(|p| !p.is_dir()) || target.file_name().is_none() {
                    self.notice = Some(super::Notice {
                        text: t::PICK_NO_FOLDER.get().to_owned(),
                        error: true,
                    });
                    return Task::none();
                }
                if target.exists() || target.is_symlink() {
                    if let Some(picking) = self.picking.as_mut() {
                        picking.replace = Some(target);
                    }
                    return Task::none();
                }
                let answer = picking.answer(vec![file_chooser::file_uri(&target)]);
                self.pick_finish(Some(answer))
            }
            Mode::SaveFiles => {
                let folder = match focus.filter(|e| e.kind == Kind::Folder && selected.len() == 1) {
                    Some(entry) => entry.path.clone(),
                    None => here,
                };
                let mut given: Vec<PathBuf> = Vec::new();
                for name in &picking.request.files {
                    let path = file_chooser::free_name(&folder, name, |p| {
                        p.exists() || p.is_symlink() || given.iter().any(|g| g == p)
                    });
                    given.push(path);
                }
                let uris = given.iter().map(|p| file_chooser::file_uri(p)).collect();
                let answer = picking.answer(uris);
                self.pick_finish(Some(answer))
            }
        }
    }

    /// Answers and quits. `None`: cancelled, nothing is written.
    pub(crate) fn pick_finish(&mut self, answer: Option<Answer>) -> Task<Message> {
        let Some(picking) = self.picking.as_mut() else {
            return iced::exit();
        };
        if picking.answered.is_some() {
            return Task::none();
        }
        tracing::info!(
            chosen = answer.as_ref().map_or(0, |a| a.uris.len()),
            "picker answered"
        );
        if picking.print {
            let mut out = std::io::stdout().lock();
            let written = match &answer {
                Some(answer) => out
                    .write_all(answer.encode().as_bytes())
                    .and_then(|()| out.flush()),
                None => Ok(()),
            };
            if let Err(error) = written {
                tracing::error!(%error, "the picker could not answer");
                std::process::exit(1);
            }
            // The answer is given: the process ends here, so that nothing left of the window
            // (its drag and drop thread, which panics once the Wayland connection is gone) can
            // turn a cancel into a failure the portal would hand to GTK.
            std::process::exit(0);
        }
        picking.answered = Some(answer);
        iced::exit()
    }

    /// The window is shown: the caller is told, so that a failure from now on is not taken
    /// for a picker that could not start (`file_chooser::SHOWN`).
    pub(crate) fn pick_shown(&mut self) {
        let Some(picking) = self.picking.as_mut() else {
            return;
        };
        if !picking.print || std::mem::replace(&mut picking.shown, true) {
            return;
        }
        let mut out = std::io::stdout().lock();
        let written = out
            .write_all(file_chooser::SHOWN.as_bytes())
            .and_then(|()| out.flush());
        if let Err(error) = written {
            tracing::warn!(%error, "the picker could not say it is shown");
        }
    }

    /// Escape with nothing else to close: the picker is cancelled.
    pub(crate) fn pick_escape(&mut self) -> Option<Task<Message>> {
        let picking = self.picking.as_mut()?;
        if picking.replace.take().is_some() {
            return Some(operation::focus(PICK_NAME));
        }
        let busy = !self.search.is_empty()
            || self.filters.any()
            || self.path_edit.is_some()
            || self.renaming.is_some()
            || self.menu.is_some();
        (!busy).then(|| self.pick_finish(None))
    }
}

/// A name typed to save under, in `here`: a path when it holds a `/` (`~/` is the home folder).
fn resolve_name(here: &Path, typed: &str, home: &Path) -> PathBuf {
    let joined = match typed.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if typed == "~" => home.to_path_buf(),
        None => here.join(typed),
    };
    // `..` and `.` resolved on the path itself: the URI names the folder plainly.
    let mut out = PathBuf::new();
    for part in joined.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// The length of a name up to its extension (`rapport.pdf` → 7), the whole name without one.
fn stem_len(name: &str) -> usize {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].chars().count(),
        _ => name.chars().count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_chosen_up_to_its_extension() {
        assert_eq!(stem_len("rapport.pdf"), 7);
        assert_eq!(stem_len("été.tar.gz"), 7);
        assert_eq!(stem_len(".bashrc"), 7);
        assert_eq!(stem_len("LISEZMOI"), 8);
    }

    #[test]
    fn a_name_typed_with_a_slash_is_a_path() {
        let here = Path::new("/home/e/Documents");
        let home = Path::new("/home/e");
        assert_eq!(resolve_name(here, "a.txt", home), here.join("a.txt"));
        assert_eq!(
            resolve_name(here, "/tmp/a.txt", home),
            Path::new("/tmp/a.txt")
        );
        assert_eq!(
            resolve_name(here, "~/b.txt", home),
            Path::new("/home/e/b.txt")
        );
        assert_eq!(
            resolve_name(here, "sous/c.txt", home),
            here.join("sous/c.txt")
        );
        assert_eq!(
            resolve_name(here, "../d.txt", home),
            Path::new("/home/e/d.txt")
        );
    }

    #[test]
    fn the_title_and_the_button_say_what_is_asked() {
        sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
        let mut request = Request::default();
        let picking = Picking::new(request.clone());
        assert_eq!(picking.title(), "Ouvrir un fichier");
        assert_eq!(picking.accept_label(), "Ouvrir");
        request.accept_label = Some("_Upload".into());
        request.title = "File Upload".into();
        let picking = Picking::new(request.clone());
        assert_eq!(picking.title(), "File Upload");
        assert_eq!(picking.accept_label(), "Upload");
        request.accept_label = None;
        request.mode = Mode::Save;
        assert_eq!(Picking::new(request.clone()).accept_label(), "Enregistrer");
        request.mode = Mode::Open;
        request.directory = true;
        assert_eq!(Picking::new(request).accept_label(), "Choisir");
    }
}
