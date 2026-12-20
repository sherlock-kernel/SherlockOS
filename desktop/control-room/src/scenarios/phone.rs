//! « Téléphone » (lot PL-08, ADR 0078): Phone Link's guided set-up and settings. Without a
//! paired phone, the page leads to Bluetooth; with an iPhone paired and not linked, the steps
//! say where the set-up is; once linked, each part says its state and has its switch; the
//! iPhone's applications each have « Muet »; `phone.conf` is written. Against a fake
//! `org.sherlockos.Phone1` on a private bus: the service read, « Tout effacer » asked first and
//! called. Captures `phone-setup-tall-dark`, `phone-tall-<theme>`, `phone-muted-tall-dark`,
//! `phone-contacts-refused-tall-dark`. Every person is fictitious.

use std::sync::{Arc, Mutex};

use sherlock_ui::phone_settings as ps;
use system_services::bluetooth::{Bluetooth, Device, Kind};

use super::users::{Bus, drain};
use super::*;
use crate::phone_link::{Msg, Part, Read, State};

/// The page in a window tall enough to hold it whole.
const TALL: (f32, f32) = (1920.0, 1240.0);

const IPHONE: &str = "/org/bluez/hci0/dev_A4_C3_F0_12_34_56";
const ADDRESS: &str = "A4:C3:F0:12:34:56";

fn device(path: &str, name: &str, kind: Kind, paired: bool) -> Device {
    Device {
        path: path.to_owned(),
        name: name.to_owned(),
        kind,
        paired,
        connected: paired,
        battery: Some(64),
        apple: kind == Kind::Phone,
    }
}

fn bluez(devices: Vec<Device>) -> Message {
    Message::PhoneLink(Msg::Phones(Ok(Bluetooth {
        adapter: String::from("/org/bluez/hci0"),
        powered: true,
        connected: 1,
        devices,
        beacons: Default::default(),
    })))
}

fn headset() -> Device {
    device(
        "/org/bluez/hci0/dev_00_1B_66_00_00_01",
        "Casque WH-1000XM4",
        Kind::Headphones,
        true,
    )
}

fn iphone() -> Device {
    device(IPHONE, "iPhone de Camille", Kind::Phone, true)
}

fn apps() -> Vec<(String, String)> {
    [
        ("com.apple.MobileSMS", "Messages"),
        ("net.whatsapp.WhatsApp", "WhatsApp"),
        ("com.burbn.instagram", "Instagram"),
        ("com.apple.mobilecal", "Calendrier"),
        ("com.apple.mobilemail", "Mail"),
    ]
    .map(|(id, name)| (id.to_owned(), name.to_owned()))
    .to_vec()
}

/// What the service says of the linked iPhone, every part on.
fn linked() -> Read {
    Read {
        phone: String::from("iPhone de Camille"),
        address: String::from(ADDRESS),
        connected: true,
        notifications: State::On,
        messages: State::On,
        calls: State::On,
        contacts: State::On,
        contacts_count: 312,
        apps: apps(),
    }
}

fn read(read: Option<Read>) -> Message {
    Message::PhoneLink(Msg::Read(read.map(Box::new)))
}

fn found(app: &App, text: &str) -> bool {
    let mut ui = simulator(app, TALL);
    ui.find(text).is_ok()
}

#[test]
fn the_phone_page_guides_the_set_up_then_writes_phone_conf() {
    // No phone paired: a note and the way to Bluetooth.
    {
        let _theme = in_theme(Theme::Dark);
        let (_tmp, mut app) = bench("phone-none", Vec::new());
        let _ = app.update(Message::Go(Page::Phone));
        let _ = app.update(bluez(vec![headset()]));
        let _ = app.update(read(None));
        app.settle();
        assert!(found(&app, ps::NO_PHONE.get()));
        assert!(
            found(&app, ps::SERVICE_STOPPED.get()),
            "the service is not running"
        );
        let mut ui = simulator(&app, TALL);
        ui.click(ps::OPEN_BLUETOOTH.get())
            .expect("the way to Bluetooth");
        assert!(
            ui.into_messages()
                .any(|m| matches!(m, Message::Go(Page::Bluetooth)))
        );
    }

    let theme = in_theme(Theme::Dark);
    let (_tmp, mut app) = bench("phone", Vec::new());
    let _ = app.update(Message::Go(Page::Phone));
    let _ = app.update(bluez(vec![headset(), iphone()]));
    // The iPhone paired, not connected yet: the service waits for it.
    let waiting = Read {
        phone: String::from("iPhone de Camille"),
        address: String::from(ADDRESS),
        ..Read::default()
    };
    let _ = app.update(read(Some(waiting)));
    app.settle();
    let choices = app.phone_link.choices();
    assert_eq!(choices.len(), 1, "the paired phone only: {choices:?}");
    let help = ps::step_iphone_help("sherlockos");
    assert!(found(&app, help.as_str()), "what to turn on on the iPhone");
    assert!(found(&app, ps::NOT_CONNECTED.get()));
    assert!(found(&app, ps::STATE_WAITING.get()));
    assert!(found(&app, ps::STEP_DONE.get()), "the iPhone is chosen");
    assert!(found(&app, ps::APPS_NONE.get()));
    assert!(!found(&app, ps::OPEN_APP.get()), "not before the link");
    let path = capture(&app, "phone-setup-tall-dark", TALL);
    assert!(path.exists(), "{}", path.display());
    // Choosing it writes `phone.conf`.
    let address: desktop_config::phone::Address = ADDRESS.parse().expect("an address");
    let _ = app.update(Message::Set(Change::LinkPhone(address)));
    app.finish_writes();
    let text = fs::read_to_string(&app.paths.phone).expect("written");
    assert!(text.contains("phone = A4:C3:F0:12:34:56"), "{text}");

    // Linked, every part on: the parts in words, « Ouvrir Téléphone », the applications.
    let _ = app.update(read(Some(linked())));
    app.settle();
    assert!(found(&app, ps::CONNECTED.get()));
    assert!(found(&app, ps::contacts_on(312).as_str()));
    assert!(found(&app, "WhatsApp"));
    assert!(!found(&app, ps::SETUP.get()), "the set-up is done");
    {
        let mut ui = simulator(&app, TALL);
        ui.click(ps::OPEN_APP.get()).expect("« Ouvrir Téléphone »");
        assert!(
            ui.into_messages()
                .any(|m| matches!(m, Message::PhoneLink(Msg::OpenApp)))
        );
    }
    let path = capture(&app, "phone-tall-dark", TALL);
    assert!(path.exists());
    drop(theme);
    let light = in_theme(Theme::Light);
    let path = capture(&app, "phone-tall-light", TALL);
    assert!(path.exists());
    drop(light);
    let _theme = in_theme(Theme::Dark);

    // An application muted, and a part switched off.
    let _ = app.update(Message::Set(Change::LinkMuted(
        crate::app::intern_name("com.burbn.instagram"),
        true,
    )));
    let _ = app.update(Message::Set(Change::LinkPart(Part::Messages, false)));
    app.finish_writes();
    app.settle();
    let text = fs::read_to_string(&app.paths.phone).expect("written");
    assert!(text.contains("muted = com.burbn.instagram"), "{text}");
    assert!(text.contains("messages = false"), "{text}");
    assert!(found(&app, ps::APP_MUTED.get()));
    assert!(
        found(&app, ps::STATE_OFF.get()),
        "the switch says it at once"
    );
    let path = capture(&app, "phone-muted-tall-dark", TALL);
    assert!(path.exists());

    // The iPhone refuses its contacts: the page says what to turn on.
    let refused = Read {
        contacts: State::Refused,
        contacts_count: 0,
        ..linked()
    };
    let _ = app.update(read(Some(refused)));
    app.settle();
    assert!(found(&app, ps::STATE_CONTACTS_REFUSED.get()));
    let path = capture(&app, "phone-contacts-refused-tall-dark", TALL);
    assert!(path.exists());

    // Unmuted, the last one: `muted` is written empty. Every part on again.
    let _ = app.update(Message::Set(Change::LinkMuted(
        crate::app::intern_name("com.burbn.instagram"),
        false,
    )));
    let _ = app.update(Message::Set(Change::LinkPart(Part::Messages, true)));
    app.finish_writes();
    let (settings, _) = Settings::load(&app.paths);
    assert!(settings.phone.muted.is_empty() && settings.phone.messages);
    assert_eq!(settings.phone.phone, Some(address));
}

/// The fake service: its state, and the calls it got.
#[derive(Debug, Default)]
struct Fake {
    read: Read,
    cleared: usize,
}

struct Phone1(Arc<Mutex<Fake>>);

impl Phone1 {
    fn with<T>(&self, f: impl FnOnce(&Fake) -> T) -> T {
        f(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[zbus::interface(name = "org.sherlockos.Phone1")]
impl Phone1 {
    #[zbus(property)]
    fn phone(&self) -> String {
        self.with(|f| f.read.phone.clone())
    }

    #[zbus(property)]
    fn address(&self) -> String {
        self.with(|f| f.read.address.clone())
    }

    #[zbus(property)]
    fn connected(&self) -> bool {
        self.with(|f| f.read.connected)
    }

    #[zbus(property)]
    fn notifications(&self) -> String {
        self.with(|f| key(f.read.notifications))
    }

    #[zbus(property)]
    fn messages(&self) -> String {
        self.with(|f| key(f.read.messages))
    }

    #[zbus(property)]
    fn calls(&self) -> String {
        self.with(|f| key(f.read.calls))
    }

    #[zbus(property)]
    fn contacts(&self) -> String {
        self.with(|f| key(f.read.contacts))
    }

    #[zbus(property)]
    fn contacts_count(&self) -> u32 {
        self.with(|f| f.read.contacts_count)
    }

    #[zbus(property)]
    fn battery(&self) -> i32 {
        64
    }

    fn apps(&self) -> Vec<(String, String)> {
        self.with(|f| f.read.apps.clone())
    }

    fn clear_all(&self) {
        let mut fake = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        fake.cleared += 1;
        fake.read.apps.clear();
        fake.read.contacts_count = 0;
    }
}

fn key(state: State) -> String {
    match state {
        State::Off => "off",
        State::Waiting => "waiting",
        State::Pairing => "pairing",
        State::On => "on",
        State::Unavailable => "unavailable",
        State::Refused => "refused",
        State::Classic => "classic",
        State::Allow => "allow",
    }
    .to_owned()
}

#[test]
fn the_page_reads_the_service_and_clears_through_it() {
    let _theme = in_theme(Theme::Dark);
    let (tmp, mut app) = bench("phone-bus", Vec::new());
    let mut bus = Bus::start(&tmp.0);
    app.phone_link.bus = Some(bus.address.clone());
    let _ = app.update(Message::Go(Page::Phone));

    // No service on the bus: never started from here, said so.
    let tick = app.update(Message::PhoneLink(Msg::Tick));
    drain(&mut app, tick);
    assert!(app.phone_link.asked && app.phone_link.read.is_none());
    assert!(found(&app, ps::SERVICE_STOPPED.get()));

    let fake = Arc::new(Mutex::new(Fake {
        read: Read {
            contacts: State::Refused,
            calls: State::Unavailable,
            contacts_count: 0,
            ..linked()
        },
        cleared: 0,
    }));
    let served = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .expect("address")
        .name(crate::phone_link::NAME)
        .expect("name")
        .serve_at(crate::phone_link::PATH, Phone1(fake.clone()))
        .expect("Phone1")
        .build()
        .expect("the fake service");
    bus.served.push(served);

    let tick = app.update(Message::PhoneLink(Msg::Tick));
    drain(&mut app, tick);
    let read = app.phone_link.read.clone().expect("the service read");
    assert_eq!(read.phone, "iPhone de Camille");
    assert_eq!(read.address, ADDRESS);
    assert!(read.connected);
    assert_eq!(read.notifications, State::On);
    assert_eq!(read.contacts, State::Refused);
    assert_eq!(read.calls, State::Unavailable);
    assert_eq!(read.apps.len(), 5);
    assert!(found(&app, ps::STATE_CONTACTS_REFUSED.get()));
    assert!(found(&app, ps::STATE_CALLS_UNAVAILABLE.get()));

    // « Tout effacer » asks first; « Annuler » calls nothing.
    let messages: Vec<Message> = {
        let mut ui = simulator(&app, TALL);
        ui.click(ps::CLEAR.get()).expect("« Tout effacer »");
        ui.into_messages().collect()
    };
    assert!(
        matches!(messages.as_slice(), [Message::PhoneLink(Msg::AskClear)]),
        "{messages:?}"
    );
    let _ = app.update(Message::PhoneLink(Msg::AskClear));
    assert!(found(&app, ps::CLEAR_QUESTION.get()));
    let cancel = app.update(Message::PhoneLink(Msg::ConfirmClear(false)));
    drain(&mut app, cancel);
    assert_eq!(
        fake.lock().unwrap_or_else(PoisonError::into_inner).cleared,
        0
    );
    assert!(!found(&app, ps::CLEAR_QUESTION.get()));

    // « Effacer »: the service is asked once, the page reads it again and says it.
    let _ = app.update(Message::PhoneLink(Msg::AskClear));
    let confirm = app.update(Message::PhoneLink(Msg::ConfirmClear(true)));
    drain(&mut app, confirm);
    assert_eq!(
        fake.lock().unwrap_or_else(PoisonError::into_inner).cleared,
        1
    );
    assert!(app.phone_link.cleared);
    assert!(
        app.phone_link
            .read
            .as_ref()
            .is_some_and(|r| r.apps.is_empty())
    );
    assert!(found(&app, ps::CLEARED.get()));
    assert!(found(&app, ps::APPS_NONE.get()));
}

// The Android branch (lot AN-05, ADR 0079).

use crate::android::{self as droid, Device as Droid, Pairing};
use crate::phone_link::Branch;

const GALAXY: &str = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6";
const PIXEL: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f0";

fn droid(id: &str, name: &str, pairing: Pairing, linked: bool, key: &str) -> Droid {
    Droid {
        id: id.to_owned(),
        name: name.to_owned(),
        tablet: false,
        pairing,
        linked,
        key: key.to_owned(),
    }
}

fn android_read(devices: Vec<Droid>) -> droid::Read {
    droid::Read {
        devices,
        listening: true,
        private: true,
        problem: None,
        computer: String::from("sherlockos"),
        ..droid::Read::default()
    }
}

fn android(read: Option<droid::Read>) -> Message {
    Message::PhoneLink(Msg::Android(droid::Msg::Read(read.map(Box::new))))
}

/// The paired Galaxy, linked, with its signal and two applications seen.
fn galaxy_paired() -> droid::Read {
    let mut read = android_read(vec![droid(GALAXY, "Galaxy S24", Pairing::Paired, true, "")]);
    read.signals.insert(
        GALAXY.to_owned(),
        droid::Signal {
            network: String::from("LTE"),
            bars: 3,
        },
    );
    read.apps = vec![
        (String::from("com.whatsapp"), String::from("WhatsApp")),
        (String::from("com.google.android.gm"), String::from("Gmail")),
    ];
    read
}

fn clicked(app: &App, label: &str) -> Vec<Message> {
    let mut ui = simulator(app, TALL);
    ui.click(label).unwrap_or_else(|_| panic!("« {label} »"));
    ui.into_messages().collect()
}

#[test]
fn the_android_branch_guides_the_set_up_then_shows_the_paired_phone() {
    let theme = in_theme(Theme::Dark);
    let (_tmp, mut app) = bench("phone-android", Vec::new());
    let _ = app.update(Message::Go(Page::Phone));
    let _ = app.update(bluez(vec![headset()]));
    let _ = app.update(read(None));
    let _ = app.update(android(Some(android_read(Vec::new()))));
    app.settle();
    // No iPhone and no Android phone: the iPhone's set-up, « Android » beside it.
    assert_eq!(app.phone_link.branch(&app.settings.phone), Branch::IPhone);
    let chosen = clicked(&app, ps::BRANCH_ANDROID.get());
    assert!(
        chosen
            .iter()
            .any(|m| matches!(m, Message::PhoneLink(Msg::Branch(Branch::Android)))),
        "{chosen:?}"
    );
    let _ = app.update(Message::PhoneLink(Msg::Branch(Branch::Android)));
    app.settle();
    assert!(found(&app, ps::ANDROID_STEP_INSTALL.get()));
    assert!(found(&app, ps::ANDROID_FDROID.get()) && found(&app, ps::ANDROID_PLAY.get()));
    assert!(found(
        &app,
        ps::android_step_open_help("sherlockos").as_str()
    ));
    assert!(found(&app, ps::ANDROID_NEARBY_NONE.get()));
    assert!(!found(&app, ps::NO_PHONE.get()), "not the iPhone's set-up");

    // A phone heard, another asking with its eight characters.
    let _ = app.update(android(Some(android_read(vec![
        droid(GALAXY, "Galaxy S24", Pairing::Nearby, true, ""),
        droid(PIXEL, "Pixel 8", Pairing::Asked, true, "8F3A1C2E"),
    ]))));
    app.settle();
    assert!(found(&app, "Galaxy S24") && found(&app, "Pixel 8"));
    assert!(
        found(&app, ps::android_code("8F3A1C2E").as_str()) || {
            let mut ui = simulator(&app, TALL);
            ui.find(format!(
                "{} {}",
                ps::ANDROID_ASKED.get(),
                ps::android_code("8F3A1C2E")
            ))
            .is_ok()
        }
    );
    let path = capture(&app, "phone-android-setup-tall-dark", TALL);
    assert!(path.exists(), "{}", path.display());
    let pair = clicked(&app, ps::ANDROID_PAIR.get());
    assert!(
        pair.iter().any(|m| matches!(
            m,
            Message::PhoneLink(Msg::Android(droid::Msg::Pair(id))) if id == GALAXY
        )),
        "{pair:?}"
    );
    let accept = clicked(&app, ps::ANDROID_ACCEPT.get());
    assert!(
        accept.iter().any(|m| matches!(
            m,
            Message::PhoneLink(Msg::Android(droid::Msg::Accept(id))) if id == PIXEL
        )),
        "{accept:?}"
    );

    // An open Wi-Fi is said; an address that is not one too.
    let mut open = android_read(Vec::new());
    open.private = false;
    let _ = app.update(android(Some(open)));
    app.settle();
    assert!(found(&app, ps::ANDROID_OPEN_NETWORK.get()));
    let _ = app.update(Message::PhoneLink(Msg::Android(droid::Msg::ShowAddress)));
    let _ = app.update(Message::PhoneLink(Msg::Android(droid::Msg::Address(
        String::from("192.168.1."),
    ))));
    let _ = app.update(Message::PhoneLink(Msg::Android(droid::Msg::AddAddress)));
    app.settle();
    assert!(found(&app, ps::ANDROID_ADDRESS_WRONG.get()));

    // Paired and linked: its state, its signal, its parts, its applications.
    let _ = app.update(android(Some(galaxy_paired())));
    app.settle();
    assert!(found(&app, ps::ANDROID_LINKED.get()));
    assert!(found(&app, ps::android_signal("LTE", 3).as_str()));
    assert!(found(&app, ps::ANDROID_CLIPBOARD_ON.get()));
    assert!(found(&app, ps::ANDROID_NOTIFICATIONS_ON.get()));
    assert!(found(&app, "WhatsApp") && found(&app, "Gmail"));
    assert!(
        !found(&app, ps::ANDROID_STEP_INSTALL.get()),
        "the set-up is done"
    );
    let ring = clicked(&app, ps::ANDROID_RING.get());
    assert!(
        ring.iter().any(|m| matches!(
            m,
            Message::PhoneLink(Msg::Android(droid::Msg::Ring(id))) if id == GALAXY
        )),
        "{ring:?}"
    );
    let path = capture(&app, "phone-android-tall-dark", TALL);
    assert!(path.exists());
    drop(theme);
    let light = in_theme(Theme::Light);
    let path = capture(&app, "phone-android-tall-light", TALL);
    assert!(path.exists());
    drop(light);
    let _theme = in_theme(Theme::Dark);

    // The clipboard switched off and an application muted: `phone.conf`.
    let _ = app.update(Message::Set(Change::LinkClipboard(false)));
    let _ = app.update(Message::Set(Change::LinkMuted(
        crate::app::intern_name("com.whatsapp"),
        true,
    )));
    app.finish_writes();
    app.settle();
    let text = fs::read_to_string(&app.paths.phone).expect("written");
    assert!(text.contains("clipboard = false"), "{text}");
    assert!(text.contains("muted = com.whatsapp"), "{text}");
    assert!(found(&app, ps::APP_MUTED.get()));

    // « Oublier ce téléphone » asks first.
    let forget = clicked(&app, ps::ANDROID_FORGET.get());
    assert!(
        forget.iter().any(|m| matches!(
            m,
            Message::PhoneLink(Msg::Android(droid::Msg::AskForget(id))) if id == GALAXY
        )),
        "{forget:?}"
    );
    let _ = app.update(Message::PhoneLink(Msg::Android(droid::Msg::AskForget(
        GALAXY.to_owned(),
    ))));
    app.settle();
    assert!(found(
        &app,
        ps::android_forget_question("Galaxy S24").as_str()
    ));

    // Without a choice, a paired Android phone and no iPhone show the Android branch.
    let (_tmp, mut fresh) = bench("phone-android-alone", Vec::new());
    let _ = fresh.update(Message::Go(Page::Phone));
    let _ = fresh.update(bluez(vec![headset()]));
    let _ = fresh.update(android(Some(galaxy_paired())));
    assert_eq!(
        fresh.phone_link.branch(&fresh.settings.phone),
        Branch::Android
    );
    // The search's « Faire sonner le téléphone » opens it too.
    let _ = app.update(Message::PhoneLink(Msg::Branch(Branch::IPhone)));
    let _ = app.update(Message::Open(crate::search::Setting::PhoneRing));
    assert_eq!(app.phone_link.branch(&app.settings.phone), Branch::Android);
}

/// The fake Android service: its phones, and the calls it got.
#[derive(Debug, Default)]
struct DroidFake {
    called: Vec<(String, String)>,
}

struct Android1(Arc<Mutex<DroidFake>>);

impl Android1 {
    fn note(&self, method: &str, argument: String) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .called
            .push((method.to_owned(), argument));
    }
}

#[zbus::interface(name = "org.sherlockos.Android1")]
impl Android1 {
    fn devices(&self) -> Vec<(String, String, String, String, bool, String)> {
        vec![
            (
                GALAXY.to_owned(),
                "Galaxy S24\u{202e}".to_owned(),
                "phone".to_owned(),
                "paired".to_owned(),
                true,
                String::new(),
            ),
            (
                PIXEL.to_owned(),
                "Pixel 8".to_owned(),
                "tablet".to_owned(),
                "asked".to_owned(),
                true,
                "8F3A1C2E".to_owned(),
            ),
            (
                "bad".to_owned(),
                "Inconnu".to_owned(),
                "phone".to_owned(),
                "strange".to_owned(),
                false,
                String::new(),
            ),
        ]
    }

    fn status(&self) -> (bool, bool, String, String) {
        (true, true, "port-busy".to_owned(), "sherlockos".to_owned())
    }

    fn signals(&self) -> Vec<(String, String, u8)> {
        vec![(GALAXY.to_owned(), "5G".to_owned(), 9)]
    }

    fn apps(&self) -> Vec<(String, String)> {
        vec![
            ("com.whatsapp".to_owned(), "WhatsApp".to_owned()),
            ("not a package".to_owned(), "Mauvaise".to_owned()),
        ]
    }

    fn pair(&self, id: String) {
        self.note("Pair", id);
    }

    fn accept(&self, id: String) {
        self.note("Accept", id);
    }

    fn ring(&self, id: String) {
        self.note("Ring", id);
    }

    fn unpair(&self, id: String) {
        self.note("Unpair", id);
    }

    fn hello(&self, address: String) {
        self.note("Hello", address);
    }
}

#[test]
fn the_android_branch_reads_the_service_and_asks_it() {
    let _theme = in_theme(Theme::Dark);
    let (tmp, mut app) = bench("phone-android-bus", Vec::new());
    let mut bus = Bus::start(&tmp.0);
    app.phone_link.bus = Some(bus.address.clone());
    let opened = app.update(Message::Go(Page::Phone));
    drain(&mut app, opened);
    // No service: said so in the Android branch.
    assert!(app.phone_link.android.asked && app.phone_link.android.read.is_none());
    let _ = app.update(Message::PhoneLink(Msg::Branch(Branch::Android)));
    assert!(found(&app, ps::ANDROID_STOPPED.get()));

    let fake = Arc::new(Mutex::new(DroidFake::default()));
    let served = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .expect("address")
        .name(droid::NAME)
        .expect("name")
        .serve_at(droid::PATH, Android1(fake.clone()))
        .expect("Android1")
        .build()
        .expect("the fake service");
    bus.served.push(served);

    let tick = app.update(Message::PhoneLink(Msg::Tick));
    drain(&mut app, tick);
    let read = app
        .phone_link
        .android
        .read
        .clone()
        .expect("the service read");
    assert_eq!(read.devices.len(), 2, "a state not known is left out");
    assert_eq!(read.devices[0].name, "Galaxy S24", "its name cleaned");
    assert!(read.devices[1].tablet && read.devices[1].key == "8F3A1C2E");
    assert_eq!(read.problem, Some(droid::Problem::PortBusy));
    assert_eq!(read.computer, "sherlockos");
    assert_eq!(read.signals[GALAXY].bars, 4, "bounded");
    assert_eq!(
        read.apps,
        [("com.whatsapp".to_owned(), "WhatsApp".to_owned())]
    );
    app.settle();
    assert!(found(&app, ps::android_signal("5G", 4).as_str()));
    assert!(found(&app, ps::ANDROID_ASKED.get()) || found(&app, "Pixel 8"));

    // Each button reaches the service, which is read again.
    let android = |m: droid::Msg| Message::PhoneLink(Msg::Android(m));
    for message in [
        android(droid::Msg::Accept(PIXEL.to_owned())),
        android(droid::Msg::Ring(GALAXY.to_owned())),
        android(droid::Msg::AskForget(GALAXY.to_owned())),
        android(droid::Msg::ConfirmForget(true)),
        android(droid::Msg::Address(String::from(" 192.168.1.42 "))),
        android(droid::Msg::AddAddress),
    ] {
        let task = app.update(message);
        drain(&mut app, task);
    }
    let called = fake
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .called
        .clone();
    assert_eq!(
        called,
        [
            ("Accept".to_owned(), PIXEL.to_owned()),
            ("Ring".to_owned(), GALAXY.to_owned()),
            ("Unpair".to_owned(), GALAXY.to_owned()),
            ("Hello".to_owned(), "192.168.1.42".to_owned()),
        ]
    );
    assert_eq!(app.phone_link.android.hello, Some(true));
    assert_eq!(app.phone_link.android.rung.as_deref(), Some(GALAXY));
    assert!(!app.phone_link.android.failed);
}

// Samsung's extras (lot AN-16).

#[test]
fn the_galaxy_s_screen_its_advice_and_what_stays_closed() {
    let _theme = in_theme(Theme::Dark);
    let (_tmp, mut app) = bench("phone-android-galaxy", Vec::new());
    let _ = app.update(Message::Go(Page::Phone));
    let _ = app.update(bluez(vec![headset()]));
    let _ = app.update(android(Some(galaxy_paired())));
    app.settle();
    assert!(found(&app, ps::ANDROID_SCREEN.get()));
    assert!(
        found(&app, ps::ANDROID_SAMSUNG.get()),
        "One UI's advice for a Galaxy"
    );
    assert!(found(&app, ps::ANDROID_LIMITS.get()));
    for line in ps::ANDROID_LIMIT_LINES {
        assert!(found(&app, line.get()), "{}", line.get());
    }
    let path = capture(&app, "phone-android-galaxy-tall-dark", TALL);
    assert!(path.exists());

    // « Afficher l'écran » and « Sans fil » start scrcpy with the phone's name.
    let shown = clicked(&app, ps::ANDROID_SCREEN_SHOW.get());
    assert!(
        shown.iter().any(|m| matches!(
            m,
            Message::PhoneLink(Msg::Android(droid::Msg::Screen(false)))
        )),
        "{shown:?}"
    );
    app.phone_link.android.scrcpy = Some(Some(std::path::PathBuf::from("/usr/bin/scrcpy")));
    let _ = app.update(Message::PhoneLink(Msg::Android(droid::Msg::Screen(false))));
    let _ = app.update(Message::PhoneLink(Msg::Android(droid::Msg::Screen(true))));
    app.settle();
    assert_eq!(
        app.phone_link.android.started,
        [
            vec![
                "/usr/bin/scrcpy".to_owned(),
                "--stay-awake".to_owned(),
                "--window-title=Galaxy S24".to_owned(),
            ],
            vec![
                "/usr/bin/scrcpy".to_owned(),
                "--stay-awake".to_owned(),
                "--tcpip".to_owned(),
                "--window-title=Galaxy S24".to_owned(),
            ],
        ]
    );
    assert!(found(&app, ps::ANDROID_SCREEN_SHOWN.get()));
    // Without scrcpy: said, nothing started.
    app.phone_link.android.scrcpy = Some(None);
    let _ = app.update(Message::PhoneLink(Msg::Android(droid::Msg::Screen(false))));
    app.settle();
    assert!(found(&app, ps::ANDROID_SCREEN_MISSING.get()));
    assert_eq!(app.phone_link.android.started.len(), 2);

    // Another maker's phone: no One UI advice.
    let mut pixel = galaxy_paired();
    pixel.devices[0].name = String::from("Pixel 8");
    let _ = app.update(android(Some(pixel)));
    app.settle();
    assert!(!found(&app, ps::ANDROID_SAMSUNG.get()));
}
