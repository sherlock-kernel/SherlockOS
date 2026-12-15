//! Supplies at the keyboard, as iced runs it (lot UX-09): every card, tile, row and link is a
//! stop of Tab in the order of the page, Enter presses the one that has the focus, the arrows
//! go from card to card, and what takes the focus is scrolled into view. The interface is laid
//! out without a screen (`sherlock_ui::probe`), on the made-up catalog.

use iced::Rectangle;
use iced::keyboard::key::Named;
use sherlock_ui::focus::{Direction, Stops};
use sherlock_ui::probe::Probe;
use sherlock_ui::store as look;

use super::tests::{discovered, loaded, settle_sheet};
use super::*;
use crate::fixture;

/// The stops as tall as a card: the cards of the page.
fn cards(stops: &Stops) -> Vec<(usize, Rectangle)> {
    let tall = |b: &Rectangle| (b.height - look::CARD_HEIGHT).abs() < 0.5;
    let all = stops.bounds.iter().copied().enumerate();
    all.filter(|(_, b)| tall(b)).collect()
}

/// `b` comes after `a` on the screen: below it, or on its line and to its right.
fn follows(a: Rectangle, b: Rectangle) -> bool {
    b.y > a.y + 0.5 || ((b.y - a.y).abs() <= 0.5 && b.x > a.x)
}

/// What the pointer can ask for and the keyboard cannot, on the page as it stands. Dragging
/// the window by its bar is the pointer's own (Super + drag and the window menu move it).
fn pointer_only(app: &App) -> Vec<String> {
    let mut probe = Probe::new(app.view(), look::WINDOW);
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

/// Until this lot the cards, the tiles of the categories, the rows of « Installées » and the
/// link of a sheet took the pointer only: Tab went from the side bar to « Afficher plus »
/// without stopping on one application.
#[test]
fn everything_the_pointer_presses_the_keyboard_presses_too() {
    sherlock_ui::motion::set_thread_still(Some(true));
    let system = fixture::system("keyboard-all");
    let mut app = loaded(&system);
    discovered(&mut app, &system);
    assert_eq!(pointer_only(&app), [""; 0], "« Découvrir »");
    let _ = app.update(Message::Search("a".into()));
    assert_eq!(pointer_only(&app), [""; 0], "a search");
    let _ = app.update(Message::Search(String::new()));
    for section in [Section::Installed, Section::Updates] {
        let _ = app.update(Message::Open(section));
        assert_eq!(pointer_only(&app), [""; 0], "{section:?}");
    }
    let _ = app.update(Message::OpenSheet("org.gimp.GIMP".into()));
    settle_sheet(&mut app, &system);
    assert_eq!(pointer_only(&app), [""; 0], "a sheet");
    sherlock_ui::motion::set_thread_still(None);
}

#[test]
fn every_card_is_a_stop_of_tab_and_enter_opens_its_sheet() {
    sherlock_ui::motion::set_thread_still(Some(true));
    let system = fixture::system("keyboard-cards");
    let mut app = loaded(&system);
    let _ = app.update(Message::Search("a".into()));
    let shown = app.cards().len();
    assert!(shown >= 4, "the made-up catalog fills more than a row");
    let mut probe = Probe::new(app.view(), look::WINDOW);
    let found = probe.stops();
    let cards = cards(&found);
    assert_eq!(cards.len(), shown, "a stop per card");
    // In the order of the page: each card after the one before, and one after the other in
    // the order of Tab, nothing between two cards.
    for pair in cards.windows(2) {
        assert_eq!(pair[1].0, pair[0].0 + 1);
        assert!(follows(pair[0].1, pair[1].1), "{pair:?}");
    }
    // Tab walks every stop of the window, in order, once.
    let count = found.bounds.len();
    let mut walked = Vec::new();
    for _ in 0..count {
        probe.tab(Direction::Next, 1);
        walked.push(probe.stops().focused);
    }
    assert_eq!(walked, (0..count).map(Some).collect::<Vec<_>>());

    // Enter on the second card opens the sheet of the second application; Space too.
    let second = app.shelf.as_ref().and_then(|s| s.get(app.cards()[1]));
    let id = second.expect("a second card").id().to_owned();
    assert!(probe.focus(cards[1].0));
    for key in [Named::Enter, Named::Space] {
        let sent = probe.press(key);
        assert!(
            matches!(&sent[..], [Message::OpenSheet(open)] if *open == id),
            "{key:?}: {sent:?}"
        );
    }
    sherlock_ui::motion::set_thread_still(None);
}

#[test]
fn the_arrows_go_from_card_to_card_and_stay_in_the_grid() {
    sherlock_ui::motion::set_thread_still(Some(true));
    let system = fixture::system("keyboard-arrows");
    let mut app = loaded(&system);
    let _ = app.update(Message::Search("a".into()));
    let mut probe = Probe::new(app.view(), look::WINDOW);
    let found = probe.stops();
    let cards = cards(&found);
    let columns = cards
        .iter()
        .filter(|(_, b)| (b.y - cards[0].1.y).abs() <= 0.5)
        .count();
    assert!(columns >= 2 && cards.len() > columns, "{columns} columns");

    // What an arrow sends from a card, and where the focus is once the program did it.
    let mut arrow = |from: usize, named: Named| -> Option<Rectangle> {
        assert!(probe.focus(cards[from].0));
        let sent = probe.press(named);
        match sent[..] {
            [Message::Step(direction, steps)] => {
                probe.tab(direction, steps);
                let now = probe.stops();
                now.focused.map(|index| now.bounds[index])
            }
            [] => None,
            _ => panic!("{named:?} sent {sent:?}"),
        }
    };
    let first = cards[0].1;
    let right = arrow(0, Named::ArrowRight).expect("a card to the right");
    assert!((right.y - first.y).abs() <= 0.5 && right.x > first.x);
    assert_eq!(right, cards[1].1);
    let below = arrow(0, Named::ArrowDown).expect("a card below");
    assert!((below.x - first.x).abs() <= 0.5 && below.y > first.y);
    assert_eq!(below, cards[columns].1);
    assert_eq!(arrow(columns, Named::ArrowUp), Some(first));
    assert_eq!(arrow(1, Named::ArrowLeft), Some(first));
    // At the edges nothing is sent: the focus does not leave the grid for the side bar.
    assert_eq!(arrow(0, Named::ArrowLeft), None);
    assert_eq!(arrow(0, Named::ArrowUp), None);
    assert_eq!(arrow(columns - 1, Named::ArrowRight), None, "the row's end");
    assert_eq!(arrow(cards.len() - 1, Named::ArrowDown), None);
    sherlock_ui::motion::set_thread_still(None);
}

/// A window too short for its cards: what takes the focus, by Tab or by an arrow, is scrolled
/// into view; until then the focus went under the window's edge.
#[test]
fn what_takes_the_focus_is_scrolled_into_view() {
    sherlock_ui::motion::set_thread_still(Some(true));
    let system = fixture::system("keyboard-scroll");
    let mut app = loaded(&system);
    let _ = app.update(Message::Search("a".into()));
    let mut probe = Probe::new(app.view(), (look::WINDOW.0, 420.0));
    let found = probe.stops();
    let cards = cards(&found);
    let hidden = cards.iter().find(|(index, _)| !found.shown[*index]);
    let (hidden, _) = *hidden.expect("a card under the edge of a window 420 high");
    // Tab alone puts the focus there and leaves it out of sight.
    assert!(probe.focus(hidden));
    assert!(!probe.stops().shown[hidden]);
    // What the program runs after each move of the focus.
    probe.reveal();
    let now = probe.stops();
    assert_eq!(now.focused, Some(hidden));
    assert!(now.shown[hidden], "the focused card shows whole");
    // Back to the first card: scrolled back.
    assert!(probe.focus(cards[0].0));
    probe.reveal();
    let now = probe.stops();
    assert!(now.shown[cards[0].0] && !now.shown[hidden]);
    sherlock_ui::motion::set_thread_still(None);
}
