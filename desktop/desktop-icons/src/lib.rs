//! The desktop's icons (lot DK-01, ADR 0076): the files of the desktop folder on a grid over
//! the wallpaper, as the Finder's desktop. A program of its own, anchored to the four edges of
//! the main screen on layer-shell's background layer, under every window; the compositor still
//! draws the wallpaper behind it. Its file operations, icons, thumbnails and watching are
//! Evidence's. See `docs/desktop.md`.

pub mod actions;
pub mod app;
pub mod commands;
pub mod downloads;
pub mod drop;
pub mod grid;
pub mod items;
pub mod label;
pub mod launchers;
pub mod menu;
pub mod pictures;
pub mod places;
pub mod positions;
pub mod view;

use iced::Settings;
use iced_exwlshell::reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use iced_exwlshell::shell::{ShellInfo, ShellType};
use sherlock_ui::{color, theme, typography};

use app::{Desktop, Message, Sources};

/// Name of the layer-shell surface, readable by the compositor: it puts it on the main screen
/// (`MAIN_SCREEN_LAYERS`) and keeps it there.
pub const NAMESPACE: &str = "desktop";

/// The surface: the whole work area of the screen, under the windows. Its exclusive zone is
/// neutral, so the compositor gives it the screen less the bar and the dock; the keyboard comes
/// with a click on it.
pub fn surface() -> LayerShellSettings {
    LayerShellSettings {
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        layer: Layer::Background,
        size: LayerSize::FILL,
        exclusive_zone: 0,
        keyboard_interactivity: KeyboardInteractivity::OnDemand,
        start_mode: StartMode::Active,
        ..LayerShellSettings::default()
    }
}

/// iced settings: sherlock-ui fonts and interface text size.
pub fn settings() -> Settings {
    Settings {
        fonts: typography::FONTS.map(std::borrow::Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: typography::ui_size().into(),
        ..Settings::default()
    }
}

/// Runs the desktop until the session ends.
pub fn run() -> Result<(), iced_exwlshell::Error> {
    sherlock_ui::raster::draw_in_background();
    // One Wayland connection, on the shell socket: the runtime's, which the clipboard of
    // files shared with Evidence and the text of the rename field use too (lot DK-02), on a
    // queue of their own, as in Evidence (lot Q-63).
    let connection = shell_protocol::connect().ok();
    match &connection {
        Some(connection) => {
            evidence::dnd::share(connection.clone());
            iced_exwlshell::set_text_clipboard(|| Box::new(evidence::dnd::SessionText));
        }
        None => iced_exwlshell::disable_clipboard(),
    }
    if let Some(path) = appearance_config::path() {
        color::set_active(appearance_config::theme_now(&path));
    }
    let boot = || {
        let mut desktop = Desktop::new(Sources::session());
        let task = desktop.boot();
        (desktop, task)
    };
    iced_exwlshell::daemon(boot, namespace, Desktop::update, Desktop::view)
        .theme(|_: &Desktop, _| Some(theme::theme()))
        .style(|_, _| iced::theme::Style {
            background_color: color::TRANSPARENT.into(),
            text_color: color::palette().text_primary.into(),
        })
        .subscription(Desktop::subscription)
        .on_new_shell(|info: ShellInfo| {
            (info.shell == ShellType::LayerShell).then_some(Message::Surface(info.window))
        })
        .settings(settings())
        .wl_settings(ExWlSettings {
            // On the shell socket, the only one that offers anchored surfaces (lot D-46).
            with_connection: connection.map(Into::into),
            layer_settings: surface(),
            ..ExWlSettings::default()
        })
        .run()
}

fn namespace() -> String {
    String::from(NAMESPACE)
}
