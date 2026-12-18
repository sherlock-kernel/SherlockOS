//! What is read of a peer's certificate, by hand and with bounds: the common name of its subject
//! (its device id) and its public key as `SubjectPublicKeyInfo` (the verification key, `pair`).
//! Nothing else of the certificate is used: the peer is trusted by its pin, not by a chain.
//!
//! ```text
//! Certificate ::= SEQUENCE { tbsCertificate, signatureAlgorithm, signature }
//! TBSCertificate ::= SEQUENCE { [0] version OPTIONAL, serialNumber, signature, issuer,
//!                               validity, subject, subjectPublicKeyInfo, ... }
//! ```

/// A certificate's fields read here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields<'a> {
    /// The subject's common name, when it is a UTF-8, printable or IA5 string.
    pub common_name: Option<String>,
    /// The `SubjectPublicKeyInfo`, tag and length included, as OpenSSL's `i2d_PUBKEY` and
    /// Java's `PublicKey.getEncoded()` give it.
    pub public_key: &'a [u8],
}

const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const OID: u8 = 0x06;
const VERSION: u8 = 0xa0;
/// 2.5.4.3, `commonName`.
const COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];

/// One TLV: its tag, its value, and the whole of it.
struct Tlv<'a> {
    tag: u8,
    value: &'a [u8],
    whole: &'a [u8],
}

/// Reads the TLV at the start of `input`; returns it and what follows.
fn tlv(input: &[u8]) -> Option<(Tlv<'_>, &[u8])> {
    let tag = *input.first()?;
    let first = *input.get(1)?;
    let (length, header) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 3 {
            return None;
        }
        let mut length = 0usize;
        for i in 0..count {
            length = (length << 8) | usize::from(*input.get(2 + i)?);
        }
        (length, 2 + count)
    };
    let end = header.checked_add(length)?;
    if end > input.len() {
        return None;
    }
    Some((
        Tlv {
            tag,
            value: &input[header..end],
            whole: &input[..end],
        },
        &input[end..],
    ))
}

/// Reads `der`; `None` when it is not a certificate as above.
pub fn fields(der: &[u8]) -> Option<Fields<'_>> {
    let (certificate, _) = tlv(der)?;
    if certificate.tag != SEQUENCE {
        return None;
    }
    let (tbs, _) = tlv(certificate.value)?;
    if tbs.tag != SEQUENCE {
        return None;
    }
    let mut rest = tbs.value;
    let (first, after) = tlv(rest)?;
    if first.tag == VERSION {
        rest = after;
    }
    // serialNumber, signature, issuer, validity.
    for _ in 0..4 {
        rest = tlv(rest)?.1;
    }
    let (subject, after) = tlv(rest)?;
    let (public_key, _) = tlv(after)?;
    if subject.tag != SEQUENCE || public_key.tag != SEQUENCE {
        return None;
    }
    Some(Fields {
        common_name: common_name(subject.value),
        public_key: public_key.whole,
    })
}

/// The first common name of a `Name`: SEQUENCE OF SET OF SEQUENCE { OID, value }.
fn common_name(mut name: &[u8]) -> Option<String> {
    while !name.is_empty() {
        let (set, after) = tlv(name)?;
        name = after;
        if set.tag != SET {
            continue;
        }
        let mut attributes = set.value;
        while !attributes.is_empty() {
            let (attribute, after) = tlv(attributes)?;
            attributes = after;
            let Some((oid, value)) = tlv(attribute.value) else {
                continue;
            };
            if oid.tag != OID || oid.value != COMMON_NAME {
                continue;
            }
            let (value, _) = tlv(value)?;
            // UTF8String, PrintableString, IA5String.
            if matches!(value.tag, 0x0c | 0x13 | 0x16) {
                return std::str::from_utf8(value.value).ok().map(str::to_owned);
            }
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_certificate_is_read() {
        let id = crate::identity::new_device_id();
        let own = crate::cert::Own::generate(&id).unwrap();
        let fields = fields(own.certificate()).unwrap();
        assert_eq!(fields.common_name.as_deref(), Some(id.as_str()));
        assert_eq!(fields.public_key.first(), Some(&SEQUENCE));
        assert!(fields.public_key.len() > 64);
    }

    #[test]
    fn what_is_not_a_certificate_gives_nothing() {
        assert_eq!(fields(&[]), None);
        assert_eq!(fields(&[0x30, 0x84, 0xff, 0xff, 0xff, 0xff]), None);
        assert_eq!(fields(&[0x30, 0x05, 0x30, 0x03, 0x02, 0x01]), None);
        assert_eq!(fields(&[0x30, 0x02, 0x04, 0x00]), None);
        // Every truncation of a real one.
        let own = crate::cert::Own::generate(&crate::identity::new_device_id()).unwrap();
        let der = own.certificate();
        for end in 0..der.len() {
            assert_eq!(fields(&der[..end]), None, "{end}");
        }
    }
}
