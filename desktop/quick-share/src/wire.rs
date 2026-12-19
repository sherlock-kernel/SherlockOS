//! One Quick Share connection on TCP: frames with their length, read by a thread of their own,
//! in clear until UKEY2 is done and in `SecureMessage`s after; the keep-alives answered and sent;
//! the bytes payloads put back together.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use prost::Message as _;

use crate::Error;
use crate::proto::connections::{
    ConnectionResponseFrame, DisconnectionFrame, FrameType, KeepAliveFrame, LAST_CHUNK,
    OfflineFrame, OsInfo, OsType, PacketType, PayloadChunk, PayloadHeader, PayloadTransferFrame,
    PayloadType, ResponseStatus, V1Frame, Version,
};
use crate::proto::sharing;
use crate::secure::{Channel, Role};

/// A frame larger than this is refused (NearDrop's bound; Android's chunks are 512 KiB).
pub const MAX_FRAME: usize = 5 * 1024 * 1024;

/// A bytes payload (a frame of Quick Share, a text) larger than this is refused.
pub const MAX_BYTES_PAYLOAD: usize = 1024 * 1024;

/// How often a keep-alive goes when nothing else did, as Android does.
pub const KEEP_ALIVE: Duration = Duration::from_secs(10);

/// Writes a frame: its length on four bytes, big-endian, then its bytes.
pub fn write_frame(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|length| (*length as usize) < MAX_FRAME)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    let mut framed = Vec::with_capacity(bytes.len() + 4);
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(bytes);
    out.write_all(&framed)?;
    out.flush()
}

/// Reads a frame; a length of `MAX_FRAME` or more is an error.
pub fn read_frame(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut length = [0u8; 4];
    input.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length >= MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut bytes = vec![0u8; length];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// An offline frame of the kind given, its version set.
pub fn offline(kind: FrameType, fill: impl FnOnce(&mut V1Frame)) -> OfflineFrame {
    let mut v1 = V1Frame {
        r#type: Some(kind as i32),
        ..V1Frame::default()
    };
    fill(&mut v1);
    OfflineFrame {
        version: Some(Version::V1 as i32),
        v1: Some(v1),
    }
}

/// The connection response both sides send in clear once UKEY2 is done.
pub fn connection_response(accept: bool) -> OfflineFrame {
    offline(FrameType::ConnectionResponse, |v1| {
        v1.connection_response = Some(ConnectionResponseFrame {
            status: Some(0),
            response: Some(if accept {
                ResponseStatus::Accept
            } else {
                ResponseStatus::Reject
            } as i32),
            os_info: Some(OsInfo {
                r#type: Some(OsType::Linux as i32),
            }),
            ..ConnectionResponseFrame::default()
        });
    })
}

/// A frame of Quick Share of the kind given, its version set.
pub fn sharing(
    kind: sharing::FrameType,
    fill: impl FnOnce(&mut sharing::V1Frame),
) -> sharing::Frame {
    let mut v1 = sharing::V1Frame {
        r#type: Some(kind as i32),
        ..sharing::V1Frame::default()
    };
    fill(&mut v1);
    sharing::Frame {
        version: Some(sharing::Version::V1 as i32),
        v1: Some(v1),
    }
}

/// A random payload id, positive.
pub fn payload_id() -> i64 {
    let mut bytes = [0u8; 8];
    crate::random(&mut bytes);
    i64::from_be_bytes(bytes) & i64::MAX
}

/// What the connection gives the protocol above it.
#[derive(Debug)]
pub enum Incoming {
    /// A frame of Quick Share, from a bytes payload.
    Sharing(Box<sharing::Frame>),
    /// A bytes payload that is not one (a text's): its id and bytes.
    Bytes(i64, Vec<u8>),
    /// A chunk of a file.
    File {
        id: i64,
        total: i64,
        offset: i64,
        body: Vec<u8>,
        last: bool,
    },
    /// The peer cancelled a payload, or said it goes.
    Cancelled,
}

/// One connection.
pub struct Connection {
    stream: TcpStream,
    frames: mpsc::Receiver<io::Result<Vec<u8>>>,
    channel: Option<Channel>,
    last_sent: Instant,
    keep_alives: u32,
    /// Bytes payloads under way, by id; `text_ids` are given back as `Bytes`.
    bytes: HashMap<i64, Vec<u8>>,
    text_ids: Vec<i64>,
}

impl Connection {
    pub fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nodelay(true)?;
        let mut reader = stream.try_clone()?;
        // Four frames ahead at most: the sender waits while the disk does.
        let (sender, frames) = mpsc::sync_channel(4);
        std::thread::Builder::new()
            .name("quick-share-read".into())
            .spawn(move || {
                loop {
                    let frame = read_frame(&mut reader);
                    let end = frame.is_err();
                    if sender.send(frame).is_err() || end {
                        break;
                    }
                }
            })?;
        Ok(Self {
            stream,
            frames,
            channel: None,
            last_sent: Instant::now(),
            keep_alives: 0,
            bytes: HashMap::new(),
            text_ids: Vec::new(),
        })
    }

    /// From now on every frame is a `SecureMessage`.
    pub fn secure(&mut self, next: &[u8], role: Role) {
        self.channel = Some(Channel::new(next, role));
    }

    /// The ids of the bytes payloads that are texts, not frames.
    pub fn expect_texts(&mut self, ids: Vec<i64>) {
        self.text_ids = ids;
    }

    pub fn send_raw(&mut self, bytes: &[u8]) -> Result<(), Error> {
        write_frame(&mut self.stream, bytes)?;
        self.last_sent = Instant::now();
        Ok(())
    }

    pub fn send(&mut self, frame: &OfflineFrame) -> Result<(), Error> {
        let bytes = frame.encode_to_vec();
        let bytes = match self.channel.as_mut() {
            Some(channel) => channel.seal(&bytes),
            None => bytes,
        };
        self.send_raw(&bytes)
    }

    /// A payload transfer frame, as data.
    fn send_payload(&mut self, header: PayloadHeader, chunk: PayloadChunk) -> Result<(), Error> {
        self.send(&offline(FrameType::PayloadTransfer, |v1| {
            v1.payload_transfer = Some(PayloadTransferFrame {
                packet_type: Some(PacketType::Data as i32),
                payload_header: Some(header),
                payload_chunk: Some(chunk),
                control_message: None,
            });
        }))
    }

    /// Bytes as a payload: the whole in one chunk, then an empty last chunk, as Android does.
    pub fn send_bytes(&mut self, id: i64, data: &[u8]) -> Result<(), Error> {
        let total = i64::try_from(data.len()).unwrap_or(i64::MAX);
        let header = PayloadHeader {
            id: Some(id),
            r#type: Some(PayloadType::Bytes as i32),
            total_size: Some(total),
            is_sensitive: Some(false),
            file_name: None,
        };
        self.send_payload(
            header.clone(),
            PayloadChunk {
                flags: Some(0),
                offset: Some(0),
                body: Some(data.to_vec()),
            },
        )?;
        self.send_payload(
            header,
            PayloadChunk {
                flags: Some(LAST_CHUNK),
                offset: Some(total),
                body: None,
            },
        )
    }

    /// A chunk of a file; `body` empty and `last` for its end.
    pub fn send_file_chunk(
        &mut self,
        id: i64,
        total: i64,
        offset: i64,
        body: &[u8],
        last: bool,
    ) -> Result<(), Error> {
        self.send_payload(
            PayloadHeader {
                id: Some(id),
                r#type: Some(PayloadType::File as i32),
                total_size: Some(total),
                is_sensitive: Some(false),
                file_name: None,
            },
            PayloadChunk {
                flags: Some(if last { LAST_CHUNK } else { 0 }),
                offset: Some(offset),
                body: (!last).then(|| body.to_vec()),
            },
        )
    }

    pub fn send_sharing(&mut self, frame: &sharing::Frame) -> Result<(), Error> {
        self.send_bytes(payload_id(), &frame.encode_to_vec())
    }

    /// Says goodbye; errors do not matter any more.
    pub fn disconnect(&mut self) {
        let _ = self.send(&offline(FrameType::Disconnection, |v1| {
            v1.disconnection = Some(DisconnectionFrame::default());
        }));
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    /// The next frame as it came, within `wait`; None when none came.
    fn next_raw(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, Error> {
        match self.frames.recv_timeout(wait) {
            Ok(Ok(frame)) => Ok(Some(frame)),
            Ok(Err(error)) if error.kind() == io::ErrorKind::UnexpectedEof => Err(Error::Closed),
            Ok(Err(error)) => Err(Error::Io(error)),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(Error::Closed),
        }
    }

    /// A frame in clear (before the secure channel), within `wait`.
    pub fn recv_raw(&mut self, wait: Duration) -> Result<Vec<u8>, Error> {
        self.next_raw(wait)?.ok_or(Error::TimedOut)
    }

    /// An offline frame in clear, of the kind expected.
    pub fn recv_clear(&mut self, kind: FrameType, wait: Duration) -> Result<V1Frame, Error> {
        let raw = self.recv_raw(wait)?;
        let frame = OfflineFrame::decode(&raw[..]).map_err(|_| Error::Protocol("not a frame"))?;
        let v1 = frame.v1.ok_or(Error::Protocol("no v1 frame"))?;
        if v1.r#type != Some(kind as i32) {
            return Err(Error::Protocol("unexpected frame"));
        }
        Ok(v1)
    }

    /// Sends a keep-alive when nothing went for `KEEP_ALIVE`.
    pub fn keep_alive(&mut self) -> Result<(), Error> {
        if self.last_sent.elapsed() >= KEEP_ALIVE {
            self.keep_alives = self.keep_alives.wrapping_add(1);
            let seq = self.keep_alives;
            self.send(&offline(FrameType::KeepAlive, |v1| {
                v1.keep_alive = Some(KeepAliveFrame {
                    ack: Some(false),
                    seq_num: Some(seq),
                });
            }))?;
        }
        Ok(())
    }

    /// What comes next on the secure channel within `wait`: keep-alives answered, the rest of
    /// Nearby Connections' frames passed over, bytes payloads put back together. None when
    /// nothing whole came.
    pub fn poll(&mut self, wait: Duration) -> Result<Option<Incoming>, Error> {
        self.keep_alive()?;
        let Some(raw) = self.next_raw(wait)? else {
            return Ok(None);
        };
        let channel = self.channel.as_mut().ok_or(Error::Protocol("not secure"))?;
        let bytes = channel.open(&raw).map_err(Error::Broken)?;
        let frame = OfflineFrame::decode(&bytes[..]).map_err(|_| Error::Protocol("not a frame"))?;
        let v1 = frame.v1.ok_or(Error::Protocol("no v1 frame"))?;
        match v1.r#type.and_then(|t| FrameType::try_from(t).ok()) {
            Some(FrameType::KeepAlive) => {
                if v1.keep_alive.and_then(|k| k.ack) != Some(true) {
                    self.send(&offline(FrameType::KeepAlive, |v1| {
                        v1.keep_alive = Some(KeepAliveFrame {
                            ack: Some(true),
                            seq_num: None,
                        });
                    }))?;
                }
                Ok(None)
            }
            Some(FrameType::Disconnection) => Err(Error::Closed),
            Some(FrameType::PayloadTransfer) => {
                let transfer = v1.payload_transfer.ok_or(Error::Protocol("no payload"))?;
                self.payload(transfer)
            }
            // A bandwidth upgrade and the rest: Wi-Fi LAN only, nothing else is taken.
            _ => Ok(None),
        }
    }

    fn payload(&mut self, transfer: PayloadTransferFrame) -> Result<Option<Incoming>, Error> {
        if transfer.packet_type == Some(PacketType::Control as i32) {
            return Ok(Some(Incoming::Cancelled));
        }
        if transfer.packet_type != Some(PacketType::Data as i32) {
            return Ok(None);
        }
        let header = transfer
            .payload_header
            .ok_or(Error::Protocol("no header"))?;
        let chunk = transfer.payload_chunk.ok_or(Error::Protocol("no chunk"))?;
        let id = header.id.ok_or(Error::Protocol("no payload id"))?;
        let offset = chunk.offset.unwrap_or(0);
        let last = chunk.flags.unwrap_or(0) & LAST_CHUNK != 0;
        let body = chunk.body.unwrap_or_default();
        match header.r#type.and_then(|t| PayloadType::try_from(t).ok()) {
            Some(PayloadType::File) => Ok(Some(Incoming::File {
                id,
                total: header.total_size.unwrap_or(-1),
                offset,
                body,
                last,
            })),
            Some(PayloadType::Bytes) => {
                if !self.bytes.contains_key(&id) && self.bytes.len() >= 16 {
                    return Err(Error::Protocol("too many payloads"));
                }
                let buffer = self.bytes.entry(id).or_default();
                if usize::try_from(offset).ok() != Some(buffer.len()) {
                    return Err(Error::Protocol("a chunk out of place"));
                }
                if buffer.len() + body.len() > MAX_BYTES_PAYLOAD {
                    return Err(Error::Protocol("bytes payload too large"));
                }
                buffer.extend_from_slice(&body);
                if !last {
                    return Ok(None);
                }
                let whole = self.bytes.remove(&id).unwrap_or_default();
                if self.text_ids.contains(&id) {
                    return Ok(Some(Incoming::Bytes(id, whole)));
                }
                let frame = sharing::Frame::decode(&whole[..])
                    .map_err(|_| Error::Protocol("not a sharing frame"))?;
                Ok(Some(Incoming::Sharing(Box::new(frame))))
            }
            _ => Err(Error::Protocol("a payload of an unknown type")),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // The reading thread ends with the socket.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_carry_their_length_and_a_large_one_is_refused() {
        let mut out = Vec::new();
        write_frame(&mut out, b"hello").expect("write");
        assert_eq!(&out[..4], &[0, 0, 0, 5]);
        assert_eq!(read_frame(&mut &out[..]).expect("read"), b"hello");
        let huge = (MAX_FRAME as u32).to_be_bytes();
        assert!(read_frame(&mut &huge[..]).is_err());
        assert!(read_frame(&mut &[0, 0, 0, 9, 1][..]).is_err());
    }
}
