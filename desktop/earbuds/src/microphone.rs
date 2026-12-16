//! The microphone in calls (ADR 0073, lot EB-06): calls keep Bluetooth earbuds in listening
//! quality and use the computer's microphone, when the computer has one.
//!
//! WirePlumber switches a Bluetooth headset to its call profile (HFP: a narrow sound, the
//! headset's microphone) as soon as an application records, when its setting
//! `bluetooth.autoswitch-to-headset-profile` is true, its default. The service sets it to false,
//! **at run time only** (`wpctl settings`, never `--save`), when all three hold:
//!
//! 1. the computer has a microphone of its own: a source that is not Bluetooth;
//! 2. the user did not choose the earbuds' microphone (`call-microphone = earbuds`);
//! 3. the user did not make a Bluetooth microphone the default himself (WirePlumber's
//!    `default.configured.audio.source`).
//!
//! Otherwise it gives WirePlumber back the value it found, and only if it changed it: a value
//! the user set himself is never overwritten. It gives it back too when the service stops. When
//! the user's choice changes, the default input follows: the earbuds' microphone once it exists,
//! or the computer's.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use desktop_config::earbuds::{CallMicrophone, Config};
use system_services::audio::Endpoint;

/// WirePlumber's setting.
pub const KEY: &str = "bluetooth.autoswitch-to-headset-profile";
/// How often the facts are read again: a USB microphone plugged in, a headset connected, the
/// choice changed in Control Room.
pub const EVERY: Duration = Duration::from_secs(5);
/// How many rounds a new default input is waited for, after a change of choice: the earbuds'
/// microphone appears once WirePlumber has its switch back.
pub const PENDING_ROUNDS: u8 = 6;

/// A Bluetooth source: the headset's microphone (HFP), or WirePlumber's stand-in for it.
pub fn is_bluetooth(name: &str) -> bool {
    name.starts_with("bluez_")
}

/// Whether WirePlumber may switch to the call profile: false only when the three conditions
/// hold.
pub fn autoswitch(own_microphone: bool, choice: CallMicrophone, configured: Option<&str>) -> bool {
    let chose_bluetooth = configured.is_some_and(is_bluetooth);
    !(own_microphone && choice == CallMicrophone::Computer && !chose_bluetooth)
}

/// The value of `wpctl settings <KEY>`: `Value: true`.
pub fn parse_value(output: &str) -> Option<bool> {
    output
        .lines()
        .find_map(|line| match line.trim().strip_prefix("Value:")?.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
}

/// The name in `pw-metadata -n default 0 default.configured.audio.source`:
/// `… key:'default.configured.audio.source' value:'{"name":"…"}' …`.
pub fn parse_configured(output: &str) -> Option<String> {
    let line = output
        .lines()
        .find(|line| line.contains("key:'default.configured.audio.source'"))?;
    let value = line.split("\"name\":").nth(1)?.trim_start();
    let name = value.strip_prefix('"')?.split('"').next()?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// What the policy reads and changes: PipeWire and WirePlumber, or a fake in the tests.
pub trait Audio {
    /// The microphones, without the monitors of the outputs.
    fn sources(&self) -> Option<Vec<Endpoint>>;
    fn default_source(&self) -> Option<String>;
    fn configured_source(&self) -> Option<String>;
    fn autoswitch(&self) -> Option<bool>;
    fn set_autoswitch(&self, on: bool) -> bool;
    fn set_default_source(&self, name: &str) -> bool;
}

/// The policy's memory: the value it found before it changed it, whether it changed it, the
/// choice it saw last, and a new default input waited for. `kept` is a file in
/// `$XDG_RUNTIME_DIR` that says the switch is the policy's: a service killed without giving it
/// back finds it there when it starts again, and gives it back when it must.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Policy {
    found: Option<bool>,
    changed: bool,
    seen: Option<CallMicrophone>,
    pending: Option<(CallMicrophone, u8)>,
    kept: Option<PathBuf>,
}

/// `$XDG_RUNTIME_DIR/sherlockos-earbuds-autoswitch`: emptied at the end of the session, with
/// WirePlumber's run-time settings.
pub fn kept_file(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let dir = PathBuf::from(var("XDG_RUNTIME_DIR")?);
    dir.is_absolute()
        .then(|| dir.join("sherlockos-earbuds-autoswitch"))
}

impl Policy {
    /// A policy that remembers in `kept` (`kept_file`), and takes what an earlier service
    /// left there: `found = true`, `found = false` or `found = unknown`.
    pub fn kept_in(kept: PathBuf) -> Self {
        let mut policy = Self::default();
        if let Ok(text) = std::fs::read_to_string(&kept) {
            policy.changed = true;
            policy.found = match text.trim() {
                "found = true" => Some(true),
                "found = false" => Some(false),
                _ => None,
            };
        }
        policy.kept = Some(kept);
        policy
    }

    fn remember(&self) {
        let Some(kept) = &self.kept else {
            return;
        };
        let result = if self.changed {
            let found = match self.found {
                Some(true) => "true",
                Some(false) => "false",
                None => "unknown",
            };
            std::fs::write(kept, format!("found = {found}\n"))
        } else {
            std::fs::remove_file(kept).or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            })
        };
        if let Err(error) = result {
            tracing::warn!(%error, "the microphone policy's memory not kept");
        }
    }

    /// Whether the policy holds WirePlumber's switch off now.
    pub fn holds(&self) -> bool {
        self.changed
    }

    /// One round: the facts read, the switch and the default input set if needed. Nothing is
    /// changed when the microphones cannot be read.
    pub fn round(&mut self, audio: &dyn Audio, choice: CallMicrophone) {
        let Some(sources) = audio.sources() else {
            return;
        };
        let own: Vec<&Endpoint> = sources.iter().filter(|s| !is_bluetooth(&s.name)).collect();
        if self.seen.is_some_and(|seen| seen != choice) {
            self.pending = Some((choice, PENDING_ROUNDS));
        }
        self.seen = Some(choice);
        // Back to the computer's microphone: the default input first, so that a Bluetooth one
        // made the default for the earbuds' choice is not taken for the user's own.
        if matches!(self.pending, Some((CallMicrophone::Computer, _))) {
            self.follow_choice(audio, &sources, &own);
        }
        let configured = audio.configured_source();
        let wanted = autoswitch(!own.is_empty(), choice, configured.as_deref());
        if !wanted && !self.changed {
            let current = audio.autoswitch();
            if current == Some(false) {
                // Already off, by the user's files: left as it is, and never given back.
            } else if audio.set_autoswitch(false) {
                tracing::info!("calls keep the earbuds in listening quality");
                self.found = current;
                self.changed = true;
                self.remember();
            }
        } else if !wanted && self.changed && audio.autoswitch() == Some(true) {
            // WirePlumber restarted, its run-time settings lost: off again.
            if audio.set_autoswitch(false) {
                tracing::info!("calls keep the earbuds in listening quality again");
            }
        } else if wanted && self.changed {
            self.give_back(audio);
        }
        // To the earbuds' microphone: after the switch, which makes it exist.
        if matches!(self.pending, Some((CallMicrophone::Earbuds, _))) {
            self.follow_choice(audio, &sources, &own);
        }
    }

    /// The default input after a change of choice: the earbuds' microphone, or the
    /// computer's when a Bluetooth one is the default.
    fn follow_choice(&mut self, audio: &dyn Audio, sources: &[Endpoint], own: &[&Endpoint]) {
        let Some((choice, rounds)) = self.pending else {
            return;
        };
        let default = audio.default_source();
        let target = match choice {
            CallMicrophone::Earbuds => sources.iter().find(|s| is_bluetooth(&s.name)),
            CallMicrophone::Computer => match default.as_deref() {
                Some(name) if is_bluetooth(name) => own.first().copied(),
                _ => {
                    self.pending = None;
                    return;
                }
            },
        };
        match target {
            Some(source) if default.as_deref() == Some(source.name.as_str()) => self.pending = None,
            Some(source) => {
                if audio.set_default_source(&source.name) {
                    self.pending = None;
                }
            }
            None if rounds > 1 => self.pending = Some((choice, rounds - 1)),
            None => self.pending = None,
        }
    }

    /// Gives WirePlumber back the value found, if the policy changed it: when the conditions
    /// stop holding, and when the service stops.
    pub fn give_back(&mut self, audio: &dyn Audio) {
        if !self.changed {
            return;
        }
        let value = self.found.unwrap_or(true);
        if audio.set_autoswitch(value) {
            tracing::info!(value, "WirePlumber's switch to the call profile given back");
            self.changed = false;
            self.remember();
        }
    }
}

/// The policy's rounds, every `EVERY`, on a thread of its own: the choice read from
/// `earbuds.conf` (`settings`; `None`: the computer's microphone) at each one.
pub fn spawn(
    audio: Arc<dyn Audio + Send + Sync>,
    settings: Option<PathBuf>,
    policy: Arc<Mutex<Policy>>,
) {
    let thread = std::thread::Builder::new()
        .name(String::from("earbuds-microphone"))
        .spawn(move || {
            loop {
                let choice = settings
                    .as_deref()
                    .and_then(|path| Config::read(path).ok())
                    .map(|config| config.call_microphone)
                    .unwrap_or_default();
                policy
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .round(&*audio, choice);
                std::thread::sleep(EVERY);
            }
        });
    if let Err(error) = thread {
        tracing::warn!(%error, "no thread for the microphone of calls");
    }
}

/// PipeWire through `pactl` and `pw-metadata`, WirePlumber through `wpctl`.
pub struct Wireplumber {
    pub pactl: system_services::audio::Pactl,
}

/// Runs `program` with `args`, its output in the C locale; `None` when it fails or hangs.
fn output(program: &str, args: &[&str]) -> Option<String> {
    match system_services::audio::run_command(program, args) {
        Ok(text) => Some(text),
        Err(problem) => {
            tracing::debug!(%problem, program, "not read");
            None
        }
    }
}

impl Audio for Wireplumber {
    fn sources(&self) -> Option<Vec<Endpoint>> {
        self.pactl
            .endpoints(system_services::audio::Device::Microphone)
            .ok()
    }

    fn default_source(&self) -> Option<String> {
        self.pactl
            .default_name(system_services::audio::Device::Microphone)
            .ok()
    }

    fn configured_source(&self) -> Option<String> {
        let text = output(
            "pw-metadata",
            &["-n", "default", "0", "default.configured.audio.source"],
        )?;
        parse_configured(&text)
    }

    fn autoswitch(&self) -> Option<bool> {
        parse_value(&output("wpctl", &["settings", KEY])?)
    }

    fn set_autoswitch(&self, on: bool) -> bool {
        let value = if on { "true" } else { "false" };
        output("wpctl", &["settings", KEY, value]).is_some()
    }

    fn set_default_source(&self, name: &str) -> bool {
        self.pactl
            .set_default(system_services::audio::Device::Microphone, name)
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    struct Fake {
        sources: Vec<&'static str>,
        default: RefCell<String>,
        configured: Option<&'static str>,
        switch: RefCell<bool>,
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(sources: &[&'static str]) -> Self {
            Self {
                sources: sources.to_vec(),
                default: RefCell::new(sources.first().map(|s| (*s).to_owned()).unwrap_or_default()),
                switch: RefCell::new(true),
                ..Self::default()
            }
        }
    }

    impl Audio for Fake {
        fn sources(&self) -> Option<Vec<Endpoint>> {
            Some(
                self.sources
                    .iter()
                    .map(|name| Endpoint {
                        name: (*name).to_owned(),
                        description: (*name).to_owned(),
                    })
                    .collect(),
            )
        }
        fn default_source(&self) -> Option<String> {
            Some(self.default.borrow().clone())
        }
        fn configured_source(&self) -> Option<String> {
            self.configured.map(str::to_owned)
        }
        fn autoswitch(&self) -> Option<bool> {
            Some(*self.switch.borrow())
        }
        fn set_autoswitch(&self, on: bool) -> bool {
            self.calls.borrow_mut().push(format!("switch {on}"));
            *self.switch.borrow_mut() = on;
            true
        }
        fn set_default_source(&self, name: &str) -> bool {
            self.calls.borrow_mut().push(format!("default {name}"));
            *self.default.borrow_mut() = name.to_owned();
            true
        }
    }

    const BUILT_IN: &str = "alsa_input.pci-0000_00_1f.3.analog-stereo";
    const EARBUDS: &str = "bluez_input.A0_B1_C2_D3_E4_F5.0";

    #[test]
    fn the_three_conditions() {
        use CallMicrophone::{Computer, Earbuds};
        assert!(!autoswitch(true, Computer, None));
        assert!(!autoswitch(true, Computer, Some(BUILT_IN)));
        // No microphone of the computer: the switch happens as before.
        assert!(autoswitch(false, Computer, None));
        // The user's choice wins, in Control Room or as the default he set.
        assert!(autoswitch(true, Earbuds, None));
        assert!(autoswitch(true, Computer, Some(EARBUDS)));
    }

    #[test]
    fn wireplumbers_answers_are_read() {
        assert_eq!(parse_value("Value: true\n"), Some(true));
        assert_eq!(parse_value("  Value: false"), Some(false));
        assert_eq!(parse_value("Value: maybe\n"), None);
        assert_eq!(parse_value(""), None);
        let found = "Found \"default\" metadata 41\nupdate: id:0 key:'default.configured.audio.source' value:'{\"name\":\"bluez_input.A0_B1_C2_D3_E4_F5.0\"}' type:'Spa:String:JSON'\n";
        assert_eq!(parse_configured(found).as_deref(), Some(EARBUDS));
        assert_eq!(parse_configured("Found \"default\" metadata 41\n"), None);
        assert_eq!(
            parse_configured(
                "update: id:0 key:'default.configured.audio.source' value:'{\"name\":\"\"}'"
            ),
            None
        );
    }

    #[test]
    fn with_a_microphone_of_its_own_the_computer_keeps_listening_quality() {
        let audio = Fake::new(&[BUILT_IN]);
        let mut policy = Policy::default();
        policy.round(&audio, CallMicrophone::Computer);
        assert!(policy.holds());
        assert_eq!(*audio.calls.borrow(), ["switch false"]);
        // Again: nothing more.
        policy.round(&audio, CallMicrophone::Computer);
        assert_eq!(audio.calls.borrow().len(), 1);
        // The service stops: WirePlumber's value back.
        policy.give_back(&audio);
        assert_eq!(*audio.calls.borrow(), ["switch false", "switch true"]);
        assert!(!policy.holds());
    }

    #[test]
    fn without_a_microphone_of_its_own_nothing_changes() {
        let audio = Fake::new(&[EARBUDS]);
        let mut policy = Policy::default();
        policy.round(&audio, CallMicrophone::Computer);
        policy.give_back(&audio);
        assert!(audio.calls.borrow().is_empty());
        // Nor when the microphones cannot be read.
        let mut unread = Policy::default();
        struct Unread;
        impl Audio for Unread {
            fn sources(&self) -> Option<Vec<Endpoint>> {
                None
            }
            fn default_source(&self) -> Option<String> {
                panic!("not read")
            }
            fn configured_source(&self) -> Option<String> {
                panic!("not read")
            }
            fn autoswitch(&self) -> Option<bool> {
                panic!("not read")
            }
            fn set_autoswitch(&self, _: bool) -> bool {
                panic!("not changed")
            }
            fn set_default_source(&self, _: &str) -> bool {
                panic!("not changed")
            }
        }
        unread.round(&Unread, CallMicrophone::Computer);
        assert!(!unread.holds());
    }

    #[test]
    fn a_switch_off_by_the_users_files_is_never_given_back() {
        let audio = Fake::new(&[BUILT_IN]);
        *audio.switch.borrow_mut() = false;
        let mut policy = Policy::default();
        policy.round(&audio, CallMicrophone::Computer);
        policy.round(&audio, CallMicrophone::Earbuds);
        policy.give_back(&audio);
        assert!(
            audio
                .calls
                .borrow()
                .iter()
                .all(|c| !c.starts_with("switch"))
        );
    }

    #[test]
    fn the_users_choice_wins_and_is_reversible() {
        let audio = Fake::new(&[BUILT_IN]);
        let mut policy = Policy::default();
        policy.round(&audio, CallMicrophone::Computer);
        // « Micro des écouteurs »: the switch back at once; their microphone, once it exists,
        // the default.
        policy.round(&audio, CallMicrophone::Earbuds);
        assert_eq!(*audio.calls.borrow(), ["switch false", "switch true"]);
        let audio_with_earbuds = Fake {
            sources: vec![BUILT_IN, EARBUDS],
            default: RefCell::new(BUILT_IN.to_owned()),
            switch: RefCell::new(true),
            ..Fake::default()
        };
        policy.round(&audio_with_earbuds, CallMicrophone::Earbuds);
        assert_eq!(
            *audio_with_earbuds.calls.borrow(),
            [format!("default {EARBUDS}")]
        );
        // « Micro de l'ordinateur » again: the switch off, the computer's microphone the
        // default.
        let back = Fake {
            sources: vec![BUILT_IN, EARBUDS],
            default: RefCell::new(EARBUDS.to_owned()),
            switch: RefCell::new(true),
            ..Fake::default()
        };
        policy.round(&back, CallMicrophone::Computer);
        assert_eq!(
            *back.calls.borrow(),
            [format!("default {BUILT_IN}"), "switch false".to_owned()]
        );
    }

    #[test]
    fn wireplumber_restarted_gets_the_switch_off_again() {
        let audio = Fake::new(&[BUILT_IN]);
        let mut policy = Policy::default();
        policy.round(&audio, CallMicrophone::Computer);
        assert!(!*audio.switch.borrow());
        // WirePlumber restarted: its default again.
        *audio.switch.borrow_mut() = true;
        policy.round(&audio, CallMicrophone::Computer);
        assert!(!*audio.switch.borrow());
        // What it found first is what it gives back.
        policy.give_back(&audio);
        assert!(*audio.switch.borrow());
        assert!(!policy.holds());
    }

    #[test]
    fn a_service_killed_is_followed_by_one_that_gives_the_switch_back() {
        let kept = std::env::temp_dir().join(format!("earbuds-autoswitch-{}", std::process::id()));
        let _ = std::fs::remove_file(&kept);
        let audio = Fake::new(&[BUILT_IN]);
        let mut first = Policy::kept_in(kept.clone());
        first.round(&audio, CallMicrophone::Computer);
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "found = true\n");
        // Killed: no give back. The next one finds the switch off, and knows it is its own.
        let mut next = Policy::kept_in(kept.clone());
        assert!(next.holds());
        next.round(&audio, CallMicrophone::Earbuds);
        assert!(*audio.switch.borrow());
        assert!(!kept.exists());
        // Without the file, a switch off is the user's: never given back.
        *audio.switch.borrow_mut() = false;
        let mut fresh = Policy::kept_in(kept.clone());
        fresh.round(&audio, CallMicrophone::Earbuds);
        assert!(!*audio.switch.borrow());
    }

    #[test]
    fn a_bluetooth_microphone_the_user_made_the_default_wins() {
        let audio = Fake {
            sources: vec![BUILT_IN, EARBUDS],
            default: RefCell::new(EARBUDS.to_owned()),
            configured: Some(EARBUDS),
            switch: RefCell::new(true),
            ..Fake::default()
        };
        let mut policy = Policy::default();
        policy.round(&audio, CallMicrophone::Computer);
        assert!(audio.calls.borrow().is_empty());
    }

    #[test]
    fn the_earbuds_microphone_is_waited_for_a_few_rounds_only() {
        let audio = Fake::new(&[BUILT_IN]);
        let mut policy = Policy::default();
        policy.round(&audio, CallMicrophone::Computer);
        for _ in 0..=PENDING_ROUNDS {
            policy.round(&audio, CallMicrophone::Earbuds);
        }
        assert_eq!(policy.pending, None);
        assert!(
            audio
                .calls
                .borrow()
                .iter()
                .all(|c| !c.starts_with("default"))
        );
    }
}
