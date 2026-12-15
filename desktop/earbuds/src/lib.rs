//! Wireless earbuds (ADR 0073): what the desktop shows of them, whatever their maker, and the
//! protocol of each family that says more than BlueZ does.
//!
//! - `model`: the shared interface « earbuds »: the batteries of the left and right earbuds and of
//!   the case (or the single one of a headset) with their charging state, the listening modes the
//!   device offers and the current one, and where each earbud is (in the ear, out, in the case).
//! - `aap`: AirPods' protocol (AAP, on L2CAP PSM `0x1001`), from LibrePods' documentation: the
//!   frames the computer sends, and a bounded parser of everything the earbuds send.
//!
//! Nothing here touches Bluetooth: the frames are bytes in and bytes out, so that every rule is
//! tested on recorded frames. The session service that opens the channel is lot EB-03.

pub mod aap;
pub mod model;

pub use model::{Batteries, Battery, Mode, Placement, State, Wear};
