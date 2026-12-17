//! « Allures » (lot PZ-10): a look applied in one click writes the accent, the wallpaper, the
//! windows' look, the dock and the bar's glass in their files, beside what the user wrote there;
//! « Annuler » brings back every one of them. Capture: `allures-wide-dark`. With them, the
//! desktop's sounds of lot PZ-12 (`sounds-pz12-wide-dark`) and the icon theme of lot PZ-11
//! (`icon-themes-wide-dark`).

use appearance_config::{AccentChoice, Corners};
use dock_config::bar::BarGlass;

use super::*;
use crate::allures::Allure;

#[test]
fn an_allure_is_applied_and_undone_in_one_click() {
    let (_, dirs) = wallpapers();
    let found = Arc::new(thumbnails::load(dirs));
    let (_tmp, mut app) = bench_with(
        "allures",
        &[
            (
                "appearance/appearance.conf",
                "# mine\n[Appearance]\nTheme=dark\nAccent=pink\n",
            ),
            (
                "dock/dock.conf",
                "[Dock]\nIconSize=60\nMagnification=false\n",
            ),
            ("bar/bar.conf", "[Tray]\nPinned=vpn\n"),
        ],
    );
    let _ = app.update(Message::Thumbnails(found));
    let _ = app.update(Message::Go(Page::Appearance));
    let before = app.settings.clone();
    assert!(Allure::ALL.iter().all(|a| !a.is_current(&before)));
    let messages: Vec<Message> = {
        let mut ui = simulator(&app, (cr::WINDOW.0, 2400.0));
        for shown in [
            t::ALLURES.get(),
            t::ALLURE_AURORA.get(),
            t::ALLURE_GRAPHITE.get(),
        ] {
            assert!(ui.find(shown).is_ok(), "{shown}");
        }
        // Nothing to undo yet.
        assert!(ui.find(t::ALLURE_UNDO.get()).is_err());
        ui.click(t::ALLURE_GRAPHITE.get())
            .expect("the graphite allure");
        ui.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
    let _ = app.flush();
    app.finish_writes();
    assert!(Allure::Graphite.is_current(&app.settings));
    let read = Settings::load(&app.paths).0;
    assert!(Allure::Graphite.is_current(&read), "written: {read:?}");
    let appearance = fs::read_to_string(&app.paths.appearance).expect("appearance.conf");
    assert!(
        appearance.starts_with("# mine\n[Appearance]\nTheme=dark\n"),
        "{appearance}"
    );
    assert!(appearance.contains("Accent=graphite") && appearance.contains("WindowCorners=small"));
    let bar = fs::read_to_string(&app.paths.bar).expect("bar.conf");
    assert!(
        bar.contains("Pinned=vpn") && bar.contains("Glass=opaque"),
        "{bar}"
    );
    app.settle();
    capture(&app, "allures-wide-dark", SIZES[0].0);
    let messages: Vec<Message> = {
        let mut ui = simulator(&app, (cr::WINDOW.0, 2400.0));
        ui.click(t::ALLURE_UNDO.get()).expect("undo");
        ui.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
    let _ = app.flush();
    app.finish_writes();
    assert!(app.allure_undo.is_none());
    let read = Settings::load(&app.paths).0;
    assert_eq!(read.appearance.accent, before.appearance.accent);
    assert_eq!(read.appearance.look, before.appearance.look);
    assert_eq!(
        read.wallpaper
            .wallpaper
            .as_deref()
            .unwrap_or(sherlock_ui::wallpapers::DEFAULT),
        before
            .wallpaper
            .wallpaper
            .as_deref()
            .unwrap_or(sherlock_ui::wallpapers::DEFAULT)
    );
    assert_eq!(read.dock.icon_size, before.dock.icon_size);
    assert_eq!(read.dock.magnification, before.dock.magnification);
    assert_eq!(read.bar.glass, before.bar.glass);
    assert_eq!(
        read.appearance.accent,
        AccentChoice::Preset(appearance_config::Accent::Pink)
    );

    // Another change after an allure keeps it: nothing to undo any more.
    let _ = app.update(Message::Allure(Allure::Aurora));
    assert!(app.allure_undo.is_some());
    assert_eq!(app.settings.appearance.look.corners, Corners::Rounder);
    let _ = app.update(Message::Set(Change::BarGlass(BarGlass::Tinted)));
    assert!(app.allure_undo.is_none());
    for query in ["allures", "thème global", "préréglage"] {
        let hits = crate::search::search(query);
        assert!(
            hits.iter().any(|h| h.setting == Setting::Allures),
            "{query}"
        );
    }
}

/// Lot PZ-12: « Sons du bureau » on « Son », off by default; turned on, a theme chosen and an
/// event turned off, written in `sounds.conf` beside the user's lines; found by search.
#[test]
fn the_desktop_sounds_are_chosen_on_the_sound_page() {
    use desktop_config::sounds::Event;
    let (_tmp, mut app) = bench_with("sounds-pz12", &[("sherlockos/sounds.conf", "# mine\n")]);
    let _ = app.update(Message::Go(Page::Sound));
    assert!(!app.settings.sounds.enabled);
    {
        let mut ui = simulator(&app, (cr::WINDOW.0, 2400.0));
        for shown in [
            t::DESKTOP_SOUNDS.get(),
            t::SOUND_THEME.get(),
            t::SOUND_TRY.get(),
            t::SOUND_NOTIFICATION.get(),
            t::SOUND_TRASH.get(),
        ] {
            assert!(ui.find(shown).is_ok(), "{shown}");
        }
    }
    let freedesktop = crate::app::intern_name("freedesktop");
    for change in [
        Change::DesktopSounds(true),
        Change::SoundTheme(Some(freedesktop)),
        Change::SoundEvent(Event::Volume, false),
    ] {
        let _ = app.update(Message::Set(change));
    }
    let _ = app.flush();
    app.finish_writes();
    let text = fs::read_to_string(&app.paths.sounds).expect("sounds.conf");
    assert_eq!(
        text,
        "# mine\nenabled = true\ntheme = freedesktop\nvolume = false\n"
    );
    let read = Settings::load(&app.paths).0;
    assert!(read.sounds.plays(Event::Notification) && !read.sounds.plays(Event::Volume));
    app.settle();
    capture(&app, "sounds-pz12-wide-dark", SIZES[0].0);
    for (query, setting) in [
        ("sons du bureau", Setting::DesktopSounds),
        ("thème sonore", Setting::SoundTheme),
        ("son capture", Setting::SoundEvent(Event::Screenshot)),
        ("son corbeille", Setting::SoundEvent(Event::Trash)),
    ] {
        let hits = crate::search::search(query);
        assert!(hits.iter().any(|h| h.setting == setting), "{query}");
    }
    assert_eq!(Setting::SoundTheme.file(), Some(File::Sounds));
}

/// An icon theme of `share/icons`, its applications' icons the `names`, each a coloured
/// rounded square.
fn icon_theme_fixture(share: &Path, folder: &str, name: &str, colour: &str, names: &[&str]) {
    let dir = share.join("icons").join(folder);
    fs::create_dir_all(dir.join("scalable/apps")).expect("theme folder");
    let index = format!(
        "[Icon Theme]\nName={name}\nDirectories=scalable/apps\n\
         [scalable/apps]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Applications\n"
    );
    fs::write(dir.join("index.theme"), index).expect("index");
    for (i, icon) in names.iter().enumerate() {
        let radius = 8 + 6 * i;
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\">\
             <rect x=\"4\" y=\"4\" width=\"56\" height=\"56\" rx=\"{radius}\" fill=\"{colour}\"/></svg>"
        );
        fs::write(dir.join(format!("scalable/apps/{icon}.svg")), svg).expect("icon");
    }
}

/// Lot PZ-11: « Icônes des applications » on « Apparence »: SherlockOS's ringed by default,
/// each installed theme that draws applications shown with a few of its icons; a click writes
/// `IconTheme` beside the user's lines, SherlockOS's again writes `sherlockos`; found by search.
#[test]
fn the_icon_theme_is_chosen_on_the_appearance_page() {
    let (tmp, mut app) = bench_with(
        "icon-themes",
        &[(
            "appearance/appearance.conf",
            "# mine\n[Appearance]\nTheme=dark\n",
        )],
    );
    let share = tmp.0.join("share");
    let names = [
        "system-file-manager",
        "utilities-terminal",
        "firefox",
        "accessories-text-editor",
        "preferences-system",
    ];
    icon_theme_fixture(
        &share,
        icon_theme::sherlockos::THEME,
        "SherlockOS",
        "#2E7D5B",
        &["evidence", "terminal", "control-room"],
    );
    icon_theme_fixture(&share, "Papirus", "Papirus", "#3B82F6", &names);
    icon_theme_fixture(&share, "breeze", "Breeze", "#E5E7EB", &names[..4]);
    // Places only: no applications to show, so not offered.
    fs::create_dir_all(share.join("icons/Places")).expect("folder");
    fs::write(
        share.join("icons/Places/index.theme"),
        "[Icon Theme]\nName=Places\nDirectories=p\n[p]\nSize=16\nContext=Places\n",
    )
    .expect("index");
    let choices = crate::pages::appearance::icon_choices(&[share], None);
    let shown: Vec<_> = choices
        .iter()
        .map(|c| (c.folder, c.name.as_str(), c.icons.len()))
        .collect();
    assert_eq!(
        shown,
        [
            (None, t::ICON_THEME_HOUSE.get(), 3),
            (Some("breeze"), "Breeze", 4),
            (Some("Papirus"), "Papirus", 5)
        ]
    );
    app.icon_choices = std::sync::OnceLock::from(Arc::new(choices));
    let _ = app.update(Message::Go(Page::Appearance));
    assert_eq!(app.settings.appearance.icon_theme, None);
    let messages: Vec<Message> = {
        let mut ui = simulator(&app, (cr::WINDOW.0, 2400.0));
        for shown in [t::ICON_THEME.get(), "Breeze", "Papirus"] {
            assert!(ui.find(shown).is_ok(), "{shown}");
        }
        ui.click("Papirus").expect("the Papirus theme");
        ui.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
    let _ = app.flush();
    app.finish_writes();
    assert_eq!(
        app.settings.appearance.icon_theme.as_deref(),
        Some("Papirus")
    );
    let written = fs::read_to_string(&app.paths.appearance).expect("appearance.conf");
    assert_eq!(
        written,
        "# mine\n[Appearance]\nTheme=dark\nIconTheme=Papirus\n"
    );
    // What the session's programs read from it (lot PZ-11).
    let config = tmp.0.join("config");
    assert_eq!(
        icon_theme::chosen_theme(&config).as_deref(),
        Some("Papirus")
    );
    app.settle();
    capture(&app, "icon-themes-wide-dark", SIZES[0].0);
    let _ = app.update(Message::Set(Change::IconTheme(None)));
    let _ = app.flush();
    app.finish_writes();
    let written = fs::read_to_string(&app.paths.appearance).expect("appearance.conf");
    assert!(written.ends_with("IconTheme=sherlockos\n"), "{written}");
    assert_eq!(icon_theme::chosen_theme(&config), None);
    for query in ["icônes", "papirus", "thème d'icônes"] {
        let hits = crate::search::search(query);
        assert!(
            hits.iter().any(|h| h.setting == Setting::IconTheme),
            "{query}"
        );
    }
}

/// Lot PZ-06: « Texte » on « Apparence »: the text size among the five offered, the interface
/// and monospace fonts among the installed ones (the house ones first); written in
/// `appearance.conf` beside the user's lines; the house font writes `sherlockos` again; an
/// allure sets the size and « Annuler » brings it back; found by search. Capture:
/// `text-narrow-dark`, the page in a narrow window, the card with Cantarell at 110 %.
#[test]
fn the_text_size_and_fonts_are_chosen_on_the_appearance_page() {
    use appearance_config::TextSize;
    let (_tmp, mut app) = bench_with(
        "text",
        &[(
            "appearance/appearance.conf",
            "# mine\n[Appearance]\nTheme=dark\n",
        )],
    );
    let families = (
        vec![String::from("Cantarell"), String::from("Noto Sans")],
        vec![String::from("Fira Code")],
    );
    let _ = app.font_families.set(Arc::new(families));
    let _ = app.update(Message::Go(Page::Appearance));
    let percent = |n: u8| sherlock_ui::strings::percent(n);
    let messages: Vec<Message> = {
        let mut ui = simulator(&app, (cr::WINDOW.0, 2400.0));
        for shown in [
            t::TEXT_CARD.get(),
            t::TEXT_SIZE.get(),
            t::INTERFACE_FONT.get(),
            t::MONOSPACE_FONT.get(),
        ] {
            assert!(ui.find(shown).is_ok(), "{shown}");
        }
        for n in [90, 100, 125, 150] {
            assert!(ui.find(percent(n).as_str()).is_ok(), "{n}");
        }
        ui.click(percent(110).as_str()).expect("110 %");
        ui.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
    let cantarell = crate::app::intern_name("Cantarell");
    let fira = crate::app::intern_name("Fira Code");
    for change in [
        Change::InterfaceFont(Some(cantarell)),
        Change::MonospaceFont(Some(fira)),
    ] {
        let _ = app.update(Message::Set(change));
    }
    let _ = app.flush();
    app.finish_writes();
    let written = fs::read_to_string(&app.paths.appearance).expect("appearance.conf");
    assert_eq!(
        written,
        "# mine\n[Appearance]\nTheme=dark\nTextSize=110\nInterfaceFont=Cantarell\nMonospaceFont=Fira Code\n"
    );
    app.settle();
    capture(&app, "text-narrow-dark", (SIZES[1].0.0, 3400.0));
    let _ = app.update(Message::Set(Change::MonospaceFont(None)));
    let _ = app.flush();
    app.finish_writes();
    let written = fs::read_to_string(&app.paths.appearance).expect("appearance.conf");
    assert!(written.ends_with("MonospaceFont=sherlockos\n"), "{written}");

    // An allure sets the size, « Annuler » brings back the one chosen.
    let _ = app.update(Message::Allure(Allure::Graphite));
    assert_eq!(
        app.settings.appearance.text.size,
        TextSize::new(90).unwrap()
    );
    let undo = app.allure_undo.clone().expect("undo");
    assert!(undo.contains(&Change::TextSize(TextSize::new(110).unwrap())));

    for (query, setting) in [
        ("taille du texte", Setting::TextSize),
        ("agrandir le texte", Setting::TextSize),
        ("police", Setting::InterfaceFont),
        ("chasse fixe", Setting::MonospaceFont),
    ] {
        let hits = crate::search::search(query);
        assert!(hits.iter().any(|h| h.setting == setting), "{query}");
    }
    assert_eq!(Setting::TextSize.file(), Some(File::Appearance));
}

/// Lot PZ-06: at the largest text size offered, 150 %, the pages keep their layout: no label
/// cut, no control pushed out of its card. In a process of its own, where the text size is the
/// process's. Captures: `large-text-appearance-wide-dark`, `large-text-appearance-narrow-dark`,
/// `large-text-accessibility-wide-dark`.
#[test]
fn the_pages_keep_their_layout_at_the_largest_text() {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "--exact",
            "scenarios::allures::captures_at_the_largest_text",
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
#[ignore = "run by the_pages_keep_their_layout_at_the_largest_text, in a process of its own"]
fn captures_at_the_largest_text() {
    if std::env::var_os("SHERLOCKOS_LARGEST_TEXT").is_none() {
        println!("skipped: run by its parent test");
        return;
    }
    sherlock_ui::typography::set_scale(1.5);
    let (_tmp, mut app) = bench_with(
        "largest-text",
        &[("appearance/appearance.conf", "[Appearance]\nTextSize=150\n")],
    );
    let _ = app.font_families.set(Arc::new((Vec::new(), Vec::new())));
    let _ = app.update(Message::Go(Page::Appearance));
    app.settle();
    capture(&app, "large-text-appearance-wide-dark", SIZES[0].0);
    capture(&app, "large-text-appearance-narrow-dark", SIZES[1].0);
    let _ = app.update(Message::Go(Page::Accessibility));
    app.settle();
    capture(&app, "large-text-accessibility-wide-dark", SIZES[0].0);
}
