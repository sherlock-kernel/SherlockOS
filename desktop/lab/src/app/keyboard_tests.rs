//! The Lab at the keyboard, as iced runs it (lot UX-09; until then it took the pointer only):
//! Tab reaches everything the pointer presses, in every section, and Escape closes what is
//! open, one thing at a time. The interface is laid out without a screen
//! (`sherlock_ui::probe`), on the made-up states of the other tests.

use iced::keyboard::{self, Key, Modifiers, key::Named};
use sherlock_ui::focus::Direction;
use sherlock_ui::probe::Probe;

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
