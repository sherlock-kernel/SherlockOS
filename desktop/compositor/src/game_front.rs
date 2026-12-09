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
//!   minimized state, is raised and gets the keyboard; fullscreen, it stays so. Star Citizen
//!   (lot G-08) is asked for by the word `star-citizen`: its window, as Wine names it after its
//!   program (`starcitizen.exe`), else the RSI Launcher's (`rsi launcher.exe`).
//! - The game asks for it (`WM_CHANGE_STATE` to `NormalState`, `_NET_ACTIVE_WINDOW`): in the
//!   game mode, it is obeyed while the Games interface, or nothing, has the keyboard
//!   (`game_may_come_back`), as nothing of the player's is in front then.
//! - The game minimizes itself (Wine's window does when it thinks it lost the activation, at its
//!   start too) while it, the Games interface or nothing has the keyboard: it never leaves the
//!   screen, without the minimize and restore effects (a flicker at every start, seen on the
//!   reference laptop). Only `WM_STATE` says iconic, then normal after `BOUNCE_DELAY`, with the
//!   keyboard given again: what makes Wine restore it. `BOUNCES` times at most within
//!   `BOUNCE_SPAN`; past that, it is minimized as asked until the Games interface asks.
//! - The game minimizes itself under the Quick Access menu or Discord's panel, an anchored
//!   surface of the shell with the keyboard (issue #976): it stays on the screen under the panel
//!   (`hold_game`), so that the panel shows over the game and « Capture » captures the game, not
//!   the Games interface behind it. `WM_STATE` goes iconic, as it asked, then normal again after
//!   `BOUNCE_DELAY`, without the keyboard: Wine restores the window and draws it again (iconic,
//!   Proton shows it black). Once per opening of the panel: minimized again under it, it stays
//!   iconic, no loop. It is normal for X again when it gets the keyboard back (`release_held`).

use std::cell::{Cell, RefCell};
use std::io::Read as _;
use std::path::Path;
use std::time::{Duration, Instant};

use smithay::{
    desktop::Window,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::IsAlive as _,
    xwayland::X11Surface,
};

use crate::{State, focus::KeyboardFocus};

/// The file the Games interface writes to bring the game back.
pub const REQUEST_FILE: &str = "sherlockos-game-front";

/// The longest request read, in bytes.
const MAX_REQUEST: u64 = 32;

/// The longest environment read from a game's process, in bytes.
const MAX_ENVIRON: u64 = 256 * 1024;

/// How long a game that minimized itself stays so before it comes back.
pub const BOUNCE_DELAY: Duration = Duration::from_millis(400);
/// How many times a game comes back by itself within `BOUNCE_SPAN`: never a loop.
const BOUNCES: usize = 3;
const BOUNCE_SPAN: Duration = Duration::from_secs(20);

/// When a game's window last came back by itself.
#[derive(Default)]
struct Bounces(RefCell<Vec<Instant>>);

/// A game kept on the screen under a panel (`hold_game`): whether it is iconic for X, and whether
/// it was already made normal again under this panel.
#[derive(Default)]
struct Held {
    iconic: Cell<bool>,
    restored: Cell<bool>,
}

/// Star Citizen's window, as Wine names an X11 window after its Windows program (lot G-08).
pub const STAR_CITIZEN: &str = "starcitizen.exe";
/// The RSI Launcher's window, which starts Star Citizen.
pub const RSI_LAUNCHER: &str = "rsi launcher.exe";
/// The word of a request for Star Citizen, in place of a Steam app id.
pub const STAR_CITIZEN_REQUEST: &str = "star-citizen";

/// The game a request of the Games interface names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// A game Steam started: its app id.
    Steam(u32),
    /// Star Citizen, started by the RSI Launcher (lot G-08).
    StarCitizen,
}

/// Whether one of `names` is a game: one Steam started (`steam_app_<id>`), or Star Citizen.
pub fn names_a_game<'a>(names: impl IntoIterator<Item = &'a str>) -> bool {
    names.into_iter().any(|name| {
        (name
            .get(..10)
            .is_some_and(|start| start.eq_ignore_ascii_case("steam_app_"))
            && name.len() > 10)
            || name.eq_ignore_ascii_case(STAR_CITIZEN)
    })
}

/// Whether a game that minimizes itself comes back: in the game mode, while the game itself,
/// the Games interface or nothing has the keyboard.
pub fn bounces_back(game_mode: bool, game: bool, keyboard: Front, own: bool) -> bool {
    game_mode && game && (own || matches!(keyboard, Front::Nothing | Front::GamesInterface))
}

/// The game a request names: a Steam app id, or `star-citizen`.
pub fn parse(text: &str) -> Option<Request> {
    let text = text.trim();
    if text == STAR_CITIZEN_REQUEST {
        return Some(Request::StarCitizen);
    }
    text.parse().ok().filter(|id| *id != 0).map(Request::Steam)
}

/// Whether one of `names`, an X11 class and instance, is the window `request` names: for Star
/// Citizen, the program `exe` (the game's, or its launcher's).
fn names_request<'a>(
    request: Request,
    exe: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> bool {
    match request {
        Request::Steam(appid) => names_game(appid, names),
        Request::StarCitizen => names.into_iter().any(|n| n.eq_ignore_ascii_case(exe)),
    }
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

/// Whether a process environment was given by Steam to a game: `SteamAppId` set, not 0.
pub fn environ_names_a_game(environ: &[u8]) -> bool {
    environ.split(|b| *b == 0).any(|var| {
        var.strip_prefix(b"SteamAppId=")
            .is_some_and(|id| !id.is_empty() && id != b"0")
    })
}

/// Whether a game that minimizes itself stays on the screen, iconic for X only: in the game
/// mode, under an anchored surface of the shell with the keyboard (issue #976).
pub fn held_under_panel(game_mode: bool, game: bool, keyboard: Front) -> bool {
    game_mode && game && keyboard == Front::Panel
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
    /// An anchored surface of the shell: the Quick Access menu, Discord's panel.
    Panel,
    /// Another window.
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

/// Whether the process of the X11 window `surface` was started by Steam for a game.
pub(crate) fn started_for_a_game(surface: &X11Surface) -> bool {
    let Some(file) =
        pid(surface).and_then(|pid| std::fs::File::open(format!("/proc/{pid}/environ")).ok())
    else {
        return false;
    };
    let mut environ = Vec::new();
    file.take(MAX_ENVIRON).read_to_end(&mut environ).is_ok() && environ_names_a_game(&environ)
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
        let focus = self.seat.get_keyboard().and_then(|k| k.current_focus());
        match focus {
            None => return Front::Nothing,
            Some(KeyboardFocus::Wayland(surface)) if self.layer_for(&surface).is_some() => {
                return Front::Panel;
            }
            Some(_) => {}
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

    /// Whether `window`, minimizing itself now, comes back by itself (`bounces_back`), within
    /// its count.
    pub(crate) fn game_comes_back_after_minimize(&self, window: &Window) -> bool {
        let Some(surface) = window.x11_surface() else {
            return false;
        };
        let own = self.focused_window().as_ref() == Some(window);
        let game = names_a_game([surface.class().as_str(), surface.instance().as_str()]);
        if !bounces_back(crate::mode_switch::in_game_mode(), game, self.front(), own) {
            return false;
        }
        let bounces = window.user_data().get_or_insert(Bounces::default);
        let mut times = bounces.0.borrow_mut();
        times.retain(|at| at.elapsed() < BOUNCE_SPAN);
        if times.len() >= BOUNCES {
            tracing::info!("the game minimized itself again: left minimized");
            return false;
        }
        times.push(Instant::now());
        true
    }

    /// Whether `window`, minimizing itself now, stays on the screen under a panel
    /// (`held_under_panel`).
    pub(crate) fn game_held_under_panel(&self, window: &Window) -> bool {
        let Some(surface) = window.x11_surface() else {
            return false;
        };
        let game = names_a_game([surface.class().as_str(), surface.instance().as_str()]);
        held_under_panel(crate::mode_switch::in_game_mode(), game, self.front())
    }

    /// The game `window` asked to be minimized under a panel: shown in place, without the
    /// keyboard. Iconic for X, as it asked, then normal again after `BOUNCE_DELAY`, still without
    /// the keyboard, once per opening of the panel: Wine draws a minimized window black.
    pub(crate) fn hold_game(&mut self, window: &Window) {
        if let Some(surface) = window.x11_surface() {
            self.x11_wm_state(surface, true);
        }
        let held = window.user_data().get_or_insert(Held::default);
        held.iconic.set(true);
        let restore = !held.restored.replace(true);
        tracing::info!(
            title = State::title(window),
            restore,
            "the game minimized itself under a panel: kept on the screen"
        );
        self.queue_redraw();
        if !restore {
            return;
        }
        let window = window.clone();
        let timer = Timer::from_duration(BOUNCE_DELAY);
        let inserted = self.loop_handle.insert_source(timer, move |_, _, state| {
            let held = window.user_data().get::<Held>();
            if window.alive()
                && !state.is_minimized(&window)
                && held.is_some_and(|h| h.iconic.replace(false))
                && let Some(surface) = window.x11_surface()
            {
                tracing::info!(
                    title = State::title(&window),
                    "the game under a panel: normal again, drawn"
                );
                state.x11_wm_state(surface, false);
            }
            TimeoutAction::Drop
        });
        if let Err(err) = inserted {
            tracing::warn!("the game under the panel stays iconic: {}", err.error);
        }
    }

    /// Whether `window` is a game kept on the screen under a panel, iconic for X.
    pub fn is_held(&self, window: &Window) -> bool {
        window
            .user_data()
            .get::<Held>()
            .is_some_and(|h| h.iconic.get())
    }

    /// `window` gets the keyboard or is minimized: no longer held, and a next panel may make it
    /// normal again once more. Getting the keyboard while iconic, it is normal again for X
    /// first, as `activate` does for a minimized window: Wine restores its window on that change.
    pub(crate) fn release_held(&self, window: &Window, focused: bool) {
        let Some(held) = window.user_data().get::<Held>() else {
            return;
        };
        held.restored.set(false);
        if held.iconic.replace(false)
            && focused
            && let Some(surface) = window.x11_surface()
        {
            self.x11_wm_state(surface, false);
        }
    }

    /// The game `window` asked to be minimized and comes back: it stays shown, in place; only
    /// `WM_STATE` goes iconic, then normal after `BOUNCE_DELAY` with the keyboard given again.
    /// If something of the player's came in front meanwhile, it is minimized as it asked.
    pub(crate) fn bounce_game(&mut self, window: Window) {
        if let Some(surface) = window.x11_surface() {
            self.x11_wm_state(surface, true);
        }
        let timer = Timer::from_duration(BOUNCE_DELAY);
        let inserted = self.loop_handle.insert_source(timer, move |_, _, state| {
            if !window.alive() || state.is_minimized(&window) {
                return TimeoutAction::Drop;
            }
            let own = state.focused_window().as_ref() == Some(&window);
            if own || matches!(state.front(), Front::Nothing | Front::GamesInterface) {
                tracing::info!(
                    title = State::title(&window),
                    "the game minimized itself: brought back"
                );
                if let Some(surface) = window.x11_surface() {
                    state.x11_wm_state(surface, false);
                }
                if own {
                    // Its keyboard kept: `WM_TAKE_FOCUS` again, now that it is normal.
                    state.x11_focused();
                } else {
                    state.focus(Some(window.clone()));
                }
            } else if state.front() == Front::Panel {
                state.hold_game(&window);
            } else {
                state.minimize(&window);
            }
            TimeoutAction::Drop
        });
        if let Err(err) = inserted {
            tracing::warn!("the game is not brought back: {}", err.error);
        }
    }

    /// The managed X11 windows of the game `request` names: by their names, else by their
    /// process (Steam's game) or the RSI Launcher's (Star Citizen).
    fn game_windows(&self, request: Request) -> Vec<Window> {
        let managed = || {
            self.space.elements().filter(|w| {
                w.x11_surface()
                    .is_some_and(|s| !s.is_override_redirect() && s.is_mapped())
            })
        };
        let named = |exe: &str| -> Vec<Window> {
            managed()
                .filter(|w| {
                    w.x11_surface().is_some_and(|s| {
                        names_request(request, exe, [s.class().as_str(), s.instance().as_str()])
                    })
                })
                .cloned()
                .collect()
        };
        let found = named(STAR_CITIZEN);
        let appid = match request {
            _ if !found.is_empty() => return found,
            Request::StarCitizen => return named(RSI_LAUNCHER),
            Request::Steam(appid) => appid,
        };
        managed()
            .filter(|w| {
                w.x11_surface()
                    .and_then(pid)
                    .is_some_and(|pid| process_of_game(pid, appid))
            })
            .cloned()
            .collect()
    }

    /// Brings the window of the game `request` names back in front: out of its minimized
    /// state, raised, with the keyboard. Its main window first: the one without a parent, the
    /// largest. Whether one was found.
    pub fn bring_game_forward(&mut self, request: Request) -> bool {
        let mut windows = self.game_windows(request);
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
            tracing::info!(?request, "no window of the game to bring back");
            return false;
        };
        tracing::info!(
            ?request,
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
            Some(request) => {
                self.bring_game_forward(request);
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
        assert_eq!(parse("1222140\n"), Some(Request::Steam(1_222_140)));
        assert_eq!(parse(" 70 "), Some(Request::Steam(70)));
        assert_eq!(parse("0"), None);
        assert_eq!(parse("steam_app_70"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn a_request_names_star_citizen_and_its_launcher() {
        assert_eq!(parse("star-citizen\n"), Some(Request::StarCitizen));
        assert_eq!(parse("Star-Citizen"), None);
        let names = ["starcitizen.exe", "starcitizen.exe"];
        assert!(names_request(Request::StarCitizen, STAR_CITIZEN, names));
        assert!(!names_request(Request::Steam(70), STAR_CITIZEN, names));
        assert!(names_request(
            Request::StarCitizen,
            RSI_LAUNCHER,
            ["rsi launcher.exe", "RSI Launcher.exe"]
        ));
        assert!(!names_request(
            Request::StarCitizen,
            STAR_CITIZEN,
            ["rsi launcher.exe", ""]
        ));
        assert!(names_request(
            Request::Steam(70),
            STAR_CITIZEN,
            ["steam_app_70", ""]
        ));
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
        assert!(environ_names_a_game(b"HOME=/home/a\0SteamAppId=70\0"));
        assert!(!environ_names_a_game(b"SteamAppId=0\0SteamAppId=\0"));
        assert!(!environ_names_a_game(b"XSteamAppId=70\0"));
    }

    #[test]
    fn a_game_that_minimizes_itself_bounces_back_only_in_the_game_mode() {
        assert!(names_a_game(["steam_app_1222140", ""]));
        assert!(!names_a_game(["steam_app_", "steam", "discord"]));
        assert!(
            names_a_game(["starcitizen.exe", "StarCitizen.exe"]),
            "lot G-08"
        );
        assert!(
            !names_a_game(["rsi launcher.exe", "rsi launcher.exe"]),
            "the launcher is not the game"
        );
        assert!(
            bounces_back(true, true, Front::Other, true),
            "it had the keyboard"
        );
        assert!(bounces_back(true, true, Front::Nothing, false));
        assert!(bounces_back(true, true, Front::GamesInterface, false));
        assert!(
            !bounces_back(true, true, Front::Panel, false),
            "under the Quick Access menu or Discord: held instead"
        );
        assert!(
            !bounces_back(true, true, Front::Other, false),
            "a question of Steam"
        );
        assert!(
            !bounces_back(true, false, Front::Nothing, false),
            "not a game"
        );
        assert!(
            !bounces_back(false, true, Front::Nothing, true),
            "the desktop"
        );
    }

    /// Issue #976: under the Quick Access menu, the game stayed minimized, and the panel showed
    /// over the Games interface; « Capture » captured the interface.
    #[test]
    fn a_game_that_minimizes_itself_under_a_panel_stays_on_the_screen() {
        assert!(held_under_panel(true, true, Front::Panel));
        assert!(
            !held_under_panel(true, true, Front::Other),
            "another window"
        );
        assert!(
            !held_under_panel(true, true, Front::Nothing),
            "bounces back"
        );
        assert!(!held_under_panel(true, true, Front::GamesInterface));
        assert!(!held_under_panel(true, false, Front::Panel), "not a game");
        assert!(!held_under_panel(false, true, Front::Panel), "the desktop");
    }

    #[test]
    fn a_game_comes_back_by_itself_only_over_the_games_interface() {
        assert!(game_may_come_back(true, Front::Nothing));
        assert!(game_may_come_back(true, Front::GamesInterface));
        assert!(
            !game_may_come_back(true, Front::Panel),
            "the Quick Access menu, Discord"
        );
        assert!(
            !game_may_come_back(true, Front::Other),
            "a question of Steam"
        );
        assert!(!game_may_come_back(false, Front::Nothing), "the desktop");
        assert!(!game_may_come_back(false, Front::GamesInterface));
    }
}
