//! `org.sherlockos.Android1` at `/org/sherlockos/Android1` on the session bus (ADR 0079): what
//! Control Room and the « Téléphone » application read of the Android phones, and ask.
//!
//! - `Devices() -> a(ssssbs)`: each phone heard or paired: its id, its name, its type
//!   (`phone`, `tablet`…), its state (`nearby`, `requested`: we asked, `asked`: it asks,
//!   `paired`), whether it is linked now, and the eight characters while a pairing is under way.
//! - `Status() -> (bbss)`: the ports open, the network private (the computer visible), what
//!   stands in the way (empty, `keyring-missing`, `keyring-locked`, `port-busy`), the name the
//!   phones see.
//! - `Pair(id)`, `Accept(id)`, `Refuse(id)`, `Unpair(id)`; `Hello(address)`: a hello to an IPv4
//!   or IPv6 address the user typed, the phone there connects back.
//! - `Signals() -> a(ssy)`: each linked phone's mobile signal: its id, the network's kind
//!   (`LTE`, `5G`…, empty when unknown), 0 to 4 bars (lot AN-05).
//! - `Apps() -> a(ss)`: the applications whose notifications came, by Android package, with
//!   their names, so that Control Room mutes them (lot AN-05).
//! - `Changed()`: a signal at every change; the readers then call `Devices` and `Status` again.
//!
//! What comes in is checked: an id that is not a device id, an address that is not one, does
//! nothing.

use std::net::IpAddr;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use zbus::object_server::SignalEmitter;

use crate::seen::{self, Shared};
use crate::service::{Command, Event, Snapshot};

pub const NAME: &str = "org.sherlockos.Android1";
pub const PATH: &str = "/org/sherlockos/Android1";
pub const INTERFACE: &str = "org.sherlockos.Android1";

/// A line of `Devices`.
pub type DeviceLine = (String, String, String, String, bool, String);

/// The object served.
pub struct Android {
    events: Mutex<Sender<Event>>,
    snapshot: Arc<Mutex<Snapshot>>,
    seen: Shared,
}

impl Android {
    pub fn new(events: Sender<Event>, snapshot: Arc<Mutex<Snapshot>>, seen: Shared) -> Android {
        Android {
            events: Mutex::new(events),
            snapshot,
            seen,
        }
    }

    fn command(&self, command: Command) {
        let events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = events.send(Event::Command(command));
    }

    fn snapshot(&self) -> Snapshot {
        self.snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn device(&self, id: String, command: fn(String) -> Command) {
        if kdeconnect::identity::valid_device_id(&id) {
            self.command(command(id));
        }
    }
}

#[zbus::interface(name = "org.sherlockos.Android1")]
impl Android {
    fn devices(&self) -> Vec<DeviceLine> {
        self.snapshot()
            .devices
            .into_iter()
            .map(|d| {
                (
                    d.id,
                    d.name,
                    d.kind.as_str().to_owned(),
                    d.state.to_owned(),
                    d.connected,
                    d.key,
                )
            })
            .collect()
    }

    fn status(&self) -> (bool, bool, String, String) {
        let s = self.snapshot();
        (s.listening, s.private, s.problem, s.name)
    }

    fn signals(&self) -> Vec<(String, String, u8)> {
        seen::lock(&self.seen)
            .signals
            .iter()
            .map(|(id, s)| (id.clone(), s.network.clone(), s.bars))
            .collect()
    }

    fn apps(&self) -> Vec<(String, String)> {
        seen::lock(&self.seen)
            .apps
            .iter()
            .map(|(package, name)| (package.clone(), name.clone()))
            .collect()
    }

    fn pair(&self, id: String) {
        self.device(id, Command::Pair);
    }

    fn accept(&self, id: String) {
        self.device(id, Command::Accept);
    }

    fn refuse(&self, id: String) {
        self.device(id, Command::Refuse);
    }

    fn unpair(&self, id: String) {
        self.device(id, Command::Unpair);
    }

    /// « Faire sonner »: the paired phone rings, even silenced.
    fn ring(&self, id: String) {
        self.device(id, Command::Ring);
    }

    fn hello(&self, address: String) -> zbus::fdo::Result<()> {
        let ip: IpAddr = address
            .trim()
            .parse()
            .map_err(|_| zbus::fdo::Error::InvalidArgs("not an IP address".into()))?;
        self.command(Command::Hello(ip));
        Ok(())
    }

    #[zbus(signal)]
    pub async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}
