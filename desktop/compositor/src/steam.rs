//! Steam's windows (ADR 0062, lots J-23, J-32 and Q-214). Steam's client stays the engine behind
//! the Games interface: its library window is never shown in the game mode. A toplevel is one of
//! Steam's when its Wayland app id, or its X11 class or instance, is exactly `steam` or
//! `steamwebhelper` (case does not matter); the games Steam starts have their own class
//! (`steam_app_<id>`, or the game's own) and are never matched.
//!
//! What shows:
//!
//! - Everything while `$XDG_RUNTIME_DIR/sherlockos-steam-signin` (the sign-in) or
//!   `$XDG_RUNTIME_DIR/sherlockos-steam-shown` (Steam opened by the user from the Games
//!   interface) exists.
//! - On the desktop, every window of a Steam the user started: only the client the Games
//!   interface started in the background (its process has `SHERLOCKOS_STEAM_BACKGROUND=1`) follows
//!   the game mode's rule.
//! - In the game mode, and for that background client, the windows that ask something: Steam's
//!   questions (licence, launch choice, cloud conflict, product key, its update…) would otherwise
//!   wait for a click nobody can give. Its own views stay hidden: the library (titled `Steam`),
//!   the friends list, the special offers, the notification toasts and the launch card
//!   (« Launching... », « Starting game »), whatever their window type (issue #939).
//!
//! A window hidden because its title is not known yet is decided again when its title, its
//! parent or its type changes (`xwayland.rs`). The install dialog the Games interface asked for
//! never shows: `steam_install.rs` answers it first.

use std::path::PathBuf;

/// The file the Games interface creates while no account is signed in.
pub const SIGNIN_FILE: &str = "sherlockos-steam-signin";

/// The file the Games interface creates while the user opens Steam's own interface (ADR 0062,
/// amended by lot J-32: windows are hidden only for a direct « Jouer »).
pub const SHOWN_FILE: &str = "sherlockos-steam-shown";

/// The variable the Games interface gives the Steam client it starts (`games::client`), set to
/// `1`: its windows follow the game mode's rule on the desktop too.
pub const BACKGROUND_VAR: &str = "SHERLOCKOS_STEAM_BACKGROUND";

/// Titles of Steam's own views, which ask nothing (Steam's English and French).
const VIEWS: &[&str] = &[
    "Friends List",
    "Liste d'amis",
    "Special Offers",
    // Steam's French title, matched as is (check-language: allow-next-line)
    "Offres spéciales",
];

/// Titles of Steam's launch card, which says « Starting game », then the shaders it prepares,
/// until the game's window: the launch screen of the Games interface says the same (issue #939).
/// They are `GameAction_LaunchingDialog_Title` in every language of the client, copied from its
/// `steamui/localization/steamui_<language>-json.js` (December 2026), read with `...` for `…`
/// and a space for a no-break space. The window itself has no sign of its own: an ordinary
/// window of fixed size, as some of Steam's questions are.
const LAUNCHING: &[&str] = &[
    "Launching...",       // English
    "Lancement...",       // French
    "Wird gestartet ...", // German
    "Iniciando...",       // Spanish, Latin American, Brazilian
    "A iniciar...",       // Portuguese
    "Avvio in corso...",  // Italian
    "Wordt gestart ...",  // Dutch
    "Starter...",         // Danish
    "Starter ...",        // Norwegian
    "Startar ...",        // Swedish
    // check-language: allow-next-line: Steam's own title in Finnish, matched, never shown.
    "Käynnistetään...",    // Finnish
    "Uruchamianie...",     // Polish
    "Spouštění...",        // Czech
    "Indítás...",          // Hungarian
    "Se lansează...",      // Romanian
    "Başlatılıyor...",     // Turkish
    "Γίνεται εκκίνηση...", // Greek
    "Пускане...",          // Bulgarian
    "Запуск...",           // Russian, Ukrainian
    "جارٍ التشغيل...",      // Arabic
    "Meluncurkan...",      // Indonesian
    "Đang khởi động...",   // Vietnamese
    "กำลังเปิด...",          // Thai
    "起動中...",           // Japanese
    "실행 중...",          // Korean
    "启动中...",           // Simplified Chinese
    "正在啟動...",         // Traditional Chinese
];

/// The start of the title of Steam's notification toasts (`notificationtoasts_<n>_desktop`).
const TOASTS: &str = "notificationtoasts";

/// The library window is never smaller than this on both sides: a window titled `Steam` under
/// it is one of Steam's message boxes.
const LIBRARY_MIN: (i32, i32) = (640, 480);

/// Whether `name`, an app id, a class or an instance, is Steam's client or its web helper.
pub fn is_steam_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("steam") || name.eq_ignore_ascii_case("steamwebhelper")
}

/// Whether a window with these names is one of Steam's: any of them matches.
pub fn is_steam_window<'a>(names: impl IntoIterator<Item = &'a str>) -> bool {
    names.into_iter().any(is_steam_name)
}

/// What the compositor sees of a toplevel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seen<'a> {
    pub title: &'a str,
    /// It has a parent: X11 `WM_TRANSIENT_FOR`, or an xdg parent.
    pub child: bool,
    /// X11 `_NET_WM_WINDOW_TYPE_DIALOG` or `_UTILITY`, or `_NET_WM_STATE_MODAL`.
    pub dialog: bool,
    /// X11 `_NET_WM_WINDOW_TYPE_NOTIFICATION`.
    pub notification: bool,
    /// The size it asks for; zero while it is not known.
    pub size: (i32, i32),
}

/// Where a window of Steam maps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Context {
    pub game_mode: bool,
    /// Its process is the client the Games interface started in the background.
    pub background: bool,
    /// The sign-in file or the file of Steam opened by the user exists.
    pub let_through: bool,
}

/// Whether a window of Steam asks the user something: a dialog by its type or its parent, or
/// any window that is not one of Steam's own views. Without a title yet, it is not known.
///
/// Neither a toast nor the launch card asks, whatever their window type (issue #939): a toast
/// window can be typed `_NET_WM_WINDOW_TYPE_UTILITY`.
pub fn asks(seen: &Seen) -> bool {
    let title = seen.title.trim();
    if toast(seen) || launching(title) {
        return false;
    }
    if seen.dialog || seen.child {
        return true;
    }
    if title.is_empty() {
        return false;
    }
    if title.eq_ignore_ascii_case("steam") {
        let (w, h) = seen.size;
        return w > 0 && h > 0 && w < LIBRARY_MIN.0 && h < LIBRARY_MIN.1;
    }
    !VIEWS.iter().any(|view| title.eq_ignore_ascii_case(view))
}

/// Whether the window is one of Steam's toasts: typed as a notification, or by its title. Steam
/// maps its toasts override-redirect, above everything (issue #956).
pub fn toast(seen: &Seen) -> bool {
    seen.notification
        || seen
            .title
            .trim()
            .get(..TOASTS.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(TOASTS))
}

/// Whether `title` is Steam's launch card's, `…` read as `...`, a no-break space as a space.
fn launching(title: &str) -> bool {
    let title = title.replace('…', "...").replace('\u{a0}', " ");
    LAUNCHING
        .iter()
        .any(|card| title.trim().eq_ignore_ascii_case(card))
}

/// Whether a window of Steam stays out of the space in `context`.
pub fn hidden(seen: &Seen, context: Context) -> bool {
    !context.let_through && (context.game_mode || context.background) && !asks(seen)
}

/// Whether a window with these names, seen so, stays unmapped now. `pid` gives its process,
/// asked only on the desktop.
pub fn hides<'a>(
    names: impl IntoIterator<Item = &'a str>,
    seen: &Seen,
    pid: impl FnOnce() -> Option<u32>,
) -> bool {
    if !is_steam_window(names) {
        return false;
    }
    let game_mode = crate::mode_switch::in_game_mode();
    let context = Context {
        game_mode,
        // Read only where it matters: on the desktop.
        background: !game_mode && pid().is_some_and(started_in_background),
        let_through: lets_through(),
    };
    hidden(seen, context)
}

/// Whether every window of Steam shows now: the sign-in, or Steam opened by the user.
pub fn lets_through() -> bool {
    shows(runtime_file(SIGNIN_FILE), runtime_file(SHOWN_FILE))
}

/// Shows every window of Steam, as if the user had opened it from the Games interface, which
/// removes the file when he comes back (B): what the compositor does when Steam's library holds
/// a question it could not answer (`steam_install.rs`).
pub fn show_everything() {
    let Some(file) = runtime_file(SHOWN_FILE) else {
        return;
    };
    if let Err(err) = std::fs::write(&file, b"") {
        tracing::warn!("Steam's library is not let through: {err}");
    }
}

/// Where a file of the session's runtime folder is, if the session has one.
fn runtime_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join(name))
}

/// Whether one of the files that let Steam show is there.
fn shows(signin: Option<PathBuf>, shown: Option<PathBuf>) -> bool {
    [signin, shown]
        .into_iter()
        .flatten()
        .any(|file| file.exists())
}

/// Whether the process `pid` was started by the Games interface as Steam's background client.
fn started_in_background(pid: u32) -> bool {
    std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|environ| marked(&environ))
}

/// Whether an environment, as `/proc/<pid>/environ` holds it, carries `BACKGROUND_VAR=1`.
fn marked(environ: &[u8]) -> bool {
    let entry = format!("{BACKGROUND_VAR}=1");
    environ
        .split(|byte| *byte == 0)
        .any(|e| e == entry.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME_MODE: Context = Context {
        game_mode: true,
        background: true,
        let_through: false,
    };
    const DESKTOP_BY_THE_USER: Context = Context {
        game_mode: false,
        background: false,
        let_through: false,
    };
    const DESKTOP_IN_THE_BACKGROUND: Context = Context {
        game_mode: false,
        background: true,
        let_through: false,
    };

    fn titled(title: &str, size: (i32, i32)) -> Seen<'_> {
        Seen {
            title,
            size,
            ..Seen::default()
        }
    }

    #[test]
    fn only_steam_and_its_web_helper_match() {
        assert!(is_steam_name("steam"));
        assert!(is_steam_name("Steam"));
        assert!(is_steam_name("STEAMWEBHELPER"));
        assert!(is_steam_name("steamwebhelper"));
        assert!(!is_steam_name("steam_app_1222670"));
        assert!(!is_steam_name("steam_proton"));
        assert!(!is_steam_name("steamos"));
        assert!(!is_steam_name("Les Sims 4"));
        assert!(!is_steam_name(""));
        assert!(!is_steam_name(" steam"));
    }

    #[test]
    fn steam_shows_while_signing_in_or_opened_by_the_user() {
        let dir = std::env::temp_dir().join(format!("steam-shown-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (signin, shown) = (dir.join(SIGNIN_FILE), dir.join(SHOWN_FILE));
        assert!(!shows(Some(signin.clone()), Some(shown.clone())));
        std::fs::write(&shown, b"").unwrap();
        assert!(shows(Some(signin.clone()), Some(shown.clone())));
        std::fs::remove_file(&shown).unwrap();
        std::fs::write(&signin, b"").unwrap();
        assert!(shows(Some(signin), None));
        assert!(!shows(None, None));
        std::fs::remove_dir_all(&dir).unwrap();
        // Then everything shows, the library too.
        let library = titled("Steam", (1280, 800));
        let through = Context {
            let_through: true,
            ..GAME_MODE
        };
        assert!(!hidden(&library, through));
    }

    #[test]
    fn the_class_or_the_instance_is_enough() {
        assert!(is_steam_window(["steamwebhelper", "steam"]));
        assert!(is_steam_window(["Other", "Steam"]));
        assert!(!is_steam_window(["steam_app_70", "steam_app_70"]));
        assert!(!is_steam_window([]));
    }

    /// Issue #865: Steam's questions show in the game mode, its library stays hidden.
    #[test]
    fn in_the_game_mode_the_questions_show_and_the_library_does_not() {
        let library = titled("Steam", (1280, 800));
        assert!(hidden(&library, GAME_MODE));
        // Unknown size (a Wayland window before its first content): the library.
        assert!(hidden(&titled("Steam", (0, 0)), GAME_MODE));
        // Dialogs by their title alone, as Steam names them.
        for title in [
            "Launch Options",
            "Steam Subscriber Agreement",
            "Cloud Sync Conflict",
            "Product Activation",
            "Steam - Offline Mode",
            "Steam - Error",
            "Install - Example Game",
        ] {
            assert!(!hidden(&titled(title, (600, 300)), GAME_MODE), "{title}");
        }
        // A message box titled just « Steam »: its own update, a fatal error.
        assert!(!hidden(&titled("Steam", (420, 180)), GAME_MODE));
        // Whatever its title, a dialog by its type, or by its parent (the hidden library).
        let dialog = Seen {
            dialog: true,
            ..library
        };
        let child = Seen {
            child: true,
            ..library
        };
        assert!(!hidden(&dialog, GAME_MODE));
        assert!(!hidden(&child, GAME_MODE));
    }

    #[test]
    fn steams_own_views_stay_hidden_in_the_game_mode() {
        for title in [
            "Friends List",
            "Liste d'amis",
            "Special Offers",
            "Offres spéciales",
            "notificationtoasts_3_desktop",
            "NotificationToasts",
        ] {
            assert!(hidden(&titled(title, (400, 700)), GAME_MODE), "{title}");
        }
        let toast = Seen {
            notification: true,
            ..titled("A friend is now online", (300, 100))
        };
        assert!(hidden(&toast, GAME_MODE));
        // Issue #939: a toast typed as a utility window, and the launch card, as Steam maps it
        // (an ordinary window of 600 × 286) or typed as a dialog, in English and in French.
        let utility = Seen {
            dialog: true,
            ..titled("notificationtoasts_10003_desktop", (283, 70))
        };
        assert!(hidden(&utility, GAME_MODE));
        for title in [
            "Launching...",
            "Lancement…",
            "Lancement...",
            "launching...",
            "Wird gestartet\u{a0}…",
            "起動中...",
        ] {
            assert!(hidden(&titled(title, (600, 286)), GAME_MODE), "{title}");
            let typed = Seen {
                dialog: true,
                ..titled(title, (600, 286))
            };
            assert!(hidden(&typed, GAME_MODE), "{title}");
        }
        // A game named so is not the card: only the whole title counts.
        assert!(!hidden(
            &titled("Launching... the game", (600, 286)),
            GAME_MODE
        ));
        // No title yet: decided again once it has one.
        assert!(hidden(&titled("", (600, 300)), GAME_MODE));
        assert!(hidden(&titled("  ", (600, 300)), GAME_MODE));
    }

    /// Issue #865: on the desktop, Steam started by the user shows as it is.
    #[test]
    fn on_the_desktop_a_steam_started_by_the_user_shows() {
        let library = titled("Steam", (1280, 800));
        assert!(!hidden(&library, DESKTOP_BY_THE_USER));
        assert!(!hidden(
            &titled("Friends List", (400, 700)),
            DESKTOP_BY_THE_USER
        ));
        assert!(!hidden(&titled("", (600, 300)), DESKTOP_BY_THE_USER));
        // The client the Games interface started stays behind it, but for its questions.
        assert!(hidden(&library, DESKTOP_IN_THE_BACKGROUND));
        assert!(!hidden(
            &titled("Launch Options", (600, 300)),
            DESKTOP_IN_THE_BACKGROUND
        ));
    }

    #[test]
    fn the_background_client_is_known_by_its_environment() {
        assert!(marked(
            b"HOME=/home/someone\0SHERLOCKOS_STEAM_BACKGROUND=1\0LANG=C\0"
        ));
        assert!(marked(b"SHERLOCKOS_STEAM_BACKGROUND=1"));
        assert!(!marked(b"SHERLOCKOS_STEAM_BACKGROUND=0\0"));
        assert!(!marked(b"XSHERLOCKOS_STEAM_BACKGROUND=1\0"));
        assert!(!marked(b"HOME=/home/someone\0"));
        assert!(!marked(b""));
        // A process that cannot be read is not the background client: it shows on the desktop.
        assert!(!started_in_background(u32::MAX));
        // This test's own process has no such variable.
        assert!(!started_in_background(std::process::id()));
    }

    /// Names that are not Steam's are never hidden, whatever the window.
    #[test]
    fn other_windows_are_never_hidden() {
        let seen = titled("Steam", (1280, 800));
        assert!(!hides(["steam_app_70", "steam_app_70"], &seen, || None));
        assert!(!hides(["firefox"], &seen, || None));
    }
}
