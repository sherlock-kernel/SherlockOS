//! Phone Link (ADR 0078): the iPhone's notifications, messages, calls and contacts over the
//! profiles a car kit uses, nothing installed on the phone.
//!
//! What the phone sends is untrusted: every reader here is bounded, checks what it reads and
//! gives back plain values, without any Bluetooth (lot PL-02):
//!
//! - `ancs`: Apple Notification Center Service, the frames of its Notification Source, the
//!   commands of its Control Point and the answers of its Data Source, reassembled;
//! - `bmessage`: MAP's messages (bMessage 1.0), read when one arrives and written for a reply;
//! - `vcard`: PBAP's phone book, the contacts' names and numbers;
//! - `number`: phone numbers as the phone writes them, compared the way a person would;
//! - `text`: what a text of the phone becomes before it is shown.
//!
//! The session service `sherlockos-phone` (lot PL-03 on):
//!
//! - `bluez`: the adapter, the phone and an iPhone's ANCS characteristics, read from BlueZ;
//! - `advertising`: the LE advertisement that solicits ANCS, so that the iPhone offers it;
//! - `center`: the iPhone's notification centre as the desktop shows it, without any bus;
//! - `desktop`: the desktop's notifications, shown, closed, their buttons heard;
//! - `bus`: `org.sherlockos.Phone1` on the session bus, for « Téléphone » and Control Room;
//! - `obex`: obexd's MAP and PBAP sessions, its transfers, the runtime folder of their files;
//! - `messages`: the conversations of the session, in memory, bounded (lot PL-04);
//! - `service`: the loop that puts them together.

pub mod advertising;
pub mod ancs;
pub mod bluez;
pub mod bmessage;
pub mod bus;
pub mod center;
pub mod desktop;
pub mod messages;
pub mod number;
pub mod obex;
pub mod service;
pub mod telephony;
pub mod text;
pub mod vcard;
