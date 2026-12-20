//! Headless end-to-end scenarios: each test drives the application with the keyboard on a
//! temporary folder, runs the tasks it starts as iced would, and checks the disk. The trash
//! lives in the temporary folder, never in the author's own.

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::{Event, Pixels, Settings, Task};
use iced_runtime::Action;
use iced_test::simulator;
use sherlock_ui::color::{self, Palette, Theme};
use sherlock_ui::{metrics, theme, typography};

use crate::app::{App, Config, Location, Message};
use crate::places;
use crate::testing::TempDir;
use crate::trash::Trash;

mod dialogs;

/// A temporary home folder: `projet/` with `src/`, `a.txt` and `.cache`.
struct Bench {
    tmp: TempDir,
    app: App,
}

impl Bench {
    fn new(name: &str) -> Self {
        Self::in_folder(TempDir::new(name))
    }

    /// The bench in a folder whose path is the same at every run: for the captures that show
    /// the path (the preview pane's « Emplacement »).
    fn at_fixed_path(name: &str) -> Self {
        Self::in_folder(TempDir::at_fixed_path(name))
    }

    fn in_folder(tmp: TempDir) -> Self {
        let project = tmp.path().join("projet");
        fs::create_dir_all(project.join("src")).expect("folders");
        fs::write(project.join("a.txt"), "contenu de a").expect("write");
        fs::write(project.join(".cache"), "").expect("write");
        // No date of the run in a listing: a capture would not hold still.
        crate::testing::still(tmp.path());
        let config = Config {
            home: tmp.path().to_path_buf(),
            start: project,
            start_trash: false,
            favorites: places::favorites(tmp.path(), None),
            faces: places::faces(tmp.path(), None),
            trash: Some(Trash::at(&tmp.path().join("donnees/Trash"))),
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
        let (mut app, task) = App::new(config);
        drain(&mut app, task);
        Self { tmp, app }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.tmp.path().join(relative)
    }

    /// Dates what the scenario wrote since of the fixed day, and reads the folder again: what
    /// is captured next holds still.
    fn still(&mut self) {
        crate::testing::still(self.tmp.path());
        self.press(Named::F5);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            text,
            repeat,
            ..
        }) = simulator::press_key(key, None)
        else {
            unreachable!("press_key returns a key press");
        };
        let event = keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            modifiers,
            text,
            repeat,
        };
        self.send(Message::Key(event));
    }

    fn press(&mut self, key: Named) {
        self.key(Key::Named(key), Modifiers::empty());
    }

    fn ctrl(&mut self, letter: &str) {
        self.key(Key::Character(letter.into()), Modifiers::CTRL);
    }

    fn send(&mut self, message: Message) {
        let task = self.app.update(message);
        drain(&mut self.app, task);
    }

    fn names(&self) -> Vec<&str> {
        self.app.entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn selected(&self) -> Vec<&str> {
        self.app
            .selection
            .iter()
            .map(|i| self.app.entries[i].name.as_str())
            .collect()
    }

    /// Clicks the named item, the pointer kept still: pressed, then released.
    fn click(&mut self, name: &str) {
        let index = self.names().iter().position(|n| *n == name);
        let index = index.unwrap_or_else(|| panic!("{name} not found"));
        self.send(Message::Click(index));
        self.send(Message::Released);
    }

    /// Puts the cursor on the named item, with the keyboard.
    fn select(&mut self, name: &str) {
        self.press(Named::Home);
        while self.selected() != [name] {
            let before = self.app.selection.cursor();
            self.press(Named::ArrowDown);
            assert_ne!(before, self.app.selection.cursor(), "{name} not found");
        }
    }
}

/// Runs the tasks as iced would, until none is left. Widget operations (focus, scrolling),
/// the clipboard and the window have no screen here.
pub(crate) fn drain(app: &mut App, task: Task<Message>) {
    let mut queue = vec![task];
    while let Some(task) = queue.pop() {
        let Some(stream) = iced_runtime::task::into_stream(task) else {
            continue;
        };
        // Every other action is dropped as it comes: a widget operation (the places of the
        // sidebar, lot E-19) only ends its stream once its sender is gone.
        let mut messages = Vec::new();
        futures::executor::block_on(stream.for_each(|action| {
            if let Action::Output(message) = action {
                messages.push(message);
            }
            futures::future::ready(())
        }));
        for message in messages {
            queue.push(app.update(message));
        }
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("read")
}

/// Two quick clicks open an item, selected or not; the first one selects it (lot Q-13).
#[test]
fn double_click_opens_an_item_selected_or_not() {
    let mut bench = Bench::new("double-click");
    let project = Location::Folder(bench.path("projet"));
    let src = Location::Folder(bench.path("projet/src"));
    assert!(bench.selected().is_empty());
    bench.click("src");
    assert_eq!(bench.selected(), ["src"]);
    assert_eq!(bench.app.location, project);
    bench.click("src");
    assert_eq!(bench.app.location, src);

    // Already selected.
    bench.press(Named::Backspace);
    assert_eq!(bench.selected(), ["src"]);
    bench.click("src");
    bench.click("src");
    assert_eq!(bench.app.location, src);
}

/// Slow clicks, or quick clicks on two items, open nothing.
#[test]
fn slow_clicks_or_two_items_open_nothing() {
    let mut bench = Bench::new("two-clicks");
    let project = Location::Folder(bench.path("projet"));
    bench.click("a.txt");
    bench.click("src");
    assert_eq!(bench.selected(), ["src"]);
    assert_eq!(bench.app.location, project);
    std::thread::sleep(sherlock_ui::decorations::DOUBLE_CLICK + Duration::from_millis(50));
    bench.click("src");
    assert_eq!(bench.app.location, project);
}

#[test]
fn keyboard_navigates_folders() {
    let mut bench = Bench::new("navigation");
    assert_eq!(bench.names(), ["src", "a.txt"]);
    bench.press(Named::ArrowDown);
    assert_eq!(bench.selected(), ["src"]);
    bench.press(Named::Enter);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src"))
    );
    // Backspace goes up and keeps the folder we came from selected.
    bench.press(Named::Backspace);
    assert_eq!(bench.app.location, Location::Folder(bench.path("projet")));
    assert_eq!(bench.selected(), ["src"]);
    // Alt+Left goes back in history, Alt+Right goes forward again.
    bench.key(Key::Named(Named::ArrowLeft), Modifiers::ALT);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src"))
    );
    bench.key(Key::Named(Named::ArrowRight), Modifiers::ALT);
    assert_eq!(bench.app.location, Location::Folder(bench.path("projet")));
    // Ctrl+H shows hidden files, then hides them.
    bench.ctrl("h");
    assert_eq!(bench.names(), ["src", ".cache", "a.txt"]);
    bench.ctrl("h");
    assert_eq!(bench.names(), ["src", "a.txt"]);
    // Search filters, Escape clears it.
    bench.send(Message::Search("A.T".into()));
    assert_eq!(bench.names(), ["a.txt"]);
    bench.press(Named::Escape);
    assert_eq!(bench.names(), ["src", "a.txt"]);
}

#[test]
fn copy_paste_then_cut_paste_with_the_keyboard() {
    let mut bench = Bench::new("clipboard");
    bench.select("a.txt");
    bench.ctrl("c");
    // Nothing on screen changes when a file is copied: the status bar says it (lot UX-33).
    let said = bench.app.notice.clone().expect("the copy is said");
    assert_eq!(
        (said.text.as_str(), said.error),
        ("1 élément copié.", false)
    );
    bench.select("src");
    bench.press(Named::Enter);
    bench.ctrl("v");
    assert_eq!(read(&bench.path("projet/src/a.txt")), "contenu de a");
    assert_eq!(read(&bench.path("projet/a.txt")), "contenu de a");
    // The pasted copy is selected.
    assert_eq!(bench.selected(), ["a.txt"]);
    // Pasting a second time in the same place asks (lot E-11); keeping both does not touch
    // the first file.
    bench.ctrl("v");
    assert!(bench.app.pending_paste.is_some());
    bench.send(Message::TakenChoice(Some(
        crate::transfer_job::Taken::KeepBoth,
    )));
    assert_eq!(bench.names(), ["a (copie).txt", "a.txt"]);

    // Cutting into a folder that already has this name, skipped: nothing is overwritten.
    bench.select("a.txt");
    fs::write(bench.path("projet/src/a.txt"), "modifié").expect("write");
    bench.ctrl("x");
    bench.press(Named::Backspace);
    bench.ctrl("v");
    bench.send(Message::TakenChoice(Some(crate::transfer_job::Taken::Skip)));
    assert_eq!(read(&bench.path("projet/src/a.txt")), "modifié");
    assert_eq!(read(&bench.path("projet/a.txt")), "contenu de a");

    // Cutting then pasting elsewhere moves.
    bench.select("src");
    bench.press(Named::Enter);
    bench.select("a (copie).txt");
    bench.ctrl("x");
    bench.press(Named::Backspace);
    bench.ctrl("v");
    assert!(!bench.path("projet/src/a (copie).txt").exists());
    assert!(bench.path("projet/a (copie).txt").exists());
    // A cut item is pasted only once.
    bench.ctrl("v");
    assert_eq!(bench.names(), ["src", "a (copie).txt", "a.txt"]);

    // Ctrl+D duplicates alongside.
    bench.select("a.txt");
    bench.ctrl("d");
    assert!(bench.path("projet/a (copie 2).txt").exists());
}

#[test]
fn rename_and_create_a_folder_with_the_keyboard() {
    let mut bench = Bench::new("rename");
    bench.select("a.txt");
    bench.press(Named::F2);
    assert_eq!(
        bench.app.renaming.as_ref().map(|(_, n)| n.as_str()),
        Some("a.txt")
    );
    bench.send(Message::RenameInput("notes.txt".into()));
    bench.send(Message::RenameSubmit);
    assert!(bench.app.renaming.is_none());
    assert_eq!(read(&bench.path("projet/notes.txt")), "contenu de a");
    assert_eq!(bench.selected(), ["notes.txt"]);

    // A taken name is refused with a message.
    bench.press(Named::F2);
    bench.send(Message::RenameInput("src".into()));
    bench.send(Message::RenameSubmit);
    assert!(bench.app.notice.as_ref().is_some_and(|n| n.error));
    assert!(bench.path("projet/notes.txt").exists());

    // Ctrl+Shift+N creates a folder and immediately offers to name it.
    bench.key(
        Key::Character("N".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert!(bench.path("projet/Nouveau dossier").is_dir());
    assert_eq!(bench.selected(), ["Nouveau dossier"]);
    assert!(bench.app.renaming.is_some());
    bench.press(Named::Escape);
    assert!(bench.app.renaming.is_none());
}

#[test]
fn trash_discards_restores_and_empties_with_confirmation() {
    let mut bench = Bench::new("trash");
    let trash = Trash::at(&bench.path("donnees/Trash"));
    bench.select("a.txt");
    bench.press(Named::Delete);
    assert!(!bench.path("projet/a.txt").exists());
    assert_eq!(trash.list().expect("trash").len(), 1);
    assert_eq!(bench.names(), ["src"]);

    // In the trash, the right-click menu restores, with the keyboard.
    bench.send(Message::Go(Location::Trash));
    assert_eq!(bench.names(), ["a.txt"]);
    bench.select("a.txt");
    bench.key(Key::Named(Named::F10), Modifiers::SHIFT);
    assert!(bench.app.menu.is_some());
    bench.press(Named::ArrowDown);
    bench.press(Named::Enter);
    assert!(bench.app.menu.is_none());
    assert_eq!(read(&bench.path("projet/a.txt")), "contenu de a");
    assert!(bench.names().is_empty());

    // Emptying asks for confirmation: Escape cancels, nothing is deleted.
    bench.send(Message::Go(Location::Folder(bench.path("projet"))));
    bench.select("a.txt");
    bench.press(Named::Delete);
    bench.send(Message::Go(Location::Trash));
    bench.send(Message::Run(crate::app::Command::EmptyTrash));
    assert!(bench.app.confirm_empty);
    bench.press(Named::Escape);
    assert!(!bench.app.confirm_empty);
    assert_eq!(trash.list().expect("trash").len(), 1);
    bench.send(Message::Run(crate::app::Command::EmptyTrash));
    bench.send(Message::ConfirmEmpty);
    assert!(trash.list().expect("trash").is_empty());
    assert!(bench.names().is_empty());
}

#[test]
fn right_click_menu_is_driven_by_the_keyboard() {
    let mut bench = Bench::new("menu");
    bench.select("a.txt");
    bench.key(Key::Named(Named::ContextMenu), Modifiers::empty());
    let menu = bench.app.menu.clone().expect("menu open");
    assert!(menu.on_selection);
    // Open, then Open with: the right arrow opens the submenu.
    bench.press(Named::ArrowDown);
    bench.press(Named::ArrowDown);
    bench.press(Named::ArrowRight);
    assert!(bench.app.menu.as_ref().is_some_and(|m| m.submenu.is_some()));
    bench.press(Named::ArrowLeft);
    assert!(bench.app.menu.as_ref().is_some_and(|m| m.submenu.is_none()));
    bench.press(Named::Escape);
    assert!(bench.app.menu.is_none());
    // The menu stays inside the window.
    bench.send(Message::Cursor(iced::Point::new(10_000.0, 10_000.0)));
    bench.send(Message::RightClick(None));
    let menu = bench.app.menu.clone().expect("menu open");
    assert!(!menu.on_selection);
    assert!(menu.at.x + metrics::context_menu_width() <= bench.app.size.width);
}

/// A folder like the mock-up's: a git repository with a modified file, a new one and an
/// ignored folder.
fn mockup_folder() -> (TempDir, PathBuf) {
    let tmp = TempDir::new("mockup");
    let dir = tmp.path().join("Projets/compositeur");
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args([
                "-c",
                "user.name=Essai",
                "-c",
                "user.email=essai@example.invalid",
            ])
            .args(args)
            .output()
            .expect("git is installed")
            .status
            .success();
        assert!(ok, "git {args:?}");
    };
    for sub in ["src", "docs", "essais", "target"] {
        fs::create_dir_all(dir.join(sub)).expect("folder");
    }
    for (name, content) in [
        (".gitignore", "target/\n"),
        ("Cargo.toml", "[package]\nname = \"compositeur\"\n"),
        ("Cargo.lock", "# Cargo.lock\n"),
        ("justfile", "verifier:\n    cargo test\n"),
        ("README.md", "# Compositeur\n"),
        ("rust-toolchain.toml", "[toolchain]\n"),
        ("src/main.rs", "fn main() {}\n"),
        ("docs/index.md", "# Docs\n"),
        ("essais/a.rs", "\n"),
    ] {
        fs::write(dir.join(name), content).expect("write");
    }
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "initial"]);
    fs::write(dir.join("src/main.rs"), "fn main() { todo!() }\n").expect("write");
    fs::write(dir.join("target/sortie"), "").expect("write");
    let docker = "FROM rust:1 AS build\nWORKDIR /src\nCOPY . .\nRUN cargo build --release\n";
    fs::write(dir.join("Dockerfile"), docker).expect("write");
    // After git: what it reads of the folder is the same, whatever the items' dates.
    crate::testing::still(&dir);
    (tmp, dir)
}

/// Capture of the window, git status read, Dockerfile selected, menu and submenu open, in
/// `target/tmp/evidence-tiny-skia.png`. Compare it by eye with the mock-up: see
/// docs/evidence.md.
#[test]
fn window_renders_headless() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let (tmp, dir) = mockup_folder();
    let config = Config {
        home: tmp.path().to_path_buf(),
        start: dir.clone(),
        start_trash: false,
        favorites: places::favorites(tmp.path(), None),
        faces: places::faces(tmp.path(), None),
        trash: Some(Trash::at(&tmp.path().join("donnees/Trash"))),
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
    let (mut app, task) = App::new(config);
    drain(&mut app, task);
    let docker = app
        .entries
        .iter()
        .position(|e| e.name == "Dockerfile")
        .expect("Dockerfile listed");
    let (width, height) = metrics::REFERENCE_WINDOW;
    for message in [
        Message::Click(docker),
        Message::Cursor(iced::Point::new(450.0, 406.0)),
        Message::RightClick(Some(docker)),
        Message::Submenu(Some(crate::app::Sub::OpenWith)),
    ] {
        let task = app.update(message);
        drain(&mut app, task);
    }
    app.settle();

    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    still_or_stop(&app, "evidence");
    let mut ui = simulator::Simulator::with_size(settings.clone(), (width, height), app.view());
    let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
    // Like `CARGO_TARGET_TMPDIR`, which Cargo only gives to integration tests.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    fs::create_dir_all(&dir).expect("captures folder");
    let path = dir.join("evidence.png");
    // Named after the renderer: `tiny-skia`, or `wgpu` with `ICED_TEST_BACKEND=wgpu`.
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    let written = path.with_file_name(format!("evidence-{renderer}.png"));
    let _ = fs::remove_file(&written);
    assert!(snapshot.matches_image(&path).expect("writing the capture"));
    println!("capture: {}", written.display());

    // The open menu and its submenu are drawn whole: every entry row of both shows the menu
    // glass, never the black block a misdrawn shadow left (review 3), and the submenu stands
    // beside the menu without covering it.
    let picture = ::image::open(&written).expect("capture").to_rgb8();
    let scale = picture.width() as f32 / width;
    let menu = app.menu.clone().expect("menu open");
    let main_items = app.menu_items(menu.on_selection);
    let sub_items = app.submenu_items(crate::app::Sub::OpenWith);
    let check = |left: f32, top: f32, items: &[crate::app::MenuItem], what: &str| {
        let mut y = top + metrics::MENU_PADDING + metrics::BORDER_WIDTH;
        for item in items {
            let row = match item {
                crate::app::MenuItem::Separator => {
                    2.0 * metrics::MENU_SEPARATOR_MARGIN.0 + metrics::BORDER_WIDTH
                }
                _ => metrics::MENU_ITEM_HEIGHT,
            };
            if !matches!(item, crate::app::MenuItem::Separator) {
                // Near the right edge of the row, where no text is drawn.
                let x = ((left + 8.0) * scale) as u32;
                let pixel = picture.get_pixel(x, ((y + row / 2.0) * scale) as u32);
                assert!(
                    pixel[2] > 40,
                    "{what}: row at {y} is too dark, {pixel:?}: the menu is not drawn whole"
                );
            }
            y += row;
        }
    };
    check(menu.at.x, menu.at.y, &main_items, "menu");
    let sub_at = crate::menu::submenu_at(&menu, &main_items, &sub_items, app.size);
    assert!(
        sub_at.x >= menu.at.x + metrics::context_menu_width(),
        "submenu overlaps the menu"
    );
    check(sub_at.x, sub_at.y, &sub_items, "submenu");

    // The same window in the light theme, `evidence-light-<renderer>.png`, to compare with
    // FichiersClair.
    color::set_active(Theme::Light);
    let mut ui = simulator::Simulator::with_size(settings.clone(), (width, height), app.view());
    let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
    let light = written.with_file_name(format!("evidence-light-{renderer}.png"));
    let _ = fs::remove_file(&light);
    assert!(
        snapshot
            .matches_image(dir.join("evidence-light.png"))
            .expect("writing")
    );
    let picture = ::image::open(&light).expect("capture").to_rgb8();
    assert!(
        picture.get_pixel(4, picture.height() / 2)[0] > 200,
        "a light window"
    );
    color::set_active(Theme::Dark);

    // A click on a menu entry runs its command.
    let messages: Vec<_> = {
        let mut ui = simulator::Simulator::with_size(settings, (width, height), app.view());
        ui.click("Dupliquer").expect("entry found");
        ui.into_messages().collect()
    };
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Run(crate::app::Command::Duplicate)]
        ),
        "{messages:?}"
    );
}

#[test]
fn a_new_theme_fades_the_window() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = Bench::new("theme");
    let _ = bench.app.update(Message::Theme(Theme::Dark));
    let start = std::time::Instant::now();
    let _ = bench.app.update(Message::Theme(Theme::Light));
    assert!(
        bench.app.animating(bench.app.now()),
        "frames are asked for the fade"
    );
    let fade = sherlock_ui::motion::THEME_FADE;
    let _ = bench.app.update(Message::Frame(start + fade / 3));
    assert_ne!(color::palette(), &Palette::DARK);
    assert_ne!(color::palette(), &Palette::LIGHT);
    let _ = bench.app.update(Message::Frame(start + fade * 2));
    assert_eq!(color::palette(), &Palette::LIGHT);
    assert_eq!(theme::palette(&theme::window_theme()), &Palette::LIGHT);
    color::set_active(Theme::Dark);
}

/// Captures of the title bar, dark and light, in `target/tmp/evidence-header-<theme>.png`:
/// the badge on the left is the icon of Evidence, not a plain tile (lot Q-13).
#[test]
fn header_shows_the_app_icon() {
    for (which, name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        let mut bench = Bench::new("header");
        bench.app.settle();
        let settings = Settings {
            fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
            default_font: typography::ui(),
            default_text_size: Pixels(typography::ui_size()),
            ..Settings::default()
        };
        let (width, height) = metrics::REFERENCE_WINDOW;
        let mut ui = simulator::Simulator::with_size(settings, (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let full = bench.tmp.path().join("window.png");
        let _ = fs::remove_file(&full);
        assert!(snapshot.matches_image(&full).expect("writing the capture"));
        let written = fs::read_dir(bench.tmp.path())
            .expect("captures")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "png"))
            .expect("capture written");
        let picture = ::image::open(&written).expect("capture").to_rgb8();
        let scale = picture.width() as f32 / width;
        let bar = (metrics::TITLE_BAR_HEIGHT * scale) as u32;
        let header = ::image::imageops::crop_imm(&picture, 0, 0, picture.width(), bar).to_image();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        fs::create_dir_all(&dir).expect("captures folder");
        header
            .save(dir.join(format!("evidence-header-{name}.png")))
            .expect("header capture");

        // The middle of the badge holds the light strokes of the icon on its blue tile.
        let left = metrics::TITLE_BAR_PADDING.0;
        let middle = metrics::TITLE_BAR_HEIGHT / 2.0;
        let quarter = metrics::APP_BADGE / 4.0;
        let (x0, x1) = ((left + quarter) * scale, (left + 3.0 * quarter) * scale);
        let (y0, y1) = ((middle - quarter) * scale, (middle + quarter) * scale);
        let (mut light, mut tile) = (0, 0);
        for y in y0 as u32..y1 as u32 {
            for x in x0 as u32..x1 as u32 {
                let [r, g, b] = picture.get_pixel(x, y).0.map(u16::from);
                light += usize::from(r > 200 && g > 200 && b > 180);
                tile += usize::from(b > r + 40 && b < 160);
            }
        }
        assert!(
            light > 0 && tile > 0,
            "{name}: {light} light, {tile} tile pixels"
        );
    }
}

/// Cost of one frame with 5,000 entries: view, layout, then software rendering. Run with
/// `cargo test --release -p evidence frame_cost -- --ignored --nocapture`.
#[test]
#[ignore = "measurement, not a test"]
fn frame_cost() {
    use std::time::Instant;
    let tmp = TempDir::new("cost");
    let dir = tmp.path().join("grand");
    fs::create_dir_all(&dir).expect("folder");
    for i in 0..5000 {
        fs::write(dir.join(format!("fichier-{i:05}.txt")), "x").expect("write");
    }
    let config = Config {
        home: tmp.path().to_path_buf(),
        start: dir.clone(),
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
    let (mut app, task) = App::new(config);
    drain(&mut app, task);
    app.settle();
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let (width, height) = metrics::REFERENCE_WINDOW;
    {
        let mut warm =
            simulator::Simulator::with_size(settings.clone(), (width, height), app.view());
        let _ = warm.snapshot(&theme::window_theme());
    }
    let mut report = String::new();
    for offset in [0.0, 24.0, 48.0, 4000.0] {
        app.scroll.0 = offset;
        let t0 = Instant::now();
        let view = app.view();
        let t1 = Instant::now();
        let mut ui = simulator::Simulator::with_size(settings.clone(), (width, height), view);
        let t2 = Instant::now();
        let _ = ui.snapshot(&theme::window_theme()).expect("capture");
        let t3 = Instant::now();
        drop(ui);
        let line = format!(
            "offset {offset}: view {:?}, layout {:?}, render {:?}\n",
            t1 - t0,
            t2 - t1,
            t3 - t2
        );
        print!("{line}");
        report.push_str(&line);
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    fs::create_dir_all(&dir).expect("folder");
    fs::write(dir.join("frame_cost.txt"), report).expect("write");
    if false {}
}

#[test]
fn devices_mount_open_unmount_and_eject_through_their_source() {
    use crate::devices::tests::FakeSource;
    use crate::devices::{DeviceKind, Volume};
    use std::sync::{Arc, Mutex};
    let tmp = TempDir::new("devices");
    let volume = |id: &str, name: &str, ejectable| Volume {
        id: id.into(),
        name: name.into(),
        kind: if ejectable {
            DeviceKind::UsbKey
        } else {
            DeviceKind::Internal
        },
        mount_point: None,
        size: 16_000_000_000,
        free: None,
        locked: false,
        ejectable,
    };
    let source = Arc::new(FakeSource {
        volumes: Mutex::new(vec![
            volume("/sda1", "CLE", true),
            volume("/sdb1", "disque occupé", false),
            Volume {
                locked: true,
                ..volume("/sdc1", "Coffre", true)
            },
        ]),
        root: tmp.path().join("media"),
    });
    let config = Config {
        home: tmp.path().to_path_buf(),
        start: tmp.path().to_path_buf(),
        start_trash: false,
        favorites: places::favorites(tmp.path(), None),
        faces: places::faces(tmp.path(), None),
        trash: None,
        measure: None,
        maximized: false,
        devices: Some(source.clone()),
        watch_devices: false,
        xdg: None,
        desktops: Vec::new(),
        locales: Vec::new(),
        thumbnails: None,
        open: None,
        server: None,
    };
    let (app, task) = App::new(config);
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    assert_eq!(bench.app.volumes.len(), 3);

    // A click on an unmounted key mounts it, then opens it.
    bench.send(Message::OpenDevice("/sda1".into()));
    let point = bench.path("media/CLE");
    assert_eq!(bench.app.location, Location::Folder(point.clone()));
    assert!(bench.app.volumes[0].mount_point.is_some());

    // Its menu offers to open it, here or in a new tab (lot E-37), unmount and eject it.
    bench.send(Message::DeviceMenu("/sda1".into()));
    let labels: Vec<_> = bench
        .app
        .menu_items(false)
        .into_iter()
        .filter_map(|item| match item {
            crate::app::MenuItem::Action { label, .. } => Some(label),
            _ => None,
        })
        .collect();
    assert_eq!(
        labels,
        [
            "Ouvrir",
            "Ouvrir dans un nouvel onglet",
            "Démonter",
            "Éjecter"
        ]
    );
    let mounted = bench.app.volumes[0]
        .mount_point
        .clone()
        .map(Location::Folder);
    bench.send(Message::Run(crate::app::Command::OpenInNewTab));
    assert_eq!(bench.app.tab_list().len(), 2);
    assert_eq!(Some(bench.app.location.clone()), mounted);
    bench.send(Message::Run(crate::app::Command::CloseTab));
    bench.send(Message::DeviceMenu("/sda1".into()));
    bench.press(Named::Escape);

    // Ejecting leaves the volume first, then it disappears.
    bench.send(Message::EjectDevice("/sda1".into()));
    assert_eq!(bench.app.location, Location::Folder(bench.path("")));
    assert!(bench.app.volumes.iter().all(|v| v.id != "/sda1"));
    assert_eq!(bench.app.notice.as_ref().map(|n| n.error), Some(false));

    // A locked volume and a busy one each give a short message.
    bench.send(Message::OpenDevice("/sdc1".into()));
    assert!(bench.app.notice.as_ref().is_some_and(|n| n.error));
    bench.send(Message::OpenDevice("/sdb1".into()));
    bench.send(Message::DeviceMenu("/sdb1".into()));
    bench.send(Message::Run(crate::app::Command::DeviceUnmount));
    let notice = bench.app.notice.clone().expect("message");
    assert!(notice.error);
    assert_eq!(notice.text, sherlock_ui::texts::evidence::DEVICE_BUSY);
}

#[test]
fn open_with_lists_installed_applications_and_remembers_a_default() {
    let tmp = TempDir::new("open-with");
    let xdg = mime_apps::Dirs {
        config_home: tmp.path().join("xdg/config"),
        config_dirs: Vec::new(),
        data_home: tmp.path().join("xdg/data"),
        data_dirs: vec![tmp.path().join("xdg/share")],
    };
    let write = |relative: &str, content: &str| {
        let path = tmp.path().join("xdg").join(relative);
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        fs::write(path, content).expect("write");
    };
    write(
        "share/mime/globs2",
        "50:text/plain:*.txt\n50:text/markdown:*.md\n",
    );
    // `true` stands in for the editors: opening runs it and nothing happens.
    for (id, name) in [("kate", "Kate"), ("code", "Visual Studio Code")] {
        write(
            &format!("share/applications/{id}.desktop"),
            &format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec=true %F\nMimeType=text/plain;\n"
            ),
        );
    }
    write(
        "share/applications/viewer.desktop",
        "[Desktop Entry]\nType=Application\nName=Images\nExec=true %U\nMimeType=image/png;\n",
    );
    let project = tmp.path().join("projet");
    fs::create_dir_all(&project).expect("folder");
    fs::write(project.join("notes.txt"), "notes").expect("write");
    fs::write(project.join("readme.md"), "# readme").expect("write");
    let config = Config {
        home: tmp.path().to_path_buf(),
        start: project,
        start_trash: false,
        favorites: places::favorites(tmp.path(), None),
        faces: places::faces(tmp.path(), None),
        trash: None,
        measure: None,
        maximized: false,
        devices: None,
        watch_devices: false,
        xdg: Some(xdg.clone()),
        desktops: Vec::new(),
        locales: Vec::new(),
        thumbnails: None,
        open: None,
        server: None,
    };
    let (app, task) = App::new(config);
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    bench.select("notes.txt");
    bench.key(Key::Named(Named::F10), Modifiers::SHIFT);
    bench.send(Message::Submenu(Some(crate::app::Sub::OpenWith)));
    let names: Vec<&str> = bench
        .app
        .open_with
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names, ["Visual Studio Code", "Kate"]);

    // The "always" switch keeps the menu open; choosing an application then writes it as the
    // default for the type, and the next open uses it.
    bench.send(Message::Run(crate::app::Command::ToggleAlways));
    assert!(bench.app.always && bench.app.menu.is_some());
    bench.send(Message::OpenWithApp("code.desktop".into()));
    let list = fs::read_to_string(xdg.config_home.join("mimeapps.list")).expect("mimeapps.list");
    assert!(
        list.contains("[Default Applications]\ntext/plain=code.desktop;"),
        "{list}"
    );
    let catalog = bench.app.catalog.clone().expect("catalog");
    assert_eq!(
        catalog.default_for("text/plain").map(|a| a.id.as_str()),
        Some("code.desktop")
    );

    // The switch went back off with that choice: opening another type once writes nothing.
    assert!(!bench.app.always);
    bench.select("readme.md");
    bench.key(Key::Named(Named::F10), Modifiers::SHIFT);
    bench.send(Message::Submenu(Some(crate::app::Sub::OpenWith)));
    assert!(!bench.app.always);
    bench.send(Message::OpenWithApp("kate.desktop".into()));
    let after = fs::read_to_string(xdg.config_home.join("mimeapps.list")).expect("mimeapps.list");
    assert_eq!(
        after, list,
        "a choice without the switch must not touch mimeapps.list"
    );
    // Turning the switch on, then closing the menu, turns it off again.
    bench.key(Key::Named(Named::F10), Modifiers::SHIFT);
    bench.send(Message::Submenu(Some(crate::app::Sub::OpenWith)));
    bench.send(Message::Run(crate::app::Command::ToggleAlways));
    assert!(bench.app.always);
    bench.press(Named::Escape);
    assert!(!bench.app.always);

    // « Ouvrir dans un bac à sable » (lot L-19): offered for one file once the sandboxes'
    // command is installed.
    let sandbox = |app: &App| {
        app.submenu_items(crate::app::Sub::OpenWith)
            .iter()
            .any(|item| {
                matches!(
                    item,
                    crate::app::MenuItem::Action {
                        command: crate::app::Command::OpenInSandbox,
                        ..
                    }
                )
            })
    };
    bench.select("notes.txt");
    assert!(!sandbox(&bench.app), "not installed");
    bench.app.sandbox_command = bench.tmp.path().join("sherlockos-sandbox");
    fs::write(&bench.app.sandbox_command, "").expect("write");
    assert!(sandbox(&bench.app));

    // « Autre application… » opens the chooser of every application; Escape closes it.
    bench.select("notes.txt");
    bench.key(Key::Named(Named::F10), Modifiers::SHIFT);
    bench.send(Message::Run(crate::app::Command::ChooseApp));
    assert!(bench.app.chooser.is_some());
    bench.press(Named::Escape);
    assert!(bench.app.chooser.is_none());
}

/// A bench whose `projet` folder also holds `n` text files, `f00.txt` onwards.
fn bench_with_files(name: &str, n: usize) -> Bench {
    let mut bench = Bench::new(name);
    for i in 0..n {
        fs::write(bench.path(&format!("projet/f{i:02}.txt")), "x").expect("write");
    }
    crate::testing::still(bench.tmp.path());
    bench.press(Named::F5);
    bench
}

/// Clicks the named item with these modifiers held.
fn click_with(bench: &mut Bench, name: &str, modifiers: Modifiers) {
    bench.send(Message::Modifiers(modifiers));
    bench.click(name);
    bench.send(Message::Modifiers(Modifiers::empty()));
    // Far enough apart in time: never a double click.
    bench.app.clicks = Default::default();
}

#[test]
fn shift_and_ctrl_clicks_select_ranges_from_the_anchor() {
    let mut bench = bench_with_files("ranges", 6);
    click_with(&mut bench, "f01.txt", Modifiers::empty());
    click_with(&mut bench, "f04.txt", Modifiers::SHIFT);
    assert_eq!(
        bench.selected(),
        ["f01.txt", "f02.txt", "f03.txt", "f04.txt"]
    );
    // A second Shift+click starts from the same anchor.
    click_with(&mut bench, "a.txt", Modifiers::SHIFT);
    assert_eq!(bench.selected(), ["a.txt", "f00.txt", "f01.txt"]);
    // Ctrl+click adds an item and moves the anchor; Ctrl+Shift+click adds a range.
    click_with(&mut bench, "f03.txt", Modifiers::CTRL);
    click_with(&mut bench, "f05.txt", Modifiers::CTRL | Modifiers::SHIFT);
    assert_eq!(
        bench.selected(),
        [
            "a.txt", "f00.txt", "f01.txt", "f03.txt", "f04.txt", "f05.txt"
        ]
    );
    // Ctrl+click removes; a plain click selects one item again.
    click_with(&mut bench, "f00.txt", Modifiers::CTRL);
    assert!(!bench.selected().contains(&"f00.txt"));
    click_with(&mut bench, "src", Modifiers::empty());
    assert_eq!(bench.selected(), ["src"]);
    // A double click still opens, after ranges.
    bench.click("src");
    bench.click("src");
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src"))
    );
}

#[test]
fn shift_and_arrows_extend_the_selection_and_escape_clears_it() {
    let mut bench = bench_with_files("arrows", 4);
    bench.select("f00.txt");
    bench.key(Key::Named(Named::ArrowDown), Modifiers::SHIFT);
    bench.key(Key::Named(Named::ArrowDown), Modifiers::SHIFT);
    assert_eq!(bench.selected(), ["f00.txt", "f01.txt", "f02.txt"]);
    bench.key(Key::Named(Named::ArrowUp), Modifiers::SHIFT);
    assert_eq!(bench.selected(), ["f00.txt", "f01.txt"]);
    bench.key(Key::Named(Named::Home), Modifiers::SHIFT);
    assert_eq!(bench.selected(), ["src", "a.txt", "f00.txt"]);
    // The preview shows nothing for several items; Delete trashes them all.
    assert!(bench.app.single().is_none());
    bench.ctrl("a");
    assert_eq!(bench.selected().len(), 6);
    bench.press(Named::Escape);
    assert!(bench.selected().is_empty());
    bench.select("f02.txt");
    bench.key(Key::Named(Named::End), Modifiers::SHIFT);
    bench.press(Named::Delete);
    assert_eq!(bench.names(), ["src", "a.txt", "f00.txt", "f01.txt"]);
    // F2 on several items renames the one under the cursor, alone.
    bench.select("f00.txt");
    bench.key(Key::Named(Named::ArrowDown), Modifiers::SHIFT);
    bench.press(Named::F2);
    assert_eq!(bench.selected(), ["f01.txt"]);
    assert_eq!(
        bench.app.renaming.as_ref().map(|(_, n)| n.as_str()),
        Some("f01.txt")
    );
}

#[test]
fn a_lasso_on_the_background_selects_rows_and_scrolls_at_the_edge() {
    let mut bench = bench_with_files("lasso", 40);
    bench.app.settle();
    let origin = |x: f32, y: f32| {
        iced::Point::new(
            metrics::SIDEBAR_WIDTH + metrics::LIST_PADDING + x,
            metrics::TITLE_BAR_HEIGHT
                + metrics::TOOLBAR_HEIGHT
                + metrics::LIST_HEADER_HEIGHT
                + 3.0 * metrics::BORDER_WIDTH
                + y,
        )
    };
    let row = metrics::LIST_ROW_HEIGHT;
    // Pressed beside row 1, dragged down to row 3: rows 1 to 3.
    bench.send(Message::Cursor(origin(600.0, row * 1.5)));
    bench.send(Message::Blank);
    bench.send(Message::Cursor(origin(601.0, row * 1.5 + 2.0)));
    assert!(bench.selected().is_empty(), "a slip is not a lasso yet");
    bench.send(Message::Cursor(origin(400.0, row * 3.5)));
    assert_eq!(bench.selected(), ["a.txt", "f00.txt", "f01.txt"]);
    // Back up: the selection follows the rectangle.
    bench.send(Message::Cursor(origin(400.0, row * 2.2)));
    assert_eq!(bench.selected(), ["a.txt", "f00.txt"]);
    // Held near the bottom edge, the listing scrolls at each frame, and the lasso goes on
    // with it.
    let bottom = bench.app.size.height - metrics::STATUS_BAR_HEIGHT - 12.0;
    bench.send(Message::Cursor(iced::Point::new(500.0, bottom)));
    assert!(
        bench.app.animating(bench.app.now()),
        "frames for the scroll"
    );
    let before = bench.selected().len();
    bench.send(Message::Scrolled(row * 3.0, bench.app.scroll.1));
    assert!(bench.selected().len() > before);
    bench.send(Message::Released);
    assert!(bench.app.lasso.is_none());
    assert!(
        !bench.app.animating(bench.app.now()),
        "no frame once released"
    );
    // With Ctrl held, a new lasso adds to the selection.
    let kept = bench.selected().len();
    bench.send(Message::Scrolled(0.0, bench.app.scroll.1));
    bench.send(Message::Modifiers(Modifiers::CTRL));
    bench.send(Message::Cursor(origin(600.0, row * 0.5)));
    bench.send(Message::Blank);
    bench.send(Message::Cursor(origin(600.0, row * 0.6 + 10.0)));
    bench.send(Message::Released);
    assert_eq!(bench.selected().len(), kept + 1);
    // Without, a press on the background clears it.
    bench.send(Message::Modifiers(Modifiers::empty()));
    bench.send(Message::Blank);
    bench.send(Message::Released);
    assert!(bench.selected().is_empty());
    // A press on a row, on its name or past it, starts none (lot E-21).
    for x in [40.0, 600.0] {
        bench.app.clicks = Default::default();
        bench.send(Message::Cursor(origin(x, row * 1.5)));
        bench.send(Message::Click(1));
        bench.send(Message::Cursor(origin(x, row * 3.5)));
        assert!(bench.app.lasso.is_none(), "no lasso from a row, at {x}");
        bench.send(Message::Released);
        assert_eq!(bench.selected(), ["a.txt"]);
    }
}

/// The names of the files of the last drag sent to the thread, if any.
fn dragged(sent: &std::sync::mpsc::Receiver<crate::dnd::Command>) -> Option<Vec<String>> {
    sent.try_iter()
        .filter_map(|command| match command {
            crate::dnd::Command::Drag(paths, _) => Some(paths),
            _ => None,
        })
        .last()
        .map(|paths| {
            paths
                .iter()
                .filter_map(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .collect()
        })
}

/// Presses the item `index` at `from`, with `modifiers` held, and moves to `to`, without
/// letting go.
fn press_and_move(
    bench: &mut Bench,
    index: usize,
    modifiers: Modifiers,
    from: iced::Point,
    to: iced::Point,
) {
    bench.app.clicks = Default::default();
    bench.send(Message::Modifiers(modifiers));
    bench.send(Message::Cursor(from));
    bench.send(Message::Click(index));
    bench.send(Message::Cursor(to));
}

/// Lets go after a drag: the thread says it ended.
fn let_go(bench: &mut Bench) {
    bench.send(Message::Released);
    bench.send(Message::Dnd(crate::dnd::Event::DragEnded(false)));
    bench.send(Message::Modifiers(Modifiers::empty()));
}

/// Lot E-21, the author's report: a press on an item, anywhere on its row or tile, then a move
/// past the threshold takes it (its selection whole if it is part of one, it alone if not),
/// never a lasso, which starts on the background only, as in the Finder and the Explorer; Ctrl
/// and Shift keep their meaning. Before, a press past the end of the name (estimated from its
/// number of letters) started a lasso, which selected the rows instead of taking them.
#[test]
fn a_press_on_an_item_takes_it_and_the_background_lassoes() {
    use crate::app::ViewMode;
    let mut bench = bench_with_files("take", 8);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    bench.app.settle();
    let sent = bench.app.dnd_for_tests();
    let (x0, y0) = row_point(0);
    let at =
        |x: f32, index: f32| iced::Point::new(x0 - 40.0 + x, y0 + metrics::LIST_ROW_HEIGHT * index);
    let none = Modifiers::empty();
    // ["src", "a.txt", "f00.txt", "f01.txt", "f02.txt", "f03.txt", …]
    // Past the name, in the date's column: the row is taken, not lassoed.
    press_and_move(&mut bench, 1, none, at(600.0, 1.0), at(600.0, 3.0));
    assert!(bench.app.lasso.is_none());
    assert_eq!(dragged(&sent), Some(vec!["a.txt".to_owned()]));
    assert_eq!(bench.selected(), ["a.txt"]);
    let_go(&mut bench);
    // On the name, the same.
    press_and_move(&mut bench, 1, none, at(60.0, 1.0), at(60.0, 4.0));
    assert_eq!(dragged(&sent), Some(vec!["a.txt".to_owned()]));
    let_go(&mut bench);
    // A slip under the threshold is a click: nothing dragged.
    press_and_move(&mut bench, 1, none, at(60.0, 1.0), at(62.0, 1.05));
    assert_eq!(dragged(&sent), None);
    bench.send(Message::Released);

    // Three selected: a press on one of them carries the three.
    click_with(&mut bench, "f00.txt", none);
    click_with(&mut bench, "f02.txt", Modifiers::SHIFT);
    press_and_move(&mut bench, 3, none, at(500.0, 3.0), at(500.0, 6.0));
    assert_eq!(
        dragged(&sent),
        Some(vec!["f00.txt".into(), "f01.txt".into(), "f02.txt".into()])
    );
    assert_eq!(bench.selected(), ["f00.txt", "f01.txt", "f02.txt"]);
    let_go(&mut bench);
    // Pressed on one of them and let go without a move: it alone, on the release.
    press_and_move(&mut bench, 3, none, at(500.0, 3.0), at(500.0, 3.0));
    assert_eq!(bench.selected().len(), 3, "kept until the release");
    let_go(&mut bench);
    assert_eq!(bench.selected(), ["f01.txt"]);
    // An item outside the selection is taken alone.
    click_with(&mut bench, "f00.txt", Modifiers::SHIFT);
    press_and_move(&mut bench, 5, none, at(500.0, 5.0), at(500.0, 2.0));
    assert_eq!(dragged(&sent), Some(vec!["f03.txt".to_owned()]));
    assert_eq!(bench.selected(), ["f03.txt"]);
    let_go(&mut bench);

    // Ctrl: on a selected item, the selection is dragged whole, or the item taken out on the
    // release; on another, it joins the selection, which is dragged.
    click_with(&mut bench, "f00.txt", none);
    click_with(&mut bench, "f02.txt", Modifiers::SHIFT);
    press_and_move(
        &mut bench,
        3,
        Modifiers::CTRL,
        at(300.0, 3.0),
        at(300.0, 8.0),
    );
    assert_eq!(dragged(&sent).map(|d| d.len()), Some(3));
    let_go(&mut bench);
    press_and_move(
        &mut bench,
        3,
        Modifiers::CTRL,
        at(300.0, 3.0),
        at(300.0, 3.0),
    );
    let_go(&mut bench);
    assert_eq!(bench.selected(), ["f00.txt", "f02.txt"]);
    press_and_move(
        &mut bench,
        6,
        Modifiers::CTRL,
        at(300.0, 6.0),
        at(300.0, 1.0),
    );
    assert_eq!(
        dragged(&sent),
        Some(vec!["f00.txt".into(), "f02.txt".into(), "f04.txt".into()])
    );
    let_go(&mut bench);
    // Shift: the range from the anchor, dragged.
    click_with(&mut bench, "a.txt", none);
    press_and_move(
        &mut bench,
        3,
        Modifiers::SHIFT,
        at(300.0, 3.0),
        at(300.0, 7.0),
    );
    assert_eq!(
        dragged(&sent),
        Some(vec!["a.txt".into(), "f00.txt".into(), "f01.txt".into()])
    );
    let_go(&mut bench);

    // The background under the rows: a lasso, no drag.
    bench.send(Message::Cursor(at(300.0, 12.0)));
    bench.send(Message::Blank);
    bench.send(Message::Cursor(at(320.0, 8.0)));
    assert!(bench.app.lasso.is_some());
    assert_eq!(bench.selected(), ["f06.txt", "f07.txt"]);
    bench.send(Message::Released);
    assert_eq!(dragged(&sent), None);

    // The grid: a tile is taken, the gap between two tiles lassoes.
    bench.ctrl("1");
    assert_eq!(bench.app.view_mode, ViewMode::Icons);
    bench.app.settle();
    press_and_move(&mut bench, 2, none, at(20.0, 0.0), at(20.0, 4.0));
    assert!(bench.app.lasso.is_none());
    assert_eq!(dragged(&sent), Some(vec!["f00.txt".to_owned()]));
    let_go(&mut bench);
    bench.send(Message::Blank);
    bench.send(Message::Cursor(at(400.0, 0.0)));
    assert!(
        bench.app.lasso.is_some(),
        "the background of the grid lassoes"
    );
    bench.send(Message::Released);
    assert_eq!(dragged(&sent), None);

    // The columns: a line of the folder shown is taken.
    bench.ctrl("3");
    assert_eq!(bench.app.view_mode, ViewMode::Columns);
    bench.app.settle();
    press_and_move(&mut bench, 4, none, at(900.0, 4.0), at(900.0, 7.0));
    assert!(bench.app.lasso.is_none());
    assert_eq!(dragged(&sent), Some(vec!["f02.txt".to_owned()]));
    let_go(&mut bench);
}

/// Lot E-21: without a drag and drop thread (under X11), a press on an item and a move select
/// it and nothing else; before, past the name, it lassoed the rows.
#[test]
fn without_drag_and_drop_a_press_on_an_item_never_lassoes() {
    let mut bench = bench_with_files("take-x11", 4);
    bench.app.settle();
    let (x0, y0) = row_point(1);
    let from = iced::Point::new(x0 + 560.0, y0);
    let to = iced::Point::new(x0 + 560.0, y0 + 3.0 * metrics::LIST_ROW_HEIGHT);
    press_and_move(&mut bench, 1, Modifiers::empty(), from, to);
    assert!(bench.app.lasso.is_none());
    bench.send(Message::Released);
    assert_eq!(bench.selected(), ["a.txt"]);
}

/// Captures of a selection of two runs, dark and light, in
/// `target/tmp/evidence-selection-<theme>.png`: each run is one block, rounded at its two
/// ends only, with no seam between its rows.
#[test]
fn following_selected_rows_form_one_block() {
    for (which, name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        let mut bench = bench_with_files("runs", 6);
        click_with(&mut bench, "a.txt", Modifiers::empty());
        click_with(&mut bench, "f01.txt", Modifiers::SHIFT);
        click_with(&mut bench, "f03.txt", Modifiers::CTRL);
        click_with(&mut bench, "f04.txt", Modifiers::CTRL);
        assert_eq!(bench.app.selection.runs().len(), 2);
        bench.app.settle();
        let settings = Settings {
            fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
            default_font: typography::ui(),
            default_text_size: Pixels(typography::ui_size()),
            ..Settings::default()
        };
        let (width, height) = metrics::REFERENCE_WINDOW;
        let mut ui = simulator::Simulator::with_size(settings, (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        fs::create_dir_all(&dir).expect("captures folder");
        let base = dir.join(format!("evidence-selection-{name}.png"));
        let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
        let written = base.with_file_name(format!("evidence-selection-{name}-{renderer}.png"));
        let _ = fs::remove_file(&written);
        assert!(snapshot.matches_image(&base).expect("writing the capture"));
        println!("capture: {}", written.display());

        let picture = ::image::open(&written).expect("capture").to_rgb8();
        let scale = picture.width() as f32 / width;
        let top = metrics::TITLE_BAR_HEIGHT
            + metrics::TOOLBAR_HEIGHT
            + metrics::LIST_HEADER_HEIGHT
            + 3.0 * metrics::BORDER_WIDTH
            + metrics::LIST_TOP_GAP;
        let left = metrics::SIDEBAR_WIDTH + metrics::BORDER_WIDTH + metrics::LIST_PADDING;
        let row = metrics::LIST_ROW_HEIGHT;
        let pixel = |x: f32, y: f32| *picture.get_pixel((x * scale) as u32, (y * scale) as u32);
        // Blank, away from any text: between the names and the dates.
        let x = left + 200.0;
        let background = pixel(x, top + 0.5 * row);
        let selected = pixel(x, top + 1.5 * row);
        assert_ne!(background, selected, "{name}: the selection shows");
        // Rows 1 and 2 (a.txt, f00.txt) are one block: the boundary between them is selected.
        assert_eq!(
            pixel(x, top + 2.0 * row),
            selected,
            "{name}: a seam in the run"
        );
        // The block's corners are rounded at its ends only: the very corner of its first row
        // is background, the corner where two of its rows meet is filled.
        let corner = left + 0.5;
        assert_eq!(
            pixel(corner, top + row + 0.5),
            background,
            "{name}: top corner"
        );
        assert_eq!(
            pixel(corner, top + 2.0 * row),
            selected,
            "{name}: middle corner"
        );
        // Row 4 (f02.txt) is not selected: two blocks, not one.
        assert_eq!(pixel(x, top + 4.5 * row), background, "{name}: rows apart");
        assert_eq!(pixel(x, top + 5.5 * row), selected, "{name}: second block");
    }
}

/// The labels of menu entries, `-` before a greyed one; submenus by their label.
fn menu_labels(items: &[crate::app::MenuItem]) -> Vec<String> {
    use crate::app::{MenuItem, Sub};
    use sherlock_ui::evidence as more;
    use sherlock_ui::texts::evidence as t;
    items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action { label, .. } => Some((*label).to_owned()),
            MenuItem::Disabled(label) => Some(format!("-{label}")),
            MenuItem::Submenu(Sub::OpenWith) => Some(t::OPEN_WITH.get().to_owned()),
            MenuItem::Submenu(Sub::AskSherlock) => Some(t::ASK_SHERLOCK.get().to_owned()),
            MenuItem::Submenu(Sub::SortBy) => Some(more::SORT_BY.get().to_owned()),
            MenuItem::Submenu(Sub::View) => Some(more::VIEW.get().to_owned()),
            MenuItem::Submenu(Sub::GroupBy) => Some(t::GROUP_BY.get().to_owned()),
            MenuItem::Tags(_) => Some(t::TAGS.get().to_owned()),
            MenuItem::App(_) | MenuItem::Separator => None,
        })
        .collect()
}

/// The entries of the open menu, or of its open submenu.
fn open_menu(bench: &Bench) -> Vec<String> {
    let menu = bench.app.menu.clone().expect("menu open");
    match menu.submenu {
        Some(sub) => menu_labels(&bench.app.submenu_items(sub)),
        None => menu_labels(&bench.app.menu_items(menu.on_selection)),
    }
}

#[test]
fn the_menu_offers_what_fits_its_target() {
    let mut bench = bench_with_files("menu-target", 2);
    bench.select("a.txt");
    bench.key(Key::Named(Named::ContextMenu), Modifiers::empty());
    let on_item = [
        "Ouvrir",
        "Ouvrir avec",
        "Demander à Sherlock",
        "Copier",
        "Couper",
        "-Coller",
        "Renommer",
        "Dupliquer",
        "Compresser",
        "Copier le chemin",
        "Propriétés",
        "Étiquettes",
        "Mettre à la Corbeille",
    ];
    assert_eq!(open_menu(&bench), on_item);
    // The keyboard passes over greyed entries.
    let items = bench.app.menu_items(true);
    for _ in 0..items.len() * 2 {
        bench.press(Named::ArrowDown);
        let lit = bench.app.menu.as_ref().and_then(|m| m.highlight);
        let lit = lit.and_then(|i| items.get(i)).expect("an entry is lit");
        assert!(!matches!(lit, crate::app::MenuItem::Disabled(_)), "{lit:?}");
    }
    bench.press(Named::Escape);
    // Something copied: « Coller » answers. Several items: the same menu.
    bench.ctrl("c");
    bench.ctrl("a");
    bench.send(Message::RightClick(Some(1)));
    assert!(bench.app.menu.as_ref().is_some_and(|m| m.on_selection));
    assert_eq!(
        bench.selected().len(),
        4,
        "a right click inside keeps the selection"
    );
    assert!(open_menu(&bench).contains(&"Coller".to_owned()));
    bench.press(Named::Escape);
    // On the background.
    bench.send(Message::RightClick(None));
    assert_eq!(
        open_menu(&bench),
        [
            "Nouveau dossier",
            "Coller",
            "Fichiers cachés",
            "Trier par",
            "Vue"
        ]
    );
}

/// Lot A-32: « Demander à Sherlock » offers what fits the selection, and an entry writes a
/// request naming the paths in the field of his panel beside the files (lot SH-10), nothing
/// more.
#[test]
fn ask_sherlock_names_the_selection_in_his_panel() {
    use crate::app::{Command, Sub};
    let mut bench = Bench::new("ask-sherlock");
    fs::write(bench.path("projet/rapport.pdf"), "x").expect("write");
    fs::write(bench.path("projet/photo.jpg"), "x").expect("write");
    bench.press(Named::F5);
    bench.select("rapport.pdf");
    bench.key(Key::Named(Named::ContextMenu), Modifiers::empty());
    bench.send(Message::Submenu(Some(Sub::AskSherlock)));
    assert_eq!(
        open_menu(&bench),
        [
            "Expliquer ce fichier",
            "Résumer",
            "Renommer la sélection",
            "Convertir…",
            "Trouver les doublons"
        ]
    );
    bench.press(Named::Escape);
    bench.select("photo.jpg");
    bench.key(Key::Named(Named::ContextMenu), Modifiers::empty());
    bench.send(Message::Submenu(Some(Sub::AskSherlock)));
    assert!(
        !open_menu(&bench).contains(&"Résumer".to_owned()),
        "not a document"
    );
    // The entry opens Sherlock's panel beside the files, its request written in the field
    // for the selection, not sent (lot SH-10).
    bench.send(Message::Run(Command::AskSherlock(
        sherlock_ui::ask::About::Convert,
    )));
    assert!(bench.app.menu.is_none(), "the menu closes");
    let panel = bench.app.sherlock_panel.as_ref().expect("the panel opens");
    let photo = bench.path("projet/photo.jpg");
    assert!(
        panel.field.contains(&format!("« {} »", photo.display())),
        "{}",
        panel.field
    );
    assert_eq!(panel.about, [photo]);
    assert!(panel.id.is_none() && !panel.sending, "nothing sent");
}

/// Lot SH-10: Sherlock's panel beside the files, on a conversations' service answered by a
/// fake `sherlockd` (never the real one nor Claude Code). Ctrl + Maj + S opens it on the
/// selection; a quick action writes its request in the field; sent, the files go attached and
/// the conversation is drawn in the panel. Captures, dark and light, at 1366 × 768:
/// `target/tmp/evidence-sherlock-{dark,light}-1366`.
#[test]
fn sherlock_s_panel_asks_about_the_selection_and_shows_his_answer() {
    use crate::sherlock::Msg;
    use sherlock_conversations::service::{self, Service};
    let mut bench = Bench::new("sherlock-panel");
    fs::write(bench.path("projet/rapport.pdf"), "x").expect("write");
    fs::write(bench.path("projet/notes.md"), "# Notes").expect("write");
    // The captures hold still: a fixed day of another year (lot E-31).
    let fixed = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_741_000_000);
    for item in [
        "projet/a.txt",
        "projet/src",
        "projet/rapport.pdf",
        "projet/notes.md",
    ] {
        fs::File::open(bench.path(item))
            .and_then(|f| f.set_times(fs::FileTimes::new().set_modified(fixed)))
            .expect("dates");
    }
    bench.press(Named::F5);
    // The service, in a folder of its own, its `sherlockd` a script.
    let dir = bench.path("service");
    fs::create_dir_all(dir.join("run")).expect("folders");
    let fake = dir.join("sherlockd");
    fs::write(
        &fake,
        "#!/bin/sh\ncat > /dev/null\n\
         echo '{\"event\":\"answer\",\"text\":\"Le rapport fait une page : un brouillon.\"}'\n",
    )
    .expect("script");
    let made = std::process::Command::new("chmod")
        .arg("+x")
        .arg(&fake)
        .status()
        .expect("chmod");
    assert!(made.success());
    let data = dir.join("data/sherlock");
    let store = sherlock_conversations::Store::open(&data).expect("store");
    let listening = service::listen(&dir.join("run"))
        .expect("listen")
        .expect("a socket");
    let projects = sherlock_conversations::projects::Projects::open(&data).expect("projects");
    let served = Service::new(store, fake).with_projects(projects);
    std::thread::spawn(move || served.serve(&listening.listener));
    let client = sherlock_conversations::client::Client::new(&service::socket(&dir.join("run")));
    bench.app.sherlock_client = Some(client.clone());

    // Ctrl + Maj + S on the selection: the panel says what it is about.
    bench.select("rapport.pdf");
    bench.key(
        Key::Character("S".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    let report = bench.path("projet/rapport.pdf");
    let panel = bench.app.sherlock_panel.as_ref().expect("the panel opens");
    assert_eq!(panel.about, std::slice::from_ref(&report));
    // « Résumer »: its request in the field, nothing sent.
    bench.send(Message::Sherlock(Msg::Quick(
        sherlock_ui::ask::About::Summarize,
    )));
    let panel = bench.app.sherlock_panel.as_ref().expect("panel");
    assert!(panel.field.contains(&report.display().to_string()));
    assert!(panel.id.is_none());
    // The request read and changed before it leaves (the captures without the temporary
    // folder's name, which changes at each run).
    bench.send(Message::Sherlock(Msg::Input(
        "Résume ce rapport en trois lignes.".into(),
    )));
    // Sent: a conversation of the service, the file attached.
    bench.send(Message::Sherlock(Msg::Submit));
    let panel = bench.app.sherlock_panel.as_ref().expect("panel");
    assert!(panel.failed.is_none(), "{:?}", panel.failed);
    let id = panel.id.clone().expect("a conversation");
    assert!(panel.field.is_empty());
    // Once he answered, the conversation as the panel's subscription follows it.
    let end = client
        .follow(&id)
        .expect("follow")
        .find(|e| e["event"] == "answer" || e["event"] == "failed");
    assert_eq!(end.expect("an end")["event"], "answer");
    let events: Vec<serde_json::Value> = client
        .follow(&id)
        .expect("follow")
        .take_while(|e| e["event"] != "live")
        .collect();
    for event in events {
        bench.send(Message::Sherlock(Msg::Event(event)));
    }
    let panel = bench.app.sherlock_panel.as_ref().expect("panel");
    assert_eq!(panel.thread.attached, [report.display().to_string()]);
    assert!(
        panel.thread.parts.iter().any(|p| matches!(
            p,
            sherlock_app::thread::Part::Said(said) if said.contains("brouillon")
        )),
        "{:?}",
        panel.thread.parts
    );
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
        bench.app.settle();
        let _ = capture_at(
            &bench.app,
            &format!("evidence-sherlock-{theme}-1366"),
            (1366.0, 768.0),
        );
    }
    // Ctrl + Maj + S again: closed.
    bench.key(
        Key::Character("S".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert!(bench.app.sherlock_panel.is_none());
}

/// Lot SH-11: a sentence in the search, sent by Enter, becomes the search's own tokens, the
/// words left the name searched; « Chercher tel quel » takes it back. A name alone stays as
/// typed. Captures, dark and light, at 1366 × 768 and 720 × 460:
/// `target/tmp/evidence-sentence-{dark,light}-{1366,720}`.
#[test]
fn a_sentence_in_the_search_becomes_its_tokens() {
    use crate::filter::{KindFilter, Scope};
    let mut bench = Bench::new("sentence");
    fs::create_dir_all(bench.path("projet/src/2024")).expect("folder");
    for name in ["vacances-plage.jpg", "vacances.txt", "bureau.png"] {
        fs::write(bench.path(&format!("projet/{name}")), "x").expect("write");
    }
    fs::write(bench.path("projet/src/2024/vacances-ski.jpg"), "x").expect("write");
    let fixed = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_741_000_000);
    for item in [
        "projet/a.txt",
        "projet/src",
        "projet/vacances-plage.jpg",
        "projet/vacances.txt",
        "projet/bureau.png",
        "projet/src/2024",
        "projet/src/2024/vacances-ski.jpg",
    ] {
        fs::File::open(bench.path(item))
            .and_then(|f| f.set_times(fs::FileTimes::new().set_modified(fixed)))
            .expect("dates");
    }
    bench.press(Named::F5);
    // A name alone: searched as typed.
    bench.ctrl("f");
    bench.send(Message::Search("vacances".into()));
    bench.send(Message::SearchSubmit);
    assert!(bench.app.understood.is_none());
    assert_eq!(bench.app.search, "vacances");
    // A sentence: its tokens, the name left.
    bench.send(Message::Search("les photos de vacances partout".into()));
    bench.send(Message::SearchSubmit);
    assert_eq!(bench.app.search, "vacances");
    assert_eq!(
        bench.app.filters.kinds,
        std::collections::BTreeSet::from([KindFilter::Image])
    );
    assert_eq!(bench.app.filters.scope, Scope::Subfolders);
    let mut names = bench
        .names()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["vacances-plage.jpg", "vacances-ski.jpg"]);
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let _ = capture_at(
                &bench.app,
                &format!("evidence-sentence-{theme}-{}", size.0),
                size,
            );
        }
    }
    // Back as typed: the sentence, the tokens as they were.
    bench.send(Message::SearchAsTyped);
    assert_eq!(bench.app.search, "les photos de vacances partout");
    assert!(!bench.app.filters.any());
    assert_eq!(bench.app.filters.scope, Scope::Folder);
    assert!(bench.app.understood.is_none());
}

#[test]
fn the_background_menu_sorts_and_shows_the_views() {
    use crate::app::{MenuItem, Sub};
    let mut bench = bench_with_files("menu-sort", 2);
    fs::write(bench.path("projet/f00.txt"), "a longer content").expect("write");
    bench.press(Named::F5);
    bench.send(Message::RightClick(None));
    // Down to « Trier par », then Right opens it, its first entry lit.
    while bench.app.menu.as_ref().and_then(|m| m.highlight)
        != bench
            .app
            .menu_items(false)
            .iter()
            .position(|i| *i == MenuItem::Submenu(Sub::SortBy))
    {
        bench.press(Named::ArrowDown);
    }
    bench.press(Named::ArrowRight);
    assert_eq!(
        open_menu(&bench),
        ["Nom", "Modifié", "Taille", "Type", "Git"]
    );
    let checked = |bench: &Bench| {
        bench
            .app
            .submenu_items(Sub::SortBy)
            .iter()
            .position(|i| matches!(i, MenuItem::Action { checked: true, .. }))
    };
    assert_eq!(checked(&bench), Some(0), "by name");
    bench.press(Named::ArrowDown);
    bench.press(Named::ArrowDown);
    bench.press(Named::Enter);
    assert!(bench.app.menu.is_none());
    assert_eq!(bench.app.sort.column, crate::listing::Column::Size);
    assert_eq!(checked(&bench), Some(2));
    // Folders first, then the smallest file first.
    assert_eq!(bench.names(), ["src", "f01.txt", "a.txt", "f00.txt"]);
    // The views (lot E-13), as the toolbar's buttons.
    bench.send(Message::RightClick(None));
    bench.send(Message::Submenu(Some(Sub::View)));
    // Then the widths of the columns (lot E-46).
    assert_eq!(
        open_menu(&bench),
        [
            "Icônes",
            "Liste",
            "Colonnes",
            "Galerie",
            "Ajuster la largeur des colonnes",
            "Largeur des colonnes par défaut"
        ]
    );
}

#[test]
fn a_right_click_with_the_menu_open_opens_it_on_the_new_target() {
    let mut bench = Bench::new("menu-reopen");
    bench.select("a.txt");
    bench.key(Key::Named(Named::ContextMenu), Modifiers::empty());
    // Over the first row, src.
    let row = |i: f32| {
        iced::Point::new(
            metrics::SIDEBAR_WIDTH + 100.0,
            metrics::TITLE_BAR_HEIGHT
                + metrics::TOOLBAR_HEIGHT
                + metrics::LIST_HEADER_HEIGHT
                + 3.0 * metrics::BORDER_WIDTH
                + metrics::LIST_TOP_GAP
                + (i + 0.5) * metrics::LIST_ROW_HEIGHT,
        )
    };
    bench.send(Message::Cursor(row(0.0)));
    bench.send(Message::Reopen);
    let menu = bench.app.menu.clone().expect("open again");
    assert!(menu.on_selection);
    assert_eq!(bench.selected(), ["src"]);
    assert!((menu.at.y - row(0.0).y).abs() < 1.0, "where the pointer is");
    // Below the rows: the menu of the background.
    bench.send(Message::Cursor(row(5.0)));
    bench.send(Message::Reopen);
    assert!(bench.app.menu.as_ref().is_some_and(|m| !m.on_selection));
    // Over the sidebar: it only closes.
    bench.send(Message::Cursor(iced::Point::new(40.0, 200.0)));
    bench.send(Message::Reopen);
    assert!(bench.app.menu.is_none());
}

#[test]
fn the_menu_unfolds_and_folds_back() {
    let mut bench = Bench::new("menu-motion");
    bench.app.settle();
    bench.select("a.txt");
    bench.key(Key::Named(Named::ContextMenu), Modifiers::empty());
    let now = bench.app.now();
    assert!(bench.app.animating(now), "frames while it unfolds");
    assert!(bench.app.menu_motion.opacity(now) < 1.0);
    bench.press(Named::Escape);
    assert!(bench.app.menu.is_none());
    assert!(bench.app.closing.is_some(), "drawn while it folds back");
    std::thread::sleep(sherlock_ui::panels::OPEN_FADE + Duration::from_millis(30));
    bench.send(Message::Frame(std::time::Instant::now()));
    assert!(bench.app.closing.is_none());
    let now = bench.app.now();
    assert!(!bench.app.menu_motion.running(now), "no frame at rest");
}

/// Renders the window, writes `target/tmp/<name>-<renderer>.png`, returns the picture and its
/// scale.
fn capture(app: &App, name: &str) -> (::image::RgbImage, f32) {
    capture_at(app, name, metrics::REFERENCE_WINDOW)
}

/// Refuses a capture whose listing holds an item dated of the run: its row would read
/// « aujourd'hui, 14:07 », and no two runs would draw the same picture. The scenario dates
/// what it writes with `testing::still` before the application reads it.
fn still_or_stop(app: &App, name: &str) {
    let side = app.side.as_ref().map_or(&[][..], |side| &side.entries);
    for entries in [&app.entries[..], side] {
        if let Some(item) = crate::testing::dated_of_the_run(entries) {
            panic!(
                "the capture {name} lists « {item} », dated of the run: date the items with \
                 testing::still before the application reads them"
            );
        }
    }
}

/// `capture` in a window of `size`.
pub(crate) fn capture_at(app: &App, name: &str, size: (f32, f32)) -> (::image::RgbImage, f32) {
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    still_or_stop(app, name);
    let (width, height) = size;
    let mut ui = simulator::Simulator::with_size(settings, (width, height), app.view());
    let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    fs::create_dir_all(&dir).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    let written = dir.join(format!("{name}-{renderer}.png"));
    let _ = fs::remove_file(&written);
    assert!(
        snapshot
            .matches_image(dir.join(format!("{name}.png")))
            .expect("writing the capture")
    );
    println!("capture: {}", written.display());
    let picture = ::image::open(&written).expect("capture").to_rgb8();
    let scale = picture.width() as f32 / width;
    (picture, scale)
}

/// Captures of the menu on several items and on the background with « Trier par » open, dark
/// and light, in `target/tmp/evidence-menu-*.png`, and of the menu while it unfolds.
#[test]
fn menu_captures() {
    use crate::app::Sub;
    for (which, name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        let mut bench = bench_with_files("menu-capture", 4);
        click_with(&mut bench, "a.txt", Modifiers::empty());
        click_with(&mut bench, "f01.txt", Modifiers::SHIFT);
        bench.ctrl("c");
        bench.send(Message::Cursor(iced::Point::new(520.0, 230.0)));
        bench.send(Message::RightClick(Some(2)));
        bench.app.settle();
        let (picture, scale) = capture(&bench.app, &format!("evidence-menu-selection-{name}"));
        let menu = bench.app.menu.clone().expect("menu open");
        // The menu is drawn where it was opened, on its glass.
        let inside = picture.get_pixel(
            ((menu.at.x + 20.0) * scale) as u32,
            ((menu.at.y + 15.0) * scale) as u32,
        );
        let outside = picture.get_pixel(
            ((menu.at.x - 30.0) * scale) as u32,
            ((menu.at.y + 300.0) * scale) as u32,
        );
        assert_ne!(inside, outside, "{name}: the menu shows");

        bench.press(Named::Escape);
        bench.send(Message::Cursor(iced::Point::new(700.0, 480.0)));
        bench.send(Message::RightClick(None));
        bench.send(Message::Submenu(Some(Sub::SortBy)));
        bench.app.settle();
        capture(&bench.app, &format!("evidence-menu-background-{name}"));
    }
    // Halfway through unfolding, in the software renderer: drawn whole, faded, never the black
    // block a misdrawn shadow once left (see Animations).
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = bench_with_files("menu-opening", 4);
    bench.send(Message::Cursor(iced::Point::new(520.0, 230.0)));
    bench.send(Message::RightClick(Some(2)));
    bench.app.settle();
    let now = bench.app.now();
    let start = now.saturating_sub(sherlock_ui::panels::OPEN_FADE / 3);
    bench.app.menu_motion = crate::menu::MenuMotion::opening(start);
    let (picture, scale) = capture(&bench.app, "evidence-menu-opening");
    let menu = bench.app.menu.clone().expect("menu open");
    let items = bench.app.menu_items(true);
    let height = App::menu_height(&items) * bench.app.menu_motion.scale(now);
    let mut dark = 0;
    for step in 1..10 {
        let y = menu.at.y + height * step as f32 / 10.0;
        let pixel = picture.get_pixel(((menu.at.x + 8.0) * scale) as u32, (y * scale) as u32);
        dark += usize::from(pixel.0.iter().all(|&c| c < 12));
    }
    assert_eq!(dark, 0, "no black block in the unfolding menu");
}

/// The item a rename or an open acts on is always selected: Ctrl+click can leave the cursor
/// on the item it just removed (review of E-01a).
#[test]
fn rename_and_open_act_on_a_selected_item_only() {
    let mut bench = bench_with_files("focus", 2);
    let index = |bench: &Bench, name: &str| bench.names().iter().position(|n| *n == name);
    click_with(&mut bench, "a.txt", Modifiers::empty());
    click_with(&mut bench, "f00.txt", Modifiers::CTRL);
    click_with(&mut bench, "f00.txt", Modifiers::CTRL);
    assert_eq!(bench.selected(), ["a.txt"]);
    // A right click on the selected item, then « Renommer »: that item, not f00.txt.
    bench.send(Message::RightClick(index(&bench, "a.txt")));
    bench.send(Message::Run(crate::app::Command::Rename));
    let renaming = bench.app.renaming.clone().expect("rename open");
    assert_eq!(renaming.0, bench.path("projet/a.txt"));
    bench.press(Named::Escape);
    // F2 the same.
    bench.press(Named::F2);
    let renaming = bench.app.renaming.clone().expect("rename open");
    assert_eq!(renaming.0, bench.path("projet/a.txt"));
    bench.press(Named::Escape);
    // Several selected: a right click on one of them puts the rename on it.
    click_with(&mut bench, "f01.txt", Modifiers::CTRL);
    bench.send(Message::RightClick(index(&bench, "a.txt")));
    bench.send(Message::Run(crate::app::Command::Rename));
    assert_eq!(bench.selected(), ["a.txt"]);
    bench.press(Named::Escape);
    // Enter opens the selected folder, never the item the cursor was left on.
    click_with(&mut bench, "src", Modifiers::empty());
    click_with(&mut bench, "a.txt", Modifiers::CTRL);
    click_with(&mut bench, "a.txt", Modifiers::CTRL);
    bench.press(Named::Enter);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src"))
    );
}

/// A sort during a rename moves the rows, not the target: the item is kept by its path.
#[test]
fn a_sort_during_a_rename_renames_the_same_item() {
    let mut bench = bench_with_files("rename-sort", 3);
    bench.select("f00.txt");
    bench.press(Named::F2);
    bench.send(Message::Sort(crate::listing::Column::Name));
    assert_eq!(
        bench.names(),
        ["src", "f02.txt", "f01.txt", "f00.txt", "a.txt"]
    );
    bench.send(Message::RenameInput("nouveau.txt".into()));
    bench.send(Message::RenameSubmit);
    assert!(bench.path("projet/nouveau.txt").exists());
    assert!(!bench.path("projet/f00.txt").exists());
    for kept in ["a.txt", "f01.txt", "f02.txt"] {
        assert!(bench.path(&format!("projet/{kept}")).exists(), "{kept}");
    }
}

/// A bus that never answers (a socket that takes connections and says nothing, not even the
/// greeting) delays neither the application nor its first view; its devices are left out
/// after the delay (lot E-01: Evidence once took more than 10 s to open).
///
/// The proof does not depend on the machine's speed (lot Q-75): the bus gives up only after
/// `delay`, so a first view that comes before it was not waiting for the bus, however long
/// the machine took to draw it; and the devices are still unknown at that moment.
#[test]
fn a_silent_bus_never_delays_the_first_view() {
    use std::os::unix::net::UnixListener;
    use std::sync::Arc;
    use std::time::Instant;
    let tmp = TempDir::new("silent-bus");
    let socket = tmp.path().join("bus");
    let _silent = UnixListener::bind(&socket).expect("socket");
    let project = tmp.path().join("projet");
    fs::create_dir_all(&project).expect("folder");
    fs::write(project.join("a.txt"), "a").expect("write");
    let delay = Duration::from_secs(5);
    let udisks = crate::udisks::UDisks::at(&format!("unix:path={}", socket.display()), delay);
    let config = Config {
        home: tmp.path().to_path_buf(),
        start: project,
        start_trash: false,
        favorites: places::favorites(tmp.path(), None),
        faces: places::faces(tmp.path(), None),
        trash: None,
        measure: None,
        maximized: false,
        devices: Some(Arc::new(udisks)),
        watch_devices: false,
        xdg: None,
        desktops: Vec::new(),
        locales: Vec::new(),
        thumbnails: None,
        open: None,
        server: None,
    };
    let start = Instant::now();
    let (mut app, task) = App::new(config);
    drop(app.view());
    let ready = start.elapsed();
    assert!(
        ready < delay,
        "first view after {ready:?}: it waited for the bus"
    );
    assert!(app.volumes.is_empty(), "the devices come later");
    // The devices read gives up after its delay, and the folder is listed meanwhile.
    drain(&mut app, task);
    let done = start.elapsed();
    assert!(done >= delay, "the bus was not waited for: {done:?}");
    assert!(
        done < delay * 4,
        "tasks done after {done:?}: the bus is not given up"
    );
    assert!(app.volumes.is_empty());
    assert_eq!(app.entries.len(), 1);
}

/// A bench whose catalog has `names.len()` applications for text files, some with an icon of
/// 16 px, some of 128, some with none, and a `notes.txt` selected.
fn bench_with_apps(name: &str, names: &[String]) -> Bench {
    let tmp = TempDir::new(name);
    let share = tmp.path().join("xdg/share");
    fs::create_dir_all(share.join("mime")).expect("folder");
    fs::create_dir_all(share.join("applications")).expect("folder");
    fs::write(share.join("mime/globs2"), "50:text/plain:*.txt\n").expect("write");
    for (side, file) in [(16, "small.png"), (128, "large.png")] {
        ::image::RgbaImage::from_pixel(side, side, ::image::Rgba([91, 163, 208, 255]))
            .save(tmp.path().join(file))
            .expect("icon");
    }
    for (i, app) in names.iter().enumerate() {
        let icon = match i % 3 {
            0 => format!("Icon={}\n", tmp.path().join("small.png").display()),
            1 => format!("Icon={}\n", tmp.path().join("large.png").display()),
            _ => String::new(),
        };
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName={app}\n{icon}Exec=true %F\nMimeType=text/plain;\n"
        );
        fs::write(share.join(format!("applications/app{i:02}.desktop")), entry).expect("write");
    }
    let project = tmp.path().join("projet");
    fs::create_dir_all(&project).expect("folder");
    fs::write(project.join("notes.txt"), "notes").expect("write");
    crate::testing::still(tmp.path());
    let config = Config {
        home: tmp.path().to_path_buf(),
        start: project,
        start_trash: false,
        favorites: places::favorites(tmp.path(), None),
        faces: places::faces(tmp.path(), None),
        trash: None,
        measure: None,
        maximized: false,
        devices: None,
        watch_devices: false,
        xdg: Some(mime_apps::Dirs {
            config_home: tmp.path().join("xdg/config"),
            config_dirs: Vec::new(),
            data_home: tmp.path().join("xdg/data"),
            data_dirs: vec![share],
        }),
        desktops: Vec::new(),
        locales: Vec::new(),
        thumbnails: None,
        open: None,
        server: None,
    };
    let (app, task) = App::new(config);
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    bench.select("notes.txt");
    bench
}

/// The other applications of « Ouvrir avec »: 30 of them, very long names, a small window
/// (review of the author: « toute écrasée dans certains cas »). Rows keep their height and one
/// line each; the list scrolls; the chooser and the submenu stay inside the window.
#[test]
fn many_applications_and_long_names_stay_readable() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let long = "Un éditeur de texte au nom vraiment très long, qui ne tient pas sur une ligne";
    let mut names: Vec<String> = (1..=27).map(|i| format!("Application {i:02}")).collect();
    names.insert(1, long.to_owned());
    names.insert(5, format!("{long}, deuxième"));
    names.push("Éditeur".to_owned());
    let mut bench = bench_with_apps("many-apps", &names);
    assert_eq!(bench.app.icons.len(), 20, "two in three have an icon");

    // The chooser, in the reference window: the list is as on the design and scrolls.
    bench.send(Message::Run(crate::app::Command::ChooseApp));
    assert_eq!(
        bench.app.chooser_list_height(),
        metrics::CHOOSER_LIST_HEIGHT
    );
    capture(&bench.app, "evidence-chooser-many");

    // The same in the smallest window: a shorter list, still several whole rows.
    let (width, height) = sherlock_ui::evidence::MIN_WINDOW;
    bench.send(Message::Resized(iced::Size::new(width, height)));
    let list = bench.app.chooser_list_height();
    assert!(list < metrics::CHOOSER_LIST_HEIGHT);
    assert!(list >= sherlock_ui::evidence::CHOOSER_MIN_ROWS * metrics::MENU_ITEM_HEIGHT);
    let (picture, scale) = capture_at(&bench.app, "evidence-chooser-small", (width, height));
    // The panel fits: above and below it, its middle column shows the scrimmed window, as
    // its side does.
    let pixel = |x: f32, y: f32| *picture.get_pixel((x * scale) as u32, (y * scale) as u32);
    for y in [4.0, height - 4.0] {
        let (middle, side) = (pixel(width / 2.0, y), pixel(8.0, y));
        let near = middle.0.iter().zip(side.0).all(|(a, b)| a.abs_diff(b) <= 3);
        assert!(near, "the panel stays inside, at {y}: {middle:?}, {side:?}");
    }
    bench.press(Named::Escape);

    // « Ouvrir avec » opened near the bottom right corner of the small window: it lists the
    // applications it holds, on the left of the menu, inside the window.
    bench.send(Message::Cursor(iced::Point::new(
        width - 40.0,
        height - 40.0,
    )));
    let index = bench.names().iter().position(|n| *n == "notes.txt");
    bench.send(Message::RightClick(index));
    bench.send(Message::Submenu(Some(crate::app::Sub::OpenWith)));
    bench.app.settle();
    let menu = bench.app.menu.clone().expect("menu open");
    let items = bench.app.menu_items(true);
    let sub = bench.app.submenu_items(crate::app::Sub::OpenWith);
    let at = crate::menu::submenu_at(&menu, &items, &sub, bench.app.size);
    assert!(at.x + metrics::open_with_width() <= width && at.x < menu.at.x);
    assert!(at.y >= 0.0 && at.y + App::menu_height(&sub) <= height);
    assert!(menu.at.y + App::menu_height(&items) <= height);
    capture_at(&bench.app, "evidence-open-with-small", (width, height));

    // Light theme, long names.
    color::set_active(Theme::Light);
    bench.press(Named::Escape);
    bench.send(Message::Resized(iced::Size::new(
        metrics::REFERENCE_WINDOW.0,
        metrics::REFERENCE_WINDOW.1,
    )));
    bench.send(Message::Run(crate::app::Command::ChooseApp));
    bench.send(Message::ChooserSearch("éditeur".into()));
    bench.app.settle();
    capture(&bench.app, "evidence-chooser-long-light");
    color::set_active(Theme::Dark);
}

/// The middle of the row `index` of the listing, in window coordinates.
fn row_point(index: usize) -> (f32, f32) {
    let x = metrics::SIDEBAR_WIDTH + metrics::BORDER_WIDTH + metrics::LIST_PADDING + 40.0;
    let y = metrics::TITLE_BAR_HEIGHT
        + metrics::TOOLBAR_HEIGHT
        + metrics::LIST_HEADER_HEIGHT
        + 3.0 * metrics::BORDER_WIDTH
        + metrics::LIST_TOP_GAP
        + metrics::LIST_ROW_HEIGHT * (index as f32 + 0.5);
    (x, y)
}

#[test]
fn files_dropped_go_into_the_folder_under_the_pointer_or_the_one_shown() {
    use crate::dnd::{Action, Event};
    let mut bench = Bench::new("drop");
    let (one, two) = (bench.path("one.txt"), bench.path("two.txt"));
    fs::write(&one, "1").expect("write");
    fs::write(&two, "2").expect("write");
    assert_eq!(bench.names(), ["src", "a.txt"]);

    // Over the folder `src`: it lights up; dropped with Ctrl, the file is copied into it.
    let (x, y) = row_point(0);
    bench.send(Message::Dnd(Event::Over(x, y)));
    assert_eq!(bench.app.drop_light().map(|l| l.0), Some(Some(0)));
    bench.send(Message::Dnd(Event::Dropped(
        x,
        y,
        Action::Copy,
        vec![one.clone()],
    )));
    assert_eq!(read(&bench.path("projet/src/one.txt")), "1");
    assert!(one.exists());
    assert!(bench.app.drop_light().is_none());

    // Over a file: the folder shown lights up, and takes the drop, moved.
    let (x, y) = row_point(1);
    bench.send(Message::Dnd(Event::Over(x, y)));
    assert_eq!(bench.app.drop_light().map(|l| l.0), Some(None));
    bench.send(Message::Dnd(Event::Dropped(
        x,
        y,
        Action::Move,
        vec![two.clone()],
    )));
    assert_eq!(read(&bench.path("projet/two.txt")), "2");
    assert!(!two.exists());

    // Left: nothing lights up any more.
    bench.send(Message::Dnd(Event::Over(x, y)));
    bench.send(Message::Dnd(Event::Left));
    assert!(bench.app.drop_light().is_none());

    // Files cut in another application, pasted: moved here.
    fs::write(&one, "1 again").expect("write");
    let cut = Some((crate::transfer::Mode::Cut, vec![one.clone()]));
    bench.send(Message::Dnd(Event::Pasted(cut)));
    assert!(!one.exists());
    assert_eq!(read(&bench.path("projet/one.txt")), "1 again");
}

/// Lot E-25: a drop goes through the same transfer as Ctrl+V: a name taken where it lands asks
/// first, the drop is undone by Ctrl+Z, a Ctrl+drop where the files are duplicates them, and the
/// folder lit stays the drop's even when the folder shown is read again under the files.
#[test]
fn a_drop_asks_for_taken_names_is_undone_and_keeps_its_folder() {
    use crate::dnd::{Action, Event};
    use crate::transfer_job::Taken;
    let mut bench = Bench::new("drop-job");
    let outside = bench.path("dehors");
    fs::create_dir_all(&outside).expect("folder");
    let (a, b) = (outside.join("a.txt"), outside.join("b.txt"));
    fs::write(&a, "a du dehors").expect("write");
    fs::write(&b, "b du dehors").expect("write");

    // Dropped on the folder shown, where « a.txt » is taken: the choice is asked, nothing moves.
    let (x, y) = row_point(1);
    bench.send(Message::Dnd(Event::Over(x, y)));
    bench.send(Message::Dnd(Event::Dropped(
        x,
        y,
        Action::Move,
        vec![a.clone(), b.clone()],
    )));
    assert!(bench.app.pending_paste.is_some(), "the choice is asked");
    assert!(a.exists() && b.exists());
    // « Ignorer »: « b.txt » comes, « a.txt » stays outside, the one here untouched.
    bench.send(Message::TakenChoice(Some(Taken::Skip)));
    assert_eq!(read(&bench.path("projet/a.txt")), "contenu de a");
    assert_eq!(read(&bench.path("projet/b.txt")), "b du dehors");
    assert!(a.exists() && !b.exists());
    // Ctrl+Z puts « b.txt » back where it was, and nothing else moves.
    bench.ctrl("z");
    assert!(b.exists(), "the drop is undone");
    assert!(!bench.path("projet/b.txt").exists());
    assert_eq!(read(&bench.path("projet/a.txt")), "contenu de a");

    // Ctrl+drop of « a.txt » of the folder shown, in that folder: duplicated.
    let here = bench.path("projet/a.txt");
    bench.send(Message::Dnd(Event::Over(x, y)));
    bench.send(Message::Dnd(Event::Dropped(
        x,
        y,
        Action::Copy,
        vec![here.clone()],
    )));
    assert!(bench.app.pending_paste.is_none(), "nothing to ask");
    assert!(
        bench.names().iter().any(|n| n.contains("(copie)")),
        "{:?}",
        bench.names()
    );

    // Over « src »; a folder that sorts before it appears and the folder is read again: the
    // drop still goes into « src », not into the item now at its row.
    let (x, y) = row_point(0);
    bench.send(Message::Dnd(Event::Over(x, y)));
    fs::create_dir_all(bench.path("projet/0-avant")).expect("folder");
    bench.press(Named::F5);
    assert_eq!(bench.names()[0], "0-avant");
    bench.send(Message::Dnd(Event::Dropped(
        x,
        y,
        Action::Move,
        vec![b.clone()],
    )));
    assert_eq!(read(&bench.path("projet/src/b.txt")), "b du dehors");
    assert!(!bench.path("projet/0-avant/b.txt").exists());
}

/// Lot E-26: a drop with Alt makes links to the files, undone by Ctrl+Z (the link to the
/// trash, the file untouched).
#[test]
fn a_drop_with_alt_makes_links() {
    use crate::dnd::{Action, Event};
    let mut bench = Bench::new("drop-link");
    let outside = bench.path("note.txt");
    fs::write(&outside, "une note").expect("write");
    let (x, y) = row_point(1);
    bench.send(Message::Dnd(Event::Over(x, y)));
    bench.send(Message::Dnd(Event::Dropped(
        x,
        y,
        Action::Link,
        vec![outside.clone()],
    )));
    let link = bench.path("projet/note.txt");
    assert_eq!(fs::read_link(&link).expect("a link"), outside);
    bench.ctrl("z");
    assert!(fs::symlink_metadata(&link).is_err(), "the link went");
    assert_eq!(read(&outside), "une note");
}

/// Lot E-25: files copied in another application make « Coller » available in the menu of the
/// background, as Ctrl+V already pastes them.
#[test]
fn files_of_the_session_clipboard_make_paste_available() {
    let mut bench = Bench::new("session-paste");
    let paste = sherlock_ui::texts::evidence::PASTE.get().to_owned();
    let labels = |bench: &Bench| menu_labels(&bench.app.menu_items(false));
    assert!(labels(&bench).contains(&format!("-{paste}")), "greyed");
    bench.send(Message::Dnd(crate::dnd::Event::Clipboard(true)));
    assert!(labels(&bench).contains(&paste), "offered");
    bench.send(Message::Dnd(crate::dnd::Event::Clipboard(false)));
    assert!(
        labels(&bench).contains(&format!("-{paste}")),
        "greyed again"
    );
}

/// Lot E-27: a tab, a segment of the path bar and a favourite take a drop and light up under
/// it; held there, a tab shows itself and a folder opens; the listing scrolls when files hover
/// near its bottom edge. Captures of a favourite and a tab lit, dark and light, at 1366 × 768
/// and 720 × 460: `target/tmp/evidence-drop-places-{dark,light}-{1366,720}`.
#[test]
fn tabs_the_path_bar_and_the_sidebar_take_drops_and_spring() {
    use crate::app::DropPlace;
    use crate::dnd::{Action, Event};
    let mut bench = bench_with_files("drop-places", 40);
    let project = bench.path("projet");
    let src = bench.path("projet/src");
    // A second tab, on « src »; the first shown.
    bench.ctrl("t");
    bench.send(Message::Go(Location::Folder(src.clone())));
    bench.key(Key::Named(Named::Tab), Modifiers::CTRL);
    assert_eq!(bench.app.location, Location::Folder(project.clone()));
    // Where the places are, as the operation finds them in a real window.
    let rect =
        |x: f32, y: f32| iced::Rectangle::new(iced::Point::new(x, y), iced::Size::new(80.0, 24.0));
    let (tab, crumb, home) = ((700.0, 100.0), (400.0, 60.0), (40.0, 120.0));
    let places = vec![
        (DropPlace::Tab(1), rect(tab.0 - 10.0, tab.1 - 10.0)),
        (
            DropPlace::Folder(bench.path("")),
            rect(crumb.0 - 10.0, crumb.1 - 10.0),
        ),
        (
            DropPlace::Folder(bench.path("Documents")),
            rect(home.0 - 10.0, home.1 - 10.0),
        ),
    ];
    bench.send(Message::PlaceBounds(places));

    // Over the favourite: it lights, the listing does not.
    bench.send(Message::Dnd(Event::Over(home.0, home.1)));
    let documents = DropPlace::Folder(bench.path("Documents"));
    assert_eq!(bench.app.place_light(&documents), Some(1.0));
    assert!(bench.app.drop_light().is_none());
    // Over the tab: it lights; captured with it.
    bench.send(Message::Dnd(Event::Over(tab.0, tab.1)));
    assert_eq!(bench.app.place_light(&DropPlace::Tab(1)), Some(1.0));
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let _ = capture_at(
                &bench.app,
                &format!("evidence-drop-places-{theme}-{}", size.0),
                size,
            );
        }
    }
    // Dropped on the tab: into its folder, « src ».
    let one = bench.path("projet/f00.txt");
    bench.send(Message::Dnd(Event::Dropped(
        tab.0,
        tab.1,
        Action::Move,
        vec![one],
    )));
    assert!(src.join("f00.txt").exists());
    // On the path bar's home: into the home folder.
    let two = bench.path("projet/f01.txt");
    bench.send(Message::Dnd(Event::Over(crumb.0, crumb.1)));
    bench.send(Message::Dnd(Event::Dropped(
        crumb.0,
        crumb.1,
        Action::Move,
        vec![two],
    )));
    assert!(bench.path("f01.txt").exists());

    // Held over the tab, it shows itself once.
    bench.send(Message::Dnd(Event::Over(tab.0, tab.1)));
    assert!(
        bench.app.animating(Duration::ZERO),
        "the frames tick for the spring"
    );
    std::thread::sleep(sherlock_ui::drag::SPRING_DELAY + Duration::from_millis(20));
    bench.send(Message::Frame(std::time::Instant::now()));
    assert_eq!(bench.app.location, Location::Folder(src.clone()));
    bench.send(Message::Dnd(Event::Left));

    // Files hovering near the bottom of a long listing scroll it; in its middle, not.
    bench.key(Key::Named(Named::Tab), Modifiers::CTRL);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    bench.app.settle();
    let middle = row_point(3);
    bench.send(Message::Dnd(Event::Over(middle.0, middle.1)));
    assert_eq!(bench.app.lasso_speed(), 0.0);
    let bottom = 768.0 - metrics::STATUS_BAR_HEIGHT - metrics::BORDER_WIDTH - 4.0;
    bench.send(Message::Dnd(Event::Over(middle.0, bottom)));
    assert!(bench.app.lasso_speed() > 0.0, "the listing scrolls");
}

#[test]
fn a_folder_under_a_drop_opens_after_a_rest() {
    use crate::dnd::Event;
    let mut bench = Bench::new("spring");
    let (x, y) = row_point(0);
    bench.send(Message::Dnd(Event::Over(x, y)));
    assert!(
        bench.app.animating(Duration::ZERO),
        "the frames tick for the spring"
    );
    std::thread::sleep(sherlock_ui::drag::SPRING_DELAY + Duration::from_millis(20));
    bench.send(Message::Frame(std::time::Instant::now()));
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src"))
    );
}

fn path_text(bench: &Bench) -> Option<String> {
    bench.app.path_edit.as_ref().map(|e| e.text.clone())
}

/// The path bar as a field (lot E-04): Ctrl+L shows the folder, Tab completes the folders,
/// Enter opens, a path that leads nowhere keeps the field open and shakes it, Escape and a
/// click elsewhere give the breadcrumb back.
#[test]
fn the_path_field_completes_opens_and_says_no() {
    let mut bench = Bench::new("path-field");
    fs::create_dir_all(bench.path("projet/src/deep")).expect("folders");
    fs::create_dir_all(bench.path("projet/srv")).expect("folders");
    bench.ctrl("l");
    let shown = format!("{}/", bench.path("projet").display());
    assert_eq!(path_text(&bench), Some(shown));

    bench.send(Message::PathInput("~/pro".into()));
    let edit = bench.app.path_edit.clone().expect("field open");
    assert_eq!(edit.suggestions, ["projet"]);
    bench.press(Named::Tab);
    assert_eq!(path_text(&bench).as_deref(), Some("~/projet/"));
    // Two folders start with « sr »: Tab goes as far as they agree, then the arrows pick.
    bench.send(Message::PathInput("~/projet/s".into()));
    bench.press(Named::Tab);
    assert_eq!(path_text(&bench).as_deref(), Some("~/projet/sr"));
    bench.press(Named::Tab);
    bench.press(Named::ArrowDown);
    let edit = bench.app.path_edit.clone().expect("field open");
    assert_eq!(
        (edit.suggestions.as_slice(), edit.highlight),
        (&["src".to_owned(), "srv".to_owned()][..], Some(1))
    );
    bench.press(Named::ArrowUp);
    bench.send(Message::PathSubmit);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src"))
    );
    assert!(bench.app.path_edit.is_none(), "the breadcrumb is back");

    // A relative path, typed from the listing.
    bench.key(Key::Character("~".into()), Modifiers::empty());
    assert_eq!(path_text(&bench).as_deref(), Some("~"));
    bench.send(Message::PathInput("deep".into()));
    bench.send(Message::PathSubmit);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src/deep"))
    );

    // Nowhere: the field stays, shakes, and says so.
    bench.key(Key::Character("/".into()), Modifiers::empty());
    bench.send(Message::PathInput("/nulle/part/ici".into()));
    bench.send(Message::PathSubmit);
    let edit = bench.app.path_edit.clone().expect("still open");
    assert!(edit.shake.is_some());
    assert!(bench.app.notice.as_ref().is_some_and(|n| n.error));
    bench.send(Message::Escaped);
    assert!(bench.app.path_edit.is_none() && bench.app.path_leaving.is_some());

    // A click on the listing closes it too; Maj+Ctrl+G opens the sheet.
    bench.ctrl("l");
    bench.send(Message::Blank);
    assert!(bench.app.path_edit.is_none());
    bench.key(
        Key::Character("G".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert!(bench.app.path_edit.as_ref().is_some_and(|e| e.sheet));
    bench.send(Message::PathInput("~".into()));
    bench.send(Message::PathSubmit);
    assert_eq!(bench.app.location, Location::Folder(bench.path("")));

    // The history and the parent folder.
    bench.key(Key::Named(Named::ArrowLeft), Modifiers::ALT);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src/deep"))
    );
    bench.key(Key::Named(Named::ArrowUp), Modifiers::ALT);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src"))
    );
    bench.send(Message::Back);
    bench.send(Message::Forward);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/src"))
    );
}

/// Captures of the path bar in a deep folder with a long name, at 1920 × 1080 and in the
/// smallest window: the breadcrumb, the field with its completion, the sheet.
#[test]
fn path_bar_captures() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = Bench::new("path-capture");
    let deep = "projet/rapports-annuels-de-la-societe-version-definitive/2026/novembre/semaine-48";
    fs::create_dir_all(bench.path(deep)).expect("folders");
    for name in ["notes", "photos", "plans", "presentations"] {
        fs::create_dir_all(bench.path(&format!("projet/{name}"))).expect("folders");
    }
    bench.send(Message::Go(Location::Folder(bench.path(deep))));
    for (size, tag) in [
        ((1920.0, 1080.0), "1080p"),
        (sherlock_ui::evidence::MIN_WINDOW, "small"),
    ] {
        bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
        bench.app.settle();
        capture_at(&bench.app, &format!("evidence-path-crumbs-{tag}"), size);
        bench.ctrl("l");
        bench.send(Message::PathInput("~/projet/p".into()));
        bench.app.settle();
        capture_at(&bench.app, &format!("evidence-path-field-{tag}"), size);
        bench.send(Message::Escaped);
        bench.key(
            Key::Character("g".into()),
            Modifiers::CTRL | Modifiers::SHIFT,
        );
        bench.send(Message::PathInput("~/projet/".into()));
        bench.app.settle();
        capture_at(&bench.app, &format!("evidence-path-sheet-{tag}"), size);
        bench.send(Message::PathCancel);
    }
}

/// Tabs (lot D-27b): Ctrl+T opens one on this folder, each keeps its folder, Ctrl+Tab goes
/// from one to the other, the middle button opens a folder in a tab behind, Enter on several
/// folders opens each in a tab, a tab dragged moves, Ctrl+W closes.
#[test]
fn tabs_keep_their_folders() {
    let mut bench = Bench::new("tabs");
    fs::create_dir_all(bench.path("projet/docs")).expect("folder");
    bench.press(Named::F5);
    let projet = Location::Folder(bench.path("projet"));
    bench.ctrl("t");
    assert_eq!(bench.app.tab_list().len(), 2);
    assert!(bench.app.tab_bar_level() > 0.0);
    bench.select("src");
    bench.press(Named::Enter);
    let src = Location::Folder(bench.path("projet/src"));
    assert_eq!(bench.app.tab_list(), [projet.clone(), src.clone()]);
    bench.key(Key::Named(Named::Tab), Modifiers::CTRL);
    assert_eq!(bench.app.location, projet);
    // The middle button on a folder: a tab behind, the folder shown stays.
    let docs = bench
        .names()
        .iter()
        .position(|n| *n == "docs")
        .expect("docs");
    bench.send(Message::MiddleClick(docs));
    assert_eq!(bench.app.tab_list().len(), 3);
    assert_eq!(bench.app.location, projet);
    // Enter on two folders: each in a tab, the first shown.
    bench.click("docs");
    click_with(&mut bench, "src", Modifiers::CTRL);
    bench.press(Named::Enter);
    assert_eq!(bench.app.tab_list().len(), 5);
    // A tab dragged over another takes its place.
    let before = bench.app.tab_list();
    bench.send(Message::PressTab(0));
    bench.send(Message::OverTab(1));
    bench.send(Message::Released);
    let after = bench.app.tab_list();
    assert_eq!(
        (after[0].clone(), after[1].clone()),
        (before[1].clone(), before[0].clone())
    );
    // Ctrl+W closes the active one.
    bench.ctrl("w");
    assert_eq!(bench.app.tab_list().len(), 4);
    let _ = bench.app.view();
}

/// Lot E-37: the tabs are found as in the Finder and Nautilus. The menus of the bar open,
/// close and go through them; a tab's right-click menu closes it, closes the others,
/// duplicates it and moves it to a new window; « Ouvrir dans un nouvel onglet » on a folder and
/// on a place of the sidebar, Ctrl+click on a place, Ctrl+double-click on a folder, the middle
/// button on a place; « Afficher la barre d'onglets » shows it with one tab.
#[test]
fn tabs_are_found_in_the_menus_and_their_own() {
    use crate::app::Command;
    use crate::menubar::{Action, tree};
    use sherlock_ui::texts::evidence as t;
    let mut bench = Bench::new("tabs-menus");
    fs::create_dir_all(bench.path("projet/docs")).expect("folder");
    bench.press(Named::F5);
    let projet = Location::Folder(bench.path("projet"));
    let src = Location::Folder(bench.path("projet/src"));
    let home = Location::Folder(bench.path(""));
    // The bar's menus: « Nouvel onglet » in « Fichier », the tab bar in « Présentation », the
    // next tab in « Fenêtre », greyed with one tab.
    let root = tree(&bench.app.menubar_state());
    let label = |root: &crate::menubar::Node, id: i32| {
        fn find(node: &crate::menubar::Node, id: i32) -> Option<&crate::menubar::Node> {
            if node.id == id {
                return Some(node);
            }
            node.children.iter().find_map(|c| find(c, id))
        }
        find(root, id).map(|n| (n.label, n.enabled, n.action.clone()))
    };
    let file: Vec<_> = root.children[0].children.iter().map(|n| n.label).collect();
    assert!(file.contains(&t::NEW_TAB.get()) && file.contains(&t::CLOSE_TAB.get()));
    assert_eq!(label(&root, 45).map(|l| l.0), Some(t::SHOW_TAB_BAR.get()));
    assert_eq!(
        label(&root, 91).map(|l| (l.0, l.1)),
        Some((t::NEXT_TAB.get(), false))
    );
    let new_tab = label(&root, 21).and_then(|l| l.2);
    assert_eq!(new_tab, Some(Action::Run(Command::NewTab)));
    bench.send(Message::Run(Command::NewTab));
    assert_eq!(bench.app.tab_list(), [projet.clone(), projet.clone()]);
    let root = tree(&bench.app.menubar_state());
    assert_eq!(label(&root, 91).map(|l| l.1), Some(true));
    bench.send(Message::Run(Command::PreviousTab));
    assert_eq!(bench.app.tabs.active, 0);
    bench.send(Message::Run(Command::NextTab));
    assert_eq!(bench.app.tabs.active, 1);
    bench.send(Message::Run(Command::CloseTab));
    assert_eq!(bench.app.tab_list().len(), 1);
    assert!(!bench.app.bar_shown());

    // « Afficher la barre d'onglets »: the bar with one tab, its words turned to « Masquer ».
    bench.send(Message::Run(Command::ToggleTabBar));
    assert!(bench.app.bar_shown());
    let root = tree(&bench.app.menubar_state());
    assert_eq!(label(&root, 45).map(|l| l.0), Some(t::HIDE_TAB_BAR.get()));
    let _ = bench.app.view();

    // A folder's menu: « Ouvrir dans un nouvel onglet », shown there.
    bench.select("src");
    bench.send(Message::RightClick(bench.app.selection.cursor()));
    let labels = menu_labels(&bench.app.menu_items(true));
    assert_eq!(labels[..2], [t::OPEN.get(), t::OPEN_IN_NEW_TAB.get()]);
    bench.send(Message::Run(Command::OpenInNewTab));
    assert_eq!(bench.app.tab_list(), [projet.clone(), src.clone()]);
    assert_eq!(bench.app.location, src);

    // A tab's menu: new, duplicate, move to a window, close, close the others.
    bench.send(Message::TabMenu(0));
    let labels = menu_labels(&bench.app.menu_items(false));
    assert_eq!(
        labels,
        [
            t::NEW_TAB.get(),
            t::DUPLICATE_TAB.get(),
            t::TAB_TO_WINDOW.get(),
            t::CLOSE_TAB.get(),
            t::CLOSE_OTHER_TABS.get(),
        ]
    );
    bench.send(Message::Run(Command::DuplicateTab));
    assert_eq!(
        bench.app.tab_list(),
        [projet.clone(), projet.clone(), src.clone()]
    );
    assert_eq!(bench.app.tabs.active, 1, "the copy is shown");
    assert!(bench.app.tabs.menu.is_none());
    // Moved to a new window: another Evidence starts on it, the tab leaves this one.
    bench.app.evidence_program = Some(PathBuf::from("true"));
    bench.send(Message::TabMenu(2));
    bench.send(Message::Run(Command::TabToWindow));
    assert_eq!(bench.app.tab_list(), [projet.clone(), projet.clone()]);
    // « Fermer les autres onglets » on the first: it stays alone, shown.
    bench.send(Message::Run(Command::NewTab));
    bench.send(Message::TabMenu(0));
    bench.send(Message::Run(Command::CloseOtherTabs));
    assert_eq!(bench.app.tab_list(), std::slice::from_ref(&projet));
    // One tab: nothing to close beside it, nothing to move.
    bench.send(Message::TabMenu(0));
    let labels = menu_labels(&bench.app.menu_items(false));
    assert!(labels.contains(&format!("-{}", t::CLOSE_OTHER_TABS.get())));
    assert!(labels.contains(&format!("-{}", t::TAB_TO_WINDOW.get())));
    bench.send(Message::CloseMenu);

    // A place of the sidebar: its menu, then in a new tab, shown.
    bench.send(Message::PlaceMenu(home.clone()));
    let labels = menu_labels(&bench.app.menu_items(false));
    assert_eq!(labels, [t::OPEN.get(), t::OPEN_IN_NEW_TAB.get()]);
    bench.send(Message::Run(Command::OpenInNewTab));
    assert_eq!(bench.app.tab_list(), [projet.clone(), home.clone()]);
    assert_eq!(bench.app.location, home);
    // Ctrl+click on a place: in a new tab; the middle button: in a tab behind.
    bench.send(Message::Modifiers(Modifiers::CTRL));
    bench.send(Message::OpenPlace(projet.clone()));
    bench.send(Message::Modifiers(Modifiers::empty()));
    assert_eq!(bench.app.tab_list().len(), 3);
    assert_eq!(bench.app.location, projet);
    bench.send(Message::PlaceTab(home.clone()));
    assert_eq!(bench.app.tab_list().len(), 4);
    assert_eq!(bench.app.location, projet);
    // A click alone goes there, in the same tab.
    bench.send(Message::OpenPlace(home.clone()));
    assert_eq!(bench.app.tab_list().len(), 4);
    assert_eq!(bench.app.location, home);

    // Ctrl+double-click on a folder: in a new tab, shown.
    bench.send(Message::Go(projet.clone()));
    bench.send(Message::Modifiers(Modifiers::CTRL));
    bench.click("docs");
    bench.click("docs");
    bench.send(Message::Modifiers(Modifiers::empty()));
    assert_eq!(bench.app.tab_list().len(), 5);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/docs"))
    );
    // Ctrl+Page Down and Ctrl+Page Up go from tab to tab, as Ctrl+Tab.
    let active = bench.app.tabs.active;
    bench.key(Key::Named(Named::PageDown), Modifiers::CTRL);
    assert_eq!(bench.app.tabs.active, (active + 1) % 5);
    bench.key(Key::Named(Named::PageUp), Modifiers::CTRL);
    assert_eq!(bench.app.tabs.active, active);
    let _ = bench.app.view();
}

/// Lot E-37: the tabs are saved as they change, and open again at launch, the one shown last
/// shown, a folder gone left out; the setting that turns it off is remembered.
#[test]
fn the_tabs_come_back_at_launch() {
    use crate::app::Command;
    let mut bench = Bench::new("tabs-session");
    let file = bench.path("config/evidence/tabs");
    let settings = bench.path("config/evidence/settings");
    bench.app.tabs.file = Some(file.clone());
    bench.app.prefs = Some(settings.clone());
    let projet = Location::Folder(bench.path("projet"));
    let src = Location::Folder(bench.path("projet/src"));
    let gone = bench.path("projet/gone");
    fs::create_dir_all(&gone).expect("folder");
    bench.press(Named::F5);
    bench.ctrl("t");
    bench.select("src");
    bench.press(Named::Enter);
    bench.send(Message::Run(Command::NewTab));
    bench.send(Message::Go(Location::Folder(gone.clone())));
    bench.send(Message::SwitchTab(1));
    let saved = crate::session::read(&file);
    assert_eq!(
        saved.tabs,
        [projet.clone(), src.clone(), Location::Folder(gone.clone())]
    );
    assert_eq!(saved.active, 1);
    // The next launch: the folder removed meanwhile is left out, « src » shown again.
    fs::remove_dir(&gone).expect("remove");
    let mut next = Bench::new("tabs-session-next");
    next.app.restore_tabs(crate::session::read(&file));
    next.press(Named::F5);
    assert_eq!(next.app.tab_list(), [projet.clone(), src.clone()]);
    assert_eq!(next.app.location, src);
    assert!(next.names().is_empty(), "src is empty");
    // « Rouvrir les onglets au lancement » turned off, and the bar shown: both remembered.
    bench.send(Message::Run(Command::ToggleRestoreTabs));
    bench.send(Message::Run(Command::ToggleTabBar));
    let read = crate::prefs::read(&settings);
    assert!(!read.restore_tabs && read.tab_bar);
    assert_eq!(read.preview, Some(bench.app.show_preview));
    let root = crate::menubar::tree(&bench.app.menubar_state());
    let window = &root.children[4];
    assert!(
        window
            .children
            .iter()
            .any(|n| n.id == 94 && n.check == Some(false))
    );
}

/// Ctrl+Z undoes a rename, a move to the trash and a new folder, Ctrl+Maj+Z redoes them
/// (lot E-10).
#[test]
fn undo_and_redo_with_the_keyboard() {
    let mut bench = Bench::new("undo");
    bench.select("a.txt");
    bench.press(Named::F2);
    bench.send(Message::RenameInput("notes.txt".into()));
    bench.send(Message::RenameSubmit);
    assert!(bench.path("projet/notes.txt").exists());
    bench.ctrl("z");
    assert!(bench.path("projet/a.txt").exists() && !bench.path("projet/notes.txt").exists());
    assert_eq!(bench.selected(), ["a.txt"]);
    bench.key(
        Key::Character("Z".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert!(bench.path("projet/notes.txt").exists());

    // To the trash, and back to its place.
    bench.select("notes.txt");
    bench.press(Named::Delete);
    assert!(!bench.path("projet/notes.txt").exists());
    bench.ctrl("z");
    assert_eq!(read(&bench.path("projet/notes.txt")), "contenu de a");

    // A new folder undone goes to the trash, never deleted for good.
    bench.key(
        Key::Character("N".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    bench.press(Named::Escape);
    assert!(bench.path("projet/Nouveau dossier").is_dir());
    bench.ctrl("z");
    assert!(!bench.path("projet/Nouveau dossier").exists());
    // A new step forgets what was undone.
    bench.select("notes.txt");
    bench.ctrl("d");
    assert!(bench.app.steps.redo.is_empty());
    // Nothing left to undo says so.
    let mut left = bench.app.steps.undo.len();
    while left > 0 {
        bench.ctrl("z");
        left -= 1;
    }
    bench.ctrl("z");
    assert!(bench.app.notice.as_ref().is_some_and(|n| !n.error));
}

/// A change made by another program shows without F5 (lot E-09): the listing is read again,
/// the selection kept, but not while a menu is open.
#[test]
fn a_change_made_elsewhere_shows_without_f5() {
    let mut bench = Bench::new("watched");
    bench.select("a.txt");
    fs::write(bench.path("projet/b.txt"), "b").expect("write");
    bench.send(Message::RightClick(None));
    bench.send(Message::FolderChanged(bench.path("projet")));
    assert!(
        !bench.names().contains(&"b.txt"),
        "not while the menu is open"
    );
    bench.press(Named::Escape);
    assert!(bench.names().contains(&"b.txt"));
    // A change of another folder is not this one's.
    fs::write(bench.path("projet/c.txt"), "c").expect("write");
    bench.send(Message::FolderChanged(bench.path("ailleurs")));
    assert!(!bench.names().contains(&"c.txt"));
}

/// A server that wants a name and a password opens the sheet that asks for them (lot E-07b);
/// Escape or « Annuler » close it.
#[test]
fn a_server_that_wants_a_password_asks_for_it() {
    use crate::app::Field;
    use crate::network::Server;
    let mut bench = Bench::new("login");
    let host = String::from("nas.local");
    bench.send(Message::Servers(vec![Server {
        name: "NAS du salon".into(),
        host: host.clone(),
        ..Server::default()
    }]));
    bench.send(Message::ServerMounted(
        host.clone(),
        Err(crate::smb::Error::Credentials),
    ));
    let login = bench.app.login.clone().expect("sheet open");
    assert_eq!(
        (login.server.as_str(), login.remember),
        ("NAS du salon", true)
    );
    bench.send(Message::LoginInput(Field::User, "ada".into()));
    bench.send(Message::LoginInput(Field::Password, "secret".into()));
    let login = bench.app.login.clone().expect("sheet open");
    assert_eq!(
        (login.user.as_str(), login.password.as_str()),
        ("ada", "secret")
    );
    bench.send(Message::Escaped);
    assert!(bench.app.login.is_none());
    // A refused try opens it again; the window draws it.
    bench.send(Message::ServerMounted(
        host,
        Err(crate::smb::Error::Credentials),
    ));
    assert!(bench.app.login.is_some());
    let _ = bench.app.view();
    bench.send(Message::LoginCancel);
    assert!(bench.app.login.is_none());
    // Other failures only say so.
    bench.send(Message::ServerMounted(
        "nas.local".into(),
        Err(crate::smb::Error::NoGio),
    ));
    assert!(bench.app.login.is_none());
    assert!(bench.app.notice.as_ref().is_some_and(|n| n.error));
}

/// Ctrl+Alt+P, like the toolbar's button, hides the preview and shows it again, sliding
/// (lot E-08).
#[test]
fn the_preview_hides_and_comes_back_sliding() {
    let mut bench = Bench::new("preview-toggle");
    assert!(bench.app.show_preview);
    // Read at the instant of the key: on a busy machine the slide may be over by the time the
    // key is handled.
    let pressed = bench.app.now();
    bench.key(Key::Character("p".into()), Modifiers::CTRL | Modifiers::ALT);
    assert!(!bench.app.show_preview);
    let slide = bench.app.preview_slide.expect("it slides");
    let level = slide.value(pressed);
    assert!(level > 0.0, "still sliding out: {level}");
    assert_eq!(slide.target(), 0.0);
    assert!(bench.app.animating(pressed));
    bench.app.settle();
    assert_eq!(bench.app.preview_level(), 0.0);
    bench.send(Message::Run(crate::app::Command::TogglePreview));
    assert!(bench.app.show_preview);
    bench.app.settle();
    assert_eq!(bench.app.preview_level(), 1.0);
}

/// Space opens the large preview of the item, the arrows go to the next one, Space or Escape
/// close it (lot E-12); the panel of the preview stays where it was.
#[test]
fn space_opens_the_large_preview() {
    let mut bench = Bench::new("quick-look");
    let shown = bench.app.show_preview;
    bench.press(Named::Space);
    assert!(!bench.app.looking, "nothing selected: nothing to look at");
    bench.select("src");
    bench.press(Named::Space);
    assert!(bench.app.looking);
    assert_eq!(bench.app.show_preview, shown);
    bench.press(Named::ArrowDown);
    assert!(bench.app.looking);
    assert_eq!(bench.selected(), ["a.txt"]);
    bench.app.settle();
    capture(&bench.app, "evidence-quick-look");
    // Read at the instant of the key: on a busy machine the zoom may be over once it is handled.
    let pressed = bench.app.now();
    bench.press(Named::Escape);
    assert!(!bench.app.looking);
    let zoom = bench.app.look_fade.expect("it zooms");
    assert!(zoom.value(pressed) > 0.0, "it zooms out");
    assert_eq!(zoom.target(), 0.0);
    bench.press(Named::Space);
    bench.press(Named::Space);
    assert!(!bench.app.looking);
}

/// Lot E-30: typing a name on the list goes to the item, case and accents aside; the same
/// letter again goes to the next item with it; a space in the middle of a name is part of it,
/// alone it opens the preview; a pause starts a new name.
#[test]
fn typing_a_name_goes_to_the_item() {
    let mut bench = Bench::new("type-ahead");
    for name in [
        "Été 2026.txt",
        "été notes.txt",
        "budget.ods",
        "bilan.pdf",
        "Zèbre",
    ] {
        fs::write(bench.path(&format!("projet/{name}")), "x").expect("write");
    }
    bench.press(Named::F5);
    let typed = |bench: &mut Bench, text: &str| {
        for c in text.chars() {
            bench.key(Key::Character(c.to_string().into()), Modifiers::empty());
        }
        bench.app.single().map(|e| e.name.clone())
    };
    assert_eq!(typed(&mut bench, "bu").as_deref(), Some("budget.ods"));
    bench.app.typed.1 = None;
    assert_eq!(typed(&mut bench, "ZE").as_deref(), Some("Zèbre"));
    bench.app.typed.1 = None;
    assert_eq!(typed(&mut bench, "ete").as_deref(), Some("Été 2026.txt"));
    bench.press(Named::Space);
    assert!(
        !bench.app.looking,
        "a space while typing is part of the name"
    );
    assert_eq!(typed(&mut bench, "n").as_deref(), Some("été notes.txt"));
    bench.app.typed.1 = None;
    // « b » then « b » again: the next item starting with « b ».
    let first = typed(&mut bench, "b");
    let second = typed(&mut bench, "b");
    assert_eq!(first.as_deref(), Some("bilan.pdf"));
    assert_eq!(second.as_deref(), Some("budget.ods"));
    bench.app.typed.1 = None;
    bench.press(Named::Space);
    assert!(bench.app.looking, "alone, Space opens the preview");
}

/// Lot E-29: Ctrl+I opens « Propriétés » on the item selected; its permissions change on the
/// disk at once; a folder's size is counted; Escape closes it. Captures of the sheet, dark and
/// light, at 1366 × 768 and 720 × 460: `target/tmp/evidence-properties-{dark,light}-{1366,720}`,
/// their dates, place and owner fixed (lot E-31).
#[test]
fn properties_show_an_item_and_change_its_permissions() {
    use crate::properties::{Access, Who};
    use std::os::unix::fs::PermissionsExt as _;
    let mut bench = Bench::new("properties");
    let file = bench.path("projet/a.txt");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("chmod");
    let mode = |path: &Path| fs::metadata(path).expect("mode").permissions().mode() & 0o777;
    // The captures hold still (lot E-31): the items' dates are a fixed day of another year, so
    // that the listing does not say « aujourd'hui » with the time of the run.
    let fixed = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_741_000_000);
    for item in ["projet/a.txt", "projet/src"] {
        fs::File::open(bench.path(item))
            .and_then(|f| f.set_times(fs::FileTimes::new().set_modified(fixed)))
            .expect("dates");
    }
    bench.press(Named::F5);

    bench.select("a.txt");
    bench.ctrl("i");
    let sheet = bench.app.properties.as_ref().expect("the sheet is open");
    assert!(sheet.info.mine && sheet.info.size == 12);
    bench.send(Message::SetExecutable(true));
    assert_eq!(mode(&file), 0o755);
    bench.send(Message::SetAccess(Who::Others, Access::None));
    assert_eq!(mode(&file), 0o750);
    assert_eq!(
        bench.app.properties.as_ref().map(|s| s.info.mode),
        Some(0o750),
        "the sheet shows the disk"
    );
    // What the disk and the machine cannot hold still: the creation date (no call sets it),
    // the bench's folder (named after the test's process) and the user running the test.
    if let Some(sheet) = bench.app.properties.as_mut() {
        sheet.info.created = Some(fixed);
        sheet.info.path = PathBuf::from("/home/enqueteur/projet/a.txt");
        sheet.info.owner = "enqueteur".into();
        sheet.info.group = "enqueteur".into();
    }
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let _ = capture_at(
                &bench.app,
                &format!("evidence-properties-{theme}-{}", size.0),
                size,
            );
        }
    }
    bench.press(Named::Escape);
    assert!(bench.app.properties.is_none());

    // A folder: its size counted.
    fs::write(bench.path("projet/src/main.rs"), "fn main() {}").expect("write");
    bench.select("src");
    bench.ctrl("i");
    let counted = bench.app.properties.as_ref().and_then(|s| s.counted);
    assert_eq!(counted, Some((12, 1)));
    bench.send(Message::PropertiesClose);
    assert!(bench.app.properties.is_none());
}

/// Lot E-28: « Compresser » makes a zip of the selection; on an archive, the menu offers
/// « Extraire ici » and « Extraire dans un dossier » and Open extracts it beside itself, undone
/// by Ctrl+Z; a zip with a password asks for it, again when it is wrong. Captures of the
/// password's sheet, dark and light, at 1366 × 768 and 720 × 460:
/// `target/tmp/evidence-archive-password-{dark,light}-{1366,720}`.
#[test]
fn archives_are_extracted_compressed_and_ask_their_password() {
    use crate::app::Command;
    use sherlock_ui::texts::evidence as t;
    // The captures show the folder's path beside the sheet: the same at every run.
    let mut bench = Bench::at_fixed_path("archives");
    bench.select("a.txt");
    bench.send(Message::Run(Command::Compress));
    let zip = bench.path("projet/a.txt.zip");
    assert!(zip.exists(), "{:?}", bench.names());

    bench.select("a.txt.zip");
    let labels = menu_labels(&bench.app.menu_items(true));
    let at = |label: &str| labels.iter().position(|l| l == label);
    assert_eq!(at(t::EXTRACT_HERE.get()), Some(2), "{labels:?}");
    assert_eq!(at(t::EXTRACT_FOLDER.get()), Some(3));
    assert!(at(sherlock_ui::evidence::COMPRESS.get()).is_some());

    // Opened, it comes out beside itself; Ctrl+Z puts what came out in the trash.
    fs::remove_file(bench.path("projet/a.txt")).expect("remove");
    bench.send(Message::Run(Command::Open));
    assert_eq!(read(&bench.path("projet/a.txt")), "contenu de a");
    bench.ctrl("z");
    assert!(!bench.path("projet/a.txt").exists());

    // A zip with a password.
    fs::write(bench.path("projet/secret.txt"), "chut").expect("write");
    let status = std::process::Command::new("bsdtar")
        .args(["--format", "zip", "--options", "zip:encryption=zipcrypt"])
        .args(["--passphrase", "sesame", "-cf", "coffre.zip", "secret.txt"])
        .current_dir(bench.path("projet"))
        .status()
        .expect("bsdtar");
    assert!(status.success());
    fs::remove_file(bench.path("projet/secret.txt")).expect("remove");
    bench.still();
    bench.select("coffre.zip");
    bench.send(Message::Run(Command::ExtractHere));
    assert!(bench.app.ask_password.as_ref().is_some_and(|a| !a.wrong));
    bench.send(Message::PasswordInput("faux".into()));
    bench.send(Message::PasswordSubmit);
    assert!(
        bench.app.ask_password.as_ref().is_some_and(|a| a.wrong),
        "asked again"
    );
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let _ = capture_at(
                &bench.app,
                &format!("evidence-archive-password-{theme}-{}", size.0),
                size,
            );
        }
    }
    bench.send(Message::PasswordInput("sesame".into()));
    bench.send(Message::PasswordSubmit);
    assert!(bench.app.ask_password.is_none());
    assert_eq!(read(&bench.path("projet/secret.txt")), "chut");
}

/// A paste onto names already taken asks first: replace (the old one to the trash), keep both,
/// skip, or call it off (lot E-11).
#[test]
fn a_paste_onto_taken_names_asks_first() {
    use crate::transfer_job::Taken;
    let mut bench = Bench::new("taken");
    fs::create_dir_all(bench.path("autre")).expect("folder");
    fs::write(bench.path("autre/a.txt"), "autre").expect("write");
    bench.select("a.txt");
    bench.ctrl("c");
    bench.send(Message::Go(Location::Folder(bench.path("autre"))));
    bench.ctrl("v");
    assert!(bench.app.pending_paste.is_some(), "the choice is asked");
    bench.send(Message::TakenChoice(None));
    assert!(bench.app.pending_paste.is_none());
    assert_eq!(read(&bench.path("autre/a.txt")), "autre");
    bench.ctrl("v");
    bench.send(Message::TakenChoice(Some(Taken::Replace)));
    assert_eq!(read(&bench.path("autre/a.txt")), "contenu de a");
    assert!(bench.app.progress.is_none(), "done: the bar goes");
    bench.ctrl("v");
    bench.send(Message::TakenChoice(Some(Taken::KeepBoth)));
    assert_eq!(bench.names().len(), 2);
}

/// The window at the widths of a small laptop, half a 1080p screen, a 1366 laptop and a 1080p
/// screen (lot E-05, audit B-1): the names stay readable, the columns, the preview and the
/// sidebar fold around them. Captures in `target/tmp/evidence-width-*.png`.
#[test]
fn the_names_stay_at_every_width() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = bench_with_files("widths", 3);
    fs::write(
        bench.path("projet/compte-rendu-de-la-reunion-du-conseil-d-administration.txt"),
        "x",
    )
    .expect("write");
    bench.still();
    bench.select("a.txt");
    for (width, height) in [
        (720.0, 460.0),
        (944.0, 1048.0),
        (1366.0, 768.0),
        (1920.0, 1080.0),
    ] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let panes = bench.app.panes();
        assert!(
            panes.name_width(width) >= sherlock_ui::evidence::NAME_MIN_WIDTH,
            "{width}: {panes:?}"
        );
        assert_eq!(panes.preview, width >= 1366.0, "{width}");
        capture_at(
            &bench.app,
            &format!("evidence-width-{width}"),
            (width, height),
        );
    }
    // « Aperçu » brings back a preview the width had folded; again, it goes. (Space opens the
    // large preview since E-12.)
    bench.send(Message::Resized(iced::Size::new(944.0, 1048.0)));
    bench.send(Message::Run(crate::app::Command::TogglePreview));
    assert!(bench.app.panes().preview);
    bench.send(Message::Run(crate::app::Command::TogglePreview));
    assert!(!bench.app.panes().preview);
}

/// The rest of the path bar (lot E-04c): « … » lists the folded folders, the sheet remembers
/// the last folders typed, the search folds to its icon in a narrow window.
#[test]
fn folded_folders_recent_folders_and_a_folded_search() {
    let mut bench = Bench::new("path-rest");
    let deep = "projet/un-dossier-au-nom-assez-long/deuxieme-niveau/troisieme/quatrieme/fin";
    fs::create_dir_all(bench.path(deep)).expect("folders");
    bench.send(Message::Resized(iced::Size::new(720.0, 460.0)));
    bench.send(Message::Go(Location::Folder(bench.path(deep))));
    bench.send(Message::Folded(true));
    let items: Vec<String> = bench
        .app
        .folded
        .items
        .iter()
        .map(|(l, _)| l.clone())
        .collect();
    assert!(items.contains(&"projet".to_owned()), "{items:?}");
    let target = bench.app.folded.items[0].1.clone();
    bench.send(Message::Go(target.clone()));
    assert_eq!(bench.app.location, target);
    assert!(!bench.app.folded.open);

    // A folder reached by the field is remembered, the last first, and the sheet opens it.
    bench.ctrl("l");
    bench.send(Message::PathInput("~/projet".into()));
    bench.send(Message::PathSubmit);
    bench.ctrl("l");
    bench.send(Message::PathInput(format!("~/{deep}")));
    bench.send(Message::PathSubmit);
    let labels: Vec<&str> = bench.app.recent.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(labels, [format!("~/{deep}").as_str(), "~/projet"]);
    bench.key(
        Key::Character("g".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    bench.send(Message::PathRecent(1));
    assert_eq!(bench.app.location, Location::Folder(bench.path("projet")));
    assert!(bench.app.path_edit.is_none());

    // At 720, the search is its icon until it is used; Escape folds it back.
    assert!(bench.app.search_folded());
    bench.send(Message::OpenSearch);
    assert!(!bench.app.search_folded());
    bench.press(Named::Escape);
    assert!(bench.app.search_folded());
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    assert!(!bench.app.search_folded());
}

/// On Wayland the menu and its submenu are popups of their own (lot E-02b): they open with
/// the menu, follow its submenu, and go once it has folded back; a click outside, which the
/// compositor reports by closing the popup, closes the menu.
#[test]
fn the_menu_and_its_submenu_are_popups_on_wayland() {
    use crate::app::Sub;
    let mut bench = bench_with_files("popups", 2);
    let main = bench.app.pretend_wayland();
    bench.send(Message::Cursor(iced::Point::new(1250.0, 650.0)));
    bench.send(Message::RightClick(None));
    let menu = bench.app.menu.clone().expect("menu open");
    // A popup is not kept inside the window: it opens where the pointer is.
    assert_eq!(menu.at, iced::Point::new(1250.0, 650.0));
    let (popup, _) = bench.app.popups.menu.expect("menu popup");
    assert!(bench.app.popups.submenu.is_none());
    bench.send(Message::Submenu(Some(Sub::SortBy)));
    let (sub, which) = bench.app.popups.submenu.expect("submenu popup");
    assert_eq!(which, Sub::SortBy);
    // Each popup draws its own menu; the window no longer does.
    assert_ne!(popup, sub);
    assert!(bench.app.popup_view(popup).is_some() && bench.app.popup_view(main).is_none());
    // A click outside: the compositor closes the popup, the menu closes with it.
    bench.send(Message::WindowClosed(popup));
    assert!(bench.app.menu.is_none() && bench.app.popups.menu.is_none());
    // Escape: the popups stay while the menu folds back, then go.
    bench.send(Message::RightClick(None));
    assert!(bench.app.popups.menu.is_some());
    bench.press(Named::Escape);
    assert!(bench.app.menu.is_none() && bench.app.popups.menu.is_some());
    bench.app.settle();
    bench.send(Message::Inert);
    assert!(bench.app.popups.menu.is_none(), "gone once folded back");
}

/// On Wayland the menu of « … » is a popup of its own, under « … » (lot E-04d): it opens with
/// the menu, goes once it has faded out, and a click outside closes it at once.
#[test]
fn the_folded_folders_are_a_popup_on_wayland() {
    let mut bench = Bench::new("folded-popup");
    let deep = "projet/un-dossier-au-nom-assez-long/deuxieme-niveau/troisieme/quatrieme/fin";
    fs::create_dir_all(bench.path(deep)).expect("folders");
    bench.app.pretend_wayland();
    bench.send(Message::Resized(iced::Size::new(720.0, 460.0)));
    bench.send(Message::Go(Location::Folder(bench.path(deep))));
    bench.send(Message::Folded(true));
    let popup = bench.app.popups.folded.expect("a popup");
    assert!(bench.app.popup_view(popup).is_some());
    // The compositor closes it on a click outside: the menu goes at once.
    bench.send(Message::WindowClosed(popup));
    assert!(!bench.app.folded.open && bench.app.popups.folded.is_none());
    // Closed from the keyboard: the popup stays while it fades, then goes.
    bench.send(Message::Folded(true));
    assert!(bench.app.popups.folded.is_some());
    bench.press(Named::Escape);
    assert!(bench.app.popups.folded.is_some(), "fading out");
    bench.app.settle();
    bench.send(Message::Inert);
    assert!(bench.app.popups.folded.is_none());
}

/// Lot Q-57: the menu's popup is clear around the menu, where its shadow falls; only the menu
/// is painted. Its surface starts transparent (`shell::surface_style`), so the capture is
/// made on a transparent background, and its corner must stay so, not black.
#[test]
fn the_menu_popup_is_clear_around_the_menu() {
    use sherlock_ui::surface::Elevation;
    let mut bench = bench_with_files("popup-clear", 2);
    bench.app.pretend_wayland();
    bench.send(Message::Cursor(iced::Point::new(400.0, 300.0)));
    bench.send(Message::RightClick(None));
    bench.app.settle();
    bench.send(Message::Inert);
    let (popup, _) = bench.app.popups.menu.expect("menu popup");
    let menu = bench.app.menu.clone().expect("menu open");
    let margins = Elevation::Menu.margins();
    let height = App::menu_height(&bench.app.menu_items(menu.on_selection));
    let size = (
        (metrics::context_menu_width() + margins.left + margins.right).ceil(),
        (height + margins.top + margins.bottom).ceil(),
    );
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let view = bench.app.popup_view(popup).expect("the popup's view");
    let mut ui = simulator::Simulator::with_size(settings, size, view);
    let shown = theme::window_theme();
    let clear = iced::Theme::custom(
        "transparent",
        iced::theme::Palette {
            background: iced::Color::TRANSPARENT,
            ..shown.palette()
        },
    );
    let snapshot = ui.snapshot(&clear).expect("capture");
    // Outside the worktree: the system's temporary folder.
    let dir = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&dir).expect("captures folder");
    let path = dir.join("menu-popup.png");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    let written = path.with_file_name(format!("menu-popup-{renderer}.png"));
    let _ = fs::remove_file(&written);
    assert!(snapshot.matches_image(&path).expect("writing the capture"));
    println!("capture: {}", written.display());
    let picture = ::image::open(&written).expect("capture").to_rgba8();
    let corner = picture.get_pixel(0, 0);
    assert_eq!(
        corner.0[3], 0,
        "the corner is clear, not painted: {corner:?}"
    );
    let scale = picture.width() as f32 / size.0;
    let middle = picture.get_pixel(
        ((margins.left + 20.0) * scale) as u32,
        ((margins.top + height / 2.0) * scale) as u32,
    );
    assert!(middle.0[3] > 200, "the menu itself is painted: {middle:?}");
}

/// On Wayland the completion list and the toolbar's tooltips are popups that take no grab
/// (lot E-02c): the field keeps the keyboard while the list follows what is typed, and a
/// tooltip shows after a rest on its button, then goes when the pointer leaves.
#[test]
fn the_completion_list_and_tooltips_are_popups_without_a_grab() {
    use crate::app::HintTarget;
    let mut bench = Bench::new("unfocused-popups");
    fs::create_dir_all(bench.path("projet/src")).expect("folders");
    fs::create_dir_all(bench.path("projet/srv")).expect("folders");
    fs::create_dir_all(bench.path("projet/sql")).expect("folders");
    let main = bench.app.pretend_wayland();
    bench.ctrl("l");
    bench.send(Message::PathInput("~/projet/s".into()));
    let (list, rows, _) = bench.app.unfocused.suggestions.expect("a popup");
    assert_eq!(rows, 3);
    let planned = bench.app.suggestions_popup(main, rows).expect("settings");
    assert!(!planned.settings.grab, "the field keeps the keyboard");
    // The popup draws the list; the window no longer does.
    assert!(bench.app.unfocused_view(list).is_some());
    assert!(bench.app.unfocused_view(main).is_none());
    // Typing on: the same rows keep the popup, fewer make it again at their size.
    bench.send(Message::PathInput("~/projet/".into()));
    assert_eq!(
        bench.app.unfocused.suggestions.map(|(id, ..)| id),
        Some(list)
    );
    bench.send(Message::PathInput("~/projet/sr".into()));
    let (again, rows, _) = bench.app.unfocused.suggestions.expect("a popup");
    assert!(again != list && rows == 2);
    bench.press(Named::Escape);
    bench.app.settle();
    bench.send(Message::Inert);
    assert!(
        bench.app.unfocused.suggestions.is_none(),
        "gone with the field"
    );

    // A tooltip waits under the pointer, then shows without a grab.
    bench.send(Message::Hover(Some(HintTarget::Back)));
    assert!(bench.app.unfocused.tooltip.is_none(), "not at once");
    bench.app.settle();
    bench.send(Message::Inert);
    let (tip, target) = bench.app.unfocused.tooltip.expect("a tooltip");
    assert_eq!(target, HintTarget::Back);
    assert!(bench.app.unfocused_view(tip).is_some());
    let planned = bench.app.tooltip_popup(main, target).expect("settings");
    assert!(!planned.settings.grab);
    bench.send(Message::Hover(None));
    assert!(bench.app.unfocused.tooltip.is_none());
}

/// A bench on a folder of `count` files, with its configuration folder, to remember views.
fn views_bench(name: &str, count: usize) -> Bench {
    let tmp = TempDir::new(name);
    let project = tmp.path().join("projet");
    fs::create_dir_all(project.join("dossier")).expect("folder");
    for i in 0..count {
        fs::write(project.join(format!("fichier-{i:02}.txt")), "x").expect("write");
    }
    crate::testing::still(tmp.path());
    let config = Config {
        home: tmp.path().to_path_buf(),
        start: project,
        start_trash: false,
        favorites: places::favorites(tmp.path(), None),
        faces: places::faces(tmp.path(), None),
        trash: None,
        measure: None,
        maximized: false,
        devices: None,
        watch_devices: false,
        xdg: Some(mime_apps::Dirs {
            config_home: tmp.path().join("xdg/config"),
            config_dirs: Vec::new(),
            data_home: tmp.path().join("xdg/data"),
            data_dirs: Vec::new(),
        }),
        desktops: Vec::new(),
        locales: Vec::new(),
        thumbnails: None,
        open: None,
        server: None,
    };
    let (app, task) = App::new(config);
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    bench
}

/// Lot E-13: Ctrl+1 shows the grid of icons, remembered for this folder only, and again at
/// the next start; the arrows go from tile to tile and a line down; the « Vue » submenu
/// offers the views.
#[test]
fn the_view_is_chosen_and_remembered_for_each_folder() {
    use crate::app::{Command, MenuItem, Sub, ViewMode};
    let mut bench = views_bench("views", 20);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    assert_eq!(bench.app.view_mode, ViewMode::List);
    bench.ctrl("1");
    assert_eq!(bench.app.view_mode, ViewMode::Icons);
    assert!(bench.app.content_fade.is_some(), "the new view fades in");
    let _ = bench.app.view();
    // Into a subfolder: the list, its own view; back: the grid again.
    bench.send(Message::Go(Location::Folder(bench.path("projet/dossier"))));
    assert_eq!(bench.app.view_mode, ViewMode::List);
    bench.send(Message::Back);
    assert_eq!(bench.app.view_mode, ViewMode::Icons);
    // The arrows in the grid.
    let columns = bench.app.grid_columns();
    assert!(columns > 2, "several tiles on a line: {columns}");
    bench.press(Named::ArrowRight);
    bench.press(Named::ArrowRight);
    assert_eq!(bench.app.selection.cursor(), Some(1));
    bench.press(Named::ArrowDown);
    assert_eq!(bench.app.selection.cursor(), Some(1 + columns));
    bench.press(Named::ArrowLeft);
    assert_eq!(bench.app.selection.cursor(), Some(columns));
    // A point of the second tile is that tile; the gap between two tiles is none.
    let (width, height) = bench.app.tile_size();
    let top = metrics::LIST_TOP_GAP;
    let gap = sherlock_ui::evidence::GRID_GAP;
    assert_eq!(bench.app.item_at(width + gap + 5.0, top + 5.0), Some(1));
    assert_eq!(bench.app.item_at(width + gap / 2.0, top + 5.0), None);
    assert_eq!(
        bench
            .app
            .tiles_in((0.0, top + height / 2.0, width + gap + 1.0, 1.0)),
        vec![0, 1]
    );
    // The submenu: the views there are, the one shown checked; the others greyed for now.
    let items = bench.app.submenu_items(Sub::View);
    assert!(items.iter().any(|i| matches!(
        i,
        MenuItem::Action {
            command: Command::View(ViewMode::Icons),
            checked: true,
            ..
        }
    )));
    // The size of the icons follows the slider, and is kept with the views.
    bench.send(Message::IconSize(100));
    bench.send(Message::IconSizeDone);
    assert_eq!(
        bench.app.view_memory.icon_size,
        sherlock_ui::evidence::GRID_ICON_MAX
    );
    assert!(
        bench.app.grid_columns() < columns,
        "larger tiles, fewer on a line"
    );
    // The next start reads them.
    let file = crate::views::path(&bench.path("xdg/config"));
    let kept = crate::views::read(&file);
    assert_eq!(kept.get(&bench.path("projet")), Some(ViewMode::Icons));
    assert_eq!(kept.icon_size, sherlock_ui::evidence::GRID_ICON_MAX);
    bench.ctrl("2");
    assert_eq!(bench.app.view_mode, ViewMode::List);
}

/// Lot E-13: captures of the grid of icons at two sizes of window, in the system's temporary
/// folder (`evidence-captures/grid-*.png`).
#[test]
fn the_grid_renders_headless() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let (tmp, dir) = mockup_folder();
    let (app, task) = App::new(Config {
        home: tmp.path().to_path_buf(),
        start: dir,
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
    });
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    bench.ctrl("1");
    bench.send(Message::Click(1));
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let dir = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&dir).expect("captures folder");
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let mut ui =
            simulator::Simulator::with_size(settings.clone(), (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = dir.join(format!("grid-{width}.png"));
        let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
        let _ = fs::remove_file(dir.join(format!("grid-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
}

/// Lot E-13b: the columns view shows the folders above, lit on the way down, and the content
/// of the folder selected on the right; a click in a column above opens there; left goes up,
/// right opens the folder selected.
#[test]
fn the_columns_show_the_way_down_and_what_is_selected() {
    use crate::app::ViewMode;
    let mut bench = views_bench("columns", 3);
    fs::create_dir_all(bench.path("projet/dossier/sous/fond")).expect("folders");
    fs::write(bench.path("projet/dossier/sous/note.txt"), "x").expect("write");
    bench.send(Message::Resized(iced::Size::new(1920.0, 1080.0)));
    bench.send(Message::Go(Location::Folder(bench.path("projet/dossier"))));
    bench.ctrl("3");
    assert_eq!(bench.app.view_mode, ViewMode::Columns);
    let above: Vec<PathBuf> = bench
        .app
        .column_dirs
        .iter()
        .map(|c| c.dir.clone())
        .collect();
    assert_eq!(above.last(), Some(&bench.path("projet")));
    assert!(above.len() <= bench.app.ancestor_room());
    // The folder selected: its content on the right.
    bench.press(Named::ArrowDown);
    assert_eq!(bench.selected(), ["sous"]);
    let peek = bench.app.peek.clone().expect("the column on the right");
    let names: Vec<&str> = peek.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["fond", "note.txt"]);
    let _ = bench.app.view();
    // Only the column of the folder shown holds its items.
    let left = bench.app.shown_column_left();
    let y = metrics::LIST_TOP_GAP + 1.0;
    assert_eq!(bench.app.item_at(left + 10.0, y), Some(0));
    assert_eq!(bench.app.item_at(left - 10.0, y), None);
    // Right opens it, left goes back up with it selected.
    bench.press(Named::ArrowRight);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/dossier/sous"))
    );
    bench.press(Named::ArrowLeft);
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/dossier"))
    );
    assert_eq!(bench.selected(), ["sous"]);
    // A click on a file in the column on the right shows it in its folder.
    bench.send(Message::PeekClick(1));
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/dossier/sous"))
    );
    assert_eq!(bench.selected(), ["note.txt"]);
    // A click on a folder of a column above opens it.
    let projet = bench.path("projet");
    let depth = bench
        .app
        .column_dirs
        .iter()
        .position(|c| c.dir == projet)
        .expect("projet above");
    let index = bench.app.column_dirs[depth]
        .entries
        .iter()
        .position(|e| e.name == "dossier")
        .expect("dossier listed");
    bench.send(Message::ColumnClick(depth, index));
    assert_eq!(
        bench.app.location,
        Location::Folder(bench.path("projet/dossier"))
    );
}

/// Lot E-13b: captures of the columns at two sizes of window (`evidence-captures/columns-*`).
#[test]
fn the_columns_render_headless() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let (tmp, dir) = mockup_folder();
    let (app, task) = App::new(Config {
        home: tmp.path().to_path_buf(),
        start: dir.join("src"),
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
    });
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let dir = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&dir).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        // From the list each time: the folders above are read for this width.
        bench.ctrl("2");
        bench.ctrl("3");
        if bench.app.selection.is_empty() {
            bench.send(Message::Click(0));
        }
        bench.app.settle();
        let mut ui =
            simulator::Simulator::with_size(settings.clone(), (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = dir.join(format!("columns-{width}.png"));
        let _ = fs::remove_file(dir.join(format!("columns-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
}

/// Lot E-13c: the gallery shows an item large, the first when none is selected, over a strip
/// that follows the arrows; a click on a tile of the strip shows it.
#[test]
fn the_gallery_shows_an_item_large_over_its_strip() {
    use crate::app::ViewMode;
    let mut bench = views_bench("gallery", 40);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    bench.ctrl("4");
    assert_eq!(bench.app.view_mode, ViewMode::Gallery);
    assert_eq!(bench.selected(), ["dossier"], "the first item, large");
    assert!(
        !bench.app.panes().preview,
        "no pane beside: the gallery shows it"
    );
    bench.press(Named::ArrowRight);
    bench.press(Named::ArrowRight);
    assert_eq!(bench.selected(), ["fichier-01.txt"]);
    bench.press(Named::ArrowLeft);
    assert_eq!(bench.selected(), ["fichier-00.txt"]);
    // Far along the strip: only the tiles in sight are built, and it scrolled there.
    bench.press(Named::End);
    let (first, last) = bench.app.strip_range();
    assert!(first > 0 && last == 41, "{first}..{last}");
    let _ = bench.app.view();
    // A tile of the strip, under the pointer, is that item.
    bench.press(Named::Home);
    let step = sherlock_ui::evidence::GALLERY_TILE + sherlock_ui::evidence::GRID_GAP;
    let y = bench.app.list_height() - sherlock_ui::evidence::GALLERY_STRIP
        + sherlock_ui::evidence::GALLERY_STRIP_PADDING
        + 5.0;
    let x = sherlock_ui::evidence::GRID_GAP + 2.0 * step + 5.0;
    assert_eq!(bench.app.item_at(x, y), Some(2));
    assert_eq!(
        bench.app.item_at(x, 10.0),
        None,
        "the item shown large is no tile"
    );
    // Through the list and back: the selection is kept.
    bench.press(Named::ArrowRight);
    bench.ctrl("2");
    bench.ctrl("4");
    assert_eq!(
        bench.selected(),
        ["fichier-00.txt"],
        "the selection is kept"
    );
}

/// Lot E-13c: captures of the gallery at two sizes of window (`evidence-captures/gallery-*`).
#[test]
fn the_gallery_renders_headless() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let (tmp, dir) = mockup_folder();
    let (app, task) = App::new(Config {
        home: tmp.path().to_path_buf(),
        start: dir,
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
    });
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    bench.ctrl("4");
    let docker = bench
        .app
        .entries
        .iter()
        .position(|e| e.name == "Dockerfile")
        .expect("Dockerfile listed");
    bench.send(Message::Click(docker));
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let dir = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&dir).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let mut ui =
            simulator::Simulator::with_size(settings.clone(), (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = dir.join(format!("gallery-{width}.png"));
        let _ = fs::remove_file(dir.join(format!("gallery-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
}

/// Lot E-13d: a folder of the list unfolds under its triangle, its items a step to the right;
/// Right and Left unfold and fold from the keyboard, a subfolder folds with its parent; the
/// other views and a search show the folder alone.
#[test]
fn the_list_unfolds_its_folders() {
    let mut bench = views_bench("unfold", 2);
    fs::create_dir_all(bench.path("projet/dossier/sous")).expect("folders");
    fs::write(bench.path("projet/dossier/dedans.txt"), "x").expect("write");
    let dossier = bench.path("projet/dossier");
    bench.send(Message::Disclose(dossier.clone()));
    assert!(bench.app.is_unfolded(&dossier));
    let depths: Vec<(&str, u8)> = bench
        .app
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.depth))
        .collect();
    assert_eq!(
        depths,
        [
            ("dossier", 0),
            ("sous", 1),
            ("dedans.txt", 1),
            ("fichier-00.txt", 0),
            ("fichier-01.txt", 0)
        ]
    );
    let _ = bench.app.view();
    // The keyboard: down to « sous », Right unfolds it, Left folds it, Left again goes up to
    // its folder, Left once more folds that one, and « sous » with it.
    bench.select("sous");
    bench.press(Named::ArrowRight);
    assert!(bench.app.is_unfolded(&bench.path("projet/dossier/sous")));
    bench.press(Named::ArrowLeft);
    assert!(!bench.app.is_unfolded(&bench.path("projet/dossier/sous")));
    bench.press(Named::ArrowRight);
    bench.press(Named::ArrowLeft);
    bench.press(Named::ArrowLeft);
    assert_eq!(bench.selected(), ["dossier"]);
    bench.press(Named::ArrowRight);
    bench.select("sous");
    bench.press(Named::ArrowRight);
    bench.select("dossier");
    bench.press(Named::ArrowLeft);
    assert!(!bench.app.is_unfolded(&dossier));
    assert!(!bench.app.is_unfolded(&bench.path("projet/dossier/sous")));
    assert_eq!(bench.app.entries.len(), 3);
    // Unfolded again: the grid shows the folder alone, the list its items again.
    bench.send(Message::Disclose(dossier.clone()));
    bench.ctrl("1");
    assert_eq!(bench.app.entries.len(), 3);
    bench.ctrl("2");
    assert_eq!(bench.app.entries.len(), 5);
    // Elsewhere and back: folded.
    bench.send(Message::Go(Location::Folder(dossier.clone())));
    bench.send(Message::Back);
    assert!(!bench.app.is_unfolded(&dossier));
}

/// Lot E-13d: captures of the list with a folder unfolded, at two sizes of window
/// (`evidence-captures/unfolded-*`).
#[test]
fn the_unfolded_list_renders_headless() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let (tmp, dir) = mockup_folder();
    let (app, task) = App::new(Config {
        home: tmp.path().to_path_buf(),
        start: dir.clone(),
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
    });
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    bench.send(Message::Disclose(dir.join("src")));
    bench.select("main.rs");
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let out = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&out).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let mut ui =
            simulator::Simulator::with_size(settings.clone(), (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = out.join(format!("unfolded-{width}.png"));
        let _ = fs::remove_file(out.join(format!("unfolded-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
}

/// The pixels of an image handle, as the preview and the thumbnails hold them.
fn pixels_of(handle: &iced::widget::image::Handle) -> image::RgbaImage {
    let iced::widget::image::Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = handle
    else {
        panic!("a picture in pixels");
    };
    image::RgbaImage::from_raw(*width, *height, pixels.to_vec()).expect("pixels")
}

/// Lot Q-304: a photo taken upright on a phone and received by AirDrop, stored on its side with
/// its EXIF tag 6, shows the right way up in the grid, in the preview and in Quick Look, as in
/// the Finder and in GNOME's Files; the capture `evidence-photo-upright-dark` shows it.
#[test]
fn a_photo_of_a_phone_is_shown_the_right_way_up() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let tmp = TempDir::new("photo-upright");
    let photos = tmp.path().join("Photos");
    fs::create_dir_all(&photos).expect("folder");
    crate::thumbs::tests::photo_on_its_side(&photos.join("IMG_0001.jpg"));
    // A landscape beside it, without a tag: it stays as it is.
    image::RgbImage::from_fn(600, 300, |x, _| {
        image::Rgb([30, if x < 300 { 160 } else { 90 }, 60])
    })
    .save(photos.join("paysage.png"))
    .expect("write");
    crate::testing::still(&photos);
    let (app, task) = App::new(Config {
        home: tmp.path().to_path_buf(),
        start: photos.clone(),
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
        thumbnails: Some(tmp.path().join("cache/thumbnails")),
        open: None,
        server: None,
    });
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    bench.ctrl("1");
    bench.select("IMG_0001.jpg");
    bench.app.settle();
    let entry = |name: &str| {
        bench
            .app
            .entries
            .iter()
            .find(|e| e.name == name)
            .expect("listed")
    };
    let thumbnail = bench
        .app
        .thumbnails
        .get(entry("IMG_0001.jpg"))
        .expect("the photo's thumbnail");
    assert!(
        crate::thumbs::tests::upright(&pixels_of(thumbnail)),
        "the thumbnail is upright"
    );
    let landscape = bench
        .app
        .thumbnails
        .get(entry("paysage.png"))
        .expect("the landscape's thumbnail");
    let landscape = pixels_of(landscape);
    assert!(
        landscape.width() > landscape.height(),
        "the landscape stays"
    );
    let crate::preview::Preview::Image(preview) = &bench.app.preview else {
        panic!("the photo is previewed");
    };
    assert!(
        crate::thumbs::tests::upright(&pixels_of(preview)),
        "the preview, which Quick Look shows large, is upright"
    );
    capture_at(&bench.app, "evidence-photo-upright-dark", (1366.0, 768.0));
}

/// Lot E-14: the grid shows the thumbnails of the pictures in sight, made off the interface
/// thread and kept in the freedesktop cache; those out of sight are not made.
#[test]
fn the_grid_shows_the_thumbnails_of_what_is_in_sight() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let tmp = TempDir::new("thumbnails");
    let photos = tmp.path().join("Photos");
    fs::create_dir_all(&photos).expect("folder");
    for i in 0..60u8 {
        let color = image::Rgba([i.wrapping_mul(40), 120, 255 - i.wrapping_mul(4), 255]);
        image::RgbaImage::from_pixel(320, 200, color)
            .save(photos.join(format!("photo-{i:02}.png")))
            .expect("write");
    }
    let cache = tmp.path().join("cache/thumbnails");
    let (app, task) = App::new(Config {
        home: tmp.path().to_path_buf(),
        start: photos.clone(),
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
        thumbnails: Some(cache.clone()),
        open: None,
        server: None,
    });
    let mut bench = Bench { tmp, app };
    drain(&mut bench.app, task);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    bench.ctrl("1");
    let ready = |b: &Bench| {
        b.app
            .entries
            .iter()
            .filter(|e| b.app.thumbnails.get(e).is_some())
            .count()
    };
    let shown = ready(&bench);
    assert!(shown > 0, "the pictures in sight have their thumbnails");
    assert!(shown < 60, "not those out of sight: {shown}");
    assert!(bench.app.thumbnails.get(&bench.app.entries[0]).is_some());
    // Kept in the cache, under the MD5 of their URI.
    let first = photos.join("photo-00.png");
    let kept = crate::thumbs::cached_path(&cache, &crate::thumbs::uri(&first));
    assert!(kept.exists());
    // Captures at two sizes (`evidence-captures/thumbnails-*`).
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let out = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&out).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let mut ui =
            simulator::Simulator::with_size(settings.clone(), (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = out.join(format!("thumbnails-{width}.png"));
        let _ = fs::remove_file(out.join(format!("thumbnails-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
}

/// Lot E-15: the search's tokens keep a kind, a date, a size; the search reaches the
/// subfolders when asked; Escape forgets it all. Captures at two sizes
/// (`evidence-captures/tokens-*`).
#[test]
fn the_search_tokens_narrow_and_reach_the_subfolders() {
    use crate::app::{Command, Token};
    use crate::filter::{DateFilter, KindFilter, Scope, SizeFilter};
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = views_bench("tokens", 0);
    let project = bench.path("projet");
    fs::write(project.join("vacances.jpg"), "x").expect("write");
    fs::write(project.join("film.mkv"), "x").expect("write");
    fs::write(project.join("rapport.pdf"), "x").expect("write");
    fs::create_dir_all(project.join("dossier/archives")).expect("folders");
    fs::write(project.join("dossier/archives/rapport-2025.pdf"), "x").expect("write");
    bench.send(Message::Go(Location::Folder(project.join("dossier"))));
    bench.send(Message::Back);
    assert!(!bench.app.filter_bar_shown());
    bench.ctrl("f");
    assert!(bench.app.filter_bar_shown());
    // The « Type » token: its menu stays open while kinds are checked.
    bench.send(Message::TokenMenu(Token::Kind));
    assert!(bench.app.menu.is_some());
    bench.send(Message::Run(Command::FilterKind(KindFilter::Image)));
    bench.send(Message::Run(Command::FilterKind(KindFilter::Video)));
    assert!(bench.app.menu.is_some(), "a check box keeps the menu");
    let mut names = bench.names();
    names.sort_unstable();
    assert_eq!(names, ["film.mkv", "vacances.jpg"]);
    assert_eq!(
        bench.app.token_label(Token::Kind),
        "Type\u{a0}: Images, Vidéos"
    );
    bench.press(Named::Escape);
    // Today, and small: both still there; large: none.
    bench.send(Message::Run(Command::FilterDate(Some(DateFilter::Today))));
    bench.send(Message::Run(Command::FilterSize(Some(SizeFilter::Small))));
    assert_eq!(bench.names().len(), 2);
    bench.send(Message::Run(Command::FilterSize(Some(SizeFilter::Large))));
    assert!(bench.names().is_empty());
    bench.send(Message::ClearFilters);
    // « rapport », in the folder, then in the subfolders too.
    bench.send(Message::Search("rapport".into()));
    assert_eq!(bench.names(), ["rapport.pdf"]);
    bench.send(Message::SetScope(Scope::Subfolders));
    let mut names = bench.names();
    names.sort_unstable();
    assert_eq!(names, ["rapport-2025.pdf", "rapport.pdf"]);
    bench.send(Message::Run(Command::FilterKind(KindFilter::Document)));
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let out = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&out).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let mut ui =
            simulator::Simulator::with_size(settings.clone(), (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = out.join(format!("tokens-{width}.png"));
        let _ = fs::remove_file(out.join(format!("tokens-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
    // Escape forgets the search and its tokens.
    bench.press(Named::Escape);
    assert!(!bench.app.filter_bar_shown());
    assert_eq!(bench.app.filters, crate::filter::Filters::default());
    assert_eq!(bench.names().len(), 4);
}

/// Lot E-15b: the « Présentation » menu sorts and groups the list; each group shows under a
/// header row, which no click selects, and the rows below it are where they are drawn.
/// Captures at two sizes (`evidence-captures/groups-*`).
#[test]
fn the_list_groups_its_items_under_headers() {
    use crate::app::{Command, GroupBy, MenuItem, Sub};
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = views_bench("groups", 2);
    let project = bench.path("projet");
    fs::write(project.join("photo.png"), "x").expect("write");
    fs::write(project.join("film.mkv"), "x").expect("write");
    bench.send(Message::Go(Location::Folder(project.join("dossier"))));
    bench.send(Message::Back);
    bench.send(Message::PresentationMenu);
    assert_eq!(
        bench.app.menu_items(false),
        [
            MenuItem::Submenu(Sub::SortBy),
            MenuItem::Submenu(Sub::GroupBy),
            MenuItem::Submenu(Sub::View)
        ]
    );
    bench.send(Message::Run(Command::GroupBy(GroupBy::Kind)));
    assert!(bench.app.menu.is_none());
    assert_eq!(
        bench.names(),
        [
            "dossier",
            "photo.png",
            "fichier-00.txt",
            "fichier-01.txt",
            "film.mkv"
        ]
    );
    let headers: Vec<&str> = bench.app.groups.iter().map(|(_, h)| *h).collect();
    assert_eq!(headers, ["Dossiers", "Images", "Documents", "Vidéos"]);
    // Row 0 is a header, row 1 the folder, row 2 the next header, row 3 the picture.
    let row = |r: usize| metrics::LIST_TOP_GAP + (r as f32 + 0.5) * metrics::LIST_ROW_HEIGHT;
    assert_eq!(bench.app.item_at(10.0, row(0)), None);
    assert_eq!(bench.app.item_at(10.0, row(1)), Some(0));
    assert_eq!(bench.app.item_at(10.0, row(2)), None);
    assert_eq!(bench.app.item_at(10.0, row(3)), Some(1));
    assert_eq!(bench.app.row_of(4), 8, "under four headers");
    bench.press(Named::ArrowDown);
    bench.press(Named::ArrowDown);
    assert_eq!(bench.selected(), ["photo.png"]);
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let out = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&out).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let mut ui =
            simulator::Simulator::with_size(settings.clone(), (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = out.join(format!("groups-{width}.png"));
        let _ = fs::remove_file(out.join(format!("groups-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
    // The grid shows the folder without groups; « Aucun » takes them away.
    bench.ctrl("1");
    assert!(!bench.app.grouped());
    bench.ctrl("2");
    bench.send(Message::Run(Command::GroupBy(GroupBy::None)));
    assert!(bench.app.groups.is_empty());
}

/// Lot Q-56: « Se connecter en tant que… », from the server's right-click menu or from its
/// button, opens the sheet even when the guest got in; a share the guest may not read opens it
/// too.
#[test]
fn a_server_offers_to_connect_as_someone() {
    use crate::app::{Command, MenuItem};
    use crate::network::Server;
    use sherlock_ui::texts::evidence as t;
    let mut bench = Bench::new("login-as");
    let host = String::from("nas.local");
    bench.send(Message::Servers(vec![Server {
        name: "NAS du salon".into(),
        host: host.clone(),
        ..Server::default()
    }]));
    // The guest got in: the server's folder is shown.
    fs::create_dir_all(bench.path("nas")).expect("folder");
    bench.send(Message::ServerMounted(host.clone(), Ok(bench.path("nas"))));
    assert!(bench.app.login.is_none());
    bench.send(Message::ServerMenu(host.clone()));
    let items = bench.app.menu_items(false);
    let has = |label: &str| {
        items
            .iter()
            .any(|i| matches!(i, MenuItem::Action { label: l, .. } if *l == label))
    };
    assert!(has(t::LOGIN_AS.get()) && has(t::EJECT.get()));
    bench.send(Message::Run(Command::ServerLoginAs));
    let login = bench.app.login.clone().expect("sheet open");
    assert_eq!(login.server, "NAS du salon");
    bench.send(Message::LoginCancel);
    // The button beside the server does the same.
    bench.send(Message::LoginAs(host.clone()));
    assert!(bench.app.login.is_some());
    bench.send(Message::LoginCancel);
    // A share the guest may not read: the listing fails, the sheet asks.
    bench.send(Message::Go(Location::Folder(bench.path("nas/private"))));
    assert!(bench.app.login.as_ref().is_some_and(|l| l.host == host));
}

/// The bounds of the first glass of a view that asks for the blur behind it (lot UI-12).
struct BlurredGlass;

impl iced_test::selector::Selector for BlurredGlass {
    type Output = iced::Rectangle;

    fn select(&mut self, candidate: iced_test::selector::Candidate<'_>) -> Option<Self::Output> {
        match candidate {
            iced_test::selector::Candidate::Custom { state, bounds, .. }
                if state
                    .downcast_ref::<iced_exwlshell::BlurRegions>()
                    .is_some() =>
            {
                Some(bounds)
            }
            _ => None,
        }
    }

    fn description(&self) -> String {
        String::from("glass asking for the blur")
    }
}

/// Lot UI-12: the sidebar is glass that asks the compositor for the blur behind the window,
/// as the Finder's; the right-click menu's popup asks for it behind its menu. Captures of the
/// window at two sizes (`evidence-captures/glass-*`).
#[test]
fn the_sidebar_and_the_popups_ask_for_the_blur() {
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = bench_with_files("glass", 3);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let mut ui =
        simulator::Simulator::with_size(settings.clone(), (1366.0, 768.0), bench.app.view());
    let sidebar = ui.find(BlurredGlass).expect("the sidebar's glass");
    assert_eq!((sidebar.x, sidebar.width), (0.0, metrics::SIDEBAR_WIDTH));
    drop(ui);
    // The menu's popup.
    bench.app.pretend_wayland();
    bench.send(Message::Cursor(iced::Point::new(400.0, 300.0)));
    bench.send(Message::RightClick(None));
    bench.app.settle();
    let (popup, _) = bench.app.popups.menu.expect("menu popup");
    let view = bench.app.popup_view(popup).expect("its view");
    let mut ui = simulator::Simulator::with_size(settings.clone(), (400.0, 400.0), view);
    let menu = ui.find(BlurredGlass).expect("the menu's glass");
    assert!(menu.width >= metrics::context_menu_width());
    drop(ui);
    bench.press(Named::Escape);
    bench.app.settle();
    bench.send(Message::Inert);
    let out = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&out).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let mut ui =
            simulator::Simulator::with_size(settings.clone(), (width, height), bench.app.view());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = out.join(format!("glass-{width}.png"));
        let _ = fs::remove_file(out.join(format!("glass-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
}

/// Lot UI-12b: on Wayland the sheets are a popup as large as the window, over it, their glass
/// asking for the window blurred behind; the window no longer draws them; the popup follows
/// the window's size, and goes with the sheet, or closes it when the compositor dismisses it.
#[test]
fn the_sheets_are_a_popup_over_the_window() {
    use crate::network::Server;
    let mut bench = bench_with_files("sheets", 2);
    let main = bench.app.pretend_wayland();
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    let host = String::from("nas.local");
    bench.send(Message::Servers(vec![Server {
        name: "NAS".into(),
        host: host.clone(),
        ..Server::default()
    }]));
    bench.send(Message::LoginAs(host.clone()));
    let (sheet, size) = bench.app.popups.sheet.expect("the sheets' popup");
    assert_eq!(size, (1366, 768));
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let view = bench.app.popup_view(sheet).expect("the sheet's view");
    let mut ui = simulator::Simulator::with_size(settings.clone(), (1366.0, 768.0), view);
    let glass = ui.find(BlurredGlass).expect("the sheet's glass");
    assert!(
        glass.x > metrics::SIDEBAR_WIDTH,
        "the sheet, not the sidebar"
    );
    drop(ui);
    assert!(bench.app.popup_view(main).is_none());
    // The window's size changes: a popup of the new size.
    bench.send(Message::Resized(iced::Size::new(1000.0, 700.0)));
    let (again, size) = bench.app.popups.sheet.expect("still a popup");
    assert!(again != sheet && size == (1000, 700));
    // Captures of the sheet's popup at two sizes (`evidence-captures/sheet-*`).
    let out = std::env::temp_dir().join("evidence-captures");
    fs::create_dir_all(&out).expect("captures folder");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    for (width, height) in [(1366.0, 768.0), (720.0, 460.0)] {
        bench.send(Message::Resized(iced::Size::new(width, height)));
        bench.app.settle();
        let (sheet, _) = bench.app.popups.sheet.expect("the sheets' popup");
        let view = bench.app.popup_view(sheet).expect("the sheet's view");
        let mut ui = simulator::Simulator::with_size(settings.clone(), (width, height), view);
        let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
        let path = out.join(format!("sheet-{width}.png"));
        let _ = fs::remove_file(out.join(format!("sheet-{width}-{renderer}.png")));
        assert!(snapshot.matches_image(&path).expect("writing the capture"));
    }
    // « Annuler »: the popup goes.
    bench.send(Message::LoginCancel);
    assert!(bench.app.popups.sheet.is_none());
    // A click in another application: the compositor closes the popup, the sheet closes.
    bench.send(Message::LoginAs(host));
    let (sheet, _) = bench.app.popups.sheet.expect("the sheets' popup");
    bench.send(Message::WindowClosed(sheet));
    assert!(bench.app.login.is_none() && bench.app.popups.sheet.is_none());
}

/// Lot E-16: the folders are filled, the folders of the user with their pictogram, in the grid,
/// the list, the sidebar; captures in `target/tmp/folders-*`, grid and list, at
/// 1366 × 768 and 720 × 460.
#[test]
fn the_folders_are_filled_with_their_face() {
    use crate::app::ViewMode;
    use sherlock_ui::folder::{BODY, Folder};
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = views_bench("faces", 2);
    let names = [
        sherlock_ui::texts::evidence::DESKTOP,
        sherlock_ui::texts::evidence::DOCUMENTS,
        sherlock_ui::texts::evidence::DOWNLOADS,
        sherlock_ui::texts::evidence::PICTURES,
        sherlock_ui::texts::evidence::MUSIC,
        sherlock_ui::texts::evidence::VIDEOS,
    ];
    for name in names {
        fs::create_dir_all(bench.path(name.get())).expect("folder");
    }
    fs::write(bench.path("note.txt"), "x").expect("write");
    crate::testing::still(bench.tmp.path());
    let faces = &bench.app.config.faces;
    assert_eq!(places::face(faces, &bench.path("Musique")), Folder::Music);
    assert_eq!(places::face(faces, &bench.path("projet")), Folder::Plain);
    bench.send(Message::Go(Location::Folder(
        bench.tmp.path().to_path_buf(),
    )));
    for (key, mode, name) in [
        ("1", ViewMode::Icons, "grid"),
        ("2", ViewMode::List, "list"),
    ] {
        bench.ctrl(key);
        assert_eq!(bench.app.view_mode, mode);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let (picture, _) = capture_at(&bench.app, &format!("folders-{name}-{}", size.0), size);
            let body = picture
                .pixels()
                .filter(|p| p.0 == [BODY.r, BODY.g, BODY.b])
                .count();
            assert!(
                body > 200,
                "{name} {size:?}: the folders are filled ({body})"
            );
        }
    }
}

/// Lot E-16: a file shows the icon of its type in the icon theme, the closest type first, down
/// to its generic family; a `.desktop` file its application's; a type without one the glyph of
/// its family. Captures in `target/tmp/types-*`, grid and list, at 1366 × 768 and 720 × 460.
#[test]
fn the_files_show_the_icon_of_their_type() {
    use crate::app::ViewMode;
    let _theme = crate::testing::in_theme(Theme::Dark);
    let svg = |rgb: &str| {
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'>\
             <rect x='2' y='1' width='12' height='14' fill='{rgb}'/></svg>"
        )
    };
    // The data of the bench: a MIME database and a hicolor theme of three icons.
    let mut bench = views_bench("types", 0);
    let data = bench.path("xdg/data");
    fs::create_dir_all(data.join("mime")).expect("mime");
    fs::write(
        data.join("mime/globs2"),
        "50:application/pdf:*.pdf\n50:text/plain:*.txt\n50:text/x-csrc:*.c\n\
         50:application/x-desktop:*.desktop\n50:audio/mpeg:*.mp3\n",
    )
    .expect("globs");
    fs::write(data.join("mime/subclasses"), "text/x-csrc text/plain\n").expect("subclasses");
    let hicolor = data.join("icons/hicolor");
    for folder in ["scalable/mimetypes", "scalable/apps", "scalable/places"] {
        fs::create_dir_all(hicolor.join(folder)).expect("theme");
    }
    fs::write(
        hicolor.join("index.theme"),
        "[Icon Theme]\nName=Hicolor\nDirectories=scalable/mimetypes,scalable/apps,scalable/places\n\n\
         [scalable/mimetypes]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=MimeTypes\n\n\
         [scalable/apps]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Applications\n\n\
         [scalable/places]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Places\n",
    )
    .expect("index");
    // hicolor's PDF in orange, SherlockOS's `unknown` in red: the captures show the latter.
    let pdf_orange = "#ff8000";
    fs::write(
        hicolor.join("scalable/mimetypes/application-pdf.svg"),
        svg(pdf_orange),
    )
    .expect("pdf");
    fs::write(
        hicolor.join("scalable/mimetypes/text-x-generic.svg"),
        svg("#00ff00"),
    )
    .expect("txt");
    fs::write(hicolor.join("scalable/apps/kate.svg"), svg("#ff00ff")).expect("app");
    // SherlockOS's theme (lot UI-13) alone draws the types (lot E-20): its text icon, its
    // `unknown` for the others, and its music folder; another theme's folder or type does not
    // replace the drawing or SherlockOS's icon.
    let ours = data.join("icons").join(icon_theme::sherlockos::THEME);
    for folder in ["scalable/mimetypes", "scalable/places"] {
        fs::create_dir_all(ours.join(folder)).expect("theme");
    }
    fs::write(
        ours.join("index.theme"),
        icon_theme::sherlockos::index_theme(),
    )
    .expect("index");
    fs::write(
        ours.join("scalable/mimetypes/text-x-generic.svg"),
        svg("#ffff00"),
    )
    .expect("txt");
    fs::write(ours.join("scalable/mimetypes/unknown.svg"), svg("#ff0000")).expect("unknown");
    fs::write(
        ours.join("scalable/places/folder-music.svg"),
        svg("#00ffff"),
    )
    .expect("music");
    fs::write(hicolor.join("scalable/places/folder.svg"), svg("#0000ff")).expect("other");

    for (name, content) in [
        ("rapport.pdf", ""),
        ("note.txt", ""),
        ("main.c", ""),
        (
            "editeur.desktop",
            "[Desktop Entry]\nType=Application\nName=Editeur\nIcon=kate\n",
        ),
        ("chanson.mp3", ""),
    ] {
        fs::write(bench.path(&format!("projet/{name}")), content).expect("write");
    }
    crate::testing::still(bench.tmp.path());
    // The catalog read again with the data in place, then the folder.
    bench.send(Message::DefaultSet(true));
    bench.send(Message::Go(Location::Folder(
        bench.tmp.path().to_path_buf(),
    )));
    bench.send(Message::Go(Location::Folder(bench.path("projet"))));
    let entry = |bench: &Bench, name: &str| {
        bench
            .app
            .entries
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .expect("entry")
    };
    for name in ["rapport.pdf", "note.txt", "main.c", "editeur.desktop"] {
        let e = entry(&bench, name);
        assert!(
            bench.app.type_icon(&e).is_some(),
            "{name}: the icon of the theme"
        );
    }
    let from_ours = |path: &Path| {
        path.components()
            .any(|c| c.as_os_str() == icon_theme::sherlockos::THEME)
    };
    let note = entry(&bench, "note.txt");
    let (note_icon, _) = bench.app.type_icons.found(&note).expect("note");
    assert!(
        from_ours(note_icon),
        "SherlockOS's text icon first: {note_icon:?}"
    );
    let pdf = entry(&bench, "rapport.pdf");
    let (pdf_icon, _) = bench.app.type_icons.found(&pdf).expect("pdf");
    assert!(
        pdf_icon.ends_with("SherlockOS/scalable/mimetypes/unknown.svg"),
        "SherlockOS's unknown, not hicolor's PDF: {pdf_icon:?}"
    );
    use sherlock_ui::folder::Folder;
    let (music, _) = bench
        .app
        .folder_icon(Folder::Music)
        .expect("SherlockOS's music folder");
    assert!(from_ours(music));
    assert!(
        bench.app.folder_icon(Folder::Plain).is_none(),
        "drawn: not SherlockOS's"
    );
    assert!(
        bench.app.folder_icon(Folder::Documents).is_none(),
        "drawn: none in the theme"
    );
    // Without `audio-x-generic` in the theme, the song too takes its `unknown`; the glyph of
    // its family shows only until then.
    let song = entry(&bench, "chanson.mp3");
    let (song_icon, _) = bench.app.type_icons.found(&song).expect("song");
    assert!(song_icon.ends_with("SherlockOS/scalable/mimetypes/unknown.svg"));
    assert_eq!(bench.app.type_glyph(&song), sherlock_ui::icon::Icon::Music);
    for (key, mode, name) in [
        ("1", ViewMode::Icons, "grid"),
        ("2", ViewMode::List, "list"),
    ] {
        bench.ctrl(key);
        assert_eq!(bench.app.view_mode, mode);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let (picture, _) = capture_at(&bench.app, &format!("types-{name}-{}", size.0), size);
            let red = picture
                .pixels()
                .filter(|p| p.0[0] > 240 && p.0[1] < 20 && p.0[2] < 20)
                .count();
            assert!(
                red > 30,
                "{name} {size:?}: SherlockOS's unknown drawn ({red})"
            );
        }
    }
}

/// Lot E-18: a colour tag given to the selection from the menu's row of dots, kept on the
/// file (its `user.xdg.tags`, or Evidence's file of tags), shown as a dot by the name in every
/// view, and taken away again; captures in `target/tmp/tags-{dark,light}-{grid,list}-*`.
#[test]
fn a_colour_tag_is_given_shown_and_taken_away() {
    use crate::app::{Command, ViewMode};
    use sherlock_ui::evidence::TAG_COLORS;
    let mut bench = views_bench("tags", 3);
    let red = bench.app.tag_names.0[0].clone();
    bench.click("fichier-01.txt");
    bench.send(Message::Run(Command::ToggleTag(0)));
    bench.send(Message::Run(Command::ToggleTag(4)));
    let file = bench.path("projet/fichier-01.txt");
    assert_eq!(
        crate::tags::read(&file),
        [red.clone(), bench.app.tag_names.0[4].clone()]
    );
    assert!(bench.app.selection_tagged(0) && !bench.app.selection_tagged(1));
    // Read again with the folder: the tags come with the file.
    bench.send(Message::Go(Location::Folder(bench.path("projet/dossier"))));
    bench.send(Message::Go(Location::Folder(bench.path("projet"))));
    let entry = bench
        .app
        .entries
        .iter()
        .find(|e| e.name == "fichier-01.txt")
        .expect("entry");
    assert_eq!(entry.tags.len(), 2);
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        for (key, mode, view) in [
            ("1", ViewMode::Icons, "grid"),
            ("2", ViewMode::List, "list"),
        ] {
            bench.ctrl(key);
            assert_eq!(bench.app.view_mode, mode);
            for size in [(1366.0, 768.0), (720.0, 460.0)] {
                bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
                bench.app.settle();
                let name = format!("tags-{theme}-{view}-{}", size.0);
                let (picture, _) = capture_at(&bench.app, &name, size);
                let red_dot = TAG_COLORS[0];
                let dots = picture
                    .pixels()
                    .filter(|p| p.0 == [red_dot.r, red_dot.g, red_dot.b])
                    .count();
                assert!(dots > 10, "{name}: the red dot drawn ({dots})");
            }
        }
    }
    // Every selected item has it: the dot takes it away.
    bench.click("fichier-01.txt");
    bench.send(Message::Run(Command::ToggleTag(0)));
    assert_eq!(crate::tags::read(&file), [bench.app.tag_names.0[4].clone()]);
    bench.send(Message::Run(Command::ToggleTag(4)));
    assert!(crate::tags::read(&file).is_empty());
}

/// Lot E-18b: the sidebar's « Étiquettes » search a tag through the home folder and its
/// subfolders; the search's « Étiquette » token keeps the tagged items of a folder; a colour
/// renamed keeps its files. Captures of the sidebar and of the menu's dots, dark and light, in
/// `target/tmp/tags-sidebar-*`.
#[test]
fn the_tags_are_searched_filtered_and_renamed() {
    use crate::app::{Command, ViewMode};
    let mut bench = views_bench("tags-search", 3);
    fs::create_dir_all(bench.path("projet/dossier/loin")).expect("folder");
    fs::write(bench.path("projet/dossier/loin/note.md"), "x").expect("write");
    crate::testing::still(bench.tmp.path());
    let red = bench.app.tag_names.0[0].clone();
    crate::tags::write(
        &bench.path("projet/dossier/loin/note.md"),
        std::slice::from_ref(&red),
    )
    .expect("tag");
    crate::tags::write(
        &bench.path("projet/fichier-02.txt"),
        std::slice::from_ref(&red),
    )
    .expect("tag");
    // The sidebar's red: everything red under the home folder, however deep.
    bench.send(Message::ShowTag(0));
    let mut found: Vec<&str> = bench.names();
    found.sort_unstable();
    assert_eq!(found, ["fichier-02.txt", "note.md"]);
    // The token, in a folder: only its red items.
    bench.send(Message::Go(Location::Folder(bench.path("projet"))));
    assert_eq!(bench.names().len(), 4);
    bench.send(Message::Run(Command::FilterTag(0)));
    assert_eq!(bench.names(), ["fichier-02.txt"]);
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.ctrl("2");
        assert_eq!(bench.app.view_mode, ViewMode::List);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let _ = capture_at(
                &bench.app,
                &format!("tags-sidebar-{theme}-{}", size.0),
                size,
            );
        }
    }
    // Red renamed « Urgent »: the name is kept, and so is the file's tag, under its new name.
    bench.send(Message::RenameTag(0));
    bench.send(Message::RenameTagInput(String::from("Urgent")));
    bench.send(Message::RenameTagSubmit);
    assert_eq!(bench.app.tag_names.0[0], "Urgent");
    assert_eq!(
        crate::tags::read(&bench.path("projet/dossier/loin/note.md")),
        ["Urgent"]
    );
    let file = bench.app.tag_names_file.clone().expect("names file");
    assert_eq!(crate::tags::Names::read(&file).0[0], "Urgent");
    // A name with a comma, or another colour's, is refused.
    bench.send(Message::RenameTag(1));
    bench.send(Message::RenameTagInput(String::from("Urgent")));
    bench.send(Message::RenameTagSubmit);
    assert_eq!(
        bench.app.tag_names.0[1],
        sherlock_ui::texts::evidence::TAG_NAMES[1]
    );
}

/// Lot I-01b: Evidence speaks French and English (ADR 0047), the same window in each: the
/// list, the grid and the menu of a selection; captures in `target/tmp/i18n-{fr,en}-*`.
#[test]
fn evidence_speaks_french_and_english() {
    use crate::app::ViewMode;
    use sherlock_ui::i18n::{Language, set_thread_language};
    for (language, code, status) in [
        (Language::French, "fr", "5 éléments, 1 sélectionné"),
        (Language::English, "en", "5 items, 1 selected"),
    ] {
        set_thread_language(Some(language));
        let mut bench = views_bench(&format!("i18n-{code}"), 4);
        crate::tags::write(
            &bench.path("projet/fichier-01.txt"),
            &[sherlock_ui::texts::evidence::TAG_NAMES[0].get().to_owned()],
        )
        .expect("tag");
        bench.send(Message::Go(Location::Folder(bench.path("projet/dossier"))));
        bench.send(Message::Go(Location::Folder(bench.path("projet"))));
        bench.click("fichier-01.txt");
        assert_eq!(sherlock_ui::texts::evidence::status(5, 1), status);
        let kind = bench
            .app
            .entries
            .iter()
            .find(|e| e.name == "fichier-01.txt");
        let kind = kind.map(|e| e.labels.kind.clone()).unwrap_or_default();
        assert_eq!(kind, if code == "fr" { "Texte" } else { "Text" });
        for (key, mode, view) in [
            ("2", ViewMode::List, "list"),
            ("1", ViewMode::Icons, "grid"),
        ] {
            bench.ctrl(key);
            assert_eq!(bench.app.view_mode, mode);
            for size in [(1366.0, 768.0), (720.0, 460.0)] {
                bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
                bench.app.settle();
                let _ = capture_at(&bench.app, &format!("i18n-{code}-{view}-{}", size.0), size);
            }
        }
        bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
        bench.ctrl("2");
        bench.send(Message::Cursor(iced::Point::new(520.0, 260.0)));
        bench.send(Message::RightClick(Some(2)));
        bench.app.settle();
        let _ = capture(&bench.app, &format!("i18n-{code}-menu"));
        set_thread_language(None);
    }
}

/// Sends `events` to the real widgets under the pointer at `at`, as the window would, and gives
/// their messages to the application.
fn through_widgets(bench: &mut Bench, at: (f32, f32), events: Vec<Event>) {
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let mut ui = simulator::Simulator::with_size(settings, (1366.0, 768.0), bench.app.view());
    ui.point_at(at);
    let mut all = vec![Event::Mouse(iced::mouse::Event::CursorMoved {
        position: iced::Point::new(at.0, at.1),
    })];
    all.extend(events);
    ui.simulate(all);
    let messages: Vec<Message> = ui.into_messages().collect();
    for message in messages {
        bench.send(message);
    }
}

#[test]
fn dragging_still_works_after_a_click_and_a_shift_click_through_the_widgets() {
    let mut bench = bench_with_files("repro", 12);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    bench.app.settle();
    let sent = bench.app.dnd_for_tests();
    let down = || Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
    let at = |i: usize| row_point(i);
    // Drag works at first.
    through_widgets(&mut bench, at(3), vec![down()]);
    through_widgets(&mut bench, (at(3).0, at(3).1 + 40.0), vec![]);
    assert_eq!(dragged(&sent), Some(vec!["f01.txt".to_owned()]));
    let_go(&mut bench);
    bench.app.clicks = Default::default();
    // Click on the top, Shift+click on the bottom.
    through_widgets(&mut bench, at(1), vec![down()]);
    bench.send(Message::Released);
    bench.app.clicks = Default::default();
    bench.send(Message::Modifiers(Modifiers::SHIFT));
    through_widgets(&mut bench, at(9), vec![down()]);
    bench.send(Message::Released);
    bench.send(Message::Modifiers(Modifiers::empty()));
    assert_eq!(bench.selected().len(), 9);
    through_widgets(&mut bench, at(5), vec![down()]);
    through_widgets(&mut bench, (at(5).0, at(5).1 + 40.0), vec![]);
    assert_eq!(dragged(&sent).map(|d| d.len()), Some(9));
}

/// « Se connecter à un serveur… » (lot E-33): Ctrl+K opens the sheet; an address typed fills the
/// fields and the fields write the address; a wrong one says why without connecting; the sheet
/// holds the keyboard, and Escape closes it.
#[test]
fn the_server_sheet_reads_an_address_and_holds_the_keyboard() {
    use crate::app::{ServerField, ServerMessage};
    use crate::remote::Protocol;
    let mut bench = Bench::new("connect");
    bench.select("a.txt");
    bench.ctrl("k");
    assert!(bench.app.remote.sheet.is_some());
    let input = |field, text: &str| Message::Server(ServerMessage::Input(field, text.into()));
    bench.send(input(
        ServerField::Address,
        "sftp://ada:secret@nas.local:2222/srv",
    ));
    let sheet = bench.app.remote.sheet.clone().expect("the sheet");
    assert_eq!(sheet.protocol, Some(Protocol::Sftp));
    assert_eq!(
        (
            sheet.host.as_str(),
            sheet.port.as_str(),
            sheet.user.as_str()
        ),
        ("nas.local", "2222", "ada")
    );
    assert_eq!(
        (sheet.password.as_str(), sheet.folder.as_str()),
        ("secret", "/srv")
    );
    // The fields write the address, never with the password.
    bench.send(Message::Server(ServerMessage::Protocol(Protocol::Ftps)));
    bench.send(input(ServerField::Port, ""));
    let sheet = bench.app.remote.sheet.clone().expect("the sheet");
    assert_eq!(sheet.address, "ftps://ada@nas.local/srv");
    // A host ssh would read as an option is refused before anything runs.
    bench.send(input(ServerField::Host, "-oProxyCommand=x"));
    bench.send(Message::Server(ServerMessage::Submit));
    let sheet = bench.app.remote.sheet.clone().expect("the sheet");
    assert!(sheet.error.is_some() && !sheet.waiting);
    // The keys of the list do nothing behind the sheet.
    bench.press(Named::Delete);
    assert!(bench.path("projet/a.txt").exists());
    bench.press(Named::Escape);
    assert!(bench.app.remote.sheet.is_none());
}

/// A server's folder (lot E-34), here a folder named as gvfs names an SFTP mount: its path bar
/// starts at the server, by its name; deleting asks first, as a server has no trash, then
/// deletes for good; Escape keeps the items.
#[test]
fn a_servers_folder_is_named_after_it_and_deletes_after_a_question() {
    use crate::app::ServerMessage;
    let mut bench = Bench::new("server-folder");
    let gvfs = bench.path("run/gvfs");
    crate::remote::set_test_root(&gvfs);
    let mount = gvfs.join("sftp:host=nas.local,port=2222,user=ada");
    fs::create_dir_all(mount.join("srv/www")).expect("folders");
    fs::write(mount.join("srv/www/index.html"), "<p>").expect("write");
    fs::write(mount.join("srv/www/old.html"), "<p>").expect("write");
    bench.send(Message::Go(Location::Folder(mount.join("srv/www"))));
    let crumbs: Vec<String> = bench.app.breadcrumb().into_iter().map(|(n, _)| n).collect();
    assert_eq!(crumbs, ["ada@nas.local:2222", "srv", "www"]);
    assert_eq!(
        bench.app.name_of(&Location::Folder(mount.clone())),
        "ada@nas.local:2222"
    );
    bench.select("old.html");
    bench.press(Named::Delete);
    assert!(bench.app.remote.confirm_delete.is_some());
    bench.press(Named::Escape);
    assert!(bench.app.remote.confirm_delete.is_none());
    assert!(mount.join("srv/www/old.html").exists());
    bench.select("old.html");
    bench.press(Named::Delete);
    bench.send(Message::Server(ServerMessage::DeleteConfirm));
    assert!(!mount.join("srv/www/old.html").exists());
    assert!(mount.join("srv/www/index.html").exists());
    // Nothing went to the local trash.
    assert!(!bench.path("donnees/Trash/files/old.html").exists());
    assert_eq!(bench.names(), ["index.html"]);
}

/// « Serveurs » (lot E-35): the servers saved with their state, those another program mounted;
/// a click on one connected opens its folder; forgetting one takes it out of the list.
#[test]
fn saved_and_mounted_servers_show_with_their_state() {
    use crate::app::ServerMessage;
    use crate::remote::Address;
    let mut bench = Bench::new("servers");
    let parse = |text: &str| Address::parse(text).expect("an address").0;
    let (nas, ftp) = (
        parse("sftp://ada@nas.local/srv"),
        parse("ftp://ftp.example.org/"),
    );
    let saved = |address: &Address| crate::hosts::SavedHost {
        address: address.clone(),
        target: address.clone(),
        name: address.display(),
        alias: address.host.clone(),
        group: None,
        favourite: false,
        bookmarks: Vec::new(),
        by_hand: false,
    };
    // An SSH host saved in Inquiry, mounted by its machine's address.
    bench.app.remote.hosts = vec![
        crate::hosts::SavedHost {
            address: parse("sftp://pi/"),
            target: parse("sftp://pi@pi.local:2222/"),
            name: "Raspberry".into(),
            alias: "pi".into(),
            group: None,
            favourite: false,
            bookmarks: Vec::new(),
            by_hand: false,
        },
        saved(&nas),
        saved(&ftp),
    ];
    let gvfs = bench.path("run/gvfs");
    crate::remote::set_test_root(&gvfs);
    let root = gvfs.join("sftp:host=nas.local,user=ada");
    fs::create_dir_all(root.join("srv")).expect("folders");
    let pi_root = gvfs.join("sftp:host=pi.local,port=2222,user=pi");
    let other = parse("davs://cloud.example.org/");
    let other_root = gvfs.join("dav:host=cloud.example.org,ssl=true");
    bench.send(Message::Server(ServerMessage::Mounts(vec![
        (nas.server(), root.clone()),
        (other.clone(), other_root),
        (parse("sftp://pi@pi.local:2222/"), pi_root),
    ])));
    let rows = bench.app.remote.rows();
    let state: Vec<(String, bool, bool)> = rows
        .iter()
        .map(|r| (r.name.clone(), r.saved, r.connected.is_some()))
        .collect();
    assert_eq!(
        state,
        [
            ("Raspberry".to_owned(), true, true),
            ("ada@nas.local".to_owned(), true, true),
            ("ftp.example.org".to_owned(), true, false),
            ("cloud.example.org".to_owned(), false, true),
        ]
    );
    // Connected: a click opens the folder asked, without connecting again.
    bench.send(Message::Server(ServerMessage::Go(nas.clone())));
    assert_eq!(bench.app.location, Location::Folder(root.join("srv")));
    assert_eq!(bench.app.server_shown(), Some(root));
    // A sheet of a saved server offers to forget it.
    bench.app.remote.sheet = Some(crate::app::ConnectSheet {
        saved: true,
        ..crate::app::ConnectSheet::from_address(&ftp)
    });
    bench.send(Message::Server(ServerMessage::Forget));
    let names: Vec<String> = bench
        .app
        .remote
        .hosts
        .iter()
        .map(|h| h.name.clone())
        .collect();
    assert_eq!(names, ["Raspberry", "ada@nas.local"]);
}

/// Lot E-38: « Serveurs » as a page in place of the files. Empty, it says what it is for; with
/// the vault, the cards come by section (the favourites, each group, the others), searched; the
/// arrows choose a card, Enter opens it, Escape and any place leave the page. Captures, dark and
/// light, at 1366 × 768 and 720 × 460: `target/tmp/evidence-servers-page-{dark,light}-{1366,720}`
/// and `evidence-servers-empty-{dark-1366,light-720}`.
#[test]
fn the_servers_page_shows_the_vault_as_cards() {
    use crate::app::{Section, ServerMessage};
    use crate::hosts::SavedHost;
    use crate::remote::Address;
    let mut bench = Bench::new("servers-page");
    let parse = |text: &str| Address::parse(text).expect("an address").0;
    // Nothing saved: the sidebar's entry opens the page all the same, with its empty state.
    bench.send(Message::Server(ServerMessage::ShowPage));
    assert!(bench.app.remote.page.is_some());
    assert!(bench.app.remote.page_rows().is_empty());
    for (which, theme, size) in [
        (Theme::Dark, "dark", (1366.0, 768.0)),
        (Theme::Light, "light", (720.0, 460.0)),
    ] {
        let _theme = crate::testing::in_theme(which);
        bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
        bench.app.settle();
        let _ = capture_at(
            &bench.app,
            &format!("evidence-servers-empty-{theme}-{}", size.0),
            size,
        );
    }
    bench.press(Named::Escape);
    assert!(bench.app.remote.page.is_none(), "Escape leaves the page");

    let host = |name: &str, address: &str, group: Option<&str>, favourite: bool| {
        let address = parse(address);
        SavedHost {
            target: address.clone(),
            address,
            name: name.into(),
            alias: name.to_lowercase().replace(' ', "-"),
            group: group.map(str::to_owned),
            favourite,
            bookmarks: Vec::new(),
            by_hand: false,
        }
    };
    bench.app.remote.hosts = vec![
        host("Raspberry", "sftp://pi@pi.local/", Some("Maison"), false),
        host(
            "Imprimante",
            "smb://scanner.local/scans",
            Some("Maison"),
            false,
        ),
        host(
            "Freebox",
            "ftp://freebox.local/Disque",
            Some("Maison"),
            false,
        ),
        host(
            "NAS du salon",
            "sftp://ada@nas.local:2222/",
            Some("Maison"),
            true,
        ),
        host(
            "Site vitrine",
            "ftps://lea@ftp.vitrine.example/www",
            Some("Travail/Clients"),
            false,
        ),
        host(
            "Nextcloud",
            "davs://cloud.example.org/",
            Some("Travail"),
            false,
        ),
        host("Photos", "smb://nas.local/photos", None, false),
        host("Archives", "ftp://ftp.example.org/pub", None, false),
    ];
    let gvfs = bench.path("run/gvfs");
    crate::remote::set_test_root(&gvfs);
    let root = gvfs.join("sftp:host=nas.local,port=2222,user=ada");
    fs::create_dir_all(&root).expect("folders");
    bench.send(Message::Server(ServerMessage::Mounts(vec![(
        parse("sftp://ada@nas.local:2222/"),
        root.clone(),
    )])));
    // Ctrl+Maj+K, as « Aller › Serveurs ».
    bench.key(
        Key::Character("k".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert!(bench.app.remote.page.is_some());
    let rows = bench.app.remote.page_rows();
    let order: Vec<(&str, Section)> = rows
        .iter()
        .map(|r| (r.name.as_str(), r.section()))
        .collect();
    let group = |name: &str| Section::Group(name.into());
    assert_eq!(
        order,
        [
            ("NAS du salon", Section::Favourites),
            ("Raspberry", group("Maison")),
            ("Imprimante", group("Maison")),
            ("Freebox", group("Maison")),
            ("Nextcloud", group("Travail")),
            ("Site vitrine", group("Travail/Clients")),
            ("Photos", Section::Others),
            ("Archives", Section::Others),
        ]
    );
    // Each section starts a line of its own.
    assert_eq!(
        crate::app::card_places(&rows, 3),
        [
            (0, 0),
            (1, 0),
            (1, 1),
            (1, 2),
            (2, 0),
            (3, 0),
            (4, 0),
            (4, 1)
        ]
    );
    assert!(rows[0].connected.is_some() && rows[1].connected.is_none());
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let _ = capture_at(
                &bench.app,
                &format!("evidence-servers-page-{theme}-{}", size.0),
                size,
            );
        }
    }
    // The search: by name, machine, protocol or group, each word.
    bench.send(Message::Server(ServerMessage::Query("ftps".into())));
    let found: Vec<String> = bench
        .app
        .remote
        .page_rows()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(found, ["Site vitrine"], "FTPS only, not SFTP");
    bench.send(Message::Server(ServerMessage::Query("maison pi".into())));
    let found: Vec<String> = bench
        .app
        .remote
        .page_rows()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(found, ["Raspberry"]);
    bench.send(Message::Server(ServerMessage::Query("rien de tel".into())));
    assert!(bench.app.remote.page_rows().is_empty());
    bench.send(Message::Server(ServerMessage::Query(String::new())));
    // The keyboard: down chooses the first card, then goes a line down, right the next card,
    // left back; up from the first line goes back to the search; Enter opens the card chosen,
    // connected already.
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    assert_eq!(bench.app.servers_columns(), 3);
    let chosen = |bench: &Bench| bench.app.remote.page.as_ref().and_then(|p| p.chosen);
    bench.press(Named::ArrowDown);
    assert_eq!(chosen(&bench), Some(0));
    bench.press(Named::ArrowRight);
    bench.press(Named::ArrowDown);
    bench.press(Named::ArrowDown);
    bench.press(Named::ArrowDown);
    assert_eq!(chosen(&bench), Some(6));
    bench.press(Named::ArrowRight);
    bench.press(Named::ArrowRight);
    bench.press(Named::ArrowDown);
    assert_eq!(chosen(&bench), Some(7), "the last card stays chosen");
    bench.press(Named::ArrowUp);
    assert_eq!(chosen(&bench), Some(5), "the shorter line's last card");
    bench.press(Named::ArrowLeft);
    bench.press(Named::ArrowUp);
    bench.press(Named::ArrowUp);
    assert_eq!(chosen(&bench), Some(0));
    bench.press(Named::ArrowUp);
    assert_eq!(chosen(&bench), None);
    bench.press(Named::ArrowDown);
    bench.press(Named::Enter);
    assert!(
        bench.app.remote.page.is_none(),
        "the folder in place of the page"
    );
    assert_eq!(bench.app.location, Location::Folder(root.clone()));
    // A card's click does the same; a place of the sidebar leaves the page, even the folder
    // already shown under it.
    bench.send(Message::Server(ServerMessage::ShowPage));
    bench.send(Message::Server(ServerMessage::Go(rows[0].address.clone())));
    assert!(bench.app.remote.page.is_none());
    bench.send(Message::Server(ServerMessage::ShowPage));
    bench.send(Message::Go(Location::Folder(root)));
    assert!(bench.app.remote.page.is_none());
}

/// Lot E-39: a server opened from the « Serveurs » page comes with the local folder beside it,
/// as in Transmit. Tab goes from one pane to the other, F6 copies what the active one chose
/// into the other's folder, files dragged from one pane to the other are copied, and
/// Ctrl+Maj+D (« Deux volets ») puts the local pane away or brings it back.
#[test]
fn a_server_opened_from_the_page_comes_with_the_local_pane() {
    use crate::app::{DropPlace, ServerMessage};
    use crate::dnd::{Action, Event as Dnd};
    use crate::hosts::SavedHost;
    use crate::remote::Address;
    let mut bench = Bench::new("two-panes");
    let address = Address::parse("sftp://ada@nas.local:2222/")
        .expect("an address")
        .0;
    bench.app.remote.hosts = vec![SavedHost {
        target: address.clone(),
        address: address.clone(),
        name: "NAS du salon".into(),
        alias: "nas".into(),
        group: None,
        favourite: true,
        bookmarks: Vec::new(),
        by_hand: false,
    }];
    let gvfs = bench.path("run/gvfs");
    crate::remote::set_test_root(&gvfs);
    let root = gvfs.join("sftp:host=nas.local,port=2222,user=ada");
    fs::create_dir_all(root.join("site")).expect("folders");
    fs::write(root.join("index.html"), "<h1>Salon</h1>").expect("write");
    fs::write(bench.path("projet/notes.md"), "# Notes").expect("write");
    // The captures hold still: a fixed day of another year, never « aujourd'hui ».
    let fixed = std::time::UNIX_EPOCH + Duration::from_secs(1_741_000_000);
    for item in [
        "projet/a.txt",
        "projet/src",
        "projet/notes.md",
        "run/gvfs/sftp:host=nas.local,port=2222,user=ada/site",
        "run/gvfs/sftp:host=nas.local,port=2222,user=ada/index.html",
    ] {
        fs::File::open(bench.path(item))
            .and_then(|f| f.set_times(fs::FileTimes::new().set_modified(fixed)))
            .expect("dates");
    }
    bench.press(Named::F5);
    bench.send(Message::Server(ServerMessage::Mounts(vec![(
        address.clone(),
        root.clone(),
    )])));
    let project = bench.path("projet");
    // From the sidebar, the server alone; from the page, with the local folder beside.
    bench.send(Message::Server(ServerMessage::Go(address.clone())));
    assert_eq!(bench.app.location, Location::Folder(root.clone()));
    assert!(bench.app.side.is_none() && !bench.app.dual());
    bench.send(Message::Go(Location::Folder(project.clone())));
    bench.key(
        Key::Character("k".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    bench.press(Named::Enter);
    assert_eq!(bench.app.location, Location::Folder(root.clone()));
    assert!(bench.app.dual(), "the two panes");
    let side = |bench: &Bench| bench.app.side.clone().expect("the local pane");
    let names = |bench: &Bench| -> Vec<String> {
        side(bench).entries.iter().map(|e| e.name.clone()).collect()
    };
    assert_eq!(side(&bench).dir, project, "the folder shown before");
    assert_eq!(names(&bench), ["src", "a.txt", "notes.md"], "folders first");
    let panes = bench.app.panes();
    assert!(panes.local > 0.0 && !panes.preview);
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        for size in [(1366.0, 768.0), (720.0, 460.0)] {
            bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
            bench.app.settle();
            let _ = capture_at(
                &bench.app,
                &format!("evidence-two-panes-{theme}-{}", size.0),
                size,
            );
        }
    }
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));

    // Tab: the local pane has the keyboard; the arrows choose, F6 copies to the server.
    bench.press(Named::Tab);
    assert!(side(&bench).active);
    bench.press(Named::ArrowDown);
    bench.press(Named::ArrowDown);
    assert_eq!(side(&bench).chosen, Some(1));
    bench.press(Named::F6);
    assert_eq!(read(&root.join("a.txt")), "contenu de a");
    assert!(bench.path("projet/a.txt").exists(), "copied, not moved");
    // Enter opens a folder in the pane, Backspace comes back with it chosen.
    bench.press(Named::Home);
    bench.press(Named::Enter);
    assert_eq!(side(&bench).dir, project.join("src"));
    assert!(side(&bench).entries.is_empty());
    bench.press(Named::Backspace);
    assert_eq!(side(&bench).dir, project);
    assert_eq!(side(&bench).chosen, Some(0));
    // Tab again: the listing has it back; F6 copies its selection into the local folder.
    bench.press(Named::Tab);
    assert!(!side(&bench).active);
    bench.select("index.html");
    bench.press(Named::F6);
    assert_eq!(read(&bench.path("projet/index.html")), "<h1>Salon</h1>");
    assert!(
        names(&bench).contains(&"index.html".to_owned()),
        "read again"
    );

    // A row of the local pane dragged onto the listing: copied, even without Ctrl.
    let sent = bench.app.dnd_for_tests();
    let x = panes.sidebar_width() + metrics::LIST_PADDING + 40.0;
    let notes = names(&bench)
        .iter()
        .position(|n| n == "notes.md")
        .expect("notes");
    let y = row_point(notes).1;
    let down = || Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
    through_widgets(&mut bench, (x, y), vec![down()]);
    assert_eq!(side(&bench).chosen, Some(notes));
    through_widgets(&mut bench, (x, y + 40.0), vec![]);
    assert_eq!(dragged(&sent), Some(vec!["notes.md".to_owned()]));
    let into_list = (panes.left_width() + 200.0, 600.0);
    let notes_path = project.join("notes.md");
    bench.send(Message::Dnd(Dnd::Dropped(
        into_list.0,
        into_list.1,
        Action::Move,
        vec![notes_path.clone()],
    )));
    assert!(notes_path.exists() && root.join("notes.md").exists());
    let_go(&mut bench);
    // And the server's folder dragged onto the local pane: copied into its folder.
    let site = bench
        .names()
        .iter()
        .position(|n| *n == "site")
        .expect("site");
    let at = (
        panes.left_width() + metrics::LIST_PADDING + 40.0,
        row_point(site).1,
    );
    through_widgets(&mut bench, at, vec![down()]);
    through_widgets(&mut bench, (at.0, at.1 + 40.0), vec![]);
    assert_eq!(dragged(&sent), Some(vec!["site".to_owned()]));
    let pane = iced::Rectangle::new(
        iced::Point::new(panes.sidebar_width(), 120.0),
        iced::Size::new(panes.local, 600.0),
    );
    bench.send(Message::PlaceBounds(vec![(
        DropPlace::Folder(project.clone()),
        pane,
    )]));
    bench.send(Message::Dnd(Dnd::Dropped(
        pane.x + 40.0,
        pane.y + 40.0,
        Action::Move,
        vec![root.join("site")],
    )));
    assert!(root.join("site").is_dir() && project.join("site").is_dir());
    let_go(&mut bench);

    // « Deux volets »: away, then back at the last local folder.
    bench.key(
        Key::Character("d".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert!(bench.app.side.is_none());
    assert_eq!(bench.app.panes().local, 0.0);
    bench.key(
        Key::Character("d".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert_eq!(side(&bench).dir, project);
    assert_eq!(bench.app.location, Location::Folder(root));
}

/// Lot E-41: a saved server's folder is kept among its bookmarks (« Ajouter aux signets »,
/// Ctrl+Maj+B), in the vault Inquiry reads; the page's card and the sidebar show them, a click
/// connects and goes there, and the same entry takes one away. On an SSH server, the menu
/// offers « Ouvrir un terminal ici ».
#[test]
fn a_saved_servers_folders_are_kept_as_bookmarks() {
    use crate::app::{MenuItem, ServerMessage};
    use remote_hosts::store::{Host, Store};
    use sherlock_ui::texts::evidence as t;
    let mut bench = Bench::new("bookmarks");
    let places = crate::hosts::Places::new(&bench.path("config"), bench.tmp.path());
    let mut store = Store::load(&places.store).expect("empty");
    let mut nas = Host::new("nas.local");
    nas.alias = "nas".into();
    nas.name = "NAS du salon".into();
    nas.port = Some(2222);
    nas.user = Some("ada".into());
    nas.favourite = true;
    let mut freebox = Host::new("freebox.local");
    freebox.alias = "freebox".into();
    freebox.name = "Freebox".into();
    freebox.protocol = remote_hosts::Protocol::Ftp;
    for host in [nas, freebox] {
        store.upsert(host, None, &[]).expect("saved");
    }
    store.save(&places.store).expect("written");
    bench.app.remote.places = Some(places.clone());
    bench.send(Message::Server(ServerMessage::Hosts(crate::hosts::read(
        &places,
    ))));
    let gvfs = bench.path("run/gvfs");
    crate::remote::set_test_root(&gvfs);
    let root = gvfs.join("sftp:host=nas.local,port=2222,user=ada");
    fs::create_dir_all(root.join("srv/www")).expect("folders");
    fs::create_dir_all(root.join("sauvegardes")).expect("folders");
    crate::testing::still(bench.tmp.path());
    let address = crate::remote::Address::parse("sftp://ada@nas.local:2222/")
        .expect("an address")
        .0;
    bench.send(Message::Server(ServerMessage::Mounts(vec![(
        address,
        root.clone(),
    )])));
    let labels = |bench: &Bench, on: bool| -> Vec<&'static str> {
        bench
            .app
            .menu_items(on)
            .into_iter()
            .filter_map(|item| match item {
                MenuItem::Action { label, .. } => Some(label),
                _ => None,
            })
            .collect()
    };
    // Off a server: neither.
    assert!(!labels(&bench, false).contains(&t::ADD_BOOKMARK.get()));
    assert!(!labels(&bench, false).contains(&t::OPEN_TERMINAL_HERE.get()));
    bench.send(Message::Go(Location::Folder(root.join("srv/www"))));
    let shown = labels(&bench, false);
    assert!(shown.contains(&t::ADD_BOOKMARK.get()) && shown.contains(&t::OPEN_TERMINAL_HERE.get()));
    let (host, mark, kept) = bench.app.bookmark_here().expect("a saved server's folder");
    assert_eq!(
        (
            host.alias.as_str(),
            mark.path.as_str(),
            mark.name.as_str(),
            kept
        ),
        ("nas", "/srv/www", "www", false)
    );
    bench.key(
        Key::Character("b".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    // A folder selected alone is the one kept.
    bench.send(Message::Go(Location::Folder(root.clone())));
    bench.select("sauvegardes");
    assert!(labels(&bench, true).contains(&t::ADD_BOOKMARK.get()));
    bench.key(
        Key::Character("b".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    // In the vault, for Inquiry too.
    let kept = Store::load(&places.store).expect("the vault");
    let nas = kept
        .hosts
        .iter()
        .find(|h| h.alias == "nas")
        .expect("the host");
    let paths: Vec<&str> = nas.bookmarks.iter().map(|b| b.path.as_str()).collect();
    assert_eq!(paths, ["/srv/www", "/sauvegardes"]);
    let rows = bench.app.remote.rows();
    let marks: Vec<(String, String)> = rows[0]
        .bookmarks
        .iter()
        .map(|(name, address)| (name.clone(), address.uri()))
        .collect();
    assert_eq!(
        marks,
        [
            ("www".to_owned(), "sftp://nas/srv/www".to_owned()),
            (
                "sauvegardes".to_owned(),
                "sftp://nas/sauvegardes".to_owned()
            )
        ]
    );
    bench.send(Message::Server(ServerMessage::ShowPage));
    for (which, theme, size) in [
        (Theme::Dark, "dark", (1366.0, 768.0)),
        (Theme::Light, "light", (720.0, 460.0)),
    ] {
        let _theme = crate::testing::in_theme(which);
        bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
        bench.app.settle();
        let _ = capture_at(
            &bench.app,
            &format!("evidence-servers-bookmarks-{theme}-{}", size.0),
            size,
        );
    }
    // A bookmark's click: connected already, its folder shown.
    bench.send(Message::Server(ServerMessage::Go(
        rows[0].bookmarks[0].1.clone(),
    )));
    assert_eq!(bench.app.location, Location::Folder(root.join("srv/www")));
    // The same entry takes it away.
    let shown = labels(&bench, false);
    assert!(shown.contains(&t::REMOVE_BOOKMARK.get()));
    bench.key(
        Key::Character("b".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert_eq!(bench.app.remote.rows()[0].bookmarks.len(), 1);
    // The other server has none of them.
    assert!(rows[1].bookmarks.is_empty());
}

/// Lot E-35: a network machine that announces SFTP. Only SFTP: a click opens the sheet filled
/// with its address and port, its menu has no SMB « Se connecter en tant que… ». SMB and SFTP:
/// its menu offers « Se connecter en SFTP… », which opens the same sheet.
#[test]
fn network_machines_with_sftp_open_the_server_sheet() {
    use crate::app::{Command, MenuItem};
    use crate::network::Server;
    use sherlock_ui::texts::evidence as t;
    let mut bench = Bench::new("network-sftp");
    bench.send(Message::Servers(vec![
        Server {
            name: "pi".into(),
            host: "pi.local".into(),
            sftp: Some(2222),
            sftp_only: true,
            ..Server::default()
        },
        Server {
            name: "NAS du salon".into(),
            host: "nas.local".into(),
            sftp: Some(22),
            ..Server::default()
        },
    ]));
    bench.send(Message::OpenServer("pi.local".into()));
    let sheet = bench.app.remote.sheet.clone().expect("the sheet");
    assert_eq!(sheet.address, "sftp://pi.local:2222/");
    assert_eq!(
        (sheet.host.as_str(), sheet.port.as_str()),
        ("pi.local", "2222")
    );
    bench.send(Message::Server(crate::app::ServerMessage::Cancel));
    let labels = |bench: &mut Bench, host: &str| -> Vec<String> {
        bench.send(Message::ServerMenu(host.into()));
        bench
            .app
            .menu_items(false)
            .iter()
            .filter_map(|i| match i {
                MenuItem::Action { label, .. } => Some(label.to_string()),
                _ => None,
            })
            .collect()
    };
    let pi = labels(&mut bench, "pi.local");
    assert!(!pi.iter().any(|l| l == t::LOGIN_AS.get()));
    bench.send(Message::Escaped);
    let nas = labels(&mut bench, "nas.local");
    assert!(nas.iter().any(|l| l == t::LOGIN_AS.get()));
    assert!(nas.iter().any(|l| l == t::CONNECT_SFTP.get()));
    bench.send(Message::Run(Command::ServerSftp));
    let sheet = bench.app.remote.sheet.clone().expect("the sheet");
    assert_eq!(sheet.address, "sftp://nas.local/");
}

/// The window drawn at `scale` over a background of `under`, as the compositor would over the
/// desktop: RGBA rows from the top.
fn over(app: &App, scale: f32, under: iced::Color) -> ::image::RgbaImage {
    use iced::advanced::renderer::{Headless, Style};
    use iced::mouse;
    use iced_test::core::theme::Base;
    use iced_test::core::{clipboard, time, window};
    use iced_test::runtime::{UserInterface, user_interface};
    let (width, height) = metrics::REFERENCE_WINDOW;
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    // The simulator loads the fonts of the settings, once for the process.
    let _ = simulator::Simulator::with_size(settings, (width, height), app.view());
    let mut renderer = iced_test::futures::futures::executor::block_on(
        <iced_test::renderer::Renderer as Headless>::new(
            typography::ui(),
            Pixels(typography::ui_size()),
            std::env::var("ICED_TEST_BACKEND").ok().as_deref(),
        ),
    )
    .expect("renderer");
    let mut ui = UserInterface::build(
        app.view(),
        iced::Size::new(width, height),
        user_interface::Cache::default(),
        &mut renderer,
    );
    let mut messages = Vec::new();
    let _ = ui.update(
        &[Event::Window(window::Event::RedrawRequested(
            time::Instant::now(),
        ))],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let theme = theme::window_theme();
    let base = theme.base();
    ui.draw(
        &mut renderer,
        &theme,
        &Style {
            text_color: base.text_color,
        },
        mouse::Cursor::Unavailable,
    );
    let physical = iced::Size::new(
        (width * scale).round() as u32,
        (height * scale).round() as u32,
    );
    let rgba = renderer.screenshot(physical, scale, under);
    ::image::RgbaImage::from_raw(physical.width, physical.height, rgba).expect("capture")
}

/// Beside Evidence's glass sidebar, the desktop showed through a column of the window (lots
/// E-22, Q-289): right of the glass, no pixel changes when the window is drawn over black, then
/// over white, at 100, 125, 150 and 200 %, in both themes.
#[test]
fn no_desktop_shows_between_the_sidebar_and_the_listing() {
    for which in [Theme::Light, Theme::Dark] {
        let _theme = crate::testing::in_theme(which);
        let mut bench = Bench::new("seam");
        // No fade under way: both drawings show the same window.
        bench.app.settle();
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let black = over(&bench.app, scale, iced::Color::BLACK);
            let white = over(&bench.app, scale, iced::Color::WHITE);
            let edge = (metrics::SIDEBAR_WIDTH * scale).ceil() as u32;
            let through: Vec<_> = black
                .enumerate_pixels()
                .filter(|(x, y, b)| {
                    let w = white.get_pixel(*x, *y);
                    *x >= edge && (0..3).any(|i| w[i].abs_diff(b[i]) > 2)
                })
                .map(|(x, y, _)| (x, y))
                .collect();
            assert!(
                through.is_empty(),
                "{which:?} at {scale}: the desktop shows through {} pixels, first {:?}",
                through.len(),
                &through[..through.len().min(8)]
            );
        }
    }
}

/// Lot E-40: transfers wait their turn, one at a time; the list shows them with their state;
/// one that failed says why in words and is tried again; one under way is paused and resumed;
/// Ctrl+J opens the list, Escape closes it.
#[test]
fn transfers_wait_their_turn_and_a_failed_one_is_tried_again() {
    use crate::app::TransferMessage;
    use crate::transfer_job::Taken;
    use crate::transfer_queue::State;
    use sherlock_ui::texts::evidence as t;

    let mut bench = Bench::new("transfers");
    let (a, src) = (bench.path("projet/a.txt"), bench.path("projet/src"));
    // Two copies asked in a row: the second waits for the first.
    let first = bench.app.update(Message::Taken(
        vec![a.clone()],
        src.clone(),
        false,
        Vec::new(),
    ));
    let second = bench.app.update(Message::Taken(
        vec![a.clone()],
        src.clone(),
        false,
        Vec::new(),
    ));
    let states = |bench: &Bench| -> Vec<State> {
        bench
            .app
            .queue
            .jobs
            .iter()
            .map(|j| j.state.clone())
            .collect()
    };
    assert_eq!(states(&bench), [State::Running, State::Waiting]);
    drain(&mut bench.app, second);
    drain(&mut bench.app, first);
    assert_eq!(states(&bench), [State::Done, State::Done]);
    assert_eq!(read(&src.join("a.txt")), "contenu de a");
    assert_eq!(read(&src.join("a (copie).txt")), "contenu de a");
    assert!(bench.app.progress.is_none());

    // A file gone before its turn: the failure in words, in the list and the status bar.
    let gone = bench.path("projet/b.txt");
    bench.send(Message::Taken(
        vec![gone.clone()],
        src.clone(),
        false,
        Vec::new(),
    ));
    let failed = bench.app.queue.jobs.last().expect("the third").id;
    let said = State::Failed(t::NOT_FOUND.get().to_owned());
    assert_eq!(
        bench.app.queue.get(failed).map(|j| j.state.clone()),
        Some(said)
    );
    assert!(bench.app.notice.as_ref().is_some_and(|n| n.error));
    // There again: tried again, it is done.
    fs::write(&gone, "b").expect("write");
    bench.send(Message::Transfers(TransferMessage::Retry(failed)));
    assert_eq!(
        bench.app.queue.get(failed).map(|j| j.state.clone()),
        Some(State::Done)
    );
    assert_eq!(read(&src.join("b.txt")), "b");
    bench.send(Message::Transfers(TransferMessage::ClearFinished));
    assert!(bench.app.queue.jobs.is_empty());

    // The list: Ctrl+J, Escape.
    bench.ctrl("j");
    assert!(bench.app.transfers_open);
    bench.press(Named::Escape);
    assert!(!bench.app.transfers_open);

    // As it looks: one under way at 42 %, one waiting, one failed, one done. Put in the queue
    // directly: the copies here end before a capture could see them.
    let queue = &mut bench.app.queue;
    let photos: Vec<PathBuf> = ["vacances.jpg", "plage.jpg", "port.jpg"]
        .iter()
        .map(|n| PathBuf::from("/home/moi/Images").join(n))
        .collect();
    let nas = PathBuf::from("/run/user/1000/gvfs/sftp:host=nas/srv/photos");
    let under_way = queue.push(photos.clone(), nas.clone(), false, Taken::KeepBoth);
    queue.push(
        vec![PathBuf::from("/home/moi/Documents/rapport annuel.pdf")],
        nas.clone(),
        true,
        Taken::KeepBoth,
    );
    let lost = queue.push(photos[..1].to_vec(), nas.clone(), false, Taken::KeepBoth);
    let done = queue.push(photos[1..].to_vec(), nas, false, Taken::KeepBoth);
    let running = queue.start_next().expect("the first");
    assert_eq!(running.id, under_way);
    running
        .progress
        .total
        .store(48_000_000, std::sync::atomic::Ordering::Relaxed);
    running
        .progress
        .done
        .store(20_160_000, std::sync::atomic::Ordering::Relaxed);
    queue.jobs[2].state = State::Failed(t::SERVER_LOST.get().to_owned());
    queue.jobs[3].state = State::Done;
    bench.app.progress = Some(running.progress.clone());
    // Paused and resumed, from the list.
    bench.send(Message::Transfers(TransferMessage::Pause(under_way, true)));
    assert!(running.progress.paused());
    bench.send(Message::Transfers(TransferMessage::Pause(under_way, false)));
    assert!(!running.progress.paused());
    // The copies above wrote in « src » and beside it: their dates are the run's.
    bench.still();
    bench.send(Message::Transfers(TransferMessage::Toggle));
    for (which, theme, size) in [
        (Theme::Dark, "dark", (1366.0, 768.0)),
        (Theme::Light, "light", (720.0, 460.0)),
    ] {
        let _theme = crate::testing::in_theme(which);
        bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
        bench.app.settle();
        let _ = capture_at(
            &bench.app,
            &format!("evidence-transfers-{theme}-{}", size.0),
            size,
        );
    }
    // Called off: the waiting one leaves; the failed and done ones are taken out.
    let waiting = bench.app.queue.jobs[1].id;
    bench.send(Message::Transfers(TransferMessage::Cancel(waiting)));
    bench.send(Message::Transfers(TransferMessage::Remove(lost)));
    bench.send(Message::Transfers(TransferMessage::Remove(done)));
    let left: Vec<u64> = bench.app.queue.jobs.iter().map(|j| j.id).collect();
    assert_eq!(left, [under_way]);
}

/// Lot E-44: a move called off partway goes on without the items it moved, where it failed
/// on them with « Ce fichier n'existe plus. »; a move on one disk says it is instant, without
/// « Pause »; the transfers left when Evidence closes are kept in their file and offered again
/// at the next start, resumed (the half-written item to the trash) or given up.
#[test]
fn transfers_go_on_after_what_they_did_and_outlive_the_window() {
    use crate::app::TransferMessage;
    use crate::transfer_job::Taken;
    use crate::transfer_queue::State;

    let mut bench = Bench::new("transfers-resume");
    let (project, src) = (bench.path("projet"), bench.path("projet/src"));
    let names = ["un.txt", "deux.txt", "trois.txt"];
    for name in names {
        fs::write(project.join(name), name).expect("write");
    }
    let sources: Vec<PathBuf> = names.iter().map(|n| project.join(n)).collect();
    // Called off after its first item. In the queue directly: the move here ends before it
    // could be called off.
    let id = bench
        .app
        .queue
        .push(sources.clone(), src.clone(), true, Taken::KeepBoth);
    let job = bench.app.queue.start_next().expect("started");
    fs::rename(&sources[0], src.join("un.txt")).expect("moved");
    job.progress.stop();
    bench.send(Message::Transfers(TransferMessage::Over(
        id,
        Err("Interrompu".into()),
        None,
    )));
    assert_eq!(
        bench.app.queue.get(id).map(|j| j.state.clone()),
        Some(State::Stopped)
    );
    bench.send(Message::Transfers(TransferMessage::Retry(id)));
    assert_eq!(
        bench.app.queue.get(id).map(|j| j.state.clone()),
        Some(State::Done)
    );
    for name in names {
        assert_eq!(read(&src.join(name)), name);
    }
    assert!(!src.join("un (copie).txt").exists());

    // Back on the same disk: a rename, said instant.
    bench.send(Message::Taken(
        vec![src.join("un.txt")],
        project.clone(),
        true,
        Vec::new(),
    ));
    let back = bench.app.queue.jobs.last().expect("the move");
    assert!(back.instant && back.state == State::Done);
    bench.send(Message::Transfers(TransferMessage::ClearFinished));

    // Evidence closes while a copy writes a.txt, another copy waiting: both kept.
    let file = bench.path("state/sherlockos/evidence-transfers");
    bench.app.transfers_file = Some(file.clone());
    let a = project.join("a.txt");
    let local = bench
        .app
        .queue
        .push(vec![a.clone()], src.clone(), false, Taken::KeepBoth);
    let photos: Vec<PathBuf> = ["vacances.jpg", "plage.jpg", "port.jpg"]
        .iter()
        .map(|n| PathBuf::from("/home/moi/Images").join(n))
        .collect();
    let nas = PathBuf::from("/run/user/1000/gvfs/sftp:host=nas/srv/photos");
    bench
        .app
        .queue
        .push(photos.clone(), nas.clone(), false, Taken::KeepBoth);
    let running = bench.app.queue.start_next().expect("the copy");
    assert_eq!(running.id, local);
    fs::write(src.join("a.txt"), "cont").expect("half-written");
    running.progress.writing_for_tests(Some(&src.join("a.txt")));
    // Kept when the queue changes, and while a transfer runs.
    bench.send(Message::Frame(std::time::Instant::now()));
    let kept = crate::transfer_saved::read(&file);
    assert_eq!(kept.len(), 2);
    assert_eq!(
        kept[0].partial.as_deref(),
        Some(src.join("a.txt").as_path())
    );
    assert_eq!(kept[1].sources, photos);

    // The next start: both offered, the list open; a move on one disk under way beside.
    let mut next = Bench::new("transfers-next");
    next.app.restore_transfers(file.clone());
    assert!(next.app.transfers_open);
    let left: Vec<State> = next
        .app
        .queue
        .jobs
        .iter()
        .map(|j| j.state.clone())
        .collect();
    assert_eq!(left, [State::Interrupted, State::Interrupted]);
    let (resumed, dropped) = (next.app.queue.jobs[0].id, next.app.queue.jobs[1].id);
    let report = PathBuf::from("/home/moi/Documents/rapport annuel.pdf");
    let renaming = next.app.queue.push(
        vec![report],
        PathBuf::from("/home/moi/Archives"),
        true,
        Taken::KeepBoth,
    );
    next.app.queue.get_mut(renaming).expect("there").instant = true;
    let moving = next.app.queue.start_next().expect("the move");
    next.app.progress = Some(moving.progress.clone());
    for (which, theme, size) in [
        (Theme::Dark, "dark", (1366.0, 768.0)),
        (Theme::Light, "light", (720.0, 460.0)),
    ] {
        let _theme = crate::testing::in_theme(which);
        next.send(Message::Resized(iced::Size::new(size.0, size.1)));
        next.app.settle();
        let _ = capture_at(
            &next.app,
            &format!("evidence-transfers-resume-{theme}-{}", size.0),
            size,
        );
    }
    // The move on one disk: no « Pause » to press.
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let view = next.app.transfers_layer().expect("open");
    let mut ui = simulator::Simulator::with_size(settings, (720.0, 460.0), view);
    use sherlock_ui::texts::evidence as t;
    assert!(ui.find(t::TRANSFER_INSTANT.get()).is_ok());
    assert!(ui.find(t::ABANDON.get()).is_ok());
    assert!(ui.find(t::PAUSE.get()).is_err(), "nothing to pause");
    drop(ui);
    next.app.queue.finish(renaming, Ok(()));
    next.app.progress = None;
    // « Reprendre »: the half-written a.txt to the trash, the copy whole, under its name.
    next.send(Message::Transfers(TransferMessage::Retry(resumed)));
    assert_eq!(
        next.app.queue.get(resumed).map(|j| j.state.clone()),
        Some(State::Done)
    );
    assert_eq!(read(&src.join("a.txt")), "contenu de a");
    assert!(!src.join("a (copie).txt").exists());
    // « Abandonner »: nothing left, the file goes.
    next.send(Message::Transfers(TransferMessage::Remove(dropped)));
    assert!(next.app.queue.get(dropped).is_none());
    assert!(!file.exists());
}

/// Lot E-43: a saved server changed, starred and removed from « Serveurs », in the vault and
/// OpenSSH's file Inquiry reads; Evidence's connections in the vault's history; a long name cut
/// in the sidebar; a bookmark renamed in place.
#[test]
fn a_saved_server_is_changed_starred_and_removed_from_evidence() {
    use crate::app::{Command, HostField, HostMessage, MenuItem, ServerMessage};
    use remote_hosts::Bookmark;
    use remote_hosts::store::{Host, Store};
    use sherlock_ui::texts::evidence as t;
    let mut bench = Bench::new("hosts-edit");
    let places = crate::hosts::Places::new(&bench.path("config"), bench.tmp.path());
    let mut store = Store::load(&places.store).expect("empty");
    let mut nas = Host::new("nas.local");
    nas.alias = "nas".into();
    nas.name = "Serveur de sauvegarde de la maison de campagne".into();
    nas.user = Some("ada".into());
    nas.bookmarks = vec![Bookmark {
        name: "www".into(),
        path: "/srv/www".into(),
    }];
    let mut freebox = Host::new("freebox.local");
    freebox.alias = "freebox".into();
    freebox.name = "Freebox".into();
    freebox.protocol = remote_hosts::Protocol::Ftp;
    for host in [nas, freebox] {
        store.upsert(host, None, &[]).expect("saved");
    }
    store.save(&places.store).expect("written");
    bench.app.remote.places = Some(places.clone());
    bench.send(Message::Server(ServerMessage::Hosts(crate::hosts::read(
        &places,
    ))));
    let vault = || Store::load(&places.store).expect("the vault");
    let labels = |bench: &Bench| -> Vec<&'static str> {
        bench
            .app
            .menu_items(false)
            .into_iter()
            .filter_map(|item| match item {
                MenuItem::Action { label, .. } => Some(label),
                _ => None,
            })
            .collect()
    };

    // The menu of a saved server: its entries.
    bench.send(Message::Server(ServerMessage::ShowPage));
    bench.send(Message::Host(HostMessage::Menu("nas".into())));
    assert_eq!(
        labels(&bench),
        [
            t::OPEN.get(),
            t::HOST_EDIT.get(),
            t::ADD_FAVOURITE.get(),
            t::HOST_REMOVE.get()
        ]
    );
    bench.send(Message::Run(Command::HostEdit));
    let sheet = bench.app.remote.editing.clone().expect("the sheet");
    assert_eq!(
        (sheet.machine.as_str(), sheet.user.as_str(), sheet.ssh),
        ("nas.local", "ada", true)
    );
    let input = |bench: &mut Bench, field, text: &str| {
        bench.send(Message::Host(HostMessage::Input(field, text.into())));
    };
    // A space in the machine: said in words, nothing written.
    input(&mut bench, HostField::Machine, "nas lan");
    bench.send(Message::Host(HostMessage::Save));
    let said = bench
        .app
        .remote
        .editing
        .as_ref()
        .and_then(|s| s.error.clone());
    assert_eq!(said, Some(t::host_invalid(t::CONNECT_HOST.get())));
    assert_eq!(vault().get("nas").expect("nas").hostname, "nas.local");
    input(&mut bench, HostField::Machine, "nas.lan");
    input(&mut bench, HostField::Port, "2200");
    input(&mut bench, HostField::Group, "Maison");
    input(&mut bench, HostField::Bookmark(0), "Site web");
    bench.send(Message::Host(HostMessage::Favourite(true)));
    for (which, theme, size) in [
        (Theme::Dark, "dark", (1366.0, 768.0)),
        (Theme::Light, "light", (720.0, 600.0)),
    ] {
        let _theme = crate::testing::in_theme(which);
        bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
        bench.app.settle();
        let _ = capture_at(
            &bench.app,
            &format!("evidence-host-edit-{theme}-{}", size.0),
            size,
        );
    }
    bench.send(Message::Host(HostMessage::Save));
    assert!(bench.app.remote.editing.is_none());
    let nas = vault().get("nas").cloned().expect("the same alias");
    assert_eq!(
        (
            nas.hostname.as_str(),
            nas.port,
            nas.group.as_deref(),
            nas.favourite,
            nas.bookmarks[0].name.as_str()
        ),
        ("nas.lan", Some(2200), Some("Maison"), true, "Site web")
    );
    let ssh = fs::read_to_string(places.ssh_dir.join("sherlockos-hosts")).expect("for OpenSSH");
    assert!(ssh.contains("HostName nas.lan"));

    // The star of a card: the FTP server a favourite too.
    bench.send(Message::Host(HostMessage::Star("freebox".into(), true)));
    assert!(vault().get("freebox").expect("freebox").favourite);

    // A connection by Evidence, in the history Inquiry shows.
    let root = bench.path("run/nas");
    fs::create_dir_all(&root).expect("folder");
    let address = crate::remote::Address::new(crate::remote::Protocol::Sftp, "nas");
    bench.send(Message::Server(ServerMessage::Mounted(
        address,
        Ok(crate::remote::Mounted {
            root: root.clone(),
            folder: root,
        }),
    )));
    let visits: Vec<(String, String, bool)> = vault()
        .recent()
        .map(|v| (v.alias.clone(), v.by.clone(), v.failed))
        .collect();
    assert_eq!(visits, [("nas".into(), "evidence".into(), false)]);

    // A bookmark renamed in the sidebar: its menu, its field, Enter.
    bench.send(Message::Host(HostMessage::MarkMenu(
        "nas".into(),
        "/srv/www".into(),
    )));
    assert_eq!(labels(&bench), [t::RENAME.get(), t::REMOVE_BOOKMARK.get()]);
    bench.send(Message::Run(Command::MarkRename));
    assert!(bench.app.remote.renaming_mark.is_some());
    bench.send(Message::Host(HostMessage::MarkInput("Le site".into())));
    // The sidebar as it looks: the long name cut, the bookmark's field in its row.
    for (which, theme, size) in [
        (Theme::Dark, "dark", (1366.0, 768.0)),
        (Theme::Light, "light", (720.0, 600.0)),
    ] {
        let _theme = crate::testing::in_theme(which);
        bench.send(Message::Resized(iced::Size::new(size.0, size.1)));
        bench.app.settle();
        let _ = capture_at(
            &bench.app,
            &format!("evidence-bookmark-rename-{theme}-{}", size.0),
            size,
        );
    }
    bench.send(Message::Host(HostMessage::MarkSubmit));
    assert_eq!(
        vault().get("nas").expect("nas").bookmarks[0].name,
        "Le site"
    );
    // Escape gives up.
    bench.send(Message::Host(HostMessage::MarkMenu(
        "nas".into(),
        "/srv/www".into(),
    )));
    bench.send(Message::Run(Command::MarkRename));
    bench.send(Message::Host(HostMessage::MarkInput("Autre".into())));
    bench.send(Message::Escaped);
    assert!(bench.app.remote.renaming_mark.is_none());
    assert_eq!(
        vault().get("nas").expect("nas").bookmarks[0].name,
        "Le site"
    );

    // Removed from the page with the keyboard: the question first, then gone everywhere.
    bench.send(Message::Server(ServerMessage::ShowPage));
    bench.press(Named::ArrowDown);
    let chosen = bench.app.remote.page_rows()[0].alias.clone();
    bench.press(Named::Delete);
    let asked = bench
        .app
        .remote
        .confirm_remove
        .as_ref()
        .map(|h| h.alias.clone());
    assert_eq!(asked, chosen);
    bench.send(Message::Host(HostMessage::RemoveCancel));
    assert_eq!(vault().hosts.len(), 2);
    bench.send(Message::Host(HostMessage::Menu("nas".into())));
    bench.send(Message::Run(Command::HostRemove));
    {
        let _theme = crate::testing::in_theme(Theme::Dark);
        bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
        bench.app.settle();
        let _ = capture_at(
            &bench.app,
            "evidence-host-remove-dark-1366",
            (1366.0, 768.0),
        );
    }
    bench.send(Message::Host(HostMessage::RemoveConfirm));
    assert!(vault().get("nas").is_none());
    assert!(bench.app.remote.hosts.iter().all(|h| h.alias != "nas"));
    let ssh = fs::read_to_string(places.ssh_dir.join("sherlockos-hosts")).unwrap_or_default();
    assert!(!ssh.contains("nas.lan"));
}

/// Lot PZ-06: at the largest text size offered, 150 %, the window keeps its layout: the
/// sidebar, the path bar, the columns and the menu. In a process of its own, where the text
/// size is the process's. Captures: `evidence-large-text`, `evidence-large-text-menu`.
#[test]
fn the_window_keeps_its_layout_at_the_largest_text() {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "--exact",
            "scenarios::captures_at_the_largest_text",
            "--ignored",
        ])
        .env("SHERLOCKOS_LARGEST_TEXT", "1")
        .output()
        .expect("the child test");
    let text = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}\n{errors}");
    // A misspelt name would run nothing and succeed.
    assert!(text.contains("1 passed"), "{text}");
}

#[test]
#[ignore = "run by the_window_keeps_its_layout_at_the_largest_text, in a process of its own"]
fn captures_at_the_largest_text() {
    if std::env::var_os("SHERLOCKOS_LARGEST_TEXT").is_none() {
        println!("skipped: run by its parent test");
        return;
    }
    sherlock_ui::typography::set_scale(1.5);
    let _theme = crate::testing::in_theme(Theme::Dark);
    let mut bench = bench_with_files("large-text", 4);
    click_with(&mut bench, "a.txt", Modifiers::empty());
    bench.app.settle();
    capture(&bench.app, "evidence-large-text");
    // On a.txt, still selected: the panel shows no path, whose folder changes from run to run.
    bench.send(Message::Cursor(iced::Point::new(520.0, 230.0)));
    bench.send(Message::RightClick(Some(1)));
    bench.app.settle();
    capture(&bench.app, "evidence-large-text-menu");
}

/// Lot E-46: an edge between two headers of the list follows the pointer, the name giving or
/// taking the room and never narrower than its least; a double click fits a column to its
/// content; the widths are kept in the views file and read again at the next start.
#[test]
fn the_list_columns_are_sized_by_hand_and_remembered() {
    use crate::widths::{Edge, LIST_MIN};
    let mut bench = views_bench("widths-list", 4);
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    bench.app.settle();
    let size = metrics::LIST_COLUMNS[crate::layout::SIZE];
    // The edge left of « Taille » taken at x = 900, dragged 60 pixels to the left.
    bench.send(Message::Cursor(iced::Point::new(900.0, 100.0)));
    bench.send(Message::ColumnEdge(Edge::List(crate::layout::SIZE)));
    assert!(bench.app.resizing.is_some());
    bench.send(Message::Cursor(iced::Point::new(840.0, 100.0)));
    assert_eq!(
        bench.app.view_memory.widths.list[crate::layout::SIZE],
        size + 60.0
    );
    let _ = bench.app.view();
    // Too far to the left: the name keeps its least; too far right, the column its own.
    bench.send(Message::Cursor(iced::Point::new(-2000.0, 100.0)));
    let width = bench.app.panes_width();
    let panes = bench.app.panes();
    assert_eq!(
        panes.columns, [true; 4],
        "nothing folds while an edge is dragged"
    );
    assert!(panes.name_width(width) >= sherlock_ui::evidence::NAME_MIN_WIDTH - 1.0);
    bench.send(Message::Cursor(iced::Point::new(3000.0, 100.0)));
    assert_eq!(
        bench.app.view_memory.widths.list[crate::layout::SIZE],
        LIST_MIN[crate::layout::SIZE]
    );
    bench.send(Message::Cursor(iced::Point::new(840.0, 100.0)));
    bench.send(Message::Released);
    assert!(bench.app.resizing.is_none());
    capture_at(&bench.app, "evidence-columns-sized-list", (1366.0, 768.0));
    // A double click on the edge of « Modifié » fits its dates and its header.
    bench.send(Message::ColumnFit(Edge::List(crate::layout::MODIFIED)));
    let fitted = bench.app.view_memory.widths.list[crate::layout::MODIFIED];
    let date = &bench.app.entries[0].labels.date;
    let needed = sherlock_ui::ellipsis::width(date, typography::ui(), typography::ui_size());
    assert!(
        fitted >= needed && fitted >= LIST_MIN[0],
        "{fitted} < {needed}"
    );
    // Kept: the views file says it, and the next start reads it.
    let file = bench.path("xdg/config/evidence/views");
    let kept = crate::views::read(&file);
    assert_eq!(kept.widths, bench.app.view_memory.widths);
    assert_eq!(kept.widths.list[crate::layout::SIZE], size + 60.0);
    // The menu's « Largeur des colonnes par défaut » brings them back.
    bench.send(Message::Run(crate::app::Command::ResetColumns));
    assert_eq!(bench.app.view_memory.widths.list, metrics::LIST_COLUMNS);
    assert!(bench.app.menubar_state().sizable_columns);
    let items = bench.app.submenu_items(crate::app::Sub::View);
    assert!(items.iter().any(|i| matches!(
        i,
        crate::app::MenuItem::Action {
            command: crate::app::Command::FitColumns,
            ..
        }
    )));
}

/// Lot E-46: in the columns view each column has its own edge, on its right; Alt gives every
/// column the width; a double click fits a column to its names; the columns that fit follow.
#[test]
fn each_column_of_the_columns_view_has_its_width() {
    use crate::app::ViewMode;
    use crate::widths::{Edge, MILLER_MAX};
    use sherlock_ui::evidence as more;
    let mut bench = views_bench("widths-columns", 3);
    fs::create_dir_all(bench.path("projet/dossier/un-sous-dossier-au-nom-vraiment-tres-long"))
        .expect("folders");
    crate::testing::still(&bench.path(""));
    bench.send(Message::Resized(iced::Size::new(1920.0, 1080.0)));
    bench.send(Message::Go(Location::Folder(bench.path("projet/dossier"))));
    bench.ctrl("3");
    assert_eq!(bench.app.view_mode, ViewMode::Columns);
    let before = bench.app.ancestor_room();
    let here = bench.app.column_dirs.len();
    let left = bench.app.shown_column_left();
    // The edge right of the folder shown, dragged 100 pixels to the right.
    let edge = left + more::COLUMN_WIDTH;
    bench.send(Message::Cursor(iced::Point::new(edge, 200.0)));
    bench.send(Message::ColumnEdge(Edge::Miller(here)));
    bench.send(Message::Cursor(iced::Point::new(edge + 100.0, 200.0)));
    bench.send(Message::Released);
    assert_eq!(
        bench.app.view_memory.widths.miller_at(here),
        more::COLUMN_WIDTH + 100.0
    );
    // Only the column of the folder shown holds its items, at its new width.
    let y = metrics::LIST_TOP_GAP + 1.0;
    assert_eq!(bench.app.item_at(edge + 50.0, y), Some(0));
    // No capture: the columns above list the system temporary folder, never twice the same.
    // A double click fits the column to its longest name.
    bench.send(Message::ColumnFit(Edge::Miller(here)));
    let fitted = bench.app.view_memory.widths.miller_at(here);
    let name = sherlock_ui::ellipsis::width(
        "un-sous-dossier-au-nom-vraiment-tres-long",
        typography::ui_medium(),
        typography::ui_size(),
    );
    assert!(fitted > name, "{fitted} <= {name}");
    // Alt held: every column takes the width; fewer folders above then fit.
    bench.send(Message::Modifiers(iced::keyboard::Modifiers::ALT));
    bench.send(Message::Cursor(iced::Point::new(0.0, 200.0)));
    bench.send(Message::ColumnEdge(Edge::Miller(0)));
    bench.send(Message::Cursor(iced::Point::new(5000.0, 200.0)));
    bench.send(Message::Released);
    bench.send(Message::Modifiers(iced::keyboard::Modifiers::empty()));
    assert!((0..4).all(|p| bench.app.view_memory.widths.miller_at(p) == MILLER_MAX));
    assert!(bench.app.ancestor_room() <= before);
    let kept = crate::views::read(&bench.path("xdg/config/evidence/views"));
    assert_eq!(kept.widths.miller_at(0), MILLER_MAX);
    bench.send(Message::Run(crate::app::Command::ResetColumns));
    assert_eq!(
        bench.app.view_memory.widths.miller_at(0),
        more::COLUMN_WIDTH
    );
}

/// iCloud Drive (lot IC-07), a folder named as the service mounts it: « iCloud » in the
/// sidebar, the path bar from « iCloud Drive », a cloud beside a file in iCloud only, the
/// menu's « Télécharger maintenant », « Conserver le téléchargement » and « Libérer de
/// l'espace » as the states allow, the question before deleting, the banner offline, the card
/// without an account. Captures: `evidence-icloud-{drive,menu,offline,card}-{dark,light}`.
#[test]
fn icloud_drive_shows_its_states_its_menu_its_banner_and_its_card() {
    use crate::icloud::{Account, Ask, FileState, Standing};
    let mut bench = Bench::new("icloud");
    let root = bench.path("run/icloud/iCloud Drive");
    crate::icloud::set_test_root(&root);
    fs::create_dir_all(root.join("Documents")).expect("folders");
    for (name, state) in [
        ("Budget.numbers", FileState::Cloud),
        ("Notes.txt", FileState::Local),
        ("Plan.pdf", FileState::Kept),
        ("Photo.jpg", FileState::Downloading),
        ("Rapport.txt", FileState::Uploading),
    ] {
        fs::write(root.join(name), "iCloud").expect("write");
        crate::icloud::set_test_state(&root.join(name), state);
    }
    bench.app.icloud_section = true;
    bench.send(Message::ICloud(Account {
        standing: Standing::Ready,
        pending: 0,
    }));
    bench.send(Message::Go(Location::Folder(root.clone())));
    bench.still();
    let crumbs: Vec<String> = bench.app.breadcrumb().into_iter().map(|(n, _)| n).collect();
    assert_eq!(crumbs, ["iCloud Drive"]);
    bench.send(Message::Go(Location::Folder(root.join("Documents"))));
    let crumbs: Vec<String> = bench.app.breadcrumb().into_iter().map(|(n, _)| n).collect();
    assert_eq!(crumbs, ["iCloud Drive", "Documents"]);
    bench.send(Message::Go(Location::Folder(root.clone())));
    bench.still();
    let state = |bench: &Bench, name: &str| {
        let entry = bench.app.entries.iter().find(|e| e.name == name);
        entry.and_then(|e| e.cloud)
    };
    assert_eq!(state(&bench, "Budget.numbers"), Some(FileState::Cloud));
    assert_eq!(state(&bench, "Plan.pdf"), Some(FileState::Kept));
    // A folder of iCloud Drive is not opened to count its items.
    let documents = bench.app.entries.iter().find(|e| e.name == "Documents");
    assert_eq!(documents.and_then(|e| e.children), None);
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.app.settle();
        capture(&bench.app, &format!("evidence-icloud-drive-{theme}"));
    }

    // In iCloud only: download it, keep it; nothing to free up.
    bench.select("Budget.numbers");
    bench.key(Key::Named(Named::ContextMenu), Modifiers::empty());
    let labels = open_menu(&bench);
    for wanted in [
        "Télécharger maintenant",
        "Conserver le téléchargement",
        "-Libérer de l'espace",
        "Supprimer…",
    ] {
        assert!(labels.iter().any(|l| l == wanted), "{wanted} in {labels:?}");
    }
    bench.press(Named::Escape);
    // Kept: ticked, and its click takes it back.
    bench.select("Plan.pdf");
    let items = bench.app.menu_items(true);
    let keep = items.iter().find_map(|item| match item {
        crate::app::MenuItem::Action {
            command: crate::app::Command::ICloud(Ask::Keep(on)),
            checked,
            ..
        } => Some((*on, *checked)),
        _ => None,
    });
    assert_eq!(keep, Some((false, true)));
    let labels = menu_labels(&items);
    assert!(labels.contains(&"-Télécharger maintenant".to_owned()));
    assert!(labels.contains(&"Libérer de l'espace".to_owned()));
    // The preview would show the folder of the run.
    bench.app.show_preview = false;
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.send(Message::Cursor(iced::Point::new(420.0, 190.0)));
        bench.send(Message::RightClick(Some(1)));
        bench.app.settle();
        capture(&bench.app, &format!("evidence-icloud-menu-{theme}"));
        bench.send(Message::CloseMenu);
    }

    // Deleting asks first: iCloud keeps the items 30 days in « Suppressions récentes ».
    bench.select("Notes.txt");
    bench.press(Named::Delete);
    assert!(bench.app.remote.confirm_delete.is_some());
    bench.press(Named::Escape);
    assert!(root.join("Notes.txt").exists());
    assert!(!bench.path("donnees/Trash/files/Notes.txt").exists());

    // Offline: the banner, with the files waiting; nothing can be downloaded.
    bench.send(Message::ICloud(Account {
        standing: Standing::Offline,
        pending: 2,
    }));
    assert!(bench.app.icloud_banner_shown());
    bench.select("Budget.numbers");
    let labels = menu_labels(&bench.app.menu_items(true));
    assert!(labels.contains(&"-Télécharger maintenant".to_owned()));
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.app.selection.clear();
        bench.app.settle();
        capture(&bench.app, &format!("evidence-icloud-offline-{theme}"));
    }

    // No account: the card in the listing's place, its button to Control Room.
    bench.send(Message::ICloud(Account {
        standing: Standing::SignedOut,
        pending: 0,
    }));
    assert!(bench.app.icloud_card_shown());
    assert!(!bench.app.icloud_banner_shown());
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.app.settle();
        capture(&bench.app, &format!("evidence-icloud-card-{theme}"));
    }
    // Elsewhere, nothing of it.
    bench.send(Message::Go(Location::Folder(bench.path("projet"))));
    assert!(!bench.app.icloud_card_shown());
    let labels = menu_labels(&bench.app.menu_items(true));
    assert!(!labels.iter().any(|l| l.contains("Télécharger maintenant")));
}

/// A photo as Apple renders it, for the captures of Photos iCloud: a sky, a sun or a moon, a
/// horizon, in the colours of `palette`.
fn rendering(path: &Path, palette: [[u8; 3]; 3]) {
    let [sky, ground, sun] = palette;
    let (width, height) = (360u32, 270u32);
    let picture = image::RgbImage::from_fn(width, height, |x, y| {
        let (fx, fy) = (x as f32 / width as f32, y as f32 / height as f32);
        let horizon = 0.62 + 0.06 * (fx * 6.0).sin();
        let (dx, dy) = (fx - 0.68, fy - 0.32);
        if dx * dx + dy * dy * 0.56 < 0.008 {
            return image::Rgb(sun);
        }
        let (from, light) = if fy < horizon {
            (sky, 1.0 - fy / horizon * 0.35)
        } else {
            (ground, 0.85 - (fy - horizon) * 0.6)
        };
        image::Rgb(from.map(|c| (f32::from(c) * light).min(255.0) as u8))
    });
    picture.save(path).expect("rendering");
}

/// Photos iCloud (lot IC-09), a folder named as the service mounts it: « Photos iCloud » under
/// « iCloud Drive » in the sidebar, the path bar from « Photos iCloud », a month of
/// « Photothèque » as a grid of Apple's renderings, a HEIC and a video in iCloud only shown
/// without their originals, the gallery's large picture from the rendering, a menu without what
/// writes and with « Copier dans Images », a deletion refused, the banner while the library
/// loads, the card without an account. Captures:
/// `evidence-icloud-photos-{grid,menu,gallery,loading,card}-{dark,light}`.
#[test]
fn icloud_photos_shows_its_grid_its_menu_its_banners_and_its_card() {
    use crate::app::{Command, ViewMode};
    use crate::icloud::{Account, FileState, Library, Rendering, Standing};
    use crate::preview::Preview;
    let mut bench = Bench::new("icloud-photos");
    crate::icloud::set_test_root(&bench.path("run/icloud/iCloud Drive"));
    let root = bench.path("run/icloud/Photos iCloud");
    crate::icloud::set_test_photos_root(&root);
    crate::icloud::set_test_library(Library::Ready);
    let month = root.join("Photothèque/2026/2026-12 décembre");
    for folder in [
        month.clone(),
        root.join("Photothèque/2026/2026-11 novembre"),
        root.join("Favoris"),
        root.join("Vidéos"),
        root.join("Albums/Famille"),
        root.join(".renderings"),
    ] {
        fs::create_dir_all(folder).expect("folders");
    }
    let photos: [(&str, FileState, [[u8; 3]; 3]); 8] = [
        (
            "Café\u{2215}Plage.JPG",
            FileState::Local,
            [[120, 190, 235], [236, 214, 160], [255, 250, 225]],
        ),
        (
            "IMG_0042.HEIC",
            FileState::Cloud,
            [[250, 150, 90], [70, 60, 110], [255, 236, 170]],
        ),
        (
            "IMG_0042.MOV",
            FileState::Cloud,
            [[250, 150, 90], [70, 60, 110], [255, 236, 170]],
        ),
        (
            "IMG_0043.MOV",
            FileState::Cloud,
            [[150, 200, 160], [40, 110, 60], [250, 250, 210]],
        ),
        (
            "IMG_0044.PNG",
            FileState::Cloud,
            [[235, 238, 245], [200, 205, 220], [90, 130, 250]],
        ),
        (
            "IMG_0047.HEIC",
            FileState::Cloud,
            [[160, 190, 230], [110, 120, 140], [255, 255, 255]],
        ),
        (
            "IMG_0048.HEIC",
            FileState::Downloading,
            [[25, 30, 70], [40, 40, 60], [240, 240, 200]],
        ),
        (
            "IMG_0049.JPG",
            FileState::Cloud,
            [[255, 200, 120], [200, 90, 60], [255, 245, 200]],
        ),
    ];
    for (i, (name, state, palette)) in photos.iter().enumerate() {
        let photo = month.join(name);
        fs::write(&photo, "an original").expect("write");
        crate::icloud::set_test_state(&photo, *state);
        let picture = root.join(format!(".renderings/{i}-medium.jpg"));
        rendering(&picture, *palette);
        crate::icloud::set_test_rendering(&photo, Rendering::Thumbnail, &picture);
        crate::icloud::set_test_rendering(&photo, Rendering::Preview, &picture);
    }
    bench.app.icloud_section = true;
    bench.send(Message::Resized(iced::Size::new(1366.0, 768.0)));
    bench.send(Message::ICloud(Account {
        standing: Standing::Ready,
        pending: 0,
    }));
    bench.send(Message::Go(Location::Folder(root.clone())));
    bench.still();
    assert_eq!(
        bench.names(),
        ["Albums", "Favoris", "Photothèque", "Vidéos"]
    );
    let crumbs: Vec<String> = bench.app.breadcrumb().into_iter().map(|(n, _)| n).collect();
    assert_eq!(crumbs, ["Photos iCloud"]);
    // The grid by default, as Photos shows a library.
    assert_eq!(bench.app.view_mode, ViewMode::Icons);
    bench.send(Message::Go(Location::Folder(month.clone())));
    bench.still();
    let crumbs: Vec<String> = bench.app.breadcrumb().into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        crumbs,
        ["Photos iCloud", "Photothèque", "2026", "2026-12 décembre"]
    );
    assert_eq!(bench.app.view_mode, ViewMode::Icons);
    // In iCloud only, a HEIC and a video still show their picture: Apple's rendering.
    let entry = |bench: &Bench, name: &str| {
        bench
            .app
            .entries
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .expect("listed")
    };
    for name in ["IMG_0042.HEIC", "IMG_0043.MOV", "Café\u{2215}Plage.JPG"] {
        assert!(
            bench.app.thumbnails.get(&entry(&bench, name)).is_some(),
            "{name} has its thumbnail"
        );
    }
    assert_eq!(entry(&bench, "IMG_0042.HEIC").cloud, Some(FileState::Cloud));
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.app.settle();
        capture_at(
            &bench.app,
            &format!("evidence-icloud-photos-grid-{theme}"),
            (1366.0, 768.0),
        );
    }

    // The menu: what reads and what copies out, iCloud's download; nothing that writes.
    bench.click("IMG_0042.HEIC");
    bench.key(Key::Named(Named::ContextMenu), Modifiers::empty());
    let labels = open_menu(&bench);
    for wanted in [
        "Ouvrir",
        "Télécharger maintenant",
        "-Libérer de l'espace",
        "Copier",
        "Copier dans Images",
    ] {
        assert!(labels.iter().any(|l| l == wanted), "{wanted} in {labels:?}");
    }
    for refused in [
        "Couper",
        "Renommer",
        "Dupliquer",
        "Supprimer…",
        "Conserver le téléchargement",
    ] {
        assert!(
            !labels.iter().any(|l| l.contains(refused)),
            "{refused} in {labels:?}"
        );
    }
    bench.press(Named::Escape);
    // Downloaded: it can be freed.
    bench.click("Café\u{2215}Plage.JPG");
    let labels = menu_labels(&bench.app.menu_items(true));
    assert!(labels.contains(&"Libérer de l'espace".to_owned()));
    // Nothing is made in the folder.
    bench.app.selection.clear();
    let labels = menu_labels(&bench.app.menu_items(false));
    assert!(!labels.iter().any(|l| l.contains("Nouveau dossier")));
    bench.app.show_preview = false;
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.send(Message::Cursor(iced::Point::new(470.0, 230.0)));
        bench.send(Message::RightClick(Some(1)));
        bench.app.settle();
        capture_at(
            &bench.app,
            &format!("evidence-icloud-photos-menu-{theme}"),
            (1366.0, 768.0),
        );
        bench.send(Message::CloseMenu);
    }
    bench.app.show_preview = true;

    // Deleting, renaming, pasting are refused, and the way out is said.
    bench.click("IMG_0042.HEIC");
    bench.press(Named::Delete);
    assert!(bench.app.remote.confirm_delete.is_none());
    assert!(month.join("IMG_0042.HEIC").exists());
    let said = bench.app.notice.clone().expect("said");
    assert!(said.text.contains("lecture seule"), "{}", said.text);
    bench.press(Named::F2);
    assert!(bench.app.renaming.is_none());
    bench.app.notice = None;

    // The gallery: the large picture of a HEIC in iCloud only, from its rendering.
    bench.send(Message::Run(Command::View(ViewMode::Gallery)));
    assert_eq!(bench.selected(), ["IMG_0042.HEIC"]);
    assert!(matches!(bench.app.preview, Preview::Image(_)));
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.app.settle();
        capture_at(
            &bench.app,
            &format!("evidence-icloud-photos-gallery-{theme}"),
            (1366.0, 768.0),
        );
    }
    bench.send(Message::Run(Command::View(ViewMode::Icons)));

    // The first walk of a large library: its banner, with the count.
    crate::icloud::set_test_library(Library::Loading {
        done: 1200,
        total: 15_000,
    });
    bench.send(Message::Go(Location::Folder(root.join("Photothèque/2026"))));
    bench.still();
    assert!(bench.app.icloud_banner_shown());
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.app.settle();
        capture_at(
            &bench.app,
            &format!("evidence-icloud-photos-loading-{theme}"),
            (1366.0, 768.0),
        );
    }
    // Ready: no banner.
    crate::icloud::set_test_library(Library::Ready);
    bench.still();
    assert!(!bench.app.icloud_banner_shown());

    // No account: the card of the photos, its button to Control Room.
    bench.send(Message::Go(Location::Folder(root.clone())));
    bench.send(Message::ICloud(Account {
        standing: Standing::SignedOut,
        pending: 0,
    }));
    assert!(bench.app.icloud_card_shown());
    for (which, theme) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = crate::testing::in_theme(which);
        bench.app.settle();
        capture_at(
            &bench.app,
            &format!("evidence-icloud-photos-card-{theme}"),
            (1366.0, 768.0),
        );
    }
}
