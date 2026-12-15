//! Whether the phone is near, and when the session locks (ADR 0074). A state machine without a
//! clock of its own: every call gives the time, so the tests move it by hand, and nothing here
//! sleeps, reads a bus or touches Bluetooth.
//!
//! - The phone is **near** when the link is up and, at `Medium` and `High`, its last signal is
//!   above the threshold (or none was read yet).
//! - It is **away** when the link has been down for `Timings::away`, or, at `Medium` and `High`,
//!   when every signal read for `Timings::away` (`Timings::readings` at least) was at or below
//!   the threshold.
//! - Once away, and only if **armed**, the notification is shown; `Timings::grace` later, the
//!   session locks. The phone near again or « Annuler » withdraw the notification.
//! - **Armed** only once the phone was near since the setting was turned on, since the session
//!   was unlocked, since « Annuler » and since the sleep: no lock ever follows another without the
//!   phone coming back in between.
//!
//! What it asks for is an `Action`: notify, withdraw, lock. There is no action that unlocks.

use std::time::{Duration, Instant};

use desktop_config::dynamic_lock::Sensitivity;

/// The delays of ADR 0074.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timings {
    /// How long the phone must be away before the notification.
    pub away: Duration,
    /// How long the notification shows before the lock.
    pub grace: Duration,
    /// The signals read, at least, before a weak signal counts as away.
    pub readings: usize,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            away: Duration::from_secs(20),
            grace: Duration::from_secs(10),
            readings: 5,
        }
    }
}

/// The signal at or below which the phone is weak, in dB from the controller's golden range
/// (HCI « Read RSSI » on a classic link); `None` at `Low`, where only the link counts. Starting
/// values from Windows' defaults, to be measured (ADR 0074).
pub fn threshold(sensitivity: Sensitivity) -> Option<i8> {
    match sensitivity {
        Sensitivity::Low => None,
        Sensitivity::Medium => Some(-20),
        Sensitivity::High => Some(-10),
    }
}

/// The computer's Bluetooth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adapter {
    Ready,
    Off,
    Missing,
}

/// Why the link went down, from BlueZ's reason (`Device1.Disconnected`) or the channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    /// Out of range, the phone's Bluetooth off, the channel failed: it counts as leaving.
    Away,
    /// The user disconnected the phone from this computer: wait until it links again.
    ByUser,
    /// The phone no longer knows this computer: wait until it is paired again.
    Forgotten,
    /// The computer went to sleep: nothing.
    Suspend,
}

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The setting: the sensitivity while on with a phone, `None` when off.
    Setting(Option<Sensitivity>),
    Adapter(Adapter),
    /// Whether the chosen phone is paired.
    Paired(bool),
    /// The link to the phone is up.
    Linked,
    Lost(Lost),
    /// A signal read on the link, in dB from the golden range.
    Signal(i8),
    /// The session locked (`true`) or unlocked, whoever did it.
    SessionLocked(bool),
    /// The machine goes to sleep.
    Sleep,
    /// « Annuler » in the notification.
    Cancel,
}

/// What the service must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Show « Ton téléphone s'est éloigné », with « Annuler ».
    Notify,
    /// Take the notification back.
    Withdraw,
    /// Lock the session.
    Lock,
}

/// What Control Room shows, and the service publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The setting is off, or no phone is chosen.
    Off,
    /// No Bluetooth adapter.
    NoAdapter,
    /// The computer's Bluetooth is off.
    BluetoothOff,
    /// The chosen phone is not paired with this computer.
    NotPaired,
    /// The phone no longer knows this computer.
    Forgotten,
    /// The user disconnected the phone from this computer.
    Disconnected,
    /// Not armed: waiting for the phone to be near once.
    Waiting,
    Near,
    /// Linked, the signal weak.
    Weak,
    /// The link is down.
    OutOfRange,
    /// The notification shows: the session locks unless the phone comes back.
    Leaving,
}

impl State {
    /// Its name on the session bus.
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::NoAdapter => "no-adapter",
            Self::BluetoothOff => "bluetooth-off",
            Self::NotPaired => "not-paired",
            Self::Forgotten => "forgotten",
            Self::Disconnected => "disconnected",
            Self::Waiting => "waiting",
            Self::Near => "near",
            Self::Weak => "weak",
            Self::OutOfRange => "out-of-range",
            Self::Leaving => "leaving",
        }
    }
}

/// The link as the machine sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    Up,
    /// Down since then, and not given up.
    Down(Instant),
    /// Down, and waiting for something the user does: `ByUser` or `Forgotten`.
    Held(Lost),
}

/// The state machine.
#[derive(Debug, Clone)]
pub struct Presence {
    timings: Timings,
    sensitivity: Option<Sensitivity>,
    adapter: Adapter,
    paired: bool,
    locked: bool,
    link: Link,
    /// Weak since then, and how many weak signals were read since.
    weak: Option<(Instant, usize)>,
    /// The last signal read on the current link.
    signal: Option<i8>,
    armed: bool,
    /// When the notification was shown.
    notified: Option<Instant>,
}

impl Presence {
    /// Off, the link down since `now`.
    pub fn new(timings: Timings, now: Instant) -> Self {
        Self {
            timings,
            sensitivity: None,
            adapter: Adapter::Missing,
            paired: false,
            locked: false,
            link: Link::Down(now),
            weak: None,
            signal: None,
            armed: false,
            notified: None,
        }
    }

    /// Takes `event` at `now`, then does what the time asks.
    pub fn handle(&mut self, now: Instant, event: Event) -> Vec<Action> {
        let mut actions = Vec::new();
        match event {
            Event::Setting(sensitivity) => {
                if sensitivity.is_none() || self.sensitivity.is_none() {
                    self.armed = false;
                }
                if sensitivity != self.sensitivity {
                    self.weak = None;
                }
                self.sensitivity = sensitivity;
                // Turned off, a phone held for the user's sake is let go: turned on again, it is
                // tried again.
                if sensitivity.is_none() && matches!(self.link, Link::Held(_)) {
                    self.link = Link::Down(now);
                }
            }
            Event::Adapter(adapter) => self.adapter = adapter,
            Event::Paired(paired) => {
                // Paired again, not only still paired: the bond is new, the phone can be tried.
                if paired && !self.paired && self.link == Link::Held(Lost::Forgotten) {
                    self.link = Link::Down(now);
                }
                self.paired = paired;
            }
            Event::Linked => {
                if self.link != Link::Up {
                    self.link = Link::Up;
                    self.weak = None;
                    self.signal = None;
                }
            }
            Event::Lost(lost) => {
                self.weak = None;
                self.signal = None;
                // BlueZ's reason and the end of the connection come in either order: a link
                // held for the user's sake stays held. Off, nothing is held: the service closed
                // the link itself.
                self.link = match (lost, self.link) {
                    (_, Link::Held(held)) => Link::Held(held),
                    (Lost::ByUser | Lost::Forgotten, _) if self.sensitivity.is_some() => {
                        Link::Held(lost)
                    }
                    (_, Link::Down(since)) => Link::Down(since),
                    _ => Link::Down(now),
                };
            }
            Event::Signal(signal) => {
                if self.link == Link::Up {
                    self.signal = Some(signal);
                    let weak = self.threshold().is_some_and(|t| signal <= t);
                    self.weak = match (weak, self.weak) {
                        (false, _) => None,
                        (true, None) => Some((now, 1)),
                        (true, Some((since, count))) => Some((since, count + 1)),
                    };
                }
            }
            Event::SessionLocked(locked) => {
                self.locked = locked;
                self.armed = false;
            }
            Event::Sleep => {
                self.armed = false;
                self.weak = None;
                if let Link::Down(_) = self.link {
                    self.link = Link::Down(now);
                }
            }
            Event::Cancel => {
                if self.notified.is_some() {
                    self.armed = false;
                }
            }
        }
        actions.extend(self.tick(now));
        actions
    }

    /// What the time asks at `now`: call it every second.
    pub fn tick(&mut self, now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        if !self.counts() {
            self.armed = false;
        } else if self.near() {
            self.armed = true;
        }
        let leaving = self.armed && self.away(now);
        match (leaving, self.notified) {
            (true, None) => {
                self.notified = Some(now);
                actions.push(Action::Notify);
            }
            (true, Some(at)) if now.saturating_duration_since(at) >= self.timings.grace => {
                self.notified = None;
                self.armed = false;
                actions.push(Action::Withdraw);
                actions.push(Action::Lock);
            }
            (false, Some(_)) => {
                self.notified = None;
                actions.push(Action::Withdraw);
            }
            _ => {}
        }
        actions
    }

    /// What to show.
    pub fn state(&self) -> State {
        if self.sensitivity.is_none() {
            return State::Off;
        }
        match (self.adapter, self.paired, self.link) {
            (Adapter::Missing, ..) => State::NoAdapter,
            (Adapter::Off, ..) => State::BluetoothOff,
            (_, false, _) => State::NotPaired,
            (_, _, Link::Held(Lost::Forgotten)) => State::Forgotten,
            (_, _, Link::Held(_)) => State::Disconnected,
            _ if self.notified.is_some() => State::Leaving,
            _ if !self.armed => State::Waiting,
            (_, _, Link::Down(_)) => State::OutOfRange,
            _ if self.weak.is_some() => State::Weak,
            _ => State::Near,
        }
    }

    /// Whether the service should hold the link and read the signal: on, with an adapter that
    /// is on and the phone paired, and not given up for the user's sake.
    pub fn wants_link(&self) -> bool {
        self.sensitivity.is_some()
            && self.adapter == Adapter::Ready
            && self.paired
            && !matches!(self.link, Link::Held(_))
    }

    /// Whether anything is counted now: the link wanted, the session not locked.
    fn counts(&self) -> bool {
        self.wants_link() && !self.locked
    }

    fn threshold(&self) -> Option<i8> {
        self.sensitivity.and_then(threshold)
    }

    fn near(&self) -> bool {
        self.link == Link::Up
            && match (self.threshold(), self.signal) {
                (Some(threshold), Some(signal)) => signal > threshold,
                _ => true,
            }
    }

    fn away(&self, now: Instant) -> bool {
        let long = |since: Instant| now.saturating_duration_since(since) >= self.timings.away;
        match (self.link, self.weak) {
            (Link::Down(since), _) => long(since),
            (Link::Up, Some((since, count))) => count >= self.timings.readings && long(since),
            _ => false,
        }
    }
}
