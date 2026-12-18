//! The conversation with one pair of AirPods, on a thread of its own (lot EB-03): the handshake,
//! the capabilities, the request for notifications, then every frame read into a `Tracker`, each
//! change sent as an `Update`, each listening mode or setting asked (`Command`) sent as its
//! frame. It ends when the channel closes, when it is told to stop, or when the earbuds do not
//! answer the handshake.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crate::aap::{self, Change, Keys, Tracker};
use crate::link::{self, Link, Received};
use crate::model::{Mode, Setting, State, Wear};

/// How long a read waits before the driver looks at its commands and its timers.
const TICK: Duration = Duration::from_millis(200);
/// Without the handshake's answer within this, the earbuds do not speak AAP here.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(3);
/// Without the capabilities' answer within this, the notifications are asked anyway.
const CAPABILITIES_TIMEOUT: Duration = Duration::from_secs(1);
/// Without a battery report within this after the request, it is sent once more (LibrePods does
/// the same, after 2 s).
const NOTIFICATIONS_RETRY: Duration = Duration::from_secs(3);

/// What the service asks of the earbuds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// A listening mode: shown once the earbuds confirm it.
    Mode(Mode),
    /// One of their own settings (lot PH-04d): taken as the current one once sent.
    Setting(Setting),
}

/// What the driver tells the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// The handshake was answered: the channel works.
    Speaking,
    State(State),
    /// An earbud moved: where they were, where they are.
    Wear(Option<Wear>, Wear),
    Keys(Keys),
}

/// Why the conversation ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The earbuds closed the channel (they left, or were put away).
    Closed,
    /// Told to stop.
    Stopped,
    /// No answer to the handshake.
    Silent,
    /// The channel failed: its error.
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Handshake,
    Capabilities,
    Notifications { retried: bool },
}

/// Asks for the notifications, then for the keys that recognise the case opening (lot EB-07a):
/// each connection asks again, so that keys changed by a reset are followed.
fn ask_notifications(link: &Link) -> std::io::Result<()> {
    link.send(&aap::NOTIFICATIONS)?;
    link.send(&aap::KEYS_REQUEST)
}

/// Talks to the earbuds on `link` until the end. `product` is the device's (`aap::product`),
/// `commands` the modes and settings asked, `stop` set by the service to end it. Each update goes to `send`.
pub fn drive(
    link: &Link,
    product: Option<u16>,
    commands: &Receiver<Command>,
    stop: &Arc<AtomicBool>,
    mut send: impl FnMut(Update),
) -> Ended {
    // A send refused because the earbuds closed the channel is their leaving, as a read says it.
    let failed = |e: std::io::Error| match link::closed(&e) {
        true => Ended::Closed,
        false => Ended::Failed(e.to_string()),
    };
    if let Err(e) = link.send(&aap::HANDSHAKE) {
        return failed(e);
    }
    let mut tracker = Tracker::new(product);
    let mut step = Step::Handshake;
    let mut since = Instant::now();
    let mut malformed = 0u32;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ended::Stopped;
        }
        // Nothing is sent before the handshake: what is asked meanwhile waits for it.
        while step != Step::Handshake
            && let Ok(command) = commands.try_recv()
        {
            let frame = match command {
                Command::Mode(mode) => aap::mode_frame(mode),
                Command::Setting(setting) => aap::setting_frame(setting),
            };
            if let Err(e) = link.send(&frame) {
                return failed(e);
            }
            // A setting's echo is not documented: the one sent is the current one.
            if let Command::Setting(setting) = command
                && tracker.sent(setting)
            {
                send(Update::State(tracker.state.clone()));
            }
        }
        let frame = match link.receive(TICK) {
            Ok(Received::Frame(frame)) => Some(frame),
            Ok(Received::Nothing) => None,
            Ok(Received::Closed) => return Ended::Closed,
            Ok(Received::Oversized(length)) => {
                tracing::debug!(length, "a frame of the earbuds too long, dropped");
                None
            }
            Err(e) => return failed(e),
        };
        if let Some(frame) = frame {
            match tracker.take(&frame) {
                Ok(Change::Handshaken) if step == Step::Handshake => {
                    send(Update::Speaking);
                    // The host's capabilities (an Apple host's) only where they are needed:
                    // the adaptive mode of AirPods Pro 2. Other AirPods are told nothing more
                    // than LibrePods' minimum, so they keep doing what they do with any phone.
                    if aap::offered(product).contains(&Mode::Adaptive) {
                        if let Err(e) = link.send(&aap::CAPABILITIES) {
                            return failed(e);
                        }
                        step = Step::Capabilities;
                    } else {
                        if let Err(e) = ask_notifications(link) {
                            return failed(e);
                        }
                        step = Step::Notifications { retried: false };
                    }
                    since = Instant::now();
                }
                Ok(Change::CapabilitiesTaken) if step == Step::Capabilities => {
                    if let Err(e) = ask_notifications(link) {
                        return failed(e);
                    }
                    step = Step::Notifications { retried: false };
                    since = Instant::now();
                }
                Ok(Change::Batteries | Change::Mode | Change::Settings) => {
                    send(Update::State(tracker.state.clone()))
                }
                Ok(Change::Wear(before, after)) => {
                    send(Update::State(tracker.state.clone()));
                    send(Update::Wear(before, after));
                }
                Ok(Change::Keys(keys)) => send(Update::Keys(keys)),
                Ok(_) => {}
                Err(reason) => {
                    malformed += 1;
                    // The first few only: a device that sends nothing else must not fill the log.
                    if malformed <= 8 {
                        tracing::debug!(?reason, "a frame of the earbuds refused");
                    }
                }
            }
        }
        let late = since.elapsed();
        match step {
            Step::Handshake if late > HANDSHAKE_TIMEOUT => return Ended::Silent,
            Step::Capabilities if late > CAPABILITIES_TIMEOUT => {
                if let Err(e) = ask_notifications(link) {
                    return failed(e);
                }
                step = Step::Notifications { retried: false };
                since = Instant::now();
            }
            Step::Notifications { retried: false }
                if late > NOTIFICATIONS_RETRY && tracker.state.batteries.is_empty() =>
            {
                if let Err(e) = link.send(&aap::NOTIFICATIONS) {
                    return failed(e);
                }
                step = Step::Notifications { retried: true };
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;

    use super::*;
    use crate::model::{Battery, Placement};

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// Fake earbuds on the other end: answer the handshake and the capabilities, then follow
    /// `script` (frames to send after the notifications were asked), echo a mode asked, and
    /// return every frame they were sent.
    fn earbuds(link: Link, script: Vec<Vec<u8>>, close: bool) -> thread::JoinHandle<Vec<Vec<u8>>> {
        thread::spawn(move || {
            let mut got = Vec::new();
            let mut script = script.into_iter();
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                match link.receive(Duration::from_millis(50)).unwrap() {
                    Received::Frame(frame) => {
                        if frame == aap::HANDSHAKE {
                            link.send(&hex("01 00 04 00 00 00")).unwrap();
                        } else if frame == aap::CAPABILITIES {
                            link.send(&hex("04 00 04 00 2b 00 00")).unwrap();
                        } else if frame == aap::NOTIFICATIONS {
                            for f in script.by_ref() {
                                link.send(&f).unwrap();
                            }
                            if close {
                                got.push(frame);
                                return got;
                            }
                        } else if frame == aap::KEYS_REQUEST {
                            let mut keys = hex("04 00 04 00 31 00 02 01 00 10 00");
                            keys.extend([0xAA; 16]);
                            keys.extend(hex("04 00 10 00"));
                            keys.extend([0xBB; 16]);
                            link.send(&keys).unwrap();
                        } else if frame.starts_with(&hex("04 00 04 00 09 00 0d")) {
                            link.send(&frame).unwrap();
                        }
                        got.push(frame);
                    }
                    Received::Closed => return got,
                    _ => {}
                }
            }
            got
        })
    }

    #[test]
    fn the_conversation_reports_and_takes_a_mode() {
        let (computer, other) = Link::pair().unwrap();
        let fake = earbuds(
            other,
            vec![
                hex("04 00 04 00 04 00 02 04 01 52 02 01 02 01 4e 02 01"),
                hex("04 00 04 00 06 00 00 00"),
                hex("04 00 04 00 09 00 0d 03 00 00 00"),
                hex("04 00 04 00 06 00 00 01"),
                // Garbage in the middle: ignored.
                hex("04 00 04 00 06 00 09"),
            ],
            false,
        );
        let (commands_tx, commands) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let mut updates = Vec::new();
        let stopper = stop.clone();
        // AirPods Pro 2 (0x2024): the adaptive mode needs the host's capabilities.
        let ended = drive(&computer, Some(0x2024), &commands, &stop, |u| {
            if let Update::State(state) = &u
                && state.mode == Some(Mode::Transparency)
                && state.wear.map(|w| w.in_ears()) == Some(1)
            {
                commands_tx
                    .send(Command::Mode(Mode::NoiseCancellation))
                    .unwrap();
            }
            if let Update::State(state) = &u
                && state.mode == Some(Mode::NoiseCancellation)
            {
                stopper.store(true, Ordering::Relaxed);
            }
            updates.push(u);
        });
        assert_eq!(ended, Ended::Stopped);
        drop(computer);
        let sent = fake.join().unwrap();
        assert_eq!(sent[0], aap::HANDSHAKE.to_vec());
        assert_eq!(sent[1], aap::CAPABILITIES.to_vec());
        assert_eq!(sent[2], aap::NOTIFICATIONS.to_vec());
        assert_eq!(sent[3], aap::KEYS_REQUEST.to_vec());
        assert_eq!(sent[4], aap::mode_frame(Mode::NoiseCancellation).to_vec());
        assert_eq!(updates[0], Update::Speaking);
        assert!(
            updates
                .iter()
                .any(|u| matches!(u, Update::Keys(keys) if keys.irk == [0xAA; 16]))
        );
        let worn = Wear {
            primary: Placement::InEar,
            secondary: Placement::InEar,
        };
        let one = Wear {
            primary: Placement::InEar,
            secondary: Placement::OutOfEar,
        };
        assert!(updates.contains(&Update::Wear(None, worn)));
        assert!(updates.contains(&Update::Wear(Some(worn), one)));
        let Some(Update::State(last)) = updates.last() else {
            panic!("no state at the end: {updates:?}");
        };
        assert_eq!(last.batteries.left, Battery::new(82, false));
        assert_eq!(last.mode, Some(Mode::NoiseCancellation));
    }

    /// The exact frames sent to AirPods without the adaptive mode: the handshake, the
    /// notifications, the keys, and nothing that says the host is an Apple one. With them, the
    /// earbuds keep their own pause when one leaves an ear (AVRCP, as with any phone).
    #[test]
    fn earbuds_without_adaptive_are_told_only_the_minimum() {
        let (computer, other) = Link::pair().unwrap();
        let fake = earbuds(other, vec![hex("04 00 04 00 06 00 00 00")], false);
        let (_tx, commands) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopper = stop.clone();
        let mut keys = false;
        let ended = drive(&computer, Some(0x2027), &commands, &stop, |u| {
            keys |= matches!(u, Update::Keys(_));
            if keys {
                stopper.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(ended, Ended::Stopped);
        drop(computer);
        let sent = fake.join().unwrap();
        assert_eq!(
            sent,
            vec![
                aap::HANDSHAKE.to_vec(),
                aap::NOTIFICATIONS.to_vec(),
                aap::KEYS_REQUEST.to_vec(),
            ]
        );
        assert!(!sent.contains(&aap::CAPABILITIES.to_vec()));
    }

    /// Lot PH-04d: a setting reported is read; one asked is sent after the handshake, even when
    /// asked before it, and taken as the current one without an echo.
    #[test]
    fn a_setting_asked_is_sent_and_taken() {
        use crate::model::{Setting, Step};
        let (computer, other) = Link::pair().unwrap();
        let fake = earbuds(other, vec![hex("04 00 04 00 09 00 0a 01 00 00 00")], false);
        let (commands_tx, commands) = mpsc::channel();
        // Asked before the handshake: it waits for it.
        commands_tx
            .send(Command::Setting(Setting::PressSpeed(Step::Most)))
            .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopper = stop.clone();
        let mut states = Vec::new();
        let ended = drive(&computer, Some(0x2027), &commands, &stop, |u| {
            if let Update::State(state) = u {
                if state.settings.ear_detection == Some(true) {
                    commands_tx
                        .send(Command::Setting(Setting::EarDetection(false)))
                        .unwrap();
                }
                if state.settings.ear_detection == Some(false) {
                    stopper.store(true, Ordering::Relaxed);
                }
                states.push(state);
            }
        });
        assert_eq!(ended, Ended::Stopped);
        drop(computer);
        let sent = fake.join().unwrap();
        assert_eq!(
            sent[..4],
            [
                aap::HANDSHAKE.to_vec(),
                aap::NOTIFICATIONS.to_vec(),
                aap::KEYS_REQUEST.to_vec(),
                aap::setting_frame(Setting::PressSpeed(Step::Most)).to_vec(),
            ]
        );
        assert!(sent.contains(&hex("04 00 04 00 09 00 0a 02 00 00 00")));
        let last = states.last().unwrap();
        assert_eq!(last.settings.ear_detection, Some(false));
        assert_eq!(last.settings.press_speed, Some(Step::Most));
    }

    #[test]
    fn earbuds_that_leave_end_the_conversation() {
        let (computer, other) = Link::pair().unwrap();
        let fake = earbuds(other, vec![], true);
        let (_tx, commands) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let ended = drive(&computer, None, &commands, &stop, |_| {});
        assert_eq!(ended, Ended::Closed);
        fake.join().unwrap();
    }

    #[test]
    fn earbuds_gone_before_a_send_end_the_conversation_too() {
        // Gone between two frames the computer sends: the send is refused (`EPIPE`), and that
        // is their leaving, not a failure of the channel.
        let (computer, other) = Link::pair().unwrap();
        drop(other);
        let (_tx, commands) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let ended = drive(&computer, None, &commands, &stop, |_| {});
        assert_eq!(ended, Ended::Closed);
    }

    #[test]
    fn silent_earbuds_are_given_up() {
        let (computer, _other) = Link::pair().unwrap();
        let (_tx, commands) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        let ended = drive(&computer, None, &commands, &stop, |_| {});
        assert_eq!(ended, Ended::Silent);
        assert!(started.elapsed() >= HANDSHAKE_TIMEOUT);
    }
}
