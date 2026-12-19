//! The service against a fake phone on the loopback (no Wi-Fi, no Bluetooth), with the vault in
//! memory: hellos, links, pairing with the same eight characters on both sides, the pin kept and
//! required, private and open networks, a locked keyring; then `org.sherlockos.Android1` on a
//! private bus.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use android_link::service::{Command, Config, Event};
use android_link::vault::{Memory, Vault};
use common::fake::{LOOPBACK, Phone, Running, free_udp, now, pair};
use kdeconnect::discovery::Announcer;
use kdeconnect::pair::Message;
use kdeconnect::{DeviceType, Link, Own, Packet, Received};

#[test]
fn a_phone_pairs_and_is_known_again_after_a_restart() {
    let vault = Memory::default();
    let phone = Phone::new();
    let private = Arc::new(AtomicBool::new(true));
    let running = Running::start(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        private.clone(),
        41_000..=41_050,
    );
    let snapshot = running.until("listening", |s| s.listening && s.private);
    assert_eq!(snapshot.name, "sherlock");
    assert_eq!(snapshot.problem, "");
    let (mut link, computer) = pair(&running, &phone, &vault);
    // A ping from the paired phone is read; the link stays.
    link.send(&Packet::with("kdeconnect.ping", serde_json::json!({})))
        .unwrap();
    let own = vault.own().unwrap().unwrap();
    drop(link);
    let id = phone.id().to_owned();
    running.until("the link over", |s| {
        s.devices.iter().any(|d| d.id == id && !d.connected)
    });
    drop(running);

    // The same key and the same pin after a restart: the phone comes back paired.
    let running = Running::start(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        private,
        41_000..=41_050,
    );
    running.until("paired, away", |s| {
        s.devices
            .iter()
            .any(|d| d.id == id && d.state == "paired" && !d.connected)
    });
    assert_eq!(*vault.own().unwrap().unwrap(), *own);
    let link = phone.connect(Some(computer)).unwrap();
    running.until("paired, linked", |s| {
        s.devices
            .iter()
            .any(|d| d.id == id && d.state == "paired" && d.connected)
    });
    drop(link);
}

#[test]
fn a_paired_phone_with_another_certificate_is_refused() {
    let vault = Memory::default();
    let phone = Phone::new();
    let private = Arc::new(AtomicBool::new(true));
    let running = Running::start(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        private,
        41_100..=41_150,
    );
    let (link, _) = pair(&running, &phone, &vault);
    drop(link);
    let id = phone.id().to_owned();
    running.until("away", |s| {
        s.devices.iter().any(|d| d.id == id && !d.connected)
    });
    // Someone else under the phone's id, with a key of its own, where the phone was.
    let where_phone_was = phone.udp.local_addr().unwrap();
    let identity = phone.identity.clone();
    drop(phone);
    let impostor = Phone {
        own: Own::generate(&id).unwrap(),
        identity,
        udp: Announcer::bind_on(where_phone_was, &id).unwrap(),
    };
    let attempt = impostor.connect(None);
    assert!(attempt.is_err(), "the impostor got a link");
    thread::sleep(Duration::from_millis(200));
    let snapshot = running.snapshot.lock().unwrap().clone();
    assert!(snapshot.devices.iter().all(|d| !d.connected));
}

#[test]
fn on_an_open_network_only_paired_phones_are_linked() {
    let vault = Memory::default();
    let phone = Phone::new();
    let stranger = Phone::new();
    let private = Arc::new(AtomicBool::new(true));
    let running = Running::start(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        private.clone(),
        41_200..=41_250,
    );
    let (link, computer) = pair(&running, &phone, &vault);
    drop(link);
    private.store(false, Ordering::SeqCst);
    running.until("not private", |s| !s.private);
    // No hello is sent on an open network.
    assert_eq!(phone.udp.hear(Duration::from_millis(800)).unwrap(), None);
    // A stranger that found the port anyway is turned away; its hello is not answered.
    let tcp_port = {
        running.command(Command::Hello(LOOPBACK));
        let (hello, _) = phone.udp.hear(Duration::from_secs(5)).unwrap().unwrap();
        hello.tcp_port.unwrap()
    };
    let service_id = vault
        .own()
        .unwrap()
        .map(|s| Own::from_secret(&s).unwrap().device_id().unwrap())
        .unwrap();
    let address = SocketAddr::new(LOOPBACK, tcp_port);
    let link = Link::open(
        address,
        &service_id,
        &stranger.own,
        &stranger.identity,
        None,
    );
    if let Ok(mut link) = link {
        // The handshake may end before the service drops it: then the link closes.
        assert_eq!(
            link.receive(Duration::from_secs(5)).unwrap(),
            Received::Closed
        );
    }
    stranger.udp.announce(1, running.udp).unwrap();
    // The paired phone is let in.
    let mut link = Link::open(
        address,
        &service_id,
        &phone.own,
        &phone.identity,
        Some(computer),
    )
    .unwrap();
    let id = phone.id().to_owned();
    running.until("paired, linked", |s| {
        s.devices.iter().any(|d| d.id == id && d.connected)
    });
    link.send(&Packet::with("kdeconnect.ping", serde_json::json!({})))
        .unwrap();
    let stranger_id = stranger.id().to_owned();
    let snapshot = running.snapshot.lock().unwrap().clone();
    assert!(snapshot.devices.iter().all(|d| d.id != stranger_id));
}

#[test]
fn a_locked_keyring_holds_everything_until_it_opens() {
    let vault = Memory::default();
    vault.set_locked(true);
    let phone = Phone::new();
    let running = Running::start(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_300..=41_350,
    );
    running.until("the problem said", |s| {
        s.problem == "keyring-locked" && !s.listening
    });
    assert_eq!(phone.udp.hear(Duration::from_millis(500)).unwrap(), None);
    vault.set_locked(false);
    running.until("listening", |s| s.listening && s.problem.is_empty());
    assert!(vault.own().unwrap().is_some(), "the key kept once open");
}

#[test]
fn unpairing_tells_the_phone_and_forgets_the_pin() {
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::start(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_400..=41_450,
    );
    let (mut link, _) = pair(&running, &phone, &vault);
    running.command(Command::Unpair(phone.id().to_owned()));
    let packet = Phone::receive(&mut link);
    assert_eq!(Message::from_packet(&packet), Some(Message::Refuse));
    assert!(vault.pins().unwrap().is_empty());
    let id = phone.id().to_owned();
    running.until("nearby again", |s| {
        s.devices.iter().any(|d| d.id == id && d.state == "nearby")
    });
}

#[test]
fn a_request_refused_or_unanswered_pairs_nothing() {
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::start(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_500..=41_550,
    );
    let mut link = phone.connect(None).unwrap();
    link.send(&Message::Request(now()).to_packet()).unwrap();
    let asked = running.asked();
    running.command(Command::Refuse(asked.id.clone()));
    assert_eq!(
        Message::from_packet(&Phone::receive(&mut link)),
        Some(Message::Refuse)
    );
    assert!(vault.pins().unwrap().is_empty());
    // A request 31 minutes off the clock is refused at once, never shown.
    link.send(&Message::Request(now() - 31 * 60).to_packet())
        .unwrap();
    assert_eq!(
        Message::from_packet(&Phone::receive(&mut link)),
        Some(Message::Refuse)
    );
    // Packets other than the pairing from a phone not paired are dropped: the link stays.
    link.send(&Packet::with("kdeconnect.ping", serde_json::json!({})))
        .unwrap();
    running.command(Command::Pair(asked.id.clone()));
    let request = Phone::receive(&mut link);
    assert!(matches!(
        Message::from_packet(&request),
        Some(Message::Request(_))
    ));
    running.until("requested", |s| {
        s.devices
            .iter()
            .any(|d| d.state == "requested" && d.key.len() == 8)
    });
    link.send(&Message::Accept.to_packet()).unwrap();
    running.until("paired", |s| s.devices.iter().any(|d| d.state == "paired"));
    assert_eq!(vault.pins().unwrap().len(), 1);
}

#[test]
fn the_bus_shows_the_phones_and_takes_commands() {
    let bus = common::Bus::start("android");
    let connection = bus.connect();
    let vault = Memory::default();
    let phone = Phone::new();
    let phone_udp = phone.udp.local_addr().unwrap();
    let (events, receiver) = channel();
    let udp = free_udp();
    let config = Config {
        udp,
        tcp_ip: LOOPBACK,
        tcp_ports: 41_600..=41_650,
        hello_port: phone_udp.port(),
        peer_ports: 1024..=65535,
        targets: Box::new(move || vec![phone_udp]),
        private: Box::new(|| true),
        name: "sherlock".into(),
        device_type: DeviceType::Desktop,
        announce_every: Duration::from_millis(300),
        retry_every: Duration::from_millis(200),
    };
    let served = connection.clone();
    let loop_events = events.clone();
    let vault_for = vault.clone();
    // What the plugins saw (lot AN-05): a phone's signal and an application.
    let seen = android_link::seen::Shared::default();
    {
        let mut seen = android_link::seen::lock(&seen);
        seen.signals.insert(
            String::from("a1b2c3d4e5f6a7b8"),
            android_link::seen::Signal {
                network: String::from("LTE"),
                bars: 3,
            },
        );
        seen.app("com.whatsapp", "WhatsApp");
    }
    let thread = thread::spawn(move || {
        android_link::serve(
            served,
            config,
            Arc::new(vault_for),
            loop_events,
            receiver,
            Vec::new(),
            seen,
        )
        .unwrap()
    });
    let client = bus.connect();
    let status = loop {
        if let Ok(reply) = zbus::block_on(client.call_method(
            Some(connection.unique_name().unwrap().as_str()),
            android_link::bus::PATH,
            Some(android_link::bus::INTERFACE),
            "Status",
            &(),
        )) {
            let status: (bool, bool, String, String) = reply.body().deserialize().unwrap();
            if status.0 {
                break status;
            }
        }
        thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(status, (true, true, String::new(), "sherlock".into()));
    let _link = phone.connect(None).unwrap();
    let id = phone.id().to_owned();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let reply = zbus::block_on(client.call_method(
            Some(connection.unique_name().unwrap().as_str()),
            android_link::bus::PATH,
            Some(android_link::bus::INTERFACE),
            "Devices",
            &(),
        ))
        .unwrap();
        let devices: Vec<android_link::bus::DeviceLine> = reply.body().deserialize().unwrap();
        if devices
            .iter()
            .any(|d| d.0 == id && d.2 == "phone" && d.3 == "nearby" && d.4)
        {
            break;
        }
        assert!(Instant::now() < deadline, "{devices:?}");
        thread::sleep(Duration::from_millis(50));
    }
    // The signal and the applications, as the page reads them.
    let call = |method: &str| {
        zbus::block_on(client.call_method(
            Some(connection.unique_name().unwrap().as_str()),
            android_link::bus::PATH,
            Some(android_link::bus::INTERFACE),
            method,
            &(),
        ))
        .unwrap()
    };
    let signals: Vec<(String, String, u8)> = call("Signals").body().deserialize().unwrap();
    assert_eq!(
        signals,
        [("a1b2c3d4e5f6a7b8".to_owned(), "LTE".to_owned(), 3)]
    );
    let apps: Vec<(String, String)> = call("Apps").body().deserialize().unwrap();
    assert_eq!(apps, [("com.whatsapp".to_owned(), "WhatsApp".to_owned())]);
    // An address that is not one is refused.
    let refused = zbus::block_on(client.call_method(
        Some(connection.unique_name().unwrap().as_str()),
        android_link::bus::PATH,
        Some(android_link::bus::INTERFACE),
        "Hello",
        &("not an address",),
    ));
    assert!(refused.is_err());
    events.send(Event::Command(Command::Quit)).unwrap();
    thread.join().unwrap();
}
