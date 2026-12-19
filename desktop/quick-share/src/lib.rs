//! Quick Share over Wi-Fi LAN (ADR 0079, `docs/android.md`): what lets an Android phone send
//! files to SherlockOS and receive them, as AirDrop does with Apple devices. Written from
//! NearDrop's `PROTOCOL.md` (Unlicense) and Google's protocol buffers (Apache-2.0); standard
//! library threads, no runtime: each call blocks at most the time it is given.
//!
//! - `endpoint`: the computer's endpoint, its mDNS name and TXT record, a peer's.
//! - `proto`: the messages.
//! - `ukey2`: the key agreement and the four-digit code.
//! - `secure`: the secure channel after it.
//! - `wire`: one connection, its frames and payloads.
//! - `receive` and `send`: both directions.
//! - `qr`: sending to a phone that scanned the computer's QR code (Galaxy phones).
//!
//! Everything a device sends is untrusted: frames bounded to 5 MiB, bytes payloads to 1 MiB,
//! names made safe, sizes checked against what was offered, nothing written before the user
//! accepts.

pub mod endpoint;
pub mod names;
pub mod proto;
pub mod qr;
pub mod receive;
pub mod secure;
pub mod send;
pub mod ukey2;
pub mod wire;

pub use endpoint::{Endpoint, Kind, Peer};
pub use qr::QrKey;
pub use receive::{Answer, Offer, Received, Receiving, receive};
pub use send::{send, send_signed};

/// Why a transfer did not go through.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// UKEY2 failed: the alert went to the peer.
    Refused(ukey2::Refused),
    /// A secure message that could not be read.
    Broken(secure::Broken),
    /// The peer did something the protocol does not allow.
    Protocol(&'static str),
    /// The peer closed the connection.
    Closed,
    /// Nothing came in time, or the user did not answer.
    TimedOut,
    /// The user (of either side) refused.
    Declined,
    /// Not enough room on the receiving side.
    NoRoom,
    /// Nothing that can be received (a Wi-Fi network, an application), or too much.
    Unsupported,
    /// This side's user stopped.
    Cancelled,
    /// The other side's user stopped.
    PeerCancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(error) => write!(f, "{error}"),
            Error::Refused(refused) => write!(f, "{refused}"),
            Error::Broken(broken) => write!(f, "{broken}"),
            Error::Protocol(what) => write!(f, "protocol: {what}"),
            Error::Closed => f.write_str("the connection closed"),
            Error::TimedOut => f.write_str("timed out"),
            Error::Declined => f.write_str("declined"),
            Error::NoRoom => f.write_str("not enough room"),
            Error::Unsupported => f.write_str("nothing that can be received"),
            Error::Cancelled => f.write_str("cancelled"),
            Error::PeerCancelled => f.write_str("cancelled by the other device"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}

/// Fills `bytes` with random ones from the system.
pub(crate) fn random(bytes: &mut [u8]) {
    use aws_lc_rs::rand::SecureRandom as _;
    // The system's generator does not fail once the process runs; zeros would only weaken a
    // salt, never a key (the keys are aws-lc-rs's own).
    let _ = aws_lc_rs::rand::SystemRandom::new().fill(bytes);
}
