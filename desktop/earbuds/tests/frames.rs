//! The AAP client on recorded frames (lot EB-02): a whole session replayed, then frames cut,
//! stretched and made of noise. Nothing may panic, nothing malformed may change the state, and no
//! level above 100 may come out.

use earbuds::aap::{self, Change, Malformed, Tracker};
use earbuds::{Battery, Mode, Placement, Wear};

/// The frames of the session, with who sent them.
fn session() -> Vec<(char, Vec<u8>)> {
    let text = include_str!("../fixtures/aap-session.txt");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (who, bytes) = l.split_at(1);
            let bytes = bytes
                .split_whitespace()
                .map(|b| u8::from_str_radix(b, 16).unwrap_or_else(|_| panic!("not a byte: {b}")))
                .collect();
            (who.chars().next().unwrap_or_default(), bytes)
        })
        .collect()
}

#[test]
fn the_computer_sends_the_documented_frames() {
    let sent: Vec<Vec<u8>> = session()
        .into_iter()
        .filter(|(who, _)| *who == '>')
        .map(|(_, b)| b)
        .collect();
    assert_eq!(sent[0], aap::HANDSHAKE.to_vec());
    assert_eq!(sent[1], aap::CAPABILITIES.to_vec());
    assert_eq!(sent[2], aap::NOTIFICATIONS.to_vec());
    assert_eq!(sent[3], aap::mode_frame(Mode::NoiseCancellation).to_vec());
}

#[test]
fn a_recorded_session_gives_the_state_of_the_earbuds() {
    let mut tracker = Tracker::new(Some(0x2027));
    let mut changes = Vec::new();
    for (who, frame) in session() {
        match who {
            '<' => changes.push(tracker.take(&frame).unwrap()),
            '!' => {
                let before = tracker.state.clone();
                assert!(tracker.take(&frame).is_err(), "{frame:02x?}");
                assert_eq!(tracker.state, before);
            }
            _ => {}
        }
    }
    assert_eq!(changes[0], Change::Handshaken);
    assert_eq!(changes[1], Change::CapabilitiesTaken);
    let worn = Wear {
        primary: Placement::InEar,
        secondary: Placement::InEar,
    };
    let one_out = Wear {
        primary: Placement::InEar,
        secondary: Placement::OutOfEar,
    };
    let wear: Vec<_> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Wear(before, after) => Some((*before, *after)),
            _ => None,
        })
        .collect();
    assert_eq!(wear[0], (None, worn));
    assert_eq!(wear[1], (Some(worn), one_out));
    assert_eq!(wear[2], (Some(one_out), worn));
    assert_eq!(wear[3], (Some(worn), one_out));
    assert_eq!(wear.len(), 5);
    let state = &tracker.state;
    assert_eq!(state.mode, Some(Mode::Transparency));
    assert_eq!(
        state.modes,
        vec![Mode::Off, Mode::NoiseCancellation, Mode::Transparency]
    );
    assert_eq!(state.batteries.left, Battery::new(82, true));
    assert_eq!(state.batteries.right, Battery::new(77, true));
    assert_eq!(state.batteries.case, Battery::new(60, true));
    assert_eq!(state.wear.map(|w| w.in_ears()), Some(0));
}

/// Every prefix of every frame of the session: refused or understood, never a panic.
#[test]
fn cut_frames_are_refused_without_harm() {
    for (_, frame) in session() {
        for end in 0..frame.len() {
            let mut tracker = Tracker::new(None);
            let _ = tracker.take(&frame[..end]);
            for battery in [
                tracker.state.batteries.left,
                tracker.state.batteries.right,
                tracker.state.batteries.case,
            ]
            .into_iter()
            .flatten()
            {
                assert!(battery.level <= 100);
            }
        }
    }
}

#[test]
fn frames_past_the_bound_are_refused_whole() {
    let mut frame = vec![0x04, 0x00, 0x04, 0x00, 0x1d, 0x00];
    frame.resize(aap::MAX_FRAME, b'A');
    assert!(aap::parse(&frame).is_ok());
    frame.push(0);
    assert_eq!(
        aap::parse(&frame),
        Err(Malformed::TooLong(aap::MAX_FRAME + 1))
    );
    // A battery report that announces more parts than it holds, or more than there are.
    let mut long = vec![0x04, 0x00, 0x04, 0x00, 0x04, 0x00, 0xff];
    long.extend([0x02, 0x01, 0x10, 0x02, 0x01].repeat(51));
    assert_eq!(aap::parse(&long), Err(Malformed::BatteryCount(0xff)));
    let stretched = [
        0x04, 0x00, 0x04, 0x00, 0x09, 0x00, 0x0d, 0x02, 0x00, 0x00, 0x00, 0x00,
    ];
    assert_eq!(aap::parse(&stretched), Err(Malformed::Length));
}

/// Noise, from a fixed seed: whatever it holds, the parser answers.
#[test]
fn noise_never_breaks_the_parser() {
    let mut seed: u64 = 0x5eed_cafe;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as u8
    };
    let mut tracker = Tracker::new(Some(0x2024));
    for round in 0..20_000 {
        let len = usize::from(next()) % 40 + usize::from(round % 7 == 0) * 1500;
        let mut frame: Vec<u8> = (0..len).map(|_| next()).collect();
        // Half of them with AAP's header, so that the opcodes are reached.
        if round % 2 == 0 && frame.len() >= 6 {
            frame[..4].copy_from_slice(&[0x04, 0x00, 0x04, 0x00]);
            frame[4] = [0x04, 0x06, 0x09, 0x31, 0x2b][usize::from(next()) % 5];
            frame[5] = 0;
        }
        let _ = tracker.take(&frame);
        let b = tracker.state.batteries;
        for battery in [b.left, b.right, b.case, b.single].into_iter().flatten() {
            assert!(battery.level <= 100);
        }
    }
}
