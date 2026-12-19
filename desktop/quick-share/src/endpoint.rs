//! Who a device is on the network: its endpoint id, its kind and name (the « endpoint info »),
//! and the mDNS service it is announced by (NearDrop's `PROTOCOL.md`).
//!
//! - Service type `_FC9F5ED42C8A._tcp`: the first six bytes of SHA-256(« NearbySharing »).
//! - Instance name: URL-safe base64 of ten bytes, `0x23`, the four characters of the endpoint
//!   id, the service id's first three bytes `FC 9F 5E`, two zeros.
//! - TXT `n`: URL-safe base64 of the endpoint info.
//!
//! The endpoint info is a byte of flags (the version in its three high bits, then « hidden »,
//! then the kind in three bits, then a reserved bit), sixteen bytes Google's servers would read
//! (random here), then the name's length and the name in UTF-8 when the device is visible.

use base64::Engine as _;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};

/// The mDNS service type Quick Share devices are announced by, with mdns-sd's `.local.` domain.
pub const SERVICE_TYPE: &str = "_FC9F5ED42C8A._tcp.local.";

/// The first three bytes of SHA-256(« NearbySharing »), in the instance name.
pub const SERVICE_ID: [u8; 3] = [0xFC, 0x9F, 0x5E];

/// A name on the network is cut to this many bytes, on a character.
pub const MAX_NAME: usize = 64;

/// The kinds of device the endpoint info names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unknown,
    Phone,
    Tablet,
    Laptop,
    Car,
    Foldable,
    Headset,
}

impl Kind {
    pub(crate) fn bits(self) -> u8 {
        match self {
            Kind::Unknown => 0,
            Kind::Phone => 1,
            Kind::Tablet => 2,
            Kind::Laptop => 3,
            Kind::Car => 4,
            Kind::Foldable => 5,
            Kind::Headset => 6,
        }
    }

    fn from_bits(bits: u8) -> Self {
        match bits & 7 {
            1 => Kind::Phone,
            2 => Kind::Tablet,
            3 => Kind::Laptop,
            4 => Kind::Car,
            5 => Kind::Foldable,
            6 => Kind::Headset,
            _ => Kind::Unknown,
        }
    }
}

/// This computer as Quick Share announces it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// Four letters or digits, new for each window.
    pub id: [u8; 4],
    pub name: String,
    pub kind: Kind,
}

impl Endpoint {
    /// An endpoint with a new random id.
    pub fn new(name: &str, kind: Kind) -> Self {
        Self {
            id: random_id(),
            name: clean_name(name),
            kind,
        }
    }

    /// The id as the connection request carries it.
    pub fn id_text(&self) -> String {
        self.id.iter().map(|b| char::from(*b)).collect()
    }

    /// The endpoint info: flags, sixteen random bytes, the name.
    pub fn info(&self) -> Vec<u8> {
        let mut info = Vec::with_capacity(18 + self.name.len());
        // Version 0, visible, the kind, the reserved bit at zero.
        info.push(self.kind.bits() << 1);
        let mut salt = [0u8; 16];
        crate::random(&mut salt);
        info.extend_from_slice(&salt);
        let name = clean_name(&self.name);
        info.push(u8::try_from(name.len()).unwrap_or(0));
        info.extend_from_slice(name.as_bytes());
        info
    }

    /// The mDNS instance name.
    pub fn service_name(&self) -> String {
        let mut bytes = [0u8; 10];
        bytes[0] = 0x23;
        bytes[1..5].copy_from_slice(&self.id);
        bytes[5..8].copy_from_slice(&SERVICE_ID);
        URL_SAFE_NO_PAD.encode(bytes)
    }

    /// The TXT record's `n`.
    pub fn txt(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.info())
    }
}

/// What a device says of itself, read from its endpoint info.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub kind: Kind,
    /// None when the device is hidden (its name only for its contacts).
    pub name: Option<String>,
}

impl Peer {
    /// Reads an endpoint info; None when it is too short to be one.
    pub fn from_info(info: &[u8]) -> Option<Self> {
        let flags = *info.first()?;
        if info.len() < 17 {
            return None;
        }
        let kind = Kind::from_bits(flags >> 1);
        let hidden = flags & 0x10 != 0;
        let name = if hidden {
            None
        } else {
            let length = usize::from(*info.get(17)?);
            let bytes = info.get(18..18 + length)?;
            Some(clean_name(&String::from_utf8_lossy(bytes))).filter(|name| !name.is_empty())
        };
        Some(Self { kind, name })
    }

    /// Reads the TXT record's `n` (base64, padded or not).
    pub fn from_txt(n: &str) -> Option<Self> {
        Self::from_info(&info_of_txt(n)?)
    }
}

/// The endpoint info a TXT record's `n` carries (base64, padded or not).
pub fn info_of_txt(n: &str) -> Option<Vec<u8>> {
    let n = n.trim();
    if n.len() > 1024 {
        return None;
    }
    URL_SAFE_NO_PAD
        .decode(n.trim_end_matches('='))
        .or_else(|_| URL_SAFE.decode(n))
        .ok()
}

/// Whether an mDNS instance name is a Quick Share endpoint's, and its id.
pub fn endpoint_of_service(name: &str) -> Option<[u8; 4]> {
    let first = name.split('.').next()?;
    let bytes = URL_SAFE_NO_PAD.decode(first.trim_end_matches('=')).ok()?;
    if bytes.len() != 10 || bytes[0] != 0x23 || bytes[5..8] != SERVICE_ID {
        return None;
    }
    let mut id = [0u8; 4];
    id.copy_from_slice(&bytes[1..5]);
    Some(id)
}

/// Four random letters and digits.
pub fn random_id() -> [u8; 4] {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut bytes = [0u8; 4];
    crate::random(&mut bytes);
    bytes.map(|b| ALPHABET[usize::from(b) % ALPHABET.len()])
}

/// A name without control or direction characters, cut to `MAX_NAME` bytes on a character.
pub fn clean_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_control() || crate::names::is_direction(c) {
            continue;
        }
        if out.len() + c.len_utf8() > MAX_NAME {
            break;
        }
        out.push(c);
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn the_service_is_the_hash_of_nearby_sharing() {
        let hash = Sha256::digest(b"NearbySharing");
        let hex: String = hash[..6].iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(SERVICE_TYPE, format!("_{hex}._tcp.local."));
        assert_eq!(SERVICE_ID, hash[..3]);
    }

    #[test]
    fn the_instance_name_and_the_info_read_back() {
        let own = Endpoint {
            id: *b"AB12",
            name: "Portable de Dorian".into(),
            kind: Kind::Laptop,
        };
        let name = own.service_name();
        assert_eq!(name.len(), 14);
        assert_eq!(endpoint_of_service(&name), Some(*b"AB12"));
        assert_eq!(
            endpoint_of_service(&format!("{name}._FC9F5ED42C8A._tcp.local.")),
            Some(*b"AB12")
        );
        assert_eq!(endpoint_of_service("bm90IHF1aWNrIHNoYXJl"), None);
        let info = own.info();
        assert_eq!(info[0], 0b0000_0110);
        assert_eq!(usize::from(info[17]), "Portable de Dorian".len());
        let peer = Peer::from_txt(&own.txt()).expect("peer");
        assert_eq!(peer.kind, Kind::Laptop);
        assert_eq!(peer.name.as_deref(), Some("Portable de Dorian"));
        // Padded base64 too, as some senders write it.
        let padded = URL_SAFE.encode(&info);
        assert_eq!(Peer::from_txt(&padded), Some(peer));
    }

    #[test]
    fn a_hidden_or_short_info_and_a_bad_name() {
        let mut info = vec![0x10 | (1 << 1)];
        info.extend_from_slice(&[0; 16]);
        assert_eq!(
            Peer::from_info(&info),
            Some(Peer {
                kind: Kind::Phone,
                name: None
            })
        );
        assert_eq!(Peer::from_info(&[0x02, 1, 2]), None);
        // A length past the end is not read.
        let mut long = vec![0x02];
        long.extend_from_slice(&[0; 16]);
        long.push(200);
        long.extend_from_slice(b"Pixel");
        assert_eq!(Peer::from_info(&long), None);
        // Control and direction characters go, the length is bounded.
        assert_eq!(clean_name("Pi\u{202E}xel\n 8"), "Pixel 8");
        assert!(clean_name(&"é".repeat(100)).len() <= MAX_NAME);
        let id = random_id();
        assert!(id.iter().all(u8::is_ascii_alphanumeric));
    }
}
