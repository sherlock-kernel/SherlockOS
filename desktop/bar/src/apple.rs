//! Files with Apple devices in the bar (ADR 0072, lot AD-05): the agent's state, read from
//! `org.sherlockos.Share1` on the session bus (`sherlockos-share`, `docs/apple-devices.md`), for
//! the « Appareils Apple » tile, the indicator while receiving is open and the Wi-Fi's line.
//!
//! Watching never starts the agent. It is started by `wake`, when the control centre opens on a
//! computer that has a Wi-Fi interface: without one, nothing of the feature runs at all.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iced::futures::StreamExt;
use iced::futures::stream::{self, BoxStream};
use zbus::Connection;
use zbus::zvariant::OwnedValue;

pub const NAME: &str = "org.sherlockos.Share1";
pub const PATH: &str = "/org/sherlockos/Share1";
pub const INTERFACE: &str = "org.sherlockos.Share1";

/// The interfaces of the computer.
pub const NET: &str = "/sys/class/net";

/// Where the agent's window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    /// The agent is not there, is checking the card, or the card cannot: nothing shows.
    #[default]
    Absent,
    Closed,
    Asking,
    Starting,
    Open,
    Receiving,
    Finishing,
    Restoring,
    /// Files going to a device (lot AD-06): the tile says so and a click stops it; the agent's
    /// sheet shows the progress, no indicator.
    Sending,
}

impl Phase {
    fn of(state: &str) -> Phase {
        match state {
            "closed" => Phase::Closed,
            "asking" => Phase::Asking,
            "starting" => Phase::Starting,
            "open" => Phase::Open,
            "receiving" => Phase::Receiving,
            "finishing" => Phase::Finishing,
            "restoring" => Phase::Restoring,
            "sending" => Phase::Sending,
            _ => Phase::Absent,
        }
    }

    /// Devices may send, or a file is under way: the indicator shows.
    pub fn listening(self) -> bool {
        matches!(
            self,
            Phase::Starting | Phase::Open | Phase::Receiving | Phase::Finishing
        )
    }
}

/// What the agent says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Apple {
    /// The card can: the tile shows.
    pub available: bool,
    pub phase: Phase,
    /// The end of the window, seconds since the epoch; 0 when none.
    pub until: u64,
    /// The Wi-Fi is cut because of the window.
    pub wifi_cut: bool,
}

impl Apple {
    /// Whether the tile shows: the card can, or a window is under way.
    pub fn shown(&self) -> bool {
        self.phase != Phase::Absent && (self.available || self.phase != Phase::Closed)
    }

    /// Whether the tile is lit: anything but closed.
    pub fn on(&self) -> bool {
        self.shown() && self.phase != Phase::Closed
    }

    /// The time left in the window, at `now`.
    pub fn left(&self, now: SystemTime) -> Option<Duration> {
        if self.phase != Phase::Open || self.until == 0 {
            return None;
        }
        let now = now.duration_since(UNIX_EPOCH).unwrap_or_default();
        Some(Duration::from_secs(self.until).saturating_sub(now))
    }

    fn apply(&mut self, name: &str, value: &OwnedValue) {
        match name {
            "Available" => self.available = bool::try_from(value).unwrap_or(false),
            "State" => {
                self.phase = <&str>::try_from(value).map_or(Phase::Absent, Phase::of);
            }
            "Until" => self.until = u64::try_from(value).unwrap_or(0),
            "WifiCut" => self.wifi_cut = bool::try_from(value).unwrap_or(false),
            _ => {}
        }
    }
}

/// `0:42`, `9:05`: minutes and seconds left, rounded up.
pub fn clock(left: Duration) -> String {
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Whether the computer has a Wi-Fi interface.
pub fn has_wireless(net: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(net) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry.path().join("wireless").exists() || entry.path().join("phy80211").exists()
    })
}

/// Reads every property, without starting the agent: only when it is there.
async fn read_all(bus: &Connection) -> Apple {
    let mut apple = Apple::default();
    let there = match zbus::fdo::DBusProxy::new(bus).await {
        Ok(proxy) => zbus::names::BusName::try_from(NAME)
            .ok()
            .map(|name| async move { proxy.name_has_owner(name).await.unwrap_or(false) }),
        Err(_) => None,
    };
    let Some(there) = there else {
        return apple;
    };
    if !there.await {
        return apple;
    }
    let reply = bus
        .call_method(
            Some(NAME),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(INTERFACE,),
        )
        .await;
    let Ok(reply) = reply else {
        return apple;
    };
    let Ok(properties) = reply
        .body()
        .deserialize::<std::collections::HashMap<String, OwnedValue>>()
    else {
        return apple;
    };
    for (name, value) in &properties {
        apple.apply(name, value);
    }
    apple
}

/// The state at each change: read when the agent comes, changed by `PropertiesChanged`, absent
/// once it leaves.
async fn changes(bus: Connection) -> zbus::Result<BoxStream<'static, Apple>> {
    let changed = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(NAME)?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path(PATH)?
        .build();
    let owner = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, NAME)?
        .build();
    let changed = zbus::MessageStream::for_match_rule(changed, &bus, None).await?;
    let owner = zbus::MessageStream::for_match_rule(owner, &bus, None).await?;
    enum Heard {
        Changed(std::collections::HashMap<String, OwnedValue>),
        Owner(bool),
    }
    let changed = changed.filter_map(|m| async move {
        let (_, properties, _): (
            String,
            std::collections::HashMap<String, OwnedValue>,
            Vec<String>,
        ) = m.ok()?.body().deserialize().ok()?;
        Some(Heard::Changed(properties))
    });
    let owner = owner.filter_map(|m| async move {
        let (_, _, owner): (String, String, String) = m.ok()?.body().deserialize().ok()?;
        Some(Heard::Owner(!owner.is_empty()))
    });
    let first = read_all(&bus).await;
    let heard = stream::select(changed, owner);
    let states = heard.map(move |heard| (heard, bus.clone())).boxed();
    // The state kept across the stream: each change yields the new value.
    let folded = stream::unfold(
        (first, states, true),
        |(mut apple, mut states, first_time)| async move {
            if first_time {
                return Some((apple, (apple, states, false)));
            }
            let (heard, bus) = states.next().await?;
            match heard {
                Heard::Changed(properties) => {
                    for (name, value) in &properties {
                        apple.apply(name, value);
                    }
                }
                Heard::Owner(true) => apple = read_all(&bus).await,
                Heard::Owner(false) => apple = Apple::default(),
            }
            Some((apple, (apple, states, false)))
        },
    );
    Ok(folded.boxed())
}

/// The agent's state, for an iced subscription: absent when the bus cannot be reached.
pub fn watch() -> BoxStream<'static, Apple> {
    stream::once(async {
        let watched = match crate::bus::session().await {
            Ok(bus) => changes(bus).await,
            Err(error) => Err(error),
        };
        watched.unwrap_or_else(|error| {
            tracing::warn!(%error, "the bar will not show the Apple devices tile");
            stream::empty().boxed()
        })
    })
    .flatten()
    .boxed()
}

/// Calls `method` on the agent, which the bus starts if needed. Not waited for beyond the
/// call: the agent tells its new state by its properties.
async fn call(method: &str) -> Result<(), String> {
    let bus = crate::bus::session().await.map_err(|e| e.to_string())?;
    bus.call_method(Some(NAME), PATH, Some(INTERFACE), method, &())
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The control centre opens: the agent is started, or asks the card again, on a computer with a
/// Wi-Fi interface only.
pub async fn wake() -> Result<(), String> {
    if !has_wireless(Path::new(NET)) {
        return Ok(());
    }
    call("Refresh").await
}

/// The tile: opens a window.
pub async fn receive() -> Result<(), String> {
    call("Receive").await
}

/// The tile or the indicator: stops it (the agent asks first when a file is under way).
pub async fn stop() -> Result<(), String> {
    call("Stop").await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<T: Into<zbus::zvariant::Value<'static>>>(v: T) -> OwnedValue {
        OwnedValue::try_from(v.into()).expect("owned")
    }

    #[test]
    fn the_tile_shows_only_when_the_card_can_or_a_window_is_under_way() {
        let mut apple = Apple::default();
        assert!(!apple.shown(), "no agent: nothing");
        apple.apply("State", &value("unavailable"));
        assert!(!apple.shown());
        apple.apply("State", &value("closed"));
        assert!(!apple.shown(), "closed but not available");
        apple.apply("Available", &value(true));
        assert!(apple.shown() && !apple.on());
        apple.apply("State", &value("receiving"));
        assert!(apple.on() && apple.phase.listening());
        apple.apply("State", &value("sending"));
        assert_eq!(apple.phase, Phase::Sending);
        assert!(apple.on() && !apple.phase.listening());
        apple.apply("State", &value("restoring"));
        assert!(apple.on() && !apple.phase.listening());
    }

    #[test]
    fn the_time_left_counts_down_while_open() {
        let mut apple = Apple {
            available: true,
            phase: Phase::Open,
            until: 1_000,
            wifi_cut: false,
        };
        let at = |secs| UNIX_EPOCH + Duration::from_secs(secs);
        assert_eq!(apple.left(at(958)), Some(Duration::from_secs(42)));
        assert_eq!(apple.left(at(1_200)), Some(Duration::ZERO));
        apple.phase = Phase::Receiving;
        assert_eq!(apple.left(at(958)), None);
        assert_eq!(clock(Duration::from_secs(42)), "0:42");
        assert_eq!(clock(Duration::from_millis(545_200)), "9:06");
        assert_eq!(clock(Duration::from_secs(600)), "10:00");
    }

    #[test]
    fn unknown_or_mistyped_properties_are_ignored() {
        let mut apple = Apple::default();
        apple.apply("State", &value(7u32));
        assert_eq!(apple.phase, Phase::Absent);
        apple.apply("Until", &value("soon"));
        assert_eq!(apple.until, 0);
        apple.apply("Other", &value(true));
        assert_eq!(apple, Apple::default());
    }
}
