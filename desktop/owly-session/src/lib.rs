//! The session's side of Owly (ADR 0072, `docs/apple-devices.md`): what the card can do, the
//! events of the `owly` command's JSON Lines, and (lot AD-03b) the processes it runs and their
//! time limits.
//!
//! No interface and no D-Bus here: the sharing agent (`sherlockos-share`) drives it. Everything
//! that comes from `owly` is bounded and validated, and what comes from the network through it
//! (names, file names, links, the preview) is cleaned by [`clean`] before it is shown.

pub mod card;
pub mod clean;
pub mod event;
pub mod lines;

pub use card::{Availability, Mode, Policy, Report, Unable};
pub use event::{Device, Event, Request};
