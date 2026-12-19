//! Quick Share both ways on the loopback: the crate's sender against its receiver, and a fake
//! sender written from the protocol's pieces that does what a phone may do wrong. Nothing leaves
//! the computer.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use quick_share::proto::connections::{ConnectionRequestFrame, FrameType, Medium};
use quick_share::proto::sharing::{self, FileMetadata, IntroductionFrame, TextMetadata, TextType};
use quick_share::receive::{Host as ReceiveHost, TextKind};
use quick_share::secure::Role;
use quick_share::send::Host as SendHost;
use quick_share::wire::{self, Connection, Incoming};
use quick_share::{Answer, Endpoint, Error, Kind, Offer, Receiving, ukey2};

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("quick-share-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("folder");
    path
}

fn listing(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("read")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The receiving side's user: answers what it is told, after a moment.
struct Receiver {
    answer: Option<Answer>,
    offer: Arc<Mutex<Option<Offer>>>,
    progress: Vec<(u64, u64)>,
}

impl ReceiveHost for Receiver {
    fn offered(&mut self, offer: &Offer) {
        *self.offer.lock().expect("lock") = Some(offer.clone());
    }
    fn answer(&mut self) -> Option<Answer> {
        self.answer
    }
    fn progress(&mut self, done: u64, total: u64) {
        self.progress.push((done, total));
    }
    fn cancelled(&mut self) -> bool {
        false
    }
}

/// The sending side's user.
#[derive(Default)]
struct Sender {
    pin: Option<String>,
    accepted: bool,
    progress: Vec<(u64, u64)>,
    cancel: bool,
}

impl SendHost for Sender {
    fn pin(&mut self, pin: &str) {
        self.pin = Some(pin.to_owned());
    }
    fn accepted(&mut self) {
        self.accepted = true;
    }
    fn progress(&mut self, done: u64, total: u64) {
        self.progress.push((done, total));
    }
    fn cancelled(&mut self) -> bool {
        self.cancel
    }
}

fn receiving(into: &Path, within: Duration) -> Receiving {
    Receiving {
        folder: into.to_path_buf(),
        fallback_name: "fichier".into(),
        answer_within: within,
        code: None,
    }
}

type Running = (
    std::net::SocketAddr,
    thread::JoinHandle<(Result<quick_share::Received, Error>, Receiver)>,
    Arc<Mutex<Option<Offer>>>,
);

/// Runs a receiver on a port of the loopback; its result and the offer it saw.
fn receiver(into: &Path, answer: Option<Answer>, within: Duration) -> Running {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    let offer = Arc::new(Mutex::new(None));
    let seen = offer.clone();
    let how = receiving(into, within);
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut host = Receiver {
            answer,
            offer: seen,
            progress: Vec::new(),
        };
        let result = quick_share::receive(stream, &how, &mut host);
        (result, host)
    });
    (address, handle, offer)
}

fn phone() -> Endpoint {
    Endpoint::new("Pixel 8", Kind::Phone)
}

#[test]
fn files_go_whole_and_both_sides_show_the_same_code() {
    let from = folder("from");
    let into = folder("into");
    let big: Vec<u8> = (0..1_300_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(from.join("photo.jpg"), &big).expect("write");
    std::fs::write(from.join("vide.txt"), b"").expect("write");
    // A file of the same name is already there: kept, the new one beside it.
    std::fs::write(into.join("photo.jpg"), b"old").expect("write");

    let (address, handle, offer) = receiver(&into, Some(Answer::Accept), Duration::from_secs(10));
    let mut sender = Sender::default();
    let files = [from.join("photo.jpg"), from.join("vide.txt")];
    quick_share::send(
        address,
        &phone(),
        &files,
        Duration::from_secs(10),
        &mut sender,
    )
    .expect("sent");
    let (received, host) = handle.join().expect("receiver");
    let received = received.expect("received");

    let offer = offer.lock().expect("lock").clone().expect("offer");
    assert_eq!(offer.peer.name.as_deref(), Some("Pixel 8"));
    assert_eq!(offer.peer.kind, Kind::Phone);
    assert_eq!(Some(offer.pin.clone()), sender.pin);
    assert_eq!(offer.pin.len(), 4);
    let names: Vec<&str> = offer.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["photo.jpg", "vide.txt"]);
    assert_eq!(offer.files[0].mime, "image/jpeg");
    assert_eq!(offer.size(), big.len() as u64);

    assert!(sender.accepted);
    assert_eq!(
        sender.progress.last(),
        Some(&(big.len() as u64, big.len() as u64))
    );
    assert_eq!(
        host.progress.last(),
        Some(&(big.len() as u64, big.len() as u64))
    );
    assert_eq!(
        received.files,
        [into.join("photo (2).jpg"), into.join("vide.txt")]
    );
    assert_eq!(
        std::fs::read(into.join("photo (2).jpg")).expect("read"),
        big
    );
    assert_eq!(std::fs::read(into.join("photo.jpg")).expect("read"), b"old");
    assert_eq!(std::fs::read(into.join("vide.txt")).expect("read"), b"");
    assert_eq!(listing(&into), ["photo (2).jpg", "photo.jpg", "vide.txt"]);
    let _ = std::fs::remove_dir_all(&from);
    let _ = std::fs::remove_dir_all(&into);
}

#[test]
fn a_refusal_a_full_disk_and_no_answer_reach_the_sender() {
    let from = folder("refused-from");
    std::fs::write(from.join("a.pdf"), b"%PDF").expect("write");
    let files = [from.join("a.pdf")];
    for (answer, within, sent, got) in [
        (Some(Answer::Reject), 10, "declined", "declined"),
        (
            Some(Answer::NoRoom),
            10,
            "not enough room",
            "not enough room",
        ),
        (None, 1, "timed out", "timed out"),
    ] {
        let into = folder("refused-into");
        let (address, handle, _) = receiver(&into, answer, Duration::from_secs(within));
        let mut sender = Sender::default();
        let error = quick_share::send(
            address,
            &phone(),
            &files,
            Duration::from_secs(10),
            &mut sender,
        )
        .expect_err("not sent");
        assert_eq!(error.to_string(), sent);
        let (result, _) = handle.join().expect("receiver");
        assert_eq!(result.expect_err("not received").to_string(), got);
        assert!(!sender.accepted);
        assert!(listing(&into).is_empty(), "nothing written");
        let _ = std::fs::remove_dir_all(&into);
    }
    let _ = std::fs::remove_dir_all(&from);
}

#[test]
fn the_sender_stopping_while_waiting_is_said_to_the_receiver() {
    let from = folder("stop-from");
    let into = folder("stop-into");
    std::fs::write(from.join("a.txt"), b"a").expect("write");
    let (address, handle, _) = receiver(&into, None, Duration::from_secs(20));
    let mut sender = Sender {
        cancel: true,
        ..Sender::default()
    };
    let error = quick_share::send(
        address,
        &phone(),
        &[from.join("a.txt")],
        Duration::from_secs(10),
        &mut sender,
    )
    .expect_err("stopped");
    assert!(matches!(error, Error::Cancelled));
    let (result, _) = handle.join().expect("receiver");
    assert!(matches!(result, Err(Error::PeerCancelled | Error::Closed)));
    assert!(listing(&into).is_empty());
    let _ = std::fs::remove_dir_all(&from);
    let _ = std::fs::remove_dir_all(&into);
}

/// A fake phone written from the protocol's pieces: the handshake, then whatever the test does.
struct FakePhone {
    connection: Connection,
    pin: String,
}

impl FakePhone {
    fn connect(address: std::net::SocketAddr) -> Self {
        let stream = TcpStream::connect(address).expect("connect");
        let mut connection = Connection::new(stream).expect("connection");
        let own = Endpoint::new("Galaxy S24", Kind::Phone);
        connection
            .send(&wire::offline(FrameType::ConnectionRequest, |v1| {
                v1.connection_request = Some(ConnectionRequestFrame {
                    endpoint_id: Some(own.id_text()),
                    endpoint_info: Some(own.info()),
                    mediums: vec![Medium::WifiLan as i32],
                    ..ConnectionRequestFrame::default()
                });
            }))
            .expect("request");
        let (client, init) = ukey2::Client::new().expect("client");
        connection.send_raw(&init).expect("init");
        let server_init = connection
            .recv_raw(Duration::from_secs(5))
            .expect("server init");
        let (done, finished) = client.finish(&server_init).expect("finish");
        connection.send_raw(&finished).expect("finished");
        connection
            .send(&wire::connection_response(true))
            .expect("response");
        connection
            .recv_clear(FrameType::ConnectionResponse, Duration::from_secs(5))
            .expect("their response");
        connection.secure(&done.next[..], Role::Client);
        // The paired keys: theirs answered, ours sent.
        let mut phone = Self {
            connection,
            pin: done.pin(),
        };
        phone.sharing(sharing::FrameType::PairedKeyEncryption, |v1| {
            v1.paired_key_encryption = Some(sharing::PairedKeyEncryptionFrame {
                signed_data: Some(vec![1; 72]),
                secret_id_hash: Some(vec![2; 6]),
                ..Default::default()
            });
        });
        phone.sharing(sharing::FrameType::PairedKeyResult, |v1| {
            v1.paired_key_result = Some(sharing::PairedKeyResultFrame {
                status: Some(sharing::PairedKeyStatus::Unable as i32),
                os_type: None,
            });
        });
        phone
    }

    fn sharing(&mut self, kind: sharing::FrameType, fill: impl FnOnce(&mut sharing::V1Frame)) {
        self.connection
            .send_sharing(&wire::sharing(kind, fill))
            .expect("sharing frame");
    }

    fn introduce(&mut self, intro: IntroductionFrame) {
        self.sharing(sharing::FrameType::Introduction, |v1| {
            v1.introduction = Some(intro);
        });
    }

    /// Waits for the receiver's answer.
    fn answer(&mut self) -> Option<i32> {
        for _ in 0..100 {
            match self.connection.poll(Duration::from_millis(100)) {
                Ok(Some(Incoming::Sharing(frame))) => {
                    let v1 = frame.v1.expect("v1");
                    if v1.r#type == Some(sharing::FrameType::Response as i32) {
                        return v1.connection_response.and_then(|r| r.status);
                    }
                }
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }
}

#[test]
fn texts_and_links_come_as_text_and_a_file_longer_than_offered_is_removed() {
    let into = folder("texts");
    let (address, handle, offer) = receiver(&into, Some(Answer::Accept), Duration::from_secs(10));
    let mut phone = FakePhone::connect(address);
    let link = b"https://example.org/\x07page";
    phone.introduce(IntroductionFrame {
        text_metadata: vec![TextMetadata {
            text_title: Some("example.org".into()),
            r#type: Some(TextType::Url as i32),
            payload_id: Some(77),
            size: Some(link.len() as i64),
            id: Some(1),
        }],
        ..IntroductionFrame::default()
    });
    assert_eq!(phone.answer(), Some(sharing::Status::Accept as i32));
    phone.connection.send_bytes(77, link).expect("text");
    let (result, _) = handle.join().expect("receiver");
    let received = result.expect("received");
    assert_eq!(
        received.texts,
        [(TextKind::Link, "https://example.org/page".to_owned())]
    );
    let seen = offer.lock().expect("lock").clone().expect("offer");
    assert_eq!(seen.peer.name.as_deref(), Some("Galaxy S24"));
    assert_eq!(seen.pin, phone.pin);

    // A file whose chunks go past its size: refused, nothing left behind.
    let (address, handle, _) = receiver(&into, Some(Answer::Accept), Duration::from_secs(10));
    let mut phone = FakePhone::connect(address);
    phone.introduce(IntroductionFrame {
        file_metadata: vec![FileMetadata {
            name: Some("../../.profile".into()),
            payload_id: Some(5),
            size: Some(4),
            ..FileMetadata::default()
        }],
        ..IntroductionFrame::default()
    });
    assert_eq!(phone.answer(), Some(sharing::Status::Accept as i32));
    phone
        .connection
        .send_file_chunk(5, 4, 0, b"abc", false)
        .expect("chunk");
    phone
        .connection
        .send_file_chunk(5, 4, 3, b"defgh", false)
        .expect("chunk");
    let (result, _) = handle.join().expect("receiver");
    assert!(matches!(result, Err(Error::Protocol(_))), "{result:?}");
    assert!(listing(&into).is_empty(), "{:?}", listing(&into));

    // A file not offered, then one that ends short: refused too.
    for (id, chunks) in [
        (9i64, vec![(0i64, &b"abcd"[..], false)]),
        (5, vec![(0, &b"ab"[..], false), (2, &b""[..], true)]),
    ] {
        let (address, handle, _) = receiver(&into, Some(Answer::Accept), Duration::from_secs(10));
        let mut phone = FakePhone::connect(address);
        phone.introduce(IntroductionFrame {
            file_metadata: vec![FileMetadata {
                name: Some("a.bin".into()),
                payload_id: Some(5),
                size: Some(4),
                ..FileMetadata::default()
            }],
            ..IntroductionFrame::default()
        });
        assert_eq!(phone.answer(), Some(sharing::Status::Accept as i32));
        for (offset, body, last) in chunks {
            phone
                .connection
                .send_file_chunk(id, 4, offset, body, last)
                .expect("chunk");
        }
        let (result, _) = handle.join().expect("receiver");
        assert!(matches!(result, Err(Error::Protocol(_))), "{result:?}");
        assert!(listing(&into).is_empty());
    }
    let _ = std::fs::remove_dir_all(&into);
}

#[test]
fn a_wifi_password_alone_is_not_taken_and_garbage_ends_the_connection() {
    let into = folder("unsupported");
    let (address, handle, offer) = receiver(&into, Some(Answer::Accept), Duration::from_secs(10));
    let mut phone = FakePhone::connect(address);
    phone.introduce(IntroductionFrame {
        wifi_credentials_metadata: vec![vec![0x0a, 0x04, b'h', b'o', b'm', b'e']],
        ..IntroductionFrame::default()
    });
    assert_eq!(
        phone.answer(),
        Some(sharing::Status::UnsupportedAttachmentType as i32)
    );
    let (result, _) = handle.join().expect("receiver");
    assert!(matches!(result, Err(Error::Unsupported)));
    assert!(offer.lock().expect("lock").is_none(), "never shown");

    // A frame announced at 5 MiB: refused at once.
    let (address, handle, _) = receiver(&into, Some(Answer::Accept), Duration::from_secs(10));
    let mut stream = TcpStream::connect(address).expect("connect");
    std::io::Write::write_all(&mut stream, &(5u32 * 1024 * 1024).to_be_bytes()).expect("write");
    let (result, _) = handle.join().expect("receiver");
    assert!(result.is_err());

    // A client init without P-256: the alert, then the end.
    let (address, handle, _) = receiver(&into, Some(Answer::Accept), Duration::from_secs(10));
    let stream = TcpStream::connect(address).expect("connect");
    let mut connection = Connection::new(stream).expect("connection");
    connection
        .send(&wire::offline(FrameType::ConnectionRequest, |_| {}))
        .expect("request");
    connection.send_raw(b"\x08\x02\x12\x00").expect("init");
    let alert = connection.recv_raw(Duration::from_secs(5)).expect("alert");
    assert_eq!(alert.first(), Some(&0x08));
    let (result, _) = handle.join().expect("receiver");
    assert!(matches!(result, Err(Error::Refused(_))));
    let _ = std::fs::remove_dir_all(&into);
}

/// Lot AN-15: a sender that shows a QR code signs with its key; the phone that scanned it sees
/// it, one that scanned another code does not.
#[test]
fn a_sender_by_qr_code_is_recognized_by_the_phone_that_scanned_it() {
    for scanned_this_one in [true, false] {
        let from = folder("qr-from");
        let into = folder("qr-into");
        std::fs::write(from.join("a.txt"), b"bonjour").expect("write");
        let code = quick_share::QrKey::new().expect("a code");
        let other = quick_share::QrKey::new().expect("another code");
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let offer = Arc::new(Mutex::new(None));
        let seen = offer.clone();
        let mut how = receiving(&into, Duration::from_secs(10));
        how.code = Some(if scanned_this_one {
            code.url()
        } else {
            other.url()
        });
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let mut host = Receiver {
                answer: Some(Answer::Accept),
                offer: seen,
                progress: Vec::new(),
            };
            quick_share::receive(stream, &how, &mut host)
        });
        let mut sender = Sender::default();
        quick_share::send_signed(
            address,
            &Endpoint::new("Ordinateur", Kind::Laptop),
            &[from.join("a.txt")],
            Duration::from_secs(10),
            Some(&code),
            &mut sender,
        )
        .expect("sent");
        handle.join().expect("the phone").expect("received");
        let by_code = offer
            .lock()
            .expect("offer")
            .as_ref()
            .expect("offered")
            .by_code;
        assert_eq!(by_code, scanned_this_one);
    }
}
