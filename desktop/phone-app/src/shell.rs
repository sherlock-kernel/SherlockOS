//! « Téléphone » on Wayland: an `xdg_toplevel` window made by `iced_exwlshell`, as the Lab's.
//! It draws its own title bar.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::Task;
use iced::futures::Stream;
use iced::futures::channel::mpsc::{self, UnboundedReceiver};
use iced_exwlshell::actions::IcedXdgWindowSettings;
use iced_exwlshell::reexport::PixelSize;
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use sherlock_ui::color::Theme;
use sherlock_ui::theme;

use crate::app::App;
use crate::instance::Open;
use crate::look;
use crate::service::Link;

/// Desktop identifier of the application, as in `phone.desktop`.
pub const APP_ID: &str = "phone";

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

/// Runs « Téléphone » until its window closes, opened on what `open` asks.
pub fn run(open: Open) -> Result<(), iced_exwlshell::Error> {
    // One Wayland connection for the program, the runtime's, which the text clipboard uses
    // too (a message copied and pasted), on a queue of its own.
    let connection = wayland_client::Connection::connect_to_env().ok();
    if let Some(connection) = &connection {
        sherlock_ui::text_clipboard::share(connection.clone());
        iced_exwlshell::set_text_clipboard(sherlock_ui::text_clipboard::session);
    }
    let boot = move || {
        let (mut app, task) = App::new(Link::Session, open.clone());
        let window = app.open_window(window());
        (app, Task::batch([window, task]))
    };
    iced_exwlshell::daemon(boot, namespace, App::update, App::view_window)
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
        tracing::warn!(%error, "the phone application will not follow the appearance file");
    }
    receiver
}

/// An instant each second, on a thread that ends once nobody listens: a call's duration.
pub fn seconds(_: &()) -> impl Stream<Item = Instant> + use<> {
    let (sender, receiver) = mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("phone-app-seconds".into())
        .spawn(move || {
            while !sender.is_closed() {
                std::thread::sleep(Duration::from_secs(1));
                if sender.unbounded_send(Instant::now()).is_err() {
                    return;
                }
            }
        });
    if let Err(error) = started {
        tracing::warn!(%error, "a call's duration will not count");
    }
    receiver
}
