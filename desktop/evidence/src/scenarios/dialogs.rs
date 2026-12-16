//! The dialogs over the window arrive (lot UX-11, `view::sheets`).

use sherlock_ui::motion::{self, Appear, Pose};

use super::*;
use crate::app::Command;
use crate::view::Dialog;

/// « Vider la corbeille ? » grows into place while it fades in: at nothing when it opens,
/// between the two halfway, at rest and without a frame asked once `Appear::SHEET.enter` has
/// passed. Opened again it arrives again; under « Réduire les animations » it is there at once.
#[test]
fn a_dialog_arrives_and_is_there_at_once_when_nothing_may_move() {
    motion::set_thread_still(Some(false));
    let mut bench = Bench::new("dialog-arrives");
    bench.select("a.txt");
    bench.press(Named::Delete);
    bench.send(Message::Go(Location::Trash));
    assert_eq!(bench.app.dialog_open(), None);
    assert_eq!(bench.app.dialog_arrived, None);

    bench.send(Message::Run(Command::EmptyTrash));
    assert_eq!(bench.app.dialog_open(), Some(Dialog::EmptyTrash));
    let (which, at) = bench.app.dialog_arrived.expect("it arrives");
    assert_eq!(which, Dialog::EmptyTrash);
    let enter = Appear::SHEET.enter;
    let first = bench.app.dialog_pose_at(Dialog::EmptyTrash, at);
    assert_eq!((first.opacity, first.scale), (0.0, Appear::SHEET.scale));
    let half = bench.app.dialog_pose_at(Dialog::EmptyTrash, at + enter / 2);
    assert!(half.opacity > 0.0 && half.opacity < 1.0, "{half:?}");
    assert!(
        half.scale > Appear::SHEET.scale && half.scale < 1.0,
        "{half:?}"
    );
    assert!(bench.app.dialog_arriving(at + enter / 2));
    assert!(bench.app.animating(at + enter / 2), "frames come");
    assert_eq!(
        bench.app.dialog_pose_at(Dialog::EmptyTrash, at + enter),
        Pose::REST
    );
    assert!(!bench.app.dialog_arriving(at + enter));
    // Another dialog, were it under this one, is at rest: one thing moves.
    assert_eq!(bench.app.dialog_pose_at(Dialog::Properties, at), Pose::REST);
    // A message that leaves the dialog as it is does not start it again.
    bench.send(Message::Cursor(iced::Point::new(10.0, 10.0)));
    assert_eq!(bench.app.dialog_arrived, Some((Dialog::EmptyTrash, at)));

    // Closed: nothing is kept. Opened again: it arrives again, later.
    bench.press(Named::Escape);
    assert_eq!(bench.app.dialog_open(), None);
    assert_eq!(bench.app.dialog_arrived, None);
    bench.send(Message::Run(Command::EmptyTrash));
    let (_, again) = bench.app.dialog_arrived.expect("it arrives again");
    assert!(again >= at);
    bench.press(Named::Escape);

    // « Réduire les animations »: there at once, no frame asked.
    motion::set_thread_still(Some(true));
    bench.send(Message::Run(Command::EmptyTrash));
    assert_eq!(bench.app.dialog_open(), Some(Dialog::EmptyTrash));
    assert_eq!(bench.app.dialog_arrived, None);
    let now = bench.app.now();
    assert_eq!(
        bench.app.dialog_pose_at(Dialog::EmptyTrash, now),
        Pose::REST
    );
    assert!(!bench.app.dialog_arriving(now));
    motion::set_thread_still(None);
}

/// Each dialog is known when it opens, « Propriétés » and « Ouvrir avec » here; settled for a
/// capture, it is at rest.
#[test]
fn each_dialog_that_opens_is_the_one_that_arrives() {
    motion::set_thread_still(Some(false));
    let mut bench = Bench::new("dialog-each");
    bench.select("a.txt");
    bench.send(Message::Run(Command::Properties));
    assert_eq!(bench.app.dialog_open(), Some(Dialog::Properties));
    assert!(matches!(
        bench.app.dialog_arrived,
        Some((Dialog::Properties, _))
    ));
    bench.send(Message::PropertiesClose);
    assert_eq!(bench.app.dialog_open(), None);

    bench.send(Message::Run(Command::ChooseApp));
    assert_eq!(bench.app.dialog_open(), Some(Dialog::Chooser));
    assert!(matches!(
        bench.app.dialog_arrived,
        Some((Dialog::Chooser, _))
    ));
    bench.app.settle();
    assert_eq!(bench.app.dialog_arrived, None);
    let now = bench.app.now();
    assert_eq!(bench.app.dialog_pose_at(Dialog::Chooser, now), Pose::REST);
    motion::set_thread_still(None);
}
