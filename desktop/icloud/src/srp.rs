//! Apple's SRP-6a, as iCloud.com's sign-in page does it (ADR 0077): RFC 5054's 2048-bit group,
//! SHA-256, the password hashed then stretched with PBKDF2-HMAC-SHA-256 (`s2k` takes the hash's
//! bytes, `s2k_fo` its hexadecimal text), `x = H(salt | H(":" | key))` without the account's name,
//! and the proofs `M1 = H(H(N) ^ H(g) | H(I) | salt | A | B | K)`, `M2 = H(A | M1 | K)`, every
//! number padded to 256 bytes. Written after rclone's `api/srp.go` and pyicloud's
//! `srp_password.py`; the values of the tests were computed by an independent implementation
//! in Python (`pow`, `hashlib`).
//!
//! The arithmetic is crypto-bigint's, in constant time; the secrets are wiped when dropped.

use crypto_bigint::modular::runtime_mod::{DynResidue, DynResidueParams};
use crypto_bigint::{Encoding as _, U2048, Zero as _};
use hmac::{Hmac, Mac as _};
use sha2::{Digest as _, Sha256};
use zeroize::{Zeroize as _, Zeroizing};

/// The group's prime, RFC 5054 appendix A, 2048 bits.
pub const N_HEX: &str = concat!(
    "AC6BDB41324A9A9BF166DE5E1389582FAF72B6651987EE07FC3192943DB56050",
    "A37329CBB4A099ED8193E0757767A13DD52312AB4B03310DCD7F48A9DA04FD50",
    "E8083969EDB767B0CF6095179A163AB3661A05FBD5FAAAE82918A9962F0B93B8",
    "55F97993EC975EEAA80D740ADBF4FF747359D041D5C33EA71D281E446B14773B",
    "CA97B43A23FB801676BD207A436C6481F1D2B9078717461A5B9D32E688F87748",
    "544523B524B0D57D5EA77A2775D2ECFA032CFBDBF52FB37861602790",
    "04E57AE6AF874E7303CE53299CCC041C7BC308D82A5698F3A8D0C38271AE35F8",
    "E9DBFBB694B5C803D89F7AE435DE236D525F54759B65E372FCD68EF20FA7111F",
    "9E4AFF73",
);

/// The length of every padded number.
pub const LEN: usize = 256;

/// The most PBKDF2 rounds accepted from the server: Apple asks some tens of thousands; a
/// server asking more is not spent a minute of the processor on.
pub const MAX_ITERATIONS: u32 = 1_000_000;

/// The protocols the client offers, in Apple's names.
pub const PROTOCOLS: [&str; 2] = ["s2k", "s2k_fo"];

/// What can go wrong with the server's values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SrpError {
    #[error("unknown protocol")]
    Protocol,
    #[error("iteration count out of bounds")]
    Iterations,
    #[error("server value out of range")]
    Value,
    #[error("no randomness")]
    Random,
}

pub(crate) fn prime() -> U2048 {
    U2048::from_be_hex(N_HEX)
}

fn params() -> DynResidueParams<{ U2048::LIMBS }> {
    DynResidueParams::new(&prime())
}

fn sha(parts: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}

/// A 2048-bit number from at most 256 bytes, big endian.
fn number(bytes: &[u8]) -> Option<U2048> {
    if bytes.len() > LEN {
        return None;
    }
    let mut padded = [0u8; LEN];
    padded[LEN - bytes.len()..].copy_from_slice(bytes);
    Some(U2048::from_be_bytes(padded))
}

fn residue(value: &U2048) -> DynResidue<{ U2048::LIMBS }> {
    DynResidue::new(value, params())
}

/// `k = H(N | PAD(g))`.
fn multiplier() -> U2048 {
    let g = U2048::from_u8(2).to_be_bytes();
    let k = sha(&[&prime().to_be_bytes(), &g]);
    number(&k).unwrap_or(U2048::ZERO)
}

/// The password's key: SHA-256 of the password, as bytes (`s2k`) or as lower-case hexadecimal
/// text (`s2k_fo`), stretched by PBKDF2-HMAC-SHA-256 over `salt`, `iterations` times, 32 bytes.
pub fn derive(
    password: &str,
    salt: &[u8],
    iterations: u32,
    protocol: &str,
) -> Result<Zeroizing<[u8; 32]>, SrpError> {
    if iterations == 0 || iterations > MAX_ITERATIONS {
        return Err(SrpError::Iterations);
    }
    let hashed = Zeroizing::new(sha(&[password.as_bytes()]));
    let input: Zeroizing<Vec<u8>> = match protocol {
        "s2k" => Zeroizing::new(hashed.to_vec()),
        "s2k_fo" => Zeroizing::new(hex(&*hashed).into_bytes()),
        _ => return Err(SrpError::Protocol),
    };
    Ok(Zeroizing::new(pbkdf2(&input, salt, iterations)))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}

/// PBKDF2-HMAC-SHA-256 for one block of 32 bytes (RFC 8018).
fn pbkdf2(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let Ok(mac) = Hmac::<Sha256>::new_from_slice(password) else {
        return [0; 32];
    };
    let mut first = mac.clone();
    first.update(salt);
    first.update(&1u32.to_be_bytes());
    let mut block: [u8; 32] = first.finalize().into_bytes().into();
    let mut out = block;
    for _ in 1..iterations {
        let mut next = mac.clone();
        next.update(&block);
        block = next.finalize().into_bytes().into();
        for (o, b) in out.iter_mut().zip(block) {
            *o ^= b;
        }
    }
    block.zeroize();
    out
}

/// `x = H(salt | H(":" | key))`.
pub(crate) fn private_x(salt: &[u8], key: &[u8; 32]) -> U2048 {
    let inner = Zeroizing::new(sha(&[b":", key]));
    let x = Zeroizing::new(sha(&[salt, &*inner]));
    number(&*x).unwrap_or(U2048::ZERO)
}

/// `u = H(PAD(A) | PAD(B))`.
pub(crate) fn scrambler(a: &[u8; LEN], b: &[u8; LEN]) -> U2048 {
    number(&sha(&[a, b])).unwrap_or(U2048::ZERO)
}

/// The proofs from the shared key `K`.
pub(crate) fn proofs(
    account: &str,
    salt: &[u8],
    a: &[u8; LEN],
    b: &[u8; LEN],
    key: &[u8; 32],
) -> ([u8; 32], [u8; 32]) {
    let hn = sha(&[&prime().to_be_bytes()]);
    let hg = sha(&[&U2048::from_u8(2).to_be_bytes()]);
    let mut xor = [0u8; 32];
    for (i, x) in xor.iter_mut().enumerate() {
        *x = hn[i] ^ hg[i];
    }
    let hi = sha(&[account.as_bytes()]);
    let m1 = sha(&[&xor, &hi, salt, a, b, key]);
    let m2 = sha(&[a, &m1, key]);
    (m1, m2)
}

/// The client's side of one sign-in.
pub struct Client {
    secret: Zeroizing<[u8; 32]>,
    public: [u8; LEN],
}

/// The proofs sent to `signin/complete`.
pub struct Proofs {
    pub m1: [u8; 32],
    pub m2: [u8; 32],
}

impl Client {
    /// A client with a fresh random secret.
    pub fn new() -> Result<Self, SrpError> {
        let mut secret = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut *secret).map_err(|_| SrpError::Random)?;
        Ok(Self::with_secret(*secret))
    }

    /// A client with a given secret (the tests').
    pub fn with_secret(secret: [u8; 32]) -> Self {
        let a = number(&secret).unwrap_or(U2048::ZERO);
        let public = residue(&U2048::from_u8(2))
            .pow_bounded_exp(&a, 256)
            .retrieve()
            .to_be_bytes();
        Self {
            secret: Zeroizing::new(secret),
            public,
        }
    }

    /// `A`, padded: what `signin/init` takes in Base64.
    pub fn public(&self) -> &[u8; LEN] {
        &self.public
    }

    /// The proofs for the server's `salt` and `B` and the password's `key` (`derive`).
    /// `account` is the Apple ID as sent to `signin/init`.
    pub fn prove(
        &self,
        account: &str,
        salt: &[u8],
        server: &[u8],
        key: &[u8; 32],
    ) -> Result<Proofs, SrpError> {
        let b = number(server).ok_or(SrpError::Value)?;
        let modulus = prime();
        // B must be in 1..N-1, and not 0 modulo N.
        if bool::from(b.is_zero()) || b >= modulus {
            return Err(SrpError::Value);
        }
        let b_padded = b.to_be_bytes();
        let u = scrambler(&self.public, &b_padded);
        if bool::from(u.is_zero()) {
            return Err(SrpError::Value);
        }
        let x = private_x(salt, key);
        let a = number(&*self.secret).ok_or(SrpError::Value)?;
        let g = residue(&U2048::from_u8(2));
        // S = (B - k * g^x) ^ (a + u * x) mod N
        let base = residue(&b) - residue(&multiplier()) * g.pow_bounded_exp(&x, 256);
        let exponent = a.wrapping_add(&u.wrapping_mul(&x));
        let shared = Zeroizing::new(
            base.pow_bounded_exp(&exponent, 520)
                .retrieve()
                .to_be_bytes(),
        );
        let key = Zeroizing::new(sha(&[&*shared]));
        let (m1, m2) = proofs(account, salt, &self.public, &b_padded, &key);
        Ok(Proofs { m1, m2 })
    }
}

/// The server's side, for the fake iCloud server: the value it stores for a password and the answer to
/// one client.
#[cfg(any(test, feature = "fake"))]
pub mod server {
    use super::*;

    /// `v = g^x`, kept by the server instead of the password.
    pub fn stored(salt: &[u8], key: &[u8; 32]) -> U2048 {
        residue(&U2048::from_u8(2))
            .pow_bounded_exp(&private_x(salt, key), 256)
            .retrieve()
    }

    /// One sign-in on the server's side.
    pub struct Server {
        secret: U2048,
        public: [u8; LEN],
        stored: U2048,
    }

    impl Server {
        /// `B = k * v + g^b` for the secret `b`.
        pub fn new(stored: U2048, secret: [u8; 32]) -> Self {
            let b = number(&secret).unwrap_or(U2048::ZERO);
            let g = residue(&U2048::from_u8(2));
            let public = (residue(&multiplier()) * residue(&stored) + g.pow_bounded_exp(&b, 256))
                .retrieve()
                .to_be_bytes();
            Self {
                secret: b,
                public,
                stored,
            }
        }

        pub fn public(&self) -> &[u8; LEN] {
            &self.public
        }

        /// The proofs the client must send for `A`, or `None` when `A` is 0 modulo N.
        pub fn expected(&self, account: &str, salt: &[u8], client: &[u8]) -> Option<Proofs> {
            let a = number(client)?;
            if bool::from(a.is_zero()) || a >= prime() {
                return None;
            }
            let a_padded = a.to_be_bytes();
            let u = scrambler(&a_padded, &self.public);
            // S = (A * v^u) ^ b mod N
            let shared = (residue(&a) * residue(&self.stored).pow_bounded_exp(&u, 256))
                .pow_bounded_exp(&self.secret, 256)
                .retrieve()
                .to_be_bytes();
            let key = sha(&[&shared]);
            let (m1, m2) = proofs(account, salt, &a_padded, &self.public, &key);
            Some(Proofs { m1, m2 })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbkdf2_matches_rfc_7914s_vector() {
        // RFC 7914, section 11: PBKDF2-HMAC-SHA256 ("passwd", "salt", 1), first 32 bytes.
        assert_eq!(
            hex(&pbkdf2(b"passwd", b"salt", 1)),
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc"
        );
    }

    #[test]
    fn the_password_key_follows_the_protocol() {
        let salt = b"pepper-and-salt!";
        let s2k = derive("hunter2", salt, 1000, "s2k").expect("s2k");
        let s2k_fo = derive("hunter2", salt, 1000, "s2k_fo").expect("s2k_fo");
        // Python: hashlib.pbkdf2_hmac("sha256", hashlib.sha256(b"hunter2").digest(), salt, 1000)
        assert_eq!(
            hex(&*s2k),
            "be0233cd9f9243e523a22f81ce07e4540c35966f7f8a48715ada32cb18c997cd"
        );
        // Python: the same over hashlib.sha256(b"hunter2").hexdigest().encode()
        assert_eq!(
            hex(&*s2k_fo),
            "d6c8b2f2796d5c142da0bc3055aed0a8e0228b1e898ba4a54e6ff47aa3a7508c"
        );
        assert_eq!(
            derive("x", salt, 0, "s2k").err(),
            Some(SrpError::Iterations)
        );
        assert_eq!(
            derive("x", salt, MAX_ITERATIONS + 1, "s2k").err(),
            Some(SrpError::Iterations)
        );
        assert_eq!(
            derive("x", salt, 10, "s2k_x").err(),
            Some(SrpError::Protocol)
        );
    }

    #[test]
    fn the_proofs_match_an_independent_implementation() {
        // Computed in Python with pow() and hashlib, after rclone's srp.go: a = 0x11 * 32,
        // b = 0x22 * 32, salt "saltsaltsaltsalt", key from s2k with 1000 iterations.
        let salt = b"saltsaltsaltsalt";
        let key = derive("correct horse", salt, 1000, "s2k").expect("key");
        let client = Client::with_secret([0x11; 32]);
        let server = server::Server::new(server::stored(salt, &key), [0x22; 32]);
        let proofs = client
            .prove("ada@example.org", salt, server.public(), &key)
            .expect("proofs");
        let expected = server
            .expected("ada@example.org", salt, client.public())
            .expect("expected");
        assert_eq!(proofs.m1, expected.m1);
        assert_eq!(proofs.m2, expected.m2);
        assert_eq!(hex(&client.public()[..8]), PY_A_HEAD);
        assert_eq!(hex(&proofs.m1), PY_M1);
        assert_eq!(hex(&proofs.m2), PY_M2);
    }

    #[test]
    fn a_wrong_password_gives_other_proofs() {
        let salt = b"saltsaltsaltsalt";
        let good = derive("correct horse", salt, 10, "s2k").expect("key");
        let bad = derive("correct hors", salt, 10, "s2k").expect("key");
        let client = Client::new().expect("client");
        let server = server::Server::new(server::stored(salt, &good), [7; 32]);
        let proofs = client
            .prove("ada@example.org", salt, server.public(), &bad)
            .expect("proofs");
        let expected = server
            .expected("ada@example.org", salt, client.public())
            .expect("expected");
        assert_ne!(proofs.m1, expected.m1);
    }

    #[test]
    fn a_server_value_of_zero_or_past_the_prime_is_refused() {
        let key = [1u8; 32];
        let client = Client::with_secret([3; 32]);
        assert_eq!(
            client.prove("a", b"s", &[0u8; LEN], &key).err(),
            Some(SrpError::Value)
        );
        assert_eq!(
            client.prove("a", b"s", &prime().to_be_bytes(), &key).err(),
            Some(SrpError::Value)
        );
        assert_eq!(
            client.prove("a", b"s", &[1u8; LEN + 1], &key).err(),
            Some(SrpError::Value)
        );
    }

    const PY_A_HEAD: &str = "24d1e3e550122e1d";
    const PY_M1: &str = "84c15277288dbfa8ff2a8f6252b0cb8da7c2f4b36418e104d8a85ccd6aac1767";
    const PY_M2: &str = "099461be1be912cc3d1ace33ed23e2f7d4b61bde65463152ead3bcee27339f9a";
}
