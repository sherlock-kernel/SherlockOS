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

pub mod ancs;
pub mod bmessage;
pub mod number;
pub mod text;
pub mod vcard;
