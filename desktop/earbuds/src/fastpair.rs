//! Google Fast Pair's Message Stream (ADR 0073, lot EB-08a): the family of the earbuds that are
//! not Apple's. Read from Google's specification (« Message Stream », « Message Stream: Device
//! Information », « Battery Notification »), not copied:
//!
//! - the stream is RFCOMM on the service `df21fe2c-2515-4fdb-8886-f12c4d67927c`, opened by the
//!   computer (the « Seeker ») once the earbuds (the « Provider ») are connected;
//! - each message is a group (1 byte), a code (1 byte), the length of its data (2 bytes,
//!   big-endian), then its data;
//! - group `0x03`, « Device information event »: code `0x01` the model id (3 bytes), `0x03`
//!   « Battery updated »: the left earbud, the right one, the case, a byte each, `0bSVVVVVVV`, S
//!   charging, V the level from 0 to 100, `0x7F` unknown.
//!
//! Like `aap`, a bounded parser: a message longer than `MAX_DATA` is refused before it is read.

use crate::model::{Batteries, Battery};

/// The RFCOMM service of the Message Stream.
pub const SERVICE_UUID: &str = "df21fe2c-2515-4fdb-8886-f12c4d67927c";
/// « Device information event ».
pub const DEVICE_INFORMATION: u8 = 0x03;
pub const MODEL_ID: u8 = 0x01;
pub const BATTERY_UPDATED: u8 = 0x03;
/// The longest data read: the messages read here are a few bytes.
pub const MAX_DATA: usize = 64;
/// A battery whose level is unknown.
const UNKNOWN: u8 = 0x7F;

/// What a message says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The earbuds' Fast Pair model id.
    Model(u32),
    Batteries(Batteries),
    /// A message not read here: its group and code.
    Other(u8, u8),
}

/// Why bytes are not a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Its data is longer than `MAX_DATA`.
    TooLong(usize),
    /// Its data does not have the size its code says.
    Layout,
}

/// One battery's byte.
fn battery(byte: u8) -> Option<Battery> {
    let level = byte & 0x7F;
    if level == UNKNOWN {
        return None;
    }
    Battery::new(level, byte & 0x80 != 0)
}

/// Splits the first message off `buffer`: `Ok(None)` while it is not whole, else the message and
/// the bytes it took. A message too long is refused from its header alone.
pub fn next(buffer: &[u8]) -> Result<Option<(Message, usize)>, Refused> {
    let &[group, code, high, low, ref rest @ ..] = buffer else {
        return Ok(None);
    };
    let length = usize::from(u16::from_be_bytes([high, low]));
    if length > MAX_DATA {
        return Err(Refused::TooLong(length));
    }
    let Some(data) = rest.get(..length) else {
        return Ok(None);
    };
    let message = match (group, code, data) {
        (DEVICE_INFORMATION, MODEL_ID, &[a, b, c]) => {
            Message::Model(u32::from_be_bytes([0, a, b, c]))
        }
        (DEVICE_INFORMATION, BATTERY_UPDATED, &[left, right, case]) => {
            Message::Batteries(Batteries {
                left: battery(left),
                right: battery(right),
                case: battery(case),
                single: None,
            })
        }
        (DEVICE_INFORMATION, MODEL_ID | BATTERY_UPDATED, _) => return Err(Refused::Layout),
        _ => Message::Other(group, code),
    };
    Ok(Some((message, 4 + length)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_specifications_battery_example_is_read() {
        // « Message Stream: Device Information »: 0x0303000357417F.
        let bytes = [0x03, 0x03, 0x00, 0x03, 0x57, 0x41, 0x7F];
        let (message, used) = next(&bytes).unwrap().unwrap();
        assert_eq!(used, 7);
        assert_eq!(
            message,
            Message::Batteries(Batteries {
                left: Battery::new(87, false),
                right: Battery::new(65, false),
                case: None,
                single: None,
            })
        );
        // Charging, and above 100: no level.
        let (message, _) = next(&[0x03, 0x03, 0x00, 0x03, 0xE4, 0x65, 0x80])
            .unwrap()
            .unwrap();
        assert_eq!(
            message,
            Message::Batteries(Batteries {
                left: Battery::new(100, true),
                right: None,
                case: Battery::new(0, true),
                single: None,
            })
        );
    }

    #[test]
    fn messages_are_split_whole_and_bounded() {
        let mut stream = vec![0x03, 0x01, 0x00, 0x03, 0x12, 0x34, 0x56];
        stream.extend([0x01, 0x05, 0x00, 0x00]);
        let (first, used) = next(&stream).unwrap().unwrap();
        assert_eq!(first, Message::Model(0x123456));
        let (second, used2) = next(&stream[used..]).unwrap().unwrap();
        assert_eq!(second, Message::Other(0x01, 0x05));
        assert_eq!(used + used2, stream.len());
        // Not whole yet.
        for end in 0..7 {
            assert_eq!(next(&stream[..end]), Ok(None));
        }
        // Too long, from the header alone; a battery of the wrong size.
        assert_eq!(
            next(&[0x03, 0x03, 0xFF, 0xFF]),
            Err(Refused::TooLong(0xFFFF))
        );
        assert_eq!(
            next(&[0x03, 0x03, 0x00, 0x02, 0x10, 0x10]),
            Err(Refused::Layout)
        );
    }
}
