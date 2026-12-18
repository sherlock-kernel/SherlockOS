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
