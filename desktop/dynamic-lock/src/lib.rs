//! Dynamic lock (ADR 0074): the session locks when the user walks away with his phone. The
//! phone's presence never unlocks: this crate can ask logind to lock the session and nothing
//! else.
//!
//! - `presence`: whether the phone is near, and when to notify and lock, without a clock of its
//!   own;
//! - `locker`: the lock itself, through logind.

pub mod locker;
pub mod presence;
