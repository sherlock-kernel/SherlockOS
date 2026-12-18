//! A link to one device: TCP, then TLS, then packets.
//!
//! KDE Connect inverts TLS's roles: the device that **opened** the TCP socket says hello in
//! clear and is TLS's **server**; the one that accepted it reads the hello and is TLS's
//! **client**. So:
//!
//! - `Link::open`: we heard a device (its broadcast, its mDNS record, or an address the user
//!   typed), we connect to its TCP port, send `Hello::to`, and serve TLS.
//! - `Link::accept`: a device connected to our TCP port; we read its hello (8 KiB at most, within
//!   `HANDSHAKE_TIMEOUT`), check it is meant for us, and are TLS's client.
//!
//! Either way the certificate must name the device of the hello, and be the pinned one when the
//! device is paired (`tls::Expected`, given by `pinned`). Inside TLS both send their whole
//! identity (`Identity`); its id must be the hello's.
//!
//! Then `send` writes a packet and `receive` waits for one at most the time given, bounded:
//! `MAX_UNPAIRED_LINE` until `set_paired(true)`, `MAX_LINE` after.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use rustls::{ClientConnection, ServerConnection, StreamOwned};

use crate::cert::Own;
use crate::identity::{Hello, Identity};
use crate::packet::{Line, LineReader, MAX_IDENTITY_LINE, MAX_LINE, MAX_UNPAIRED_LINE, Packet};
use crate::tls::{self, Expected};

/// How long connecting, the hello, TLS and the identities may take in all, each step.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a write may block before the link is taken for dead.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(15);

/// Why a link could not be made.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Tls(rustls::Error),
    /// The hello or the identity: what was wrong with it.
    Identity(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(error) => write!(f, "{error}"),
            Error::Tls(error) => write!(f, "TLS: {error}"),
            Error::Identity(why) => write!(f, "identity: {why}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        // rustls reports a refused certificate as an I/O error wrapping its own.
        match error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>())
        {
            Some(tls) => Error::Tls(tls.clone()),
            None => Error::Io(error),
        }
    }
}

impl From<rustls::Error> for Error {
    fn from(error: rustls::Error) -> Self {
        Error::Tls(error)
    }
}

enum Stream {
    Client(Box<StreamOwned<ClientConnection, TcpStream>>),
    Server(Box<StreamOwned<ServerConnection, TcpStream>>),
}

impl Stream {
    fn tcp(&self) -> &TcpStream {
        match self {
            Stream::Client(s) => &s.sock,
            Stream::Server(s) => &s.sock,
        }
    }

    fn peer_certificate(&self) -> Option<Vec<u8>> {
        let certificates = match self {
            Stream::Client(s) => s.conn.peer_certificates(),
            Stream::Server(s) => s.conn.peer_certificates(),
        };
        certificates?.first().map(|c| c.to_vec())
    }

    /// Runs the handshake to its end.
    fn handshake(&mut self) -> io::Result<()> {
        match self {
            Stream::Client(s) => {
                while s.conn.is_handshaking() {
                    s.conn.complete_io(&mut s.sock)?;
                }
            }
            Stream::Server(s) => {
                while s.conn.is_handshaking() {
                    s.conn.complete_io(&mut s.sock)?;
                }
            }
        }
        Ok(())
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Client(s) => s.read(buf),
            Stream::Server(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Client(s) => s.write(buf),
            Stream::Server(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Client(s) => s.flush(),
            Stream::Server(s) => s.flush(),
        }
    }
}

/// What `receive` gave.
#[derive(Debug, PartialEq)]
pub enum Received {
    Packet(Packet),
    /// Nothing within the time given.
    Nothing,
    /// The device closed the link, or broke the protocol (a line too long): the link is over.
    Closed,
    /// A line that is not a packet: skipped, the link goes on.
    Refused,
}

/// One link, up.
pub struct Link {
    stream: Stream,
    lines: LineReader,
    /// The device, as it said inside TLS.
    pub identity: Identity,
    /// The certificate it showed, DER: what a pairing pins.
    pub certificate: Vec<u8>,
    /// Its address.
    pub address: SocketAddr,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link")
            .field("device", &self.identity.device_id)
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl Link {
    /// Connects to a device heard at `address` with id `device_id`.
    pub fn open(
        address: SocketAddr,
        device_id: &str,
        own: &Own,
        ours: &Identity,
        pinned: Option<Vec<u8>>,
    ) -> Result<Link, Error> {
        let mut tcp = TcpStream::connect_timeout(&address, HANDSHAKE_TIMEOUT)?;
        prepare(&tcp)?;
        tcp.write_all(&Hello::to(&ours.device_id, device_id).to_line())?;
        let expected = Expected {
            device_id: device_id.to_owned(),
            pinned,
        };
        let connection = ServerConnection::new(tls::server(own, expected)?)?;
        let stream = Stream::Server(Box::new(StreamOwned::new(connection, tcp)));
        Link::finish(stream, device_id, ours, address)
    }

    /// Takes a socket a device opened to our port.
    pub fn accept(
        mut tcp: TcpStream,
        own: &Own,
        ours: &Identity,
        pinned: impl FnOnce(&str) -> Option<Vec<u8>>,
    ) -> Result<Link, Error> {
        let address = tcp.peer_addr()?;
        prepare(&tcp)?;
        let mut lines = LineReader::new(MAX_IDENTITY_LINE);
        let line = match lines.read_line(&mut tcp)? {
            Line::Line(line) => line,
            Line::Closed => return Err(Error::Identity("closed before its hello".into())),
            Line::TooLong => return Err(Error::Identity("a hello too long".into())),
        };
        // The device waits for TLS's first message: nothing may follow its hello.
        if !lines.take_rest().is_empty() {
            return Err(Error::Identity("bytes after the hello".into()));
        }
        let packet = Packet::parse(&line).map_err(|e| Error::Identity(e.to_string()))?;
        let hello = Hello::from_packet(&packet).map_err(|e| Error::Identity(e.to_string()))?;
        hello
            .check_target(&ours.device_id)
            .map_err(|e| Error::Identity(e.to_string()))?;
        if hello.device_id == ours.device_id {
            return Err(Error::Identity("our own hello".into()));
        }
        let expected = Expected {
            device_id: hello.device_id.clone(),
            pinned: pinned(&hello.device_id),
        };
        let connection = ClientConnection::new(tls::client(own, expected)?, tls::server_name())?;
        let stream = Stream::Client(Box::new(StreamOwned::new(connection, tcp)));
        Link::finish(stream, &hello.device_id, ours, address)
    }

    /// TLS, then the identities.
    fn finish(
        mut stream: Stream,
        device_id: &str,
        ours: &Identity,
        address: SocketAddr,
    ) -> Result<Link, Error> {
        stream.handshake()?;
        let certificate = stream
            .peer_certificate()
            .ok_or_else(|| Error::Identity("no certificate".into()))?;
        stream.write_all(&ours.to_packet().to_line())?;
        stream.flush()?;
        let mut lines = LineReader::new(MAX_IDENTITY_LINE);
        let line = match lines.read_line(&mut stream)? {
            Line::Line(line) => line,
            Line::Closed => return Err(Error::Identity("closed before its identity".into())),
            Line::TooLong => return Err(Error::Identity("an identity too long".into())),
        };
        let packet = Packet::parse(&line).map_err(|e| Error::Identity(e.to_string()))?;
        let identity =
            Identity::from_packet(&packet).map_err(|e| Error::Identity(e.to_string()))?;
        if identity.device_id != device_id {
            return Err(Error::Identity("another id inside TLS".into()));
        }
        lines.set_max(MAX_UNPAIRED_LINE);
        Ok(Link {
            stream,
            lines,
            identity,
            certificate,
            address,
        })
    }

    /// Whether the device is paired: the bound of a packet read follows.
    pub fn set_paired(&mut self, paired: bool) {
        self.lines.set_max(match paired {
            true => MAX_LINE,
            false => MAX_UNPAIRED_LINE,
        });
    }

    pub fn send(&mut self, packet: &Packet) -> io::Result<()> {
        self.stream.write_all(&packet.to_line())?;
        self.stream.flush()
    }

    /// Waits at most `wait` for a packet.
    pub fn receive(&mut self, wait: Duration) -> io::Result<Received> {
        self.stream
            .tcp()
            .set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
        match self.lines.read_line(&mut self.stream) {
            Ok(Line::Line(line)) => Ok(match Packet::parse(&line) {
                Ok(packet) => Received::Packet(packet),
                Err(_) => Received::Refused,
            }),
            Ok(Line::Closed | Line::TooLong) => Ok(Received::Closed),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(Received::Nothing)
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::UnexpectedEof
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::ConnectionAborted
                        | io::ErrorKind::BrokenPipe
                ) =>
            {
                Ok(Received::Closed)
            }
            Err(error) => Err(error),
        }
    }

    /// Closes the link (TLS's close, then the socket).
    pub fn close(mut self) {
        match &mut self.stream {
            Stream::Client(s) => s.conn.send_close_notify(),
            Stream::Server(s) => s.conn.send_close_notify(),
        }
        let _ = self.stream.flush();
        let _ = self.stream.tcp().shutdown(std::net::Shutdown::Both);
    }
}

fn prepare(tcp: &TcpStream) -> io::Result<()> {
    tcp.set_nodelay(true)?;
    tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
    tcp.set_write_timeout(Some(WRITE_TIMEOUT))
}
