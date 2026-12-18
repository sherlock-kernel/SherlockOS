//! « Téléphone » end to end on a private bus, against a fake `sherlockos-phone`: the window's
//! tasks run as iced runs them, its buttons pressed in iced's headless simulator, and what the
//! fake was asked checked. Never the machine's buses.

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

mod common;

use common::{Bus, act, asked, changed, iphone, serve};
use iced::futures::StreamExt;
use iced_test::simulator::Simulator;
use phone_app::app::{App, Message, Pane, Section};
use phone_app::instance::{self, Open, Start};
use phone_app::service::{CallState, Link, Status};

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
fn contacts_are_searched_called_and_written_to() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    let mut bus = Bus::start("contacts");
    let state = serve(&mut bus, iphone());
    let mut app = started(&bus, Open::Window);
    click(&mut app, "Contacts");
    assert_eq!(app.contacts.as_ref().map(Vec::len), Some(3));
    assert!(shows(&app, "3 contacts de l'iPhone"));
    act(&mut app, Message::ContactsQuery("paul".into()));
    assert_eq!(app.contacts.as_ref().map(Vec::len), Some(1));
    click(&mut app, "Appeler");
    assert_eq!(asked(&state), ["Dial +33698765432"]);
    click(&mut app, "Contacts");
    click(&mut app, "Message");
    assert_eq!(
        app.pane,
        Pane::Conversation("698765432".into()),
        "the conversation with that number"
    );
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
