//! Supplies' window on the system of `crate::fixture`, never the machine's catalogs: the
//! sections, the search, the cards and their marks, « Mises à jour »; an application's sheet
//! (lot ST-05). Captures:
//! `store-<state>-<theme>-<size>` in `target/tmp`.

use std::borrow::Cow;
use std::path::Path;

use app_catalog::load_catalog;
use iced::{Pixels, Settings};
use iced_test::simulator::Simulator;
use sherlock_ui::color::{self, Theme};
use sherlock_ui::{theme, typography};

use super::*;
use crate::fixture::{self, System};

fn settings() -> Settings {
    Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::UI,
        default_text_size: Pixels(typography::UI_SIZE),
        ..Settings::default()
    }
}

pub(super) fn simulator(app: &App) -> Simulator<'_, Message> {
    Simulator::with_size(settings(), look::WINDOW, app.view())
}

pub(super) fn shows(app: &App, text: &str) -> bool {
    simulator(app).find(text).is_ok()
}

/// Supplies before its catalog is there, on the system of the test.
pub(super) fn loading(system: &System) -> App {
    App::new(
        system.locations.clone(),
        Some(system.lookup.clone()),
        system.paths.clone(),
    )
    .0
}

/// Supplies with the catalog of the test loaded, as its task does, and the icons of the cards
/// shown drawn.
pub(super) fn loaded(system: &System) -> App {
    let mut app = loading(system);
    let catalog = load_catalog(&system.locations, &Bounds::default(), "fr_FR.UTF-8");
    let _ = app.update(Message::Loaded(Box::new(Shelf::new(catalog))));
    app
}

/// What the tasks would do: the icons of the cards shown, drawn now.
pub(super) fn settle(app: &mut App) {
    let shelf = app.shelf.as_ref().unwrap();
    let wanted: Vec<Wanted> = app
        .cards()
        .iter()
        .map(|&i| Wanted::of(shelf.get(i).unwrap()))
        .collect();
    let side = sherlock_ui::raster::raster_side(look::CARD_ICON);
    let drawn = icons::draw(wanted, app.lookup.clone(), side);
    let _ = app.update(Message::Drawn(drawn));
}

/// What the sheet's tasks would do: its sandbox read, its screenshots fetched, now.
pub(super) fn settle_sheet(app: &mut App, system: &System) {
    settle(app);
    let Some((entry, sheet)) = app.sheet_app() else {
        return;
    };
    let id = entry.id().to_owned();
    let bundle = entry.app.offers[sheet.offer].component.bundle.clone();
    let mut messages = Vec::new();
    if let (Some(Reading::Asked), Some(bundle)) = (&sheet.sandbox, bundle) {
        let home = system.locations.home.as_deref();
        let read = crate::sandbox::read(&system.paths, &system.locations.root, home, &bundle);
        messages.push(Message::SandboxRead(id, read));
    }
    for (url, shot) in &sheet.shots {
        if matches!(shot, Reading::Asked) {
            let drawn = screenshots::fetch(&system.paths, url);
            messages.push(Message::ShotDrawn(url.clone(), drawn));
        }
    }
    for message in messages {
        let _ = app.update(message);
    }
}

pub(super) fn clicked(app: &App, label: &str) -> Vec<Message> {
    let mut ui = simulator(app);
    ui.click(label).unwrap();
    ui.into_messages().collect()
}

#[test]
fn the_catalog_loads_then_the_sections_count_its_applications() {
    let system = fixture::system("sections");
    let app = loading(&system);
    assert!(shows(&app, "Chargement du catalogue…"));
    assert!(shows(&app, "Découvrir") && shows(&app, "Installées"));
    assert!(
        simulator(&app).find("CATÉGORIES").is_err(),
        "not before the catalog"
    );

    let app = loaded(&system);
    assert!(shows(&app, "CATÉGORIES"), "the column's title, in capitals");
    assert!(shows(
        &app,
        "Les applications d'Arch Linux et de Flathub, par catégorie."
    ));
    // A tile per category on « Découvrir », its count beside it in the column.
    assert!(shows(&app, "Jeux"));
    assert!(shows(&app, "3 applications"));
    assert!(simulator(&app).find("Développement").is_ok());
    assert!(
        matches!(
            clicked(&app, "Jeux")[..],
            [Message::Open(Section::Category(Category::Games))]
        ),
        "the column's entry or the tile opens the category"
    );
}

#[test]
fn a_category_shows_its_cards_with_their_sources_and_marks() {
    let system = fixture::system("cards");
    let mut app = loaded(&system);
    let _ = app.update(Message::Open(Section::Category(Category::Creativity)));
    settle(&mut app);
    assert!(shows(&app, "Création"));
    assert!(shows(&app, "GIMP"));
    assert!(
        shows(&app, "Création et retouche d'images"),
        "the summary in French"
    );
    assert!(
        shows(&app, "Arch Linux · Flathub"),
        "both sources, Arch first"
    );
    assert!(shows(&app, "Installée"), "GIMP is");
    assert!(
        app.icons["org.gimp.GIMP"].is_some(),
        "GIMP's icon from Flathub's PNG"
    );
    assert!(
        app.icons["org.inkscape.Inkscape"].is_none(),
        "Inkscape, from Arch only, not installed: its initial"
    );
    assert!(shows(&app, "I"));

    let _ = app.update(Message::Open(Section::Installed));
    settle(&mut app);
    assert_eq!(app.results.len(), 3);
    assert!(shows(&app, "Thunderbird") && shows(&app, "Spotify"));
    assert!(
        app.icons["org.mozilla.Thunderbird"].is_some(),
        "an installed Arch package's icon, from the theme"
    );
}

#[test]
fn the_search_covers_every_application_installed_first() {
    let system = fixture::system("search");
    let mut app = loaded(&system);
    let _ = app.update(Message::Open(Section::Category(Category::Games)));
    let _ = app.update(Message::Search("messagerie".into()));
    assert!(app.searching());
    assert!(shows(&app, "Résultats pour «\u{a0}messagerie\u{a0}»"));
    let names: Vec<&str> = app
        .results
        .iter()
        .map(|&i| app.shelf.as_ref().unwrap().get(i).unwrap().name())
        .collect();
    assert_eq!(names[0], "Thunderbird", "installed, first");
    assert!(names.contains(&"Discord"), "outside the category open");
    assert!(shows(&app, "3 applications"));
    let _ = app.update(Message::Search("zzzz".into()));
    assert!(shows(
        &app,
        "Aucune application ne correspond à «\u{a0}zzzz\u{a0}»."
    ));
    // A section clicked ends the search.
    let _ = app.update(Message::Open(Section::Discover));
    assert!(app.query.is_empty() && !app.searching());
}

#[test]
fn more_cards_come_on_demand() {
    let system = fixture::system("more");
    let mut app = loaded(&system);
    let _ = app.update(Message::Search("a".into()));
    let found = app.results.len();
    assert!(found > 5);
    app.shown = 5;
    assert_eq!(app.cards().len(), 5);
    assert!(matches!(
        clicked(&app, "Afficher plus")[..],
        [Message::More]
    ));
    let _ = app.update(Message::More);
    assert_eq!(app.cards().len(), found);
    assert!(simulator(&app).find("Afficher plus").is_err());
}

#[test]
fn updates_are_control_rooms() {
    let system = fixture::system("updates");
    let mut app = loaded(&system);
    let _ = app.update(Message::Open(Section::Updates));
    assert!(shows(&app, "Les mises à jour se font dans Control Room"));
    assert!(matches!(
        clicked(&app, "Ouvrir Control Room")[..],
        [Message::OpenUpdates]
    ));
    let _ = app.update(Message::Started(false));
    assert!(shows(
        &app,
        "Control Room ne s'est pas ouvert. Réessaie dans un instant."
    ));
}

#[test]
fn an_empty_catalog_says_where_it_comes_from() {
    let system = fixture::system("empty");
    let mut app = loading(&system);
    let _ = app.update(Message::Loaded(Box::default()));
    assert!(shows(&app, "Aucune application à afficher"));
    assert!(simulator(&app).find("CATÉGORIES").is_err());
}

#[test]
fn the_window_speaks_english_too() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::English));
    let system = fixture::system("english");
    let mut app = loaded(&system);
    assert!(shows(&app, "Discover") && shows(&app, "Games"));
    let _ = app.update(Message::Search("musique".into()));
    assert!(shows(&app, "Results for \"musique\""));
    assert!(shows(&app, "Installed"));
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn a_card_opens_its_sheet_arch_first_and_back_closes_it() {
    let system = fixture::system("sheet");
    let mut app = loaded(&system);
    let _ = app.update(Message::Open(Section::Category(Category::Creativity)));
    let open = clicked(&app, "GIMP");
    assert!(
        matches!(&open[..], [Message::OpenSheet(id)] if id == "org.gimp.GIMP"),
        "a card is a button: {open:?}"
    );
    let _ = app.update(open.into_iter().next().unwrap());
    settle_sheet(&mut app, &system);
    // Arch's text, in French, its code drawn as code; Arch first, its words.
    assert!(shows(
        &app,
        "GIMP est un éditeur d'images libre, pour retoucher des photos et dessiner."
    ));
    assert!(shows(&app, "Depuis Arch Linux, mis à jour avec le système"));
    assert!(
        simulator(&app).find("Flathub").is_err(),
        "installed from Arch: no other source to choose"
    );
    assert!(shows(&app, "GPL-3.0-or-later"));
    assert!(shows(&app, "https://www.gimp.org/"));
    assert!(
        simulator(&app)
            .find("Ce que l'application peut atteindre")
            .is_err(),
        "a package has no sandbox"
    );
    // Flathub's screenshots, though Arch's text: two of the mirror, not the other host's.
    let sheet = app.sheet.as_ref().unwrap();
    assert_eq!(sheet.shots.len(), 2);
    assert!(
        sheet
            .shots
            .iter()
            .all(|(_, s)| matches!(s, Reading::Read(_)))
    );
    let log = std::fs::read_to_string(system.dir.join("curl.log")).unwrap();
    assert_eq!(log.lines().count(), 2);
    for line in log.lines() {
        assert!(line.starts_with("-q --silent --fail --proto =https --max-redirs 0"));
        assert!(line.contains("--user-agent Mozilla/5.0"));
        assert!(line.ends_with(".png") && line.contains("-- https://dl.flathub.org/media/"));
    }
    // Opened again: the cache answers, nothing is downloaded.
    let _ = app.update(Message::CloseSheet);
    assert!(app.sheet.is_none() && shows(&app, "Inkscape"));
    let _ = app.update(Message::OpenSheet("org.gimp.GIMP".into()));
    settle_sheet(&mut app, &system);
    let log = std::fs::read_to_string(system.dir.join("curl.log")).unwrap();
    assert_eq!(log.lines().count(), 2, "from the cache");
    // A section clicked closes it.
    let _ = app.update(Message::Open(Section::Installed));
    assert!(app.sheet.is_none());
}

#[test]
fn flathub_chosen_shows_its_sandbox_and_is_kept() {
    let system = fixture::system("flathub");
    let mut app = loaded(&system);
    let _ = app.update(Message::OpenSheet("org.inkscape.Inkscape".into()));
    assert!(
        shows(&app, "Depuis Arch Linux, mis à jour avec le système"),
        "Arch first"
    );
    let flathub = clicked(&app, "Flathub");
    assert!(matches!(flathub[..], [Message::Choose(1)]), "{flathub:?}");
    let _ = app.update(Message::Choose(1));
    assert!(shows(&app, "Lecture du bac à sable…"));
    settle_sheet(&mut app, &system);
    assert!(shows(&app, "Depuis Flathub, dans un bac à sable"));
    assert!(shows(&app, "Tous les fichiers de l'ordinateur"));
    assert!(shows(&app, "Pas d'accès à Internet"));
    assert!(shows(&app, "Vérifié par Flathub"));
    // The choice is kept: Inkscape opens on Flathub again, in this window and the next.
    let settings = std::fs::read_to_string(system.paths.settings.as_ref().unwrap()).unwrap();
    assert!(settings.contains("flathub=org.inkscape.Inkscape"));
    let mut again = loaded(&system);
    let _ = again.update(Message::OpenSheet("org.inkscape.Inkscape".into()));
    assert_eq!(again.sheet.as_ref().unwrap().offer, 1);
    let _ = again.update(Message::Choose(0));
    assert!(again.settings.flathub.is_empty(), "Arch again");

    // Discord, Flathub only: what it reaches, the folders in words.
    let _ = app.update(Message::OpenSheet("com.discordapp.Discord".into()));
    settle_sheet(&mut app, &system);
    assert!(shows(&app, "Internet"));
    assert!(shows(&app, "Ces dossiers\u{a0}: Téléchargements, Images"));
    assert!(shows(
        &app,
        "Tous les périphériques\u{a0}: webcam, manettes, clés USB"
    ));
    assert!(shows(&app, "Le son et le micro"));
    assert!(shows(&app, "Logiciel propriétaire"));
    assert!(shows(&app, "Le catalogue ne décrit pas cette application."));
}

#[test]
fn a_proprietary_verified_flatpak_out_of_reach() {
    let system = fixture::system("spotify");
    let mut app = loaded(&system);
    let _ = app.update(Message::OpenSheet("com.spotify.Client".into()));
    settle_sheet(&mut app, &system);
    assert!(shows(&app, "Vérifié par Flathub"));
    assert!(shows(&app, "Logiciel propriétaire"));
    assert!(
        shows(&app, "Des listes de lecture faites pour toi"),
        "a list item"
    );
    // Deployed without its metadata, Flathub out of reach: said, not guessed.
    assert!(shows(&app, "Inconnu tant que Flathub n'est pas joignable."));
}

#[test]
fn app_opens_a_sheet_once_the_catalog_is_there() {
    let system = fixture::system("asked");
    let mut app = loading(&system);
    app.asked = Some("gimp.desktop".into());
    let catalog = load_catalog(&system.locations, &Bounds::default(), "fr_FR.UTF-8");
    let _ = app.update(Message::Loaded(Box::new(Shelf::new(catalog))));
    assert_eq!(
        app.sheet.as_ref().map(|s| s.id.as_str()),
        Some("org.gimp.GIMP")
    );
    let _ = app.update(Message::OpenSheet("no.such.App".into()));
    assert_eq!(
        app.sheet.as_ref().map(|s| s.id.as_str()),
        Some("org.gimp.GIMP"),
        "an unknown id changes nothing"
    );
}

#[test]
fn screenshots_off_are_never_fetched() {
    let system = fixture::system("no-shots");
    let mut app = loaded(&system);
    let _ = app.update(Message::OpenSheet("com.spotify.Client".into()));
    assert!(shows(&app, "Charger les captures d'écran"));
    let _ = app.update(Message::CloseSheet);
    let _ = app.update(Message::ShowScreenshots(false));
    let _ = app.update(Message::OpenSheet("org.gimp.GIMP".into()));
    settle_sheet(&mut app, &system);
    assert!(app.sheet.as_ref().unwrap().shots.is_empty());
    assert!(
        !system.dir.join("curl.log").exists(),
        "nothing asked of the network"
    );
    let settings = std::fs::read_to_string(system.paths.settings.as_ref().unwrap()).unwrap();
    assert!(settings.contains("screenshots=no"));
    // On again: the sheet open loads them.
    let _ = app.update(Message::ShowScreenshots(true));
    assert_eq!(app.sheet.as_ref().unwrap().shots.len(), 2);
}

/// Writes the window's capture to `target/tmp/store-<name>-tiny-skia.png`.
pub(super) fn capture(app: &App, name: &str, size: (f32, f32)) {
    let mut ui = Simulator::with_size(settings(), size, app.view());
    let snapshot = ui.snapshot(&theme::window_theme()).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    std::fs::create_dir_all(&dir).unwrap();
    let written = dir.join(format!("store-{name}-tiny-skia.png"));
    let _ = std::fs::remove_file(&written);
    assert!(
        snapshot
            .matches_image(dir.join(format!("store-{name}.png")))
            .unwrap()
    );
}

/// The captures of each page, in both themes, on a 1920 × 1080 screen and in a small window.
#[test]
fn captures_of_the_store() {
    sherlock_ui::motion::set_reduced(true);
    let system = fixture::system("captures");
    let mut pages: Vec<(&str, App)> = vec![("loading", loading(&system))];
    let mut discover = loaded(&system);
    settle(&mut discover);
    pages.push(("discover", discover));
    let mut category = loaded(&system);
    let _ = category.update(Message::Open(Section::Category(Category::Internet)));
    settle(&mut category);
    pages.push(("category", category));
    let mut search = loaded(&system);
    let _ = search.update(Message::Search("musique".into()));
    settle(&mut search);
    pages.push(("search", search));
    let mut updates = loaded(&system);
    let _ = updates.update(Message::Open(Section::Updates));
    pages.push(("updates", updates));
    let mut sheet = loaded(&system);
    let _ = sheet.update(Message::Open(Section::Category(Category::Creativity)));
    let _ = sheet.update(Message::OpenSheet("org.inkscape.Inkscape".into()));
    let _ = sheet.update(Message::Choose(1));
    settle_sheet(&mut sheet, &system);
    pages.push(("sheet", sheet));
    for which in Theme::ALL {
        color::set_active(which);
        let theme = match which {
            Theme::Dark => "dark",
            Theme::Light => "light",
        };
        for (name, app) in &pages {
            capture(app, &format!("{name}-{theme}-1080p"), (1920.0, 1080.0));
            capture(app, &format!("{name}-{theme}-small"), (760.0, 520.0));
        }
    }
    color::set_active(Theme::Dark);
}
