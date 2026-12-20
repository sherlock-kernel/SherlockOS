//! « Se souvenir de ce choix »: what a screen share or a remote desktop remembers, so that the
//! application is not asked again (`persist_mode`, `restore_data` of the ScreenCast and
//! RemoteDesktop portals), as GNOME's backend does.
//!
//! The backend keeps nothing itself: `xdg-desktop-portal` stores the `restore_data` answered at
//! `Start` in its permission store, under the application's id, and hands it back with the next
//! `SelectSources` or `SelectDevices` of that application only; the application holds a token,
//! never the data. It is `("sherlockos", 1, {screens, windows, devices})`: the screens by output
//! name, the windows by application id (a window does not keep its identifier from one session
//! to the next), the devices the application was let drive. It is used only when every screen
//! and window it names is there again and the devices asked are among those it names;
//! otherwise the picker asks.

use std::collections::HashMap;

use zbus::zvariant::{OwnedValue, Value};

use crate::capture::Source;

/// Whose data this is: data of another backend is not read.
pub const VENDOR: &str = "sherlockos";
pub const VERSION: u32 = 1;

/// `persist_mode`: not remembered, for as long as the application runs, until revoked.
pub const PERSIST_NONE: u32 = 0;
pub const PERSIST_TRANSIENT: u32 = 1;
pub const PERSIST_PERSISTENT: u32 = 2;

/// The most screens and windows kept.
const MAX_SOURCES: usize = 16;

type Options = HashMap<String, OwnedValue>;

/// What is remembered of a choice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restore {
    /// Screens, by output name.
    pub screens: Vec<String>,
    /// Windows, by application id.
    pub windows: Vec<String>,
    /// The devices the application was let drive (`KEYBOARD`, `POINTER`).
    pub devices: u32,
}

/// What the application asked of the choice: how long it is kept, and the data kept before.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Persist {
    pub mode: u32,
    pub restore: Option<Restore>,
}

impl Persist {
    /// Reads `persist_mode` and `restore_data` from the options of `SelectSources` or
    /// `SelectDevices`, if there.
    pub fn read(&mut self, options: &Options) {
        if let Some(mode) = options
            .get("persist_mode")
            .and_then(|v| u32::try_from(v).ok())
        {
            self.mode = mode.min(PERSIST_PERSISTENT);
        }
        if let Some(data) = options.get("restore_data") {
            self.restore = Restore::from_value(data);
        }
    }

    /// The results that keep `restore` when the application asked for it and the user said
    /// so: `persist_mode` and `restore_data`.
    pub fn results(&self, restore: Option<&Restore>) -> Vec<(&'static str, Value<'static>)> {
        match restore {
            Some(restore) if self.mode != PERSIST_NONE => vec![
                ("persist_mode", Value::from(self.mode)),
                ("restore_data", restore.to_value()),
            ],
            _ => Vec::new(),
        }
    }
}

fn unwrap<'a>(value: &'a Value<'a>) -> &'a Value<'a> {
    match value {
        Value::Value(inner) => unwrap(inner),
        other => other,
    }
}

fn strings(value: Option<&OwnedValue>) -> Vec<String> {
    let Some(value) = value else {
        return Vec::new();
    };
    match unwrap(value) {
        Value::Array(array) => array
            .iter()
            .filter_map(|v| match unwrap(v) {
                Value::Str(s) => Some(s.to_string()),
                _ => None,
            })
            .take(MAX_SOURCES)
            .collect(),
        _ => Vec::new(),
    }
}

impl Restore {
    /// What `sources` and `devices` leave to remember.
    pub fn of(sources: &[Source], devices: u32) -> Self {
        let mut restore = Restore {
            devices,
            ..Restore::default()
        };
        for source in sources.iter().take(MAX_SOURCES) {
            match source {
                Source::Screen(screen) => restore.screens.push(screen.name.clone()),
                Source::Window(window) => restore.windows.push(window.app_id.clone()),
            }
        }
        restore
    }

    /// `(suv)`: the vendor, the version, the data.
    pub fn to_value(&self) -> Value<'static> {
        let data: HashMap<&str, Value<'_>> = HashMap::from([
            ("screens", Value::from(self.screens.clone())),
            ("windows", Value::from(self.windows.clone())),
            ("devices", Value::from(self.devices)),
        ]);
        let data = Value::new(Value::from(data));
        Value::from((VENDOR.to_owned(), VERSION, data))
    }

    /// Reads `(suv)` written by [`Restore::to_value`]; another vendor's, another version's, or
    /// anything else gives nothing.
    pub fn from_value(value: &Value<'_>) -> Option<Self> {
        let Value::Structure(structure) = unwrap(value) else {
            return None;
        };
        let [vendor, version, data] = structure.fields() else {
            return None;
        };
        let (Value::Str(vendor), Value::U32(version)) = (unwrap(vendor), unwrap(version)) else {
            return None;
        };
        if vendor.as_str() != VENDOR || *version != VERSION {
            return None;
        }
        let data = unwrap(data).try_clone().ok()?;
        let data = HashMap::<String, OwnedValue>::try_from(data).ok()?;
        let devices = data.get("devices").and_then(|v| u32::try_from(v).ok());
        Some(Restore {
            screens: strings(data.get("screens")),
            windows: strings(data.get("windows")),
            devices: devices.unwrap_or(0) & crate::screencast::DEVICES,
        })
    }

    /// The sources of `available` that this names, each screen by its name and each window by
    /// its application: `None` when one is missing, or when it names none.
    pub fn resolve(&self, available: &[Source]) -> Option<Vec<Source>> {
        if self.screens.is_empty() && self.windows.is_empty() {
            return None;
        }
        let mut chosen: Vec<Source> = Vec::new();
        for name in &self.screens {
            let screen = available
                .iter()
                .find(|s| matches!(s, Source::Screen(screen) if screen.name == *name))?;
            if !chosen.contains(screen) {
                chosen.push(screen.clone());
            }
        }
        for app_id in &self.windows {
            let window = available.iter().find(|s| {
                matches!(s, Source::Window(window) if window.app_id == *app_id)
                    && !chosen.contains(s)
            })?;
            chosen.push(window.clone());
        }
        Some(chosen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{Screen, Window};

    fn screen(name: &str) -> Source {
        Source::Screen(Screen {
            name: name.to_owned(),
            description: String::new(),
        })
    }

    fn window(identifier: &str, app_id: &str) -> Source {
        Source::Window(Window {
            identifier: identifier.to_owned(),
            app_id: app_id.to_owned(),
            title: String::new(),
        })
    }

    #[test]
    fn what_is_remembered_reads_back_through_the_bus() {
        let restore = Restore::of(&[screen("DP-1"), window("w9", "firefox")], 3);
        let value = OwnedValue::try_from(restore.to_value()).unwrap();
        assert_eq!(value.value_signature().to_string(), "(suv)");
        assert_eq!(Restore::from_value(&value), Some(restore.clone()));
        // As the frontend hands it back: in a variant of the options.
        let options: Options = HashMap::from([
            (
                String::from("restore_data"),
                OwnedValue::try_from(Value::new(restore.to_value())).unwrap(),
            ),
            (String::from("persist_mode"), OwnedValue::from(2u32)),
        ]);
        let mut persist = Persist::default();
        persist.read(&options);
        assert_eq!(persist.mode, PERSIST_PERSISTENT);
        assert_eq!(persist.restore, Some(restore));
    }

    #[test]
    fn another_backends_data_is_not_read() {
        let gnome = Value::from((
            String::from("GNOME"),
            1u32,
            Value::new(Value::from(HashMap::<&str, Value<'_>>::new())),
        ));
        assert_eq!(Restore::from_value(&gnome), None);
        let old = Value::from((
            String::from(VENDOR),
            0u32,
            Value::new(Value::from(HashMap::<&str, Value<'_>>::new())),
        ));
        assert_eq!(Restore::from_value(&old), None);
        assert_eq!(Restore::from_value(&Value::from(7u32)), None);
    }

    #[test]
    fn the_sources_remembered_must_all_be_there_again() {
        let available = [
            screen("eDP-1"),
            screen("DP-1"),
            window("a", "firefox"),
            window("b", "firefox"),
        ];
        let restore = Restore {
            screens: vec![String::from("DP-1")],
            windows: vec![String::from("firefox"), String::from("firefox")],
            devices: 0,
        };
        let chosen = restore.resolve(&available).unwrap();
        assert_eq!(
            chosen,
            vec![
                available[1].clone(),
                available[2].clone(),
                available[3].clone()
            ]
        );
        // A screen unplugged, a third window that is not there, or nothing named: asked again.
        let unplugged = Restore {
            screens: vec![String::from("HDMI-A-1")],
            ..Restore::default()
        };
        assert_eq!(unplugged.resolve(&available), None);
        let three = Restore {
            windows: vec![String::from("firefox"); 3],
            ..Restore::default()
        };
        assert_eq!(three.resolve(&available), None);
        assert_eq!(Restore::default().resolve(&available), None);
    }

    #[test]
    fn nothing_is_answered_unless_asked_for_and_chosen() {
        let restore = Restore::of(&[screen("DP-1")], 0);
        assert!(Persist::default().results(Some(&restore)).is_empty());
        let persist = Persist {
            mode: PERSIST_TRANSIENT,
            restore: None,
        };
        assert!(persist.results(None).is_empty());
        let results = persist.results(Some(&restore));
        assert_eq!(results[0], ("persist_mode", Value::from(1u32)));
    }
}
