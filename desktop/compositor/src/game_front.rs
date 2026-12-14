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
//!   program (`starcitizen.exe`), else the RSI Launcher's (`rsi launcher.exe`). Any other game
//!   running (Heroic's, Prism Launcher's Minecraft, a game added by hand, lot G-14) is asked for
//!   by its processes, one per line: `pid <pid>` and `exe <program>`. Its window is the one whose
//!   process is one of them or was started by one of them (a parent up the tree), else the one
//!   Wine names after one of the programs.
//! - A window is a game's (`is_game`) by its name (`steam_app_<id>`, Star Citizen's) or by its
//!   process's environment, read once: `SteamAppId` (Steam), `HEROIC_APP_NAME` (Heroic),
//!   `SHERLOCKOS_GAME` (a game added by hand), `INST_ID` with `INST_MC_DIR` (Prism Launcher's
//!   Minecraft), all handed down to a game's processes.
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

/// The longest request read, in bytes: a game's processes, one per line.
const MAX_REQUEST: u64 = 8 * 1024;
/// Processes and programs of a request kept, at most.
const MAX_NAMED: usize = 256;
/// How far up the tree of processes a window's process is looked at.
const MAX_ANCESTORS: usize = 32;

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A game Steam started: its app id.
    Steam(u32),
    /// Star Citizen, started by the RSI Launcher (lot G-08).
    StarCitizen,
    /// Any other game running, by its processes (lot G-14).
    Processes(Processes),
}

/// The processes of a game running, as the Games interface read them from its launcher.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Processes {
    /// Its processes' ids, never 0 nor 1.
    pub pids: Vec<u32>,
    /// Its Windows programs, as Wine names their windows (`game.exe`), in lower case.
    pub programs: Vec<String>,
}

impl Processes {
    /// Whether the window of the process `pid`, whose parents are `ancestors` (nearest first),
    /// known by `names` (its X11 class and instance), is this game's.
    pub fn owns<'a>(
        &self,
        pid: Option<u32>,
        ancestors: impl IntoIterator<Item = u32>,
        names: impl IntoIterator<Item = &'a str>,
    ) -> bool {
        pid.is_some_and(|pid| {
            self.pids.contains(&pid)
                || ancestors
                    .into_iter()
                    .take(MAX_ANCESTORS)
                    .any(|a| self.pids.contains(&a))
        }) || names
            .into_iter()
            .any(|n| self.programs.iter().any(|p| p.eq_ignore_ascii_case(n)))
    }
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

/// The game a request names: a Steam app id, `star-citizen`, or lines of `pid <pid>` and
/// `exe <program>` (lot G-14).
pub fn parse(text: &str) -> Option<Request> {
    let text = text.trim();
    if text == STAR_CITIZEN_REQUEST {
        return Some(Request::StarCitizen);
    }
    if let Ok(id) = text.parse::<u32>() {
        return (id != 0).then_some(Request::Steam(id));
    }
    let mut processes = Processes::default();
    for line in text.lines().take(MAX_NAMED) {
        match line.trim().split_once(' ') {
            Some(("pid", pid)) => {
                if let Ok(pid) = pid.trim().parse::<u32>()
                    && pid > 1
                    && !processes.pids.contains(&pid)
                {
                    processes.pids.push(pid);
                }
            }
            Some(("exe", program)) => {
                let program = program.trim().to_ascii_lowercase();
                let fit = program.len() > 4
                    && program.len() <= 255
                    && program.ends_with(".exe")
                    && !program.contains(['/', '\\'])
                    && !program.chars().any(char::is_control);
                if fit && !processes.programs.contains(&program) {
                    processes.programs.push(program);
                }
            }
            _ => {}
        }
    }
    (!processes.pids.is_empty() || !processes.programs.is_empty())
        .then_some(Request::Processes(processes))
}

/// Whether one of `names`, an X11 class and instance, is the window `request` names: for Star
/// Citizen, the program `exe` (the game's, or its launcher's).
fn names_request<'a>(
    request: &Request,
    exe: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> bool {
    match request {
        Request::Steam(appid) => names_game(*appid, names),
        Request::StarCitizen => names.into_iter().any(|n| n.eq_ignore_ascii_case(exe)),
        Request::Processes(_) => false,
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

/// Whether a process environment was given to a game by its launcher: `SteamAppId` set, not 0
/// (Steam); `HEROIC_APP_NAME` (Heroic); `SHERLOCKOS_GAME` (a game added by hand, lot G-10);
/// `INST_ID` and `INST_MC_DIR` (Prism Launcher's Minecraft, lot G-09); `SHERLOCKOS_LAUNCHER`
/// (a program of a Windows launcher's prefix, lot G-16: the launcher's own windows are
/// companions, which `is_game` leaves out).
pub fn environ_names_a_game(environ: &[u8]) -> bool {
    let set = |var: &[u8], name: &[u8]| {
        var.strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(b"="))
            .is_some_and(|value| !value.is_empty())
    };
    let (mut instance, mut minecraft) = (false, false);
    for var in environ.split(|b| *b == 0) {
        if var
            .strip_prefix(b"SteamAppId=")
            .is_some_and(|id| !id.is_empty() && id != b"0")
            || set(var, b"HEROIC_APP_NAME")
            || set(var, b"SHERLOCKOS_GAME")
            || set(var, b"SHERLOCKOS_LAUNCHER")
        {
            return true;
        }
        instance |= set(var, b"INST_ID");
        minecraft |= set(var, b"INST_MC_DIR");
    }
    instance && minecraft
}

/// The parent of the process `pid`, from its `/proc/<pid>/stat`: the field after its name,
/// which may hold spaces and parentheses.
pub fn parent_in_stat(stat: &str) -> Option<u32> {
    let after = &stat[stat.rfind(')')? + 1..];
    let mut fields = after.split_whitespace();
    fields.next()?;
    fields.next()?.parse().ok()
}

/// The parents of the process `pid`, nearest first, up to the first process.
fn ancestors(pid: u32) -> impl Iterator<Item = u32> {
    let mut at = pid;
    std::iter::from_fn(move || {
        let stat = std::fs::read_to_string(format!("/proc/{at}/stat")).ok()?;
        let parent = parent_in_stat(&stat).filter(|p| *p > 1)?;
        at = parent;
        Some(parent)
    })
    .take(MAX_ANCESTORS)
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

/// Whether the X11 window `surface` is a game's (`is_game`), its process read once.
struct GameWindow(bool);

/// Whether `window` is a game's: by its X11 names, else by its process's environment
/// (`environ_names_a_game`), read once; a companion's window never is.
pub(crate) fn is_game(window: &Window) -> bool {
    let Some(surface) = window.x11_surface() else {
        return false;
    };
    let names = [surface.class(), surface.instance()];
    names_a_game(names.iter().map(String::as_str))
        || crate::game_panel::companion_of(window).is_none()
            && window
                .user_data()
                .get_or_insert(|| GameWindow(started_for_a_game(surface)))
                .0
}

/// The launcher mark of a window's process (`SHERLOCKOS_LAUNCHER`, lot G-16), read once.
struct Mark(Option<String>);

/// The launcher mark of `window`'s process, if it carries one: the helpers of the Windows
/// launchers give it to their programs, Wine to every program they start.
pub(crate) fn launcher_mark(window: &Window) -> Option<String> {
    let surface = window.x11_surface()?;
    window
        .user_data()
        .get_or_insert(|| {
            let environ = pid(surface).and_then(|pid| {
                let file = std::fs::File::open(format!("/proc/{pid}/environ")).ok()?;
                let mut environ = Vec::new();
                file.take(MAX_ENVIRON).read_to_end(&mut environ).ok()?;
                Some(environ)
            });
            Mark(environ.as_deref().and_then(environ_mark))
        })
        .0
        .clone()
}

/// The value of `SHERLOCKOS_LAUNCHER` in a process environment, when set.
pub fn environ_mark(environ: &[u8]) -> Option<String> {
    environ.split(|b| *b == 0).find_map(|var| {
        var.strip_prefix(b"SHERLOCKOS_LAUNCHER=")
            .filter(|value| !value.is_empty())
            .map(|value| String::from_utf8_lossy(value).into_owned())
    })
}

/// Whether the process of the X11 window `surface` was started by a launcher for a game.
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
        if window.x11_surface().is_none() {
            return false;
        }
        let own = self.focused_window().as_ref() == Some(window);
        let game = is_game(window);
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
        held_under_panel(
            crate::mode_switch::in_game_mode(),
            is_game(window),
            self.front(),
        )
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
    /// process (Steam's game) or the RSI Launcher's (Star Citizen); any other game by its
    /// processes' tree or its programs.
    fn game_windows(&self, request: &Request) -> Vec<Window> {
        let managed = || {
            self.space.elements().filter(|w| {
                w.x11_surface()
                    .is_some_and(|s| !s.is_override_redirect() && s.is_mapped())
            })
        };
        if let Request::Processes(processes) = request {
            return managed()
                .filter(|w| {
                    w.x11_surface().is_some_and(|s| {
                        let pid = pid(s);
                        processes.owns(
                            pid,
                            pid.into_iter().flat_map(ancestors),
                            [s.class().as_str(), s.instance().as_str()],
                        )
                    })
                })
                .cloned()
                .collect();
        }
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
            Request::Processes(_) => return Vec::new(),
            Request::Steam(appid) => *appid,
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
        let mut windows = self.game_windows(&request);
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
        assert!(names_request(&Request::StarCitizen, STAR_CITIZEN, names));
        assert!(!names_request(&Request::Steam(70), STAR_CITIZEN, names));
        assert!(names_request(
            &Request::StarCitizen,
            RSI_LAUNCHER,
            ["rsi launcher.exe", "RSI Launcher.exe"]
        ));
        assert!(!names_request(
            &Request::StarCitizen,
            STAR_CITIZEN,
            ["rsi launcher.exe", ""]
        ));
        assert!(names_request(
            &Request::Steam(70),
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

    /// Lot G-14: Heroic's games, Prism Launcher's Minecraft and the games added by hand, by
    /// their processes.
    #[test]
    fn a_request_names_any_game_by_its_processes() {
        let request = parse("pid 4242\npid 1\npid 0\npid x\nexe Game.exe\nexe ../a.exe\nexe b\n");
        let Some(Request::Processes(game)) = request else {
            panic!("{request:?}");
        };
        assert_eq!(game.pids, [4242], "never 0 nor the first process");
        assert_eq!(game.programs, ["game.exe"], "only a Windows program's name");
        assert_eq!(parse("pid 1\nexe sh"), None, "nothing kept");
        assert_eq!(parse("hello"), None);

        assert!(game.owns(Some(4242), [], ["", ""]), "its own process");
        assert!(
            game.owns(Some(5000), [4300, 4242, 900], ["", ""]),
            "started by one of its processes"
        );
        assert!(!game.owns(Some(5000), [4300, 900], ["firefox", "Navigator"]));
        assert!(
            game.owns(None, [], ["game.exe", "Game.exe"]),
            "Wine names it after its program"
        );
        assert!(!game.owns(None, [4242], ["steam_app_70", ""]), "no process");
        assert!(!names_request(
            &Request::Processes(game),
            STAR_CITIZEN,
            ["starcitizen.exe"]
        ));

        assert_eq!(
            parent_in_stat("4242 (game.exe) S 4100 4242 4000 0"),
            Some(4100)
        );
        assert_eq!(
            parent_in_stat("7 (a ) b (c)) R 12 7 7"),
            Some(12),
            "a name with ) in it"
        );
        assert_eq!(parent_in_stat("7 (x"), None);
    }

    #[test]
    fn the_launchers_mark_their_games_processes() {
        assert!(environ_names_a_game(
            b"HEROIC_APP_NAME=Fortnite\0HEROIC_APP_RUNNER=legendary\0"
        ));
        assert!(environ_names_a_game(b"SHERLOCKOS_GAME=manual:celeste\0"));
        assert!(environ_names_a_game(b"SHERLOCKOS_LAUNCHER=ea\0"));
        assert!(!environ_names_a_game(b"SHERLOCKOS_LAUNCHER=\0"));
        assert_eq!(
            environ_mark(b"HOME=/h\0SHERLOCKOS_LAUNCHER=rockstar\0").as_deref(),
            Some("rockstar")
        );
        assert_eq!(
            environ_mark(b"SHERLOCKOS_LAUNCHER=\0XSHERLOCKOS_LAUNCHER=a\0"),
            None
        );
        assert!(environ_names_a_game(
            b"INST_ID=1.20.1\0INST_MC_DIR=/h/i/1.20.1/minecraft\0"
        ));
        assert!(
            !environ_names_a_game(b"INST_ID=1.20.1\0"),
            "Prism's mark is both"
        );
        assert!(!environ_names_a_game(
            b"HEROIC_APP_NAME=\0SHERLOCKOS_GAME=\0"
        ));
        assert!(!environ_names_a_game(
            b"XHEROIC_APP_NAME=a\0HEROIC_APP_NAMES=a\0"
        ));
        assert!(!environ_names_a_game(b"HOME=/h\0PATH=/usr/bin\0"));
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
