//! The desktop without a screen (lot DK-01): its items read from a folder, laid on the grid,
//! selected with the pointer and the keyboard, moved, arranged, and drawn.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::time::Duration;

    use desktop_icons::app::{Desktop, KeyPress, Message, Pointer, Sources};
    use desktop_icons::grid::{Arrow, Slot};
    use desktop_icons::items::Arrange;
    use desktop_icons::pictures::Found;
    use evidence::icons::AppIcon;
    use iced::widget::container;
    use iced::widget::image::Handle;
    use iced::{Element, Length, Point, Size, keyboard, mouse};
    use iced_test::simulator::Simulator;
    use sherlock_ui::color::{self, Theme};
    use sherlock_ui::folder::Folder;
    use sherlock_ui::theme;

    /// A capture sets the active theme: one at a time.
    static THEME: Mutex<()> = Mutex::new(());

    fn in_theme(which: Theme) -> MutexGuard<'static, ()> {
        let guard = THEME.lock().unwrap_or_else(PoisonError::into_inner);
        color::set_active(which);
        guard
    }

    /// A desktop folder of its own for each test.
    struct Folder_ {
        path: PathBuf,
    }

    impl Folder_ {
        fn new(name: &str, files: &[&str], folders: &[&str]) -> Self {
            let path =
                std::env::temp_dir().join(format!("desktop-icons-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            for (i, file) in files.iter().enumerate() {
                std::fs::write(path.join(file), "x".repeat(i + 1)).unwrap();
            }
            for folder in folders {
                std::fs::create_dir_all(path.join(folder)).unwrap();
            }
            Self { path }
        }
    }

    impl Drop for Folder_ {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    const SIZE: Size = Size::new(820.0, 520.0);

    /// A desktop showing `folder`, read and laid at `SIZE`, still (no animation).
    fn desktop(folder: &Path, positions: Option<PathBuf>) -> Desktop {
        sherlock_ui::motion::set_thread_still(Some(true));
        let mut desktop = Desktop::new(Sources {
            folder: Some(folder.to_path_buf()),
            positions,
            ..Sources::default()
        });
        desktop.clock = Some(Duration::from_secs(10));
        let entries = desktop_icons::items::read(folder).unwrap();
        let _ = desktop.update(Message::Read(0, Ok(Arc::new(entries))));
        let _ = desktop.update(Message::Resized(SIZE));
        desktop
    }

    fn names(desktop: &Desktop) -> Vec<&str> {
        desktop.entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn index(desktop: &Desktop, name: &str) -> usize {
        desktop.entries.iter().position(|e| e.name == name).unwrap()
    }

    fn icon_center(desktop: &Desktop, name: &str) -> Point {
        desktop
            .grid
            .icon_box(desktop.slots[index(desktop, name)])
            .center()
    }

    fn click(desktop: &mut Desktop, at: Point, modifiers: keyboard::Modifiers) {
        let _ = desktop.update(Message::Modifiers(modifiers));
        let _ = desktop.update(Message::Pointer(Pointer::Moved(at)));
        let _ = desktop.update(Message::Pointer(Pointer::Pressed(mouse::Button::Left)));
        let _ = desktop.update(Message::Pointer(Pointer::Released(mouse::Button::Left)));
        let _ = desktop.update(Message::Modifiers(keyboard::Modifiers::default()));
    }

    fn drag(desktop: &mut Desktop, from: Point, to: Point) {
        let _ = desktop.update(Message::Pointer(Pointer::Moved(from)));
        let _ = desktop.update(Message::Pointer(Pointer::Pressed(mouse::Button::Left)));
        let middle = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
        let _ = desktop.update(Message::Pointer(Pointer::Moved(middle)));
        let _ = desktop.update(Message::Pointer(Pointer::Moved(to)));
        let _ = desktop.update(Message::Pointer(Pointer::Released(mouse::Button::Left)));
    }

    fn selected(desktop: &Desktop) -> Vec<&str> {
        desktop
            .selection
            .iter()
            .map(|i| desktop.entries[i].name.as_str())
            .collect()
    }

    #[test]
    fn the_items_fill_the_grid_from_the_top_right_folders_and_files_by_name() {
        let folder = Folder_::new("fill", &["b.txt", "a10.txt", "a2.txt"], &["Projet"]);
        let desktop = desktop(&folder.path, None);
        assert_eq!(names(&desktop), ["a2.txt", "a10.txt", "b.txt", "Projet"]);
        assert_eq!(desktop.slots[0], Slot::new(0, 0));
        assert_eq!(desktop.slots[1], Slot::new(0, 1));
        let first = desktop.grid.origin(desktop.slots[0]);
        assert!(first.x > SIZE.width / 2.0, "against the right edge");
    }

    #[test]
    fn a_click_selects_ctrl_adds_and_a_click_on_the_desktop_clears() {
        let folder = Folder_::new("click", &["a.txt", "b.txt", "c.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let at = icon_center(&desktop, "a.txt");
        click(&mut desktop, at, keyboard::Modifiers::default());
        assert_eq!(selected(&desktop), ["a.txt"]);
        let at = icon_center(&desktop, "c.txt");
        click(&mut desktop, at, keyboard::Modifiers::CTRL);
        assert_eq!(selected(&desktop), ["a.txt", "c.txt"]);
        let at = icon_center(&desktop, "a.txt");
        click(&mut desktop, at, keyboard::Modifiers::CTRL);
        assert_eq!(selected(&desktop), ["c.txt"]);
        // The anchor is « a », clicked last: Shift takes the range from it.
        let at = icon_center(&desktop, "c.txt");
        click(&mut desktop, at, keyboard::Modifiers::SHIFT);
        assert_eq!(
            selected(&desktop),
            ["a.txt", "b.txt", "c.txt"],
            "a range in the grid's order"
        );
        click(
            &mut desktop,
            Point::new(40.0, 400.0),
            keyboard::Modifiers::default(),
        );
        assert!(desktop.selection.is_empty());
    }

    #[test]
    fn a_press_on_a_selected_item_keeps_the_group_until_the_release() {
        let folder = Folder_::new("group", &["a.txt", "b.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let _ = desktop.update(Message::Key(KeyPress::All));
        assert_eq!(selected(&desktop).len(), 2);
        let at = icon_center(&desktop, "b.txt");
        let _ = desktop.update(Message::Pointer(Pointer::Moved(at)));
        let _ = desktop.update(Message::Pointer(Pointer::Pressed(mouse::Button::Left)));
        assert_eq!(selected(&desktop).len(), 2, "still both while pressed");
        let _ = desktop.update(Message::Pointer(Pointer::Released(mouse::Button::Left)));
        assert_eq!(selected(&desktop), ["b.txt"], "alone after a click");
    }

    #[test]
    fn a_lasso_selects_what_it_crosses() {
        let folder = Folder_::new("lasso", &["a.txt", "b.txt", "c.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let a = icon_center(&desktop, "a.txt");
        let b = icon_center(&desktop, "b.txt");
        // From the left of the column, down across the first two.
        drag(
            &mut desktop,
            Point::new(a.x - 80.0, a.y - 20.0),
            Point::new(a.x, b.y),
        );
        assert_eq!(selected(&desktop), ["a.txt", "b.txt"]);
        assert!(desktop.lasso().is_none(), "gone at the release");
    }

    #[test]
    fn moved_items_keep_their_place_written_for_the_next_session() {
        let folder = Folder_::new("move", &["a.txt", "b.txt"], &[]);
        let places = folder.path.join("places");
        let mut desktop = desktop(&folder.path, Some(places.clone()));
        let from = icon_center(&desktop, "a.txt");
        let target = desktop.grid.icon_box(Slot::new(3, 2)).center();
        drag(&mut desktop, from, target);
        assert_eq!(desktop.slots[index(&desktop, "a.txt")], Slot::new(3, 2));
        assert_eq!(selected(&desktop), ["a.txt"]);
        // The write runs off the interface thread: written here as the task would.
        desktop_icons::positions::save(&places, &desktop.positions).unwrap();
        let again = self::desktop(&folder.path, Some(places));
        assert_eq!(again.slots[index(&again, "a.txt")], Slot::new(3, 2));
        assert_eq!(again.slots[index(&again, "b.txt")], Slot::new(0, 1));
    }

    #[test]
    fn a_group_dropped_on_another_item_goes_around_it() {
        let folder = Folder_::new("around", &["a.txt", "b.txt", "c.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let at = icon_center(&desktop, "a.txt");
        click(&mut desktop, at, keyboard::Modifiers::default());
        let at = icon_center(&desktop, "b.txt");
        click(&mut desktop, at, keyboard::Modifiers::CTRL);
        // Dragged by « a » one row down: « b » would land on « c ».
        let (a, b) = (
            icon_center(&desktop, "a.txt"),
            icon_center(&desktop, "b.txt"),
        );
        drag(&mut desktop, a, b);
        let slots: Vec<Slot> = desktop.slots.clone();
        let c = slots[index(&desktop, "c.txt")];
        assert_eq!(c, Slot::new(0, 2), "the item not moved stays");
        let mut unique = slots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 3, "no two items on one cell");
    }

    #[test]
    fn arrange_by_size_then_align_after_a_move() {
        let folder = Folder_::new(
            "arrange",
            &["small.txt", "middle.txt", "large.txt"],
            &["Dossier"],
        );
        let mut desktop = desktop(&folder.path, None);
        let _ = desktop.arrange(Arrange::Size);
        assert_eq!(
            names(&desktop),
            ["Dossier", "large.txt", "middle.txt", "small.txt"]
        );
        assert_eq!(desktop.positions.arranged, Some(Arrange::Size));
        // A new file comes in the order chosen.
        std::fs::write(folder.path.join("huge.txt"), "x".repeat(100)).unwrap();
        let entries = desktop_icons::items::read(&folder.path).unwrap();
        let _ = desktop.update(Message::Read(0, Ok(Arc::new(entries))));
        let _ = desktop.relayout();
        assert_eq!(names(&desktop)[1], "huge.txt");
        // Moved by hand: the order is left, « Aligner » packs the items from the first cell.
        let from = icon_center(&desktop, "small.txt");
        let target = desktop.grid.icon_box(Slot::new(4, 3)).center();
        drag(&mut desktop, from, target);
        assert_eq!(desktop.positions.arranged, None);
        let _ = desktop.align();
        let mut slots = desktop.slots.clone();
        slots.sort();
        let packed: Vec<Slot> = (0..5).map(|i| desktop.grid.slot(i)).collect();
        assert_eq!(slots, packed);
    }

    #[test]
    fn the_keyboard_walks_the_grid_and_finds_a_name() {
        let folder = Folder_::new("keys", &["alpha.txt", "beta.txt", "écran.png"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let _ = desktop.update(Message::Key(KeyPress::Arrow(Arrow::Down)));
        assert_eq!(selected(&desktop), ["alpha.txt"], "the first item first");
        assert!(desktop.keyboard, "its ring shows");
        let _ = desktop.update(Message::Key(KeyPress::Arrow(Arrow::Down)));
        assert_eq!(selected(&desktop), ["beta.txt"]);
        let _ = desktop.update(Message::Key(KeyPress::Arrow(Arrow::Up)));
        assert_eq!(selected(&desktop), ["alpha.txt"]);
        let _ = desktop.update(Message::Key(KeyPress::Letter(String::from("E"))));
        assert_eq!(selected(&desktop), ["écran.png"], "accents aside");
        let _ = desktop.update(Message::Key(KeyPress::All));
        assert_eq!(selected(&desktop).len(), 3);
        let _ = desktop.update(Message::Key(KeyPress::Escape));
        assert!(desktop.selection.is_empty());
        // The keys of the desktop.
        let key = |name| keyboard::Key::Named(name);
        use desktop_icons::app::key_press;
        use keyboard::key::Named;
        let none = keyboard::Modifiers::default();
        assert_eq!(
            key_press(&key(Named::ArrowLeft), none, None),
            Some(KeyPress::Arrow(Arrow::Left))
        );
        assert_eq!(
            key_press(
                &keyboard::Key::Character("a".into()),
                keyboard::Modifiers::CTRL,
                Some("a")
            ),
            Some(KeyPress::All)
        );
        assert_eq!(
            key_press(
                &keyboard::Key::Character("q".into()),
                keyboard::Modifiers::CTRL,
                Some("q")
            ),
            None
        );
    }

    #[test]
    fn an_item_that_arrives_fades_in_and_one_that_goes_fades_out() {
        let folder = Folder_::new("arrive", &["a.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        sherlock_ui::motion::set_thread_still(Some(false));
        std::fs::write(folder.path.join("new.txt"), "x").unwrap();
        std::fs::remove_file(folder.path.join("a.txt")).unwrap();
        let entries = desktop_icons::items::read(&folder.path).unwrap();
        let _ = desktop.update(Message::Read(0, Ok(Arc::new(entries))));
        assert!(desktop.animating());
        assert_eq!(desktop.leaving.len(), 1);
        let new = desktop.entries[0].clone();
        assert_eq!(desktop.arrival(&new), Some(Duration::ZERO));
        desktop.clock = Some(Duration::from_secs(11));
        let _ = desktop.update(Message::Frame(std::time::Instant::now()));
        assert!(!desktop.animating(), "both done within a second");
        sherlock_ui::motion::set_thread_still(Some(true));
    }

    #[test]
    fn thousands_of_files_are_laid_at_once() {
        let names: Vec<String> = (0..3000).map(|i| format!("file {i}.txt")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let folder = Folder_::new("thousands", &refs, &[]);
        let start = std::time::Instant::now();
        let desktop = desktop(&folder.path, None);
        assert_eq!(desktop.entries.len(), 3000);
        assert!(desktop.shown_items().len() <= desktop.grid.count());
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }

    /// A picture of the theme from its sources.
    fn theme_icon(name: &str) -> AppIcon {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/icons/source")
            .join(format!("{name}.png"));
        AppIcon::Raster(Handle::from_path(path))
    }

    /// A photo: a sky over a beach.
    fn photo() -> Handle {
        let (w, h) = (96u32, 64u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let pixel = if y < h * 2 / 3 {
                    [70 + (y * 2) as u8, 140 + y as u8, 220, 255]
                } else {
                    [230, 200 - (x / 4) as u8, 140, 255]
                };
                rgba.extend_from_slice(&pixel);
            }
        }
        Handle::from_rgba(w, h, rgba)
    }

    /// The sample desktop of the captures, its pictures found.
    fn sample(folder: &Path) -> Desktop {
        let mut desktop = desktop(folder, None);
        let path = |name: &str| folder.join(name);
        let _ = desktop.update(Message::Pictures(Found {
            folders: vec![(Folder::Plain, theme_icon("folder"))],
            ..Found::default()
        }));
        let _ = desktop.update(Message::Pictures(Found {
            keys: vec![
                (path("Rapport annuel 2026.pdf"), "application/pdf".into()),
                (path("notes.txt"), "text/plain".into()),
                (
                    path("Un nom de fichier vraiment très long pour un bureau.txt"),
                    "text/plain".into(),
                ),
            ],
            icons: vec![
                (
                    "application/pdf".into(),
                    Some(theme_icon("application-pdf")),
                ),
                ("text/plain".into(), Some(theme_icon("text-x-generic"))),
            ],
            ..Found::default()
        }));
        let photo_entry = desktop
            .entries
            .iter()
            .find(|e| e.name.ends_with(".jpg"))
            .unwrap()
            .clone();
        let _ = desktop.update(Message::Thumbnail(
            (photo_entry.path.clone(), photo_entry.modified),
            Some(photo()),
        ));
        desktop
    }

    fn sample_folder(name: &str) -> Folder_ {
        Folder_::new(
            name,
            &[
                "Rapport annuel 2026.pdf",
                "notes.txt",
                "Vacances à la mer.jpg",
                "Un nom de fichier vraiment très long pour un bureau.txt",
            ],
            &["Projets"],
        )
    }

    fn on(background: iced::Color, element: Element<'_, Message>) -> Element<'_, Message> {
        container(element)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(background.into()),
                ..container::Style::default()
            })
            .into()
    }

    /// Writes the screenshot to `target/tmp/<name>-tiny-skia.png`, returns its size in bytes.
    fn capture(mut ui: Simulator<'_, Message>, name: &str) -> u64 {
        let snapshot = ui.snapshot(&theme::theme()).expect("snapshot");
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
        let written = path.with_file_name(format!("{name}-tiny-skia.png"));
        let _ = std::fs::remove_file(&written);
        snapshot.matches_image(&path).expect("written");
        std::fs::metadata(&written).expect("written").len()
    }

    /// The desktop at rest, then with a selection, the pointer over the long name and the
    /// keyboard's ring, on the dark desktop and on a white wallpaper, in both themes:
    /// `desktop-icons-rest`, `desktop-icons-selected`, `desktop-icons-white-light`.
    #[test]
    fn the_desktop_renders() {
        let folder = sample_folder("render");
        for (which, suffix) in [(Theme::Dark, ""), (Theme::Light, "-light")] {
            let _theme = in_theme(which);
            let desktop = sample(&folder.path);
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                SIZE,
                on(color::palette().desktop.into(), desktop.view_desktop()),
            );
            assert!(capture(ui, &format!("desktop-icons-rest{suffix}")) > 5_000);
            let mut desktop = sample(&folder.path);
            let at = icon_center(&desktop, "Rapport annuel 2026.pdf");
            click(&mut desktop, at, keyboard::Modifiers::default());
            let at = icon_center(&desktop, "Projets");
            click(&mut desktop, at, keyboard::Modifiers::CTRL);
            // The keyboard's ring, on the item clicked last.
            desktop.keyboard = true;
            let long = icon_center(
                &desktop,
                "Un nom de fichier vraiment très long pour un bureau.txt",
            );
            let _ = desktop.update(Message::Pointer(Pointer::Moved(long)));
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                SIZE,
                on(color::palette().desktop.into(), desktop.view_desktop()),
            );
            assert!(capture(ui, &format!("desktop-icons-selected{suffix}")) > 5_000);
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                SIZE,
                on(iced::Color::WHITE, desktop.view_desktop()),
            );
            assert!(capture(ui, &format!("desktop-icons-white{suffix}")) > 5_000);
        }
        color::set_active(Theme::Dark);
    }

    #[test]
    fn a_lasso_and_a_drag_render() {
        let folder = sample_folder("render-drag");
        let _theme = in_theme(Theme::Dark);
        let mut desktop = sample(&folder.path);
        let a = icon_center(&desktop, "Rapport annuel 2026.pdf");
        let _ = desktop.update(Message::Pointer(Pointer::Moved(Point::new(
            a.x - 70.0,
            a.y - 40.0,
        ))));
        let _ = desktop.update(Message::Pointer(Pointer::Pressed(mouse::Button::Left)));
        let _ = desktop.update(Message::Pointer(Pointer::Moved(Point::new(
            a.x + 10.0,
            a.y + 150.0,
        ))));
        let ui = Simulator::with_size(
            desktop_icons::settings(),
            SIZE,
            on(color::palette().desktop.into(), desktop.view_desktop()),
        );
        assert!(capture(ui, "desktop-icons-lasso") > 5_000);
        let _ = desktop.update(Message::Pointer(Pointer::Released(mouse::Button::Left)));
        let from = icon_center(&desktop, "Rapport annuel 2026.pdf");
        let _ = desktop.update(Message::Pointer(Pointer::Moved(from)));
        let _ = desktop.update(Message::Pointer(Pointer::Pressed(mouse::Button::Left)));
        let _ = desktop.update(Message::Pointer(Pointer::Moved(Point::new(
            from.x - 250.0,
            from.y + 90.0,
        ))));
        let ui = Simulator::with_size(
            desktop_icons::settings(),
            SIZE,
            on(color::palette().desktop.into(), desktop.view_desktop()),
        );
        assert!(capture(ui, "desktop-icons-drag") > 5_000);
    }
}
