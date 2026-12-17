//! The captures of the Games interface (lot J-27), rendered without a screen by iced's
//! simulator on the software renderer: the home screen and its shelves, a game's page, the
//! library, the downloads, a sheet, the placeholders while loading, in both themes and on a
//! small screen. Written to `target/tmp/games-<name>-tiny-skia.png`; the references are in
//! `desktop/visual-check/references`. The pictures are drawn here (discs on a color, as the
//! board draws its games): no game's real art.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use games::source::{Id, Install, LastPlayed, Listed, Played, Progress, Status};
use iced::{Pixels, Settings};
use iced_test::simulator::Simulator;
use image::{Rgba, RgbaImage};
use sherlock_ui::color::{self, Theme};
use sherlock_ui::{theme, typography};

use crate::app::options::Action;
use crate::app::tests::Fake;
use crate::app::{App, Full, Message, Picture, Quick, Screen, Sheet, Tab, Target};
use crate::focus::{Direction, Focus};
use crate::pad::{Controller, Event as PadEvent, Kind, Press};

/// The fictional games of the captures.
const NAMES: [&str; 14] = [
    "Les Rives d'Ambre",
    "Nébuleuse",
    "Forge du Nord",
    "Cartographe",
    "Héliotrope",
    "Marées Hautes",
    "Le Dernier Phare",
    "Sentinelles",
    "Jardins Suspendus",
    "Orbite Basse",
    "Brume",
    "Petits Engrenages",
    "Archipel",
    "Ville Lanterne",
];

/// The colors of each game's picture: its ground, its two discs.
const HUES: [[[u8; 3]; 3]; 7] = [
    [[0x32, 0x6D, 0x93], [0xF0, 0xC4, 0x8A], [0x0E, 0x1A, 0x2E]],
    [[0x85, 0xC5, 0x95], [0x16, 0x31, 0x4F], [0xF4, 0xEB, 0xE3]],
    [[0xF4, 0xEB, 0xE3], [0x32, 0x6D, 0x93], [0xF6, 0xB5, 0xA6]],
    [[0x1B, 0x3F, 0x63], [0x5B, 0xA3, 0xD0], [0x85, 0xC5, 0x95]],
    [[0xF6, 0xB5, 0xA6], [0x2B, 0x5F, 0x86], [0xF4, 0xEB, 0xE3]],
    [[0x14, 0x23, 0x3B], [0xF0, 0xC4, 0x8A], [0x8F, 0xC1, 0xE8]],
    [[0x5B, 0xA3, 0xD0], [0x0B, 0x12, 0x20], [0xF0, 0xC4, 0x8A]],
];

/// A picture of `width` by `height`: a ground and two discs, with a soft light from the top.
pub(crate) fn art(n: usize, width: u32, height: u32) -> RgbaImage {
    let [ground, a, b] = HUES[n % HUES.len()];
    let (w, h) = (width as f32, height as f32);
    let discs = [
        (w * 0.72, h * 0.30, w.min(h) * 0.42, a),
        (w * 0.30, h * 0.85, w.min(h) * 0.55, b),
    ];
    RgbaImage::from_fn(width, height, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let mut c = ground;
        for (cx, cy, r, color) in discs {
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            if d < r {
                c = color;
            }
        }
        let light = 1.0 - 0.25 * (y / h);
        let shade = |v: u8| (f32::from(v) * light) as u8;
        Rgba([shade(c[0]), shade(c[1]), shade(c[2]), 255])
    })
}

pub(crate) fn handle(picture: RgbaImage) -> crate::picture::Pic {
    crate::picture::Pic::new(picture.width(), picture.height(), picture.into_raw())
}

pub(crate) fn id(n: u32) -> Id {
    games::source::steam::id(n)
}

/// The library of the captures: five games played, one downloading, one queued, the rest to
/// install.
pub(crate) fn library() -> App {
    let now = appearance_config::epoch_now() as u64;
    let games: Vec<Listed> = NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let n = i as u32 + 1;
            let played = (n <= 5).then(|| now - 86_400 * u64::from(n - 1) - 3_600);
            Listed {
                id: id(n),
                name: (*name).into(),
                installed: n <= 6,
                size: Some(8_000_000_000 + u64::from(n) * 2_350_000_000),
                last_played: played.map(LastPlayed::Seconds),
                playtime: played.map(|_| Played::Minutes(4_300 / u64::from(n))),
                install: Install::Native,
            }
        })
        .collect();
    let downloading = (
        id(7),
        Progress {
            status: Status::Downloading,
            done: 6_100_000_000,
            total: 24_450_000_000,
        },
    );
    let fake = Fake {
        games: games.clone(),
        downloads: vec![downloading.clone()],
        ..Fake::default()
    };
    let mut app = App::with_sources(Arc::new(vec![Box::new(fake)]), false);
    app.clock = Some("21:46".into());
    app.dedicated = true;
    app.cards = (Some("AMD"), Some("NVIDIA"));
    app.favorites = vec![id(2), id(4)];
    let mut full = Full {
        games: games.clone(),
        signed_in: true,
        libraries: vec![games::source::Library {
            path: PathBuf::from("/games"),
            label: None,
            space: Some(games::source::Space {
                free: 412_000_000_000,
                total: 1_000_000_000_000,
            }),
        }],
        ..Full::default()
    };
    use games::source::{Details, Runtime, Source};
    for game in games.iter().filter(|g| g.installed) {
        let native = game.id == id(3);
        full.details.insert(
            game.id.clone(),
            Details {
                runtime: if native {
                    Runtime::Native
                } else {
                    Runtime::Compat
                },
                documents_linked: (!native).then_some(true),
            },
        );
    }
    full.capabilities
        .insert("steam".into(), Fake::default().capabilities());
    for (i, game) in games.iter().enumerate() {
        app.pictures
            .insert((game.id.clone(), Picture::Cover), handle(art(i, 300, 450)));
        app.pictures
            .insert((game.id.clone(), Picture::Hero), handle(art(i, 960, 310)));
        app.pictures
            .insert((game.id.clone(), Picture::Header), handle(art(i, 460, 215)));
    }
    let _ = app.update(Message::Loaded(Box::new(full)));
    let _ = app.update(Message::Refreshed(Box::new(Quick {
        downloads: vec![downloading],
        running: None,
        signed_in: true,
        health: Vec::new(),
        online: Some(true),
        starting: None,
        stamp: None,
    })));
    app.queue.push_back(id(8));
    app.rates.insert(
        id(7),
        crate::app::Rate {
            seen: (std::time::Instant::now(), 6_100_000_000),
            speed: 31_000_000.0,
        },
    );
    backdrops(&mut app);
    app
}

/// The blurred backgrounds, made as the interface makes them: from a picture file.
fn backdrops(app: &mut App) {
    // One folder per call: the captures' tests run side by side.
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("games-captures-{}-{call}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    for i in 0..NAMES.len() {
        let path = dir.join(format!("{i}.png"));
        art(i, 960, 310).save(&path).expect("picture");
        if let Some(blurred) = crate::picture::backdrop(&path) {
            app.pictures
                .insert((id(i as u32 + 1), Picture::Backdrop), blurred);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Everything still: the movements over.
pub(crate) fn settle(app: &mut App) {
    app.motion.now += Duration::from_secs(5);
}

/// An Xbox controller plugged in.
pub(crate) fn plug(app: &mut App) {
    let _ = app.update(Message::Pad(PadEvent::Connected(Controller {
        device: "event7".into(),
        name: "Xbox Wireless Controller".into(),
        kind: Kind::Xbox,
        battery: None,
        rumble: true,
    })));
}

pub(crate) fn press(app: &mut App, press: Press) {
    let _ = app.update(Message::Press(press));
}

/// Renders the window at `size` and writes `target/tmp/games-<name>-tiny-skia.png`.
fn capture(app: &App, name: &str, size: (f32, f32)) -> PathBuf {
    let _rest = crate::app::AtRest::hold();
    write(app.view(), &format!("games-{name}"), size)
}

fn write(view: iced::Element<'_, Message>, name: &str, size: (f32, f32)) -> PathBuf {
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let mut ui = Simulator::with_size(settings, size, view);
    let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    std::fs::create_dir_all(&dir).expect("captures folder");
    let written = dir.join(format!("{name}-tiny-skia.png"));
    let _ = std::fs::remove_file(&written);
    assert!(
        snapshot
            .matches_image(dir.join(format!("{name}.png")))
            .expect("writing")
    );
    written
}

const BOARD: (f32, f32) = (1440.0, 900.0);

/// What the Quick Access menu reads, made up.
fn quick_status() -> crate::quick::Status {
    use system_services::network::{Network, Security, Wifi};
    use system_services::power::{Power, Profile};
    let network = |ssid: &str, strength, active, saved| Network {
        ssid: ssid.into(),
        strength,
        security: Security::Psk,
        active,
        saved,
        path: format!("/ap/{ssid}"),
    };
    crate::quick::Status {
        sound: Some(system_services::audio::Sound {
            volume: 65,
            muted: false,
        }),
        // The speakers and a television (lot J-61): « Sortie audio » under the volume.
        outputs: vec![
            system_services::audio::Endpoint {
                name: "speakers".into(),
                description: "Haut-parleurs intégrés".into(),
            },
            system_services::audio::Endpoint {
                name: "hdmi".into(),
                description: "Téléviseur (HDMI)".into(),
            },
        ],
        output: Some("hdmi".into()),
        brightness: Some(80),
        wifi: Some(Wifi {
            enabled: true,
            hardware_off: false,
            device: Some("/wlan0".into()),
            networks: vec![
                network("Maison", 82, true, true),
                network("Bibliothèque", 51, false, false),
                network("Café du coin", 33, false, false),
            ],
        }),
        bluetooth: Some(true),
        battery: Some(system_services::battery::Battery {
            percent: 72,
            state: system_services::battery::State::Discharging,
            health: None,
            cycles: None,
        }),
        power: Some(Power::new(
            Some(Profile::Performance),
            vec![Profile::Saver, Profile::Balanced, Profile::Performance],
        )),
        limiter: true,
        fps: 60,
        discord: crate::quick::Discord::Absent,
        launchers: Vec::new(),
        windows: Vec::new(),
        tray: Vec::new(),
    }
}

/// The Quick Access menu's surface over a game in full screen (a picture drawn here).
fn capture_over_game(app: &App, name: &str, size: (f32, f32)) {
    let _rest = crate::app::AtRest::hold();
    use iced::widget::{image, stack};
    let game = art(4, 1440, 900);
    let view: iced::Element<'_, Message> = stack![
        image(iced::widget::image::Handle::from_rgba(
            game.width(),
            game.height(),
            game.into_raw()
        ))
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .content_fit(iced::ContentFit::Fill),
        app.quick_view(),
    ]
    .into();
    write(view, &format!("games-{name}"), size);
}

/// `app`'s view under a stand-in for Discord's window, where the compositor puts it (lot
/// Q-220): the simulator has no other program's window.
fn capture_under_discord(app: &App, name: &str) {
    let _rest = crate::app::AtRest::hold();
    use iced::widget::{Space, container, stack};
    let size = app.logical();
    let (w, h) = sherlock_ui::games::DISCORD_PANEL;
    let stand_in =
        container(Space::new().width(size.width * w).height(size.height * h)).style(|_| {
            container::Style {
                background: Some(iced::Color::from_rgb8(0x2A, 0x2D, 0x34).into()),
                ..container::Style::default()
            }
        });
    let view: iced::Element<'_, Message> =
        stack![app.view(), container(stand_in).center(iced::Length::Fill)].into();
    write(view, &format!("games-{name}"), (size.width, size.height));
}

/// Discord's window over the home screen, the band under it, in both themes at 1080p and on a
/// small laptop; the Quick Access tile that hides it (lot Q-220).
#[test]
fn captures_of_discord_over_the_screen() {
    use crate::quick::{Discord, Item, Panel};
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("laptop", (1366.0, 768.0))] {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.discord_panel = Panel::Shown;
            settle(&mut app);
            capture_under_discord(&app, &format!("discord-over-{theme_name}-{size_name}"));
        }
    }
    color::set_active(Theme::Dark);
    let mut app = library();
    app.discord_panel = Panel::Shown;
    let _ = app.update(Message::Press(Press::Home));
    let status = crate::quick::Status {
        discord: Discord::Flatpak,
        ..quick_status()
    };
    let _ = app.update(Message::QuickRead(Box::new(status)));
    let at = |app: &App| app.menu.as_ref().and_then(|m| m.focused());
    while at(&app) != Some(Item::Screenshot) {
        let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    }
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert_eq!(at(&app), Some(Item::Discord));
    settle(&mut app);
    capture_over_game(&app, "quick-access-discord-shown", BOARD);
    sherlock_ui::i18n::set_thread_language(None);
}

/// Every main screen, dark then light, and the home screen on a small laptop.
#[test]
fn captures_of_the_screens() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        let mut app = library();
        plug(&mut app);
        press(&mut app, Press::Move(Direction::Left));
        settle(&mut app);
        capture(&app, &format!("home-{theme_name}"), BOARD);

        // « Bibliothèque », its grid's second line.
        press(&mut app, Press::Next);
        press(&mut app, Press::Move(Direction::Down));
        press(&mut app, Press::Move(Direction::Right));
        press(&mut app, Press::Move(Direction::Right));
        settle(&mut app);
        assert_eq!(app.focused(), Some(Target::Open(id(10))));
        capture(&app, &format!("grid-{theme_name}"), BOARD);

        let _ = app.update(Message::Activate(Target::Open(id(2))));
        settle(&mut app);
        capture(&app, &format!("page-{theme_name}"), BOARD);
    }
    color::set_active(Theme::Dark);
    // The home's second shelf: the hero leaves room.
    let mut app = library();
    press(&mut app, Press::Move(Direction::Down));
    press(&mut app, Press::Move(Direction::Down));
    press(&mut app, Press::Move(Direction::Right));
    settle(&mut app);
    assert!(!app.hero_shown());
    capture(&app, "home-shelves-dark", BOARD);

    let _ = app.update(Message::Activate(Target::Tab(Tab::Downloads)));
    press(&mut app, Press::Move(Direction::Down));
    settle(&mut app);
    capture(&app, "downloads-dark", BOARD);

    let _ = app.update(Message::Activate(Target::Open(id(9))));
    settle(&mut app);
    capture(&app, "page-to-install-dark", BOARD);

    let _ = app.update(Message::Activate(Target::Open(id(3))));
    let _ = app.update(Message::Activate(Target::Options(id(3))));
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    settle(&mut app);
    assert_eq!(app.screen, Screen::Game(id(3)));
    capture(&app, "uninstall-dark", BOARD);

    // « Manettes », a PlayStation controller used last: its marks in the hints.
    let mut app = library();
    for (device, name, kind, battery) in [
        (
            "event7",
            "DualSense Wireless Controller",
            Kind::PlayStation,
            Some(80),
        ),
        ("event9", "Xbox Wireless Controller", Kind::Xbox, None),
        (
            "event11",
            "Nintendo Switch Pro Controller",
            Kind::Nintendo,
            Some(35),
        ),
    ] {
        let pad = Controller {
            device: device.into(),
            name: name.into(),
            kind,
            battery,
            rumble: true,
        };
        let _ = app.update(Message::Pad(PadEvent::Connected(pad)));
    }
    let _ = app.open_controllers();
    let _ = app.update(Message::Pad(PadEvent::Press(
        Press::Move(Direction::Down),
        Kind::PlayStation,
    )));
    settle(&mut app);
    capture(&app, "controllers-playstation", BOARD);
    let _ = app.update(Message::Pad(PadEvent::Press(
        Press::Move(Direction::Down),
        Kind::Nintendo,
    )));
    settle(&mut app);
    capture(&app, "controllers-nintendo", BOARD);

    // Uninstalling, held halfway.
    let mut app = library();
    let _ = app.update(Message::Activate(Target::Open(id(3))));
    let _ = app.update(Message::Activate(Target::Options(id(3))));
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    press(&mut app, Press::Move(Direction::Up));
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.expect("held");
    app.motion.now = since + sherlock_ui::games::HOLD / 2;
    capture(&app, "uninstall-held", BOARD);

    // The Quick Access menu over a game, then the keyboard of a Wi-Fi password.
    let mut app = library();
    let _ = app.update(Message::Pad(PadEvent::Connected(Controller {
        device: "event7".into(),
        name: "Xbox Wireless Controller".into(),
        kind: Kind::Xbox,
        battery: None,
        rumble: true,
    })));
    app.quick.running = Some(id(1));
    let _ = app.update(Message::Press(Press::Home));
    let _ = app.update(Message::QuickRead(Box::new(quick_status())));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    settle(&mut app);
    capture_over_game(&app, "quick-access", BOARD);
    // X on the volume: the outputs (lot J-61), then back.
    if let Some(menu) = &mut app.menu {
        menu.focus_on(&crate::quick::Item::Volume);
    }
    settle(&mut app);
    capture_over_game(&app, "quick-access-volume", BOARD);
    let _ = app.update(Message::Press(Press::Options));
    settle(&mut app);
    capture_over_game(&app, "quick-access-outputs", BOARD);
    let _ = app.update(Message::Press(Press::Back));
    // The Wi-Fi's networks on their page, then a password.
    if let Some(menu) = &mut app.menu {
        menu.focus_on(&crate::quick::Item::Wifi);
    }
    let _ = app.update(Message::Press(Press::Select));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    capture_over_game(&app, "quick-access-networks", BOARD);
    let _ = app.update(Message::Press(Press::Select));
    let _ = app.update(Message::Typed("motdepasse".into()));
    capture_over_game(&app, "quick-access-password", BOARD);

    // The launchers other than Steam as they are, the home's last shelf.
    let mut app = library();
    let fake = crate::app::tests::Fake {
        games: app.full.games.clone(),
        ..crate::app::tests::Fake::default()
    };
    app.sources = Arc::new(vec![Box::new(fake), Box::new(crate::app::tests::Other)]);
    for _ in 0..3 {
        press(&mut app, Press::Move(Direction::Down));
    }
    assert_eq!(app.focused(), Some(Target::Launcher("lutris")));
    settle(&mut app);
    capture(&app, "launchers-dark", BOARD);

    let mut small = crate::app::tests::app();
    small.screen_size = iced::Size::new(1280.0, 720.0);
    let mut app = library();
    plug(&mut app);
    app.screen_size = small.screen_size;
    settle(&mut app);
    capture(&app, "home-1280x720", (1280.0, 720.0));
    small.loaded = false;
    capture(&small, "loading-1280x720", (1280.0, 720.0));
    sherlock_ui::i18n::set_thread_language(None);
}

/// The library of issue #854: twelve games owned, none installed, each with its cover and its
/// hero picture, in the game mode's session at 1920 by 1080 and on a small laptop. The window
/// comes at the screen's size and is never resized: it is laid out at what it read when it
/// opened, and drawn at the size the screen gives it.
#[test]
fn captures_of_a_library_to_install() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            let mut app = library();
            for game in &mut app.full.games {
                game.installed = false;
            }
            app.full.details.clear();
            app.quick.downloads.clear();
            app.queue.clear();
            app.full.games.truncate(12);
            let main = iced::window::Id::unique();
            app.window = Some(main);
            let opened = iced::Event::Window(iced::window::Event::Opened {
                position: None,
                size: iced::Size::new(screen.0, screen.1),
            });
            if let Some(message) = crate::app::on_event(opened, iced::event::Status::Ignored, main)
            {
                let _ = app.update(message);
            }
            // The focus on the first shelf's first tile, as on the screen of the issue.
            app.focus = Focus::at(1, 1);
            press(&mut app, Press::Move(Direction::Left));
            settle(&mut app);
            assert!(matches!(app.focused(), Some(Target::Open(_))));
            assert!(app.hero_shown(), "the shelf whole under the hero");
            let scale = app.scale_factor();
            let drawn = (screen.0 / scale, screen.1 / scale);
            capture(&app, &format!("to-install-{theme_name}-{size_name}"), drawn);
            assert!(app.hero().is_none(), "none installed: no game in the hero");
            let laid = app.logical();
            assert_eq!(
                (laid.width.round(), laid.height.round()),
                (drawn.0.round(), drawn.1.round()),
                "laid out at the size it is drawn"
            );
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}

/// « Installer » asked with several libraries (#862): Steam's own dialog chooses where, the page
/// says so. Steam's window itself is drawn by Steam over our frame, not here.
#[test]
fn captures_of_an_install_asked() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            let mut app = library();
            let main = iced::window::Id::unique();
            app.window = Some(main);
            let opened = iced::Event::Window(iced::window::Event::Opened {
                position: None,
                size: iced::Size::new(screen.0, screen.1),
            });
            if let Some(message) = crate::app::on_event(opened, iced::event::Status::Ignored, main)
            {
                let _ = app.update(message);
            }
            let _ = app.update(Message::Activate(Target::Open(id(9))));
            assert_eq!(app.targets()[0][0], Target::Install(id(9)));
            let _ = app.update(Message::Done(Ok(sherlock_ui::games::text::INSTALL_ASKED)));
            settle(&mut app);
            assert_eq!(app.sheet, None, "no sheet of ours before Steam's dialog");
            let scale = app.scale_factor();
            let drawn = (screen.0 / scale, screen.1 / scale);
            capture(
                &app,
                &format!("install-asked-{theme_name}-{size_name}"),
                drawn,
            );
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}

/// Lot J-41: a game's page after the boards `JeuFiche` and `JeuFicheTelechargement`, installed
/// (its last start fine), after a start that failed, and downloading, in both themes, at 1920 by
/// 1080 and on a small laptop, no text cut.
#[test]
fn captures_of_a_game_page() {
    use crate::app::page::Facts;
    use games::source::Launched;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let home = PathBuf::from("/home/joueur");
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            for (shot, game, ran) in [
                ("installed", 2, 5_400),
                ("failed", 2, 8),
                ("download", 7, 0),
            ] {
                let mut app = library();
                app.screen_size = iced::Size::new(screen.0, screen.1);
                app.places = Some(games::source::Places::at(&home, &home, &home));
                app.full.libraries[0].path = home.join(".local/share/Steam");
                plug(&mut app);
                let _ = app.update(Message::Activate(Target::Open(id(game))));
                // Yesterday at this time, on the machine's clock.
                let now = appearance_config::epoch_now();
                let offset = appearance_config::local(now).map_or(0, |tm| tm.tm_gmtoff);
                let facts = Facts {
                    library: Some(home.join(".local/share/Steam")),
                    launched: (ran > 0).then(|| Launched {
                        at: (now + offset - 86_400) as u64,
                        ended: Some((ran, 0)),
                    }),
                };
                let _ = app.update(Message::Facts(id(game), Box::new(facts)));
                settle(&mut app);
                let scale = app.scale_factor();
                let drawn = (screen.0 / scale, screen.1 / scale);
                let expected = match shot {
                    "installed" => "Hier, sans erreur",
                    "failed" => "Demander à Sherlock",
                    _ => "Jamais lancé",
                };
                assert!(shows(&app, "Sur cet ordinateur", drawn), "{shot}");
                assert!(shows(&app, expected, drawn), "{shot}: {expected}");
                let name = format!("page-{shot}-{theme_name}-{size_name}");
                capture(&app, &name, drawn);
                cut.extend(
                    cut_of(&app, drawn)
                        .into_iter()
                        .map(|t| format!("{name}: {t}")),
                );
            }
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Issue #913: a download Steam paused offers « Reprendre » on the game's page, and says when
/// Steam's page is shown to the player; dark at 1920 by 1080, light on a small laptop.
#[test]
fn captures_of_a_paused_download() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (which, theme_name, size_name, screen) in [
        (Theme::Dark, "dark", "1080p", (1920.0, 1080.0)),
        (Theme::Light, "light", "720p", (1280.0, 720.0)),
    ] {
        color::set_active(which);
        let mut app = library();
        let main = iced::window::Id::unique();
        app.window = Some(main);
        let opened = iced::Event::Window(iced::window::Event::Opened {
            position: None,
            size: iced::Size::new(screen.0, screen.1),
        });
        if let Some(message) = crate::app::on_event(opened, iced::event::Status::Ignored, main) {
            let _ = app.update(message);
        }
        app.install_mark = Some(std::env::temp_dir().join("captures-paused-mark"));
        let paused = Progress {
            status: Status::Paused,
            done: 59_000_000_000,
            total: 63_000_000_000,
        };
        app.quick.downloads.push((id(9), paused));
        let _ = app.update(Message::Activate(Target::Open(id(9))));
        assert_eq!(app.targets()[0][0], Target::ResumeIn(id(9)));
        app.notice = Some(sherlock_ui::games::text::RESUME_SHOWN.get().to_owned());
        settle(&mut app);
        let scale = app.scale_factor();
        let drawn = (screen.0 / scale, screen.1 / scale);
        capture(
            &app,
            &format!("paused-download-{theme_name}-{size_name}"),
            drawn,
        );
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}

/// Issue #897: our install sheet, with one library that has room (Steam's dialog answered
/// unseen) and with two (Steam's dialog chooses), in both themes, at 1920 by 1080 and on a
/// small laptop, no text cut.
#[test]
fn captures_of_the_install_sheet() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            for (shot, second) in [("one", false), ("two", true)] {
                let mut app = library();
                app.screen_size = iced::Size::new(screen.0, screen.1);
                app.notice = None;
                if second {
                    app.full.libraries.push(games::source::Library {
                        path: PathBuf::from("/run/media/jeux"),
                        label: Some("Disque de jeux".into()),
                        space: Some(games::source::Space {
                            free: 6_000_000_000,
                            total: 500_000_000_000,
                        }),
                    });
                }
                let _ = app.update(Message::Activate(Target::Open(id(9))));
                let _ = app.update(Message::Activate(Target::Install(id(9))));
                assert_eq!(app.sheet, Some(Sheet::Install));
                settle(&mut app);
                let scale = app.scale_factor();
                let drawn = (screen.0 / scale, screen.1 / scale);
                let confirm = if second {
                    "Continuer dans Steam"
                } else {
                    "Installer"
                };
                assert!(shows(&app, confirm, drawn), "{confirm}");
                let name = format!("install-sheet-{shot}-{theme_name}-{size_name}");
                capture(&app, &name, drawn);
                cut.extend(
                    cut_of(&app, drawn)
                        .into_iter()
                        .map(|t| format!("{name}: {t}")),
                );
            }
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot UX-11: the install sheet and a toast a third of the way in, for the eye: the veil and
/// the sheet half there, the sheet smaller than in place, the toast below its place. The
/// pictures have no reference: `a_sheet_that_opens_and_a_toast_that_speaks_arrive` checks.
#[test]
fn captures_of_a_sheet_and_a_toast_on_their_way_in() {
    use sherlock_ui::motion::{Appear, set_thread_still};
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    set_thread_still(Some(false));
    color::set_active(Theme::Dark);
    let screen = (1920.0, 1080.0);
    let mut app = library();
    app.screen_size = iced::Size::new(screen.0, screen.1);
    app.notice = None;
    let _ = app.update(Message::Activate(Target::Open(id(9))));
    settle(&mut app);
    let _ = app.update(Message::Activate(Target::Install(id(9))));
    assert_eq!(app.sheet, Some(Sheet::Install));
    app.motion.now += Appear::SHEET.enter / 3;
    let pose = app.motion.sheet_pose();
    assert!(pose.opacity > 0.0 && pose.opacity < 1.0 && pose.scale < 1.0);
    let scale = app.scale_factor();
    let drawn = (screen.0 / scale, screen.1 / scale);
    capture(&app, "sheet-arriving", drawn);

    settle(&mut app);
    let _ = app.update(Message::Activate(Target::Back));
    assert_eq!(app.sheet, None);
    let _ = app.update(Message::Captured(true));
    app.motion.now += Appear::TOAST.enter / 3;
    let pose = app.motion.toast_pose();
    assert!(pose.opacity > 0.0 && pose.opacity < 1.0 && pose.offset > 0.0);
    capture(&app, "toast-arriving", drawn);
    settle(&mut app);
    capture(&app, "toast-arrived", drawn);
    set_thread_still(None);
    sherlock_ui::i18n::set_thread_language(None);
}

/// Issue #863: Steam crashed twice in a row, Steam hung, and a download stuck because of it, in
/// both themes, at 1920 by 1080 and on a small laptop, no text cut.
#[test]
fn captures_of_steam_down() {
    use games::source::Health;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            for (shot, health) in [("crashed", Health::Crashing), ("stalled", Health::Stalled)] {
                let mut app = library();
                app.screen_size = iced::Size::new(screen.0, screen.1);
                app.notice = None;
                let downloads = app.quick.downloads.clone();
                let _ = app.update(Message::Refreshed(Box::new(Quick {
                    downloads,
                    signed_in: true,
                    health: vec![("steam", health)],
                    ..Quick::default()
                })));
                assert_eq!(app.screen, Screen::LauncherDown);
                settle(&mut app);
                let scale = app.scale_factor();
                let drawn = (screen.0 / scale, screen.1 / scale);
                let name = format!("steam-{shot}-{theme_name}-{size_name}");
                capture(&app, &name, drawn);
                cut.extend(
                    cut_of(&app, drawn)
                        .into_iter()
                        .map(|t| format!("{name}: {t}")),
                );
                if health == Health::Stalled {
                    // « Plus tard », then the downloads: the one under way says why it is stuck.
                    let _ = app.update(Message::Activate(Target::Later));
                    let _ = app.update(Message::Activate(Target::Tab(Tab::Downloads)));
                    app.rates.clear();
                    if let Some(moved) = app.moved.get_mut(&id(7)) {
                        moved.1 -= crate::app::DOWNLOAD_STALL;
                    }
                    settle(&mut app);
                    let name = format!("download-stuck-{theme_name}-{size_name}");
                    capture(&app, &name, drawn);
                    cut.extend(
                        cut_of(&app, drawn)
                            .into_iter()
                            .map(|t| format!("{name}: {t}")),
                    );
                }
            }
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot J-44: the launch screen over the game's picture: the checks before the launch, Steam
/// preparing the shaders, Steam asking something, and the two failures; in both themes, at 1080
/// and on a small laptop, no text cut.
#[test]
fn captures_of_the_launch() {
    use crate::app::Warning;
    use crate::app::launch::Phase;
    use games::source::Starting;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            for (shot, phase, step, expected) in [
                (
                    "checks",
                    Phase::Checks(vec![Warning::Space(1_400_000_000), Warning::Damaged]),
                    None,
                    "Jouer quand même",
                ),
                (
                    "shaders",
                    Phase::Starting,
                    Some(Starting::Shaders(Some(55))),
                    "Steam prépare les shaders du jeu · 55\u{202f}%",
                ),
                (
                    "question",
                    Phase::Starting,
                    Some(Starting::Question),
                    "Steam attend une réponse",
                ),
                (
                    "not-started",
                    Phase::NotStarted,
                    None,
                    "Nébuleuse n'a pas démarré",
                ),
                (
                    "failed",
                    Phase::Ended(8),
                    None,
                    "Le lancement de Nébuleuse a échoué",
                ),
            ] {
                let mut app = library();
                app.screen_size = iced::Size::new(screen.0, screen.1);
                plug(&mut app);
                let _ = app.update(Message::Activate(Target::Play(id(2))));
                if let Some(launch) = &mut app.launch {
                    launch.phase = phase;
                    launch.step = step;
                }
                settle(&mut app);
                let scale = app.scale_factor();
                let drawn = (screen.0 / scale, screen.1 / scale);
                assert!(shows(&app, expected, drawn), "{shot}: {expected}");
                let name = format!("launch-{shot}-{theme_name}-{size_name}");
                capture(&app, &name, drawn);
                cut.extend(
                    cut_of(&app, drawn)
                        .into_iter()
                        .map(|t| format!("{name}: {t}")),
                );
            }
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot J-51: Sherlock's sheet after the board `JeuSherlock`, as he reads, with his answer and
/// the fixes, a fix running, done, failed, the journal, and an anti-cheat that refuses Linux,
/// in both themes, at 1920 by 1080 and on a small laptop, no text cut.
#[test]
fn captures_of_sherlock_s_sheet() {
    use crate::app::page::Facts;
    use crate::app::sherlock::Phase;
    use games::compat::{AntiCheat, Cause, Confidence, Diagnosis, Fix, Kind as Why, Preset};
    use games::compat::{Undo, Verdict};
    use games::source::Launched;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let cause = |kind, line: &str| Cause {
        kind,
        evidence: vec![line.into()],
        confidence: Confidence::High,
    };
    let fixable = Diagnosis {
        causes: vec![
            cause(
                Why::VcRuntime,
                "err:module:import_dll Library MSVCP140.dll (needed by Game.exe) not found",
            ),
            cause(Why::Dxvk, "err:   DXVK: No adapters found"),
        ],
        steps: vec![
            Fix::Redistributable("vcrun2022"),
            Fix::LaunchOptions(Preset::Wined3d),
            Fix::SwitchTool("proton_experimental".into()),
            Fix::RepairPrefix,
        ],
        verdict: Verdict::Fixable,
    };
    let blocked = Diagnosis {
        causes: vec![Cause {
            kind: Why::AntiCheatBlocked(AntiCheat::Vanguard),
            evidence: Vec::new(),
            confidence: Confidence::High,
        }],
        steps: Vec::new(),
        verdict: Verdict::Blocked {
            why: AntiCheat::Vanguard,
        },
    };
    let journal: Vec<String> = (0..60)
        .map(|i| {
            format!(
                "{:04}.{:03}:0124:0128:err:module:import_dll Library MSVCP140.dll not found",
                12 + i / 10,
                i * 17 % 1000
            )
        })
        .collect();
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            for (shot, expected) in [
                ("reading", "Je regarde la version de Proton"),
                (
                    "fixes",
                    "Dernier lancement\u{a0}: hier à 21:40, arrêté après 8 secondes.",
                ),
                ("running", "En cours…"),
                ("done", "Annuler le correctif"),
                (
                    "failed",
                    "Le correctif a échoué. Une partie du dossier Windows du jeu a pu être modifiée.",
                ),
                ("journal", "Retour"),
                (
                    "blocked",
                    "Ce jeu utilise un anti-triche qui refuse Linux. Aucun correctif ne peut le lancer.",
                ),
            ] {
                let mut app = library();
                app.screen_size = iced::Size::new(screen.0, screen.1);
                plug(&mut app);
                let _ = app.update(Message::Activate(Target::Open(id(2))));
                // « Hier à 21:40 » whatever the time of the run, on the machine's clock: a day
                // at 21:40 between one and two days ago. Stopped after 8 s.
                let now = appearance_config::epoch_now();
                let offset = appearance_config::local(now).map_or(0, |tm| tm.tm_gmtoff);
                let local = now + offset;
                let evening = 21 * 3600 + 40 * 60;
                let back = if local % 86_400 >= evening { 1 } else { 2 };
                let facts = Facts {
                    library: None,
                    launched: Some(Launched {
                        at: ((local / 86_400 - back) * 86_400 + evening) as u64,
                        ended: Some((8, 0)),
                    }),
                };
                let _ = app.update(Message::Facts(id(2), Box::new(facts)));
                let _ = app.update(Message::Activate(Target::Sherlock(id(2))));
                if shot == "reading" {
                    if let Some(case) = &app.sherlock {
                        app.motion.now = case.since + sherlock_ui::games::STEP_EVERY * 2;
                    }
                } else {
                    let found = match shot {
                        "blocked" => blocked.clone(),
                        _ => fixable.clone(),
                    };
                    let lines = Some(journal.clone());
                    let _ = app.update(Message::Diagnosed(id(2), Box::new(found), lines));
                    settle(&mut app);
                    let since = app.motion.now;
                    if let Some(case) = &mut app.sherlock {
                        match shot {
                            "running" => {
                                case.phase = Phase::Running {
                                    fix: 1,
                                    undo: None,
                                    since,
                                }
                            }
                            "done" => {
                                case.phase = Phase::Done {
                                    fix: 1,
                                    undo: Some(Undo::Options(String::new())),
                                }
                            }
                            "failed" => case.phase = Phase::Failed { fix: 0, undo: None },
                            "journal" => case.reading = true,
                            _ => {}
                        }
                    }
                }
                let scale = app.scale_factor();
                let drawn = (screen.0 / scale, screen.1 / scale);
                assert!(shows(&app, expected, drawn), "{shot}: {expected}");
                let name = format!("sherlock-{shot}-{theme_name}-{size_name}");
                capture(&app, &name, drawn);
                // The journal's lines above its end are scrolled out of sight, not cut.
                if shot == "journal" {
                    continue;
                }
                cut.extend(
                    cut_of(&app, drawn)
                        .into_iter()
                        .map(|t| format!("{name}: {t}")),
                );
            }
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Every text of `ui` that « … » shortened (`sherlock_ui::ellipsis`) although it is one of
/// `known`, the wordings that must show whole: `cut_texts` cannot see these, the text drawn is
/// the shortened one and it fits its box (issue #977).
fn elided_texts(ui: &mut Simulator<'_, Message>, known: &[&str]) -> Vec<String> {
    use iced_test::selector::{Candidate, Selector};
    use std::sync::{Mutex, PoisonError};
    struct Elided<'k> {
        known: &'k [&'k str],
        found: Arc<Mutex<Vec<String>>>,
    }
    impl Selector for Elided<'_> {
        type Output = ();
        fn select(&mut self, candidate: Candidate<'_>) -> Option<()> {
            if let Candidate::Text { content, .. } = candidate
                && let Some(start) = content.strip_suffix(sherlock_ui::ellipsis::MARK)
                && !start.is_empty()
                && !self.known.contains(&content)
                && let Some(whole) = self.known.iter().find(|k| k.starts_with(start))
            {
                let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
                found.push(format!("{content:?} for {whole:?}"));
            }
            None
        }
        fn description(&self) -> String {
            String::from("every wording that « … » shortened")
        }
    }
    let found = Arc::new(Mutex::new(Vec::new()));
    let _ = ui.find(Elided {
        known,
        found: found.clone(),
    });
    std::mem::take(&mut *found.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The texts of `app`'s window cut at `size`.
fn cut_of(app: &App, size: (f32, f32)) -> Vec<String> {
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let mut ui = Simulator::with_size(settings, size, app.view());
    cut_texts(&mut ui, size)
}

/// Whether `text` is drawn in `app`'s window at `size`.
fn shows(app: &App, text: &str, size: (f32, f32)) -> bool {
    shows_in(app.view(), text, size)
}

/// Whether `text` is drawn in `view` at `size`.
fn shows_in(view: iced::Element<'_, Message>, text: &str, size: (f32, f32)) -> bool {
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    Simulator::with_size(settings, size, view)
        .find(text)
        .is_ok()
}

/// The window opened at `screen`, laid out as the interface lays it out there; the size it is
/// drawn at.
fn opened(app: &mut App, screen: (f32, f32)) -> (f32, f32) {
    let main = iced::window::Id::unique();
    app.window = Some(main);
    let opened = iced::Event::Window(iced::window::Event::Opened {
        position: None,
        size: iced::Size::new(screen.0, screen.1),
    });
    if let Some(message) = crate::app::on_event(opened, iced::event::Status::Ignored, main) {
        let _ = app.update(message);
    }
    let scale = app.scale_factor();
    (screen.0 / scale, screen.1 / scale)
}

/// Issue #870 and lot J-38: the home says only what is true. On the reference laptop (no game
/// installed, no controller, no notification daemon asked yet, no game running) the side panel
/// « Pendant que tu joues » said « Coupées » and « En pause », drew the two cards as a switch,
/// and the hero showed « Carte NVIDIA » and « Manette prête » on a game that could not start.
/// The side panel is gone, the hero has no chips and shows only a game that starts; with none
/// it says how to get one. Captures `home-<state>-<theme>-<size>`: the board's home, a game
/// running, nothing installed.
#[test]
fn the_home_says_only_what_is_true() {
    use sherlock_ui::games::text as t;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let size = (1920.0, 1080.0);
    let mut app = library();
    for game in &mut app.full.games {
        game.installed = false;
    }
    app.full.details.clear();
    app.quick.downloads.clear();
    app.queue.clear();
    // A controller used once, none plugged in now.
    app.input.now = crate::input::Input::Controller;
    settle(&mut app);
    assert!(app.hero().is_none());
    for gone in [
        "Pendant que tu joues",
        "Manette connectée",
        "Carte graphique NVIDIA",
        "Notifications",
        "Coupées",
        "En pause",
        "REPRENDRE",
    ] {
        assert!(!shows(&app, gone, size), "« {gone} » shown");
    }
    for said in [
        "Installe ton premier jeu",
        "Ta bibliothèque compte 14 jeux. Aucun n'est installé sur cet ordinateur.",
        "Ouvrir la bibliothèque",
    ] {
        assert!(shows(&app, said, size), "« {said} » not shown");
    }
    // « Accès rapide » says nothing of the notifications either, and has neither « Terminal »
    // nor Sherlock's word (lot J-46).
    app.quick.running = Some(id(1));
    let _ = app.update(Message::Press(Press::Home));
    assert!(app.menu.is_some());
    let _ = app.update(Message::QuickRead(Box::new(quick_status())));
    for gone in [
        "Notifications coupées pendant le jeu",
        "Terminal",
        "Si le jeu s'arrête, ouvre sa page dans Jeux et choisis « Demander à Sherlock ». Je lis son journal.",
    ] {
        assert!(!shows_in(app.quick_view(), gone, size), "« {gone} » shown");
    }
    assert!(shows_in(
        app.quick_view(),
        &t::QUICK_TOOLS.get().to_uppercase(),
        size
    ));
    let _ = app.update(Message::Press(Press::Home));
    app.quick.running = None;
    app.full.games.clear();
    assert!(shows(&app, "Aucun jeu dans ta bibliothèque Steam", size));
    assert!(shows(&app, "Ouvrir Steam", size));

    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            let mut app = library();
            let drawn = opened(&mut app, screen);
            plug(&mut app);
            settle(&mut app);
            assert_eq!(app.hero().map(|g| g.id.clone()), Some(id(1)));
            capture(&app, &format!("home-{theme_name}-{size_name}"), drawn);
            // The first shelf whole under the hero, focused: the names of its tiles shown whole
            // (« Favoris », which peeks under it at 1080p, left out).
            app.favorites.clear();
            press(&mut app, Press::Move(Direction::Down));
            settle(&mut app);
            assert!(app.hero_shown(), "{size_name}");
            let cut = cut_of(&app, drawn);
            let shelf: Vec<String> = app.shelves()[0]
                .1
                .iter()
                .take(app.tiles_shown())
                .map(|g| g.name.clone())
                .collect();
            assert!(
                !cut.iter()
                    .any(|c| shelf.iter().any(|n| c.contains(n.as_str()))),
                "{size_name}: {cut:?}"
            );

            let mut app = library();
            let drawn = opened(&mut app, screen);
            plug(&mut app);
            app.quick.running = Some(id(1));
            settle(&mut app);
            assert_eq!(app.targets()[0], [Target::Play(id(1)), Target::Quit]);
            capture(
                &app,
                &format!("home-playing-{theme_name}-{size_name}"),
                drawn,
            );

            let mut app = library();
            for game in &mut app.full.games {
                game.installed = false;
            }
            app.quick.downloads.clear();
            app.queue.clear();
            let drawn = opened(&mut app, screen);
            plug(&mut app);
            settle(&mut app);
            capture(
                &app,
                &format!("home-first-game-{theme_name}-{size_name}"),
                drawn,
            );
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}

/// The onboarding of the game mode (lots J-34 and J-50), every screen in both themes, at 1080p
/// (laid out as the interface lays it out there: 1600 by 900 at a scale of 1.2) and at 1280 by
/// 720.
#[test]
fn captures_of_the_onboarding() {
    use crate::onboarding::{Choice, Onboarding, Presence, Service, Step};
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let shot = |app: &mut App, screen_name: &str| {
                settle(app);
                capture(
                    app,
                    &format!("onboarding-{screen_name}-{theme_name}-{size_name}"),
                    laid,
                );
            };
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.onboarding = Some(Onboarding::first());
            app.focus = Focus::at(0, 0);
            app.notice = None;
            let _ = app.update(Message::Probed(vec![
                (Service::Steam, Presence::SignedOut),
                (Service::Discord, Presence::Absent),
            ]));
            assert_eq!(app.focused(), Some(Target::Connect(Service::Steam)));
            shot(&mut app, "accounts");
            // Discord installing from its card: for how long (lot Q-220).
            let discord = |app: &mut App, presence| {
                app.accounts.retain(|(s, _)| *s != Service::Discord);
                app.accounts.push((Service::Discord, presence));
            };
            discord(&mut app, Presence::Installing);
            app.discord_install = Some(std::time::Instant::now() - Duration::from_secs(75));
            shot(&mut app, "accounts-installing");
            app.discord_install = None;
            discord(&mut app, Presence::Absent);

            // Steam's own sign-in window, framed (no window in the simulator: the place left).
            app.connecting = Some((Service::Steam, std::time::Instant::now()));
            app.focus = Focus::at(0, 0);
            shot(&mut app, "connect-steam");
            // Steam updating itself, then late without a window (issue #876).
            let _ = app.update(Message::Opened(crate::onboarding::Opening {
                update: Some(games::steam::update::Update {
                    progress: Some((186_000, 504_927)),
                }),
                helper: false,
            }));
            shot(&mut app, "connect-steam-updating");
            let _ = app.update(Message::Opened(crate::onboarding::Opening::default()));
            app.connecting = Some((
                Service::Steam,
                std::time::Instant::now() - crate::onboarding::OPENING,
            ));
            app.focus = Focus::at(0, 0);
            shot(&mut app, "connect-steam-late");
            let _ = app.update(Message::Probed(vec![
                (Service::Steam, Presence::SignedIn),
                (Service::Discord, Presence::Open),
            ]));
            assert!(app.connecting.is_none(), "signed in: the frame ends");
            settle(&mut app);
            let now = app.motion.now;
            app.connected = Some((Service::Steam, now - Duration::from_millis(400)));
            capture(
                &app,
                &format!("onboarding-accounts-connected-{theme_name}-{size_name}"),
                laid,
            );
            app.connected = None;
            app.notice = None;

            app.connecting = Some((Service::Discord, std::time::Instant::now()));
            app.focus = Focus::at(0, 0);
            shot(&mut app, "connect-discord");
            // Its window over the screen: the slot says what to do, the band under it ends.
            app.discord_panel = crate::quick::Panel::Shown;
            settle(&mut app);
            capture_under_discord(
                &app,
                &format!("onboarding-connect-discord-shown-{theme_name}-{size_name}"),
            );
            app.discord_panel = crate::quick::Panel::Closed;
            let _ = app.update(Message::Activate(Target::ConnectDone));
            assert!(app.connecting.is_none());

            // « Ta manette »: a PlayStation controller, three buttons tried.
            let _ = app.update(Message::Pad(PadEvent::Connected(Controller {
                device: "event7".into(),
                name: "DualSense Wireless Controller".into(),
                kind: Kind::PlayStation,
                battery: Some(80),
                rumble: true,
            })));
            let _ = app.update(Message::Activate(Target::Onboard(Choice::Next)));
            assert_eq!(
                app.onboarding.as_ref().map(|o| o.step),
                Some(Step::Controller)
            );
            for press in [Press::Select, Press::Back, Press::Next] {
                let _ = app.update(Message::Pad(PadEvent::Press(press, Kind::PlayStation)));
            }
            assert_eq!(
                app.onboarding.as_ref().map(|o| o.step),
                Some(Step::Controller),
                "B tried does not leave the step"
            );
            shot(&mut app, "controller");

            // « Trois boutons à connaître », in the controller's marks, then as keys.
            let _ = app.update(Message::Activate(Target::Onboard(Choice::Next)));
            assert_eq!(app.onboarding.as_ref().map(|o| o.step), Some(Step::Buttons));
            shot(&mut app, "buttons");
            let _ = app.update(Message::Key(Press::Move(crate::focus::Direction::Down)));
            shot(&mut app, "buttons-keys");
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}

/// Lot J-36: the « Menu » panel over the home, in both themes, at 1080p (laid out as the
/// interface lays it out there: 1600 by 900 at a scale of 1.2) and at 1280 by 720: Steam signed
/// in by its persona name with two cards and a controller, its page « Compte Steam », the page
/// « Carte graphique », then Steam signed out with Discord installing. Its texts show whole (the
/// home's under the veil are not its). Captures `menu-<state>-<theme>-<size>`.
#[test]
fn captures_of_the_menu() {
    use crate::app::accounts::Action;
    use crate::onboarding::{Presence, Service};
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let settings = || Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    use sherlock_ui::games::text as t;
    let ours: Vec<&str> = [
        t::HINT_MENU,
        t::MENU_SIGNED_IN,
        t::MENU_SIGNED_OUT,
        t::MENU_GAME_MODE,
        t::MENU_COMPUTER,
        t::CONTROLLERS,
        t::MENU_CARD,
        t::MENU_CARD_AUTO,
        t::MENU_CARD_AUTO_LINE,
        t::MENU_CARD_DEDICATED,
        t::MENU_CARD_INTEGRATED,
        t::MENU_CARD_HELP,
        t::MENU_OPEN_STEAM,
        t::BACK_TO_DESKTOP,
        t::MENU_SLEEP,
        t::MENU_POWER_OFF,
        t::MENU_POWER_OFF_GAME,
        t::MENU_STEAM_ACCOUNT,
        t::MENU_SWITCH_ACCOUNT,
        t::MENU_SWITCH_ACCOUNT_LINE,
        t::MENU_SIGN_OUT,
        t::MENU_SIGN_OUT_LINE,
        t::ACCOUNT_STEAM_WHERE,
        t::OPEN,
        t::HINT_SELECT,
        t::HINT_CLOSE,
        t::LEAVE_TITLE,
        t::LEAVE_STAY,
    ]
    .iter()
    .map(|w| w.get())
    .chain([
        "Watson",
        "Discord",
        "1 connectée",
        "Installation de Discord",
    ])
    .collect();
    let mut cut = Vec::new();
    let mut check = |app: &mut App, state: &str, theme: &str, size: &str, laid, shown: &[&str]| {
        settle(app);
        let name = format!("menu-{state}{theme}-{size}");
        capture(app, &name, laid);
        let mut ui = Simulator::with_size(settings(), laid, app.view());
        for words in shown {
            assert!(ui.find(*words).is_ok(), "{name}: « {words} » shown");
        }
        // The panel's texts: the rest is the home's, under the veil.
        cut.extend(
            cut_texts(&mut ui, laid)
                .into_iter()
                .filter(|text| ours.iter().any(|o| text.starts_with(&format!("{o:?}"))))
                .map(|text| format!("{name}: {text}")),
        );
        // « Carte graphique » cut as « Carte graphi… » is drawn whole as far as the window goes.
        cut.extend(
            elided_texts(&mut ui, &ours)
                .into_iter()
                .map(|text| format!("{name}: {text}")),
        );
    };
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            app.cards = (Some("AMD"), Some("NVIDIA"));
            plug(&mut app);
            let _ = app.update(Message::Press(Press::Menu));
            let _ = app.update(Message::Probed(vec![
                (Service::Steam, Presence::SignedIn),
                (Service::Discord, Presence::Installed),
            ]));
            let _ = app.update(Message::Persona(Some("Watson".into())));
            // Discord's row says what its tile says (lot J-49).
            app.discord = crate::quick::DiscordState::Open;
            let shown = [
                "Watson",
                "Compte Steam · connecté",
                "1 connectée",
                "Automatique",
                t::OPEN.get(),
            ];
            check(&mut app, "", theme_name, size_name, laid, &shown);
            let _ = app.update(Message::Press(Press::Select));
            let shown = ["Changer de compte", "Se déconnecter"];
            check(&mut app, "account-", theme_name, size_name, laid, &shown);
            let _ = app.update(Message::Press(Press::Back));
            let _ = app.update(Message::Activate(Target::Account(Action::Card)));
            let shown = ["Puce graphique intégrée", t::MENU_CARD_HELP.get()];
            check(&mut app, "card-", theme_name, size_name, laid, &shown);
            let _ = app.update(Message::Press(Press::Back));
            let _ = app.update(Message::Probed(vec![
                (Service::Steam, Presence::SignedOut),
                (Service::Discord, Presence::Installing),
            ]));
            crate::quick::show_progress(Some(40));
            let shown = [
                "Compte Steam · non connecté",
                "Installation de Discord… 40\u{202F}%",
            ];
            check(&mut app, "signed-out-", theme_name, size_name, laid, &shown);
            // « Revenir au bureau ? » over the menu (lot J-48): the download stops, pressed.
            let _ = app.update(Message::Activate(Target::Account(Action::Desktop)));
            let shown = [
                t::LEAVE_TITLE.get(),
                "1 téléchargement s'arrête. Il reprend au prochain démarrage de Steam.",
                t::LEAVE_STAY.get(),
                t::BACK_TO_DESKTOP.get(),
            ];
            check(&mut app, "leave-", theme_name, size_name, laid, &shown);
            // B stays: the sheet closes, the menu is there again.
            let _ = app.update(Message::Press(Press::Back));
            assert!(app.leave.is_none());
            crate::quick::show_progress(None);
            // Lot J-53: a game running, « Éteindre » focused and held halfway, what it would
            // lose said under it (the downloads' sentence is tested in `app/tests.rs`).
            app.quick.running = Some(id(1));
            app.quick.downloads.clear();
            app.queue.clear();
            app.accounts.retain(|(s, _)| *s != Service::Discord);
            while app.focused() != Some(Target::Account(Action::PowerOff)) {
                let before = app.focus;
                let _ = app.update(Message::Press(Press::Move(Direction::Down)));
                assert_ne!(app.focus, before, "« Éteindre » is the last row");
            }
            let _ = app.update(Message::Press(Press::Select));
            // Half held once `check` has settled the clock by five seconds.
            app.hold = Some(app.motion.now + Duration::from_secs(5) - sherlock_ui::games::HOLD / 2);
            let shown = [
                "Mettre en veille",
                "Éteindre",
                "Le jeu en cours sera fermé.",
            ];
            check(&mut app, "power-", theme_name, size_name, laid, &shown);
            app.hold = None;
            app.quick.running = None;
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// The width `words` take in the panels' body size and `font`, drawn with the interface's fonts
/// loaded (`ellipsis::width` outside a window measures with another font).
fn drawn_width(words: &str, font: iced::Font) -> f32 {
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let view: iced::Element<'_, Message> = sherlock_ui::component::ellipsis(words)
        .font(font)
        .size(sherlock_ui::games::body_size())
        .into();
    let mut ui = Simulator::with_size(settings, (1200.0, 100.0), view);
    ui.find(words).expect("the words are drawn").bounds().width
}

/// Issue #977: the labels of the half-width cells of « Accès rapide » (Wi-Fi and Bluetooth, the
/// tools) fit with room to spare, in both languages: the captures draw the interface's own
/// fonts, so a label that fits to the pixel there is cut by the slightest difference in a
/// session. The room left is counted from the metrics the cell is built from.
#[test]
fn the_half_cells_of_quick_access_keep_room_for_their_labels() {
    use sherlock_ui::games as look;
    use sherlock_ui::games::text as t;
    use sherlock_ui::i18n::{Language, set_thread_language};
    // The panel, its padding on both sides, and the gap between the two cells.
    let cell = (look::QUICK_WIDTH - 2.0 * (look::PANEL_PADDING + 4.0) - look::TIGHT) / 2.0;
    let chrome = 2.0 * look::QUICK_CELL_PADDING + look::QUICK_ICON;
    let switch = sherlock_ui::metrics::TOGGLE_WIDTH + look::PANEL_ROW_GAP;
    let mut tight = Vec::new();
    for language in [Language::French, Language::English] {
        set_thread_language(Some(language));
        for (label, with_switch) in [
            (t::WIFI, true),
            (t::BLUETOOTH, true),
            (t::SCREENSHOT, false),
            (t::DISCORD_INSTALL, false),
        ] {
            let label = label.get();
            let width = drawn_width(label, typography::ui_medium());
            let spare = cell
                - chrome
                - look::PANEL_ROW_GAP
                - width
                - if with_switch { switch } else { 0.0 };
            if spare < 10.0 {
                tight.push(format!("{label}: {spare:.1} px to spare"));
            }
        }
    }
    set_thread_language(None);
    assert!(
        tight.is_empty(),
        "labels too tight in their cell:\n{}",
        tight.join("\n")
    );
}

/// Lot J-46: « Accès rapide » on the panel component, as its board draws it,
/// in both themes, at 1080p (laid out at 1600 by 900) and at 1280 by 720: over a game running
/// (its strip, « Performances » with its counter, « Outils », three containers paused), its page
/// « Limite d'images », then the same panel over the interface with no game. The texts that must
/// show do, whole. Captures `quick-access-<state><theme>-<size>`.
#[test]
fn captures_of_quick_access() {
    use iced::widget::stack;
    use sherlock_ui::games::text as t;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let settings = || Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let mut cut = Vec::new();
    let mut check = |app: &mut App, state: &str, theme: &str, size: &str, laid, shown: &[&str]| {
        settle(app);
        let name = format!("quick-access-{state}{theme}-{size}");
        let mut ui = if app.quick.running.is_some() {
            capture_over_game(app, &name, laid);
            Simulator::with_size(settings(), laid, app.quick_view())
        } else {
            let view =
                || -> iced::Element<'_, Message> { stack![app.view(), app.quick_view()].into() };
            let rest = crate::app::AtRest::hold();
            write(view(), &format!("games-{name}"), laid);
            drop(rest);
            Simulator::with_size(settings(), laid, view())
        };
        for words in shown {
            assert!(ui.find(*words).is_ok(), "{name}: « {words} » shown");
        }
        cut.extend(
            cut_texts(&mut ui, laid)
                .into_iter()
                .filter(|text| shown.iter().any(|o| text.starts_with(&format!("{o:?}"))))
                .map(|text| format!("{name}: {text}")),
        );
        // « Bluetooth » cut as « Bluetoo… »: every wording of the panel, scrolled out or not.
        let wordings = [
            t::WIFI,
            t::BLUETOOTH,
            t::VOLUME,
            t::BRIGHTNESS,
            t::POWER,
            t::FPS_LIMIT,
        ]
        .map(|w| w.get());
        cut.extend(
            elided_texts(&mut ui, &wordings)
                .into_iter()
                .map(|text| format!("{name}: {text}")),
        );
    };
    let dir = std::env::temp_dir().join(format!("games-captures-quick-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            app.counter.mangohud = Some(dir.join("mangohud.conf"));
            let _ = app.update(Message::Pad(PadEvent::Connected(Controller {
                device: "event7".into(),
                name: "Xbox Wireless Controller".into(),
                kind: Kind::Xbox,
                battery: Some(80),
                rumble: true,
            })));
            app.quick.running = Some(id(2));
            app.game_since = std::time::Instant::now().checked_sub(Duration::from_secs(42 * 60));
            app.kept = Some(crate::surroundings::Kept {
                profile: None,
                containers: vec!["3f2a".into(), "9c0d".into(), "b71e".into()],
            });
            press(&mut app, Press::Home);
            let _ = app.update(Message::QuickRead(Box::new(crate::quick::Status {
                battery: None,
                ..quick_status()
            })));
            // The game, the sliders, the containers and the way back show at every size; the
            // rest scrolls.
            let mut shown = vec![
                "3 conteneurs sont en pause pendant le jeu.",
                t::QUICK_TITLE.get(),
                "80\u{202F}%",
                "Nébuleuse",
                "En cours depuis 42 min",
                t::BACK_TO_GAME.get(),
                t::QUIT_GAME.get(),
                t::VOLUME.get(),
                "65\u{202F}%",
                t::BRIGHTNESS.get(),
                t::BACK_TO_DESKTOP.get(),
            ];
            if size_name == "1080p" {
                shown.extend([
                    t::WIFI.get(),
                    t::BLUETOOTH.get(),
                    "PERFORMANCES",
                    t::FPS_LIMIT.get(),
                    "60 par seconde",
                    t::POWER.get(),
                    t::POWER_PERFORMANCE.get(),
                    t::OPTIONS_COUNTER.get(),
                    "OUTILS",
                    t::SCREENSHOT.get(),
                    t::DISCORD_INSTALL.get(),
                ]);
            }
            check(&mut app, "", theme_name, size_name, laid, &shown);
            // « Revenir au bureau ? » over the game (lot J-48): held, the download stops too.
            if let Some(menu) = &mut app.menu {
                menu.focus_on(&crate::quick::Item::Desktop);
            }
            press(&mut app, Press::Select);
            let shown = [
                t::LEAVE_TITLE.get(),
                "Nébuleuse est en cours. Le jeu sera fermé. Ce qui n'est pas enregistré sera perdu.",
                "1 téléchargement s'arrête. Il reprend au prochain démarrage de Steam.",
                t::LEAVE_STAY.get(),
                t::HOLD_DESKTOP.get(),
                t::HINT_HOLD.get(),
            ];
            press(&mut app, Press::Move(crate::focus::Direction::Down));
            check(&mut app, "leave-", theme_name, size_name, laid, &shown);
            press(&mut app, Press::Back);
            assert!(app.leave.is_none() && app.menu.is_some(), "B stays");
            if let Some(menu) = &mut app.menu {
                menu.focus_on(&crate::quick::Item::Fps);
            }
            press(&mut app, Press::Select);
            let shown = [t::FPS_LIMIT.get(), t::FPS_NONE.get(), "120 par seconde"];
            check(&mut app, "fps-", theme_name, size_name, laid, &shown);
            press(&mut app, Press::Back);
            assert_eq!(
                app.menu.as_ref().and_then(|m| m.focused()),
                Some(crate::quick::Item::Fps),
                "back on its row"
            );
            press(&mut app, Press::Back);
            assert!(app.menu.is_none());

            // In the interface, no game: the same panel without its strip.
            app.quick.running = None;
            app.kept = None;
            press(&mut app, Press::Home);
            let _ = app.update(Message::QuickRead(Box::new(quick_status())));
            let shown = [
                t::QUICK_TITLE.get(),
                t::VOLUME.get(),
                t::SCREENSHOT.get(),
                t::BACK_TO_DESKTOP.get(),
            ];
            check(&mut app, "interface-", theme_name, size_name, laid, &shown);
            for gone in [
                t::BACK_TO_GAME.get(),
                t::OPTIONS_COUNTER.get(),
                "conteneurs",
            ] {
                assert!(!shows_in(app.quick_view(), gone, laid), "« {gone} » shown");
            }

            // Discord's tile (lot J-49): open, a green dot, X closes it; then greyed, nothing
            // to install it with; then installing, how far.
            let _ = app.update(Message::QuickRead(Box::new(crate::quick::Status {
                discord: crate::quick::Discord::Flatpak,
                ..quick_status()
            })));
            let discord_before = app.discord;
            app.discord = crate::quick::DiscordState::Open;
            if let Some(menu) = &mut app.menu {
                menu.focus_on(&crate::quick::Item::Discord);
            }
            let shown = [t::DISCORD.get(), t::OPEN.get(), t::DISCORD_CLOSE.get()];
            check(
                &mut app,
                "discord-open-",
                theme_name,
                size_name,
                laid,
                &shown,
            );
            app.discord = crate::quick::DiscordState::NoFlatpak;
            let shown = [t::DISCORD.get(), t::DISCORD_NO_FLATPAK.get()];
            check(
                &mut app,
                "discord-no-flatpak-",
                theme_name,
                size_name,
                laid,
                &shown,
            );
            app.discord = crate::quick::DiscordState::Absent;
            app.discord_install = Some(std::time::Instant::now());
            crate::quick::show_progress(Some(40));
            let shown = ["Installation de Discord… 40\u{202F}%"];
            check(
                &mut app,
                "discord-installing-",
                theme_name,
                size_name,
                laid,
                &shown,
            );
            crate::quick::show_progress(None);
            app.discord_install = None;
            app.discord = discord_before;
            // The panel opened again, its focus on its first row, as the interface's capture left it.
            press(&mut app, Press::Back);
            assert!(app.menu.is_none());
            press(&mut app, Press::Home);
            // Lot J-47, issue #878: two other windows open in the mode, the first focused. At
            // 720 of height, a desktop's panel (no brightness, no power profiles), so that the
            // list shows whole: the captures run no scroll task.
            let short = size_name == "720p";
            let _ = app.update(Message::QuickRead(Box::new(crate::quick::Status {
                brightness: if short { None } else { Some(80) },
                power: if short { None } else { quick_status().power },
                windows: vec![
                    crate::quick::OtherWindow {
                        id: 4,
                        title: "Aide de Nébuleuse".into(),
                    },
                    crate::quick::OtherWindow {
                        id: 9,
                        title: "Navigateur · Guide des succès".into(),
                    },
                ],
                ..quick_status()
            })));
            for _ in 0..20 {
                if app.menu.as_ref().and_then(|m| m.focused())
                    == Some(crate::quick::Item::Window(0))
                {
                    break;
                }
                press(&mut app, Press::Move(Direction::Down));
            }
            let shown = [
                t::HINT_CLOSE_WINDOW.get(),
                "FENÊTRES",
                "Aide de Nébuleuse",
                "Navigateur · Guide des succès",
            ];
            check(&mut app, "windows-", theme_name, size_name, laid, &shown);
            press(&mut app, Press::Back);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot J-42: the « Options » panel over a game's page, as the board `JeuOptions` draws it, in
/// both themes, at 1080p (laid out at 1600 by 900) and at 1280 by 720: every row, the counter
/// on; then its page « Version de Proton »; then the uninstall sheet, « Annuler » focused. Its
/// texts show whole. Captures `options-<state><theme>-<size>`.
#[test]
fn captures_of_the_options() {
    use sherlock_ui::games::text as t;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let settings = || Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let mut cut = Vec::new();
    let mut check = |app: &mut App, state: &str, theme: &str, size: &str, laid, shown: &[&str]| {
        settle(app);
        let name = format!("options-{state}{theme}-{size}");
        capture(app, &name, laid);
        let mut ui = Simulator::with_size(settings(), laid, app.view());
        for words in shown {
            assert!(ui.find(*words).is_ok(), "{name}: « {words} » shown");
        }
        cut.extend(
            cut_texts(&mut ui, laid)
                .into_iter()
                .filter(|text| shown.iter().any(|o| text.starts_with(&format!("{o:?}"))))
                .map(|text| format!("{name}: {text}")),
        );
    };
    let dir = std::env::temp_dir().join(format!("games-captures-options-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            app.counter.mangohud = Some(dir.join("mangohud.conf"));
            app.counter.games = vec![id(2)];
            app.full.tools = vec![games::source::Tool {
                name: "proton_9".into(),
                display: "Proton 9.0".into(),
            }];
            plug(&mut app);
            let _ = app.update(Message::Activate(Target::Tab(Tab::Library)));
            let _ = app.update(Message::Activate(Target::Open(id(2))));
            press(&mut app, Press::Options);
            let shown = [
                t::OPTIONS.get(),
                "Nébuleuse",
                t::FAVORITE_REMOVE.get(),
                t::PROTON_CHOICE.get(),
                t::OPTIONS_PROTON_STEAM.get(),
                t::OPTIONS_COUNTER.get(),
                t::OPTIONS_COUNTER_LINE.get(),
                t::ASK_SHERLOCK.get(),
                t::OPTIONS_SHERLOCK_LINE.get(),
                t::VERIFY.get(),
                t::UNINSTALL.get(),
                t::HINT_CLOSE.get(),
            ];
            check(&mut app, "", theme_name, size_name, laid, &shown);
            let _ = app.update(Message::Activate(Target::Setting(Action::Proton)));
            let shown = [
                t::OPTIONS_PROTON_STEAM.get(),
                "Proton 9.0",
                t::OPTIONS_PROTON_HELP.get(),
                t::PROTON_LINE.get(),
                t::HINT_BACK.get(),
            ];
            check(&mut app, "proton-", theme_name, size_name, laid, &shown);
            press(&mut app, Press::Back);
            // Lot J-43: two cards, the game on the integrated chip.
            let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
            app.cards = (Some("AMD"), Some("NVIDIA"));
            app.dedicated = true;
            app.gpu = crate::offload::Cards {
                dedicated: vec![pair("__NV_PRIME_RENDER_OFFLOAD", "1")],
                integrated: vec![pair("MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE", "1")],
                ..Default::default()
            };
            app.gpu
                .chosen
                .insert(id(2), crate::offload::Card::Integrated);
            let _ = app.update(Message::Activate(Target::Setting(Action::Card)));
            let shown = [
                t::MENU_CARD.get(),
                t::MENU_CARD_AUTO.get(),
                t::OPTIONS_CARD_AUTO_DEDICATED.get(),
                t::MENU_CARD_DEDICATED.get(),
                t::MENU_CARD_INTEGRATED.get(),
                t::OPTIONS_CARD_INTEGRATED_LINE.get(),
                t::OPTIONS_CARD_HELP.get(),
            ];
            check(&mut app, "card-", theme_name, size_name, laid, &shown);
            press(&mut app, Press::Back);
            let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
            let shown = ["Désinstaller Nébuleuse\u{a0}?", t::CANCEL.get()];
            check(&mut app, "uninstall-", theme_name, size_name, laid, &shown);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// « Ajouter un jeu » (lot G-10): the page of « Menu » with a program, its name and a cover
/// chosen; then the name's keyboard beside the panel. Its texts show whole. Captures
/// `add-<state><theme>-<size>`.
#[test]
fn captures_of_adding_a_game() {
    use crate::app::accounts::Action as Row;
    use crate::app::add::Pick;
    use sherlock_ui::games::text as t;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let settings = || Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let mut cut = Vec::new();
    let mut check = |app: &mut App, state: &str, theme: &str, size: &str, laid, shown: &[&str]| {
        settle(app);
        let name = format!("add-{state}{theme}-{size}");
        capture(app, &name, laid);
        let mut ui = Simulator::with_size(settings(), laid, app.view());
        for words in shown {
            assert!(ui.find(*words).is_ok(), "{name}: « {words} » shown");
        }
        cut.extend(
            cut_texts(&mut ui, laid)
                .into_iter()
                .filter(|text| shown.iter().any(|o| text.starts_with(&format!("{o:?}"))))
                .map(|text| format!("{name}: {text}")),
        );
    };
    let home = Path::new("/home/joueur");
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            app.places = Some(games::source::Places::at(home, home, home));
            plug(&mut app);
            let _ = app.update(Message::Activate(Target::Accounts));
            let _ = app.update(Message::Activate(Target::Account(Row::AddGame)));
            let program = home.join("Jeux/Comète Rouge/comete.exe");
            let picked = Ok(Some((program, Some("Comète Rouge".to_owned()))));
            let _ = app.update(Message::Picked(Pick::Program, picked));
            let cover = Ok(Some((home.join("Images/comete.png"), None)));
            let _ = app.update(Message::Picked(Pick::Cover, cover));
            let shown = [
                t::MENU_ADD.get(),
                t::ADD_PROGRAM.get(),
                "comete.exe",
                t::ADD_NAME.get(),
                "Comète Rouge",
                t::ADD_COVER.get(),
                "comete.png",
                t::ADD_CONFIRM.get(),
                t::ADD_HELP.get(),
            ];
            check(&mut app, "", theme_name, size_name, laid, &shown);
            let _ = app.update(Message::Activate(Target::Account(Row::AddName)));
            let shown = [t::KEY_SPACE.get(), t::HINT_DONE.get(), t::CANCEL.get()];
            check(&mut app, "name-", theme_name, size_name, laid, &shown);
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Every text of `ui` that the window cuts: past its edges, or clipped by what holds it.
fn cut_texts(ui: &mut Simulator<'_, Message>, size: (f32, f32)) -> Vec<String> {
    use iced_test::selector::{Candidate, Selector};
    use std::sync::{Mutex, PoisonError};
    struct Texts {
        window: iced::Rectangle,
        cut: Arc<Mutex<Vec<String>>>,
    }
    impl Selector for Texts {
        type Output = ();
        fn select(&mut self, candidate: Candidate<'_>) -> Option<()> {
            if let Candidate::Text {
                bounds,
                visible_bounds,
                content,
                ..
            } = candidate
            {
                // Half a pixel of rounding either way.
                let shown = visible_bounds.is_some_and(|v| {
                    v.width >= bounds.width - 0.5 && v.height >= bounds.height - 0.5
                });
                let inside = self.window.expand(0.5).contains(bounds.position())
                    && self.window.expand(0.5).contains(iced::Point::new(
                        bounds.x + bounds.width,
                        bounds.y + bounds.height,
                    ));
                if !content.trim().is_empty() && !(shown && inside) {
                    let mut cut = self.cut.lock().unwrap_or_else(PoisonError::into_inner);
                    cut.push(format!("{content:?} at {bounds:?}"));
                }
            }
            // Never found: the whole tree is gone through.
            None
        }
        fn description(&self) -> String {
            String::from("every text the window cuts")
        }
    }
    let cut = Arc::new(Mutex::new(Vec::new()));
    let _ = ui.find(Texts {
        window: iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(size.0, size.1)),
        cut: cut.clone(),
    });
    std::mem::take(&mut *cut.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Lot Q-210: on the desktop, at the size the window opens at and at its smallest, the sign-in
/// screen and every step of the onboarding show whole, in both themes: no text past the
/// window's edges, none clipped. Without a size of its own, the window opened at the runtime's
/// 300 by 300, the sign-in screen's line cut. Captures `desktop-<screen>-<theme>-<size>`.
#[test]
fn the_desktop_window_shows_the_onboarding_whole() {
    use crate::onboarding::{Choice, Onboarding, Presence, Service};
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    // What the runtime opens a window without a size at.
    let opened = crate::shell::window().size.map_or((300.0, 300.0), |s| {
        (s.width.get() as f32, s.height.get() as f32)
    });
    let sizes = [
        ("opened", opened),
        ("smallest", sherlock_ui::games::MIN_WINDOW),
        ("1080p", (1920.0, 1080.0)),
    ];
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, size) in sizes {
            let mut check = |app: &mut App, screen: &str| {
                settle(app);
                let name = format!("desktop-{screen}-{theme_name}-{size_name}");
                capture(app, &name, size);
                let settings = Settings {
                    fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
                    default_font: typography::ui(),
                    default_text_size: Pixels(typography::ui_size()),
                    ..Settings::default()
                };
                let mut ui = Simulator::with_size(settings, size, app.view());
                cut.extend(
                    cut_texts(&mut ui, size)
                        .into_iter()
                        .map(|text| format!("{name}: {text}")),
                );
            };
            // Not signed in to Steam: the sign-in screen, its button focused.
            let mut app = library();
            app.screen_size = iced::Size::new(size.0, size.1);
            app.screen = Screen::SignIn;
            app.focus = Focus::default();
            app.notice = None;
            check(&mut app, "sign-in");

            // « Comptes » from the header: the onboarding again, then Steam's own window.
            app.screen = Screen::Tab(Tab::Home);
            app.onboarding = Some(Onboarding::first());
            app.focus = Focus::at(0, 0);
            let _ = app.update(Message::Probed(vec![
                (Service::Steam, Presence::SignedOut),
                (Service::Discord, Presence::Absent),
            ]));
            check(&mut app, "accounts");
            app.connecting = Some((Service::Steam, std::time::Instant::now()));
            check(&mut app, "connect-steam");
            app.connecting = None;
            for screen in ["controller", "buttons"] {
                let _ = app.update(Message::Activate(Target::Onboard(Choice::Next)));
                check(&mut app, screen);
            }
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot J-35: the hint bar of a cover in the grid, in the marks of an Xbox controller used last,
/// then in key caps once a key is pressed; the marks of a controller that went never stay.
/// Captures `hints-<input>-<theme>-<size>`.
#[test]
fn captures_of_the_hint_bar() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            plug(&mut app);
            press(&mut app, Press::Next);
            press(&mut app, Press::Move(Direction::Right));
            assert_eq!(app.focused(), Some(Target::Open(id(2))));
            settle(&mut app);
            let name = format!("hints-controller-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            // LB and RB at the ends of the header's sections (lot J-37), not in the hints.
            assert!(shows(&app, "LB", laid) && shows(&app, "RB", laid));
            assert!(shows(&app, "Ouvrir", laid));
            assert!(!shows(&app, "Ctrl F", laid), "no key cap with a controller");
            cut.extend(hints_cut(&app, &name, laid));

            let _ = app.update(Message::Key(Press::Move(Direction::Left)));
            let _ = app.update(Message::Key(Press::Move(Direction::Right)));
            // Halfway through the cross-fade, both marks are drawn.
            app.motion.now = std::time::Instant::now() + crate::input::FADE / 2;
            assert!(shows(&app, "Entrée", laid) && shows(&app, "LB", laid));
            settle(&mut app);
            let name = format!("hints-keyboard-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            for cap in ["Entrée", "F2", "Ctrl F", "Maj Tab", "Tab", "F10"] {
                assert!(shows(&app, cap, laid), "{name}: {cap}");
            }
            assert!(!shows(&app, "LB", laid), "the controller's marks gone");
            cut.extend(hints_cut(&app, &name, laid));
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// « Bibliothèque » (lot J-39), at 1920 × 1080 and 1280 × 720, dark and light: the bar, the
/// covers with their states (a game running, an update, a download, one waiting, the games not
/// installed dimmed), then « ne » searched with a controller, its results above the keys.
#[test]
fn captures_of_the_library() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            app.quick.running = Some(id(2));
            let update = Progress {
                status: Status::Queued,
                done: 0,
                total: 0,
            };
            app.quick.downloads.push((id(4), update));
            plug(&mut app);
            press(&mut app, Press::Next);
            press(&mut app, Press::Move(Direction::Right));
            settle(&mut app);
            let name = format!("library-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            for words in [
                "14 jeux, 6 installés",
                "En cours",
                "Mise à jour",
                "Trier par",
            ] {
                assert!(shows(&app, words, laid), "{name}: {words}");
            }
            assert!(!shows(&app, "Proton", laid), "no runtime on a cover");
            cut.extend(hints_cut(&app, &name, laid));

            press(&mut app, Press::Search);
            let _ = app.update(Message::Activate(Target::Key(3, 6)));
            let _ = app.update(Message::Activate(Target::Key(1, 2)));
            settle(&mut app);
            let name = format!("search-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            assert!(shows(&app, "3 jeux pour «\u{a0}ne\u{a0}»", laid));
            assert!(shows(&app, "Sentinelles", laid) && shows(&app, "Espace", laid));
            cut.extend(hints_cut(&app, &name, laid));
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot G-14e: games without a picture we may show (Star Citizen's, Minecraft's, Lutris') get a
/// cover drawn for them: a deep ground of their own, their name at the bottom on the left.
#[test]
fn captures_of_generated_covers() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        let mut app = library();
        app.screen_size = iced::Size::new(1920.0, 1080.0);
        app.notice = None;
        for n in 1..=4 {
            for kind in [Picture::Cover, Picture::Header, Picture::Hero] {
                app.pictures.remove(&(id(n), kind));
            }
        }
        plug(&mut app);
        press(&mut app, Press::Next);
        settle(&mut app);
        let name = format!("library-generated-{theme_name}-1080p");
        capture(&app, &name, (1600.0, 900.0));
        assert!(shows(&app, "Les Rives d'Ambre", (1600.0, 900.0)), "{name}");
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}

/// The words and marks of the hint bar that the window cuts.
fn hints_cut(app: &App, name: &str, size: (f32, f32)) -> Vec<String> {
    let ours: Vec<String> = app
        .hints()
        .iter()
        .flat_map(|h| {
            [
                h.words.get().to_owned(),
                sherlock_ui::games::key_cap(h.button).get().to_owned(),
            ]
        })
        .collect();
    cut_of(app, size)
        .into_iter()
        .filter(|text| ours.iter().any(|o| text.starts_with(&format!("{o:?}"))))
        .map(|text| format!("{name}: {text}"))
        .collect()
}

/// The messages of a task: what it hands back to `update`.
fn outputs(task: iced::Task<Message>) -> Vec<Message> {
    use iced::futures::{StreamExt, executor::block_on};
    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    block_on(stream.collect::<Vec<_>>())
        .into_iter()
        .filter_map(|action| match action {
            iced_runtime::Action::Output(message) => Some(message),
            _ => None,
        })
        .collect()
}

/// Issue #872: an uninstall that fails says its own sentence, with what to do next, in a
/// banner under the header; the source's words (« steam cannot do this ») only in the journal.
/// Up from the content reaches the banner's « Fermer », which puts it away. Before lot J-40,
/// the bottom right corner read « L'opération a échoué. steam cannot do this ». Captures
/// `banner-error-<theme>-<size>`.
#[test]
fn a_failed_change_says_its_sentence_in_a_banner() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sentence =
        "Impossible de désinstaller Nébuleuse. Ferme le jeu s'il est en cours, puis réessaie.";
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            let _ = app.update(Message::Activate(Target::Open(id(2))));
            let _ = app.update(Message::Activate(Target::Options(id(2))));
            let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
            // The source refuses: its error goes to the journal.
            for message in outputs(app.update(Message::Activate(Target::Confirm))) {
                let _ = app.update(message);
            }
            settle(&mut app);
            let scale = app.scale_factor();
            let drawn = (screen.0 / scale, screen.1 / scale);
            assert!(shows(&app, sentence, drawn), "{theme_name} {size_name}");
            assert!(!shows(
                &app,
                "L'opération a échoué. steam cannot do this",
                drawn
            ));
            let name = format!("banner-error-{theme_name}-{size_name}");
            capture(&app, &name, drawn);
            // The home's lower shelves wait below the screen: the banner's words only.
            cut.extend(
                cut_of(&app, drawn)
                    .into_iter()
                    .filter(|t| t.contains("Impossible") || t.contains("Fermer"))
                    .map(|t| format!("{name}: {t}")),
            );
            // Up from the top of the content: the banner's action, then put away.
            plug(&mut app);
            app.focus = Focus::default();
            press(&mut app, Press::Move(Direction::Up));
            assert!(app.banner_focus);
            press(&mut app, Press::Select);
            assert!(app.banner().is_none() && !app.banner_focus);
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// « Manettes » (lot J-52), at 1920 × 1080 and 1280 × 720, dark and light: a controller on
/// Bluetooth with its charge, pressed last (« Utilisée »), one on a cable that charges
/// (« Sur secteur »), the card « Boutons » in the marks of the one used last; then no
/// controller; then the pairing page of lot J-52b, and the code its agent asks to confirm.
/// Captures `controllers-<theme>-<size>`, `controllers-none-`, `controllers-pair-` and
/// `controllers-code-<theme>-<size>`.
#[test]
fn captures_of_the_controllers() {
    use crate::app::controllers::{Bt, Pick};
    use crate::pad::{Details, Link};
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            for (device, name, kind, battery, link, charging) in [
                (
                    "event7",
                    "Manette sans fil",
                    Kind::PlayStation,
                    Some(80),
                    Link::Bluetooth,
                    false,
                ),
                (
                    "event9",
                    "Manette filaire",
                    Kind::Xbox,
                    Some(100),
                    Link::Usb,
                    true,
                ),
            ] {
                let pad = Controller {
                    device: device.into(),
                    name: name.into(),
                    kind,
                    battery,
                    rumble: true,
                };
                let _ = app.update(Message::Pad(PadEvent::Connected(pad)));
                let link = Some(link);
                let details = Details { link, charging };
                let _ = app.update(Message::Pad(PadEvent::Details(device.into(), details)));
            }
            let _ = app.open_controllers();
            let _ = app.update(Message::Pad(PadEvent::Used("event7".into())));
            let _ = app.update(Message::Pad(PadEvent::Press(
                Press::Move(Direction::Up),
                Kind::PlayStation,
            )));
            settle(&mut app);
            let name = format!("controllers-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            for words in [
                "Utilisée",
                "Bluetooth · Batterie 80\u{202F}%",
                "USB · Sur secteur",
                "Boutons",
                "Accès rapide, même pendant un jeu",
                "Tester la vibration",
                "Appairer une manette Bluetooth",
            ] {
                assert!(shows(&app, words, laid), "{name}: {words}");
            }
            assert_eq!(app.focused(), Some(Target::Rumble("event7".into())));
            cut.extend(
                cut_of(&app, laid)
                    .into_iter()
                    .map(|t| format!("{name}: {t}")),
            );

            for device in ["event7", "event9"] {
                let _ = app.update(Message::Pad(PadEvent::Gone(device.into())));
            }
            settle(&mut app);
            let name = format!("controllers-none-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            assert!(shows(&app, "Aucune manette détectée.", laid), "{name}");
            cut.extend(
                cut_of(&app, laid)
                    .into_iter()
                    .map(|t| format!("{name}: {t}")),
            );

            // Lot J-52b: the pairing page, two controllers found, one pairing; then a code.
            let _ = app.update(Message::Activate(Target::Pair(Pick::Open)));
            let device = |n: u32, name: &str| system_services::bluetooth::Device {
                path: format!("/org/bluez/hci0/dev_{n}"),
                name: name.into(),
                kind: system_services::bluetooth::Kind::Gamepad,
                paired: false,
                connected: false,
                battery: None,
                apple: false,
            };
            let found = system_services::bluetooth::Bluetooth {
                adapter: "/org/bluez/hci0".into(),
                powered: true,
                connected: 0,
                devices: vec![device(1, "Manette sans fil"), device(2, "Manette du salon")],
                beacons: Default::default(),
            };
            let _ = app.update(Message::Bluetooth(Bt::Read(Ok(found))));
            press(&mut app, Press::Move(Direction::Down));
            press(&mut app, Press::Select);
            settle(&mut app);
            let name = format!("controllers-pair-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            for words in [
                "Appairer une manette Bluetooth",
                "Mets la manette en mode appairage.",
                "Recherche de manettes…",
                "Appairage…",
                "Manette du salon",
            ] {
                assert!(shows(&app, words, laid), "{name}: {words}");
            }
            cut.extend(
                cut_of(&app, laid)
                    .into_iter()
                    .map(|t| format!("{name}: {t}")),
            );
            let asked = system_services::bluetooth::Asked::Confirm("042042".into());
            let reply = system_services::bluetooth::Reply::default();
            let _ = app.update(Message::Bluetooth(Bt::Pairing(
                system_services::bluetooth::Pairing::Ask(asked, reply),
            )));
            settle(&mut app);
            let name = format!("controllers-code-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            assert!(shows(&app, "Code\u{a0}: 042042", laid), "{name}");
            cut.extend(
                cut_of(&app, laid)
                    .into_iter()
                    .map(|t| format!("{name}: {t}")),
            );
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Issue #881: the capture of « Accès rapide » says it was saved, once the compositor took it,
/// in a toast at the bottom that takes no focus, then goes after `games::TOAST`. Captures
/// `toast-<theme>-<size>`.
#[test]
fn captures_of_the_toast_of_a_capture() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let saved = "Capture enregistrée dans Images.";
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen) in [("1080p", (1920.0, 1080.0)), ("720p", (1280.0, 720.0))] {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            let focus = app.focus;
            let _ = app.update(Message::Captured(true));
            assert_eq!(app.focus, focus, "a toast never takes the focus");
            settle(&mut app);
            let scale = app.scale_factor();
            let drawn = (screen.0 / scale, screen.1 / scale);
            assert!(shows(&app, saved, drawn));
            capture(&app, &format!("toast-{theme_name}-{size_name}"), drawn);
            let later = std::time::Instant::now() + sherlock_ui::games::TOAST;
            let _ = app.update(Message::Tick(later));
            assert!(!shows(&app, saved, drawn), "gone after its time");
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}

/// Sherlock asked on a game, `Nébuleuse`: what he found in its journal and the fixes he offers.
fn sherlock_found(app: &mut App) {
    let _ = app.update(Message::Activate(Target::Open(id(2))));
    let _ = app.update(Message::Activate(Target::Sherlock(id(2))));
    use games::compat::{Cause, Confidence, Diagnosis, Fix, Kind as Why, Preset, Verdict};
    let found = Diagnosis {
        causes: vec![
            Cause {
                kind: Why::VcRuntime,
                evidence: vec![
                    "err:module:import_dll Library MSVCP140.dll (needed by Game.exe) not found"
                        .into(),
                ],
                confidence: Confidence::High,
            },
            Cause {
                kind: Why::Dxvk,
                evidence: vec!["err:   DXVK: No adapters found".into()],
                confidence: Confidence::Medium,
            },
        ],
        steps: vec![
            Fix::Redistributable("vcrun2022"),
            Fix::LaunchOptions(Preset::Wined3d),
            Fix::SwitchTool("proton_experimental".into()),
            Fix::RepairPrefix,
        ],
        verdict: Verdict::Fixable,
    };
    let _ = app.update(Message::Diagnosed(id(2), Box::new(found), None));
}

/// The bounds of the container or scrollable `id` in `app`'s window at `size`, with the bounds
/// of a scrollable's content.
fn bounds_of(
    app: &App,
    id: &'static str,
    size: (f32, f32),
) -> Option<(iced::Rectangle, Option<iced::Rectangle>)> {
    use iced_test::selector::{Candidate, Selector};
    type Found = (iced::Rectangle, Option<iced::Rectangle>);
    struct Part(iced::widget::Id);
    impl Selector for Part {
        type Output = Found;
        fn select(&mut self, candidate: Candidate<'_>) -> Option<Found> {
            match candidate {
                Candidate::Container {
                    id: Some(id),
                    bounds,
                    ..
                } if *id == self.0 => Some((bounds, None)),
                Candidate::Scrollable {
                    id: Some(id),
                    bounds,
                    content_bounds,
                    ..
                } if *id == self.0 => Some((bounds, Some(content_bounds))),
                _ => None,
            }
        }
        fn description(&self) -> String {
            format!("the part {:?}", self.0)
        }
    }
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    Simulator::with_size(settings, size, app.view())
        .find(Part(iced::widget::Id::new(id)))
        .ok()
}

/// Issue #964: at 1280 by 720 and 1280 by 800, Sherlock's sheet with what he found and his
/// fixes stays within the screen, every text whole, its last fix too once focused. It used to
/// run below the screen at 1280 by 720, its last button cut. Captures `sherlock-<theme>-<size>`; the
/// dark 1080p and light 720p ones are the visual references of the board `JeuSherlock` (lot J-54).
#[test]
fn sherlocks_sheet_fits_a_small_screen() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut cut = Vec::new();
    for (which, theme_name, size_name, screen) in [
        (Theme::Dark, "dark", "1080p", (1920.0, 1080.0)),
        (Theme::Light, "light", "720p", (1280.0, 720.0)),
        (Theme::Dark, "dark", "800p", (1280.0, 800.0)),
    ] {
        color::set_active(which);
        let mut app = library();
        app.screen_size = iced::Size::new(screen.0, screen.1);
        sherlock_found(&mut app);
        settle(&mut app);
        let scale = app.scale_factor();
        let drawn = (screen.0 / scale, screen.1 / scale);
        let name = format!("sherlock-{theme_name}-{size_name}");
        // Its frame keeps the screen's margin; its answer scrolls in it when it must.
        let (frame, _) = bounds_of(&app, crate::app::SHERLOCK_FRAME, drawn).expect("the frame");
        let top = sherlock_ui::games::TOP - 0.5;
        assert!(
            frame.y >= top && frame.y + frame.height <= drawn.1 - top,
            "{name}: the sheet at {frame:?} on a screen {drawn:?} high"
        );
        let (_, held) = bounds_of(&app, crate::app::SHERLOCK_SHEET, drawn).expect("the answer");
        assert!(held.is_some(), "{name}: a scrollable");
        capture(&app, &name, drawn);
        cut.extend(
            cut_of(&app, drawn)
                .into_iter()
                .map(|t| format!("{name}: {t}")),
        );
        // Down to the last fix: the answer follows the focus.
        for _ in 0..8 {
            if app.focused() == Some(Target::Fix(3)) {
                break;
            }
            press(&mut app, Press::Move(Direction::Down));
        }
        assert_eq!(app.focused(), Some(Target::Fix(3)), "{name}");
        assert!(
            shows(&app, "Maintiens pour recréer le dossier Windows", drawn),
            "{name}"
        );
        cut.extend(
            cut_of(&app, drawn)
                .into_iter()
                .map(|t| format!("{name}, its last fix focused: {t}")),
        );
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot J-45: « Téléchargements » in its three groups (a download under way, one Steam paused
/// with « Reprendre », a game and an update waiting, a game installed since the start), its
/// « Annuler » held, then with nothing at all. Captures `downloads-<theme>-<size>` and
/// `downloads-empty-<theme>-<size>`.
#[test]
fn captures_of_the_downloads() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let mut cut = Vec::new();
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            let fake = Fake {
                games: app.full.games.clone(),
                page: true,
                ..Fake::default()
            };
            app.sources = Arc::new(vec![Box::new(fake)]);
            app.install_mark = Some(PathBuf::from("/nonexistent/sherlockos-steam-install"));
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            let paused = Progress {
                status: Status::Paused,
                done: 9_800_000_000,
                total: 31_200_000_000,
            };
            let waiting = |total| Progress {
                status: Status::Queued,
                done: 0,
                total,
            };
            app.quick.downloads.extend([
                (id(10), paused),
                (id(9), waiting(8_200_000_000)),
                (id(4), waiting(1_400_000_000)),
            ]);
            app.queue.clear();
            app.finished.push((id(3), "21:12".into()));
            plug(&mut app);
            let _ = app.update(Message::Activate(Target::Tab(Tab::Downloads)));
            press(&mut app, Press::Move(Direction::Right));
            settle(&mut app);
            assert_eq!(app.focused(), Some(Target::CancelDownload(id(7))));
            let name = format!("downloads-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            for words in [
                "EN COURS",
                "À SUIVRE",
                "Reprendre",
                "Maintiens pour annuler",
                "En attente · 8,2 Go",
            ] {
                assert!(shows(&app, words, laid), "{name}: {words}");
            }
            assert!(!shows(&app, "Mettre en pause", laid), "no global pause");
            cut.extend(
                cut_of(&app, laid)
                    .into_iter()
                    .map(|t| format!("{name}: {t}")),
            );
            // Down to the last row: the list follows the focus to « Terminés ».
            for _ in 0..4 {
                press(&mut app, Press::Move(Direction::Down));
            }
            settle(&mut app);
            assert_eq!(app.focused(), Some(Target::Play(id(3))));
            for words in [
                "TERMINÉS",
                "Installé à 21:12",
                "Mise à jour en attente · 1,4 Go",
            ] {
                assert!(shows(&app, words, laid), "{name}, at the end: {words}");
            }
            cut.extend(
                cut_of(&app, laid)
                    .into_iter()
                    .map(|t| format!("{name}: {t}")),
            );

            app.quick.downloads.clear();
            app.queue.clear();
            app.finished.clear();
            app.focus = Focus::default();
            settle(&mut app);
            let name = format!("downloads-empty-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            assert_eq!(app.focused(), Some(Target::Tab(Tab::Library)));
            assert!(shows(&app, "Ouvrir la bibliothèque", laid), "{name}");
            cut.extend(
                cut_of(&app, laid)
                    .into_iter()
                    .map(|t| format!("{name}: {t}")),
            );
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot J-59: « Paramètres » of the game mode, from « Menu »: the Wi-Fi's networks, a password
/// typed on the on-screen keyboard, the network joined, the sound, the power, the system; from
/// « Accès rapide » over a game. Its texts show whole. Captures `settings-<state>-<theme>-<size>`.
#[test]
fn captures_of_the_settings() {
    use crate::app::accounts::Action;
    use crate::settings::{About, Disk, Item, Section, Status};
    use system_services::audio::{Endpoint, Sound};
    use system_services::network::{Details, Network, Portal, Security, Wifi};
    use system_services::power::{Power, Profile};
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let network = |ssid: &str, strength, security, active, saved| Network {
        ssid: String::from(ssid),
        strength,
        security,
        active,
        saved,
        path: format!("/ap/{strength}"),
    };
    let endpoint = |name: &str, description: &str| Endpoint {
        name: name.into(),
        description: description.into(),
    };
    let status = Status {
        wifi: Some(Wifi {
            enabled: true,
            hardware_off: false,
            device: Some("/dev/3".into()),
            networks: vec![
                network("Maison", 82, Security::Psk, true, true),
                network("Café de la Gare", 64, Security::Open, false, false),
                network("Voisin", 48, Security::Sae, false, false),
                network("Bureau", 31, Security::Other, false, false),
            ],
        }),
        details: Some(Details {
            address: Some("192.168.1.20/24".into()),
            gateway: Some("192.168.1.1".into()),
            frequency: Some(5180),
            hardware: None,
        }),
        portal: Some(Portal {
            connection: "/active/1".into(),
            name: "Maison".into(),
            page: "http://ping.archlinux.org/nm-check.txt".into(),
        }),
        sound: Some(Sound {
            volume: 60,
            muted: false,
        }),
        outputs: vec![
            endpoint("speakers", "Haut-parleurs intégrés"),
            endpoint("hdmi", "Téléviseur (HDMI)"),
        ],
        output: Some("hdmi".into()),
        microphone: Some(Sound {
            volume: 70,
            muted: false,
        }),
        inputs: vec![endpoint("mic", "Microphone intégré")],
        input: Some("mic".into()),
        brightness: Some(70),
        battery: None,
        power: Some(Power::new(
            Some(Profile::Balanced),
            vec![Profile::Saver, Profile::Balanced, Profile::Performance],
        )),
        sleep: Some(true),
        reboot: Some(true),
        power_off: Some(true),
        disks: vec![
            Disk {
                home: false,
                free: 64_000_000_000,
                total: 128_000_000_000,
            },
            Disk {
                home: true,
                free: 412_000_000_000,
                total: 1_000_000_000_000,
            },
        ],
        about: About {
            system: Some("SherlockOS 1.0 beta 4".into()),
            kernel: Some("6.18.1-arch1-1".into()),
            host: Some("salon".into()),
        },
    };
    let ours: Vec<String> = [
        "Paramètres",
        "Wi-Fi",
        "Son",
        "Affichage",
        "Énergie",
        "Manettes",
        "Système",
        "Maison",
        "Café de la Gare",
        "Voisin",
        "Bureau",
        "Se connecter au réseau",
        "Téléviseur (HDMI)",
        "Sortie audio",
        "Volume du microphone",
        "Mode d'énergie",
        "Redémarrer",
        "Éteindre",
        "Oublier ce réseau",
        "Adresse IP",
        "SherlockOS 1.0 beta 4",
        "Dossier personnel",
    ]
    .iter()
    .map(|w| format!("{w:?}").trim_end_matches('"').to_owned())
    .collect();
    let mut cut = Vec::new();
    let mut check = |app: &mut App, name: &str, laid, shown: &[&str], over_game: bool| {
        settle(app);
        if over_game {
            capture_over_game(app, name, laid);
        } else {
            capture(app, name, laid);
        }
        let view = if over_game {
            app.quick_view()
        } else {
            app.view()
        };
        let settings = Settings {
            fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
            default_font: typography::ui(),
            default_text_size: Pixels(typography::ui_size()),
            ..Settings::default()
        };
        let mut ui = Simulator::with_size(settings, laid, view);
        for words in shown {
            assert!(ui.find(*words).is_ok(), "{name}: « {words} » shown");
        }
        cut.extend(
            cut_texts(&mut ui, laid)
                .into_iter()
                .filter(|text| ours.iter().any(|o| text.starts_with(o.as_str())))
                .map(|text| format!("{name}: {text}")),
        );
    };
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            let _ = app.update(Message::Pad(PadEvent::Connected(Controller {
                device: "event7".into(),
                name: "Xbox Wireless Controller".into(),
                kind: Kind::Xbox,
                battery: Some(80),
                rumble: true,
            })));
            press(&mut app, Press::Menu);
            app.focus = app
                .targets()
                .iter()
                .position(|r| r.first() == Some(&Target::Account(Action::Settings)))
                .map_or(app.focus, |row| Focus::at(row, 0));
            press(&mut app, Press::Select);
            let _ = app.update(Message::SettingsRead(Box::new(status.clone())));
            let at = |what: &str| format!("settings-{what}-{theme_name}-{size_name}");

            // The networks, the focus on « Voisin », which asks a password.
            press(&mut app, Press::Move(Direction::Right));
            for _ in 0..4 {
                press(&mut app, Press::Move(Direction::Down));
            }
            check(
                &mut app,
                &at("wifi"),
                laid,
                &[
                    "Paramètres",
                    "Se connecter au réseau",
                    "Maison",
                    "Connecté · 5\u{a0}GHz",
                    "Café de la Gare",
                    "Ouvert",
                    "Voisin",
                    "Sécurisé",
                    "Manettes",
                    "Système",
                ],
                false,
            );
            // Its password, on the keyboard.
            press(&mut app, Press::Select);
            for _ in 0..3 {
                press(&mut app, Press::Select);
            }
            let title = sherlock_ui::t!("games-settings-password-for", network = "Voisin");
            check(&mut app, &at("password"), laid, &[&title, "•••"], false);
            // The network joined: its page.
            press(&mut app, Press::Back);
            let _ = app.update(Message::SettingsItem(Item::Network("Maison".into())));
            check(
                &mut app,
                &at("network"),
                laid,
                &[
                    "Maison",
                    "Adresse IP",
                    "192.168.1.20/24",
                    "5\u{a0}GHz",
                    "Oublier ce réseau",
                ],
                false,
            );
            press(&mut app, Press::Back);
            press(&mut app, Press::Back);
            press(&mut app, Press::Move(Direction::Down));
            press(&mut app, Press::Move(Direction::Right));
            check(
                &mut app,
                &at("sound"),
                laid,
                &[
                    "Volume",
                    "60\u{202F}%",
                    "Sortie audio",
                    "Téléviseur (HDMI)",
                    "Volume du microphone",
                ],
                false,
            );
            if let Some(page) = &mut app.settings {
                page.show(Section::Power);
            }
            check(
                &mut app,
                &at("power"),
                laid,
                &[
                    "Mode d'énergie",
                    "Équilibré",
                    "Mettre en veille",
                    "Redémarrer",
                    "Éteindre",
                ],
                false,
            );
            if let Some(page) = &mut app.settings {
                page.point_section(Section::System);
            }
            check(
                &mut app,
                &at("system"),
                laid,
                &[
                    "SherlockOS 1.0 beta 4",
                    "Noyau",
                    "STOCKAGE",
                    "Dossier personnel",
                    "Français",
                ],
                false,
            );
            // From « Accès rapide », over a game.
            press(&mut app, Press::Back);
            press(&mut app, Press::Menu);
            app.quick.running = Some(id(2));
            press(&mut app, Press::Home);
            let _ = app.update(Message::QuickRead(Box::new(quick_status())));
            let _ = app.open_settings(crate::settings::Origin::Quick, Some(Section::Wifi));
            let _ = app.update(Message::SettingsRead(Box::new(status.clone())));
            check(
                &mut app,
                &at("quick"),
                laid,
                &["Paramètres", "Maison", "Voisin"],
                true,
            );
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
    assert!(cut.is_empty(), "texts cut:\n{}", cut.join("\n"));
}

/// Lot J-60: the password polkit asks for, over the interface and, a game in front, in
/// « Accès rapide »'s surface; a wrong one said; both themes, 1080p and 720p.
#[test]
fn captures_of_polkit_s_password() {
    use system_services::agent::{Asked, Event};
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let sizes = [
        ("1080p", (1920.0, 1080.0), (1600.0, 900.0)),
        ("720p", (1280.0, 720.0), (1280.0, 720.0)),
    ];
    let message = "Authentication is required to update the system";
    let settings = || Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(which);
        for (size_name, screen, laid) in sizes {
            let mut app = library();
            app.screen_size = iced::Size::new(screen.0, screen.1);
            app.notice = None;
            let (asked, _answer) = Asked::new("c1", "org.example.do", message, "joueur", false);
            let _ = app.update(Message::Polkit(Event::Asked(asked)));
            for _ in 0..3 {
                let _ = app.update(Message::Press(Press::Select));
            }
            settle(&mut app);
            let name = format!("polkit-{theme_name}-{size_name}");
            capture(&app, &name, laid);
            let mut ui = Simulator::with_size(settings(), laid, app.view());
            let title = sherlock_ui::games_settings::text::AUTH_TITLE.get();
            let user = sherlock_ui::t!("games-settings-auth-user", user = "joueur");
            for words in [title, message, user.as_str(), "•••"] {
                assert!(ui.find(words).is_ok(), "{name}: « {words} » shown");
            }
            // The page's words: the home's, under it, are the home's business.
            let ours = [title, message, user.as_str()];
            let cut: Vec<String> = cut_texts(&mut ui, laid)
                .into_iter()
                .filter(|t| ours.iter().any(|o| t.starts_with(&format!("{o:?}"))))
                .collect();
            assert!(cut.is_empty(), "{name}: {cut:?}");
            drop(ui);

            // Asked again, over a game.
            let _ = app.update(Message::Polkit(Event::Done("c1".into(), false)));
            app.front = false;
            app.quick.running = Some(id(2));
            let (asked, _answer) = Asked::new("c2", "org.example.do", message, "joueur", true);
            let _ = app.update(Message::Polkit(Event::Asked(asked)));
            settle(&mut app);
            let name = format!("polkit-again-{theme_name}-{size_name}");
            capture_over_game(&app, &name, laid);
            let mut ui = Simulator::with_size(settings(), laid, app.quick_view());
            let again = sherlock_ui::games_settings::text::AUTH_AGAIN.get();
            assert!(ui.find(again).is_ok(), "{name}: « {again} » shown");
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}
