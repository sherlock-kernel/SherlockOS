//! `sherlockos-phone`'s notifications on a private bus: a fake BlueZ with a fake iPhone's ANCS
//! and a fake notification daemon. Never the machine's Bluetooth nor its buses.

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

mod common;

use std::path::PathBuf;

use common::bluez::{self, Fake};
use common::notifications;
use common::{Bus, wait_for};
use phone::ancs::{self, Kind};
use zbus::zvariant::OwnedValue;

const SMS: &str = "com.apple.MobileSMS";
const MESSENGER: &str = "com.facebook.Messenger";

/// The service on `bus`, both its buses the private one, its setting `settings`.
fn start(bus: &Bus, settings: PathBuf) {
    let address = bus.address.clone();
    std::thread::spawn(move || {
        async_io::block_on(async move {
            let connect = || async {
                zbus::connection::Builder::address(address.as_str())
                    .unwrap()
                    .method_timeout(std::time::Duration::from_secs(20))
                    .build()
                    .await
                    .unwrap()
            };
            let system = connect().await;
            let session = connect().await;
            let paths = phone::service::Paths {
                settings: Some(settings),
                folder: None,
                wpctl: None,
            };
            phone::service::serve(system, session, paths).await.unwrap();
        })
    });
}

/// A property of the service; `None` while it is not on the bus yet.
fn try_property(bus: &zbus::blocking::Connection, name: &str) -> Option<OwnedValue> {
    let reply = common::read(|| {
        bus.call_method(
            Some(phone::bus::NAME),
            phone::bus::PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(phone::bus::INTERFACE, name),
        )
    })
    .ok()?;
    reply.body().deserialize().ok()
}

fn property(bus: &zbus::blocking::Connection, name: &str) -> OwnedValue {
    try_property(bus, name).unwrap()
}

fn notifications_state(bus: &zbus::blocking::Connection) -> String {
    try_property(bus, "Notifications")
        .and_then(|v| String::try_from(v).ok())
        .unwrap_or_default()
}

fn apps(bus: &zbus::blocking::Connection) -> Vec<(String, String)> {
    common::read(|| {
        bus.call_method(
            Some(phone::bus::NAME),
            phone::bus::PATH,
            Some(phone::bus::INTERFACE),
            "Apps",
            &(),
        )
    })
    .unwrap()
    .body()
    .deserialize()
    .unwrap()
}

fn settings(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phone-settings-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("phone.conf");
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn the_iphones_notifications_reach_the_desktop_with_their_buttons() {
    let mut bus = Bus::start("notifications");
    let (daemon, got) = notifications::start(&mut bus);
    let fake = Fake::start(&mut bus, true, Some(80));
    {
        let mut iphone = fake.iphone.lock().unwrap();
        iphone.notifications.insert(
            1,
            (
                SMS.into(),
                "Claire".into(),
                "On se voit à <18 h> ?".into(),
                String::new(),
                "Effacer".into(),
            ),
        );
        iphone.notifications.insert(
            2,
            (
                MESSENGER.into(),
                "Paul".into(),
                "Salut".into(),
                String::new(),
                String::new(),
            ),
        );
        iphone.apps.insert(SMS.into(), "Messages".into());
        iphone.apps.insert(MESSENGER.into(), "Messenger".into());
    }
    let reader = bus.connect_blocking();
    start(
        &bus,
        settings("notifications", &format!("muted = {MESSENGER}\n")),
    );

    // No ANCS yet: the advertisement that solicits it.
    wait_for("the advertisement", || !fake.seen().registered.is_empty());
    let (path, kind, uuids) = fake.seen().registered[0].clone();
    assert_eq!(path, phone::advertising::PATH);
    assert_eq!(kind, "peripheral");
    assert_eq!(uuids, [ancs::SERVICE]);
    // Pairable: the iPhone's LE bonding, which ANCS needs, is not refused.
    assert!(fake.seen().pairable, "the adapter made pairable");
    wait_for("the state", || notifications_state(&reader) == "waiting");
    assert_eq!(i32::try_from(property(&reader, "Battery")).unwrap(), 80);
    assert_eq!(
        String::try_from(property(&reader, "Phone")).unwrap(),
        "iPhone de Dorian"
    );

    // The iPhone connects over BLE: the Data Source first, then the Notification Source.
    fake.add_ancs();
    wait_for("the subscriptions", || fake.seen().started.len() == 2);
    assert_eq!(fake.seen().started, [bluez::DS, bluez::NS]);
    wait_for("the state on", || notifications_state(&reader) == "on");
    wait_for("the advertisement withdrawn", || {
        !fake.seen().unregistered.is_empty()
    });

    // A message: its attributes, its application's name, then the desktop's notification.
    fake.event(ancs::event_bytes(
        Kind::Added,
        ancs::Flags::NEGATIVE_ACTION,
        4,
        1,
    ));
    wait_for("the notification", || !got.lock().unwrap().shown.is_empty());
    let asked = got.lock().unwrap().shown[0].clone();
    assert_eq!(asked.app, "Messages");
    assert_eq!(asked.summary, "Claire");
    assert_eq!(asked.body, "On se voit à &lt;18 h&gt; ?");
    assert_eq!(asked.actions, ["negative", "Effacer"]);
    assert_eq!(asked.urgency, Some(1));
    assert!(!asked.quiet);
    assert_eq!(
        fake.seen().written[0],
        ancs::Command::NotificationAttributes(1).bytes()
    );
    assert_eq!(
        fake.seen().written[1],
        ancs::Command::AppAttributes(SMS.into()).bytes()
    );

    // « Effacer » on the desktop: the negative action on the iPhone.
    notifications::click(&daemon, asked.id, "negative");
    let action = ancs::Command::PerformAction(1, ancs::Action::Negative).bytes();
    wait_for("the action", || fake.seen().written.contains(&action));

    // A muted application: not shown, listed.
    fake.event(ancs::event_bytes(Kind::Added, 0, 4, 2));
    wait_for("the muted application", || apps(&reader).len() == 2);
    assert_eq!(
        apps(&reader),
        [
            (SMS.to_owned(), "Messages".to_owned()),
            (MESSENGER.to_owned(), "Messenger".to_owned())
        ]
    );
    assert_eq!(got.lock().unwrap().shown.len(), 1);

    // Removed on the iPhone: closed on the desktop.
    fake.event(ancs::event_bytes(Kind::Removed, 0, 4, 1));
    wait_for("the close", || got.lock().unwrap().closed == [asked.id]);

    // « Tout effacer »: the applications seen forgotten.
    common::act(|| {
        reader.call_method(
            Some(phone::bus::NAME),
            phone::bus::PATH,
            Some(phone::bus::INTERFACE),
            "ClearAll",
            &(),
        )
    })
    .unwrap();
    wait_for("everything forgotten", || apps(&reader).is_empty());
}

#[test]
fn an_unpaired_iphone_is_asked_to_pair_once_and_not_listened_to() {
    let mut bus = Bus::start("unpaired");
    let _daemon = notifications::start(&mut bus);
    let fake = Fake::start(&mut bus, false, None);
    fake.add_ancs();
    let reader = bus.connect_blocking();
    start(&bus, settings("unpaired", ""));
    wait_for("the pairing", || !fake.seen().paired.is_empty());
    wait_for("the state", || notifications_state(&reader) == "pairing");
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(fake.seen().paired, [bluez::PHONE]);
    assert!(fake.seen().started.is_empty());
    assert_eq!(i32::try_from(property(&reader, "Battery")).unwrap(), -1);
}

#[test]
fn notifications_off_nothing_is_advertised_nor_listened_to() {
    let mut bus = Bus::start("off");
    let _daemon = notifications::start(&mut bus);
    let fake = Fake::start(&mut bus, true, None);
    fake.add_ancs();
    let reader = bus.connect_blocking();
    start(&bus, settings("off", "notifications = false\n"));
    wait_for("the state", || notifications_state(&reader) == "off");
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert!(fake.seen().registered.is_empty());
    assert!(fake.seen().started.is_empty());
}

type Given = (
    String,
    String,
    String,
    Vec<(String, u8, bool)>,
    std::collections::HashMap<String, OwnedValue>,
);

fn batteries(bus: &zbus::blocking::Connection) -> Option<Vec<Given>> {
    common::read(|| {
        bus.call_method(
            Some("org.sherlockos.BatterySource.PhoneLink"),
            "/org/sherlockos/BatterySource",
            Some("org.sherlockos.BatterySource1"),
            "Devices",
            &(),
        )
    })
    .ok()
    .and_then(|r| r.body().deserialize().ok())
}

#[test]
fn the_iphones_battery_goes_to_the_desktops_batteries() {
    let mut bus = Bus::start("battery");
    let _daemon = notifications::start(&mut bus);
    let _fake = Fake::start(&mut bus, true, Some(64));
    let reader = bus.connect_blocking();
    start(&bus, settings("battery", ""));
    wait_for("the phone's level", || {
        batteries(&reader).is_some_and(|d| !d.is_empty())
    });
    let devices = batteries(&reader).unwrap();
    assert_eq!(devices.len(), 1);
    let (id, name, kind, levels, more) = &devices[0];
    assert_eq!(
        (id.as_str(), name.as_str(), kind.as_str()),
        ("iphone", "iPhone de Dorian", "phone")
    );
    // iOS says nothing of the charging.
    assert_eq!(levels, &[("main".to_owned(), 64, false)]);
    assert_eq!(
        String::try_from(more["address"].try_clone().unwrap()).unwrap(),
        bluez::ADDRESS
    );
}
