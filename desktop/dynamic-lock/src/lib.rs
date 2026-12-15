//! Dynamic lock (ADR 0074): the session locks when the user walks away with his phone. The
//! phone's presence never unlocks: this crate can ask logind to lock the session and nothing
//! else.
//!
//! - `presence`: whether the phone is near, and when to notify and lock, without a clock of its
//!   own;
//! - `locker`: the lock itself, through logind;
//! - `radio`: the link to the phone and its signal, as an ordinary user;
//! - `bluez`: the adapter and the phone as BlueZ shows them, and why the link ended;
//! - `notice`: the notification before the lock, with « Annuler »;
//! - `service`: all of it put together, without threads, for `sherlockos-dynamic-lock`;
//! - `status`: the state on the session bus, for Control Room.

pub mod bluez;
pub mod locker;
pub mod notice;
pub mod presence;
pub mod radio;
pub mod service;
pub mod status;
