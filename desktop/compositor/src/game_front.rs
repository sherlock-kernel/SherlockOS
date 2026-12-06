//! The game running brought back in front (issue #916, lot Q-229). In the game mode, a game
//! whose window loses the keyboard often minimizes itself (Proton games do), and the game mode
//! has no dock to bring it back: the player was left on the Games interface, the game running
//! out of sight.
//!
//! - The Games interface asks for it: « Revenir au jeu », « Jouer » on the game running, the
//!   Quick Access menu closed while it runs. It writes the game's Steam app id in
//!   `$XDG_RUNTIME_DIR/sherlockos-game-front`, read twice a second with the other requests of
//!   the game mode (`mode_switch.rs`). The game's window (X11 class or instance
//!   `steam_app_<id>`, as Proton and Steam's runtime name it, or else a window whose process
//!   was started by Steam for that game, `SteamAppId=<id>` in its environment) comes out of its
//!   minimized state, is raised and gets the keyboard; fullscreen, it stays so.
//! - The game asks for it (`WM_CHANGE_STATE` to `NormalState`, `_NET_ACTIVE_WINDOW`): in the
//!   game mode, it is obeyed while the Games interface, or nothing, has the keyboard
//!   (`game_may_come_back`), as nothing of the player's is in front then.

use std::io::Read as _;
use std::path::Path;

use smithay::{desktop::Window, xwayland::X11Surface};

use crate::State;

/// The file the Games interface writes to bring the game back.
pub const REQUEST_FILE: &str = "sherlockos-game-front";

/// The longest request read, in bytes.
const MAX_REQUEST: u64 = 32;

/// The longest environment read from a game's process, in bytes.
const MAX_ENVIRON: u64 = 256 * 1024;

/// The Steam app id a request names.
pub fn parse(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|id| *id != 0)
}

/// Whether one of `names`, an X11 class and instance, is the one Steam gives to `appid`'s
/// window (`steam_app_<id>`).
pub fn names_game<'a>(appid: u32, names: impl IntoIterator<Item = &'a str>) -> bool {
    let own = format!("steam_app_{appid}");
    names
        .into_iter()
        .any(|name| name.eq_ignore_ascii_case(&own))
}

/// Whether a process environment (`/proc/<pid>/environ`) is the one Steam gives to `appid`.
pub fn environ_names_game(appid: u32, environ: &[u8]) -> bool {
    let own = format!("SteamAppId={appid}");
    environ.split(|b| *b == 0).any(|var| var == own.as_bytes())
}

/// Whether a game's own request to come back is obeyed: in the game mode, while the Games
/// interface has the keyboard, or nothing has it (the game minimized, nothing else shown). A
/// layer surface with the keyboard (the Quick Access menu) keeps it.
pub fn game_may_come_back(game_mode: bool, keyboard: Front) -> bool {
    game_mode && matches!(keyboard, Front::Nothing | Front::GamesInterface)
}

/// What has the keyboard, for `game_may_come_back`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Front {
    Nothing,
    GamesInterface,
    /// Another window, or a layer surface.
    Other,
}

/// Whether the process `pid` was started by Steam for `appid`.
fn process_of_game(pid: u32, appid: u32) -> bool {
    let Ok(file) = std::fs::File::open(format!("/proc/{pid}/environ")) else {
        return false;
    };
    let mut environ = Vec::new();
    file.take(MAX_ENVIRON).read_to_end(&mut environ).is_ok() && environ_names_game(appid, &environ)
}

/// The process of an X11 window, as the X server knows it first (`steam.rs` says why).
fn pid(surface: &X11Surface) -> Option<u32> {
    surface
        .get_client_pid()
        .ok()
        .filter(|pid| *pid != 0)
        .or_else(|| surface.pid())
}

impl State {
    /// What has the keyboard, for a game that asks to come back.
    pub(crate) fn front(&self) -> Front {
        let keyboard = self.seat.get_keyboard();
        if keyboard.and_then(|k| k.current_focus()).is_none() {
            return Front::Nothing;
        }
        match self.focused_window() {
            Some(window)
                if crate::shell::app_id(&window) == crate::mode_switch::GAMES_APP_ID
                    && window.x11_surface().is_none() =>
            {
                Front::GamesInterface
            }
            _ => Front::Other,
        }
    }

    /// The managed X11 windows of the game `appid`: by their names, else by their process.
    fn game_windows(&self, appid: u32) -> Vec<Window> {
        let managed = || {
            self.space.elements().filter(|w| {
                w.x11_surface()
                    .is_some_and(|s| !s.is_override_redirect() && s.is_mapped())
            })
        };
        let named: Vec<Window> = managed()
            .filter(|w| {
                w.x11_surface()
                    .is_some_and(|s| names_game(appid, [s.class().as_str(), s.instance().as_str()]))
            })
            .cloned()
            .collect();
        if !named.is_empty() {
            return named;
        }
        managed()
            .filter(|w| {
                w.x11_surface()
                    .and_then(pid)
                    .is_some_and(|pid| process_of_game(pid, appid))
            })
            .cloned()
            .collect()
    }

    /// Brings the window of the game `appid` back in front: out of its minimized state, raised,
    /// with the keyboard. Its main window first: the one without a parent, the largest.
    /// Whether one was found.
    pub fn bring_game_forward(&mut self, appid: u32) -> bool {
        let mut windows = self.game_windows(appid);
        let parentless = |w: &Window| {
            w.x11_surface()
                .is_some_and(|s| s.is_transient_for().is_none())
        };
        if windows.iter().any(parentless) {
            windows.retain(parentless);
        }
        let main = windows
            .iter()
            .max_by_key(|w| {
                let size = w.geometry().size;
                i64::from(size.w) * i64::from(size.h)
            })
            .cloned();
        let Some(window) = main else {
            tracing::info!(appid, "no window of the game to bring back");
            return false;
        };
        tracing::info!(
            appid,
            title = State::title(&window),
            "the game is brought back"
        );
        self.activate(&window);
        true
    }

    /// Reads the Games interface's request in `runtime`, if any, and brings the game back.
    pub fn game_front_tick(&mut self, runtime: &Path) {
        let file = runtime.join(REQUEST_FILE);
        let Ok(opened) = std::fs::File::open(&file) else {
            return;
        };
        let mut text = String::new();
        let read = opened.take(MAX_REQUEST).read_to_string(&mut text);
        let _ = std::fs::remove_file(&file);
        match read.ok().and_then(|_| parse(&text)) {
            Some(appid) => {
                self.bring_game_forward(appid);
            }
            None => tracing::warn!("a request to bring the game back that names none"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_names_a_steam_app() {
        assert_eq!(parse("1222140\n"), Some(1_222_140));
        assert_eq!(parse(" 70 "), Some(70));
        assert_eq!(parse("0"), None);
        assert_eq!(parse("steam_app_70"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn the_game_is_found_by_its_class_or_its_environment() {
        assert!(names_game(70, ["steam_app_70", "steam_app_70"]));
        assert!(names_game(70, ["Steam_App_70", ""]));
        assert!(!names_game(70, ["steam_app_700", "steam_app_7"]));
        assert!(!names_game(70, ["steam", "steamwebhelper"]));
        assert!(environ_names_game(70, b"HOME=/home/a\0SteamAppId=70\0"));
        assert!(!environ_names_game(70, b"SteamAppId=700\0"));
        assert!(!environ_names_game(70, b"XSteamAppId=70\0"));
        assert!(!environ_names_game(70, b""));
    }

    #[test]
    fn a_game_comes_back_by_itself_only_over_the_games_interface() {
        assert!(game_may_come_back(true, Front::Nothing));
        assert!(game_may_come_back(true, Front::GamesInterface));
        assert!(
            !game_may_come_back(true, Front::Other),
            "the Quick Access menu, Discord, a question of Steam"
        );
        assert!(!game_may_come_back(false, Front::Nothing), "the desktop");
        assert!(!game_may_come_back(false, Front::GamesInterface));
    }
}
