//! The files that go with a packet (a shared file, a notification's icon, an SMS's picture).
//!
//! The sender listens on a TCP port among 1739 to 1764 (`Offer`), puts it in the packet
//! (`payloadTransferInfo`), and is TLS's server there; the receiver connects to it and is TLS's
//! client (`fetch`): the usual roles, not the link's. Both check the other's certificate against
//! the pinned one: payloads go between paired devices only.
//!
//! Bounded on both sides: one connection, from the device's address only, within
//! `ACCEPT_TIMEOUT`; the receiver takes at most the size the packet announced and the bound the
//! daemon gives, and refuses before connecting when the announced size is above it.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use rustls::{ClientConnection, ServerConnection, StreamOwned};

use crate::cert::Own;
use crate::link::{Error, HANDSHAKE_TIMEOUT, WRITE_TIMEOUT};
use crate::tls::{self, Expected};

pub const MIN_PORT: u16 = 1739;
pub const MAX_PORT: u16 = 1764;

/// How long an offer waits for the device to connect.
pub const ACCEPT_TIMEOUT: Duration = Duration::from_secs(30);

/// A port listening for one device to fetch one file.
#[derive(Debug)]
pub struct Offer {
    listener: TcpListener,
    pub port: u16,
}

impl Offer {
    /// The first free port of the range.
    pub fn listen() -> io::Result<Offer> {
        Offer::listen_on(IpAddr::V4(Ipv4Addr::UNSPECIFIED), MIN_PORT..=MAX_PORT)
    }

    /// The first free port of `ports` on `ip` (the tests: the loopback).
    pub fn listen_on(ip: IpAddr, ports: std::ops::RangeInclusive<u16>) -> io::Result<Offer> {
        let mut last = io::Error::new(io::ErrorKind::AddrInUse, "no free port");
        for port in ports {
            match TcpListener::bind(SocketAddr::new(ip, port)) {
                Ok(listener) => return Ok(Offer { listener, port }),
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    /// Waits for `from` to connect (other addresses are turned away), then sends `size` bytes of
    /// `file` inside TLS. Returns the bytes sent.
    pub fn serve(
        self,
        from: IpAddr,
        own: &Own,
        expected: Expected,
        file: &mut impl Read,
        size: u64,
    ) -> Result<u64, Error> {
        self.listener.set_nonblocking(true)?;
        let deadline = Instant::now() + ACCEPT_TIMEOUT;
        let tcp = loop {
            match self.listener.accept() {
                Ok((tcp, address)) if address.ip() == from => break tcp,
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return Err(Error::Io(io::ErrorKind::TimedOut.into()));
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(error) => return Err(error.into()),
            }
        };
        tcp.set_nonblocking(false)?;
        tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
        tcp.set_write_timeout(Some(WRITE_TIMEOUT))?;
        let connection = ServerConnection::new(tls::server(own, expected)?)?;
        let mut stream = StreamOwned::new(connection, tcp);
        while stream.conn.is_handshaking() {
            stream.conn.complete_io(&mut stream.sock)?;
        }
        let sent = io::copy(&mut file.take(size), &mut stream)?;
        stream.flush()?;
        stream.conn.send_close_notify();
        let _ = stream.flush();
        Ok(sent)
    }
}

/// Fetches a file the device offers at `address`: at most `size` bytes, refused when `size` is
/// above `max`. Returns the bytes written to `sink`, which are `size` when it came whole.
pub fn fetch(
    address: SocketAddr,
    own: &Own,
    expected: Expected,
    size: u64,
    max: u64,
    sink: &mut impl Write,
) -> Result<u64, Error> {
    if size > max {
        return Err(Error::Identity(format!(
            "a file of {size} bytes, above {max}"
        )));
    }
    let tcp = TcpStream::connect_timeout(&address, HANDSHAKE_TIMEOUT)?;
    tcp.set_read_timeout(Some(WRITE_TIMEOUT))?;
    tcp.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let connection = ClientConnection::new(tls::client(own, expected)?, tls::server_name())?;
    let mut stream = StreamOwned::new(connection, tcp);
    let mut received = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    while received < size {
        let want = usize::try_from((size - received).min(buffer.len() as u64)).unwrap_or(0);
        let n = match stream.read(&mut buffer[..want]) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            // Some senders close the socket without TLS's close once the file is sent.
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        };
        sink.write_all(&buffer[..n])?;
        received += n as u64;
    }
    sink.flush()?;
    Ok(received)
}
