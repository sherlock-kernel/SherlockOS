//! The host's side of the guest's port: one command per connection, its output read as it
//! comes or gathered with its code.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use crate::wire::{self, Kind, Request, Status};

/// How long the guest has to accept and answer the opening.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The input of `run`, in frames the guest takes (`wire::MAX_FRAME` at most).
const INPUT_CHUNK: usize = 64 * 1024;

/// What the guest sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    Exit(Status),
    /// The guest could not start the command, or refused the key.
    Error(String),
    /// The connection closed without an end: the sandbox stopped.
    Closed,
}

/// A command running in a sandbox.
pub struct Session {
    stream: TcpStream,
}

/// The writing half of a session, for another thread: the input, the terminal's size, a signal.
pub struct Input {
    stream: TcpStream,
}

impl Session {
    /// Opens the connection, says the key, and asks for the command.
    pub fn open(addr: SocketAddr, key: &[u8], request: &Request) -> io::Result<Self> {
        let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
        stream.set_nodelay(true)?;
        // The guest's greeting first: the way to it is open once it is read.
        stream.set_read_timeout(Some(CONNECT_TIMEOUT))?;
        let mut greeting = [0u8; 4];
        stream.read_exact(&mut greeting)?;
        if &greeting != wire::MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "not a sandbox's guest",
            ));
        }
        stream.set_read_timeout(None)?;
        let asked = stream
            .write_all(wire::MAGIC)
            .and_then(|()| wire::write_frame(&mut stream, Kind::Hello, key))
            .and_then(|()| wire::write_frame(&mut stream, Kind::Spawn, &request.encode()));
        let mut session = Self { stream };
        match asked {
            Ok(()) => Ok(session),
            Err(e) => Err(session.refusal_or(e)),
        }
    }

    /// The guest's refusal when a write was cut short by its close: it says why (the key, the
    /// command) before closing, and a close with the rest of the request unread is a reset, the
    /// write's broken pipe. Any other error, or no refusal to read, is `error` itself.
    fn refusal_or(&mut self, error: io::Error) -> io::Error {
        if !cut_short(&error) {
            return error;
        }
        // What the guest sent before its close is still there to read, at once.
        let _ = self.set_timeout(Some(CONNECT_TIMEOUT));
        match self.next_event() {
            Ok(Event::Error(text)) => io::Error::other(text),
            _ => error,
        }
    }

    pub fn input(&self) -> io::Result<Input> {
        Ok(Input {
            stream: self.stream.try_clone()?,
        })
    }

    /// Bounds the wait of `next_event`: past it, `next_event` fails with `WouldBlock` or `TimedOut`.
    pub fn set_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.stream.set_read_timeout(timeout)
    }

    /// The next thing the guest sent.
    pub fn next_event(&mut self) -> io::Result<Event> {
        Ok(match wire::read_frame(&mut self.stream)? {
            None => Event::Closed,
            Some((Kind::Stdout, data)) => Event::Stdout(data),
            Some((Kind::Stderr, data)) => Event::Stderr(data),
            Some((Kind::Exit, status)) => match Status::decode(&status) {
                Some(status) => Event::Exit(status),
                None => Event::Closed,
            },
            Some((Kind::Error, text)) => Event::Error(String::from_utf8_lossy(&text).into_owned()),
            Some(_) => Event::Closed,
        })
    }
}

impl Input {
    pub fn write(&mut self, data: &[u8]) -> io::Result<()> {
        wire::write_frame(&mut self.stream, Kind::Stdin, data)
    }

    pub fn end(&mut self) -> io::Result<()> {
        wire::write_frame(&mut self.stream, Kind::StdinEnd, &[])
    }

    pub fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()> {
        wire::write_frame(
            &mut self.stream,
            Kind::Resize,
            &wire::encode_size(cols, rows),
        )
    }

    pub fn signal(&mut self, signal: i32) -> io::Result<()> {
        wire::write_frame(&mut self.stream, Kind::Signal, &signal.to_be_bytes())
    }
}

/// A command's output gathered, each stream bounded, and how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// `None` when it did not end in time and was killed, or the sandbox stopped.
    pub status: Option<Status>,
    pub timed_out: bool,
    /// Bytes read past the bound and dropped.
    pub dropped: usize,
}

/// Runs a command with pipes, gives it `input` then its end, and gathers what it prints:
/// `limit` bytes of each stream at most, `timeout` at most, then it is killed.
pub fn run(
    addr: SocketAddr,
    key: &[u8],
    request: &Request,
    input: &[u8],
    limit: usize,
    timeout: Duration,
) -> io::Result<Output> {
    let deadline = Instant::now() + timeout;
    let mut session = Session::open(addr, key, request)?;
    let mut writer = session.input()?;
    let mut output = Output {
        stdout: Vec::new(),
        stderr: Vec::new(),
        status: None,
        timed_out: false,
        dropped: 0,
    };
    // The input is written within the time too.
    let left = deadline.saturating_duration_since(Instant::now());
    writer
        .stream
        .set_write_timeout(Some(left.max(Duration::from_millis(1))))?;
    // A command may stop reading its input and end, or the guest refuse it: what the guest said
    // is read all the same, the broken write given only when it said nothing.
    let mut broken = None;
    if let Err(e) = input
        .chunks(INPUT_CHUNK)
        .try_for_each(|chunk| writer.write(chunk))
        .and_then(|()| writer.end())
    {
        if matches!(
            e.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        ) {
            // A frame may be cut: no signal after it. The connection closed, the guest hangs
            // the command up, then kills it.
            output.timed_out = true;
            return Ok(output);
        }
        if !cut_short(&e) {
            return Err(e);
        }
        broken = Some(e);
    }
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            output.timed_out = true;
            let _ = writer.signal(libc::SIGKILL);
            return Ok(output);
        }
        session.set_timeout(Some(left))?;
        match session.next_event() {
            Ok(Event::Stdout(data)) => keep(&mut output.stdout, &data, limit, &mut output.dropped),
            Ok(Event::Stderr(data)) => keep(&mut output.stderr, &data, limit, &mut output.dropped),
            Ok(Event::Exit(status)) => {
                output.status = Some(status);
                return Ok(output);
            }
            Ok(Event::Error(text)) => return Err(io::Error::other(text)),
            Ok(Event::Closed) => return broken.map_or(Ok(output), Err),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                output.timed_out = true;
                let _ = writer.signal(libc::SIGKILL);
                return Ok(output);
            }
            Err(e) => return Err(broken.unwrap_or(e)),
        }
    }
}

/// A write that failed because the guest closed: its answer may still be read.
fn cut_short(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset
    )
}

fn keep(into: &mut Vec<u8>, data: &[u8], limit: usize, dropped: &mut usize) {
    let room = limit.saturating_sub(into.len());
    let take = room.min(data.len());
    into.extend_from_slice(&data[..take]);
    *dropped += data.len() - take;
}
