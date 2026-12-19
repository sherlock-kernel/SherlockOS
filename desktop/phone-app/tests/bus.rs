//! « Téléphone » end to end on a private bus, against a fake `sherlockos-phone` and a fake
//! `sherlockos-android` (lot AN-08): the window's
//! tasks run as iced runs them, its buttons pressed in iced's headless simulator, and what the
//! fake was asked checked. Never the machine's buses.

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

mod common;

use common::{Bus, act, android_asked, asked, changed, galaxy, iphone, serve, serve_android};
use iced::futures::StreamExt;
use iced_test::simulator::Simulator;
use phone_app::app::{App, Message, Pane, Section};
use phone_app::instance::{self, Open, Start};
use phone_app::service::{CallState, Kind, Link, Status};

fn simulator(app: &App) -> Simulator<'_, Message> {
    Simulator::with_size(phone_app::settings(), phone_app::look::WINDOW, app.view())
}

/// Clicks the text `label` in the window, and runs what it asks.
fn click(app: &mut App, label: &str) {
    let messages: Vec<Message> = {
        let mut ui = simulator(app);
        ui.click(label)
            .unwrap_or_else(|e| panic!("no « {label} » in the window: {e:?}"));
        ui.into_messages().collect()
    };
    assert!(!messages.is_empty(), "« {label} » did nothing");
    for message in messages {
        act(app, message);
    }
}

fn shows(app: &App, text: &str) -> bool {
    simulator(app).find(text).is_ok()
}

/// The window started with `open`, on the private bus, its first reads done.
fn started(bus: &Bus, open: Open) -> App {
    let (mut app, task) = App::new(Link::Address(bus.address.clone()), open);
    app.starter = |_, _| {};
    common::drain(&mut app, task);
    app
}

#[test]
fn conversations_are_read_opened_marked_read_and_answered() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("messages");
    let state = serve(&mut bus, iphone());
    let mut app = started(&bus, Open::Conversation("612345678".into()));

    // `--conversation` opened it, read its messages, marked it read.
    assert_eq!(app.section, Section::Messages);
    assert_eq!(app.pane, Pane::Conversation("612345678".into()));
    assert_eq!(app.thread.len(), 4);
    assert_eq!(app.thread[2].status, Status::Failed);
    assert_eq!(asked(&state), ["MarkRead 612345678"]);
    let snapshot = app.snapshot().unwrap();
    assert_eq!(snapshot.phone, "iPhone de Camille");
    assert_eq!(
        snapshot
            .conversations
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        ["Marie Curie", "Paul Langevin"],
        "the most recent first, as the service gives them"
    );
    assert_eq!(snapshot.unread(), 0, "read again after « MarkRead »");
    assert!(shows(&app, "iPhone de Camille"));
    assert!(shows(&app, "Connecté"));
    assert!(
        shows(&app, "Tu passes ce soir ?"),
        "the phone's words as they came"
    );
    assert!(shows(&app, "Échec"));

    // The other conversation, opened from the list.
    click(&mut app, "Paul Langevin");
    assert_eq!(app.pane, Pane::Conversation("698765432".into()));
    assert_eq!(asked(&state), ["MarkRead 698765432"]);

    // Back to the first: a reply sent, then the failed one sent again.
    click(&mut app, "Marie Curie");
    let _ = asked(&state);
    act(&mut app, Message::Draft("À ce soir".into()));
    click(&mut app, "Envoyer");
    assert_eq!(asked(&state), ["Send +33612345678 À ce soir"]);
    assert!(app.draft.is_empty());
    assert_eq!(
        app.thread.last().map(|m| (m.text.as_str(), m.status)),
        Some(("À ce soir", Status::Sending)),
        "read again once the service took it"
    );
    assert!(shows(&app, "Envoi…"));
    click(&mut app, "Réessayer");
    assert_eq!(asked(&state), ["Retry 7"]);

    // A message arriving while the conversation is on screen: read at the signal, marked
    // read.
    {
        let mut s = state.lock().unwrap();
        s.conversations[0].6 = 1;
        s.messages.get_mut("612345678").unwrap().push((
            9,
            1_797_601_700,
            false,
            "Super".into(),
            "received".into(),
        ));
    }
    changed(&bus);
    act(&mut app, Message::Changed);
    assert_eq!(app.thread.last().map(|m| m.text.as_str()), Some("Super"));
    assert_eq!(asked(&state), ["MarkRead 612345678"]);
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn a_new_message_to_a_contact_opens_its_conversation_once_sent() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("new");
    let state = serve(&mut bus, iphone());
    let mut app = started(&bus, Open::Messages);
    click(&mut app, "Nouveau message");
    assert_eq!(app.pane, Pane::New);
    assert_eq!(app.to_found.len(), 3, "the contacts, to choose from");
    act(&mut app, Message::Recipient("irè".into()));
    assert_eq!(app.to_found.len(), 1, "searched through the service");
    click(&mut app, "Irène Joliot");
    act(&mut app, Message::Draft("Bonjour".into()));
    click(&mut app, "Envoyer");
    assert_eq!(
        asked(&state),
        ["Send +33 6 55 44 33 22 Bonjour", "MarkRead 655443322"]
    );
    assert_eq!(
        app.pane,
        Pane::Conversation("655443322".into()),
        "its conversation opened once the service filed it"
    );
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn the_keypad_dials_and_the_call_is_answered_muted_and_hung_up() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("calls");
    let state = serve(&mut bus, iphone());
    let mut app = started(&bus, Open::Window);
    click(&mut app, "Appels");
    assert!(shows(
        &app,
        "Pas d'historique d'appels\u{a0}: iOS ne le partage pas avec l'ordinateur."
    ));
    for key in "0612345678".chars() {
        act(&mut app, Message::Key(key));
    }
    assert_eq!(app.dial_found.len(), 1, "the contact the number matches");
    click(&mut app, "Appeler");
    assert_eq!(asked(&state), ["Dial 0612345678"]);
    assert!(app.dialled.is_empty());

    // A call rings while « Messages » is shown: its strip answers it.
    click(&mut app, "Messages");
    state.lock().unwrap().calls.push((
        "/org/pipewire/Telephony/ag0/call1".into(),
        "+33698765432".into(),
        "Paul Langevin".into(),
        "incoming".into(),
    ));
    act(&mut app, Message::Changed);
    assert_eq!(
        app.current_call().map(|c| c.state),
        Some(CallState::Incoming)
    );
    assert!(shows(&app, "Appel entrant"));
    click(&mut app, "Répondre");
    assert_eq!(asked(&state), ["Answer /org/pipewire/Telephony/ag0/call1"]);
    assert_eq!(app.section, Section::Calls, "the call shown");
    assert_eq!(app.current_call().map(|c| c.state), Some(CallState::Active));
    assert!(app.counting(), "its duration counts");

    click(&mut app, "Muet");
    assert_eq!(asked(&state), ["SetMuted true"]);
    assert!(app.snapshot().unwrap().muted);
    click(&mut app, "Clavier");
    assert!(app.keypad);
    click(&mut app, "5");
    assert_eq!(asked(&state), ["SendTones 5"]);
    state.lock().unwrap().audio_here = false;
    act(&mut app, Message::Changed);
    click(&mut app, "Audio sur l'ordinateur");
    assert_eq!(asked(&state), ["MoveAudioHere"]);
    click(&mut app, "Raccrocher");
    assert_eq!(asked(&state), ["Hangup /org/pipewire/Telephony/ag0/call1"]);
    assert_eq!(app.current_call(), None);
    assert!(!app.counting() && !app.keypad);

    // A second call declined.
    state.lock().unwrap().calls.push((
        "/org/pipewire/Telephony/ag0/call2".into(),
        String::new(),
        "Numéro masqué".into(),
        "incoming".into(),
    ));
    act(&mut app, Message::Changed);
    click(&mut app, "Refuser");
    assert_eq!(asked(&state), ["Hangup /org/pipewire/Telephony/ag0/call2"]);
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn contacts_are_listed_at_once_searched_called_and_written_to() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("contacts");
    let state = serve(&mut bus, iphone());
    let mut app = started(&bus, Open::Window);
    // Read with the phone, before « Contacts » is open: the whole list at once, no search.
    assert_eq!(app.contacts.as_ref().map(Vec::len), Some(3));
    click(&mut app, "Contacts");
    assert!(shows(&app, "3 contacts de l'iPhone"));
    for name in ["Irène Joliot", "Marie Curie", "Paul Langevin"] {
        assert!(shows(&app, name), "{name} listed without a search");
    }
    for letter in ["I", "M", "P"] {
        assert!(shows(&app, letter), "the section {letter}");
    }
    // The first shown on the right; another chosen, with its address.
    assert_eq!(
        app.contact_shown().map(|(_, p)| p.name.as_str()),
        Some("Irène Joliot")
    );
    click(&mut app, "Marie Curie");
    assert_eq!(
        app.contact_shown().map(|(_, p)| p.name.as_str()),
        Some("Marie Curie")
    );
    assert!(shows(&app, "marie@example.org"));
    // The search filters the list as it is typed, accents ignored.
    act(&mut app, Message::ContactsQuery("irene".into()));
    assert_eq!(app.shown_contacts().len(), 1);
    act(&mut app, Message::ContactsQuery("paul".into()));
    assert_eq!(app.shown_contacts().len(), 1);
    click(&mut app, "Appeler");
    assert_eq!(asked(&state), ["Dial +33698765432"]);
    click(&mut app, "Contacts");
    click(&mut app, "Message");
    assert_eq!(
        app.pane,
        Pane::Conversation("698765432".into()),
        "the conversation with that number"
    );
    // A contact added on the phone: the list is read again with the count.
    {
        let mut s = state.lock().unwrap();
        s.contacts
            .push(("Albert Einstein".into(), "+41 79 000 00 00".into()));
        s.contacts_count = 4;
    }
    act(&mut app, Message::Changed);
    assert_eq!(app.contacts.as_ref().map(Vec::len), Some(4));
    assert_eq!(app.contacts.as_ref().unwrap()[0].name, "Albert Einstein");
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn the_service_away_and_back_is_followed_by_its_signals() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("away");
    let mut app = started(&bus, Open::Window);
    assert_eq!(app.service, phone_app::app::Service::Absent);
    assert!(shows(&app, "Le service du téléphone ne répond pas"));

    let mut away = iphone();
    away.connected = false;
    away.conversations.clear();
    let state = serve(&mut bus, away);
    act(&mut app, Message::Changed);
    assert!(shows(&app, "iPhone de Camille n'est pas connecté"));
    assert!(shows(&app, "Ouvrir les réglages du téléphone"));

    // The subscription hears `Changed`: it listens from its first poll on, so the signal is
    // sent until it is heard.
    let (heard, hear) = std::sync::mpsc::channel();
    let address = bus.address.clone();
    std::thread::spawn(move || {
        let mut changes = phone_app::service::watch(&Link::Address(address));
        while zbus::block_on(changes.next()).is_some() {
            if heard.send(()).is_err() {
                return;
            }
        }
    });
    state.lock().unwrap().connected = true;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        changed(&bus);
        if hear
            .recv_timeout(std::time::Duration::from_millis(100))
            .is_ok()
        {
            break;
        }
        assert!(std::time::Instant::now() < until, "`Changed` never heard");
    }
    act(&mut app, Message::Changed);
    assert!(shows(&app, "Connecté"));
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn a_second_window_hands_its_arguments_to_the_first() {
    let bus = Bus::start("instance");
    assert_eq!(
        instance::start(bus.connect_blocking(), &Open::Window),
        Start::First
    );
    assert_eq!(
        instance::start(
            bus.connect_blocking(),
            &Open::Conversation("612345678".into())
        ),
        Start::Handed
    );
    let mut asked = std::pin::pin!(instance::asked());
    assert_eq!(
        zbus::block_on(asked.next()),
        Some(Open::Conversation("612345678".into()))
    );
}

#[test]
fn the_android_phones_conversations_are_read_answered_and_their_photos_saved() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("android");
    let state = serve_android(&mut bus, galaxy());
    let mut app = started(&bus, Open::Window);

    // Without the iPhone's service, the Android phone is shown, without iOS' limits.
    assert_eq!(app.kind, Kind::Android);
    assert!(shows(&app, "Galaxy S24"));
    assert!(shows(&app, "Ton téléphone Android sur l'ordinateur"));
    assert!(shows(
        &app,
        "Les SMS et MMS du téléphone, avec leur historique, les conversations de groupe et les photos."
    ));
    assert!(!shows(
        &app,
        "Seuls les messages reçus pendant que l'iPhone est connecté s'affichent."
    ));
    assert_eq!(app.snapshot().map(|s| s.unread()), Some(1));

    // Opened: its history, a photo's thumbnail, marked read.
    click(&mut app, "Marie Curie");
    assert_eq!(app.pane, Pane::Conversation("android:612345678".into()));
    assert_eq!(android_asked(&state), ["MarkRead android:612345678"]);
    assert_eq!(app.thread.len(), 3);
    assert!(app.thread[2].attachments[0].thumbnail.is_some());
    assert!(shows(&app, "Regarde"));

    // The photo saved: asked of the phone.
    click(&mut app, "Enregistrer");
    assert_eq!(android_asked(&state), ["SaveAttachment 3 901"]);

    // A reply, to the conversation's number.
    act(&mut app, Message::Draft("J'arrive".into()));
    click(&mut app, "Envoyer");
    assert_eq!(android_asked(&state), ["Send 06 12 34 56 78 J'arrive"]);

    // A group: no « Appeler ».
    click(&mut app, "Paul Langevin, Irène Joliot");
    assert!(!shows(&app, "Appeler"));

    // Its contacts, searched on the Android phone.
    click(&mut app, "Contacts");
    assert!(shows(&app, "2 contacts du téléphone"));
    assert_eq!(app.contacts.as_ref().map(Vec::len), Some(2));
    assert!(shows(&app, "Paul Langevin"), "listed without a search");
    act(&mut app, Message::ContactsQuery("paul".into()));
    assert_eq!(app.shown_contacts().len(), 1);

    // KDE Connect cannot dial: said, with Bluetooth as the way; the calls of the session
    // beside (lot AN-09).
    click(&mut app, "Appels");
    assert!(shows(&app, "Appels par Bluetooth"));
    assert!(shows(&app, "Appels récents"));
    assert!(shows(&app, "Manqué"));
    assert_eq!(app.snapshot().map(|s| s.recent.len()), Some(2));
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn an_iphone_and_an_android_phone_each_have_their_card() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("two");
    let iphone_state = serve(&mut bus, iphone());
    let android_state = serve_android(&mut bus, galaxy());
    let mut app = started(&bus, Open::Window);

    // Both connected: the iPhone first, the Android phone's card beside it.
    assert_eq!(app.kind, Kind::Iphone);
    assert_eq!(app.phones().len(), 2);
    assert!(shows(&app, "iPhone de Camille"));
    assert!(shows(&app, "Galaxy S24"));
    assert!(shows(&app, "Paul Langevin"));

    // Its card shows the Android phone, with its own conversations.
    click(&mut app, "Galaxy S24");
    assert_eq!(app.kind, Kind::Android);
    assert!(shows(&app, "Paul Langevin, Irène Joliot"));
    click(&mut app, "Marie Curie");
    assert_eq!(
        android_asked(&android_state),
        ["MarkRead android:612345678"]
    );
    assert!(asked(&iphone_state).is_empty());

    // Back to the iPhone: its conversation is not the Android phone's.
    click(&mut app, "iPhone de Camille");
    assert_eq!(app.kind, Kind::Iphone);
    assert_eq!(app.pane, Pane::Empty);

    // `--conversation` with an Android phone's key shows that phone.
    act(
        &mut app,
        Message::Asked(Open::Conversation("android:612345678".into())),
    );
    assert_eq!(app.kind, Kind::Android);
    assert_eq!(app.pane, Pane::Conversation("android:612345678".into()));

    // The Android phone unpaired: the iPhone alone.
    android_state.lock().unwrap().devices.clear();
    act(&mut app, Message::Changed);
    assert_eq!(app.kind, Kind::Iphone);
    assert_eq!(app.phones().len(), 1);
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn the_android_phone_over_bluetooth_too_is_one_phone_that_dials() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("both-links");
    let mut bluetooth = iphone();
    bluetooth.phone = "Galaxy S24".into();
    let bluetooth = serve(&mut bus, bluetooth);
    let _android = serve_android(&mut bus, galaxy());
    let mut app = started(&bus, Open::Window);

    // One card: the messages KDE Connect's, the calls HFP's.
    assert_eq!(app.phones().len(), 1);
    assert_eq!(app.kind, Kind::Android);
    assert!(shows(&app, "Paul Langevin, Irène Joliot"));
    click(&mut app, "Appels");
    assert!(!shows(&app, "Appels par Bluetooth"));
    for key in "0612345678".chars() {
        act(&mut app, Message::Key(key));
    }
    click(&mut app, "Appeler");
    assert_eq!(asked(&bluetooth), ["Dial 0612345678"]);

    // A call rings: HFP's, answered from the window.
    bluetooth.lock().unwrap().calls.push((
        "/org/pipewire/Telephony/ag0/call1".into(),
        "+33612345678".into(),
        "Marie Curie".into(),
        "incoming".into(),
    ));
    act(&mut app, Message::Changed);
    click(&mut app, "Répondre");
    assert_eq!(
        asked(&bluetooth),
        ["Answer /org/pipewire/Telephony/ag0/call1"]
    );
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn the_android_phones_call_rings_with_its_name_and_its_ringer_is_silenced() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("android-call");
    let state = serve_android(&mut bus, galaxy());
    let mut app = started(&bus, Open::Window);

    // Marie calls the phone: over « Messages », the strip, which cannot answer.
    state.lock().unwrap().call = Some((
        "06 12 34 56 78".into(),
        "Marie Curie".into(),
        "ringing".into(),
        false,
    ));
    act(&mut app, Message::Changed);
    let call = app.current_call().cloned().unwrap();
    assert!(call.on_handset());
    assert_eq!(call.title, "Marie Curie");
    assert!(shows(&app, "Couper la sonnerie"));
    assert!(!shows(&app, "Répondre"));
    click(&mut app, "Couper la sonnerie");
    assert_eq!(android_asked(&state), ["SilenceRinger"]);
    assert!(app.snapshot().unwrap().silenced, "read again once muted");
    assert!(!shows(&app, "Couper la sonnerie"));

    // Shown: answered on the phone, said so.
    click(&mut app, "Afficher l'appel");
    assert!(shows(&app, "Sonnerie coupée"));
    assert!(shows(
        &app,
        "Réponds sur le téléphone. Pour répondre depuis l'ordinateur, jumelle-le aussi en Bluetooth."
    ));

    // Answered on the phone: under way there.
    state.lock().unwrap().call = Some((
        "06 12 34 56 78".into(),
        "Marie Curie".into(),
        "talking".into(),
        false,
    ));
    act(&mut app, Message::Changed);
    assert_eq!(app.current_call().map(|c| c.state), Some(CallState::Active));
    assert!(!shows(&app, "Raccrocher"), "KDE Connect cannot hang up");
    state.lock().unwrap().call = None;
    act(&mut app, Message::Changed);
    assert_eq!(app.current_call(), None);
    sherlock_ui::i18n::set_thread_language(None);
}

#[test]
fn the_same_call_over_hfp_is_answered_here_with_the_phones_name_and_silenced() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("android-hfp-call");
    let mut bluetooth = iphone();
    bluetooth.phone = "Galaxy S24".into();
    let bluetooth = serve(&mut bus, bluetooth);
    let android = serve_android(&mut bus, galaxy());
    let mut app = started(&bus, Open::Window);
    bluetooth.lock().unwrap().calls.push((
        "/org/pipewire/Telephony/ag0/call1".into(),
        "+33612345678".into(),
        "+33612345678".into(),
        "incoming".into(),
    ));
    android.lock().unwrap().call = Some((
        "06 12 34 56 78".into(),
        "Marie Curie".into(),
        "ringing".into(),
        false,
    ));
    act(&mut app, Message::Changed);

    // One call: HFP's, named as the phone names it, answered here or silenced.
    let snapshot = app.snapshot().unwrap();
    assert_eq!(snapshot.live_calls().count(), 1);
    let call = app.current_call().cloned().unwrap();
    assert!(!call.on_handset());
    assert_eq!(call.title, "Marie Curie");
    click(&mut app, "Appels");
    assert!(shows(&app, "Répondre"));
    click(&mut app, "Couper la sonnerie");
    assert_eq!(android_asked(&android), ["SilenceRinger"]);
    click(&mut app, "Répondre");
    assert_eq!(
        asked(&bluetooth),
        ["Answer /org/pipewire/Telephony/ag0/call1"]
    );
    sherlock_ui::i18n::set_thread_language(None);
}
