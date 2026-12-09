//! The switch between the desktop and the game mode without a new login (ADR 0062, lot J-23).
//! `sherlockos-mode` writes the mode asked for in `$XDG_RUNTIME_DIR/sherlockos-next-mode`; the
//! session script (`sherlockos-session`) exports that path as `SHERLOCKOS_NEXT_MODE`. The real
//! session looks for the file twice a second and stops the compositor when it is there, as
//! Ctrl + Alt + Backspace does, so that the programs close with it; the script reads the file,
//! then starts the compositor again in that mode. Never while the session is locked: the script
//! would end the session instead of the lock being kept (lot D-25j).

use std::{path::PathBuf, time::Duration};

use smithay::reexports::calloop::{
    LoopHandle,
    timer::{TimeoutAction, Timer},
};

use crate::State;

/// How often the file is looked for.
const EVERY: Duration = Duration::from_millis(500);

/// The variable the session script exports: the file `sherlockos-mode` writes.
pub const NEXT_MODE_VAR: &str = "SHERLOCKOS_NEXT_MODE";

/// The variable that tells the programs the mode of the session: `desktop` or `game`.
pub const MODE_VAR: &str = "SHERLOCKOS_MODE";

/// Whether the session runs in the game mode.
pub fn in_game_mode() -> bool {
    std::env::var_os(MODE_VAR).is_some_and(|mode| mode == "game")
}

/// The screen a new window goes to: the pointer's, or in the game mode the main one (lot G-04).
/// The game mode is one full-screen interface and its games, driven by a controller: the pointer
/// may have been left on any screen, and the game must open on the user's main screen.
pub fn placement<T>(game_mode: bool, pointer: Option<T>, main: Option<T>) -> Option<T> {
    match game_mode {
        true => main.or(pointer),
        false => pointer.or(main),
    }
}

/// The app id of the Games interface, which covers the whole screen in the game mode: the shell
/// toolkit cannot ask for fullscreen, so the compositor decides it from the app id.
pub const GAMES_APP_ID: &str = "sherlockos-games";

/// Whether a toplevel of `app_id` is the Games interface of a session in game mode.
pub fn covers_screen(game_mode: bool, app_id: &str) -> bool {
    game_mode && app_id == GAMES_APP_ID
}

/// The file the Games interface's Quick Access menu writes in `$XDG_RUNTIME_DIR` to ask for a
/// screenshot of the screen (lot J-29): taken, as Print Screen takes it, and the file removed.
pub const SCREENSHOT_FILE: &str = "sherlockos-screenshot-request";

/// Whether a screenshot was asked: the file is removed, so that it is taken once.
fn screenshot_asked(file: &std::path::Path) -> bool {
    std::fs::remove_file(file).is_ok()
}

/// Whether the compositor must stop now to let the session change its mode.
fn must_stop(requested: bool, locked: bool) -> bool {
    requested && !locked
}

/// Watches the file of `NEXT_MODE_VAR`, when the session script gave one.
pub fn watch(handle: &LoopHandle<'static, State>) {
    let Some(path) = std::env::var_os(NEXT_MODE_VAR).map(PathBuf::from) else {
        return;
    };
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|_| in_game_mode());
    let screenshot = runtime.as_ref().map(|dir| dir.join(SCREENSHOT_FILE));
    let timer = handle.insert_source(Timer::from_duration(EVERY), move |_, _, state| {
        // Discord's window shown or hidden as the Games interface asks (lot Q-220).
        // The game brought back in front (issue #916), before the panel: Discord shown in the
        // same turn keeps the keyboard.
        if let Some(dir) = &runtime {
            state.game_front_tick(dir);
            state.game_panel_tick(dir);
            // The other windows, for « Fenêtres » in « Accès rapide » (lot J-47).
            state.game_windows_tick(dir);
        }
        if let Some(file) = &screenshot
            && screenshot_asked(file)
            && !state.is_locked()
        {
            state.screenshot(crate::capture::Kind::Screen);
        }
        if must_stop(path.exists(), state.is_locked()) {
            tracing::info!("mode switch requested: the compositor stops");
            state.loop_signal.stop();
        }
        TimeoutAction::ToDuration(EVERY)
    });
    if let Err(err) = timer {
        tracing::warn!("no watch of the mode switch: {}", err.error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lot G-04: in the game mode, a new window (the Games interface, a game) opens on the main
    /// screen wherever the pointer is; on the desktop, on the pointer's.
    #[test]
    fn the_game_mode_places_windows_on_the_main_screen() {
        assert_eq!(
            placement(true, Some("HDMI-A-2"), Some("DP-2")),
            Some("DP-2")
        );
        assert_eq!(
            placement(false, Some("HDMI-A-2"), Some("DP-2")),
            Some("HDMI-A-2")
        );
        assert_eq!(placement(true, Some("HDMI-A-2"), None), Some("HDMI-A-2"));
        assert_eq!(placement(false, None, Some("DP-2")), Some("DP-2"));
        assert_eq!(placement::<&str>(true, None, None), None);
    }

    #[test]
    fn only_the_games_interface_in_game_mode_covers_the_screen() {
        assert!(covers_screen(true, "sherlockos-games"));
        assert!(!covers_screen(false, "sherlockos-games"));
        assert!(!covers_screen(true, "steam_app_70"));
        assert!(!covers_screen(true, "evidence"));
    }

    #[test]
    fn a_screenshot_is_asked_once() {
        let file = std::env::temp_dir().join(format!("screenshot-ask-{}", std::process::id()));
        assert!(!screenshot_asked(&file));
        std::fs::write(&file, b"").unwrap();
        assert!(screenshot_asked(&file));
        assert!(!screenshot_asked(&file), "taken once");
    }

    #[test]
    fn a_locked_session_never_stops_for_a_switch() {
        assert!(must_stop(true, false));
        assert!(!must_stop(true, true));
        assert!(!must_stop(false, false));
        assert!(!must_stop(false, true));
    }
}
