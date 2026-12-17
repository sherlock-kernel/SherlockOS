use super::options::Action;
use super::*;
use games::source::{Capabilities, Error, Health, Install, LastPlayed, Launch, Listed, Played};

/// A source of games of its own: what a test gives it, nothing read from the machine.
#[derive(Debug, Default)]
pub struct Fake {
    pub games: Vec<Listed>,
    pub downloads: Vec<(Id, Progress)>,
    pub health: Health,
    /// Opens a game's page in the launcher (« Ouvrir dans Steam », « Reprendre »).
    pub page: bool,
}

impl Source for Fake {
    fn key(&self) -> &'static str {
        "steam"
    }

    fn name(&self) -> &'static str {
        "Steam"
    }

    fn launcher(&self) -> Option<Launch> {
        Some(Launch {
            program: "/bin/true".into(),
            args: Vec::new(),
        })
    }

    fn install(&self) -> Install {
        Install::Native
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            owned: true,
            install: true,
            uninstall: true,
            relocate: true,
            verify: true,
            compat_tools: true,
            repair_prefix: true,
            launch: true,
            logs: true,
        }
    }

    fn games(&self) -> Vec<Listed> {
        self.games.clone()
    }

    fn downloads(&self) -> Vec<(Id, Progress)> {
        self.downloads.clone()
    }

    fn health(&self) -> Health {
        self.health
    }

    fn launch(&self, _id: &Id) -> Result<Launch, Error> {
        Err(Error::Missing("launcher"))
    }

    fn open_in_launcher(&self, id: &Id) -> Option<Launch> {
        self.page.then(|| Launch {
            program: "/bin/true".into(),
            args: vec![format!("steam://nav/games/details/{}", id.as_str())],
        })
    }
}

/// A second launcher, without games of its own here: « Lanceurs » shows it on the home.
#[derive(Debug, Default)]
pub struct Other;

impl Source for Other {
    fn key(&self) -> &'static str {
        "lutris"
    }

    fn name(&self) -> &'static str {
        "Lutris"
    }

    fn launcher(&self) -> Option<Launch> {
        Some(Launch {
            program: "/bin/true".into(),
            args: Vec::new(),
        })
    }

    fn install(&self) -> Install {
        Install::Native
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    fn games(&self) -> Vec<Listed> {
        Vec::new()
    }

    fn launch(&self, _id: &Id) -> Result<Launch, Error> {
        Err(Error::Missing("launcher"))
    }
}

pub fn id(n: u32) -> Id {
    games::source::steam::id(n)
}

pub fn listed(n: u32, name: &str, installed: bool, last_played: u64) -> Listed {
    Listed {
        id: id(n),
        name: name.into(),
        installed,
        size: Some(12_400_000_000),
        last_played: (last_played > 0).then_some(LastPlayed::Seconds(last_played)),
        playtime: (last_played > 0).then_some(Played::Minutes(600 + u64::from(n))),
        install: Install::Native,
    }
}

/// An interface on a library of 12 games: four installed and played, one downloading, the
/// rest owned only.
pub fn app() -> App {
    let games: Vec<Listed> = (1..=12)
        .map(|i| {
            listed(
                i,
                &format!("Jeu {i}"),
                i <= 4,
                if i <= 4 {
                    1_795_000_000 - u64::from(i)
                } else {
                    0
                },
            )
        })
        .collect();
    let downloading = (
        id(5),
        Progress {
            status: Status::Downloading,
            done: 25,
            total: 100,
        },
    );
    let fake = Fake {
        games: games.clone(),
        downloads: vec![downloading.clone()],
        ..Fake::default()
    };
    let mut app = App::with_sources(Arc::new(vec![Box::new(fake)]), false);
    let mut full = Full {
        games,
        signed_in: true,
        ..Full::default()
    };
    full.capabilities
        .insert("steam".into(), Fake::default().capabilities());
    let _ = app.loaded(full);
    app.quick = Quick {
        downloads: vec![downloading],
        running: None,
        signed_in: true,
        health: Vec::new(),
        online: None,
        starting: None,
        stamp: None,
    };
    app
}

/// Lot J-37: three sections; the header is not in the focus path, « Jouer » comes first.
#[test]
fn lays_the_home_out_as_the_board() {
    let mut app = app();
    assert_eq!(app.screen, Screen::Tab(Tab::Home));
    let targets = app.targets();
    assert_eq!(targets[0], [Target::Play(id(1)), Target::Options(id(1))]);
    assert_eq!(app.grid_start(), 1);
    assert_eq!(
        targets[1],
        [
            Target::Open(id(2)),
            Target::Open(id(3)),
            Target::Open(id(4))
        ],
        "« Récents » without the hero's game"
    );
    assert_eq!(
        targets.len(),
        2,
        "no favorite yet, Steam alone: no « Lanceurs »"
    );
    assert_eq!(app.focused(), Some(Target::Play(id(1))));
    app.favorites = vec![id(7), id(2)];
    let shelves: Vec<Tr> = app.shelves().iter().map(|(name, _)| *name).collect();
    assert_eq!(shelves, [t::RECENT, t::FAVORITES]);
    assert_eq!(
        app.targets()[2],
        [Target::Open(id(2)), Target::Open(id(7))],
        "in the library's order"
    );
}

#[test]
fn the_controller_walks_the_shelves_and_opens_a_game() {
    let mut app = app();
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert_eq!(app.focused(), Some(Target::Open(id(3))));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(app.screen, Screen::Game(id(3)));
    assert_eq!(app.focused(), Some(Target::Play(id(3))), "its main action");
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.screen, Screen::Tab(Tab::Home));
    assert_eq!(
        app.focused(),
        Some(Target::Open(id(3))),
        "the focus comes back where it was"
    );
    // The library's grid: a download, pause and cancel on its page.
    let _ = app.update(Message::Press(Press::Next));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    for _ in 0..4 {
        let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    }
    assert_eq!(app.focused(), Some(Target::Open(id(5))));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(
        app.targets()[0],
        [Target::CancelDownload(id(5))],
        "no « Mettre en pause »: Steam's own pause has no address"
    );
    // The library read again in another order meanwhile (the game played since, first in the
    // order of the last played): the same cover found where it went.
    app.full.games[4].last_played = Some(LastPlayed::Seconds(1_900_000_000));
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    assert_eq!(app.focused(), Some(Target::Open(id(5))));
    assert_eq!(app.focus, Focus::at(1, 0));
}

#[test]
fn installer_opens_our_sheet_before_steam() {
    let mut app = app();
    let _ = app.update(Message::Activate(Target::Open(id(9))));
    assert_eq!(
        app.targets()[0],
        [
            Target::Install(id(9)),
            Target::Options(id(9)),
            Target::Favorite(id(9))
        ]
    );
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(app.sheet, Some(Sheet::Install));
    assert_eq!(app.targets(), [vec![Target::Confirm], vec![Target::Back]]);
    assert_eq!(app.focused(), Some(Target::Confirm));
    // Confirmed while a change is under way: kept until the launcher is free, cancellable.
    app.busy = Some(Busy {
        label: String::new(),
        bytes: None,
    });
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(app.sheet, None);
    assert!(app.queued(&id(9)));
    assert_eq!(
        app.targets()[0],
        [Target::Tab(Tab::Downloads), Target::CancelDownload(id(9))]
    );
    // B closes the sheet and installs nothing.
    let _ = app.update(Message::Activate(Target::Open(id(10))));
    let _ = app.update(Message::Activate(Target::Install(id(10))));
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.sheet, None);
    assert!(!app.queued(&id(10)));
}

fn library(free: u64) -> Library {
    Library {
        path: PathBuf::from("/games"),
        label: None,
        space: Some(games::source::Space {
            free,
            total: 1_000_000_000_000,
        }),
    }
}

/// Issue #897: with one library and room, confirming in our sheet asks the compositor to
/// answer Steam's dialog unseen, and says how it went; otherwise Steam's dialog shows.
#[test]
fn an_install_confirmed_in_our_sheet_is_asked_for_unseen() {
    use install::{Answer, Choice, read_answer};
    let dir = std::env::temp_dir().join(format!("games-install-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mark = dir.join(install::INSTALL_MARK);
    let confirm = |app: &mut App, game: u32| {
        app.busy = None;
        let _ = app.update(Message::Activate(Target::Install(id(game))));
        let _ = app.update(Message::Activate(Target::Confirm));
    };
    let refreshed = |app: &mut App| {
        let quick = app.quick.clone();
        let _ = app.refreshed(quick);
    };

    let mut app = app();
    app.install_mark = Some(mark.clone());
    app.full.libraries = vec![library(400_000_000_000)];
    assert_eq!(app.install_choice(&id(9)), Choice::Unseen);
    confirm(&mut app, 9);
    assert_eq!(std::fs::read_to_string(&mark).unwrap(), "ask 9\n");
    assert_eq!(read_answer(&mark, 9), Some(Answer::Waiting));
    refreshed(&mut app);
    assert!(app.install_asked.is_some(), "waits for the compositor");
    // The compositor pressed Steam's button: said once Steam's manifests show the download.
    std::fs::write(&mark, "accepted 9\n").unwrap();
    refreshed(&mut app);
    assert!(app.install_asked.is_some(), "waits for Steam's manifest");
    let queued = Progress {
        status: Status::Queued,
        done: 0,
        total: 0,
    };
    app.quick.downloads.push((id(9), queued));
    refreshed(&mut app);
    assert_eq!(app.notice.as_deref(), Some(t::INSTALL_STARTED.get()));
    assert_eq!(app.install_asked, None);
    assert!(!mark.exists());

    // The dialog did not close: it shows, and we say why.
    confirm(&mut app, 10);
    std::fs::write(&mark, "shown 10\n").unwrap();
    refreshed(&mut app);
    assert_eq!(app.notice.as_deref(), Some(t::INSTALL_SHOWN.get()));
    // No answer at all, or another game's: said once late.
    confirm(&mut app, 11);
    std::fs::write(&mark, "accepted 10\n").unwrap();
    refreshed(&mut app);
    assert!(app.install_asked.is_some());
    app.install_asked = Some((11, Instant::now() - install::ANSWER_WAIT));
    refreshed(&mut app);
    assert_eq!(app.notice.as_deref(), Some(t::INSTALL_NO_ANSWER.get()));

    // Not enough room, or several libraries: Steam's dialog shows, no request.
    for libraries in [
        vec![library(3_000_000_000)],
        vec![library(400_000_000_000), library(900_000_000_000)],
    ] {
        app.full.libraries = libraries;
        assert_ne!(app.install_choice(&id(12)), Choice::Unseen);
        confirm(&mut app, 12);
        assert!(!mark.exists(), "a request for Steam's dialog to choose");
        assert_eq!(app.install_asked, None);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Issue #913: a download Steam paused (or left without its manifest, read as paused) offers
/// « Reprendre », which asks the compositor to press Steam's « Resume » unseen; what is said
/// follows its answer and Steam's manifest.
#[test]
fn a_paused_download_is_taken_up_again_in_steam_unseen() {
    let dir = std::env::temp_dir().join(format!("games-resume-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mark = dir.join(install::INSTALL_MARK);
    let paused = |status| Progress {
        status,
        done: 59,
        total: 63,
    };
    let games = vec![listed(6, "Jeu 6", false, 0), listed(7, "Jeu 7", false, 0)];
    let fake = Fake {
        games: games.clone(),
        page: true,
        ..Fake::default()
    };
    let mut app = App::with_sources(Arc::new(vec![Box::new(fake)]), false);
    let mut full = Full {
        games,
        signed_in: true,
        ..Full::default()
    };
    full.capabilities
        .insert("steam".into(), Fake::default().capabilities());
    let _ = app.loaded(full);
    app.quick.signed_in = true;
    app.quick.downloads = vec![(id(6), paused(Status::Paused))];
    app.install_mark = Some(mark.clone());
    let refreshed = |app: &mut App| {
        let quick = app.quick.clone();
        let _ = app.refreshed(quick);
    };

    let _ = app.update(Message::Activate(Target::Open(id(6))));
    assert_eq!(
        app.targets()[0],
        [Target::ResumeIn(id(6)), Target::CancelDownload(id(6))]
    );
    let _ = app.update(Message::Activate(Target::ResumeIn(id(6))));
    assert_eq!(std::fs::read_to_string(&mark).unwrap(), "resume 6\n");
    assert_eq!(app.notice.as_deref(), Some(t::RESUME_STARTING.get()));
    // Pressed, but Steam's manifest still says paused: nothing said yet.
    std::fs::write(&mark, "accepted 6\n").unwrap();
    refreshed(&mut app);
    assert_eq!(app.notice.as_deref(), Some(t::RESUME_STARTING.get()));
    app.quick.downloads = vec![(id(6), paused(Status::Downloading))];
    refreshed(&mut app);
    assert_eq!(app.notice.as_deref(), Some(t::RESUME_STARTED.get()));
    assert!(!mark.exists());

    // Pressed, and the manifest never moves: said so, not « repris ».
    app.quick.downloads = vec![(id(6), paused(Status::Paused))];
    let _ = app.update(Message::Activate(Target::ResumeIn(id(6))));
    std::fs::write(&mark, "accepted 6\n").unwrap();
    refreshed(&mut app);
    app.install_accepted = Some(Instant::now() - install::DOWNLOAD_WAIT);
    refreshed(&mut app);
    assert_eq!(app.notice.as_deref(), Some(t::INSTALL_NOT_STARTED.get()));

    // Steam's page shown to the player; no window of Steam at all.
    let _ = app.update(Message::Activate(Target::ResumeIn(id(6))));
    std::fs::write(&mark, "shown 6\n").unwrap();
    refreshed(&mut app);
    assert_eq!(app.notice.as_deref(), Some(t::RESUME_SHOWN.get()));
    let _ = app.update(Message::Activate(Target::ResumeIn(id(6))));
    std::fs::write(&mark, "missed 6\n").unwrap();
    refreshed(&mut app);
    assert_eq!(app.notice.as_deref(), Some(t::INSTALL_NO_ANSWER.get()));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_installed_game_offers_what_its_source_can_do() {
    let mut app = app();
    let _ = app.update(Message::Activate(Target::Open(id(1))));
    let options = Target::Options(id(1));
    assert_eq!(
        app.targets(),
        [vec![
            Target::Play(id(1)),
            options.clone(),
            Target::Favorite(id(1))
        ]]
    );
    // « Options » (lot J-42): the panel over the page.
    let _ = app.update(Message::Activate(options.clone()));
    let row = |a: Action| vec![Target::Setting(a)];
    // Without MangoHud no counter; the fake source opens no launcher; one library: no move.
    assert_eq!(
        app.targets(),
        [
            row(Action::Favorite),
            row(Action::Proton),
            row(Action::Sherlock),
            row(Action::Verify),
            row(Action::Uninstall),
        ]
    );
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    assert!(app.options.is_none());
    assert_eq!(app.targets(), [vec![Target::Confirm], vec![Target::Back]]);
    assert_eq!(app.focused(), Some(Target::Back), "« Annuler » first");
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.sheet, None);
    assert_eq!(
        app.focused(),
        Some(options),
        "closed, the sheet gives the focus back to « Options »"
    );
    // A source that only launches offers « Jouer », « Options » and the favourite; the panel
    // holds only the favourite.
    app.full.capabilities.insert(
        "steam".into(),
        Capabilities {
            launch: true,
            ..Capabilities::default()
        },
    );
    assert_eq!(app.targets()[0][0], Target::Play(id(1)));
    let _ = app.update(Message::Press(Press::Options));
    assert_eq!(app.targets(), [row(Action::Favorite)]);
}

/// Lot J-41: « Sur cet ordinateur » says how the last start went, read as the page opened; a
/// start that ended within 15 s failed, and Sherlock is offered under the card.
#[test]
fn a_page_says_how_the_last_start_went() {
    use crate::app::page::Facts;
    use games::source::Launched;
    let mut app = app();
    let _ = app.update(Message::Activate(Target::Open(id(2))));
    assert_eq!(app.facts(&id(2)), None, "read off the interface's thread");
    let launched = |ran| Launched {
        at: 1_795_000_000,
        ended: Some((ran, 0)),
    };
    let read = |app: &mut App, launched| {
        let facts = Facts {
            library: None,
            launched: Some(launched),
        };
        let _ = app.update(Message::Facts(id(2), Box::new(facts)));
    };
    read(&mut app, launched(3_600));
    assert_eq!(app.failed_launch(&id(2)), None);
    assert_eq!(app.targets().len(), 1);
    read(&mut app, launched(8));
    assert_eq!(app.failed_launch(&id(2)), Some(8));
    assert_eq!(app.targets()[1], [Target::Sherlock(id(2))]);
    // The facts of another game do not show here.
    let _ = app.update(Message::Facts(id(3), Box::default()));
    assert_eq!(app.failed_launch(&id(2)), Some(8));
    // X opens « Options » from a cover too, over the section (lot J-42).
    let _ = app.update(Message::Press(Press::Back));
    let _ = app.update(Message::Press(Press::Options));
    assert!(matches!(app.screen, Screen::Tab(_)));
    assert!(app.options.is_some());
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.options.is_none());
}

/// Lot J-37: LB and RB go through « Accueil », « Bibliothèque », « Téléchargements », without
/// wrapping, and only at the top level.
#[test]
fn sections_follow_the_shoulders_at_the_top_level_only() {
    let mut app = app();
    assert_eq!(Tab::ALL, [Tab::Home, Tab::Library, Tab::Downloads]);
    let _ = app.update(Message::Press(Press::Next));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    assert_eq!(app.targets()[1].len(), app.columns(), "every game");
    assert_eq!(app.focused(), Some(Target::Open(id(1))));
    let _ = app.update(Message::Press(Press::Next));
    assert_eq!(app.screen, Screen::Tab(Tab::Downloads));
    assert_eq!(
        app.targets(),
        [vec![Target::Open(id(5)), Target::CancelDownload(id(5))]]
    );
    let _ = app.update(Message::Press(Press::Next));
    assert_eq!(app.screen, Screen::Tab(Tab::Downloads));
    let _ = app.update(Message::Press(Press::Previous));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    // One level down, they do nothing.
    let _ = app.update(Message::Activate(Target::Open(id(3))));
    let _ = app.update(Message::Press(Press::Next));
    let _ = app.update(Message::Press(Press::Previous));
    assert_eq!(app.screen, Screen::Game(id(3)));
}

/// Lot J-37: B goes back one level, then to the top of the section, then does nothing.
#[test]
fn b_goes_back_one_level_then_to_the_top() {
    let mut app = app();
    let _ = app.update(Message::Press(Press::Next));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert_eq!(app.focused(), Some(Target::Open(id(9))));
    let _ = app.update(Message::Press(Press::Select));
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    assert_eq!(app.focused(), Some(Target::Open(id(9))));
    assert!(!app.at_top());
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.focused(), Some(Target::Open(id(1))), "its top");
    assert!(app.at_top());
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.screen, Screen::Tab(Tab::Library), "nothing more");
    assert_eq!(app.focused(), Some(Target::Open(id(1))));
    // « Manettes », under the menu opened on a game's page: B leads back to that page.
    let _ = app.update(Message::Activate(Target::Open(id(2))));
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    let options = app.focus;
    assert_eq!(app.focused(), Some(Target::Options(id(2))));
    let _ = app.open_controllers();
    assert_eq!(app.screen, Screen::Controllers);
    assert_eq!(app.back_label(), t::BACK);
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.screen, Screen::Game(id(2)));
    assert_eq!(app.focus, options);
    assert_eq!(app.back_label(), Tab::Library.label());
    // Opened over a section, it names that section.
    let _ = app.update(Message::Press(Press::Back));
    let _ = app.open_controllers();
    assert_eq!(app.back_label(), Tab::Library.label());
    let _ = app.update(Message::Activate(Target::Back));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
}

#[test]
fn a_favorite_is_kept_and_shown_on_the_home() {
    let mut app = app();
    let _ = app.update(Message::Activate(Target::Open(id(9))));
    assert_eq!(app.targets()[0][2], Target::Favorite(id(9)));
    let _ = app.update(Message::Activate(Target::Favorite(id(9))));
    assert_eq!(app.favorites, [id(9)]);
    let _ = app.update(Message::Activate(Target::Back));
    assert_eq!(app.screen, Screen::Tab(Tab::Home));
    assert_eq!(app.targets()[2], [Target::Open(id(9))]);
}

#[test]
fn a_shelf_keeps_the_focus_in_view() {
    assert_eq!(first_shown(0, 20, 8), 0);
    assert_eq!(first_shown(6, 20, 8), 0);
    assert_eq!(first_shown(7, 20, 8), 1);
    assert_eq!(first_shown(19, 20, 8), 12);
    assert_eq!(first_shown(3, 4, 8), 0);
}

#[test]
fn the_background_follows_the_focused_game() {
    let mut app = app();
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    assert_eq!(app.motion.backdrop.as_deref(), Some("steam:2"));
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert_eq!(app.motion.backdrop.as_deref(), Some("steam:3"));
    assert_eq!(app.motion.previous.as_deref(), Some("steam:2"));
}

#[test]
fn steam_s_copy_of_a_press_is_left_out() {
    let mut app = app();
    app.favorites = vec![id(6)];
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Key(Press::Move(Direction::Down)));
    assert_eq!(app.focus.row, 1, "one move, not two");
    std::thread::sleep(ECHO);
    let _ = app.update(Message::Key(Press::Move(Direction::Down)));
    assert_eq!(app.focus.row, 2);
}

#[test]
fn measures_the_speed_of_a_download() {
    let mut app = app();
    let progress = |done| Progress {
        status: Status::Downloading,
        done,
        total: 100,
    };
    let mut quick = Quick {
        downloads: vec![(id(5), progress(25))],
        signed_in: true,
        ..Quick::default()
    };
    let _ = app.refreshed(quick.clone());
    app.rates.get_mut(&id(5)).unwrap().seen.0 -= Duration::from_secs(2);
    quick.downloads[0].1 = progress(45);
    let _ = app.refreshed(quick);
    let (speed, left) = app.rate(&id(5)).unwrap();
    assert!((speed - 10.0).abs() < 0.5, "{speed}");
    assert_eq!(left, Some(5));
}

#[test]
fn grows_with_the_screen_never_below_the_board() {
    let mut app = app();
    app.screen_size = Size::new(1920.0, 1080.0);
    assert!((app.scale_factor() - 1.2).abs() < 1e-3);
    assert!((app.logical().height - 900.0).abs() < 1.0);
    app.screen_size = Size::new(1366.0, 768.0);
    assert_eq!(app.scale_factor(), 1.0);
    app.screen_size = Size::new(3840.0, 2160.0);
    assert_eq!(app.scale_factor(), look::MAX_SCALE);
}

#[test]
fn a_destructive_confirmation_is_held_not_pressed() {
    let mut app = app();
    let _ = app.update(Message::Activate(Target::Open(id(1))));
    let _ = app.update(Message::Activate(Target::Options(id(1))));
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    assert!(!app.holding_needed(), "« Annuler » is pressed");
    let _ = app.update(Message::Press(Press::Move(Direction::Up)));
    assert!(app.holding_needed());
    // Pressed and let go at once: nothing.
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.hold.is_some());
    let _ = app.update(Message::Released(Press::Select));
    assert!(app.hold.is_none());
    assert_eq!(app.sheet, Some(Sheet::Uninstall));
    // Held long enough: done.
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.unwrap();
    let _ = app.update(Message::Frame(since + look::HOLD / 2));
    assert!((app.held() - 0.5).abs() < 0.01);
    assert_eq!(app.sheet, Some(Sheet::Uninstall));
    let _ = app.update(Message::Frame(since + look::HOLD));
    assert!(app.hold.is_none());
    assert_eq!(app.sheet, None, "uninstalling");
    assert!(app.busy.is_some());
}

#[test]
fn the_controller_used_last_names_the_buttons() {
    let mut app = app();
    let pad = crate::pad::Controller {
        device: "event7".into(),
        name: "DualSense Wireless Controller".into(),
        kind: crate::pad::Kind::PlayStation,
        battery: Some(80),
        rumble: true,
    };
    let _ = app.update(Message::Pad(crate::pad::Event::Connected(pad)));
    assert_eq!(app.kind, crate::pad::Kind::PlayStation);
    assert_eq!(app.input.now, crate::input::Input::Controller);
    let _ = app.update(Message::Pad(crate::pad::Event::Press(
        Press::Next,
        crate::pad::Kind::Xbox,
    )));
    assert_eq!(app.kind, crate::pad::Kind::Xbox);
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    let _ = app.open_controllers();
    assert_eq!(
        app.targets(),
        [
            [Target::Rumble("event7".into())],
            [Target::Pair(super::controllers::Pick::Open)]
        ]
    );
    // Lot J-52: the card says how it is joined, its charge, and that it was pressed last.
    assert_eq!(
        app.controller_line(&app.controllers[0]),
        Some("Batterie 80\u{202F}%".into())
    );
    let details = crate::pad::Details {
        link: Some(crate::pad::Link::Bluetooth),
        charging: false,
    };
    let _ = app.update(Message::Pad(crate::pad::Event::Details(
        "event7".into(),
        details,
    )));
    let _ = app.update(Message::Pad(crate::pad::Event::Used("event7".into())));
    let pad = &app.controllers[0];
    assert!(app.pads.is_used(pad));
    assert_eq!(app.shown_controller(), Some(pad));
    assert_eq!(
        app.controller_line(pad),
        Some("Bluetooth · Batterie 80\u{202F}%".into())
    );
    assert_eq!(app.hints()[0].words, t::RUMBLE_TEST);
    let _ = app.update(Message::Pad(crate::pad::Event::Gone("event7".into())));
    assert!(app.controllers.is_empty());
    assert!(app.pads.used.is_none() && app.pads.details.is_empty());
    assert_eq!(app.input.now, crate::input::Input::Keyboard, "no mark left");
    assert_eq!(
        app.targets(),
        [[Target::Pair(super::controllers::Pick::Open)]]
    );
}

/// Lot J-52b: « Appairer une manette Bluetooth » opens its page, which lists the controllers
/// BlueZ found, pairs one with A, confirms the agent's code with A or refuses it with B, says a
/// failure, and closes on « Manettes » once paired or with B.
#[test]
fn a_controller_is_paired_from_its_page() {
    use super::controllers::{Bt, Pick};
    use system_services::bluetooth::{Asked, Bluetooth, Device, Kind, Pairing, Reply};
    let mut app = app();
    let _ = app.open_controllers();
    let open = Target::Pair(Pick::Open);
    assert_eq!(app.targets(), [[open.clone()]], "no controller yet");
    let _ = app.update(Message::Activate(open.clone()));
    assert!(app.pads.search.is_some());
    assert_eq!(app.back_label(), t::CONTROLLERS);
    let path = "/org/bluez/hci0/dev_1";
    let found = Bluetooth {
        adapter: "/org/bluez/hci0".into(),
        powered: true,
        connected: 0,
        devices: vec![Device {
            path: path.into(),
            name: "Manette sans fil".into(),
            kind: Kind::Gamepad,
            paired: false,
            connected: false,
            battery: None,
            apple: false,
        }],
        beacons: Default::default(),
    };
    let bt = |m| Message::Bluetooth(m);
    let _ = app.update(bt(Bt::Read(Ok(found))));
    let search = app.pads.search.as_ref().unwrap();
    assert!(search.scanning.is_some(), "the scan starts");
    let device = Target::Pair(Pick::Device(path.into()));
    assert_eq!(app.targets(), [[device.clone()]]);
    assert_eq!(app.hints()[0].words, t::PAIR_HINT);
    let _ = app.update(Message::Activate(device));
    assert_eq!(
        app.pads.search.as_ref().unwrap().busy.as_deref(),
        Some(path)
    );
    // The agent asks: A confirms, B refuses.
    let (sender, mut answer) = iced::futures::channel::oneshot::channel();
    let asked = Pairing::Ask(Asked::Confirm("042042".into()), Reply::new(sender));
    let _ = app.update(bt(Bt::Pairing(asked)));
    assert_eq!(app.targets(), [[Target::Pair(Pick::Confirm)]]);
    assert_eq!(app.hints()[0].words, t::PAIR_CONFIRM);
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(answer.try_recv(), Ok(Some(false)));
    assert!(app.pads.search.is_some(), "still on the page");
    let (sender, mut answer) = iced::futures::channel::oneshot::channel();
    let asked = Pairing::Ask(Asked::Confirm("042042".into()), Reply::new(sender));
    let _ = app.update(bt(Bt::Pairing(asked)));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(answer.try_recv(), Ok(Some(true)));
    // A failure is said; the controller can be paired again.
    let failed = Pairing::Done(Err(system_services::Problem::Failed("no".into())));
    let _ = app.update(bt(Bt::Pairing(failed)));
    let search = app.pads.search.as_ref().unwrap();
    assert_eq!(search.failure, Some(t::PAIR_FAILED));
    assert!(search.busy.is_none());
    // Paired: back on « Manettes », on its button, with a word.
    let _ = app.update(bt(Bt::Pairing(Pairing::Done(Ok(())))));
    assert!(app.pads.search.is_none());
    assert_eq!(app.notice.as_deref(), Some("Manette appairée."));
    assert_eq!(app.screen, Screen::Controllers);
    // B on the page closes it on « Manettes », then B leaves « Manettes ».
    let _ = app.update(Message::Activate(open.clone()));
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.pads.search.is_none());
    assert_eq!(app.focused(), Some(open));
    let _ = app.update(Message::Press(Press::Back));
    assert!(matches!(app.screen, Screen::Tab(_)));
}

#[test]
fn the_guide_button_opens_the_quick_access_menu_over_everything() {
    let mut app = app();
    let _ = app.update(Message::Press(Press::Home));
    assert!(app.menu.is_some());
    let status = crate::quick::Status {
        sound: Some(system_services::audio::Sound {
            volume: 50,
            muted: false,
        }),
        ..crate::quick::Status::default()
    };
    let _ = app.update(Message::QuickRead(Box::new(status)));
    // The menu takes the presses: down to the tools, not the library's grid.
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    assert_eq!(
        app.focus,
        Focus::default(),
        "the page's focus does not move"
    );
    let menu = app.menu.as_ref().unwrap();
    assert_eq!(menu.focused(), Some(crate::quick::Item::Screenshot));
    // No game runs: no strip, no « Quitter le jeu ».
    assert_eq!(menu.rows()[0], [crate::quick::Item::Volume]);
    assert_eq!(menu.rows().last().unwrap(), &[crate::quick::Item::Desktop]);
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.menu.is_none(), "B closes it");
    let _ = app.update(Message::Service(launcher::service::Request::Toggle));
    assert!(app.menu.is_some(), "Super + G");
    let _ = app.update(Message::Press(Press::Home));
    assert!(app.menu.is_none());
}

/// Lot J-53: « Mettre en veille » acts at once and closes the menu; « Éteindre » is held, never
/// pressed, and says what it would lose only when it is true. Rule 9: sleep is logind's
/// `Suspend`, which the compositor answers by locking the session first (see
/// `system-services/tests/machine.rs`).
#[test]
fn the_menu_sleeps_at_once_and_powers_off_held() {
    use super::accounts::{Action, Line};
    let mut app = app();
    let _ = app.update(Message::Press(Press::Menu));
    app.quick.downloads.clear();
    app.queue.clear();
    let lines = app.menu_lines();
    assert!(
        lines.ends_with(&[
            Line::Item(Action::Desktop, true),
            Line::Item(Action::Sleep, true),
            Line::Item(Action::PowerOff, true),
        ]),
        "no game, no download: no sentence under « Éteindre »: {lines:?}"
    );
    // A game running, a download under way: each says what stops.
    app.quick.running = Some(id(1));
    let words = |app: &App| -> Vec<&'static str> {
        app.menu_lines()
            .into_iter()
            .filter_map(|l| match l {
                Line::Help(t) => Some(t.0),
                _ => None,
            })
            .collect()
    };
    assert_eq!(words(&app), ["games-menu-power-off-game"]);
    app.quick.downloads = vec![(
        id(2),
        Progress {
            status: Status::Downloading,
            done: 25,
            total: 100,
        },
    )];
    assert_eq!(
        words(&app),
        [
            "games-menu-power-off-game",
            "games-menu-power-off-downloads"
        ]
    );
    // « Éteindre »: A held, not pressed. Let go too early, the menu stays.
    app.focus = app.place_of(&Target::Account(Action::PowerOff)).unwrap();
    assert!(app.holding_needed());
    let _ = app.update(Message::Activate(Target::Account(Action::PowerOff)));
    assert!(app.account_menu.is_some(), "a plain press does nothing");
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.expect("held");
    let _ = app.update(Message::Frame(since + look::HOLD / 2));
    let _ = app.update(Message::Released(Press::Select));
    assert!(app.hold.is_none() && app.account_menu.is_some());
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.expect("held again");
    let _ = app.update(Message::Frame(since + look::HOLD));
    assert!(
        app.account_menu.is_none(),
        "held long enough: closed, asked"
    );
    // logind says « na » to sleep: the row is not shown, the other stays.
    let _ = app.update(Message::Press(Press::Menu));
    let _ = app.update(Message::Offered(Some(false), Some(true)));
    let rows = app.account_targets();
    assert!(!rows.contains(&vec![Target::Account(Action::Sleep)]));
    assert!(rows.contains(&vec![Target::Account(Action::PowerOff)]));
    let _ = app.update(Message::Offered(Some(true), Some(false)));
    let rows = app.account_targets();
    assert!(rows.contains(&vec![Target::Account(Action::Sleep)]));
    assert!(!rows.contains(&vec![Target::Account(Action::PowerOff)]));
    assert!(!app.holding_needed());
    let _ = app.update(Message::Offered(None, None));
    let _ = app.update(Message::Press(Press::Menu));
    // « Mettre en veille »: at once, the menu closed.
    let _ = app.update(Message::Press(Press::Menu));
    app.focus = app.place_of(&Target::Account(Action::Sleep)).unwrap();
    assert!(!app.holding_needed());
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.account_menu.is_none());
    // What logind refuses is said.
    let _ = app.update(Message::Done(Err(crate::notice::Failure::Sleep)));
    assert_eq!(
        app.notice.as_deref(),
        Some("Impossible de mettre l'ordinateur en veille. Réessaie depuis le Menu.")
    );
}

#[test]
fn quitting_the_game_is_held() {
    let mut app = app();
    app.quick.running = Some(id(1));
    let _ = app.update(Message::Press(Press::Home));
    let _ = app.update(Message::QuickRead(Box::default()));
    // The game's strip first, « Revenir au jeu » focused, « Quitter le jeu » beside it.
    assert_eq!(
        app.menu.as_ref().unwrap().focused(),
        Some(crate::quick::Item::Resume)
    );
    assert!(!app.holding_needed());
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert!(app.holding_needed());
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.expect("held");
    let _ = app.update(Message::Released(Press::Select));
    assert!(app.menu.is_some(), "let go too early");
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.unwrap_or(since);
    let _ = app.update(Message::Frame(since + look::HOLD));
    assert!(app.menu.is_none(), "closed, the game told to end");
    assert!(app.busy.is_some());
}

/// Lot J-51 (rule 9, Sherlock's consents): nothing can be chosen before every line of his
/// answer shows; a fix is made by A on its row, the destructive one only once held; while it
/// runs B does nothing; done, it can be undone when it says so; failed, it is tried again.
#[test]
fn sherlock_s_fixes_are_agreed_to_one_by_one() {
    use super::sherlock::Phase;
    use games::compat::{Cause, Confidence, Diagnosis, Fix, Kind as Why, Undo, Verdict};
    let mut app = app();
    let home = std::path::PathBuf::from("/home/joueur");
    app.places = Some(games::source::Places::at(&home, &home, &home));
    app.focus = Focus::at(1, 0);
    assert_eq!(app.focused(), Some(Target::Open(id(2))));
    let _ = app.update(Message::Activate(Target::Sherlock(id(2))));
    assert_eq!(app.screen, Screen::Game(id(2)));
    assert_eq!(app.sheet, Some(Sheet::Sherlock));
    assert!(app.targets().is_empty(), "nothing to choose while he reads");
    let found = Diagnosis {
        causes: vec![Cause {
            kind: Why::VcRuntime,
            evidence: vec!["err:module:import_dll Library MSVCP140.dll not found".into()],
            confidence: Confidence::High,
        }],
        steps: vec![
            Fix::Redistributable("vcrun2022"),
            Fix::SwitchTool("proton_experimental".into()),
            Fix::RepairPrefix,
        ],
        verdict: Verdict::Fixable,
    };
    let journal = Some(vec!["one".to_owned(), "two".to_owned()]);
    let _ = app.update(Message::Diagnosed(id(2), Box::new(found), journal));
    // His answer still coming: A on an unseen row changes nothing.
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.targets().is_empty());
    let case = |app: &App| app.sherlock.clone().expect("asked");
    assert_eq!(case(&app).phase, Phase::Answer);
    app.motion.now += Duration::from_secs(5);
    assert_eq!(
        app.targets(),
        [
            vec![Target::Fix(0)],
            vec![Target::Fix(1)],
            vec![Target::Fix(2)]
        ]
    );
    // X shows the journal's end; B comes back to the fixes.
    let _ = app.update(Message::Press(Press::Options));
    assert!(case(&app).reading && app.targets().is_empty());
    let _ = app.update(Message::Press(Press::Back));
    assert!(!case(&app).reading);
    assert_eq!(app.sheet, Some(Sheet::Sherlock), "B left the journal only");
    // The destructive one: a press or a click does nothing, it is held.
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    assert!(app.holding_needed());
    let _ = app.update(Message::Activate(Target::Fix(2)));
    assert_eq!(case(&app).phase, Phase::Answer, "clicked, not held");
    // A on the Proton: it runs, B does nothing, nothing else can be chosen.
    let _ = app.update(Message::Press(Press::Move(Direction::Up)));
    assert!(!app.holding_needed());
    let _ = app.update(Message::Press(Press::Select));
    assert!(matches!(case(&app).phase, Phase::Running { fix: 1, .. }));
    assert!(app.targets().is_empty() && app.hints().is_empty());
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.sheet, Some(Sheet::Sherlock), "B is off while it runs");
    // Done: « Jouer », « Annuler le correctif », « Fermer ».
    let undo = Undo::Tool(None);
    let _ = app.update(Message::Fixed(id(2), Ok(Some(undo.clone()))));
    assert_eq!(
        case(&app).phase,
        Phase::Done {
            fix: 1,
            undo: Some(undo.clone())
        }
    );
    assert_eq!(
        app.targets(),
        [vec![Target::Play(id(2)), Target::Undo, Target::Back]]
    );
    assert_eq!(app.focused(), Some(Target::Play(id(2))));
    let _ = app.update(Message::Activate(Target::Undo));
    assert!(matches!(
        case(&app).phase,
        Phase::Running { undo: Some(_), .. }
    ));
    let failure = crate::notice::Failure::Fix("Jeu 2".into());
    let _ = app.update(Message::Fixed(id(2), Err(failure.clone())));
    assert_eq!(
        app.targets(),
        [vec![Target::Undo, Target::Back]],
        "tried again"
    );
    let _ = app.update(Message::Activate(Target::Undo));
    let _ = app.update(Message::Fixed(id(2), Ok(None)));
    assert_eq!(case(&app).phase, Phase::Undone);
    assert_eq!(app.targets(), [vec![Target::Play(id(2)), Target::Back]]);
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!((app.sheet, app.sherlock.is_none()), (None, true));

    // The destructive one held to its end is made; failed, it is held again from its row.
    let _ = app.update(Message::Activate(Target::Sherlock(id(2))));
    let found = case(&app).found;
    assert!(found.is_none());
    let prefix = Diagnosis {
        causes: Vec::new(),
        steps: vec![Fix::RepairPrefix],
        verdict: Verdict::Fixable,
    };
    let _ = app.update(Message::Diagnosed(id(2), Box::new(prefix), None));
    app.motion.now += Duration::from_secs(5);
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.expect("held");
    let _ = app.update(Message::Frame(since + Duration::from_secs(5)));
    assert!(matches!(case(&app).phase, Phase::Running { fix: 0, .. }));
    let _ = app.update(Message::Fixed(id(2), Err(failure)));
    assert_eq!(app.targets(), [vec![Target::Fix(0), Target::Back]]);
    let _ = app.update(Message::Activate(Target::Fix(0)));
    assert_eq!(
        case(&app).phase,
        Phase::Answer,
        "back to its row, to be held"
    );
    assert!(app.holding_needed());
    assert!(
        app.hints().iter().all(|h| h.button != look::Button::West),
        "no journal"
    );
}

/// Lot J-51: the answers without a fix. An anti-cheat that refuses Linux leaves « Fermer »
/// only; no journal offers « Jouer »; nothing found offers the journal.
#[test]
fn sherlock_s_answers_without_a_fix() {
    use games::compat::{AntiCheat, Cause, Confidence, Diagnosis, Kind as Why, Verdict};
    let mut app = app();
    let answer = |app: &mut App, verdict, causes: Vec<Cause>, journal| {
        let _ = app.update(Message::Activate(Target::Sherlock(id(2))));
        let found = Diagnosis {
            causes,
            steps: Vec::new(),
            verdict,
        };
        let _ = app.update(Message::Diagnosed(id(2), Box::new(found), journal));
        app.motion.now += Duration::from_secs(5);
        app.targets()
    };
    let blocked = Cause {
        kind: Why::AntiCheatBlocked(AntiCheat::Vanguard),
        evidence: Vec::new(),
        confidence: Confidence::High,
    };
    let why = AntiCheat::Vanguard;
    let lines = Some(vec!["err:seh".to_owned()]);
    let targets = answer(
        &mut app,
        Verdict::Blocked { why },
        vec![blocked],
        lines.clone(),
    );
    assert_eq!(targets, [vec![Target::Back]]);
    let _ = app.update(Message::Press(Press::Back));
    let targets = answer(&mut app, Verdict::NoJournal, Vec::new(), None);
    assert_eq!(targets, [vec![Target::Play(id(2)), Target::Back]]);
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.launch.is_some() && app.sheet.is_none(), "« Jouer »");
    app.launch = None;
    let targets = answer(&mut app, Verdict::Unknown, Vec::new(), lines);
    assert_eq!(targets, [vec![Target::Journal, Target::Back]]);
}

/// Lot J-44: the checks before the launch are a state of the launch screen, not a sheet:
/// « Jouer quand même » asks for the game; nothing found, the game is asked for at once.
#[test]
fn the_checks_before_the_launch_show_on_the_launch_screen() {
    use super::launch::Phase;
    let mut app = app();
    app.cards = (Some("AMD"), Some("NVIDIA"));
    app.dedicated = false;
    let _ = app.update(Message::Activate(Target::Play(id(1))));
    let launch = app.launch.as_ref().expect("the launch screen");
    assert_eq!(launch.phase, Phase::Checks(vec![Warning::Driver]));
    assert_eq!(app.sheet, None);
    assert_eq!(
        app.targets(),
        [vec![Target::PlayAnyway(id(1)), Target::Back]]
    );
    let _ = app.update(Message::Activate(Target::PlayAnyway(id(1))));
    assert_eq!(
        app.launch.as_ref().map(|l| &l.phase),
        Some(&Phase::Starting)
    );
    // Nothing found: the game is asked for at once.
    app.dedicated = true;
    app.launch = None;
    let _ = app.update(Message::Activate(Target::Play(id(1))));
    assert_eq!(
        app.launch.as_ref().map(|l| &l.phase),
        Some(&Phase::Starting)
    );
}

/// Issue #866: a launch that fails says so, with « Réessayer » and « Demander à Sherlock »,
/// instead of a line that disappears; Steam's shaders and questions hold the wait; B cancels,
/// and a game cancelled that starts all the same is ended.
#[test]
fn the_launch_screen_follows_the_game_to_its_two_failures() {
    use super::launch::{EARLY_END, Phase};
    use games::source::Starting;
    let mut app = app();
    let read = |app: &mut App, running: Option<Id>, starting: Option<Starting>| {
        let quick = Quick {
            running,
            starting,
            ..app.quick.clone()
        };
        let _ = app.refreshed(quick);
    };
    let phase = |app: &App| app.launch.as_ref().map(|l| l.phase.clone());
    let press = |app: &mut App, press: Press| {
        let _ = app.update(Message::Press(press));
    };
    app.focus = Focus::at(0, 0);
    let _ = app.update(Message::Activate(Target::Play(id(1))));
    assert_eq!(phase(&app), Some(Phase::Starting));
    assert!(app.targets().is_empty(), "B alone cancels");
    let hints: Vec<_> = app.hints().iter().map(|h| h.words).collect();
    assert_eq!(hints, [t::LAUNCH_CANCEL]);
    // Steam prepares the shaders for minutes: the wait is counted from its last word.
    let asked = app.launch.as_ref().unwrap().since;
    read(&mut app, None, Some(Starting::Shaders(Some(40))));
    let heard = app.launch.as_ref().unwrap().heard;
    assert!(heard >= asked);
    assert_eq!(
        app.launch.as_ref().unwrap().step,
        Some(Starting::Shaders(Some(40)))
    );
    let _ = app.update(Message::Tick(
        heard + START_TIMEOUT - Duration::from_secs(1),
    ));
    assert_eq!(phase(&app), Some(Phase::Starting));
    // Nothing after 90 s: the first failure, « Réessayer » first.
    read(&mut app, None, None);
    let heard = app.launch.as_ref().unwrap().heard;
    let _ = app.update(Message::Tick(
        heard + START_TIMEOUT + Duration::from_secs(1),
    ));
    assert_eq!(phase(&app), Some(Phase::NotStarted));
    assert_eq!(
        app.targets(),
        [vec![
            Target::Play(id(1)),
            Target::Sherlock(id(1)),
            Target::Back
        ]]
    );
    // « Réessayer »: its processes come, then go at once: the second failure.
    press(&mut app, Press::Select);
    assert_eq!(phase(&app), Some(Phase::Starting));
    // Steam's log caught between « waiting for user response » and its answer, as on the
    // laptop: a question read once is not said, and none stays once the game starts.
    read(&mut app, None, Some(Starting::Question));
    assert_eq!(
        app.launch.as_ref().unwrap().step,
        None,
        "a question read once"
    );
    read(&mut app, None, Some(Starting::Question));
    assert_eq!(
        app.launch.as_ref().unwrap().step,
        Some(Starting::Question),
        "a question read twice"
    );
    read(&mut app, Some(id(1)), None);
    assert!(matches!(phase(&app), Some(Phase::Running(_))));
    assert_eq!(app.launch.as_ref().unwrap().step, None, "a question left");
    read(&mut app, None, None);
    assert!(matches!(phase(&app), Some(Phase::Ended(s)) if s >= 1));
    assert_eq!(app.focused(), Some(Target::Sherlock(id(1))));
    // « Retour »: where « Jouer » was pressed.
    press(&mut app, Press::Back);
    assert!(app.launch.is_none());
    assert_eq!(app.focused(), Some(Target::Play(id(1))));
    // A game that runs on: the screen leaves after EARLY_END.
    let _ = app.update(Message::Activate(Target::Play(id(1))));
    read(&mut app, Some(id(1)), None);
    let Some(Phase::Running(at)) = phase(&app) else {
        panic!("running");
    };
    let _ = app.update(Message::Tick(at + EARLY_END + Duration::from_secs(1)));
    assert!(app.launch.is_none());
    // Cancelled while Steam works, the game ended if it starts all the same.
    read(&mut app, None, None);
    let _ = app.update(Message::Activate(Target::Play(id(1))));
    press(&mut app, Press::Back);
    assert!(app.launch.is_none() && app.cancelled.is_some());
    assert!(app.busy.is_none());
    read(&mut app, Some(id(1)), None);
    assert!(app.cancelled.is_none());
    assert_eq!(
        app.busy.as_ref().map(|b| b.label.as_str()),
        Some(t::QUITTING.get())
    );
}

/// Issue #916: « Jouer » on the game running, labelled « Revenir au jeu », asks the compositor
/// to bring its window back and starts nothing; so does the Quick Access menu closed while it
/// runs, as the game may have minimized itself when the menu took the keyboard.
#[test]
fn the_game_running_is_brought_back_not_started_again() {
    use crate::quick::{GAME_FRONT_FILE, Places};
    let mut app = app();
    let dir = std::env::temp_dir().join(format!("games-front-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    app.quick_places = Some(Places {
        runtime: dir.clone(),
        state: dir.join(".local/state"),
        home: dir.clone(),
        path: Vec::new(),
    });
    let request = dir.join(GAME_FRONT_FILE);
    let asked = |request: &std::path::Path| {
        let said = std::fs::read_to_string(request).ok();
        let _ = std::fs::remove_file(request);
        said
    };
    assert_eq!(app.play_label(&id(1)), t::PLAY);
    app.quick.running = Some(id(1));
    assert_eq!(app.play_label(&id(1)), t::BACK_TO_GAME);
    assert_eq!(app.play_label(&id(2)), t::PLAY, "another game");
    let _ = app.update(Message::Activate(Target::Play(id(1))));
    assert!(app.launch.is_none(), "not started a second time");
    assert_eq!(asked(&request).as_deref(), Some("1\n"));

    // The Quick Access menu: opened, nothing asked; closed, the game comes back.
    let _ = app.update(Message::Press(Press::Home));
    assert!(app.menu.is_some());
    assert_eq!(asked(&request), None);
    let _ = app.update(Message::Press(Press::Home));
    assert!(app.menu.is_none());
    assert_eq!(asked(&request).as_deref(), Some("1\n"));
    // Star Citizen, named by a word (lot G-08); another source's game, by nothing.
    app.quick.running = Some(Id::new("rsi", "star-citizen"));
    let _ = app.update(Message::Press(Press::Home));
    let _ = app.update(Message::Press(Press::Home));
    assert_eq!(asked(&request).as_deref(), Some("star-citizen\n"));
    app.quick.running = Some(Id::new("lutris", "celeste"));
    let _ = app.update(Message::Press(Press::Home));
    let _ = app.update(Message::Press(Press::Home));
    assert_eq!(asked(&request), None);
    // No game running: closing it asks nothing.
    app.quick.running = None;
    let _ = app.update(Message::Press(Press::Home));
    let _ = app.update(Message::Press(Press::Home));
    assert_eq!(asked(&request), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Lot J-38: « Lanceurs » shows only with a launcher other than Steam, whose own interface is
/// « Ouvrir Steam » in « Menu ».
#[test]
fn the_launchers_stay_reachable_on_the_home() {
    let mut app = app();
    assert!(app.launchers().is_empty(), "Steam alone");
    let fake = Fake {
        games: app.full.games.clone(),
        ..Fake::default()
    };
    app.sources = Arc::new(vec![Box::new(fake), Box::new(Other)]);
    let rows = app.targets();
    assert_eq!(rows.last().unwrap(), &[Target::Launcher("lutris")]);
    assert_eq!(app.launchers(), [("lutris", "Lutris")]);
    // The fake source opens no game page of its own: no « Ouvrir dans ».
    let _ = app.update(Message::Activate(Target::Options(id(1))));
    assert!(
        !app.targets()
            .iter()
            .flatten()
            .any(|t| *t == Target::Setting(super::options::Action::OpenIn))
    );
}

/// Steam's sign-in has an end (issue #876): late without a window or an update, the frame
/// offers « Réessayer » and « Plus tard »; an update of the client says so and waits again.
#[test]
fn the_wait_for_steam_s_sign_in_ends() {
    use crate::onboarding::{self as onboard, Service, Wait};
    use games::steam::update::Update;
    let mut app = app();
    let ago = |d: Duration| Instant::now().checked_sub(d).unwrap();
    app.connecting = Some((Service::Steam, ago(Duration::from_secs(5))));
    assert_eq!(app.steam_wait(), Some(Wait::Opening));
    assert_eq!(app.targets(), [vec![Target::Back]]);
    app.connecting = Some((Service::Steam, ago(onboard::OPENING)));
    assert_eq!(app.steam_wait(), Some(Wait::Late));
    assert_eq!(app.targets(), [vec![Target::ConnectRetry, Target::Back]]);
    // Steam downloads itself: it says how far, and the wait starts again after.
    let _ = app.update(Message::Opened(onboard::Opening {
        update: Some(Update {
            progress: Some((100, 400)),
        }),
        helper: false,
    }));
    assert_eq!(app.steam_wait(), Some(Wait::Updating(Some(25))));
    assert_eq!(app.targets(), [vec![Target::Back]]);
    // Lot J-50: an update that no longer moves ends the wait too; one that moves waits anew.
    let stuck = onboard::Opening {
        update: Some(Update {
            progress: Some((100, 400)),
        }),
        helper: false,
    };
    app.connecting = Some((Service::Steam, ago(onboard::UPDATE_STALLED)));
    let _ = app.update(Message::Opened(stuck));
    assert_eq!(app.steam_wait(), Some(Wait::Late), "stuck at 25 %");
    assert_eq!(app.targets(), [vec![Target::ConnectRetry, Target::Back]]);
    let _ = app.update(Message::Opened(onboard::Opening {
        update: Some(Update {
            progress: Some((200, 400)),
        }),
        helper: false,
    }));
    assert_eq!(app.steam_wait(), Some(Wait::Updating(Some(50))));
    let _ = app.update(Message::Opened(onboard::Opening::default()));
    assert_eq!(
        app.steam_wait(),
        Some(Wait::Opening),
        "the update just ended"
    );
    // Its window up: the user may be signing in, the frame waits longer.
    app.connecting = Some((Service::Steam, ago(onboard::OPENING)));
    let _ = app.update(Message::Opened(onboard::Opening {
        update: None,
        helper: true,
    }));
    assert_eq!(app.steam_wait(), Some(Wait::Opening));
    // « Plus tard » once late: out of the frame.
    app.connecting = Some((Service::Steam, ago(onboard::SIGNING_IN)));
    assert_eq!(app.steam_wait(), Some(Wait::Late));
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.connecting.is_none());
    assert_eq!(app.steam_wait(), None);
}

/// Lot J-50: three steps, the accounts first, each skipped with « Plus tard », the last one
/// ending on « Terminer »; « Premiers pas » in « Menu » opens them again.
#[test]
fn the_onboarding_goes_step_by_step_and_frames_a_sign_in() {
    use crate::onboarding::{Choice, Onboarding, Presence, Service, Step};
    let mut app = app();
    app.onboarding = Some(Onboarding::first());
    app.focus = Focus::at(0, 0);
    let _ = app.update(Message::Probed(vec![
        (Service::Steam, Presence::SignedOut),
        (Service::Discord, Presence::Installed),
    ]));
    let step = |app: &App| app.onboarding.as_ref().map(|o| o.step);
    assert_eq!(step(&app), Some(Step::Accounts), "no welcome before");
    assert_eq!(app.focused(), Some(Target::Connect(Service::Steam)));
    assert_eq!(
        app.targets(),
        [
            vec![Target::Connect(Service::Steam)],
            vec![Target::Connect(Service::Discord)],
            vec![
                Target::Onboard(Choice::Next),
                Target::Onboard(Choice::Later)
            ],
        ]
    );
    // Steam's own window over our frame: only « Annuler » there, B cancels.
    app.connecting = Some((Service::Steam, Instant::now()));
    assert_eq!(app.targets(), [vec![Target::Back]]);
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.connecting.is_none());
    assert_eq!(step(&app), Some(Step::Accounts), "cancelled, not gone back");
    // Signed in under it: the frame ends, the card glows, Steam has no button left.
    app.connecting = Some((Service::Steam, Instant::now()));
    let _ = app.update(Message::Probed(vec![
        (Service::Steam, Presence::SignedIn),
        (Service::Discord, Presence::Installed),
    ]));
    assert!(app.connecting.is_none());
    app.motion.now = Instant::now();
    assert!(app.glow(Service::Steam) > 0.0);
    assert_eq!(app.targets()[0], [Target::Connect(Service::Discord)]);
    // Discord's frame ends with « Terminé ».
    app.connecting = Some((Service::Discord, Instant::now()));
    assert_eq!(app.targets(), [vec![Target::ConnectDone]]);
    let _ = app.update(Message::Activate(Target::ConnectDone));
    assert!(app.connecting.is_none());
    // « Plus tard » on each step, then « Terminer » alone on the last one.
    for next in [Step::Controller, Step::Buttons] {
        let _ = app.update(Message::Activate(Target::Onboard(Choice::Later)));
        assert_eq!(step(&app), Some(next));
    }
    assert_eq!(app.targets(), [vec![Target::Onboard(Choice::Next)]]);
    let _ = app.update(Message::Activate(Target::Onboard(Choice::Next)));
    assert!(app.onboarding.is_none());
    assert!(app.saved.done);
    assert_eq!(app.screen, Screen::Tab(Tab::Home));
    // Opened again from « Paramètres », « Système » (lot J-59): the accounts first; B there
    // leaves it.
    let _ = app.update(Message::Press(Press::Menu));
    let _ = app.update(Message::Activate(Target::Account(
        super::accounts::Action::Settings,
    )));
    let _ = app.update(Message::SettingsSection(crate::settings::Section::System));
    let _ = app.update(Message::SettingsItem(crate::settings::Item::FirstSteps));
    assert!(app.account_menu.is_none());
    assert!(app.settings.is_none());
    assert_eq!(step(&app), Some(Step::Accounts));
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.onboarding.is_none());
}

/// Issue #868 and lot J-36: the person icon opened the onboarding again, ≡ an account sheet.
/// Both open the « Menu » panel: the Steam account and its page, « Manettes », « Carte
/// graphique » with two cards and its page, Discord, « Ouvrir Steam », « Revenir au bureau ». B
/// goes back one page, then closes it.
#[test]
fn the_menu_panel_holds_the_account_and_the_mode_s_settings() {
    use super::accounts::{Action, Page};
    use crate::offload::Card;
    use crate::onboarding::{Presence, Service};
    let mut app = app();
    let row = |a: Action| vec![Target::Account(a)];
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    let _ = app.update(Message::Press(Press::Menu));
    assert!(app.onboarding.is_none(), "not the onboarding");
    let _ = app.update(Message::Probed(vec![
        (Service::Steam, Presence::SignedIn),
        (Service::Discord, Presence::Installed),
    ]));
    let _ = app.update(Message::Persona(Some("Watson".into())));
    assert_eq!(
        app.account_menu.as_ref().and_then(|m| m.persona.as_deref()),
        Some("Watson")
    );
    // One card: no « Carte graphique ».
    assert_eq!(
        app.targets(),
        [
            row(Action::Account),
            row(Action::Controllers),
            row(Action::Discord),
            row(Action::Steam),
            row(Action::Settings),
            row(Action::Desktop),
            row(Action::Sleep),
            row(Action::PowerOff),
        ]
    );
    assert_eq!(app.controllers_value(), "Aucune");
    // The account's page, then back on its row.
    assert_eq!(app.focused(), Some(Target::Account(Action::Account)));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(
        app.account_menu.as_ref().map(|m| m.page),
        Some(Page::Account)
    );
    assert_eq!(
        app.targets(),
        [row(Action::SwitchAccount), row(Action::SignOut)]
    );
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.account_menu.as_ref().map(|m| m.page), Some(Page::Main));
    assert_eq!(app.focused(), Some(Target::Account(Action::Account)));
    // Two cards: the card's page, focused on the one chosen; a choice kept, back on its row.
    app.cards = (Some("AMD"), Some("NVIDIA"));
    assert!(app.targets().contains(&row(Action::Card)));
    let _ = app.update(Message::Activate(Target::Account(Action::Card)));
    assert_eq!(
        app.focused(),
        Some(Target::Account(Action::Choose(Card::Automatic)))
    );
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(app.saved.card, Card::Integrated);
    assert_eq!(app.account_menu.as_ref().map(|m| m.page), Some(Page::Main));
    assert_eq!(app.focused(), Some(Target::Account(Action::Card)));
    // B closes it, the focus back where it was; the library's keys act again.
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.account_menu.is_none());
    assert_eq!(app.focused(), Some(Target::Options(id(1))));
    // ≡ closes it from a second page too.
    let _ = app.update(Message::Press(Press::Menu));
    let _ = app.update(Message::Activate(Target::Account(Action::Account)));
    let _ = app.update(Message::Press(Press::Menu));
    assert!(app.account_menu.is_none());
    // A click on the dimmed screen closes it.
    let _ = app.update(Message::Activate(Target::Accounts));
    let _ = app.update(Message::Activate(Target::Back));
    assert!(app.account_menu.is_none());
    // « Manettes »: their page, the menu closed.
    let _ = app.update(Message::Activate(Target::Accounts));
    let _ = app.update(Message::Activate(Target::Account(Action::Controllers)));
    assert!(app.account_menu.is_none());
    assert_eq!(app.screen, Screen::Controllers);
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(
        app.screen,
        Screen::Tab(Tab::Home),
        "where the menu was opened"
    );
    // Signed out: the row signs in, no page. Discord being installed: shown, not focused.
    let _ = app.update(Message::Activate(Target::Accounts));
    let _ = app.update(Message::Probed(vec![
        (Service::Steam, Presence::SignedOut),
        (Service::Discord, Presence::Installing),
    ]));
    assert!(!app.targets().contains(&row(Action::Discord)));
    let _ = app.update(Message::Activate(Target::Account(Action::Account)));
    assert!(app.account_menu.is_none());
    assert!(matches!(app.connecting, Some((Service::Steam, _))));
}

/// A library of twelve games owned, none installed, two of them played once (issue #854).
pub fn to_install() -> App {
    let games: Vec<Listed> = (1..=12)
        .map(|i| {
            let played = if i <= 2 {
                1_795_000_000 - u64::from(i)
            } else {
                0
            };
            listed(i, &format!("Jeu {i}"), false, played)
        })
        .collect();
    let fake = Fake {
        games: games.clone(),
        downloads: Vec::new(),
        ..Fake::default()
    };
    let mut app = App::with_sources(Arc::new(vec![Box::new(fake)]), false);
    let mut full = Full {
        games,
        signed_in: true,
        ..Full::default()
    };
    full.capabilities
        .insert("steam".into(), Fake::default().capabilities());
    let _ = app.loaded(full);
    app
}

/// Lot J-38: with nothing installed the hero has no game; it says how to get one and its button
/// is in the focus path: « Ouvrir la bibliothèque », or « Ouvrir Steam » with no game at all.
#[test]
fn a_library_with_nothing_installed_says_how_to_get_a_game() {
    let mut app = to_install();
    assert!(app.hero().is_none(), "never a game that cannot start");
    assert_eq!(app.targets()[0], [Target::Tab(Tab::Library)]);
    assert_eq!(app.focused(), Some(Target::Tab(Tab::Library)));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    let mut empty = to_install();
    empty.full.games.clear();
    assert!(empty.hero().is_none());
    assert_eq!(empty.targets(), [[Target::Launcher("steam")]]);
}

/// Lot J-38: a game installed never played comes when none played is ready; the game running
/// comes first, with « Revenir au jeu » (issue #916) and « Quitter le jeu » held.
#[test]
fn the_hero_shows_the_game_running_then_the_last_played() {
    let mut ready = to_install();
    ready.full.games[5].installed = true;
    assert_eq!(
        ready.hero().map(|g| g.id.clone()),
        Some(id(6)),
        "never played"
    );
    let mut app = app();
    assert_eq!(app.hero().map(|g| g.id.clone()), Some(id(1)));
    app.quick.running = Some(id(3));
    assert_eq!(app.hero().map(|g| g.id.clone()), Some(id(3)));
    assert_eq!(app.targets()[0], [Target::Play(id(3)), Target::Quit]);
    assert!(
        app.targets()[1].contains(&Target::Open(id(1))),
        "the last played back on « Récents »"
    );
    app.focus = Focus::default();
    assert!(!app.holding_needed(), "« Revenir au jeu » first");
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert!(app.holding_needed(), "held, never pressed");
    assert!(
        !app.hints()
            .iter()
            .any(|h| h.button == sherlock_ui::games::Button::East),
        "B does nothing at the top of « Accueil »"
    );
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.expect("held");
    let _ = app.update(Message::Frame(since + look::HOLD / 2));
    assert!(app.busy.is_none(), "not before the end of the hold");
    let _ = app.update(Message::Frame(since + look::HOLD));
    assert!(app.hold.is_none());
    assert!(
        app.busy
            .as_ref()
            .is_some_and(|b| b.label == t::QUITTING.get()),
        "the launcher is asked to end it"
    );
}

#[test]
fn the_window_opened_full_screen_lays_out_at_its_size() {
    // The game mode's session: the window comes at the screen's size from its first frame, and
    // is never resized after (issue #854).
    let mut app = to_install();
    let main = window::Id::unique();
    app.window = Some(main);
    let opened = |size: Size| {
        Event::Window(window::Event::Opened {
            position: None,
            size,
        })
    };
    // The Quick Access menu's surface opening says nothing of the screen.
    let other = on_event(
        opened(Size::new(480.0, 1080.0)),
        event::Status::Ignored,
        window::Id::unique(),
    );
    if let Some(message) = other {
        let _ = app.update(message);
    }
    assert_eq!(
        app.screen_size,
        Size::new(look::REFERENCE.0, look::REFERENCE.1)
    );
    let message = on_event(
        opened(Size::new(1920.0, 1080.0)),
        event::Status::Ignored,
        main,
    )
    .expect("the window's size is read when it opens");
    let _ = app.update(message);
    assert_eq!(app.screen_size, Size::new(1920.0, 1080.0));
    let laid = app.logical();
    assert!((laid.width - 1600.0).abs() < 1.0, "{laid:?}");
    assert!((laid.height - 900.0).abs() < 1.0, "{laid:?}");
}

/// Lot J-38: the hero takes 43 % of the height, between 260 and 388. The first shelf shows whole
/// under it at 1280 by 720 and at 1920 by 1080 (J-37 cut it at 1280 by 720); the second one
/// takes the hero's room once focused.
#[test]
fn the_first_shelf_is_never_cut_under_the_hero() {
    let mut app = app();
    app.favorites = vec![id(2)];
    app.focus = Focus::at(app.grid_start(), 0);
    for (size, hero) in [((1920.0, 1080.0), 387.0), ((1280.0, 720.0), 310.0)] {
        app.screen_size = Size::new(size.0, size.1);
        assert_eq!(app.hero_height(), hero, "{size:?}");
        assert!(app.hero_shown(), "{size:?}");
    }
    assert_eq!(look::hero_height(500.0), look::HERO_MIN);
    app.focus = Focus::at(app.grid_start() + 1, 0);
    assert!(!app.hero_shown());
}

/// Lot J-38: « Récents » holds twelve games at most; the focused shelf slides to keep its tile
/// whole on screen: four show at 1280 by 720, five at 1920 by 1080.
#[test]
fn a_shelf_holds_twelve_tiles() {
    let mut app = app();
    for n in 13..=30 {
        app.full.games.push(listed(
            n,
            &format!("Jeu {n}"),
            true,
            1_700_000_000 - u64::from(n),
        ));
    }
    let shelves = app.shelves();
    assert_eq!(shelves[0].1.len(), look::RECENT_MAX);
    app.screen_size = Size::new(1280.0, 720.0);
    assert_eq!(app.tiles_shown(), 4);
    app.screen_size = Size::new(1920.0, 1080.0);
    assert_eq!(app.tiles_shown(), 5);
}

/// Lot Q-210: the window is asked for before it is maximized. The runtime drops a maximize for
/// a window it does not know yet (`window::maximize: unknown window Id(1), dropping` on the
/// reference laptop): the window then kept the runtime's own size, 300 by 300, on the desktop.
#[test]
fn the_window_is_asked_for_before_it_is_maximized() {
    use iced::futures::{StreamExt, executor::block_on};
    use iced_runtime::Action;
    let mut app = App::with_sources(Arc::new(Vec::new()), false);
    let stream = iced_runtime::task::into_stream(app.open_window(crate::shell::window()))
        .expect("the window's tasks");
    let actions: Vec<&str> = block_on(stream.collect::<Vec<_>>())
        .iter()
        .map(|action| match action {
            Action::Output(Message::NewBaseWindow { .. }) => "open",
            Action::Window(iced_runtime::window::Action::Maximize(_, true)) => "maximize",
            _ => "other",
        })
        .collect();
    assert_eq!(actions, ["open", "maximize"]);
}

#[test]
fn the_controller_leaves_the_interface_alone_over_a_game_or_another_window() {
    let press = |games: &mut App, press: Press| {
        let _ = games.update(Message::Pad(crate::pad::Event::Press(
            press,
            crate::pad::Kind::Xbox,
        )));
    };
    // A game runs: the cross and A do not move nor choose behind it (issue #867).
    let mut playing = app();
    let before = playing.focus;
    playing.quick.running = Some(id(1));
    press(&mut playing, Press::Move(Direction::Right));
    press(&mut playing, Press::Next);
    press(&mut playing, Press::Select);
    assert_eq!(playing.focus, before);
    assert_eq!(playing.screen, Screen::Tab(Tab::Home));
    assert!(playing.busy.is_none() && playing.launch.is_none());
    // The guide button still opens the Quick Access menu, which the controller then drives.
    press(&mut playing, Press::Home);
    assert!(playing.menu.is_some());
    let _ = playing.update(Message::QuickRead(Box::default()));
    let menu = playing.menu.as_ref().map(|m| m.focus);
    press(&mut playing, Press::Move(Direction::Down));
    assert_ne!(playing.menu.as_ref().map(|m| m.focus), menu);
    press(&mut playing, Press::Back);
    assert!(playing.menu.is_none());

    // Another window in front, no game: the same; back in front, the controller drives again.
    let mut behind = app();
    let main = window::Id::unique();
    behind.window = Some(main);
    let _ = behind.update(Message::Front(window::Id::unique(), false));
    assert!(
        behind.front,
        "another window of ours says nothing of the main one"
    );
    let _ = behind.update(Message::Front(main, false));
    press(&mut behind, Press::Move(Direction::Right));
    assert_eq!(behind.focus, before);
    // Steam's sign-in window in our frame has the keyboard: B still cancels it.
    behind.connecting = Some((Service::Steam, Instant::now()));
    press(&mut behind, Press::Back);
    assert!(behind.connecting.is_none());
    let _ = behind.update(Message::Front(main, true));
    press(&mut behind, Press::Move(Direction::Right));
    assert_ne!(behind.focus, before);
}

/// Issue #863: a download that received nothing for minutes stayed « En attente »; its card now
/// says it is stuck, and why when Steam is the cause.
#[test]
fn a_download_without_a_byte_says_it_is_stuck() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut app = app();
    let waiting = Progress {
        status: Status::Downloading,
        done: 0,
        total: 0,
    };
    let quick = |health| Quick {
        downloads: vec![(id(5), waiting)],
        signed_in: true,
        health: vec![("steam", health)],
        ..Quick::default()
    };
    let _ = app.refreshed(quick(Health::Fine));
    assert_eq!(app.state_line(&id(5)), t::QUEUED.get(), "just asked");
    // Nothing for the whole wait.
    app.moved.get_mut(&id(5)).unwrap().1 -= DOWNLOAD_STALL + Duration::from_secs(60);
    let _ = app.refreshed(quick(Health::Fine));
    assert_eq!(
        app.state_line(&id(5)),
        "Bloqué\u{a0}: rien reçu depuis 4 min"
    );
    let _ = app.refreshed(quick(Health::Stalled));
    assert_eq!(app.state_line(&id(5)), "Bloqué\u{a0}: Steam ne répond plus");
    // Paused by Steam: nothing expected.
    let paused = Quick {
        downloads: vec![(
            id(5),
            Progress {
                status: Status::Paused,
                ..waiting
            },
        )],
        signed_in: true,
        ..Quick::default()
    };
    let _ = app.refreshed(paused);
    assert_eq!(app.state_line(&id(5)), t::PAUSED.get());
    let _ = app.refreshed(quick(Health::Fine));
    assert_eq!(
        app.state_line(&id(5)),
        t::QUEUED.get(),
        "the wait starts again"
    );
    sherlock_ui::i18n::set_thread_language(None);
}

/// Issue #863: Steam crashed or hung shows a screen of its own, « Réessayer » and « Plus tard »,
/// and goes once it answers again.
#[test]
fn a_launcher_down_shows_its_screen_until_it_is_back() {
    let mut app = app();
    let health = |health| Quick {
        signed_in: true,
        health: vec![("steam", health)],
        ..Quick::default()
    };
    let _ = app.refreshed(health(Health::Crashing));
    assert_eq!(app.screen, Screen::LauncherDown);
    assert_eq!(app.trouble(), Some(("Steam", Health::Crashing)));
    assert_eq!(app.focused(), Some(Target::Retry));
    assert_eq!(
        app.targets(),
        [[Target::Retry, Target::Later, Target::Desktop]]
    );
    // « Plus tard »: the library, not that screen again while Steam is down.
    let _ = app.update(Message::Activate(Target::Later));
    let _ = app.refreshed(health(Health::Stalled));
    assert_eq!(app.screen, Screen::Tab(Tab::Home));
    // Its banner says so while it lasts, with « Relancer Steam » (lot J-40).
    let banner = app.banner().expect("the banner of Steam stopped");
    assert_eq!(banner.action, Target::Retry);
    assert_eq!(banner.tone, crate::notice::Tone::Warning);
    // Back, then down again: shown again.
    let _ = app.refreshed(health(Health::Fine));
    let _ = app.refreshed(health(Health::Stalled));
    assert_eq!(app.screen, Screen::LauncherDown);
    // Hung: nothing to read in its journal yet, no « Revenir au bureau ».
    assert_eq!(app.targets(), [[Target::Retry, Target::Later]]);
    let _ = app.refreshed(health(Health::Fine));
    assert_eq!(app.screen, Screen::Tab(Tab::Home));
}

/// Discord's window over the screen (lot Q-220): B hides it, nothing moving unseen behind it;
/// the tile « Discord » shows it again, then hides it, instead of opening Discord once more.
#[test]
fn the_discord_tile_toggles_its_window_and_b_hides_it() {
    use crate::quick::{Discord, Item, Panel, Places, Status};
    let mut app = app();
    let dir = std::env::temp_dir().join(format!("games-discord-panel-{}", std::process::id()));
    app.quick_places = Some(Places {
        runtime: dir.clone(),
        state: dir.join(".local/state"),
        home: dir,
        path: Vec::new(),
    });
    app.discord_panel = Panel::Shown;
    // Discord's window has the keyboard: the main window is not in front.
    let main = window::Id::unique();
    app.window = Some(main);
    let _ = app.update(Message::Front(main, false));
    let pad = |app: &mut App, press: Press| {
        let event = crate::pad::Event::Press(press, crate::pad::Kind::Xbox);
        let _ = app.update(Message::Pad(event));
    };
    let focus = app.focus;
    pad(&mut app, Press::Move(Direction::Down));
    assert_eq!(app.focus, focus, "nothing moves behind Discord");
    pad(&mut app, Press::Back);
    assert_eq!(app.discord_panel, Panel::Hidden);

    let _ = app.update(Message::Press(Press::Home));
    let status = Status {
        discord: Discord::Flatpak,
        ..Status::default()
    };
    let _ = app.update(Message::QuickRead(Box::new(status)));
    let _ = app.update(Message::QuickItem(Item::Discord));
    assert_eq!(app.discord_panel, Panel::Shown, "shown again");
    assert!(app.menu.is_none(), "the menu closes");
    let _ = app.update(Message::Press(Press::Home));
    let _ = app.update(Message::QuickItem(Item::Discord));
    assert_eq!(app.discord_panel, Panel::Hidden, "hidden, Discord running");

    // In its sign-in frame, A ends the frame and hides it.
    app.discord_panel = Panel::Shown;
    app.connecting = Some((crate::onboarding::Service::Discord, Instant::now()));
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.connecting.is_none());
    assert_eq!(app.discord_panel, Panel::Hidden);

    // From the account menu: shown again, the menu closed.
    let _ = app.update(Message::Activate(Target::Accounts));
    let _ = app.update(Message::Activate(Target::Account(
        super::accounts::Action::Discord,
    )));
    assert_eq!(app.discord_panel, Panel::Shown);
    assert!(app.account_menu.is_none());
}

/// Lot J-49: Discord says one state in the tile and in the menu's row. Without flatpak it is
/// greyed and A does nothing; open as a Flatpak, X on its tile ends it; its install failed,
/// the banner says « Réessayer », which installs it again.
#[test]
fn discord_has_one_state_and_its_tile_closes_it() {
    use crate::quick::{Discord, DiscordState, Item, Places, Status};
    use std::os::unix::fs::PermissionsExt as _;
    let mut app = app();
    let dir = std::env::temp_dir().join(format!("games-discord-state-{}", std::process::id()));
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    app.quick_places = Some(Places {
        runtime: dir.clone(),
        state: dir.join(".local/state"),
        home: dir.clone(),
        path: vec![bin.clone()],
    });

    app.discord = DiscordState::NoFlatpak;
    let _ = app.update(Message::Activate(Target::Accounts));
    assert!(
        !app.targets()
            .contains(&vec![Target::Account(super::accounts::Action::Discord)])
    );
    let _ = app.update(Message::Press(Press::Back));
    let _ = app.update(Message::Press(Press::Home));
    let _ = app.update(Message::QuickItem(Item::Discord));
    assert_eq!(app.discord_install, None, "nothing to install it with");
    assert_eq!(app.notice, None, "A does nothing");

    // Open as a Flatpak: X on its tile ends it.
    let flatpak = bin.join("flatpak");
    std::fs::write(
        &flatpak,
        "#!/bin/sh\necho \"$*\" > \"$(dirname \"$0\")/calls\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&flatpak, std::fs::Permissions::from_mode(0o755)).unwrap();
    app.discord = DiscordState::Open;
    let status = Status {
        discord: Discord::Flatpak,
        ..Status::default()
    };
    let _ = app.update(Message::QuickRead(Box::new(status)));
    app.menu.as_mut().unwrap().focus_on(&Item::Discord);
    assert!(
        app.quick_hints()
            .contains(&(look::Button::West, t::DISCORD_CLOSE))
    );
    let _ = app.update(Message::Press(Press::Options));
    assert_eq!(app.discord_state(), DiscordState::Installed);
    let calls = bin.join("calls");
    for _ in 0..100 {
        if calls.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        std::fs::read_to_string(&calls).unwrap(),
        format!("kill {}\n", crate::quick::DISCORD_FLATPAK)
    );
    assert!(
        !app.quick_hints()
            .contains(&(look::Button::West, t::DISCORD_CLOSE))
    );

    // Its install failed: « Réessayer ».
    let _ = app.update(Message::DiscordInstalled(Err("offline".into())));
    let _ = app.update(Message::Press(Press::Back));
    let failed = app.banner().expect("the failure");
    assert_eq!(failed.action, Target::InstallDiscord);
    assert_eq!(failed.label, t::RETRY.get());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// ADR 0066: « Quitter Discord » from its row of « Menu » too (X), after which it is never
/// started again; the RSI Launcher's row of « Accès rapide » brings its hidden window back
/// through the compositor.
#[test]
fn companions_are_quit_in_words_and_brought_back() {
    use crate::quick::{DiscordState, Item, Panel, Places, Status};
    use std::os::unix::fs::PermissionsExt as _;
    let mut app = app();
    let dir = std::env::temp_dir().join(format!("games-companions-{}", std::process::id()));
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(dir.join(".var/app").join(crate::quick::DISCORD_FLATPAK)).unwrap();
    let flatpak = bin.join("flatpak");
    std::fs::write(
        &flatpak,
        "#!/bin/sh\necho \"$*\" > \"$(dirname \"$0\")/calls\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&flatpak, std::fs::Permissions::from_mode(0o755)).unwrap();
    app.quick_places = Some(Places {
        runtime: dir.clone(),
        state: dir.join(".local/state"),
        home: dir.clone(),
        path: vec![bin.clone()],
    });

    app.discord = DiscordState::Open;
    let _ = app.update(Message::Activate(Target::Accounts));
    let discord = vec![Target::Account(super::accounts::Action::Discord)];
    let row = app.targets().iter().position(|r| *r == discord).unwrap();
    app.focus = Focus::at(row, 0);
    assert!(hinted(&app).contains(&(look::Button::West, t::DISCORD_CLOSE)));
    let _ = app.update(Message::Press(Press::Options));
    let calls = bin.join("calls");
    for _ in 0..100 {
        if calls.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        std::fs::read_to_string(&calls).unwrap(),
        format!("kill {}\n", crate::quick::DISCORD_FLATPAK)
    );
    assert_eq!(app.discord_state(), DiscordState::Installed);
    assert!(app.discord_quit, "quit in words: not started again");
    assert!(!hinted(&app).contains(&(look::Button::West, t::DISCORD_CLOSE)));
    let _ = app.update(Message::Press(Press::Back));

    let _ = app.update(Message::Press(Press::Home));
    let status = Status {
        launchers: vec![(crate::quick::COMPANIONS[0], Panel::Hidden)],
        ..Status::default()
    };
    let _ = app.update(Message::QuickRead(Box::new(status)));
    app.menu
        .as_mut()
        .unwrap()
        .focus_on(&Item::Launcher(crate::quick::RSI_LAUNCHER_KEY));
    assert!(
        app.quick_hints()
            .contains(&(look::Button::South, t::HINT_OPEN))
    );
    let _ = app.update(Message::QuickItem(Item::Launcher(
        crate::quick::RSI_LAUNCHER_KEY,
    )));
    assert!(app.menu.is_none(), "the menu closes");
    let asked = std::fs::read_to_string(dir.join(crate::quick::COMPANION_REQUEST_FILE));
    assert_eq!(asked.unwrap(), "show rsi-launcher\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The hints shown, as buttons and words.
fn hinted(app: &App) -> Vec<(look::Button, Tr)> {
    app.hints().iter().map(|h| (h.button, h.words)).collect()
}

#[test]
fn the_hints_follow_the_focused_part() {
    use look::Button::*;
    let mut app = app();
    let top = |main: Tr| {
        vec![
            (South, main),
            (West, t::HINT_OPTIONS),
            (North, t::SEARCH),
            (Start, t::HINT_MENU),
        ]
    };
    // The hero's « Jouer », at the top: B would do nothing, it is not hinted.
    assert_eq!(app.focused(), Some(Target::Play(id(1))));
    assert_eq!(hinted(&app), top(t::PLAY));
    // A cover: A opens its page, B goes back to the top.
    app.focus = Focus::at(1, 2);
    assert_eq!(app.focused(), Some(Target::Open(id(4))));
    let mut below = top(t::HINT_OPEN);
    below.push((East, t::HINT_TOP));
    assert_eq!(hinted(&app), below);
    // A grid taller than the screen: LT and RT page through it.
    for n in 13..=60 {
        app.full
            .games
            .push(listed(n, &format!("Jeu {n}"), false, 0));
    }
    let _ = app.update(Message::Press(Press::Next));
    app.focus = Focus::at(2, 0);
    assert!(hinted(&app).contains(&(Triggers, t::HINT_PAGE)));
    let _ = app.update(Message::Press(Press::Previous));
    assert!(
        !hinted(&app).contains(&(Triggers, t::HINT_PAGE)),
        "not on the home"
    );
    // A game's page: its main button, its options, B names the section it goes back to.
    let _ = app.update(Message::Activate(Target::Open(id(1))));
    assert_eq!(app.focused(), Some(Target::Play(id(1))));
    assert_eq!(
        hinted(&app),
        [
            (South, t::PLAY),
            (West, t::HINT_OPTIONS),
            (East, Tab::Home.label())
        ]
    );
    let _ = app.update(Message::Press(Press::Options));
    assert!(app.options.is_some(), "X: its « Options » panel");
    assert_eq!(
        hinted(&app),
        [(South, t::HINT_SELECT), (East, t::HINT_CLOSE)]
    );
    let _ = app.update(Message::Activate(Target::Setting(Action::Proton)));
    assert_eq!(
        hinted(&app),
        [(South, t::HINT_SELECT), (East, t::HINT_BACK)]
    );
    // A sheet held, then the account menu.
    let _ = app.update(Message::Press(Press::Back));
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    assert_eq!(
        hinted(&app),
        [(South, t::HINT_SELECT), (East, t::HINT_BACK)]
    );
    let _ = app.update(Message::Press(Press::Move(Direction::Up)));
    assert_eq!(hinted(&app), [(South, t::HINT_HOLD), (East, t::HINT_BACK)]);
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(app.focused(), Some(Target::Play(id(1))));
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    let _ = app.update(Message::Press(Press::Menu));
    assert!(app.account_menu.is_some(), "≡: the « Menu » panel");
    assert_eq!(
        hinted(&app),
        [(South, t::HINT_SELECT), (East, t::HINT_CLOSE)]
    );
    let _ = app.update(Message::Press(Press::Menu));
    assert!(app.account_menu.is_none());
    assert_eq!(
        app.focused(),
        Some(Target::Options(id(1))),
        "the focus given back where ≡ was pressed"
    );
    // The on-screen keyboard: the controller's map; a physical keyboard types itself.
    let _ = app.update(Message::Press(Press::Search));
    assert_eq!(
        hinted(&app),
        [
            (South, t::HINT_TYPE),
            (West, t::HINT_ERASE),
            (North, t::KEY_SPACE),
            (Start, t::HINT_RESULTS),
            (East, t::CANCEL)
        ]
    );
    let _ = app.update(Message::Typed("j".into()));
    assert_eq!(hinted(&app), [(South, t::HINT_RESULTS), (East, t::CANCEL)]);
}

#[test]
fn the_last_input_used_chooses_the_marks_and_the_ring() {
    let mut app = app();
    assert_eq!(
        app.input.now,
        Input::Keyboard,
        "nothing plugged in, nothing used"
    );
    assert!(app.is_focused(&Target::Play(id(1))));
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert_eq!(app.input.now, Input::Controller);
    let _ = app.update(Message::Pointer);
    assert_eq!(
        app.input.now,
        Input::Controller,
        "Steam's click from the controller"
    );
    app.last_pad = None;
    let _ = app.update(Message::Pointer);
    assert_eq!(app.input.now, Input::Pointer);
    assert!(
        !app.is_focused(&Target::Options(id(1))),
        "no ring under the pointer"
    );
    assert_eq!(app.focused(), Some(Target::Options(id(1))));
    let _ = app.update(Message::Key(Press::Move(Direction::Left)));
    assert_eq!(app.input.now, Input::Keyboard);
    assert!(
        app.is_focused(&Target::Play(id(1))),
        "a key shows the ring again"
    );
    // Held: the marks do not change under the finger.
    let _ = app.update(Message::Activate(Target::Open(id(3))));
    let _ = app.update(Message::Activate(Target::Options(id(3))));
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    let _ = app.update(Message::Key(Press::Move(Direction::Up)));
    let _ = app.update(Message::Key(Press::Select));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(app.input.now, Input::Keyboard);
}

#[test]
fn the_new_buttons_do_what_their_hints_say() {
    let mut app = app();
    for n in 13..=60 {
        app.full
            .games
            .push(listed(n, &format!("Jeu {n}"), false, 0));
    }
    // LT, RT: a screen of the library's grid; Home, End: its ends.
    let _ = app.update(Message::Press(Press::Next));
    app.focus = Focus::at(1, 1);
    let shown = app.grid_shown(false);
    let _ = app.update(Message::Press(Press::PageDown));
    assert_eq!(app.focus, Focus::at(1 + shown, 1));
    let _ = app.update(Message::Press(Press::PageUp));
    let _ = app.update(Message::Press(Press::PageUp));
    assert_eq!(app.focus, Focus::at(1, 1));
    let _ = app.update(Message::Key(Press::Last));
    assert_eq!(app.focused(), Some(Target::Open(id(60))));
    let _ = app.update(Message::Key(Press::First));
    assert_eq!(app.focus, Focus::at(1, 0));
    // ⧉: the filter and sort bar, and back.
    let _ = app.update(Message::Press(Press::View));
    assert_eq!(app.focus, Focus::at(0, 0));
    let _ = app.update(Message::Press(Press::View));
    assert_eq!(app.focus, Focus::at(1, 0));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    // X on a cover: the game's « Options » over the library, B closes it on the cover; Y: the
    // search.
    let _ = app.update(Message::Press(Press::Options));
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    assert_eq!(
        app.options.as_ref().map(|o| o.id.clone()),
        Some(app.full.games[0].id.clone())
    );
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.options.is_none());
    assert_eq!(app.focus, Focus::at(1, 0));
    let _ = app.update(Message::Press(Press::Search));
    assert!(app.keyboard.is_some());
}

/// Lot J-42: X opens the « Options » panel of the focused game, wherever it is; its rows do what
/// they say, the Proton version on a second page, the counter kept and given to MangoHud.
/// Lot Q-321: Detroit: Become Human ended at once in the game mode and ran on the desktop, whose
/// launcher starts Steam's client on the dedicated card. The game mode's interface now starts it
/// the same way, and gives MangoHud to a game in its own launch options when its counter is on or
/// a frame limit is chosen, never otherwise, never to the client: what a game starts with, its
/// launch options over its client's environment, is the same in both modes.
#[test]
fn a_game_starts_with_the_same_variables_in_both_modes_mangohud_only_when_wanted() {
    use crate::offload::{CARD_MARK, Card, Cards};
    let dir = std::env::temp_dir().join(format!("games-mangohud-q321-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(dir.join("bin/mangohud"), "#!/bin/sh\n").unwrap();
    let places = crate::quick::Places {
        runtime: dir.join("run"),
        home: dir.clone(),
        state: dir.join("state"),
        path: vec![dir.join("bin")],
    };
    let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    // The owner's laptop: the RTX's variables, as the Games interface writes them.
    let rtx = vec![
        pair("__NV_PRIME_RENDER_OFFLOAD", "1"),
        pair("__VK_LAYER_NV_optimus", "NVIDIA_only"),
        pair("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
        pair("MESA_VK_DEVICE_SELECT", "10de:2520"),
        pair("DXVK_FILTER_DEVICE_NAME", "NVIDIA"),
        pair("VKD3D_FILTER_DEVICE_NAME", "NVIDIA"),
    ];
    let mut app = app();
    app.quick_places = Some(places.clone());
    app.counter.mangohud = Some(places.mangohud());
    app.gpu = Cards {
        dedicated: rtx.clone(),
        ..Cards::default()
    };
    let detroit = id(1);
    let mut card = rtx.clone();
    card.push(pair(CARD_MARK, Card::Dedicated.key()));
    let mangohud = vec![
        pair("MANGOHUD", "1"),
        pair(
            "MANGOHUD_CONFIGFILE",
            &places.mangohud().display().to_string(),
        ),
    ];

    // Its counter off, no frame limit: no MangoHud, the card alone.
    assert_eq!(app.game_variables(&detroit), card);
    // Its counter on: MangoHud first, the card after it, the mark last.
    app.counter.games.push(detroit.clone());
    assert_eq!(
        app.game_variables(&detroit),
        [mangohud.clone(), card.clone()].concat()
    );
    app.counter.games.clear();
    // A frame limit: MangoHud, which holds it, hidden.
    crate::quick::write_fps(&places.mangohud(), 60).unwrap();
    assert!(!crate::quick::read_shown(&places.mangohud()));
    assert_eq!(
        app.game_variables(&detroit),
        [mangohud.clone(), card.clone()].concat()
    );
    crate::quick::write_fps(&places.mangohud(), 0).unwrap();
    assert_eq!(app.game_variables(&detroit), card);
    // A machine with one card: MangoHud alone, closed by the mark.
    app.counter.games.push(detroit.clone());
    app.gpu = Cards::default();
    assert_eq!(
        app.game_variables(&detroit),
        [mangohud.clone(), vec![pair(CARD_MARK, "none")]].concat()
    );
    // Without MangoHud installed: nothing of it.
    app.counter.mangohud = None;
    assert!(app.game_variables(&detroit).is_empty());

    // What the game starts with: its launch options over its client's environment. Both
    // modes start Steam's client the same way, from its entry (`PrefersNonDefaultGPU=true`)
    // through `sherlockos-gpu-run`, which gives it the dedicated card's offload: the desktop's
    // launcher (`dock::launch::runner_for`), the game mode's interface (`offload::steam_runner`).
    let started = |client: &[(String, String)], options: &[(String, String)]| {
        let mut env: std::collections::BTreeMap<String, String> = client.iter().cloned().collect();
        env.extend(options.iter().cloned());
        env
    };
    let chips = [
        sherlock_ui::gpu::Chip {
            vendor: 0x10de,
            driver: "nvidia".into(),
            boot_vga: false,
        },
        sherlock_ui::gpu::Chip {
            vendor: 0x1002,
            driver: "amdgpu".into(),
            boot_vga: true,
        },
    ];
    let offload: Vec<(String, String)> = sherlock_ui::gpu::dedicated_environment(&chips)
        .unwrap()
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    assert_eq!(offload, rtx[..3], "the RTX's offload");
    let valve = "[Desktop Entry]\nType=Application\nName=Steam\nExec=steam %U\n\
                 PrefersNonDefaultGPU=true\n";
    let entry = mime_apps::entry::parse("steam.desktop", std::path::Path::new("/s"), valve, &[]);
    let runner = crate::offload::runner_from(entry.as_ref(), "/gpu-run".into(), offload.clone())
        .expect("Valve's entry prefers the dedicated card");
    assert!(app.offload.is_empty(), "nothing else for every game");
    let game_mode: Vec<(String, String)> = [runner.env.clone(), app.offload.clone()].concat();
    let desktop = offload.clone();
    app.counter.mangohud = Some(places.mangohud());
    app.gpu = Cards {
        dedicated: rtx.clone(),
        ..Cards::default()
    };
    for on in [false, true] {
        app.counter.games = if on {
            vec![detroit.clone()]
        } else {
            Vec::new()
        };
        let options = app.game_variables(&detroit);
        let (game, desk) = (started(&game_mode, &options), started(&desktop, &options));
        assert_eq!(game, desk, "the counter {on}: the same in both modes");
        assert_eq!(game.contains_key("MANGOHUD"), on, "{game:?}");
        assert_eq!(
            game.get("__NV_PRIME_RENDER_OFFLOAD").map(String::as_str),
            Some("1")
        );
    }
    // The interface starts the game with MangoHud: its counter and frame limit act at once over
    // it; over a game started without it, at its next launch.
    app.quick.running = Some(detroit.clone());
    app.mangohud_in = None;
    assert!(app.mangohud_later(&detroit));
    app.mangohud_in = Some(detroit.clone());
    assert!(!app.mangohud_later(&detroit));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_options_panel_sets_the_game() {
    use super::options::{Line, Page};
    let dir = std::env::temp_dir().join(format!("games-options-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mangohud = dir.join("mangohud.conf");
    crate::quick::write_fps(&mangohud, 0).unwrap();
    let mut app = app();
    app.counter.mangohud = Some(mangohud.clone());
    app.full.tools = vec![games::source::Tool {
        name: "proton_9".into(),
        display: "Proton 9.0".into(),
    }];
    let row = |a: Action| vec![Target::Setting(a)];
    // From « Jouer » on the home: the panel over it, its first row focused.
    let _ = app.update(Message::Press(Press::Options));
    assert_eq!(app.screen, Screen::Tab(Tab::Home));
    assert_eq!(app.focused(), Some(Target::Setting(Action::Favorite)));
    assert_eq!(app.targets()[2], row(Action::Counter));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(app.favorites, [id(1)], "at once, the panel open");
    assert!(app.options.is_some());
    // The Proton version: its page, Steam's own choice checked, then a version chosen.
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(app.options.as_ref().map(|o| o.page), Some(Page::Proton));
    assert_eq!(
        app.targets(),
        [
            row(Action::Tool(None)),
            row(Action::Tool(Some("proton_9".into())))
        ]
    );
    assert_eq!(app.focused(), Some(Target::Setting(Action::Tool(None))));
    // Over a game running, Steam is not stopped for it.
    app.quick.running = Some(id(2));
    let _ = app.update(Message::Activate(Target::Setting(Action::Tool(Some(
        "proton_9".into(),
    )))));
    assert!(app.busy.is_none());
    assert_eq!(app.notice.as_deref(), Some(t::OPTIONS_PROTON_RUNNING.get()));
    assert_eq!(app.focused(), Some(Target::Setting(Action::Proton)));
    app.quick.running = None;
    let _ = app.update(Message::Activate(Target::Setting(Action::Proton)));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(
        app.busy.as_ref().map(|b| b.label.as_str()),
        Some(t::STEAM_RESTART.get()),
        "written with Steam's client stopped"
    );
    app.busy = None;
    // The counter: kept for this game, MangoHud's overlay shown at once over it running.
    app.quick.running = Some(id(1));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.counter.on(&id(1)));
    assert!(crate::quick::read_shown(&mangohud));
    // B closes it, the focus back where it was: « Jouer », now « Revenir au jeu » over it
    // running.
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.options.is_none());
    assert_eq!(app.focused(), Some(Target::Play(id(1))));
    assert_eq!(app.play_label(&id(1)), t::BACK_TO_GAME);
    // Another game starts: the overlay hidden for it.
    app.counter.apply(Some(&id(2)));
    assert!(!crate::quick::read_shown(&mangohud));
    // Never launched: « Demander à Sherlock » shown, not chosen.
    app.full.games[2].last_played = None;
    let _ = app.update(Message::Activate(Target::Options(id(3))));
    assert!(
        app.option_lines()
            .contains(&Line::Item(Action::Sherlock, false))
    );
    assert!(!app.targets().contains(&row(Action::Sherlock)));
    let _ = app.update(Message::Activate(Target::Back));
    // A download: no files to verify nor to remove yet.
    let _ = app.update(Message::Activate(Target::Tab(Tab::Downloads)));
    let _ = app.update(Message::Activate(Target::Open(id(5))));
    let _ = app.update(Message::Press(Press::Options));
    assert_eq!(
        app.targets(),
        [
            row(Action::Favorite),
            row(Action::Proton),
            row(Action::Counter)
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Lot J-40: no network is a banner on « Accueil » and « Téléchargements », not on
/// « Bibliothèque », with « Wi-Fi » that opens « Accès rapide »; a failure comes first, and
/// another action puts it away.
#[test]
fn the_banner_says_the_failure_first_then_what_lasts() {
    let mut app = app();
    app.quick.online = Some(false);
    let offline = app.banner().expect("no network");
    assert_eq!(offline.action, Target::QuickAccess);
    let _ = app.update(Message::Activate(Target::Tab(Tab::Library)));
    assert_eq!(app.banner(), None, "installed games still start");
    let _ = app.update(Message::Done(Err(crate::notice::Failure::Proton)));
    let failed = app.banner().expect("the failure");
    assert_eq!(
        (failed.tone, failed.action),
        (crate::notice::Tone::Error, Target::Dismiss)
    );
    let _ = app.update(Message::Activate(Target::Tab(Tab::Home)));
    assert_eq!(app.banner(), Some(offline));
}

/// Issue #930: a game uninstalled in Steam itself. The library is read again when the sources'
/// stamp changes (not before one was seen), and the page of the game stays open, « Non installé ».
#[test]
fn a_game_uninstalled_in_steam_reads_the_library_again() {
    let mut app = app();
    let quick = |stamp| Quick {
        signed_in: true,
        stamp,
        ..Quick::default()
    };
    let _ = app.refreshed(quick(Some(1)));
    let same = app.refreshed(quick(Some(1)));
    let base = same.units();
    let changed = app.refreshed(quick(Some(2)));
    assert_eq!(changed.units(), base + 1, "the manifests changed: read");

    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    let _ = app.update(Message::Press(Press::Select));
    let open = match &app.screen {
        Screen::Game(id) => id.clone(),
        other => panic!("a game page expected, not {other:?}"),
    };
    assert!(app.game(&open).is_some_and(|g| g.installed));
    let mut full = app.full.clone();
    full.games.iter_mut().for_each(|g| {
        if g.id == open {
            g.installed = false;
        }
    });
    let _ = app.loaded(full);
    assert_eq!(app.screen, Screen::Game(open.clone()), "the page stays");
    assert!(app.game(&open).is_some_and(|g| !g.installed));
    let mut full = app.full.clone();
    full.games.retain(|g| g.id != open);
    let _ = app.loaded(full);
    assert_eq!(
        app.screen,
        Screen::Tab(Tab::Library),
        "gone: back to the library"
    );
    assert!(app.focused().is_some());
}

/// Lot J-48, issue #877: « Revenir au bureau » ended the game running, the downloads and
/// Discord without a question. It asks when one of them would be lost, « Rester » focused; B
/// stays; a game running is closed only by holding A. Nothing at stake: the mode is left at once.
#[test]
fn leaving_the_mode_asks_when_something_would_be_lost() {
    use super::accounts::Action as Row;
    use super::leave::Answer;
    // From « Menu », a download under way: a plain question.
    let mut app = super::tests::app();
    let _ = app.update(Message::Press(Press::Menu));
    let _ = app.update(Message::Activate(Target::Account(Row::Desktop)));
    let leave = app.leave.clone().expect("asked");
    assert_eq!(
        (leave.game, leave.downloads, leave.discord),
        (None, 1, false)
    );
    assert_eq!(leave.focus, Answer::Stay);
    assert_eq!(
        app.at_stake().lines(),
        ["1 téléchargement s'arrête. Il reprend au prochain démarrage de Steam."]
    );
    assert!(app.switching.is_none(), "not left yet");
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.leave.is_none() && app.switching.is_none(), "« Rester »");
    assert!(app.account_menu.is_some(), "back to the menu");
    let _ = app.update(Message::Activate(Target::Account(Row::Desktop)));
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.leave.is_none() && app.switching.is_none(), "B stays");
    let _ = app.update(Message::Activate(Target::Account(Row::Desktop)));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    assert!(!app.holding_needed(), "no game: pressed");
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.leave.is_none() && app.account_menu.is_none());
    assert!(app.switching.is_some(), "left");

    // Nothing at stake: no question.
    let mut app = super::tests::app();
    app.quick.downloads.clear();
    let _ = app.update(Message::Activate(Target::Desktop));
    assert!(app.leave.is_none());
    assert!(app.switching.is_some());

    // From « Accès rapide » over a game: held, and the guide button takes the question away.
    let mut app = super::tests::app();
    app.quick.running = Some(id(1));
    app.discord_panel = crate::quick::Panel::Hidden;
    let _ = app.update(Message::Press(Press::Home));
    let _ = app.update(Message::QuickRead(Box::default()));
    if let Some(menu) = &mut app.menu {
        menu.focus_on(&crate::quick::Item::Desktop);
    }
    let _ = app.update(Message::Press(Press::Select));
    let leave = app.leave.clone().expect("asked");
    assert_eq!(leave.game.as_deref(), Some("Jeu 1"));
    assert!(leave.discord && leave.held());
    assert_eq!(app.at_stake().lines().len(), 3);
    assert!(app.menu.is_some(), "over the panel");
    let _ = app.update(Message::Press(Press::Home));
    assert!(app.leave.is_none() && app.menu.is_none());
    let _ = app.update(Message::Press(Press::Home));
    if let Some(menu) = &mut app.menu {
        menu.focus_on(&crate::quick::Item::Desktop);
    }
    let _ = app.update(Message::Press(Press::Select));
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    assert!(app.holding_needed());
    assert_eq!(app.hints()[0].words, look::text::HINT_HOLD);
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.expect("held");
    let _ = app.update(Message::Released(Press::Select));
    assert!(app.leave.is_some(), "let go too early");
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.unwrap_or(since);
    let _ = app.update(Message::Frame(since + look::HOLD));
    assert!(app.leave.is_none() && app.menu.is_none());
    assert!(app.switching.is_some(), "left once held");
    // A second request while the switch is under way does nothing.
    app.quick.running = None;
    app.discord_panel = crate::quick::Panel::Closed;
    let _ = app.update(Message::Activate(Target::Desktop));
    assert!(app.leave.is_none());
}

/// Lot J-45 (#864): « Téléchargements » in three groups, the buttons on the rows, no global
/// pause (it stopped Steam's client, and a game running with it). A download under way is
/// cancelled held; a game waiting, at once. A download that ends installed shows in
/// « Terminés » with « Jouer »; one cancelled does not.
#[test]
fn downloads_show_three_groups_and_buttons_on_their_rows() {
    use super::downloads::Group;
    let mut app = app();
    app.clock = Some("21:12".into());
    let progress = |status, done| Progress {
        status,
        done,
        total: 100,
    };
    let quick = |downloads: Vec<(Id, Progress)>| Quick {
        downloads,
        signed_in: true,
        ..Quick::default()
    };
    let _ = app.refreshed(quick(vec![
        (id(5), progress(Status::Downloading, 25)),
        (id(6), progress(Status::Queued, 0)),
        (id(7), progress(Status::Queued, 0)),
    ]));
    let _ = app.update(Message::Activate(Target::Tab(Tab::Downloads)));
    let groups: Vec<(Group, usize)> = app
        .download_groups()
        .iter()
        .map(|(g, games)| (*g, games.len()))
        .collect();
    assert_eq!(groups, [(Group::Running, 1), (Group::Next, 2)]);
    assert_eq!(
        app.targets(),
        [
            vec![Target::Open(id(5)), Target::CancelDownload(id(5))],
            vec![Target::Open(id(6)), Target::CancelDownload(id(6))],
            vec![Target::Open(id(7)), Target::CancelDownload(id(7))],
        ],
        "no « Mettre en pause » row"
    );
    // « Annuler » on the download under way is held: a press only starts the hold.
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert_eq!(app.focused(), Some(Target::CancelDownload(id(5))));
    assert!(app.holding_needed());
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.hold.is_some());
    assert!(app.busy.is_none(), "nothing cancelled yet");
    let _ = app.update(Message::HoldEnd);
    // A waiting game's is not.
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    assert_eq!(app.focused(), Some(Target::CancelDownload(id(6))));
    assert!(!app.holding_needed());

    // 5 ends installed, 6 is cancelled (its manifest goes, the game is not installed).
    let _ = app.refreshed(quick(vec![(id(7), progress(Status::Downloading, 10))]));
    app.full.games[4].installed = true;
    let groups: Vec<(Group, Vec<Id>)> = app
        .download_groups()
        .iter()
        .map(|(g, games)| (*g, games.iter().map(|g| g.id.clone()).collect()))
        .collect();
    assert_eq!(
        groups,
        [(Group::Running, vec![id(7)]), (Group::Done, vec![id(5)])]
    );
    assert_eq!(app.finished_at(&id(5)), Some("21:12"));
    assert_eq!(
        app.targets()[1],
        [Target::Open(id(5)), Target::Play(id(5))],
        "« Jouer » on a finished one"
    );
    // The section's count is what still downloads.
    assert_eq!(app.downloads().len(), 1);
}

/// Lot J-45, after #913: `steam://install` does nothing on a game Steam paused, only Steam's
/// « Resume » takes it up again. « Reprendre » on its row and on its page asks the compositor
/// to press it (`resume <appid>`, the request of #915 and #917) and opens Steam's page of the
/// game, unseen.
#[test]
fn a_download_steam_paused_is_resumed_by_steams_own_button() {
    use install::{Answer, read_answer};
    let dir = std::env::temp_dir().join(format!("games-resume-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mark = dir.join(install::INSTALL_MARK);
    let mut app = app();
    let fake = Fake {
        games: app.full.games.clone(),
        page: true,
        ..Fake::default()
    };
    app.sources = Arc::new(vec![Box::new(fake)]);
    let paused = Progress {
        status: Status::Paused,
        done: 25,
        total: 100,
    };
    let quick = Quick {
        downloads: vec![(id(5), paused)],
        signed_in: true,
        ..Quick::default()
    };
    let _ = app.refreshed(quick.clone());
    let _ = app.update(Message::Activate(Target::Tab(Tab::Downloads)));
    assert_eq!(
        app.targets(),
        [vec![Target::Open(id(5)), Target::CancelDownload(id(5))]],
        "no way to press Steam's button: no « Reprendre »"
    );
    app.install_mark = Some(mark.clone());
    assert_eq!(
        app.targets(),
        [vec![
            Target::Open(id(5)),
            Target::ResumeIn(id(5)),
            Target::CancelDownload(id(5))
        ]]
    );
    let _ = app.update(Message::Activate(Target::Open(id(5))));
    assert_eq!(
        app.targets()[0],
        [Target::ResumeIn(id(5)), Target::CancelDownload(id(5))]
    );
    let _ = app.update(Message::Activate(Target::ResumeIn(id(5))));
    assert_eq!(std::fs::read_to_string(&mark).unwrap(), "resume 5\n");
    assert_eq!(read_answer(&mark, 5), Some(Answer::Waiting));
    assert_eq!(app.notice.as_deref(), Some(t::RESUME_STARTING.get()));
    std::fs::write(&mark, "accepted 5\n").unwrap();
    let running = Quick {
        downloads: vec![(
            id(5),
            Progress {
                status: Status::Downloading,
                ..paused
            },
        )],
        ..quick
    };
    let _ = app.refreshed(running);
    assert_eq!(app.notice.as_deref(), Some(t::RESUME_STARTED.get()));
    assert!(!mark.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Lot G-10: « Ajouter un jeu », a page of « Menu »: the program chosen proposes its name, the
/// name typed on the keyboard beside the panel, the game added and its source found, then
/// « Retirer de la bibliothèque » in its « Options ».
#[test]
fn a_game_is_added_by_hand_from_the_menu() {
    use super::accounts::{Action as Row, Line, Page};
    use super::add::Pick;
    use games::source::manual;
    let dir = std::env::temp_dir().join(format!("games-app-add-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let exe = dir.join("Jeux/Hollow Knight/x64/hollow_knight.exe");
    std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
    std::fs::write(&exe, b"MZ\x90\0").unwrap();
    let places = games::source::Places::at(&dir, &dir, &dir.join("bin"));
    let mut app = app();
    let _ = app.update(Message::Activate(Target::Accounts));
    assert!(
        !app.menu_lines().contains(&Line::Item(Row::AddGame, true)),
        "no session's folders, no row"
    );
    app.places = Some(places.clone());
    assert!(app.menu_lines().contains(&Line::Item(Row::AddGame, true)));
    let _ = app.update(Message::Activate(Target::Account(Row::AddGame)));
    let page = |app: &App| app.account_menu.as_ref().map(|m| m.page);
    assert_eq!(page(&app), Some(Page::Add));
    assert_eq!(app.focused(), Some(Target::Account(Row::AddProgram)));
    assert!(
        app.menu_lines()
            .contains(&Line::Item(Row::AddConfirm, false)),
        "nothing to add yet"
    );
    // The chooser cancelled, then failed: nothing chosen, the failure said.
    let _ = app.update(Message::Picked(Pick::Program, Ok(None)));
    assert!(app.draft().unwrap().program.is_none());
    let _ = app.update(Message::Picked(Pick::Cover, Err(Failure::Chooser)));
    assert_eq!(app.notice, Some(Failure::Chooser.sentence()));
    // The program: its folder's name proposed, past `x64`.
    let (_, _, _, name) = manual::program_of(&places, &exe).unwrap();
    let _ = app.update(Message::Picked(
        Pick::Program,
        Ok(Some((exe.clone(), Some(name)))),
    ));
    assert_eq!(app.draft().unwrap().name, "Hollow Knight");
    assert!(
        app.menu_lines()
            .contains(&Line::Item(Row::AddConfirm, true))
    );
    // The name: B leaves it as it was, a physical keyboard types into it, Enter keeps it.
    let _ = app.update(Message::Activate(Target::Account(Row::AddName)));
    assert!(app.naming());
    assert_eq!(app.targets(), app.account_targets(), "the keys");
    assert_eq!(app.targets()[0].len(), 10);
    let _ = app.update(Message::Typed(" 2".into()));
    let _ = app.update(Message::Press(Press::Back));
    assert!(!app.naming());
    assert_eq!(app.draft().unwrap().name, "Hollow Knight");
    assert_eq!(app.focused(), Some(Target::Account(Row::AddName)));
    let _ = app.update(Message::Activate(Target::Account(Row::AddName)));
    let _ = app.update(Message::Typed(" 2".into()));
    let _ = app.update(Message::Key(Press::Select));
    assert!(!app.naming());
    assert_eq!(app.draft().unwrap().name, "Hollow Knight 2");
    // Another program chosen keeps the name typed.
    let _ = app.update(Message::Picked(
        Pick::Program,
        Ok(Some((exe.clone(), Some("Autre".into())))),
    ));
    assert_eq!(app.draft().unwrap().name, "Hollow Knight 2");
    // B: back to the first page, on its row.
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(page(&app), Some(Page::Main));
    assert_eq!(app.focused(), Some(Target::Account(Row::AddGame)));
    // Added (`manual::add` runs off the thread): the library shows, the source is found.
    let added = manual::add(&places, &exe, "Hollow Knight 2", None).unwrap();
    let _ = app.update(Message::Added(Ok((
        added.clone(),
        "Hollow Knight 2".into(),
    ))));
    assert!(app.account_menu.is_none());
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    assert!(
        app.notice
            .as_deref()
            .is_some_and(|n| n.contains("Hollow Knight 2"))
    );
    assert!(app.sources.iter().any(|s| s.key() == manual::KEY));
    let _ = app.update(Message::Added(Err(Failure::AddGame)));
    assert_eq!(app.notice, Some(Failure::AddGame.sentence()));
    // Its « Options »: « Retirer de la bibliothèque », not « Désinstaller ».
    let sources = app.sources.clone();
    let mut full = Full {
        games: sources.iter().flat_map(|s| s.games()).collect(),
        signed_in: true,
        ..Full::default()
    };
    for source in sources.iter() {
        full.capabilities
            .insert(source.key().to_owned(), source.capabilities());
    }
    let _ = app.loaded(full);
    let _ = app.update(Message::Activate(Target::Options(added.clone())));
    let lines = app.option_lines();
    assert!(lines.contains(&super::options::Line::Item(Action::Remove, true)));
    assert!(!lines.contains(&super::options::Line::Item(Action::Uninstall, true)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The RSI Launcher's source (lot G-08b): Star Citizen, whose install failed or which leaves
/// its files behind when uninstalled.
#[derive(Debug, Default)]
pub struct Rsi {
    pub game: Option<Listed>,
    pub downloads: Vec<(Id, Progress)>,
    pub leftovers: Option<games::source::Leftovers>,
}

impl Source for Rsi {
    fn key(&self) -> &'static str {
        "rsi"
    }

    fn name(&self) -> &'static str {
        "RSI Launcher"
    }

    fn launcher(&self) -> Option<Launch> {
        Some(Launch {
            program: "/bin/true".into(),
            args: vec!["open".into()],
        })
    }

    fn install(&self) -> Install {
        Install::Native
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            uninstall: true,
            ..Capabilities::default()
        }
    }

    fn games(&self) -> Vec<Listed> {
        self.game.clone().into_iter().collect()
    }

    fn downloads(&self) -> Vec<(Id, Progress)> {
        self.downloads.clone()
    }

    fn launch(&self, _id: &Id) -> Result<Launch, Error> {
        Err(Error::Missing("launcher"))
    }

    fn leftovers(&self, _id: &Id) -> Option<games::source::Leftovers> {
        self.leftovers
    }

    fn install_log(&self, _id: &Id) -> Option<std::path::PathBuf> {
        Some("/var/empty/star-citizen-install.log".into())
    }
}

fn star_citizen() -> Id {
    Id::new("rsi", "star-citizen")
}

/// An interface on the RSI Launcher's source alone.
fn rsi_app(rsi: Rsi) -> App {
    let games: Vec<Listed> = rsi.game.clone().into_iter().collect();
    let downloads = rsi.downloads.clone();
    let capabilities = rsi.capabilities();
    let mut app = App::with_sources(Arc::new(vec![Box::new(rsi)]), false);
    let mut full = Full {
        games,
        signed_in: true,
        ..Full::default()
    };
    full.capabilities.insert("rsi".into(), capabilities);
    let _ = app.loaded(full);
    let _ = app.refreshed(Quick {
        downloads,
        signed_in: true,
        ..Quick::default()
    });
    app
}

fn star_citizen_listed(installed: bool) -> Listed {
    Listed {
        id: star_citizen(),
        name: "Star Citizen".into(),
        installed,
        size: None,
        last_played: None,
        playtime: None,
        install: Install::Native,
    }
}

/// Lot G-08b: an install that failed stays in « Téléchargements » and on its page with why,
/// where its log is, and « Réessayer »; its launcher's tile says it; « Options » removes it.
#[test]
fn a_failed_install_says_why_and_offers_to_try_again() {
    use games::source::Fault;
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let failed = Progress {
        status: Status::Failed(Fault::Space),
        done: 0,
        total: 0,
    };
    let mut app = rsi_app(Rsi {
        game: Some(star_citizen_listed(false)),
        downloads: vec![(star_citizen(), failed)],
        ..Rsi::default()
    });
    let _ = app.update(Message::Activate(Target::Tab(Tab::Downloads)));
    assert_eq!(
        app.targets(),
        [vec![
            Target::Open(star_citizen()),
            Target::Reinstall(star_citizen())
        ]],
        "« Réessayer », no « Annuler » that would remove the prefix"
    );
    assert_eq!(
        app.state_line(&star_citizen()),
        "Il n'y a pas assez d'espace libre sur le disque. Libère de la place, puis réessaie."
    );
    assert_eq!(
        app.install_log_line(&star_citizen()).as_deref(),
        Some("Journal\u{a0}: /var/empty/star-citizen-install.log")
    );
    assert_eq!(
        app.launcher_words("rsi", "RSI Launcher").1,
        sherlock_ui::games::text::INSTALL_FAILED.get()
    );
    assert!(!app.launcher_failed("lutris"));
    // Its page: « Réessayer » first, then « Options », which can uninstall it.
    let _ = app.update(Message::Activate(Target::Open(star_citizen())));
    assert_eq!(
        app.game_targets(&star_citizen())[0],
        [
            Target::Reinstall(star_citizen()),
            Target::Options(star_citizen())
        ]
    );
    let _ = app.update(Message::Activate(Target::Options(star_citizen())));
    assert!(
        app.option_targets()
            .contains(&vec![Target::Setting(Action::Uninstall)])
    );
    // « Réessayer » opens the launcher's helper, which installs again.
    let _ = app.update(Message::Activate(Target::Reinstall(star_citizen())));
    sherlock_ui::i18n::set_thread_language(None);
}

/// Lot G-08b: Star Citizen's uninstall keeps its files (about 100 GB) unless « Tout
/// supprimer », held as « Désinstaller », is chosen.
#[test]
fn an_uninstall_keeps_the_games_files_or_deletes_everything() {
    let mut app = rsi_app(Rsi {
        game: Some(star_citizen_listed(true)),
        leftovers: Some(games::source::Leftovers {
            kept: Some(Some(93_000_000_000)),
            old: true,
        }),
        ..Rsi::default()
    });
    let _ = app.update(Message::Activate(Target::Open(star_citizen())));
    let _ = app.update(Message::Activate(Target::Options(star_citizen())));
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    assert_eq!(app.sheet, Some(Sheet::Uninstall));
    assert_eq!(
        app.targets(),
        [
            vec![Target::Confirm],
            vec![Target::ConfirmAll],
            vec![Target::Back]
        ]
    );
    assert_eq!(app.focused(), Some(Target::Back), "« Annuler » first");
    assert!(!app.holding_needed());
    let _ = app.update(Message::Press(Press::Move(Direction::Up)));
    assert_eq!(app.focused(), Some(Target::ConfirmAll));
    assert!(app.holding_needed(), "held, never pressed");
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.unwrap();
    let _ = app.update(Message::Frame(since + look::HOLD / 2));
    assert_eq!(app.sheet, Some(Sheet::Uninstall));
    let _ = app.update(Message::Frame(since + look::HOLD));
    assert_eq!(app.sheet, None, "deleting everything");
    assert!(app.busy.is_some());

    // Nothing left behind: « Désinstaller » alone, as any game's.
    let mut app = rsi_app(Rsi {
        game: Some(star_citizen_listed(true)),
        ..Rsi::default()
    });
    let _ = app.update(Message::Activate(Target::Open(star_citizen())));
    let _ = app.update(Message::Activate(Target::Options(star_citizen())));
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    assert_eq!(app.targets(), [vec![Target::Confirm], vec![Target::Back]]);
}

/// Heroic, still to install by its helper (lot G-11).
#[derive(Debug, Default)]
pub struct HeroicToInstall(games::source::LauncherState);

impl Source for HeroicToInstall {
    fn key(&self) -> &'static str {
        games::source::heroic::KEY
    }

    fn name(&self) -> &'static str {
        "Heroic"
    }

    fn launcher(&self) -> Option<Launch> {
        Some(Launch {
            program: "/usr/bin/sherlockos-heroic".into(),
            args: vec!["open".into()],
        })
    }

    fn launcher_state(&self) -> games::source::LauncherState {
        self.0
    }

    fn install(&self) -> Install {
        Install::Flatpak
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    fn games(&self) -> Vec<Listed> {
        Vec::new()
    }

    fn launch(&self, _id: &Id) -> Result<Launch, Error> {
        Err(Error::Missing("launcher"))
    }
}

/// Lot G-11: « Lanceurs » offers Heroic with its stores, to install first, then to open; while
/// its helper installs it, the tile says how far.
#[test]
fn heroic_s_tile_installs_it_then_opens_it() {
    use games::source::LauncherState;
    let mut app = app();
    let fake = Fake {
        games: app.full.games.clone(),
        ..Fake::default()
    };
    app.sources = Arc::new(vec![
        Box::new(fake),
        Box::new(HeroicToInstall(LauncherState::Missing)),
    ]);
    assert_eq!(app.launchers(), [("heroic", "Heroic")]);
    let rows = app.targets();
    assert_eq!(rows.last().unwrap(), &[Target::Launcher("heroic")]);
    let words = |app: &App| app.launcher_words("heroic", "Heroic");
    assert_eq!(
        words(&app),
        (
            t::HEROIC_LAUNCHER.get().to_owned(),
            t::INSTALL_LAUNCHER.get().to_owned()
        )
    );
    assert!(words(&app).0.contains("Epic, GOG, Amazon"));
    app.sources = Arc::new(vec![Box::new(HeroicToInstall(LauncherState::Installing(
        Some(40),
    )))]);
    assert_eq!(words(&app).1, look::installing_launcher(40));
    app.sources = Arc::new(vec![Box::new(HeroicToInstall(LauncherState::Installing(
        None,
    )))]);
    assert_eq!(words(&app).1, t::INSTALLING_LAUNCHER.get());
    app.sources = Arc::new(vec![Box::new(HeroicToInstall(LauncherState::Ready))]);
    assert_eq!(words(&app).1, t::OPEN_LAUNCHER.get());
    assert_eq!(
        app.launcher_words("lutris", "Lutris").0,
        "Lutris",
        "the others by their name"
    );
}

/// Lot J-59: « Paramètres » from « Menu » covers the interface; the sections move with up and
/// down and with LB RB, right enters the rows, B goes back to the sections, then to « Menu » on
/// its row. From « Accès rapide », it shows in that surface: B gives the panel back, the guide
/// button closes both. « Éteindre » there is held.
#[test]
fn the_settings_open_from_the_menu_and_from_quick_access() {
    use super::accounts::Action;
    use crate::settings::{Item, Origin, Pane, Section};
    let mut app = app();
    let _ = app.update(Message::Press(Press::Menu));
    app.focus = app.place_of(&Target::Account(Action::Settings)).unwrap();
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.account_menu.is_none() && app.settings_active());
    let status = crate::settings::Status {
        sound: Some(system_services::audio::Sound {
            volume: 40,
            muted: false,
        }),
        ..crate::settings::Status::default()
    };
    let _ = app.update(Message::SettingsRead(Box::new(status.clone())));
    let page = |app: &App| app.settings.clone().unwrap();
    assert_eq!(page(&app).current(), Section::Wifi, "unread, Wi-Fi first");
    let _ = app.update(Message::Press(Press::Move(Direction::Down)));
    assert_eq!(page(&app).current(), Section::Sound);
    let _ = app.update(Message::Press(Press::Move(Direction::Right)));
    assert_eq!(page(&app).focused(), Some(Item::Volume));
    let _ = app.update(Message::Press(Press::Next));
    assert_eq!(page(&app).current(), Section::Power);
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(page(&app).pane, Pane::Sections);
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.settings.is_none());
    assert_eq!(
        app.focused(),
        Some(Target::Account(Action::Settings)),
        "« Menu » again, on « Paramètres »"
    );
    let _ = app.update(Message::Press(Press::Menu));
    assert!(app.account_menu.is_none());

    // From « Accès rapide »: in its surface, B gives the panel back.
    let _ = app.update(Message::Press(Press::Home));
    let menu = app.menu.as_mut().unwrap();
    menu.focus_on(&crate::quick::Item::Settings(None));
    let _ = app.update(Message::Press(Press::Select));
    assert_eq!(page(&app).from, Origin::Quick);
    assert!(app.settings_active());
    let _ = app.update(Message::Press(Press::Back));
    assert!(app.settings.is_none() && app.menu.is_some());
    // « Plus de réglages » under the networks: on the Wi-Fi's rows.
    // (Its row is on the networks' page: `quick::tests`.)
    let _ = app.open_settings(Origin::Quick, Some(Section::Wifi));
    assert_eq!(page(&app).current(), Section::Wifi);
    assert_eq!(page(&app).pane, Pane::Rows);
    let _ = app.update(Message::Press(Press::Home));
    assert!(
        app.settings.is_none() && app.menu.is_none(),
        "the guide button closes both"
    );

    // « Éteindre »: held, not pressed.
    let _ = app.update(Message::Press(Press::Menu));
    app.focus = app.place_of(&Target::Account(Action::Settings)).unwrap();
    let _ = app.update(Message::Press(Press::Select));
    let _ = app.update(Message::SettingsRead(Box::new(status)));
    app.settings.as_mut().unwrap().show(Section::Power);
    app.settings.as_mut().unwrap().point(&Item::PowerOff);
    assert!(app.holding_needed());
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.expect("held");
    let _ = app.update(Message::Released(Press::Select));
    assert!(app.settings.is_some(), "let go early: nothing");
    let _ = app.update(Message::Press(Press::Select));
    let since = app.hold.unwrap_or(since);
    let _ = app.update(Message::Frame(since + look::HOLD));
    assert!(app.settings.is_none(), "held long enough: closed, asked");
}

/// Lot J-60: the game mode's polkit agent asks its password over the interface, typed on the
/// on-screen keyboard; ≡ sends it, B cancels; a game in front gets « Accès rapide »'s surface
/// for the question, closed once it is over.
#[test]
fn polkit_s_password_is_typed_with_the_controller() {
    use system_services::agent::{Asked, Event};
    let mut app = app();
    let (asked, mut answer) = Asked::new(
        "c1",
        "org.example.do",
        "Authentication is required",
        "joueur",
        false,
    );
    let _ = app.update(Message::Polkit(Event::Asked(asked)));
    assert!(app.auth.is_some());
    assert!(app.menu.is_none(), "the interface in front: over it");
    // A types the key focused (« a »), ≡ sends.
    let _ = app.update(Message::Press(Press::Select));
    let _ = app.update(Message::Press(Press::Select));
    let _ = app.update(Message::Press(Press::Home));
    assert!(app.menu.is_none(), "the question keeps the presses");
    let _ = app.update(Message::Press(Press::Menu));
    let typed = answer.try_recv().unwrap().unwrap().unwrap();
    assert_eq!(typed.as_str(), "aa");
    assert!(app.auth.as_ref().unwrap().checking);
    let _ = app.update(Message::Polkit(Event::Done("c1".into(), true)));
    assert!(app.auth.is_none());

    // A game in front: in « Accès rapide »'s surface, which closes after.
    app.front = false;
    let (asked, mut answer) = Asked::new(
        "c2",
        "org.example.do",
        "Authentication is required",
        "joueur",
        false,
    );
    let _ = app.update(Message::Polkit(Event::Asked(asked)));
    assert!(app.menu.is_some() && app.auth.as_ref().unwrap().opened_quick);
    let _ = app.update(Message::Press(Press::Back));
    assert_eq!(answer.try_recv().unwrap(), Some(None), "cancelled");
    let _ = app.update(Message::Polkit(Event::Done("c2".into(), false)));
    assert!(app.auth.is_none() && app.menu.is_none());
}

/// Lot UX-03: the interface takes the theme of the appearance file, at its start and when
/// it changes. Until this lot it read neither the theme nor the Accessibility settings, and
/// stayed dark and moving whatever Control Room said. (That following the file applies
/// « Réduire les animations » to the process is `appearance_config`'s; what the interface
/// does with it is `motion::tests::when_nothing_may_move_everything_is_at_its_end`.)
#[test]
fn the_theme_of_the_appearance_file_is_taken_when_it_changes() {
    use sherlock_ui::color::{self, Theme};
    let before = color::active();
    let mut app = app();
    for theme in [Theme::Light, Theme::Dark, Theme::Light] {
        let _ = app.update(Message::Theme(theme));
        assert_eq!(color::active(), theme);
    }
    color::set_active(before);
}

/// Lot UX-11: the uninstall sheet arrives when it opens, and a toast when it says something
/// new; a message that changes neither starts nothing again.
#[test]
fn a_sheet_that_opens_and_a_toast_that_speaks_arrive() {
    use sherlock_ui::motion::{Appear, Pose, set_thread_still};
    set_thread_still(Some(false));
    let mut app = rsi_app(Rsi {
        game: Some(star_citizen_listed(true)),
        ..Rsi::default()
    });
    let _ = app.update(Message::Activate(Target::Open(star_citizen())));
    let _ = app.update(Message::Activate(Target::Options(star_citizen())));
    assert_eq!(app.motion.sheet_pose(), Pose::REST);
    let _ = app.update(Message::Activate(Target::Setting(Action::Uninstall)));
    assert_eq!(app.sheet, Some(Sheet::Uninstall));
    let opened = app.motion.now;
    let first = app.motion.sheet_pose();
    assert_eq!((first.opacity, first.scale), (0.0, Appear::SHEET.scale));
    assert!(app.motion.moving(false), "frames come");
    // A move in the sheet does not start it again.
    let _ = app.update(Message::Frame(opened + Appear::SHEET.enter / 2));
    let _ = app.update(Message::Press(Press::Move(Direction::Up)));
    let half = app.motion.sheet_pose();
    assert!(half.opacity > 0.0 && half.opacity < 1.0, "{half:?}");
    let _ = app.update(Message::Frame(opened + Appear::SHEET.enter));
    assert_eq!(app.motion.sheet_pose(), Pose::REST);

    // A toast: it rises from below its place, and the same words said again do not move.
    assert_eq!(app.motion.toast_pose(), Pose::REST);
    let _ = app.update(Message::Captured(true));
    assert_eq!(app.notice.as_deref(), Some(t::CAPTURE_SAVED.get()));
    let said = app.motion.now;
    let first = app.motion.toast_pose();
    assert_eq!((first.opacity, first.offset), (0.0, Appear::TOAST.rise));
    let _ = app.update(Message::Frame(said + Appear::TOAST.enter / 2));
    let _ = app.update(Message::Captured(true));
    let half = app.motion.toast_pose();
    assert!(
        half.offset > 0.0 && half.offset < Appear::TOAST.rise,
        "{half:?}"
    );
    // Other words: it arrives again.
    let _ = app.update(Message::Captured(false));
    assert_eq!(app.motion.toast_pose().opacity, 0.0);
    set_thread_still(None);
}

/// Lot UX-32d: what is chosen, by a click or by A, is drawn pressed for `look::PRESS_HELD`,
/// then is itself again; A or Enter presses what has the focus.
#[test]
fn what_is_chosen_is_drawn_pressed_a_moment() {
    let mut app = rsi_app(Rsi {
        game: Some(star_citizen_listed(true)),
        ..Rsi::default()
    });
    let open = Target::Open(star_citizen());
    assert!(!app.shows_press(&open));
    let _ = app.update(Message::Activate(open.clone()));
    assert!(app.shows_press(&open), "chosen: pressed");
    assert!(!app.shows_press(&Target::Search), "only what was chosen");
    let _ = app.update(Message::Press(Press::Select));
    assert!(app.just_selected(), "A: what has the focus is pressed");
    std::thread::sleep(look::PRESS_HELD + std::time::Duration::from_millis(20));
    assert!(!app.shows_press(&open), "then itself again");
    assert!(!app.just_selected());
}
