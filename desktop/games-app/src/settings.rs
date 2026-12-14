//! « Paramètres », the settings of the game mode (lot J-59): what a console's settings hold, so
//! that nothing needs the desktop. Opened from « Menu » and from « Accès rapide », over the
//! interface or over a game (in the surface of « Accès rapide »). Two panes, as the Steam
//! Deck's: the sections on the left, the rows of the one chosen on the right. Up and down move
//! in a pane, right or A enters the rows, left or B goes back to the sections; B there closes
//! the page. LB and RB change the section from anywhere.
//!
//! Every setting goes through `system-services`, as the bar's quick settings and Control Room
//! do: NetworkManager, the mixer (`pactl`), logind, power-profiles-daemon. A part the machine
//! cannot do is not shown.

use std::path::{Path, PathBuf};

use sherlock_ui::i18n::Tr;
use sherlock_ui::icon::Icon;
use system_services::audio::{Endpoint, Sound};
use system_services::battery::Battery;
use system_services::network::{self, Details, Network, Portal, Security, Wifi};
use system_services::power::{Power, Profile};

use crate::focus::Direction;
use crate::osk::Keyboard;

/// Networks listed at most.
pub const MAX_NETWORKS: usize = 12;
/// Steps of the volumes and the brightness, in percent.
const STEP: u8 = 5;

/// A section of the page, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Wifi,
    Sound,
    Display,
    Power,
    Controllers,
    System,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::Wifi,
        Self::Sound,
        Self::Display,
        Self::Power,
        Self::Controllers,
        Self::System,
    ];

    pub fn label(self) -> Tr {
        use sherlock_ui::games_settings::text as t;
        match self {
            Self::Wifi => t::WIFI,
            Self::Sound => t::SOUND,
            Self::Display => t::DISPLAY,
            Self::Power => t::POWER,
            Self::Controllers => t::CONTROLLERS,
            Self::System => t::SYSTEM,
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Wifi => Icon::Network,
            Self::Sound => Icon::Sound,
            Self::Display => Icon::Brightness,
            Self::Power => Icon::Power,
            Self::Controllers => Icon::Gamepad,
            Self::System => Icon::Information,
        }
    }
}

/// A page under a section's rows: B goes back to them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Sub {
    #[default]
    None,
    /// A network's page: what it is, « Oublier ce réseau ».
    Network(String),
    /// The outputs to choose from, or the microphones.
    Outputs,
    Inputs,
    /// The energy profiles.
    Profiles,
}

/// A row of the rows' pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// The Wi-Fi's switch.
    Wifi,
    /// « Se connecter au portail »: a captive portal holds the network (lot Q-282).
    Portal,
    /// A network around, by its name.
    Network(String),
    /// « Oublier ce réseau », on its page.
    Forget(String),
    Volume,
    /// The output: its page of choices.
    Output,
    OutputChoice(String),
    /// The microphone's switch, its volume, its page of choices.
    Microphone,
    MicrophoneVolume,
    Input,
    InputChoice(String),
    Brightness,
    /// The energy profile: its page of choices.
    Profile,
    ProfileChoice(Profile),
    Sleep,
    /// « Redémarrer » and « Éteindre »: held.
    Restart,
    PowerOff,
    /// A controller, by its event device: A makes it vibrate, to tell which one it is.
    Pad(String),
    /// « Appairer une manette »: the controllers' page of the interface.
    Pair,
    /// « Premiers pas »: the first steps again (lot J-25), moved here from « Menu ».
    FirstSteps,
}

/// Where a part of the machine stands, for « Stockage ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// « Système », or « Jeux » when the home is on a disk of its own.
    pub home: bool,
    pub free: u64,
    pub total: u64,
}

/// What « À propos » says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct About {
    /// « SherlockOS 1.0 beta 4 », from `os-release`.
    pub system: Option<String>,
    pub kernel: Option<String>,
    pub host: Option<String>,
}

/// What the machine is, as last read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub wifi: Option<Wifi>,
    /// The network joined: its address, its band.
    pub details: Option<Details>,
    pub portal: Option<Portal>,
    pub sound: Option<Sound>,
    pub outputs: Vec<Endpoint>,
    /// The default output's name.
    pub output: Option<String>,
    pub microphone: Option<Sound>,
    pub inputs: Vec<Endpoint>,
    pub input: Option<String>,
    pub brightness: Option<u8>,
    pub battery: Option<Battery>,
    pub power: Option<Power>,
    /// What logind lets the page offer: `None` while unread (shown), `Some(false)` for « na »
    /// or « no » (hidden).
    pub sleep: Option<bool>,
    pub reboot: Option<bool>,
    pub power_off: Option<bool>,
    pub disks: Vec<Disk>,
    pub about: About,
}

/// The pane the focus is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    #[default]
    Sections,
    Rows,
}

/// Where the page was opened from: B on the sections goes back there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    /// « Menu »: it opens again on « Paramètres ».
    #[default]
    Menu,
    /// « Accès rapide »: the page shows in its surface, over a game too.
    Quick,
}

/// The page while it shows.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub status: Status,
    pub from: Origin,
    pub section: usize,
    pub pane: Pane,
    /// The row focused in the rows' pane.
    pub row: usize,
    pub sub: Sub,
    /// The row a page under the rows was opened from, given back when it closes.
    back_row: usize,
    /// The keyboard of a Wi-Fi password, and the network it is for.
    pub keyboard: Option<(Keyboard, Network)>,
    /// What the page says under its rows: a network joining, a failure.
    pub line: Option<String>,
    /// The controllers plugged in, by their event device and name, as the interface knows them.
    pub pads: Vec<(String, String)>,
}

/// What a press asks the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Nothing,
    /// The page closes.
    Close,
    Wifi(bool),
    /// Joins a network; `true` when its password must be typed first.
    Join(Network, bool),
    /// A network that asks more than a password: joined once from the desktop.
    Enterprise(String),
    Forget(String),
    Portal(Portal),
    Volume(u8),
    Mute(bool),
    Output(String),
    MicrophoneVolume(u8),
    MicrophoneMute(bool),
    Input(String),
    Brightness(u8),
    Profile(Profile),
    Sleep,
    /// Held, never pressed.
    Hold,
    Rumble(String),
    Pair,
    FirstSteps,
}

impl Settings {
    pub fn new(from: Origin, section: Option<Section>) -> Self {
        let mut settings = Self {
            from,
            ..Self::default()
        };
        if let Some(section) = section {
            settings.show(section);
            settings.pane = Pane::Rows;
        }
        settings
    }

    /// The sections the machine has: Wi-Fi with a Wi-Fi device, « Affichage » with a
    /// brightness to change.
    pub fn sections(&self) -> Vec<Section> {
        let s = &self.status;
        Section::ALL
            .into_iter()
            .filter(|section| match section {
                Section::Wifi => s.wifi.as_ref().is_none_or(|w| w.device.is_some()),
                Section::Display => s.brightness.is_some(),
                _ => true,
            })
            .collect()
    }

    /// The section shown.
    pub fn current(&self) -> Section {
        let sections = self.sections();
        sections
            .get(self.section.min(sections.len().saturating_sub(1)))
            .copied()
            .unwrap_or(Section::Sound)
    }

    /// Shows `section`, its rows' first row.
    pub fn show(&mut self, section: Section) {
        if let Some(at) = self.sections().iter().position(|s| *s == section) {
            self.section = at;
        }
        self.sub = Sub::None;
        self.row = 0;
    }

    /// The networks listed: the one joined first, then the strongest.
    pub fn networks(&self) -> &[Network] {
        self.status.wifi.as_ref().map_or(&[][..], |w| {
            &w.networks[..w.networks.len().min(MAX_NETWORKS)]
        })
    }

    pub fn network(&self, ssid: &str) -> Option<&Network> {
        self.networks().iter().find(|n| n.ssid == ssid)
    }

    /// The rows of the section shown, or of its page under them.
    pub fn rows(&self) -> Vec<Item> {
        let s = &self.status;
        match &self.sub {
            Sub::Network(ssid) => {
                return match self.network(ssid) {
                    Some(network) if network.saved => vec![Item::Forget(ssid.clone())],
                    _ => Vec::new(),
                };
            }
            Sub::Outputs => {
                return s
                    .outputs
                    .iter()
                    .map(|e| Item::OutputChoice(e.name.clone()))
                    .collect();
            }
            Sub::Inputs => {
                return s
                    .inputs
                    .iter()
                    .map(|e| Item::InputChoice(e.name.clone()))
                    .collect();
            }
            Sub::Profiles => {
                return s
                    .power
                    .as_ref()
                    .map(|p| p.available.clone())
                    .unwrap_or_default()
                    .into_iter()
                    .map(Item::ProfileChoice)
                    .collect();
            }
            Sub::None => {}
        }
        match self.current() {
            Section::Wifi => {
                let mut rows = vec![Item::Wifi];
                if s.portal.is_some() {
                    rows.push(Item::Portal);
                }
                rows.extend(
                    self.networks()
                        .iter()
                        .map(|n| Item::Network(n.ssid.clone())),
                );
                rows
            }
            Section::Sound => {
                let mut rows = vec![Item::Volume];
                if !s.outputs.is_empty() {
                    rows.push(Item::Output);
                }
                if !s.inputs.is_empty() {
                    rows.push(Item::Microphone);
                    rows.push(Item::MicrophoneVolume);
                    rows.push(Item::Input);
                }
                rows
            }
            Section::Display => vec![Item::Brightness],
            Section::Power => {
                let mut rows = Vec::new();
                if s.power.is_some() {
                    rows.push(Item::Profile);
                }
                if s.sleep != Some(false) {
                    rows.push(Item::Sleep);
                }
                if s.reboot != Some(false) {
                    rows.push(Item::Restart);
                }
                if s.power_off != Some(false) {
                    rows.push(Item::PowerOff);
                }
                rows
            }
            Section::Controllers => {
                let mut rows: Vec<Item> = self
                    .pads
                    .iter()
                    .map(|(device, _)| Item::Pad(device.clone()))
                    .collect();
                // The pairing page is the interface's: not over a game.
                if self.from == Origin::Menu {
                    rows.push(Item::Pair);
                }
                rows
            }
            // The first steps show in the interface's window: not over a game.
            Section::System if self.from == Origin::Menu => vec![Item::FirstSteps],
            Section::System => Vec::new(),
        }
    }

    /// The row focused, in the rows' pane.
    pub fn focused(&self) -> Option<Item> {
        if self.pane != Pane::Rows {
            return None;
        }
        let rows = self.rows();
        rows.get(self.row.min(rows.len().saturating_sub(1)))
            .cloned()
    }

    /// The focus kept inside the rows after they changed: on the same row when it is still
    /// there (a network list read again moves its rows), else as near as it was.
    pub fn read(&mut self, status: Status) {
        let before = self.focused();
        self.status = status;
        let sections = self.sections();
        self.section = self.section.min(sections.len().saturating_sub(1));
        let rows = self.rows();
        if let Some(at) = before.and_then(|item| rows.iter().position(|r| *r == item)) {
            self.row = at;
        }
        self.row = self.row.min(rows.len().saturating_sub(1));
        if rows.is_empty() && self.sub == Sub::None {
            self.pane = Pane::Sections;
        }
    }

    /// A page under the rows, its first row focused.
    fn open(&mut self, sub: Sub) {
        self.back_row = self.row;
        self.sub = sub;
        self.row = 0;
    }

    /// The page under the rows closed, on the row it was opened from.
    fn close_sub(&mut self) {
        self.sub = Sub::None;
        self.row = self.back_row;
    }

    /// LB or RB: the section before or after, its rows kept in focus when they were.
    pub fn next_section(&mut self, forward: bool) {
        let count = self.sections().len();
        if count == 0 {
            return;
        }
        let at = if forward {
            (self.section + 1).min(count - 1)
        } else {
            self.section.saturating_sub(1)
        };
        self.section = at;
        self.sub = Sub::None;
        self.row = 0;
        if self.rows().is_empty() {
            self.pane = Pane::Sections;
        }
    }

    /// A move: in the sections, up and down show another one, right enters its rows; in the
    /// rows, left and right change a volume or the brightness, left elsewhere goes back to the
    /// sections.
    pub fn moved(&mut self, direction: Direction) -> Ask {
        match self.pane {
            Pane::Sections => match direction {
                Direction::Up | Direction::Down => {
                    let count = self.sections().len();
                    self.section = if direction == Direction::Up {
                        self.section.saturating_sub(1)
                    } else {
                        (self.section + 1).min(count.saturating_sub(1))
                    };
                    self.sub = Sub::None;
                    self.row = 0;
                }
                Direction::Right => self.enter(),
                Direction::Left => {}
            },
            Pane::Rows => {
                let sideways = matches!(direction, Direction::Left | Direction::Right);
                let up = direction == Direction::Right;
                let s = &self.status;
                match self.focused() {
                    Some(Item::Volume) if sideways => {
                        let now = s.sound.map_or(0, |s| s.volume.min(100) as u8);
                        return Ask::Volume(step(now, up, 0));
                    }
                    Some(Item::MicrophoneVolume) if sideways => {
                        let now = s.microphone.map_or(0, |s| s.volume.min(100) as u8);
                        return Ask::MicrophoneVolume(step(now, up, 0));
                    }
                    Some(Item::Brightness) if sideways => {
                        return Ask::Brightness(step(s.brightness.unwrap_or(0), up, 5));
                    }
                    _ => {}
                }
                match direction {
                    Direction::Up => self.row = self.row.saturating_sub(1),
                    Direction::Down => {
                        self.row = (self.row + 1).min(self.rows().len().saturating_sub(1));
                    }
                    Direction::Left => return self.back(),
                    Direction::Right => {}
                }
            }
        }
        Ask::Nothing
    }

    /// The rows' pane, when the section has rows.
    fn enter(&mut self) {
        if !self.rows().is_empty() {
            self.pane = Pane::Rows;
            self.row = 0;
        }
    }

    /// B: the keyboard closes, a page under the rows goes back to them, the rows to the
    /// sections, the sections close the page.
    pub fn back(&mut self) -> Ask {
        if self.keyboard.take().is_some() {
            return Ask::Nothing;
        }
        if self.sub != Sub::None {
            self.close_sub();
            return Ask::Nothing;
        }
        match self.pane {
            Pane::Rows => {
                self.pane = Pane::Sections;
                Ask::Nothing
            }
            Pane::Sections => Ask::Close,
        }
    }

    /// A: a section enters its rows; a row does what it says.
    pub fn select(&mut self) -> Ask {
        if self.pane == Pane::Sections {
            self.enter();
            return Ask::Nothing;
        }
        let s = &self.status;
        match self.focused() {
            Some(Item::Wifi) => Ask::Wifi(!s.wifi.as_ref().is_some_and(|w| w.enabled)),
            Some(Item::Portal) => s.portal.clone().map_or(Ask::Nothing, Ask::Portal),
            Some(Item::Network(ssid)) => match self.network(&ssid).cloned() {
                // Joined, or saved: its page, with « Oublier ce réseau ».
                Some(network) if network.active => {
                    self.open(Sub::Network(ssid));
                    Ask::Nothing
                }
                Some(network) if network.saved => Ask::Join(network, false),
                Some(network) => match network.security {
                    Security::Open => Ask::Join(network, false),
                    Security::Psk | Security::Sae => Ask::Join(network, true),
                    Security::Other => Ask::Enterprise(network.ssid),
                },
                None => Ask::Nothing,
            },
            Some(Item::Forget(ssid)) => {
                self.close_sub();
                Ask::Forget(ssid)
            }
            Some(Item::Volume) => Ask::Mute(!s.sound.is_some_and(|s| s.muted)),
            Some(Item::Microphone) => Ask::MicrophoneMute(!s.microphone.is_some_and(|s| s.muted)),
            Some(Item::Output) => {
                let chosen = s.output.clone();
                self.open(Sub::Outputs);
                self.focus_on(chosen.map(Item::OutputChoice));
                Ask::Nothing
            }
            Some(Item::Input) => {
                let chosen = s.input.clone();
                self.open(Sub::Inputs);
                self.focus_on(chosen.map(Item::InputChoice));
                Ask::Nothing
            }
            Some(Item::OutputChoice(name)) => {
                self.close_sub();
                Ask::Output(name)
            }
            Some(Item::InputChoice(name)) => {
                self.close_sub();
                Ask::Input(name)
            }
            Some(Item::Profile) => {
                let active = s.power.as_ref().and_then(|p| p.active);
                self.open(Sub::Profiles);
                self.focus_on(active.map(Item::ProfileChoice));
                Ask::Nothing
            }
            Some(Item::ProfileChoice(profile)) => {
                self.close_sub();
                Ask::Profile(profile)
            }
            Some(Item::Sleep) => Ask::Sleep,
            Some(Item::Restart | Item::PowerOff) => Ask::Hold,
            Some(Item::Pad(device)) => Ask::Rumble(device),
            Some(Item::Pair) => Ask::Pair,
            Some(Item::FirstSteps) => Ask::FirstSteps,
            Some(Item::MicrophoneVolume | Item::Brightness) | None => Ask::Nothing,
        }
    }

    /// The focus on `item` when it is a row.
    fn focus_on(&mut self, item: Option<Item>) {
        if let Some(at) = item.and_then(|item| self.rows().iter().position(|r| *r == item)) {
            self.row = at;
        }
    }

    /// The row `item` focused, the pointer on it.
    pub fn point(&mut self, item: &Item) {
        if let Some(at) = self.rows().iter().position(|r| r == item) {
            self.pane = Pane::Rows;
            self.row = at;
        }
    }

    /// The section `section` shown, the pointer on it.
    pub fn point_section(&mut self, section: Section) {
        self.show(section);
        self.pane = Pane::Sections;
    }

    /// Whether the row focused is held rather than pressed.
    pub fn holds(&self) -> bool {
        self.keyboard.is_none() && matches!(self.focused(), Some(Item::Restart | Item::PowerOff))
    }
}

/// A volume or the brightness moved by `STEP`, kept between `least` and 100.
fn step(now: u8, up: bool, least: u8) -> u8 {
    let next = if up {
        now.saturating_add(STEP)
    } else {
        now.saturating_sub(STEP)
    };
    next.clamp(least, 100)
}

/// « 2,4 GHz », « 5 GHz », « 6 GHz » from a frequency in MHz.
pub fn band(frequency: u32) -> &'static str {
    match frequency {
        0..4000 => "2,4\u{a0}GHz",
        4000..5925 => "5\u{a0}GHz",
        _ => "6\u{a0}GHz",
    }
}

/// The free and whole space of the file system holding `path`.
pub fn space(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt as _;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: plain data, zeroed, then filled by `statvfs`.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the name is a C string, the structure is ours.
    if unsafe { libc::statvfs(name.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    // `c_ulong` and `fsblkcnt_t`: 64 bits on the machines SherlockOS runs on.
    #[allow(clippy::unnecessary_cast)]
    let (block, free, blocks) = (
        (stat.f_frsize as u64).max(1),
        stat.f_bavail as u64,
        stat.f_blocks as u64,
    );
    Some((free.saturating_mul(block), blocks.saturating_mul(block)))
}

/// The disks of « Stockage »: the system's, and the home's when it is on another file system
/// (where Steam's library is, by default).
pub fn disks(home: Option<&Path>) -> Vec<Disk> {
    use std::os::unix::fs::MetadataExt as _;
    let mut disks = Vec::new();
    if let Some((free, total)) = space(Path::new("/")) {
        disks.push(Disk {
            home: false,
            free,
            total,
        });
    }
    let device = |p: &Path| std::fs::metadata(p).map(|m| m.dev()).ok();
    if let Some(home) = home
        && device(home).is_some()
        && device(home) != device(Path::new("/"))
        && let Some((free, total)) = space(home)
    {
        disks.push(Disk {
            home: true,
            free,
            total,
        });
    }
    disks
}

/// The value of `key` in the text of `os-release`, its quotes taken off.
pub fn os_release(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix('=')?;
        let value = value.trim().trim_matches('"').trim_matches('\'');
        let value = system_services::names::shown(value);
        (!value.is_empty()).then_some(value)
    })
}

/// What « À propos » says, read from `root` (`/` but in the tests).
pub fn about(root: &Path) -> About {
    let read = |path: &str| {
        mime_apps::read_bounded(&root.join(path), 4096)
            .ok()
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
    };
    let release = read("etc/os-release").or_else(|| read("usr/lib/os-release"));
    About {
        system: release
            .as_deref()
            .and_then(|r| os_release(r, "PRETTY_NAME").or_else(|| os_release(r, "NAME"))),
        kernel: read("proc/sys/kernel/osrelease").map(|k| system_services::names::shown(&k)),
        host: read("proc/sys/kernel/hostname").map(|h| system_services::names::shown(&h)),
    }
}

/// Reads what the page shows. Off the interface thread: it asks the session's services.
pub async fn read(home: Option<PathBuf>) -> Status {
    use system_services::audio::{Device, Pactl};
    use system_services::machine::{self, Machine};
    use system_services::{backlight, battery, power};
    let pactl = Pactl::default();
    let mut status = Status {
        sound: pactl.sound(Device::Output).ok(),
        outputs: pactl.endpoints(Device::Output).unwrap_or_default(),
        output: pactl.default_name(Device::Output).ok(),
        microphone: pactl.sound(Device::Microphone).ok(),
        inputs: pactl.endpoints(Device::Microphone).unwrap_or_default(),
        input: pactl.default_name(Device::Microphone).ok(),
        brightness: backlight::find(Path::new(backlight::SYSFS))
            .ok()
            .map(|b| b.percent()),
        battery: battery::read(Path::new(battery::SYSFS)),
        disks: disks(home.as_deref()),
        about: about(Path::new("/")),
        ..Status::default()
    };
    // Without `pactl`, the volume through `wpctl`, as « Accès rapide » reads it.
    if status.sound.is_none() {
        status.sound = system_services::audio::Mixer::find()
            .sound(Device::Output)
            .ok();
    }
    if let Ok(bus) = zbus::Connection::system().await {
        status.wifi = network::read(&bus).await.ok();
        if let Some(device) = status
            .wifi
            .as_ref()
            .filter(|w| w.connected().is_some())
            .and_then(|w| w.device.clone())
        {
            status.details = network::details(&bus, &device).await.ok();
        }
        status.portal = match network::reach(&bus).await {
            Ok(network::Reach::Portal(portal)) => Some(portal),
            _ => None,
        };
        status.power = power::read(&bus).await.ok();
        let offered = |machine| {
            let bus = bus.clone();
            async move { machine::offered(&bus, machine).await.ok() }
        };
        status.sleep = offered(Machine::Sleep).await;
        status.reboot = offered(Machine::Reboot).await;
        status.power_off = offered(Machine::PowerOff).await;
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;
    use system_services::network::Security;

    fn network(ssid: &str, security: Security, active: bool, saved: bool) -> Network {
        Network {
            ssid: ssid.into(),
            strength: 70,
            security,
            active,
            saved,
            path: format!("/ap/{ssid}"),
        }
    }

    fn machine() -> Status {
        Status {
            wifi: Some(Wifi {
                enabled: true,
                hardware_off: false,
                device: Some("/dev/3".into()),
                networks: vec![
                    network("Maison", Security::Psk, true, true),
                    network("Café", Security::Open, false, false),
                    network("Voisin", Security::Sae, false, false),
                    network("Bureau", Security::Other, false, false),
                    network("Ancien", Security::Psk, false, true),
                ],
            }),
            sound: Some(Sound {
                volume: 60,
                muted: false,
            }),
            outputs: vec![
                Endpoint {
                    name: "speakers".into(),
                    description: "Haut-parleurs".into(),
                },
                Endpoint {
                    name: "hdmi".into(),
                    description: "HDMI".into(),
                },
            ],
            output: Some("hdmi".into()),
            ..Status::default()
        }
    }

    fn opened(section: Section) -> Settings {
        let mut settings = Settings::new(Origin::Menu, None);
        settings.read(machine());
        settings.show(section);
        settings
    }

    #[test]
    fn the_sections_are_those_the_machine_has() {
        let mut settings = Settings::new(Origin::Menu, None);
        // Unread: Wi-Fi shown, no brightness.
        assert_eq!(
            settings.sections(),
            [
                Section::Wifi,
                Section::Sound,
                Section::Power,
                Section::Controllers,
                Section::System
            ]
        );
        let mut status = machine();
        status.wifi.as_mut().unwrap().device = None;
        status.brightness = Some(40);
        settings.read(status);
        assert_eq!(settings.sections()[0], Section::Sound);
        assert!(settings.sections().contains(&Section::Display));
    }

    #[test]
    fn up_and_down_change_the_section_right_enters_its_rows_b_comes_back() {
        let mut settings = opened(Section::Wifi);
        assert_eq!(settings.focused(), None, "the sections have the focus");
        settings.moved(Direction::Down);
        assert_eq!(settings.current(), Section::Sound);
        settings.moved(Direction::Right);
        assert_eq!(settings.focused(), Some(Item::Volume));
        // Left and right change the volume, not the pane.
        assert_eq!(settings.moved(Direction::Right), Ask::Volume(65));
        assert_eq!(settings.moved(Direction::Left), Ask::Volume(55));
        settings.moved(Direction::Down);
        assert_eq!(settings.moved(Direction::Left), Ask::Nothing);
        assert_eq!(settings.pane, Pane::Sections);
        assert_eq!(settings.back(), Ask::Close);
        // LB and RB from the rows.
        settings.select();
        settings.next_section(true);
        assert_eq!(settings.current(), Section::Power);
        settings.next_section(false);
        settings.next_section(false);
        assert_eq!(settings.current(), Section::Wifi);
    }

    #[test]
    fn a_network_is_joined_by_what_it_asks() {
        let mut settings = opened(Section::Wifi);
        settings.select();
        assert_eq!(settings.select(), Ask::Wifi(false), "the switch first");
        let mut press = |ssid: &str| {
            settings.point(&Item::Network(ssid.into()));
            settings.select()
        };
        assert!(matches!(press("Café"), Ask::Join(n, false) if n.ssid == "Café"));
        assert!(matches!(press("Voisin"), Ask::Join(n, true) if n.ssid == "Voisin"));
        assert!(matches!(press("Ancien"), Ask::Join(n, false) if n.ssid == "Ancien"));
        assert_eq!(press("Bureau"), Ask::Enterprise("Bureau".into()));
        // The network joined: its page, « Oublier ce réseau », then back on its row.
        assert_eq!(press("Maison"), Ask::Nothing);
        assert_eq!(settings.sub, Sub::Network("Maison".into()));
        assert_eq!(settings.focused(), Some(Item::Forget("Maison".into())));
        assert_eq!(settings.back(), Ask::Nothing);
        assert_eq!(settings.focused(), Some(Item::Network("Maison".into())));
        settings.select();
        assert_eq!(settings.select(), Ask::Forget("Maison".into()));
        assert_eq!(settings.sub, Sub::None);
    }

    #[test]
    fn the_focus_stays_on_its_network_when_the_list_moves() {
        let mut settings = opened(Section::Wifi);
        settings.select();
        settings.point(&Item::Network("Voisin".into()));
        let mut status = machine();
        status.wifi.as_mut().unwrap().networks.swap(1, 2);
        status.portal = Some(Portal {
            connection: "/a/1".into(),
            name: "Café".into(),
            page: "http://x".into(),
        });
        settings.read(status);
        assert_eq!(settings.focused(), Some(Item::Network("Voisin".into())));
        assert_eq!(settings.rows()[1], Item::Portal);
    }

    #[test]
    fn the_output_is_chosen_on_its_page_the_chosen_one_focused() {
        let mut settings = opened(Section::Sound);
        settings.select();
        settings.point(&Item::Output);
        assert_eq!(settings.select(), Ask::Nothing);
        assert_eq!(settings.focused(), Some(Item::OutputChoice("hdmi".into())));
        settings.moved(Direction::Up);
        assert_eq!(settings.select(), Ask::Output("speakers".into()));
        assert_eq!(settings.focused(), Some(Item::Output));
    }

    #[test]
    fn power_rows_follow_logind_and_power_off_is_held() {
        let mut settings = opened(Section::Power);
        let mut status = machine();
        status.reboot = Some(false);
        settings.read(status);
        settings.select();
        assert_eq!(
            settings.rows(),
            [Item::Sleep, Item::PowerOff],
            "no restart where logind says no"
        );
        assert_eq!(settings.select(), Ask::Sleep);
        settings.moved(Direction::Down);
        assert!(settings.holds());
        assert_eq!(settings.select(), Ask::Hold);
    }

    #[test]
    fn the_system_is_told_from_its_files() {
        let text = "NAME=\"SherlockOS\"\nPRETTY_NAME=\"SherlockOS 1.0 beta 4\"\nID=sherlockos\n";
        assert_eq!(
            os_release(text, "PRETTY_NAME").as_deref(),
            Some("SherlockOS 1.0 beta 4")
        );
        assert_eq!(os_release(text, "NAME").as_deref(), Some("SherlockOS"));
        assert_eq!(os_release(text, "VERSION"), None);
        let root = std::env::temp_dir().join(format!("games-about-{}", std::process::id()));
        std::fs::create_dir_all(root.join("etc")).unwrap();
        std::fs::create_dir_all(root.join("proc/sys/kernel")).unwrap();
        std::fs::write(root.join("etc/os-release"), text).unwrap();
        std::fs::write(root.join("proc/sys/kernel/osrelease"), "6.18.1-arch1-1\n").unwrap();
        let about = about(&root);
        assert_eq!(about.system.as_deref(), Some("SherlockOS 1.0 beta 4"));
        assert_eq!(about.kernel.as_deref(), Some("6.18.1-arch1-1"));
        assert_eq!(about.host, None);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(band(2437), "2,4\u{a0}GHz");
        assert_eq!(band(5180), "5\u{a0}GHz");
        assert_eq!(band(5975), "6\u{a0}GHz");
        let (free, total) = space(Path::new("/")).unwrap();
        assert!(total > 0 && free <= total);
    }
}
