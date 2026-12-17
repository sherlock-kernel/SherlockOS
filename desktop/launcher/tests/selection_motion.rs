//! The selection veil already on its row (lot Q-320), stepped frame by frame: at the opening,
//! when the results are replaced and when a late batch of results arrives, the veil is under
//! the selected row from the first frame, never coming from another place; only the arrows
//! slide it. A late batch keeps the selected result selected wherever it now is, and the panel
//! opens at its height, Sherlock's too.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use iced::futures::channel::{mpsc, oneshot};
use iced::window::Id;
use launcher::app::{self, Drawn, Key, Launcher, Message, Reloaded};
use launcher::service::{Inbox, Request};
use launcher::source::{Action, Command, Hit, Query, Source, Tile};
use sherlock_ui::launcher as look;
use sherlock_ui::motion;

/// Results a test changes from one batch to the next, given for any query and as the recent
/// ones of an empty search.
#[derive(Clone)]
struct Batch {
    section: &'static str,
    titles: Arc<Mutex<Vec<&'static str>>>,
}

impl Batch {
    fn new(section: &'static str, titles: &[&'static str]) -> Self {
        Self {
            section,
            titles: Arc::new(Mutex::new(titles.to_vec())),
        }
    }

    fn set(&self, titles: &[&'static str]) {
        *self.titles.lock().unwrap_or_else(PoisonError::into_inner) = titles.to_vec();
    }

    fn hits(&self, limit: usize) -> Vec<Hit> {
        self.titles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .take(limit)
            .map(|title| Hit {
                title: (*title).to_owned(),
                subtitle: None,
                tile: Tile::App(None),
                action: Action::Copy((*title).to_owned()),
                app: None,
                actions: Vec::new(),
            })
            .collect()
    }
}

impl Source for Batch {
    fn section(&self) -> &'static str {
        self.section
    }

    fn search(&self, _: &Query, limit: usize) -> Vec<Hit> {
        self.hits(limit)
    }

    fn recent(&self, limit: usize) -> Vec<Hit> {
        self.hits(limit)
    }
}

fn boxed(batches: &[&Batch]) -> Vec<Box<dyn Source>> {
    batches
        .iter()
        .map(|b| Box::new((*b).clone()) as Box<dyn Source>)
        .collect()
}

/// A launcher on `sources`, whose starts go nowhere, without the session's conversations.
fn launcher(sources: Vec<Box<dyn Source>>) -> Launcher {
    let spawn: app::Spawn = Arc::new(|_: &Command, _: Option<&str>| Ok(1));
    let dock = std::env::temp_dir().join(format!(
        "launcher-selection-{}/dock.conf",
        std::process::id()
    ));
    Launcher::new(sources, spawn)
        .with_dock_file(dock)
        .with_conversations(None)
}

/// A resident launcher on `sources`, hidden, opening on its recent results (lot A-54).
fn resident(sources: Vec<Box<dyn Source>>) -> Launcher {
    let reload: app::Reload = Arc::new(|| (Vec::new(), oneshot::channel().1));
    let (_, receiver) = mpsc::unbounded();
    launcher(sources)
        .idle()
        .resident(Inbox::from_receiver(receiver), reload)
}

/// The clock of a test: frames from one origin, always later than the real time, which the
/// launcher's clock never goes back from.
struct Clock {
    base: Instant,
    at: Duration,
}

impl Clock {
    fn new() -> Self {
        Self {
            base: Instant::now(),
            at: Duration::ZERO,
        }
    }

    /// The start of a step: after the last frame, which the launcher's clock reached, and
    /// after now.
    fn start(&mut self) {
        self.at = self.at.max(self.base.elapsed()) + Duration::from_millis(1);
    }

    /// A frame `ms` after the start of the step.
    fn frame(&self, launcher: &mut Launcher, ms: u64) {
        let _ = launcher.update(Message::Frame(
            self.base + self.at + Duration::from_millis(ms),
        ));
    }

    /// A while later, everything at rest.
    fn rest(&mut self, launcher: &mut Launcher) {
        self.at = self.at.max(self.base.elapsed()) + Duration::from_secs(2);
        self.frame(launcher, 0);
        assert!(!launcher.animating(), "at rest: {:?}", launcher.drawn());
        self.start();
    }
}

/// The instants of a transition looked at, from its start.
const FRAMES: [u64; 14] = [0, 8, 16, 24, 33, 50, 66, 83, 100, 133, 166, 200, 300, 600];

fn selected(launcher: &Launcher) -> Drawn {
    let index = launcher.selected;
    launcher
        .drawn()
        .into_iter()
        .find(|d| d.hit == Some(index))
        .unwrap_or_else(|| panic!("no row for the selection {index}"))
}

fn selected_title(launcher: &Launcher) -> String {
    launcher
        .hits()
        .nth(launcher.selected)
        .map(|h| h.title.clone())
        .unwrap_or_default()
}

/// The veil is under the selected row, and looks as it does.
fn assert_veil_on_its_row(launcher: &Launcher, name: &str, ms: u64) {
    let Some((veil, pose)) = launcher.veil() else {
        panic!("{name} +{ms} ms: no veil");
    };
    let row = selected(launcher);
    assert_eq!(
        veil, row.top,
        "{name} +{ms} ms: the veil is at {veil}, its row at {}",
        row.top
    );
    assert_eq!(
        pose, row.pose,
        "{name} +{ms} ms: the veil apart from its row"
    );
}

/// Every frame of a transition: the veil on its row.
fn step(launcher: &mut Launcher, clock: &mut Clock, name: &str, message: Message) {
    clock.start();
    let _ = launcher.update(message);
    for ms in FRAMES {
        clock.frame(launcher, ms);
        assert_veil_on_its_row(launcher, name, ms);
    }
    clock.rest(launcher);
    assert_veil_on_its_row(launcher, name, 9999);
}

/// The opening: the panel at its height, its rows at rest, the veil on the first row under
/// « Récents » from the first frame. Again after a selection moved and a closing, and when the
/// sources rebuilt for the opening bring the same results.
#[test]
fn an_opening_shows_the_veil_on_its_row_from_the_first_frame() {
    let apps = Batch::new("Applications", &["Alpha", "Beta", "Gamma"]);
    let mut launcher = resident(boxed(&[&apps]));
    let mut clock = Clock::new();
    for opening in 0..2 {
        clock.start();
        let _ = launcher.update(Message::Service(Request::Toggle));
        let _ = launcher.update(Message::Surface(Id::unique()));
        assert!(launcher.shown());
        assert_eq!(launcher.selected, 0);
        for ms in FRAMES {
            clock.frame(&mut launcher, ms);
            let name = format!("opening {opening}");
            assert_veil_on_its_row(&launcher, &name, ms);
            assert!(selected(&launcher).top > 0.0, "under its section's label");
            for item in launcher.drawn() {
                assert!(item.pose.is_rest(), "{name} +{ms} ms: {} arrives", item.key);
            }
            assert!(
                (launcher.drawn_height() - launcher.height()).abs() < 0.01,
                "{name} +{ms} ms: the panel grows"
            );
        }
        clock.rest(&mut launcher);
        // The sources rebuilt once the panel is open: the same results stay as they are.
        clock.start();
        let rebuilt = (boxed(&[&apps]), oneshot::channel().1);
        let _ = launcher.update(Message::Reloaded(Reloaded::new(rebuilt)));
        for ms in FRAMES {
            clock.frame(&mut launcher, ms);
            assert_veil_on_its_row(&launcher, "rebuilt", ms);
            for item in launcher.drawn() {
                assert!(
                    item.pose.is_rest(),
                    "rebuilt +{ms} ms: {} arrives",
                    item.key
                );
            }
        }
        // The user goes down, then closes.
        let _ = launcher.update(Message::Key(Key::Down));
        clock.rest(&mut launcher);
        let _ = launcher.update(Message::Service(Request::Toggle));
        clock.rest(&mut launcher);
        clock.rest(&mut launcher);
        assert!(!launcher.shown());
    }
}

/// Late batches with the same query: rows inserted above the selection, a section above, the
/// selected result gone, a new best match while the first row is selected. The selected
/// result stays selected wherever it now is, and the veil is under it at every frame, never
/// sliding from the place it had.
#[test]
fn a_late_batch_keeps_the_selected_result_and_never_slides_the_veil() {
    let top = Batch::new("Calculatrice", &[]);
    let apps = Batch::new("Applications", &["Alpha", "Beta", "Gamma"]);
    let mut launcher = launcher(boxed(&[&top, &apps]));
    let _ = launcher.update(Message::Surface(Id::unique()));
    let mut clock = Clock::new();
    clock.rest(&mut launcher);
    step(
        &mut launcher,
        &mut clock,
        "typed",
        Message::Query("a".into()),
    );
    let _ = launcher.update(Message::Key(Key::Down));
    clock.rest(&mut launcher);
    assert_eq!(selected_title(&launcher), "Beta");

    apps.set(&["Aardvark", "Alpha", "Beta", "Gamma"]);
    step(&mut launcher, &mut clock, "a row above", Message::Refresh);
    assert_eq!(selected_title(&launcher), "Beta", "the selection kept");

    top.set(&["42"]);
    step(
        &mut launcher,
        &mut clock,
        "a section above",
        Message::Refresh,
    );
    assert_eq!(selected_title(&launcher), "Beta", "the selection kept");

    let _ = launcher.update(Message::Key(Key::Down));
    let _ = launcher.update(Message::Key(Key::Down));
    clock.rest(&mut launcher);
    assert_eq!(selected_title(&launcher), "Gamma");
    apps.set(&["Alpha"]);
    step(
        &mut launcher,
        &mut clock,
        "the selection gone",
        Message::Refresh,
    );
    assert_eq!(selected_title(&launcher), "Alpha", "the last row left");

    // A new query: the best match, at once.
    step(
        &mut launcher,
        &mut clock,
        "new query",
        Message::Query("b".into()),
    );
    assert_eq!(launcher.selected, 0);
    // The first row selected: it stays the best match's when a better one arrives.
    top.set(&[]);
    apps.set(&["Zeta", "Alpha"]);
    step(
        &mut launcher,
        &mut clock,
        "a new best match",
        Message::Refresh,
    );
    assert_eq!(selected_title(&launcher), "Zeta");
}

/// The arrows, and only them, slide the veil: from its row to the next, on its way at the
/// second frame, there at rest.
#[test]
fn the_arrows_slide_the_veil() {
    let apps = Batch::new("Applications", &["Alpha", "Beta", "Gamma"]);
    let mut launcher = launcher(boxed(&[&apps]));
    let _ = launcher.update(Message::Surface(Id::unique()));
    let mut clock = Clock::new();
    clock.rest(&mut launcher);
    let _ = launcher.update(Message::Query("a".into()));
    clock.rest(&mut launcher);
    let from = selected(&launcher).top;
    let _ = launcher.update(Message::Key(Key::Down));
    let to = selected(&launcher).top;
    clock.frame(&mut launcher, 16);
    let (veil, _) = launcher.veil().expect("a veil");
    assert!(from < veil && veil < to, "on its way: {from} {veil} {to}");
    clock.rest(&mut launcher);
    assert_eq!(launcher.veil().expect("a veil").0.round(), to.round());

    // « Réduire les animations »: there at once.
    motion::set_thread_still(Some(true));
    clock.start();
    let _ = launcher.update(Message::Key(Key::Down));
    clock.frame(&mut launcher, 0);
    assert_veil_on_its_row(&launcher, "still", 0);
    assert!(!launcher.animating());
    motion::set_thread_still(None);
}

/// Sherlock's panel opened from a hidden launcher is at its height from the first frame, and
/// takes the height of its conversation at once while it opens.
#[test]
fn sherlock_s_panel_opens_at_its_height() {
    let apps = Batch::new("Applications", &["Alpha", "Beta", "Gamma"]);
    let mut launcher = resident(boxed(&[&apps]));
    let mut clock = Clock::new();
    clock.start();
    let _ = launcher.update(Message::Service(Request::Sherlock));
    let _ = launcher.update(Message::Surface(Id::unique()));
    assert!(launcher.sherlock);
    clock.frame(&mut launcher, 0);
    assert!(
        (launcher.drawn_height() - launcher.height()).abs() < 0.01,
        "opening at {}, its height {}",
        launcher.drawn_height(),
        launcher.height()
    );
    clock.frame(&mut launcher, 16);
    let _ = launcher.update(Message::SherlockContent(120.0));
    for ms in [16, 24, 33, 66] {
        clock.frame(&mut launcher, ms);
        assert!(
            (launcher.drawn_height() - launcher.height()).abs() < 0.01,
            "+{ms} ms: at {}, its height {}",
            launcher.drawn_height(),
            launcher.height()
        );
    }
    assert!(
        look::sherlock::HEIGHT > launcher.height(),
        "it fits its conversation"
    );
}
