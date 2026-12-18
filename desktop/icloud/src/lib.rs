//! A client of iCloud.com's web services (ADR 0077, `docs/icloud.md`): the sign-in with SRP and
//! the second factor, the session the service keeps in the keyring, and the errors the user must
//! hear about. iCloud Drive's and iCloud Photos' calls come with the lots IC-03 and IC-08.
//!
//! No interface and no thread of its own: every call blocks, and the service runs it off its
//! bus's thread. Everything Apple sends is untrusted (`docs/icloud-threat-model.md`).

mod auth;
pub mod clean;
mod error;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod http;
mod session;
pub mod srp;

pub use auth::{Account, Challenge, Client, MAX_APPLE_ID, MAX_PASSWORD, Phone, Step};
pub use error::{Error, Unexpected};
pub use http::{Endpoints, Jar, Scope};
pub use session::{MAX_DOCUMENT, SessionData};
