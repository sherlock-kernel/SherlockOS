//! Supplies on Wayland: an `xdg_toplevel` window made by `iced_exwlshell`, as the Lab's. It
//! draws its own title bar.

use std::path::{Path, PathBuf};

use app_catalog::Locations;
use iced::Task;
use iced::futures::channel::mpsc::{self, UnboundedReceiver};
use iced_exwlshell::actions::IcedXdgWindowSettings;
use iced_exwlshell::reexport::PixelSize;
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use sherlock_ui::color::Theme;
use sherlock_ui::store as look;
use sherlock_ui::theme;

use crate::app::App;

/// Desktop identifier of the application, as in `supplies.desktop`.
pub const APP_ID: &str = "supplies";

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

/// Where icons are looked for by name: the session's themes, SherlockOS's first, as the
/// Applications view (`icon_theme::session_lookup`), in their `Applications` folders.
pub fn lookup() -> icon_theme::Lookup {
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    let dirs = mime_apps::Dirs::from_env(&home);
    let data: Vec<PathBuf> = dirs.data().cloned().collect();
    let theme = icon_theme::user_theme(&dirs.config_home);
    icon_theme::session_lookup(&data, Some(&home), theme.as_deref()).context("Applications")
}

/// Runs Supplies until its window closes, on the sheet of `sheet` when given (`--app <id>`).
pub fn run(sheet: Option<String>) -> Result<(), iced_exwlshell::Error> {
    let boot = move || {
        let (mut app, task) = App::new(
            Locations::system(),
            Some(lookup()),
            crate::system::Paths::session(),
        );
        app.asked = sheet.clone();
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
        tracing::warn!(%error, "Supplies will not follow the appearance file");
    }
    receiver
}

/// Opens Control Room's page « Mises à jour » (`control-room --page updates`): whether it
/// started. Its end is waited for on a thread of its own, so that it leaves no zombie.
/// Opens Control Room at `page` (`updates`, `modules`).
pub fn open_control_room(page: &str) -> bool {
    let mut command = std::process::Command::new("control-room");
    // Its own renderer choice, made from the user's environment (lot Q-294).
    sherlock_ui::gpu::for_child(&mut command);
    let started = command
        .args(["--page", page])
        .stdin(std::process::Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("control-room".into())
                .spawn(move || child.wait());
            true
        }
        Err(error) => {
            tracing::warn!(%error, "Control Room did not start");
            false
        }
    }
}

/// A tick every `app::act::TICK`, while a run is followed: on a thread of its own, which ends
/// with the subscription.
pub fn ticks() -> UnboundedReceiver<()> {
    let (sender, receiver) = mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("store-ticks".into())
        .spawn(move || {
            while !sender.is_closed() {
                std::thread::sleep(crate::app::TICK);
                if sender.unbounded_send(()).is_err() {
                    return;
                }
            }
        });
    if let Err(error) = started {
        tracing::warn!(%error, "the run will not be followed");
    }
    receiver
}
