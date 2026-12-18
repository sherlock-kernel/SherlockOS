//! The computer's own certificate, self-signed as KDE Connect makes its own: the subject's
//! common name is the device id, its organisation « KDE », its unit « KDE Connect »; valid from a
//! year ago (a phone whose clock is late still takes it) for ten years. The key is ECDSA on
//! P-256, as Valent makes its own; KDE Connect makes P-384 or RSA keys, and accepts any.
//!
//! The private key never goes to a file: the daemon keeps it in the keyring (`Own::to_secret`,
//! `Own::from_secret`) and the memory that held it is overwritten when dropped.
//!
//! A certificate's fingerprint (`fingerprint`) is the SHA-256 of its DER: what a pairing pins.

use std::time::{SystemTime, UNIX_EPOCH};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// The computer's certificate and key.
pub struct Own {
    certificate: Vec<u8>,
    key: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for Own {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Own")
            .field("fingerprint", &fingerprint(&self.certificate))
            .finish_non_exhaustive()
    }
}

/// Why the certificate could not be made or read.
#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<rcgen::Error> for Error {
    fn from(error: rcgen::Error) -> Self {
        Error(error.to_string())
    }
}

impl Own {
    /// A new key and its certificate for `device_id`.
    pub fn generate(device_id: &str) -> Result<Own, Error> {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
        let mut params = rcgen::CertificateParams::default();
        let mut name = rcgen::DistinguishedName::new();
        name.push(rcgen::DnType::CommonName, device_id);
        name.push(rcgen::DnType::OrganizationName, "KDE");
        name.push(rcgen::DnType::OrganizationalUnitName, "KDE Connect");
        params.distinguished_name = name;
        let year = this_year();
        params.not_before = rcgen::date_time_ymd(year - 1, 1, 1);
        params.not_after = rcgen::date_time_ymd(year + 10, 1, 1);
        let mut serial = [0u8; 16];
        serial.copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..16]);
        serial[0] &= 0x7f;
        params.serial_number = Some(rcgen::SerialNumber::from_slice(&serial));
        let certificate = params.self_signed(&key)?;
        Ok(Own {
            certificate: certificate.der().to_vec(),
            key: Zeroizing::new(key.serialize_der()),
        })
    }

    /// The certificate, DER.
    pub fn certificate(&self) -> &[u8] {
        &self.certificate
    }

    /// The device id the certificate was made for.
    pub fn device_id(&self) -> Option<String> {
        crate::der::fields(&self.certificate)?.common_name
    }

    /// What rustls is given.
    pub fn chain(&self) -> Vec<CertificateDer<'static>> {
        vec![CertificateDer::from(self.certificate.clone())]
    }

    pub fn private_key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.to_vec()))
    }

    /// Key and certificate in one secret for the keyring: the length of the key on 4 bytes
    /// (big-endian), the key (PKCS #8), the certificate.
    pub fn to_secret(&self) -> Zeroizing<Vec<u8>> {
        let mut secret = Zeroizing::new(Vec::with_capacity(
            4 + self.key.len() + self.certificate.len(),
        ));
        let length = u32::try_from(self.key.len()).unwrap_or(u32::MAX);
        secret.extend_from_slice(&length.to_be_bytes());
        secret.extend_from_slice(&self.key);
        secret.extend_from_slice(&self.certificate);
        secret
    }

    /// Reads what `to_secret` gave; checks that the key and the certificate go together by
    /// building a TLS server with them.
    pub fn from_secret(secret: &[u8]) -> Result<Own, Error> {
        let bad = || Error("not a key and certificate".into());
        let length: [u8; 4] = secret
            .get(..4)
            .ok_or_else(bad)?
            .try_into()
            .map_err(|_| bad())?;
        let length = usize::try_from(u32::from_be_bytes(length)).map_err(|_| bad())?;
        let key = secret.get(4..4 + length).ok_or_else(bad)?;
        let certificate = secret.get(4 + length..).ok_or_else(bad)?;
        crate::der::fields(certificate).ok_or_else(bad)?;
        let own = Own {
            certificate: certificate.to_vec(),
            key: Zeroizing::new(key.to_vec()),
        };
        crate::tls::check_own(&own).map_err(|e| Error(e.to_string()))?;
        Ok(own)
    }
}

/// The SHA-256 of a certificate's DER, in hexadecimal pairs: `ab:cd:…`.
pub fn fingerprint(der: &[u8]) -> String {
    Sha256::digest(der)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// The year now, UTC.
fn this_year() -> i32 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    year_of_day(days)
}

/// The civil year of a day counted from 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn year_of_day(days: i64) -> i32 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    i32::try_from(year).unwrap_or(2026)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years_are_counted() {
        assert_eq!(year_of_day(0), 1970);
        assert_eq!(year_of_day(20_089), 2025);
        assert_eq!(year_of_day(20_818), 2026);
        assert_eq!(year_of_day(20_819), 2027);
    }

    #[test]
    fn the_certificate_names_the_device_and_goes_through_the_keyring() {
        let id = crate::identity::new_device_id();
        let own = Own::generate(&id).unwrap();
        assert_eq!(own.device_id().as_deref(), Some(id.as_str()));
        let back = Own::from_secret(&own.to_secret()).unwrap();
        assert_eq!(back.certificate(), own.certificate());
        assert!(!format!("{own:?}").contains("key:"));
        assert!(Own::from_secret(&[0, 0, 0, 200, 1, 2]).is_err());
        let other = Own::generate(&id).unwrap();
        let mut mixed = own.to_secret();
        let length = own.key.len();
        mixed.truncate(4 + length);
        mixed.extend_from_slice(other.certificate());
        assert!(
            Own::from_secret(&mixed).is_err(),
            "a key with another's certificate"
        );
    }

    #[test]
    fn a_fingerprint_is_the_sha_256_of_the_der() {
        assert_eq!(
            fingerprint(b""),
            "e3:b0:c4:42:98:fc:1c:14:9a:fb:f4:c8:99:6f:b9:24:27:ae:41:e4:64:9b:93:4c:a4:95:99:1b:78:52:b8:55"
        );
    }
}
