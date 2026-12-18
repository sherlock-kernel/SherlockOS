//! The identity packets (`kdeconnect.identity`), protocol 8:
//!
//! - **`Hello`**, in clear: in the UDP broadcast (`deviceId`, `protocolVersion`, `tcpPort`) and
//!   on the TCP socket before TLS (`deviceId`, `protocolVersion`, `targetDeviceId`,
//!   `targetProtocolVersion`). It says which certificate to expect, nothing more.
//! - **`Identity`**, inside TLS: the device's id and protocol again (they must not change), its
//!   name, its type and the packets it receives and sends. Only this one is shown.
//!
//! A device id is 32 to 38 characters among `[A-Za-z0-9_-]` and is the common name of the
//! device's certificate (`tls`); ours is a random UUID without its dashes. A device name loses the
//! characters KDE Connect refuses (`"',;:.!?()[]<>`), control and direction characters, and is cut
//! to 32 characters: it is shown on the desktop, always between « ».
//!
//! Protocol 7 is refused, as KDE Connect's desktop refuses it since 26.12: it sent the whole
//! identity in clear, and paired without a timestamp.

use serde_json::{Map, Value, json};

use crate::packet::{Body, Packet};

pub const KIND: &str = "kdeconnect.identity";

/// The protocol spoken and the only one accepted.
pub const PROTOCOL_VERSION: i64 = 8;

/// The UDP port of the broadcasts.
pub const UDP_PORT: u16 = 1716;
/// The TCP ports a device listens on: the first free from 1716. A port announced outside them
/// is not connected to, as KDE Connect does (`Hello::tcp_port` is the announced one; the daemon
/// checks it against these, the tests' loopback against theirs).
pub const MIN_TCP_PORT: u16 = 1716;
pub const MAX_TCP_PORT: u16 = 1764;

/// The longest device name kept.
pub const MAX_NAME: usize = 32;
/// The most capabilities kept from each list.
pub const MAX_CAPABILITIES: usize = 64;

/// What kind of device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceType {
    Desktop,
    Laptop,
    Phone,
    Tablet,
    Tv,
}

impl DeviceType {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceType::Desktop => "desktop",
            DeviceType::Laptop => "laptop",
            DeviceType::Phone => "phone",
            DeviceType::Tablet => "tablet",
            DeviceType::Tv => "tv",
        }
    }

    /// An unknown type is a phone: what the desktop pairs with.
    pub fn parse(s: &str) -> DeviceType {
        match s {
            "desktop" => DeviceType::Desktop,
            "laptop" => DeviceType::Laptop,
            "tablet" => DeviceType::Tablet,
            "tv" => DeviceType::Tv,
            _ => DeviceType::Phone,
        }
    }
}

/// Why an identity is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    NotIdentity,
    DeviceId,
    Name,
    Protocol(i64),
    /// A hello meant for another device than this one.
    Target,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Invalid::NotIdentity => f.write_str("not an identity packet"),
            Invalid::DeviceId => f.write_str("invalid device id"),
            Invalid::Name => f.write_str("invalid device name"),
            Invalid::Protocol(v) => write!(f, "protocol {v} not spoken"),
            Invalid::Target => f.write_str("meant for another device"),
        }
    }
}

impl std::error::Error for Invalid {}

/// Whether `id` is a device id: 32 to 38 of `[A-Za-z0-9_-]`.
pub fn valid_device_id(id: &str) -> bool {
    (32..=38).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A new device id for this computer: a random UUID without its dashes, 32 characters.
pub fn new_device_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// The name as shown: the refused characters removed, at most `MAX_NAME` characters, trimmed.
pub fn clean_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| !"\"',;:.!?()[]<>".contains(*c))
        .filter(|c| !c.is_control())
        .filter(|c| {
            !matches!(
                *c,
                '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{feff}'
            )
        })
        .take(MAX_NAME)
        .collect();
    kept.trim().to_owned()
}

fn device_id(body: Body<'_>) -> Result<String, Invalid> {
    let id = body.string("deviceId").ok_or(Invalid::DeviceId)?;
    if !valid_device_id(id) {
        return Err(Invalid::DeviceId);
    }
    Ok(id.to_owned())
}

fn protocol(body: Body<'_>) -> Result<i64, Invalid> {
    match body.i64("protocolVersion") {
        Some(PROTOCOL_VERSION) => Ok(PROTOCOL_VERSION),
        other => Err(Invalid::Protocol(other.unwrap_or(0))),
    }
}

/// The identity in clear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    pub device_id: String,
    /// The TCP port it says it listens on (a broadcast's).
    pub tcp_port: Option<u16>,
    /// The device this hello is meant for (on a TCP socket).
    pub target: Option<String>,
}

impl Hello {
    pub fn from_packet(packet: &Packet) -> Result<Hello, Invalid> {
        if packet.kind != KIND {
            return Err(Invalid::NotIdentity);
        }
        let body = packet.body();
        let device_id = device_id(body)?;
        protocol(body)?;
        let tcp_port = body
            .i64("tcpPort")
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0);
        Ok(Hello {
            device_id,
            tcp_port,
            target: body.string("targetDeviceId").map(str::to_owned),
        })
    }

    /// Checks a hello received on a TCP socket is meant for `own_id`. One without a target is
    /// let through: the device was asked by a broadcast, which named no one.
    pub fn check_target(&self, own_id: &str) -> Result<(), Invalid> {
        match &self.target {
            Some(target) if target != own_id => Err(Invalid::Target),
            _ => Ok(()),
        }
    }

    /// The broadcast: our id, our protocol, our TCP port.
    pub fn broadcast(own_id: &str, tcp_port: u16) -> Packet {
        Packet::with(
            KIND,
            json!({
                "deviceId": own_id,
                "protocolVersion": PROTOCOL_VERSION,
                "tcpPort": tcp_port,
            }),
        )
    }

    /// What is sent in clear on a TCP socket we opened to `target`.
    pub fn to(own_id: &str, target: &str) -> Packet {
        Packet::with(
            KIND,
            json!({
                "deviceId": own_id,
                "protocolVersion": PROTOCOL_VERSION,
                "targetDeviceId": target,
                "targetProtocolVersion": PROTOCOL_VERSION,
            }),
        )
    }
}

/// A device's identity, as it says it inside TLS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub device_id: String,
    pub device_name: String,
    pub device_type: DeviceType,
    pub incoming: Vec<String>,
    pub outgoing: Vec<String>,
}

impl Identity {
    pub fn from_packet(packet: &Packet) -> Result<Identity, Invalid> {
        if packet.kind != KIND {
            return Err(Invalid::NotIdentity);
        }
        let body = packet.body();
        let device_id = device_id(body)?;
        protocol(body)?;
        let device_name = clean_name(body.string("deviceName").unwrap_or_default());
        if device_name.is_empty() {
            return Err(Invalid::Name);
        }
        Ok(Identity {
            device_id,
            device_name,
            device_type: DeviceType::parse(body.string("deviceType").unwrap_or_default()),
            incoming: capabilities(body, "incomingCapabilities"),
            outgoing: capabilities(body, "outgoingCapabilities"),
        })
    }

    pub fn to_packet(&self) -> Packet {
        let mut body = Map::new();
        body.insert("deviceId".into(), json!(self.device_id));
        body.insert("protocolVersion".into(), Value::from(PROTOCOL_VERSION));
        body.insert("deviceName".into(), json!(self.device_name));
        body.insert("deviceType".into(), json!(self.device_type.as_str()));
        body.insert("incomingCapabilities".into(), json!(self.incoming));
        body.insert("outgoingCapabilities".into(), json!(self.outgoing));
        Packet::new(KIND, body)
    }

    /// Whether the device says it receives packets of `kind`.
    pub fn receives(&self, kind: &str) -> bool {
        self.incoming.iter().any(|k| k == kind)
    }

    /// Whether the device says it sends packets of `kind`.
    pub fn sends(&self, kind: &str) -> bool {
        self.outgoing.iter().any(|k| k == kind)
    }
}

fn capabilities(body: Body<'_>, key: &str) -> Vec<String> {
    body.strings(key, MAX_CAPABILITIES)
        .into_iter()
        .filter(|kind| kind.len() <= 64 && kind.starts_with("kdeconnect."))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The identity of the protocol's documentation (`kdeconnect-meta/protocol.md`).
    const INSIDE: &[u8] = br#"{"id":0,"type":"kdeconnect.identity","body":{"deviceId":"740bd4b9b4184ee497d6caf1da8151be","protocolVersion":8,"deviceName":"FOSS Phone (Dorian)","deviceType":"phone","incomingCapabilities":["kdeconnect.ping","kdeconnect.notification.request","kdeconnect.sms.request"],"outgoingCapabilities":["kdeconnect.ping","kdeconnect.notification","kdeconnect.sms.messages",42]}}"#;

    #[test]
    fn the_identity_of_a_phone_is_read() {
        let identity = Identity::from_packet(&Packet::parse(INSIDE).unwrap()).unwrap();
        assert_eq!(identity.device_id, "740bd4b9b4184ee497d6caf1da8151be");
        assert_eq!(identity.device_name, "FOSS Phone Dorian");
        assert_eq!(identity.device_type, DeviceType::Phone);
        assert!(identity.receives("kdeconnect.sms.request"));
        assert!(identity.sends("kdeconnect.notification"));
        assert_eq!(identity.outgoing.len(), 3);
    }

    #[test]
    fn the_hellos_of_the_documentation_are_read() {
        let broadcast = br#"{"id":0,"type":"kdeconnect.identity","body":{"deviceId":"740bd4b9b4184ee497d6caf1da8151be","protocolVersion":8,"tcpPort":1716}}"#;
        let hello = Hello::from_packet(&Packet::parse(broadcast).unwrap()).unwrap();
        assert_eq!(hello.tcp_port, Some(1716));
        assert_eq!(hello.check_target("anyone"), Ok(()));
        let tcp = br#"{"id":0,"type":"kdeconnect.identity","body":{"deviceId":"740bd4b9b4184ee497d6caf1da8151be","protocolVersion":8,"targetDeviceId":"abcdef1234567890abcdef1234567890","targetProtocolVersion":8}}"#;
        let hello = Hello::from_packet(&Packet::parse(tcp).unwrap()).unwrap();
        assert_eq!(hello.tcp_port, None);
        assert_eq!(
            hello.check_target("abcdef1234567890abcdef1234567890"),
            Ok(())
        );
        assert_eq!(hello.check_target(&new_device_id()), Err(Invalid::Target));
        let zero = br#"{"type":"kdeconnect.identity","body":{"deviceId":"740bd4b9b4184ee497d6caf1da8151be","protocolVersion":8,"tcpPort":0}}"#;
        assert_eq!(
            Hello::from_packet(&Packet::parse(zero).unwrap())
                .unwrap()
                .tcp_port,
            None
        );
    }

    #[test]
    fn what_we_send_is_read_back() {
        let id = new_device_id();
        let identity = Identity {
            device_id: id.clone(),
            device_name: "sherlock-laptop".into(),
            device_type: DeviceType::Laptop,
            incoming: vec!["kdeconnect.ping".into()],
            outgoing: vec!["kdeconnect.ping".into()],
        };
        let line = identity.to_packet().to_line();
        let back = Identity::from_packet(&Packet::parse(&line[..line.len() - 1]).unwrap());
        assert_eq!(back, Ok(identity));
        let line = Hello::broadcast(&id, 1717).to_line();
        let hello = Hello::from_packet(&Packet::parse(&line[..line.len() - 1]).unwrap()).unwrap();
        assert_eq!(
            (hello.device_id.as_str(), hello.tcp_port),
            (id.as_str(), Some(1717))
        );
    }

    #[test]
    fn device_ids_and_names_are_checked() {
        let id = new_device_id();
        assert_eq!(id.len(), 32);
        assert!(valid_device_id(&id));
        assert!(valid_device_id("a1b2c3d4_e5f6_47a8_99b0_c1d2e3f4a5b6"));
        assert!(valid_device_id("a1b2c3d4-e5f6-47a8-99b0-c1d2e3f4a5b6"));
        assert!(!valid_device_id("short"));
        assert!(!valid_device_id("../../../../../../../../etc/passwd"));
        assert!(!valid_device_id(&"a".repeat(39)));
        assert_eq!(clean_name("  Galaxy <S24>\u{202e}\n  "), "Galaxy S24");
        assert_eq!(clean_name(&"x".repeat(100)).len(), MAX_NAME);
    }

    #[test]
    fn bad_identities_are_refused() {
        let old = br#"{"type":"kdeconnect.identity","body":{"deviceId":"740bd4b9b4184ee497d6caf1da8151be","deviceName":"P","protocolVersion":7}}"#;
        let old = Packet::parse(old).unwrap();
        assert_eq!(Identity::from_packet(&old), Err(Invalid::Protocol(7)));
        assert_eq!(Hello::from_packet(&old), Err(Invalid::Protocol(7)));
        let line = br#"{"type":"kdeconnect.identity","body":{"deviceId":"740bd4b9b4184ee497d6caf1da8151be","deviceName":"...","protocolVersion":8}}"#;
        assert_eq!(
            Identity::from_packet(&Packet::parse(line).unwrap()),
            Err(Invalid::Name)
        );
        let line = br#"{"type":"kdeconnect.ping","body":{}}"#;
        assert_eq!(
            Identity::from_packet(&Packet::parse(line).unwrap()),
            Err(Invalid::NotIdentity)
        );
    }
}
