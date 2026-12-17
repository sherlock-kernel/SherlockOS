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
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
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

/// What « Découvrir »'s task would do: the list and the modules read, their icons drawn.
pub(super) fn discovered(app: &mut App, system: &System) {
    let read = crate::discover::read(&system.paths);
    let _ = app.update(Message::DiscoverRead(Box::new(read)));
    settle(app);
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
    assert!(shows(&app, "Sur l'ordinateur"), "GIMP is");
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
fn discover_puts_forward_the_latest_and_the_modules() {
    let system = fixture::system("discover");
    let mut app = loaded(&system);
    discovered(&mut app, &system);
    let shelf = app.shelf.as_ref().unwrap();
    let ids = |indexes: &[usize]| -> Vec<String> {
        indexes
            .iter()
            .map(|&i| shelf.get(i).unwrap().id().to_owned())
            .collect()
    };
    // In featured.conf's order, the one the catalog lacks left out.
    assert_eq!(
        ids(&app.featured),
        [
            "org.gimp.GIMP",
            "com.spotify.Client",
            "org.mozilla.Thunderbird"
        ]
    );
    // Newest first; Zoom's release in 2099 is not one yet.
    assert_eq!(
        ids(&app.recent),
        [
            "org.signal.Signal",
            "md.obsidian.Obsidian",
            "org.blender.Blender"
        ]
    );
    assert!(shows(&app, "À LA UNE") && shows(&app, "NOUVELLES VERSIONS"));
    assert!(shows(&app, "LES MODULES DE SHERLOCKOS") && shows(&app, "Bureautique"));
    assert!(
        simulator(&app).find("WPS Office").is_err(),
        "an option, offered with its module"
    );
    assert!(shows(&app, "Ajouté"));
    let asked = clicked(&app, "Ajouter dans Control Room");
    assert!(matches!(asked[..], [Message::OpenModules]), "{asked:?}");
    // A card put forward opens its sheet.
    assert!(
        matches!(&clicked(&app, "Thunderbird")[..], [Message::OpenSheet(id)] if id == "org.mozilla.Thunderbird")
    );
    // Without its list nor sherlockos-update, only the latest and the categories.
    std::fs::remove_file(&system.paths.featured).unwrap();
    std::fs::remove_file(&system.paths.update).unwrap();
    discovered(&mut app, &system);
    assert!(app.featured.is_empty() && app.recent.len() == 3);
    assert!(simulator(&app).find("Bureautique").is_err());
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

/// What `sherlockos-update` left: three updates waiting, GIMP's among them; Spotify has a
/// new version on Flathub.
fn waiting_updates(system: &System) {
    let state = &system.paths.update_state;
    std::fs::create_dir_all(state.parent().unwrap()).unwrap();
    std::fs::write(
        state,
        "checked=2026-12-14T03:00:12Z\nresult=available\navailable=3\n",
    )
    .unwrap();
    std::fs::write(
        state.with_file_name("plan"),
        "gimp 3.0.6-1 3.0.8-1\nlibfoo 1.0-1 1.1-1\nvlc 3.0.21-1 3.0.22-1\n",
    )
    .unwrap();
    std::fs::write(system.dir.join("flathub-updates"), "com.spotify.Client\n").unwrap();
}

#[test]
fn updates_say_what_waits_and_stay_control_rooms() {
    let system = fixture::system("updates");
    waiting_updates(&system);
    let mut app = loaded(&system);
    let _ = app.update(Message::Open(Section::Updates));
    assert!(shows(&app, "Lecture de l'état des mises à jour…"));
    let read = crate::updates::read_updates(&system.paths, true);
    let _ = app.update(Message::UpdatesRead(Box::new(read)));
    assert!(shows(&app, "3 mises à jour attendent."));
    // GIMP is installed from Arch and in the plan; VLC is in the plan, not installed.
    assert!(shows(&app, "GIMP") && shows(&app, "3.0.6-1 → 3.0.8-1"));
    assert!(simulator(&app).find("VLC").is_err());
    assert!(shows(&app, "Spotify"), "Flathub's new version");
    assert!(shows(&app, "4"), "the count beside the section");
    assert!(matches!(
        clicked(&app, "Ouvrir Control Room")[..],
        [Message::OpenUpdates]
    ));
    let _ = app.update(Message::Started(false));
    assert!(shows(
        &app,
        "Control Room ne s'est pas ouvert. Réessaie dans un instant."
    ));
    // Offline, flatpak is not asked; Flathub's versions are said unknown.
    let log = system.dir.join("flatpak.log");
    let _ = std::fs::remove_file(&log);
    let offline = crate::updates::read_updates(&system.paths, false);
    assert!(!log.exists());
    let _ = app.update(Message::UpdatesRead(Box::new(offline)));
    assert!(shows(
        &app,
        "Flathub n'est pas joignable\u{a0}: ses nouvelles versions ne sont pas connues."
    ));
    std::fs::write(&system.paths.update_state, "result=up-to-date\n").unwrap();
    let read = crate::updates::read_updates(&system.paths, true);
    let _ = app.update(Message::UpdatesRead(Box::new(read)));
    assert!(shows(&app, "Le système est à jour."));
}

#[test]
fn installed_ones_by_their_source_each_with_its_button() {
    let system = fixture::system("installed");
    let mut app = loaded(&system);
    let _ = app.update(Message::Open(Section::Installed));
    settle(&mut app);
    assert!(shows(&app, "DEPUIS ARCH LINUX") && shows(&app, "DEPUIS FLATHUB"));
    assert!(shows(&app, "Thunderbird") && shows(&app, "Spotify") && shows(&app, "GIMP"));
    let removing = clicked(&app, "Retirer");
    assert!(
        matches!(&removing[..], [Message::RemoveApp(id)] if id == "org.gimp.GIMP"),
        "{removing:?}"
    );
    let _ = app.update(Message::RemoveApp("org.gimp.GIMP".into()));
    let sheet = app.sheet.as_ref().unwrap();
    assert_eq!(sheet.id, "org.gimp.GIMP");
    assert_eq!(sheet.action, crate::sheet::Action::Asked, "its plan asked");
}

#[test]
fn offline_the_sheets_stay_readable() {
    let system = fixture::system("offline");
    let mut app = loaded(&system);
    let _ = app.update(Message::Connectivity(false));
    assert!(shows(
        &app,
        "Hors ligne\u{a0}: les fiches restent lisibles, les captures d'écran et les installations \
         reviennent avec la connexion."
    ));
    let _ = app.update(Message::OpenSheet("org.gimp.GIMP".into()));
    settle_sheet(&mut app, &system);
    assert!(shows(
        &app,
        "Les captures d'écran reviennent avec la connexion."
    ));
    assert!(
        !system.dir.join("curl.log").exists(),
        "nothing asked of the network"
    );
    assert!(shows(
        &app,
        "GIMP est un éditeur d'images libre, pour retoucher des photos et dessiner."
    ));
    // Back online: the screenshots come.
    let _ = app.update(Message::Connectivity(true));
    settle_sheet(&mut app, &system);
    assert_eq!(app.sheet.as_ref().unwrap().shots.len(), 2);
}

#[test]
fn an_old_flathub_catalog_says_its_age_and_is_refreshed() {
    let system = fixture::system("old");
    let catalog = system
        .locations
        .root
        .join("var/lib/flatpak/appstream/flathub/x86_64/active/appstream.xml.gz");
    let touched = std::process::Command::new("touch")
        .args(["-d", "10 days ago"])
        .arg(&catalog)
        .status()
        .unwrap();
    assert!(touched.success());
    let app = loaded(&system);
    assert!(shows(
        &app,
        "Le catalogue de Flathub a 10 jours\u{a0}: il se met à jour avec le système, ou à \
         l'ouverture de Supplies quand l'ordinateur est en ligne."
    ));
    assert!(crate::updates::older_than(
        app.shelf.as_ref().unwrap().flathub_updated,
        crate::app::REFRESH_AFTER
    ));
    assert!(crate::updates::refresh_flathub(&system.paths));
    let log = std::fs::read_to_string(system.dir.join("flatpak.log")).unwrap();
    assert_eq!(log.trim(), "update --appstream --system flathub");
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

/// A page that takes the place of another arrives as every page of the desktop (lot UX-02,
/// `motion::Appear::PAGE`): it rises into place while it fades in, frames coming until it is
/// there. The same section asked again does not arrive again; a sheet opened or closed does.
#[test]
fn a_page_arrives_and_only_when_it_changes() {
    use sherlock_ui::motion::{self, Appear, Pose};
    use std::time::Duration;
    motion::set_thread_still(Some(false));
    let system = fixture::system("page-motion");
    let mut app = loaded(&system);
    // The first page is there with the window.
    assert_eq!(app.page_pose(), Pose::REST);
    assert!(!app.animating());

    let _ = app.update(Message::Open(Section::Installed));
    let first = app.page_pose();
    assert_eq!((first.opacity, first.offset), (0.0, Appear::PAGE.rise));
    assert!(app.animating(), "frames while it arrives");
    // What it holds is there from the first frame, to be read and clicked.
    assert!(shows(&app, "Installées"));
    let start = app.now;
    let _ = app.update(Message::Frame(start + Appear::PAGE.enter / 2));
    let half = app.page_pose();
    assert!(half.opacity > 0.5 && half.opacity < 1.0, "{half:?}");
    assert!(half.offset > 0.0 && half.offset < Appear::PAGE.rise);
    let _ = app.update(Message::Frame(start + Appear::PAGE.enter));
    assert_eq!(app.page_pose(), Pose::REST);
    assert!(!app.animating(), "no frame once it is in place");

    // The same section again: nothing moves.
    let _ = app.update(Message::Open(Section::Installed));
    assert_eq!(app.page_pose(), Pose::REST);
    // A sheet takes the page's place, and gives it back.
    let id = app.shelf.as_ref().unwrap().get(0).unwrap().id().to_owned();
    let _ = app.update(Message::OpenSheet(id));
    assert!(app.sheet.is_some());
    assert_eq!(app.page_pose().opacity, 0.0);
    let _ = app.update(Message::Frame(app.now + Duration::from_secs(1)));
    assert_eq!(app.page_pose(), Pose::REST);
    let _ = app.update(Message::CloseSheet);
    assert_eq!(app.page_pose().opacity, 0.0);
    // Closing what is not open moves nothing.
    let _ = app.update(Message::Frame(app.now + Duration::from_secs(1)));
    let _ = app.update(Message::CloseSheet);
    assert_eq!(app.page_pose(), Pose::REST);

    // « Réduire les animations »: the page is there at once, and no frame is asked.
    motion::set_thread_still(Some(true));
    let _ = app.update(Message::Open(Section::Discover));
    assert_eq!(app.page_pose(), Pose::REST);
    let _ = app.update(Message::Frame(app.now));
    assert!(!app.animating());
    motion::set_thread_still(None);
}

/// A key pressed, with `modifiers` held.
fn pressed(
    key: iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> iced::keyboard::Event {
    use iced::keyboard::{self, key};
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

/// The keyboard (lot UX-09): Escape goes back one thing at a time, Ctrl + F goes to the
/// search, Tab moves the focus; a letter typed is the field's.
#[test]
fn escape_goes_back_and_ctrl_f_goes_to_the_search() {
    use iced::keyboard::key::Named;
    use iced::keyboard::{Key, Modifiers};
    use sherlock_ui::focus::Direction;
    let none = Modifiers::empty();
    let escape = key(pressed(Key::Named(Named::Escape), none));
    assert!(matches!(escape, Some(Message::Back)));
    let find = key(pressed(Key::Character("f".into()), Modifiers::CTRL));
    assert!(matches!(find, Some(Message::FocusSearch)));
    assert!(key(pressed(Key::Character("f".into()), none)).is_none());
    let tab = key(pressed(Key::Named(Named::Tab), none));
    assert!(matches!(tab, Some(Message::Focus(Direction::Next))));
    let back = key(pressed(Key::Named(Named::Tab), Modifiers::SHIFT));
    assert!(matches!(back, Some(Message::Focus(Direction::Previous))));

    sherlock_ui::motion::set_thread_still(Some(true));
    let system = fixture::system("keyboard");
    let mut app = loaded(&system);
    // Nothing open: Escape does nothing.
    let _ = app.update(Message::Back);
    assert_eq!(app.section, Section::Discover);

    // A search: Escape ends it, the section's page back.
    let _ = app.update(Message::Open(Section::Installed));
    let _ = app.update(Message::Search("gimp".into()));
    assert!(app.searching());
    let _ = app.update(Message::Back);
    assert!(!app.searching());
    assert_eq!(app.section, Section::Installed);
    assert!(shows(&app, "Installées"));

    // A sheet with its plan asked: Escape folds the plan first, then closes the sheet.
    let id = app.shelf.as_ref().unwrap().get(0).unwrap().id().to_owned();
    let _ = app.update(Message::OpenSheet(id));
    app.sheet.as_mut().unwrap().action = crate::sheet::Action::Asked;
    let _ = app.update(Message::Back);
    let sheet = app.sheet.as_ref().expect("the sheet stays");
    assert!(matches!(sheet.action, crate::sheet::Action::Idle));
    let _ = app.update(Message::Back);
    assert!(app.sheet.is_none());
    // And the search under a sheet survives the sheet: one thing at a time.
    let _ = app.update(Message::Search("gimp".into()));
    let id = app.shelf.as_ref().unwrap().get(0).unwrap().id().to_owned();
    let _ = app.update(Message::OpenSheet(id));
    let _ = app.update(Message::Back);
    assert!(app.sheet.is_none() && app.searching());
    sherlock_ui::motion::set_thread_still(None);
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
    sherlock_ui::motion::set_thread_still(Some(true));
    let system = fixture::system("captures");
    let mut pages: Vec<(&str, App)> = vec![("loading", loading(&system))];
    let mut discover = loaded(&system);
    discovered(&mut discover, &system);
    pages.push(("discover", discover));
    let mut category = loaded(&system);
    let _ = category.update(Message::Open(Section::Category(Category::Internet)));
    settle(&mut category);
    pages.push(("category", category));
    let mut search = loaded(&system);
    let _ = search.update(Message::Search("musique".into()));
    settle(&mut search);
    pages.push(("search", search));
    waiting_updates(&system);
    let mut updates = loaded(&system);
    let _ = updates.update(Message::Open(Section::Updates));
    let read = crate::updates::read_updates(&system.paths, true);
    let _ = updates.update(Message::UpdatesRead(Box::new(read)));
    pages.push(("updates", updates));
    let mut installed = loaded(&system);
    let _ = installed.update(Message::Open(Section::Installed));
    settle(&mut installed);
    pages.push(("installed", installed));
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
