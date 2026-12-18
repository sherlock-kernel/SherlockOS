//! Sending: the computer is the client. It connects to a device that receives (found by its
//! mDNS service), UKEY2 gives both the same four digits, it introduces the files, the user of
//! the device accepts or refuses, the files go in chunks of 512 KiB.

use std::fs::File;
use std::io::Read as _;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::endpoint::Endpoint;
use crate::proto::connections::{ConnectionRequestFrame, FrameType, Medium, ResponseStatus};
use crate::proto::sharing::{
    self, FileMetadata, FileType, IntroductionFrame, PairedKeyResultFrame, PairedKeyStatus, Status,
};
use crate::qr::QrKey;
use crate::receive::{SILENCE, STEP, send_paired_key};
use crate::secure::Role;
use crate::ukey2;
use crate::wire::{self, Connection, Incoming};
use crate::{Error, names};

/// The size of a chunk, as Android's.
pub const CHUNK: usize = 512 * 1024;

/// At most this many files at once.
pub const MAX_FILES: usize = 100;

/// What sending asks of the program that shows it.
pub trait Host {
    /// The four digits, to show while the device's user answers.
    fn pin(&mut self, pin: &str);
    /// The device's user accepted: the files go.
    fn accepted(&mut self);
    /// Bytes sent out of all of them.
    fn progress(&mut self, done: u64, total: u64);
    /// Whether the user stopped.
    fn cancelled(&mut self) -> bool;
}

struct Outgoing {
    path: PathBuf,
    name: String,
    size: u64,
    mime: &'static str,
    id: i64,
}

/// The MIME type a file's extension says, for the device to show its icon.
pub fn mime(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "zip" => "application/zip",
        "apk" => "application/vnd.android.package-archive",
        "vcf" => "text/vcard",
        "odt" => "application/vnd.oasis.opendocument.text",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "application/octet-stream",
    }
}

fn file_type(mime: &str) -> FileType {
    if mime.starts_with("image/") {
        FileType::Image
    } else if mime.starts_with("video/") {
        FileType::Video
    } else if mime.starts_with("audio/") {
        FileType::Audio
    } else if mime == "application/vnd.android.package-archive" {
        FileType::AndroidApp
    } else if mime == "text/vcard" {
        FileType::ContactCard
    } else if mime == "application/pdf" || mime.starts_with("text/") || mime.contains("document") {
        FileType::Document
    } else {
        FileType::Unknown
    }
}

/// Sends `files` (absolute paths of regular files) to the device at `address`.
pub fn send(
    address: SocketAddr,
    own: &Endpoint,
    files: &[PathBuf],
    answer_within: Duration,
    host: &mut dyn Host,
) -> Result<(), Error> {
    send_signed(address, own, files, answer_within, None, host)
}

/// Sends to a device that scanned the QR code of `code` (lot AN-15): the same, signed with the
/// code's key so the phone receives without asking.
pub fn send_signed(
    address: SocketAddr,
    own: &Endpoint,
    files: &[PathBuf],
    answer_within: Duration,
    code: Option<&QrKey>,
    host: &mut dyn Host,
) -> Result<(), Error> {
    let outgoing = prepare(files)?;
    let stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))?;
    let mut connection = Connection::new(stream)?;
    let done = handshake(&mut connection, own)?;
    host.pin(&done.pin());
    let signed = code.and_then(|code| code.sign(&done.auth[..]));
    introduce(&mut connection, &outgoing, signed)?;
    match wait_for_answer(&mut connection, answer_within, host) {
        Ok(()) => {}
        Err(Error::Cancelled) => {
            let _ = connection.send_sharing(&wire::sharing(sharing::FrameType::Cancel, |_| {}));
            connection.disconnect();
            return Err(Error::Cancelled);
        }
        Err(error) => {
            connection.disconnect();
            return Err(error);
        }
    }
    host.accepted();
    let result = transfer(&mut connection, &outgoing, host);
    if matches!(result, Err(Error::Cancelled)) {
        let _ = connection.send_sharing(&wire::sharing(sharing::FrameType::Cancel, |_| {}));
    }
    if result.is_ok() {
        // The receiver says goodbye once it has everything; a few seconds at most.
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match connection.poll(Duration::from_millis(200)) {
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }
    connection.disconnect();
    result
}

fn prepare(files: &[PathBuf]) -> Result<Vec<Outgoing>, Error> {
    if files.is_empty() || files.len() > MAX_FILES {
        return Err(Error::Protocol("no file or too many"));
    }
    files
        .iter()
        .map(|path| {
            if !path.is_absolute() {
                return Err(Error::Protocol("a relative path"));
            }
            let meta = std::fs::metadata(path)?;
            if !meta.is_file() {
                return Err(Error::Protocol("not a file"));
            }
            let given = path
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            Ok(Outgoing {
                path: path.clone(),
                name: names::file_name(&given, "file"),
                size: meta.len(),
                mime: mime(path),
                id: wire::payload_id(),
            })
        })
        .collect()
}

fn handshake(connection: &mut Connection, own: &Endpoint) -> Result<ukey2::Done, Error> {
    connection.send(&wire::offline(FrameType::ConnectionRequest, |v1| {
        v1.connection_request = Some(ConnectionRequestFrame {
            endpoint_id: Some(own.id_text()),
            endpoint_name: Some(own.name.clone()),
            endpoint_info: Some(own.info()),
            mediums: vec![Medium::WifiLan as i32],
            ..ConnectionRequestFrame::default()
        });
    }))?;
    let (client, client_init) = ukey2::Client::new().map_err(Error::Refused)?;
    connection.send_raw(&client_init)?;
    let server_init = connection.recv_raw(STEP)?;
    let (done, client_finished) = match client.finish(&server_init) {
        Ok(finished) => finished,
        Err(refused) => {
            let _ = connection.send_raw(&refused.message());
            return Err(Error::Refused(refused));
        }
    };
    connection.send_raw(&client_finished)?;
    connection.send(&wire::connection_response(true))?;
    let response = connection.recv_clear(FrameType::ConnectionResponse, STEP)?;
    let accepted = response
        .connection_response
        .and_then(|r| r.response)
        .is_some_and(|r| r == ResponseStatus::Accept as i32);
    if !accepted {
        return Err(Error::Declined);
    }
    connection.secure(&done.next[..], Role::Client);
    Ok(done)
}

/// The paired keys, then the introduction once the receiver's result came.
fn introduce(
    connection: &mut Connection,
    outgoing: &[Outgoing],
    signed: Option<Vec<u8>>,
) -> Result<(), Error> {
    send_paired_key(connection, signed)?;
    let deadline = Instant::now() + STEP;
    let (mut got_key, mut got_result) = (false, false);
    while !(got_key && got_result) {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::TimedOut);
        }
        let Some(incoming) = connection.poll(left.min(Duration::from_secs(1)))? else {
            continue;
        };
        let Incoming::Sharing(frame) = incoming else {
            return Err(Error::Protocol("a payload before the introduction"));
        };
        match frame
            .v1
            .and_then(|v1| v1.r#type)
            .and_then(|t| sharing::FrameType::try_from(t).ok())
        {
            Some(sharing::FrameType::PairedKeyEncryption) if !got_key => {
                got_key = true;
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
            Some(sharing::FrameType::PairedKeyResult) => got_result = true,
            Some(sharing::FrameType::Cancel) => return Err(Error::PeerCancelled),
            _ => {}
        }
    }
    connection.send_sharing(&wire::sharing(sharing::FrameType::Introduction, |v1| {
        v1.introduction = Some(IntroductionFrame {
            file_metadata: outgoing
                .iter()
                .map(|file| FileMetadata {
                    name: Some(file.name.clone()),
                    r#type: Some(file_type(file.mime) as i32),
                    payload_id: Some(file.id),
                    size: Some(i64::try_from(file.size).unwrap_or(i64::MAX)),
                    mime_type: Some(file.mime.to_owned()),
                    id: Some(wire::payload_id()),
                })
                .collect(),
            ..IntroductionFrame::default()
        });
    }))
}

fn wait_for_answer(
    connection: &mut Connection,
    answer_within: Duration,
    host: &mut dyn Host,
) -> Result<(), Error> {
    let deadline = Instant::now() + answer_within;
    loop {
        if host.cancelled() {
            return Err(Error::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(Error::TimedOut);
        }
        let Some(incoming) = connection.poll(Duration::from_millis(200))? else {
            continue;
        };
        let Incoming::Sharing(frame) = incoming else {
            if matches!(incoming, Incoming::Cancelled) {
                return Err(Error::PeerCancelled);
            }
            continue;
        };
        let Some(v1) = frame.v1 else { continue };
        match v1.r#type.and_then(|t| sharing::FrameType::try_from(t).ok()) {
            Some(sharing::FrameType::Response) => {
                let status = v1.connection_response.and_then(|r| r.status);
                return match status.and_then(|s| Status::try_from(s).ok()) {
                    Some(Status::Accept) => Ok(()),
                    Some(Status::NotEnoughSpace) => Err(Error::NoRoom),
                    Some(Status::UnsupportedAttachmentType) => Err(Error::Unsupported),
                    Some(Status::TimedOut) => Err(Error::TimedOut),
                    _ => Err(Error::Declined),
                };
            }
            Some(sharing::FrameType::Cancel) => return Err(Error::PeerCancelled),
            _ => {}
        }
    }
}

fn transfer(
    connection: &mut Connection,
    outgoing: &[Outgoing],
    host: &mut dyn Host,
) -> Result<(), Error> {
    let total = outgoing.iter().map(|f| f.size).fold(0, u64::saturating_add);
    let mut done = 0u64;
    let mut heard = Instant::now();
    host.progress(0, total);
    let mut buffer = vec![0u8; CHUNK];
    for file in outgoing {
        let mut input = File::open(&file.path)?;
        let size = i64::try_from(file.size).unwrap_or(i64::MAX);
        let mut offset = 0i64;
        loop {
            if host.cancelled() {
                return Err(Error::Cancelled);
            }
            // What the receiver says meanwhile: keep-alives, a cancel.
            while let Some(incoming) = connection.poll(Duration::ZERO)? {
                heard = Instant::now();
                match incoming {
                    Incoming::Cancelled => return Err(Error::PeerCancelled),
                    Incoming::Sharing(frame)
                        if frame.v1.as_ref().and_then(|v1| v1.r#type)
                            == Some(sharing::FrameType::Cancel as i32) =>
                    {
                        return Err(Error::PeerCancelled);
                    }
                    _ => {}
                }
            }
            if heard.elapsed() > SILENCE * 4 {
                return Err(Error::TimedOut);
            }
            let left = (file.size - offset as u64).min(CHUNK as u64) as usize;
            if left == 0 {
                break;
            }
            input.read_exact(&mut buffer[..left])?;
            connection.send_file_chunk(file.id, size, offset, &buffer[..left], false)?;
            offset += left as i64;
            done += left as u64;
            host.progress(done, total);
        }
        connection.send_file_chunk(file.id, size, offset, &[], true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_typed_by_its_extension() {
        assert_eq!(mime(Path::new("/a/IMG_1.JPG")), "image/jpeg");
        assert_eq!(file_type(mime(Path::new("/a/b.mp4"))), FileType::Video);
        assert_eq!(file_type(mime(Path::new("/a/b.apk"))), FileType::AndroidApp);
        assert_eq!(file_type(mime(Path::new("/a/b.pdf"))), FileType::Document);
        assert_eq!(file_type(mime(Path::new("/a/b"))), FileType::Unknown);
    }

    #[test]
    fn only_absolute_regular_files_are_sent() {
        assert!(prepare(&[]).is_err());
        assert!(prepare(&[PathBuf::from("relative.txt")]).is_err());
        assert!(prepare(&[std::env::temp_dir()]).is_err());
    }
}
