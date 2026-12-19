//! The Bluetooth page's view of BlueZ (lot D-26o), through `system_services::bluetooth`, the
//! code the bar's quick settings use: the adapter switched on and off, the paired devices
//! connected, disconnected, renamed and forgotten, the devices around found by a scan while the
//! page is open and paired with the agent's code. Every call runs on the system bus in a task,
//! off the interface thread, with a time limit: 5 s for a read, 60 s for an action, for polkit
//! to ask. The page follows what BlueZ announces (`bluetooth::changes`).
//!
//! Earbuds (ADR 0073, lot EB-04b): their batteries and listening mode come from the session
//! service `sherlockos-earbuds` (`org.sherlockos.Earbuds`), read when the page opens and at each
//! change it announces; a mode chosen is asked of it with `SetMode`. AirPods' own settings
//! (lot PH-04d) are read with `Settings()` beside them and asked with `SetSetting`.

use std::sync::OnceLock;
use std::time::Duration;

use iced::Task;
use iced::futures::stream::{self, BoxStream};
use iced::futures::{Future, StreamExt};
use sherlock_ui::control_room::texts as t;
use system_services::Problem;
use system_services::bluetooth::{self, Asked, Bluetooth, Device, Pairing, Reply, Trouble};
use zbus::Connection;

/// Longest wait for a read, and for an action (polkit may ask the user).
pub const READ_TIMEOUT: Duration = Duration::from_secs(5);
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(60);

async fn open(cell: &'static OnceLock<Connection>, timeout: Duration) -> zbus::Result<Connection> {
    if let Some(bus) = cell.get() {
        return Ok(bus.clone());
    }
    let bus = zbus::connection::Builder::system()?
        .method_timeout(timeout)
        .build()
        .await?;
    Ok(cell.get_or_init(|| bus).clone())
}

/// The system bus for reads, and for actions; opened on first use, following
/// `DBUS_SYSTEM_BUS_ADDRESS` (the tests' private bus).
pub async fn bus() -> zbus::Result<Connection> {
    static BUS: OnceLock<Connection> = OnceLock::new();
    open(&BUS, READ_TIMEOUT).await
}

pub async fn action_bus() -> zbus::Result<Connection> {
    static BUS: OnceLock<Connection> = OnceLock::new();
    open(&BUS, ACTION_TIMEOUT).await
}

/// What the page knows of BlueZ.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Read {
    #[default]
    Loading,
    Ready(Bluetooth),
    /// No BlueZ, or no adapter.
    Unavailable,
}

/// The page's state.
#[derive(Debug, Default)]
pub struct State {
    pub read: Read,
    /// The device a connection, a disconnection or a pairing is under way for.
    pub busy: Option<String>,
    /// The agent's question while a device pairs, and how to answer it.
    pub asked: Option<(Asked, Reply)>,
    /// A paired device whose « Oublier » waits for its confirmation.
    pub forgetting: Option<String>,
    /// A paired device being renamed, and the name typed.
    pub renaming: Option<(String, String)>,
    /// The adapter a scan runs on, while the page is open.
    pub scanning: Option<String>,
    /// The last action refused or failed, and why: said under the switch (`failure`).
    pub failure: Option<String>,
    /// The pairing under way, stopped when the page is left.
    pub pairing: Option<iced::task::Handle>,
    /// The earbuds the session service talks to, by BlueZ path (lot EB-04b).
    pub earbuds: Vec<(String, earbuds::State)>,
    /// A listening mode asked and not confirmed yet: its device and the mode.
    pub asking: Option<(String, earbuds::Mode)>,
    /// The device whose last mode could not be asked.
    pub mode_failed: Option<String>,
    /// AirPods' own settings, by BlueZ path (lot PH-04d): those the service knows, a setting
    /// chosen shown at once.
    pub settings: Vec<(String, earbuds::Settings)>,
    /// The device whose last setting could not be asked.
    pub setting_failed: Option<String>,
    /// Every device's battery (lot PH-03), read when the page opens and at each change.
    pub batteries: Vec<system_services::batteries::Device>,
    /// How sound goes to each headset (lot PH-04c), read when the page opens, at each change of
    /// BlueZ and of the sound devices: WirePlumber switches to the call profile while an
    /// application uses the microphone.
    pub links: Vec<system_services::audio::Link>,
    /// `pactl`, or the tests' stand-in, for the links.
    pub pactl: system_services::audio::Pactl,
    /// The paired devices and those around, as rows that arrive and leave (lot UX-12): a
    /// device found opens its place, one that is gone closes it.
    pub mine: Rows,
    pub around: Rows,
}

/// The devices of a card, by their BlueZ path.
pub type Rows = sherlock_ui::rows::Rows<String, Device>;

/// What the page asks, and what comes back.
#[derive(Debug, Clone)]
pub enum Msg {
    Read(Result<Bluetooth, Problem>),
    /// BlueZ announced a change: read again.
    Changed,
    Power(bool),
    /// A device: connected or disconnected when paired, else paired.
    Device(String),
    Pairing(Pairing),
    /// An action ended.
    Done(Result<(), Problem>),
    /// The scan the page starts and stops alone ended: the user did not ask for it, so a
    /// failure is logged, never shown.
    Scanned(Result<(), Problem>),
    /// « Confirmer » or « Annuler » under the agent's question.
    Answer(bool),
    Forget(String),
    ConfirmForget(bool),
    Rename(String),
    Name(String),
    /// Enter or « OK » in the name field, or « Annuler » (`false`).
    ConfirmRename(bool),
    /// The earbuds' service announced a change, started or stopped: read it again.
    EarbudsChanged,
    /// What the earbuds' service published; nothing without it.
    Earbuds(Vec<earbuds::bus::Entry>),
    /// A listening mode chosen for a device.
    Mode(String, sherlock_ui::earbuds::Mode),
    /// The service took the mode asked, or refused it.
    ModeAsked(String, Result<(), String>),
    /// AirPods' own settings the service knows (lot PH-04d).
    Settings(Vec<(String, earbuds::Settings)>),
    /// A setting chosen for a device: its key and value (`earbuds::bus::keys`), as `SetSetting`
    /// takes them.
    Setting(String, &'static str, u32),
    /// The service took the setting asked, or refused it.
    SettingAsked(String, Result<(), String>),
    /// A source of the devices' batteries changed: read them again (lot PH-03).
    BatteriesChanged,
    Batteries(Vec<system_services::batteries::Device>),
    /// The sound devices changed (`pactl subscribe`): read the headsets' links again.
    LinksChanged,
    Links(Vec<system_services::audio::Link>),
}

/// Runs `call` on the system bus for actions; its result comes back as `Msg::Done`.
fn act<F>(call: impl FnOnce(Connection) -> F + Send + 'static) -> Task<Msg>
where
    F: Future<Output = system_services::Result<()>> + Send,
{
    Task::perform(
        async move {
            let bus = action_bus().await?;
            call(bus).await
        },
        Msg::Done,
    )
}

/// Starts (`on`) or stops the page's scan on `adapter`; its end is `Msg::Scanned`.
fn scan_task(adapter: String, on: bool) -> Task<Msg> {
    Task::perform(
        async move {
            let bus = action_bus().await?;
            bluetooth::discover(&bus, &adapter, on).await
        },
        Msg::Scanned,
    )
}

/// Reads the adapter and its devices.
pub fn read() -> Task<Msg> {
    Task::perform(
        async move {
            let bus = bus().await?;
            bluetooth::read(&bus).await
        },
        Msg::Read,
    )
}

/// The session bus, for the earbuds' service; opened on first use, following
/// `DBUS_SESSION_BUS_ADDRESS`.
pub async fn session() -> zbus::Result<Connection> {
    static BUS: OnceLock<Connection> = OnceLock::new();
    if let Some(bus) = BUS.get() {
        return Ok(bus.clone());
    }
    let bus = zbus::connection::Builder::session()?
        .method_timeout(READ_TIMEOUT)
        .build()
        .await?;
    Ok(BUS.get_or_init(|| bus).clone())
}

/// Reads what the earbuds' service publishes.
pub fn read_earbuds() -> Task<Msg> {
    Task::perform(
        async {
            let bus = session().await?;
            earbuds::bus::devices(&bus).await
        },
        |read| match read {
            Ok(entries) => Msg::Earbuds(entries),
            Err(error) => {
                tracing::debug!(%error, "the earbuds not read");
                Msg::Earbuds(Vec::new())
            }
        },
    )
}

/// Reads AirPods' own settings (lot PH-04d).
pub fn read_settings() -> Task<Msg> {
    Task::perform(
        async {
            let bus = session().await?;
            earbuds::bus::settings(&bus).await
        },
        |read| match read {
            Ok(settings) => Msg::Settings(settings),
            Err(error) => {
                tracing::debug!(%error, "the earbuds' settings not read");
                Msg::Settings(Vec::new())
            }
        },
    )
}

/// Reads every device's battery (lot PH-03).
pub fn read_batteries() -> Task<Msg> {
    Task::perform(
        async {
            let (Ok(system), Ok(session)) = (bus().await, session().await) else {
                return Vec::new();
            };
            system_services::batteries::read(&system, &session).await
        },
        Msg::Batteries,
    )
}

/// Reads how sound goes to each headset (lot PH-04c); nothing when `pactl` does not answer.
pub fn read_links(pactl: system_services::audio::Pactl) -> Task<Msg> {
    Task::perform(
        async move {
            pactl.bluetooth_links().unwrap_or_else(|problem| {
                tracing::debug!(%problem, "the headsets' links not read");
                Vec::new()
            })
        },
        Msg::Links,
    )
}

/// What BlueZ, the earbuds' service and the batteries' sources announce, while the page is
/// open; nothing without a bus.
pub fn changes() -> BoxStream<'static, Msg> {
    stream::select(
        stream::select(bluez_changes(), earbuds_changes()),
        batteries_changes(),
    )
    .boxed()
}

fn batteries_changes() -> BoxStream<'static, Msg> {
    stream::once(async {
        let (Ok(system), Ok(session)) = (bus().await, session().await) else {
            return None;
        };
        system_services::batteries::changes(&system, &session)
            .await
            .ok()
    })
    .flat_map(|changes| changes.unwrap_or_else(|| stream::empty().boxed()))
    .map(|()| Msg::BatteriesChanged)
    .boxed()
}

fn earbuds_changes() -> BoxStream<'static, Msg> {
    stream::once(async {
        match session().await {
            Ok(bus) => earbuds::bus::changes(&bus).await.ok(),
            Err(_) => None,
        }
    })
    .flat_map(|changes| changes.unwrap_or_else(|| stream::empty().boxed()))
    .map(|()| Msg::EarbudsChanged)
    .boxed()
}

fn bluez_changes() -> BoxStream<'static, Msg> {
    stream::once(async {
        match bus().await.map_err(Problem::from) {
            Ok(bus) => match bluetooth::changes(&bus).await {
                Ok(changes) => changes.map(|()| Msg::Changed).boxed(),
                Err(problem) => {
                    tracing::warn!(%problem, "the Bluetooth page will not follow BlueZ");
                    stream::empty().boxed()
                }
            },
            Err(problem) => {
                tracing::warn!(%problem, "no system bus for Bluetooth");
                stream::empty().boxed()
            }
        }
    })
    .flatten()
    .boxed()
}

/// What the page says when an action on `device` (none for the switch or the scan) failed
/// with `problem` (lot Q-284): why, with the device's name.
pub fn failure(problem: &Problem, device: Option<&Device>) -> String {
    let trouble = bluetooth::trouble(problem);
    let key = match trouble {
        Trouble::NotAllowed => return t::BLUETOOTH_REFUSED.get().to_owned(),
        Trouble::ServiceDown => return t::BLUETOOTH_FAILED.get().to_owned(),
        Trouble::NotReady => return t::BT_NOT_READY.get().to_owned(),
        Trouble::InProgress => return t::BT_IN_PROGRESS.get().to_owned(),
        Trouble::NoAnswer => match device {
            Some(d) if d.paired => t::BT_NO_ANSWER,
            Some(d) if d.apple && d.kind.is_audio() => t::BT_NO_ANSWER_APPLE,
            Some(d) if d.kind.is_audio() => t::BT_NO_ANSWER_AUDIO,
            _ => t::BT_NO_ANSWER_PAIRING,
        },
        Trouble::Rejected => t::BT_REJECTED,
        Trouble::Canceled => t::BT_CANCELED,
        Trouble::Unavailable => t::BT_UNAVAILABLE,
        Trouble::KeyMissing => t::BT_KEY_MISSING,
        Trouble::Gone => t::BT_GONE,
        Trouble::Other => t::BT_OTHER,
    };
    let name = device.map_or("", |d| d.name.as_str());
    if name.is_empty() {
        // An action without a device (the switch, the scan).
        return t::BT_OTHER_PLAIN.get().to_owned();
    }
    t::bluetooth_trouble(key, name)
}

impl State {
    fn ready(&self) -> Option<&Bluetooth> {
        match &self.read {
            Read::Ready(read) => Some(read),
            _ => None,
        }
    }

    pub fn device(&self, path: &str) -> Option<&bluetooth::Device> {
        self.ready()?.devices.iter().find(|d| d.path == path)
    }

    /// The earbuds at `path`, when the service talks to them.
    pub fn earbuds(&self, path: &str) -> Option<&earbuds::State> {
        self.earbuds
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, state)| state)
    }

    /// AirPods' own settings at `path`, those known (lot PH-04d).
    pub fn settings(&self, path: &str) -> Option<&earbuds::Settings> {
        self.settings
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, settings)| settings)
    }

    /// The page opens: it is read, and the scan starts once the adapter is on.
    /// After a message, at `now`: the two cards list the devices read. Nothing is listed while
    /// Bluetooth is off or not read, so that the list shown next is there whole.
    pub fn sync_rows(&mut self, now: Duration) {
        let Some(read) = self.ready().filter(|read| read.powered) else {
            self.mine = Rows::new();
            self.around = Rows::new();
            return;
        };
        let card = |paired: bool| -> Vec<(String, Device)> {
            let devices = read.devices.iter().filter(|d| d.paired == paired);
            devices.map(|d| (d.path.clone(), d.clone())).collect()
        };
        let (mine, around) = (card(true), card(false));
        self.mine.sync(mine, now);
        self.around.sync(around, now);
    }

    /// A device is on its way in or out: frames are needed.
    pub fn rows_moving(&self, now: Duration) -> bool {
        self.mine.moving(now) || self.around.moving(now)
    }

    /// A frame: the devices in place, or gone, are forgotten.
    pub fn tick_rows(&mut self, now: Duration) {
        self.mine.tick(now);
        self.around.tick(now);
    }

    pub fn open(&mut self) -> Task<Msg> {
        self.failure = None;
        self.mode_failed = None;
        self.setting_failed = None;
        Task::batch([
            read(),
            read_earbuds(),
            read_settings(),
            read_batteries(),
            read_links(self.pactl.clone()),
        ])
    }

    /// The earbuds read: a mode asked is forgotten once the earbuds confirm it, report
    /// another, or go.
    fn earbuds_read(&mut self, entries: Vec<earbuds::bus::Entry>) {
        self.earbuds = entries
            .into_iter()
            .map(|entry| {
                let state = entry.state();
                (entry.device, state)
            })
            .collect();
        let settled = self.asking.as_ref().is_some_and(|(path, mode)| {
            self.earbuds(path)
                .is_none_or(|state| state.mode == Some(*mode))
        });
        if settled {
            self.asking = None;
        }
    }

    /// A mode chosen: shown at once, asked of the service; one at a time.
    fn choose_mode(&mut self, path: String, mode: sherlock_ui::earbuds::Mode) -> Task<Msg> {
        let Some(mode) = earbuds::Mode::from_id(mode.id()) else {
            return Task::none();
        };
        // One change at a time; the current mode is not asked again.
        let current = self.earbuds(&path).and_then(|state| state.mode);
        if self.asking.is_some() || current == Some(mode) {
            return Task::none();
        }
        self.mode_failed = None;
        self.asking = Some((path.clone(), mode));
        Task::perform(
            async move {
                let asked = async {
                    let bus = session().await?;
                    earbuds::bus::set_mode(&bus, &path, mode).await
                };
                let result = asked.await.map_err(|e| e.to_string());
                (path, result)
            },
            |(path, result)| Msg::ModeAsked(path, result),
        )
    }

    /// A setting chosen (lot PH-04d): shown at once and asked of the service; what the earbuds
    /// cannot take (`earbuds::bus::asked`: fewer than two modes for the long press…) is not.
    fn choose_setting(&mut self, path: String, key: &'static str, value: u32) -> Task<Msg> {
        let current = self.settings(&path).copied().unwrap_or_default();
        let offered = self
            .earbuds(&path)
            .map(|state| state.modes.clone())
            .unwrap_or_default();
        let Some(setting) = earbuds::bus::asked(key, value, &current, &offered) else {
            return Task::none();
        };
        let mut shown = current;
        if !shown.apply(setting) {
            return Task::none();
        }
        match self.settings.iter_mut().find(|(p, _)| *p == path) {
            Some((_, settings)) => *settings = shown,
            None => self.settings.push((path.clone(), shown)),
        }
        self.setting_failed = None;
        Task::perform(
            async move {
                let asked = async {
                    let bus = session().await?;
                    earbuds::bus::set_setting(&bus, &path, key, value).await
                };
                let result = asked.await.map_err(|e| e.to_string());
                (path, result)
            },
            |(path, result)| Msg::SettingAsked(path, result),
        )
    }

    /// The page is left: the scan stops, a pairing is cancelled, what was typed goes.
    pub fn close(&mut self) -> Task<Msg> {
        self.forgetting = None;
        self.renaming = None;
        if let Some(handle) = self.pairing.take() {
            handle.abort();
        }
        if let Some((_, reply)) = self.asked.take() {
            reply.send(false);
        }
        self.busy = None;
        match self.scanning.take() {
            Some(adapter) => scan_task(adapter, false),
            None => Task::none(),
        }
    }

    /// A scan while the page is open and the adapter on.
    fn scan(&mut self) -> Task<Msg> {
        let Some(read) = self.ready() else {
            return Task::none();
        };
        if !read.powered || self.scanning.is_some() {
            return Task::none();
        }
        let adapter = read.adapter.clone();
        self.scanning = Some(adapter.clone());
        scan_task(adapter, true)
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Read(read) => {
                self.read = match read {
                    Ok(read) => Read::Ready(read),
                    Err(problem) => {
                        tracing::warn!(%problem, "no Bluetooth");
                        Read::Unavailable
                    }
                };
                if self.ready().is_some_and(|r| !r.powered) {
                    self.scanning = None;
                }
                return self.scan();
            }
            Msg::Changed => return read(),
            Msg::Power(on) => {
                if let Some(read) = self.ready() {
                    let adapter = read.adapter.clone();
                    return act(
                        move |bus| async move { bluetooth::power(&bus, &adapter, on).await },
                    );
                }
            }
            Msg::Device(path) => return self.device_clicked(path),
            Msg::Pairing(event) => return self.pairing(event),
            Msg::Done(done) => {
                let busy = self.busy.take();
                match done {
                    Ok(()) => self.failure = None,
                    Err(problem) => {
                        tracing::warn!(%problem, "a Bluetooth action failed");
                        let device = busy.as_deref().and_then(|path| self.device(path));
                        self.failure = Some(failure(&problem, device));
                    }
                }
                return read();
            }
            Msg::Scanned(Ok(())) => {}
            Msg::Scanned(Err(problem)) => {
                tracing::warn!(%problem, "the Bluetooth scan did not start or stop");
            }
            Msg::Answer(yes) => {
                if let Some((_, reply)) = self.asked.take() {
                    reply.send(yes);
                }
            }
            Msg::Forget(path) => {
                self.renaming = None;
                self.forgetting = Some(path);
            }
            Msg::ConfirmForget(yes) => {
                let path = self.forgetting.take();
                let adapter = self.ready().map(|r| r.adapter.clone());
                if let (true, Some(path), Some(adapter)) = (yes, path, adapter) {
                    return act(move |bus| async move {
                        bluetooth::forget(&bus, &adapter, &path).await
                    });
                }
            }
            Msg::Rename(path) => {
                self.forgetting = None;
                let name = self
                    .device(&path)
                    .map(|d| d.name.clone())
                    .unwrap_or_default();
                self.renaming = Some((path, name));
            }
            Msg::Name(typed) => {
                if let Some((_, name)) = &mut self.renaming {
                    *name = typed.chars().take(bluetooth::MAX_ALIAS_CHARS).collect();
                }
            }
            Msg::EarbudsChanged => return Task::batch([read_earbuds(), read_settings()]),
            Msg::BatteriesChanged => return read_batteries(),
            Msg::Batteries(devices) => self.batteries = devices,
            Msg::LinksChanged => return read_links(self.pactl.clone()),
            Msg::Links(links) => self.links = links,
            Msg::Earbuds(entries) => self.earbuds_read(entries),
            Msg::Mode(path, mode) => return self.choose_mode(path, mode),
            Msg::ModeAsked(_, Ok(())) => {}
            Msg::ModeAsked(path, Err(error)) => {
                tracing::warn!(%error, "the listening mode not asked");
                self.asking = None;
                self.mode_failed = Some(path);
            }
            Msg::Settings(settings) => self.settings = settings,
            Msg::Setting(path, key, value) => return self.choose_setting(path, key, value),
            Msg::SettingAsked(_, Ok(())) => {}
            Msg::SettingAsked(path, Err(error)) => {
                tracing::warn!(%error, "the earbuds' setting not asked");
                self.setting_failed = Some(path);
                // What the earbuds really have comes back.
                return read_settings();
            }
            Msg::ConfirmRename(yes) => {
                if let (true, Some((path, name))) = (yes, self.renaming.take()) {
                    return act(
                        move |bus| async move { bluetooth::rename(&bus, &path, &name).await },
                    );
                }
                self.renaming = None;
            }
        }
        Task::none()
    }

    /// A paired device connects or disconnects; another pairs, the agent asking the user.
    fn device_clicked(&mut self, path: String) -> Task<Msg> {
        if self.busy.is_some() {
            return Task::none();
        }
        let Some(device) = self.device(&path).cloned() else {
            return Task::none();
        };
        self.busy = Some(path.clone());
        if device.paired {
            return act(move |bus| async move {
                if device.connected {
                    bluetooth::disconnect(&bus, &path).await
                } else {
                    bluetooth::connect(&bus, &path).await
                }
            });
        }
        let pairing = stream::once(action_bus())
            .flat_map(move |bus| match bus {
                Ok(bus) => bluetooth::pair(bus, path.clone()),
                Err(error) => stream::iter([Pairing::Done(Err(Problem::from(error)))]).boxed(),
            })
            .boxed();
        let (task, handle) = Task::run(pairing, Msg::Pairing).abortable();
        self.pairing = Some(handle);
        task
    }

    fn pairing(&mut self, event: Pairing) -> Task<Msg> {
        match event {
            Pairing::Ask(asked, reply) => {
                self.asked = Some((asked, reply));
                Task::none()
            }
            Pairing::Canceled => {
                self.asked = None;
                Task::none()
            }
            Pairing::Done(done) => {
                self.asked = None;
                self.pairing = None;
                self.update(Msg::Done(done))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use system_services::bluetooth::{Device, Kind};

    fn ready() -> State {
        let device = |path: &str, name: &str, paired, connected| Device {
            path: path.to_owned(),
            name: name.to_owned(),
            kind: Kind::Headset,
            paired,
            connected,
            battery: Some(80),
            apple: false,
        };
        State {
            read: Read::Ready(Bluetooth {
                adapter: String::from("/org/bluez/hci0"),
                powered: true,
                connected: 1,
                devices: vec![
                    device("/dev/1", "Casque", true, true),
                    device("/dev/2", "Enceinte", false, false),
                ],
                beacons: Default::default(),
            }),
            ..State::default()
        }
    }

    /// The page's own scan failing (BlueZ busy with another client's discovery) is never shown:
    /// the user did not ask for it.
    #[test]
    fn a_scan_that_fails_says_nothing_under_the_switch() {
        let mut state = ready();
        let busy =
            Problem::Failed("org.bluez.Error.InProgress: Operation already in progress".into());
        let _ = state.update(Msg::Scanned(Err(busy)));
        assert_eq!(state.failure, None);
    }

    /// Lot Q-284: a failure says why, with the device's name; AirPods are named only for a
    /// device of Apple's; a dead BlueZ is the only « service ne répond pas ».
    #[test]
    fn a_failure_says_why() {
        let headset = |apple| Device {
            path: String::from("/dev/9"),
            name: String::from("AirPods Pro"),
            kind: Kind::Headset,
            paired: false,
            connected: false,
            battery: None,
            apple,
        };
        let failed = |text: &str| Problem::Failed(text.to_owned());
        let page_timeout = failed("org.bluez.Error.ConnectionAttemptFailed: Page Timeout");
        let apple = failure(&page_timeout, Some(&headset(true)));
        assert_eq!(
            apple,
            t::bluetooth_trouble(t::BT_NO_ANSWER_APPLE, "AirPods Pro")
        );
        assert!(apple.contains("AirPods Pro"), "{apple}");
        let other = failure(&page_timeout, Some(&headset(false)));
        assert_eq!(
            other,
            t::bluetooth_trouble(t::BT_NO_ANSWER_AUDIO, "AirPods Pro")
        );
        let paired = Device {
            paired: true,
            ..headset(true)
        };
        let reconnect = failure(&page_timeout, Some(&paired));
        assert_eq!(
            reconnect,
            t::bluetooth_trouble(t::BT_NO_ANSWER, "AirPods Pro")
        );
        for (text, key) in [
            (
                "org.bluez.Error.AuthenticationFailed: Authentication Failed",
                t::BT_REJECTED,
            ),
            (
                "org.bluez.Error.Failed: br-connection-profile-unavailable",
                t::BT_UNAVAILABLE,
            ),
            (
                "org.bluez.Error.Failed: br-connection-key-missing",
                t::BT_KEY_MISSING,
            ),
        ] {
            let said = failure(&failed(text), Some(&headset(false)));
            assert_eq!(said, t::bluetooth_trouble(key, "AirPods Pro"), "{text}");
        }
        let busy = failure(&failed("org.bluez.Error.InProgress: In Progress"), None);
        assert_eq!(busy, t::BT_IN_PROGRESS.get());
        let gone = Problem::Absent(String::from(
            "org.freedesktop.DBus.Error.ServiceUnknown: The name org.bluez was not provided",
        ));
        assert_eq!(
            failure(&gone, Some(&headset(true))),
            t::BLUETOOTH_FAILED.get()
        );
        let polkit = Problem::Refused(String::from("polkit"));
        assert_eq!(failure(&polkit, None), t::BLUETOOTH_REFUSED.get());
        // Every text exists: none is its own key.
        for key in [
            t::BT_NO_ANSWER,
            t::BT_NO_ANSWER_PAIRING,
            t::BT_NO_ANSWER_AUDIO,
            t::BT_NO_ANSWER_APPLE,
            t::BT_REJECTED,
            t::BT_CANCELED,
            t::BT_UNAVAILABLE,
            t::BT_KEY_MISSING,
            t::BT_GONE,
            t::BT_OTHER,
        ] {
            assert_ne!(t::bluetooth_trouble(key, "X"), key.key());
        }
    }

    /// Lot PH-04d: a setting chosen shows at once; the long press keeps two modes at least,
    /// among those offered; a refusal says so on the device.
    #[test]
    fn a_setting_chosen_shows_at_once_within_bounds() {
        use earbuds::bus::keys;
        use earbuds::{Mode, ModeSet, Settings, Step};
        let mut state = ready();
        let mut airpods = earbuds::State::default();
        airpods.confirm_mode(
            Mode::Transparency,
            &[Mode::Off, Mode::NoiseCancellation, Mode::Transparency],
        );
        state.earbuds = vec![(String::from("/dev/1"), airpods)];
        state.settings = vec![(
            String::from("/dev/1"),
            Settings {
                ear_detection: Some(true),
                long_press: ModeSet::from_bits(0x06),
                ..Settings::default()
            },
        )];
        let settings = |state: &State| state.settings("/dev/1").copied().unwrap_or_default();
        let _ = state.update(Msg::Setting(String::from("/dev/1"), keys::EAR_DETECTION, 0));
        assert_eq!(settings(&state).ear_detection, Some(false));
        let _ = state.update(Msg::Setting(String::from("/dev/1"), keys::PRESS_SPEED, 2));
        assert_eq!(settings(&state).press_speed, Some(Step::Most));
        // One mode only, a mode not offered: nothing changes.
        let _ = state.update(Msg::Setting(
            String::from("/dev/1"),
            keys::LONG_PRESS_MODES,
            0x02,
        ));
        let _ = state.update(Msg::Setting(
            String::from("/dev/1"),
            keys::LONG_PRESS_MODES,
            0x0E,
        ));
        assert_eq!(settings(&state).long_press, ModeSet::from_bits(0x06));
        let _ = state.update(Msg::Setting(
            String::from("/dev/1"),
            keys::LONG_PRESS_MODES,
            0x07,
        ));
        assert_eq!(settings(&state).long_press, ModeSet::from_bits(0x07));
        let _ = state.update(Msg::SettingAsked(
            String::from("/dev/1"),
            Err(String::from("refused")),
        ));
        assert_eq!(state.setting_failed.as_deref(), Some("/dev/1"));
    }

    #[test]
    fn one_device_at_a_time_and_a_name_bounded() {
        let mut state = ready();
        let _ = state.update(Msg::Device(String::from("/dev/1")));
        assert_eq!(state.busy.as_deref(), Some("/dev/1"));
        // Another click waits for the first to end.
        let _ = state.update(Msg::Device(String::from("/dev/2")));
        assert_eq!(state.busy.as_deref(), Some("/dev/1"));
        let refused = Err(Problem::Refused(String::from("polkit")));
        let _ = state.update(Msg::Done(refused));
        assert!(state.busy.is_none() && state.failure.is_some());
        let _ = state.update(Msg::Rename(String::from("/dev/1")));
        assert_eq!(
            state.renaming.as_ref().map(|(_, n)| n.as_str()),
            Some("Casque")
        );
        let _ = state.update(Msg::Name("x".repeat(200)));
        let length = state.renaming.as_ref().map(|(_, n)| n.chars().count());
        assert_eq!(length, Some(bluetooth::MAX_ALIAS_CHARS));
        let _ = state.update(Msg::ConfirmRename(false));
        assert!(state.renaming.is_none());
        let _ = state.update(Msg::Forget(String::from("/dev/1")));
        let _ = state.update(Msg::ConfirmForget(false));
        assert!(state.forgetting.is_none());
        // Leaving the page cancels what was under way.
        state.scanning = Some(String::from("/org/bluez/hci0"));
        let _ = state.close();
        assert!(state.scanning.is_none() && state.busy.is_none());
    }
}
