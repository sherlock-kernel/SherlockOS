//! `org.sherlockos.Share1` on the session bus (ADR 0072): what the bar, Evidence and Control
//! Room ask the agent, and what it says of itself. The bus starts the agent on the first call
//! (`session/org.sherlockos.Share1.service`).
//!
//! Methods: `Receive()` opens a window (a sheet asks first when the Wi-Fi will be cut);
//! `Stop()` stops it (a sheet asks first when a file is under way), or a sending; `Refresh()`
//! asks the card again; `Send(as)` sends files, a sheet listing the devices nearby (AD-06). Properties, each announced by `PropertiesChanged`: `Available` (b), `State` (s: checking,
//! unavailable, closed, asking, starting, open, receiving, finishing, restoring, sending), `Until` (t, the
//! end of the window in seconds since the epoch, 0 when none), `WifiCut` (b), `Card` (s: checking,
//! ready, ready-wifi-cut, no-card, wifi-off, not-connected, network, service, unreadable).

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use crate::controller::{Command, Status};

pub const NAME: &str = "org.sherlockos.Share1";
pub const PATH: &str = "/org/sherlockos/Share1";

/// The object served.
pub struct Share {
    commands: Mutex<Sender<Command>>,
    status: Arc<Mutex<Status>>,
}

impl Share {
    pub fn new(commands: Sender<Command>, status: Arc<Mutex<Status>>) -> Share {
        Share {
            commands: Mutex::new(commands),
            status,
        }
    }

    fn send(&self, command: Command) {
        let commands = self.commands.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = commands.send(command);
    }

    fn read<T>(&self, what: impl Fn(&Status) -> T) -> T {
        what(&self.status.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[zbus::interface(name = "org.sherlockos.Share1")]
impl Share {
    fn receive(&self) {
        self.send(Command::Receive);
    }

    fn stop(&self) {
        self.send(Command::Stop);
    }

    fn refresh(&self) {
        self.send(Command::Refresh);
    }

    /// Sends these files (absolute paths of regular files; the others are left out): the
    /// picker shows the devices nearby.
    #[zbus(name = "Send")]
    fn send_files(&self, files: Vec<String>) {
        let files = files
            .into_iter()
            .take(crate::outgoing::FILES_MAX * 2)
            .map(std::path::PathBuf::from)
            .collect();
        self.send(Command::Send(files));
    }

    #[zbus(property)]
    fn available(&self) -> bool {
        self.read(Status::available)
    }

    #[zbus(property)]
    fn state(&self) -> String {
        self.read(|status| status.state().to_owned())
    }

    #[zbus(property)]
    fn until(&self) -> u64 {
        self.read(|status| status.until)
    }

    #[zbus(property)]
    fn wifi_cut(&self) -> bool {
        self.read(|status| status.wifi_cut)
    }

    #[zbus(property)]
    fn card(&self) -> String {
        self.read(|status| status.card().to_owned())
    }
}

/// The connection that serves `Share`, and the status it reads.
pub struct Served {
    pub bus: zbus::blocking::Connection,
    pub status: Arc<Mutex<Status>>,
}

/// Takes the name and serves the object; an error when another agent holds the name.
pub fn serve(commands: Sender<Command>) -> zbus::Result<Served> {
    let status = Arc::new(Mutex::new(Status::new()));
    let bus = zbus::blocking::connection::Builder::session()?
        .serve_at(PATH, Share::new(commands, status.clone()))?
        .name(NAME)?
        .build()?;
    Ok(Served { bus, status })
}

impl Served {
    /// Keeps `status` for the properties and tells the bus what changed.
    pub fn publish(&self, status: &Status) {
        let before = {
            let mut kept = self.status.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *kept, status.clone())
        };
        let told = zbus::block_on(async {
            let object = self
                .bus
                .inner()
                .object_server()
                .interface::<_, Share>(PATH)
                .await?;
            let emitter = object.signal_emitter();
            let share = object.get().await;
            if before.available() != status.available() {
                share.available_changed(emitter).await?;
            }
            if before.state() != status.state() {
                share.state_changed(emitter).await?;
            }
            if before.until != status.until {
                share.until_changed(emitter).await?;
            }
            if before.wifi_cut != status.wifi_cut {
                share.wifi_cut_changed(emitter).await?;
            }
            if before.card() != status.card() {
                share.card_changed(emitter).await?;
            }
            zbus::Result::Ok(())
        });
        if let Err(error) = told {
            tracing::warn!(%error, "the bus was not told");
        }
    }
}
