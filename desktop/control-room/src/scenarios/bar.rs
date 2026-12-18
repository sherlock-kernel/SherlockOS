//! « Barre » (lot D-26s): the date, the seconds, the battery's percentage and the earbuds'
//! battery (lot EB-10) written in `[Bar]` of `bar.conf`, where the bar reads them, the icons
//! kept in the bar left as they were.
//! Captures: `bar-<size>-<theme>`, `bar-en-wide-light`. With them, the dock's rows of lot PZ-08
//! and the pointer's size and theme of lot PZ-09 (`pointer-pz09-wide-dark`).

use dock_config::bar::BarConfig;

use super::*;

#[test]
fn the_bar_page_writes_what_the_bar_shows_beside_its_icons() {
    let (_tmp, mut app) = bench_with("bar", &[("bar/bar.conf", "[Tray]\nPinned=vpn;discord\n")]);
    let _ = app.update(Message::Go(Page::Bar));
    assert_eq!(app.settings.bar, BarConfig::default());
    for change in [
        Change::BarDate(false),
        Change::BarSeconds(true),
        Change::BarPercent(false),
        Change::BarEarbuds(false),
    ] {
        let _ = app.update(Message::Set(change));
    }
    app.finish_writes();
    let text = fs::read_to_string(&app.paths.bar).expect("bar.conf");
    assert!(text.starts_with("[Tray]\nPinned=vpn;discord\n"), "{text}");
    assert_eq!(
        BarConfig::parse(&text).0,
        BarConfig {
            show_date: false,
            show_seconds: true,
            battery_percent: false,
            earbuds_battery: false,
            ..BarConfig::default()
        }
    );
    // Back as it was: only the keys that change are written.
    let _ = app.update(Message::Set(Change::BarDate(true)));
    app.finish_writes();
    let text = fs::read_to_string(&app.paths.bar).expect("bar.conf");
    assert!(text.contains("ShowDate=true\nShowSeconds=true\nBatteryPercent=false\n"));
    assert_eq!(
        crate::search::search("secondes")[0].setting,
        Setting::BarSeconds
    );
    assert_eq!(
        crate::search::search("afficher la batterie des appareils")[0].setting,
        Setting::BarEarbuds
    );
    assert!(text.contains("EarbudsBattery=false\n"), "{text}");
    assert_eq!(Page::from_id("bar"), Some(Page::Bar));

    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = in_theme(which);
        app.settle();
        for &(size, size_name) in &SIZES {
            if which == Theme::Light && size_name == "narrow" {
                continue;
            }
            let path = capture(&app, &format!("bar-{size_name}-{theme_name}"), size);
            assert!(path.exists(), "{}", path.display());
        }
    }
    use sherlock_ui::i18n::{Language, set_thread_language};
    let _theme = in_theme(Theme::Light);
    set_thread_language(Some(Language::English));
    capture(&app, "bar-en-wide-light", SIZES[0].0);
    set_thread_language(None);
}

/// Lot PZ-07: the clock's hours, the icons shown and the bar's glass written in `bar.conf`
/// from the page, Sherlock's head in `sherlock.conf`; each found by the search. Capture:
/// `bar-look-wide-dark`.
#[test]
fn the_bar_s_hours_icons_and_glass() {
    use dock_config::bar::{BarGlass, ClockFormat};
    let (_tmp, mut app) = bench_with("bar-look", &[("bar/bar.conf", "[Tray]\nPinned=vpn\n")]);
    let _ = app.update(Message::Go(Page::Bar));
    {
        let mut ui = simulator(&app, (cr::WINDOW.0, 2000.0));
        for shown in [
            t::BAR_ICONS_CARD.get(),
            t::BAR_NETWORK.get(),
            t::BAR_SHERLOCK.get(),
            t::BAR_TRAY.get(),
            t::BAR_GLASS.get(),
        ] {
            assert!(ui.find(shown).is_ok(), "{shown}");
        }
        ui.click(t::BAR_CLOCK_12.get()).expect("12 hours");
        ui.click(t::BAR_GLASS_TINTED.get()).expect("tinted");
        for message in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(message);
        }
    }
    for change in [
        Change::BarNetwork(false),
        Change::BarBluetooth(false),
        Change::BarSound(false),
        Change::BarBattery(false),
        Change::BarTray(false),
        Change::Presence(crate::app::Presence::Bar(false)),
    ] {
        let _ = app.update(Message::Set(change));
    }
    let _ = app.flush();
    app.finish_writes();
    let text = fs::read_to_string(&app.paths.bar).expect("bar.conf");
    assert!(text.starts_with("[Tray]\nPinned=vpn\n"), "{text}");
    assert_eq!(
        BarConfig::parse(&text).0,
        BarConfig {
            clock: ClockFormat::Twelve,
            show_network: false,
            show_bluetooth: false,
            show_sound: false,
            show_battery: false,
            show_tray: false,
            glass: BarGlass::Tinted,
            ..BarConfig::default()
        }
    );
    let sherlock = desktop_config::sherlock::Config::read(&app.paths.sherlock).expect("read");
    assert!(!sherlock.bar, "the head out of the bar");
    app.settle();
    capture(&app, "bar-look-wide-dark", SIZES[0].0);
    for (query, setting) in [
        ("12 heures", Setting::BarClock),
        ("format de l'heure", Setting::BarClock),
        ("wifi", Setting::BarNetwork),
        ("barre bluetooth", Setting::BarBluetooth),
        ("volume", Setting::BarSound),
        ("afficher la batterie", Setting::BarBattery),
        ("afficher sherlock", Setting::BarSherlock),
        ("zone de notification", Setting::BarTray),
        ("discord", Setting::BarTray),
        ("barre teinte", Setting::BarGlass),
        ("verre de la barre", Setting::BarGlass),
    ] {
        let hits = crate::search::search(query);
        assert!(hits.iter().any(|h| h.setting == setting), "{query}");
    }
    assert_eq!(Setting::BarSherlock.file(), Some(File::Sherlock));
}

/// Lot PZ-08: « Dock » › « Dans le Dock »: the recent applications and the dots in `dock.conf`,
/// the windows minimized into their icon or not in `appearance.conf`; each found by the search.
/// Capture: `dock-pz08-wide-dark`.
#[test]
fn the_dock_s_recents_dots_and_minimize_effect() {
    use appearance_config::MinimizeEffect;
    let (_tmp, mut app) = bench_with("dock-pz08", &[("dock/dock.conf", "[Dock]\nIconSize=52\n")]);
    let _ = app.update(Message::Go(Page::Dock));
    assert!(!app.settings.dock.recents && app.settings.dock.indicators);
    {
        let mut ui = simulator(&app, (cr::WINDOW.0, 2400.0));
        for shown in [
            t::DOCK_RECENTS.get(),
            t::DOCK_INDICATORS.get(),
            t::MINIMIZE_INTO_ICON.get(),
        ] {
            assert!(ui.find(shown).is_ok(), "{shown}");
        }
    }
    for change in [
        Change::DockRecents(true),
        Change::DockIndicators(false),
        Change::MinimizeIntoIcon(false),
    ] {
        let _ = app.update(Message::Set(change));
    }
    let _ = app.flush();
    app.finish_writes();
    let dock = fs::read_to_string(&app.paths.dock).expect("dock.conf");
    assert!(dock.starts_with("[Dock]\nIconSize=52\n"), "{dock}");
    assert!(
        dock.contains("ShowRecents=true\n") && dock.contains("ShowIndicators=false\n"),
        "{dock}"
    );
    let appearance = fs::read_to_string(&app.paths.appearance).expect("appearance.conf");
    assert!(appearance.contains("MinimizeEffect=scale"), "{appearance}");
    let read = Settings::load(&app.paths).0;
    assert!(read.dock.recents && !read.dock.indicators);
    assert_eq!(read.appearance.look.minimize, MinimizeEffect::Scale);
    app.settle();
    capture(&app, "dock-pz08-wide-dark", SIZES[0].0);
    for (query, setting) in [
        ("applications récentes", Setting::DockRecents),
        ("dock récentes", Setting::DockRecents),
        ("indicateurs", Setting::DockIndicators),
        ("dock points", Setting::DockIndicators),
        ("réduire dans l'icône", Setting::MinimizeIntoIcon),
        ("génie", Setting::MinimizeIntoIcon),
        ("minimiser", Setting::MinimizeIntoIcon),
    ] {
        let hits = crate::search::search(query);
        assert!(hits.iter().any(|h| h.setting == setting), "{query}");
    }
    assert_eq!(Setting::MinimizeIntoIcon.file(), Some(File::Appearance));
}

/// Lot PZ-09: the pointer's size and theme, on the Touchpad and mouse page, written in
/// `pointer.conf` beside the clicks shown, found by search; SherlockOS's theme by default.
#[test]
fn the_pointer_s_size_and_theme() {
    let (_tmp, mut app) = bench_with(
        "pointer-pz09",
        &[("sherlockos/pointer.conf", "# mine\nshow-clicks = true\n")],
    );
    let _ = app.update(Message::Go(Page::Touchpad));
    assert_eq!(app.settings.pointer.cursor_size, None);
    assert_eq!(app.settings.pointer.cursor_theme, None);
    {
        let mut ui = simulator(&app, (cr::WINDOW.0, 2400.0));
        for shown in [t::CURSOR_SIZE.get(), t::CURSOR_THEME.get()] {
            assert!(ui.find(shown).is_ok(), "{shown}");
        }
    }
    // The slider's ends are the smallest and the largest pointer, by steps of 8.
    assert_eq!(crate::app::cursor_size_of(0), 24);
    assert_eq!(crate::app::cursor_size_of(100), 64);
    assert_eq!(crate::app::cursor_size_of(20), 32);
    assert_eq!(crate::app::cursor_share(48), 60);
    let adwaita = crate::app::intern_name("Adwaita");
    for change in [Change::CursorSize(60), Change::CursorTheme(Some(adwaita))] {
        let _ = app.update(Message::Set(change));
    }
    let _ = app.flush();
    app.finish_writes();
    let text = fs::read_to_string(&app.paths.pointer).expect("pointer.conf");
    assert_eq!(
        text,
        "# mine\nshow-clicks = true\ncursor-size = 48\ncursor-theme = Adwaita\n"
    );
    let read = Settings::load(&app.paths).0;
    assert_eq!(read.pointer.cursor_size, Some(48));
    assert_eq!(read.pointer.cursor_theme.as_deref(), Some("Adwaita"));
    app.settle();
    capture(&app, "pointer-pz09-wide-dark", SIZES[0].0);
    // Back to SherlockOS's.
    let _ = app.update(Message::Set(Change::CursorTheme(None)));
    let _ = app.flush();
    app.finish_writes();
    let text = fs::read_to_string(&app.paths.pointer).expect("pointer.conf");
    assert!(text.ends_with("cursor-theme = sherlockos\n"), "{text}");
    for (query, setting) in [
        ("taille du pointeur", Setting::CursorSize),
        ("curseur grand", Setting::CursorSize),
        ("thème du pointeur", Setting::CursorTheme),
        ("curseur adwaita", Setting::CursorTheme),
    ] {
        let hits = crate::search::search(query);
        assert!(hits.iter().any(|h| h.setting == setting), "{query}");
    }
    assert_eq!(Setting::CursorTheme.file(), Some(File::Pointer));
}
