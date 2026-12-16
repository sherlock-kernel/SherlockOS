//! The Lab at the keyboard, as iced runs it (lot UX-09; until then it took the pointer only):
//! Tab reaches everything the pointer presses, in every section, and Escape closes what is
//! open, one thing at a time. The interface is laid out without a screen
//! (`sherlock_ui::probe`), on the made-up states of the other tests.

use iced::keyboard::{self, Key, Modifiers, key::Named};
use sherlock_ui::focus::Direction;
use sherlock_ui::probe::Probe;

use super::sandboxes::Tab;
use super::tests::{bac, shown, with_made_and_form, with_sandboxes, with_tools_shown};
use super::*;

fn pressed(key: Key, modifiers: Modifiers) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

/// What the pointer can ask for and the keyboard cannot, on the page as it stands. Dragging
/// the window by its bar is the pointer's own (Super + drag and the window menu move it).
fn pointer_only(app: &App) -> Vec<String> {
    let mut probe = Probe::new(app.view(), sherlock_ui::lab::WINDOW);
    let said = |message: &Message| format!("{message:?}");
    let keyboard: Vec<String> = probe.by_keyboard().iter().map(|(_, m)| said(m)).collect();
    let mut missing: Vec<String> = probe
        .by_pointer(8.0)
        .iter()
        .map(|(_, message)| said(message))
        .filter(|message| !keyboard.contains(message))
        .filter(|message| message != "Window(Drag)")
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

#[test]
fn everything_the_pointer_presses_the_keyboard_presses_too() {
    // The sandboxes: their rows, a timeline, a removal asked, the form of a new one.
    let mut app = with_sandboxes();
    assert_eq!(pointer_only(&app), [""; 0], "the sandboxes");
    let _ = app.update(bac(Bac::AskRemove("agent-site".into())));
    assert_eq!(pointer_only(&app), [""; 0], "a removal asked");
    let _ = app.update(bac(Bac::CancelRemove));
    app.sandboxes.timeline = Some("agent-site".into());
    app.sandboxes.snapshots = Some(Ok(Vec::new()));
    assert_eq!(pointer_only(&app), [""; 0], "a timeline");
    let _ = app.update(bac(Bac::New));
    let _ = app.update(bac(Bac::Advanced(true)));
    assert_eq!(pointer_only(&app), [""; 0], "the form of a sandbox");

    // The containers and their logs.
    let (mut app, _) = shown();
    app.section = Section::Containers;
    assert_eq!(pointer_only(&app), [""; 0], "the containers");
    let _ = app.update(Message::Logs(super::tests::id("f00d")));
    assert!(app.logs.is_some());
    assert_eq!(pointer_only(&app), [""; 0], "the logs");

    // The templates, a project made and the form of another; the tools and an install.
    assert_eq!(
        pointer_only(&with_made_and_form()),
        [""; 0],
        "the templates"
    );
    assert_eq!(pointer_only(&with_tools_shown()), [""; 0], "the tools");
}

#[test]
fn tab_walks_every_stop_once_and_shift_tab_walks_back() {
    for app in [with_sandboxes(), with_made_and_form(), with_tools_shown()] {
        let mut probe = Probe::new(app.view(), sherlock_ui::lab::WINDOW);
        let count = probe.stops().bounds.len();
        assert!(count > 8, "{:?}: {count} stops", app.section);
        let mut walked = Vec::new();
        for _ in 0..count {
            probe.tab(Direction::Next, 1);
            walked.push(probe.stops().focused);
        }
        let all: Vec<_> = (0..count).map(Some).collect();
        assert_eq!(walked, all, "{:?}", app.section);
        // As everywhere in iced: after the last, nothing; then Shift + Tab from the last.
        probe.tab(Direction::Next, 1);
        assert_eq!(probe.stops().focused, None);
        probe.tab(Direction::Previous, 1);
        assert_eq!(probe.stops().focused, Some(count - 1));
        probe.tab(Direction::Previous, 1);
        assert_eq!(probe.stops().focused, Some(count - 2));
    }
}

#[test]
fn escape_closes_what_is_open_one_thing_at_a_time() {
    let none = Modifiers::empty();
    let escape = key(pressed(Key::Named(Named::Escape), none));
    assert!(matches!(escape, Some(Message::Back)));
    let tab = key(pressed(Key::Named(Named::Tab), none));
    assert!(matches!(tab, Some(Message::Focus(Direction::Next))));
    let back = key(pressed(Key::Named(Named::Tab), Modifiers::SHIFT));
    assert!(matches!(back, Some(Message::Focus(Direction::Previous))));
    assert!(key(pressed(Key::Character("a".into()), none)).is_none());

    // The sandboxes: nothing open, nothing done; a removal asked before the sandbox's page,
    // the page before the list's form.
    let mut app = with_sandboxes();
    assert!(app.back().is_none());
    let _ = app.update(Message::Back);
    assert_eq!(app.section, Section::Sandboxes);
    let _ = app.update(bac(Bac::New));
    let _ = app.update(bac(Bac::Timeline("agent-site".into())));
    let _ = app.update(bac(Bac::AskRemove("agent-site".into())));
    let _ = app.update(Message::Back);
    assert!(app.sandboxes.confirm.is_none() && app.sandboxes.page.is_some());
    let _ = app.update(bac(Bac::AskModel));
    assert!(app.sandboxes.page.as_ref().unwrap().model_name.is_some());
    let _ = app.update(Message::Back);
    let page = app.sandboxes.page.as_ref().unwrap();
    assert!(
        page.model_name.is_none(),
        "the model's name first, then the page"
    );
    let _ = app.update(Message::Back);
    assert!(app.sandboxes.page.is_none() && app.sandboxes.timeline.is_none());
    assert!(app.sandboxes.form.is_some());
    let _ = app.update(Message::Back);
    assert!(app.sandboxes.form.is_none());
    // What another section holds open is left alone.
    let _ = app.update(bac(Bac::New));
    app.section = Section::Containers;
    let _ = app.update(Message::Back);
    assert!(app.sandboxes.form.is_some());

    // The containers: the logs close.
    let (mut app, _) = shown();
    app.section = Section::Containers;
    let _ = app.update(Message::Logs(super::tests::id("f00d")));
    assert!(app.logs.is_some());
    let _ = app.update(Message::Back);
    assert!(app.logs.is_none());

    // The templates: the form, then the project made.
    let mut app = with_made_and_form();
    let _ = app.update(Message::Back);
    assert!(app.projects.form.is_none() && app.projects.made.is_some());
    let _ = app.update(Message::Back);
    assert!(app.projects.made.is_none());

    // The tools: an install that runs is never cancelled by a key; ended, it closes. The
    // form of a version closes first.
    let mut app = with_tools_shown();
    assert!(app.tools.running() && app.tools.editing.is_some());
    let _ = app.update(Message::Back);
    assert!(app.tools.editing.is_none() && app.tools.running());
    assert!(app.back().is_none(), "the install runs");
    let _ = app.update(Message::Back);
    assert!(app.tools.running());
    let _ = app.update(Message::CancelInstall);
    assert!(!app.tools.running());
    let _ = app.update(Message::Back);
    assert!(app.tools.run.is_none());
}

/// The pages added since (lots L-23 to L-31), each state a person meets: nothing only the
/// pointer reaches (lot L-38).
#[test]
fn every_page_of_a_sandbox_is_reached_at_the_keyboard() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    for tab in [
        Tab::Overview,
        Tab::Files,
        Tab::Logs,
        Tab::Snapshots,
        Tab::Settings,
    ] {
        let _ = app.update(bac(Bac::Tab(tab)));
        assert_eq!(pointer_only(&app), [""; 0], "{tab:?}");
    }
    let _ = app.update(bac(Bac::Tab(Tab::Files)));
    let _ = app.update(bac(Bac::Listed(
        "agent-site".into(),
        "/projet".into(),
        Ok(vec![
            sandbox_engine::files::Entry {
                name: "src".into(),
                kind: sandbox_engine::files::Kind::Folder,
                size: 0,
                modified: 0,
            },
            sandbox_engine::files::Entry {
                name: "notes.txt".into(),
                kind: sandbox_engine::files::Kind::File,
                size: 2048,
                modified: 0,
            },
        ]),
    )));
    assert_eq!(pointer_only(&app), [""; 0], "a folder's entries");
    let _ = app.update(bac(Bac::AskModel));
    assert_eq!(pointer_only(&app), [""; 0], "a model's name asked");
    let _ = app.update(Message::Back);
    let _ = app.update(bac(Bac::Close));
    // The form with its advanced settings and the image of one's own.
    let _ = app.update(bac(Bac::New));
    let _ = app.update(bac(Bac::Advanced(true)));
    let _ = app.update(bac(Bac::AddVariable));
    assert_eq!(pointer_only(&app), [""; 0], "the advanced form");
}

/// The containers' details and a removal asked (lot L-27).
#[test]
fn a_container_s_details_are_reached_at_the_keyboard() {
    let (mut app, _) = shown();
    app.section = Section::Containers;
    let _ = app.update(Message::Details(super::tests::id("f00d")));
    assert_eq!(pointer_only(&app), [""; 0], "its details");
    let _ = app.update(Message::AskRemoveContainer(super::tests::id("f00d")));
    assert_eq!(pointer_only(&app), [""; 0], "its removal asked");
}

/// The shortcuts (lot L-38): Ctrl + 1 to 4 by the keys of the digits' row, whatever the
/// layout writes on them; Ctrl + N, Ctrl + T, Ctrl + Page Down or Up and Ctrl + Tab; F5.
/// Each does what its button would, and nothing where its button is not shown.
#[test]
fn the_shortcuts_do_what_their_buttons_do() {
    use iced::keyboard::key::{Code, Physical};
    let ctrl = Modifiers::CTRL;
    let none = Modifiers::empty();
    // On an AZERTY layout, the key of 2 writes « é »: the key is read, not the character.
    let digit = |code, written: &str| keyboard::Event::KeyPressed {
        key: Key::Character(written.into()),
        modified_key: Key::Character(written.into()),
        physical_key: Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: ctrl,
        text: None,
        repeat: false,
    };
    assert!(matches!(
        key(digit(Code::Digit2, "é")),
        Some(Message::Open(Section::Containers))
    ));
    assert!(matches!(
        key(digit(Code::Digit4, "'")),
        Some(Message::Open(Section::Tools))
    ));
    let letter = |l: &str, modifiers| key(pressed(Key::Character(l.into()), modifiers));
    assert!(letter("n", none).is_none(), "a letter typed is the field's");
    assert!(matches!(
        letter("n", ctrl),
        Some(Message::Shortcut(Shortcut::NewSandbox))
    ));
    assert!(matches!(letter("r", ctrl), Some(Message::Refresh)));
    assert!(matches!(
        key(pressed(Key::Named(Named::F5), none)),
        Some(Message::Refresh)
    ));
    assert!(matches!(
        key(pressed(Key::Named(Named::PageDown), ctrl)),
        Some(Message::Shortcut(Shortcut::Tab(Direction::Next)))
    ));
    assert!(matches!(
        key(pressed(Key::Named(Named::Tab), ctrl | Modifiers::SHIFT)),
        Some(Message::Shortcut(Shortcut::Tab(Direction::Previous)))
    ));
    assert!(matches!(
        key(pressed(Key::Named(Named::Tab), none)),
        Some(Message::Focus(Direction::Next))
    ));

    // Ctrl + N from another section, a sandbox's page open: the list's form.
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    app.section = Section::Tools;
    let _ = app.update(Message::Shortcut(Shortcut::NewSandbox));
    assert_eq!(app.section, Section::Sandboxes);
    assert!(app.sandboxes.page.is_none() && app.sandboxes.form.is_some());
    // Once open, again: nothing more.
    assert!(app.shortcut(Shortcut::NewSandbox).is_none());
    let _ = app.update(bac(Bac::Cancel));

    // The tabs of a page go round; Ctrl + T is its « Terminal »; in the list, neither.
    assert!(app.shortcut(Shortcut::Terminal).is_none());
    assert!(app.shortcut(Shortcut::Tab(Direction::Next)).is_none());
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    let _ = app.update(Message::Shortcut(Shortcut::Tab(Direction::Previous)));
    assert_eq!(app.sandboxes.page.as_ref().unwrap().tab, Tab::Settings);
    let _ = app.update(Message::Shortcut(Shortcut::Tab(Direction::Next)));
    assert_eq!(app.sandboxes.page.as_ref().unwrap().tab, Tab::Overview);
    let _ = app.update(Message::Shortcut(Shortcut::Tab(Direction::Next)));
    assert_eq!(app.sandboxes.page.as_ref().unwrap().tab, Tab::Files);
    assert!(matches!(
        app.shortcut(Shortcut::Terminal),
        Some(Message::Sandbox(Bac::Shell(name))) if name == "agent-site"
    ));
    // While the sandbox is acted on, its buttons wait, and so do their keys.
    app.sandboxes.busy = Some(("agent-site".into(), Act::Stop));
    assert!(app.shortcut(Shortcut::Terminal).is_none());
}

/// Every page of a sandbox, and the other sections, in a window too short for them (lot L-38): each stop, once Tab puts
/// the focus on it, is scrolled whole into view, its ring seen; and Tab goes down the page as
/// it reads, never back up past a row (`App::view` lays the title bar, the sections, then the
/// page).
#[test]
fn on_every_page_the_focus_goes_down_as_it_reads_and_is_seen() {
    sherlock_ui::motion::set_thread_still(Some(true));
    let mut app = with_sandboxes();
    walk_seen(&app, "the list");
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    for tab in Tab::ALL {
        let _ = app.update(bac(Bac::Tab(tab)));
        walk_seen(&app, &format!("{tab:?}"));
    }
    let (mut app, _) = shown();
    app.section = Section::Containers;
    walk_seen(&app, "the containers");
    walk_seen(&with_made_and_form(), "the templates");
    walk_seen(&with_tools_shown(), "the tools");
    sherlock_ui::motion::set_thread_still(None);
}

fn walk_seen(app: &App, said: &str) {
    let mut probe = Probe::new(app.view(), (900.0, 600.0));
    let stops = probe.stops();
    let count = stops.bounds.len();
    // The page, right of the sections and under the title bar: each stop's middle is not
    // above the top of the one before it.
    let page: Vec<_> = (stops.bounds.iter())
        .filter(|b| b.x > sherlock_ui::lab::SIDEBAR_WIDTH && b.y > 40.0)
        .collect();
    for pair in page.windows(2) {
        let (before, after) = (pair[0], pair[1]);
        assert!(
            after.center_y() >= before.y,
            "{said}: Tab goes back up, from {before:?} to {after:?}"
        );
    }
    for index in 0..count {
        assert!(probe.focus(index), "{said}: stop {index}");
        probe.reveal();
        let now = probe.stops();
        assert!(
            now.shown[index],
            "{said}: stop {index} out of sight once focused"
        );
    }
}
