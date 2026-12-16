//! What the host and the guest say to each other on the guest's port: frames of a kind, a length
//! and their bytes. The guest greets with the magic; the host answers with it and the
//! sandbox's key, then asks for one command; the guest answers with its output and its end. One command per connection.
//!
//! ```text
//! guest → host    "SBX1"
//! host  → guest   "SBX1"  Hello(key)  Spawn(request)  [Stdin | StdinEnd | Resize | Signal]…
//! guest → host    [Stdout | Stderr]…  Exit(status) | Error(text)
//! ```

use std::io::{self, Read, Write};

/// The guest's port in the sandbox, published by Podman on the host's `127.0.0.1` only.
pub const PORT: u16 = 7070;
/// The allow-list proxy's port, on the sandbox's internal network.
pub const PROXY_PORT: u16 = 3128;
/// What opens a connection.
pub const MAGIC: &[u8; 4] = b"SBX1";
/// The largest frame read: an output chunk, a request with its environment.
pub const MAX_FRAME: usize = 1 << 20;
/// The variable that gives the guest its key; never passed on to a command.
pub const KEY_VAR: &str = "SHERLOCKOS_SANDBOX_KEY";
/// Set (to `1`) when the sandbox's mounts must stay as made (lot L-34): a `.git` read only over
/// a writable folder. The agent then drops `CAP_SYS_ADMIN` from its bounding set, for itself
/// and every command: none may unmount it to write beneath.
pub const FIXED_MOUNTS_VAR: &str = "SHERLOCKOS_SANDBOX_FIXED_MOUNTS";

/// The kinds of frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Hello = 1,
    Spawn = 2,
    Stdin = 3,
    StdinEnd = 4,
    Resize = 5,
    Signal = 6,
    Stdout = 11,
    Stderr = 12,
    Exit = 13,
    Error = 14,
}

impl Kind {
    pub fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => Self::Hello,
            2 => Self::Spawn,
            3 => Self::Stdin,
            4 => Self::StdinEnd,
            5 => Self::Resize,
            6 => Self::Signal,
            11 => Self::Stdout,
            12 => Self::Stderr,
            13 => Self::Exit,
            14 => Self::Error,
            _ => return None,
        })
    }
}

/// Writes one frame.
pub fn write_frame(out: &mut impl Write, kind: Kind, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len()).map_err(|_| invalid("frame too long"))?;
    let mut frame = Vec::with_capacity(5 + payload.len());
    frame.push(kind as u8);
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(payload);
    out.write_all(&frame)?;
    out.flush()
}

/// Reads one frame: `None` when the other side closed between two frames.
pub fn read_frame(input: &mut impl Read) -> io::Result<Option<(Kind, Vec<u8>)>> {
    let mut head = [0u8; 5];
    let mut got = 0;
    while got < head.len() {
        match input.read(&mut head[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    let kind = Kind::from_byte(head[0]).ok_or_else(|| invalid("unknown frame"))?;
    let len = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if len > MAX_FRAME {
        return Err(invalid("frame too long"));
    }
    let mut payload = vec![0u8; len];
    input.read_exact(&mut payload)?;
    Ok(Some((kind, payload)))
}

/// A command asked of the guest.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Request {
    /// The program and its arguments; empty for the image's shell.
    pub argv: Vec<String>,
    /// Variables added to the guest's own (the image's).
    pub env: Vec<(String, String)>,
    /// Where it runs; the guest's own folder when `None`.
    pub cwd: Option<String>,
    /// A terminal of that many columns and rows, or pipes.
    pub tty: Option<(u16, u16)>,
}

impl Request {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let (cols, rows) = self.tty.unwrap_or((0, 0));
        out.push(u8::from(self.tty.is_some()));
        out.extend_from_slice(&cols.to_be_bytes());
        out.extend_from_slice(&rows.to_be_bytes());
        put_str(&mut out, self.cwd.as_deref().unwrap_or(""));
        put_len(&mut out, self.argv.len());
        for arg in &self.argv {
            put_str(&mut out, arg);
        }
        put_len(&mut out, self.env.len());
        for (key, value) in &self.env {
            put_str(&mut out, key);
            put_str(&mut out, value);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let mut at = Cursor { bytes, at: 0 };
        let tty = at.take(1)?[0] == 1;
        let cols = u16::from_be_bytes(at.array()?);
        let rows = u16::from_be_bytes(at.array()?);
        let cwd = at.string()?;
        let mut argv = Vec::new();
        for _ in 0..at.len()? {
            argv.push(at.string()?);
        }
        let mut env = Vec::new();
        for _ in 0..at.len()? {
            let key = at.string()?;
            let value = at.string()?;
            if key.is_empty() || key.contains('=') || key.contains('\0') || value.contains('\0') {
                return Err(invalid("bad variable"));
            }
            env.push((key, value));
        }
        if argv.iter().any(|a| a.contains('\0')) || cwd.contains('\0') {
            return Err(invalid("NUL in an argument"));
        }
        Ok(Self {
            argv,
            env,
            cwd: (!cwd.is_empty()).then_some(cwd),
            tty: tty.then_some((cols.max(1), rows.max(1))),
        })
    }
}

/// A terminal's size, as `Resize` carries it.
pub fn encode_size(cols: u16, rows: u16) -> [u8; 4] {
    let [a, b] = cols.to_be_bytes();
    let [c, d] = rows.to_be_bytes();
    [a, b, c, d]
}

pub fn decode_size(bytes: &[u8]) -> Option<(u16, u16)> {
    match bytes {
        [a, b, c, d] => Some((u16::from_be_bytes([*a, *b]), u16::from_be_bytes([*c, *d]))),
        _ => None,
    }
}

/// How a command ended: its code, or the signal that killed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Code(i32),
    Signal(i32),
}

impl Status {
    pub fn encode(self) -> [u8; 4] {
        match self {
            Self::Code(code) => code.max(0).to_be_bytes(),
            Self::Signal(signal) => (-signal.abs()).to_be_bytes(),
        }
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let value = i32::from_be_bytes(bytes.try_into().ok()?);
        Some(match value {
            v if v < 0 => Self::Signal(-v),
            v => Self::Code(v),
        })
    }

    /// The shell's way: the code, or 128 and the signal.
    pub fn code(self) -> i32 {
        match self {
            Self::Code(code) => code,
            Self::Signal(signal) => 128 + signal,
        }
    }
}

fn put_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_be_bytes());
}

fn put_str(out: &mut Vec<u8>, text: &str) {
    put_len(out, text.len());
    out.extend_from_slice(text.as_bytes());
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn take(&mut self, n: usize) -> io::Result<&[u8]> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len());
        let end = end.ok_or_else(|| invalid("short request"))?;
        let part = &self.bytes[self.at..end];
        self.at = end;
        Ok(part)
    }

    fn array<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        self.take(N)?
            .try_into()
            .map_err(|_| invalid("short request"))
    }

    fn len(&mut self) -> io::Result<usize> {
        let len = u32::from_be_bytes(self.array()?) as usize;
        if len > MAX_FRAME {
            return Err(invalid("too long"));
        }
        Ok(len)
    }

    fn string(&mut self) -> io::Result<String> {
        let len = self.len()?;
        String::from_utf8(self.take(len)?.to_vec()).map_err(|_| invalid("not UTF-8"))
    }
}

pub(crate) fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// Compares two keys in a time that does not say where they differ.
pub fn same_key(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_comes_back_as_it_was_sent() {
        let request = Request {
            argv: vec!["sh".into(), "-c".into(), "echo « é »".into()],
            env: vec![("TERM".into(), "xterm-256color".into())],
            cwd: Some("/projet".into()),
            tty: Some((120, 40)),
        };
        assert_eq!(Request::decode(&request.encode()).ok(), Some(request));
        let bare = Request::default();
        assert_eq!(Request::decode(&bare.encode()).ok(), Some(bare));
    }

    #[test]
    fn a_bad_request_is_refused() {
        assert!(Request::decode(&[]).is_err());
        let mut bytes = Request {
            argv: vec!["a".into()],
            ..Request::default()
        }
        .encode();
        bytes.truncate(bytes.len() - 1);
        assert!(Request::decode(&bytes).is_err());
        let nul = Request {
            argv: vec!["a\0b".into()],
            ..Request::default()
        };
        assert!(Request::decode(&nul.encode()).is_err());
        let var = Request {
            env: vec![("A=B".into(), "c".into())],
            ..Request::default()
        };
        assert!(Request::decode(&var.encode()).is_err());
    }

    #[test]
    fn frames_are_read_back_and_bounded() {
        let mut out = Vec::new();
        write_frame(&mut out, Kind::Stdout, b"abc").ok();
        write_frame(&mut out, Kind::Exit, &Status::Code(3).encode()).ok();
        let mut input = out.as_slice();
        assert_eq!(
            read_frame(&mut input).ok().flatten(),
            Some((Kind::Stdout, b"abc".to_vec()))
        );
        let (kind, status) = read_frame(&mut input)
            .ok()
            .flatten()
            .unwrap_or((Kind::Error, vec![]));
        assert_eq!(kind, Kind::Exit);
        assert_eq!(Status::decode(&status), Some(Status::Code(3)));
        assert!(matches!(read_frame(&mut input), Ok(None)));
        let mut huge = vec![Kind::Stdout as u8];
        huge.extend_from_slice(&u32::MAX.to_be_bytes());
        assert!(read_frame(&mut huge.as_slice()).is_err());
        assert!(read_frame(&mut [99u8, 0, 0, 0, 0].as_slice()).is_err());
        assert!(read_frame(&mut [11u8, 0].as_slice()).is_err());
    }

    #[test]
    fn statuses_and_sizes_round_trip() {
        assert_eq!(
            Status::decode(&Status::Signal(9).encode()),
            Some(Status::Signal(9))
        );
        assert_eq!(Status::Signal(9).code(), 137);
        assert_eq!(Status::Code(2).code(), 2);
        assert_eq!(decode_size(&encode_size(80, 24)), Some((80, 24)));
        assert_eq!(decode_size(&[1, 2]), None);
        assert!(same_key(b"abc", b"abc") && !same_key(b"abc", b"abd") && !same_key(b"a", b"ab"));
    }
}
