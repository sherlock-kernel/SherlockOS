//! The keyboard shortcut of the launcher (lot C-01): Super + Space, or Alt + Space in nested
//! mode, starts `launcher` with the compositor's Wayland socket (and its X11 display). The
//! launcher is started on demand: started again while open, it closes the open one, so the
//! same shortcut opens and closes it (`docs/launcher.md`). The program is
//! `$SHERLOCKOS_BIN/launcher` when that file exists, `launcher` in the session's `PATH`
//! otherwise. F4 starts the applications view, `sherlockos-apps`, the same way (lot D-41); the
//! four finger pinch starts it with `--show` or `--hide` (lot D-41c). Super + V starts the
//! clipboard history panel, `sherlockos-clipboard` (lot D-42). Super + comma (Alt + comma
//! nested) starts Control Room, as « Réglages » in the Sherlock menu of the bar does (lot Q-31).
//! Super + G asks for the game mode, after a question while windows are open (lot J-48).

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

use smithay::reexports::calloop::channel;

use crate::State;

/// Name of the program.
pub const PROGRAM: &str = "launcher";

/// The applications view (lot D-41), found the same way, started by F4.
pub const APPLICATIONS: &str = "sherlockos-apps";

/// Control Room, found the same way, started by Super + comma. The bar's Sherlock menu starts
/// the same program for « Réglages ».
pub const SETTINGS: &str = "control-room";

/// The options of `APPLICATIONS` that only show, or only hide, the view (lot D-41c).
pub const SHOW: &str = "--show";
pub const HIDE: &str = "--hide";

/// Sherlock's application, found the same way: the screenshot thumbnail's button hands it the
/// image (lot A-49), as Evidence's « Ouvrir avec » does, under its desktop file's id.
pub const SHERLOCK_APP: &str = "sherlock-app";
const SHERLOCK_APP_ID: &str = "sherlock-app.desktop";

/// The clipboard history panel (lot D-42), found the same way, started by Super + V.
pub const CLIPBOARD: &str = "sherlockos-clipboard";

/// The script that changes the mode of the session (ADR 0062), started by Super + G.
pub const MODE_PROGRAM: &str = "sherlockos-mode";

/// The Games interface, which Super + G asks for its Quick Access menu in the game mode.
pub const GAMES_PROGRAM: &str = "sherlockos-games";

/// The folder of the session's programs, as `sherlockos-session` exports it.
pub const BIN_VAR: &str = "SHERLOCKOS_BIN";

/// Whether Super + G switches to the game mode now (lot J-48, issue #877): with no window to
/// close, or pressed again within `mode_switch::CONFIRM` of the question.
pub fn switches_now(open: usize, asked: Option<Instant>, now: Instant) -> bool {
    open == 0
        || asked
            .is_some_and(|at| now.saturating_duration_since(at) < sherlock_ui::mode_switch::CONFIRM)
}

/// The question of Super + G: when it was asked, and where the notification's button answers.
#[derive(Default)]
pub struct GameModeAsk {
    asked: Option<Instant>,
    clicked: Option<channel::Sender<()>>,
}

/// The launcher to start: `PROGRAM` in the folder `var` gives for `BIN_VAR` if it is there,
/// else `PROGRAM` alone, looked for in the `PATH`.
pub fn program(var: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    program_named(PROGRAM, var)
}

/// `name` in the folder `var` gives for `BIN_VAR` if it is there, else `name` in the `PATH`.
pub fn program_named(name: &str, var: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    var(BIN_VAR)
        .map(|dir| Path::new(&dir).join(name))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| name.into())
}

impl State {
    /// Replaces the program the shortcut starts (the tests, or another launcher).
    pub fn set_launcher_program(&mut self, program: PathBuf) {
        self.launcher_program = Some(program);
    }

    /// Replaces Sherlock's application, started without a scope of its own (the tests).
    pub fn set_sherlock_app_program(&mut self, program: PathBuf) {
        self.sherlock_app_program = Some(program);
    }

    /// Opens Sherlock's application with `path` attached to the next request (lot A-49).
    pub(crate) fn attach_to_sherlock(&mut self, path: &Path) {
        let Some(path) = path.to_str() else {
            tracing::warn!("a screenshot whose name is not UTF-8 is not handed to Sherlock");
            return;
        };
        match self.sherlock_app_program.clone() {
            Some(program) => self.start_shell_program(program, &["--attach", path], None),
            None => {
                let program = program_named(SHERLOCK_APP, |key| std::env::var_os(key));
                self.start_shell_program(program, &["--attach", path], Some(SHERLOCK_APP_ID));
            }
        }
    }

    /// Replaces the program Super + comma starts (the tests).
    pub fn set_settings_program(&mut self, program: PathBuf) {
        self.settings_program = Some(program);
    }

    /// Starts the launcher, or closes it if it is open: a second launcher closes the first.
    pub(crate) fn start_launcher(&mut self) {
        let program = self
            .launcher_program
            .clone()
            .unwrap_or_else(|| program(|key| std::env::var_os(key)));
        self.start_shell_program(program, &[], None);
    }

    /// Sherlock's key (lot A-42): over text just selected, a request about it in his panel
    /// (lot A-49, `selection_ask.rs`); otherwise his panel, or closes it.
    pub(crate) fn start_sherlock(&mut self) {
        if !self.ask_about_selection() {
            self.start_sherlock_panel();
        }
    }

    /// Opens Sherlock's panel in the launcher, or closes it (lot A-42): `launcher --sherlock`,
    /// which hands the press to the launcher's service.
    pub(crate) fn start_sherlock_panel(&mut self) {
        let program = self
            .launcher_program
            .clone()
            .unwrap_or_else(|| program(|key| std::env::var_os(key)));
        self.start_shell_program(program, &["--sherlock"], None);
    }

    /// Opens the applications view, or closes it if it is open, the same way (lot D-41).
    pub(crate) fn start_applications(&mut self) {
        self.start_applications_with(None);
    }

    /// Super + G: asks the session for the game mode, from the desktop (ADR 0062). In the game
    /// mode, it opens the Games interface's Quick Access menu, or closes it (lot J-29).
    pub(crate) fn start_game_mode(&mut self) {
        if self.is_locked() {
            return;
        }
        if crate::mode_switch::in_game_mode() {
            let program = program_named(GAMES_PROGRAM, |key| std::env::var_os(key));
            self.start_shell_program(program, &["--quick-access"], None);
            return;
        }
        let open = self
            .space
            .elements()
            .filter(|w| !crate::is_override_redirect(w) && crate::window_data(w).shown.get())
            .count();
        let now = Instant::now();
        // Outside a session, `sherlockos-mode` refuses: nothing to ask.
        let session = std::env::var_os(crate::mode_switch::NEXT_MODE_VAR).is_some();
        if session && !switches_now(open, self.game_mode_ask.asked, now) {
            self.game_mode_ask.asked = Some(now);
            self.ask_game_mode(open);
            return;
        }
        self.game_mode_ask.asked = None;
        self.switch_to_game_mode();
    }

    fn switch_to_game_mode(&mut self) {
        let program = program_named(MODE_PROGRAM, |key| std::env::var_os(key));
        self.start_shell_program(program, &["game"], None);
    }

    /// Says which windows would close, in a notification whose button switches.
    fn ask_game_mode(&mut self, open: usize) {
        tracing::info!(open, "Super + G: the game mode asked for, windows open");
        if self.game_mode_ask.clicked.is_none() {
            let (sender, clicked) = channel::channel::<()>();
            let inserted = self.loop_handle.insert_source(clicked, |event, _, state| {
                if let channel::Event::Msg(()) = event
                    && !state.is_locked()
                {
                    state.game_mode_ask.asked = None;
                    state.switch_to_game_mode();
                }
            });
            match inserted {
                Ok(_) => self.game_mode_ask.clicked = Some(sender),
                Err(err) => tracing::warn!("no answer to the game mode's question: {}", err.error),
            }
        }
        if let Some(clicked) = self.game_mode_ask.clicked.clone() {
            use sherlock_ui::mode_switch::{closing, text};
            let said = crate::light::Said {
                app: text::APP.get(),
                title: text::TITLE.get(),
                body: closing(open),
                action: text::GO.get(),
            };
            crate::light::notify(said, clicked);
        }
    }

    /// Starts Control Room (lot Q-31).
    pub(crate) fn start_settings(&mut self) {
        let program = self
            .settings_program
            .clone()
            .unwrap_or_else(|| program_named(SETTINGS, |key| std::env::var_os(key)));
        self.start_shell_program(program, &[], Some(SETTINGS));
    }

    /// Opens Control Room on its page `page` (`accessibility`…).
    pub(crate) fn start_settings_page(&mut self, page: &str) {
        let program = self
            .settings_program
            .clone()
            .unwrap_or_else(|| program_named(SETTINGS, |key| std::env::var_os(key)));
        self.start_shell_program(program, &["--page", page], Some(SETTINGS));
    }

    /// Shows the applications view, left as it is when it is open: fingers pinching in.
    pub(crate) fn show_applications(&mut self) {
        self.start_applications_with(Some(SHOW));
    }

    /// Hides the applications view if it is open: fingers spreading out.
    pub(crate) fn hide_applications(&mut self) {
        self.start_applications_with(Some(HIDE));
    }

    fn start_applications_with(&mut self, option: Option<&str>) {
        let program = self
            .applications_program
            .clone()
            .unwrap_or_else(|| program_named(APPLICATIONS, |key| std::env::var_os(key)));
        self.start_shell_program(program, option.as_slice(), None);
    }

    /// Replaces the program of the applications view (the tests).
    pub fn set_applications_program(&mut self, program: PathBuf) {
        self.applications_program = Some(program);
    }

    /// Replaces the program Super + V starts (the tests).
    pub fn set_clipboard_program(&mut self, program: PathBuf) {
        self.clipboard_program = Some(program);
    }

    /// Opens the clipboard history panel, or closes it if it is open, the same way (lot D-42).
    pub(crate) fn start_clipboard_panel(&mut self) {
        let program = self
            .clipboard_program
            .clone()
            .unwrap_or_else(|| program_named(CLIPBOARD, |key| std::env::var_os(key)));
        self.start_shell_program(program, &[], None);
    }

    /// Starts `program`, with `option` if any, with the compositor's Wayland socket and X11
    /// display. An application (`app`, Control Room) runs in a systemd scope of its own, its
    /// output in the user's journal (`mime_apps::launch`, lot D-53); the shell's own programs
    /// write to the session's log, as the compositor does.
    fn start_shell_program(&mut self, program: PathBuf, args: &[&str], app: Option<&str>) {
        let mut command = match app {
            Some(id) => mime_apps::launch::command(id, &program),
            None => Command::new(&program),
        };
        command.args(args);
        // Never the display of another session: a compositor without a socket (the tests) must
        // not open its programs on the screen of the session it was started from (lot Q-280).
        command.env_remove("WAYLAND_SOCKET");
        match &self.socket_name {
            Some(socket) => command.env("WAYLAND_DISPLAY", socket),
            None => command.env_remove("WAYLAND_DISPLAY"),
        };
        match self.x_display {
            Some(n) => command.env("DISPLAY", format!(":{n}")),
            None => command.env_remove("DISPLAY"),
        };
        match command.spawn() {
            Ok(mut child) => {
                tracing::info!(program = %program.display(), "started");
                // A thread waits for it, so that it does not stay a zombie.
                let spawned = std::thread::Builder::new()
                    .name("shell-program".into())
                    .spawn(move || {
                        if let Err(err) = child.wait() {
                            tracing::warn!("waiting for a shell program: {err}");
                        }
                    });
                if let Err(err) = spawned {
                    tracing::warn!("no thread to wait for a shell program: {err}");
                }
            }
            Err(err) => tracing::warn!(program = %program.display(), "cannot start: {err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #877: Super + G closed every window of the desktop without a question.
    #[test]
    fn super_g_asks_while_windows_are_open_then_switches_on_a_second_press() {
        use sherlock_ui::mode_switch::CONFIRM;
        let now = Instant::now();
        assert!(switches_now(0, None, now), "nothing to close");
        assert!(!switches_now(3, None, now), "asked first");
        assert!(
            switches_now(3, Some(now), now + CONFIRM / 2),
            "pressed again"
        );
        assert!(
            !switches_now(3, Some(now), now + CONFIRM),
            "too late: asked again"
        );
    }

    #[test]
    fn the_launcher_is_found_beside_the_programs_then_in_the_path() {
        let dir = std::env::temp_dir().join(format!("launcher-bin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let var = |dir: &Path| {
            let dir = dir.as_os_str().to_owned();
            move |key: &str| (key == BIN_VAR).then(|| dir.clone())
        };
        // Not there: the PATH.
        assert_eq!(program(var(&dir)), PathBuf::from(PROGRAM));
        assert_eq!(program(|_| None), PathBuf::from(PROGRAM));
        std::fs::write(dir.join(PROGRAM), b"").unwrap();
        assert_eq!(program(var(&dir)), dir.join(PROGRAM));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
