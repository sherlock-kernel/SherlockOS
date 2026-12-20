//! `sherlockos-phone`'s notifications on a private bus: a fake BlueZ with a fake iPhone's ANCS
//! and a fake notification daemon. Never the machine's Bluetooth nor its buses.

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

mod common;

use std::path::PathBuf;

use common::bluez::{self, Bond, Fake};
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

/// The fake iPhone's message, UID 1.
fn one_message(fake: &Fake) {
    let mut iphone = fake.iphone.lock().unwrap();
    iphone.notifications.insert(
        1,
        (
            SMS.into(),
            "Claire".into(),
            "Tu arrives ?".into(),
            String::new(),
            String::new(),
        ),
    );
    iphone.apps.insert(SMS.into(), "Messages".into());
}

#[test]
fn an_iphone_bonded_over_classic_bluetooth_only_is_not_on_until_bluez_notifies() {
    let mut bus = Bus::start("classic");
    let (_daemon, got) = notifications::start(&mut bus);
    let fake = Fake::bonded(&mut bus, true, None, Bond::Classic);
    one_message(&fake);
    // BlueZ keeps the iPhone's ANCS from an earlier link: `StartNotify` answers, notifies not.
    fake.add_cached_ancs();
    let reader = bus.connect_blocking();
    start(&bus, settings("classic", ""));
    wait_for("the asks", || fake.seen().started.len() == 2);
    wait_for("the state", || notifications_state(&reader) == "classic");
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(
        notifications_state(&reader),
        "classic",
        "never « on » unnotified"
    );
    // Still soliciting ANCS, for the iPhone to open its LE link.
    assert!(!fake.seen().registered.is_empty());
    assert!(fake.seen().unregistered.is_empty());

    // Paired again from the iPhone: bonded over LE, the LE link up, BlueZ notifies what it held.
    fake.bond_le();
    fake.le_link(true);
    wait_for("the state on", || notifications_state(&reader) == "on");
    wait_for("the advertisement withdrawn", || {
        !fake.seen().unregistered.is_empty()
    });
    fake.event(ancs::event_bytes(Kind::Added, 0, 4, 1));
    wait_for("the notification", || !got.lock().unwrap().shown.is_empty());
    assert_eq!(got.lock().unwrap().shown[0].summary, "Claire");
}

#[test]
fn the_le_link_lost_and_back_the_notifications_are_asked_again_without_failing() {
    let mut bus = Bus::start("relink");
    let (_daemon, got) = notifications::start(&mut bus);
    let fake = Fake::start(&mut bus, true, None);
    one_message(&fake);
    fake.add_ancs();
    let reader = bus.connect_blocking();
    start(&bus, settings("relink", ""));
    wait_for("the state on", || notifications_state(&reader) == "on");
    let registered = fake.seen().registered.len();

    // The iPhone out of reach: no longer « on », asked again (BlueZ: `InProgress`), advertised.
    fake.le_link(false);
    wait_for("the state waiting", || {
        notifications_state(&reader) == "waiting"
    });
    wait_for("asked again", || !fake.seen().in_progress.is_empty());
    wait_for("advertised again", || {
        fake.seen().registered.len() > registered
    });

    // Back: on again at once, not after a wait for a failure.
    let back = std::time::Instant::now();
    fake.le_link(true);
    wait_for("the state on again", || {
        notifications_state(&reader) == "on"
    });
    assert!(back.elapsed() < std::time::Duration::from_secs(10));
    fake.event(ancs::event_bytes(Kind::Added, 0, 4, 1));
    wait_for("the notification", || !got.lock().unwrap().shown.is_empty());
}

#[test]
fn the_iphones_le_side_at_a_private_address_is_paired_over_le() {
    let mut bus = Bus::start("le-side");
    let _daemon = notifications::start(&mut bus);
    let fake = Fake::bonded(&mut bus, true, None, Bond::Classic);
    fake.add_cached_ancs();
    // The iPhone, tapping the computer in its Bluetooth settings, connects over LE.
    fake.add_le_side();
    let reader = bus.connect_blocking();
    start(&bus, settings("le-side", ""));
    wait_for("the pairing", || !fake.seen().paired.is_empty());
    wait_for("the state", || notifications_state(&reader) == "pairing");
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(fake.seen().paired, [bluez::LE_PHONE]);
}

#[test]
fn the_notifications_state_says_what_is_missing() {
    use phone::bluez::{Ancs, Le, Phone, View};
    use phone::bus::Part;
    use phone::service::notifications_part;
    let phone = |le: Le| Phone {
        path: bluez::PHONE.into(),
        address: bluez::ADDRESS.into(),
        name: "iPhone".into(),
        paired: true,
        connected: true,
        battery: None,
        le,
    };
    let ancs = |le: Le, paired: bool, notifying: bool| Ancs {
        device: bluez::PHONE.into(),
        name: "iPhone".into(),
        paired,
        connected: true,
        notification_source: bluez::NS.into(),
        control_point: bluez::CP.into(),
        data_source: bluez::DS.into(),
        battery: None,
        le,
        notifying,
    };
    let classic = Le {
        bonded: false,
        connected: false,
        known: true,
    };
    let linked = Le {
        bonded: true,
        connected: true,
        known: true,
    };
    let view = |phone: Option<Phone>, ancs: Option<Ancs>| View {
        adapter: Some(bluez::ADAPTER.into()),
        powered: true,
        advertises: true,
        phone,
        ancs,
    };
    // The owner's iPhone: bonded over BR/EDR, ANCS kept by BlueZ, nothing notified.
    let owners = view(Some(phone(classic)), Some(ancs(classic, true, false)));
    assert_eq!(notifications_part(true, &owners, false), Part::Classic);
    assert_eq!(notifications_part(false, &owners, false), Part::Off);
    // Linked over LE, bonded, BlueZ not notifying: the iPhone's switch.
    let waiting = view(Some(phone(linked)), Some(ancs(linked, true, false)));
    assert_eq!(notifications_part(true, &waiting, false), Part::Allow);
    assert_eq!(notifications_part(true, &waiting, true), Part::On);
    // Over LE without an LE bond: the pairing.
    let unbonded = Le {
        bonded: false,
        ..linked
    };
    let pairing = view(Some(phone(classic)), Some(ancs(unbonded, true, false)));
    assert_eq!(notifications_part(true, &pairing, false), Part::Pairing);
    // Bonded over LE, away: waiting for it.
    let away = Le {
        connected: false,
        ..linked
    };
    let gone = view(Some(phone(away)), None);
    assert_eq!(notifications_part(true, &gone, false), Part::Waiting);
    // An older BlueZ (no bearers): never « classic », which it cannot tell.
    let old = Le {
        bonded: true,
        connected: false,
        known: false,
    };
    let older = view(Some(phone(old)), Some(ancs(old, true, false)));
    assert_eq!(notifications_part(true, &older, false), Part::Waiting);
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
