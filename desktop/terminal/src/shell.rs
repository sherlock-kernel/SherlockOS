//! The window on Wayland: an `xdg_toplevel` made by `iced_exwlshell`, as Sherlock's
//! application's; it draws its own title bar. And the streams the window listens to: the panes'
//! notes, the theme of the appearance file.

use std::path::{Path, PathBuf};

use iced::futures::channel::mpsc::{self, UnboundedReceiver};
use iced::futures::{SinkExt, Stream, StreamExt};
use iced_exwlshell::actions::IcedXdgWindowSettings;
use iced_exwlshell::reexport::PixelSize;
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use sherlock_ui::color::Theme;
use sherlock_ui::terminal as look;
use sherlock_ui::theme;

use crate::app::{App, Message};
use crate::pane::Launch;
use crate::windows::Windows;

/// Desktop identifier of the application, as in `inquiry.desktop`.
pub const APP_ID: &str = "inquiry";

/// A window's settings: its size, as designed unless `size` is given (that of the window a tab
/// is torn off from).
pub fn window(size: Option<iced::Size>) -> IcedXdgWindowSettings {
    let (width, height) = size.map_or(look::WINDOW, |size| (size.width, size.height));
    IcedXdgWindowSettings {
        // Surface-local (logical) pixels: the runtime scales them to the output.
        size: PixelSize::try_px(width as u32, height as u32),
        client_side_decorations: true,
        app_id: Some(APP_ID.to_owned()),
        ..IcedXdgWindowSettings::default()
    }
}

/// Runs the windows until the last one closes.
pub fn run(
    launch: Launch,
    host: Option<crate::args::HostStart>,
) -> Result<(), iced_exwlshell::Error> {
    // One Wayland connection for the whole program (lot T-03), as Evidence's: the runtime's,
    // which the drops and the text clipboard use too, on a queue of their own (`dnd`).
    let connection = wayland_client::Connection::connect_to_env().ok();
    if let Some(connection) = &connection {
        crate::dnd::share(connection.clone());
        iced_exwlshell::set_text_clipboard(|| Box::new(crate::dnd::SessionText));
    }
    let boot = move || {
        let client = sherlock_app::conversations::client();
        let mut app = App::new(launch.clone(), client.clone());
        // A host's tab asked on the command line (lot T-25).
        app.hosts.start.clone_from(&host);
        // The choices that last (lot T-12), before the first frame.
        app.prefs_path = crate::prefs::default_path();
        let prefs = app
            .prefs_path
            .as_deref()
            .map(crate::prefs::load)
            .unwrap_or_default();
        app.apply_prefs(prefs);
        app.load_history();
        Windows::new(app, client)
    };
    iced_exwlshell::daemon(boot, namespace, Windows::update, Windows::view)
        .title(|windows: &Windows, id| windows.title(id))
        .theme(|_: &Windows, _| Some(theme::window_theme()))
        .style(|_: &Windows, _| iced::theme::Style {
            background_color: sherlock_ui::color::TRANSPARENT.into(),
            text_color: sherlock_ui::color::palette().text_primary.into(),
        })
        .subscription(Windows::subscription)
        .settings(crate::settings())
        .wl_settings(ExWlSettings {
            // No layer surface: the window is the program's only surface.
            layer_settings: LayerShellSettings {
                start_mode: StartMode::Background,
                ..LayerShellSettings::default()
            },
            with_connection: connection.map(Into::into),
            gestures: true,
            ..ExWlSettings::default()
        })
        .run()
}

fn namespace() -> String {
    APP_ID.to_owned()
}

/// The panes' notes: the channel is handed to the window first (`Message::Ready`), then what
/// comes through it.
pub fn notes() -> impl Stream<Item = Message> {
    iced::stream::channel(64, async |mut output| {
        let (sender, mut receiver) = mpsc::unbounded();
        if output.send(Message::Ready(sender)).await.is_err() {
            return;
        }
        while let Some((id, note)) = receiver.next().await {
            if output.send(Message::Note(id, note)).await.is_err() {
                break;
            }
        }
    })
}

/// The themes of the appearance file at `path`, live (`appearance_config::follow_themes`).
pub fn appearance(path: &Path) -> UnboundedReceiver<Theme> {
    let (sender, receiver) = mpsc::unbounded();
    let follow = appearance_config::follow_themes(PathBuf::from(path), move |theme| {
        sender.unbounded_send(theme).is_ok()
    });
    if let Err(error) = follow {
        tracing::warn!(%error, "the terminal will not follow the appearance file");
    }
    receiver
}
