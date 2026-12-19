//! Files both ways with the phone (lot AN-10): the fake phone of `common::fake` shares a file, a
//! text and a link as KDE Connect's Android application does, and fetches what the computer
//! sends it; a fake notification daemon on a private bus shows what happens.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use android_link::files::{self, Files, Places};
use android_link::vault::Memory;
use common::Bus;
use common::fake::{LOOPBACK, Phone, Running, pair};
use common::notifications::{Asked, Got};
use kdeconnect::payload::Offer;
use kdeconnect::tls::Expected;
use kdeconnect::{Link, Packet};
use serde_json::json;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("android-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn until(what: &str, wanted: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !wanted() {
        assert!(Instant::now() < deadline, "{what} never came");
        thread::sleep(Duration::from_millis(20));
    }
}

/// The notification whose title is `summary`, once shown.
fn shown(got: &Mutex<Got>, summary: &str) -> Asked {
    until(summary, || {
        got.lock()
            .unwrap()
            .shown
            .iter()
            .any(|a| a.summary == summary)
    });
    let got = got.lock().unwrap();
    got.shown
        .iter()
        .find(|a| a.summary == summary)
        .unwrap()
        .clone()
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

/// The phone shares `bytes` as `name`: it offers them on the loopback, then tells the computer.
fn share(link: &mut Link, phone: &Phone, computer: &[u8], name: &str, bytes: &[u8]) {
    let offer = Offer::listen_on(LOOPBACK, 41_860..=41_890).unwrap();
    let mut packet = Packet::with(
        files::SHARE,
        json!({"filename": name, "numberOfFiles": 1, "totalPayloadSize": bytes.len()}),
    );
    packet.payload_size = Some(i64::try_from(bytes.len()).unwrap());
    packet.payload_port = Some(offer.port);
    let expected = Expected {
        device_id: link.identity.device_id.clone(),
        pinned: Some(computer.to_vec()),
    };
    let own = kdeconnect::Own::from_secret(&phone.own.to_secret()).unwrap();
    let bytes = bytes.to_vec();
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
    link.send(&packet).unwrap();
    server.join().unwrap();
}

#[test]
fn files_go_both_ways_with_the_phone() {
    let bus = Bus::start("files");
    let (_daemon, got) = common::notifications::start(&bus);
    let downloads = folder("downloads");
    let runtime = folder("runtime");
    let marker = runtime.join("sherlockos-android").join("linked");
    // The plugin serves `org.sherlockos.Android1.Files` on this connection, asked by its unique
    // name: the service's well-known name is not taken in the tests.
    let served = bus.connect();
    let at = served.unique_name().unwrap().to_string();
    let plugin = Files::new(
        served,
        Places {
            downloads: Some(downloads.clone()),
            marker: Some(marker.clone()),
            offer_ip: LOOPBACK,
            offer_ports: 41_900..=41_930,
        },
    );
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_800..=41_850,
        vec![Box::new(plugin)],
    );
    let (mut link, computer) = pair(&running, &phone, &vault);
    let caller = bus.connect();
    let linked = || -> Vec<(String, String)> {
        let reply = zbus::block_on(caller.call_method(
            Some(at.as_str()),
            android_link::bus::PATH,
            Some(files::INTERFACE),
            "Linked",
            &(),
        ))
        .unwrap();
        reply.body().deserialize().unwrap()
    };
    let send_files = |device: &str, files: &[String]| {
        zbus::block_on(caller.call_method(
            Some(at.as_str()),
            android_link::bus::PATH,
            Some(files::INTERFACE),
            "SendFiles",
            &(device, files),
        ))
        .map(drop)
    };

    // Linked: the marker is there for Evidence, and the phone is listed.
    until("the marker", || marker.exists());
    assert_eq!(
        linked(),
        [(phone.id().to_owned(), phone.identity.device_name.clone())]
    );

    // A photo shared by the phone, its name taken from a path: in « Téléchargements », whole.
    let photo = b"\xff\xd8\xff\xe0 a photo of the phone".to_vec();
    share(&mut link, &phone, &computer, "../DCIM/IMG_2041.jpg", &photo);
    let received = shown(&got, "Fichier reçu");
    assert_eq!(received.body, "IMG_2041.jpg");
    assert_eq!(
        received.actions,
        ["default", "", "show", "Afficher dans Evidence"]
    );
    assert_eq!(
        std::fs::read(downloads.join("IMG_2041.jpg")).unwrap(),
        photo
    );
    // The same name again: another file beside it, nothing overwritten, no `.part` left.
    share(&mut link, &phone, &computer, "IMG_2041.jpg", b"another");
    until("the second photo", || {
        downloads.join("IMG_2041 (2).jpg").exists()
    });
    assert_eq!(
        std::fs::read(downloads.join("IMG_2041.jpg")).unwrap(),
        photo
    );
    let names: Vec<String> = std::fs::read_dir(&downloads)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.ends_with(".part")), "{names:?}");

    // A text, shown; a link, shown with « Ouvrir le lien »; a script's link, not at all.
    link.send(&Packet::with(
        files::SHARE,
        json!({"text": "Le code de la porte : 4521 <b>"}),
    ))
    .unwrap();
    let text = shown(&got, "Texte reçu");
    assert_eq!(text.body, "Le code de la porte : 4521 &lt;b&gt;");
    link.send(&Packet::with(
        files::SHARE,
        json!({"url": "javascript:alert(1)"}),
    ))
    .unwrap();
    link.send(&Packet::with(
        files::SHARE,
        json!({"url": "https://example.org/recette"}),
    ))
    .unwrap();
    let url = shown(&got, "Lien reçu");
    assert_eq!(url.body, "https://example.org/recette");
    assert_eq!(url.actions, ["default", "", "open", "Ouvrir le lien"]);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(
        got.lock()
            .unwrap()
            .shown
            .iter()
            .filter(|a| a.summary == "Lien reçu")
            .count(),
        1
    );

    // Sent from the computer: the phone told the name and size, fetches it over TLS with the
    // computer's pinned certificate.
    let outbox = folder("outbox");
    let sent = outbox.join("facture décembre.pdf");
    let pdf = b"%PDF-1.7 a bill".to_vec();
    std::fs::write(&sent, &pdf).unwrap();
    let device = phone.id().to_owned();
    let path = sent.to_string_lossy().into_owned();
    let result = send_files(&device, std::slice::from_ref(&path));
    assert!(result.is_ok(), "{result:?}");
    let offered = next(&mut link);
    assert_eq!(offered.kind, files::SHARE);
    assert_eq!(
        offered.body.get("filename"),
        Some(&json!("facture décembre.pdf"))
    );
    assert_eq!(
        offered.payload_size,
        Some(i64::try_from(pdf.len()).unwrap())
    );
    let port = offered.payload_port.unwrap();
    let own = kdeconnect::Own::from_secret(&phone.own.to_secret()).unwrap();
    let mut fetched = Vec::new();
    let expected = Expected {
        device_id: link.identity.device_id.clone(),
        pinned: Some(computer.clone()),
    };
    let n = kdeconnect::payload::fetch(
        std::net::SocketAddr::new(LOOPBACK, port),
        &own,
        expected,
        pdf.len() as u64,
        1 << 20,
        &mut fetched,
    )
    .unwrap();
    assert_eq!((n, fetched), (pdf.len() as u64, pdf));
    shown(
        &got,
        &format!("Envoyé à «\u{a0}{}\u{a0}»", phone.identity.device_name),
    );
    // Nothing that is not a file, and no phone that is not linked.
    assert!(send_files(&device, &["relative.txt".to_owned()]).is_err());
    assert!(
        send_files(
            "not_a_phone_0000000000000000000000",
            std::slice::from_ref(&path)
        )
        .is_err()
    );

    // Unpaired: not listed, the marker gone.
    running.command(android_link::service::Command::Unpair(
        phone.id().to_owned(),
    ));
    until("the marker gone", || !marker.exists());
    assert!(linked().is_empty());
    drop(running);
    for dir in [downloads, runtime, outbox] {
        let _ = std::fs::remove_dir_all(dir);
    }
}
