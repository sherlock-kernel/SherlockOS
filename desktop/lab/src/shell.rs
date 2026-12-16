//! The Lab on Wayland: an `xdg_toplevel` window made by `iced_exwlshell`, as Sherlock's
//! application. It draws its own title bar.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::Task;
use iced::futures::Stream;
use iced::futures::channel::mpsc::{self, UnboundedReceiver};
use iced_exwlshell::actions::IcedXdgWindowSettings;
use iced_exwlshell::reexport::PixelSize;
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use sherlock_ui::color::Theme;
use sherlock_ui::lab as look;
use sherlock_ui::theme;

use crate::app::App;

/// Desktop identifier of the application, as in `lab.desktop`.
pub const APP_ID: &str = "lab";

/// How often Docker is read again while the window is open.
pub const READ_EVERY: Duration = Duration::from_secs(3);

fn window() -> IcedXdgWindowSettings {
    let (width, height) = look::WINDOW;
    IcedXdgWindowSettings {
        // Surface-local (logical) pixels: the runtime scales them to the output.
        size: PixelSize::try_px(width as u32, height as u32),
        client_side_decorations: true,
        app_id: Some(APP_ID.to_owned()),
        ..IcedXdgWindowSettings::default()
    }
}

/// Runs the Lab until its window closes.
pub fn run() -> Result<(), iced_exwlshell::Error> {
    // One Wayland connection for the whole program (lot L-33), as Control Room's: the runtime's,
    // which the text clipboard and the files dropped from Evidence use too, on a queue of
    // their own (`sherlock_ui::text_clipboard`).
    let connection = wayland_client::Connection::connect_to_env().ok();
    if let Some(connection) = &connection {
        sherlock_ui::text_clipboard::share(connection.clone());
        iced_exwlshell::set_text_clipboard(sherlock_ui::text_clipboard::session);
    }
    let boot = || {
        let (mut app, task) = App::new(docker_engine::Paths::default());
        let open = app.open_window(window());
        (app, Task::batch([open, task]))
    };
    iced_exwlshell::daemon(boot, namespace, update, App::view_window)
        .title(|app: &App, _| Some(app.title()))
        .theme(|_: &App, _| Some(theme::window_theme()))
        .style(|_: &App, _| iced::theme::Style {
            background_color: sherlock_ui::color::TRANSPARENT.into(),
            text_color: sherlock_ui::color::palette().text_primary.into(),
        })
        .subscription(App::subscription)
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

/// The window's update, then whether it takes files dropped on it now: the clipboard's thread
/// accepts a drag from Evidence only then, refused otherwise (the compositor glides it back).
fn update(app: &mut App, message: crate::app::Message) -> Task<crate::app::Message> {
    let task = app.update(message);
    sherlock_ui::text_clipboard::welcome_files(app.takes_files());
    task
}

fn namespace() -> String {
    APP_ID.to_owned()
}

/// The themes of the appearance file at `path`, live (`appearance_config::follow_themes`).
pub fn appearance(path: &PathBuf) -> UnboundedReceiver<Theme> {
    let (sender, receiver) = mpsc::unbounded();
    let follow = appearance_config::follow_themes(Path::new(path).to_owned(), move |theme| {
        sender.unbounded_send(theme).is_ok()
    });
    if let Err(error) = follow {
        tracing::warn!(%error, "the Lab will not follow the appearance file");
    }
    receiver
}

/// A tick every `READ_EVERY`, on a thread that ends once nobody listens.
pub fn ticks(_: &()) -> impl Stream<Item = ()> + use<> {
    let (sender, receiver) = mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("lab-ticks".into())
        .spawn(move || {
            while !sender.is_closed() {
                std::thread::sleep(READ_EVERY);
                if sender.unbounded_send(()).is_err() {
                    return;
                }
            }
        });
    if let Err(error) = started {
        tracing::warn!(%error, "Docker will not be read again");
    }
    receiver
}
