//! The file servers of the local network (lots E-07, E-32), found without any tool installed: a
//! multicast DNS question for `_smb._tcp.local` (Samba, macOS, NAS boxes, through Avahi or
//! mDNSResponder), and a WS-Discovery probe (Windows computers, Samba with wsdd). Both run on a
//! thread of their own, for `DISCOVERY_TIME` at most, read at most `MAX_PACKETS` answers of
//! `MAX_PACKET` bytes, and keep at most `MAX_SERVERS`. No iced here.
//!
//! Which machines are listed (lot E-32): those that share files the way Evidence opens them,
//! over SMB. An `_smb._tcp` service says so; a WS-Discovery answer only says « a computer », so
//! its SMB port (445) must take a connection too. Printers, scanners, televisions and computers
//! that share nothing are left out. Those that announce SFTP (`_sftp-ssh._tcp`, or SSH,
//! `_ssh._tcp`) are listed too (lot E-35): an SMB one is marked, one that is only SFTP opens
//! « Se connecter à un serveur… » filled with its address.
//!
//! What a machine is called, best first: its mDNS service name; the name mDNS gives its
//! address (`_workstation._tcp`, an address record, a reverse question); the computer name its
//! WS-Discovery metadata gives (WS-Transfer `Get`, as Windows' explorer asks); its NetBIOS
//! name (a node status question, as `nmblookup -A` asks); its reverse DNS name. Each step has a
//! time limit and runs for every machine at once; the answers, a missing one included, are
//! kept in `Names` for a while, so the next rounds ask nothing. The address is the name only
//! when nothing answers.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

/// How long the network is listened to.
pub const DISCOVERY_TIME: Duration = Duration::from_millis(2500);
/// Answers read at most, their largest size, and servers kept at most.
const MAX_PACKETS: usize = 256;
const MAX_PACKET: usize = 9000;
pub const MAX_SERVERS: usize = 64;
/// Longest name kept for a server.
const MAX_NAME: usize = 63;
/// Most records of each kind kept from the mDNS answers.
const MAX_RECORDS: usize = 512;

const MDNS: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 251), 5353);
const WSD: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 3702);
const SMB_SERVICE: &str = "_smb._tcp.local";
/// SFTP (macOS, Avahi's `sftp-ssh.service`), and SSH, whose servers give SFTP too (lot E-35).
const SFTP_SERVICE: &str = "_sftp-ssh._tcp.local";
const SSH_SERVICE: &str = "_ssh._tcp.local";
const DEVICE_INFO: &str = "_device-info._tcp.local";
const WORKSTATION: &str = "_workstation._tcp.local";
const SMB_PORT: u16 = 445;
const NETBIOS_PORT: u16 = 137;

/// Time limits of the SMB check and of each way of finding a name.
const PORT_TIME: Duration = Duration::from_millis(700);
const MDNS_REVERSE_TIME: Duration = Duration::from_millis(800);
const WSD_TIME: Duration = Duration::from_millis(1500);
const NETBIOS_TIME: Duration = Duration::from_millis(800);
const RDNS_TIME: Duration = Duration::from_millis(1500);
/// Largest WS-Discovery metadata read.
const MAX_RESPONSE: u64 = 64 * 1024;
/// How long a name found, and the lack of one, are kept.
const NAME_KEPT: Duration = Duration::from_secs(30 * 60);
const NO_NAME_KEPT: Duration = Duration::from_secs(10 * 60);
/// Most addresses `Names` remembers.
const MAX_KEPT: usize = 256;

/// What a server is, for its icon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Nothing says.
    #[default]
    Unknown,
    /// A desktop or a laptop: Windows, a Mac, a Linux box.
    Computer,
    /// A storage box (a NAS, a Time Capsule).
    Nas,
}

/// A file server of the network.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Server {
    /// The name it announces or that was found for it (« NAS du salon »), else its address.
    pub name: String,
    /// What `smb://` reaches it by: its `.local` host name, else its address.
    pub host: String,
    /// Its IPv4 address, when known: shown on hover beside a name.
    pub address: Option<Ipv4Addr>,
    pub kind: Kind,
    /// The port of its SFTP (or SSH) service, when it announces one (lot E-35).
    pub sftp: Option<u16>,
    /// It announces SFTP and no SMB: a click opens the sheet of « Se connecter à un serveur… ».
    pub sftp_only: bool,
}

impl Server {
    /// Its address for gvfs.
    pub fn uri(&self) -> String {
        format!("smb://{}/", self.host)
    }

    /// Its SFTP address, when it announces SFTP: its host and the port announced.
    pub fn sftp_address(&self) -> Option<crate::remote::Address> {
        let port = self.sftp?;
        let mut address = crate::remote::Address::new(crate::remote::Protocol::Sftp, &self.host);
        address.port = (port != crate::remote::Protocol::Sftp.default_port()).then_some(port);
        address.check().ok()?;
        Some(address)
    }

    /// Whether it has a name of its own, not only its address.
    pub fn named(&self) -> bool {
        self.name.parse::<IpAddr>().is_err()
    }

    /// Its address, when its name is not already that.
    pub fn address_hint(&self) -> Option<String> {
        self.address
            .filter(|_| self.named())
            .map(|address| address.to_string())
    }
}

/// The names found for the addresses of the network, and the addresses no name was found for,
/// each for a while (`NAME_KEPT`, `NO_NAME_KEPT`).
#[derive(Debug, Default)]
pub struct Names(BTreeMap<Ipv4Addr, (Option<String>, Instant)>);

impl Names {
    /// What is known of `address` at `now`: `Some(None)` when nothing answered lately.
    fn get(&self, address: Ipv4Addr, now: Instant) -> Option<Option<String>> {
        let (name, at) = self.0.get(&address)?;
        let kept = if name.is_some() {
            NAME_KEPT
        } else {
            NO_NAME_KEPT
        };
        (now.saturating_duration_since(*at) < kept).then(|| name.clone())
    }

    fn keep(&mut self, address: Ipv4Addr, name: Option<String>, now: Instant) {
        if self.0.len() >= MAX_KEPT && !self.0.contains_key(&address) {
            self.0
                .retain(|_, (_, at)| now.saturating_duration_since(*at) < NO_NAME_KEPT);
            if self.0.len() >= MAX_KEPT {
                return;
            }
        }
        self.0.insert(address, (name, now));
    }
}

/// The servers that answer now, sorted (`sort`); empty when the network cannot be reached.
/// `names` keeps what was found from one round to the next.
pub fn discover(names: &mut Names) -> Vec<Server> {
    let Ok(socket) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
        return Vec::new();
    };
    // Answers come back to this socket: « one-shot » mDNS questions (RFC 6762, 5.1), and the
    // WS-Discovery probe.
    let _ = socket.set_multicast_ttl_v4(1);
    let services = [
        SMB_SERVICE,
        SFTP_SERVICE,
        SSH_SERVICE,
        DEVICE_INFO,
        WORKSTATION,
    ]
    .map(String::from);
    let _ = socket.send_to(&mdns_query(&services), MDNS);
    let _ = socket.send_to(wsd_probe().as_bytes(), WSD);
    let mut records = Records::default();
    let mut responders: BTreeMap<Ipv4Addr, Responder> = BTreeMap::new();
    listen(&socket, DISCOVERY_TIME, |packet, from| {
        if from.port() == MDNS.port() {
            records.read(packet);
        } else if let IpAddr::V4(address) = from.ip()
            && responders.len() < MAX_SERVERS
            && let Some(responder) = wsd_responder(packet, address)
        {
            responders.entry(address).or_insert(responder);
        }
    });
    let mut found: BTreeMap<String, Server> = BTreeMap::new();
    for server in records.smb_servers() {
        if found.len() < MAX_SERVERS {
            found.entry(server.host.to_lowercase()).or_insert(server);
        }
    }
    // A machine that announces its SMB service by mDNS is not listed twice.
    let known: BTreeSet<Ipv4Addr> = found.values().filter_map(|s| s.address).collect();
    let responders: Vec<Responder> = responders
        .into_values()
        .filter(|r| !known.contains(&r.address))
        .collect();
    let mut servers: Vec<Server> = found.into_values().collect();
    servers.extend(resolve(
        &responders,
        &records.names(),
        names,
        &Network,
        Instant::now(),
    ));
    add_sftp(&mut servers, records.sftp_servers());
    sort(&mut servers);
    servers.truncate(MAX_SERVERS);
    servers
}

/// Marks the servers that announce SFTP too, and adds those that announce only SFTP: the same
/// machine is its host name or its address (lot E-35).
fn add_sftp(servers: &mut Vec<Server>, sftp: Vec<Server>) {
    for found in sftp {
        let same = servers.iter().position(|s| {
            s.host.eq_ignore_ascii_case(&found.host)
                || (found.address.is_some() && s.address == found.address)
        });
        match same {
            Some(index) => servers[index].sftp = servers[index].sftp.or(found.sftp),
            None if servers.len() < MAX_SERVERS => servers.push(found),
            None => {}
        }
    }
}

/// Reads what comes to `socket` for `time` at most, `MAX_PACKETS` packets at most.
fn listen(socket: &UdpSocket, time: Duration, mut read: impl FnMut(&[u8], SocketAddr)) {
    let start = Instant::now();
    let mut buffer = vec![0u8; MAX_PACKET];
    for _ in 0..MAX_PACKETS {
        let Some(left) = time.checked_sub(start.elapsed()) else {
            break;
        };
        if socket
            .set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .is_err()
        {
            break;
        }
        let Ok((size, from)) = socket.recv_from(&mut buffer) else {
            break;
        };
        read(&buffer[..size], from);
    }
}

/// Named servers first, by name, case aside; then those known only by their address, in the
/// order of their addresses.
pub fn sort(servers: &mut [Server]) {
    servers.sort_by(|a, b| {
        (
            !a.named(),
            a.named().then(|| a.name.to_lowercase()),
            a.address,
        )
            .cmp(&(
                !b.named(),
                b.named().then(|| b.name.to_lowercase()),
                b.address,
            ))
            .then_with(|| a.host.cmp(&b.host))
    });
}

/// How often the network is listened to again while Evidence runs.
pub const REDISCOVER: Duration = Duration::from_secs(120);

/// The servers of the network, now and then every `REDISCOVER`, from a thread of its own.
pub fn stream() -> impl iced::futures::Stream<Item = Vec<Server>> {
    use iced::futures::{SinkExt, StreamExt};
    iced::stream::channel(
        4,
        |mut output: iced::futures::channel::mpsc::Sender<Vec<Server>>| async move {
            let (sender, mut receiver) = iced::futures::channel::mpsc::unbounded();
            let spawned = std::thread::Builder::new()
                .name("evidence-network".into())
                .spawn(move || {
                    let mut names = Names::default();
                    while sender.unbounded_send(discover(&mut names)).is_ok() {
                        std::thread::sleep(REDISCOVER);
                    }
                });
            if spawned.is_err() {
                return;
            }
            while let Some(servers) = receiver.next().await {
                if output.send(servers).await.is_err() {
                    break;
                }
            }
        },
    )
}

/// The ways of checking a machine and of finding its name, each for many at once with a time
/// limit: the network itself, or the tests' answers.
trait Lookups {
    /// Those whose SMB port takes a connection.
    fn sharing(&self, addresses: &[Ipv4Addr]) -> BTreeSet<Ipv4Addr>;
    /// The names mDNS gives these addresses, asked one by one.
    fn mdns_reverse(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String>;
    /// The computer names in their WS-Discovery metadata.
    fn wsd_names(&self, responders: &[&Responder]) -> BTreeMap<Ipv4Addr, String>;
    fn netbios(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String>;
    fn reverse_dns(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String>;
}

/// The servers among the WS-Discovery `responders`: those that share files, each with its name
/// (see the module's documentation), else its address. `mdns` holds the names mDNS already gave.
fn resolve(
    responders: &[Responder],
    mdns: &BTreeMap<Ipv4Addr, String>,
    names: &mut Names,
    lookups: &impl Lookups,
    now: Instant,
) -> Vec<Server> {
    if responders.is_empty() {
        return Vec::new();
    }
    let addresses: Vec<Ipv4Addr> = responders.iter().map(|r| r.address).collect();
    let sharing = lookups.sharing(&addresses);
    let responders: Vec<&Responder> = responders
        .iter()
        .filter(|r| sharing.contains(&r.address))
        .collect();
    let mut found: BTreeMap<Ipv4Addr, String> = BTreeMap::new();
    let mut left: Vec<Ipv4Addr> = Vec::new();
    for responder in &responders {
        let address = responder.address;
        if let Some(name) = mdns.get(&address).and_then(|n| plausible(n, address)) {
            found.insert(address, name);
        } else if let Some(kept) = names.get(address, now) {
            if let Some(name) = kept {
                found.insert(address, name);
            }
        } else {
            left.push(address);
        }
    }
    let asked = left.clone();
    // Each way in turn, for those still without a name.
    let mut take = |answers: BTreeMap<Ipv4Addr, String>, left: &mut Vec<Ipv4Addr>| {
        for (address, name) in answers {
            if left.contains(&address)
                && let Some(name) = plausible(&name, address)
            {
                found.insert(address, name);
                left.retain(|a| *a != address);
            }
        }
    };
    if !left.is_empty() {
        take(lookups.mdns_reverse(&left), &mut left);
    }
    if !left.is_empty() {
        let waiting: Vec<&Responder> = responders
            .iter()
            .copied()
            .filter(|r| left.contains(&r.address))
            .collect();
        take(lookups.wsd_names(&waiting), &mut left);
    }
    if !left.is_empty() {
        take(lookups.netbios(&left), &mut left);
    }
    if !left.is_empty() {
        take(lookups.reverse_dns(&left), &mut left);
    }
    for address in asked {
        names.keep(address, found.get(&address).cloned(), now);
    }
    responders
        .iter()
        .map(|r| {
            let ip = r.address.to_string();
            let name = found.get(&r.address).cloned().unwrap_or_else(|| ip.clone());
            Server {
                address: Some(r.address),
                kind: Kind::Computer,
                ..server(&name, &ip)
            }
        })
        .collect()
}

/// `name` cleaned, unless it is empty or only spells `address` (« 10-169-128-135 »,
/// « ip-10-169-128-135 »): an address is no name.
fn plausible(name: &str, address: Ipv4Addr) -> Option<String> {
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() || name.parse::<IpAddr>().is_ok() {
        return None;
    }
    let numbers: Vec<u8> = name
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect();
    if address.octets().iter().all(|o| numbers.contains(o)) {
        return None;
    }
    Some(server(name, "").name)
}

/// The first label of a host name (`pc-ada.local`, `pc-ada.corp.example`): `pc-ada`.
fn host_label(host: &str) -> Option<String> {
    let label = host.trim_end_matches('.').split('.').next()?;
    (!label.is_empty()).then(|| label.to_owned())
}

/// The real network.
struct Network;

impl Lookups for Network {
    fn sharing(&self, addresses: &[Ipv4Addr]) -> BTreeSet<Ipv4Addr> {
        std::thread::scope(|scope| {
            let checks: Vec<_> = addresses
                .iter()
                .map(|&address| {
                    scope.spawn(move || {
                        let to = SocketAddr::from((address, SMB_PORT));
                        TcpStream::connect_timeout(&to, PORT_TIME)
                            .is_ok()
                            .then_some(address)
                    })
                })
                .collect();
            checks
                .into_iter()
                .filter_map(|check| check.join().ok().flatten())
                .collect()
        })
    }

    fn mdns_reverse(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String> {
        let Ok(socket) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
            return BTreeMap::new();
        };
        let _ = socket.set_multicast_ttl_v4(1);
        for chunk in addresses.chunks(16) {
            let questions: Vec<String> = chunk.iter().map(|a| reverse_name(*a)).collect();
            let _ = socket.send_to(&mdns_query(&questions), MDNS);
        }
        let mut records = Records::default();
        listen(&socket, MDNS_REVERSE_TIME, |packet, _| records.read(packet));
        records.names()
    }

    fn wsd_names(&self, responders: &[&Responder]) -> BTreeMap<Ipv4Addr, String> {
        std::thread::scope(|scope| {
            let gets: Vec<_> = responders
                .iter()
                .map(|r| scope.spawn(move || Some((r.address, wsd_get(r)?))))
                .collect();
            gets.into_iter()
                .filter_map(|get| get.join().ok().flatten())
                .collect()
        })
    }

    fn netbios(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String> {
        let mut names = BTreeMap::new();
        let Ok(socket) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
            return names;
        };
        for (i, address) in addresses.iter().enumerate() {
            let to = SocketAddrV4::new(*address, NETBIOS_PORT);
            let _ = socket.send_to(&nbstat_request(i as u16), to);
        }
        listen(&socket, NETBIOS_TIME, |packet, from| {
            if let IpAddr::V4(address) = from.ip()
                && addresses.contains(&address)
                && let Some(name) = nbstat_name(packet)
            {
                names.insert(address, name);
            }
        });
        names
    }

    fn reverse_dns(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String> {
        // The C resolver has no time limit of its own: each question runs on a thread that is
        // left to finish alone when it is late.
        let (sender, receiver) = std::sync::mpsc::channel();
        for &address in addresses {
            let sender = sender.clone();
            let _ = std::thread::Builder::new()
                .name("evidence-rdns".into())
                .spawn(move || {
                    let _ = sender.send((address, reverse_lookup(address)));
                });
        }
        drop(sender);
        let start = Instant::now();
        let mut names = BTreeMap::new();
        while let Some(left) = RDNS_TIME.checked_sub(start.elapsed()) {
            match receiver.recv_timeout(left) {
                Ok((address, Some(host))) => {
                    if let Some(label) = host_label(&host) {
                        names.insert(address, label);
                    }
                }
                Ok((_, None)) => {}
                Err(_) => break,
            }
        }
        names
    }
}

/// The host name the system's resolver gives `address` (reverse DNS, or mDNS through
/// nss-mdns), if any.
fn reverse_lookup(address: Ipv4Addr) -> Option<String> {
    let socket = libc::sockaddr_in {
        sin_family: libc::AF_INET as libc::sa_family_t,
        sin_port: 0,
        sin_addr: libc::in_addr {
            s_addr: u32::from_ne_bytes(address.octets()),
        },
        sin_zero: [0; 8],
    };
    let mut host = [0 as libc::c_char; 1025];
    // SAFETY: `socket` is a valid `sockaddr_in` of the length given; `host` is a writable
    // buffer of the length given; no service is asked (null, 0).
    let status = unsafe {
        libc::getnameinfo(
            (&raw const socket).cast::<libc::sockaddr>(),
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
            host.as_mut_ptr(),
            host.len() as libc::socklen_t,
            std::ptr::null_mut(),
            0,
            libc::NI_NAMEREQD,
        )
    };
    if status != 0 {
        return None;
    }
    // SAFETY: on success getnameinfo wrote a string ended by a NUL inside `host`.
    let name = unsafe { std::ffi::CStr::from_ptr(host.as_ptr()) };
    Some(name.to_string_lossy().into_owned())
}

/// The name mDNS answers the reverse question of `address` on: `4.3.2.1.in-addr.arpa`.
fn reverse_name(address: Ipv4Addr) -> String {
    let [a, b, c, d] = address.octets();
    format!("{d}.{c}.{b}.{a}.in-addr.arpa")
}

/// A DNS question for the PTR records of each of `names`, asking for unicast answers.
fn mdns_query(names: &[String]) -> Vec<u8> {
    // Header: id 0, flags 0, the questions.
    let mut packet = vec![0, 0, 0, 0];
    packet.extend((names.len().min(u16::MAX as usize) as u16).to_be_bytes());
    packet.extend([0, 0, 0, 0, 0, 0]);
    for name in names {
        for label in name.split('.') {
            let label = &label.as_bytes()[..label.len().min(63)];
            packet.push(label.len() as u8);
            packet.extend(label);
        }
        packet.push(0);
        // Type PTR (12), class IN with the unicast-response bit.
        packet.extend([0, 12, 0x80, 1]);
    }
    packet
}

/// Reads a name at `at`, following compression pointers (a few at most), and where the name
/// ends in the packet.
fn read_name(packet: &[u8], mut at: usize) -> Option<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut end = None;
    for _ in 0..32 {
        let length = *packet.get(at)? as usize;
        match length {
            0 => {
                return Some((labels.join("."), end.unwrap_or(at + 1)));
            }
            l if l & 0xC0 == 0xC0 => {
                let pointer = ((l & 0x3F) << 8) | *packet.get(at + 1)? as usize;
                end.get_or_insert(at + 2);
                at = pointer;
            }
            l => {
                let label = packet.get(at + 1..at + 1 + l)?;
                labels.push(String::from_utf8_lossy(label).into_owned());
                at += 1 + l;
            }
        }
    }
    None
}

/// What the mDNS answers said, from every packet of a round. Owners are kept in lower case.
#[derive(Debug, Default)]
struct Records {
    /// PTR: a service or a reverse name, and what it points to.
    pointers: Vec<(String, String)>,
    /// SRV: the host of an instance.
    hosts: BTreeMap<String, String>,
    /// SRV: the port of an instance.
    ports: BTreeMap<String, u16>,
    /// TXT: the strings of an instance.
    texts: BTreeMap<String, Vec<String>>,
    /// A: the address of a host.
    addresses: BTreeMap<String, Ipv4Addr>,
}

impl Records {
    /// Adds the records of an mDNS answer, of all its sections.
    fn read(&mut self, packet: &[u8]) {
        let read16 = |at: usize| -> Option<usize> {
            Some(u16::from_be_bytes([*packet.get(at)?, *packet.get(at + 1)?]) as usize)
        };
        let Some(header) = (0..6).map(|i| read16(2 * i)).collect::<Option<Vec<_>>>() else {
            return;
        };
        let questions = header[2];
        let records = header[3] + header[4] + header[5];
        let mut at = 12;
        for _ in 0..questions {
            let Some((_, end)) = read_name(packet, at) else {
                return;
            };
            at = end + 4;
        }
        for _ in 0..records.min(64) {
            let Some((owner, end)) = read_name(packet, at) else {
                break;
            };
            let (Some(kind), Some(length)) = (read16(end), read16(end + 8)) else {
                break;
            };
            let data = end + 10;
            let Some(content) = packet.get(data..data + length) else {
                break;
            };
            let owner = owner.to_lowercase();
            match kind {
                // A: an address.
                1 if length == 4 && self.addresses.len() < MAX_RECORDS => {
                    let address = Ipv4Addr::new(content[0], content[1], content[2], content[3]);
                    self.addresses.insert(owner, address);
                }
                // PTR: an instance of a service, or the host of a reverse name.
                12 if self.pointers.len() < MAX_RECORDS => {
                    if let Some((target, _)) = read_name(packet, data) {
                        self.pointers.push((owner, target));
                    }
                }
                // TXT: strings, each after its length.
                16 if self.texts.len() < MAX_RECORDS => {
                    let mut strings = Vec::new();
                    let mut rest = content;
                    while let Some((&size, tail)) = rest.split_first() {
                        let Some(string) = tail.get(..size as usize) else {
                            break;
                        };
                        strings.push(String::from_utf8_lossy(string).into_owned());
                        rest = &tail[size as usize..];
                    }
                    self.texts.insert(owner, strings);
                }
                // SRV: the host of an instance, after priority, weight and port.
                33 if self.hosts.len() < MAX_RECORDS => {
                    if let Some((host, _)) = read_name(packet, data + 6) {
                        if let [_, _, _, _, high, low, ..] = content {
                            self.ports
                                .insert(owner.clone(), u16::from_be_bytes([*high, *low]));
                        }
                        self.hosts.insert(owner, host);
                    }
                }
                _ => {}
            }
            at = data + length;
        }
    }

    /// The instances of `service` and their names, the service cut off.
    fn instances<'a>(&'a self, service: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.pointers
            .iter()
            .filter(move |(owner, _)| owner.eq_ignore_ascii_case(service))
            .map(move |(_, instance)| {
                let name = instance
                    .len()
                    .checked_sub(service.len() + 1)
                    .filter(|&cut| {
                        instance
                            .get(cut..)
                            .is_some_and(|end| end.eq_ignore_ascii_case(&format!(".{service}")))
                    })
                    .and_then(|cut| instance.get(..cut))
                    .unwrap_or(instance);
                (instance.as_str(), name)
            })
    }

    /// The address of a host, if an answer gave it.
    fn address(&self, host: &str) -> Option<Ipv4Addr> {
        self.addresses
            .get(host.trim_end_matches('.').to_lowercase().as_str())
            .copied()
    }

    /// The SMB servers announced: each instance (PTR), its host (SRV), its address (A), what
    /// it is (the model of its `_device-info._tcp` TXT).
    fn smb_servers(&self) -> Vec<Server> {
        self.instances(SMB_SERVICE)
            .filter_map(|(instance, name)| {
                let host = self.hosts.get(&instance.to_lowercase())?;
                let model = self
                    .texts
                    .get(&format!("{name}.{DEVICE_INFO}").to_lowercase())
                    .and_then(|strings| {
                        strings
                            .iter()
                            .find_map(|s| s.strip_prefix("model="))
                            .map(str::to_owned)
                    });
                Some(Server {
                    address: self.address(host),
                    kind: model.as_deref().map_or(Kind::Unknown, kind_of_model),
                    ..server(name, host)
                })
            })
            .collect()
    }

    /// The SFTP servers announced (lot E-35), SFTP's service first, then SSH's: each instance,
    /// its host and port (SRV), its address (A).
    fn sftp_servers(&self) -> Vec<Server> {
        let mut found: Vec<Server> = Vec::new();
        for service in [SFTP_SERVICE, SSH_SERVICE] {
            for (instance, name) in self.instances(service) {
                let key = instance.to_lowercase();
                let Some(host) = self.hosts.get(&key) else {
                    continue;
                };
                let server = Server {
                    address: self.address(host),
                    sftp: Some(self.ports.get(&key).copied().unwrap_or(22)),
                    sftp_only: true,
                    ..server(name, host)
                };
                if !found.iter().any(|s| s.host == server.host) && found.len() < MAX_SERVERS {
                    found.push(server);
                }
            }
        }
        found
    }

    /// The names mDNS gives addresses, best first: a `_workstation._tcp` instance
    /// (« pc-ada [aa:bb:…] »), the host of a reverse name, the host of an address record.
    fn names(&self) -> BTreeMap<Ipv4Addr, String> {
        let mut names = BTreeMap::new();
        for (instance, name) in self.instances(WORKSTATION) {
            let name = match name.rfind(" [") {
                Some(cut) if name.ends_with(']') => &name[..cut],
                _ => name,
            };
            if let Some(address) = self
                .hosts
                .get(&instance.to_lowercase())
                .and_then(|host| self.address(host))
            {
                names.entry(address).or_insert_with(|| name.to_owned());
            }
        }
        for (owner, host) in &self.pointers {
            if let Some(address) = owner.strip_suffix(".in-addr.arpa").and_then(|reversed| {
                let mut octets = reversed.split('.').map(|o| o.parse::<u8>().ok());
                let (d, c, b, a) = (
                    octets.next()??,
                    octets.next()??,
                    octets.next()??,
                    octets.next()??,
                );
                octets.next().is_none().then(|| Ipv4Addr::new(a, b, c, d))
            }) && let Some(label) = host_label(host)
            {
                names.entry(address).or_insert(label);
            }
        }
        for (host, address) in &self.addresses {
            if let Some(label) = host_label(host) {
                names.entry(*address).or_insert(label);
            }
        }
        names
    }
}

/// What a `_device-info._tcp` model says a machine is: a storage box (`RackMac`, `Xserve`, the
/// models Samba, Synology and QNAP announce; `TimeCapsule`), else a computer.
fn kind_of_model(model: &str) -> Kind {
    let model = model.to_lowercase();
    let storage = [
        "rackmac",
        "xserve",
        "timecapsule",
        "airport",
        "synology",
        "qnap",
        "nas",
        "truenas",
    ];
    if storage.iter().any(|word| model.contains(word)) {
        Kind::Nas
    } else if model.is_empty() {
        Kind::Unknown
    } else {
        Kind::Computer
    }
}

/// A WS-Discovery probe for devices, as Windows' file explorer sends it.
fn wsd_probe() -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="utf-8"?>"#,
            r#"<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope" "#,
            r#"xmlns:wsa="http://schemas.xmlsoap.org/ws/2004/08/addressing" "#,
            r#"xmlns:wsd="http://schemas.xmlsoap.org/ws/2005/04/discovery" "#,
            r#"xmlns:wsdp="http://schemas.xmlsoap.org/ws/2006/02/devprof">"#,
            r#"<soap:Header><wsa:To>urn:schemas-xmlsoap-org:ws:2005:04:discovery</wsa:To>"#,
            r#"<wsa:Action>http://schemas.xmlsoap.org/ws/2005/04/discovery/Probe</wsa:Action>"#,
            r#"<wsa:MessageID>urn:uuid:{:08x}-0000-4000-8000-000000000000</wsa:MessageID>"#,
            r#"</soap:Header><soap:Body><wsd:Probe><wsd:Types>wsdp:Device</wsd:Types>"#,
            r#"</wsd:Probe></soap:Body></soap:Envelope>"#
        ),
        std::process::id()
    )
}

/// A computer that answered the WS-Discovery probe, and where its metadata is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Responder {
    address: Ipv4Addr,
    /// Its endpoint (`urn:uuid:…`), the `To` of the metadata question.
    endpoint: Option<String>,
    /// The port and the path of its metadata, on its own address.
    metadata: Option<(u16, String)>,
}

/// The texts of the elements named `local` in `xml`, whatever their prefix, entities read.
fn element_texts(xml: &str, local: &str) -> Vec<String> {
    let mut texts = Vec::new();
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('>') else {
            break;
        };
        let tag = &rest[..close];
        rest = &rest[close + 1..];
        let name = tag
            .split(|c: char| c.is_whitespace())
            .next()
            .unwrap_or_default();
        if name.starts_with(['/', '?', '!']) || tag.ends_with('/') {
            continue;
        }
        if name.rsplit(':').next() == Some(local) {
            let end = rest.find('<').unwrap_or(rest.len());
            texts.push(unescape(rest[..end].trim()));
        }
    }
    texts
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The computer a WS-Discovery answer comes from: a Windows computer or a Samba box with wsdd
/// (type `pub:Computer`). Printers, scanners and the other devices are not.
fn wsd_responder(packet: &[u8], from: Ipv4Addr) -> Option<Responder> {
    let text = String::from_utf8_lossy(packet);
    let body = &text[text.find("ProbeMatches")?..];
    let computer = element_texts(body, "Types").iter().any(|types| {
        types
            .split_whitespace()
            .any(|t| t.rsplit(':').next() == Some("Computer"))
    });
    if !computer {
        return None;
    }
    let endpoint = element_texts(body, "Address")
        .into_iter()
        .next()
        .filter(|e| {
            e.len() <= 200
                && e.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '.' | '_' | '/'))
        });
    let metadata = element_texts(body, "XAddrs")
        .iter()
        .flat_map(|x| x.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
        .find_map(|x| metadata_place(&x, from));
    Some(Responder {
        address: from,
        endpoint,
        metadata,
    })
}

/// The port and the path of an `XAddrs` address, when it is plain HTTP on `from` itself: the
/// metadata of another machine is never asked.
fn metadata_place(xaddr: &str, from: Ipv4Addr) -> Option<(u16, String)> {
    let rest = xaddr.strip_prefix("http://")?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (authority, 80),
    };
    if host.parse::<Ipv4Addr>().ok()? != from {
        return None;
    }
    let path = format!("/{path}");
    (path.len() <= 256 && path.chars().all(|c| c.is_ascii_graphic())).then_some((port, path))
}

/// The WS-Transfer `Get` that asks a WS-Discovery computer its metadata.
fn wsd_get_request(responder: &Responder, port: u16, path: &str) -> String {
    let endpoint = responder.endpoint.as_deref().unwrap_or_default();
    let body = format!(
        concat!(
            r#"<?xml version="1.0" encoding="utf-8"?>"#,
            r#"<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope" "#,
            r#"xmlns:wsa="http://schemas.xmlsoap.org/ws/2004/08/addressing">"#,
            r#"<soap:Header><wsa:To>{}</wsa:To>"#,
            r#"<wsa:Action>http://schemas.xmlsoap.org/ws/2004/09/transfer/Get</wsa:Action>"#,
            r#"<wsa:MessageID>urn:uuid:{:08x}-0000-4000-8000-000000000001</wsa:MessageID>"#,
            r#"<wsa:ReplyTo><wsa:Address>"#,
            r#"http://schemas.xmlsoap.org/ws/2004/08/addressing/role/anonymous"#,
            r#"</wsa:Address></wsa:ReplyTo></soap:Header><soap:Body/></soap:Envelope>"#
        ),
        escape(endpoint),
        std::process::id()
    );
    format!(
        "POST {path} HTTP/1.1\r\nHost: {}:{port}\r\nContent-Type: application/soap+xml\r\n\
         Content-Length: {}\r\nConnection: close\r\nUser-Agent: wsd\r\n\r\n{body}",
        responder.address,
        body.len()
    )
}

/// The computer name of WS-Discovery metadata: `<pub:Computer>PC-ADA/Workgroup:…`.
fn computer_name(metadata: &str) -> Option<String> {
    element_texts(metadata, "Computer")
        .into_iter()
        .find_map(|text| {
            let name = text.split('/').next()?.trim().to_owned();
            (!name.is_empty()).then_some(name)
        })
}

/// Asks `responder` its metadata, within `WSD_TIME`, and reads its computer name.
fn wsd_get(responder: &Responder) -> Option<String> {
    let (port, path) = responder.metadata.as_ref()?;
    responder.endpoint.as_ref()?;
    let start = Instant::now();
    let to = SocketAddr::from((responder.address, *port));
    let mut stream = TcpStream::connect_timeout(&to, WSD_TIME).ok()?;
    stream.set_write_timeout(Some(WSD_TIME)).ok()?;
    stream
        .write_all(wsd_get_request(responder, *port, path).as_bytes())
        .ok()?;
    let mut answer = Vec::new();
    let mut buffer = [0u8; 4096];
    let mut reader = stream.take(MAX_RESPONSE);
    loop {
        let left = WSD_TIME.checked_sub(start.elapsed())?;
        reader
            .get_ref()
            .set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .ok()?;
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(size) => answer.extend(&buffer[..size]),
            Err(_) => break,
        }
        // Read far enough: the computer element is opened and closed.
        if answer.windows(9).filter(|w| *w == b"Computer>").count() >= 2 {
            break;
        }
    }
    computer_name(&String::from_utf8_lossy(&answer))
}

/// A NetBIOS node status question (RFC 1002, 4.2.17) for the name `*`, as `nmblookup -A` asks.
fn nbstat_request(id: u16) -> Vec<u8> {
    let mut packet = id.to_be_bytes().to_vec();
    packet.extend([0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    // The name, 16 bytes (`*` then zeros), each byte as two letters.
    packet.push(32);
    let mut name = [0u8; 16];
    name[0] = b'*';
    for byte in name {
        packet.push(b'A' + (byte >> 4));
        packet.push(b'A' + (byte & 0x0F));
    }
    packet.push(0);
    // Type NBSTAT (0x21), class IN.
    packet.extend([0, 0x21, 0, 1]);
    packet
}

/// The machine name of a node status answer: its first unique name of suffix 0x00.
fn nbstat_name(packet: &[u8]) -> Option<String> {
    let answers = u16::from_be_bytes([*packet.get(6)?, *packet.get(7)?]);
    if answers == 0 {
        return None;
    }
    let (_, end) = read_name(packet, 12)?;
    // Type, class, time to live, length, then the count of names.
    if packet.get(end..end + 2)? != [0, 0x21] {
        return None;
    }
    let count = *packet.get(end + 10)? as usize;
    let names = packet.get(end + 11..)?;
    names
        .as_chunks::<18>()
        .0
        .iter()
        .take(count)
        .find_map(|entry| {
            let suffix = entry[15];
            let group = entry[16] & 0x80 != 0;
            if suffix != 0 || group {
                return None;
            }
            let name = String::from_utf8_lossy(&entry[..15]);
            let name = name.trim_end_matches([' ', '\0']).trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
}

/// A server, its name cut to `MAX_NAME` characters and safe to show.
fn server(name: &str, host: &str) -> Server {
    let name: String = crate::pathbar::visible(name)
        .chars()
        .take(MAX_NAME)
        .collect();
    let host: String = host
        .trim_end_matches('.')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
        .take(253)
        .collect();
    Server {
        name,
        host,
        ..Server::default()
    }
}

#[cfg(test)]
mod tests;
