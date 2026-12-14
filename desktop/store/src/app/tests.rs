//! Supplies' window on the system of `crate::fixture`, never the machine's catalogs: the
//! sections, the search, the cards and their marks, « Mises à jour ». Captures:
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

fn simulator(app: &App) -> Simulator<'_, Message> {
    Simulator::with_size(settings(), look::WINDOW, app.view())
}

fn shows(app: &App, text: &str) -> bool {
    simulator(app).find(text).is_ok()
}

/// Supplies before its catalog is there, on the system of the test.
fn loading(system: &System) -> App {
    App::new(system.locations.clone(), Some(system.lookup.clone())).0
}

/// Supplies with the catalog of the test loaded, as its task does, and the icons of the cards
/// shown drawn.
fn loaded(system: &System) -> App {
    let mut app = loading(system);
    let catalog = load_catalog(&system.locations, &Bounds::default(), "fr_FR.UTF-8");
    let _ = app.update(Message::Loaded(Box::new(Shelf::new(catalog))));
    app
}

/// What the tasks would do: the icons of the cards shown, drawn now.
fn settle(app: &mut App) {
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

fn clicked(app: &App, label: &str) -> Vec<Message> {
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

/// Writes the window's capture to `target/tmp/store-<name>-tiny-skia.png`.
fn capture(app: &App, name: &str, size: (f32, f32)) {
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
