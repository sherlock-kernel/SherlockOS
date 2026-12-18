//! A packet of KDE Connect: one JSON object on one line, ended by `\n`.
//!
//! ```json
//! {"id":0,"type":"kdeconnect.ping","body":{"message":"Coucou"}}
//! ```
//!
//! `id` is deprecated (protocol 8): sent as 0, never read; `type` names the plugin; `body` is the
//! plugin's.
//! A packet that carries a file says its size in `payloadSize` and where to fetch it in
//! `payloadTransferInfo` (`{"port":1739}`, `payload`).
//!
//! Everything here comes from the network: a line is read only up to a bound (`LineReader`), a
//! packet that is not an object with a string `type` and an object `body` is refused, and the
//! readers of a body (`Body`) give `None` rather than a wrong type.

use std::io::{self, Read};

use serde_json::{Map, Value};

/// The longest identity read in clear, before TLS: KDE Connect's desktop reads 8 KiB.
pub const MAX_IDENTITY_LINE: usize = 8 * 1024;

/// The longest line read from a device not paired: identities and pairing only (KDE Connect's
/// desktop: 64 KiB).
pub const MAX_UNPAIRED_LINE: usize = 64 * 1024;

/// The longest line read on a paired link, as KDE Connect's desktop and Android application: a
/// phone sends a whole conversation of SMS in one packet (`kdeconnect.sms.messages`), and a
/// longer line ends the link rather than the memory.
pub const MAX_LINE: usize = 32 * 1024 * 1024;

/// The longest string kept from a body by `Body::string`: a notification's text, a message.
pub const MAX_STRING: usize = 64 * 1024;

/// One packet.
#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    pub id: i64,
    pub kind: String,
    pub body: Map<String, Value>,
    /// The size of the file that follows, when there is one (negative: unknown, a stream).
    pub payload_size: Option<i64>,
    /// The port the file is fetched from.
    pub payload_port: Option<u16>,
}

/// Why a line is not a packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    NotJson,
    NotAnObject,
    NoType,
    NoBody,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refused::NotJson => "not JSON",
            Refused::NotAnObject => "not a JSON object",
            Refused::NoType => "no string `type`",
            Refused::NoBody => "no object `body`",
        })
    }
}

impl std::error::Error for Refused {}

impl Packet {
    /// A packet of `kind` with `body`.
    pub fn new(kind: impl Into<String>, body: Map<String, Value>) -> Packet {
        Packet {
            id: 0,
            kind: kind.into(),
            body,
            payload_size: None,
            payload_port: None,
        }
    }

    /// A packet whose body is the JSON object `body` (anything else gives an empty body).
    pub fn with(kind: impl Into<String>, body: Value) -> Packet {
        let body = match body {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        Packet::new(kind, body)
    }

    /// Reads one line (without its `\n`).
    pub fn parse(line: &[u8]) -> Result<Packet, Refused> {
        let value: Value = serde_json::from_slice(line).map_err(|_| Refused::NotJson)?;
        let Value::Object(mut object) = value else {
            return Err(Refused::NotAnObject);
        };
        let kind = match object.remove("type") {
            Some(Value::String(kind)) => kind,
            _ => return Err(Refused::NoType),
        };
        let body = match object.remove("body") {
            Some(Value::Object(body)) => body,
            _ => return Err(Refused::NoBody),
        };
        // An id is a number; some senders wrote it as a string of digits.
        let id = match object.get("id") {
            Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
            Some(Value::String(s)) => s.parse().unwrap_or(0),
            _ => 0,
        };
        let payload_size = object.get("payloadSize").and_then(Value::as_i64);
        let payload_port = object
            .get("payloadTransferInfo")
            .and_then(|info| info.get("port"))
            .and_then(Value::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0);
        Ok(Packet {
            id,
            kind,
            body,
            payload_size,
            payload_port,
        })
    }

    /// The line sent, `\n` included.
    pub fn to_line(&self) -> Vec<u8> {
        let mut object = Map::new();
        object.insert("id".into(), Value::from(self.id));
        object.insert("type".into(), Value::from(self.kind.clone()));
        object.insert("body".into(), Value::Object(self.body.clone()));
        if let Some(size) = self.payload_size {
            object.insert("payloadSize".into(), Value::from(size));
        }
        if let Some(port) = self.payload_port {
            let mut info = Map::new();
            info.insert("port".into(), Value::from(port));
            object.insert("payloadTransferInfo".into(), Value::Object(info));
        }
        let mut line = Value::Object(object).to_string().into_bytes();
        line.push(b'\n');
        line
    }

    /// The readers of the body.
    pub fn body(&self) -> Body<'_> {
        Body(&self.body)
    }
}

/// Reads a body's fields, each of the type asked or `None`.
#[derive(Debug, Clone, Copy)]
pub struct Body<'a>(pub &'a Map<String, Value>);

impl<'a> Body<'a> {
    /// A string, cut to `MAX_STRING` bytes on a character's boundary.
    pub fn string(&self, key: &str) -> Option<&'a str> {
        let s = self.0.get(key)?.as_str()?;
        Some(cut(s, MAX_STRING))
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        self.0.get(key)?.as_bool()
    }

    pub fn i64(&self, key: &str) -> Option<i64> {
        self.0.get(key)?.as_i64()
    }

    /// An array of strings, its other items left out, at most `max` kept.
    pub fn strings(&self, key: &str, max: usize) -> Vec<&'a str> {
        self.0
            .get(key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .take(max)
                    .map(|s| cut(s, MAX_STRING))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn array(&self, key: &str) -> &'a [Value] {
        self.0
            .get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn object(&self, key: &str) -> Option<Body<'a>> {
        self.0.get(key)?.as_object().map(Body)
    }
}

/// `s` cut to at most `max` bytes, on a character's boundary.
pub fn cut(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// What a read of a line gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Line(Vec<u8>),
    /// The other side closed the stream.
    Closed,
    /// A line longer than the bound: the stream cannot be trusted further.
    TooLong,
}

/// Reads lines from a stream, keeping a line begun across reads that time out: a read that
/// gives `WouldBlock` or `TimedOut` returns that error and the next call goes on where it was.
#[derive(Debug)]
pub struct LineReader {
    pending: Vec<u8>,
    max: usize,
}

impl LineReader {
    pub fn new(max: usize) -> LineReader {
        LineReader {
            pending: Vec::new(),
            max,
        }
    }

    /// Changes the bound (an identity's, then a paired link's).
    pub fn set_max(&mut self, max: usize) {
        self.max = max;
    }

    /// The bytes read after the last line, which belong to what follows it.
    pub fn take_rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending)
    }

    /// The next line, without its `\n`; empty lines are skipped.
    pub fn read_line(&mut self, stream: &mut impl Read) -> io::Result<Line> {
        loop {
            if let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
                let mut line: Vec<u8> = self.pending.drain(..=end).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if line.is_empty() {
                    continue;
                }
                if line.len() > self.max {
                    return Ok(Line::TooLong);
                }
                return Ok(Line::Line(line));
            }
            if self.pending.len() > self.max {
                return Ok(Line::TooLong);
            }
            let mut chunk = [0u8; 16 * 1024];
            let n = match stream.read(&mut chunk) {
                Ok(n) => n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if n == 0 {
                return Ok(Line::Closed);
            }
            self.pending.extend_from_slice(&chunk[..n]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_packet_goes_and_comes_back() {
        let mut packet = Packet::with("kdeconnect.ping", json!({"message": "Coucou"}));
        packet.payload_size = Some(12);
        packet.payload_port = Some(1739);
        let line = packet.to_line();
        assert_eq!(line.last(), Some(&b'\n'));
        let back = Packet::parse(&line[..line.len() - 1]).unwrap();
        assert_eq!(back, packet);
    }

    #[test]
    fn a_packet_of_kde_connect_android_is_read() {
        let line = br#"{"id":1734512345678,"type":"kdeconnect.battery","body":{"currentCharge":64,"isCharging":true,"thresholdEvent":0}}"#;
        let packet = Packet::parse(line).unwrap();
        assert_eq!(packet.id, 1734512345678);
        assert_eq!(packet.kind, "kdeconnect.battery");
        assert_eq!(packet.body().i64("currentCharge"), Some(64));
        assert_eq!(packet.body().bool("isCharging"), Some(true));
        assert_eq!(packet.body().string("currentCharge"), None);
    }

    #[test]
    fn what_is_not_a_packet_is_refused() {
        assert_eq!(Packet::parse(b"{"), Err(Refused::NotJson));
        assert_eq!(Packet::parse(b"[1]"), Err(Refused::NotAnObject));
        assert_eq!(Packet::parse(br#"{"body":{}}"#), Err(Refused::NoType));
        assert_eq!(
            Packet::parse(br#"{"type":1,"body":{}}"#),
            Err(Refused::NoType)
        );
        assert_eq!(
            Packet::parse(br#"{"type":"a","body":[]}"#),
            Err(Refused::NoBody)
        );
        let packet = Packet::parse(br#"{"id":"42","type":"a","body":{}}"#).unwrap();
        assert_eq!(packet.id, 42);
        let packet =
            Packet::parse(br#"{"type":"a","body":{},"payloadTransferInfo":{"port":99999}}"#)
                .unwrap();
        assert_eq!(packet.payload_port, None);
    }

    #[test]
    fn long_strings_are_cut_on_a_character() {
        assert_eq!(cut("éé", 3), "é");
        assert_eq!(cut("abc", 10), "abc");
        let body = json!({"text": "é".repeat(MAX_STRING)});
        let packet = Packet::with("a", body);
        assert!(packet.body().string("text").unwrap().len() <= MAX_STRING);
    }

    #[test]
    fn lines_are_read_across_reads_and_bounded() {
        let mut reader = LineReader::new(32);
        let mut input: &[u8] = b"{\"a\":1}\n\n{\"b\":2}\r\n{\"c\"";
        assert_eq!(
            reader.read_line(&mut input).unwrap(),
            Line::Line(b"{\"a\":1}".to_vec())
        );
        assert_eq!(
            reader.read_line(&mut input).unwrap(),
            Line::Line(b"{\"b\":2}".to_vec())
        );
        assert_eq!(reader.read_line(&mut input).unwrap(), Line::Closed);
        let mut long = vec![b'x'; 100];
        long.push(b'\n');
        let mut reader = LineReader::new(32);
        assert_eq!(
            reader.read_line(&mut long.as_slice()).unwrap(),
            Line::TooLong
        );
    }
}
