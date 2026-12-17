//! « Réseau », the saved networks apart (lot UX-30), on what NetworkManager would give: the
//! networks around in their parts, and « Réseaux enregistrés », every saved one whether it
//! is around or not, opened on its settings; a password shown only once it was read, hidden
//! again by itself; « Oublier ce réseau » asked first. Nothing reaches the machine's
//! NetworkManager: the tasks the page returns are never run.
//! Captures: `network-saved-wide-{dark,light}`, `network-saved-narrow-dark`.

use system_services::network::{Network, Security, Wifi, arranged};
use system_services::saved_wifi::{Saved, ordered};
use system_services::secret::Secret;

use super::*;
use crate::pages::network::{Change, SHOWN_FOR};

fn around(ssid: &str, strength: u8, security: Security, saved: bool, active: bool) -> Network {
    Network {
        ssid: ssid.to_owned(),
        strength,
        security,
        active,
        saved,
        path: format!("/ap/{ssid}"),
    }
}

fn kept(ssid: &str, priority: i32, used: u64, password: bool) -> Saved {
    Saved {
        path: format!("/c/{ssid}"),
        ssid: ssid.to_owned(),
        auto: true,
        priority,
        metered: false,
        used,
        password,
    }
}

/// A home, an office out of reach, a phone's shared connection, a station's open network.
fn machine() -> (Wifi, Vec<Saved>) {
    let wifi = Wifi {
        enabled: true,
        hardware_off: false,
        device: Some(String::from("/dev/1")),
        networks: arranged(vec![
            around("Gare SNCF", 92, Security::Open, true, false),
            around("Livebox-4F2A", 55, Security::Psk, false, false),
            around("Maison", 80, Security::Psk, true, true),
            around("eduroam", 40, Security::Other, false, false),
        ]),
    };
    let mut phone = kept("Téléphone de Camille", 0, 300, true);
    phone.metered = true;
    let mut station = kept("Gare SNCF", 0, 200, false);
    station.auto = false;
    let saved = ordered(vec![
        station,
        kept("Travail", 5, 100, true),
        kept("Maison", 0, 900, true),
        phone,
    ]);
    (wifi, saved)
}

fn page(name: &str) -> (TempDir, App) {
    let (tmp, mut app) = bench(name, Vec::new());
    let _ = app.update(Message::Go(Page::Network));
    let (wifi, saved) = machine();
    let _ = app.update(Message::Network(Change::Read(Ok(wifi))));
    let _ = app.update(Message::Network(Change::Saved(Ok(saved))));
    app.settle();
    (tmp, app)
}

/// Where `text` is laid out on the page, shown or kept for a scroll.
fn top(ui: &mut Simulator<'_, Message>, text: &str) -> f32 {
    let found = ui
        .find(text)
        .unwrap_or_else(|_| panic!("{text} is missing"));
    found.bounds().y
}

#[test]
fn the_saved_networks_are_apart_around_and_all_listed() {
    let _theme = in_theme(Theme::Dark);
    let (_tmp, app) = page("network-saved");
    let mut ui = simulator(&app, SIZES[0].0);
    // Around: the one in use, then the saved ones, then the others by signal.
    let order = [
        "RÉSEAUX CONNUS",
        "AUTRES RÉSEAUX",
        "Livebox-4F2A",
        "eduroam",
        "Réseaux enregistrés",
        "Travail",
        "Téléphone de Camille",
    ];
    let tops: Vec<f32> = order.iter().map(|text| top(&mut ui, text)).collect();
    assert!(
        tops.windows(2).all(|pair| pair[0] < pair[1]),
        "{order:?} at {tops:?}"
    );
    // A saved network out of reach is in « Réseaux enregistrés » only, and says so; the
    // ones around say it too.
    assert!(ui.find("Hors de portée").is_ok());
    assert!(ui.find("À portée").is_ok());
    // Nothing is open: no setting shows.
    assert!(ui.find("Rejoindre automatiquement").is_err());
}

/// Lot UX-33b: the network in use shows its address without its prefix, its router and its
/// hardware address, each with a button that copies it; none while the Wi-Fi is off.
#[test]
fn the_network_in_use_shows_its_addresses_to_copy() {
    use system_services::network::Details;
    let _theme = in_theme(Theme::Dark);
    let (_tmp, mut app) = page("network-details");
    let details = Details {
        address: Some(String::from("192.168.1.20/24")),
        gateway: Some(String::from("192.168.1.1")),
        frequency: Some(5180),
        hardware: Some(String::from("3C:22:FB:0A:11:9E")),
    };
    let _ = app.update(Message::Network(Change::Details(Ok(details))));
    {
        let mut ui = simulator(&app, SIZES[0].0);
        for text in [
            "Adresse IP",
            "192.168.1.20",
            "Routeur",
            "192.168.1.1",
            "Adresse MAC",
            "3C:22:FB:0A:11:9E",
        ] {
            assert!(ui.find(text).is_ok(), "{text} is missing");
        }
        assert!(
            ui.find("192.168.1.20/24").is_err(),
            "the prefix is not copied"
        );
    }
    // The Wi-Fi off: connected to nothing, no address.
    let (mut wifi, _) = machine();
    wifi.enabled = false;
    let _ = app.update(Message::Network(Change::Read(Ok(wifi))));
    let mut ui = simulator(&app, SIZES[0].0);
    assert!(ui.find("Adresse IP").is_err());
}

/// Lot UX-12c: the networks read as the page opens are there whole; one that goes out of
/// reach folds where it was, without a label of its own; one that comes in reach opens its
/// place. With « Réduire les animations », a network is there or not at once.
#[test]
fn a_network_out_of_reach_folds_and_one_in_reach_arrives() {
    use sherlock_ui::motion::set_thread_still;
    let _theme = in_theme(Theme::Dark);
    set_thread_still(Some(false));
    let (_tmp, mut app) = page("network-rows");
    assert!(
        !app.network.around.moving(app.now()),
        "the list opens whole"
    );
    let (mut wifi, _) = machine();
    wifi.networks.retain(|n| n.ssid != "eduroam");
    wifi.networks
        .push(around("Bbox-77", 30, Security::Psk, false, false));
    wifi.networks = arranged(wifi.networks);
    let _ = app.update(Message::Network(Change::Read(Ok(wifi.clone()))));
    let now = app.now();
    assert!(app.network.around.moving(now));
    let drawn = app
        .network
        .around
        .drawn(wifi.networks.iter().map(|n| (&n.path, n)), now);
    let moving: Vec<(&str, bool)> = drawn
        .iter()
        .filter(|r| !r.at_rest())
        .map(|r| (r.value.ssid.as_str(), r.leaving))
        .collect();
    assert_eq!(moving, [("eduroam", true), ("Bbox-77", false)]);
    app.settle();
    assert!(!app.network.around.moving(app.now()));
    // Still: nothing kept.
    set_thread_still(Some(true));
    wifi.networks.retain(|n| n.ssid != "Bbox-77");
    let _ = app.update(Message::Network(Change::Read(Ok(wifi))));
    assert!(!app.network.around.moving(app.now()));
    set_thread_still(None);
}

#[test]
fn a_saved_network_opens_on_its_settings_and_asks_before_it_is_forgotten() {
    let _theme = in_theme(Theme::Dark);
    let (_tmp, mut app) = page("network-settings");
    let open = |app: &mut App, ssid: &str| {
        let _ = app.update(Message::Network(Change::Open(format!("/c/{ssid}"))));
    };
    open(&mut app, "Travail");
    {
        let mut ui = simulator(&app, SIZES[0].0);
        for text in [
            "Rejoindre automatiquement",
            "Connexion limitée",
            "Mot de passe",
            "Afficher",
            "Oublier ce réseau",
        ] {
            assert!(ui.find(text).is_ok(), "{text} is missing");
        }
    }
    // An open network keeps no password: nothing to show.
    open(&mut app, "Gare SNCF");
    {
        let mut ui = simulator(&app, SIZES[0].0);
        assert!(ui.find("Rejoindre automatiquement").is_ok());
        assert!(ui.find("Afficher").is_err());
    }
    // Its settings arrive as a row of a list does, frames asked for until they are in place;
    // with « Réduire les animations » they are there at once.
    use sherlock_ui::motion::{Appear, set_thread_still};
    let at = app.network.opened_at.expect("the settings arrive");
    set_thread_still(Some(false));
    assert!(app.network.arriving(at));
    assert!(!app.network.arriving(at + Appear::ROW.enter));
    set_thread_still(Some(true));
    assert!(!app.network.arriving(at));
    set_thread_still(None);
    // Opened again, it closes.
    open(&mut app, "Gare SNCF");
    assert!(app.network.opened.is_none() && app.network.opened_at.is_none());

    // « Oublier ce réseau » asks first; « Annuler » forgets nothing.
    open(&mut app, "Travail");
    let _ = app.update(Message::Network(Change::AskForget(String::from(
        "/c/Travail",
    ))));
    {
        let mut ui = simulator(&app, SIZES[0].0);
        assert!(
            ui.find("Oublier Travail\u{a0}? Tu devras saisir à nouveau son mot de passe.")
                .is_ok()
        );
        assert!(ui.find("Annuler").is_ok());
        // The question takes the place of the button.
        assert!(ui.find("Oublier ce réseau").is_err());
    }
    let _ = app.update(Message::Network(Change::ConfirmForget(false)));
    assert!(app.network.forgetting.is_none() && !app.network.busy);
    // Confirmed: the page waits for NetworkManager, then reads the list again.
    let _ = app.update(Message::Network(Change::AskForget(String::from(
        "/c/Travail",
    ))));
    let _ = app.update(Message::Network(Change::ConfirmForget(true)));
    assert!(app.network.busy && app.network.forgetting.is_none());
    let _ = app.update(Message::Network(Change::Changed(
        String::from("/c/Travail"),
        Ok(()),
    )));
    assert!(!app.network.busy);
    // The list read again without it: what was open on it is closed.
    let (_, saved) = machine();
    let left: Vec<Saved> = saved.into_iter().filter(|s| s.ssid != "Travail").collect();
    let _ = app.update(Message::Network(Change::Saved(Ok(left))));
    assert!(app.network.opened.is_none());
    let mut ui = simulator(&app, SIZES[0].0);
    assert!(ui.find("Travail").is_err());
}

#[test]
fn a_password_shows_only_once_read_and_does_not_stay() {
    let _theme = in_theme(Theme::Dark);
    let (_tmp, mut app) = page("network-password");
    let home = String::from("/c/Maison");
    let typed = "correct horse battery";
    let _ = app.update(Message::Network(Change::Open(home.clone())));
    // Asked: nothing shows while polkit's sheet is up.
    let _ = app.update(Message::Network(Change::ShowPassword(home.clone())));
    assert!(app.network.busy && app.network.shown.is_none());
    // Refused, or given up: said, and nothing shown.
    let refused = Err(system_services::Problem::Refused(String::from("no")));
    let _ = app.update(Message::Network(Change::PasswordRead(
        home.clone(),
        refused,
    )));
    assert!(app.network.shown.is_none() && !app.network.busy);
    {
        let mut ui = simulator(&app, SIZES[0].0);
        assert!(ui.find("Le mot de passe n'a pas été affiché.").is_ok());
        assert!(ui.find(typed).is_err());
    }
    // Allowed: the password, and « Masquer ». It is never in what a log would print.
    let read = Change::PasswordRead(home.clone(), Ok(Some(Secret::new(typed.to_owned()))));
    assert!(!format!("{read:?}").contains(typed));
    let _ = app.update(Message::Network(read));
    assert!(!format!("{:?}", app.network).contains(typed));
    {
        let mut ui = simulator(&app, SIZES[0].0);
        assert!(ui.find(typed).is_ok() && ui.find("Masquer").is_ok());
        assert!(ui.find("Afficher").is_err());
    }
    // A minute of readings later it is hidden again.
    for _ in 0..SHOWN_FOR - 1 {
        let _ = app.update(Message::Network(Change::Tick));
        assert!(app.network.shown.is_some());
    }
    let _ = app.update(Message::Network(Change::Tick));
    assert!(app.network.shown.is_none());
    // Shown again, then another network opened, or the page left and opened again: hidden.
    let show = || Change::PasswordRead(home.clone(), Ok(Some(Secret::new(typed.to_owned()))));
    let _ = app.update(Message::Network(show()));
    let _ = app.update(Message::Network(Change::Open(String::from("/c/Travail"))));
    assert!(app.network.shown.is_none());
    let _ = app.update(Message::Network(Change::Open(home.clone())));
    let _ = app.update(Message::Network(show()));
    assert!(app.network.shown.is_some());
    let _ = app.update(Message::Go(Page::Sound));
    assert!(app.network.shown.is_none());
    let _ = app.update(Message::Go(Page::Network));
    // A password that comes for a network closed meanwhile is not shown.
    let _ = app.update(Message::Network(Change::Open(String::from("/c/Travail"))));
    let _ = app.update(Message::Network(show()));
    assert!(app.network.shown.is_none());
    // No password kept: said.
    let none = Change::PasswordRead(String::from("/c/Travail"), Ok(None));
    let _ = app.update(Message::Network(none));
    let mut ui = simulator(&app, SIZES[0].0);
    assert!(
        ui.find("Aucun mot de passe n'est enregistré pour ce réseau.")
            .is_ok()
    );
}

#[test]
fn a_change_that_fails_is_said_under_its_network() {
    let _theme = in_theme(Theme::Dark);
    let (_tmp, mut app) = page("network-failed");
    let home = String::from("/c/Maison");
    let _ = app.update(Message::Network(Change::Open(home.clone())));
    let _ = app.update(Message::Network(Change::Auto(home.clone(), false)));
    assert!(app.network.busy);
    let refused = Err(system_services::Problem::Refused(String::from("polkit")));
    let _ = app.update(Message::Network(Change::Changed(home.clone(), refused)));
    assert!(!app.network.busy);
    {
        let mut ui = simulator(&app, SIZES[0].0);
        assert!(
            ui.find("Modification refusée. Demande à un administrateur de l'ordinateur.")
                .is_ok()
        );
    }
    // The saved networks that cannot be read: no card, the rest of the page stays.
    let failed = Err(system_services::Problem::Absent(String::from("settings")));
    let _ = app.update(Message::Network(Change::Saved(failed)));
    let mut ui = simulator(&app, SIZES[0].0);
    assert!(ui.find("Réseaux enregistrés").is_err());
    assert!(ui.find("AUTRES RÉSEAUX").is_ok());
}

#[test]
fn captures_of_the_saved_networks() {
    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = in_theme(which);
        let (_tmp, mut app) = page("network-captures");
        // The office's network, out of reach and first of the list, opened on its settings
        // with its password shown.
        let office = String::from("/c/Travail");
        let _ = app.update(Message::Network(Change::Open(office.clone())));
        let password = Secret::new(String::from("vacances-2026"));
        let shown = Change::PasswordRead(office, Ok(Some(password)));
        let _ = app.update(Message::Network(shown));
        app.settle();
        for &(size, size_name) in &SIZES {
            if which == Theme::Light && size_name == "narrow" {
                continue;
            }
            let path = capture(
                &app,
                &format!("network-saved-{size_name}-{theme_name}"),
                size,
            );
            assert!(path.exists(), "{}", path.display());
        }
    }
}
