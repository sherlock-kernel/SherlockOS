//! The captures of « Téléphone » (`phone-<screen>-<theme>` in the target's `tmp` folder),
//! compared with `desktop/visual-check/references` after the CI's tests: the conversations and
//! one open, a new message, the keypad, a call under way, a call that rings, the contacts' whole
//! list and its search (lot PL-09), the iPhone away; the Android phone's conversation with an MMS's photo, and its list beside the
//! iPhone's card (lot AN-08); its calls of the session and its call that rings (lot AN-09), its contacts. A
//! fixed day and zone, so that the times shown hold still.

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

use std::time::Duration;

use iced_test::simulator::Simulator;
use phone::bus::Part;
use phone_app::app::{App, Pane, Section, Service};
use phone_app::service::{
    Attachment, Call, CallState, Conversation, HANDSET_CALL, Kind, Link, Person, Recent,
    RecentKind, Snapshot, Status, Text,
};
use sherlock_ui::color::{self, Theme};
use sherlock_ui::theme;

/// 2026-12-18 at 14:45 in Paris.
const NOW: i64 = 1_797_601_500;
const PARIS: i64 = 3600;

fn conversation(
    key: &str,
    title: &str,
    ago: i64,
    last: &str,
    outgoing: bool,
    unread: u32,
) -> Conversation {
    Conversation {
        key: key.into(),
        number: format!("+33{key}"),
        title: title.into(),
        time: NOW - ago,
        last: last.into(),
        outgoing,
        unread,
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        phone: "iPhone de Camille".into(),
        address: "AA:BB:CC:DD:EE:FF".into(),
        connected: true,
        notifications: Part::On,
        messages: Part::On,
        contacts: Part::On,
        contacts_count: 312,
        calls: Part::On,
        muted: false,
        audio_here: true,
        conversations: vec![
            conversation(
                "612345678",
                "Marie Curie",
                300,
                "Parfait, à tout à l'heure",
                false,
                2,
            ),
            conversation(
                "698765432",
                "Paul Langevin",
                3 * 3600,
                "Merci pour les photos !",
                true,
                0,
            ),
            conversation(
                "655443322",
                "Irène Joliot",
                86_400 + 600,
                "On se voit demain ?",
                false,
                0,
            ),
            conversation(
                "744556677",
                "+33 7 44 55 66 77",
                3 * 86_400,
                "Votre colis arrive demain entre 9 h et 13 h.",
                false,
                0,
            ),
            conversation("611223344", "Pierre", 20 * 86_400, "Bonne année !", true, 0),
        ],
        call_list: Vec::new(),
        kind: Kind::Iphone,
        handset: Vec::new(),
        silenced: false,
        recent: Vec::new(),
    }
}

fn text(id: u64, ago: i64, outgoing: bool, words: &str, status: Status) -> Text {
    Text {
        id,
        time: NOW - ago,
        outgoing,
        text: words.into(),
        status,
        attachments: Vec::new(),
    }
}

fn window(snapshot: Snapshot) -> App {
    let mut app = App::empty(Link::Session);
    app.epoch = NOW;
    app.offset = Some(PARIS);
    app.service = Service::Ready(Box::new(snapshot));
    app
}

fn call(state: CallState) -> Call {
    Call {
        path: "/org/pipewire/Telephony/ag0/call1".into(),
        number: "+33 6 12 34 56 78".into(),
        title: "Marie Curie".into(),
        state,
    }
}

/// The Android phone through KDE Connect: its history, a group, a code, no iOS limit.
fn galaxy() -> Snapshot {
    let mut s = snapshot();
    s.phone = "Galaxy S24".into();
    s.address = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6".into();
    s.kind = Kind::Android;
    s.calls = Part::Off;
    s.contacts_count = 248;
    s.conversations = vec![
        conversation(
            "612345678",
            "Marie Curie",
            300,
            "Regarde la vue !",
            false,
            2,
        ),
        conversation(
            "655443322,698765432",
            "Paul Langevin, Irène Joliot",
            2 * 3600,
            "Photo",
            false,
            0,
        ),
        conversation(
            "744556677",
            "Free",
            26 * 3600,
            "Votre code : 4521",
            false,
            0,
        ),
        conversation("611223344", "Pierre", 9 * 86_400, "Bonne année !", true, 0),
    ];
    for c in &mut s.conversations {
        c.key = format!("android:{}", c.key);
    }
    s.conversations[1].number = "+33 6 98 76 54 32, +33 6 55 44 33 22".into();
    s.conversations[2].number = "Free".into();
    s
}

/// A call of the Android phone's session, `ago` seconds before now.
fn recent(number: &str, name: &str, kind: RecentKind, ago: i64) -> Recent {
    Recent {
        number: number.into(),
        name: name.into(),
        kind,
        time: NOW - ago,
    }
}

/// An MMS's photo as the phone's thumbnail of it: a sky over the sea.
fn photo() -> Attachment {
    let side = 100u32;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (r, g, b) = if y < 58 {
                (120 + y as u8, 170 + (y / 2) as u8, 235)
            } else if y < 62 {
                (250, 214, 150)
            } else {
                (20 + (x / 4) as u8, 90 + (y / 3) as u8, 150 + (y / 4) as u8)
            };
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Attachment {
        part: 901,
        mime: "image/jpeg".into(),
        thumbnail: Some(iced::widget::image::Handle::from_rgba(side, side, pixels)),
    }
}

fn person(name: &str, numbers: &[&str], emails: &[&str]) -> Person {
    Person {
        name: name.into(),
        numbers: numbers.iter().map(|n| (*n).to_owned()).collect(),
        emails: emails.iter().map(|e| (*e).to_owned()).collect(),
    }
}

/// Fictitious contacts, by section letter then name as « Téléphone » sorts them.
fn people() -> Vec<Person> {
    vec![
        person("Ada Lovelace", &["+44 7700 900123"], &[]),
        person("Albert Camus", &["+33 6 21 43 65 87"], &[]),
        person("Émile Zola", &["+33 6 45 23 11 09"], &["emile@example.org"]),
        person("Hélène Boucher", &["+33 7 12 98 34 56"], &[]),
        person("Irène Joliot", &["+33 6 55 44 33 22"], &[]),
        person("Marc Bloch", &["+33 6 11 22 33 44"], &[]),
        person("Marguerite Yourcenar", &["+33 6 77 66 55 44"], &[]),
        person(
            "Marie Curie",
            &["+33 6 12 34 56 78", "01 44 27 00 00"],
            &["marie@example.org", "m.curie@example.com"],
        ),
        person("Mathilde", &["+33 7 01 02 03 04"], &[]),
        person(
            "Paul Langevin",
            &["+33 6 98 76 54 32"],
            &["paul@example.org"],
        ),
        person("Pierre", &["+33 6 11 22 33 45"], &[]),
        person("Simone Veil", &["+33 6 30 20 10 00"], &[]),
        person("Victor Hugo", &["+33 6 18 02 18 85"], &[]),
        person("3615 Météo", &["3615"], &[]),
    ]
}

fn capture(app: &App, name: &str, theme_name: &str) {
    sherlock_ui::motion::set_thread_still(Some(true));
    let mut ui = Simulator::with_size(phone_app::settings(), phone_app::look::WINDOW, app.view());
    let snapshot = ui.snapshot(&theme::window_theme()).unwrap();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(dir).unwrap();
    let name = format!("phone-{name}-{theme_name}");
    let _ = std::fs::remove_file(dir.join(format!("{name}-tiny-skia.png")));
    assert!(
        snapshot
            .matches_image(dir.join(format!("{name}.png")))
            .unwrap()
    );
}

#[test]
fn captures_of_the_phone() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut screens: Vec<(&str, App)> = Vec::new();

    let mut open = window(snapshot());
    open.pane = Pane::Conversation("612345678".into());
    if let Service::Ready(s) = &mut open.service {
        s.conversations[0].unread = 0;
    }
    open.thread = vec![
        text(1, 3 * 3600, false, "Tu passes ce soir ?", Status::Received),
        text(
            2,
            3 * 3600 - 60,
            true,
            "Oui, vers 20 h. J'apporte quelque chose ?",
            Status::Sent,
        ),
        text(
            3,
            3 * 3600 - 30,
            false,
            "Juste toi, ça suffit",
            Status::Received,
        ),
        text(
            4,
            900,
            true,
            "J'apporte le dessert quand même",
            Status::Failed,
        ),
        text(5, 600, true, "Je pars dans 10 minutes", Status::Sent),
        text(6, 300, false, "Parfait, à tout à l'heure", Status::Received),
        text(7, 20, true, "J'arrive", Status::Sending),
    ];
    open.draft = "À tout de suite".into();
    screens.push(("conversation", open));

    let mut list = window(snapshot());
    list.pane = Pane::Empty;
    screens.push(("messages", list));

    let mut new = window(snapshot());
    new.pane = Pane::New;
    new.to_query = "Ma".into();
    new.to_found = vec![
        ("Marc Bloch".into(), "+33 6 11 22 33 44".into()),
        ("Marie Curie".into(), "+33 6 12 34 56 78".into()),
        ("Mathilde".into(), "+33 7 01 02 03 04".into()),
    ];
    screens.push(("new-message", new));

    let mut keypad = window(snapshot());
    keypad.section = Section::Calls;
    keypad.dialled = "06 12 34".into();
    keypad.dial_found = vec![("Marie Curie".into(), "+33 6 12 34 56 78".into())];
    screens.push(("keypad", keypad));

    let mut active = snapshot();
    active.call_list = vec![call(CallState::Active)];
    active.muted = true;
    active.audio_here = false;
    let mut active = window(active);
    active.section = Section::Calls;
    active.started.insert(
        "/org/pipewire/Telephony/ag0/call1".into(),
        active.now - Duration::from_secs(83),
    );
    screens.push(("call", active));

    let mut ringing = snapshot();
    ringing.call_list = vec![call(CallState::Incoming)];
    let mut ringing = window(ringing);
    ringing.section = Section::Calls;
    screens.push(("incoming", ringing));

    let mut strip = snapshot();
    strip.call_list = vec![call(CallState::Incoming)];
    let mut strip = window(strip);
    strip.section = Section::Messages;
    screens.push(("incoming-strip", strip));

    // The whole list at once, by section letter; the contact chosen on the right.
    let mut listed = snapshot();
    listed.contacts_count = 14;
    let mut contacts = window(listed.clone());
    contacts.section = Section::Contacts;
    contacts.contacts = Some(people());
    contacts.contact = Some(7);
    screens.push(("contacts", contacts));

    // The search filters the list as it is typed.
    let mut search = window(listed);
    search.section = Section::Contacts;
    search.contacts = Some(people());
    search.contacts_query = "ma".into();
    screens.push(("contacts-search", search));

    // The Android phone alone: a conversation with its history and a photo.
    let mut android = App::empty(Link::Session);
    android.epoch = NOW;
    android.offset = Some(PARIS);
    android.service = Service::Absent;
    let mut shown = galaxy();
    shown.conversations[0].unread = 0;
    android.android = Some(Box::new(shown));
    android.kind = Kind::Android;
    android.pane = Pane::Conversation("android:612345678".into());
    android.thread = vec![
        text(1, 30 * 3600, false, "Vous êtes arrivés ?", Status::Received),
        text(
            2,
            30 * 3600 - 120,
            true,
            "Oui, il fait un temps superbe",
            Status::Sent,
        ),
        text(3, 320, false, "", Status::Received),
        text(4, 300, false, "Regarde la vue !", Status::Received),
        text(5, 60, true, "Magnifique, profitez bien", Status::Sending),
    ];
    android.thread[2].attachments = vec![photo()];
    screens.push(("android-conversation", android));

    // Beside the iPhone: two cards, the Android phone's list shown.
    let mut both = window(snapshot());
    both.android = Some(Box::new(galaxy()));
    both.kind = Kind::Android;
    screens.push(("android-messages", both));

    // The Android phone's calls of the session, beside « Appels par Bluetooth » (lot AN-09).
    let mut calls = App::empty(Link::Session);
    calls.epoch = NOW;
    calls.offset = Some(PARIS);
    calls.service = Service::Absent;
    calls.section = Section::Calls;
    let mut shown = galaxy();
    shown.recent = vec![
        recent(
            "+33 6 98 76 54 32",
            "Paul Langevin",
            RecentKind::Missed,
            600,
        ),
        recent(
            "+33 6 12 34 56 78",
            "Marie Curie",
            RecentKind::Incoming,
            2 * 3600,
        ),
        recent("", "", RecentKind::Missed, 5 * 3600),
        recent("+33 1 44 27 00 00", "", RecentKind::Outgoing, 27 * 3600),
    ];
    calls.android = Some(Box::new(shown.clone()));
    calls.kind = Kind::Android;
    screens.push(("android-calls", calls));

    // Its call that rings, as KDE Connect says it: « Couper la sonnerie », answered on the phone.
    let mut ringing = App::empty(Link::Session);
    ringing.epoch = NOW;
    ringing.offset = Some(PARIS);
    ringing.service = Service::Absent;
    ringing.section = Section::Calls;
    let handset = Call {
        path: HANDSET_CALL.into(),
        number: "+33 6 12 34 56 78".into(),
        title: "Marie Curie".into(),
        state: CallState::Incoming,
    };
    shown.handset = vec![handset.clone()];
    shown.call_list = vec![handset];
    ringing.android = Some(Box::new(shown));
    ringing.kind = Kind::Android;
    screens.push(("android-incoming", ringing));

    // The Android phone's contacts, shown the same.
    let mut android_contacts = App::empty(Link::Session);
    android_contacts.epoch = NOW;
    android_contacts.offset = Some(PARIS);
    android_contacts.service = Service::Absent;
    let mut six = galaxy();
    six.contacts_count = 6;
    android_contacts.android = Some(Box::new(six));
    android_contacts.kind = Kind::Android;
    android_contacts.section = Section::Contacts;
    android_contacts.contacts = Some(people()[..6].to_vec());
    screens.push(("android-contacts", android_contacts));

    let mut away = snapshot();
    away.connected = false;
    away.conversations.clear();
    away.messages = Part::Waiting;
    away.calls = Part::Waiting;
    away.contacts = Part::Waiting;
    screens.push(("not-connected", window(away)));

    for which in Theme::ALL {
        color::set_active(which);
        let theme_name = match which {
            Theme::Dark => "dark",
            Theme::Light => "light",
        };
        for (name, app) in &screens {
            capture(app, name, theme_name);
        }
    }
    color::set_active(Theme::Dark);
    sherlock_ui::i18n::set_thread_language(None);
}
