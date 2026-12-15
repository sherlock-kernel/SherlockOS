//! The application on Wayland: an `xdg_toplevel` window made by `iced_exwlshell`, as Control
//! Room's (lot CR-01). It draws its own title bar.

use iced::Task;
use iced_exwlshell::actions::IcedXdgWindowSettings;
use iced_exwlshell::reexport::PixelSize;
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use sherlock_ui::sherlock_app as look;
use sherlock_ui::theme;

use crate::app::App;
use crate::instance::Asked;

/// Desktop identifier of the application, as in `sherlock-app.desktop`.
pub const APP_ID: &str = "sherlock-app";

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

/// Runs the application until its window closes.
pub fn run(asked: Asked) -> Result<(), iced_exwlshell::Error> {
    // One Wayland connection for the whole program (lot A-47), as Inquiry's: the runtime's,
    // which the drops and the text clipboard use too, on a queue of their own (`dnd`).
    let connection = wayland_client::Connection::connect_to_env().ok();
    if let Some(connection) = &connection {
        crate::dnd::share(connection.clone());
        iced_exwlshell::set_text_clipboard(|| Box::new(crate::dnd::SessionText));
    }
    let boot = move || {
        let (mut app, task) = App::new(crate::conversations::client(), Some(asked.clone()));
        let open = app.open_window(window());
        (app, Task::batch([open, task]))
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
