//! Being found and finding: the UDP broadcast of port 1716 and the TCP port links come to.
//!
//! - `Listener::bind`: the first free TCP port from 1716 to 1764, where devices connect
//!   (`link::Link::accept`).
//! - `Announcer`: the UDP socket of port 1716. `announce` sends our hello (id, protocol, TCP
//!   port) to an address: the broadcast address of a network, or one device's address (an mDNS
//!   record, an address typed by the user). `hear` reads the hellos others send, 8 KiB at most a
//!   datagram, ours left out; the daemon then opens a link to the hello's TCP port
//!   (`link::Link::open`).
//!
//! Which networks are announced on is the daemon's choice (ADR 0079), not this module's.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::time::Duration;

use crate::identity::{Hello, MAX_TCP_PORT, MIN_TCP_PORT, UDP_PORT};
use crate::packet::{MAX_IDENTITY_LINE, Packet};

/// The TCP port devices connect to.
#[derive(Debug)]
pub struct Listener {
    pub listener: TcpListener,
    pub port: u16,
}

impl Listener {
    /// The first free port from 1716 to 1764 on every address.
    pub fn bind() -> io::Result<Listener> {
        Listener::bind_on(
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            MIN_TCP_PORT..=MAX_TCP_PORT,
        )
    }

    pub fn bind_on(ip: IpAddr, ports: std::ops::RangeInclusive<u16>) -> io::Result<Listener> {
        let mut last = io::Error::new(io::ErrorKind::AddrInUse, "no free port");
        for port in ports {
            match TcpListener::bind(SocketAddr::new(ip, port)) {
                Ok(listener) => return Ok(Listener { listener, port }),
                Err(error) => last = error,
            }
        }
        Err(last)
    }
}

/// The UDP socket of the hellos.
#[derive(Debug)]
pub struct Announcer {
    socket: UdpSocket,
    own_id: String,
}

impl Announcer {
    /// UDP port 1716 on every address.
    pub fn bind(own_id: &str) -> io::Result<Announcer> {
        Announcer::bind_on(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), UDP_PORT),
            own_id,
        )
    }

    pub fn bind_on(address: SocketAddr, own_id: &str) -> io::Result<Announcer> {
        let socket = UdpSocket::bind(address)?;
        socket.set_broadcast(true)?;
        Ok(Announcer {
            socket,
            own_id: own_id.to_owned(),
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Sends our hello, with our TCP port, to `to`.
    pub fn announce(&self, tcp_port: u16, to: SocketAddr) -> io::Result<()> {
        let line = Hello::broadcast(&self.own_id, tcp_port).to_line();
        self.socket.send_to(&line, to).map(|_| ())
    }

    /// The next hello heard within `wait`, and where from; `None` when nothing came. Datagrams
    /// that are not a hello of protocol 8, and ours, are skipped.
    pub fn hear(&self, wait: Duration) -> io::Result<Option<(Hello, SocketAddr)>> {
        self.socket
            .set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
        let mut buffer = vec![0u8; MAX_IDENTITY_LINE + 1];
        loop {
            let (n, from) = match self.socket.recv_from(&mut buffer) {
                Ok(received) => received,
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            };
            if n > MAX_IDENTITY_LINE {
                continue;
            }
            let line = buffer[..n].trim_ascii_end();
            let Ok(packet) = Packet::parse(line) else {
                continue;
            };
            let Ok(hello) = Hello::from_packet(&packet) else {
                continue;
            };
            if hello.device_id == self.own_id || hello.tcp_port.is_none() {
                continue;
            }
            return Ok(Some((hello, from)));
        }
    }
}
