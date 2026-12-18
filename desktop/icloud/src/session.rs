//! What the session is made of, kept in the Secret Service keyring by the service (ADR 0077,
//! « The session in the Secret Service keyring »): one JSON document, never a file. `Debug`
//! prints no secret.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::http::Jar;

/// The longest session document read back.
pub const MAX_DOCUMENT: usize = 256 * 1024;

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionData {
    /// The Apple ID, in lower case (Apple's SRP proof wants it so).
    pub account: String,
    /// The frame's identifier the sign-in page would have: one per session.
    #[serde(default)]
    pub frame: String,
    /// The sign-in's step values, echoed to Apple.
    #[serde(default)]
    pub scnt: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub auth_attributes: String,
    /// `X-Apple-Session-Token`: what `accountLogin` takes.
    #[serde(default)]
    pub session_token: String,
    /// `X-Apple-TwoSV-Trust-Token`: spares the second factor for a while.
    #[serde(default)]
    pub trust_token: String,
    #[serde(default)]
    pub account_country: String,
    #[serde(default)]
    pub jar: Jar,
    /// The account's identifier at iCloud.
    #[serde(default)]
    pub dsid: String,
    /// The services' addresses (`drivews`, `docws`, `ckdatabasews`…), checked when kept.
    #[serde(default)]
    pub services: BTreeMap<String, String>,
}

impl fmt::Debug for SessionData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionData")
            .field("signed_in", &!self.session_token.is_empty())
            .field("trusted", &!self.trust_token.is_empty())
            .field("services", &self.services.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl SessionData {
    /// The document for the keyring.
    pub fn to_document(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// The session back from the keyring's document; `None` when it is not one.
    pub fn from_document(document: &[u8]) -> Option<Self> {
        if document.len() > MAX_DOCUMENT {
            return None;
        }
        serde_json::from_slice::<Self>(document)
            .ok()
            .filter(|data| !data.account.is_empty())
    }

    /// Forgets the sign-in's step values, kept or not (a new sign-in starts clean).
    pub(crate) fn forget_steps(&mut self) {
        self.scnt.clear();
        self.session_id.clear();
        self.auth_attributes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_comes_back_and_debug_hides_the_secrets() {
        let mut data = SessionData {
            account: "ada@example.org".to_owned(),
            session_token: "SESSION-SECRET".to_owned(),
            trust_token: "TRUST-SECRET".to_owned(),
            dsid: "1234".to_owned(),
            ..SessionData::default()
        };
        data.jar.take(
            crate::http::Scope::Icloud,
            "X-APPLE-WEBAUTH-TOKEN=COOKIE-SECRET",
        );
        data.services.insert(
            "drivews".to_owned(),
            "https://p1-drivews.icloud.com".to_owned(),
        );
        let back = SessionData::from_document(&data.to_document()).expect("back");
        assert_eq!(back, data);
        let shown = format!("{data:?}");
        for secret in ["SESSION-SECRET", "TRUST-SECRET", "COOKIE-SECRET", "ada@"] {
            assert!(!shown.contains(secret), "{shown}");
        }
        assert_eq!(SessionData::from_document(b"{}"), None);
        assert_eq!(SessionData::from_document(b"not json"), None);
        assert_eq!(
            SessionData::from_document(&vec![b' '; MAX_DOCUMENT + 1]),
            None
        );
    }
}
