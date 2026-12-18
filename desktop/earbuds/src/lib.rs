//! Wireless earbuds (ADR 0073): what the desktop shows of them, whatever their maker, and the
//! protocol of each family that says more than BlueZ does.
//!
//! - `model`: the shared interface « earbuds »: the batteries of the left and right earbuds and of
//!   the case (or the single one of a headset) with their charging state, the listening modes the
//!   device offers and the current one, and where each earbud is (in the ear, out, in the case).
//! - `aap`: AirPods' protocol (AAP, on L2CAP PSM `0x1001`), from LibrePods' documentation: the
//!   frames the computer sends, and a bounded parser of everything the earbuds send.
//! - The channel and the conversation on it (lot EB-03a): `link`, a socket of sequential
//!   packets (L2CAP for AirPods), bounded at every read; `driver`, the conversation with one pair,
//!   on a thread of its own.
//! - What the service publishes (lot EB-03b): `bluez`, which devices get a channel and when one
//!   is tried again; `bus`, the entries on the session bus and how the bar and Control Room read
//!   them.
//! - `service`, the loop of the session service `sherlockos-earbuds` (lot EB-03c): a channel and
//!   a driver per candidate, their state published.
//! - The case opening (lot EB-07a): `proximity` reads the advertisement of an open case and
//!   resolves its address with the pair's key; `keys` keeps those keys, for the user alone.
//! - The case opening, what is done (lot EB-07b): `monitor` makes BlueZ hear it, `case`
//!   decides the offer, `notice` shows it, `opening` runs them.
//! - Google Fast Pair (lot EB-08): `fastpair` reads the Message Stream's messages, `stream`
//!   is BlueZ's profile that opens it and the thread that reads it.
//! - Wear detection (lot EB-05a): `wear` decides when the playback pauses and resumes,
//!   `playback` finds the players whose sound goes to the earbuds and acts through MPRIS.
//! - `remote`, the headphones' buttons (lot EB-11): a player of the session registered with
//!   BlueZ, so that AVRCP's play, pause, next and previous reach the session's player.
//! - `microphone`, the microphone in calls (lot EB-06): WirePlumber's switch to the call
//!   profile, off at run time while the computer has a microphone of its own.
//! - AirPods' own settings (lot PH-04d): `model::Settings`, read and set over AAP (`aap`),
//!   published and asked on the session bus (`bus`, `Settings()` and `SetSetting`).
//!
//! `model` and `aap` touch no Bluetooth: bytes in, bytes out, tested on recorded frames.

pub mod aap;
pub mod bluez;
pub mod bus;
pub mod case;
pub mod driver;
pub mod fastpair;
pub mod keys;
pub mod link;
pub mod microphone;
pub mod model;
pub mod monitor;
pub mod notice;
pub mod opening;
pub mod playback;
pub mod proximity;
pub mod remote;
pub mod service;
pub mod stream;
pub mod wear;

pub use model::{
    Batteries, Battery, HoldAction, Mode, ModeSet, Placement, Setting, Settings, State, Step, Wear,
};
