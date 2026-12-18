//! MAP's bMessages: one as an iPhone's MAP sends it, the replies written.

use phone::bmessage::{self, Kind, Message, ReplyError};

#[test]
fn a_message_of_the_inbox_is_read() {
    let message = Message::parse(include_bytes!("fixtures/inbox-sms.bmsg")).unwrap();
    assert_eq!(message.kind, Kind::Sms);
    assert!(!message.read);
    assert_eq!(message.folder, "telecom/msg/inbox");
    assert_eq!(message.name, "Claire Martin");
    assert_eq!(message.from, "+33 6 12 34 56 78");
    assert_eq!(message.to, vec!["+33698765432".to_owned()]);
    assert_eq!(message.text, "On se voit à 18 h ?\nJ’apporte le gâteau.");
}

#[test]
fn what_is_not_a_bmessage_is_refused() {
    assert_eq!(Message::parse(b"hello"), Err(bmessage::Error::NotBmessage));
    assert_eq!(
        Message::parse(b"BEGIN:BMSG\r\nBEGIN:BENV\r\nEND:BMSG\r\n"),
        Err(bmessage::Error::Unbalanced)
    );
    assert_eq!(
        Message::parse(b"BEGIN:BMSG\r\nBEGIN:BBODY\r\nBEGIN:MSG\r\nnever closed"),
        Err(bmessage::Error::Unbalanced)
    );
    let deep = format!("BEGIN:BMSG\n{}", "BEGIN:BENV\n".repeat(20));
    assert_eq!(
        Message::parse(deep.as_bytes()),
        Err(bmessage::Error::Unbalanced)
    );
    assert_eq!(
        Message::parse(&vec![b'a'; bmessage::MAX + 1]),
        Err(bmessage::Error::TooLarge)
    );
}

#[test]
fn a_message_without_an_originator_has_an_empty_number() {
    let raw = "BEGIN:BMSG\nVERSION:1.0\nSTATUS:READ\nTYPE:SMS_GSM\nFOLDER:telecom/msg/inbox\n\
               BEGIN:BENV\nBEGIN:BBODY\nBEGIN:MSG\n<b>x</b>\x1b\nEND:MSG\nEND:BBODY\nEND:BENV\nEND:BMSG\n";
    let message = Message::parse(raw.as_bytes()).unwrap();
    assert!(message.read);
    assert_eq!(message.from, "");
    assert_eq!(message.text, "<b>x</b>");
}

#[test]
fn a_reply_is_a_bmessage_that_reads_back() {
    let written = bmessage::reply("+33 6 12-34.56 78", "Oui !\nEND:MSG\nÀ tout à l'heure").unwrap();
    assert!(written.starts_with("BEGIN:BMSG\r\nVERSION:1.0\r\n"));
    assert!(written.contains("FOLDER:TELECOM/MSG/OUTBOX\r\n"));
    assert!(written.contains("TEL:+33612345678\r\n"));
    // LENGTH counts BEGIN:MSG to END:MSG with their line ends.
    let start = written.find("BEGIN:MSG").unwrap();
    let end = written.find("END:BBODY").unwrap();
    assert!(written.contains(&format!("LENGTH:{}\r\n", end - start)));
    let back = Message::parse(written.as_bytes()).unwrap();
    assert_eq!(back.to, vec!["+33612345678".to_owned()]);
    assert_eq!(back.text, "Oui !\n END:MSG\nÀ tout à l'heure");
}

#[test]
fn a_reply_to_no_number_or_of_nothing_is_refused() {
    assert_eq!(bmessage::reply("Claire", "x"), Err(ReplyError::Number));
    assert_eq!(bmessage::reply("06\nTEL:07", "x"), Err(ReplyError::Number));
    assert_eq!(
        bmessage::reply("0612345678", " \n "),
        Err(ReplyError::Empty)
    );
    assert_eq!(
        bmessage::reply("0612345678", &"x".repeat(bmessage::REPLY_MAX + 1)),
        Err(ReplyError::TooLong)
    );
}
