//! `sherlockos-phone`'s messages on a private bus: a fake BlueZ with a connected iPhone, a fake
//! obexd that reports new messages and takes replies, a fake notification daemon. Alone in its
//! file: it points `SHERLOCKOS_BIN` at a fake « Téléphone ».

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

mod common;

use std::path::{Path, PathBuf};

use common::bluez::{self, Fake};
use common::{Bus, notifications, obexd, wait_for};
use zbus::blocking::Connection;

const INBOX: &[u8] = include_bytes!("fixtures/inbox-sms.bmsg");

fn start(bus: &Bus, folder: PathBuf, settings: &str) {
    let address = bus.address.clone();
    let dir = folder.parent().unwrap().to_owned();
    let conf = dir.join("phone.conf");
    std::fs::write(&conf, settings).unwrap();
    std::thread::spawn(move || {
        async_io::block_on(async move {
            let connect = || async {
                zbus::connection::Builder::address(address.as_str())
                    .unwrap()
                    .method_timeout(std::time::Duration::from_secs(20))
                    .build()
                    .await
                    .unwrap()
            };
            let paths = phone::service::Paths {
                settings: Some(conf),
                folder: Some(phone::obex::Folder { path: folder }),
                wpctl: None,
            };
            phone::service::serve(connect().await, connect().await, paths)
                .await
                .unwrap();
        })
    });
}

/// A method of `org.sherlockos.Phone1`.
macro_rules! call {
    ($bus:expr, $method:expr, $body:expr) => {
        common::read(|| {
            $bus.call_method(
                Some(phone::bus::NAME),
                phone::bus::PATH,
                Some(phone::bus::INTERFACE),
                $method,
                $body,
            )
        })
    };
}

/// A method of `org.sherlockos.Phone1` that acts (`common::act`).
macro_rules! act {
    ($bus:expr, $method:expr, $body:expr) => {
        common::act(|| {
            $bus.call_method(
                Some(phone::bus::NAME),
                phone::bus::PATH,
                Some(phone::bus::INTERFACE),
                $method,
                $body,
            )
        })
    };
}

type Conversation = (String, String, String, i64, String, bool, u32);
type Message = (u64, i64, bool, String, String);

fn conversations(bus: &Connection) -> Vec<Conversation> {
    call!(bus, "Conversations", &())
        .ok()
        .and_then(|r| r.body().deserialize().ok())
        .unwrap_or_default()
}

fn messages(bus: &Connection, key: &str) -> Vec<Message> {
    call!(bus, "MessagesOf", &(key,))
        .unwrap()
        .body()
        .deserialize()
        .unwrap()
}

fn messages_state(bus: &Connection) -> String {
    common::read(|| {
        bus.call_method(
            Some(phone::bus::NAME),
            phone::bus::PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(phone::bus::INTERFACE, "Messages"),
        )
    })
    .ok()
    .and_then(|r| r.body().deserialize::<zbus::zvariant::OwnedValue>().ok())
    .and_then(|v| String::try_from(v).ok())
    .unwrap_or_default()
}

fn empty(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|d| d.count() == 0)
        .unwrap_or(false)
}

#[test]
fn messages_come_are_answered_and_forgotten() {
    let root = std::env::temp_dir().join(format!("phone-map-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join("runtime");
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let opened = root.join("opened");
    let app = bin.join("sherlockos-phone-app");
    std::fs::write(
        &app,
        format!("#!/bin/sh\necho \"$@\" > '{}'\n", opened.display()),
    )
    .unwrap();
    std::os::unix::fs::PermissionsExt::set_mode(
        &mut std::fs::metadata(&app).unwrap().permissions(),
        0o755,
    );
    std::fs::set_permissions(&app, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // SAFETY: the first statement that touches the environment in this test binary, whose only
    // test this is; no thread of ours reads it yet.
    unsafe { std::env::set_var("SHERLOCKOS_BIN", &bin) };
    sherlock_ui::i18n::set_language(sherlock_ui::i18n::Language::French);
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();

    let mut bus = Bus::start("map");
    let (daemon, got) = notifications::start(&mut bus);
    let _bluez = Fake::start(&mut bus, true, None);
    let obexd = obexd::Fake::start(&mut bus);
    let reader = bus.connect_blocking();
    start(&bus, folder.clone(), "contacts = false\n");

    wait_for("the MAP session", || messages_state(&reader) == "on");
    assert!(
        obexd
            .seen()
            .created
            .contains(&(bluez::ADDRESS.to_owned(), "map".to_owned()))
    );
    assert_eq!(obexd.seen().folders, ["telecom/msg"]);

    // A message of the inbox: fetched, filed, shown with « Répondre », its file gone.
    obexd.new_message("TELECOM/MSG/INBOX", INBOX);
    wait_for("the notification", || !got.lock().unwrap().shown.is_empty());
    let shown = got.lock().unwrap().shown[0].clone();
    assert_eq!(shown.app, "Messages");
    assert_eq!(shown.summary, "Claire Martin");
    assert_eq!(shown.body, "On se voit à 18 h ?\nJ’apporte le gâteau.");
    assert_eq!(shown.actions, ["reply", "Répondre"]);
    let list = conversations(&reader);
    assert_eq!(list.len(), 1);
    let (key, number, title, _, last, outgoing, unread) = list[0].clone();
    assert_eq!(
        (number.as_str(), title.as_str()),
        ("+33 6 12 34 56 78", "Claire Martin")
    );
    assert_eq!(last, "On se voit à 18 h ?\nJ’apporte le gâteau.");
    assert!(!outgoing);
    assert_eq!(unread, 1);
    assert!(empty(&folder), "the message's file is removed once read");

    // « Répondre » opens « Téléphone » on the conversation.
    notifications::click(&daemon, shown.id, "reply");
    wait_for("Téléphone", || opened.exists());
    wait_for("its arguments", || {
        std::fs::read_to_string(&opened).unwrap_or_default().trim()
            == format!("--conversation {key}")
    });

    // A reply: pushed to the outbox, then sent.
    act!(&reader, "Send", &(number.as_str(), "Oui, à tout à l'heure")).unwrap();
    wait_for("the push", || !obexd.seen().pushed.is_empty());
    let (pushed_folder, bmsg) = obexd.seen().pushed[0].clone();
    assert_eq!(pushed_folder, "outbox");
    assert!(bmsg.contains("TEL:+33612345678\r\n"));
    assert!(bmsg.contains("Oui, à tout à l'heure"));
    wait_for("sent", || {
        messages(&reader, &key)
            .last()
            .is_some_and(|m| m.4 == "sent")
    });
    assert!(empty(&folder));

    // A reply the phone refuses: « failed », then sent again.
    obexd.seen().fail_push = true;
    act!(&reader, "Send", &(number.as_str(), "Encore")).unwrap();
    wait_for("failed", || {
        messages(&reader, &key)
            .last()
            .is_some_and(|m| m.4 == "failed")
    });
    obexd.seen().fail_push = false;
    let failed = messages(&reader, &key).last().unwrap().0;
    act!(&reader, "Retry", &(failed,)).unwrap();
    wait_for("sent again", || {
        messages(&reader, &key)
            .last()
            .is_some_and(|m| m.4 == "sent")
    });
    assert_eq!(obexd.seen().pushed.len(), 3);

    // What cannot be sent is refused at once.
    assert!(act!(&reader, "Send", &("Claire", "x")).is_err());
    assert!(act!(&reader, "Send", &(number.as_str(), "  ")).is_err());

    // A message typed on the iPhone: filed as sent, no notification.
    let sent = String::from_utf8_lossy(INBOX)
        .replace("TELECOM/MSG/INBOX", "TELECOM/MSG/SENT")
        .replace("+33698765432", "06 12 34 56 78");
    obexd.new_message("TELECOM/MSG/SENT", sent.as_bytes());
    wait_for("the sent message", || messages(&reader, &key).len() == 4);
    assert!(messages(&reader, &key)[3].2);
    assert_eq!(got.lock().unwrap().shown.len(), 1);

    // With the desktop's reply field (lot AN-04b): a click opens the conversation, « Répondre »
    // answers in the bubble, the text pushed to the outbox.
    got.lock().unwrap().inline_reply = true;
    obexd.new_message("TELECOM/MSG/INBOX", INBOX);
    wait_for("the second notification", || {
        got.lock().unwrap().shown.len() == 2
    });
    let second = got.lock().unwrap().shown[1].clone();
    assert_eq!(second.actions, ["default", "", "inline-reply", "Répondre"]);
    notifications::reply(&daemon, second.id, "J'arrive");
    wait_for("the reply pushed", || obexd.seen().pushed.len() == 4);
    let (_, bmsg) = obexd.seen().pushed[3].clone();
    assert!(bmsg.contains("TEL:+33612345678\r\n"));
    assert!(bmsg.contains("J'arrive"));

    // Read, then everything forgotten.
    act!(&reader, "MarkRead", &(key.as_str(),)).unwrap();
    wait_for("read", || conversations(&reader)[0].6 == 0);
    act!(&reader, "ClearAll", &()).unwrap();
    wait_for("forgotten", || conversations(&reader).is_empty());
    wait_for("its notification closed", || {
        got.lock().unwrap().closed.contains(&shown.id)
    });
    let _ = std::fs::remove_dir_all(&root);
}

fn property<T: TryFrom<zbus::zvariant::OwnedValue>>(bus: &Connection, name: &str) -> Option<T> {
    common::read(|| {
        common::read(|| {
            bus.call_method(
                Some(phone::bus::NAME),
                phone::bus::PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(phone::bus::INTERFACE, name),
            )
        })
    })
    .ok()
    .and_then(|r| r.body().deserialize::<zbus::zvariant::OwnedValue>().ok())
    .and_then(|v| T::try_from(v).ok())
}

#[test]
fn contacts_are_read_once_named_and_forgotten() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("phone=debug")
        .with_test_writer()
        .try_init();
    let root = std::env::temp_dir().join(format!("phone-pbap-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join("runtime");
    std::fs::create_dir_all(&root).unwrap();
    let mut bus = Bus::start("pbap");
    let (_daemon, _got) = notifications::start(&mut bus);
    let _bluez = Fake::start(&mut bus, true, None);
    let obexd = obexd::Fake::start(&mut bus);
    let reader = bus.connect_blocking();
    start(&bus, folder.clone(), "messages = false\n");

    wait_for("the contacts", || {
        property::<String>(&reader, "Contacts").as_deref() == Some("on")
    });
    wait_for("their count", || {
        property::<u32>(&reader, "ContactsCount") == Some(2)
    });
    assert_eq!(
        obexd.seen().created,
        [(bluez::ADDRESS.to_owned(), "pbap".to_owned())]
    );
    assert!(empty(&folder), "the phone book's file is removed once read");
    wait_for("the PBAP session removed", || {
        obexd
            .seen()
            .removed
            .contains(&"/org/bluez/obex/client/session1".to_owned())
    });

    let found: Vec<(String, String)> = call!(reader, "SearchContacts", &("mam",))
        .unwrap()
        .body()
        .deserialize()
        .unwrap();
    assert_eq!(
        found,
        [("Maman".to_owned(), "+33 6 00 00 00 01".to_owned())]
    );
    let found: Vec<(String, String)> = call!(reader, "SearchContacts", &("1234",))
        .unwrap()
        .body()
        .deserialize()
        .unwrap();
    assert_eq!(
        found,
        [("Claire Martin".to_owned(), "06 12 34 56 78".to_owned())]
    );
    // The whole list, by name, with each contact's numbers and addresses.
    let all: Vec<(String, Vec<String>, Vec<String>)> = call!(reader, "ListContacts", &())
        .unwrap()
        .body()
        .deserialize()
        .unwrap();
    assert_eq!(
        all,
        [
            (
                "Claire Martin".to_owned(),
                vec!["06 12 34 56 78".to_owned()],
                vec!["claire@example.org".to_owned()]
            ),
            (
                "Maman".to_owned(),
                vec!["+33 6 00 00 00 01".to_owned()],
                vec![]
            ),
        ]
    );
    let name: String = call!(reader, "ContactName", &("+33612345678",))
        .unwrap()
        .body()
        .deserialize()
        .unwrap();
    assert_eq!(name, "Claire Martin");

    // Read once per connection: no second pull while the phone stays.
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(obexd.seen().pulled.len(), 1);

    act!(reader, "ClearAll", &()).unwrap();
    wait_for("forgotten", || {
        property::<u32>(&reader, "ContactsCount") == Some(0)
    });
    let found: Vec<(String, String)> = call!(reader, "SearchContacts", &("",))
        .unwrap()
        .body()
        .deserialize()
        .unwrap();
    assert!(found.is_empty());
    let all: Vec<(String, Vec<String>, Vec<String>)> = call!(reader, "ListContacts", &())
        .unwrap()
        .body()
        .deserialize()
        .unwrap();
    assert!(all.is_empty());
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(
        obexd.seen().pulled.len(),
        1,
        "not read again before the next connection"
    );
    let _ = std::fs::remove_dir_all(&root);
}
