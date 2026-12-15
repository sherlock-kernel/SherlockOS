//! The presence state machine with a clock moved by hand: the phone near, weak, gone, the
//! notification and its delay, « Annuler », no loop, the computer's Bluetooth, the user's
//! disconnection, a forgotten bond, the sleep, and the phone coming back while locked.

use std::time::{Duration, Instant};

use desktop_config::dynamic_lock::Sensitivity;
use dynamic_lock::presence::{Action, Adapter, Event, Lost, Presence, State, Timings};

/// The machine and its clock.
struct Bench {
    presence: Presence,
    start: Instant,
    now: Instant,
}

impl Bench {
    /// On at `sensitivity`, Bluetooth on, the phone paired and linked: near and armed.
    fn near(sensitivity: Sensitivity) -> Self {
        let start = Instant::now();
        let mut bench = Self {
            presence: Presence::new(Timings::default(), start),
            start,
            now: start,
        };
        assert!(bench.on(Event::Setting(Some(sensitivity))).is_empty());
        assert!(bench.on(Event::Adapter(Adapter::Ready)).is_empty());
        assert!(bench.on(Event::Paired(true)).is_empty());
        assert!(bench.presence.wants_link());
        assert!(bench.on(Event::Linked).is_empty());
        assert_eq!(bench.presence.state(), State::Near);
        bench
    }

    fn on(&mut self, event: Event) -> Vec<Action> {
        self.presence.handle(self.now, event)
    }

    /// Moves the clock second by second to `seconds` after the start, ticking each second, and
    /// gives every action asked meanwhile with the second it came.
    fn until(&mut self, seconds: u64) -> Vec<(u64, Action)> {
        let mut actions = Vec::new();
        while self.now < self.start + Duration::from_secs(seconds) {
            self.now += Duration::from_secs(1);
            let at = (self.now - self.start).as_secs();
            actions.extend(self.presence.tick(self.now).into_iter().map(|a| (at, a)));
        }
        actions
    }

    /// A signal read every 2 s up to `seconds` after the start.
    fn signals(&mut self, signal: i8, seconds: u64) -> Vec<(u64, Action)> {
        let mut actions = Vec::new();
        while self.now < self.start + Duration::from_secs(seconds) {
            actions.extend(self.until((self.now - self.start).as_secs() + 2));
            let at = (self.now - self.start).as_secs();
            actions.extend(self.on(Event::Signal(signal)).into_iter().map(|a| (at, a)));
        }
        actions
    }
}

#[test]
fn the_link_lost_notifies_after_20_s_then_locks_10_s_later() {
    let mut bench = Bench::near(Sensitivity::Low);
    bench.until(100);
    assert!(bench.on(Event::Lost(Lost::Away)).is_empty());
    assert_eq!(bench.presence.state(), State::OutOfRange);
    let actions = bench.until(140);
    assert_eq!(
        actions,
        [
            (120, Action::Notify),
            (130, Action::Withdraw),
            (130, Action::Lock)
        ]
    );
    // Locked by it: nothing more, even long after.
    bench.on(Event::SessionLocked(true));
    assert!(bench.until(600).is_empty());
}

#[test]
fn the_phone_back_within_the_delays_locks_nothing() {
    let mut bench = Bench::near(Sensitivity::Low);
    bench.on(Event::Lost(Lost::Away));
    assert!(bench.until(19).is_empty());
    assert!(bench.on(Event::Linked).is_empty());
    assert!(bench.until(100).is_empty());
    // Back while the notification shows: it is taken back, no lock.
    bench.on(Event::Lost(Lost::Away));
    assert_eq!(bench.until(125), [(120, Action::Notify)]);
    assert_eq!(bench.presence.state(), State::Leaving);
    assert_eq!(bench.on(Event::Linked), [Action::Withdraw]);
    assert_eq!(bench.presence.state(), State::Near);
    assert!(bench.until(300).is_empty());
}

#[test]
fn a_weak_signal_for_20_s_counts_as_away_at_medium_and_high() {
    let mut bench = Bench::near(Sensitivity::Medium);
    // At the desk: −5 then −15, above −20.
    assert!(bench.signals(-5, 50).is_empty());
    assert!(bench.signals(-15, 100).is_empty());
    assert_eq!(bench.presence.state(), State::Near);
    // A dip shorter than 20 s does nothing.
    assert!(bench.signals(-30, 110).is_empty());
    assert_eq!(bench.presence.state(), State::Weak);
    assert!(bench.signals(-8, 120).is_empty());
    assert_eq!(bench.presence.state(), State::Near);
    // Weak from 122 on: notified 20 s after the first weak reading, locked 10 s later.
    let actions = bench.signals(-25, 160);
    assert_eq!(
        actions,
        [
            (142, Action::Notify),
            (152, Action::Withdraw),
            (152, Action::Lock)
        ]
    );

    // At high, −15 is already weak.
    let mut high = Bench::near(Sensitivity::High);
    assert_eq!(high.signals(-15, 40).first(), Some(&(22, Action::Notify)));
}

#[test]
fn the_signal_never_counts_at_low() {
    let mut bench = Bench::near(Sensitivity::Low);
    assert!(bench.signals(-60, 300).is_empty());
    assert_eq!(bench.presence.state(), State::Near);
}

#[test]
fn cancel_takes_the_notification_back_and_nothing_locks_until_the_phone_is_back() {
    let mut bench = Bench::near(Sensitivity::Low);
    bench.on(Event::Lost(Lost::Away));
    assert_eq!(bench.until(22), [(20, Action::Notify)]);
    assert_eq!(bench.on(Event::Cancel), [Action::Withdraw]);
    assert_eq!(bench.presence.state(), State::Waiting);
    // Still away: no notification again, ever.
    assert!(bench.until(600).is_empty());
    // Back, then away again: the machine is armed again.
    bench.on(Event::Linked);
    bench.on(Event::Lost(Lost::Away));
    assert_eq!(
        bench.until(640),
        [
            (620, Action::Notify),
            (630, Action::Withdraw),
            (630, Action::Lock)
        ]
    );
}

#[test]
fn cancel_without_a_notification_changes_nothing() {
    let mut bench = Bench::near(Sensitivity::Medium);
    assert!(bench.on(Event::Cancel).is_empty());
    assert_eq!(bench.presence.state(), State::Near);
    bench.on(Event::Lost(Lost::Away));
    assert_eq!(bench.until(22), [(20, Action::Notify)]);
}

#[test]
fn no_loop_an_unlock_with_the_phone_away_waits_for_the_phone() {
    let mut bench = Bench::near(Sensitivity::Low);
    bench.on(Event::Lost(Lost::Away));
    assert!(bench.until(30).contains(&(30, Action::Lock)));
    bench.on(Event::SessionLocked(true));
    bench.until(200);
    // Unlocked with the phone's Bluetooth still off: never locked again by it.
    assert!(bench.on(Event::SessionLocked(false)).is_empty());
    assert_eq!(bench.presence.state(), State::Waiting);
    assert!(bench.until(3600).is_empty());
}

#[test]
fn nothing_counts_while_the_session_is_locked_and_the_phone_never_unlocks() {
    let mut bench = Bench::near(Sensitivity::Medium);
    // Locked by hand, then the phone leaves and comes back many times: no action at all, not
    // even a lock, and certainly nothing that would open the session.
    assert!(bench.on(Event::SessionLocked(true)).is_empty());
    for round in 0..20 {
        let at = 60 * (round + 1);
        assert!(bench.on(Event::Lost(Lost::Away)).is_empty());
        assert!(bench.until(at - 20).is_empty());
        assert!(bench.on(Event::Linked).is_empty());
        assert!(bench.signals(-2, at).is_empty());
    }
    // Unlocked with the phone near: armed again, as before.
    assert!(bench.on(Event::SessionLocked(false)).is_empty());
    assert_eq!(bench.presence.state(), State::Near);
}

#[test]
fn the_computers_bluetooth_off_or_missing_never_locks() {
    for adapter in [Adapter::Off, Adapter::Missing] {
        let mut bench = Bench::near(Sensitivity::Low);
        assert!(bench.on(Event::Adapter(adapter)).is_empty());
        assert!(!bench.presence.wants_link());
        bench.on(Event::Lost(Lost::Away));
        assert!(bench.until(600).is_empty());
        let shown = match adapter {
            Adapter::Off => State::BluetoothOff,
            _ => State::NoAdapter,
        };
        assert_eq!(bench.presence.state(), shown);
        // Back on with the phone away: waits for it.
        bench.on(Event::Adapter(Adapter::Ready));
        assert!(bench.until(1200).is_empty());
        assert_eq!(bench.presence.state(), State::Waiting);
    }
}

#[test]
fn bluetooth_turned_off_while_the_notification_shows_takes_it_back() {
    let mut bench = Bench::near(Sensitivity::Low);
    bench.on(Event::Lost(Lost::Away));
    assert_eq!(bench.until(21), [(20, Action::Notify)]);
    assert_eq!(bench.on(Event::Adapter(Adapter::Off)), [Action::Withdraw]);
    assert!(bench.until(100).is_empty());
}

#[test]
fn the_user_disconnecting_the_phone_holds_until_it_links_again() {
    let mut bench = Bench::near(Sensitivity::Medium);
    assert!(bench.on(Event::Lost(Lost::ByUser)).is_empty());
    assert_eq!(bench.presence.state(), State::Disconnected);
    assert!(!bench.presence.wants_link());
    // The end of the connection after BlueZ's reason changes nothing.
    assert!(bench.on(Event::Lost(Lost::Away)).is_empty());
    assert_eq!(bench.presence.state(), State::Disconnected);
    assert!(bench.until(600).is_empty());
    // « Connecter », or the phone linking by itself.
    bench.on(Event::Linked);
    assert_eq!(bench.presence.state(), State::Near);
    assert!(bench.presence.wants_link());
}

#[test]
fn a_phone_that_forgot_the_computer_is_not_tried_until_paired_again() {
    let mut bench = Bench::near(Sensitivity::Low);
    bench.on(Event::Lost(Lost::Forgotten));
    assert_eq!(bench.presence.state(), State::Forgotten);
    assert!(!bench.presence.wants_link());
    // Still paired on the computer's side: BlueZ says so again and again, nothing changes.
    bench.on(Event::Paired(true));
    assert!(!bench.presence.wants_link());
    assert!(bench.until(600).is_empty());
    // Paired again: tried, and armed once linked.
    bench.on(Event::Paired(false));
    assert_eq!(bench.presence.state(), State::NotPaired);
    bench.on(Event::Paired(true));
    assert!(bench.presence.wants_link());
    bench.on(Event::Linked);
    assert_eq!(bench.presence.state(), State::Near);
}

#[test]
fn sleep_unarms_and_the_wake_up_counts_from_zero() {
    let mut bench = Bench::near(Sensitivity::Low);
    bench.on(Event::Lost(Lost::Away));
    bench.until(15);
    assert!(bench.on(Event::Sleep).is_empty());
    bench.on(Event::Lost(Lost::Suspend));
    // The compositor locks for the sleep; after the wake-up and the unlock, the phone away
    // locks nothing until it was near once.
    bench.on(Event::SessionLocked(true));
    bench.until(400);
    bench.on(Event::SessionLocked(false));
    assert!(bench.until(800).is_empty());
    bench.on(Event::Linked);
    assert_eq!(bench.presence.state(), State::Near);
}

#[test]
fn turned_off_takes_the_notification_back_and_on_again_waits_for_the_phone() {
    let mut bench = Bench::near(Sensitivity::Low);
    bench.on(Event::Lost(Lost::Away));
    assert_eq!(bench.until(20), [(20, Action::Notify)]);
    assert_eq!(bench.on(Event::Setting(None)), [Action::Withdraw]);
    assert_eq!(bench.presence.state(), State::Off);
    assert!(!bench.presence.wants_link());
    bench.on(Event::Setting(Some(Sensitivity::Low)));
    assert!(bench.until(600).is_empty());
    assert_eq!(bench.presence.state(), State::Waiting);
}

#[test]
fn a_phone_never_seen_since_the_start_never_locks() {
    let start = Instant::now();
    let mut presence = Presence::new(Timings::default(), start);
    for event in [
        Event::Setting(Some(Sensitivity::High)),
        Event::Adapter(Adapter::Ready),
        Event::Paired(true),
    ] {
        assert!(presence.handle(start, event).is_empty());
    }
    for second in 1..=3600 {
        assert!(
            presence
                .tick(start + Duration::from_secs(second))
                .is_empty()
        );
    }
    assert_eq!(presence.state(), State::Waiting);
}

#[test]
fn the_states_have_stable_names_on_the_bus() {
    let names = [
        State::Off,
        State::NoAdapter,
        State::BluetoothOff,
        State::NotPaired,
        State::Forgotten,
        State::Disconnected,
        State::Waiting,
        State::Near,
        State::Weak,
        State::OutOfRange,
        State::Leaving,
    ]
    .map(State::key);
    assert_eq!(
        names,
        [
            "off",
            "no-adapter",
            "bluetooth-off",
            "not-paired",
            "forgotten",
            "disconnected",
            "waiting",
            "near",
            "weak",
            "out-of-range",
            "leaving"
        ]
    );
}

#[test]
fn the_link_closed_by_the_service_itself_holds_nothing() {
    let mut bench = Bench::near(Sensitivity::Low);
    // Turned off, the service closes its channel: BlueZ says « local ».
    bench.on(Event::Setting(None));
    bench.on(Event::Lost(Lost::ByUser));
    bench.on(Event::Setting(Some(Sensitivity::Low)));
    assert!(bench.presence.wants_link());
    assert_eq!(bench.presence.state(), State::Waiting);
}
