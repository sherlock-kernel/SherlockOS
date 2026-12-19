//! Sending by QR code (lot AN-15, NearDrop's `PROTOCOL.md`): the way Samsung's Quick Share
//! offers to a computer, and the one that works with any Android device whose Quick Share does
//! not show the computer (hidden, contacts only, a Galaxy that keeps to its own).
//!
//! The computer shows `https://quickshare.google/qrcode#key=…`: a P-256 public key of its own,
//! compressed, after two bytes of version zero. The phone that scans it announces its mDNS
//! service with a record of type 1 at the end of its endpoint info: the advertising token
//! (HKDF-SHA256 of the key, « advertisingContext », 16 bytes) when it is visible, or its name
//! sealed with AES-128-GCM (key: HKDF « encryptionKey »; the token as associated data) when it
//! is hidden. The computer recognizes it, connects, and signs UKEY2's authentication string with
//! the QR code's private key (ECDSA, R and S, 64 bytes): the phone receives without asking.

use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use aws_lc_rs::encoding::{AsBigEndian as _, EcPublicKeyCompressedBin};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _,
    UnparsedPublicKey,
};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

/// The address the phone's camera opens in Quick Share.
pub const URL: &str = "https://quickshare.google/qrcode#key=";

/// The type of the endpoint info's record a phone adds once it scanned the code.
pub const RECORD: u8 = 1;

/// The bytes before the key in the code: two of version, zero.
const VERSION: [u8; 2] = [0, 0];

/// AES-GCM's tag.
const TAG: usize = 16;

/// One code shown: its key pair, the token and the key it gives.
pub struct QrKey {
    pair: EcdsaKeyPair,
    key: Vec<u8>,
    token: [u8; 16],
    name_key: Zeroizing<[u8; 16]>,
}

/// What a device that scanned the code says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scanned {
    /// Visible: its name is in its endpoint info.
    Visible,
    /// Hidden: its name, read from the record.
    Hidden(String),
}

impl QrKey {
    /// A new key pair, for one code.
    pub fn new() -> Result<Self, aws_lc_rs::error::Unspecified> {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING)?;
        let compressed: EcPublicKeyCompressedBin<'_> = pair.public_key().as_be_bytes()?;
        let mut key = VERSION.to_vec();
        key.extend_from_slice(compressed.as_ref());
        let (token, name_key) = derive(&key);
        Ok(Self {
            pair,
            key,
            token,
            name_key,
        })
    }

    /// What the code says.
    pub fn url(&self) -> String {
        format!("{URL}{}", URL_SAFE_NO_PAD.encode(&self.key))
    }

    /// Whether the endpoint info `info` is the one of a device that scanned this code.
    pub fn scanned(&self, info: &[u8]) -> Option<Scanned> {
        let record = record(info, RECORD)?;
        if record == self.token {
            return Some(Scanned::Visible);
        }
        if record.len() <= NONCE_LEN + TAG {
            return None;
        }
        let (nonce, sealed) = record.split_at(NONCE_LEN);
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let key = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &self.name_key[..]).ok()?);
        let mut sealed = sealed.to_vec();
        let name = key
            .open_in_place(nonce, Aad::from(&self.token[..]), &mut sealed)
            .ok()?;
        let name = crate::endpoint::clean_name(&String::from_utf8_lossy(name));
        (!name.is_empty()).then_some(Scanned::Hidden(name))
    }

    /// What tells the phone it scanned this computer's code: UKEY2's authentication string
    /// signed, R and S.
    pub fn sign(&self, auth: &[u8]) -> Option<Vec<u8>> {
        let signature = self.pair.sign(&SystemRandom::new(), auth).ok()?;
        Some(signature.as_ref().to_vec())
    }
}

/// The advertising token and the name's key of a code's `key` (version bytes included).
fn derive(key: &[u8]) -> ([u8; 16], Zeroizing<[u8; 16]>) {
    let hkdf = Hkdf::<Sha256>::new(None, key);
    let mut token = [0u8; 16];
    let mut name_key = Zeroizing::new([0u8; 16]);
    // Sixteen bytes are always within HKDF-SHA256's reach.
    let _ = hkdf.expand(b"advertisingContext", &mut token);
    let _ = hkdf.expand(b"encryptionKey", &mut name_key[..]);
    (token, name_key)
}

/// The record of type `kind` after the endpoint info's name, if there is one.
pub fn record(info: &[u8], kind: u8) -> Option<&[u8]> {
    let flags = *info.first()?;
    let mut offset = 17;
    if flags & 0x10 == 0 {
        offset += 1 + usize::from(*info.get(17)?);
    }
    while info.len().saturating_sub(offset) > 2 {
        let (tag, length) = (info[offset], usize::from(info[offset + 1]));
        offset += 2;
        let value = info.get(offset..offset + length)?;
        if tag == kind {
            return Some(value);
        }
        offset += length;
    }
    None
}

/// The phone's side, for the tests and the fakes: what a device that scanned `url` adds to its
/// endpoint info, visible or `hidden` under a name.
pub fn record_of_scan(url: &str, hidden: Option<&str>) -> Option<Vec<u8>> {
    let key = URL_SAFE_NO_PAD.decode(url.strip_prefix(URL)?).ok()?;
    let (token, name_key) = derive(&key);
    let value = match hidden {
        None => token.to_vec(),
        Some(name) => {
            let mut nonce = [0u8; NONCE_LEN];
            crate::random(&mut nonce);
            let key = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &name_key[..]).ok()?);
            let mut sealed = name.as_bytes().to_vec();
            key.seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(&token[..]),
                &mut sealed,
            )
            .ok()?;
            let mut value = nonce.to_vec();
            value.extend_from_slice(&sealed);
            value
        }
    };
    let mut record = vec![RECORD, u8::try_from(value.len()).ok()?];
    record.extend_from_slice(&value);
    Some(record)
}

/// The phone's side: whether `signature` is the one of the code `url` over `auth`.
pub fn verify(url: &str, auth: &[u8], signature: &[u8]) -> bool {
    let Some(key) = url
        .strip_prefix(URL)
        .and_then(|key| URL_SAFE_NO_PAD.decode(key).ok())
    else {
        return false;
    };
    let Some(point) = key.get(VERSION.len()..) else {
        return false;
    };
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point)
        .verify(auth, signature)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Endpoint, Kind};

    fn hidden_info() -> Vec<u8> {
        // Hidden: the visibility bit set, sixteen bytes, no name.
        let mut info = vec![0x10 | (Kind::Phone.bits() << 1)];
        info.extend_from_slice(&[7u8; 16]);
        info
    }

    #[test]
    fn the_code_carries_a_compressed_key_after_two_zeros() {
        let qr = QrKey::new().expect("a key");
        let url = qr.url();
        let key = URL_SAFE_NO_PAD
            .decode(url.strip_prefix(URL).expect("the address"))
            .expect("base64");
        assert_eq!(key.len(), 35);
        assert_eq!(&key[..2], &[0, 0]);
        assert!(matches!(key[2], 2 | 3), "a compressed point");
        assert_ne!(QrKey::new().expect("another").url(), url, "a key per code");
    }

    #[test]
    fn a_visible_phone_that_scanned_the_code_is_recognized() {
        let qr = QrKey::new().expect("a key");
        let mut info = Endpoint::new("Galaxy S24", Kind::Phone).info();
        assert_eq!(qr.scanned(&info), None, "nothing scanned");
        info.extend(record_of_scan(&qr.url(), None).expect("a record"));
        assert_eq!(qr.scanned(&info), Some(Scanned::Visible));
        let other = QrKey::new().expect("another code");
        assert_eq!(other.scanned(&info), None, "another code's phone");
    }

    #[test]
    fn a_hidden_phone_that_scanned_the_code_gives_its_name_sealed() {
        let qr = QrKey::new().expect("a key");
        let mut info = hidden_info();
        info.extend(record_of_scan(&qr.url(), Some("Galaxy S24")).expect("a record"));
        assert_eq!(
            qr.scanned(&info),
            Some(Scanned::Hidden(String::from("Galaxy S24")))
        );
        let other = QrKey::new().expect("another code");
        assert_eq!(other.scanned(&info), None, "sealed for another code");
        // Broken records are only not recognized.
        let mut cut = hidden_info();
        cut.extend_from_slice(&[RECORD, 40, 1, 2, 3]);
        assert_eq!(qr.scanned(&cut), None);
        assert_eq!(qr.scanned(&[0x10]), None);
    }

    #[test]
    fn the_signature_is_the_codes() {
        let qr = QrKey::new().expect("a key");
        let auth = [9u8; 32];
        let signature = qr.sign(&auth).expect("signed");
        assert_eq!(signature.len(), 64, "R and S");
        assert!(verify(&qr.url(), &auth, &signature));
        assert!(!verify(&qr.url(), &[8u8; 32], &signature));
        assert!(!verify(
            &QrKey::new().expect("another").url(),
            &auth,
            &signature
        ));
    }
}
