//! UKEY2 (google/ukey2's README; NearDrop's `PROTOCOL.md`): the key agreement that opens every
//! Quick Share connection, P-256 with SHA-512, then the authentication string the four-digit
//! code comes from and the secret the secure channel's keys come from.
//!
//! - The client (the sender) sends `ClientInit`: version 1, 32 random bytes, the commitment
//!   SHA-512 of its `ClientFinished` message (already made), the next protocol
//!   `AES_256_CBC-HMAC_SHA256`.
//! - The server (the receiver) answers `ServerInit`: version 1, 32 random bytes, the cipher, its
//!   public key.
//! - The client sends `ClientFinished` with its public key; the server checks it against the
//!   commitment.
//! - Both compute the shared secret (the point's x, 32 bytes), its SHA-256, then with HKDF-SHA256
//!   and the two first messages as info: the authentication string (« UKEY2 v1 auth ») and the
//!   next secret (« UKEY2 v1 next »).
//!
//! The messages compared or hashed are the bytes of the `Ukey2Message`, without the length that
//! frames them on the connection.

use aws_lc_rs::agreement::{self, ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey};
use hkdf::Hkdf;
use prost::Message as _;
use sha2::{Digest, Sha256, Sha512};
use zeroize::Zeroizing;

use crate::proto::secure::{EcP256PublicKey, GenericPublicKey, PublicKeyType};
use crate::proto::ukey::{
    AlertType, CipherCommitment, HandshakeCipher, MessageType, Ukey2Alert, Ukey2ClientFinished,
    Ukey2ClientInit, Ukey2Message, Ukey2ServerInit,
};

/// The only next protocol Quick Share speaks.
pub const NEXT_PROTOCOL: &str = "AES_256_CBC-HMAC_SHA256";

/// What a handshake that went wrong says: the alert sent to the peer, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub alert: AlertType,
    pub why: &'static str,
}

impl Refused {
    fn new(alert: AlertType, why: &'static str) -> Self {
        Self { alert, why }
    }

    /// The `Ukey2Message` that carries the alert, sent before closing.
    pub fn message(&self) -> Vec<u8> {
        let alert = Ukey2Alert {
            r#type: Some(self.alert as i32),
            error_message: Some(self.why.to_owned()),
        };
        wrap(MessageType::Alert, alert.encode_to_vec())
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UKEY2: {} ({:?})", self.why, self.alert)
    }
}

/// What both sides know once the handshake is done.
pub struct Done {
    /// The authentication string, 32 bytes: the four-digit code is computed from it.
    pub auth: Zeroizing<[u8; 32]>,
    /// The next protocol's secret, 32 bytes: the secure channel's keys come from it.
    pub next: Zeroizing<[u8; 32]>,
}

impl Done {
    /// The four digits both screens show (`pinCodeFromAuthKey`).
    pub fn pin(&self) -> String {
        pin(&self.auth[..])
    }
}

/// The four-digit code of an authentication string: each byte, signed, times 31 to its place,
/// modulo 9973.
pub fn pin(auth: &[u8]) -> String {
    let mut hash: i64 = 0;
    let mut multiplier: i64 = 1;
    for byte in auth {
        let byte = i64::from(i8::from_ne_bytes([*byte]));
        hash = (hash + byte * multiplier) % 9973;
        multiplier = (multiplier * 31) % 9973;
    }
    format!("{:04}", hash.abs())
}

fn wrap(kind: MessageType, data: Vec<u8>) -> Vec<u8> {
    Ukey2Message {
        message_type: Some(kind as i32),
        message_data: Some(data),
    }
    .encode_to_vec()
}

/// Reads a `Ukey2Message` of the kind expected; the alert the peer sent is a refusal too.
fn unwrap(bytes: &[u8], kind: MessageType) -> Result<Vec<u8>, Refused> {
    let message = Ukey2Message::decode(bytes)
        .map_err(|_| Refused::new(AlertType::BadMessage, "not a UKEY2 message"))?;
    if message.message_type == Some(MessageType::Alert as i32) {
        return Err(Refused::new(
            AlertType::BadMessage,
            "the peer sent an alert",
        ));
    }
    if message.message_type != Some(kind as i32) {
        return Err(Refused::new(
            AlertType::BadMessageType,
            "unexpected message",
        ));
    }
    message
        .message_data
        .ok_or(Refused::new(AlertType::BadMessageData, "no data"))
}

fn random32() -> Vec<u8> {
    let mut bytes = vec![0u8; 32];
    crate::random(&mut bytes);
    bytes
}

struct KeyPair {
    private: EphemeralPrivateKey,
    /// The public key as a `GenericPublicKey`, serialized.
    public: Vec<u8>,
}

impl KeyPair {
    fn new() -> Result<Self, Refused> {
        let rng = aws_lc_rs::rand::SystemRandom::new();
        let private = EphemeralPrivateKey::generate(&ECDH_P256, &rng)
            .map_err(|_| Refused::new(AlertType::InternalError, "no key"))?;
        let point = private
            .compute_public_key()
            .map_err(|_| Refused::new(AlertType::InternalError, "no public key"))?;
        let public = encode_public(point.as_ref())
            .ok_or(Refused::new(AlertType::InternalError, "bad public key"))?;
        Ok(Self { private, public })
    }

    /// The shared secret with the peer's `GenericPublicKey`, then the authentication string and
    /// the next secret.
    fn finish(self, peer: &[u8], m1: &[u8], m2: &[u8]) -> Result<Done, Refused> {
        let bad = Refused::new(AlertType::BadPublicKey, "bad public key");
        let point = decode_public(peer).ok_or(bad.clone())?;
        let shared = agreement::agree_ephemeral(
            self.private,
            UnparsedPublicKey::new(&ECDH_P256, &point[..]),
            bad,
            |shared| Ok(Zeroizing::new(shared.to_vec())),
        )?;
        derive(&shared, m1, m2)
    }
}

/// The secrets from the shared secret (the point's x, 32 bytes) and the two first messages:
/// HKDF-SHA256 of its SHA-256, the salts « UKEY2 v1 auth » and « UKEY2 v1 next », the messages
/// as info.
pub fn derive(shared: &[u8], m1: &[u8], m2: &[u8]) -> Result<Done, Refused> {
    let secret = Zeroizing::new(Sha256::digest(shared).to_vec());
    let mut info = Vec::with_capacity(m1.len() + m2.len());
    info.extend_from_slice(m1);
    info.extend_from_slice(m2);
    let mut auth = Zeroizing::new([0u8; 32]);
    let mut next = Zeroizing::new([0u8; 32]);
    let internal = Refused::new(AlertType::InternalError, "key derivation");
    Hkdf::<Sha256>::new(Some(b"UKEY2 v1 auth"), &secret)
        .expand(&info, &mut auth[..])
        .map_err(|_| internal.clone())?;
    Hkdf::<Sha256>::new(Some(b"UKEY2 v1 next"), &secret)
        .expand(&info, &mut next[..])
        .map_err(|_| internal)?;
    Ok(Done { auth, next })
}

/// An uncompressed point (`04 x y`) as a serialized `GenericPublicKey`: each coordinate in
/// two's complement, a zero before it when its high bit is set.
pub fn encode_public(point: &[u8]) -> Option<Vec<u8>> {
    if point.len() != 65 || point[0] != 4 {
        return None;
    }
    let signed = |coordinate: &[u8]| {
        let mut out = Vec::with_capacity(33);
        if coordinate[0] & 0x80 != 0 {
            out.push(0);
        }
        out.extend_from_slice(coordinate);
        out
    };
    Some(
        GenericPublicKey {
            r#type: Some(PublicKeyType::EcP256 as i32),
            ec_p256_public_key: Some(EcP256PublicKey {
                x: Some(signed(&point[1..33])),
                y: Some(signed(&point[33..65])),
            }),
        }
        .encode_to_vec(),
    )
}

/// A serialized `GenericPublicKey` as an uncompressed point: leading zeros dropped, a short
/// coordinate padded; anything longer than 32 bytes of value is refused. Whether the point is on
/// the curve is checked by the key agreement.
pub fn decode_public(bytes: &[u8]) -> Option<[u8; 65]> {
    let key = GenericPublicKey::decode(bytes).ok()?;
    if key.r#type != Some(PublicKeyType::EcP256 as i32) {
        return None;
    }
    let ec = key.ec_p256_public_key?;
    let mut point = [0u8; 65];
    point[0] = 4;
    for (coordinate, place) in [(ec.x?, 1usize), (ec.y?, 33usize)] {
        let start = coordinate
            .iter()
            .position(|b| *b != 0)
            .unwrap_or(coordinate.len());
        let value = &coordinate[start..];
        if value.len() > 32 || coordinate.len() > 33 {
            return None;
        }
        point[place + 32 - value.len()..place + 32].copy_from_slice(value);
    }
    Some(point)
}

/// The server's side: reads `ClientInit`, answers `ServerInit`, then reads `ClientFinished`.
pub struct Server {
    keys: KeyPair,
    client_init: Vec<u8>,
    server_init: Vec<u8>,
    commitment: Vec<u8>,
}

impl Server {
    /// Reads the client's `ClientInit` (the bytes of its `Ukey2Message`) and makes the
    /// `ServerInit` to send.
    pub fn new(client_init: &[u8]) -> Result<(Self, Vec<u8>), Refused> {
        let data = unwrap(client_init, MessageType::ClientInit)?;
        let init = Ukey2ClientInit::decode(&data[..])
            .map_err(|_| Refused::new(AlertType::BadMessageData, "bad ClientInit"))?;
        if init.version != Some(1) {
            return Err(Refused::new(AlertType::BadVersion, "version"));
        }
        if init.random.as_ref().map(Vec::len) != Some(32) {
            return Err(Refused::new(AlertType::BadRandom, "random"));
        }
        let commitment = init
            .cipher_commitments
            .iter()
            .find(|c| c.handshake_cipher == Some(HandshakeCipher::P256Sha512 as i32))
            .and_then(|c| c.commitment.clone())
            .filter(|c| c.len() == 64)
            .ok_or(Refused::new(AlertType::BadHandshakeCipher, "no P-256"))?;
        if init.next_protocol.as_deref() != Some(NEXT_PROTOCOL) {
            return Err(Refused::new(AlertType::BadNextProtocol, "next protocol"));
        }
        let keys = KeyPair::new()?;
        let server_init = wrap(
            MessageType::ServerInit,
            Ukey2ServerInit {
                version: Some(1),
                random: Some(random32()),
                handshake_cipher: Some(HandshakeCipher::P256Sha512 as i32),
                public_key: Some(keys.public.clone()),
            }
            .encode_to_vec(),
        );
        let reply = server_init.clone();
        Ok((
            Self {
                keys,
                client_init: client_init.to_vec(),
                server_init,
                commitment,
            },
            reply,
        ))
    }

    /// Reads `ClientFinished`, checks the commitment, and derives the secrets.
    pub fn finish(self, client_finished: &[u8]) -> Result<Done, Refused> {
        if Sha512::digest(client_finished)[..] != self.commitment[..] {
            return Err(Refused::new(AlertType::BadMessage, "commitment"));
        }
        let data = unwrap(client_finished, MessageType::ClientFinish)?;
        let finished = Ukey2ClientFinished::decode(&data[..])
            .map_err(|_| Refused::new(AlertType::BadMessageData, "bad ClientFinished"))?;
        let peer = finished
            .public_key
            .ok_or(Refused::new(AlertType::BadPublicKey, "no public key"))?;
        self.keys
            .finish(&peer, &self.client_init, &self.server_init)
    }
}

/// The client's side: makes `ClientInit`, reads `ServerInit`, and sends `ClientFinished`.
pub struct Client {
    keys: KeyPair,
    client_init: Vec<u8>,
    client_finished: Vec<u8>,
}

impl Client {
    /// A new client and the `ClientInit` to send.
    pub fn new() -> Result<(Self, Vec<u8>), Refused> {
        let keys = KeyPair::new()?;
        let client_finished = wrap(
            MessageType::ClientFinish,
            Ukey2ClientFinished {
                public_key: Some(keys.public.clone()),
            }
            .encode_to_vec(),
        );
        let client_init = wrap(
            MessageType::ClientInit,
            Ukey2ClientInit {
                version: Some(1),
                random: Some(random32()),
                cipher_commitments: vec![CipherCommitment {
                    handshake_cipher: Some(HandshakeCipher::P256Sha512 as i32),
                    commitment: Some(Sha512::digest(&client_finished).to_vec()),
                }],
                next_protocol: Some(NEXT_PROTOCOL.to_owned()),
            }
            .encode_to_vec(),
        );
        let first = client_init.clone();
        Ok((
            Self {
                keys,
                client_init,
                client_finished,
            },
            first,
        ))
    }

    /// Reads `ServerInit`: the secrets, and the `ClientFinished` to send.
    pub fn finish(self, server_init: &[u8]) -> Result<(Done, Vec<u8>), Refused> {
        let data = unwrap(server_init, MessageType::ServerInit)?;
        let init = Ukey2ServerInit::decode(&data[..])
            .map_err(|_| Refused::new(AlertType::BadMessageData, "bad ServerInit"))?;
        if init.version != Some(1) {
            return Err(Refused::new(AlertType::BadVersion, "version"));
        }
        if init.random.as_ref().map(Vec::len) != Some(32) {
            return Err(Refused::new(AlertType::BadRandom, "random"));
        }
        if init.handshake_cipher != Some(HandshakeCipher::P256Sha512 as i32) {
            return Err(Refused::new(AlertType::BadHandshakeCipher, "cipher"));
        }
        let peer = init
            .public_key
            .ok_or(Refused::new(AlertType::BadPublicKey, "no public key"))?;
        let done = self.keys.finish(&peer, &self.client_init, server_init)?;
        Ok((done, self.client_finished))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_agree_on_the_secrets_and_the_code() {
        let (client, init) = Client::new().expect("client");
        let (server, reply) = Server::new(&init).expect("server");
        let (client_done, finished) = client.finish(&reply).expect("client finish");
        let server_done = server.finish(&finished).expect("server finish");
        assert_eq!(client_done.auth, server_done.auth);
        assert_eq!(client_done.next, server_done.next);
        assert_ne!(client_done.auth, client_done.next);
        assert_eq!(client_done.pin(), server_done.pin());
        assert_eq!(client_done.pin().len(), 4);
    }

    #[test]
    fn a_finished_message_that_is_not_the_committed_one_is_refused() {
        let (client, init) = Client::new().expect("client");
        let (server, reply) = Server::new(&init).expect("server");
        // Another client's key: the commitment does not match.
        let (other, _) = Client::new().expect("other");
        let (_, other_finished) = other.finish(&reply).expect("other finish");
        let refused = server.finish(&other_finished).err().expect("refused");
        assert_eq!(refused.alert, AlertType::BadMessage);
        drop(client);
    }

    #[test]
    fn a_client_init_without_p256_or_with_another_protocol_is_refused() {
        let base = Ukey2ClientInit {
            version: Some(1),
            random: Some(vec![7; 32]),
            cipher_commitments: vec![CipherCommitment {
                handshake_cipher: Some(HandshakeCipher::P256Sha512 as i32),
                commitment: Some(vec![1; 64]),
            }],
            next_protocol: Some(NEXT_PROTOCOL.into()),
        };
        let send = |init: &Ukey2ClientInit| {
            Server::new(&wrap(MessageType::ClientInit, init.encode_to_vec()))
                .err()
                .map(|r| r.alert)
        };
        assert_eq!(send(&base), None);
        let mut curve = base.clone();
        curve.cipher_commitments[0].handshake_cipher =
            Some(HandshakeCipher::Curve25519Sha512 as i32);
        assert_eq!(send(&curve), Some(AlertType::BadHandshakeCipher));
        let mut protocol = base.clone();
        protocol.next_protocol = Some("AES_256_GCM".into());
        assert_eq!(send(&protocol), Some(AlertType::BadNextProtocol));
        let mut version = base.clone();
        version.version = Some(2);
        assert_eq!(send(&version), Some(AlertType::BadVersion));
        let mut random = base;
        random.random = Some(vec![0; 8]);
        assert_eq!(send(&random), Some(AlertType::BadRandom));
        assert_eq!(
            Server::new(b"\xff\xff").err().map(|r| r.alert),
            Some(AlertType::BadMessage)
        );
    }

    #[test]
    fn coordinates_are_twos_complement_and_read_back() {
        let mut point = [0u8; 65];
        point[0] = 4;
        point[1] = 0x80; // x's high bit set: a zero goes before it.
        point[33] = 0x00; // y starts with zeros: kept as 32 bytes, read back the same.
        point[34] = 0x00;
        point[35] = 0x12;
        let encoded = encode_public(&point).expect("encoded");
        let key = GenericPublicKey::decode(&encoded[..]).expect("key");
        let ec = key.ec_p256_public_key.expect("ec");
        assert_eq!(ec.x.as_ref().map(Vec::len), Some(33));
        assert_eq!(ec.y.as_ref().map(Vec::len), Some(32));
        assert_eq!(decode_public(&encoded), Some(point));
        // A peer that drops leading zeros is read the same.
        let short = GenericPublicKey {
            r#type: Some(PublicKeyType::EcP256 as i32),
            ec_p256_public_key: Some(EcP256PublicKey {
                x: ec.x.clone(),
                y: Some(point[35..65].to_vec()),
            }),
        }
        .encode_to_vec();
        assert_eq!(decode_public(&short), Some(point));
        // Too long a value is refused.
        let long = GenericPublicKey {
            r#type: Some(PublicKeyType::EcP256 as i32),
            ec_p256_public_key: Some(EcP256PublicKey {
                x: Some(vec![1; 33]),
                y: ec.y,
            }),
        }
        .encode_to_vec();
        assert_eq!(decode_public(&long), None);
    }

    #[test]
    fn the_secrets_match_an_independent_derivation() {
        // Worked with Python's hmac and hashlib from RFC 5869.
        let done = derive(&[0xAA; 32], b"m1", b"m2").expect("derived");
        let hex = |key: &[u8]| key.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(&done.auth[..]),
            "f6c35a568cfcb17a4c80e373450bd9e5af81399481ec120875ca762e6b22ae1f"
        );
        assert_eq!(
            hex(&done.next[..]),
            "987218f9e64ba73d27ca8eb4772e3775f66de1d32768a45465c7c0198f9ea417"
        );
    }

    #[test]
    fn the_code_is_computed_as_android_computes_it() {
        // Values worked by hand from `pinCodeFromAuthKey`: the bytes are signed.
        assert_eq!(pin(&[]), "0000");
        assert_eq!(pin(&[1]), "0001");
        assert_eq!(pin(&[1, 1]), "0032");
        assert_eq!(pin(&[0xFF]), "0001");
        assert_eq!(pin(&[0xFF, 0xFF]), "0032");
        assert_eq!(pin(&[0x7F, 0x7F, 0x7F]), "6435");
        assert_eq!(pin(&[0; 32]), "0000");
        let rising: Vec<u8> = (0..32).map(|i| i * 8).collect();
        assert_eq!(pin(&rising), "6773");
        let negative: Vec<u8> = (0..32).map(|i| 0x80 + i).collect();
        assert_eq!(pin(&negative), "0298");
    }
}
