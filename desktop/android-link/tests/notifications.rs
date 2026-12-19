//! The phone's notifications on the desktop (lot AN-04): the fake phone of `common::fake` sends
//! them as KDE Connect's Android application does, a fake notification daemon on a private bus
//! shows them and is clicked.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use android_link::notifications::{self, Notifications};
use android_link::vault::Memory;
use common::Bus;
use common::fake::{LOOPBACK, Phone, Running, pair};
use common::notifications::{Asked, Got};
use kdeconnect::payload::Offer;
use kdeconnect::tls::Expected;
use kdeconnect::{Link, Packet};
use serde_json::json;

/// A folder of the test's own.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("android-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Waits for the `n`th notification shown.
fn shown(got: &Mutex<Got>, n: usize) -> Asked {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(asked) = got.lock().unwrap().shown.get(n - 1) {
            return asked.clone();
        }
        assert!(Instant::now() < deadline, "notification {n} never shown");
        thread::sleep(Duration::from_millis(20));
    }
}

fn closed(got: &Mutex<Got>, id: u32) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !got.lock().unwrap().closed.contains(&id) {
        assert!(Instant::now() < deadline, "notification {id} never closed");
        thread::sleep(Duration::from_millis(20));
    }
}

/// The next packet the phone gets that is not a pairing's.
fn next(link: &mut Link) -> Packet {
    loop {
        let packet = Phone::receive(link);
        if packet.kind != kdeconnect::pair::KIND {
            return packet;
        }
    }
}

fn notification(key: &str, app: &str, title: &str, text: &str) -> Packet {
    Packet::with(
        notifications::NOTIFICATION,
        json!({
            "id": key,
            "appName": app,
            "title": title,
            "text": text,
            "isClearable": true,
            "time": "1734512345678",
        }),
    )
}

#[test]
fn every_notification_of_the_phone_reaches_the_desktop_and_answers_go_back() {
    let bus = Bus::start("notifications");
    let (daemon, got) = common::notifications::start(&bus);
    let settings = folder("settings");
    let pictures = folder("pictures").join("runtime");
    let plugin = Notifications::new(
        bus.connect(),
        Some(settings.join("phone.conf")),
        pictures.clone(),
    );
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_700..=41_750,
        vec![Box::new(plugin)],
    );
    let (mut link, computer) = pair(&running, &phone, &vault);

    // Paired, the computer asks for all the phone has.
    let asked = next(&mut link);
    assert_eq!(asked.kind, notifications::REQUEST);
    assert_eq!(asked.body.get("request"), Some(&json!(true)));

    // A message, its text untrusted, with a button.
    let key = "0|com.whatsapp|1|null|10215";
    let mut message = notification(key, "WhatsApp", "Maman", "Tu viens dîner ? <b>\u{202e}");
    message
        .body
        .insert("actions".into(), json!(["Marquer comme lu"]));
    link.send(&message).unwrap();
    let first = shown(&got, 1);
    assert_eq!(first.app, "WhatsApp");
    assert_eq!(first.summary, "Maman");
    assert_eq!(first.body, "Tu viens dîner ? &lt;b&gt;");
    assert_eq!(first.actions, vec!["action-0", "Marquer comme lu"]);
    assert_eq!(first.urgency, None);

    // The button goes back to the phone with the phone's key and label.
    common::notifications::click(&daemon, first.id, "action-0");
    let action = next(&mut link);
    assert_eq!(action.kind, notifications::ACTION);
    assert_eq!(action.body.get("key"), Some(&json!(key)));
    assert_eq!(action.body.get("action"), Some(&json!("Marquer comme lu")));

    // The same key again replaces it; removed on the phone, it closes here.
    link.send(&notification(key, "WhatsApp", "Maman", "Et le dessert ?"))
        .unwrap();
    let again = shown(&got, 2);
    assert_eq!(again.replaces, first.id);
    link.send(&Packet::with(
        notifications::NOTIFICATION,
        json!({"id": key, "isCancel": true}),
    ))
    .unwrap();
    closed(&got, first.id);

    // Dismissed here, dismissed on the phone.
    let mail = "0|com.google.android.gm|7|null|10100";
    link.send(&notification(
        mail,
        "Gmail",
        "Facture",
        "Votre facture de décembre",
    ))
    .unwrap();
    let third = shown(&got, 3);
    common::notifications::dismiss(&daemon, third.id);
    let cancel = next(&mut link);
    assert_eq!(cancel.kind, notifications::REQUEST);
    assert_eq!(cancel.body.get("cancel"), Some(&json!(mail)));

    // Those the phone already had come quietly.
    let mut old = notification(
        "0|org.telegram.messenger|3|null|1",
        "Telegram",
        "Léa",
        "Salut",
    );
    old.body.insert("silent".into(), json!(true));
    link.send(&old).unwrap();
    let fourth = shown(&got, 4);
    assert_eq!(fourth.urgency, Some(0));
    assert!(fourth.quiet);

    // Muted in phone.conf: not shown; the others still are.
    std::fs::write(
        settings.join("phone.conf"),
        "notifications = true\nmuted = com.whatsapp\n",
    )
    .unwrap();
    link.send(&notification(key, "WhatsApp", "Maman", "Tu es là ?"))
        .unwrap();
    link.send(&notification(mail, "Gmail", "Colis", "Livré"))
        .unwrap();
    let fifth = shown(&got, 5);
    assert_eq!(fifth.summary, "Colis");
    thread::sleep(Duration::from_millis(300));
    assert_eq!(got.lock().unwrap().shown.len(), 5, "a muted one was shown");

    // A picture: fetched from the phone with its certificate, kept by its hash.
    let png = b"\x89PNG\r\n\x1a\n-not-really-a-picture".to_vec();
    let offer = Offer::listen_on(LOOPBACK, 41_760..=41_790).unwrap();
    let port = offer.port;
    let mut pictured = notification(
        "0|com.instagram.android|2|null|1",
        "Instagram",
        "Tom",
        "a aimé",
    );
    pictured.body.insert(
        "payloadHash".into(),
        json!("0123456789abcdef0123456789ABCDEF"),
    );
    pictured.payload_size = Some(i64::try_from(png.len()).unwrap());
    pictured.payload_port = Some(port);
    let expected = Expected {
        device_id: link.identity.device_id.clone(),
        pinned: Some(computer.clone()),
    };
    let bytes = png.clone();
    let phone_own = kdeconnect::Own::from_secret(&phone.own.to_secret()).unwrap();
    let server = thread::spawn(move || {
        offer
            .serve(
                LOOPBACK,
                &phone_own,
                expected,
                &mut bytes.as_slice(),
                bytes.len() as u64,
            )
            .unwrap()
    });
    link.send(&pictured).unwrap();
    let sixth = shown(&got, 6);
    server.join().unwrap();
    let image = PathBuf::from(sixth.image.expect("no picture"));
    assert_eq!(image, pictures.join("0123456789abcdef0123456789abcdef.png"));
    assert_eq!(std::fs::read(&image).unwrap(), png);

    // « Répondre » (lot AN-04b): a message the phone can answer gets the desktop's reply
    // field first; the text typed goes back with the phone's reply id, and the dismissal that
    // follows the reply leaves the phone's notification alone.
    let mut answerable = notification(
        "0|com.google.android.apps.messaging|4|null|1",
        "Messages",
        "Camille",
        "On se voit demain ?",
    );
    answerable
        .body
        .insert("requestReplyId".into(), json!("5c1e-reply"));
    answerable
        .body
        .insert("actions".into(), json!(["Marquer comme lu"]));
    link.send(&answerable).unwrap();
    let seventh = shown(&got, 7);
    assert_eq!(
        seventh.actions,
        vec!["inline-reply", "Répondre", "action-0", "Marquer comme lu"]
    );
    common::notifications::reply(&daemon, seventh.id, "Oui, à 18 h\u{202e}");
    let reply = next(&mut link);
    assert_eq!(reply.kind, notifications::REPLY);
    assert_eq!(reply.body.get("requestReplyId"), Some(&json!("5c1e-reply")));
    assert_eq!(reply.body.get("message"), Some(&json!("Oui, à 18 h")));
    // A notification without a reply id has no field.
    assert!(!first.actions.iter().any(|a| a == "inline-reply"));

    // Unpaired: what it showed goes.
    running.command(android_link::service::Command::Unpair(
        phone.id().to_owned(),
    ));
    closed(&got, sixth.id);
    drop(running);
    let _ = std::fs::remove_dir_all(&settings);
    let _ = std::fs::remove_dir_all(pictures.parent().unwrap());
}
