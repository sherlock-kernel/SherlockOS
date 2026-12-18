//! The secure channel UKEY2 opens (NearDrop's `PROTOCOL.md`; google/ukey2's D2D crypto): every
//! frame after the two connection responses is a `SecureMessage`.
//!
//! - Keys: from UKEY2's next secret, HKDF-SHA256 with the salt SHA-256(« D2D ») gives the
//!   client's key (« client ») and the server's (« server »); from each, with the salt
//!   SHA-256(« SecureMessage »), an AES-256 key (« ENC:2 ») and an HMAC-SHA256 key (« SIG:1 »).
//!   Each side encrypts and signs with its own pair and reads with the other's.
//! - A message: a `DeviceToDeviceMessage` (the frame and a sequence number, 1 for the first and
//!   one more each time, each direction counted apart) encrypted with AES-256-CBC (PKCS#7, a
//!   random IV) as the body of a `HeaderAndBody` (AES-256-CBC, HMAC-SHA256, the IV, the metadata
//!   `DEVICE_TO_DEVICE_MESSAGE` version 1); the `SecureMessage` carries it and its HMAC.

use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use prost::Message as _;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::proto::secure::{
    DeviceToDeviceMessage, EncScheme, GcmMetadata, GcmType, Header, HeaderAndBody, SecureMessage,
    SigScheme,
};

/// SHA-256(« D2D »), the salt of the client's and the server's keys.
pub const D2D_SALT: [u8; 32] = [
    0x82, 0xAA, 0x55, 0xA0, 0xD3, 0x97, 0xF8, 0x83, 0x46, 0xCA, 0x1C, 0xEE, 0x8D, 0x39, 0x09, 0xB9,
    0x5F, 0x13, 0xFA, 0x7D, 0xEB, 0x1D, 0x4A, 0xB3, 0x83, 0x76, 0xB8, 0x25, 0x6D, 0xA8, 0x55, 0x10,
];

/// SHA-256(« SecureMessage »), the salt of the encryption and signature keys.
pub const SECURE_MESSAGE_SALT: [u8; 32] = [
    0xBF, 0x9D, 0x2A, 0x53, 0xC6, 0x36, 0x16, 0xD7, 0x5D, 0xB0, 0xA7, 0x16, 0x5B, 0x91, 0xC1, 0xEF,
    0x73, 0xE5, 0x37, 0xF2, 0x42, 0x74, 0x05, 0xFA, 0x23, 0x61, 0x0A, 0x4B, 0xE6, 0x57, 0x64, 0x2E,
];

type Key = Zeroizing<[u8; 32]>;

fn hkdf(salt: &[u8], ikm: &[u8], info: &[u8]) -> Key {
    let mut out = Zeroizing::new([0u8; 32]);
    // 32 bytes are always within HKDF-SHA256's 8160.
    let _ = Hkdf::<Sha256>::new(Some(salt), ikm).expand(info, &mut out[..]);
    out
}

/// One side's pair of keys.
#[derive(Clone)]
pub struct Pair {
    pub encrypt: Key,
    pub sign: Key,
}

/// Both sides' keys, from UKEY2's next secret.
pub struct Keys {
    pub client: Pair,
    pub server: Pair,
}

impl Keys {
    pub fn derive(next: &[u8]) -> Self {
        let pair = |info: &[u8]| {
            let d2d = hkdf(&D2D_SALT, next, info);
            Pair {
                encrypt: hkdf(&SECURE_MESSAGE_SALT, &d2d[..], b"ENC:2"),
                sign: hkdf(&SECURE_MESSAGE_SALT, &d2d[..], b"SIG:1"),
            }
        };
        Self {
            client: pair(b"client"),
            server: pair(b"server"),
        }
    }
}

/// Which side of UKEY2 this end was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The sender, who connected.
    Client,
    /// The receiver, who listened.
    Server,
}

/// Why a message was not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    Malformed,
    Signature,
    Decryption,
    Sequence,
}

impl std::fmt::Display for Broken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Broken::Malformed => "a secure message that is not one",
            Broken::Signature => "a secure message with a wrong signature",
            Broken::Decryption => "a secure message that does not decrypt",
            Broken::Sequence => "a secure message out of sequence",
        })
    }
}

/// One end of the channel: its keys and both counters.
pub struct Channel {
    own: Pair,
    peer: Pair,
    sent: i32,
    received: i32,
}

impl Channel {
    pub fn new(next: &[u8], role: Role) -> Self {
        let keys = Keys::derive(next);
        let (own, peer) = match role {
            Role::Client => (keys.client, keys.server),
            Role::Server => (keys.server, keys.client),
        };
        Self {
            own,
            peer,
            sent: 0,
            received: 0,
        }
    }

    /// A frame as the `SecureMessage` to send.
    pub fn seal(&mut self, frame: &[u8]) -> Vec<u8> {
        self.sent = self.sent.wrapping_add(1);
        let plain = Zeroizing::new(
            DeviceToDeviceMessage {
                message: Some(frame.to_vec()),
                sequence_number: Some(self.sent),
            }
            .encode_to_vec(),
        );
        let mut iv = [0u8; 16];
        crate::random(&mut iv);
        let body = cbc::Encryptor::<aes::Aes256>::new((&*self.own.encrypt).into(), (&iv).into())
            .encrypt_padded_vec_mut::<Pkcs7>(&plain);
        let header_and_body = HeaderAndBody {
            header: Some(Header {
                signature_scheme: Some(SigScheme::HmacSha256 as i32),
                encryption_scheme: Some(EncScheme::Aes256Cbc as i32),
                iv: Some(iv.to_vec()),
                public_metadata: Some(
                    GcmMetadata {
                        r#type: Some(GcmType::DeviceToDeviceMessage as i32),
                        version: Some(1),
                    }
                    .encode_to_vec(),
                ),
                ..Header::default()
            }),
            body: Some(body),
        }
        .encode_to_vec();
        let signature = mac(&self.own.sign, &header_and_body)
            .finalize()
            .into_bytes();
        SecureMessage {
            header_and_body: Some(header_and_body),
            signature: Some(signature.to_vec()),
        }
        .encode_to_vec()
    }

    /// A `SecureMessage` received: its signature checked, decrypted, its number the next one.
    pub fn open(&mut self, bytes: &[u8]) -> Result<Vec<u8>, Broken> {
        let message = SecureMessage::decode(bytes).map_err(|_| Broken::Malformed)?;
        let (Some(header_and_body), Some(signature)) = (message.header_and_body, message.signature)
        else {
            return Err(Broken::Malformed);
        };
        mac(&self.peer.sign, &header_and_body)
            .verify_slice(&signature)
            .map_err(|_| Broken::Signature)?;
        let parsed = HeaderAndBody::decode(&header_and_body[..]).map_err(|_| Broken::Malformed)?;
        let header = parsed.header.ok_or(Broken::Malformed)?;
        if header.encryption_scheme != Some(EncScheme::Aes256Cbc as i32)
            || header.signature_scheme != Some(SigScheme::HmacSha256 as i32)
        {
            return Err(Broken::Malformed);
        }
        let iv: [u8; 16] = header
            .iv
            .as_deref()
            .and_then(|iv| iv.try_into().ok())
            .ok_or(Broken::Malformed)?;
        let body = parsed.body.ok_or(Broken::Malformed)?;
        let plain = Zeroizing::new(
            cbc::Decryptor::<aes::Aes256>::new((&*self.peer.encrypt).into(), (&iv).into())
                .decrypt_padded_vec_mut::<Pkcs7>(&body)
                .map_err(|_| Broken::Decryption)?,
        );
        let d2d = DeviceToDeviceMessage::decode(&plain[..]).map_err(|_| Broken::Malformed)?;
        let expected = self.received.wrapping_add(1);
        if d2d.sequence_number != Some(expected) {
            return Err(Broken::Sequence);
        }
        self.received = expected;
        d2d.message.ok_or(Broken::Malformed)
    }
}

fn mac(key: &[u8; 32], data: &[u8]) -> Hmac<Sha256> {
    // HMAC takes a key of any length.
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).unwrap_or_else(|_| unreachable!());
    mac.update(data);
    mac
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::Digest;

    #[test]
    fn the_salts_are_the_hashes_they_say() {
        assert_eq!(Sha256::digest(b"D2D")[..], D2D_SALT);
        assert_eq!(Sha256::digest(b"SecureMessage")[..], SECURE_MESSAGE_SALT);
    }

    #[test]
    fn the_keys_match_an_independent_derivation() {
        // Worked with Python's hmac and hashlib from RFC 5869, the next secret 0x01..0x20.
        let next: Vec<u8> = (1..=32).collect();
        let keys = Keys::derive(&next);
        let hex = |key: &[u8; 32]| key.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(&keys.client.encrypt), CLIENT_ENC);
        assert_eq!(hex(&keys.client.sign), CLIENT_SIG);
        assert_eq!(hex(&keys.server.encrypt), SERVER_ENC);
        assert_eq!(hex(&keys.server.sign), SERVER_SIG);
    }

    const CLIENT_ENC: &str = "00f0d59da8ebc4b3d39347b59e82b98257572cf0017c1eef3c5e5ee2f6783015";
    const CLIENT_SIG: &str = "dde34bc77211e57d4cec6e4ed429852a9676cc22a2e678569e9a2c4d73c87201";
    const SERVER_ENC: &str = "ae1f66de1034fa581fe7106d9ed5ab651bd12cff711360bb3725bd34e5931a80";
    const SERVER_SIG: &str = "c956d2630699e9e542deb2d0ac87592d2a8ffcbce3777e434cfe5a6cdd5882e3";

    #[test]
    fn a_message_goes_through_once_in_order_and_unchanged() {
        let next = [9u8; 32];
        let mut client = Channel::new(&next, Role::Client);
        let mut server = Channel::new(&next, Role::Server);
        let first = client.seal(b"one");
        let second = client.seal(b"two");
        assert_eq!(server.open(&first), Ok(b"one".to_vec()));
        // Replayed: out of sequence.
        assert_eq!(server.open(&first), Err(Broken::Sequence));
        assert_eq!(server.open(&second), Ok(b"two".to_vec()));
        // The other way, counted apart.
        let back = server.seal(b"back");
        assert_eq!(client.open(&back), Ok(b"back".to_vec()));
        // Its own message is not readable with the peer's keys.
        let own = client.seal(b"self");
        assert_eq!(client.open(&own), Err(Broken::Signature));
        // A byte changed anywhere breaks the signature.
        let mut changed = client.seal(b"three");
        let last = changed.len() - 40;
        changed[last] ^= 1;
        assert_eq!(server.open(&changed), Err(Broken::Signature));
        assert_eq!(server.open(b"\x0a\x01"), Err(Broken::Malformed));
    }
}
