//! The other windows of the game mode (lot J-47, issue #878). The game mode has no bar and no
//! dock: a window opened there (a browser from Steam, a program a game started) went behind the
//! full-screen Games interface with no way back. « Accès rapide » lists them in its group
//! « Fenêtres »: A shows one, X closes it.
//!
//! The compositor writes them in `$XDG_RUNTIME_DIR/sherlockos-game-windows`, one per line, its
//! id, a tab and its title, whole or not at all, no file while there are none; read twice a
//! second with the other requests of the game mode (`mode_switch.rs`). The Games interface asks
//! `show <id>` or `close <id>` in `$XDG_RUNTIME_DIR/sherlockos-game-window-request`: shown, the
//! window leaves its minimized state, is raised and takes the keyboard; closed, its application
//! is asked to close it, as the button of its title bar does.
//!
//! Not listed: the Games interface, Discord (its panel has its row in « Outils »), a game Steam
//! started (`steam_app_<id>`, or `SteamAppId` in its process's environment: the game running
//! has its strip), a window with a parent, an X11 menu.

use std::cell::Cell;
use std::io::Read as _;
use std::path::Path;

use smithay::desktop::Window;

use crate::State;

/// The file the compositor writes: the windows listed.
pub const LIST_FILE: &str = "sherlockos-game-windows";
/// The file the Games interface writes: `show <id>` or `close <id>`.
pub const REQUEST_FILE: &str = "sherlockos-game-window-request";

/// The longest request read, in bytes.
const MAX_REQUEST: u64 = 32;
/// Windows listed at most.
pub const MAX_WINDOWS: usize = 12;
/// The longest title written, in characters.
const MAX_TITLE: usize = 80;

/// What the Games interface asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Show(u32),
    Close(u32),
}

impl Request {
    pub fn parse(text: &str) -> Option<Self> {
        let (word, id) = text.trim().split_once(' ')?;
        let id = id.trim().parse().ok().filter(|id| *id != 0)?;
        match word {
            "show" => Some(Self::Show(id)),
            "close" => Some(Self::Close(id)),
            _ => None,
        }
    }
}

/// Whether a main window known by `names` (an app id, or an X11 class and instance) is one of
/// the game mode's other windows: not the Games interface, a companion (Discord, the RSI
/// Launcher: their own rows, ADR 0066) or a game Steam started.
pub fn is_other<'a>(names: impl IntoIterator<Item = &'a str> + Clone) -> bool {
    !names
        .clone()
        .into_iter()
        .any(|name| name == crate::mode_switch::GAMES_APP_ID)
        && crate::game_panel::Companion::of(names.clone()).is_none()
        && !crate::game_front::names_a_game(names)
}

/// The line of a window: its id, a tab, its title on one line, bounded; its app id when it has
/// no title.
pub fn line(id: u32, title: &str, app_id: &str) -> String {
    let title = if title.trim().is_empty() {
        app_id
    } else {
        title
    };
    let mut one: String = title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TITLE)
        .collect();
    if title.chars().count() > MAX_TITLE {
        one.push('…');
    }
    format!("{id}\t{}", one.trim())
}

/// Whether the process of a window was started by Steam for a game, read once.
struct GameProcess(Cell<bool>);

/// The names a window is known by: its app id, or its X11 class and instance.
fn names(window: &Window) -> [String; 2] {
    match window.x11_surface() {
        Some(surface) => [surface.class(), surface.instance()],
        None => [crate::shell::app_id(window), String::new()],
    }
}

/// Whether `window` has a parent: a dialog of another window.
fn has_parent(window: &Window) -> bool {
    match (window.toplevel(), window.x11_surface()) {
        (Some(toplevel), _) => toplevel.parent().is_some(),
        (_, Some(surface)) => surface.is_transient_for().is_some(),
        _ => false,
    }
}

impl State {
    /// The game mode's other windows, in the order of the space, at most `MAX_WINDOWS`.
    pub fn other_windows(&self) -> Vec<Window> {
        self.space
            .elements()
            .filter(|w| !crate::is_override_redirect(w) && !has_parent(w))
            .filter(|w| is_other(names(w).iter().map(String::as_str)))
            .filter(|w| {
                let game = w.user_data().get_or_insert(|| {
                    GameProcess(Cell::new(
                        w.x11_surface()
                            .is_some_and(crate::game_front::started_for_a_game),
                    ))
                });
                !game.0.get()
            })
            .take(MAX_WINDOWS)
            .cloned()
            .collect()
    }

    /// The lines of the list file, one per other window.
    pub fn other_windows_text(&self) -> String {
        self.other_windows()
            .iter()
            .map(|w| {
                let title = State::title(w).unwrap_or_default();
                format!(
                    "{}\n",
                    line(crate::shell::window_id(w), &title, &crate::shell::app_id(w))
                )
            })
            .collect()
    }

    /// Shows or closes one of the other windows. Whether it was there.
    pub fn other_window_request(&mut self, request: Request) -> bool {
        let id = match request {
            Request::Show(id) | Request::Close(id) => id,
        };
        let Some(window) = self
            .other_windows()
            .into_iter()
            .find(|w| crate::shell::window_id(w) == id)
        else {
            tracing::info!(id, "no such window of the game mode");
            return false;
        };
        match request {
            Request::Show(_) => self.activate(&window),
            Request::Close(_) => State::close(&window),
        }
        true
    }

    /// Reads the Games interface's request in `runtime`, then writes the list when it changed.
    pub(crate) fn game_windows_tick(&mut self, runtime: &Path) {
        let file = runtime.join(REQUEST_FILE);
        if let Ok(opened) = std::fs::File::open(&file) {
            let mut text = String::new();
            let read = opened.take(MAX_REQUEST).read_to_string(&mut text);
            let _ = std::fs::remove_file(&file);
            match read.ok().and_then(|_| Request::parse(&text)) {
                Some(request) => {
                    self.other_window_request(request);
                }
                None => tracing::warn!("a request for a window of the game mode that says nothing"),
            }
        }
        let text = self.other_windows_text();
        if self.game_windows.as_deref() == Some(text.as_str()) {
            return;
        }
        match publish(&runtime.join(LIST_FILE), &text) {
            Ok(()) => self.game_windows = Some(text),
            Err(err) => tracing::warn!("writing the windows of the game mode: {err}"),
        }
    }
}

/// Writes `text` in `file`, whole or not at all; no file when it is empty.
fn publish(file: &Path, text: &str) -> std::io::Result<()> {
    if text.is_empty() {
        return match std::fs::remove_file(file) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_windows_leave_the_mode_s_own_out() {
        assert!(is_other(["org.mozilla.firefox", ""]));
        assert!(is_other(["steam", "steamwebhelper"]), "a question of Steam");
        assert!(!is_other(["sherlockos-games", ""]));
        assert!(!is_other(["com.discordapp.Discord", ""]));
        assert!(!is_other(["discord", "discord"]));
        assert!(
            !is_other(["rsi launcher.exe", "RSI Launcher.exe"]),
            "a companion"
        );
        assert!(!is_other(["steam_app_70", "steam_app_70"]));
    }

    #[test]
    fn a_line_is_an_id_and_a_title_on_one_line() {
        assert_eq!(
            line(7, "Page d'aide", "org.mozilla.firefox"),
            "7\tPage d'aide"
        );
        assert_eq!(
            line(7, " ", "org.mozilla.firefox"),
            "7\torg.mozilla.firefox"
        );
        assert_eq!(line(3, "Un\ttitre\nsur deux", ""), "3\tUn titre sur deux");
        let long = "a".repeat(200);
        let cut = line(1, &long, "");
        assert_eq!(
            cut.chars().count(),
            2 + MAX_TITLE + 1,
            "bounded, with an ellipsis"
        );
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn a_request_shows_or_closes_one_window() {
        assert_eq!(Request::parse("show 12\n"), Some(Request::Show(12)));
        assert_eq!(Request::parse("close 3"), Some(Request::Close(3)));
        assert_eq!(Request::parse("close 0"), None);
        assert_eq!(Request::parse("hide 3"), None);
        assert_eq!(Request::parse("show"), None);
        assert_eq!(Request::parse(""), None);

        let dir = std::env::temp_dir().join(format!("game-windows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(LIST_FILE);
        publish(&file, "4\tAide\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "4\tAide\n");
        publish(&file, "").unwrap();
        assert!(!file.exists());
        publish(&file, "").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
