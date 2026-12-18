//! The service against a fake phone on the loopback (no Wi-Fi, no Bluetooth), with the vault in
//! memory: hellos, links, pairing with the same eight characters on both sides, the pin kept and
//! required, private and open networks, a locked keyring; then `org.sherlockos.Android1` on a
//! private bus.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use android_link::service::{self, Command, Config, Entry, Event, Observer, Snapshot};
use android_link::vault::{Memory, Vault};
use kdeconnect::discovery::Announcer;
use kdeconnect::pair::{self, Message};
use kdeconnect::{DeviceType, Identity, Link, Own, Packet, Received};

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// A free UDP port of the loopback.
fn free_udp() -> SocketAddr {
    UdpSocket::bind((LOOPBACK, 0))
        .unwrap()
        .local_addr()
        .unwrap()
}

/// What the observer heard.
/// What the observer heard: only the requests are read, the rest keeps the order.
#[derive(Debug)]
enum Heard {
    Changed,
    Asked(Entry),
    Answered,
}

struct Recorder(Mutex<Sender<Heard>>);

impl Observer for Recorder {
    fn changed(&self, _: &Snapshot) {
        let _ = self.0.lock().unwrap().send(Heard::Changed);
    }
    fn asked(&self, entry: &Entry) {
        let _ = self.0.lock().unwrap().send(Heard::Asked(entry.clone()));
    }
    fn answered(&self, _: &str) {
        let _ = self.0.lock().unwrap().send(Heard::Answered);
    }
}

/// A service running on the loopback.
struct Running {
    events: Sender<Event>,
    heard: Receiver<Heard>,
    snapshot: Arc<Mutex<Snapshot>>,
    udp: SocketAddr,
    thread: Option<thread::JoinHandle<()>>,
}

impl Running {
    fn start(
        vault: Arc<dyn Vault>,
        phone_udp: SocketAddr,
        private: Arc<AtomicBool>,
        tcp_ports: std::ops::RangeInclusive<u16>,
    ) -> Running {
        let _ = tracing_subscriber::fmt()
            .with_test_writer()
            .with_env_filter("android_link=debug,kdeconnect=debug")
            .try_init();
        let udp = free_udp();
        let (events, receiver) = channel();
        let (tell, heard) = channel();
        let snapshot = Arc::new(Mutex::new(Snapshot::default()));
        let config = Config {
            udp,
            tcp_ip: LOOPBACK,
            tcp_ports,
            hello_port: phone_udp.port(),
            peer_ports: 1024..=65535,
            targets: Box::new(move || vec![phone_udp]),
            private: Box::new(move || private.load(Ordering::SeqCst)),
            name: "sherlock".into(),
            device_type: DeviceType::Laptop,
            announce_every: Duration::from_millis(300),
            retry_every: Duration::from_millis(200),
        };
        let shared = snapshot.clone();
        let loop_events = events.clone();
        let thread = thread::spawn(move || {
            service::run(
                config,
                vault,
                loop_events,
                receiver,
                shared,
                Box::new(Recorder(Mutex::new(tell))),
            );
        });
        Running {
            events,
            heard,
            snapshot,
            udp,
            thread: Some(thread),
        }
    }

    fn command(&self, command: Command) {
        self.events.send(Event::Command(command)).unwrap();
    }

    /// Waits for a snapshot that `wanted` accepts.
    fn until(&self, what: &str, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let now = self.snapshot.lock().unwrap().clone();
            if wanted(&now) {
                return now;
            }
            assert!(Instant::now() < deadline, "never: {what}; last {now:?}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// The next pairing asked.
    fn asked(&self) -> Entry {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match self
                .heard
                .recv_timeout(deadline - Instant::now())
                .expect("no request shown")
            {
                Heard::Asked(entry) => return entry,
                Heard::Changed | Heard::Answered => {}
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.events.send(Event::Command(Command::Quit));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The fake phone: its key, its UDP socket.
struct Phone {
    own: Own,
    identity: Identity,
    udp: Announcer,
}

impl Phone {
    fn new() -> Phone {
        let id = kdeconnect::identity::new_device_id();
        Phone {
            own: Own::generate(&id).unwrap(),
            udp: Announcer::bind_on(SocketAddr::new(LOOPBACK, 0), &id).unwrap(),
            identity: Identity {
                device_id: id,
                device_name: "Galaxy S24".into(),
                device_type: DeviceType::Phone,
                incoming: vec!["kdeconnect.ping".into()],
                outgoing: vec!["kdeconnect.ping".into()],
            },
        }
    }

    fn id(&self) -> &str {
        &self.identity.device_id
    }

    /// Hears the computer's hello and connects to it, as the phone does.
    fn connect(&self, pinned: Option<Vec<u8>>) -> Result<Link, kdeconnect::link::Error> {
        let (hello, from) = loop {
            if let Some(heard) = self.udp.hear(Duration::from_secs(10)).unwrap() {
                break heard;
            }
        };
        let address = SocketAddr::new(from.ip(), hello.tcp_port.unwrap());
        Link::open(address, &hello.device_id, &self.own, &self.identity, pinned)
    }

    fn receive(link: &mut Link) -> Packet {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match link.receive(Duration::from_millis(100)).unwrap() {
                Received::Packet(packet) => return packet,
                Received::Closed => panic!("the computer closed the link"),
                _ => assert!(Instant::now() < deadline, "no packet"),
            }
        }
    }
}

fn now() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
}

/// Pairs `phone` with the running service: the phone asks, the user accepts. Returns the link
/// and the computer's certificate as the phone saw it.
fn pair(running: &Running, phone: &Phone, vault: &Memory) -> (Link, Vec<u8>) {
    let mut link = phone.connect(None).unwrap();
    let id = phone.id().to_owned();
    running.until("the phone nearby", |s| {
        s.devices
            .iter()
            .any(|d| d.id == id && d.state == "nearby" && d.connected)
    });
    let timestamp = now();
    link.send(&Message::Request(timestamp).to_packet()).unwrap();
    let asked = running.asked();
    assert_eq!(asked.id, id);
    assert_eq!(asked.name, "Galaxy S24");
    // The same eight characters on both screens.
    let ours = kdeconnect::der::fields(phone.own.certificate()).unwrap();
    let theirs = kdeconnect::der::fields(&link.certificate).unwrap();
    assert_eq!(
        asked.key,
        pair::verification_key(ours.public_key, theirs.public_key, timestamp)
    );
    running.command(Command::Accept(id.clone()));
    let answer = Phone::receive(&mut link);
    assert_eq!(Message::from_packet(&answer), Some(Message::Accept));
    running.until("paired", |s| {
        s.devices.iter().any(|d| d.id == id && d.state == "paired")
    });
    let pins = vault.pins().unwrap();
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].device_id, id);
    assert_eq!(pins[0].certificate, phone.own.certificate());
    let computer = link.certificate.clone();
    (link, computer)
}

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
    let thread = thread::spawn(move || {
        android_link::serve(served, config, Arc::new(vault_for), loop_events, receiver).unwrap()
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
