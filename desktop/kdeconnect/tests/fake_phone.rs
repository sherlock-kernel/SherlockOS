//! The library against a fake phone written here, apart from it, after the protocol's
//! documentation (`kdeconnect-meta/protocol.md`) and KDE Connect's Android application: a P-384
//! key signed with SHA-384, TLS 1.2 only (the application pins `TLSv1.2`), any certificate taken
//! on first use. Everything on the loopback: no Wi-Fi, no Bluetooth.

// The fake phone's helpers panic like the tests that call them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use kdeconnect::link::Error;
use kdeconnect::pair::{self, Message, Outcome};
use kdeconnect::tls::Expected;
use kdeconnect::{DeviceType, Identity, Link, Own, Packet, Received};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, SignatureScheme};
use serde_json::json;

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The fake phone's certificate: its id as common name, unless told otherwise.
struct Phone {
    id: String,
    certificate: Vec<u8>,
    key: Vec<u8>,
}

impl Phone {
    fn new() -> Phone {
        Phone::named(&kdeconnect::identity::new_device_id(), None)
    }

    /// A phone whose certificate names `common_name` rather than its id.
    fn named(id: &str, common_name: Option<&str>) -> Phone {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P384_SHA384).unwrap();
        let mut params = rcgen::CertificateParams::default();
        let mut name = rcgen::DistinguishedName::new();
        name.push(rcgen::DnType::CommonName, common_name.unwrap_or(id));
        name.push(rcgen::DnType::OrganizationName, "KDE");
        name.push(rcgen::DnType::OrganizationalUnitName, "KDE Connect");
        params.distinguished_name = name;
        let certificate = params.self_signed(&key).unwrap();
        Phone {
            id: id.to_owned(),
            certificate: certificate.der().to_vec(),
            key: key.serialize_der(),
        }
    }

    fn chain(&self) -> Vec<CertificateDer<'static>> {
        vec![CertificateDer::from(self.certificate.clone())]
    }

    fn key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone()))
    }

    fn identity(&self) -> Packet {
        Packet::with(
            "kdeconnect.identity",
            json!({
                "deviceId": self.id,
                "protocolVersion": 8,
                "deviceName": "Galaxy S24",
                "deviceType": "phone",
                "incomingCapabilities": ["kdeconnect.ping", "kdeconnect.pair"],
                "outgoingCapabilities": ["kdeconnect.ping", "kdeconnect.battery"],
            }),
        )
    }

    fn provider() -> Arc<rustls::crypto::CryptoProvider> {
        Arc::new(rustls::crypto::aws_lc_rs::default_provider())
    }

    /// The phone as TLS's client (it accepted our TCP socket).
    fn client(&self, tcp: TcpStream) -> rustls::StreamOwned<rustls::ClientConnection, TcpStream> {
        let config = rustls::ClientConfig::builder_with_provider(Phone::provider())
            .with_protocol_versions(&[&rustls::version::TLS12])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(TakeAny(Phone::provider())))
            .with_client_auth_cert(self.chain(), self.key())
            .unwrap();
        let name = ServerName::try_from("phone").unwrap();
        let connection = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
        rustls::StreamOwned::new(connection, tcp)
    }

    /// The phone as TLS's server (it opened the TCP socket).
    fn server(&self, tcp: TcpStream) -> rustls::StreamOwned<rustls::ServerConnection, TcpStream> {
        let config = rustls::ServerConfig::builder_with_provider(Phone::provider())
            .with_protocol_versions(&[&rustls::version::TLS12])
            .unwrap()
            .with_client_cert_verifier(Arc::new(TakeAny(Phone::provider())))
            .with_single_cert(self.chain(), self.key())
            .unwrap();
        let connection = rustls::ServerConnection::new(Arc::new(config)).unwrap();
        rustls::StreamOwned::new(connection, tcp)
    }
}

/// Trust on first use, as the application does for a device not paired.
#[derive(Debug)]
struct TakeAny(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for TakeAny {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

impl ClientCertVerifier for TakeAny {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// The computer: its certificate and identity.
fn computer() -> (Own, Identity) {
    let id = kdeconnect::identity::new_device_id();
    let own = Own::generate(&id).unwrap();
    let identity = Identity {
        device_id: id,
        device_name: "sherlock".into(),
        device_type: DeviceType::Laptop,
        incoming: vec!["kdeconnect.ping".into(), "kdeconnect.battery".into()],
        outgoing: vec!["kdeconnect.ping".into()],
    };
    (own, identity)
}

/// Reads one line of a stream (the fake phone's reads, unbounded: it is ours).
fn line(stream: &mut impl Read) -> Packet {
    let mut bytes = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        stream.read_exact(&mut byte).unwrap();
        if byte[0] == b'\n' {
            return Packet::parse(&bytes).unwrap();
        }
        bytes.push(byte[0]);
    }
}

fn listener() -> TcpListener {
    TcpListener::bind((LOOPBACK, 0)).unwrap()
}

/// The phone's side of a link it opened.
type PhoneServer = rustls::StreamOwned<rustls::ServerConnection, TcpStream>;

/// The phone heard our broadcast and connects to us: it says hello in clear, then is TLS's
/// server; we read the hello and are TLS's client.
fn phone_connects(
    phone: &Phone,
    hello: Packet,
    pinned: Option<Vec<u8>>,
) -> (Result<Link, Error>, thread::JoinHandle<Option<PhoneServer>>) {
    let (own, ours) = computer();
    let listener = listener();
    let address = listener.local_addr().unwrap();
    let phone_certificate = phone.certificate.clone();
    let phone_id = phone.id.clone();
    let phone_key = phone.key.clone();
    let side = thread::spawn(move || {
        let phone = Phone {
            id: phone_id,
            certificate: phone_certificate,
            key: phone_key,
        };
        let mut tcp = TcpStream::connect(address).unwrap();
        tcp.write_all(&hello.to_line()).unwrap();
        let mut tls = phone.server(tcp);
        tls.write_all(&phone.identity().to_line()).ok()?;
        tls.flush().ok()?;
        let identity = Identity::from_packet(&line(&mut tls)).unwrap();
        assert_eq!(identity.device_name, "sherlock");
        Some(tls)
    });
    let (tcp, _) = listener.accept().unwrap();
    let link = Link::accept(tcp, &own, &ours, move |_| pinned);
    (link, side)
}

fn hello_from(phone: &Phone) -> Packet {
    Packet::with(
        "kdeconnect.identity",
        json!({"deviceId": phone.id, "protocolVersion": 8}),
    )
}

#[test]
fn a_phone_that_connects_is_linked_over_tls_1_2() {
    let phone = Phone::new();
    let (link, side) = phone_connects(&phone, hello_from(&phone), None);
    let mut link = link.unwrap();
    assert_eq!(link.identity.device_id, phone.id);
    assert_eq!(link.identity.device_name, "Galaxy S24");
    assert!(link.identity.sends("kdeconnect.battery"));
    assert_eq!(link.certificate, phone.certificate);
    let mut tls = side.join().unwrap().unwrap();
    assert_eq!(
        tls.conn.protocol_version(),
        Some(rustls::ProtocolVersion::TLSv1_2)
    );
    // Packets both ways.
    let battery = Packet::with(
        "kdeconnect.battery",
        json!({"currentCharge": 64, "isCharging": true}),
    );
    tls.write_all(&battery.to_line()).unwrap();
    tls.flush().unwrap();
    assert_eq!(
        link.receive(Duration::from_secs(5)).unwrap(),
        Received::Packet(battery)
    );
    assert_eq!(
        link.receive(Duration::from_millis(20)).unwrap(),
        Received::Nothing
    );
    link.send(&Packet::with("kdeconnect.ping", json!({})))
        .unwrap();
    assert_eq!(line(&mut tls).kind, "kdeconnect.ping");
    // A line that is no packet is skipped; the phone leaving ends the link.
    tls.write_all(b"not json\n").unwrap();
    tls.flush().unwrap();
    assert_eq!(
        link.receive(Duration::from_secs(5)).unwrap(),
        Received::Refused
    );
    tls.conn.send_close_notify();
    tls.flush().unwrap();
    drop(tls);
    assert_eq!(
        link.receive(Duration::from_secs(5)).unwrap(),
        Received::Closed
    );
}

#[test]
fn we_connect_to_a_phone_we_heard_and_pair_with_it() {
    let phone = Phone::new();
    let phone_id = phone.id.clone();
    let phone_certificate = phone.certificate.clone();
    let (own, ours) = computer();
    let our_certificate = own.certificate().to_vec();
    let listener = listener();
    let address = listener.local_addr().unwrap();
    let our_id = ours.device_id.clone();
    let side = thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        // Our hello, in clear, names the phone as its target and says nothing else.
        let mut reader = BufReader::new(tcp.try_clone().unwrap());
        let mut hello = String::new();
        reader.read_line(&mut hello).unwrap();
        let hello = Packet::parse(hello.trim_end().as_bytes()).unwrap();
        assert_eq!(hello.body().string("deviceId"), Some(our_id.as_str()));
        assert_eq!(
            hello.body().string("targetDeviceId"),
            Some(phone.id.as_str())
        );
        assert_eq!(hello.body().string("deviceName"), None, "no name in clear");
        tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut tls = phone.client(tcp);
        tls.write_all(&phone.identity().to_line()).unwrap();
        tls.flush().unwrap();
        let identity = line(&mut tls);
        assert_eq!(identity.body().string("deviceName"), Some("sherlock"));
        // The phone asks to pair, with its clock.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let request = Packet::with("kdeconnect.pair", json!({"pair": true, "timestamp": now}));
        tls.write_all(&request.to_line()).unwrap();
        tls.flush().unwrap();
        let answer = line(&mut tls);
        assert_eq!(answer.kind, "kdeconnect.pair");
        assert_eq!(answer.body().bool("pair"), Some(true));
        assert_eq!(answer.body().i64("timestamp"), None);
        i64::try_from(now).unwrap()
    });
    let mut link = Link::open(address, &phone_id, &own, &ours, None).unwrap();
    assert_eq!(link.identity.device_id, phone_id);
    assert_eq!(link.certificate, phone_certificate);
    let Received::Packet(packet) = link.receive(Duration::from_secs(5)).unwrap() else {
        panic!("no pairing request");
    };
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let clock = i64::try_from(clock).unwrap();
    let mut pairing = kdeconnect::Pairing::new(false);
    let message = Message::from_packet(&packet).unwrap();
    let Outcome::Ask(timestamp) = pairing.receive(message, Instant::now(), clock) else {
        panic!("not asked");
    };
    // Both screens show the same key.
    let ours_key = kdeconnect::der::fields(&our_certificate).unwrap();
    let theirs = kdeconnect::der::fields(&link.certificate).unwrap();
    let shown = pair::verification_key(ours_key.public_key, theirs.public_key, timestamp);
    assert_eq!(
        shown,
        pair::verification_key(theirs.public_key, ours_key.public_key, timestamp)
    );
    assert_eq!(shown.len(), 8);
    let Outcome::PairedSending(answer) = pairing.accept() else {
        panic!("not paired");
    };
    link.send(&answer.to_packet()).unwrap();
    link.set_paired(true);
    assert_eq!(side.join().unwrap(), timestamp);
}

#[test]
fn a_paired_phone_must_show_its_pinned_certificate() {
    let phone = Phone::new();
    let other = Phone::new();
    let (link, side) = phone_connects(&phone, hello_from(&phone), Some(other.certificate));
    assert!(matches!(link, Err(Error::Tls(_))), "{link:?}");
    assert!(side.join().unwrap().is_none());
    let (link, side) = phone_connects(&phone, hello_from(&phone), Some(phone.certificate.clone()));
    assert!(link.is_ok());
    drop(side.join());
}

#[test]
fn a_certificate_must_name_the_phone() {
    let id = kdeconnect::identity::new_device_id();
    let impostor = Phone::named(&id, Some(&kdeconnect::identity::new_device_id()));
    let (link, side) = phone_connects(&impostor, hello_from(&impostor), None);
    assert!(matches!(link, Err(Error::Tls(_))), "{link:?}");
    drop(side.join());
}

#[test]
fn hellos_for_another_computer_or_protocol_are_refused() {
    let phone = Phone::new();
    let elsewhere = Packet::with(
        "kdeconnect.identity",
        json!({
            "deviceId": phone.id,
            "protocolVersion": 8,
            "targetDeviceId": kdeconnect::identity::new_device_id(),
        }),
    );
    let (link, side) = phone_connects(&phone, elsewhere, None);
    assert!(matches!(link, Err(Error::Identity(_))), "{link:?}");
    drop(side.join());
    let old = Packet::with(
        "kdeconnect.identity",
        json!({"deviceId": phone.id, "protocolVersion": 7, "deviceName": "Old"}),
    );
    let (link, side) = phone_connects(&phone, old, None);
    assert!(matches!(link, Err(Error::Identity(_))), "{link:?}");
    drop(side.join());
}

#[test]
fn a_hello_too_long_is_refused_without_waiting() {
    let (own, ours) = computer();
    let listener = listener();
    let address = listener.local_addr().unwrap();
    let side = thread::spawn(move || {
        let mut tcp = TcpStream::connect(address).unwrap();
        let _ = tcp.write_all(&vec![b'x'; 64 * 1024]);
    });
    let (tcp, _) = listener.accept().unwrap();
    let link = Link::accept(tcp, &own, &ours, |_| None);
    assert!(matches!(link, Err(Error::Identity(_))), "{link:?}");
    side.join().unwrap();
}

#[test]
fn an_unpaired_phone_cannot_send_a_long_packet() {
    let phone = Phone::new();
    let (link, side) = phone_connects(&phone, hello_from(&phone), None);
    let mut link = link.unwrap();
    let mut tls = side.join().unwrap().unwrap();
    let long = Packet::with("kdeconnect.ping", json!({"message": "x".repeat(70 * 1024)}));
    tls.write_all(&long.to_line()).unwrap();
    tls.flush().unwrap();
    assert_eq!(
        link.receive(Duration::from_secs(5)).unwrap(),
        Received::Closed
    );
}

#[test]
fn a_file_goes_to_a_paired_device_within_its_bound() {
    let (own, ours) = computer();
    let (phone_own, phone_identity) = computer();
    let file: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    // We offer, the phone fetches.
    let offer = kdeconnect::payload::Offer::listen_on(LOOPBACK, 40_000..=40_200).unwrap();
    let port = offer.port;
    let phone_pin = Expected {
        device_id: ours.device_id.clone(),
        pinned: Some(own.certificate().to_vec()),
    };
    let phone_certificate = phone_own.certificate().to_vec();
    let fetching = thread::spawn(move || {
        let mut received = Vec::new();
        let n = kdeconnect::payload::fetch(
            SocketAddr::new(LOOPBACK, port),
            &phone_own,
            phone_pin,
            300_000,
            1 << 20,
            &mut received,
        )
        .unwrap();
        (n, received)
    });
    let expected = Expected {
        device_id: phone_identity.device_id.clone(),
        pinned: Some(phone_certificate.clone()),
    };
    let sent = offer
        .serve(
            LOOPBACK,
            &own,
            expected,
            &mut file.as_slice(),
            file.len() as u64,
        )
        .unwrap();
    assert_eq!(sent, 300_000);
    let (n, received) = fetching.join().unwrap();
    assert_eq!(n, 300_000);
    assert_eq!(received, file);
    // Above the bound: refused before connecting.
    let refused = kdeconnect::payload::fetch(
        SocketAddr::new(LOOPBACK, 9),
        &own,
        Expected {
            device_id: phone_identity.device_id.clone(),
            pinned: Some(phone_certificate),
        },
        2 << 20,
        1 << 20,
        &mut Vec::new(),
    );
    assert!(matches!(refused, Err(Error::Identity(_))));
}

#[test]
fn hellos_are_heard_on_udp_and_ours_skipped() {
    let ours = kdeconnect::discovery::Announcer::bind_on(
        SocketAddr::new(LOOPBACK, 0),
        &kdeconnect::identity::new_device_id(),
    )
    .unwrap();
    let phone_id = kdeconnect::identity::new_device_id();
    let phone =
        kdeconnect::discovery::Announcer::bind_on(SocketAddr::new(LOOPBACK, 0), &phone_id).unwrap();
    let to_us = ours.local_addr().unwrap();
    // Our own hello, sent to ourselves, is not heard.
    ours.announce(1716, to_us).unwrap();
    phone.announce(1720, to_us).unwrap();
    let (hello, from) = ours.hear(Duration::from_secs(5)).unwrap().unwrap();
    assert_eq!(hello.device_id, phone_id);
    assert_eq!(hello.tcp_port, Some(1720));
    assert_eq!(from, phone.local_addr().unwrap());
    assert_eq!(ours.hear(Duration::from_millis(20)).unwrap(), None);
}
