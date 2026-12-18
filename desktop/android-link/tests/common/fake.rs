//! The fakes of the service's tests: the service on the loopback, and a phone made of the
//! library's pieces.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use android_link::service::{self, Command, Config, Entry, Event, Observer, Plugin, Snapshot};
use android_link::vault::{Memory, Vault};
use kdeconnect::discovery::Announcer;
use kdeconnect::pair::{self, Message};
use kdeconnect::{DeviceType, Identity, Link, Own, Packet, Received};

pub const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// A free UDP port of the loopback.
pub fn free_udp() -> SocketAddr {
    UdpSocket::bind((LOOPBACK, 0))
        .unwrap()
        .local_addr()
        .unwrap()
}

/// What the observer heard: only the requests are read, the rest keeps the order.
#[derive(Debug)]
pub enum Heard {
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
pub struct Running {
    pub events: Sender<Event>,
    pub heard: Receiver<Heard>,
    pub snapshot: Arc<Mutex<Snapshot>>,
    pub udp: SocketAddr,
    thread: Option<thread::JoinHandle<()>>,
}

impl Running {
    pub fn start(
        vault: Arc<dyn Vault>,
        phone_udp: SocketAddr,
        private: Arc<AtomicBool>,
        tcp_ports: std::ops::RangeInclusive<u16>,
    ) -> Running {
        Running::with(vault, phone_udp, private, tcp_ports, Vec::new())
    }

    /// The same, with plugins.
    pub fn with(
        vault: Arc<dyn Vault>,
        phone_udp: SocketAddr,
        private: Arc<AtomicBool>,
        tcp_ports: std::ops::RangeInclusive<u16>,
        plugins: Vec<Box<dyn Plugin>>,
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
                plugins,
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

    pub fn command(&self, command: Command) {
        self.events.send(Event::Command(command)).unwrap();
    }

    /// Waits for a snapshot that `wanted` accepts.
    pub fn until(&self, what: &str, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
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
    pub fn asked(&self) -> Entry {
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
pub struct Phone {
    pub own: Own,
    pub identity: Identity,
    pub udp: Announcer,
}

impl Phone {
    pub fn new() -> Phone {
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

    pub fn id(&self) -> &str {
        &self.identity.device_id
    }

    /// Hears the computer's hello and connects to it, as the phone does.
    pub fn connect(&self, pinned: Option<Vec<u8>>) -> Result<Link, kdeconnect::link::Error> {
        let (hello, from) = loop {
            if let Some(heard) = self.udp.hear(Duration::from_secs(10)).unwrap() {
                break heard;
            }
        };
        let address = SocketAddr::new(from.ip(), hello.tcp_port.unwrap());
        Link::open(address, &hello.device_id, &self.own, &self.identity, pinned)
    }

    pub fn receive(link: &mut Link) -> Packet {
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

pub fn now() -> i64 {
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
pub fn pair(running: &Running, phone: &Phone, vault: &Memory) -> (Link, Vec<u8>) {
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
