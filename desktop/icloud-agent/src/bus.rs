//! `org.sherlockos.ICloud1` on the session bus (ADR 0077): what Control Room and Evidence ask
//! the service, and what it says of the account.
//!
//! Methods: `SignIn(s apple_id, s password)`, `SendCode(s code, u phone)` (0 for a trusted
//! device's code), `SendSms(u phone)`, `Retry()`, `Approve()` (ADP's approval asked on the
//! trusted devices, lot IC-10), `SignOut()`; for iCloud Drive's items, by
//! their paths in the mount (lot IC-06): `Download(as paths)` (« Télécharger maintenant »),
//! `Keep(as paths, b on)` (« Toujours conserver sur cet appareil »), `FreeUp(as paths)`
//! (« Libérer de l'espace »); `Download` and `FreeUp` take paths of Photos iCloud's mount as
//! well (lot IC-09). They return at once; the answer comes as the properties change.
//! Properties, each announced by `PropertiesChanged`: `State` (s, `status::State::id`),
//! `AppleId` (s), `Name` (s), `Error` (s, `icloud::Error::id`, empty for none), `Phones`
//! (a(us)), `CodeSent` (s: device, sms:<id> or empty), `Drive` (b), `Photos` (b), `PausedUntil`
//! (t, seconds since the epoch), `Kept` (b). Read when asked, not announced: `DrivePath` (s,
//! where iCloud Drive is mounted, empty when it is not), `PhotosPath` (s, where Photos iCloud is
//! mounted, lot IC-09), `Pending` (u, the files waiting to be sent).
//!
//! The password crosses the user's own session bus once, to this service, which forgets it as
//! soon as Apple answered; it is never a property, never logged.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use zeroize::Zeroizing;

use crate::agent::Command;
use crate::drives::{Ask, Drives};
use crate::status::Status;

pub const NAME: &str = "org.sherlockos.ICloud1";
pub const PATH: &str = "/org/sherlockos/ICloud1";

/// The longest code accepted: Apple's are 6 digits.
const MAX_CODE: usize = 16;
/// The most paths a request of the drive takes.
const MAX_PATHS: usize = 10_000;

/// The object served.
pub struct ICloud {
    commands: Mutex<Sender<Command>>,
    status: Arc<Mutex<Status>>,
    drives: Option<Arc<Drives>>,
}

impl ICloud {
    pub fn new(
        commands: Sender<Command>,
        status: Arc<Mutex<Status>>,
        drives: Option<Arc<Drives>>,
    ) -> Self {
        Self {
            commands: Mutex::new(commands),
            status,
            drives,
        }
    }

    fn ask(&self, paths: Vec<String>, ask: Ask) {
        if let Some(drives) = &self.drives
            && paths.len() <= MAX_PATHS
        {
            drives.ask(paths, ask);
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

#[zbus::interface(name = "org.sherlockos.ICloud1")]
impl ICloud {
    fn sign_in(&self, apple_id: String, password: String) {
        let password = Zeroizing::new(password);
        if apple_id.len() > icloud::MAX_APPLE_ID || password.len() > icloud::MAX_PASSWORD {
            return;
        }
        self.send(Command::SignIn { apple_id, password });
    }

    fn send_code(&self, code: String, phone: u32) {
        let code = Zeroizing::new(code);
        if code.len() > MAX_CODE {
            return;
        }
        self.send(Command::SendCode { code, phone });
    }

    fn send_sms(&self, phone: u32) {
        self.send(Command::SendSms(phone));
    }

    fn retry(&self) {
        self.send(Command::Retry);
    }

    fn approve(&self) {
        self.send(Command::Approve);
    }

    fn sign_out(&self) {
        self.send(Command::SignOut);
    }

    fn download(&self, paths: Vec<String>) {
        self.ask(paths, Ask::Download);
    }

    fn keep(&self, paths: Vec<String>, on: bool) {
        self.ask(paths, Ask::Keep(on));
    }

    fn free_up(&self, paths: Vec<String>) {
        self.ask(paths, Ask::FreeUp);
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn drive_path(&self) -> String {
        self.drives.as_ref().map(|d| d.path()).unwrap_or_default()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn photos_path(&self) -> String {
        self.drives
            .as_ref()
            .map(|d| d.photos_path())
            .unwrap_or_default()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn pending(&self) -> u32 {
        self.drives.as_ref().map_or(0, |d| d.pending())
    }

    #[zbus(property)]
    fn state(&self) -> String {
        self.read(|s| s.state.id().to_owned())
    }

    #[zbus(property)]
    fn apple_id(&self) -> String {
        self.read(|s| s.apple_id.clone())
    }

    #[zbus(property)]
    fn name(&self) -> String {
        self.read(|s| s.name.clone())
    }

    #[zbus(property)]
    fn error(&self) -> String {
        self.read(|s| s.error.clone())
    }

    #[zbus(property)]
    fn phones(&self) -> Vec<(u32, String)> {
        self.read(|s| s.phones.clone())
    }

    #[zbus(property)]
    fn code_sent(&self) -> String {
        self.read(|s| s.code_sent.clone())
    }

    #[zbus(property)]
    fn drive(&self) -> bool {
        self.read(|s| s.drive)
    }

    #[zbus(property)]
    fn photos(&self) -> bool {
        self.read(|s| s.photos)
    }

    #[zbus(property)]
    fn paused_until(&self) -> u64 {
        self.read(|s| s.paused_until)
    }

    #[zbus(property)]
    fn kept(&self) -> bool {
        self.read(|s| s.kept)
    }
}

/// The connection that serves `ICloud`, and the status it reads.
pub struct Served {
    pub bus: zbus::blocking::Connection,
    pub status: Arc<Mutex<Status>>,
}

/// Serves the object on the bus `builder` connects to and takes the name; `Ok(None)` when
/// another service holds it.
pub fn serve(
    builder: zbus::blocking::connection::Builder<'_>,
    commands: Sender<Command>,
    status: Status,
) -> zbus::Result<Option<Served>> {
    serve_with(builder, commands, status, None)
}

/// `serve`, with iCloud Drive's requests going to `drives`.
pub fn serve_with(
    builder: zbus::blocking::connection::Builder<'_>,
    commands: Sender<Command>,
    status: Status,
    drives: Option<Arc<Drives>>,
) -> zbus::Result<Option<Served>> {
    let status = Arc::new(Mutex::new(status));
    let bus = builder
        .serve_at(PATH, ICloud::new(commands, status.clone(), drives))?
        .build()?;
    match bus.request_name_with_flags(NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into()) {
        Ok(zbus::fdo::RequestNameReply::PrimaryOwner) => Ok(Some(Served { bus, status })),
        Ok(_) | Err(zbus::Error::NameTaken) => Ok(None),
        Err(error) => Err(error),
    }
}

impl Served {
    /// Keeps `status` for the properties and tells the bus what changed.
    pub fn publish(&self, status: &Status) {
        let before = {
            let mut kept = self.status.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *kept, status.clone())
        };
        if before == *status {
            return;
        }
        let told = zbus::block_on(async {
            let object = self
                .bus
                .inner()
                .object_server()
                .interface::<_, ICloud>(PATH)
                .await?;
            let emitter = object.signal_emitter();
            let icloud = object.get().await;
            if before.state != status.state {
                icloud.state_changed(emitter).await?;
            }
            if before.apple_id != status.apple_id {
                icloud.apple_id_changed(emitter).await?;
            }
            if before.name != status.name {
                icloud.name_changed(emitter).await?;
            }
            if before.error != status.error {
                icloud.error_changed(emitter).await?;
            }
            if before.phones != status.phones {
                icloud.phones_changed(emitter).await?;
            }
            if before.code_sent != status.code_sent {
                icloud.code_sent_changed(emitter).await?;
            }
            if before.drive != status.drive {
                icloud.drive_changed(emitter).await?;
            }
            if before.photos != status.photos {
                icloud.photos_changed(emitter).await?;
            }
            if before.paused_until != status.paused_until {
                icloud.paused_until_changed(emitter).await?;
            }
            if before.kept != status.kept {
                icloud.kept_changed(emitter).await?;
            }
            zbus::Result::Ok(())
        });
        if let Err(error) = told {
            tracing::warn!(%error, "icloud: the status on the bus");
        }
    }
}
