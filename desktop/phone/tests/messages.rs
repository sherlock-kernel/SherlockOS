//! The conversations of the session: filed by number, bounded, cleared.

use phone::messages::{self, Status, Store};

#[test]
fn messages_are_filed_by_number_the_latest_conversation_first() {
    let mut store = Store::default();
    let (claire, first) = store.received("+33 6 12 34 56 78", "Claire Martin", "Coucou", 10);
    store.received("0700000000", "", "Hello", 11);
    // The national form meets the international one; a reply goes to the same conversation.
    let (same, sent) = store.sending("06 12 34 56 78", "Salut !", 12);
    assert_eq!(same, claire);
    assert!(sent > first);
    let conversations = store.conversations();
    assert_eq!(conversations[0].key, claire);
    assert_eq!(conversations[0].title(), "Claire Martin");
    assert_eq!(conversations[0].unread, 1);
    assert_eq!(conversations[1].title(), "0700000000");
    let messages: Vec<_> = conversations[0]
        .messages
        .iter()
        .map(|m| (m.outgoing, m.status))
        .collect();
    assert_eq!(
        messages,
        [(false, Status::Received), (true, Status::Sending)]
    );
    store.set_status(sent, Status::Failed);
    assert_eq!(store.message(sent).unwrap().1.status, Status::Failed);
    store.mark_read(&claire);
    assert_eq!(store.conversation(&claire).unwrap().unread, 0);
    assert_eq!(store.find("Claire Martin").unwrap().key, claire);
    assert_eq!(store.find("+33612345678").unwrap().key, claire);
    assert!(store.find("Paul").is_none());
    store.name_with(|n| (n == "0700000000").then(|| "Paul".to_owned()));
    assert_eq!(store.find("Paul").unwrap().number, "0700000000");
    store.clear();
    assert!(store.conversations().is_empty());
}

#[test]
fn the_store_is_bounded() {
    let mut store = Store::default();
    for i in 0..messages::PER_CONVERSATION + 5 {
        store.received("0612345678", "", &format!("{i}"), i as i64);
    }
    let conversation = &store.conversations()[0];
    assert_eq!(conversation.messages.len(), messages::PER_CONVERSATION);
    assert_eq!(conversation.messages[0].text, "5");
    for i in 0..messages::CONVERSATIONS + 3 {
        store.received(&format!("07{i:08}"), "", "x", 0);
    }
    assert_eq!(store.conversations().len(), messages::CONVERSATIONS);
    let total: usize = store.conversations().iter().map(|c| c.messages.len()).sum();
    assert!(total <= messages::TOTAL);
    // A text of the phone is cleaned.
    store.received("0611111111", "A\u{202e}B", "x\u{1b}y", 0);
    assert_eq!(store.conversations()[0].name, "AB");
    assert_eq!(store.conversations()[0].messages[0].text, "xy");
}
