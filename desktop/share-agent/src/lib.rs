//! The sharing agent of the session (ADR 0072, `docs/apple-devices.md`): `sherlockos-share`
//! receives files from Apple devices nearby through Owly, and from Android devices through
//! Quick Share (ADR 0079, `docs/android.md`, `nearby`), on demand and for a short time. It
//! owns `org.sherlockos.Share1` on the session bus (`bus`), which starts it on the first call;
//! holds the receiving window and runs `owly` on a thread of its own (`controller`); and shows
//! its sheets on the shell socket, as the password sheet does (`app`).
//!
//! It gives the radio back whatever happens: each `owly` process dies with it
//! (PR_SET_PDEATHSIG) and is stopped within a bound; the window ends before sleep (a logind
//! delay inhibitor) and when the session ends; `owlyd` itself ends the lease when its owner
//! leaves the bus or its time is over.

pub mod android;
pub mod app;
pub mod beacon;
pub mod bus;
pub mod controller;
pub mod nearby;
pub mod nearby_send;
pub mod notice;
pub mod outgoing;
pub mod preview;
pub mod system;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock, PoisonError};

use iced::futures::StreamExt;
use iced::futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use iced::futures::stream::{self, BoxStream};
use iced_exwlshell::reexport::NewLayerShellSettings;
use iced_exwlshell::reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use iced_exwlshell::shell::{ShellInfo, ShellType};
use owly_session::card::{Report, Unable};
use owly_session::process::{DOCTOR_LIMIT, Owly};
use owly_session::window::Notice;
use sherlock_ui::{color, theme};

pub use app::{Message, Sheet};
use controller::{Command, Controller, Show, Sinks, Status};

/// The layer-shell namespace of the sheets.
pub const NAMESPACE: &str = "sherlockos-share";

/// The status the program ends with when it cannot be the session's agent: another holds the
/// name, there is no session bus, or no compositor to show its sheets on. Without its sheets
/// nothing could be accepted, so nothing is offered.
pub const NO_AGENT: u8 = 3;

/// The interfaces of the computer.
const NET: &str = "/sys/class/net";

/// The sheets' surface: the whole screen, above everything, the keyboard to itself.
pub fn surface() -> NewLayerShellSettings {
    NewLayerShellSettings {
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        layer: Layer::Overlay,
        size: LayerSize::FILL,
        exclusive_zone: Some(-1),
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        namespace: Some(String::from(NAMESPACE)),
        ..NewLayerShellSettings::default()
    }
}

/// What the agent asks the interface to show, taken once by its subscription.
static SHOWN: OnceLock<Mutex<Option<UnboundedReceiver<Show>>>> = OnceLock::new();

/// The stream of what to show.
pub fn shown() -> BoxStream<'static, Show> {
    let taken = SHOWN
        .get()
        .and_then(|kept| kept.lock().unwrap_or_else(PoisonError::into_inner).take());
    match taken {
        Some(receiver) => receiver.boxed(),
        None => stream::pending().boxed(),
    }
}

/// The agent's sinks in the session: the sheets, the bus, the notifications, the system.
struct Live {
    ui: UnboundedSender<Show>,
    served: bus::Served,
    sleep: system::Sleep,
}

impl Sinks for Live {
    fn show(&mut self, show: Show) {
        let _ = self.ui.unbounded_send(show);
    }

    fn status(&mut self, status: &Status) {
        self.served.publish(status);
        mark(marker(), status.apple());
        mark(nearby_marker(), status.quick_share);
    }

    fn notify(&mut self, notice: Notice, folder: &Path) {
        if let Some(said) = notice::said(&notice, folder) {
            notice::send(said);
        }
    }

    fn watch_wifi(&mut self, commands: Sender<Command>) {
        system::watch_wifi(commands);
    }

    fn hold_sleep(&mut self, commands: &Sender<Command>) {
        self.sleep.hold(commands);
    }

    fn release_sleep(&mut self) {
        self.sleep.release();
    }

    fn doctor(&mut self, owly: &Owly, commands: Sender<Command>) {
        let owly = owly.clone();
        let _ = std::thread::Builder::new()
            .name(String::from("share-doctor"))
            .spawn(move || {
                let report = if owly.program().exists() {
                    owly.doctor(DOCTOR_LIMIT)
                } else {
                    Report::unable(Unable::Service)
                };
                tracing::info!(availability = ?report.availability, "the card");
                let _ = commands.send(Command::Doctor(report));
            });
    }

    fn sent(&mut self, ended: outgoing::Ended) {
        if let Some(said) = notice::sent(&ended) {
            notice::send(said);
        }
    }

    fn phones(&mut self) -> Vec<owly_session::event::Device> {
        android::linked(&self.served.bus)
    }

    fn send_to_phone(&mut self, device: &str, files: &[PathBuf]) -> bool {
        android::send(&self.served.bus, device, files)
    }

    fn nearby_listener(&mut self) -> std::io::Result<std::net::TcpListener> {
        nearby::bind()
    }

    fn announce(&mut self, endpoint: &quick_share::Endpoint, port: u16, beacons: nearby::Beacons) {
        let endpoint = endpoint.clone();
        let _ = std::thread::Builder::new()
            .name(String::from("share-announce"))
            .spawn(move || {
                match beacon::Mdns::start(&endpoint, port) {
                    Ok(mdns) => beacons.add(Box::new(mdns)),
                    Err(error) => {
                        tracing::warn!(%error, "Quick Share: not announced on the network")
                    }
                }
                if let Some(ble) = beacon::Ble::start(nearby::WINDOW) {
                    beacons.add(Box::new(ble));
                }
            });
    }

    fn free_space(&mut self, folder: &Path) -> Option<u64> {
        nearby::free_space(folder)
    }

    fn say(&mut self, said: notice::Said) {
        notice::send(said);
    }

    fn look_nearby(
        &mut self,
        own: Option<String>,
        beacons: nearby::Beacons,
        commands: Sender<Command>,
    ) {
        let _ = std::thread::Builder::new()
            .name(String::from("share-look"))
            .spawn(move || {
                match beacon::Browse::start(commands, own) {
                    Ok(browse) => beacons.add(Box::new(browse)),
                    Err(error) => tracing::warn!(%error, "Quick Share: devices not looked for"),
                }
                // Phones nearby make their Quick Share visible when a device wants to share.
                if let Some(ble) = beacon::Ble::start(outgoing::BROWSE) {
                    beacons.add(Box::new(ble));
                }
            });
    }

    fn send_nearby(
        &mut self,
        address: std::net::SocketAddr,
        own: quick_share::Endpoint,
        files: Vec<PathBuf>,
        code: Option<quick_share::QrKey>,
        commands: Sender<Command>,
    ) -> std::io::Result<nearby_send::Sending> {
        nearby_send::Sending::start(address, own, files, code, commands)
    }

    fn decode(&mut self, id: u64, bytes: Vec<u8>) {
        let ui = self.ui.clone();
        let _ = std::thread::Builder::new()
            .name(String::from("share-decode"))
            .spawn(move || {
                // The sheet is already shown, « Accepter » works without the preview: this only
                // says how long the preview took to come (lot AD-09).
                let started = std::time::Instant::now();
                let size = bytes.len();
                let picture = preview::decode(&bytes);
                tracing::info!(
                    id,
                    bytes = size,
                    shown = picture.is_some(),
                    took_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                    "receiving: the preview decoded"
                );
                let _ = ui.unbounded_send(Show::Preview(id, picture));
            });
    }
}

/// The file that says the feature is there, for the menus of Evidence and the launcher, which
/// read it without waking the agent: `$XDG_RUNTIME_DIR/sherlockos-share/available`.
pub fn marker() -> Option<PathBuf> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    runtime
        .is_absolute()
        .then(|| runtime.join("sherlockos-share").join("available"))
}

/// The file that says Quick Share can send (lot AN-14), beside `marker`: « Envoyer à un
/// appareil… » is offered on every computer where the agent runs.
pub fn nearby_marker() -> Option<PathBuf> {
    marker().map(|marker| marker.with_file_name("nearby"))
}

/// Writes or removes a marker.
fn mark(marker: Option<PathBuf>, available: bool) {
    let Some(marker) = marker else {
        return;
    };
    if available {
        if let Some(folder) = marker.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(&marker, b"");
    } else {
        let _ = std::fs::remove_file(&marker);
    }
}

/// Asks the session's agent to send `files`, the bus starting it if needed: what Evidence, the
/// launcher and the screenshots run (`sherlockos-share --send -- FILES`).
pub fn ask_to_send(files: &[PathBuf]) -> zbus::Result<()> {
    let paths: Vec<String> = files
        .iter()
        .filter_map(|path| std::path::absolute(path).ok())
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    let bus = zbus::blocking::Connection::session()?;
    bus.call_method(
        Some(bus::NAME),
        bus::PATH,
        Some(bus::NAME),
        "Send",
        &(paths,),
    )?;
    Ok(())
}

/// The globals the sheets cannot open without.
pub const NEEDED: [&str; 2] = ["wl_compositor", shell_protocol::LAYER_SHELL];

fn globals_there() -> bool {
    let missing = shell_protocol::connect()
        .map_err(|error| error.to_string())
        .and_then(|connection| {
            shell_protocol::missing_globals(&connection, &NEEDED).map_err(|e| e.to_string())
        });
    match missing {
        Ok(missing) if missing.is_empty() => true,
        Ok(missing) => {
            tracing::error!(
                ?missing,
                "the compositor does not offer what the sheets need"
            );
            false
        }
        Err(error) => {
            tracing::error!(error, "no Wayland connection for the sheets");
            false
        }
    }
}

/// Runs the agent until the session ends. `false`: it could not be the session's agent.
pub fn run() -> Result<bool, iced_exwlshell::Error> {
    if !globals_there() {
        return Ok(false);
    }
    let Some(folder) = system::downloads_of_session() else {
        tracing::error!("no home folder");
        return Ok(false);
    };
    let (commands, received) = mpsc::channel();
    let served = match bus::serve(commands.clone()) {
        Ok(served) => served,
        Err(error) => {
            tracing::warn!(%error, "not the session's sharing agent");
            return Ok(false);
        }
    };
    let (ui, shown) = unbounded();
    let _ = SHOWN.set(Mutex::new(Some(shown)));
    let live = Live {
        ui,
        served,
        sleep: system::Sleep::new(),
    };
    let controller = Controller::new(
        Owly::new(owly_session::process::PROGRAM),
        live,
        commands.clone(),
        folder,
        system::device_name(),
        system::has_wireless(Path::new(NET)),
    )
    .landing_on(system::desktop_of_session());
    let worker = match std::thread::Builder::new()
        .name(String::from("share-agent"))
        .spawn(move || controller.run(received))
    {
        Ok(worker) => worker,
        Err(error) => {
            tracing::error!(%error, "no thread for the agent");
            return Ok(false);
        }
    };
    launcher::apply_theme();
    let sheets = commands.clone();
    let boot = move || {
        let mut sheet = Sheet::new(sheets.clone());
        let warm = sheet.warm_up();
        (sheet, warm)
    };
    let ran = iced_exwlshell::daemon(boot, namespace, Sheet::update, Sheet::view)
        .theme(|_: &Sheet, _| Some(theme::theme()))
        .style(|_, _| iced::theme::Style {
            background_color: color::TRANSPARENT.into(),
            text_color: color::palette().text_primary.into(),
        })
        .subscription(Sheet::subscription)
        .on_new_shell(|info: ShellInfo| {
            (info.shell == ShellType::LayerShell).then_some(Message::Surface(info.window))
        })
        .settings(launcher::settings())
        .wl_settings(ExWlSettings {
            with_connection: Some(shell_protocol::connect.into()),
            layer_settings: LayerShellSettings {
                start_mode: StartMode::Background,
                ..LayerShellSettings::default()
            },
            ..ExWlSettings::default()
        })
        .run();
    // The session is over, or the sheets cannot show: everything is given back.
    let _ = commands.send(Command::Quit);
    let _ = worker.join();
    mark(marker(), false);
    mark(nearby_marker(), false);
    ran.map(|()| true)
}

fn namespace() -> String {
    String::from(NAMESPACE)
}
