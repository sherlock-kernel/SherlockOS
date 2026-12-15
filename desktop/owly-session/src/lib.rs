//! The session's side of Owly (ADR 0072, `docs/apple-devices.md`): what the card can do, the
//! events of the `owly` command's JSON Lines, the processes it runs and their time limits, and the
//! receiving window's state machine.
//!
//! No interface and no D-Bus here: the sharing agent (`sherlockos-share`) drives it. Everything
//! that comes from `owly` is bounded and validated, and what comes from the network through it
//! (names, file names, links, the preview) is cleaned by [`clean`] before it is shown.

pub mod card;
pub mod clean;
pub mod event;
pub mod lines;
pub mod process;
pub mod window;

pub use card::{Availability, Mode, Policy, Report, Unable};
pub use event::{Device, Event, Request};
pub use process::{Item, Outcome, Owly, Running, Sending, Step};
pub use window::{Input, Notice, Output, Phase, Window};
