//! The password sheet of the desktop session (lot UX-01): `sherlockos-auth` is the session's
//! polkit agent, in place of KDE's dialog. When an action needs the administrator's password
//! (an update's settings, a disk, a service), polkit asks the agent, and the agent shows a
//! sheet in SherlockOS's style: the application that asks, what it asks in one plain sentence,
//! the password field, and what PAM says on the way (a wrong password, a fingerprint reader).
//!
//! It runs with the session, on the shell socket, without any surface until a question comes.
//! The protocol and polkit's helper are `system_services::agent` (shared with the game mode's
//! sheet, lot J-60), served here with `serve_conversing`. See `docs/auth-agent.md`.

pub mod app;
pub mod who;

use iced::futures::StreamExt;
use iced::futures::stream::{self, BoxStream};
use iced_exwlshell::reexport::NewLayerShellSettings;
use iced_exwlshell::reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use iced_exwlshell::shell::{ShellInfo, ShellType};
use sherlock_ui::{color, theme};
use std::sync::OnceLock;

use system_services::admin::Helper;
use system_services::agent;

pub use app::{Message, Sheet};

/// The layer-shell namespace of the sheet.
pub const NAMESPACE: &str = "sherlockos-auth";

/// The status the program ends with when it cannot be the session's agent.
pub const NO_AGENT: u8 = 3;

/// The sheet's surface: the whole screen under the pointer, above everything, with the
/// keyboard all to itself. The card is in its middle, over the scrim.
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

/// polkit's questions for this session, once the program is its agent; `Message::NoAgent`
/// when it cannot be (no logind session, no system bus, another agent there already).
pub fn questions() -> BoxStream<'static, Message> {
    stream::once(async {
        let Some(session) = agent::session_id() else {
            tracing::warn!("no logind session: no polkit agent");
            return stream::once(async { Message::NoAgent }).boxed();
        };
        let bus = match zbus::Connection::system().await {
            Ok(bus) => bus,
            Err(error) => {
                tracing::warn!(%error, "no system bus: no polkit agent");
                return stream::once(async { Message::NoAgent }).boxed();
            }
        };
        let helper = HELPER.get().cloned().unwrap_or_else(Helper::system);
        match agent::serve_conversing(&bus, &session, helper).await {
            Ok(events) => {
                tracing::info!(session, "the polkit agent of the desktop session");
                // NetworkManager's secrets are asked by the same sheet (lot UX-05). When the
                // agent cannot register, nothing changes: polkit's questions alone, and
                // NetworkManager as without an agent.
                let network = match system_services::network_agent::serve(&bus).await {
                    Ok(network) => network.boxed(),
                    Err(problem) => {
                        tracing::info!(%problem, "no network agent: its secrets are not asked");
                        stream::empty().boxed()
                    }
                };
                // The same for BlueZ's default agent (lot UX-06): a device that asks to pair,
                // a service to allow. BlueZ that starts later is registered with then.
                let bluetooth = match system_services::bluetooth_agent::serve(&bus).await {
                    Ok(bluetooth) => bluetooth.boxed(),
                    Err(problem) => {
                        tracing::info!(%problem, "no Bluetooth agent: its questions are not asked");
                        stream::empty().boxed()
                    }
                };
                let network = stream::select(network, bluetooth);
                let keyring = keyring().await;
                // The connection lives as long as the questions do.
                stream::select(stream::select(events, network), keyring)
                    .map(move |event| {
                        let _ = &bus;
                        Message::Polkit(event)
                    })
                    .boxed()
            }
            Err(problem) => {
                tracing::warn!(%problem, "another polkit agent holds the session");
                stream::once(async { Message::NoAgent }).boxed()
            }
        }
    })
    .flatten()
    .boxed()
}

/// What the keyring and GnuPG ask through gcr's prompter, on the session bus (lot UX-04):
/// asked by the same sheet. Without a session bus, or when the prompter cannot be served,
/// nothing changes: the bus starts gcr's own prompter as before.
async fn keyring() -> BoxStream<'static, agent::Event> {
    let session = match zbus::Connection::session().await {
        Ok(session) => session,
        Err(error) => {
            tracing::info!(%error, "no session bus: the keyring's questions are gcr's");
            return stream::empty().boxed();
        }
    };
    match system_services::prompter::serve(&session).await {
        // The connection lives as long as the questions do.
        Ok(events) => events
            .map(move |event| {
                let _ = &session;
                event
            })
            .boxed(),
        Err(problem) => {
            tracing::info!(%problem, "no keyring prompter: its questions are gcr's");
            stream::empty().boxed()
        }
    }
}

/// polkit's helper, when `run_with` gave one: the system's otherwise.
static HELPER: OnceLock<Helper> = OnceLock::new();

/// The globals the sheet cannot open without: its surface is a layer-shell one.
pub const NEEDED: [&str; 2] = ["wl_compositor", shell_protocol::LAYER_SHELL];

/// Whether the compositor at the other end of the sheet's connection offers what it needs:
/// said in the log rather than by iced_exwlshell's panic (lot Q-287).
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
                "the compositor does not offer what the sheet needs"
            );
            false
        }
        Err(error) => {
            tracing::error!(error, "no Wayland connection for the sheet");
            false
        }
    }
}

/// Runs the agent until the session ends, with polkit's own helper. `false`: it could not be
/// the session's agent.
pub fn run() -> Result<bool, iced_exwlshell::Error> {
    run_with(Helper::system())
}

/// `run`, the passwords handed to `helper`: the tests give a stand-in.
pub fn run_with(helper: Helper) -> Result<bool, iced_exwlshell::Error> {
    let _ = HELPER.set(helper);
    if !globals_there() {
        return Ok(false);
    }
    launcher::apply_theme();
    let agent = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let told = agent.clone();
    let boot = move || {
        let mut sheet = Sheet::new(who::Apps::of_session);
        sheet.no_agent = Some(told.clone());
        // « Verr. Maj activé » under the password (lot D-80d).
        sheet.caps_lock = sherlock_ui::caps_lock::CapsLock::session();
        let warm = sheet.warm_up();
        (sheet, warm)
    };
    iced_exwlshell::daemon(boot, namespace, Sheet::update, Sheet::view)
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
        .run()?;
    Ok(agent.load(std::sync::atomic::Ordering::Relaxed))
}

fn namespace() -> String {
    String::from(NAMESPACE)
}
