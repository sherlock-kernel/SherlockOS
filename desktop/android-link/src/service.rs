//! The service's loop (ADR 0079): the keys from the vault, the TCP port and the UDP hellos, a
//! link per phone on a thread of its own, the pairing, and what the bus shows.
//!
//! Everything goes through one channel of `Event`s, read by `run` alone, which holds the
//! devices; the threads around it only listen, connect and carry packets:
//!
//! - the UDP thread gives the hellos heard (`Heard`), the TCP thread the sockets that come
//!   (`Incoming`), a clock thread a `Tick` a second;
//! - a handshake runs on a short thread and gives the link up (`Linked`);
//! - each link has a thread that reads its packets (`Packet`, then `Closed`) and writes what the
//!   loop sends it (`Out`);
//! - the bus gives the user's commands (`Command`).
//!
//! The rules: a phone not paired is linked only on a private network (`network`), at most
//! `MAX_UNPAIRED` at a time, and nothing but its pairing is read; a paired one is linked on any
//! network, its certificate checked against its pin during the handshake. A pairing pins the
//! certificate in the vault; an unpairing forgets it.

use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::ops::RangeInclusive;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kdeconnect::discovery::{Announcer, Listener};
use kdeconnect::pair::{self, Message, Outcome};
use kdeconnect::{DeviceType, Hello, Identity, Link, Own, Packet, Pairing, Received};

use crate::vault::{self, Pin, Vault};

/// At most this many phones not paired linked at once.
pub const MAX_UNPAIRED: usize = 8;
/// At most this many handshakes at once.
pub const MAX_HANDSHAKES: usize = 8;
/// A phone heard again is not connected to again before this.
pub const RETRY: Duration = Duration::from_secs(5);
/// How long a link waits for a packet before it looks at what to send.
const POLL: Duration = Duration::from_millis(200);

/// What the user asks, from the bus, or a plugin.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Ask the phone to pair.
    Pair(String),
    /// Accept the phone's request.
    Accept(String),
    /// Refuse the phone's request, or cancel ours.
    Refuse(String),
    /// Forget a paired phone.
    Unpair(String),
    /// Say hello to an address the user typed: the phone there connects back.
    Hello(IpAddr),
    /// Send a packet to a paired phone (the plugins).
    Send(String, Packet),
    /// « Faire sonner »: the phone rings at full volume, even silenced, until it is touched.
    Ring(String),
    /// Stop the loop (the tests).
    Quit,
}

/// What reaches the loop.
pub enum Event {
    Heard(Hello, SocketAddr),
    Incoming(TcpStream),
    Linked(Box<Link>),
    HandshakeOver,
    Packet(String, u64, Packet),
    Closed(String, u64),
    Tick,
    Command(Command),
}

/// What the loop sends a link's thread.
enum Out {
    Packet(Packet),
    Paired(bool),
    Close,
}

/// A device's line on the bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub kind: DeviceType,
    /// `nearby`, `requested` (we asked), `asked` (the phone asks), `paired`.
    pub state: &'static str,
    pub connected: bool,
    /// The eight characters, while a pairing is under way.
    pub key: String,
}

/// What the service says of itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub devices: Vec<Entry>,
    /// The ports are open.
    pub listening: bool,
    /// The network is private: the service is visible.
    pub private: bool,
    /// What stands in the way: empty, `keyring-missing`, `keyring-locked`, `port-busy`.
    pub problem: String,
    /// The name the phones see.
    pub name: String,
}

/// The service's surroundings: where it listens, where its hellos go, whether the network is
/// private, what it is called. The tests give the loopback.
pub struct Config {
    pub udp: SocketAddr,
    pub tcp_ip: IpAddr,
    pub tcp_ports: RangeInclusive<u16>,
    /// The UDP port the phones listen on (the hellos' destination port).
    pub hello_port: u16,
    /// The TCP ports a phone may announce: another is never connected to (KDE Connect's
    /// 1716 to 1764), so that a hello cannot send the service to any port of any address.
    pub peer_ports: RangeInclusive<u16>,
    pub targets: Box<dyn Fn() -> Vec<SocketAddr> + Send>,
    pub private: Box<dyn Fn() -> bool + Send>,
    pub name: String,
    pub device_type: DeviceType,
    /// How often the hellos are sent again on a private network.
    pub announce_every: Duration,
    /// How often the keyring and the ports are tried again.
    pub retry_every: Duration,
}

/// What the loop tells the bus.
pub trait Observer: Send {
    /// The snapshot changed.
    fn changed(&self, snapshot: &Snapshot);
    /// A phone asks to pair: show it with its key.
    fn asked(&self, entry: &Entry);
    /// The phone's request is over (answered, cancelled, timed out).
    fn answered(&self, device_id: &str);
}

/// A paired phone, as the plugins see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub kind: DeviceType,
    /// Where its files are fetched from.
    pub ip: IpAddr,
    /// Its pinned certificate.
    pub pin: Vec<u8>,
}

/// A part of the phone (notifications, battery…): each lot of ADR 0079 adds one. The loop
/// gives it the packets of paired phones of the kinds it receives; it answers through
/// `Command::Send` on the channel `start` gave.
pub trait Plugin: Send {
    /// The packets it receives from the phone, and sends to it.
    fn incoming(&self) -> &'static [&'static str];
    fn outgoing(&self) -> &'static [&'static str];
    /// Once, when the keys are there: the computer's key (to fetch files) and the loop.
    fn start(&mut self, own: Arc<Own>, events: Sender<Event>);
    /// A paired phone is linked.
    fn linked(&mut self, _peer: &Peer) {}
    /// A packet of a paired phone, of one of the kinds it receives.
    fn packet(&mut self, peer: &Peer, packet: Packet);
    /// A paired phone's link is over (out of reach, Wi-Fi off).
    fn unlinked(&mut self, _device_id: &str) {}
    /// A phone is unpaired: what it showed goes.
    fn unpaired(&mut self, _device_id: &str) {}
}

/// KDE Connect's « find my phone »: the phone rings.
pub const RING: &str = "kdeconnect.findmyphone.request";

/// The packets this computer says it receives and sends: ping, ringing the phone, and the
/// plugins'.
pub fn capabilities(plugins: &[Box<dyn Plugin>]) -> (Vec<String>, Vec<String>) {
    let mut incoming = vec!["kdeconnect.ping".to_owned()];
    let mut outgoing = vec!["kdeconnect.ping".to_owned(), RING.to_owned()];
    for plugin in plugins {
        incoming.extend(plugin.incoming().iter().map(|k| (*k).to_owned()));
        outgoing.extend(plugin.outgoing().iter().map(|k| (*k).to_owned()));
    }
    (incoming, outgoing)
}

struct LinkHandle {
    out: Sender<Out>,
    generation: u64,
    certificate: Vec<u8>,
    address: SocketAddr,
}

struct Device {
    name: String,
    kind: DeviceType,
    pairing: Pairing,
    /// The pinned certificate, when paired.
    pin: Option<Vec<u8>>,
    link: Option<LinkHandle>,
}

/// The loop's state.
struct State {
    config: Config,
    vault: Arc<dyn Vault>,
    own: Arc<Own>,
    ours: Arc<Identity>,
    events: Sender<Event>,
    observer: Box<dyn Observer>,
    snapshot: Arc<Mutex<Snapshot>>,
    devices: BTreeMap<String, Device>,
    /// The pins the handshakes read.
    pins: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    tries: HashMap<String, Instant>,
    handshakes: usize,
    generation: u64,
    announcer: Option<Arc<Announcer>>,
    tcp_port: u16,
    private: bool,
    last_announce: Option<Instant>,
    problem: String,
    plugins: Vec<Box<dyn Plugin>>,
}

fn clock() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// The computer's key: the vault's, or a new one kept there. `Err` with the problem's word.
fn own_key(vault: &dyn Vault) -> Result<Own, &'static str> {
    let word = |error: &vault::Error| match error {
        vault::Error::Missing => "keyring-missing",
        _ => "keyring-locked",
    };
    match vault.own() {
        Ok(Some(secret)) => match Own::from_secret(&secret) {
            Ok(own) => return Ok(own),
            Err(error) => tracing::warn!(%error, "the kept key is unreadable: a new one"),
        },
        Ok(None) => {}
        Err(error) => {
            tracing::info!(%error, "the keyring does not answer yet");
            return Err(word(&error));
        }
    }
    let id = kdeconnect::identity::new_device_id();
    let own = Own::generate(&id).map_err(|error| {
        tracing::error!(%error, "no key could be made");
        "keyring-locked"
    })?;
    vault.keep_own(&own.to_secret()).map_err(|error| {
        tracing::info!(%error, "the new key could not be kept");
        word(&error)
    })?;
    tracing::info!(device = %id, "a key made for this computer");
    Ok(own)
}

/// Runs the service until `Command::Quit`. `events` and `receiver` are the two ends of the
/// loop's channel: the bus keeps a clone of `events` to send its commands.
pub fn run(
    config: Config,
    vault: Arc<dyn Vault>,
    events: Sender<Event>,
    receiver: Receiver<Event>,
    snapshot: Arc<Mutex<Snapshot>>,
    observer: Box<dyn Observer>,
    mut plugins: Vec<Box<dyn Plugin>>,
) {
    // The clock: ticks until the loop is gone.
    let ticks = events.clone();
    thread::spawn(move || {
        while ticks.send(Event::Tick).is_ok() {
            thread::sleep(Duration::from_secs(1));
        }
    });
    // The keys first: nothing is opened without them.
    let own = loop {
        match own_key(vault.as_ref()) {
            Ok(own) => break own,
            Err(problem) => {
                let mut s = snapshot.lock().unwrap_or_else(PoisonError::into_inner);
                s.problem = problem.to_owned();
                s.name = config.name.clone();
                let copy = s.clone();
                drop(s);
                observer.changed(&copy);
            }
        }
        let deadline = Instant::now() + config.retry_every;
        while Instant::now() < deadline {
            match receiver.recv_timeout(deadline - Instant::now()) {
                Ok(Event::Command(Command::Quit)) => return,
                Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    };
    let own = Arc::new(own);
    for plugin in &mut plugins {
        plugin.start(own.clone(), events.clone());
    }
    let (incoming, outgoing) = capabilities(&plugins);
    let ours = Identity {
        device_id: own.device_id().unwrap_or_default(),
        device_name: config.name.clone(),
        device_type: config.device_type,
        incoming,
        outgoing,
    };
    let mut state = State {
        vault,
        own,
        ours: Arc::new(ours),
        events,
        observer,
        snapshot,
        devices: BTreeMap::new(),
        pins: Arc::new(Mutex::new(HashMap::new())),
        tries: HashMap::new(),
        handshakes: 0,
        generation: 0,
        announcer: None,
        tcp_port: 0,
        private: false,
        last_announce: None,
        problem: String::new(),
        plugins,
        config,
    };
    state.load_pins();
    state.open_ports();
    state.private = (state.config.private)();
    state.publish();
    while let Ok(event) = receiver.recv() {
        if !state.handle(event) {
            break;
        }
    }
    for device in state.devices.values() {
        if let Some(link) = &device.link {
            let _ = link.out.send(Out::Close);
        }
    }
}

impl State {
    fn load_pins(&mut self) {
        match self.vault.pins() {
            Ok(pins) => {
                for pin in pins {
                    self.pins_map()
                        .insert(pin.device_id.clone(), pin.certificate.clone());
                    self.devices.insert(
                        pin.device_id,
                        Device {
                            name: pin.name,
                            kind: DeviceType::Phone,
                            pairing: Pairing::new(true),
                            pin: Some(pin.certificate),
                            link: None,
                        },
                    );
                }
            }
            Err(error) => tracing::warn!(%error, "the paired phones could not be read"),
        }
    }

    fn pins_map(&self) -> std::sync::MutexGuard<'_, HashMap<String, Vec<u8>>> {
        self.pins.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The TCP port and the UDP socket, with their threads.
    fn open_ports(&mut self) {
        if self.announcer.is_some() {
            return;
        }
        let listener = match Listener::bind_on(self.config.tcp_ip, self.config.tcp_ports.clone()) {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!(%error, "no TCP port free for KDE Connect");
                self.problem = "port-busy".into();
                return;
            }
        };
        let announcer = match Announcer::bind_on(self.config.udp, &self.ours.device_id) {
            Ok(announcer) => Arc::new(announcer),
            Err(error) => {
                // Another KDE Connect (kdeconnectd, GSConnect) holds the port.
                tracing::warn!(%error, port = self.config.udp.port(), "the UDP port is taken");
                self.problem = "port-busy".into();
                return;
            }
        };
        self.problem.clear();
        self.tcp_port = listener.port;
        tracing::info!(tcp = listener.port, udp = %self.config.udp, "listening");
        let events = self.events.clone();
        thread::spawn(move || {
            for stream in listener.listener.incoming() {
                let Ok(stream) = stream else { continue };
                if events.send(Event::Incoming(stream)).is_err() {
                    return;
                }
            }
        });
        let events = self.events.clone();
        let hearing = announcer.clone();
        thread::spawn(move || {
            loop {
                match hearing.hear(Duration::from_secs(1)) {
                    Ok(Some((hello, from))) => {
                        if events.send(Event::Heard(hello, from)).is_err() {
                            return;
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::warn!(%error, "the UDP socket failed");
                        thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        });
        self.announcer = Some(announcer);
    }

    fn announce(&mut self) {
        let Some(announcer) = &self.announcer else {
            return;
        };
        for target in (self.config.targets)() {
            if let Err(error) = announcer.announce(self.tcp_port, target) {
                tracing::debug!(%error, %target, "a hello not sent");
            }
        }
        self.last_announce = Some(Instant::now());
    }

    fn unpaired_links(&self) -> usize {
        self.devices
            .values()
            .filter(|d| d.pin.is_none() && d.link.is_some())
            .count()
    }

    /// Handles one event; false to stop.
    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Heard(hello, from) => self.heard(hello, from),
            Event::Incoming(stream) => self.incoming(stream),
            Event::Linked(link) => self.linked(*link),
            Event::HandshakeOver => self.handshakes = self.handshakes.saturating_sub(1),
            Event::Packet(id, generation, packet) => self.packet(&id, generation, packet),
            Event::Closed(id, generation) => self.closed(&id, generation),
            Event::Tick => self.tick(),
            Event::Command(Command::Quit) => return false,
            Event::Command(command) => self.command(command),
        }
        true
    }

    fn heard(&mut self, hello: Hello, from: SocketAddr) {
        let id = hello.device_id;
        let paired = self.devices.get(&id).is_some_and(|d| d.pin.is_some());
        if self.devices.get(&id).is_some_and(|d| d.link.is_some()) {
            return;
        }
        if !paired && (!self.private || self.unpaired_links() >= MAX_UNPAIRED) {
            return;
        }
        if self.handshakes >= MAX_HANDSHAKES {
            return;
        }
        let now = Instant::now();
        if self
            .tries
            .get(&id)
            .is_some_and(|t| now.duration_since(*t) < RETRY)
        {
            return;
        }
        self.tries.insert(id.clone(), now);
        let Some(port) = hello
            .tcp_port
            .filter(|p| self.config.peer_ports.contains(p))
        else {
            return;
        };
        let address = SocketAddr::new(from.ip(), port);
        let pin = self.pins_map().get(&id).cloned();
        let (own, ours, events) = (self.own.clone(), self.ours.clone(), self.events.clone());
        self.handshakes += 1;
        thread::spawn(move || {
            match Link::open(address, &id, &own, &ours, pin) {
                Ok(link) => {
                    let _ = events.send(Event::Linked(Box::new(link)));
                }
                Err(error) => tracing::info!(%error, device = %id, %address, "no link"),
            }
            let _ = events.send(Event::HandshakeOver);
        });
    }

    fn incoming(&mut self, stream: TcpStream) {
        if self.handshakes >= MAX_HANDSHAKES {
            return;
        }
        let pins = self.pins.clone();
        let (own, ours, events) = (self.own.clone(), self.ours.clone(), self.events.clone());
        self.handshakes += 1;
        thread::spawn(move || {
            let pinned = |id: &str| {
                pins.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(id)
                    .cloned()
            };
            match Link::accept(stream, &own, &ours, pinned) {
                Ok(link) => {
                    let _ = events.send(Event::Linked(Box::new(link)));
                }
                Err(error) => tracing::info!(%error, "a connection refused"),
            }
            let _ = events.send(Event::HandshakeOver);
        });
    }

    fn linked(&mut self, mut link: Link) {
        let id = link.identity.device_id.clone();
        let pin = self.pins_map().get(&id).cloned();
        // A pin may have changed during the handshake: the link must show the one kept now.
        let paired = match &pin {
            Some(pin) if *pin == link.certificate => true,
            Some(_) => {
                link.close();
                return;
            }
            None => false,
        };
        if !paired && (!self.private || self.unpaired_links() >= MAX_UNPAIRED) {
            link.close();
            return;
        }
        link.set_paired(paired);
        self.generation += 1;
        let generation = self.generation;
        let certificate = link.certificate.clone();
        let address = link.address;
        let (out, outgoing) = channel();
        let events = self.events.clone();
        let identity = link.identity.clone();
        tracing::info!(device = %id, name = %identity.device_name, paired, address = %link.address, "linked");
        let carried = id.clone();
        thread::spawn(move || carry(link, &carried, generation, outgoing, events));
        let device = self.devices.entry(id.clone()).or_insert_with(|| Device {
            name: identity.device_name.clone(),
            kind: identity.device_type,
            pairing: Pairing::new(false),
            pin: None,
            link: None,
        });
        device.name = identity.device_name.clone();
        device.kind = identity.device_type;
        if let Some(old) = device.link.replace(LinkHandle {
            out,
            generation,
            certificate,
            address,
        }) {
            let _ = old.out.send(Out::Close);
        }
        if paired && let Some(peer) = self.peer(&id) {
            for plugin in &mut self.plugins {
                plugin.linked(&peer);
            }
        }
        self.publish();
    }

    /// A paired, linked phone as the plugins see it.
    fn peer(&self, id: &str) -> Option<Peer> {
        let device = self.devices.get(id)?;
        let link = device.link.as_ref()?;
        Some(Peer {
            id: id.to_owned(),
            name: device.name.clone(),
            kind: device.kind,
            ip: link.address.ip(),
            pin: device.pin.clone()?,
        })
    }

    fn packet(&mut self, id: &str, generation: u64, packet: Packet) {
        let Some(device) = self.devices.get(id) else {
            return;
        };
        if device.link.as_ref().map(|l| l.generation) != Some(generation) {
            return;
        }
        if let Some(message) = Message::from_packet(&packet) {
            let outcome = match self.devices.get_mut(id) {
                Some(device) => device.pairing.receive(message, Instant::now(), clock()),
                None => return,
            };
            self.apply(id, outcome);
            return;
        }
        if device.pin.is_none() {
            // Nothing but the pairing from a phone not paired.
            return;
        }
        self.paired_packet(id, packet);
    }

    /// A packet of a paired phone: to the plugin that receives its kind.
    fn paired_packet(&mut self, id: &str, packet: Packet) {
        if packet.kind == "kdeconnect.ping" {
            tracing::info!(device = %id, "ping");
            return;
        }
        let Some(peer) = self.peer(id) else { return };
        match self
            .plugins
            .iter_mut()
            .find(|plugin| plugin.incoming().contains(&packet.kind.as_str()))
        {
            Some(plugin) => plugin.packet(&peer, packet),
            None => tracing::debug!(device = %id, kind = %packet.kind, "not handled"),
        }
    }

    fn closed(&mut self, id: &str, generation: u64) {
        let Some(device) = self.devices.get_mut(id) else {
            return;
        };
        if device.link.as_ref().map(|l| l.generation) != Some(generation) {
            return;
        }
        device.link = None;
        tracing::info!(device = %id, "link over");
        if device.pin.is_some() {
            for plugin in &mut self.plugins {
                plugin.unlinked(id);
            }
        } else {
            let asked = matches!(device.pairing.state, pair::State::RequestedByPeer { .. });
            self.devices.remove(id);
            if asked {
                self.observer.answered(id);
            }
        }
        self.publish();
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let ids: Vec<String> = self.devices.keys().cloned().collect();
        for id in ids {
            let outcome = match self.devices.get_mut(&id) {
                Some(device) => device.pairing.tick(now),
                None => continue,
            };
            if outcome != Outcome::Nothing {
                self.apply(&id, outcome);
            }
        }
        if self.announcer.is_none()
            && self
                .last_announce
                .is_none_or(|last| now.duration_since(last) >= self.config.retry_every)
        {
            self.last_announce = Some(now);
            self.open_ports();
            self.publish();
        }
        let private = (self.config.private)();
        if private != self.private {
            self.private = private;
            tracing::info!(private, "the network changed");
            if private {
                self.last_announce = None;
            } else {
                // Silent now: the phones not paired go.
                for device in self.devices.values() {
                    if device.pin.is_none()
                        && let Some(link) = &device.link
                    {
                        let _ = link.out.send(Out::Close);
                    }
                }
            }
            self.publish();
        }
        if self.private
            && self.announcer.is_some()
            && self
                .last_announce
                .is_none_or(|last| now.duration_since(last) >= self.config.announce_every)
        {
            self.announce();
        }
    }

    fn command(&mut self, command: Command) {
        let outcome = match &command {
            Command::Pair(id) => match self.devices.get_mut(id) {
                Some(device) if device.link.is_some() => {
                    device.pairing.request(Instant::now(), clock())
                }
                _ => return,
            },
            Command::Accept(id) => match self.devices.get_mut(id) {
                Some(device) => device.pairing.accept(),
                None => return,
            },
            Command::Refuse(id) | Command::Unpair(id) => match self.devices.get_mut(id) {
                Some(device) => device.pairing.refuse(),
                None => return,
            },
            Command::Hello(ip) => {
                if let Some(announcer) = &self.announcer {
                    let target = SocketAddr::new(*ip, self.config.hello_port);
                    if let Err(error) = announcer.announce(self.tcp_port, target) {
                        tracing::info!(%error, %target, "no hello sent");
                    }
                }
                return;
            }
            Command::Send(id, packet) => {
                if self.devices.get(id).is_some_and(|d| d.pin.is_some()) {
                    self.send(id, packet.clone());
                }
                return;
            }
            Command::Ring(id) => {
                if self.devices.get(id).is_some_and(|d| d.pin.is_some()) {
                    self.send(id, Packet::new(RING, serde_json::Map::new()));
                }
                return;
            }
            Command::Quit => return,
        };
        let id = match command {
            Command::Pair(id) | Command::Accept(id) | Command::Refuse(id) | Command::Unpair(id) => {
                id
            }
            _ => return,
        };
        self.apply(&id, outcome);
    }

    fn send(&self, id: &str, packet: Packet) {
        if let Some(link) = self.devices.get(id).and_then(|d| d.link.as_ref()) {
            let _ = link.out.send(Out::Packet(packet));
        }
    }

    /// Carries out what the pairing says.
    fn apply(&mut self, id: &str, outcome: Outcome) {
        match outcome {
            Outcome::Nothing => return,
            Outcome::Send(message) => self.send(id, message.to_packet()),
            Outcome::Ask(_) => {
                if let Some(entry) = self.entry(id) {
                    self.observer.asked(&entry);
                }
            }
            Outcome::PairedSending(message) => {
                self.send(id, message.to_packet());
                self.observer.answered(id);
                self.paired(id);
            }
            Outcome::Paired => self.paired(id),
            Outcome::Unpaired(message) => {
                if let Some(message) = message {
                    self.send(id, message.to_packet());
                }
                self.observer.answered(id);
                self.unpaired(id);
            }
        }
        self.publish();
    }

    fn paired(&mut self, id: &str) {
        let Some(device) = self.devices.get_mut(id) else {
            return;
        };
        let Some(link) = &device.link else { return };
        let certificate = link.certificate.clone();
        let _ = link.out.send(Out::Paired(true));
        device.pin = Some(certificate.clone());
        let pin = Pin {
            device_id: id.to_owned(),
            name: device.name.clone(),
            certificate: certificate.clone(),
        };
        self.pins_map().insert(id.to_owned(), certificate);
        if let Err(error) = self.vault.keep_pin(&pin) {
            tracing::warn!(%error, device = %id, "the pairing could not be kept: until the session ends");
        }
        tracing::info!(device = %id, "paired");
        if let Some(peer) = self.peer(id) {
            for plugin in &mut self.plugins {
                plugin.linked(&peer);
            }
        }
    }

    fn unpaired(&mut self, id: &str) {
        let Some(device) = self.devices.get_mut(id) else {
            return;
        };
        let was_paired = device.pin.take().is_some();
        if let Some(link) = &device.link {
            let _ = link.out.send(Out::Paired(false));
        } else {
            self.devices.remove(id);
        }
        if was_paired {
            for plugin in &mut self.plugins {
                plugin.unpaired(id);
            }
            self.pins_map().remove(id);
            if let Err(error) = self.vault.forget_pin(id) {
                tracing::warn!(%error, device = %id, "the pairing could not be forgotten in the keyring");
            }
            tracing::info!(device = %id, "unpaired");
        }
    }

    fn entry(&self, id: &str) -> Option<Entry> {
        let device = self.devices.get(id)?;
        let state = match device.pairing.state {
            pair::State::Paired => "paired",
            pair::State::Requested { .. } => "requested",
            pair::State::RequestedByPeer { .. } => "asked",
            pair::State::NotPaired => "nearby",
        };
        let key = match (device.pairing.timestamp(), &device.link) {
            (Some(timestamp), Some(link)) => {
                let ours = kdeconnect::der::fields(self.own.certificate());
                let theirs = kdeconnect::der::fields(&link.certificate);
                match (ours, theirs) {
                    (Some(ours), Some(theirs)) => {
                        pair::verification_key(ours.public_key, theirs.public_key, timestamp)
                    }
                    _ => String::new(),
                }
            }
            _ => String::new(),
        };
        Some(Entry {
            id: id.to_owned(),
            name: device.name.clone(),
            kind: device.kind,
            state,
            connected: device.link.is_some(),
            key,
        })
    }

    fn publish(&mut self) {
        let snapshot = Snapshot {
            devices: self
                .devices
                .keys()
                .filter_map(|id| self.entry(id))
                .collect(),
            listening: self.announcer.is_some(),
            private: self.private,
            problem: self.problem.clone(),
            name: self.ours.device_name.clone(),
        };
        let mut shared = self.snapshot.lock().unwrap_or_else(PoisonError::into_inner);
        if *shared == snapshot {
            return;
        }
        *shared = snapshot.clone();
        drop(shared);
        self.observer.changed(&snapshot);
    }
}

/// A link's thread: packets read go to the loop, packets sent come from it.
fn carry(
    mut link: Link,
    id: &str,
    generation: u64,
    outgoing: Receiver<Out>,
    events: Sender<Event>,
) {
    'link: loop {
        match link.receive(POLL) {
            Ok(Received::Packet(packet)) => {
                if events
                    .send(Event::Packet(id.to_owned(), generation, packet))
                    .is_err()
                {
                    break;
                }
            }
            Ok(Received::Nothing | Received::Refused) => {}
            Ok(Received::Closed) => break,
            Err(error) => {
                tracing::info!(%error, device = %id, "link failed");
                break;
            }
        }
        loop {
            match outgoing.try_recv() {
                Ok(Out::Packet(packet)) => {
                    if let Err(error) = link.send(&packet) {
                        tracing::info!(%error, device = %id, "a packet not sent");
                        break 'link;
                    }
                }
                Ok(Out::Paired(paired)) => link.set_paired(paired),
                Ok(Out::Close) => break 'link,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break 'link,
            }
        }
    }
    link.close();
    let _ = events.send(Event::Closed(id.to_owned(), generation));
}
