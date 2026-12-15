//! Control Room's view of the dynamic lock (lot DL-04, ADR 0074), on the « Verrouillage » page:
//! the paired phones, read from BlueZ without a scan while the page is open, and the state of
//! `sherlockos-dynamic-lock` on the session bus. The setting itself is `dynamic-lock.conf`,
//! written as every other file (`settings_files::File::DynamicLock`).

use std::time::Duration;

use desktop_config::dynamic_lock::{Address, Sensitivity};
use iced::Task;
use iced::futures::channel::mpsc;
use iced::futures::stream::{self, BoxStream};
use iced::futures::{Stream, StreamExt};
use sherlock_ui::dynamic_lock as texts;
use sherlock_ui::i18n::Tr;
use system_services::Problem;
use system_services::bluetooth::{Bluetooth, Device, Kind};

/// How often the service's state is read again while the page is open.
const STATE_EVERY: Duration = Duration::from_secs(2);

const NAME: &str = "org.sherlockos.DynamicLock";
const PATH: &str = "/org/sherlockos/DynamicLock";
const INTERFACE: &str = "org.sherlockos.DynamicLock1";

/// What the page knows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// The paired phones, `None` until read or without BlueZ.
    pub phones: Option<Vec<Device>>,
    /// The service's state, by its name on the bus; `None` when it does not answer.
    pub service: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Phones(Result<Bluetooth, Problem>),
    Service(Option<String>),
    /// BlueZ announced a change, or the time to read the state again came.
    Changed,
    Tick,
}

/// A phone of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub address: Address,
    pub name: String,
}

impl std::fmt::Display for Phone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// A sensitivity of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level(pub Sensitivity);

impl std::fmt::Display for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(level(self.0).get())
    }
}

fn level(sensitivity: Sensitivity) -> Tr {
    match sensitivity {
        Sensitivity::Low => texts::LOW,
        Sensitivity::Medium => texts::MEDIUM,
        Sensitivity::High => texts::HIGH,
    }
}

/// The paired phones of `read`, as BlueZ names them.
pub fn phones(read: &Bluetooth) -> Vec<Device> {
    read.devices
        .iter()
        .filter(|d| d.paired && d.kind == Kind::Phone)
        .cloned()
        .collect()
}

impl State {
    /// The menu's phones.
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

    /// The phone at `address`, if paired.
    pub fn phone(&self, address: Address) -> Option<&Device> {
        self.phones
            .iter()
            .flatten()
            .find(|d| Address::of_path(&d.path) == Some(address))
    }

    /// The page opens: the phones and the state are read.
    pub fn open(&mut self) -> Task<Msg> {
        Task::batch([read_phones(), read_service()])
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Phones(Ok(read)) => self.phones = Some(phones(&read)),
            Msg::Phones(Err(problem)) => {
                tracing::debug!(%problem, "no Bluetooth for the dynamic lock");
                self.phones = None;
            }
            Msg::Service(state) => self.service = state,
            Msg::Changed => return read_phones(),
            Msg::Tick => return read_service(),
        }
        Task::none()
    }
}

fn read_phones() -> Task<Msg> {
    crate::bluetooth::read().map(|message| match message {
        crate::bluetooth::Msg::Read(read) => Msg::Phones(read),
        _ => Msg::Changed,
    })
}

fn read_service() -> Task<Msg> {
    Task::perform(
        async {
            let bus = zbus::Connection::session().await.ok()?;
            let proxy = zbus::Proxy::new(&bus, NAME, PATH, INTERFACE).await.ok()?;
            proxy.get_property::<String>("State").await.ok()
        },
        Msg::Service,
    )
}

/// While the page is open: BlueZ's changes, and a tick for the service's state.
pub fn follow() -> BoxStream<'static, Msg> {
    let changes = crate::bluetooth::changes().map(|_| Msg::Changed);
    stream::select(changes, ticks().map(|()| Msg::Tick)).boxed()
}

/// A tick every `STATE_EVERY`, from a thread that stops once nobody listens.
fn ticks() -> impl Stream<Item = ()> {
    let (sender, receiver) = mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("dynamic-lock-ticks".into())
        .spawn(move || {
            while !sender.is_closed() {
                std::thread::sleep(STATE_EVERY);
                if sender.unbounded_send(()).is_err() {
                    return;
                }
            }
        });
    if let Err(error) = started {
        tracing::warn!(%error, "the dynamic lock's state will not be read again");
    }
    receiver
}
