//! Num Lock at the start of a session and of the login screen (lot D-80b). `numlock` in
//! `keyboard.conf`: `on`, `off`, or `auto` by default. Automatic is the state Num Lock had last
//! (remembered in `$XDG_STATE_HOME/sherlockos/numlock`); the first time, on when a keyboard has a
//! keypad on a computer that is not a laptop, off otherwise: a laptop's keyboard often has keys
//! of a keypad hidden under its letters, and every PS/2 or USB keyboard says it has the keypad's
//! keys, so the keypad alone cannot tell. The login screen, which runs as greetd's user and
//! cannot read the homes, starts with the state the last session handed it
//! (`/var/lib/sherlockos/numlock`, written as root by `sherlockos-login-numlock` through
//! pkexec), else as above. See `docs/media-keys.md`.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use desktop_config::keyboard::NumLock;
use smithay::reexports::{
    calloop::timer::{TimeoutAction, Timer},
    input::{self, DeviceCapability},
};

use crate::State;

/// Where the session remembers Num Lock, under the state folder.
pub const MEMORY: &str = "sherlockos/numlock";
/// The login screen's copy, readable by everyone.
pub const LOGIN_COPY: &str = "/var/lib/sherlockos/numlock";
/// The helper that writes it, as named in its polkit action (`org.sherlockos.login-numlock`).
pub const LOGIN_HELPER: &str = "/usr/lib/sherlockos/sherlockos-login-numlock";
/// What the firmware says the machine is.
pub const CHASSIS: &str = "/sys/class/dmi/id/chassis_type";
/// The key of the keypad looked for: `KEY_KP5`, the middle of every keypad.
pub const KEY_KP5: u32 = 76;
/// How long after the start a keyboard with a keypad still turns Num Lock on: a keyboard plugged
/// in later never changes it.
pub const KEYPAD_WAIT: Duration = Duration::from_secs(5);
/// How long the state waits before it is handed to the login screen: Num Lock pressed several
/// times runs the helper once.
pub const HAND_AFTER: Duration = Duration::from_secs(3);

/// The machine's chassis is portable (SMBIOS: portable, laptop, notebook, hand held, sub
/// notebook, tablet, convertible, detachable).
pub fn portable(chassis: &str) -> bool {
    matches!(
        chassis.trim().parse::<u8>(),
        Ok(8 | 9 | 10 | 11 | 14 | 30 | 31 | 32)
    )
}

/// `on` or `off`, as the memory and the login screen's copy hold it.
pub fn word(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// A memory or a copy: `on` or `off`, anything else forgotten.
pub fn read_state(text: &str) -> Option<bool> {
    match text.trim() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// Num Lock at the start: the setting, else what is remembered, else on with a keypad on a
/// computer that is not a laptop.
pub fn at_start(setting: NumLock, remembered: Option<bool>, portable: bool, keypad: bool) -> bool {
    match setting {
        NumLock::On => true,
        NumLock::Off => false,
        NumLock::Auto => remembered.unwrap_or(!portable && keypad),
    }
}

/// What the next start will be, handed to the login screen: the setting, or now's state.
pub fn next_start(setting: NumLock, now: bool) -> bool {
    match setting {
        NumLock::On => true,
        NumLock::Off => false,
        NumLock::Auto => now,
    }
}

/// `$XDG_STATE_HOME/sherlockos/numlock`, or `~/.local/state/sherlockos/numlock`.
pub fn memory_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let state = var("XDG_STATE_HOME")
        .filter(|dir| Path::new(dir).is_absolute())
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join(MEMORY))
}

/// Where Num Lock is read and kept, and how the login screen is told.
#[derive(Debug, Clone)]
pub struct Places {
    /// The session's memory; the login screen's own too.
    pub memory: Option<PathBuf>,
    /// The copy the last session left the login screen.
    pub login_copy: PathBuf,
    /// The machine's chassis.
    pub chassis: PathBuf,
    /// `pkexec helper` that writes the copy, in a session; `None` on the login screen.
    pub hand: Option<(OsString, PathBuf)>,
}

impl Places {
    /// The machine's, for a session (`greeter` false) or the login screen.
    pub fn system(greeter: bool) -> Self {
        Self {
            memory: memory_file(|key| std::env::var_os(key)),
            login_copy: PathBuf::from(LOGIN_COPY),
            chassis: PathBuf::from(CHASSIS),
            hand: (!greeter).then(|| (OsString::from("pkexec"), PathBuf::from(LOGIN_HELPER))),
        }
    }
}

/// Num Lock's start and memory.
#[derive(Debug, Default)]
pub struct NumLockStart {
    places: Option<Places>,
    /// A keyboard with a keypad still turns it on (Automatique, nothing remembered).
    waiting: bool,
    /// What the login screen's copy says, as read or last handed.
    handed: Option<bool>,
    /// A hand to the login screen is due.
    hand_due: bool,
}

fn read(path: &Path) -> Option<bool> {
    let text = mime_apps::read_bounded(path, 64).ok()?;
    read_state(&text)
}

/// Writes `on` into `path`, its folder made, through a file renamed into place.
fn remember(path: &Path, on: bool) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("new");
    std::fs::write(&tmp, format!("{}\n", word(on)))?;
    std::fs::rename(tmp, path)
}

/// Runs `pkexec helper on|off`. Never asks a password: the polkit action allows the active
/// session.
fn hand(pkexec: &OsStr, helper: &Path, on: bool) -> Result<(), String> {
    let status = Command::new(pkexec)
        .arg("--disable-internal-agent")
        .arg(helper)
        .arg(word(on))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .map_err(|e| format!("{}: {e}", pkexec.to_string_lossy()))?;
    match status.success() {
        true => Ok(()),
        false => Err(format!("{} said {status}", helper.display())),
    }
}

/// A keyboard with a keypad.
fn has_keypad(device: &input::Device) -> bool {
    device.has_capability(DeviceCapability::Keyboard)
        && device.keyboard_has_key(KEY_KP5) == Ok(true)
}

impl State {
    /// Sets Num Lock for the start (a session, or the login screen with `greeter`), from the
    /// setting of `keyboard.conf` read just before, and keeps it from now on.
    pub fn start_num_lock(&mut self, places: Places) {
        let setting = self.keyboard_setting.config().numlock;
        let greeter = places.hand.is_none();
        let mut remembered = places.memory.as_deref().and_then(read);
        let copy = read(&places.login_copy);
        if greeter {
            remembered = copy.or(remembered);
        }
        let chassis = std::fs::read_to_string(&places.chassis).unwrap_or_default();
        let portable = portable(&chassis);
        let keypad = self.lock_keys.keyboards().iter().any(has_keypad);
        let on = at_start(setting, remembered, portable, keypad);
        tracing::info!(
            ?setting,
            ?remembered,
            portable,
            keypad,
            on,
            "num lock at the start"
        );
        self.num_lock.waiting =
            setting == NumLock::Auto && remembered.is_none() && !portable && !keypad;
        self.num_lock.handed = copy;
        self.num_lock.places = Some(places);
        if on {
            let caps = self.modifiers().caps_lock;
            self.set_locks(caps, true);
        }
        if self.num_lock.waiting {
            let timer = Timer::from_duration(KEYPAD_WAIT);
            let token = self.loop_handle.insert_source(timer, |_, _, state| {
                state.num_lock.waiting = false;
                TimeoutAction::Drop
            });
            if let Err(err) = token {
                tracing::warn!("num lock: {err}");
            }
        }
        self.num_lock_moved();
    }

    /// A keyboard came: with a keypad, soon after the start, it turns Num Lock on.
    pub(crate) fn keypad_added(&mut self, device: &input::Device) {
        if self.num_lock.waiting && has_keypad(device) {
            self.num_lock.waiting = false;
            tracing::info!(name = device.name(), "num lock on: a keypad");
            let caps = self.modifiers().caps_lock;
            self.set_locks(caps, true);
            self.num_lock_moved();
        }
    }

    /// Num Lock may have changed: remembered, and the login screen told what the next start
    /// is, a little later.
    pub(crate) fn num_lock_moved(&mut self) {
        let Some(places) = &self.num_lock.places else {
            return;
        };
        let on = self.modifiers().num_lock;
        if let Some(memory) = &places.memory
            && read(memory) != Some(on)
            && let Err(err) = remember(memory, on)
        {
            tracing::warn!("num lock not remembered in {}: {err}", memory.display());
        }
        if places.hand.is_none() || self.num_lock.hand_due {
            return;
        }
        self.num_lock.hand_due = true;
        let token =
            self.loop_handle
                .insert_source(Timer::from_duration(HAND_AFTER), |_, _, state| {
                    state.num_lock.hand_due = false;
                    state.hand_num_lock();
                    TimeoutAction::Drop
                });
        if let Err(err) = token {
            tracing::warn!("num lock: {err}");
        }
    }

    /// Gives the login screen the next start, off the event loop, unless its copy says it.
    fn hand_num_lock(&mut self) {
        let Some((pkexec, helper)) = self.num_lock.places.as_ref().and_then(|p| p.hand.clone())
        else {
            return;
        };
        let setting = self.keyboard_setting.config().numlock;
        let next = next_start(setting, self.modifiers().num_lock);
        if self.num_lock.handed == Some(next) {
            return;
        }
        self.num_lock.handed = Some(next);
        let spawned = std::thread::Builder::new()
            .name("login num lock".into())
            .spawn(move || match hand(&pkexec, &helper, next) {
                Ok(()) => tracing::info!(on = next, "num lock handed to the login screen"),
                Err(err) => tracing::warn!("num lock not handed to the login screen: {err}"),
            });
        if let Err(err) = spawned {
            tracing::warn!("handing num lock to the login screen: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_follows_the_setting_the_memory_then_the_machine() {
        // Set: whatever else.
        assert!(at_start(NumLock::On, Some(false), true, false));
        assert!(!at_start(NumLock::Off, Some(true), false, true));
        // Automatique: the last state first.
        assert!(!at_start(NumLock::Auto, Some(false), false, true));
        assert!(at_start(NumLock::Auto, Some(true), true, false));
        // The first time: a desktop with a keypad, on; a laptop, or no keypad, off.
        assert!(at_start(NumLock::Auto, None, false, true));
        assert!(!at_start(NumLock::Auto, None, true, true));
        assert!(!at_start(NumLock::Auto, None, false, false));
        // What the login screen is handed.
        assert!(next_start(NumLock::On, false));
        assert!(!next_start(NumLock::Off, true));
        assert!(next_start(NumLock::Auto, true));
    }

    #[test]
    fn laptops_are_told_by_their_chassis() {
        for laptop in ["8", "9", "10\n", "14", "31", "32"] {
            assert!(portable(laptop), "{laptop}");
        }
        for desktop in ["3", "4", "6", "7", "13", "35", "", "laptop"] {
            assert!(!portable(desktop), "{desktop}");
        }
    }

    #[test]
    fn the_memory_is_a_word_under_the_state_folder() {
        assert_eq!(read_state("on\n"), Some(true));
        assert_eq!(read_state(" off "), Some(false));
        assert_eq!(read_state("1"), None);
        let env = |key: &str| (key == "HOME").then(|| OsString::from("/home/u"));
        assert_eq!(
            memory_file(env),
            Some(PathBuf::from("/home/u/.local/state/sherlockos/numlock"))
        );
        let env = |key: &str| match key {
            "XDG_STATE_HOME" => Some(OsString::from("/s")),
            "HOME" => Some(OsString::from("/home/u")),
            _ => None,
        };
        assert_eq!(
            memory_file(env),
            Some(PathBuf::from("/s/sherlockos/numlock"))
        );
        // A relative state folder is not one.
        let env = |key: &str| (key == "XDG_STATE_HOME").then(|| OsString::from("rel"));
        assert_eq!(memory_file(env), None);
    }
}
