//! ANCS's frames, as an iPhone sends them (Apple's specification, its examples).

use phone::ancs::{
    self, Action, Answer, Answers, Attribute, Category, Command, Date, Error, Event, Kind,
};

#[test]
fn an_event_is_read() {
    // A new message of Social, with both actions, UID 0x01020304.
    let event = Event::parse(&[0, 0b11000, 4, 2, 4, 3, 2, 1]).unwrap();
    assert_eq!(event.kind, Kind::Added);
    assert_eq!(event.category, Category::Social);
    assert!(event.flags.positive() && event.flags.negative());
    assert!(!event.flags.pre_existing() && !event.flags.silent());
    assert_eq!(event.count, 2);
    assert_eq!(event.uid, 0x0102_0304);
    let removed = Event::parse(&ancs::event_bytes(Kind::Removed, 4, 1, 9)).unwrap();
    assert_eq!(removed.kind, Kind::Removed);
    assert_eq!(removed.category, Category::IncomingCall);
    assert!(removed.flags.pre_existing());
}

#[test]
fn a_wrong_event_is_refused() {
    assert_eq!(Event::parse(&[0; 7]), Err(Error::Length(7)));
    assert_eq!(Event::parse(&[0; 9]), Err(Error::Length(9)));
    assert_eq!(
        Event::parse(&[3, 0, 0, 0, 0, 0, 0, 0]),
        Err(Error::Unknown(3))
    );
    // A category a later iOS adds is « Other ».
    assert_eq!(
        Event::parse(&[0, 0, 200, 0, 0, 0, 0, 0]).unwrap().category,
        Category::Other
    );
}

#[test]
fn the_commands_are_the_specifications() {
    assert_eq!(
        Command::NotificationAttributes(7).bytes(),
        vec![0, 7, 0, 0, 0, 0, 1, 128, 0, 2, 128, 0, 3, 0, 4, 5, 6, 7]
    );
    assert_eq!(
        Command::AppAttributes("com.apple.MobileSMS".into()).bytes(),
        [&[1][..], b"com.apple.MobileSMS", &[0, 0]].concat()
    );
    assert_eq!(
        Command::PerformAction(7, Action::Negative).bytes(),
        vec![2, 7, 0, 0, 0, 1]
    );
    assert_eq!(
        Command::PerformAction(7, Action::Positive).bytes(),
        vec![2, 7, 0, 0, 0, 0]
    );
}

#[test]
fn an_answer_in_three_parts_is_put_back_together() {
    let bytes = ancs::answer_bytes(
        42,
        &[
            (Attribute::AppIdentifier, "net.whatsapp.WhatsApp"),
            (Attribute::Title, "Claire"),
            (Attribute::Message, "Tu es où ?\nJe t'attends"),
            (Attribute::Date, "20261218T093015"),
            (Attribute::NegativeActionLabel, "Effacer"),
        ],
    );
    let mut answers = Answers::default();
    answers.ask(&Command::NotificationAttributes(42));
    let (a, rest) = bytes.split_at(6);
    let (b, c) = rest.split_at(20);
    assert_eq!(answers.push(a), Ok(None));
    assert_eq!(answers.push(b), Ok(None));
    let Ok(Some(Answer::Notification(n))) = answers.push(c) else {
        panic!("not whole");
    };
    assert!(!answers.waiting());
    assert_eq!(n.uid, 42);
    assert_eq!(n.app, "net.whatsapp.WhatsApp");
    assert_eq!(n.title, "Claire");
    assert_eq!(n.subtitle, "");
    assert_eq!(n.message, "Tu es où ?\nJe t'attends");
    assert_eq!(
        n.date,
        Some(Date {
            year: 2026,
            month: 12,
            day: 18,
            hour: 9,
            minute: 30,
            second: 15
        })
    );
    assert_eq!(n.positive, None);
    assert_eq!(n.negative.as_deref(), Some("Effacer"));
}

#[test]
fn an_app_name_is_read() {
    let mut answers = Answers::default();
    answers.ask(&Command::AppAttributes("com.apple.MobileSMS".into()));
    let bytes = ancs::app_answer_bytes("com.apple.MobileSMS", "Messages");
    assert_eq!(answers.push(&bytes[..10]), Ok(None));
    assert_eq!(
        answers.push(&bytes[10..]),
        Ok(Some(Answer::App(ancs::App {
            id: "com.apple.MobileSMS".into(),
            name: "Messages".into()
        })))
    );
}

#[test]
fn what_was_not_asked_is_refused() {
    let mut answers = Answers::default();
    assert_eq!(answers.push(&[0, 1, 0, 0, 0]), Err(Error::Unasked));
    answers.ask(&Command::NotificationAttributes(1));
    // The answer of another notification.
    assert_eq!(
        answers.push(&ancs::answer_bytes(2, &[])),
        Err(Error::Unexpected)
    );
    assert!(!answers.waiting());
    answers.ask(&Command::AppAttributes("a.b".into()));
    assert_eq!(
        answers.push(&ancs::app_answer_bytes("c.d", "X")),
        Err(Error::Unexpected)
    );
    // An answer with bytes after its last attribute.
    answers.ask(&Command::NotificationAttributes(1));
    let mut long = ancs::answer_bytes(1, &[]);
    long.push(0);
    assert!(matches!(answers.push(&long), Err(Error::Length(_))));
}

#[test]
fn an_endless_answer_is_given_up() {
    let mut answers = Answers::default();
    answers.ask(&Command::NotificationAttributes(1));
    // An attribute that claims 60 000 bytes.
    assert_eq!(answers.push(&[0, 1, 0, 0, 0, 0, 0x60, 0xea]), Ok(None));
    let mut result = Ok(None);
    for _ in 0..40 {
        result = answers.push(&[b'x'; 200]);
        if result.is_err() {
            break;
        }
    }
    assert_eq!(result, Err(Error::TooLong));
    assert!(!answers.waiting());
}

#[test]
fn the_texts_are_cleaned() {
    let mut answers = Answers::default();
    answers.ask(&Command::NotificationAttributes(5));
    let title = format!("A\u{202e}B\x07{}", "x".repeat(300));
    let bytes = ancs::answer_bytes(
        5,
        &[
            (Attribute::Title, &title),
            (Attribute::Date, "2026-12-18 9:30"),
            (Attribute::PositiveActionLabel, " \n "),
        ],
    );
    let Ok(Some(Answer::Notification(n))) = answers.push(&bytes) else {
        panic!("not read");
    };
    assert!(n.title.starts_with("ABx"));
    assert!(n.title.len() <= 128);
    assert_eq!(n.date, None);
    assert_eq!(n.positive, None);
}
