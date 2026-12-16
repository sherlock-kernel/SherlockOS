//! The file picker of the portal (lot D-75), driven as the user would: what it shows, what it
//! answers, and its captures in both themes (`target/tmp/evidence-picker-*`).

use std::fs;
use std::path::PathBuf;

use file_chooser::{Answer, Choice, Filter, Mode, Request, Rule, file_uri};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::{Event, Size};
use iced_test::simulator;
use sherlock_ui::color::Theme;

use crate::app::{App, Config, Location, Message, PickMessage};
use crate::places;
use crate::scenarios::{capture_at, drain};
use crate::testing::TempDir;

/// A home folder with `Documents/` holding pictures, texts and a folder.
struct Picker {
    tmp: TempDir,
    app: App,
}

impl Picker {
    fn new(name: &str, request: Request) -> Self {
        let tmp = TempDir::new(name);
        let docs = tmp.path().join("Documents");
        fs::create_dir_all(docs.join("Factures")).expect("folders");
        fs::create_dir_all(tmp.path().join("Images")).expect("folders");
        for file in [
            "bilan.pdf",
            "carte.PNG",
            "notes.txt",
            "photo.jpg",
            "rapport.odt",
        ] {
            fs::write(docs.join(file), file).expect("write");
        }
        // The captures hold still: the dates are a fixed day of another year (lot E-31).
        let fixed = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_741_000_000);
        for entry in fs::read_dir(&docs).expect("list").flatten() {
            let _ = fs::File::open(entry.path())
                .and_then(|f| f.set_times(fs::FileTimes::new().set_modified(fixed)));
        }
        let config = Config {
            home: tmp.path().to_path_buf(),
            start: tmp.path().to_path_buf(),
            start_trash: false,
            favorites: places::favorites(tmp.path(), None),
            faces: places::faces(tmp.path(), None),
            trash: None,
            measure: None,
            maximized: false,
            devices: None,
            watch_devices: false,
            xdg: None,
            desktops: Vec::new(),
            locales: Vec::new(),
            thumbnails: None,
            open: None,
            server: None,
        };
        let mut request = request;
        if request.current_folder.is_none() {
            request.current_folder = Some(docs);
        }
        let (mut app, task) = App::picker(config, request);
        if let Some(picking) = app.picking.as_mut() {
            picking.print = false;
        }
        drain(&mut app, task);
        Self { tmp, app }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.tmp.path().join(relative)
    }

    fn send(&mut self, message: Message) {
        let task = self.app.update(message);
        drain(&mut self.app, task);
    }

    fn pick(&mut self, message: PickMessage) {
        self.send(Message::Pick(message));
    }

    fn press(&mut self, key: Named) {
        let Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            text,
            repeat,
            ..
        }) = simulator::press_key(Key::Named(key), None)
        else {
            unreachable!("press_key returns a key press");
        };
        self.send(Message::Key(keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            modifiers: Modifiers::empty(),
            text,
            repeat,
        }));
    }

    fn names(&self) -> Vec<&str> {
        self.app.entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn click(&mut self, name: &str) {
        let index = self.names().iter().position(|n| *n == name);
        let index = index.unwrap_or_else(|| panic!("{name} not found in {:?}", self.names()));
        self.send(Message::Click(index));
        self.send(Message::Released);
        // Far enough in time from the next click not to make a double click.
        self.app.clicks = Default::default();
    }

    /// The answer given: `None` while the picker is open, `Some(None)` cancelled.
    fn answered(&self) -> Option<Option<Answer>> {
        self.app.picking.as_ref().and_then(|p| p.answered.clone())
    }

    fn uris(&self) -> Vec<String> {
        self.answered()
            .flatten()
            .map(|a| a.uris)
            .unwrap_or_default()
    }
}

fn images_and_texts() -> Vec<Filter> {
    vec![
        Filter {
            name: "Images".into(),
            rules: vec![Rule::Glob("*.png".into()), Rule::Glob("*.jpg".into())],
        },
        Filter {
            name: "Textes".into(),
            rules: vec![Rule::Glob("*.txt".into())],
        },
    ]
}

/// Opening: the filter hides the other files (whatever the case of their extension), never the
/// folders; a folder opens with Enter; a file is chosen with Enter, its choices and « lecture
/// seule » with it.
#[test]
fn the_picker_opens_files_through_its_filters_and_choices() {
    let request = Request {
        mode: Mode::Open,
        app_id: "app.zen_browser.zen".into(),
        filters: images_and_texts(),
        choices: vec![Choice {
            id: "resize".into(),
            label: "Réduire".into(),
            options: Vec::new(),
            default: "false".into(),
        }],
        ..Request::default()
    };
    let mut picker = Picker::new("pick-open", request);
    assert_eq!(picker.names(), ["Factures", "carte.PNG", "photo.jpg"]);
    picker.pick(PickMessage::Filter(1));
    assert_eq!(picker.names(), ["Factures", "notes.txt"]);
    assert!(!picker.app.pick_can_accept(), "nothing chosen yet");

    // A folder, then Enter: it opens; Backspace goes back up.
    picker.click("Factures");
    picker.press(Named::Enter);
    assert_eq!(
        picker.app.location,
        Location::Folder(picker.path("Documents/Factures"))
    );
    assert_eq!(picker.answered(), None);
    picker.press(Named::Backspace);

    picker.pick(PickMessage::Choice(0, "true".into()));
    picker.pick(PickMessage::ReadOnly(true));
    picker.click("notes.txt");
    picker.press(Named::Enter);
    let answer = picker.answered().flatten().expect("a file chosen");
    assert_eq!(answer.uris, [file_uri(&picker.path("Documents/notes.txt"))]);
    assert_eq!(answer.choices, [("resize".to_owned(), "true".to_owned())]);
    assert_eq!(answer.filter, Some(1));
    assert!(!answer.writable, "read-only");
}

/// Several files at once, with the button; one only when the application asks for one.
#[test]
fn the_picker_gives_several_files_only_when_asked() {
    let request = Request {
        multiple: true,
        ..Request::default()
    };
    let mut picker = Picker::new("pick-many", request);
    assert_eq!(picker.names().len(), 6, "{:?}", picker.names());
    picker.send(Message::Run(crate::app::Command::SelectAll));
    picker.pick(PickMessage::Accept);
    // The folder selected with them is not a file: left out.
    assert_eq!(picker.uris().len(), 5);
    assert!(picker.answered().flatten().is_some_and(|a| a.writable));

    let mut one = Picker::new("pick-one", Request::default());
    one.send(Message::Run(crate::app::Command::SelectAll));
    one.click("photo.jpg");
    one.pick(PickMessage::Accept);
    assert_eq!(one.uris(), [file_uri(&one.path("Documents/photo.jpg"))]);
}

/// A folder: only folders show; the button gives the one selected, or the one shown.
#[test]
fn the_picker_chooses_a_folder() {
    let request = Request {
        directory: true,
        ..Request::default()
    };
    let mut picker = Picker::new("pick-folder", request);
    assert_eq!(picker.names(), ["Factures"]);
    assert_eq!(
        picker.app.picking.as_ref().map(|p| p.accept.as_str()),
        Some("Choisir")
    );
    picker.pick(PickMessage::Accept);
    assert_eq!(picker.uris(), [file_uri(&picker.path("Documents"))]);

    let mut picker = Picker::new(
        "pick-folder-selected",
        Request {
            directory: true,
            ..Request::default()
        },
    );
    picker.click("Factures");
    picker.pick(PickMessage::Accept);
    assert_eq!(
        picker.uris(),
        [file_uri(&picker.path("Documents/Factures"))]
    );
}

/// Saving: the name proposed; a file clicked gives its name; a name taken asks before it is
/// replaced; a folder's name opens it.
#[test]
fn the_picker_saves_and_asks_before_replacing() {
    let request = Request {
        mode: Mode::Save,
        current_name: Some("nouveau.txt".into()),
        ..Request::default()
    };
    let mut picker = Picker::new("pick-save", request);
    let name = |p: &Picker| {
        p.app
            .picking
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_default()
    };
    assert_eq!(name(&picker), "nouveau.txt");
    picker.pick(PickMessage::NameSubmit);
    assert_eq!(
        picker.uris(),
        [file_uri(&picker.path("Documents/nouveau.txt"))]
    );

    let request = Request {
        mode: Mode::Save,
        current_name: Some("x".into()),
        ..Request::default()
    };
    let mut picker = Picker::new("pick-replace", request);
    picker.click("notes.txt");
    assert_eq!(name(&picker), "notes.txt");
    picker.pick(PickMessage::Accept);
    assert_eq!(picker.answered(), None, "asked first");
    assert!(
        picker
            .app
            .picking
            .as_ref()
            .is_some_and(|p| p.replace.is_some())
    );
    // Escape keeps the file; asked again, Enter replaces it.
    picker.press(Named::Escape);
    assert!(
        picker
            .app
            .picking
            .as_ref()
            .is_some_and(|p| p.replace.is_none())
    );
    assert_eq!(picker.answered(), None);
    picker.pick(PickMessage::Accept);
    picker.press(Named::Enter);
    assert_eq!(
        picker.uris(),
        [file_uri(&picker.path("Documents/notes.txt"))]
    );

    let mut picker = Picker::new(
        "pick-save-folder",
        Request {
            mode: Mode::Save,
            ..Request::default()
        },
    );
    assert!(!picker.app.pick_can_accept(), "no name yet");
    picker.pick(PickMessage::Name("Factures".into()));
    picker.pick(PickMessage::Accept);
    assert_eq!(
        picker.app.location,
        Location::Folder(picker.path("Documents/Factures"))
    );
    picker.pick(PickMessage::Name("../facture.pdf".into()));
    picker.pick(PickMessage::Accept);
    assert_eq!(
        picker.uris(),
        [file_uri(&picker.path("Documents/facture.pdf"))]
    );
}

/// Several files saved in a folder: each its own name, a number added to those taken.
#[test]
fn the_picker_saves_several_files_under_free_names() {
    let request = Request {
        mode: Mode::SaveFiles,
        files: vec!["notes.txt".into(), "neuf.txt".into(), "notes.txt".into()],
        ..Request::default()
    };
    let mut picker = Picker::new("pick-save-files", request);
    assert_eq!(picker.names(), ["Factures"], "folders only");
    picker.pick(PickMessage::Accept);
    let docs = picker.path("Documents");
    let expected: Vec<String> = ["notes (2).txt", "neuf.txt", "notes (3).txt"]
        .iter()
        .map(|n| file_uri(&docs.join(n)))
        .collect();
    assert_eq!(picker.uris(), expected);
}

/// Escape, « Annuler » and the window closed answer nothing; the picker starts on the folder
/// of the file saved again, the file selected.
#[test]
fn the_picker_is_cancelled_and_starts_where_it_is_asked() {
    let mut picker = Picker::new("pick-cancel", Request::default());
    picker.press(Named::Escape);
    assert_eq!(picker.answered(), Some(None));

    let mut picker = Picker::new("pick-cancel-button", Request::default());
    picker.pick(PickMessage::Cancel);
    assert_eq!(picker.answered(), Some(None));

    let mut picker = Picker::new("pick-close", Request::default());
    picker.send(Message::Window(crate::app::WindowAction::Close));
    assert_eq!(picker.answered(), Some(None));

    let tmp = TempDir::new("pick-start");
    let request = Request {
        mode: Mode::Save,
        current_file: Some(tmp.path().join("gone/rapport.odt")),
        current_folder: Some(PathBuf::from("/nonexistent/folder")),
        ..Request::default()
    };
    let picker = Picker::new("pick-start-home", request);
    // Neither folder exists: the home folder, the name of the file kept.
    assert_eq!(
        picker.app.location,
        Location::Folder(picker.tmp.path().to_path_buf())
    );
    assert_eq!(
        picker.app.picking.as_ref().map(|p| p.name.as_str()),
        Some("rapport.odt")
    );
}

/// Captures of the picker opening a picture (a filter, a choice, « lecture seule ») and saving
/// a file (its name, a taken name asked about), dark and light:
/// `target/tmp/evidence-picker-{open,save,replace}-{dark,light}`.
#[test]
fn captures_of_the_picker() {
    let _language = Language::French.hold();
    let open = Request {
        mode: Mode::Open,
        app_id: "app.zen_browser.zen".into(),
        title: "Envoi de fichier".into(),
        filters: images_and_texts(),
        choices: vec![Choice {
            id: "quality".into(),
            label: "Qualité".into(),
            options: vec![
                ("high".into(), "Haute".into()),
                ("low".into(), "Basse".into()),
            ],
            default: "high".into(),
        }],
        ..Request::default()
    };
    let mut picker = Picker::new("pick-capture-open", open);
    picker.click("photo.jpg");
    let save = Request {
        mode: Mode::Save,
        app_id: "app.zen_browser.zen".into(),
        current_name: Some("notes.txt".into()),
        ..Request::default()
    };
    let mut saving = Picker::new("pick-capture-save", save);
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        for (name, app) in [("open", &mut picker.app), ("save", &mut saving.app)] {
            let size = crate::shell::PICKER_WINDOW;
            let _ = app.update(Message::Resized(Size::new(size.0, size.1)));
            app.settle();
            let _ = capture_at(app, &format!("evidence-picker-{name}-{theme}"), size);
        }
    }
    saving.pick(PickMessage::Accept);
    assert!(
        saving
            .app
            .picking
            .as_ref()
            .is_some_and(|p| p.replace.is_some())
    );
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        let size = crate::shell::PICKER_WINDOW;
        saving.app.settle();
        let _ = capture_at(
            &saving.app,
            &format!("evidence-picker-replace-{theme}"),
            size,
        );
    }
}

/// The language held by a test, back to the session's at the end.
use sherlock_ui::i18n::Language;
trait Hold {
    fn hold(self) -> LanguageGuard;
}
struct LanguageGuard;
impl Hold for Language {
    fn hold(self) -> LanguageGuard {
        sherlock_ui::i18n::set_thread_language(Some(self));
        LanguageGuard
    }
}
impl Drop for LanguageGuard {
    fn drop(&mut self) {
        sherlock_ui::i18n::set_thread_language(None);
    }
}
