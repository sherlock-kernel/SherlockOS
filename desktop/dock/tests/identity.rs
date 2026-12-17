//! The application of a window (lot D-74): an open application found under its entry by its
//! process, and one without entry kept in the dock by an entry made for it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dock::app::{Dock, Message, Sources};
use dock::entry::Catalog;
use dock::icons::IconLookup;
use dock::identity::Identities;
use dock::items::Kind;
use dock::windows::{Recorder, Window, Windows};
use dock_config::DockConfig;
use iced::window::Id;
use mime_apps::identity::{Proc, Resolver};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dock-identity-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        std::fs::create_dir_all(dir.join("data/applications")).is_ok(),
        "folder"
    );
    dir
}

/// A process of the fake `/proc` under `root`.
fn process(root: &Path, pid: u32, cgroup: &str, args: &[&str], environ: &[&str]) {
    let dir = root.join("proc").join(pid.to_string());
    assert!(std::fs::create_dir_all(&dir).is_ok(), "process");
    assert!(
        std::fs::write(dir.join("stat"), format!("{pid} (x) S 1 1 1")).is_ok(),
        "stat"
    );
    assert!(
        std::fs::write(dir.join("cgroup"), format!("0::/app.slice/{cgroup}\n")).is_ok(),
        "cgroup"
    );
    let nul = |parts: &[&str]| -> Vec<u8> {
        parts
            .iter()
            .flat_map(|p| [p.as_bytes(), b"\0"].concat())
            .collect()
    };
    assert!(
        std::fs::write(dir.join("cmdline"), nul(args)).is_ok(),
        "cmdline"
    );
    assert!(
        std::fs::write(dir.join("environ"), nul(environ)).is_ok(),
        "environ"
    );
    assert!(
        std::os::unix::fs::symlink(args[0], dir.join("exe")).is_ok(),
        "exe"
    );
}

fn dock_over(root: &Path) -> Dock {
    let data = vec![root.join("data")];
    let catalog = Catalog::load(&data);
    // Sherlock out of the dock: the open applications alone.
    let mut config = DockConfig::default();
    config.sherlock = false;
    let sources = Sources {
        lookup: IconLookup::new(&data, None, None),
        catalog: catalog.clone(),
        config,
        config_path: None,
        pinned: Vec::new(),
        data_dirs: data,
        home: None,
        gtk_theme: None,
        chosen_theme: None,
        control: Arc::new(Recorder::default()),
        applications: false,
    };
    let mut dock = Dock::new(sources);
    dock.identities = Identities::with(
        &catalog,
        Resolver::new(Proc::new(root.join("proc")), Vec::new()),
    );
    let _ = dock.update(Message::Surface(Id::unique()));
    dock
}

fn names(dock: &Dock) -> Vec<&str> {
    dock.items.iter().map(|i| i.name.as_str()).collect()
}

#[test]
fn a_flatpak_window_has_its_entry_and_can_be_kept() {
    let root = scratch("flatpak");
    let entry = "[Desktop Entry]\nType=Application\nName=Heroic Games Launcher\n\
Exec=/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=heroic-run --file-forwarding com.heroicgameslauncher.hgl @@u %u @@\n\
Categories=Game;PackageManager;\nX-Flatpak=com.heroicgameslauncher.hgl\n";
    std::fs::write(
        root.join("data/applications/com.heroicgameslauncher.hgl.desktop"),
        entry,
    )
    .expect("entry");
    // No `StartupWMClass` here: only the sandbox tells the window `Heroic` is this entry's.
    process(
        &root,
        700,
        "app-flatpak-com.heroicgameslauncher.hgl-4242.scope",
        &["/app/bin/heroic/heroic"],
        &[],
    );
    let mut dock = dock_over(&root);
    let windows = Windows {
        list: vec![Window {
            pid: Some(700),
            ..Window::new(1, "Heroic", true)
        }],
        controllable: true,
        ..Windows::default()
    };
    let _ = dock.update(Message::Windows(windows.clone()));
    // The games hidden: a launcher the user opened still has its icon, under its name.
    assert_eq!(names(&dock), ["Heroic Games Launcher"]);
    assert_eq!(dock.open_windows(0), Some((1, true)));
    // Not kept while the games are hidden: pinned, it would vanish (issue #944).
    assert!(!dock.abilities(0).keep);
    let _ = dock.update(Message::Games(true));
    assert!(dock.abilities(0).keep);
    let _ = dock.keep(0);
    assert_eq!(dock.pinned, ["com.heroicgameslauncher.hgl"]);
    assert_eq!(names(&dock), ["Heroic Games Launcher"]);
    assert!(dock.items[0].pinned);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_open_application_without_entry_gets_one_when_kept() {
    let root = scratch("unknown");
    // An AppImage nothing integrated: its program runs from a temporary mount.
    process(
        &root,
        800,
        "app.slice",
        &["/tmp/.mount_Toolab/tool", "--profile", "work"],
        &["APPIMAGE=/home/u/Apps/Tool.AppImage"],
    );
    let mut dock = dock_over(&root);
    let windows = Windows {
        list: vec![Window {
            pid: Some(800),
            ..Window::new(1, "tool", true)
        }],
        controllable: true,
        ..Windows::default()
    };
    let _ = dock.update(Message::Windows(windows));
    assert_eq!(names(&dock), ["tool"]);
    assert_eq!(dock.items[0].kind, Kind::Window(String::from("tool")));
    assert!(dock.abilities(0).keep, "kept through an entry made for it");
    let (id, _) = dock.entry_for_window(0).expect("an entry");
    assert_eq!(id, "sherlockos-pinned-tool");
    let _ = dock.keep(0);
    let file = root.join("data/applications/sherlockos-pinned-tool.desktop");
    let text = std::fs::read_to_string(&file).expect("written");
    assert!(
        text.contains("Exec=/home/u/Apps/Tool.AppImage --profile work\n"),
        "{text}"
    );
    assert!(text.contains("StartupWMClass=tool\n") && text.contains("NoDisplay=true\n"));
    // Pinned under its new entry, its window its own: one icon, with its dot.
    assert_eq!(dock.pinned, ["sherlockos-pinned-tool"]);
    assert_eq!(names(&dock), ["tool"]);
    assert!(matches!(dock.items[0].kind, Kind::App(_)) && dock.items[0].pinned);
    assert_eq!(dock.open_windows(0), Some((1, true)));
    assert_eq!(dock.separator, None);
    // Without a process, nothing to make an entry from.
    let windows = Windows {
        list: vec![Window::new(2, "other", false)],
        controllable: true,
        ..Windows::default()
    };
    let _ = dock.update(Message::Windows(windows));
    let other = dock
        .items
        .iter()
        .position(|i| i.name == "other")
        .expect("its icon");
    assert!(!dock.abilities(other).keep);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_picker_is_under_the_icon_of_the_application_that_asked() {
    let root = scratch("picker");
    for (id, name, exec) in [
        ("org.example.Notes", "Notes", "/usr/bin/notes"),
        ("evidence", "Evidence", "/usr/lib/sherlockos/evidence"),
    ] {
        let entry = format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\n");
        std::fs::write(root.join(format!("data/applications/{id}.desktop")), entry).expect("entry");
    }
    process(&root, 900, "app.slice", &["/usr/bin/notes"], &[]);
    process(
        &root,
        901,
        "app.slice",
        &["/usr/lib/sherlockos/evidence", "--choose"],
        &[],
    );
    let mut dock = dock_over(&root);
    let notes = Window {
        pid: Some(900),
        title: String::from("Notes"),
        ..Window::new(1, "org.example.Notes", false)
    };
    // The picker as the compositor tells it since lot Q-316: a dialog of the window it was
    // opened for, with that window's app_id and process (`compositor::foreign`).
    let picker = Window {
        pid: Some(900),
        title: String::from("Ouvrir un fichier"),
        ..Window::new(2, "org.example.Notes", true)
    };
    let windows = Windows {
        list: vec![notes.clone(), picker],
        controllable: true,
        ..Windows::default()
    };
    let _ = dock.update(Message::Windows(windows));
    // One icon, holding both windows, its dot lit: no Evidence of its own.
    assert_eq!(names(&dock), ["Notes"]);
    assert_eq!(dock.open_windows(0), Some((2, true)));
    // What the compositor told before: Evidence's own window, under an Evidence icon.
    let alone = Window {
        pid: Some(901),
        title: String::from("Ouvrir un fichier"),
        ..Window::new(2, "evidence-picker", true)
    };
    let windows = Windows {
        list: vec![notes, alone],
        controllable: true,
        ..Windows::default()
    };
    let _ = dock.update(Message::Windows(windows));
    assert_eq!(names(&dock), ["Notes", "Evidence"]);
    let _ = std::fs::remove_dir_all(&root);
}
