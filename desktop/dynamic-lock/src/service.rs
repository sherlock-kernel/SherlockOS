//! The service's heart (ADR 0074): what comes from the setting, BlueZ, the link, the lock mark,
//! logind and the notification, turned into the presence machine's events; its actions done
//! with a locker and a notifier, which the tests replace. No thread, no bus, no clock here: the
//! caller gives the time and runs the threads (`main.rs`).

use std::time::Instant;

use desktop_config::dynamic_lock::{Address, Config};

use crate::bluez::{Phone, Seen};
use crate::locker::Locker;
use crate::notice::Notifier;
use crate::presence::{Action, Event, Lost, Presence, State, Timings};
use crate::radio::Failure;

/// A signal logged only when it moved by this much since the last one logged.
const LOGGED_STEP: i8 = 3;

/// What the service hears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Setting(Config),
    Bluez(Seen),
    /// The link's channel failed (`radio::Failure`).
    Channel(Failure),
    /// A signal read on the link.
    Signal(i8),
    /// The lock mark appeared (`true`) or went.
    SessionLocked(bool),
    Sleep,
    /// « Annuler » in the notification.
    Cancel,
    /// A second passed.
    Tick,
}

/// The service.
pub struct Service<L, N> {
    timings: Timings,
    presence: Presence,
    /// The phone watched, `None` when off.
    phone: Option<Address>,
    /// What BlueZ last said of it.
    seen: Phone,
    locked: bool,
    logged: Option<i8>,
    locker: L,
    notifier: N,
}

impl<L: Locker, N: Notifier> Service<L, N> {
    pub fn new(timings: Timings, now: Instant, locker: L, notifier: N) -> Self {
        Self {
            timings,
            presence: Presence::new(timings, now),
            phone: None,
            seen: Phone::missing(),
            locked: false,
            logged: None,
            locker,
            notifier,
        }
    }

    pub fn state(&self) -> State {
        self.presence.state()
    }

    /// The phone watched, whether on or not: BlueZ is read for it.
    pub fn phone(&self) -> Option<Address> {
        self.phone
    }

    /// The link the service should hold: the adapter's index and the phone.
    pub fn wanted(&self) -> Option<(u16, Address)> {
        self.seen
            .index
            .zip(self.phone)
            .filter(|_| self.presence.wants_link())
    }

    /// Takes `input` at `now` and does what it asks; the actions done, for the log and the
    /// tests.
    pub fn step(&mut self, now: Instant, input: Input) -> Vec<Action> {
        let events = self.events(now, input);
        // Each event ticks the machine; an input without one, only the time.
        let mut actions = match events.is_empty() {
            true => self.presence.tick(now),
            false => Vec::new(),
        };
        for event in events {
            actions.extend(self.presence.handle(now, event));
        }
        for action in &actions {
            self.run(*action);
        }
        actions
    }

    fn events(&mut self, now: Instant, input: Input) -> Vec<Event> {
        match input {
            Input::Setting(config) => {
                let watched = config.phone_watched();
                let mut events = Vec::new();
                if watched != self.phone {
                    // Another phone, or none: everything starts again, waiting for BlueZ.
                    self.presence = Presence::new(self.timings, now);
                    self.seen = Phone::missing();
                    self.phone = watched;
                    if self.locked {
                        events.push(Event::SessionLocked(true));
                    }
                }
                events.push(Event::Setting(watched.map(|_| config.sensitivity)));
                events
            }
            Input::Bluez(Seen::Phone(phone)) => {
                let before = std::mem::replace(&mut self.seen, phone.clone());
                let mut events = Vec::new();
                if phone.adapter != before.adapter {
                    events.push(Event::Adapter(phone.adapter));
                }
                if phone.paired != before.paired {
                    events.push(Event::Paired(phone.paired));
                }
                match (before.connected, phone.connected) {
                    (false, true) => events.push(Event::Linked),
                    (true, false) => events.push(Event::Lost(Lost::Away)),
                    _ => {}
                }
                events
            }
            Input::Bluez(Seen::Lost(lost)) => vec![Event::Lost(lost)],
            Input::Channel(Failure::Forgotten) => vec![Event::Lost(Lost::Forgotten)],
            // The link's state is BlueZ's: another profile may hold it while the channel fails.
            Input::Channel(_) => Vec::new(),
            Input::Signal(signal) => {
                if self
                    .logged
                    .is_none_or(|l| (i16::from(l) - i16::from(signal)).abs() >= LOGGED_STEP.into())
                {
                    tracing::info!("dynamic-lock: signal {signal} dB");
                    self.logged = Some(signal);
                }
                vec![Event::Signal(signal)]
            }
            Input::SessionLocked(locked) => {
                self.locked = locked;
                vec![Event::SessionLocked(locked)]
            }
            Input::Sleep => vec![Event::Sleep],
            Input::Cancel => vec![Event::Cancel],
            Input::Tick => Vec::new(),
        }
    }

    fn run(&mut self, action: Action) {
        match action {
            Action::Notify => {
                tracing::info!("dynamic-lock: the phone moved away, notified");
                self.notifier.show(self.timings.grace.as_secs());
            }
            Action::Withdraw => self.notifier.withdraw(),
            Action::Lock => {
                tracing::info!("dynamic-lock: locking the session");
                if let Err(err) = zbus::block_on(self.locker.lock()) {
                    tracing::warn!("dynamic-lock: {err}");
                }
            }
        }
    }
}
