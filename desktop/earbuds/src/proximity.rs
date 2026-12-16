//! The case opening (ADR 0073, lot EB-07a): AirPods' « Proximity Pairing » advertisement, which
//! the case sends while its lid is open, and how a computer recognises its own pair in it.
//!
//! The advertisement is Apple's `ManufacturerData` (company 0x004C) of type 0x07; its layout is
//! LibrePods' (`linux/ble/blemanager.cpp`), read, not copied:
//!
//! | Byte | Meaning |
//! | --- | --- |
//! | 0 | 0x07 |
//! | 1 | the length of what follows |
//! | 2 | 0x01 paired; 0x00 in pairing mode, whose layout differs and is not documented |
//! | 3, 4 | the model, big-endian (the product id byte-swapped: 0x2420 for 0x2024) |
//! | 5 | status: bit 5 the left earbud is the primary; bit 6 the one advertising is in the case |
//! | 6 | the earbuds' batteries, a nibble each (×10 %, 15 unknown): primary's low |
//! | 7 | high nibble: charging (bit 0 primary, bit 1 secondary, bit 2 case); low: the case's battery |
//! | 8 | bits 0 to 2 a counter of openings, bit 3 the lid closed (meaningful from the case) |
//! | 9 | the colour |
//! | 10 | the connection state |
//! | last 16 | encrypted with the pair's encryption key: not read here |
//!
//! Only the pairing mode's first three bytes are read: its kind, nothing more is guessed.
//!
//! The case advertises from a resolvable private address: the pair's identity resolving key
//! (IRK, asked over AAP with `aap::KEYS_REQUEST`) resolves it (`resolves`, Bluetooth Core,
//! Vol 3, Part H, 2.2.2: `ah`), so that the computer offers « Connecter » for its own pair only.

use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit};

use crate::model::{Batteries, Battery};

/// Apple's company identifier.
pub const APPLE: u16 = 0x004C;
/// « Proximity Pairing ».
pub const KIND: u8 = 0x07;
/// The longest advertisement read.
pub const MAX_LEN: usize = 64;

/// What a case says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Advert {
    /// A pair paired with some device, its case open.
    Paired(Case),
    /// A pair in pairing mode: nothing more is read.
    PairingMode,
}

/// A paired pair, from its case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    /// The product id, as AAP's `Modalias` says it (0x2024).
    pub product: u16,
    pub batteries: Batteries,
    /// The lid is open; `None` when the one advertising is out of the case.
    pub lid_open: Option<bool>,
}

/// Why an advertisement is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    NotProximity,
    TooLong,
    Short,
}

/// A battery's nibble: tens of percent, 15 unknown.
fn level(nibble: u8, charging: bool) -> Option<Battery> {
    match nibble {
        0..=10 => Battery::new(nibble * 10, charging),
        _ => None,
    }
}

/// Reads Apple's manufacturer data `data` (without the company identifier).
pub fn parse(data: &[u8]) -> Result<Advert, Refused> {
    if data.len() > MAX_LEN {
        return Err(Refused::TooLong);
    }
    let [KIND, _, paired, rest @ ..] = data else {
        return Err(if data.first() == Some(&KIND) {
            Refused::Short
        } else {
            Refused::NotProximity
        });
    };
    if *paired == 0x00 {
        return Ok(Advert::PairingMode);
    }
    let &[high, low, status, pods, flags_case, lid, ..] = rest else {
        return Err(Refused::Short);
    };
    let model = u16::from_be_bytes([high, low]);
    let primary_left = status & 0x20 != 0;
    let in_case = status & 0x40 != 0;
    let charging = flags_case >> 4;
    let (primary, secondary) = (
        level(pods & 0x0F, charging & 0x01 != 0),
        level(pods >> 4, charging & 0x02 != 0),
    );
    let (left, right) = if primary_left {
        (primary, secondary)
    } else {
        (secondary, primary)
    };
    Ok(Advert::Paired(Case {
        product: model.swap_bytes(),
        batteries: Batteries {
            left,
            right,
            case: level(flags_case & 0x0F, charging & 0x04 != 0),
            single: None,
        },
        lid_open: in_case.then_some(lid & 0x08 == 0),
    }))
}

/// `AA:BB:CC:DD:EE:FF` as its six octets, most significant first.
fn octets(address: &str) -> Option<[u8; 6]> {
    let mut out = [0u8; 6];
    let mut parts = address.split(':');
    for octet in &mut out {
        let part = parts.next()?;
        if part.len() != 2 {
            return None;
        }
        *octet = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// Whether `address` is a resolvable private address of the device whose IRK is `irk`, as AAP
/// gives it (least significant octet first, as LibrePods reads it).
pub fn resolves(address: &str, irk: &[u8; 16]) -> bool {
    let Some(octets) = octets(address) else {
        return false;
    };
    // A resolvable private address: its two highest bits are 01.
    if octets[0] >> 6 != 0b01 {
        return false;
    }
    let mut key = *irk;
    key.reverse();
    let mut block = [0u8; 16];
    block[13..].copy_from_slice(&octets[..3]);
    let cipher = Aes128::new(&key.into());
    let mut block = block.into();
    cipher.encrypt_block(&mut block);
    block[13..] == octets[3..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    #[test]
    fn the_specifications_example_resolves() {
        // Bluetooth Core, Vol 3, Part H, appendix D.7: IRK ec0234a3…7d9b, prand 708194, hash
        // 0dfbaa. AAP gives the key least significant octet first.
        let mut irk: [u8; 16] = hex("ec 02 34 a3 57 c8 ad 05 34 10 10 a6 0a 39 7d 9b")
            .try_into()
            .unwrap();
        irk.reverse();
        assert!(resolves("70:81:94:0D:FB:AA", &irk));
        assert!(resolves("70:81:94:0d:fb:aa", &irk));
        assert!(!resolves("70:81:94:0D:FB:AB", &irk));
        // Not a resolvable private address, or not an address.
        assert!(!resolves("30:81:94:0D:FB:AA", &irk));
        assert!(!resolves("70:81:94:0D:FB", &irk));
        assert!(!resolves("70:81:94:0D:FB:AA:00", &irk));
        assert!(!resolves("70:81:94:0D:FB:A", &irk));
    }

    #[test]
    fn a_case_open_is_read() {
        // Paired, model 0x2420 (AirPods Pro 2, 0x2024), the left earbud primary and in the case
        // advertising, left 80 %, right 70 % charging, case 50 % charging, lid open.
        let data =
            hex("07 19 01 24 20 75 78 65 01 00 04 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00");
        let Advert::Paired(case) = parse(&data).unwrap() else {
            panic!("not paired");
        };
        assert_eq!(case.product, 0x2024);
        assert_eq!(case.batteries.left, Battery::new(80, false));
        assert_eq!(case.batteries.right, Battery::new(70, true));
        assert_eq!(case.batteries.case, Battery::new(50, true));
        assert_eq!(case.lid_open, Some(true));
        // The right one primary: the nibbles swap. Lid closed.
        let mut right = data.clone();
        right[5] = 0x55;
        right[8] = 0x09;
        let Advert::Paired(case) = parse(&right).unwrap() else {
            panic!("not paired");
        };
        assert_eq!(case.batteries.right, Battery::new(80, false));
        assert_eq!(case.batteries.left, Battery::new(70, true));
        assert_eq!(case.lid_open, Some(false));
        // Out of the case: the lid is not known. Unknown levels are absent.
        let mut out = data.clone();
        out[5] = 0x20;
        out[6] = 0xFF;
        let Advert::Paired(case) = parse(&out).unwrap() else {
            panic!("not paired");
        };
        assert_eq!(case.lid_open, None);
        assert_eq!((case.batteries.left, case.batteries.right), (None, None));
    }

    #[test]
    fn pairing_mode_and_others_are_told_apart() {
        assert_eq!(parse(&hex("07 19 00 24 20")), Ok(Advert::PairingMode));
        assert_eq!(
            parse(&hex("10 05 01 18 00 00 00")),
            Err(Refused::NotProximity)
        );
        assert_eq!(parse(&hex("07 19 01 24 20 75")), Err(Refused::Short));
        assert_eq!(parse(&hex("07")), Err(Refused::Short));
        assert_eq!(parse(&[]), Err(Refused::NotProximity));
        assert_eq!(parse(&[0x07; MAX_LEN + 1]), Err(Refused::TooLong));
        // Every short prefix of a real one is refused or read, never a panic.
        let data = hex("07 19 01 24 20 75 78 65 01 00 04");
        for end in 0..data.len() {
            let _ = parse(&data[..end]);
        }
    }
}
