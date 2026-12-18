//! Pairing (`kdeconnect.pair`), protocol 8.
//!
//! - A request is `{"pair":true,"timestamp":T}`, T the sender's clock in seconds; a request more
//!   than 30 minutes off this computer's clock is refused, as KDE Connect does.
//! - The answer is `{"pair":true}` (accepted) or `{"pair":false}` (refused); `{"pair":false}` from
//!   a paired device unpairs it.
//! - A request not answered within 30 seconds is over, on both sides.
//! - Both screens show the same eight characters (`verification_key`), so that the user sees he
//!   pairs with his own phone and not a neighbour's: the SHA-256 of both public keys, the larger
//!   first, and of the request's timestamp in decimal, its first eight hexadecimal digits in
//!   capitals.
//!
//! `Pairing` holds the state of one device and says what to send and to show; it reads no clock
//! and no socket (the times are given), so it is tested without either.

use std::time::{Duration, Instant};

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::packet::Packet;

pub const KIND: &str = "kdeconnect.pair";

/// How long a request waits for its answer.
pub const TIMEOUT: Duration = Duration::from_secs(30);

/// How far a request's timestamp may be from this computer's clock, in seconds.
pub const MAX_CLOCK_SKEW: i64 = 30 * 60;

/// The eight characters both devices show.
pub fn verification_key(own_public_key: &[u8], peer_public_key: &[u8], timestamp: i64) -> String {
    let (first, second) = if own_public_key >= peer_public_key {
        (own_public_key, peer_public_key)
    } else {
        (peer_public_key, own_public_key)
    };
    let mut hash = Sha256::new();
    hash.update(first);
    hash.update(second);
    hash.update(timestamp.to_string().as_bytes());
    hash.finalize()
        .iter()
        .take(4)
        .map(|b| format!("{b:02X}"))
        .collect()
}

/// A pairing packet read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    /// `pair: true` with a timestamp: a request (or an answer from an implementation that adds
    /// one; `Pairing` tells them apart by its state).
    Request(i64),
    /// `pair: true` without a timestamp: an acceptance.
    Accept,
    /// `pair: false`: a refusal, a cancellation, or an unpairing.
    Refuse,
}

impl Message {
    pub fn from_packet(packet: &Packet) -> Option<Message> {
        if packet.kind != KIND {
            return None;
        }
        let body = packet.body();
        match body.bool("pair")? {
            true => Some(match body.i64("timestamp") {
                Some(timestamp) => Message::Request(timestamp),
                None => Message::Accept,
            }),
            false => Some(Message::Refuse),
        }
    }

    pub fn to_packet(self) -> Packet {
        match self {
            Message::Request(timestamp) => {
                Packet::with(KIND, json!({"pair": true, "timestamp": timestamp}))
            }
            Message::Accept => Packet::with(KIND, json!({"pair": true})),
            Message::Refuse => Packet::with(KIND, json!({"pair": false})),
        }
    }
}

/// Where a device's pairing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    NotPaired,
    /// We asked, at `since`, with `timestamp`.
    Requested {
        since: Instant,
        timestamp: i64,
    },
    /// The device asked, at `since`, with `timestamp`: the user is shown the request.
    RequestedByPeer {
        since: Instant,
        timestamp: i64,
    },
    Paired,
}

/// What the daemon does after an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// Send this.
    Send(Message),
    /// Show the request with its timestamp (for the verification key).
    Ask(i64),
    /// Paired: pin the device's certificate, then show it.
    Paired,
    /// Paired, and this is to be sent (our acceptance).
    PairedSending(Message),
    /// Not paired any more (refused, cancelled, unpaired, timed out): forget the pin, if any;
    /// send the message when there is one.
    Unpaired(Option<Message>),
}

/// The pairing of one device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pairing {
    pub state: State,
}

impl Pairing {
    pub fn new(paired: bool) -> Pairing {
        Pairing {
            state: match paired {
                true => State::Paired,
                false => State::NotPaired,
            },
        }
    }

    pub fn paired(&self) -> bool {
        self.state == State::Paired
    }

    /// The timestamp of the request under way, for the verification key.
    pub fn timestamp(&self) -> Option<i64> {
        match self.state {
            State::Requested { timestamp, .. } | State::RequestedByPeer { timestamp, .. } => {
                Some(timestamp)
            }
            _ => None,
        }
    }

    /// The user asks to pair, at `now` (`clock`: seconds since 1970).
    pub fn request(&mut self, now: Instant, clock: i64) -> Outcome {
        match self.state {
            State::NotPaired => {
                self.state = State::Requested {
                    since: now,
                    timestamp: clock,
                };
                Outcome::Send(Message::Request(clock))
            }
            // The device asked first: asking is accepting.
            State::RequestedByPeer { .. } => self.accept(),
            State::Requested { .. } | State::Paired => Outcome::Nothing,
        }
    }

    /// The user accepts the device's request.
    pub fn accept(&mut self) -> Outcome {
        match self.state {
            State::RequestedByPeer { .. } => {
                self.state = State::Paired;
                Outcome::PairedSending(Message::Accept)
            }
            _ => Outcome::Nothing,
        }
    }

    /// The user refuses the device's request, cancels his own, or unpairs.
    pub fn refuse(&mut self) -> Outcome {
        match self.state {
            State::NotPaired => Outcome::Nothing,
            _ => {
                self.state = State::NotPaired;
                Outcome::Unpaired(Some(Message::Refuse))
            }
        }
    }

    /// A pairing packet from the device, at `now` (`clock`: seconds since 1970).
    pub fn receive(&mut self, message: Message, now: Instant, clock: i64) -> Outcome {
        match (self.state, message) {
            (State::Requested { .. }, Message::Accept | Message::Request(_)) => {
                self.state = State::Paired;
                Outcome::Paired
            }
            (State::NotPaired, Message::Request(timestamp)) => {
                if (clock - timestamp).abs() > MAX_CLOCK_SKEW {
                    return Outcome::Send(Message::Refuse);
                }
                self.state = State::RequestedByPeer {
                    since: now,
                    timestamp,
                };
                Outcome::Ask(timestamp)
            }
            // A paired device that asks again lost its pin: it is told it is still paired.
            (State::Paired, Message::Request(_)) => Outcome::Send(Message::Accept),
            (State::RequestedByPeer { .. }, Message::Request(timestamp)) => {
                self.state = State::RequestedByPeer {
                    since: now,
                    timestamp,
                };
                Outcome::Ask(timestamp)
            }
            (State::NotPaired, Message::Refuse) => Outcome::Nothing,
            (_, Message::Refuse) => {
                self.state = State::NotPaired;
                Outcome::Unpaired(None)
            }
            // An acceptance nobody asked for: ignored.
            (_, Message::Accept) => Outcome::Nothing,
        }
    }

    /// Time passes: a request older than `TIMEOUT` is over.
    pub fn tick(&mut self, now: Instant) -> Outcome {
        match self.state {
            State::Requested { since, .. } | State::RequestedByPeer { since, .. }
                if now.duration_since(since) >= TIMEOUT =>
            {
                self.state = State::NotPaired;
                Outcome::Unpaired(Some(Message::Refuse))
            }
            _ => Outcome::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two certificates made by KDE Connect's Android application, and the keys it computes for
    /// them (`PairingHandlerTest.kt`, kdeconnect-android 1.37).
    pub(crate) const ANDROID_A: &str = "MIIBkzCCATmgAwIBAgIBATAKBggqhkjOPQQDBDBTMS0wKwYDVQQDDCRlZTA2MWE3NV9lNDAzXzRlY2NfOTI2MV81ZmZlMjcyMmY2OTgxFDASBgNVBAsMC0tERSBDb25uZWN0MQwwCgYDVQQKDANLREUwHhcNMjMwOTE1MjIwMDAwWhcNMzQwOTE1MjIwMDAwWjBTMS0wKwYDVQQDDCRlZTA2MWE3NV9lNDAzXzRlY2NfOTI2MV81ZmZlMjcyMmY2OTgxFDASBgNVBAsMC0tERSBDb25uZWN0MQwwCgYDVQQKDANLREUwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAASqOIKTm5j6x8DKgYSkItLmjCgIXP0gkOW6bmVvloDGsYnvqYLMFGe7YW8g8lT/qPBTEfDOM4UpQ8X6jidE+XrnMAoGCCqGSM49BAMEA0gAMEUCIEpk6VNpbt3tfbWDf0TmoJftRq3wAs3Dke7d5vMZlivyAiEA/ZXtSRqPjs/2RN9SynKhSUA9/z0PNq6LYoAaC6TdomM=";
    pub(crate) const ANDROID_B: &str = "MIIBkzCCATmgAwIBAgIBATAKBggqhkjOPQQDBDBTMS0wKwYDVQQDDCQxNTdiYmMyOF82ZjJiXzRiMTZfYmQwMl8xMzM0NWMwMjU0M2MxFDASBgNVBAsMC0tERSBDb25uZWN0MQwwCgYDVQQKDANLREUwHhcNMjQwMTE3MjMwMDAwWhcNMzUwMTE3MjMwMDAwWjBTMS0wKwYDVQQDDCQxNTdiYmMyOF82ZjJiXzRiMTZfYmQwMl8xMzM0NWMwMjU0M2MxFDASBgNVBAsMC0tERSBDb25uZWN0MQwwCgYDVQQKDANLREUwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAAQ5W53rrDJps9v/sszQf0eLtvoGiRbfsY+snO6IJJfi1pFeHDQj2nAE+aTyUYelrcx1eIuqxFHnJTFt/HqXwuAvMAoGCCqGSM49BAMEA0gAMEUCIBIk3zKPz/M0c82nvCGFDXGGmfdojHsx3G5DbYNNKqFVAiEAzhBGe960/4NDiaVcOplBaeg5xNJKs3Kq+22J6JOii4Y=";

    pub(crate) fn base64(text: &str) -> Vec<u8> {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut bits = 0u32;
        let mut count = 0;
        let mut out = Vec::new();
        for c in text.bytes().filter(|c| *c != b'=') {
            let value = ALPHABET.iter().position(|a| *a == c).unwrap();
            bits = (bits << 6) | u32::try_from(value).unwrap();
            count += 6;
            if count >= 8 {
                count -= 8;
                out.push(u8::try_from((bits >> count) & 0xff).unwrap());
            }
        }
        out
    }

    #[test]
    fn the_verification_key_is_kde_connects() {
        let a = base64(ANDROID_A);
        let b = base64(ANDROID_B);
        let a = crate::der::fields(&a).unwrap();
        let b = crate::der::fields(&b).unwrap();
        assert_eq!(
            a.common_name.as_deref(),
            Some("ee061a75_e403_4ecc_9261_5ffe2722f698")
        );
        assert_eq!(
            verification_key(a.public_key, b.public_key, 1737228658),
            "54DC916E"
        );
        assert_eq!(
            verification_key(b.public_key, a.public_key, 1737228658),
            "54DC916E"
        );
        assert_eq!(
            verification_key(a.public_key, b.public_key, 2737228658),
            "8C07153A"
        );
    }

    #[test]
    fn packets_are_read_and_written() {
        for message in [
            Message::Request(1737228658),
            Message::Accept,
            Message::Refuse,
        ] {
            assert_eq!(Message::from_packet(&message.to_packet()), Some(message));
        }
        let ping = Packet::with("kdeconnect.ping", json!({}));
        assert_eq!(Message::from_packet(&ping), None);
        let odd = Packet::with(KIND, json!({"pair": "yes"}));
        assert_eq!(Message::from_packet(&odd), None);
    }

    #[test]
    fn we_ask_and_the_phone_accepts() {
        let now = Instant::now();
        let mut pairing = Pairing::new(false);
        assert_eq!(
            pairing.request(now, 1000),
            Outcome::Send(Message::Request(1000))
        );
        assert_eq!(pairing.timestamp(), Some(1000));
        assert_eq!(pairing.request(now, 1001), Outcome::Nothing);
        assert_eq!(pairing.receive(Message::Accept, now, 1002), Outcome::Paired);
        assert!(pairing.paired());
        assert_eq!(pairing.refuse(), Outcome::Unpaired(Some(Message::Refuse)));
    }

    #[test]
    fn the_phone_asks_and_the_user_answers() {
        let now = Instant::now();
        let mut pairing = Pairing::new(false);
        assert_eq!(
            pairing.receive(Message::Request(990), now, 1000),
            Outcome::Ask(990)
        );
        assert_eq!(pairing.accept(), Outcome::PairedSending(Message::Accept));
        assert_eq!(pairing.accept(), Outcome::Nothing);
        let mut pairing = Pairing::new(false);
        pairing.receive(Message::Request(990), now, 1000);
        assert_eq!(pairing.refuse(), Outcome::Unpaired(Some(Message::Refuse)));
        assert_eq!(pairing.state, State::NotPaired);
    }

    #[test]
    fn a_request_off_the_clock_or_too_old_is_over() {
        let now = Instant::now();
        let mut pairing = Pairing::new(false);
        assert_eq!(
            pairing.receive(Message::Request(0), now, 1_000_000),
            Outcome::Send(Message::Refuse)
        );
        assert_eq!(pairing.state, State::NotPaired);
        pairing.receive(Message::Request(1_000_000), now, 1_000_000);
        assert_eq!(
            pairing.tick(now + Duration::from_secs(29)),
            Outcome::Nothing
        );
        assert_eq!(
            pairing.tick(now + TIMEOUT),
            Outcome::Unpaired(Some(Message::Refuse))
        );
        assert_eq!(pairing.accept(), Outcome::Nothing);
    }

    #[test]
    fn a_paired_phone_unpairs_or_asks_again() {
        let now = Instant::now();
        let mut pairing = Pairing::new(true);
        assert_eq!(pairing.receive(Message::Accept, now, 0), Outcome::Nothing);
        assert_eq!(
            pairing.receive(Message::Request(0), now, 0),
            Outcome::Send(Message::Accept)
        );
        assert_eq!(
            pairing.receive(Message::Refuse, now, 0),
            Outcome::Unpaired(None)
        );
        assert!(!pairing.paired());
        assert_eq!(pairing.receive(Message::Refuse, now, 0), Outcome::Nothing);
    }
}
