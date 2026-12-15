//! The service's heart with a fake locker and a fake notifier, the clock moved by hand: from the
//! setting and what BlueZ says to the notification and the lock; another phone chosen; the
//! link wanted only when it makes sense.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use desktop_config::dynamic_lock::{Address, Config, Sensitivity};
use dynamic_lock::bluez::{Phone, Seen};
use dynamic_lock::locker::{Error, Locker};
use dynamic_lock::notice::Notifier;
use dynamic_lock::presence::{Action, Adapter, Lost, State, Timings};
use dynamic_lock::radio::Failure;
use dynamic_lock::service::{Input, Service};

const PHONE: Address = Address([0x00, 0x11, 0x22, 0xAA, 0xBB, 0xCC]);
const OTHER: Address = Address([0x00, 0x11, 0x22, 0xAA, 0xBB, 0xCD]);

#[derive(Clone, Default)]
struct Locks(Arc<AtomicUsize>);

impl Locker for Locks {
    async fn lock(&self) -> Result<(), Error> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Shown(Arc<Mutex<Vec<String>>>);

impl Notifier for Shown {
    fn show(&mut self, seconds: u64) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("show {seconds}"));
    }

    fn withdraw(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(String::from("withdraw"));
    }
}

fn on(phone: Address) -> Config {
    Config {
        enabled: true,
        phone: Some(phone),
        sensitivity: Sensitivity::Medium,
    }
}

fn seen(connected: bool) -> Input {
    Input::Bluez(Seen::Phone(Phone {
        adapter: Adapter::Ready,
        index: Some(0),
        path: Some(String::from("/org/bluez/hci0/dev_00_11_22_AA_BB_CC")),
        paired: true,
        connected,
    }))
}

struct Bench {
    service: Service<Locks, Shown>,
    locks: Locks,
    shown: Shown,
    start: Instant,
}

impl Bench {
    fn new() -> Self {
        let locks = Locks::default();
        let shown = Shown::default();
        let start = Instant::now();
        let service = Service::new(Timings::default(), start, locks.clone(), shown.clone());
        Self {
            service,
            locks,
            shown,
            start,
        }
    }

    fn at(&mut self, seconds: u64, input: Input) -> Vec<Action> {
        self.service
            .step(self.start + Duration::from_secs(seconds), input)
    }

    /// Ticks every second from `from` to `to`.
    fn ticks(&mut self, from: u64, to: u64) {
        for second in from..=to {
            self.at(second, Input::Tick);
        }
    }

    fn locks(&self) -> usize {
        self.locks.0.load(Ordering::SeqCst)
    }

    fn shown(&self) -> Vec<String> {
        self.shown
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[test]
fn the_phone_leaving_notifies_then_locks_once() {
    let mut bench = Bench::new();
    assert_eq!(bench.service.state(), State::Off);
    assert_eq!(bench.service.wanted(), None);
    bench.at(0, Input::Setting(on(PHONE)));
    assert_eq!(bench.service.state(), State::NoAdapter);
    bench.at(0, seen(false));
    assert_eq!(bench.service.state(), State::Waiting);
    // The link is wanted as soon as the phone is paired and the adapter on.
    assert_eq!(bench.service.wanted(), Some((0, PHONE)));
    bench.at(1, seen(true));
    bench.at(2, Input::Signal(-3));
    assert_eq!(bench.service.state(), State::Near);
    bench.ticks(3, 60);
    // Out of range.
    bench.at(60, Input::Bluez(Seen::Lost(Lost::Away)));
    bench.at(60, seen(false));
    assert_eq!(bench.service.state(), State::OutOfRange);
    bench.ticks(61, 79);
    assert!(bench.shown().is_empty());
    bench.ticks(80, 80);
    assert_eq!(bench.shown(), ["show 10"]);
    assert_eq!(bench.service.state(), State::Leaving);
    bench.ticks(81, 89);
    assert_eq!(bench.locks(), 0);
    bench.ticks(90, 90);
    assert_eq!(bench.locks(), 1);
    assert_eq!(bench.shown(), ["show 10", "withdraw"]);
    bench.at(91, Input::SessionLocked(true));
    bench.ticks(92, 600);
    assert_eq!(bench.locks(), 1);
}

#[test]
fn cancel_from_the_notification_keeps_the_session_open() {
    let mut bench = Bench::new();
    bench.at(0, Input::Setting(on(PHONE)));
    bench.at(0, seen(true));
    bench.at(10, seen(false));
    bench.ticks(11, 30);
    assert_eq!(bench.shown(), ["show 10"]);
    assert_eq!(bench.at(31, Input::Cancel), [Action::Withdraw]);
    bench.ticks(32, 600);
    assert_eq!(bench.locks(), 0);
}

#[test]
fn the_channel_says_when_the_phone_forgot_the_computer() {
    let mut bench = Bench::new();
    bench.at(0, Input::Setting(on(PHONE)));
    bench.at(0, seen(false));
    // A channel that fails out of range changes nothing: BlueZ says whether the link is up.
    bench.at(1, Input::Channel(Failure::Away));
    assert_eq!(bench.service.state(), State::Waiting);
    bench.at(2, Input::Channel(Failure::Forgotten));
    assert_eq!(bench.service.state(), State::Forgotten);
    assert_eq!(bench.service.wanted(), None);
}

#[test]
fn another_phone_starts_again_and_off_wants_no_link() {
    let mut bench = Bench::new();
    bench.at(0, Input::Setting(on(PHONE)));
    bench.at(0, seen(true));
    assert_eq!(bench.service.state(), State::Near);
    bench.at(1, Input::Setting(on(OTHER)));
    assert_eq!(bench.service.phone(), Some(OTHER));
    assert_eq!(bench.service.state(), State::NoAdapter);
    assert_eq!(bench.service.wanted(), None);
    // The same phone, another sensitivity: kept.
    bench.at(2, seen(true));
    let high = Config {
        sensitivity: Sensitivity::High,
        ..on(OTHER)
    };
    bench.at(3, Input::Setting(high));
    assert_eq!(bench.service.state(), State::Near);
    // Off.
    bench.at(4, Input::Setting(Config::default()));
    assert_eq!(bench.service.state(), State::Off);
    assert_eq!(bench.service.wanted(), None);
    assert_eq!(bench.service.phone(), None);
}

#[test]
fn a_phone_chosen_while_locked_waits_for_the_unlock() {
    let mut bench = Bench::new();
    bench.at(0, Input::SessionLocked(true));
    bench.at(1, Input::Setting(on(PHONE)));
    bench.at(1, seen(true));
    assert_eq!(bench.service.state(), State::Waiting);
    bench.at(2, seen(false));
    bench.ticks(3, 100);
    assert!(bench.shown().is_empty());
    assert_eq!(bench.locks(), 0);
}
