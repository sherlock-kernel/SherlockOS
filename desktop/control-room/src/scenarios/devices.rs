//! The Bluetooth page's devices arrive and leave (lot UX-12): a device the scan finds opens
//! its place in « À proximité », one that is gone stays drawn while its place closes, and a
//! device that pairs leaves one card for the other. The list read first is there whole, and
//! under « Réduire les animations » a device is there or not at once.

use sherlock_ui::motion::set_thread_still;
use system_services::bluetooth::{Bluetooth, Device, Kind};

use super::*;
use crate::bluetooth::Msg;

fn device(path: &str, name: &str, paired: bool) -> Device {
    Device {
        path: path.to_owned(),
        name: name.to_owned(),
        kind: Kind::Headphones,
        paired,
        connected: false,
        battery: None,
        apple: false,
    }
}

fn read(devices: Vec<Device>) -> Message {
    Message::Bluetooth(Msg::Read(Ok(Bluetooth {
        adapter: String::from("/org/bluez/hci0"),
        powered: true,
        connected: 0,
        devices,
        beacons: Default::default(),
    })))
}

fn shows(app: &App, words: &str) -> bool {
    simulator(app, SIZES[0].0).find(words).is_ok()
}

#[test]
fn a_device_found_arrives_and_one_gone_leaves() {
    set_thread_still(Some(false));
    let (_tmp, mut app) = bench("devices", Vec::new());
    let _ = app.update(Message::Go(Page::Bluetooth));
    let headset = || device("/dev/1", "Casque", true);
    let _ = app.update(read(vec![headset()]));
    // The list read first is there whole.
    assert!(!app.bluetooth.rows_moving(app.now()));

    // The scan finds a speaker: it arrives, frames come, and it can be paired at once.
    let _ = app.update(read(vec![
        headset(),
        device("/dev/2", "Enceinte du salon", false),
    ]));
    assert!(app.bluetooth.around.moving(app.now()));
    assert!(!app.bluetooth.mine.moving(app.now()));
    assert!(shows(&app, "Enceinte du salon"));
    // The same list read again starts nothing again; once in place, no frame.
    app.settle();
    let _ = app.update(read(vec![
        headset(),
        device("/dev/2", "Enceinte du salon", false),
    ]));
    assert!(!app.bluetooth.rows_moving(app.now()));

    // It pairs: it leaves « À proximité », still drawn there, and arrives in « Mes appareils ».
    let _ = app.update(read(vec![
        headset(),
        device("/dev/2", "Enceinte du salon", true),
    ]));
    assert!(app.bluetooth.around.moving(app.now()));
    assert!(app.bluetooth.mine.moving(app.now()));
    // The one that leaves is drawn only: « Appairer » under the pointer does nothing.
    let pressed: Vec<Message> = {
        let mut ui = simulator(&app, SIZES[0].0);
        let _ = ui.click(t::PAIR.get());
        ui.into_messages().collect()
    };
    assert!(pressed.is_empty(), "{pressed:?}");

    // It goes out of reach: gone from the list, drawn while it leaves, then not at all.
    app.settle();
    let _ = app.update(read(vec![headset()]));
    assert!(app.bluetooth.mine.moving(app.now()));
    // Still drawn while it leaves, from what it was (the simulator does not read a row
    // that is drawn only).
    let leaving: Vec<String> = {
        let drawn = app.bluetooth.mine.drawn(Vec::new(), app.now());
        let leaving = drawn.iter().filter(|row| row.leaving);
        leaving.map(|row| row.value.name.clone()).collect()
    };
    assert_eq!(leaving, ["Enceinte du salon"]);
    app.settle();
    assert!(!shows(&app, "Enceinte du salon"));
    assert!(!app.bluetooth.rows_moving(app.now()));
    set_thread_still(None);
}

#[test]
fn nothing_moves_when_nothing_may() {
    set_thread_still(Some(true));
    let (_tmp, mut app) = bench("devices-still", Vec::new());
    let _ = app.update(Message::Go(Page::Bluetooth));
    let _ = app.update(read(vec![device("/dev/1", "Casque", true)]));
    let _ = app.update(read(vec![device("/dev/2", "Enceinte du salon", false)]));
    assert!(!app.bluetooth.rows_moving(app.now()), "no frame");
    assert!(shows(&app, "Enceinte du salon"));
    assert!(!shows(&app, "Casque"), "gone at once");
    set_thread_still(None);
}
