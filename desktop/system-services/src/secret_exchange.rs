//! gcr's secret exchange, `sx-aes-1` (lot UX-04): how a password typed in the keyring's
//! prompter goes back to the program that asked, so that it never crosses the session bus in
//! clear. Each side sends a Diffie-Hellman public value on the 1536-bit group of IKE (RFC 3526,
//! generator 2); the key is HKDF with SHA-256 over the shared value (as gcr writes it: without
//! zero bytes in front), without salt nor info, 16 bytes; the secret is AES-128 in CBC under a
//! fresh IV, padded as PKCS #7. A message is a small key file:
//!
//! ```text
//! [sx-aes-1]
//! public=<base64>
//! secret=<base64>
//! iv=<base64>
//! ```
//!
//! The arithmetic and the ciphers are RustCrypto's (`crypto-bigint`, `hkdf`, `aes`, `cbc`);
//! what is here is the format and the order. Checked against values computed by other
//! implementations (the tests) and against gcr itself (`tests/prompter.rs`).

use aes::cipher::block_padding::Pkcs7;
use aes::cipher::{BlockDecryptMut as _, BlockEncryptMut as _, KeyIvInit as _};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use crypto_bigint::modular::runtime_mod::{DynResidue, DynResidueParams};
use crypto_bigint::{Encoding as _, U1536};
use zeroize::{Zeroize as _, Zeroizing};

use crate::secret::Secret;

/// The protocol's name, the group of the key file.
pub const PROTOCOL: &str = "sx-aes-1";

/// The prime's length in bytes: the length of a public value and of the shared one.
const LENGTH: usize = 192;
const KEY: usize = 16;
const IV: usize = 16;

/// The longest message read, in bytes: a public value and a password fit many times over.
const MAX_MESSAGE: usize = 16 * 1024;

/// The prime of the 1536-bit MODP group of IKE (RFC 3526, group 5), `ietf-ike-grp-modp-1536`
/// in gcr.
const PRIME: U1536 = U1536::from_be_hex(concat!(
    "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD1",
    "29024E088A67CC74020BBEA63B139B22514A08798E3404DD",
    "EF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245",
    "E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED",
    "EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3D",
    "C2007CB8A163BF0598DA48361C55D39A69163FA8FD24CF5F",
    "83655D23DCA3AD961C62F356208552BB9ED529077096966D",
    "670C354E4ABC9804F1746C08CA237327FFFFFFFFFFFFFFFF",
));

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Problem {
    #[error("no random numbers: {0}")]
    Random(String),
    #[error("not a message of the secret exchange")]
    Malformed,
    #[error("a public value that gives the key away")]
    WeakKey,
    #[error("no key agreed yet")]
    NoKey,
    #[error("a secret that does not decrypt")]
    Cipher,
}

pub type Result<T> = std::result::Result<T, Problem>;

/// One side of an exchange: its own key pair, and the key agreed once the other side's public
/// value came. The private value and the key are overwritten when it is dropped.
pub struct Exchange {
    private: Zeroizing<[u8; LENGTH]>,
    public: [u8; LENGTH],
    key: Option<Zeroizing<[u8; KEY]>>,
}

impl std::fmt::Debug for Exchange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Exchange")
            .field("agreed", &self.key.is_some())
            .finish_non_exhaustive()
    }
}

fn random(bytes: &mut [u8]) -> Result<()> {
    use std::io::Read as _;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(bytes))
        .map_err(|error| Problem::Random(error.to_string()))
}

/// `base` to the power `exponent`, modulo the prime.
fn power(base: &U1536, exponent: &U1536) -> U1536 {
    let params = DynResidueParams::new(&PRIME);
    DynResidue::new(base, params).pow(exponent).retrieve()
}

/// A number from its big-endian bytes, as long as the prime at most.
fn number(bytes: &[u8]) -> Option<U1536> {
    let bytes = match bytes.iter().position(|byte| *byte != 0) {
        Some(first) => &bytes[first..],
        None => &[],
    };
    if bytes.len() > LENGTH {
        return None;
    }
    let mut padded = Zeroizing::new([0u8; LENGTH]);
    padded[LENGTH - bytes.len()..].copy_from_slice(bytes);
    Some(U1536::from_be_slice(padded.as_slice()))
}

impl Exchange {
    /// A side with a key pair of its own, from the kernel's random numbers. Without them
    /// there is no exchange: nothing is drawn from anything weaker.
    pub fn new() -> Result<Self> {
        let mut private = Zeroizing::new([0u8; LENGTH]);
        random(private.as_mut_slice())?;
        Ok(Self::with_private(private))
    }

    /// A side whose private value is `private`, its top bit cleared (below the prime then).
    fn with_private(mut private: Zeroizing<[u8; LENGTH]>) -> Self {
        private[0] &= 0x7F;
        let exponent = Zeroizing::new(U1536::from_be_slice(private.as_slice()));
        let public = power(&U1536::from_u8(2), &exponent).to_be_bytes();
        Self {
            private,
            public,
            key: None,
        }
    }

    /// Whether the key is agreed: the other side's public value was received.
    pub fn agreed(&self) -> bool {
        self.key.is_some()
    }

    /// The key from the other side's public value. Refused: 0, 1 and the prime less one (the
    /// shared value would be known to anyone), and anything not below the prime.
    fn agree(&mut self, peer: &[u8]) -> Result<()> {
        let peer = number(peer).ok_or(Problem::WeakKey)?;
        let one = U1536::ONE;
        let last = PRIME.wrapping_sub(&one);
        if peer <= one || peer >= last {
            return Err(Problem::WeakKey);
        }
        let exponent = Zeroizing::new(U1536::from_be_slice(self.private.as_slice()));
        let shared = Zeroizing::new(power(&peer, &exponent).to_be_bytes());
        // What gcr hashes: the shared value as its number is written, without the zero bytes
        // in front (one time in 256 there is one). Padded to the prime's length, as other
        // protocols do, the key differs then and gcr reads nothing: seen with the real
        // `pinentry-gnome3` (gcr 3) and `gcr4-ssh-askpass` (gcr 4), see `tests/prompter.rs`.
        let first = shared.iter().position(|byte| *byte != 0);
        let written = &shared[first.unwrap_or(LENGTH - 1)..];
        let mut key = Zeroizing::new([0u8; KEY]);
        hkdf::Hkdf::<sha2::Sha256>::new(None, written)
            .expand(&[], key.as_mut_slice())
            .map_err(|_| Problem::Cipher)?;
        self.key = Some(key);
        Ok(())
    }

    /// Reads the other side's message: its public value agrees the key, the first time; the
    /// secret it carries, if any, is returned.
    pub fn receive(&mut self, message: &str) -> Result<Option<Secret>> {
        let fields = parse(message)?;
        if self.key.is_none() {
            let public = fields.public.as_deref().ok_or(Problem::Malformed)?;
            self.agree(public)?;
        }
        let (Some(secret), Some(iv)) = (fields.secret, fields.iv) else {
            return Ok(None);
        };
        let key = self.key.as_ref().ok_or(Problem::NoKey)?;
        if iv.len() != IV {
            return Err(Problem::Malformed);
        }
        let cipher = cbc::Decryptor::<aes::Aes128>::new_from_slices(key.as_slice(), &iv)
            .map_err(|_| Problem::Cipher)?;
        let mut plain = cipher
            .decrypt_padded_vec_mut::<Pkcs7>(&secret)
            .map_err(|_| Problem::Cipher)?;
        let text = String::from_utf8(std::mem::take(&mut plain)).map_err(|error| {
            let mut bytes = error.into_bytes();
            bytes.zeroize();
            Problem::Cipher
        })?;
        Ok(Some(Secret::new(text)))
    }

    /// This side's message: its public value, and `secret` under the agreed key when there
    /// is one to send.
    pub fn send(&self, secret: Option<&Secret>) -> Result<String> {
        let mut iv = [0u8; IV];
        if secret.is_some() {
            random(&mut iv)?;
        }
        self.send_with(secret, iv)
    }

    fn send_with(&self, secret: Option<&Secret>, iv: [u8; IV]) -> Result<String> {
        let mut message = format!("[{PROTOCOL}]\npublic={}\n", STANDARD.encode(self.public()));
        if let Some(secret) = secret {
            let key = self.key.as_ref().ok_or(Problem::NoKey)?;
            let cipher = cbc::Encryptor::<aes::Aes128>::new_from_slices(key.as_slice(), &iv)
                .map_err(|_| Problem::Cipher)?;
            let sealed = cipher.encrypt_padded_vec_mut::<Pkcs7>(secret.as_str().as_bytes());
            message.push_str(&format!(
                "secret={}\niv={}\n",
                STANDARD.encode(sealed),
                STANDARD.encode(iv)
            ));
        }
        Ok(message)
    }

    /// The public value as gcr writes it: without the zeros in front.
    fn public(&self) -> &[u8] {
        let first = self.public.iter().position(|byte| *byte != 0);
        &self.public[first.unwrap_or(LENGTH - 1)..]
    }
}

#[derive(Default)]
struct Fields {
    public: Option<Vec<u8>>,
    secret: Option<Vec<u8>>,
    iv: Option<Vec<u8>>,
}

/// The fields of a message: one group, `[sx-aes-1]`, and its keys in base64.
fn parse(message: &str) -> Result<Fields> {
    if message.len() > MAX_MESSAGE {
        return Err(Problem::Malformed);
    }
    let mut fields = Fields::default();
    let mut inside = false;
    for line in message.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(group) = line.strip_prefix('[') {
            if group.strip_suffix(']') != Some(PROTOCOL) || inside {
                return Err(Problem::Malformed);
            }
            inside = true;
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(Problem::Malformed)?;
        if !inside {
            return Err(Problem::Malformed);
        }
        let value = STANDARD
            .decode(value.trim())
            .map_err(|_| Problem::Malformed)?;
        match key.trim() {
            "public" => fields.public = Some(value),
            "secret" => fields.secret = Some(value),
            "iv" => fields.iv = Some(value),
            // A key of a later version: not ours to refuse.
            _ => {}
        }
    }
    if !inside {
        return Err(Problem::Malformed);
    }
    Ok(fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(seed: u8) -> Exchange {
        let mut private = Zeroizing::new([0u8; LENGTH]);
        for (at, byte) in private.iter_mut().enumerate() {
            *byte = seed
                .wrapping_mul(31)
                .wrapping_add((at as u8).wrapping_mul(7))
                ^ 0x5A;
        }
        Exchange::with_private(private)
    }

    #[test]
    fn two_sides_agree_and_the_secret_crosses_sealed() {
        let (mut prompter, mut keyring) = (fixed(1), fixed(2));
        // The prompter speaks first, the keyring answers, then the password goes back.
        let hello = prompter.send(None).unwrap();
        assert!(hello.starts_with("[sx-aes-1]\npublic="), "{hello}");
        assert_eq!(keyring.receive(&hello), Ok(None));
        assert_eq!(prompter.receive(&keyring.send(None).unwrap()), Ok(None));
        assert!(prompter.agreed() && keyring.agreed());
        for password in [
            "",
            "s3cret",
            "seize octets pile",
            "un mot de passe plus long, é à ü",
        ] {
            let secret = Secret::new(password.to_owned());
            let sealed = prompter.send(Some(&secret)).unwrap();
            assert!(!sealed.contains(password) || password.is_empty());
            assert_eq!(keyring.receive(&sealed), Ok(Some(secret)), "{password}");
        }
        // Two sealings of one password differ: a fresh IV each time.
        let secret = Secret::new("s3cret".to_owned());
        assert_ne!(
            prompter.send(Some(&secret)).unwrap(),
            prompter.send(Some(&secret)).unwrap()
        );
        // A third party that saw everything, with a key pair of its own, reads nothing.
        let mut other = fixed(3);
        let _ = other.receive(&prompter.send(None).unwrap());
        let sealed = prompter.send(Some(&secret)).unwrap();
        assert_ne!(other.receive(&sealed), Ok(Some(secret)));
    }

    #[test]
    fn nothing_is_sealed_before_the_key_and_a_weak_public_value_is_refused() {
        let mut side = fixed(1);
        let secret = Secret::new("s3cret".to_owned());
        assert_eq!(side.send(Some(&secret)), Err(Problem::NoKey));
        let prime_less_one = PRIME.wrapping_sub(&U1536::ONE).to_be_bytes();
        for weak in [
            vec![],
            vec![0],
            vec![1],
            prime_less_one.to_vec(),
            PRIME.to_be_bytes().to_vec(),
            vec![0xFF; LENGTH + 1],
        ] {
            let message = format!("[sx-aes-1]\npublic={}\n", STANDARD.encode(&weak));
            assert_eq!(side.receive(&message), Err(Problem::WeakKey), "{weak:?}");
            assert!(!side.agreed());
        }
        for malformed in [
            "",
            "public=AAAA\n",
            "[sx-aes-2]\npublic=AAAA\n",
            "[sx-aes-1]\n",
            "[sx-aes-1]\npublic=???\n",
            "[sx-aes-1]\npublic\n",
        ] {
            assert_eq!(
                side.receive(malformed),
                Err(Problem::Malformed),
                "{malformed:?}"
            );
        }
        // The key once agreed stays: a later public value does not change it.
        let mut keyring = fixed(2);
        side.receive(&keyring.send(None).unwrap()).unwrap();
        keyring.receive(&side.send(None).unwrap()).unwrap();
        let _ = side.receive(&fixed(3).send(None).unwrap());
        let sealed = side.send(Some(&secret)).unwrap();
        assert_eq!(keyring.receive(&sealed), Ok(Some(secret)));
        // A secret that was tampered with does not decrypt into something else quietly.
        let tampered = sealed.replace("secret=", "secret=AAAA");
        assert!(matches!(
            keyring.receive(&tampered),
            Err(Problem::Cipher | Problem::Malformed)
        ));
    }

    /// The same values from other implementations: the powers and HKDF computed by Python
    /// (`pow`, `hmac`, `hashlib`), the sealing by `openssl enc -aes-128-cbc`. The peer is
    /// chosen so that the shared value starts with a zero byte: it is hashed without it, as
    /// gcr does.
    #[test]
    fn the_key_and_the_sealing_are_those_of_other_implementations() {
        use sha2::Digest as _;
        let mut side = fixed(1);
        let ours = sha2::Sha256::digest(side.public());
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(&ours),
            "831e6d5f851ffaf3ac0d8ade3585acd5078adaa4dd6f036e7c72307fd80e4076"
        );
        // The peer's public value: 2 to the power 260.
        let peer = "[sx-aes-1]\npublic=EAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n";
        assert_eq!(side.receive(peer), Ok(None));
        let key = side.key.as_ref().unwrap();
        assert_eq!(hex(key.as_slice()), "5049196aa3faa64bf5bb0988fb2b6d6e");
        let iv: [u8; IV] = std::array::from_fn(|at| at as u8);
        let secret = Secret::new("mot de passe é".to_owned());
        let sealed = side.send_with(Some(&secret), iv).unwrap();
        assert!(
            sealed.ends_with("secret=3VvTRTkWDhFoXNpF9R0Tug==\niv=AAECAwQFBgcICQoLDA0ODw==\n"),
            "{sealed}"
        );
    }
}
