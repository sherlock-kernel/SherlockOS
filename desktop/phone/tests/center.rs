//! The iPhone's notification centre, driven by ANCS's bytes and a fake clock.

// The helpers may unwrap like the tests (clippy.toml).
#![cfg(test)]

use std::time::{Duration, Instant};

use phone::ancs::{self, Action, Attribute, Category, Command, Kind};
use phone::center::{Center, Effect, GIVE_UP, OPEN_MAX};

const SMS: &str = "com.apple.MobileSMS";

fn none(_: &str) -> bool {
    false
}

fn added(center: &mut Center, uid: u32, flags: u8, category: u8, now: Instant) -> Vec<Effect> {
    center
        .event(&ancs::event_bytes(Kind::Added, flags, category, uid), now)
        .unwrap()
}

/// The phone answers `uid`'s attributes for `app`.
fn answer(center: &mut Center, uid: u32, app: &str, title: &str, now: Instant) -> Vec<Effect> {
    let bytes = ancs::answer_bytes(
        uid,
        &[
            (Attribute::AppIdentifier, app),
            (Attribute::Title, title),
            (Attribute::Message, "Hello <b>you</b>"),
            (Attribute::PositiveActionLabel, "Accept"),
            (Attribute::NegativeActionLabel, "Clear"),
        ],
    );
    center.data(&bytes, now, &none)
}

fn shows(effects: &[Effect]) -> Vec<&phone::center::Shown> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Show(s) => Some(s),
            _ => None,
        })
        .collect()
}

#[test]
fn a_notification_asks_its_attributes_then_its_application_then_shows() {
    let now = Instant::now();
    let mut center = Center::default();
    let effects = added(&mut center, 7, 0b11000, 4, now);
    assert_eq!(effects, [Effect::Write(Command::NotificationAttributes(7))]);
    let effects = answer(&mut center, 7, SMS, "Claire", now);
    assert_eq!(effects, [Effect::Write(Command::AppAttributes(SMS.into()))]);
    let effects = center.data(&ancs::app_answer_bytes(SMS, "Messages"), now, &none);
    let shown = shows(&effects);
    assert_eq!(shown.len(), 1);
    let first = shown[0];
    assert_eq!((first.uid, first.replaces), (7, 0));
    assert_eq!(first.category, Category::Social);
    assert_eq!(first.app_name, "Messages");
    assert_eq!(first.notification.title, "Claire");
    assert_eq!(first.notification.positive.as_deref(), Some("Accept"));
    assert!(!first.quiet);
    center.shown(7, 100);
    assert_eq!(center.apps(), [(SMS.to_owned(), "Messages".to_owned())]);
    // The next one of the same application: no second question of its name.
    let effects = added(&mut center, 8, 0, 4, now);
    assert_eq!(effects, [Effect::Write(Command::NotificationAttributes(8))]);
    let effects = answer(&mut center, 8, SMS, "Paul", now);
    assert_eq!(shows(&effects).len(), 1);
    // Modified: replaces the desktop's notification.
    added(&mut center, 7, 0, 4, now);
    let modified = center
        .event(&ancs::event_bytes(Kind::Modified, 0, 4, 7), now)
        .unwrap();
    assert!(modified.is_empty(), "already asked: {modified:?}");
    let effects = answer(&mut center, 7, SMS, "Claire (2)", now);
    assert_eq!(shows(&effects)[0].replaces, 100);
}

#[test]
fn the_buttons_removal_and_closing() {
    let now = Instant::now();
    let mut center = Center::default();
    added(&mut center, 1, 0, 1, now);
    answer(&mut center, 1, "com.apple.mobilephone", "Maman", now);
    center.data(
        &ancs::app_answer_bytes("com.apple.mobilephone", "Téléphone"),
        now,
        &none,
    );
    center.shown(1, 55);
    assert_eq!(
        center.action(55, "positive"),
        Some(Command::PerformAction(1, Action::Positive))
    );
    assert_eq!(
        center.action(55, "negative"),
        Some(Command::PerformAction(1, Action::Negative))
    );
    assert_eq!(center.action(55, "default"), None);
    assert_eq!(center.action(56, "positive"), None);
    let removed = center
        .event(&ancs::event_bytes(Kind::Removed, 0, 1, 1), now)
        .unwrap();
    assert_eq!(removed, [Effect::Close(55)]);
    assert_eq!(center.action(55, "positive"), None);
    // Closed on the desktop: the phone's notification is let be.
    added(&mut center, 2, 0, 1, now);
    answer(&mut center, 2, "com.apple.mobilephone", "Papa", now);
    center.shown(2, 56);
    center.closed(56);
    assert!(
        center
            .event(&ancs::event_bytes(Kind::Removed, 0, 1, 2), now)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn every_application_shows_but_a_muted_one() {
    let now = Instant::now();
    let mut center = Center::default();
    let muted = |app: &str| app == "com.facebook.Messenger";
    added(&mut center, 1, 0, 4, now);
    center.data(
        &ancs::answer_bytes(
            1,
            &[
                (Attribute::AppIdentifier, "com.facebook.Messenger"),
                (Attribute::Title, "x"),
            ],
        ),
        now,
        &muted,
    );
    let effects = center.data(
        &ancs::app_answer_bytes("com.facebook.Messenger", "Messenger"),
        now,
        &muted,
    );
    assert!(shows(&effects).is_empty());
    // Listed all the same, for its switch in Control Room.
    assert_eq!(
        center.apps(),
        [("com.facebook.Messenger".to_owned(), "Messenger".to_owned())]
    );
    // Pre-existing ones show, quietly.
    added(&mut center, 2, ancs::Flags::PRE_EXISTING, 0, now);
    center.data(
        &ancs::answer_bytes(
            2,
            &[(Attribute::AppIdentifier, "x.y"), (Attribute::Title, "t")],
        ),
        now,
        &muted,
    );
    let effects = center.data(&ancs::app_answer_bytes("x.y", "Y"), now, &muted);
    let shown = shows(&effects);
    assert!(shown[0].quiet && shown[0].pre_existing);
}

#[test]
fn a_late_answer_is_given_up_and_the_next_asked() {
    let now = Instant::now();
    let mut center = Center::default();
    added(&mut center, 1, 0, 0, now);
    assert!(
        added(&mut center, 2, 0, 0, now).is_empty(),
        "one command at a time"
    );
    assert!(
        center
            .tick(now + Duration::from_millis(500), &none)
            .is_empty()
    );
    let effects = center.tick(now + GIVE_UP, &none);
    assert_eq!(effects, [Effect::Write(Command::NotificationAttributes(2))]);
    // An application that never says its name: shown under its identifier.
    let later = now + GIVE_UP;
    answer(&mut center, 2, "com.example.app", "t", later);
    let effects = center.tick(later + GIVE_UP, &none);
    assert_eq!(shows(&effects)[0].app_name, "com.example.app");
    // A wrong answer: left out, the next command written.
    added(&mut center, 3, 0, 0, later);
    added(&mut center, 4, 0, 0, later);
    let effects = center.data(&[9, 9, 9, 9, 9, 9], later, &none);
    assert_eq!(effects, [Effect::Write(Command::NotificationAttributes(4))]);
}

#[test]
fn at_most_so_many_are_open_and_clear_closes_them() {
    let now = Instant::now();
    let mut center = Center::default();
    for uid in 0..=OPEN_MAX as u32 {
        added(&mut center, uid, 0, 0, now);
        let effects = answer(&mut center, uid, "x.y", "t", now);
        let effects = if uid == 0 {
            center.data(&ancs::app_answer_bytes("x.y", "Y"), now, &none)
        } else {
            effects
        };
        if uid as usize == OPEN_MAX {
            assert_eq!(effects[0], Effect::Close(1000));
        }
        center.shown(uid, 1000 + uid);
    }
    let closed = center.clear();
    assert_eq!(closed.len(), OPEN_MAX);
    assert!(center.apps().is_empty());
}
