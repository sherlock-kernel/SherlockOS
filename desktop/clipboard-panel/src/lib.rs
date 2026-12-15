//! Clipboard history panel, Super + V (lot D-42): what was copied, in Wayland and X11
//! applications, from the compositor's history through the shell's clipboard protocol. A
//! program started on demand by the compositor, shown above everything with layer-shell (ADR
//! 0005), written with iced 0.14 like the launcher. See `docs/clipboard-panel.md`.

pub mod app;
pub mod history;
pub mod items;

use iced_exwlshell::reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use iced_exwlshell::shell::{ShellInfo, ShellType};
use sherlock_ui::{clipboard, color, theme};

use app::{Message, Panel};

/// Name of the layer-shell surface, readable by the compositor.
pub const NAMESPACE: &str = "clipboard";

/// The name of the lock file of the single instance, in `$XDG_RUNTIME_DIR`.
pub const LOCK: &str = "clipboard.lock";

/// Height of the surface at the opening: the panel with all its rows. It then follows the rows
/// found and the room of the screen (`Panel::fit`).
pub fn initial_height() -> u32 {
    clipboard::panel_height(clipboard::VISIBLE_ROWS).ceil() as u32
}

/// The surface: the panel alone, in the middle of the screen (anchored nowhere), above the
/// windows and the bar, with the keyboard all to itself.
pub fn surface() -> LayerShellSettings {
    LayerShellSettings {
        anchor: Anchor::empty(),
        layer: Layer::Overlay,
        size: LayerSize::px(clipboard::WIDTH as u32, initial_height()),
        exclusive_zone: -1,
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        start_mode: StartMode::Active,
        ..LayerShellSettings::default()
    }
}

/// The globals the panel cannot open without: its surface is a layer-shell one. The history is
/// not among them: without it, the panel says so.
pub const NEEDED: [&str; 2] = ["wl_compositor", shell_protocol::LAYER_SHELL];

/// Why the panel did not open.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no Wayland connection: {0}")]
    Connect(#[from] wayland_client::ConnectError),
    #[error("the compositor's globals: {0}")]
    Globals(#[from] wayland_client::globals::GlobalError),
    #[error("the compositor does not offer {0:?} on the panel's connection (the shell socket)")]
    Missing(Vec<&'static str>),
    #[error("{0}")]
    Shell(#[from] iced_exwlshell::Error),
}

/// The panel's Wayland settings: its surface, on the shell socket, the only one where the
/// compositor offers layer-shell (lot D-46). On the session's socket, iced_exwlshell found no
/// layer-shell and panicked: Super + V opened nothing (lot Q-287).
pub fn wl_settings() -> ExWlSettings {
    ExWlSettings {
        with_connection: Some(shell_protocol::connect.into()),
        layer_settings: surface(),
        ..ExWlSettings::default()
    }
}

/// Checks, on the connection `wl_settings` opens, that the compositor offers what the panel
/// needs: an error to log rather than iced_exwlshell's panic.
pub fn check_globals() -> Result<(), Error> {
    let connection = shell_protocol::connect()?;
    let missing = shell_protocol::missing_globals(&connection, &NEEDED)?;
    if missing.is_empty() {
        Ok(())
    } else {
        Err(Error::Missing(missing))
    }
}

/// Runs the panel until an item is put back or Escape closes it.
pub fn run() -> Result<(), Error> {
    check_globals()?;
    launcher::apply_theme();
    iced_exwlshell::daemon(boot, namespace, Panel::update, Panel::view)
        .theme(|_: &Panel, _| Some(theme::theme()))
        .style(|_, _| iced::theme::Style {
            background_color: color::TRANSPARENT.into(),
            text_color: color::palette().text_primary.into(),
        })
        .subscription(Panel::subscription)
        .on_new_shell(|info: ShellInfo| {
            (info.shell == ShellType::LayerShell).then_some(Message::Surface(info.window))
        })
        .settings(launcher::settings())
        .wl_settings(wl_settings())
        .run()?;
    Ok(())
}

fn boot() -> (Panel, iced::Task<Message>) {
    (Panel::default(), iced::Task::none())
}

fn namespace() -> String {
    String::from(NAMESPACE)
}

#[cfg(test)]
mod tests {
    /// Lot Q-287: the panel opened its surface on the session's socket, where the compositor
    /// offers no layer-shell, and panicked; it now takes the shell socket, as the launcher.
    #[test]
    fn the_panel_opens_its_surface_on_the_shell_socket() {
        assert!(super::wl_settings().with_connection.is_some());
        assert!(super::NEEDED.contains(&shell_protocol::LAYER_SHELL));
    }
}
