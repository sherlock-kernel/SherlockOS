//! KDE Connect's protocol, version 8 (ADR 0079, `docs/android.md`): what links SherlockOS to an
//! Android phone that runs the KDE Connect application. Standard library threads, no runtime:
//! each call blocks at most the time it is given.
//!
//! - `packet`: one JSON object a line, read with bounds.
//! - `identity`: the hello in clear and the identity inside TLS.
//! - `cert`: the computer's self-signed certificate and key, kept in the keyring by the daemon.
//! - `der`: what is read of a peer's certificate (its device id, its public key).
//! - `tls`: TLS with the peer checked by its certificate's pin.
//! - `link`: TCP, TLS and the identities, in both directions; then packets.
//! - `pair`: the pairing, its verification key and its state.
//! - `payload`: the files that go with a packet.
//! - `discovery`: the UDP hellos and the TCP port.
//!
//! Everything a device sends is untrusted: bounded, checked, and nothing but a pairing is done
//! with a device not paired.

pub mod cert;
pub mod der;
pub mod discovery;
pub mod identity;
pub mod link;
pub mod packet;
pub mod pair;
pub mod payload;
pub mod tls;

pub use cert::Own;
pub use identity::{DeviceType, Hello, Identity};
pub use link::{Link, Received};
pub use packet::Packet;
pub use pair::Pairing;
