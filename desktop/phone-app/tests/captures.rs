//! The captures of « Téléphone » (`phone-<screen>-<theme>` in the target's `tmp` folder),
//! compared with `desktop/visual-check/references` after the CI's tests: the conversations and
//! one open, a new message, the keypad, a call under way, a call that rings, the contacts, the
//! iPhone away. A fixed day and zone, so that the times shown hold still.

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

use std::time::Duration;

use iced_test::simulator::Simulator;
use phone::bus::Part;
use phone_app::app::{App, Pane, Section, Service};
use phone_app::service::{Call, CallState, Conversation, Link, Snapshot, Status, Text};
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
    }
}

fn text(id: u64, ago: i64, outgoing: bool, words: &str, status: Status) -> Text {
    Text {
        id,
        time: NOW - ago,
        outgoing,
        text: words.into(),
        status,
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

    let mut contacts = window(snapshot());
    contacts.section = Section::Contacts;
    contacts.contacts = Some(vec![
        ("Irène Joliot".into(), "+33 6 55 44 33 22".into()),
        ("Marc Bloch".into(), "+33 6 11 22 33 44".into()),
        ("Marie Curie".into(), "+33 6 12 34 56 78".into()),
        ("Paul Langevin".into(), "+33 6 98 76 54 32".into()),
        ("Pierre".into(), "+33 6 11 22 33 44".into()),
    ]);
    screens.push(("contacts", contacts));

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
