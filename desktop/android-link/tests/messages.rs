//! The phone's SMS and MMS in « Téléphone » (lot AN-08): the fake phone of `common::fake`
//! answers as KDE Connect's Android application does (its conversations, a conversation's
//! history, its contacts' vCards, an MMS's file), and the test reads and asks
//! `org.sherlockos.Android1.Phone` on a private bus as « Téléphone » does.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use android_link::files::{Files, Places};
use android_link::messages::{self, Messages};
use android_link::service::Command;
use android_link::telephone::{self, Telephone};
use android_link::vault::Memory;
use base64::Engine;
use common::Bus;
use common::fake::{LOOPBACK, Phone, Running, pair};
use kdeconnect::payload::Offer;
use kdeconnect::tls::Expected;
use kdeconnect::{Link, Packet};
use serde_json::{Value, json};
use zbus::zvariant::OwnedValue;

type Conversation = (String, String, String, i64, String, bool, u32);
type Line = (u64, i64, bool, String, String, Vec<(i64, String, Vec<u8>)>);

const MARIE: &str = "+33 6 12 34 56 78";
const PAUL: &str = "+33 6 98 76 54 32";
const IRENE: &str = "06 55 44 33 22";
/// 2026-12-18 at 14:00, in milliseconds.
const DAY: i64 = 1_797_598_800_000;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("android-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn until<T>(what: &str, mut wanted: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = wanted() {
            return found;
        }
        assert!(Instant::now() < deadline, "{what} never came");
        thread::sleep(Duration::from_millis(20));
    }
}

/// The next packet of `kind` the phone gets; the others are left.
fn next(link: &mut Link, kind: &str) -> Packet {
    loop {
        let packet = Phone::receive(link);
        if packet.kind == kind {
            return packet;
        }
    }
}

/// A message as Android's `SMSHelper.Message.toJsonObject` writes it.
fn sms(uid: i64, thread: i64, date: i64, kind: i64, body: &str, addresses: &[&str]) -> Value {
    let addresses: Vec<Value> = addresses.iter().map(|a| json!({"address": a})).collect();
    json!({
        "addresses": addresses,
        "body": body,
        "date": date,
        "type": kind,
        "read": 0,
        "thread_id": thread,
        "_id": uid,
        "sub_id": 1,
        "event": 1,
    })
}

fn batch(messages: Vec<Value>) -> Packet {
    Packet::with(
        messages::MESSAGES,
        json!({"version": 2, "messages": messages}),
    )
}

/// The client « Téléphone » is, on the object the plugin serves under `at`.
struct Client {
    bus: zbus::Connection,
    at: String,
}

impl Client {
    fn call<B>(&self, method: &str, body: &B) -> zbus::Result<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        zbus::block_on(self.bus.call_method(
            Some(self.at.as_str()),
            android_link::bus::PATH,
            Some(telephone::INTERFACE),
            method,
            body,
        ))
    }

    fn conversations(&self) -> Vec<Conversation> {
        self.call("Conversations", &())
            .unwrap()
            .body()
            .deserialize()
            .unwrap()
    }

    fn messages_of(&self, key: &str) -> Vec<Line> {
        self.call("MessagesOf", &(key,))
            .unwrap()
            .body()
            .deserialize()
            .unwrap()
    }

    fn property(&self, name: &str) -> OwnedValue {
        let reply = zbus::block_on(self.bus.call_method(
            Some(self.at.as_str()),
            android_link::bus::PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(telephone::INTERFACE, name),
        ))
        .unwrap();
        reply.body().deserialize().unwrap()
    }

    fn text(&self, name: &str) -> String {
        String::try_from(self.property(name)).unwrap()
    }
}

#[test]
fn the_phones_conversations_history_and_replies_reach_telephone() {
    let bus = Bus::start("messages");
    let (_daemon, got) = common::notifications::start(&bus);
    let downloads = folder("sms-downloads");
    // Both plugins on one connection, asked by its unique name: the service's well-known name
    // is not taken in the tests.
    let served = bus.connect();
    let at = served.unique_name().unwrap().to_string();
    let shared = Telephone::new(served.clone());
    telephone::lock(&shared).unconfirmed_after = Duration::from_millis(500);
    let files = Files::new(
        served.clone(),
        Places {
            downloads: Some(downloads.clone()),
            marker: None,
            offer_ip: LOOPBACK,
            offer_ports: 41_960..=41_990,
        },
    );
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_800..=41_850,
        vec![
            Box::new(Messages::new(served, shared.clone())),
            Box::new(files),
        ],
    );
    let client = Client {
        bus: bus.connect(),
        at,
    };
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(telephone::INTERFACE)
        .unwrap()
        .member("Changed")
        .unwrap()
        .build();
    let mut changes =
        zbus::block_on(zbus::MessageStream::for_match_rule(rule, &client.bus, None)).unwrap();
    let (mut link, computer) = pair(&running, &phone, &vault);

    // Linked: the phone is asked for its conversations, then its contacts.
    next(&mut link, messages::REQUEST_CONVERSATIONS);
    next(&mut link, messages::CONTACTS_REQUEST_ALL);
    until("the phone shown", || {
        (client.text("Device") == phone.id()).then_some(())
    });
    assert_eq!(client.text("Messages"), "waiting");

    // Its contacts: their ids, then their vCards.
    link.send(&Packet::with(
        messages::CONTACTS_UIDS,
        json!({"uids": ["11", "12", "13"], "11": 973_486_597, "12": 973_485_443, "13": 1}),
    ))
    .unwrap();
    let asked = next(&mut link, messages::CONTACTS_REQUEST_VCARDS);
    assert_eq!(asked.body["uids"], json!(["11", "12", "13"]));
    let card = |name: &str, number: &str| {
        format!("BEGIN:VCARD\nVERSION:2.1\nFN:{name}\nTEL;CELL:{number}\nREV:1\nEND:VCARD")
    };
    link.send(&Packet::with(
        messages::CONTACTS_VCARDS,
        json!({
            "uids": ["11", "12", "13"],
            "11": card("Marie Curie", MARIE),
            "12": card("Paul Langevin", PAUL),
            "13": card("Irène Joliot", IRENE),
        }),
    ))
    .unwrap();
    until("the contacts", || {
        (client.text("Contacts") == "on").then_some(())
    });
    assert_eq!(u32::try_from(client.property("ContactsCount")).unwrap(), 3);
    // « Téléphone » is told to read again.
    let told = zbus::block_on(futures_lite::StreamExt::next(&mut changes));
    assert!(told.is_some_and(|m| m.is_ok()));

    // The last message of each conversation, one packet each as the phone answers: Marie's, a
    // group's photo without text, a sender that is a name.
    let mut photo = sms(30, 5, DAY - 3_600_000, 1, "", &[PAUL, IRENE]);
    let png = b"\x89PNG\r\n\x1a\n a thumbnail";
    let encoded = base64::engine::general_purpose::STANDARD.encode(png);
    photo["attachments"] = json!([{
        "part_id": 901,
        "mime_type": "image/jpeg",
        "encoded_thumbnail": format!("{}\n{}", &encoded[..10], &encoded[10..]),
        "unique_identifier": "PART_1797595200.jpg",
    }]);
    link.send(&batch(vec![sms(
        20,
        3,
        DAY,
        1,
        "Tu passes ce soir ?",
        &["06 12 34 56 78"],
    )]))
    .unwrap();
    link.send(&batch(vec![photo])).unwrap();
    link.send(&batch(vec![sms(
        40,
        8,
        DAY - 86_400_000,
        1,
        "Votre code : 4521",
        &["Free"],
    )]))
    .unwrap();
    let all = until("three conversations", || {
        let all = client.conversations();
        (all.len() == 3).then_some(all)
    });
    assert_eq!(client.text("Messages"), "on");
    assert_eq!(all[0].0, "android:612345678");
    assert_eq!(all[0].2, "Marie Curie");
    assert_eq!(all[0].3, DAY / 1000);
    assert_eq!(all[0].4, "Tu passes ce soir ?");
    assert_eq!(all[0].6, 1);
    assert_eq!(all[1].1, format!("{PAUL}, {IRENE}"));
    assert_eq!(all[1].2, "Paul Langevin, Irène Joliot");
    assert_eq!(all[1].4, "Photo");
    assert_eq!(all[2].2, "Free");
    let marie = all[0].0.clone();
    let group = all[1].0.clone();

    // Opened: the history is asked once, and shown when it comes.
    assert_eq!(client.messages_of(&marie).len(), 1);
    let history = next(&mut link, messages::REQUEST_CONVERSATION);
    assert_eq!(history.body["threadID"], 3);
    assert_eq!(history.body["numberToRequest"], 200);
    link.send(&batch(vec![
        sms(18, 3, DAY - 7_200_000, 1, "Coucou", &["06 12 34 56 78"]),
        sms(19, 3, DAY - 7_000_000, 2, "Salut !", &["06 12 34 56 78"]),
        sms(20, 3, DAY, 1, "Tu passes ce soir ?", &["06 12 34 56 78"]),
    ]))
    .unwrap();
    let lines = until("the history", || {
        let lines = client.messages_of(&marie);
        (lines.len() == 3).then_some(lines)
    });
    assert_eq!(lines[0].3, "Coucou");
    assert!(lines[1].2);
    assert_eq!(lines[1].4, "sent");
    assert_eq!(lines[2].4, "received");

    // Read on the computer.
    client.call("MarkRead", &(marie.as_str(),)).unwrap();
    assert_eq!(client.conversations()[0].6, 0);

    // A reply: to the phone's own form of the number, « sending » until the phone files it.
    client
        .call("Send", &("+33612345678", "Oui, vers 20 h"))
        .unwrap();
    let request = next(&mut link, messages::REQUEST);
    assert_eq!(request.body["version"], 2);
    assert_eq!(
        request.body["addresses"],
        json!([{"address": "06 12 34 56 78"}])
    );
    assert_eq!(request.body["messageBody"], "Oui, vers 20 h");
    let lines = client.messages_of(&marie);
    assert_eq!(lines.last().unwrap().4, "sending");
    link.send(&batch(vec![sms(
        21,
        3,
        DAY + 60_000,
        2,
        "Oui, vers 20 h",
        &["06 12 34 56 78"],
    )]))
    .unwrap();
    until("the reply sent", || {
        let lines = client.messages_of(&marie);
        (lines.len() == 4 && lines[3].4 == "sent").then_some(())
    });

    // A message to a new number: its conversation is there at once, and is the phone's once
    // the phone files it.
    client.call("Send", &("06 99 88 77 66", "Bonjour")).unwrap();
    let request = next(&mut link, messages::REQUEST);
    assert_eq!(
        request.body["addresses"],
        json!([{"address": "0699887766"}])
    );
    until("the new conversation", || {
        client
            .conversations()
            .iter()
            .any(|c| c.0 == "android:699887766")
            .then_some(())
    });
    link.send(&batch(vec![sms(
        50,
        9,
        DAY + 120_000,
        2,
        "Bonjour",
        &["+33699887766"],
    )]))
    .unwrap();
    until("one conversation with the new number", || {
        let all = client.conversations();
        let with: Vec<_> = all.iter().filter(|c| c.0 == "android:699887766").collect();
        (all.len() == 4 && with.len() == 1 && client.messages_of(&with[0].0)[0].4 == "sent")
            .then_some(())
    });

    // A message the phone could not send: failed, then sent again.
    link.send(&batch(vec![sms(
        22,
        3,
        DAY + 180_000,
        5,
        "J'apporte le dessert",
        &["06 12 34 56 78"],
    )]))
    .unwrap();
    let failed = until("the failure", || {
        client
            .messages_of(&marie)
            .into_iter()
            .find(|l| l.4 == "failed")
    });
    client.call("Retry", &(failed.0,)).unwrap();
    let again = next(&mut link, messages::REQUEST);
    assert_eq!(again.body["messageBody"], "J'apporte le dessert");

    // A reply the phone never files: failed after a while.
    client.call("Send", &(MARIE, "Tu m'entends ?")).unwrap();
    next(&mut link, messages::REQUEST);
    until("the reply given up", || {
        client
            .messages_of(&marie)
            .iter()
            .any(|l| l.3 == "Tu m'entends ?" && l.4 == "failed")
            .then_some(())
    });

    // What cannot be sent is refused at once.
    assert!(client.call("Send", &("Free", "Stop")).is_err());
    assert!(client.call("Send", &(MARIE, "   ")).is_err());

    // The group's photo: its thumbnail, and the file asked into « Téléchargements ».
    let lines = client.messages_of(&group);
    assert_eq!(
        lines[0].5,
        vec![(901, "image/jpeg".to_owned(), png.to_vec())]
    );
    client
        .call("SaveAttachment", &(lines[0].0, 901i64))
        .unwrap();
    let asked = next(&mut link, messages::REQUEST_ATTACHMENT);
    assert_eq!(asked.body["part_id"], 901);
    assert_eq!(asked.body["unique_identifier"], "PART_1797595200.jpg");
    let picture = b"\xff\xd8\xff\xe0 the whole photo".to_vec();
    let offer = Offer::listen_on(LOOPBACK, 41_860..=41_890).unwrap();
    let mut file = Packet::with(
        messages::ATTACHMENT_FILE,
        json!({"filename": "PART_1797595200.jpg"}),
    );
    file.payload_size = Some(i64::try_from(picture.len()).unwrap());
    file.payload_port = Some(offer.port);
    let expected = Expected {
        device_id: link.identity.device_id.clone(),
        pinned: Some(computer.clone()),
    };
    let own = kdeconnect::Own::from_secret(&phone.own.to_secret()).unwrap();
    let bytes = picture.clone();
    let server = thread::spawn(move || {
        offer
            .serve(
                LOOPBACK,
                &own,
                expected,
                &mut bytes.as_slice(),
                bytes.len() as u64,
            )
            .unwrap()
    });
    link.send(&file).unwrap();
    server.join().unwrap();
    until("the photo received", || {
        got.lock()
            .unwrap()
            .shown
            .iter()
            .any(|a| a.summary == "Fichier reçu" && a.body == "PART_1797595200.jpg")
            .then_some(())
    });
    assert_eq!(
        std::fs::read(downloads.join("PART_1797595200.jpg")).unwrap(),
        picture
    );
    assert!(client.call("SaveAttachment", &(lines[0].0, 7i64)).is_err());

    // Out of reach: the conversations stay, sending waits.
    drop(link);
    until("the phone away", || {
        client
            .call("Send", &(MARIE, "Encore là ?"))
            .is_err()
            .then_some(())
    });
    assert_eq!(client.conversations().len(), 4);

    // Unpaired: everything forgotten.
    running.command(Command::Unpair(phone.id().to_owned()));
    until("everything forgotten", || {
        (client.conversations().is_empty() && client.text("Device").is_empty()).then_some(())
    });
    let _ = std::fs::remove_dir_all(&downloads);
}
