//! The interface on Wayland: one `xdg_toplevel` window made by `iced_exwlshell`, maximized. In
//! the game mode's session nothing else is on the screen, so it covers it; the compositor shows
//! it full screen there (lot J-23). On the desktop it opens at `WINDOW`, then maximizes (lot
//! Q-210): without a size, the runtime would open it at 300 by 300.

use iced::Task;
use iced::futures::channel::mpsc::{self, UnboundedReceiver};
use iced_exwlshell::actions::IcedXdgWindowSettings;
use iced_exwlshell::reexport::PixelSize;
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use sherlock_ui::theme;

use crate::app::App;

/// The window's app id, which the compositor knows the Games interface by.
pub const APP_ID: &str = "sherlockos-games";

pub(crate) fn window() -> IcedXdgWindowSettings {
    let (width, height) = sherlock_ui::games::WINDOW;
    IcedXdgWindowSettings {
        // Surface-local (logical) pixels: the runtime scales them to the output.
        size: PixelSize::try_px(width as u32, height as u32),
        client_side_decorations: true,
        app_id: Some(APP_ID.to_owned()),
        ..IcedXdgWindowSettings::default()
    }
}

/// Runs the interface until its window closes.
pub fn run(session: bool) -> Result<(), iced_exwlshell::Error> {
    apply_appearance();
    let boot = move || {
        let (mut app, task) = App::new(session);
        let open = app.open_window(window());
        (app, Task::batch([open, task]))
    };
    iced_exwlshell::daemon(boot, namespace, App::update, App::view_window)
        .title(|_: &App, _| Some(sherlock_ui::games::text::TITLE.get().to_owned()))
        .theme(|_: &App, _| Some(theme::window_theme()))
        // Transparent: the Quick Access menu's surface lets the game show through; the main
        // window draws its own background.
        .style(|_: &App, _| iced::theme::Style {
            background_color: sherlock_ui::color::TRANSPARENT.into(),
            text_color: sherlock_ui::color::palette().text_primary.into(),
        })
        .subscription(App::subscription)
        .scale_factor(|app: &App, _| app.scale_factor())
        .settings(settings())
        .wl_settings(wl_settings())
        .run()
}

/// On the shell socket, the only one where the compositor offers anchored surfaces (lot D-46):
/// the Quick Access menu and the toast over a game are such surfaces, and never opened on the
/// session's ordinary socket (issue #973). Its windows are the same there.
fn wl_settings() -> ExWlSettings {
    ExWlSettings {
        with_connection: Some(shell_protocol::connect.into()),
        layer_settings: LayerShellSettings {
            start_mode: StartMode::Background,
            ..LayerShellSettings::default()
        },
        ..ExWlSettings::default()
    }
}

fn namespace() -> String {
    APP_ID.to_owned()
}

fn settings() -> iced::Settings {
    use sherlock_ui::typography;
    iced::Settings {
        fonts: typography::FONTS.map(std::borrow::Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: typography::ui_size().into(),
        ..iced::Settings::default()
    }
}

/// The themes of the appearance file at `path`, live (`appearance_config::follow_themes`, lot
/// UX-03). Following it also applies the Accessibility settings to the process, among them
/// « Réduire les animations »: until this lot the program read neither.
pub fn appearance(path: &std::path::PathBuf) -> UnboundedReceiver<sherlock_ui::color::Theme> {
    let (sender, receiver) = mpsc::unbounded();
    let path = std::path::Path::new(path).to_owned();
    let follow =
        appearance_config::follow_themes(path, move |theme| sender.unbounded_send(theme).is_ok());
    if let Err(error) = follow {
        tracing::warn!(%error, "the appearance file will not be followed");
    }
    receiver
}

/// The theme and the Accessibility settings of the appearance file, before the first frame:
/// a light session never shows a dark frame at start, and nothing moves that should not.
pub fn apply_appearance() {
    let Some(path) = appearance_config::path() else {
        return;
    };
    if let Ok((config, _)) = appearance_config::AppearanceConfig::load(&path) {
        config.accessibility.apply();
    }
    sherlock_ui::color::set_active(appearance_config::theme_now(&path));
}

#[cfg(test)]
mod tests {
    /// Issue #973: on the session's ordinary socket the compositor offers no
    /// `zwlr_layer_shell_v1`, and « Accès rapide » never opened.
    #[test]
    fn the_interface_connects_on_the_shell_socket() {
        assert!(super::wl_settings().with_connection.is_some());
    }
}
