//! What the service publishes on the session bus (ADR 0073, lot EB-03), and how the bar and Control
//! Room read it: `org.sherlockos.Earbuds` at `/org/sherlockos/Earbuds`.
//!
//! - `Devices() -> a(sa(syb)asss(ss))`: one `Entry` per pair of earbuds the service talks to;
//! - `SetMode(device, mode)`: asks a listening mode, among those the entry offers; the entry
//!   changes once the earbuds confirm it;
//! - `Settings() -> a(sa{su})`: AirPods' own settings (lot PH-04d), per device, those known only
//!   (`values_of`, the keys in `keys`);
//! - `SetSetting(device, key, value)`: asks one of them (`asked`); taken as the current value
//!   once sent to the earbuds;
//! - `Changed()`: a signal at every change; the readers then call `Devices` again.
//!
//! What comes back from the bus is read with the same bounds as the earbuds' frames
//! (`Entry::state`, `settings_of`): a level above 100, an unknown part, mode, placement, key or
//! value is dropped.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use futures::StreamExt;
use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};
use zbus::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::Type;

use crate::driver::Command;
use crate::model::{
    Battery, HoldAction, Mode, ModeSet, Placement, Setting, Settings, State, Step, Wear,
};

pub const NAME: &str = "org.sherlockos.Earbuds";
pub const PATH: &str = "/org/sherlockos/Earbuds";
pub const INTERFACE: &str = "org.sherlockos.Earbuds";

/// The family of AirPods (AAP).
pub const APPLE: &str = "apple";
/// The family of Google Fast Pair's earbuds, their batteries over the Message Stream (lot EB-08).
pub const GOOGLE: &str = "fast-pair";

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
        let batteries = state
            .batteries
            .known()
            .map(|(part, b)| (part.to_owned(), b.level, b.charging))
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

/// The keys of `Settings()` and `SetSetting` (lot PH-04d), and their values.
pub mod keys {
    /// Automatic ear detection: `1` on, `0` off.
    pub const EAR_DETECTION: &str = "ear-detection";
    /// Conversation awareness: `1` on, `0` off. Asked only of earbuds that reported it.
    pub const CONVERSATION_AWARENESS: &str = "conversation-awareness";
    /// The press speed: `0` default, `1` slower, `2` slowest.
    pub const PRESS_SPEED: &str = "press-speed";
    /// The hold duration: `0` default, `1` shorter, `2` shortest.
    pub const HOLD_DURATION: &str = "hold-duration";
    /// The modes a long press goes through, AAP's bits: `1` off, `2` noise cancellation, `4`
    /// transparency, `8` adaptive. Asked: two at least, among the modes the device offers.
    pub const LONG_PRESS_MODES: &str = "long-press-modes";
    /// What a long press does on the left, on the right: `0` the listening modes, `1` Siri.
    /// Asked only once both are known.
    pub const HOLD_LEFT: &str = "hold-left";
    pub const HOLD_RIGHT: &str = "hold-right";
}

fn action_value(action: HoldAction) -> u32 {
    match action {
        HoldAction::NoiseControl => 0,
        HoldAction::Siri => 1,
    }
}

fn action_of(value: u32) -> Option<HoldAction> {
    match value {
        0 => Some(HoldAction::NoiseControl),
        1 => Some(HoldAction::Siri),
        _ => None,
    }
}

fn switch_of(value: u32) -> Option<bool> {
    match value {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn step_of(value: u32) -> Option<Step> {
    Step::of(u8::try_from(value).ok()?)
}

/// The settings known, by key, as `Settings()` gives them.
pub fn values_of(settings: &Settings) -> BTreeMap<String, u32> {
    let mut values = BTreeMap::new();
    let mut put = |key: &str, value: Option<u32>| {
        if let Some(value) = value {
            values.insert(key.to_owned(), value);
        }
    };
    put(keys::EAR_DETECTION, settings.ear_detection.map(u32::from));
    put(
        keys::CONVERSATION_AWARENESS,
        settings.conversation_awareness.map(u32::from),
    );
    put(
        keys::PRESS_SPEED,
        settings.press_speed.map(|s| u32::from(s.value())),
    );
    put(
        keys::HOLD_DURATION,
        settings.hold_duration.map(|s| u32::from(s.value())),
    );
    put(
        keys::LONG_PRESS_MODES,
        settings.long_press.map(|m| u32::from(m.bits())),
    );
    put(
        keys::HOLD_LEFT,
        settings.hold_actions.map(|(left, _)| action_value(left)),
    );
    put(
        keys::HOLD_RIGHT,
        settings.hold_actions.map(|(_, right)| action_value(right)),
    );
    values
}

/// The settings `values` hold, bounded: an unknown key or a value out of bounds is left out.
pub fn settings_of(values: &BTreeMap<String, u32>) -> Settings {
    let get = |key: &str| values.get(key).copied();
    let long_press = get(keys::LONG_PRESS_MODES)
        .and_then(|v| u8::try_from(v).ok())
        .and_then(ModeSet::from_bits)
        .filter(|m| !m.is_empty());
    let hold_actions = match (
        get(keys::HOLD_LEFT).and_then(action_of),
        get(keys::HOLD_RIGHT).and_then(action_of),
    ) {
        (Some(left), Some(right)) => Some((left, right)),
        _ => None,
    };
    Settings {
        ear_detection: get(keys::EAR_DETECTION).and_then(switch_of),
        conversation_awareness: get(keys::CONVERSATION_AWARENESS).and_then(switch_of),
        press_speed: get(keys::PRESS_SPEED).and_then(step_of),
        hold_duration: get(keys::HOLD_DURATION).and_then(step_of),
        long_press,
        hold_actions,
    }
}

/// The setting `key` = `value` asks of earbuds whose settings are `current` and that offer
/// `offered` modes; `None` when it is not one they can take: an unknown key, a value out of
/// bounds, conversation awareness not reported, fewer than two modes for the long press or a
/// mode not offered, one side of the long press while the other is not known.
pub fn asked(key: &str, value: u32, current: &Settings, offered: &[Mode]) -> Option<Setting> {
    let hold = |left: bool| {
        let action = action_of(value)?;
        let (l, r) = current.hold_actions?;
        Some(match left {
            true => Setting::HoldActions {
                left: action,
                right: r,
            },
            false => Setting::HoldActions {
                left: l,
                right: action,
            },
        })
    };
    match key {
        keys::EAR_DETECTION => switch_of(value).map(Setting::EarDetection),
        keys::CONVERSATION_AWARENESS => {
            current.conversation_awareness?;
            switch_of(value).map(Setting::ConversationAwareness)
        }
        keys::PRESS_SPEED => step_of(value).map(Setting::PressSpeed),
        keys::HOLD_DURATION => step_of(value).map(Setting::HoldDuration),
        keys::LONG_PRESS_MODES => {
            let modes = ModeSet::from_bits(u8::try_from(value).ok()?)?;
            let fits = modes.len() >= 2 && modes.modes().iter().all(|m| offered.contains(m));
            fits.then_some(Setting::LongPress(modes))
        }
        keys::HOLD_LEFT => hold(true),
        keys::HOLD_RIGHT => hold(false),
        _ => None,
    }
}

/// What the service holds, shared between its threads and the bus.
#[derive(Default)]
pub struct Published {
    entries: BTreeMap<String, Entry>,
    /// AirPods' own settings, by device (lot PH-04d).
    settings: BTreeMap<String, Settings>,
    /// Where each device's asked modes and settings go: its driver.
    commands: BTreeMap<String, std::sync::mpsc::Sender<Command>>,
}

pub type Shared = Arc<Mutex<Published>>;

impl Published {
    pub fn put(&mut self, entry: Entry) -> bool {
        let changed = self.entries.get(&entry.device) != Some(&entry);
        self.entries.insert(entry.device.clone(), entry);
        changed
    }

    /// A device's settings; says whether they changed.
    pub fn put_settings(&mut self, device: &str, settings: Settings) -> bool {
        let before = self.settings.insert(device.to_owned(), settings);
        before.unwrap_or_default() != settings
    }

    pub fn remove(&mut self, device: &str) -> bool {
        self.commands.remove(device);
        self.settings.remove(device);
        self.entries.remove(device).is_some()
    }

    pub fn commands(&mut self, device: &str, sender: std::sync::mpsc::Sender<Command>) {
        self.commands.insert(device.to_owned(), sender);
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.values().cloned().collect()
    }

    /// The settings known of each device with an entry; a device with none is left out.
    pub fn settings(&self) -> Vec<(String, BTreeMap<String, u32>)> {
        self.settings
            .iter()
            .filter(|(device, s)| self.entries.contains_key(*device) && !s.is_empty())
            .map(|(device, s)| (device.clone(), values_of(s)))
            .collect()
    }

    /// Sends `command` to the driver of `device`.
    fn send(&self, device: &str, command: Command) -> zbus::fdo::Result<()> {
        let sent = self
            .commands
            .get(device)
            .is_some_and(|s| s.send(command).is_ok());
        if sent {
            Ok(())
        } else {
            Err(zbus::fdo::Error::Failed(String::from(
                "the earbuds are no longer connected",
            )))
        }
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
        published.send(&device, Command::Mode(wanted))
    }

    /// AirPods' own settings known, by device (lot PH-04d).
    fn settings(&self) -> Vec<(String, BTreeMap<String, u32>)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .settings()
    }

    /// Asks one of AirPods' own settings (lot PH-04d): AirPods the service talks to, a key of
    /// `keys` and a value they can take (`asked`); refused otherwise, nothing sent.
    fn set_setting(&self, device: String, key: String, value: u32) -> zbus::fdo::Result<()> {
        let published = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = published
            .entries
            .get(&device)
            .filter(|e| e.family == APPLE)
            .and_then(|entry| {
                let current = published.settings.get(&device).copied().unwrap_or_default();
                asked(&key, value, &current, &entry.state().modes)
            });
        let Some(wanted) = wanted else {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "no setting {key:?} = {value} on {device:?}"
            )));
        };
        published.send(&device, Command::Setting(wanted))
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

/// AirPods' own settings the service knows, by device (lot PH-04d), bounded (`settings_of`);
/// none when the service does not run, or runs without them.
pub async fn settings(session: &Connection) -> zbus::Result<Vec<(String, Settings)>> {
    match session
        .call_method(Some(NAME), PATH, Some(INTERFACE), "Settings", &())
        .await
    {
        Ok(reply) => {
            let values: Vec<(String, BTreeMap<String, u32>)> = reply.body().deserialize()?;
            Ok(values
                .into_iter()
                .map(|(device, values)| (device, settings_of(&values)))
                .collect())
        }
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown"
                || name.as_str() == "org.freedesktop.DBus.Error.NameHasNoOwner"
                || name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod" =>
        {
            Ok(Vec::new())
        }
        Err(error) => Err(error),
    }
}

/// Asks the earbuds of `device` for the setting `key` = `value` (`keys`).
pub async fn set_setting(
    session: &Connection,
    device: &str,
    key: &str,
    value: u32,
) -> zbus::Result<()> {
    session
        .call_method(
            Some(NAME),
            PATH,
            Some(INTERFACE),
            "SetSetting",
            &(device, key, value),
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
            settings: Settings::default(),
        };
        let entry = Entry::of("/org/bluez/hci0/dev_A", APPLE, &state);
        assert_eq!(entry.mode, "transparency");
        assert_eq!(entry.wear, ("in-ear".into(), "in-case".into()));
        assert_eq!(entry.state(), state);
    }

    #[test]
    fn settings_go_and_come_back_whole() {
        let settings = Settings {
            ear_detection: Some(true),
            conversation_awareness: Some(false),
            press_speed: Some(Step::More),
            hold_duration: Some(Step::Most),
            long_press: ModeSet::from_bits(0x06),
            hold_actions: Some((HoldAction::Siri, HoldAction::NoiseControl)),
        };
        let values = values_of(&settings);
        assert_eq!(values["ear-detection"], 1);
        assert_eq!(values["conversation-awareness"], 0);
        assert_eq!(values["long-press-modes"], 6);
        assert_eq!(values["hold-left"], 1);
        assert_eq!(settings_of(&values), settings);
        assert!(values_of(&Settings::default()).is_empty());
        // Out of bounds, unknown: left out.
        let odd: BTreeMap<String, u32> = [
            ("ear-detection", 2),
            ("press-speed", 3),
            ("hold-duration", 256),
            ("long-press-modes", 0x10),
            ("hold-left", 0),
            ("volume", 7),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        assert_eq!(settings_of(&odd), Settings::default());
    }

    #[test]
    fn only_settings_the_earbuds_can_take_are_asked() {
        let offered = [Mode::Off, Mode::NoiseCancellation, Mode::Transparency];
        let none = Settings::default();
        assert_eq!(
            asked("ear-detection", 0, &none, &offered),
            Some(Setting::EarDetection(false))
        );
        assert_eq!(asked("ear-detection", 2, &none, &offered), None);
        assert_eq!(
            asked("press-speed", 2, &none, &offered),
            Some(Setting::PressSpeed(Step::Most))
        );
        assert_eq!(asked("hold-duration", 3, &none, &offered), None);
        assert_eq!(asked("volume", 1, &none, &offered), None);
        // Conversation awareness: only once reported.
        assert_eq!(asked("conversation-awareness", 1, &none, &offered), None);
        let reported = Settings {
            conversation_awareness: Some(false),
            hold_actions: Some((HoldAction::NoiseControl, HoldAction::NoiseControl)),
            ..none
        };
        assert_eq!(
            asked("conversation-awareness", 1, &reported, &offered),
            Some(Setting::ConversationAwareness(true))
        );
        // The long press: two modes at least, among those offered.
        assert_eq!(
            asked("long-press-modes", 0x06, &none, &offered),
            ModeSet::from_bits(0x06).map(Setting::LongPress)
        );
        assert_eq!(asked("long-press-modes", 0x02, &none, &offered), None);
        assert_eq!(asked("long-press-modes", 0x0A, &none, &offered), None);
        assert_eq!(asked("long-press-modes", 0x16, &none, &offered), None);
        assert_eq!(asked("long-press-modes", 0x106, &none, &offered), None);
        // One side of the long press: the other kept, both needed.
        assert_eq!(asked("hold-left", 1, &none, &offered), None);
        assert_eq!(
            asked("hold-left", 1, &reported, &offered),
            Some(Setting::HoldActions {
                left: HoldAction::Siri,
                right: HoldAction::NoiseControl,
            })
        );
        assert_eq!(asked("hold-right", 5, &reported, &offered), None);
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
