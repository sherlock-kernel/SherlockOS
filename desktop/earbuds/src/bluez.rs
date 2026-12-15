//! Which devices of BlueZ get a channel (ADR 0073), and when one is tried again (lot EB-03).
//!
//! A device is a candidate when it is connected, paired, made by Apple by its own word (the rule
//! of lot Q-284: `Modalias` `bluetooth:v004C…` or Apple's `ManufacturerData`) and lists AAP's
//! service among its UUIDs. The `Supervisor` opens a channel to each candidate, closes those that
//! are no longer one, and tries a failed one again after 2, 4, 8 then 16 s; after that, not before
//! the device connects again.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::aap;

const DEVICE: &str = "org.bluez.Device1";
const APPLE: u16 = 0x004C;

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;
pub type Objects = HashMap<OwnedObjectPath, Interfaces>;

/// A device to talk to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Its BlueZ path, the name the service gives it on the session bus.
    pub path: String,
    pub address: String,
    /// Its Device ID product (`aap::product`).
    pub product: Option<u16>,
}

fn property<T: TryFrom<OwnedValue>>(
    properties: &HashMap<String, OwnedValue>,
    name: &str,
) -> Option<T> {
    properties
        .get(name)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| T::try_from(v).ok())
}

fn flag(properties: &HashMap<String, OwnedValue>, name: &str) -> bool {
    property(properties, name).unwrap_or(false)
}

/// Apple's identifier among the companies of `ManufacturerData`.
fn advertises_apple(properties: &HashMap<String, OwnedValue>) -> bool {
    let Some(Value::Dict(dict)) = properties.get("ManufacturerData").map(|v| &**v) else {
        return false;
    };
    dict.iter()
        .any(|(company, _)| matches!(company, Value::U16(APPLE)))
}

/// The candidates among BlueZ's objects, by path.
pub fn candidates(objects: &Objects) -> Vec<Candidate> {
    let mut found: Vec<Candidate> = objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let device = interfaces.get(DEVICE)?;
            if !flag(device, "Connected") || !flag(device, "Paired") {
                return None;
            }
            let modalias: Option<String> = property(device, "Modalias");
            let product = modalias.as_deref().and_then(aap::product);
            if product.is_none() && !advertises_apple(device) {
                return None;
            }
            let uuids: Vec<String> = property(device, "UUIDs").unwrap_or_default();
            if !uuids
                .iter()
                .any(|u| u.eq_ignore_ascii_case(aap::SERVICE_UUID))
            {
                return None;
            }
            let address: String = property(device, "Address")?;
            Some(Candidate {
                path: path.to_string(),
                address,
                product,
            })
        })
        .collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// BlueZ's objects, on the system bus.
pub async fn objects(bus: &Connection) -> zbus::Result<Objects> {
    let reply = bus
        .call_method(
            Some("org.bluez"),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await?;
    reply.body().deserialize()
}

/// Waits before the `n`th try again (n from 1): 2, 4, 8, 16 s; none after the fourth.
pub fn backoff(n: u32) -> Option<Duration> {
    (1..=4).contains(&n).then(|| Duration::from_secs(1 << n))
}

/// What the supervisor asks of the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Open(Candidate),
    Close(String),
}

#[derive(Debug, Clone)]
struct Tracked {
    candidate: Candidate,
    running: bool,
    failures: u32,
    retry: Option<Instant>,
}

/// The channels, opened, closed and tried again.
#[derive(Debug, Default)]
pub struct Supervisor {
    tracked: HashMap<String, Tracked>,
}

impl Supervisor {
    /// What to do now, with the candidates BlueZ gives and the time.
    pub fn plan(&mut self, candidates: &[Candidate], now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut gone: Vec<String> = self
            .tracked
            .keys()
            .filter(|path| !candidates.iter().any(|c| &c.path == *path))
            .cloned()
            .collect();
        gone.sort();
        for path in gone {
            if let Some(t) = self.tracked.remove(&path)
                && t.running
            {
                actions.push(Action::Close(path));
            }
        }
        for candidate in candidates {
            let tracked = self
                .tracked
                .entry(candidate.path.clone())
                .or_insert_with(|| Tracked {
                    candidate: candidate.clone(),
                    running: false,
                    failures: 0,
                    retry: Some(now),
                });
            tracked.candidate = candidate.clone();
            if !tracked.running && tracked.retry.is_some_and(|at| at <= now) {
                tracked.running = true;
                tracked.retry = None;
                actions.push(Action::Open(candidate.clone()));
            }
        }
        actions
    }

    /// A channel answered the handshake: its failures are forgotten.
    pub fn speaking(&mut self, path: &str) {
        if let Some(t) = self.tracked.get_mut(path) {
            t.failures = 0;
        }
    }

    /// A channel ended. Tried again later while the device stays a candidate, four times at most.
    pub fn ended(&mut self, path: &str, now: Instant) {
        if let Some(t) = self.tracked.get_mut(path) {
            t.running = false;
            t.failures += 1;
            t.retry = backoff(t.failures).map(|wait| now + wait);
        }
    }

    /// The next time a channel is to be tried again, if any.
    pub fn next_retry(&self) -> Option<Instant> {
        self.tracked
            .values()
            .filter(|t| !t.running)
            .filter_map(|t| t.retry)
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(connected: bool, modalias: Option<&str>, uuids: &[&str]) -> Interfaces {
        let mut properties: HashMap<String, OwnedValue> = HashMap::new();
        properties.insert("Connected".into(), OwnedValue::from(connected));
        properties.insert("Paired".into(), OwnedValue::from(true));
        properties.insert(
            "Address".into(),
            OwnedValue::try_from(Value::from("A0:B1:C2:D3:E4:F5")).unwrap(),
        );
        if let Some(m) = modalias {
            properties.insert(
                "Modalias".into(),
                OwnedValue::try_from(Value::from(m)).unwrap(),
            );
        }
        let uuids: Vec<String> = uuids.iter().map(|u| (*u).to_owned()).collect();
        properties.insert(
            "UUIDs".into(),
            OwnedValue::try_from(Value::from(uuids)).unwrap(),
        );
        HashMap::from([(DEVICE.to_owned(), properties)])
    }

    fn objects(list: Vec<(&str, Interfaces)>) -> Objects {
        list.into_iter()
            .map(|(p, i)| (OwnedObjectPath::try_from(p).unwrap(), i))
            .collect()
    }

    #[test]
    fn only_connected_apple_devices_speaking_aap_are_candidates() {
        let aap = aap::SERVICE_UUID.to_uppercase();
        let objects = objects(vec![
            (
                "/org/bluez/hci0/dev_A",
                device(true, Some("bluetooth:v004Cp2027d0B21"), &[&aap]),
            ),
            // Not connected.
            (
                "/org/bluez/hci0/dev_B",
                device(false, Some("bluetooth:v004Cp2027d0B21"), &[&aap]),
            ),
            // Not Apple's: another maker that lists the same service is not trusted with it.
            (
                "/org/bluez/hci0/dev_C",
                device(true, Some("bluetooth:v0075p0100d0001"), &[&aap]),
            ),
            // Apple's, without AAP (a keyboard).
            (
                "/org/bluez/hci0/dev_D",
                device(true, Some("bluetooth:v004Cp0267d0001"), &[]),
            ),
        ]);
        let found = candidates(&objects);
        assert_eq!(
            found,
            vec![Candidate {
                path: "/org/bluez/hci0/dev_A".into(),
                address: "A0:B1:C2:D3:E4:F5".into(),
                product: Some(0x2027),
            }]
        );
    }

    fn one(c: &Candidate) -> &[Candidate] {
        std::slice::from_ref(c)
    }

    #[test]
    fn a_failed_channel_is_tried_again_four_times_then_left() {
        let c = Candidate {
            path: "/d".into(),
            address: "A0:B1:C2:D3:E4:F5".into(),
            product: None,
        };
        let mut s = Supervisor::default();
        let t0 = Instant::now();
        assert_eq!(s.plan(one(&c), t0), vec![Action::Open(c.clone())]);
        // Running: nothing more.
        assert_eq!(s.plan(one(&c), t0), vec![]);
        let mut now = t0;
        for wait in [2, 4, 8, 16] {
            s.ended("/d", now);
            assert_eq!(s.plan(one(&c), now + Duration::from_secs(wait - 1)), vec![]);
            now += Duration::from_secs(wait);
            assert_eq!(s.next_retry(), Some(now));
            assert_eq!(s.plan(one(&c), now), vec![Action::Open(c.clone())]);
        }
        s.ended("/d", now);
        assert_eq!(s.next_retry(), None);
        assert_eq!(s.plan(one(&c), now + Duration::from_secs(3600)), vec![]);
        // The device leaves and comes back: a fresh start.
        assert_eq!(s.plan(&[], now), vec![]);
        assert_eq!(s.plan(one(&c), now), vec![Action::Open(c.clone())]);
        // Speaking resets the count.
        s.ended("/d", now);
        assert_eq!(s.plan(one(&c), now + Duration::from_secs(2)).len(), 1);
        s.speaking("/d");
        s.ended("/d", now);
        assert_eq!(s.next_retry(), Some(now + Duration::from_secs(2)));
        // Running and gone: closed.
        assert_eq!(s.plan(one(&c), now + Duration::from_secs(2)).len(), 1);
        assert_eq!(s.plan(&[], now), vec![Action::Close("/d".into())]);
    }
}
