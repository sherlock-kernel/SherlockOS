//! Control Room's view of Phone Link (lot PL-08, ADR 0078), on the « Téléphone » page: the
//! paired phones, read from BlueZ without a scan while the page is open, and what
//! `sherlockos-phone` says on the session bus (`org.sherlockos.Phone1`): the phone, its link,
//! the state of each part, the iPhone's applications seen. The page asks the service for
//! « Tout effacer » and nothing else; the setting itself is `phone.conf`, written as every other
//! file (`settings_files::File::Phone`). See `docs/phone.md`.

use std::collections::HashMap;
use std::time::Duration;

use desktop_config::phone::Address;
use iced::Task;
use iced::futures::stream::{self, BoxStream};
use iced::futures::{Stream, StreamExt};
use sherlock_ui::i18n::Tr;
use sherlock_ui::phone_settings as texts;
use system_services::Problem;
use system_services::bluetooth::{Bluetooth, Device};
use zbus::zvariant::OwnedValue;

pub use crate::dynamic_lock::Phone;

/// The service on the session bus.
pub const NAME: &str = "org.sherlockos.Phone";
pub const PATH: &str = "/org/sherlockos/Phone";
pub const INTERFACE: &str = "org.sherlockos.Phone1";

/// « Téléphone », the application (lot PL-07).
pub const APP_PROGRAM: &str = "sherlockos-phone-app";

/// How often the service's state is read again while the page is open.
const STATE_EVERY: Duration = Duration::from_secs(2);
/// Longest wait for a call.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The most applications listed, as the service keeps them.
const APPS_MAX: usize = 256;

/// The state of a part, as `Phone1` says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    /// Its switch is off.
    Off,
    /// On, the phone not there yet.
    #[default]
    Waiting,
    /// A pairing the user confirms (notifications).
    Pairing,
    On,
    /// The computer cannot (no adapter, no telephony service).
    Unavailable,
    /// The phone said no (contacts: « Synchroniser les contacts » off on the iPhone).
    Refused,
    /// Notifications: the iPhone bonded over classic Bluetooth only, which ANCS does not use.
    Classic,
    /// Notifications: linked over LE, the iPhone's « Partager les notifications système » awaited.
    Allow,
}

impl State {
    pub fn from_key(key: &str) -> Self {
        match key {
            "off" => Self::Off,
            "pairing" => Self::Pairing,
            "on" => Self::On,
            "unavailable" => Self::Unavailable,
            "refused" => Self::Refused,
            "classic" => Self::Classic,
            "allow" => Self::Allow,
            _ => Self::Waiting,
        }
    }
}

/// A part of Phone Link, with its switch in `phone.conf`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Notifications,
    Messages,
    Calls,
    Contacts,
}

impl Part {
    /// In the page's order.
    pub const ALL: [Self; 4] = [
        Self::Notifications,
        Self::Messages,
        Self::Calls,
        Self::Contacts,
    ];

    /// Its switch.
    pub fn on(self, config: &desktop_config::phone::Config) -> bool {
        match self {
            Self::Notifications => config.notifications,
            Self::Messages => config.messages,
            Self::Calls => config.calls,
            Self::Contacts => config.contacts,
        }
    }

    pub fn set(self, config: &mut desktop_config::phone::Config, on: bool) {
        match self {
            Self::Notifications => config.notifications = on,
            Self::Messages => config.messages = on,
            Self::Calls => config.calls = on,
            Self::Contacts => config.contacts = on,
        }
    }

    /// Its state in `read`.
    pub fn state(self, read: &Read) -> State {
        match self {
            Self::Notifications => read.notifications,
            Self::Messages => read.messages,
            Self::Calls => read.calls,
            Self::Contacts => read.contacts,
        }
    }

    /// Its state said in words: what it does, what is missing, what to do.
    pub fn said(self, read: &Read) -> String {
        let words = |tr: Tr| tr.get().to_owned();
        match (self, self.state(read)) {
            (_, State::Off) => words(texts::STATE_OFF),
            (_, State::Waiting) => words(texts::STATE_WAITING),
            (_, State::Pairing) => words(texts::STATE_PAIRING),
            (Self::Contacts, State::On) => texts::contacts_on(read.contacts_count),
            (_, State::On) => words(texts::STATE_ON),
            (Self::Calls, State::Unavailable) => words(texts::STATE_CALLS_UNAVAILABLE),
            (_, State::Unavailable) => words(texts::STATE_UNAVAILABLE),
            (Self::Contacts, State::Refused) => words(texts::STATE_CONTACTS_REFUSED),
            (_, State::Refused) => words(texts::STATE_REFUSED),
            (_, State::Classic) => words(texts::STATE_CLASSIC),
            (_, State::Allow) => words(texts::STATE_ALLOW),
        }
    }
}

/// What the service says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// The phone's name and address, empty without a phone.
    pub phone: String,
    pub address: String,
    pub connected: bool,
    pub notifications: State,
    pub messages: State,
    pub calls: State,
    pub contacts: State,
    pub contacts_count: u32,
    /// The iPhone's applications seen: bundle identifier and name.
    pub apps: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Phones(Result<Bluetooth, Problem>),
    /// The service read; `None` when it does not run.
    Read(Option<Box<Read>>),
    /// BlueZ announced a change.
    Changed,
    /// The time to read the service again came.
    Tick,
    /// « Tout effacer » pressed: the question; « Effacer » or « Annuler »; the call ended.
    AskClear,
    ConfirmClear(bool),
    Cleared(bool),
    /// « Ouvrir Téléphone ».
    OpenApp,
    /// « iPhone » or « Android » chosen at the top of the page (lot AN-05).
    Branch(Branch),
    /// The Android phones (lot AN-05).
    Android(crate::android::Msg),
}

/// The kind of phone the page sets up: Phone Link's iPhone or an Android phone (ADR 0079:
/// one page, two branches).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    IPhone,
    Android,
}

/// What the page knows.
#[derive(Debug, Clone)]
pub struct PhoneLink {
    /// The paired phones, `None` until read or without BlueZ.
    pub phones: Option<Vec<Device>>,
    /// The service's state; `None` when it does not answer.
    pub read: Option<Read>,
    /// The service was asked at least once.
    pub asked: bool,
    /// « Tout effacer » asks for a confirmation.
    pub clearing: bool,
    /// « Tout effacer » done, said until the page is left.
    pub cleared: bool,
    /// A private bus instead of the session bus (the tests').
    pub bus: Option<String>,
    /// The name the iPhone lists this computer by: its host name, which BlueZ gives the adapter.
    pub computer: String,
    /// The branch the user chose; `None` follows the phones there (`branch`).
    pub chosen_branch: Option<Branch>,
    /// The Android phones, from `sherlockos-android`.
    pub android: crate::android::Android,
}

impl Default for PhoneLink {
    fn default() -> Self {
        Self {
            phones: None,
            read: None,
            asked: false,
            clearing: false,
            cleared: false,
            bus: None,
            chosen_branch: None,
            android: crate::android::Android::default(),
            computer: std::fs::read_to_string("/proc/sys/kernel/hostname")
                .map(|name| name.trim().to_owned())
                .unwrap_or_default(),
        }
    }
}

impl PhoneLink {
    /// The menu's phones: the paired ones, as on « Verrouillage ».
    pub fn choices(&self) -> Vec<Phone> {
        self.phones
            .iter()
            .flatten()
            .filter_map(|d| {
                Some(Phone {
                    address: Address::of_path(&d.path)?,
                    name: d.name.clone(),
                })
            })
            .collect()
    }

    /// The phone Phone Link follows: the one chosen, else the one the service took (the first
    /// paired phone), else the first paired phone.
    pub fn chosen(&self, config: &desktop_config::phone::Config) -> Option<Phone> {
        let choices = self.choices();
        let service = self
            .read
            .as_ref()
            .and_then(|r| r.address.parse::<Address>().ok());
        let address = config
            .phone
            .or(service)
            .or_else(|| choices.first().map(|p| p.address))?;
        let name = choices
            .iter()
            .find(|p| p.address == address)
            .map(|p| p.name.clone())
            .or_else(|| {
                self.read
                    .as_ref()
                    .filter(|r| r.address.parse::<Address>().ok() == Some(address))
                    .map(|r| r.phone.clone())
            })
            .unwrap_or_else(|| address.to_string());
        Some(Phone { address, name })
    }

    /// The branch shown: the one chosen, else Android once an Android phone is paired and no
    /// iPhone is, else the iPhone's.
    pub fn branch(&self, config: &desktop_config::phone::Config) -> Branch {
        if let Some(branch) = self.chosen_branch {
            return branch;
        }
        let iphone = config.phone.is_some() || self.linked() || !self.choices().is_empty();
        match self.android.has_paired() && !iphone {
            true => Branch::Android,
            false => Branch::IPhone,
        }
    }

    /// The link is up: the service is connected to the phone.
    pub fn linked(&self) -> bool {
        self.read.as_ref().is_some_and(|r| r.connected)
    }

    /// The applications listed: every one the service saw, and those muted in `phone.conf`
    /// that it has not seen yet (so that they can be unmuted), by name.
    pub fn apps(&self, config: &desktop_config::phone::Config) -> Vec<(String, String)> {
        let mut apps: Vec<(String, String)> = self
            .read
            .iter()
            .flat_map(|r| r.apps.iter().cloned())
            .filter(|(id, _)| desktop_config::phone::app_id(id).is_some())
            .collect();
        for id in &config.muted {
            if !apps.iter().any(|(seen, _)| seen == id) {
                apps.push((id.clone(), id.clone()));
            }
        }
        apps.sort_by_key(|(id, name)| (name.to_lowercase(), id.clone()));
        apps.dedup_by(|a, b| a.0 == b.0);
        apps.truncate(APPS_MAX);
        apps
    }

    /// The page opens: the phones and the service are read.
    pub fn open(&mut self) -> Task<Msg> {
        self.clearing = false;
        self.cleared = false;
        // The tests' private bus is the Android service's too.
        if self.bus.is_some() {
            self.android.bus.clone_from(&self.bus);
        }
        let android = self.android.open().map(Msg::Android);
        Task::batch([read_phones(), self.read_service(), android])
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Phones(Ok(read)) => self.phones = Some(crate::dynamic_lock::phones(&read)),
            Msg::Phones(Err(problem)) => {
                tracing::debug!(%problem, "no Bluetooth for Phone Link");
                self.phones = None;
            }
            Msg::Read(read) => {
                self.asked = true;
                self.read = read.map(|r| *r);
            }
            Msg::Changed => return read_phones(),
            Msg::Tick => {
                let android = self.android.read_service().map(Msg::Android);
                return Task::batch([self.read_service(), android]);
            }
            Msg::Branch(branch) => self.chosen_branch = Some(branch),
            Msg::Android(message) => return self.android.update(message).map(Msg::Android),
            Msg::AskClear => {
                self.clearing = true;
                self.cleared = false;
            }
            Msg::ConfirmClear(false) => self.clearing = false,
            Msg::ConfirmClear(true) => {
                self.clearing = false;
                let bus = self.bus.clone();
                return Task::perform(clear_all(bus), Msg::Cleared);
            }
            Msg::Cleared(done) => {
                self.cleared = done;
                return self.read_service();
            }
            Msg::OpenApp => open_app(),
        }
        Task::none()
    }

    fn read_service(&self) -> Task<Msg> {
        let bus = self.bus.clone();
        Task::perform(read(bus), |read| Msg::Read(read.map(Box::new)))
    }
}

fn read_phones() -> Task<Msg> {
    crate::bluetooth::read().map(|message| match message {
        crate::bluetooth::Msg::Read(read) => Msg::Phones(read),
        _ => Msg::Changed,
    })
}

/// The session bus, or the tests' private one, with the time limit.
async fn bus(address: Option<&str>) -> zbus::Result<zbus::Connection> {
    let builder = match address {
        Some(address) => zbus::connection::Builder::address(address)?,
        None => zbus::connection::Builder::session()?,
    };
    builder.method_timeout(TIMEOUT).build().await
}

/// The service's properties and applications. Started by the bus when it does not run yet
/// (`session/org.sherlockos.Phone.service`): a session older than the update that brought it.
pub async fn read(address: Option<String>) -> Option<Read> {
    let bus = bus(address.as_deref()).await.ok()?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await.ok()?;
    let name = zbus::names::BusName::try_from(NAME).ok()?;
    if let Ok(known) = zbus::names::WellKnownName::try_from(NAME) {
        let _ = dbus.start_service_by_name(known, 0).await;
    }
    if !dbus.name_has_owner(name).await.ok()? {
        return None;
    }
    let reply = bus
        .call_method(
            Some(NAME),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(INTERFACE,),
        )
        .await
        .ok()?;
    let all: HashMap<String, OwnedValue> = reply.body().deserialize().ok()?;
    let text = |key: &str| {
        all.get(key)
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default()
    };
    let state = |key: &str| State::from_key(&text(key));
    let apps = match bus
        .call_method(Some(NAME), PATH, Some(INTERFACE), "Apps", &())
        .await
    {
        Ok(reply) => reply.body().deserialize().unwrap_or_default(),
        Err(error) => {
            tracing::debug!(%error, "the iPhone's applications not read");
            Vec::new()
        }
    };
    Some(Read {
        phone: text("Phone"),
        address: text("Address"),
        connected: all
            .get("Connected")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(false),
        notifications: state("Notifications"),
        messages: state("Messages"),
        calls: state("Calls"),
        contacts: state("Contacts"),
        contacts_count: all
            .get("ContactsCount")
            .and_then(|v| u32::try_from(v.clone()).ok())
            .unwrap_or(0),
        apps,
    })
}

/// `ClearAll()`; a failure is logged, and the page does not say it is done.
async fn clear_all(address: Option<String>) -> bool {
    let called = async {
        let bus = bus(address.as_deref()).await?;
        bus.call_method(Some(NAME), PATH, Some(INTERFACE), "ClearAll", &())
            .await?;
        zbus::Result::Ok(())
    };
    match called.await {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, "Phone Link's « Tout effacer »");
            false
        }
    }
}

/// « Téléphone », started beside the session's programs as the service starts it.
fn open_app() {
    let program = std::env::var_os("SHERLOCKOS_BIN")
        .map(|dir| std::path::Path::new(&dir).join(APP_PROGRAM))
        .filter(|path| path.is_file())
        .map_or_else(|| APP_PROGRAM.into(), std::path::PathBuf::into_os_string);
    crate::about::launch(program, Vec::new());
}

/// While the page is open: BlueZ's changes, and a tick for the service's state.
pub fn follow() -> BoxStream<'static, Msg> {
    let changes = crate::bluetooth::changes().map(|_| Msg::Changed);
    stream::select(changes, ticks().map(|()| Msg::Tick)).boxed()
}

/// A tick every `STATE_EVERY`, from a thread that stops once nobody listens.
fn ticks() -> impl Stream<Item = ()> {
    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("phone-link-ticks".into())
        .spawn(move || {
            while !sender.is_closed() {
                std::thread::sleep(STATE_EVERY);
                if sender.unbounded_send(()).is_err() {
                    return;
                }
            }
        });
    if let Err(error) = started {
        tracing::warn!(%error, "Phone Link's state will not be read again");
    }
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;
    use desktop_config::phone::Config;

    fn device(path: &str, name: &str) -> Device {
        Device {
            path: path.to_owned(),
            name: name.to_owned(),
            kind: system_services::bluetooth::Kind::Phone,
            paired: true,
            connected: false,
            battery: None,
            apple: true,
        }
    }

    #[test]
    fn the_phone_followed_is_the_one_chosen_else_the_service_s_else_the_first() {
        let mut link = PhoneLink {
            phones: Some(vec![
                device("/org/bluez/hci0/dev_A4_C3_F0_12_34_56", "iPhone de Camille"),
                device("/org/bluez/hci0/dev_A4_C3_F0_65_43_21", "Ancien iPhone"),
            ]),
            ..PhoneLink::default()
        };
        let mut config = Config::default();
        assert_eq!(
            link.chosen(&config).map(|p| p.name).as_deref(),
            Some("iPhone de Camille")
        );
        link.read = Some(Read {
            phone: String::from("Ancien iPhone"),
            address: String::from("A4:C3:F0:65:43:21"),
            ..Read::default()
        });
        assert_eq!(
            link.chosen(&config).map(|p| p.name).as_deref(),
            Some("Ancien iPhone")
        );
        config.phone = "A4:C3:F0:12:34:56".parse().ok();
        assert_eq!(
            link.chosen(&config).map(|p| p.name).as_deref(),
            Some("iPhone de Camille")
        );
        // Chosen, no longer paired: still named by its address.
        link.phones = Some(Vec::new());
        link.read = None;
        assert_eq!(
            link.chosen(&config).map(|p| p.name).as_deref(),
            Some("A4:C3:F0:12:34:56")
        );
        assert!(PhoneLink::default().chosen(&Config::default()).is_none());
    }

    #[test]
    fn the_applications_are_those_seen_and_those_muted() {
        let link = PhoneLink {
            read: Some(Read {
                apps: vec![
                    (
                        String::from("com.burbn.instagram"),
                        String::from("Instagram"),
                    ),
                    (
                        String::from("com.apple.MobileSMS"),
                        String::from("Messages"),
                    ),
                    (String::from("bad id"), String::from("Mauvaise")),
                ],
                ..Read::default()
            }),
            ..PhoneLink::default()
        };
        let mut config = Config::default();
        config.set_muted("com.burbn.instagram", true);
        config.set_muted("net.whatsapp.WhatsApp", true);
        let ids: Vec<String> = link.apps(&config).into_iter().map(|(id, _)| id).collect();
        assert_eq!(
            ids,
            [
                "com.burbn.instagram",
                "com.apple.MobileSMS",
                "net.whatsapp.WhatsApp"
            ]
        );
    }

    #[test]
    fn each_state_is_said_in_words() {
        let read = Read {
            notifications: State::On,
            messages: State::Waiting,
            calls: State::Unavailable,
            contacts: State::Refused,
            ..Read::default()
        };
        assert_eq!(
            Part::Notifications.said(&read),
            texts::STATE_ON.get().to_owned()
        );
        assert_eq!(
            Part::Messages.said(&read),
            texts::STATE_WAITING.get().to_owned()
        );
        assert_eq!(
            Part::Calls.said(&read),
            texts::STATE_CALLS_UNAVAILABLE.get().to_owned()
        );
        assert_eq!(
            Part::Contacts.said(&read),
            texts::STATE_CONTACTS_REFUSED.get().to_owned()
        );
        let on = Read {
            contacts: State::On,
            contacts_count: 312,
            ..Read::default()
        };
        assert_eq!(Part::Contacts.said(&on), texts::contacts_on(312));
        for key in [
            "off",
            "waiting",
            "pairing",
            "on",
            "unavailable",
            "refused",
            "classic",
            "allow",
        ] {
            let state = State::from_key(key);
            assert!(key == "waiting" || state != State::Waiting, "{key}");
        }
    }
}
