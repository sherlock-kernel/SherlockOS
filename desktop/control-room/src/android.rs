//! Control Room's view of the Android phones (lot AN-05, ADR 0079), on the « Téléphone » page
//! beside Phone Link's: what `sherlockos-android` says on the session bus
//! (`org.sherlockos.Android1`): the phones heard and paired with their states and the eight
//! characters, the service's state, each linked phone's signal, the applications seen. The page
//! asks it to pair, accept, refuse, forget, ring and say hello to an address. The parts' switches
//! are `phone.conf`'s, as the iPhone's (`settings_files::File::Phone`). See `docs/android.md`.

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;

use iced::Task;

/// The service on the session bus.
pub const NAME: &str = "org.sherlockos.Android1";
pub const PATH: &str = "/org/sherlockos/Android1";
pub const INTERFACE: &str = "org.sherlockos.Android1";

/// KDE Connect's pages, which the set-up's QR codes open on the phone.
pub const FDROID: &str = "https://f-droid.org/packages/org.kde.kdeconnect_tp/";
pub const PLAY: &str = "https://play.google.com/store/apps/details?id=org.kde.kdeconnect_tp";

/// The set-up's two QR codes, made once with the window.
pub struct Codes {
    pub fdroid: Option<iced::widget::qr_code::Data>,
    pub play: Option<iced::widget::qr_code::Data>,
}

impl Default for Codes {
    fn default() -> Self {
        let code = |url: &str| {
            iced::widget::qr_code::Data::with_error_correction(
                url.as_bytes(),
                iced::widget::qr_code::ErrorCorrection::Medium,
            )
            .map_err(|error| tracing::warn!(%error, url, "a QR code not made"))
            .ok()
        };
        Codes {
            fdroid: code(FDROID),
            play: code(PLAY),
        }
    }
}

/// Longest wait for a call.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The most phones listed, the most applications.
const DEVICES_MAX: usize = 32;
const APPS_MAX: usize = 256;
/// The longest name shown (KDE Connect's are 32 characters at most).
const NAME_MAX: usize = 64;

/// Where a phone is with this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pairing {
    /// Heard on the network, not paired.
    Nearby,
    /// This computer asked it to pair, the phone has not answered yet.
    Requested,
    /// The phone asks to pair.
    Asked,
    Paired,
}

impl Pairing {
    fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "nearby" => Self::Nearby,
            "requested" => Self::Requested,
            "asked" => Self::Asked,
            "paired" => Self::Paired,
            _ => return None,
        })
    }
}

/// A phone, as `Devices` says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// A tablet rather than a phone.
    pub tablet: bool,
    pub pairing: Pairing,
    /// Linked now (on the same network, KDE Connect open).
    pub linked: bool,
    /// The eight characters while a pairing is under way.
    pub key: String,
}

/// A phone's mobile signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signal {
    /// `LTE`, `5G`…; empty when unknown.
    pub network: String,
    /// 0 to 4.
    pub bars: u8,
}

/// What stands in the way of the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    KeyringMissing,
    KeyringLocked,
    PortBusy,
}

/// What the service says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub devices: Vec<Device>,
    /// The ports are open.
    pub listening: bool,
    /// The network is private: the computer is visible to the phones.
    pub private: bool,
    pub problem: Option<Problem>,
    /// The name the phones list this computer by.
    pub computer: String,
    /// By device id.
    pub signals: HashMap<String, Signal>,
    /// The applications seen, by Android package: their names.
    pub apps: Vec<(String, String)>,
}

impl Read {
    /// The paired phones, linked first.
    pub fn paired(&self) -> Vec<&Device> {
        let mut paired: Vec<&Device> = self
            .devices
            .iter()
            .filter(|d| d.pairing == Pairing::Paired)
            .collect();
        paired.sort_by_key(|d| (!d.linked, d.name.to_lowercase()));
        paired
    }

    /// The phones heard and not paired, with the pairings under way, by name.
    pub fn nearby(&self) -> Vec<&Device> {
        let mut nearby: Vec<&Device> = self
            .devices
            .iter()
            .filter(|d| d.pairing != Pairing::Paired)
            .collect();
        nearby.sort_by_key(|d| (d.pairing != Pairing::Asked, d.name.to_lowercase()));
        nearby
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The service read; `None` when it does not run.
    Read(Option<Box<Read>>),
    /// « Associer », « Accepter », « Refuser » (or « Annuler » a request of ours).
    Pair(String),
    Accept(String),
    Refuse(String),
    /// « Faire sonner ».
    Ring(String),
    /// « Oublier ce téléphone »: the question; « Oublier » or « Annuler ».
    AskForget(String),
    ConfirmForget(bool),
    /// « Ajouter par adresse IP »: the field opened, typed, sent.
    ShowAddress,
    Address(String),
    AddAddress,
    /// A call ended; whether it was taken.
    Called(Call, bool),
    /// « Afficher l'écran » with scrcpy (lot AN-16): over USB, or « Sans fil » (`--tcpip`).
    Screen(bool),
}

/// What « Afficher l'écran » did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Shown,
    /// scrcpy is not installed.
    Missing,
}

/// scrcpy, which shows the phone's screen (lot AN-16).
pub const SCRCPY: &str = "scrcpy";

/// `program` found in `$PATH`.
fn in_path(program: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

/// What a call was, for what the page says after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    Pair,
    Ring,
    Forget,
    Hello,
}

/// What the page knows of the Android phones.
#[derive(Debug, Clone, Default)]
pub struct Android {
    /// The service's state; `None` when it does not answer.
    pub read: Option<Read>,
    /// The service was asked at least once.
    pub asked: bool,
    /// The phone whose « Oublier ce téléphone » asks for a confirmation.
    pub forgetting: Option<String>,
    /// « Ajouter par adresse IP » is open, with what is typed.
    pub adding: bool,
    pub address: String,
    /// What the last address did: sent, or not an address.
    pub hello: Option<bool>,
    /// The phone rung last, said until the page is left.
    pub rung: Option<String>,
    /// A call the service did not take.
    pub failed: bool,
    /// A private bus instead of the session bus (the tests').
    pub bus: Option<String>,
    /// What « Afficher l'écran » did, said until the page is left.
    pub screen: Option<Screen>,
    /// scrcpy, instead of the one in `$PATH` (the tests'); `Some(None)`: not installed.
    pub scrcpy: Option<Option<std::path::PathBuf>>,
    /// The programs started, with their arguments (the tests read them; nothing is started
    /// while `scrcpy` is given).
    pub started: Vec<Vec<String>>,
}

impl Android {
    /// The page opens: what it said before goes.
    pub fn open(&mut self) -> Task<Msg> {
        self.forgetting = None;
        self.adding = false;
        self.address.clear();
        self.hello = None;
        self.rung = None;
        self.failed = false;
        self.screen = None;
        self.read_service()
    }

    /// A paired Android phone is there.
    pub fn has_paired(&self) -> bool {
        self.read.as_ref().is_some_and(|r| !r.paired().is_empty())
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        let bus = self.bus.clone();
        let call = |call: Call, method: &'static str, id: String| {
            Task::perform(command(bus, method, id), move |taken| {
                Msg::Called(call, taken)
            })
        };
        match message {
            Msg::Read(read) => {
                self.asked = true;
                self.read = read.map(|r| *r);
            }
            Msg::Pair(id) => return call(Call::Pair, "Pair", id),
            Msg::Accept(id) => return call(Call::Pair, "Accept", id),
            Msg::Refuse(id) => return call(Call::Pair, "Refuse", id),
            Msg::Ring(id) => {
                self.rung = Some(id.clone());
                return call(Call::Ring, "Ring", id);
            }
            Msg::AskForget(id) => self.forgetting = Some(id),
            Msg::ConfirmForget(false) => self.forgetting = None,
            Msg::ConfirmForget(true) => {
                if let Some(id) = self.forgetting.take() {
                    return call(Call::Forget, "Unpair", id);
                }
            }
            Msg::ShowAddress => {
                self.adding = true;
                self.hello = None;
            }
            Msg::Address(typed) => {
                self.address = typed.chars().take(64).collect();
                self.hello = None;
            }
            Msg::AddAddress => {
                let typed = self.address.trim();
                if typed.parse::<IpAddr>().is_err() {
                    self.hello = Some(false);
                    return Task::none();
                }
                return call(Call::Hello, "Hello", typed.to_owned());
            }
            Msg::Screen(wireless) => self.show_screen(wireless),
            Msg::Called(what, taken) => {
                self.failed = !taken;
                match what {
                    Call::Hello => {
                        self.hello = Some(taken);
                        if taken {
                            self.address.clear();
                        }
                    }
                    Call::Ring if !taken => self.rung = None,
                    _ => {}
                }
                return self.read_service();
            }
        }
        Task::none()
    }

    /// scrcpy in its own window, the phone's name as its title; over the Wi-Fi with `--tcpip`,
    /// which switches a phone plugged in to TCP and connects to its address.
    fn show_screen(&mut self, wireless: bool) {
        let given = self.scrcpy.is_some();
        let Some(program) = self.scrcpy.clone().unwrap_or_else(|| in_path(SCRCPY)) else {
            self.screen = Some(Screen::Missing);
            return;
        };
        let mut args = vec![String::from("--stay-awake")];
        if wireless {
            args.push(String::from("--tcpip"));
        }
        if let Some(phone) = self.read.as_ref().and_then(|r| r.paired().first().copied()) {
            args.push(format!("--window-title={}", phone.name));
        }
        self.screen = Some(Screen::Shown);
        if given {
            let mut line = vec![program.to_string_lossy().into_owned()];
            line.extend(args);
            self.started.push(line);
            return;
        }
        crate::about::launch(
            program.into_os_string(),
            args.into_iter().map(Into::into).collect(),
        );
    }

    pub fn read_service(&self) -> Task<Msg> {
        let bus = self.bus.clone();
        Task::perform(read(bus), |read| Msg::Read(read.map(Box::new)))
    }
}

/// The session bus, or the tests' private one, with the time limit.
async fn bus(address: Option<&str>) -> zbus::Result<zbus::Connection> {
    let builder = match address {
        Some(address) => zbus::connection::Builder::address(address)?,
        None => zbus::connection::Builder::session()?,
    };
    builder.method_timeout(TIMEOUT).build().await
}

/// A bidirectional or zero-width mark, which could turn a name around.
fn direction_mark(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A name from the phone, cleaned and cut.
fn clean(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control() && !direction_mark(*c))
        .take(NAME_MAX)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The service's state, when it runs: never started from here.
pub async fn read(address: Option<String>) -> Option<Read> {
    let bus = bus(address.as_deref()).await.ok()?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await.ok()?;
    let name = zbus::names::BusName::try_from(NAME).ok()?;
    if !dbus.name_has_owner(name).await.ok()? {
        return None;
    }
    let call = async |method: &str| {
        bus.call_method(Some(NAME), PATH, Some(INTERFACE), method, &())
            .await
    };
    type Line = (String, String, String, String, bool, String);
    let lines: Vec<Line> = call("Devices").await.ok()?.body().deserialize().ok()?;
    let (listening, private, problem, computer): (bool, bool, String, String) =
        call("Status").await.ok()?.body().deserialize().ok()?;
    // Older services have neither: nothing shown.
    let signals: Vec<(String, String, u8)> = match call("Signals").await {
        Ok(reply) => reply.body().deserialize().unwrap_or_default(),
        Err(error) => {
            tracing::debug!(%error, "the phones' signal not read");
            Vec::new()
        }
    };
    let apps: Vec<(String, String)> = match call("Apps").await {
        Ok(reply) => reply.body().deserialize().unwrap_or_default(),
        Err(error) => {
            tracing::debug!(%error, "the phones' applications not read");
            Vec::new()
        }
    };
    Some(Read {
        devices: lines
            .into_iter()
            .take(DEVICES_MAX)
            .filter_map(|(id, name, kind, state, linked, key)| {
                Some(Device {
                    pairing: Pairing::from_key(&state)?,
                    name: clean(&name),
                    tablet: kind == "tablet",
                    linked,
                    key: clean(&key),
                    id,
                })
            })
            .collect(),
        listening,
        private,
        problem: match problem.as_str() {
            "keyring-missing" => Some(Problem::KeyringMissing),
            "keyring-locked" => Some(Problem::KeyringLocked),
            "port-busy" => Some(Problem::PortBusy),
            _ => None,
        },
        computer: clean(&computer),
        signals: signals
            .into_iter()
            .take(DEVICES_MAX)
            .map(|(id, network, bars)| {
                let signal = Signal {
                    network: clean(&network),
                    bars: bars.min(4),
                };
                (id, signal)
            })
            .collect(),
        apps: apps
            .into_iter()
            .filter(|(package, _)| desktop_config::phone::app_id(package).is_some())
            .take(APPS_MAX)
            .map(|(package, name)| (package, clean(&name)))
            .collect(),
    })
}

/// A method with one string; a failure is logged and said.
async fn command(address: Option<String>, method: &'static str, argument: String) -> bool {
    let called = async {
        let bus = bus(address.as_deref()).await?;
        bus.call_method(Some(NAME), PATH, Some(INTERFACE), method, &(argument,))
            .await?;
        zbus::Result::Ok(())
    };
    match called.await {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, method, "the Android service did not take it");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str, pairing: Pairing, linked: bool) -> Device {
        Device {
            id: id.to_owned(),
            name: name.to_owned(),
            tablet: false,
            pairing,
            linked,
            key: String::new(),
        }
    }

    #[test]
    fn the_phones_are_split_into_paired_and_nearby_in_order() {
        let read = Read {
            devices: vec![
                device("a", "Pixel 8", Pairing::Paired, false),
                device("b", "Galaxy S24", Pairing::Paired, true),
                device("c", "Xperia", Pairing::Nearby, true),
                device("d", "Nothing Phone", Pairing::Asked, true),
                device("e", "Fairphone", Pairing::Requested, true),
            ],
            ..Read::default()
        };
        let names = |list: Vec<&Device>| -> Vec<String> {
            list.into_iter().map(|d| d.name.clone()).collect()
        };
        assert_eq!(names(read.paired()), ["Galaxy S24", "Pixel 8"]);
        assert_eq!(
            names(read.nearby()),
            ["Nothing Phone", "Fairphone", "Xperia"]
        );
    }

    #[test]
    fn an_address_that_is_not_one_is_said_at_once() {
        let mut android = Android::default();
        let _ = android.update(Msg::ShowAddress);
        assert!(android.adding);
        let _ = android.update(Msg::Address(String::from("192.168.1.")));
        let _ = android.update(Msg::AddAddress);
        assert_eq!(android.hello, Some(false));
        let _ = android.update(Msg::Address(String::from("192.168.1.42")));
        assert_eq!(android.hello, None);
        let _ = android.update(Msg::Called(Call::Hello, true));
        assert_eq!(android.hello, Some(true));
        assert!(android.address.is_empty());
    }

    #[test]
    fn forgetting_is_asked_first() {
        let mut android = Android::default();
        let _ = android.update(Msg::AskForget(String::from("a")));
        assert_eq!(android.forgetting.as_deref(), Some("a"));
        let _ = android.update(Msg::ConfirmForget(false));
        assert!(android.forgetting.is_none());
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean(" Galaxy\u{202e} S24\n "), "Galaxy S24");
        assert_eq!(clean(&"x".repeat(100)).len(), NAME_MAX);
    }
}
