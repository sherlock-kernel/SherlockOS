//! Receiving: the computer is the server. A sender connects, UKEY2 gives both the same four
//! digits, the sender introduces what it sends, the user accepts or refuses, the files come.
//!
//! Nothing is written before the user accepts; a file is written as a hidden `.part` beside its
//! place and renamed once whole, never over another; what does not come whole is removed.

use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::endpoint::Peer;
use crate::proto::connections::FrameType;
use crate::proto::sharing::{
    self, FileType, PairedKeyEncryptionFrame, PairedKeyResultFrame, PairedKeyStatus, Status,
    TextType,
};
use crate::secure::Role;
use crate::ukey2;
use crate::wire::{self, Connection, Incoming};
use crate::{Error, names};

/// Each step of the handshake is given this long.
pub const STEP: Duration = Duration::from_secs(30);

/// A transfer with nothing for this long has stopped.
pub const SILENCE: Duration = Duration::from_secs(30);

/// At most this many files in one transfer.
pub const MAX_FILES: usize = 1000;

/// A file offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileOffer {
    /// The name, already made safe.
    pub name: String,
    pub size: u64,
    pub mime: String,
    pub kind: FileKind,
    id: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Other,
    Image,
    Video,
    Audio,
    Document,
    App,
    Contact,
}

/// A text offered: a text, a link, an address, a phone number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextOffer {
    pub title: String,
    pub kind: TextKind,
    pub size: u64,
    id: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKind {
    Text,
    Link,
    Address,
    PhoneNumber,
}

/// What a sender offers, with the four digits both screens show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub peer: Peer,
    pub pin: String,
    pub files: Vec<FileOffer>,
    pub texts: Vec<TextOffer>,
    /// The sender signed with the QR code `Receiving::code` (lot AN-15): a phone receives
    /// without asking.
    pub by_code: bool,
}

impl Offer {
    /// The bytes the files take.
    pub fn size(&self) -> u64 {
        self.files
            .iter()
            .map(|f| f.size)
            .fold(0, u64::saturating_add)
    }
}

/// The user's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Accept,
    Reject,
    /// Not enough room on the disk: the sender says so.
    NoRoom,
}

/// What receiving asks of the program that shows it.
pub trait Host {
    /// The offer, to show; then `answer` is asked until it gives one.
    fn offered(&mut self, offer: &Offer);
    /// The user's answer, if given yet; asked every 200 ms.
    fn answer(&mut self) -> Option<Answer>;
    /// Bytes received out of all of them.
    fn progress(&mut self, done: u64, total: u64);
    /// Whether the user stopped the transfer.
    fn cancelled(&mut self) -> bool;
}

/// Where and how.
#[derive(Clone, Debug)]
pub struct Receiving {
    /// The folder files go to.
    pub folder: PathBuf,
    /// The name of a file whose name is nothing once made safe.
    pub fallback_name: String,
    /// How long the user is given to answer.
    pub answer_within: Duration,
    /// The QR code this side scanned (`qr::URL…`), as a phone does; None for a computer.
    pub code: Option<String>,
}

/// What came.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Received {
    pub files: Vec<PathBuf>,
    pub texts: Vec<(TextKind, String)>,
}

/// A text made safe: no control characters but line breaks and tabs.
fn clean_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .filter(|c| !names::is_direction(*c))
        .collect()
}

fn file_kind(kind: Option<i32>) -> FileKind {
    match kind.and_then(|k| FileType::try_from(k).ok()) {
        Some(FileType::Image) => FileKind::Image,
        Some(FileType::Video) => FileKind::Video,
        Some(FileType::Audio) => FileKind::Audio,
        Some(FileType::Document) => FileKind::Document,
        Some(FileType::AndroidApp) => FileKind::App,
        Some(FileType::ContactCard) => FileKind::Contact,
        _ => FileKind::Other,
    }
}

fn text_kind(kind: Option<i32>) -> TextKind {
    match kind.and_then(|k| TextType::try_from(k).ok()) {
        Some(TextType::Url) => TextKind::Link,
        Some(TextType::Address) => TextKind::Address,
        Some(TextType::PhoneNumber) => TextKind::PhoneNumber,
        _ => TextKind::Text,
    }
}

/// Receives on `stream`, a connection a sender opened.
pub fn receive(stream: TcpStream, how: &Receiving, host: &mut dyn Host) -> Result<Received, Error> {
    let mut connection = Connection::new(stream)?;
    let (peer, done) = handshake(&mut connection)?;
    let offer = introduction(&mut connection, peer, &done, how)?;
    host.offered(&offer);
    let answer = wait_for_answer(&mut connection, how, host)?;
    let status = match answer {
        Answer::Accept => Status::Accept,
        Answer::Reject => Status::Reject,
        Answer::NoRoom => Status::NotEnoughSpace,
    };
    respond(&mut connection, status)?;
    if answer != Answer::Accept {
        connection.disconnect();
        return Err(if answer == Answer::NoRoom {
            Error::NoRoom
        } else {
            Error::Declined
        });
    }
    let mut transfer = Transfer::new(&offer, how);
    let result = transfer.run(&mut connection, host);
    match result {
        Ok(()) => {
            connection.disconnect();
            Ok(transfer.received)
        }
        Err(error) => {
            transfer.clean();
            if matches!(error, Error::Cancelled) {
                let _ = connection.send_sharing(&wire::sharing(sharing::FrameType::Cancel, |_| {}));
            }
            connection.disconnect();
            Err(error)
        }
    }
}

/// The connection request, UKEY2, the connection responses: who sends, and the secrets.
fn handshake(connection: &mut Connection) -> Result<(Peer, ukey2::Done), Error> {
    let request = connection.recv_clear(FrameType::ConnectionRequest, STEP)?;
    let peer = request
        .connection_request
        .and_then(|r| r.endpoint_info)
        .and_then(|info| Peer::from_info(&info))
        .unwrap_or(Peer {
            kind: crate::endpoint::Kind::Unknown,
            name: None,
        });
    let client_init = connection.recv_raw(STEP)?;
    let (server, server_init) = match ukey2::Server::new(&client_init) {
        Ok(started) => started,
        Err(refused) => {
            let _ = connection.send_raw(&refused.message());
            return Err(Error::Refused(refused));
        }
    };
    connection.send_raw(&server_init)?;
    let client_finished = connection.recv_raw(STEP)?;
    let done = match server.finish(&client_finished) {
        Ok(done) => done,
        Err(refused) => {
            let _ = connection.send_raw(&refused.message());
            return Err(Error::Refused(refused));
        }
    };
    let response = connection.recv_clear(FrameType::ConnectionResponse, STEP)?;
    let accepted = response
        .connection_response
        .and_then(|r| r.response)
        .is_some_and(|r| r == crate::proto::connections::ResponseStatus::Accept as i32);
    if !accepted {
        return Err(Error::Closed);
    }
    connection.send(&wire::connection_response(true))?;
    connection.secure(&done.next[..], Role::Server);
    Ok((peer, done))
}

/// The paired keys (no contacts here: random, then « unable »), then the introduction.
fn introduction(
    connection: &mut Connection,
    peer: Peer,
    done: &ukey2::Done,
    how: &Receiving,
) -> Result<Offer, Error> {
    send_paired_key(connection, None)?;
    let pin = done.pin();
    let mut by_code = false;
    let deadline = Instant::now() + STEP;
    let mut result_sent = false;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::TimedOut);
        }
        let Some(incoming) = connection.poll(left.min(Duration::from_secs(1)))? else {
            continue;
        };
        let frame = match incoming {
            Incoming::Sharing(frame) => frame,
            Incoming::Cancelled => return Err(Error::Cancelled),
            _ => return Err(Error::Protocol("a payload before the introduction")),
        };
        let v1 = frame.v1.ok_or(Error::Protocol("no v1 frame"))?;
        match v1.r#type.and_then(|t| sharing::FrameType::try_from(t).ok()) {
            Some(sharing::FrameType::PairedKeyEncryption) if !result_sent => {
                result_sent = true;
                let signed = v1
                    .paired_key_encryption
                    .and_then(|frame| frame.qr_code_handshake_data);
                if let (Some(code), Some(signed)) = (&how.code, signed) {
                    by_code = crate::qr::verify(code, &done.auth[..], &signed);
                }
                connection.send_sharing(&wire::sharing(
                    sharing::FrameType::PairedKeyResult,
                    |v1| {
                        v1.paired_key_result = Some(PairedKeyResultFrame {
                            status: Some(PairedKeyStatus::Unable as i32),
                            os_type: None,
                        });
                    },
                ))?;
            }
            Some(sharing::FrameType::Introduction) => {
                let intro = v1.introduction.ok_or(Error::Protocol("no introduction"))?;
                let mut offer = offer_of(connection, intro, peer, pin, how)?;
                offer.by_code = by_code;
                return Ok(offer);
            }
            Some(sharing::FrameType::Cancel) => return Err(Error::PeerCancelled),
            _ => {}
        }
    }
}

/// The paired keys: random, as a device without contacts; `code_signed` is the QR code's
/// signature of a sender whose code the phone scanned (lot AN-15).
pub(crate) fn send_paired_key(
    connection: &mut Connection,
    code_signed: Option<Vec<u8>>,
) -> Result<(), Error> {
    let mut secret_id_hash = vec![0u8; 6];
    let mut signed_data = vec![0u8; 72];
    crate::random(&mut secret_id_hash);
    crate::random(&mut signed_data);
    connection.send_sharing(&wire::sharing(
        sharing::FrameType::PairedKeyEncryption,
        |v1| {
            v1.paired_key_encryption = Some(PairedKeyEncryptionFrame {
                signed_data: Some(signed_data),
                secret_id_hash: Some(secret_id_hash),
                qr_code_handshake_data: code_signed,
                ..PairedKeyEncryptionFrame::default()
            });
        },
    ))
}

fn offer_of(
    connection: &mut Connection,
    intro: sharing::IntroductionFrame,
    peer: Peer,
    pin: String,
    how: &Receiving,
) -> Result<Offer, Error> {
    let mut files = Vec::new();
    for file in intro.file_metadata {
        let (Some(id), Some(size)) = (file.payload_id, file.size) else {
            return Err(Error::Protocol("a file without its id or size"));
        };
        let size = u64::try_from(size).map_err(|_| Error::Protocol("a negative size"))?;
        let mime: String = file
            .mime_type
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_graphic())
            .take(128)
            .collect();
        files.push(FileOffer {
            name: names::file_name(file.name.as_deref().unwrap_or_default(), &how.fallback_name),
            size,
            mime,
            kind: file_kind(file.r#type),
            id,
        });
    }
    let mut texts = Vec::new();
    for text in intro.text_metadata {
        let (Some(id), size) = (text.payload_id, text.size.unwrap_or(0)) else {
            return Err(Error::Protocol("a text without its id"));
        };
        let size = u64::try_from(size).map_err(|_| Error::Protocol("a negative size"))?;
        if size > wire::MAX_BYTES_PAYLOAD as u64 {
            respond(connection, Status::UnsupportedAttachmentType)?;
            connection.disconnect();
            return Err(Error::Unsupported);
        }
        texts.push(TextOffer {
            title: crate::endpoint::clean_name(text.text_title.as_deref().unwrap_or_default()),
            kind: text_kind(text.r#type),
            size,
            id,
        });
    }
    let mut ids: Vec<i64> = files
        .iter()
        .map(|f| f.id)
        .chain(texts.iter().map(|t| t.id))
        .collect();
    ids.sort_unstable();
    let distinct = ids.windows(2).all(|pair| pair[0] != pair[1]);
    if (files.is_empty() && texts.is_empty()) || files.len() > MAX_FILES || !distinct {
        // A Wi-Fi network's password, an application, nothing: not taken.
        respond(connection, Status::UnsupportedAttachmentType)?;
        connection.disconnect();
        return Err(Error::Unsupported);
    }
    connection.expect_texts(texts.iter().map(|t| t.id).collect());
    Ok(Offer {
        peer,
        pin,
        files,
        texts,
        by_code: false,
    })
}

fn respond(connection: &mut Connection, status: Status) -> Result<(), Error> {
    connection.send_sharing(&wire::sharing(sharing::FrameType::Response, |v1| {
        v1.connection_response = Some(sharing::ConnectionResponseFrame {
            status: Some(status as i32),
        });
    }))
}

fn wait_for_answer(
    connection: &mut Connection,
    how: &Receiving,
    host: &mut dyn Host,
) -> Result<Answer, Error> {
    let deadline = Instant::now() + how.answer_within;
    loop {
        if let Some(answer) = host.answer() {
            return Ok(answer);
        }
        if Instant::now() >= deadline {
            respond(connection, Status::TimedOut)?;
            connection.disconnect();
            return Err(Error::TimedOut);
        }
        match connection.poll(Duration::from_millis(200))? {
            None => {}
            Some(Incoming::Cancelled) => return Err(Error::PeerCancelled),
            Some(Incoming::Sharing(frame))
                if frame.v1.as_ref().and_then(|v1| v1.r#type)
                    == Some(sharing::FrameType::Cancel as i32) =>
            {
                return Err(Error::PeerCancelled);
            }
            Some(_) => {}
        }
    }
}

/// The files and texts under way.
struct Transfer {
    folder: PathBuf,
    files: Vec<Coming>,
    texts: Vec<TextOffer>,
    total: u64,
    done: u64,
    received: Received,
}

struct Coming {
    offer: FileOffer,
    part: Option<(PathBuf, File)>,
    written: u64,
    finished: bool,
}

impl Transfer {
    fn new(offer: &Offer, how: &Receiving) -> Self {
        Self {
            folder: how.folder.clone(),
            files: offer
                .files
                .iter()
                .map(|f| Coming {
                    offer: f.clone(),
                    part: None,
                    written: 0,
                    finished: false,
                })
                .collect(),
            texts: offer.texts.clone(),
            total: offer.size(),
            done: 0,
            received: Received::default(),
        }
    }

    fn finished(&self) -> bool {
        self.files.iter().all(|f| f.finished) && self.texts.is_empty()
    }

    fn run(&mut self, connection: &mut Connection, host: &mut dyn Host) -> Result<(), Error> {
        let mut heard = Instant::now();
        host.progress(0, self.total);
        while !self.finished() {
            if host.cancelled() {
                return Err(Error::Cancelled);
            }
            if heard.elapsed() > SILENCE {
                return Err(Error::TimedOut);
            }
            let Some(incoming) = connection.poll(Duration::from_millis(200))? else {
                continue;
            };
            heard = Instant::now();
            match incoming {
                Incoming::File {
                    id,
                    total,
                    offset,
                    body,
                    last,
                } => {
                    self.chunk(id, total, offset, &body, last)?;
                    host.progress(self.done, self.total);
                }
                Incoming::Bytes(id, bytes) => {
                    let place = self
                        .texts
                        .iter()
                        .position(|t| t.id == id)
                        .ok_or(Error::Protocol("a text not offered"))?;
                    let text = self.texts.remove(place);
                    self.received.texts.push((text.kind, clean_text(&bytes)));
                }
                Incoming::Sharing(frame) => {
                    if frame.v1.and_then(|v1| v1.r#type) == Some(sharing::FrameType::Cancel as i32)
                    {
                        return Err(Error::PeerCancelled);
                    }
                }
                Incoming::Cancelled => return Err(Error::PeerCancelled),
            }
        }
        Ok(())
    }

    fn chunk(
        &mut self,
        id: i64,
        total: i64,
        offset: i64,
        body: &[u8],
        last: bool,
    ) -> Result<(), Error> {
        let folder = self.folder.clone();
        let coming = self
            .files
            .iter_mut()
            .find(|f| f.offer.id == id && !f.finished)
            .ok_or(Error::Protocol("a file not offered"))?;
        if u64::try_from(total).ok() != Some(coming.offer.size) {
            return Err(Error::Protocol("a file of another size"));
        }
        if u64::try_from(offset).ok() != Some(coming.written) {
            return Err(Error::Protocol("a chunk out of place"));
        }
        let length = body.len() as u64;
        if coming.written + length > coming.offer.size {
            return Err(Error::Protocol("a file larger than offered"));
        }
        if coming.part.is_none() {
            let part = folder.join(format!(".quick-share-{}-{}.part", std::process::id(), id));
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)?;
            coming.part = Some((part, file));
        }
        if let Some((_, file)) = coming.part.as_mut() {
            file.write_all(body)?;
        }
        coming.written += length;
        self.done = self.done.saturating_add(length);
        if last {
            if coming.written != coming.offer.size {
                return Err(Error::Protocol("a file that ended short"));
            }
            if let Some((part, file)) = coming.part.take() {
                file.sync_all()?;
                drop(file);
                let place = names::free_name(&folder, &coming.offer.name);
                fs::rename(&part, &place)?;
                self.received.files.push(place);
            }
            coming.finished = true;
        }
        Ok(())
    }

    /// Removes what did not come whole.
    fn clean(&mut self) {
        for coming in &mut self.files {
            if let Some((part, file)) = coming.part.take() {
                drop(file);
                let _ = fs::remove_file(&part);
            }
        }
    }
}
