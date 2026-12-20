//! The window's state without any bus: what a read shows, what the fields take, what the
//! buttons ask. The service itself is faked in `tests/bus.rs`.

use std::time::Duration;

use phone::bus::Part;

use super::*;
use crate::service::{Call, Conversation, Kind, Person, Status};

fn conversation(key: &str, number: &str, title: &str, unread: u32) -> Conversation {
    Conversation {
        key: key.into(),
        number: number.into(),
        title: title.into(),
        time: 1_797_601_500,
        last: "Salut".into(),
        outgoing: false,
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
        contacts_count: 3,
        calls: Part::On,
        muted: false,
        audio_here: true,
        conversations: vec![
            conversation("612345678", "+33612345678", "Marie Curie", 2),
            conversation("698765432", "0698765432", "0698765432", 0),
        ],
        call_list: Vec::new(),
        kind: Kind::Iphone,
        handset: Vec::new(),
        silenced: false,
        recent: Vec::new(),
    }
}

fn app() -> App {
    let mut app = App::empty(Link::Session);
    let _ = app.update(Message::Read(Ok(Box::new(snapshot()))));
    app
}

#[test]
fn a_read_shows_the_service_and_an_absent_one_says_so() {
    let mut app = App::empty(Link::Session);
    assert_eq!(app.service, Service::Reading);
    let _ = app.update(Message::Read(Err(Unread::Absent)));
    assert_eq!(app.service, Service::Absent);
    let _ = app.update(Message::Read(Ok(Box::new(snapshot()))));
    assert_eq!(app.snapshot().map(Snapshot::unread), Some(2));
    let _ = app.update(Message::Read(Err(Unread::Silent("no".into()))));
    assert_eq!(
        app.service,
        Service::Absent,
        "a silent service is shown absent"
    );
}

#[test]
fn a_conversation_opens_on_messages_and_closes_when_the_service_forgets_it() {
    let mut app = app();
    app.section = Section::Contacts;
    let _ = app.update(Message::Conversation("612345678".into()));
    assert_eq!(app.section, Section::Messages);
    assert_eq!(app.pane, Pane::Conversation("612345678".into()));
    let _ = app.update(Message::ThreadRead(
        "612345678".into(),
        Ok(vec![Text {
            id: 1,
            time: 1,
            outgoing: false,
            text: "Salut".into(),
            status: Status::Received,
            attachments: Vec::new(),
        }]),
    ));
    assert_eq!(app.thread.len(), 1);
    let _ = app.update(Message::ThreadRead("698765432".into(), Ok(Vec::new())));
    assert_eq!(
        app.thread.len(),
        1,
        "another conversation's messages are not shown"
    );
    let mut emptied = snapshot();
    emptied.conversations.clear();
    let _ = app.update(Message::Read(Ok(Box::new(emptied))));
    assert_eq!(app.pane, Pane::Empty, "« Tout effacer » closes it");
    assert!(app.thread.is_empty());
}

#[test]
fn a_reply_goes_to_the_conversation_and_comes_back_when_refused() {
    let mut app = app();
    let _ = app.update(Message::Conversation("612345678".into()));
    assert!(!app.can_send(), "nothing typed");
    let _ = app.update(Message::Draft("   ".into()));
    assert!(!app.can_send(), "only spaces");
    let _ = app.update(Message::Draft("À ce soir".into()));
    assert_eq!(app.recipient().as_deref(), Some("+33612345678"));
    assert!(app.can_send());
    let _ = app.update(Message::SendDraft);
    assert!(app.draft.is_empty(), "the field empties at once");
    assert!(!app.can_send(), "one at a time");
    let ask = Ask::Send {
        number: "+33612345678".into(),
        text: "À ce soir".into(),
    };
    let _ = app.update(Message::Done(ask, Err(Refusal::Silent)));
    assert_eq!(app.draft, "À ce soir", "given back to the field");
    assert!(matches!(
        app.failure,
        Some(Failure {
            refusal: Refusal::Silent,
            ..
        })
    ));
    let _ = app.update(Message::Draft("x".repeat(MAX_TEXT + 1)));
    assert_eq!(app.draft, "À ce soir", "longer than the service sends");
}

#[test]
fn nothing_is_sent_while_the_phone_is_away() {
    let mut app = app();
    let mut away = snapshot();
    away.connected = false;
    let _ = app.update(Message::Read(Ok(Box::new(away))));
    let _ = app.update(Message::Conversation("612345678".into()));
    let _ = app.update(Message::Draft("Salut".into()));
    assert!(!app.can_send());
}

#[test]
fn a_new_message_goes_to_a_contact_or_a_number_typed_and_opens_its_conversation() {
    let mut app = app();
    let _ = app.update(Message::NewMessage);
    assert_eq!(app.pane, Pane::New);
    let _ = app.update(Message::Draft("Coucou".into()));
    assert_eq!(app.recipient(), None, "nobody chosen");
    let _ = app.update(Message::Recipient("Ma".into()));
    assert_eq!(app.recipient(), None, "a name is not a number");
    let _ = app.update(Message::Found(
        Search::Recipient,
        "Ma".into(),
        vec![("Marc".into(), "0611111111".into())],
    ));
    assert_eq!(app.to_found.len(), 1);
    let _ = app.update(Message::Found(Search::Recipient, "M".into(), Vec::new()));
    assert_eq!(app.to_found.len(), 1, "an older search's answer is dropped");
    let _ = app.update(Message::Recipient("06 11 22 33 44".into()));
    assert_eq!(app.recipient().as_deref(), Some("06 11 22 33 44"));
    let _ = app.update(Message::Choose("Marc".into(), "0611111111".into()));
    assert_eq!(app.recipient().as_deref(), Some("0611111111"));
    let _ = app.update(Message::SendDraft);
    assert_eq!(app.pending.as_deref(), Some("0611111111"));
    let mut filed = snapshot();
    filed
        .conversations
        .insert(0, conversation("611111111", "+33611111111", "Marc", 0));
    let _ = app.update(Message::Read(Ok(Box::new(filed))));
    assert_eq!(
        app.pane,
        Pane::Conversation("611111111".into()),
        "the new conversation opens once filed, its number compared as the service does"
    );
    assert_eq!(app.pending, None);
}

#[test]
fn message_from_a_contact_opens_their_conversation_or_a_new_one() {
    let mut app = app();
    let _ = app.update(Message::MessageTo(
        "Marie Curie".into(),
        "06 12 34 56 78".into(),
    ));
    assert_eq!(app.pane, Pane::Conversation("612345678".into()));
    let _ = app.update(Message::MessageTo("Paul".into(), "0700000000".into()));
    assert_eq!(app.pane, Pane::New);
    assert_eq!(app.to, Some(("Paul".into(), "0700000000".into())));
    let _ = app.update(Message::Back);
    assert_eq!(app.pane, Pane::Empty, "Escape closes « Nouveau message »");
}

#[test]
fn the_keypad_takes_a_number_and_refuses_anything_else() {
    let mut app = app();
    let _ = app.update(Message::Dialled("06 12-ab*#+".into()));
    assert_eq!(app.dialled, "06 12*#+");
    let _ = app.update(Message::Erase);
    assert_eq!(app.dialled, "06 12*#");
    let _ = app.update(Message::Dialled(String::new()));
    for key in "0612x".chars() {
        let _ = app.update(Message::Key(key));
    }
    assert_eq!(app.dialled, "0612");
    for _ in 0..40 {
        let _ = app.update(Message::Key('9'));
    }
    assert_eq!(app.dialled.chars().count(), MAX_NUMBER);
    let _ = app.update(Message::Call("abc".into()));
    assert!(
        matches!(
            &app.failure,
            Some(Failure {
                refusal: Refusal::Invalid,
                ..
            })
        ),
        "a number that cannot be dialled is said, not sent"
    );
    let _ = app.update(Message::Done(Ask::Dial("0612".into()), Ok(())));
    assert!(app.dialled.is_empty(), "dialled: the field empties");
}

#[test]
fn the_call_shown_is_the_one_that_rings_and_an_active_one_counts() {
    let mut app = app();
    let mut calls = snapshot();
    calls.call_list = vec![
        Call {
            path: "/ag0/call1".into(),
            number: "+33612345678".into(),
            title: "Marie Curie".into(),
            state: CallState::Active,
        },
        Call {
            path: "/ag0/call2".into(),
            number: String::new(),
            title: "Numéro masqué".into(),
            state: CallState::Waiting,
        },
        Call {
            path: "/ag0/call0".into(),
            number: String::new(),
            title: String::new(),
            state: CallState::Disconnected,
        },
    ];
    let _ = app.update(Message::Read(Ok(Box::new(calls.clone()))));
    assert_eq!(
        app.current_call().map(|c| c.path.as_str()),
        Some("/ag0/call2"),
        "the one that rings first"
    );
    assert!(app.counting());
    let started = app.started["/ag0/call1"];
    let _ = app.update(Message::Tick(started + Duration::from_secs(83)));
    assert_eq!(app.duration("/ag0/call1"), Some(Duration::from_secs(83)));
    let _ = app.update(Message::Read(Ok(Box::new(calls.clone()))));
    assert_eq!(
        app.started["/ag0/call1"], started,
        "a read does not restart the count"
    );
    calls.call_list.remove(1);
    let _ = app.update(Message::Read(Ok(Box::new(calls.clone()))));
    assert_eq!(
        app.current_call().map(|c| c.path.as_str()),
        Some("/ag0/call1")
    );
    let _ = app.update(Message::Keypad);
    let _ = app.update(Message::Tone('5'));
    let _ = app.update(Message::Tone('x'));
    assert_eq!(app.tones, "5");
    calls.call_list.clear();
    let _ = app.update(Message::Read(Ok(Box::new(calls))));
    assert!(!app.counting() && !app.keypad && app.tones.is_empty());
    assert_eq!(app.current_call(), None);
}

#[test]
fn a_message_arriving_in_the_conversation_on_screen_is_marked_read_once() {
    let mut app = app();
    let _ = app.update(Message::Conversation("698765432".into()));
    let mut arrived = snapshot();
    arrived.conversations[1].unread = 1;
    let _ = app.update(Message::Read(Ok(Box::new(arrived.clone()))));
    assert_eq!(app.marked, Some(("698765432".into(), 1)));
    app.marked = Some(("698765432".into(), 1));
    let _ = app.update(Message::Read(Ok(Box::new(arrived))));
    assert_eq!(
        app.marked,
        Some(("698765432".into(), 1)),
        "not again for the same count"
    );
}

#[test]
fn the_command_line_and_another_instance_open_what_they_ask() {
    let mut app = app();
    let _ = app.update(Message::Asked(Open::Call));
    assert_eq!(app.section, Section::Calls);
    let _ = app.update(Message::Asked(Open::Messages));
    assert_eq!(app.section, Section::Messages);
    let _ = app.update(Message::Asked(Open::Conversation("612345678".into())));
    assert_eq!(app.pane, Pane::Conversation("612345678".into()));
}

#[test]
fn the_settings_open_control_rooms_page_of_the_phone() {
    use std::sync::Mutex;
    static STARTED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    fn record(program: &str, args: &[&str]) {
        let mut line = vec![program.to_owned()];
        line.extend(args.iter().map(|a| (*a).to_owned()));
        STARTED.lock().unwrap().push(line.join(" "));
    }
    let mut app = app();
    app.starter = record;
    let _ = app.update(Message::OpenSettings);
    assert_eq!(*STARTED.lock().unwrap(), ["control-room --page phone"]);
}

#[test]
fn the_keypad_searches_without_the_prefix() {
    assert_eq!(keypad_digits("0612"), "612");
    assert_eq!(keypad_digits("0033612"), "33612");
    assert_eq!(keypad_digits("06"), "06", "one digit left is too few");
    assert_eq!(keypad_digits("612"), "612");
}

#[test]
fn a_number_typed_is_recognised() {
    assert_eq!(typed_number(" +33 6 12 "), Some("+33 6 12".into()));
    assert_eq!(typed_number("06"), None, "two digits are not a number yet");
    assert_eq!(typed_number("Marie"), None);
    assert_eq!(typed_number("06a"), None);
}

#[test]
fn the_android_phone_dials_through_hfp_only_when_hfp_holds_it() {
    let mut android = snapshot();
    android.phone = "Galaxy S24".into();
    android.kind = Kind::Android;
    android.calls = Part::Off;
    let mut bluetooth = snapshot();
    bluetooth.call_list = vec![Call {
        path: "/org/pipewire/Telephony/ag0/call1".into(),
        number: "+33612345678".into(),
        title: "Marie Curie".into(),
        state: CallState::Incoming,
    }];
    // Another phone over Bluetooth: its calls are shown, not dialled from the Android phone.
    let shown = service::combine(Some(&bluetooth), &android);
    assert_eq!(shown.calls, Part::Off);
    assert_eq!(shown.call_list.len(), 1);
    assert_eq!(shown.kind, Kind::Android);
    // The same phone over both links, its name written either way.
    bluetooth.phone = "galaxy s24".into();
    assert!(service::same_phone(&bluetooth, &android));
    assert_eq!(service::combine(Some(&bluetooth), &android).calls, Part::On);
    // No Bluetooth service.
    assert_eq!(service::combine(None, &android).calls, Part::Off);
}

#[test]
fn a_request_goes_to_the_phone_that_answers_it() {
    let send = Ask::Send {
        number: "0612345678".into(),
        text: "x".into(),
    };
    assert_eq!(send.target(Kind::Android), Kind::Android);
    assert_eq!(send.target(Kind::Iphone), Kind::Iphone);
    assert_eq!(
        Ask::MarkRead("android:612345678".into()).target(Kind::Iphone),
        Kind::Android
    );
    assert_eq!(
        Ask::MarkRead("612345678".into()).target(Kind::Android),
        Kind::Iphone
    );
    assert_eq!(
        Ask::Dial("0612345678".into()).target(Kind::Android),
        Kind::Iphone
    );
    assert_eq!(
        Ask::SaveAttachment { id: 1, part: 2 }.target(Kind::Iphone),
        Kind::Android
    );
}

fn person(name: &str, number: &str, email: Option<&str>) -> Person {
    Person {
        name: name.into(),
        numbers: vec![number.into()],
        emails: email.into_iter().map(str::to_owned).collect(),
    }
}

/// The list as the service gives it, by name, read for the phone and count asked.
fn listed(app: &mut App) {
    app.contacts_of = Some((Kind::Iphone, 3));
    app.contacts_read(
        Kind::Iphone,
        3,
        Ok(vec![
            person("3615 Météo", "3615", None),
            person("Émile Zola", "+33 6 45 23 11 09", Some("emile@example.org")),
            person("Marie Curie", "+33 6 12 34 56 78", None),
            person("éric", "06 00 00 00 01", None),
        ]),
    );
}

#[test]
fn contacts_are_listed_by_letter_and_filtered_by_the_search() {
    let mut app = app();
    listed(&mut app);
    let names: Vec<&str> = app
        .contacts
        .iter()
        .flatten()
        .map(|p| p.name.as_str())
        .collect();
    // Accents folded into their letter, case ignored, « # » last.
    assert_eq!(names, ["Émile Zola", "éric", "Marie Curie", "3615 Météo"]);
    assert_eq!(crate::view::contacts::letter("Émile"), 'E');
    assert_eq!(crate::view::contacts::letter("3615"), '#');
    assert_eq!(crate::view::contacts::letter("😀 Léo"), 'L');
    // The first shown, until one is chosen.
    assert_eq!(app.contact_shown().map(|(at, _)| at), Some(0));
    let _ = app.update(Message::PickContact(2));
    assert_eq!(app.contact_shown().map(|(at, _)| at), Some(2));
    let _ = app.update(Message::PickContact(99));
    assert_eq!(app.contact, Some(2), "out of the list: nothing chosen");
    // By name without its accents, by the digits of a number, by an address.
    for (query, shown) in [
        ("emile", vec![0]),
        ("ERIC", vec![1]),
        ("12 34", vec![2]),
        ("example.org", vec![0]),
        ("+33 6", vec![0, 2]),
        ("3615", vec![3]),
        ("zz", vec![]),
    ] {
        let _ = app.update(Message::ContactsQuery(query.into()));
        let at: Vec<usize> = app.shown_contacts().iter().map(|(at, _)| *at).collect();
        assert_eq!(at, shown, "« {query} »");
    }
    // The one chosen filtered out: the first shown instead.
    let _ = app.update(Message::ContactsQuery("emile".into()));
    assert_eq!(app.contact_shown().map(|(at, _)| at), Some(0));
    // A letter of the index chooses the first of its section, or of the next one.
    let _ = app.update(Message::ContactsQuery(String::new()));
    let _ = app.update(Message::Letter('M'));
    assert_eq!(app.contact, Some(2));
    let _ = app.update(Message::Letter('F'));
    assert_eq!(app.contact, Some(2), "no F: the next section, M");
    let _ = app.update(Message::Letter('#'));
    assert_eq!(app.contact, Some(3));
    // Read again: the one chosen kept by its name.
    listed(&mut app);
    assert_eq!(app.contact, Some(3));
}

#[test]
fn a_list_read_for_another_phone_or_count_is_dropped() {
    let mut app = app();
    app.contacts_of = Some((Kind::Iphone, 4));
    app.contacts_read(Kind::Iphone, 3, Ok(vec![person("A", "01", None)]));
    assert_eq!(app.contacts, None, "the count changed since");
    app.contacts_read(Kind::Android, 4, Ok(vec![person("A", "01", None)]));
    assert_eq!(app.contacts, None, "another phone");
    app.contacts_read(Kind::Iphone, 4, Err("no".into()));
    assert_eq!(
        app.contacts,
        Some(Vec::new()),
        "a failure shows an empty list"
    );
    assert_eq!(app.contacts_of, None, "read again at the next change");
}

#[test]
fn an_address_is_written_to_with_the_mail_application() {
    thread_local!(static STARTED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) });
    let mut app = app();
    app.starter = |program, args| {
        STARTED.with(|s| s.borrow_mut().push(format!("{program} {}", args.join(" "))));
    };
    let _ = app.update(Message::Email("marie@example.org".into()));
    assert_eq!(
        STARTED.with(|s| s.borrow().clone()),
        ["xdg-open mailto:marie@example.org"]
    );
}

#[test]
fn ctrl_f_opens_the_contacts_search() {
    let mut app = app();
    let _ = app.update(Message::FindContact);
    assert_eq!(app.section, Section::Contacts);
}
