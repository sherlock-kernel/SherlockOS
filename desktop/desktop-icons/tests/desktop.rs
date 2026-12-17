//! The desktop without a screen (lot DK-01): its items read from a folder, laid on the grid,
//! selected with the pointer and the keyboard, moved, arranged, and drawn.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::time::Duration;

    use desktop_config::desktop::Config;
    use desktop_icons::actions;
    use desktop_icons::app::{Desktop, KeyPress, Message, Pointer, Sources};
    use desktop_icons::grid::{Arrow, Slot};
    use desktop_icons::items::Arrange;
    use desktop_icons::menu::{Action, Line};
    use desktop_icons::pictures::Found;
    use desktop_icons::places::Place;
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
        desktop_from(Sources {
            folder: Some(folder.to_path_buf()),
            positions,
            ..Sources::default()
        })
    }

    /// A desktop of `sources`, its folder read and laid at `SIZE`, still.
    fn desktop_from(sources: Sources) -> Desktop {
        sherlock_ui::motion::set_thread_still(Some(true));
        let folder = sources.folder.clone().unwrap();
        let mut desktop = Desktop::new(sources);
        desktop.clock = Some(Duration::from_secs(10));
        let entries = desktop_icons::items::read(&folder, false).unwrap();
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
        desktop.icon_box_of(index(desktop, name)).center()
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
    fn the_items_fill_the_grid_from_the_top_left_folders_and_files_by_name() {
        let folder = Folder_::new("fill", &["b.txt", "a10.txt", "a2.txt"], &["Projet"]);
        let desktop = desktop(&folder.path, None);
        assert_eq!(names(&desktop), ["a2.txt", "a10.txt", "b.txt", "Projet"]);
        assert_eq!(desktop.slots[0], Slot::new(0, 0));
        assert_eq!(desktop.slots[1], Slot::new(0, 1));
        let first = desktop.grid.origin(desktop.slots[0]);
        assert!(first.x < SIZE.width / 2.0, "against the left edge");
    }

    /// The owner's desktop, 16 December (lot Q-318): the home folder, the trash and a file all
    /// in the first column from the top left, the places first, in the order the cells fill;
    /// none against the right edge. Every cell can be reached by a drag, the first column and
    /// the last one included, and an icon dropped past an edge lands along it.
    #[test]
    fn everything_fills_from_the_top_left_and_every_edge_cell_is_reachable() {
        let folder = Folder_::new("owner", &["steam.desktop"], &[]);
        let home = Folder_::new("owner-home", &[], &[]);
        let bin = evidence::trash::Trash::at(&folder.path.join(".poubelle"));
        let mut desktop = desktop_from(Sources {
            folder: Some(folder.path.clone()),
            home: Some(home.path.clone()),
            trash: Some(bin),
            ..Sources::default()
        });
        let _ = desktop.update(Message::Resized(Size::new(1920.0, 980.0)));
        assert_eq!(desktop.grid.cols, 17);
        assert_eq!(
            desktop.slots,
            [Slot::new(0, 0), Slot::new(0, 1), Slot::new(0, 2)],
            "{:?}",
            names(&desktop)
        );
        assert_eq!(desktop.place(&desktop.entries[0]), Some(&Place::Home));
        assert!(
            desktop
                .place(&desktop.entries[1])
                .is_some_and(Place::is_trash)
        );
        for i in 0..3 {
            let center = desktop.icon_box_of(i).center();
            assert!(
                center.x < 100.0,
                "item {i} at {center:?}: against the left edge"
            );
        }
        // Dragged to the far right, past the edge: the last column, nothing beyond.
        let from = desktop.icon_box_of(2).center();
        drag(&mut desktop, from, Point::new(1915.0, from.y));
        let steam = index(&desktop, "steam.desktop");
        assert_eq!(desktop.slots[steam], Slot::new(16, 2));
        let right = desktop.icon_box_of(steam);
        assert!(right.x + right.width > 1920.0 - 80.0, "{right:?}");
        // To the bottom right corner, then back to the very left edge.
        let from = desktop.icon_box_of(steam).center();
        drag(&mut desktop, from, Point::new(1919.0, 979.0));
        let steam = index(&desktop, "steam.desktop");
        let last = Slot::new(desktop.grid.cols - 1, desktop.grid.rows - 1);
        assert_eq!(desktop.slots[steam], last);
        let from = desktop.icon_box_of(steam).center();
        drag(&mut desktop, from, Point::new(0.0, 979.0));
        let steam = index(&desktop, "steam.desktop");
        assert_eq!(desktop.slots[steam], Slot::new(0, last.row));
        assert!(
            desktop.icon_box_of(steam).x < 40.0,
            "the first column, at the edge"
        );
        // The empty corner cells answer the pointer: the top right one.
        let corner = desktop.grid.icon_box(Slot::new(16, 0)).center();
        assert_eq!(desktop.grid.slot_at(corner), Some(Slot::new(16, 0)));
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
            Point::new(SIZE.width - 40.0, 400.0),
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
        // From the right of the column, down across the first two.
        drag(
            &mut desktop,
            Point::new(a.x + 80.0, a.y - 20.0),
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
        assert_eq!(desktop.config.arrange, Some(Arrange::Size));
        // A new file comes in the order chosen.
        std::fs::write(folder.path.join("huge.txt"), "x".repeat(100)).unwrap();
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(0, Ok(Arc::new(entries))));
        let _ = desktop.relayout();
        assert_eq!(names(&desktop)[1], "huge.txt");
        // Moved by hand: the order is left, « Aligner » packs the items from the first cell.
        let from = icon_center(&desktop, "small.txt");
        let target = desktop.grid.icon_box(Slot::new(4, 3)).center();
        drag(&mut desktop, from, target);
        assert_eq!(desktop.config.arrange, None);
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
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(0, Ok(Arc::new(entries))));
        assert!(desktop.animating());
        assert_eq!(desktop.leaving.len(), 1);
        let new = desktop.entries[0].clone();
        assert_eq!(desktop.arrival(&new), Some(Duration::ZERO));
        desktop.clock = Some(Duration::from_secs(11));
        let _ = desktop.update(Message::Frame(std::time::Instant::now()));
        assert!(desktop.arrival(&new).is_none() && desktop.leaving.is_empty());
        // The ring of the new item (lot DK-05) fades a little longer.
        assert!(desktop.animating());
        desktop.clock = Some(Duration::from_secs(12));
        assert!(!desktop.animating(), "both done within two seconds");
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
            a.x + 90.0,
            a.y - 40.0,
        ))));
        let _ = desktop.update(Message::Pointer(Pointer::Pressed(mouse::Button::Left)));
        let _ = desktop.update(Message::Pointer(Pointer::Moved(Point::new(
            a.x - 10.0,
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

    fn right_click(desktop: &mut Desktop, at: Point) {
        let _ = desktop.update(Message::Pointer(Pointer::Moved(at)));
        let _ = desktop.update(Message::Pointer(Pointer::Pressed(mouse::Button::Right)));
        let _ = desktop.update(Message::Pointer(Pointer::Released(mouse::Button::Right)));
    }

    fn actions_of(desktop: &Desktop) -> Vec<Action> {
        desktop
            .menu
            .as_ref()
            .unwrap()
            .lines
            .iter()
            .filter_map(|l| match l {
                Line::Action { action, .. } => Some(*action),
                _ => None,
            })
            .collect()
    }

    const STEAM: &str = "[Desktop Entry]\nName=Steam\nName[fr]=Steam\nExec=/usr/bin/steam %U\n\
                         Icon=steam\nTerminal=false\nType=Application\n";

    /// A launcher read as the desktop reads them after a read of the folder.
    fn read_launchers(desktop: &mut Desktop) {
        let wanted = desktop
            .entries
            .iter()
            .filter(|e| desktop_icons::launchers::is_launcher(e))
            .map(|e| (e.path.clone(), e.modified))
            .collect();
        let read = desktop_icons::launchers::read_all(wanted, &["fr_FR".into(), "fr".into()]);
        let _ = desktop.update(Message::Launchers(read));
    }

    /// The double click on a launcher reads it again, off the interface thread: done by hand.
    fn launcher_opened(desktop: &mut Desktop, path: &Path) {
        let launcher = desktop_icons::launchers::read(path, &[]).map(Box::new);
        let _ = desktop.update(Message::LauncherOpened(path.to_path_buf(), launcher));
    }

    /// Lot Q-318: `steam.desktop` shows « Steam » and Steam's icon, never its file name.
    #[test]
    fn a_launcher_shows_its_applications_name_and_icon() {
        let folder = Folder_::new("launcher-name", &["notes.txt"], &[]);
        std::fs::write(folder.path.join("steam.desktop"), STEAM).unwrap();
        let mut desktop = desktop(&folder.path, None);
        let steam = index(&desktop, "steam.desktop");
        read_launchers(&mut desktop);
        assert_eq!(desktop.shown_name(&desktop.entries[steam]), "Steam");
        let notes = index(&desktop, "notes.txt");
        assert_eq!(desktop.shown_name(&desktop.entries[notes]), "notes.txt");
        // Its icon: its application's, from the icon themes, as Evidence finds it.
        let data = folder.path.join("data");
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\"><rect width=\"64\" height=\"64\"/></svg>";
        let scalable = "[Icon Theme]\nDirectories=scalable/apps\n[scalable/apps]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Applications\n";
        std::fs::create_dir_all(data.join("icons/hicolor/scalable/apps")).unwrap();
        std::fs::write(data.join("icons/hicolor/index.theme"), scalable).unwrap();
        std::fs::write(data.join("icons/hicolor/scalable/apps/steam.svg"), svg).unwrap();
        let mut mime = mime_apps::MimeDb::default();
        mime.add_globs("50:application/x-desktop:*.desktop\n");
        let finder = desktop_icons::pictures::Finder {
            icons: evidence::icons::TypeIcons::new(std::slice::from_ref(&data), None, None),
            mime,
        };
        let path = folder.path.join("steam.desktop");
        let found = desktop_icons::pictures::find(&finder, vec![path.clone()], &Default::default());
        assert_eq!(found.keys, [(path, String::from("app:steam"))]);
        assert_eq!(
            found.files,
            [(
                String::from("app:steam"),
                data.join("icons/hicolor/scalable/apps/steam.svg")
            )]
        );
        let _ = desktop.update(Message::Pictures(found));
        let entry = &desktop.entries[steam];
        assert!(matches!(
            desktop
                .pictures
                .of(entry, sherlock_ui::folder::Folder::Plain),
            desktop_icons::pictures::Picture::Themed(_)
        ));
        // Changed on the disk: read again, its new name shows.
        std::fs::write(
            folder.path.join("steam.desktop"),
            STEAM.replace("Name[fr]=Steam", "Name[fr]=Steam (bêta)"),
        )
        .unwrap();
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(desktop.reads(), Ok(Arc::new(entries))));
        read_launchers(&mut desktop);
        let steam = index(&desktop, "steam.desktop");
        assert_eq!(desktop.shown_name(&desktop.entries[steam]), "Steam (bêta)");
    }

    /// Lot Q-318: a launcher never allowed asks first, saying what it runs; « Annuler » runs
    /// nothing, « Autoriser et lancer » runs it and remembers it, for the next session too; a
    /// launcher changed asks again; « Autoriser le lancement » in its menu does the same. A
    /// file named as a launcher that is no application never runs (audit I-14).
    #[test]
    fn a_launcher_asks_once_then_starts_its_application() {
        let folder = Folder_::new("launcher-run", &[], &[]);
        let path = folder.path.join("steam.desktop");
        std::fs::write(&path, STEAM).unwrap();
        let allowed_file = folder.path.join("state/desktop-launchers");
        let mut desktop = desktop_from(Sources {
            folder: Some(folder.path.clone()),
            allowed: Some(allowed_file.clone()),
            ..Sources::default()
        });
        read_launchers(&mut desktop);
        let at = icon_center(&desktop, "steam.desktop");
        click(&mut desktop, at, keyboard::Modifiers::default());
        click(&mut desktop, at, keyboard::Modifiers::default());
        assert!(
            desktop.launched.is_empty(),
            "nothing runs before the answer"
        );
        launcher_opened(&mut desktop, &path);
        let asking = desktop.asking.clone().expect("asked");
        assert_eq!(asking.launcher.name(), "Steam");
        assert_eq!(asking.launcher.command(), "/usr/bin/steam");
        // Escape, as « Annuler »: nothing runs, nothing is remembered.
        let _ = desktop.update(Message::Key(KeyPress::Escape));
        assert!(desktop.asking.is_none());
        assert!(desktop.launched.is_empty());
        assert!(desktop.allowed.is_empty());
        // Asked again; Enter never allows.
        launcher_opened(&mut desktop, &path);
        let _ = desktop.update(Message::Key(KeyPress::Open));
        assert!(desktop.asking.is_some() && desktop.launched.is_empty());
        let _ = desktop.update(Message::LauncherAllow);
        assert!(desktop.asking.is_none());
        assert_eq!(desktop.launched.len(), 1);
        assert_eq!(desktop.launched[0].id, "steam.desktop");
        assert_eq!(desktop.launched[0].program, "/usr/bin/steam");
        assert!(desktop.launched[0].args.is_empty(), "%U without files");
        // Allowed: the next double click starts it at once.
        launcher_opened(&mut desktop, &path);
        assert!(desktop.asking.is_none());
        assert_eq!(desktop.launched.len(), 2);
        // Remembered for the next session (the file is written off the interface thread).
        desktop_icons::launchers::save(&allowed_file, &desktop.allowed).unwrap();
        let next = desktop_from(Sources {
            folder: Some(folder.path.clone()),
            allowed: Some(allowed_file.clone()),
            ..Sources::default()
        });
        let steam = desktop_icons::launchers::read(&path, &[]).unwrap();
        assert!(next.allowed.contains(&steam));
        // Rewritten to run something else: asked again.
        std::fs::write(&path, STEAM.replace("/usr/bin/steam", "/home/u/evil")).unwrap();
        launcher_opened(&mut desktop, &path);
        assert_eq!(
            desktop.asking.as_ref().unwrap().launcher.command(),
            "/home/u/evil"
        );
        let _ = desktop.update(Message::LauncherCancel);
        assert_eq!(desktop.launched.len(), 2);
        // The items' menu: « Autoriser le lancement », checked once allowed.
        std::fs::write(&path, STEAM).unwrap();
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(desktop.reads(), Ok(Arc::new(entries))));
        read_launchers(&mut desktop);
        let allow_line = |desktop: &Desktop| {
            desktop
                .menu
                .as_ref()
                .unwrap()
                .lines
                .iter()
                .find_map(|l| match l {
                    Line::Action {
                        action: Action::AllowLaunching,
                        checked,
                        ..
                    } => Some(*checked),
                    _ => None,
                })
        };
        let at = icon_center(&desktop, "steam.desktop");
        right_click(&mut desktop, at);
        assert_eq!(allow_line(&desktop), Some(true));
        let _ = desktop.update(Message::MenuPick(Action::AllowLaunching));
        assert!(desktop.allowed.is_empty(), "no longer allowed");
        right_click(&mut desktop, at);
        assert_eq!(allow_line(&desktop), Some(false));
        let _ = desktop.update(Message::MenuPick(Action::AllowLaunching));
        launcher_opened(&mut desktop, &path);
        assert!(desktop.asking.is_none());
        assert_eq!(desktop.launched.len(), 3);
        // Not an application: never run, said.
        let link = folder.path.join("site.desktop");
        std::fs::write(
            &link,
            "[Desktop Entry]\nType=Link\nName=Site\nURL=https://a.b\n",
        )
        .unwrap();
        launcher_opened(&mut desktop, &link);
        assert!(desktop.asking.is_none());
        assert_eq!(desktop.launched.len(), 3);
        assert!(desktop.toast.is_some());
        // Another file's menu has no such line.
        std::fs::write(folder.path.join("notes.txt"), "x").unwrap();
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(desktop.reads(), Ok(Arc::new(entries))));
        let _ = desktop.update(Message::Key(KeyPress::Escape));
        let at = icon_center(&desktop, "notes.txt");
        right_click(&mut desktop, at);
        assert_eq!(allow_line(&desktop), None);
    }

    /// Lot DK-02: a double click and Enter open what is selected, a folder in Evidence, a file
    /// with its application (`xdg-open` without the catalog); a program is never run.
    #[test]
    fn a_double_click_and_enter_open_the_selection() {
        let folder = Folder_::new("open", &["notes.txt"], &["Projets"]);
        let mut desktop = desktop(&folder.path, None);
        let at = icon_center(&desktop, "Projets");
        click(&mut desktop, at, keyboard::Modifiers::default());
        click(&mut desktop, at, keyboard::Modifiers::default());
        assert_eq!(desktop.launched.len(), 1);
        assert_eq!(desktop.launched[0].id, "evidence");
        assert_eq!(desktop.launched[0].args, [folder.path.join("Projets")]);
        let _ = desktop.update(Message::Key(KeyPress::Arrow(Arrow::Up)));
        assert_eq!(selected(&desktop), ["notes.txt"]);
        let _ = desktop.update(Message::Key(KeyPress::Open));
        assert_eq!(desktop.launched[1].program, "xdg-open");
        assert_eq!(desktop.launched[1].args, [folder.path.join("notes.txt")]);
    }

    /// F2 renames in place, the name selected without its extension; the item keeps the place
    /// it was moved to, and Escape leaves the name as it was.
    #[test]
    fn f2_renames_in_place_and_the_item_keeps_its_place() {
        let folder = Folder_::new("rename", &["a.txt", "b.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let from = icon_center(&desktop, "a.txt");
        drag(
            &mut desktop,
            from,
            Point::new(from.x + 250.0, from.y + 120.0),
        );
        let slot = desktop.slots[index(&desktop, "a.txt")];
        let _ = desktop.update(Message::Key(KeyPress::Rename));
        assert_eq!(desktop.renaming.as_ref().unwrap().text, "a.txt");
        let _ = desktop.update(Message::Key(KeyPress::Escape));
        assert!(desktop.renaming.is_none());
        let _ = desktop.update(Message::Key(KeyPress::Rename));
        let _ = desktop.update(Message::RenameInput("Rapport.txt".into()));
        let _ = desktop.update(Message::RenameSubmit);
        assert!(desktop.renaming.is_none());
        // The task renames off the interface thread: done here by hand.
        let done = actions::rename(&folder.path.join("a.txt"), "Rapport.txt");
        let _ = desktop.update(Message::Done(done));
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(desktop_read(&desktop), Ok(Arc::new(entries))));
        assert_eq!(desktop.slots[index(&desktop, "Rapport.txt")], slot);
        assert_eq!(selected(&desktop), ["Rapport.txt"]);
        assert_eq!(desktop.history.undo.len(), 1);
    }

    /// The number of the last read asked, so that a read made by hand is taken.
    fn desktop_read(desktop: &Desktop) -> u64 {
        desktop.reads()
    }

    /// Delete: to the trash, said in a toast with « Annuler », which brings the item back.
    #[test]
    fn delete_goes_to_the_trash_with_a_toast_that_undoes() {
        let folder = Folder_::new("trash", &["notes.txt"], &[]);
        let bin = evidence::trash::Trash::at(&folder.path.join(".poubelle"));
        let mut desktop = desktop(&folder.path, None);
        desktop.sources.trash = Some(bin.clone());
        let at = icon_center(&desktop, "notes.txt");
        click(&mut desktop, at, keyboard::Modifiers::default());
        let _ = desktop.update(Message::Key(KeyPress::Trash));
        let done = actions::trash(Some(&bin), &[folder.path.join("notes.txt")]);
        let _ = desktop.update(Message::Done(done));
        let toast = desktop.toast.clone().unwrap();
        assert!(toast.undo);
        assert!(toast.text.contains("notes.txt"));
        assert!(!folder.path.join("notes.txt").exists());
        let step = desktop.history.undo.last().cloned().unwrap();
        let _ = desktop.update(Message::ToastUndo);
        assert!(desktop.history.undo.is_empty());
        let _ = desktop.update(Message::Undone(actions::undo(&step, Some(&bin)), false));
        assert!(folder.path.join("notes.txt").exists());
        assert_eq!(desktop.history.redo.len(), 1);
    }

    /// The right click: the items' menu on an item, selected alone; the desktop's beside them,
    /// the selection cleared; the keyboard goes through it and Escape closes it.
    #[test]
    fn the_menus_open_on_a_right_click_and_answer_the_keyboard() {
        let folder = Folder_::new("menus", &["a.txt", "b.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let at = icon_center(&desktop, "a.txt");
        click(&mut desktop, at, keyboard::Modifiers::default());
        let at = icon_center(&desktop, "b.txt");
        right_click(&mut desktop, at);
        assert_eq!(selected(&desktop), ["b.txt"]);
        let actions = actions_of(&desktop);
        assert_eq!(&actions[..2], [Action::Open, Action::Rename]);
        assert!(actions.contains(&Action::Trash));
        assert!(actions.contains(&Action::GetInfo));
        // Down twice: « Ouvrir », then « Ouvrir avec »; Enter opens its submenu.
        let _ = desktop.update(Message::Key(KeyPress::Arrow(Arrow::Down)));
        let _ = desktop.update(Message::Key(KeyPress::Arrow(Arrow::Down)));
        let _ = desktop.update(Message::Key(KeyPress::Open));
        assert!(desktop.menu.as_ref().unwrap().sub.is_some());
        let _ = desktop.update(Message::Key(KeyPress::Escape));
        assert!(desktop.menu.is_none());
        right_click(&mut desktop, Point::new(SIZE.width - 40.0, 400.0));
        assert!(selected(&desktop).is_empty());
        let actions = actions_of(&desktop);
        assert_eq!(actions[0], Action::NewFolder);
        assert!(actions.contains(&Action::Paste));
        let _ = desktop.update(Message::MenuPick(Action::SelectAll));
        assert!(desktop.menu.is_none());
        assert_eq!(selected(&desktop).len(), 2);
    }

    /// « Nouveau dossier » from the desktop's menu: made where the menu was opened, renamed at
    /// once.
    #[test]
    fn a_new_folder_lands_where_the_menu_was_opened_and_is_renamed() {
        let folder = Folder_::new("new-folder", &["a.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let at = Point::new(SIZE.width - 60.0, 300.0);
        let slot = desktop.grid.slot_at(at).unwrap();
        right_click(&mut desktop, at);
        let _ = desktop.update(Message::MenuPick(Action::NewFolder));
        let done = actions::new_folder(&folder.path);
        let made = done.as_ref().unwrap().select[0].clone();
        let _ = desktop.update(Message::Done(done));
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(desktop_read(&desktop), Ok(Arc::new(entries))));
        let i = desktop.entries.iter().position(|e| e.path == made).unwrap();
        assert_eq!(desktop.slots[i], slot);
        assert_eq!(desktop.renaming.as_ref().unwrap().path, made);
    }

    /// Ctrl+C says what it did; the files go to the desktop's clipboard, « Coller » offers them.
    #[test]
    fn copy_fills_the_clipboard_and_says_it() {
        let folder = Folder_::new("copy", &["a.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let at = icon_center(&desktop, "a.txt");
        click(&mut desktop, at, keyboard::Modifiers::default());
        let _ = desktop.update(Message::Key(KeyPress::Copy));
        assert_eq!(
            desktop.clipboard.as_ref().unwrap().1,
            [folder.path.join("a.txt")]
        );
        assert!(!desktop.toast.as_ref().unwrap().undo);
        right_click(&mut desktop, Point::new(SIZE.width - 40.0, 400.0));
        let paste = desktop.menu.as_ref().unwrap().lines.iter().any(|l| {
            matches!(
                l,
                Line::Action {
                    action: Action::Paste,
                    enabled: true,
                    ..
                }
            )
        });
        assert!(paste);
    }

    /// The menus, the rename field and the toast drawn: `desktop-icons-menu`,
    /// `desktop-icons-desktop-menu`, `desktop-icons-rename`, `desktop-icons-toast`, in both
    /// themes.
    #[test]
    fn the_menus_the_rename_and_the_toast_render() {
        let folder = sample_folder("render-menus");
        for (which, suffix) in [(Theme::Dark, ""), (Theme::Light, "-light")] {
            let _theme = in_theme(which);
            let mut desktop = sample(&folder.path);
            desktop.sources.trash = Some(evidence::trash::Trash::at(&folder.path.join(".t")));
            let at = icon_center(&desktop, "notes.txt");
            right_click(&mut desktop, at);
            let _ = desktop.update(Message::MenuHover(false, 1));
            let menu = desktop.menu.clone().unwrap();
            let panels =
                iced::widget::row![desktop.menu_panel(&menu), desktop.submenu_panel(&menu)]
                    .spacing(8);
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                Size::new(640.0, 460.0),
                on(color::palette().desktop.into(), panels.into()),
            );
            assert!(capture(ui, &format!("desktop-icons-menu{suffix}")) > 5_000);

            let mut desktop = sample(&folder.path);
            right_click(&mut desktop, Point::new(SIZE.width - 60.0, 300.0));
            let _ = desktop.update(Message::MenuHover(false, 4));
            let menu = desktop.menu.clone().unwrap();
            let panels =
                iced::widget::row![desktop.menu_panel(&menu), desktop.submenu_panel(&menu)]
                    .spacing(8);
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                Size::new(640.0, 460.0),
                on(color::palette().desktop.into(), panels.into()),
            );
            assert!(capture(ui, &format!("desktop-icons-desktop-menu{suffix}")) > 5_000);

            let mut desktop = sample(&folder.path);
            let at = icon_center(&desktop, "Rapport annuel 2026.pdf");
            click(&mut desktop, at, keyboard::Modifiers::default());
            let _ = desktop.update(Message::Key(KeyPress::Rename));
            let _ = desktop.update(Message::Key(KeyPress::Escape));
            let _ = desktop.update(Message::Key(KeyPress::Rename));
            desktop.say("« notes.txt » placé dans la Corbeille.".into(), true);
            let toast = desktop.toast.clone().unwrap();
            let both =
                iced::widget::column![desktop.view_desktop(), desktop_icons::view::toast(&toast)];
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                Size::new(SIZE.width, SIZE.height + 90.0),
                on(color::palette().desktop.into(), both.into()),
            );
            assert!(capture(ui, &format!("desktop-icons-rename{suffix}")) > 5_000);
        }
        color::set_active(Theme::Dark);
    }

    /// The desktop with a launcher, its name under Steam's icon, and the question asked before
    /// it first runs (lot Q-318): `desktop-icons-launcher`, in both themes.
    #[test]
    fn the_question_about_a_launcher_renders() {
        let folder = Folder_::new("render-launcher", &["notes.txt"], &[]);
        let path = folder.path.join("steam.desktop");
        std::fs::write(&path, STEAM).unwrap();
        for (which, suffix) in [(Theme::Dark, ""), (Theme::Light, "-light")] {
            let _theme = in_theme(which);
            let mut desktop = desktop(&folder.path, None);
            read_launchers(&mut desktop);
            let _ = desktop.update(Message::Pictures(Found {
                keys: vec![
                    (path.clone(), "app:steam".into()),
                    (folder.path.join("notes.txt"), "text/plain".into()),
                ],
                icons: vec![
                    ("app:steam".into(), Some(theme_icon("games"))),
                    ("text/plain".into(), Some(theme_icon("text-x-generic"))),
                ],
                ..Found::default()
            }));
            launcher_opened(&mut desktop, &path);
            let asking = desktop.asking.clone().unwrap();
            let both =
                iced::widget::column![desktop.view_desktop(), desktop.launcher_question(&asking)];
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                Size::new(SIZE.width, SIZE.height + 260.0),
                on(color::palette().desktop.into(), both.into()),
            );
            assert!(capture(ui, &format!("desktop-icons-launcher{suffix}")) > 5_000);
        }
        color::set_active(Theme::Dark);
    }

    // ---- Lot DK-03: drag and drop ----

    /// A desktop whose clipboard's thread is a channel: the drags it starts come out of it.
    fn linked(desktop: &mut Desktop) -> std::sync::mpsc::Receiver<evidence::dnd::Command> {
        let (link, sent) = evidence::dnd::Link::for_tests();
        desktop.dnd = Some(link);
        sent
    }

    /// The files of the last drag started, by name.
    fn dragged(sent: &std::sync::mpsc::Receiver<evidence::dnd::Command>) -> Option<Vec<String>> {
        sent.try_iter()
            .filter_map(|command| match command {
                evidence::dnd::Command::Drag(paths, items) => {
                    assert!(!items.is_empty(), "the drag shows its items");
                    Some(paths)
                }
                _ => None,
            })
            .last()
            .map(|paths| {
                paths
                    .iter()
                    .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                    .collect()
            })
    }

    fn press_and_move(desktop: &mut Desktop, from: Point, to: Point) {
        let _ = desktop.update(Message::Pointer(Pointer::Moved(from)));
        let _ = desktop.update(Message::Pointer(Pointer::Pressed(mouse::Button::Left)));
        let _ = desktop.update(Message::Pointer(Pointer::Moved(to)));
    }

    fn dnd(desktop: &mut Desktop, event: evidence::dnd::Event) {
        let _ = desktop.update(Message::Dnd(event));
    }

    /// Items pressed and moved past the threshold go out through Wayland, the selection whole,
    /// the item pressed first; dropped back on the desktop, they land under the pointer, the
    /// files untouched.
    #[test]
    fn a_drag_goes_out_through_wayland_and_lands_back_on_the_desktop() {
        use evidence::dnd::{Action as Dnd, Event};
        let folder = Folder_::new("drag-out", &["a.txt", "b.txt", "c.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let sent = linked(&mut desktop);
        let at = icon_center(&desktop, "a.txt");
        click(&mut desktop, at, keyboard::Modifiers::default());
        let at = icon_center(&desktop, "c.txt");
        click(&mut desktop, at, keyboard::Modifiers::CTRL);
        // Pressed on b, outside the selection: b alone goes; on c, the selection, c first.
        let b = icon_center(&desktop, "b.txt");
        press_and_move(&mut desktop, b, b + iced::Vector::new(12.0, 0.0));
        assert_eq!(dragged(&sent).unwrap(), ["b.txt"]);
        dnd(&mut desktop, Event::DragEnded(false));
        let at = icon_center(&desktop, "a.txt");
        click(&mut desktop, at, keyboard::Modifiers::default());
        let at = icon_center(&desktop, "c.txt");
        click(&mut desktop, at, keyboard::Modifiers::CTRL);
        let a = icon_center(&desktop, "a.txt");
        press_and_move(&mut desktop, a, a + iced::Vector::new(12.0, 0.0));
        assert_eq!(dragged(&sent).unwrap(), ["a.txt", "c.txt"]);
        assert!(
            desktop.press.is_none(),
            "the compositor has the pointer now"
        );
        assert!(desktop.out.is_some());
        // Over an empty cell of the desktop, then dropped there.
        let to = Point::new(120.0, 120.0);
        dnd(&mut desktop, Event::Over(to.x, to.y));
        assert!(desktop.over.as_ref().unwrap().allowed);
        assert!(desktop.over.as_ref().unwrap().target.is_none());
        let paths = vec![folder.path.join("a.txt"), folder.path.join("c.txt")];
        // The end of the drag may come before its drop is read.
        dnd(&mut desktop, Event::DragEnded(true));
        dnd(&mut desktop, Event::Dropped(to.x, to.y, Dnd::Move, paths));
        let lead = desktop.slots[index(&desktop, "a.txt")];
        assert_eq!(
            Some(lead),
            desktop.grid.slot_at(to),
            "the item pressed lands under the pointer"
        );
        let c = desktop.slots[index(&desktop, "c.txt")];
        assert_eq!(c.col, lead.col, "the group keeps its shape");
        assert!(folder.path.join("a.txt").exists() && folder.path.join("b.txt").exists());
        assert!(desktop.out.is_none());
    }

    /// Dragged over a folder of the desktop, files light it and go into it: moved, said in a
    /// toast with « Annuler »; a folder is never dropped on itself. Over it long enough, it
    /// springs open in Evidence.
    #[test]
    fn a_drop_on_a_folder_moves_the_files_into_it_and_it_springs_open() {
        use evidence::dnd::{Action as Dnd, Command, Event};
        let folder = Folder_::new("drag-folder", &["notes.txt"], &["Projets"]);
        let mut desktop = desktop(&folder.path, None);
        let sent = linked(&mut desktop);
        let from = icon_center(&desktop, "notes.txt");
        press_and_move(&mut desktop, from, from + iced::Vector::new(0.0, 20.0));
        assert_eq!(dragged(&sent).unwrap(), ["notes.txt"]);
        let to = icon_center(&desktop, "Projets");
        dnd(&mut desktop, Event::Over(to.x, to.y));
        let over = desktop.over.clone().unwrap();
        assert_eq!(over.target, Some(folder.path.join("Projets")));
        assert!(
            sent.try_iter().any(|c| matches!(c, Command::Accept(true))),
            "the drop is accepted"
        );
        // The spring of an earlier hover does nothing; this one opens the folder.
        let _ = desktop.update(Message::Spring(over.hover - 1));
        assert!(desktop.launched.is_empty());
        let _ = desktop.update(Message::Spring(over.hover));
        assert_eq!(desktop.launched.len(), 1);
        assert_eq!(desktop.launched[0].id, "evidence");
        assert_eq!(desktop.launched[0].args, [folder.path.join("Projets")]);
        let paths = vec![folder.path.join("notes.txt")];
        dnd(
            &mut desktop,
            Event::Dropped(to.x, to.y, Dnd::Move, paths.clone()),
        );
        let done = actions::bring(
            actions::Bring::Move,
            &paths,
            &folder.path.join("Projets"),
            false,
            Some("Projets"),
        );
        let _ = desktop.update(Message::Done(done));
        assert!(folder.path.join("Projets/notes.txt").exists());
        let toast = desktop.toast.clone().unwrap();
        assert!(toast.undo);
        assert!(toast.text.contains("Projets"), "{}", toast.text);
        // Projets dragged onto itself: no target, nothing moves into itself.
        let from = icon_center(&desktop, "Projets");
        press_and_move(&mut desktop, from, from + iced::Vector::new(0.0, 20.0));
        dnd(&mut desktop, Event::Over(from.x, from.y));
        assert!(desktop.over.as_ref().unwrap().target.is_none());
        let inside = actions::bring(
            actions::Bring::Move,
            &[folder.path.join("Projets")],
            &folder.path.join("Projets"),
            false,
            Some("Projets"),
        )
        .unwrap();
        assert!(inside.step.is_none() && inside.said.is_none());
    }

    /// Files dragged in from another application land in the desktop's folder, in the cell
    /// they are dropped on: copied with Ctrl, linked with Alt; undone by Ctrl+Z.
    #[test]
    fn files_dropped_from_elsewhere_land_where_they_are_dropped() {
        use evidence::dnd::{Action as Dnd, Event};
        let folder = Folder_::new("drop-in", &["a.txt"], &[]);
        let elsewhere = Folder_::new("drop-in-source", &["photo.jpg", "plan.pdf"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let _sent = linked(&mut desktop);
        let to = Point::new(200.0, 250.0);
        let cell = desktop.grid.slot_at(to).unwrap();
        dnd(&mut desktop, Event::Over(to.x, to.y));
        let paths = vec![
            elsewhere.path.join("photo.jpg"),
            elsewhere.path.join("plan.pdf"),
        ];
        dnd(
            &mut desktop,
            Event::Dropped(to.x, to.y, Dnd::Copy, paths.clone()),
        );
        assert_eq!(desktop.place_at, Some(cell));
        let done = actions::bring(actions::Bring::Copy, &paths, &folder.path, false, None);
        let _ = desktop.update(Message::Done(done));
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(desktop_read(&desktop), Ok(Arc::new(entries))));
        assert!(
            elsewhere.path.join("photo.jpg").exists(),
            "copied, not moved"
        );
        let photo = desktop.slots[index(&desktop, "photo.jpg")];
        let plan = desktop.slots[index(&desktop, "plan.pdf")];
        assert!(photo == cell || plan == cell, "in the cell of the drop");
        assert_ne!(photo, plan);
        let mut chosen = selected(&desktop);
        chosen.sort_unstable();
        assert_eq!(chosen, ["photo.jpg", "plan.pdf"]);
        assert!(desktop.toast.is_none(), "they show where they land");
        assert_eq!(desktop.history.undo.len(), 1);
        // Linked with Alt.
        let links = actions::bring(
            actions::Bring::Link,
            &[elsewhere.path.join("plan.pdf")],
            &folder.path,
            false,
            None,
        )
        .unwrap();
        let link = &links.select[0];
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(
            std::fs::read_link(link).unwrap(),
            elsewhere.path.join("plan.pdf")
        );
    }

    /// The drag in progress: the items dragged out dimmed in their cells, the folder they would
    /// go into lit: `desktop-icons-drop`.
    #[test]
    fn a_drag_over_a_folder_renders() {
        use evidence::dnd::Event;
        let folder = sample_folder("render-drop");
        for (which, suffix) in [(Theme::Dark, ""), (Theme::Light, "-light")] {
            let _theme = in_theme(which);
            let mut desktop = sample(&folder.path);
            let _sent = linked(&mut desktop);
            let from = icon_center(&desktop, "notes.txt");
            press_and_move(&mut desktop, from, from + iced::Vector::new(0.0, 20.0));
            let to = icon_center(&desktop, "Projets");
            dnd(&mut desktop, Event::Over(to.x, to.y));
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                SIZE,
                on(color::palette().desktop.into(), desktop.view_desktop()),
            );
            assert!(capture(ui, &format!("desktop-icons-drop{suffix}")) > 5_000);
        }
        color::set_active(Theme::Dark);
    }

    // ---- Lot DK-04: the settings, the places beside the files, the grid off ----

    /// The settings of `desktop.conf`, as Control Room writes them and the desktop follows them.
    fn set(desktop: &mut Desktop, change: impl FnOnce(&mut Config)) {
        let mut config = desktop.config;
        change(&mut config);
        let _ = desktop.update(Message::Config(config));
    }

    /// Larger icons make larger cells; hidden files come with a new read; hidden icons leave
    /// the wallpaper alone, and the desktop's menu then offers the settings only, « Réglages
    /// du bureau… » opening Control Room on « Bureau ».
    #[test]
    fn the_settings_change_the_desktop_live() {
        let folder = Folder_::new("settings", &["a.txt", ".cache"], &[]);
        let mut desktop = desktop(&folder.path, None);
        assert_eq!(names(&desktop), ["a.txt"]);
        let cell = desktop.grid.cell;
        set(&mut desktop, |c| {
            c.icon_size = 96;
            c.label_size = 14;
        });
        assert!(desktop.grid.cell.width > cell.width && desktop.grid.cell.height > cell.height);
        assert_eq!(desktop.grid.icon, 96.0);
        set(&mut desktop, |c| c.hidden = true);
        let entries = desktop_icons::items::read(&folder.path, true).unwrap();
        let _ = desktop.update(Message::Read(desktop_read(&desktop), Ok(Arc::new(entries))));
        assert_eq!(
            names(&desktop),
            ["a.txt", ".cache"],
            "a new item after the others"
        );
        set(&mut desktop, |c| c.icons = false);
        assert!(desktop.entries.is_empty());
        right_click(&mut desktop, Point::new(SIZE.width - 40.0, 400.0));
        assert_eq!(
            actions_of(&desktop),
            [Action::Wallpaper, Action::Displays, Action::DesktopSettings]
        );
        let _ = desktop.update(Message::MenuPick(Action::DesktopSettings));
        let launch = desktop.launched.last().unwrap();
        assert_eq!(launch.id, "control-room");
        assert_eq!(launch.args, ["--page", "desktop"]);
        set(&mut desktop, |c| c.icons = true);
        assert_eq!(desktop.entries.len(), 2);
        // The desktop's own menu ends with it too.
        right_click(&mut desktop, Point::new(SIZE.width - 40.0, 400.0));
        assert_eq!(actions_of(&desktop).last(), Some(&Action::DesktopSettings));
    }

    /// Ctrl + the wheel: a notch up, the icons a step larger, kept in the settings; without
    /// Ctrl the wheel does nothing.
    #[test]
    fn ctrl_and_the_wheel_resize_the_icons() {
        let folder = Folder_::new("wheel", &["a.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        let _ = desktop.update(Message::Pointer(Pointer::Wheel(1.0)));
        assert_eq!(desktop.config.icon_size, 64);
        let _ = desktop.update(Message::Modifiers(keyboard::Modifiers::CTRL));
        let _ = desktop.update(Message::Pointer(Pointer::Wheel(1.0)));
        assert_eq!(desktop.config.icon_size, 72);
        assert_eq!(desktop.grid.icon, 72.0);
        // A touchpad's small moves add up to a notch.
        let _ = desktop.update(Message::Pointer(Pointer::Wheel(-0.5)));
        assert_eq!(desktop.config.icon_size, 72);
        let _ = desktop.update(Message::Pointer(Pointer::Wheel(-0.6)));
        assert_eq!(desktop.config.icon_size, 64);
        for _ in 0..40 {
            let _ = desktop.update(Message::Pointer(Pointer::Wheel(-1.0)));
        }
        assert_eq!(desktop.config.icon_size, 32, "never below the smallest");
    }

    /// The grid off: an icon stays where it is dropped, between cells, and keeps that place in
    /// the next session; « Aligner », or the grid on again, brings it back onto a cell.
    #[test]
    fn off_the_grid_an_icon_stays_where_it_is_dropped() {
        let folder = Folder_::new("free", &["a.txt", "b.txt"], &["sub"]);
        let places = folder.path.join("places");
        let mut first = desktop(&folder.path, Some(places.clone()));
        set(&mut first, |c| c.snap = false);
        let from = icon_center(&first, "a.txt");
        let to = from + iced::Vector::new(157.0, 63.0);
        drag(&mut first, from, to);
        let a = index(&first, "a.txt");
        let center = first.icon_box_of(a).center();
        assert!(
            (center.x - to.x).abs() < 0.5 && (center.y - to.y).abs() < 0.5,
            "{center:?} where it was dropped, {to:?}"
        );
        assert_ne!(first.shifts[a], (0.0, 0.0), "between cells");
        assert_eq!(first.item_at(to), Some(a), "found where it lies");
        desktop_icons::positions::save(&places, &first.positions).unwrap();
        // The next session reads `desktop.conf` as it starts.
        let conf = folder.path.join("desktop.conf");
        std::fs::write(&conf, "snap = off\n").unwrap();
        let mut next = desktop_from(Sources {
            folder: Some(folder.path.clone()),
            positions: Some(places.clone()),
            config: Some(conf),
            ..Sources::default()
        });
        assert!(!next.config.snap);
        let center = next.icon_box_of(index(&next, "a.txt")).center();
        assert!((center.x - to.x).abs() < 0.5 && (center.y - to.y).abs() < 0.5);
        // The grid on again: on its cell.
        set(&mut next, |c| c.snap = true);
        assert!(next.shifts.iter().all(|s| *s == (0.0, 0.0)));
        let a = index(&next, "a.txt");
        assert_eq!(next.origin_of(a), next.grid.origin(next.slots[a]));
    }

    /// The home folder and the trash first, a USB key once UDisks mounts it: they open, the
    /// trash on Evidence's view of it; they are never renamed, copied nor put in the trash, nor
    /// dragged out; their menu opens, ejects, tells about them.
    #[test]
    fn the_places_show_beside_the_files_and_never_leave() {
        use evidence::devices::{DeviceKind, Volume};
        let folder = Folder_::new("places", &["a.txt"], &[]);
        let home = Folder_::new("places-home", &[], &[]);
        let bin = evidence::trash::Trash::at(&folder.path.join(".poubelle"));
        std::fs::create_dir_all(bin.files_dir()).unwrap();
        let mut desktop = desktop_from(Sources {
            folder: Some(folder.path.clone()),
            home: Some(home.path.clone()),
            trash: Some(bin.clone()),
            ..Sources::default()
        });
        assert_eq!(desktop.entries.len(), 3);
        assert_eq!(desktop.place(&desktop.entries[0]), Some(&Place::Home));
        assert_eq!(
            desktop.place(&desktop.entries[1]),
            Some(&Place::Trash { full: false })
        );
        assert_eq!(desktop.entries[2].name, "a.txt");
        // A USB key mounted: after the trash.
        let key = Volume {
            id: String::from("/org/freedesktop/UDisks2/block_devices/sdb1"),
            name: String::from("CLÉ"),
            kind: DeviceKind::UsbKey,
            mount_point: Some(folder.path.join("media/CLÉ")),
            size: 1 << 30,
            free: None,
            locked: false,
            ejectable: true,
        };
        let _ = desktop.update(Message::Volumes(vec![key]));
        assert_eq!(names(&desktop)[3], "CLÉ", "in the next free cell");
        // The trash full: its picture changes.
        let _ = desktop.update(Message::TrashFull(true));
        assert_eq!(
            desktop.place(&desktop.entries[1]),
            Some(&Place::Trash { full: true })
        );
        // Opened: the trash on Evidence's own view of it.
        let trash = desktop.icon_box_of(1).center();
        click(&mut desktop, trash, keyboard::Modifiers::default());
        click(&mut desktop, trash, keyboard::Modifiers::default());
        assert_eq!(desktop.launched[0].args, ["trash:///"]);
        // The home folder: never renamed nor put in the trash.
        let home_at = desktop.icon_box_of(0).center();
        click(&mut desktop, home_at, keyboard::Modifiers::default());
        let _ = desktop.update(Message::Key(KeyPress::Rename));
        assert!(desktop.renaming.is_none());
        let _ = desktop.update(Message::Key(KeyPress::Copy));
        assert!(desktop.clipboard.is_none(), "nothing copied");
        right_click(&mut desktop, home_at);
        assert_eq!(actions_of(&desktop), [Action::Open, Action::GetInfo]);
        let _ = desktop.update(Message::Key(KeyPress::Escape));
        let disk = icon_center(&desktop, "CLÉ");
        right_click(&mut desktop, disk);
        assert_eq!(
            actions_of(&desktop),
            [Action::Open, Action::Eject, Action::GetInfo]
        );
        let _ = desktop.update(Message::Key(KeyPress::Escape));
        // Pressed and moved: moved on the grid, never dragged out. Later: not a double click.
        desktop.clock = Some(Duration::from_secs(20));
        let sent = linked(&mut desktop);
        press_and_move(
            &mut desktop,
            home_at,
            home_at + iced::Vector::new(200.0, 0.0),
        );
        assert!(dragged(&sent).is_none());
        let _ = desktop.update(Message::Pointer(Pointer::Released(mouse::Button::Left)));
        let home_index = desktop
            .entries
            .iter()
            .position(|e| desktop.place(e) == Some(&Place::Home))
            .unwrap();
        assert_ne!(desktop.slots[home_index].col, 0, "moved to the right");
        // A file dragged over the trash lights it and never springs it open.
        let a = icon_center(&desktop, "a.txt");
        press_and_move(&mut desktop, a, a + iced::Vector::new(0.0, 20.0));
        assert_eq!(dragged(&sent).unwrap(), ["a.txt"]);
        let trash_index = desktop
            .entries
            .iter()
            .position(|e| desktop.place(e).is_some_and(Place::is_trash))
            .unwrap();
        let trash = desktop.icon_box_of(trash_index).center();
        dnd(&mut desktop, evidence::dnd::Event::Over(trash.x, trash.y));
        let over = desktop.over.clone().unwrap();
        assert_eq!(over.target.as_deref(), Some(bin.files_dir()));
        let launched = desktop.launched.len();
        let _ = desktop.update(Message::Spring(over.hover));
        assert_eq!(
            desktop.launched.len(),
            launched,
            "the trash never springs open"
        );
        // Hidden by the settings: gone.
        set(&mut desktop, |c| {
            c.home = false;
            c.trash = false;
            c.disks = false;
        });
        assert_eq!(names(&desktop), ["a.txt"]);
    }

    /// The places, larger icons and an icon off the grid drawn: `desktop-icons-places`.
    #[test]
    fn the_places_render() {
        use evidence::devices::{DeviceKind, Volume};
        let folder = sample_folder("render-places");
        let home = Folder_::new("render-places-home", &[], &[]);
        let bin = evidence::trash::Trash::at(&folder.path.join(".poubelle"));
        for (which, suffix) in [(Theme::Dark, ""), (Theme::Light, "-light")] {
            let _theme = in_theme(which);
            let mut desktop = sample(&folder.path);
            desktop.sources.home = Some(home.path.clone());
            desktop.sources.trash = Some(bin.clone());
            let _ = desktop.update(Message::Pictures(Found {
                folders: vec![(Folder::Plain, theme_icon("folder"))],
                places: ["user-home", "user-trash-full", "drive-removable-media-usb"]
                    .map(|name| (name.to_owned(), theme_icon(name)))
                    .to_vec(),
                ..Found::default()
            }));
            let _ = desktop.update(Message::TrashFull(true));
            let _ = desktop.update(Message::Volumes(vec![Volume {
                id: String::from("/org/freedesktop/UDisks2/block_devices/sdb1"),
                name: String::from("Clé USB"),
                kind: DeviceKind::UsbKey,
                mount_point: Some(folder.path.join("media")),
                size: 1 << 30,
                free: None,
                locked: false,
                ejectable: true,
            }]));
            set(&mut desktop, |c| {
                c.icon_size = 80;
                c.snap = false;
            });
            let from = icon_center(&desktop, "notes.txt");
            drag(&mut desktop, from, from + iced::Vector::new(-330.0, 40.0));
            let _ = desktop.update(Message::Pointer(Pointer::Moved(Point::ORIGIN)));
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                SIZE,
                on(color::palette().desktop.into(), desktop.view_desktop()),
            );
            assert!(capture(ui, &format!("desktop-icons-places{suffix}")) > 5_000);
        }
        color::set_active(Theme::Dark);
    }

    // ---- Lot DK-05: what arrives on the desktop ----

    /// A file that comes while the desktop shows is marked, the first read and the places
    /// aside; selected, it is seen; « Signaler les nouveaux éléments » off, nothing is marked.
    #[test]
    fn a_new_file_is_marked_until_it_is_selected() {
        let folder = Folder_::new("mark", &["a.txt"], &[]);
        let mut desktop = desktop(&folder.path, None);
        assert!(desktop.fresh.is_empty(), "the first read marks nothing");
        std::fs::write(folder.path.join("photo.jpg"), "x").unwrap();
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(desktop_read(&desktop), Ok(Arc::new(entries))));
        let photo = desktop.entries[index(&desktop, "photo.jpg")].clone();
        assert_eq!(desktop.mark(&photo), Some(0.0), "marked, still: no ring");
        assert!(
            desktop
                .mark(&desktop.entries[index(&desktop, "a.txt")])
                .is_none()
        );
        let at = icon_center(&desktop, "photo.jpg");
        click(&mut desktop, at, keyboard::Modifiers::default());
        assert!(desktop.mark(&photo).is_none(), "seen once selected");
        set(&mut desktop, |c| c.mark_new = false);
        std::fs::write(folder.path.join("b.txt"), "x").unwrap();
        let entries = desktop_icons::items::read(&folder.path, false).unwrap();
        let _ = desktop.update(Message::Read(desktop_read(&desktop), Ok(Arc::new(entries))));
        assert!(desktop.fresh.is_empty());
    }

    /// « Téléchargements sur le bureau »: the desktop writes Firefox's profiles as the setting
    /// changes, and sets them back when it is turned off.
    #[test]
    fn the_downloads_setting_points_firefox_at_the_desktop() {
        let folder = Folder_::new("downloads", &[], &[]);
        let root = folder.path.join(".mozilla/firefox");
        std::fs::create_dir_all(root.join("x.default-release")).unwrap();
        std::fs::write(
            root.join("profiles.ini"),
            "[Profile0]\nPath=x.default-release\nIsRelative=1\n",
        )
        .unwrap();
        let mut desktop = desktop_from(Sources {
            folder: Some(folder.path.clone()),
            firefox: vec![root.clone()],
            ..Sources::default()
        });
        let user_js = root.join("x.default-release/user.js");
        set(&mut desktop, |c| c.downloads_on_desktop = true);
        // The task runs off the interface thread; its work, done here.
        desktop_icons::downloads::apply(&desktop.sources.firefox, Some(&folder.path)).unwrap();
        let text = std::fs::read_to_string(&user_js).unwrap();
        assert!(text.contains(&format!(
            "\"browser.download.dir\", \"{}\"",
            folder.path.display()
        )));
        set(&mut desktop, |c| c.downloads_on_desktop = false);
        desktop_icons::downloads::apply(&desktop.sources.firefox, None).unwrap();
        let text = std::fs::read_to_string(&user_js).unwrap();
        assert!(text.contains("\"browser.download.folderList\", 1"));
    }

    /// A photo just arrived, its ring at full strength, and a document marked: `desktop-icons-new`.
    #[test]
    fn the_new_items_render() {
        let folder = sample_folder("render-new");
        for (which, suffix) in [(Theme::Dark, ""), (Theme::Light, "-light")] {
            let _theme = in_theme(which);
            let mut desktop = sample(&folder.path);
            let now = desktop.clock.unwrap();
            for name in ["Vacances à la mer.jpg", "notes.txt"] {
                desktop.fresh.insert(folder.path.join(name), now);
            }
            sherlock_ui::motion::set_thread_still(Some(false));
            let ui = Simulator::with_size(
                desktop_icons::settings(),
                SIZE,
                on(color::palette().desktop.into(), desktop.view_desktop()),
            );
            assert!(capture(ui, &format!("desktop-icons-new{suffix}")) > 5_000);
            sherlock_ui::motion::set_thread_still(Some(true));
        }
        color::set_active(Theme::Dark);
    }
}
