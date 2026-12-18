//! AirPods' protocol, AAP (ADR 0073), as LibrePods documents it
//! (<https://github.com/kavishdevar/librepods>, `docs/AAP Definitions.md`,
//! `docs/control_commands.md`, `docs/opcodes.md`; cited in `THIRD_PARTY.md`). Written here from
//! those documents; no code of theirs is copied.
//!
//! AAP runs on a classic L2CAP channel, PSM `0x1001`, in sequential packets: one frame per read.
//! A frame of the earbuds is `04 00 04 00`, a 16-bit opcode in little endian, then its data. The
//! computer sends `HANDSHAKE` first (answered by `01 00 04 00`), then `CAPABILITIES` (answered by
//! opcode `0x2B`), then `NOTIFICATIONS`; the earbuds then report their battery, where each earbud
//! is and the listening mode, at once and at each change.
//!
//! Everything the earbuds send is parsed with bounds (`parse`): a frame longer than `MAX_FRAME`,
//! shorter than its fields, or with a value outside what the documents list, is `Malformed` and
//! changes nothing. Unknown opcodes are `Frame::Other`, ignored.

use crate::model::{
    Batteries, Battery, HoldAction, Mode, ModeSet, Placement, Setting, State, Step, Wear,
};

/// The L2CAP channel of AAP.
pub const PSM: u16 = 0x1001;
/// The service AirPods list among their UUIDs when they speak AAP (as LibrePods checks it).
pub const SERVICE_UUID: &str = "74ec2172-0bad-4d01-8f77-997b2be0722a";
/// The longest frame read: the device information frame, the longest documented, is about 300
/// bytes. A longer one is refused whole.
pub const MAX_FRAME: usize = 1024;

/// Opens the conversation; without it, the earbuds answer nothing.
pub const HANDSHAKE: [u8; 16] = [
    0x00, 0x00, 0x04, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// The host's capabilities (opcode `0x4D`): without it, AirPods Pro 2 do not take the adaptive
/// mode (LibrePods, « Setting specific features »).
pub const CAPABILITIES: [u8; 14] = [
    0x04, 0x00, 0x04, 0x00, 0x4D, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// Asks for every notification (opcode `0x0F`): battery, wear, listening mode.
pub const NOTIFICATIONS: [u8; 10] = [0x04, 0x00, 0x04, 0x00, 0x0F, 0x00, 0xFF, 0xFF, 0xFF, 0xFF];
/// Asks for the earbuds' identity and encryption keys (opcode `0x30`, answered by `0x31`): what
/// ties the case's advertisement to these earbuds (lot EB-07).
pub const KEYS_REQUEST: [u8; 8] = [0x04, 0x00, 0x04, 0x00, 0x30, 0x00, 0x05, 0x00];

const HEADER: [u8; 4] = [0x04, 0x00, 0x04, 0x00];
const HANDSHAKE_ACK: [u8; 4] = [0x01, 0x00, 0x04, 0x00];

const OP_BATTERY: u16 = 0x0004;
const OP_WEAR: u16 = 0x0006;
const OP_CONTROL: u16 = 0x0009;
const OP_CAPABILITIES_ACK: u16 = 0x002B;
const OP_KEYS: u16 = 0x0031;
/// The control command that is the listening mode.
const CONTROL_MODE: u8 = 0x0D;
/// The control commands of AirPods' own settings (lot PH-04d), as LibrePods' `control_commands.md`
/// lists them: automatic ear detection (`01` on, `02` off).
const CONTROL_EAR_DETECTION: u8 = 0x0A;
/// What a long press does: `[right] [left]`, `01` the listening modes, `05` Siri.
const CONTROL_HOLD_ACTIONS: u8 = 0x16;
/// The press speed (« DoubleClickInterval »): `00` default, `01` slower, `02` slowest.
const CONTROL_PRESS_SPEED: u8 = 0x17;
/// The hold duration (« ClickHoldInterval »): `00` default, `01` shorter, `02` shortest.
const CONTROL_HOLD_DURATION: u8 = 0x18;
/// The modes a long press goes through (« ListeningModeConfigs »), a set of bits (`ModeSet`).
const CONTROL_LONG_PRESS: u8 = 0x1A;
/// Conversation awareness: `01` on, `02` off.
const CONTROL_CONVERSATION: u8 = 0x28;

/// A control command: `04 00 04 00 09 00 [identifier] [data1] [data2] 00 00`.
fn control_frame(identifier: u8, data1: u8, data2: u8) -> [u8; 11] {
    [
        0x04, 0x00, 0x04, 0x00, 0x09, 0x00, identifier, data1, data2, 0x00, 0x00,
    ]
}

/// The frame that asks for a listening mode. The earbuds answer with the mode they took, which
/// may be another one (a mode they do not allow): only that answer is shown.
pub fn mode_frame(mode: Mode) -> [u8; 11] {
    let value = match mode {
        Mode::Off => 0x01,
        Mode::NoiseCancellation => 0x02,
        Mode::Transparency => 0x03,
        Mode::Adaptive => 0x04,
    };
    control_frame(CONTROL_MODE, value, 0x00)
}

/// `01` on, `02` off: AAP's switches.
fn switch(on: bool) -> u8 {
    if on { 0x01 } else { 0x02 }
}

fn hold_action(action: HoldAction) -> u8 {
    match action {
        HoldAction::NoiseControl => 0x01,
        HoldAction::Siri => 0x05,
    }
}

/// The frame that sets one of AirPods' own settings (lot PH-04d). Whether the earbuds answer it
/// is not documented: the setting sent is taken as the current one (as LibrePods does), and a
/// report of theirs still wins.
pub fn setting_frame(setting: Setting) -> [u8; 11] {
    match setting {
        Setting::EarDetection(on) => control_frame(CONTROL_EAR_DETECTION, switch(on), 0x00),
        Setting::ConversationAwareness(on) => control_frame(CONTROL_CONVERSATION, switch(on), 0x00),
        Setting::PressSpeed(step) => control_frame(CONTROL_PRESS_SPEED, step.value(), 0x00),
        Setting::HoldDuration(step) => control_frame(CONTROL_HOLD_DURATION, step.value(), 0x00),
        Setting::LongPress(modes) => control_frame(CONTROL_LONG_PRESS, modes.bits(), 0x00),
        Setting::HoldActions { left, right } => {
            control_frame(CONTROL_HOLD_ACTIONS, hold_action(right), hold_action(left))
        }
    }
}

/// A part of the pair in a battery report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// A headset's only battery (`0x01`).
    Single,
    Right,
    Left,
    Case,
}

/// The keys the earbuds give (opcode `0x31`).
#[derive(Clone, PartialEq, Eq)]
pub struct Keys {
    /// Resolves the random address of their advertisements.
    pub irk: [u8; 16],
    /// Decrypts the end of their advertisements.
    pub encryption: [u8; 16],
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never in a log.
        f.write_str("Keys(…)")
    }
}

/// A frame of the earbuds, parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// The answer to `HANDSHAKE`.
    Handshaken,
    /// The answer to `CAPABILITIES`.
    CapabilitiesTaken,
    /// The batteries, in the order the earbuds give them: the primary earbud first.
    Battery(Vec<(Part, Option<Battery>)>),
    Wear(Wear),
    Mode(Mode),
    /// One of AirPods' own settings (lot PH-04d).
    Setting(Setting),
    Keys(Keys),
    /// A frame of a kind not used here (its opcode), or a control command not read here.
    Other(u16),
}

/// Why a frame was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Malformed {
    /// Longer than `MAX_FRAME`.
    TooLong(usize),
    /// Shorter than its header, or a length that does not match its fields.
    Length,
    /// Neither AAP's header nor the handshake's answer.
    NotAap,
    /// A battery count of 0 or above 4, or a length that does not match it.
    BatteryCount(u8),
    /// The fixed bytes around a battery are not `01`.
    BatteryLayout,
    UnknownPart(u8),
    UnknownCharge(u8),
    /// A battery level above 100.
    Level(u8),
    UnknownPlacement(u8),
    UnknownMode(u8),
    /// A setting's control command (its identifier) with a value the documents do not list.
    UnknownSetting(u8, u8),
    /// The keys' frame is not two blocks of 16 bytes.
    KeysLayout,
}

/// Parses a frame of the earbuds. Bounded: never reads past `frame`, refuses past `MAX_FRAME`.
pub fn parse(frame: &[u8]) -> Result<Frame, Malformed> {
    if frame.len() > MAX_FRAME {
        return Err(Malformed::TooLong(frame.len()));
    }
    if frame.starts_with(&HANDSHAKE_ACK) {
        return Ok(Frame::Handshaken);
    }
    if frame.len() < HEADER.len() {
        return Err(Malformed::Length);
    }
    if frame[..HEADER.len()] != HEADER {
        return Err(Malformed::NotAap);
    }
    let [low, high, data @ ..] = &frame[HEADER.len()..] else {
        return Err(Malformed::Length);
    };
    match u16::from_le_bytes([*low, *high]) {
        OP_BATTERY => battery(data),
        OP_WEAR => wear(data),
        OP_CONTROL => control(data),
        OP_CAPABILITIES_ACK => Ok(Frame::CapabilitiesTaken),
        OP_KEYS => keys(data),
        other => Ok(Frame::Other(other)),
    }
}

/// `[n] ([part] 01 [level] [charge] 01) × n`.
fn battery(data: &[u8]) -> Result<Frame, Malformed> {
    let [count, parts @ ..] = data else {
        return Err(Malformed::Length);
    };
    if *count == 0 || *count > 4 || parts.len() != usize::from(*count) * 5 {
        return Err(Malformed::BatteryCount(*count));
    }
    let mut report = Vec::with_capacity(usize::from(*count));
    for chunk in parts.as_chunks::<5>().0 {
        let &[part, 0x01, level, charge, 0x01] = chunk else {
            return Err(Malformed::BatteryLayout);
        };
        let part = match part {
            0x01 => Part::Single,
            0x02 => Part::Right,
            0x04 => Part::Left,
            0x08 => Part::Case,
            other => return Err(Malformed::UnknownPart(other)),
        };
        let battery = match charge {
            // Unknown: the level stands, the charge is not said.
            0x00 | 0x02 => Battery::new(level, false),
            0x01 => Battery::new(level, true),
            // Disconnected: out of reach (the case while the earbuds are worn).
            0x04 => None,
            other => return Err(Malformed::UnknownCharge(other)),
        };
        if battery.is_none() && charge != 0x04 {
            return Err(Malformed::Level(level));
        }
        report.push((part, battery));
    }
    Ok(Frame::Battery(report))
}

/// `[primary] [secondary]`.
fn wear(data: &[u8]) -> Result<Frame, Malformed> {
    let [primary, secondary, ..] = data else {
        return Err(Malformed::Length);
    };
    // 0x03: the earbud is not connected (LibrePods reads it so): not in an ear. The frame is
    // kept, so that the other earbud's change still counts.
    let placement = |byte: u8| match byte {
        0x00 => Ok(Placement::InEar),
        0x01 | 0x03 => Ok(Placement::OutOfEar),
        0x02 => Ok(Placement::InCase),
        other => Err(Malformed::UnknownPlacement(other)),
    };
    Ok(Frame::Wear(Wear {
        primary: placement(*primary)?,
        secondary: placement(*secondary)?,
    }))
}

/// `[identifier] [data1] [data2] [data3] [data4]`: the listening mode and AirPods' own settings;
/// another identifier is `Other`, never refused.
fn control(data: &[u8]) -> Result<Frame, Malformed> {
    let &[identifier, value, data2, _, _] = data else {
        return Err(Malformed::Length);
    };
    let unknown = |v: u8| Malformed::UnknownSetting(identifier, v);
    let on = |v: u8| match v {
        0x01 => Ok(true),
        0x02 => Ok(false),
        other => Err(unknown(other)),
    };
    let step = |v: u8| Step::of(v).ok_or(unknown(v));
    let action = |v: u8| match v {
        0x01 => Ok(HoldAction::NoiseControl),
        0x05 => Ok(HoldAction::Siri),
        other => Err(unknown(other)),
    };
    let setting = match identifier {
        CONTROL_MODE => None,
        CONTROL_EAR_DETECTION => Some(Setting::EarDetection(on(value)?)),
        CONTROL_CONVERSATION => Some(Setting::ConversationAwareness(on(value)?)),
        CONTROL_PRESS_SPEED => Some(Setting::PressSpeed(step(value)?)),
        CONTROL_HOLD_DURATION => Some(Setting::HoldDuration(step(value)?)),
        CONTROL_LONG_PRESS => {
            let modes = ModeSet::from_bits(value)
                .filter(|m| !m.is_empty())
                .ok_or(unknown(value))?;
            Some(Setting::LongPress(modes))
        }
        CONTROL_HOLD_ACTIONS => Some(Setting::HoldActions {
            right: action(value)?,
            left: action(data2)?,
        }),
        _ => return Ok(Frame::Other(OP_CONTROL)),
    };
    if let Some(setting) = setting {
        return Ok(Frame::Setting(setting));
    }
    let mode = match value {
        0x01 => Mode::Off,
        0x02 => Mode::NoiseCancellation,
        0x03 => Mode::Transparency,
        0x04 => Mode::Adaptive,
        other => return Err(Malformed::UnknownMode(other)),
    };
    Ok(Frame::Mode(mode))
}

/// `02`, then two blocks `[tag] [length, 2 bytes big endian] [reserved] [16 bytes]`: the
/// identity key (tag `01`) and the encryption key (tag `04`).
fn keys(data: &[u8]) -> Result<Frame, Malformed> {
    fn block(data: &[u8], tag: u8) -> Result<([u8; 16], &[u8]), Malformed> {
        let [t, 0x00, 0x10, _, rest @ ..] = data else {
            return Err(Malformed::KeysLayout);
        };
        if *t != tag || rest.len() < 16 {
            return Err(Malformed::KeysLayout);
        }
        let (key, rest) = rest.split_at(16);
        let key = <[u8; 16]>::try_from(key).map_err(|_| Malformed::KeysLayout)?;
        Ok((key, rest))
    }
    let [0x02, blocks @ ..] = data else {
        return Err(Malformed::KeysLayout);
    };
    let (irk, rest) = block(blocks, 0x01)?;
    let (encryption, _) = block(rest, 0x04)?;
    Ok(Frame::Keys(Keys { irk, encryption }))
}

/// Products whose adaptive mode LibrePods documents (AirPods Pro 2, Lightning and USB-C), by
/// their Device ID product. Others show it once they report it.
const ADAPTIVE: [u16; 2] = [0x2014, 0x2024];

/// The product of an Apple device from its BlueZ `Modalias` (`bluetooth:v004Cp2027d0B21`).
pub fn product(modalias: &str) -> Option<u16> {
    let rest = modalias.to_ascii_lowercase();
    let rest = rest.strip_prefix("bluetooth:v004cp")?;
    u16::from_str_radix(rest.get(..4)?, 16).ok()
}

/// The modes offered by a device that reported a mode: the three every one of them has, and
/// « Adaptatif » where it is documented.
pub fn offered(product: Option<u16>) -> Vec<Mode> {
    let mut modes = vec![Mode::Off, Mode::NoiseCancellation, Mode::Transparency];
    if product.is_some_and(|p| ADAPTIVE.contains(&p)) {
        modes.push(Mode::Adaptive);
    }
    modes
}

/// What a frame changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Nothing,
    /// The handshake was answered: send `CAPABILITIES`.
    Handshaken,
    /// The capabilities were taken: send `NOTIFICATIONS`.
    CapabilitiesTaken,
    Batteries,
    Mode,
    /// One of AirPods' own settings (lot PH-04d).
    Settings,
    /// Where the earbuds are, before and after (`None` before the first report).
    Wear(Option<Wear>, Wear),
    Keys(Keys),
}

/// The state of one pair of AirPods, from the frames they send.
#[derive(Debug, Clone, Default)]
pub struct Tracker {
    pub state: State,
    product: Option<u16>,
}

impl Tracker {
    pub fn new(product: Option<u16>) -> Self {
        Self {
            state: State::default(),
            product,
        }
    }

    /// Takes a frame of the earbuds. A malformed one changes nothing.
    pub fn take(&mut self, frame: &[u8]) -> Result<Change, Malformed> {
        Ok(match parse(frame)? {
            Frame::Handshaken => Change::Handshaken,
            Frame::CapabilitiesTaken => Change::CapabilitiesTaken,
            Frame::Battery(report) => {
                let batteries = merged(self.state.batteries, &report);
                if batteries == self.state.batteries {
                    Change::Nothing
                } else {
                    self.state.batteries = batteries;
                    Change::Batteries
                }
            }
            Frame::Wear(wear) => {
                let before = self.state.wear.replace(wear);
                if before == Some(wear) {
                    Change::Nothing
                } else {
                    Change::Wear(before, wear)
                }
            }
            Frame::Mode(mode) => {
                let before = (self.state.mode, self.state.modes.clone());
                self.state.confirm_mode(mode, &offered(self.product));
                if before == (self.state.mode, self.state.modes.clone()) {
                    Change::Nothing
                } else {
                    Change::Mode
                }
            }
            Frame::Setting(setting) => match self.state.settings.apply(setting) {
                true => Change::Settings,
                false => Change::Nothing,
            },
            Frame::Keys(keys) => Change::Keys(keys),
            Frame::Other(_) => Change::Nothing,
        })
    }

    /// A setting the computer sent (lot PH-04d), taken as the current one: whether the earbuds
    /// echo it is not documented. Says whether it changed anything.
    pub fn sent(&mut self, setting: Setting) -> bool {
        self.state.settings.apply(setting)
    }
}

/// The batteries after a report: each part reported takes its value, `None` included (out of
/// reach); a part not in the report keeps what it had.
fn merged(mut batteries: Batteries, report: &[(Part, Option<Battery>)]) -> Batteries {
    for (part, battery) in report {
        let slot = match part {
            Part::Single => &mut batteries.single,
            Part::Left => &mut batteries.left,
            Part::Right => &mut batteries.right,
            Part::Case => &mut batteries.case,
        };
        *slot = *battery;
    }
    batteries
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
    fn the_battery_of_librepods_example_is_read() {
        // LibrePods, « Battery », example packet of AirPods Pro 2.
        let frame = hex("04 00 04 00 04 00 03 02 01 64 02 01 04 01 63 01 01 08 01 11 02 01");
        let Ok(Frame::Battery(report)) = parse(&frame) else {
            panic!("not a battery");
        };
        assert_eq!(
            report,
            vec![
                (Part::Right, Battery::new(100, false)),
                (Part::Left, Battery::new(99, true)),
                (Part::Case, Battery::new(17, false)),
            ]
        );
    }

    #[test]
    fn a_disconnected_case_is_out_of_reach() {
        let frame = hex("04 00 04 00 04 00 03 04 01 50 02 01 02 01 4b 02 01 08 01 00 04 01");
        let mut tracker = Tracker::new(Some(0x2027));
        assert_eq!(tracker.take(&frame), Ok(Change::Batteries));
        let b = tracker.state.batteries;
        assert_eq!(b.left, Battery::new(80, false));
        assert_eq!(b.right, Battery::new(75, false));
        assert_eq!(b.case, None);
        assert_eq!(tracker.take(&frame), Ok(Change::Nothing));
    }

    #[test]
    fn the_mode_frame_is_the_documented_one() {
        assert_eq!(
            mode_frame(Mode::NoiseCancellation).to_vec(),
            hex("04 00 04 00 09 00 0d 02 00 00 00")
        );
        assert_eq!(
            parse(&mode_frame(Mode::Adaptive)),
            Ok(Frame::Mode(Mode::Adaptive))
        );
    }

    #[test]
    fn adaptive_is_offered_where_it_is_documented() {
        assert_eq!(product("bluetooth:v004Cp2024d0B21"), Some(0x2024));
        assert_eq!(product("bluetooth:v004cp2027d0b21"), Some(0x2027));
        assert_eq!(product("usb:v004Cp2024"), None);
        assert_eq!(product("bluetooth:v004Cp20"), None);
        assert!(offered(Some(0x2024)).contains(&Mode::Adaptive));
        assert!(!offered(Some(0x2027)).contains(&Mode::Adaptive));
        assert!(!offered(None).contains(&Mode::Adaptive));
    }

    #[test]
    fn a_mode_reported_shows_and_offers_the_modes() {
        let mut tracker = Tracker::new(Some(0x2027));
        assert!(tracker.state.modes.is_empty());
        let frame = hex("04 00 04 00 09 00 0d 03 00 00 00");
        assert_eq!(tracker.take(&frame), Ok(Change::Mode));
        assert_eq!(tracker.state.mode, Some(Mode::Transparency));
        assert_eq!(tracker.state.modes.len(), 3);
        // Adaptive reported by a product not documented with it: offered from then on.
        assert_eq!(
            tracker.take(&hex("04 00 04 00 09 00 0d 04 00 00 00")),
            Ok(Change::Mode)
        );
        assert!(tracker.state.modes.contains(&Mode::Adaptive));
    }

    /// LibrePods' `control_commands.md`: each identifier and its values, there and back.
    #[test]
    fn the_settings_frames_are_the_documented_ones() {
        use crate::model::Settings;
        let cases = [
            (Setting::EarDetection(true), "0a 01 00"),
            (Setting::EarDetection(false), "0a 02 00"),
            (Setting::ConversationAwareness(true), "28 01 00"),
            (Setting::ConversationAwareness(false), "28 02 00"),
            (Setting::PressSpeed(Step::Default), "17 00 00"),
            (Setting::PressSpeed(Step::Most), "17 02 00"),
            (Setting::HoldDuration(Step::More), "18 01 00"),
            (
                Setting::LongPress(ModeSet::of(&[
                    Mode::Off,
                    Mode::NoiseCancellation,
                    Mode::Adaptive,
                ])),
                "1a 0b 00",
            ),
            (
                Setting::HoldActions {
                    left: HoldAction::Siri,
                    right: HoldAction::NoiseControl,
                },
                "16 01 05",
            ),
        ];
        for (setting, bytes) in cases {
            let frame = hex(&format!("04 00 04 00 09 00 {bytes} 00 00"));
            assert_eq!(setting_frame(setting).to_vec(), frame, "{setting:?}");
            assert_eq!(parse(&frame), Ok(Frame::Setting(setting)));
        }
        // Reported, then taken: each in its field, the others left as they were.
        let mut tracker = Tracker::new(Some(0x2024));
        assert_eq!(
            tracker.take(&hex("04 00 04 00 09 00 17 01 00 00 00")),
            Ok(Change::Settings)
        );
        assert_eq!(
            tracker.take(&hex("04 00 04 00 09 00 17 01 00 00 00")),
            Ok(Change::Nothing)
        );
        assert!(tracker.sent(Setting::EarDetection(false)));
        assert!(!tracker.sent(Setting::EarDetection(false)));
        assert_eq!(
            tracker.state.settings,
            Settings {
                press_speed: Some(Step::More),
                ear_detection: Some(false),
                ..Settings::default()
            }
        );
    }

    #[test]
    fn a_setting_out_of_bounds_changes_nothing() {
        let mut tracker = Tracker::new(None);
        for (bytes, refused) in [
            ("0a 03", Malformed::UnknownSetting(0x0A, 0x03)),
            ("0a 00", Malformed::UnknownSetting(0x0A, 0x00)),
            ("28 07", Malformed::UnknownSetting(0x28, 0x07)),
            ("17 03", Malformed::UnknownSetting(0x17, 0x03)),
            ("18 ff", Malformed::UnknownSetting(0x18, 0xFF)),
            ("1a 10", Malformed::UnknownSetting(0x1A, 0x10)),
            ("1a 00", Malformed::UnknownSetting(0x1A, 0x00)),
            ("16 01", Malformed::UnknownSetting(0x16, 0x00)),
            ("16 02", Malformed::UnknownSetting(0x16, 0x02)),
        ] {
            let frame = hex(&format!("04 00 04 00 09 00 {bytes} 00 00 00"));
            assert_eq!(tracker.take(&frame), Err(refused), "{bytes}");
        }
        assert!(tracker.state.settings.is_empty());
        // An identifier not read here is ignored, never refused.
        assert_eq!(
            parse(&hex("04 00 04 00 09 00 1b 07 00 00 00")),
            Ok(Frame::Other(0x09))
        );
        assert_eq!(
            parse(&hex("04 00 04 00 09 00 0a 01 00 00")),
            Err(Malformed::Length)
        );
    }

    #[test]
    fn an_earbud_not_connected_is_out_of_the_ear() {
        assert_eq!(
            parse(&hex("04 00 04 00 06 00 00 03")),
            Ok(Frame::Wear(Wear {
                primary: Placement::InEar,
                secondary: Placement::OutOfEar,
            }))
        );
        assert_eq!(
            parse(&hex("04 00 04 00 06 00 00 07")),
            Err(Malformed::UnknownPlacement(7))
        );
    }

    #[test]
    fn keys_are_two_blocks_of_sixteen_bytes() {
        let mut frame = hex("04 00 04 00 31 00 02 01 00 10 00");
        frame.extend([0xAA; 16]);
        frame.extend(hex("04 00 10 00"));
        frame.extend([0xBB; 16]);
        let Ok(Frame::Keys(keys)) = parse(&frame) else {
            panic!("no keys");
        };
        assert_eq!(keys.irk, [0xAA; 16]);
        assert_eq!(keys.encryption, [0xBB; 16]);
        assert_eq!(format!("{keys:?}"), "Keys(…)");
        frame.truncate(frame.len() - 1);
        assert_eq!(parse(&frame), Err(Malformed::KeysLayout));
    }
}
