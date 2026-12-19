//! What can go wrong, as the user must hear it (ADR 0077, « Errors »). Each case is read from
//! Apple's answer as data (the status, `serviceErrors`' codes, the flags of a code's check), never
//! from an English sentence. The interfaces say each case in French; the log gets the case and,
//! for `Unexpected`, the step, the status and Apple's code: never a secret, never a body.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The Apple ID or the password is wrong (`-20101`, `-20751`).
    #[error("wrong Apple ID or password")]
    WrongPassword,
    /// The code is not the right one (`-21669`, `securityCode.valid` false).
    #[error("wrong code")]
    WrongCode,
    /// The code's time is over: the step's session is gone, or Apple locked the code.
    #[error("code expired")]
    CodeExpired,
    /// Too many codes asked or tried: wait before trying again.
    #[error("too many attempts")]
    TooManyAttempts,
    /// The account is locked for security reasons (`-20209`): unlocked at iforgot.apple.com.
    #[error("account locked")]
    Locked,
    /// The account asks for a security key, which the client cannot use yet.
    #[error("security key required")]
    SecurityKeyOnly,
    /// Apple wants its new terms accepted, on a device or iCloud.com.
    #[error("new terms to accept")]
    Terms,
    /// « Accéder aux données iCloud sur le Web » is off (`isWebAccessAllowed` false).
    #[error("web access off")]
    WebAccessOff,
    /// Advanced Data Protection is on (`isICDRSDisabled`) and iCloud Drive and Photos wait for
    /// the approval on a trusted device (lot IC-10).
    #[error("advanced data protection on")]
    Adp,
    /// The approval was asked and not given: refused on the device, not answered in time, or
    /// the notification could not be sent.
    #[error("approval not given")]
    AdpDenied,
    /// The approval given earlier is over: Apple wants it again.
    #[error("approval expired")]
    AdpExpired,
    /// Apple refuses for now: a 503, a bare 403, a 429. Nothing is tried for a while.
    #[error("refused by Apple")]
    Refused,
    /// The network is not there, or Apple did not answer in time.
    #[error("offline")]
    Offline,
    /// The kept session cannot be renewed: the password must be typed again.
    #[error("password needed")]
    NeedsPassword,
    /// The web session must be renewed (`Client::resume`), then the call made again.
    #[error("session to renew")]
    Expired,
    /// The account has no iCloud Drive or no iCloud Photos.
    #[error("no such service")]
    NoService,
    /// iCloud Photos is still indexing the library (`CheckIndexingState` not `FINISHED`): its
    /// photos come later, without anything to do.
    #[error("library still indexing")]
    Indexing,
    /// The item is not there anymore.
    #[error("gone")]
    Gone,
    /// The item changed on iCloud meanwhile (its etag).
    #[error("changed meanwhile")]
    Conflict,
    /// An item of that name is there already.
    #[error("name taken")]
    Exists,
    /// The step was asked out of order (a code with no sign-in under way).
    #[error("no sign-in under way")]
    NotSigningIn,
    /// Anything else.
    #[error("unexpected answer: {0}")]
    Unexpected(Unexpected),
}

/// An answer the client did not expect: what the log keeps of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unexpected {
    /// The step, in the client's words (`signin/init`, `accountLogin`…).
    pub step: &'static str,
    /// The HTTP status, 0 when the answer could not be read.
    pub status: u16,
    /// Apple's error code, if the answer had one, bounded and cleaned.
    pub code: String,
}

impl fmt::Display for Unexpected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} answered {}", self.step, self.status)?;
        if !self.code.is_empty() {
            write!(f, " ({})", self.code)?;
        }
        Ok(())
    }
}

impl Error {
    pub(crate) fn unexpected(step: &'static str, status: u16, code: &str) -> Self {
        let code: String = code
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(32)
            .collect();
        Self::Unexpected(Unexpected { step, status, code })
    }

    /// Whether the service must leave Apple alone for a while (ADR 0077: 15 minutes after a
    /// refusal; a locked account waits for the user).
    pub fn pause(&self) -> bool {
        matches!(self, Self::Refused | Self::Locked | Self::TooManyAttempts)
    }

    /// Whether it is ADP waiting for its approval, whichever way (lot IC-10).
    pub fn adp(&self) -> bool {
        matches!(self, Self::Adp | Self::AdpDenied | Self::AdpExpired)
    }

    /// A short identifier for the bus and the log: `wrong-password`, `adp`…
    pub fn id(&self) -> &'static str {
        match self {
            Self::WrongPassword => "wrong-password",
            Self::WrongCode => "wrong-code",
            Self::CodeExpired => "code-expired",
            Self::TooManyAttempts => "too-many-attempts",
            Self::Locked => "locked",
            Self::SecurityKeyOnly => "security-key",
            Self::Terms => "terms",
            Self::WebAccessOff => "web-access-off",
            Self::Adp => "adp",
            Self::AdpDenied => "adp-denied",
            Self::AdpExpired => "adp-expired",
            Self::Refused => "refused",
            Self::Offline => "offline",
            Self::NeedsPassword => "needs-password",
            Self::NotSigningIn => "not-signing-in",
            Self::Expired => "expired",
            Self::NoService => "no-service",
            Self::Indexing => "indexing",
            Self::Gone => "gone",
            Self::Conflict => "conflict",
            Self::Exists => "exists",
            Self::Unexpected(_) => "unexpected",
        }
    }

    /// The case back from its identifier (the bus's clients); `None` for an unknown one.
    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "wrong-password" => Self::WrongPassword,
            "wrong-code" => Self::WrongCode,
            "code-expired" => Self::CodeExpired,
            "too-many-attempts" => Self::TooManyAttempts,
            "locked" => Self::Locked,
            "security-key" => Self::SecurityKeyOnly,
            "terms" => Self::Terms,
            "web-access-off" => Self::WebAccessOff,
            "adp" => Self::Adp,
            "adp-denied" => Self::AdpDenied,
            "adp-expired" => Self::AdpExpired,
            "refused" => Self::Refused,
            "offline" => Self::Offline,
            "needs-password" => Self::NeedsPassword,
            "not-signing-in" => Self::NotSigningIn,
            "expired" => Self::Expired,
            "no-service" => Self::NoService,
            "indexing" => Self::Indexing,
            "gone" => Self::Gone,
            "conflict" => Self::Conflict,
            "exists" => Self::Exists,
            "unexpected" => Self::unexpected("bus", 0, ""),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_comes_back_from_its_identifier() {
        for error in [
            Error::WrongPassword,
            Error::WrongCode,
            Error::CodeExpired,
            Error::TooManyAttempts,
            Error::Locked,
            Error::SecurityKeyOnly,
            Error::Terms,
            Error::WebAccessOff,
            Error::Adp,
            Error::AdpDenied,
            Error::AdpExpired,
            Error::Refused,
            Error::Offline,
            Error::NeedsPassword,
            Error::NotSigningIn,
            Error::Expired,
            Error::NoService,
            Error::Indexing,
            Error::Gone,
            Error::Conflict,
            Error::Exists,
        ] {
            assert_eq!(Error::from_id(error.id()), Some(error.clone()));
        }
        assert_eq!(Error::from_id("nope"), None);
    }

    #[test]
    fn an_unexpected_code_is_cleaned_and_bounded() {
        let error = Error::unexpected("signin/init", 400, "-9000\n07<script>");
        assert_eq!(
            error.to_string(),
            "unexpected answer: signin/init answered 400 (-900007script)"
        );
        let long = Error::unexpected("x", 1, &"9".repeat(100));
        let Error::Unexpected(u) = long else {
            panic!("unexpected")
        };
        assert_eq!(u.code.len(), 32);
    }
}
