//! « Allures » (lot PZ-10): a look applied in one click writes the accent, the wallpaper, the
//! windows' look, the dock and the bar's glass in their files, beside what the user wrote there;
//! « Annuler » brings back every one of them. Capture: `allures-wide-dark`. With them, the
//! desktop's sounds of lot PZ-12 (`sounds-pz12-wide-dark`).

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
