//! What the service publishes on the session bus (ADR 0073, lot EB-03), and how the bar and Control
//! Room read it: `org.sherlockos.Earbuds` at `/org/sherlockos/Earbuds`.
//!
//! - `Devices() -> a(sa(syb)asss(ss))`: one `Entry` per pair of earbuds the service talks to;
//! - `SetMode(device, mode)`: asks a listening mode, among those the entry offers; the entry
//!   changes once the earbuds confirm it;
//! - `Changed()`: a signal at every change; the readers then call `Devices` again.
//!
//! What comes back from the bus is read with the same bounds as the earbuds' frames
//! (`Entry::state`): a level above 100, an unknown part, mode or placement is dropped.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use futures::StreamExt;
use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};
use zbus::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::Type;

use crate::model::{Battery, Mode, Placement, State, Wear};

pub const NAME: &str = "org.sherlockos.Earbuds";
pub const PATH: &str = "/org/sherlockos/Earbuds";
pub const INTERFACE: &str = "org.sherlockos.Earbuds";

/// The family of AirPods (AAP).
pub const APPLE: &str = "apple";

/// One pair of earbuds, as it goes on the bus.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Entry {
    /// Its BlueZ path.
    pub device: String,
    /// Its family: `apple`.
    pub family: String,
    /// `(part, level, charging)`, the parts known only: `left`, `right`, `case`, `single`.
    pub batteries: Vec<(String, u8, bool)>,
    /// The modes offered, by their word (`Mode::id`).
    pub modes: Vec<String>,
    /// The current mode, or empty.
    pub mode: String,
    /// Where the primary and secondary earbuds are (`in-ear`, `out`, `in-case`), or empty.
    pub wear: (String, String),
}

fn placement_id(p: Placement) -> &'static str {
    match p {
        Placement::InEar => "in-ear",
        Placement::OutOfEar => "out",
        Placement::InCase => "in-case",
    }
}

fn placement_of(id: &str) -> Option<Placement> {
    match id {
        "in-ear" => Some(Placement::InEar),
        "out" => Some(Placement::OutOfEar),
        "in-case" => Some(Placement::InCase),
        _ => None,
    }
}

impl Entry {
    pub fn of(device: &str, family: &str, state: &State) -> Self {
        let b = state.batteries;
        let batteries = [
            ("left", b.left),
            ("right", b.right),
            ("case", b.case),
            ("single", b.single),
        ]
        .into_iter()
        .filter_map(|(part, battery)| battery.map(|b| (part.to_owned(), b.level, b.charging)))
        .collect();
        Self {
            device: device.to_owned(),
            family: family.to_owned(),
            batteries,
            modes: state.modes.iter().map(|m| m.id().to_owned()).collect(),
            mode: state.mode.map(Mode::id).unwrap_or_default().to_owned(),
            wear: state
                .wear
                .map(|w| {
                    (
                        placement_id(w.primary).to_owned(),
                        placement_id(w.secondary).to_owned(),
                    )
                })
                .unwrap_or_default(),
        }
    }

    /// The state it holds, bounded: what does not fit the model is left out.
    pub fn state(&self) -> State {
        let mut state = State::default();
        for (part, level, charging) in self.batteries.iter().take(4) {
            let battery = Battery::new(*level, *charging);
            match part.as_str() {
                "left" => state.batteries.left = battery,
                "right" => state.batteries.right = battery,
                "case" => state.batteries.case = battery,
                "single" => state.batteries.single = battery,
                _ => {}
            }
        }
        let mut modes: Vec<Mode> = self
            .modes
            .iter()
            .take(Mode::ALL.len())
            .filter_map(|m| Mode::from_id(m))
            .collect();
        modes.sort();
        modes.dedup();
        state.modes = modes;
        state.mode = Mode::from_id(&self.mode);
        state.wear = match (placement_of(&self.wear.0), placement_of(&self.wear.1)) {
            (Some(primary), Some(secondary)) => Some(Wear { primary, secondary }),
            _ => None,
        };
        state
    }
}

/// What the service holds, shared between its threads and the bus.
#[derive(Default)]
pub struct Published {
    entries: BTreeMap<String, Entry>,
    /// Where each device's asked modes go: its driver.
    commands: BTreeMap<String, std::sync::mpsc::Sender<Mode>>,
}

pub type Shared = Arc<Mutex<Published>>;

impl Published {
    pub fn put(&mut self, entry: Entry) -> bool {
        let changed = self.entries.get(&entry.device) != Some(&entry);
        self.entries.insert(entry.device.clone(), entry);
        changed
    }

    pub fn remove(&mut self, device: &str) -> bool {
        self.commands.remove(device);
        self.entries.remove(device).is_some()
    }

    pub fn commands(&mut self, device: &str, sender: std::sync::mpsc::Sender<Mode>) {
        self.commands.insert(device.to_owned(), sender);
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.values().cloned().collect()
    }
}

/// The object served on the session bus.
pub struct Service(pub Shared);

#[zbus::interface(name = "org.sherlockos.Earbuds")]
impl Service {
    fn devices(&self) -> Vec<Entry> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries()
    }

    fn set_mode(&self, device: String, mode: String) -> zbus::fdo::Result<()> {
        let published = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let offered = published
            .entries
            .get(&device)
            .is_some_and(|e| e.modes.contains(&mode));
        let (Some(wanted), true) = (Mode::from_id(&mode), offered) else {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "no mode {mode:?} on {device:?}"
            )));
        };
        let sent = published
            .commands
            .get(&device)
            .is_some_and(|s| s.send(wanted).is_ok());
        if sent {
            Ok(())
        } else {
            Err(zbus::fdo::Error::Failed(String::from(
                "the earbuds are no longer connected",
            )))
        }
    }

    #[zbus(signal)]
    pub async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// The earbuds the service talks to now; empty when it does not run.
pub async fn devices(session: &Connection) -> zbus::Result<Vec<Entry>> {
    match session
        .call_method(Some(NAME), PATH, Some(INTERFACE), "Devices", &())
        .await
    {
        Ok(reply) => reply.body().deserialize(),
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown"
                || name.as_str() == "org.freedesktop.DBus.Error.NameHasNoOwner" =>
        {
            Ok(Vec::new())
        }
        Err(error) => Err(error),
    }
}

/// Asks the earbuds of `device` for `mode`.
pub async fn set_mode(session: &Connection, device: &str, mode: Mode) -> zbus::Result<()> {
    session
        .call_method(
            Some(NAME),
            PATH,
            Some(INTERFACE),
            "SetMode",
            &(device, mode.id()),
        )
        .await?;
    Ok(())
}

/// One item at each change the service announces, and when it starts or stops.
pub async fn changes(session: &Connection) -> zbus::Result<BoxStream<'static, ()>> {
    let changed = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(INTERFACE)?
        .member("Changed")?
        .path(PATH)?
        .build();
    let owner = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, NAME)?
        .build();
    let changed = zbus::MessageStream::for_match_rule(changed, session, Some(16)).await?;
    let owner = zbus::MessageStream::for_match_rule(owner, session, Some(4)).await?;
    Ok(futures::stream::select(changed.map(|_| ()), owner.map(|_| ())).boxed())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Batteries;

    #[test]
    fn an_entry_goes_and_comes_back_whole() {
        let state = State {
            batteries: Batteries {
                left: Battery::new(80, false),
                right: Battery::new(70, true),
                case: None,
                single: None,
            },
            modes: vec![Mode::Off, Mode::NoiseCancellation, Mode::Transparency],
            mode: Some(Mode::Transparency),
            wear: Some(Wear {
                primary: Placement::InEar,
                secondary: Placement::InCase,
            }),
        };
        let entry = Entry::of("/org/bluez/hci0/dev_A", APPLE, &state);
        assert_eq!(entry.mode, "transparency");
        assert_eq!(entry.wear, ("in-ear".into(), "in-case".into()));
        assert_eq!(entry.state(), state);
    }

    #[test]
    fn what_does_not_fit_is_left_out() {
        let entry = Entry {
            device: "/d".into(),
            family: APPLE.into(),
            batteries: vec![
                ("left".into(), 250, false),
                ("elbow".into(), 50, false),
                ("right".into(), 40, false),
            ],
            modes: vec!["loud".into(), "off".into(), "off".into()],
            mode: "loud".into(),
            wear: ("in-ear".into(), "upside-down".into()),
        };
        let state = entry.state();
        assert_eq!(state.batteries.left, None);
        assert_eq!(state.batteries.right, Battery::new(40, false));
        assert_eq!(state.modes, vec![Mode::Off]);
        assert_eq!(state.mode, None);
        assert_eq!(state.wear, None);
    }
}
