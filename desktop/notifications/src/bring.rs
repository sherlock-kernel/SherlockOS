//! A click on a notification takes the user to its application (lot Q-286), as GNOME and macOS
//! do: its window comes forward through the compositor, or, when it has none and the click runs
//! no action of its own, the application starts.
//!
//! The application is named by the `desktop-entry` hint (`org.mozilla.firefox`), else by the
//! application name of the notification (`Firefox`). A window belongs to it as a window belongs
//! to an icon of the dock (`dock/src/entry.rs`, `DesktopEntry::owns`): its `app_id` (or X11
//! class) is the desktop file id, its `StartupWMClass` or the program of its `Exec`, ignoring
//! case; or the last part of a reverse-DNS name equals the other, short, name.
//!
//! The window is brought forward with `sherlock_shell_toplevel_v1.activate`, on a connection of
//! its own to the shell socket (the daemon is a shell program): the compositor raises it and
//! gives it the keyboard whether or not the application ever asks. Applications that use the
//! `ActivationToken` of the click (GTK 4, Firefox, Chromium) then bring forward the window
//! they choose with it; the others (X11 programs, older toolkits, a portal backend) are still
//! taken to.
//!
//! Everything here runs on a thread of its own, never the interface's: the bubbles call
//! `Core::click_activated` from one (`app.rs`).

use std::ffi::OsString;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use shell_protocol::client::sherlock_shell_manager_v1::{self as manager, SherlockShellManagerV1};
use shell_protocol::client::sherlock_shell_toplevel_v1::{
    self as toplevel, SherlockShellToplevelV1,
};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};

/// Whose window a click brings forward.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    /// The `desktop-entry` hint, without `.desktop`.
    pub desktop_entry: Option<String>,
    /// The application name the notification gave.
    pub app_name: String,
    /// Start the application when none of its windows is open: the click runs no action of
    /// the application's (no `default` one), or the application is gone.
    pub launch: bool,
    /// The activation token of the click, for a program started (`XDG_ACTIVATION_TOKEN`).
    pub token: Option<String>,
}

/// What brings a target forward: the shell socket in the session, a recorder in the tests.
pub type Bring = Box<dyn Fn(&Target) + Send + Sync>;

/// What a desktop entry says of the windows of its application.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    /// The desktop file id, the `StartupWMClass`, the program of `Exec`, the application name.
    pub names: Vec<String>,
}

impl Names {
    /// The names of `target`, its desktop entry read from `entry` (`StartupWMClass`, `Exec`)
    /// when one was found.
    pub fn of(target: &Target, entry: Option<&str>) -> Self {
        let mut names: Vec<String> = Vec::new();
        names.extend(target.desktop_entry.clone());
        if let Some(text) = entry {
            names.extend(entry_key(text, "StartupWMClass"));
            let program = entry_key(text, "Exec")
                .and_then(|exec| exec.split_whitespace().next().map(str::to_owned))
                .map(|p| p.rsplit('/').next().unwrap_or(&p).to_owned());
            // `env`, `flatpak`, `sh`: no program of the application's own.
            names.extend(program.filter(|p| !matches!(p.as_str(), "env" | "flatpak" | "sh")));
        }
        let app = target.app_name.trim();
        if !app.is_empty() && !app.contains(char::is_whitespace) {
            names.push(app.to_owned());
        }
        names.retain(|n| !n.is_empty());
        names.dedup();
        Self { names }
    }

    /// Whether a window of `app_id` belongs to the application.
    pub fn own(&self, app_id: &str) -> bool {
        !app_id.is_empty() && self.names.iter().any(|name| owns(name, app_id))
    }
}

/// The rule of the dock (`DesktopEntry::owns`): the same name ignoring case, or the last part
/// of a reverse-DNS name equal to the other, short, one.
pub fn owns(name: &str, app_id: &str) -> bool {
    let last = |n: &str| n.rsplit('.').next().unwrap_or(n).to_owned();
    let short = |n: &str| !n.contains('.');
    name.eq_ignore_ascii_case(app_id)
        || (short(app_id) && name.contains('.') && last(name).eq_ignore_ascii_case(app_id))
        || (short(name) && app_id.contains('.') && last(app_id).eq_ignore_ascii_case(name))
}

/// The value of `key` in the `[Desktop Entry]` group of a desktop file's `text`.
fn entry_key(text: &str, key: &str) -> Option<String> {
    let mut group = "";
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            group = name;
        } else if group == "Desktop Entry"
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim().to_owned()).filter(|v| !v.is_empty());
        }
    }
    None
}

/// A window of the compositor, as the shell protocol describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub app_id: String,
    pub activated: bool,
    pub minimized: bool,
}

/// Which of `windows` to bring forward: the application's active one, else its last one shown,
/// else its last one minimized. The shell lists the windows in the order they opened.
pub fn pick(windows: &[Window], names: &Names) -> Option<usize> {
    let theirs = || {
        windows
            .iter()
            .enumerate()
            .filter(|(_, w)| names.own(&w.app_id))
    };
    theirs()
        .find(|(_, w)| w.activated)
        .or_else(|| theirs().rfind(|(_, w)| !w.minimized))
        .or_else(|| theirs().next_back())
        .map(|(i, _)| i)
}

/// The desktop file `<id>.desktop` among the applications of the session's data folders.
fn desktop_file(id: &str) -> Option<(PathBuf, String)> {
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    let dirs = mime_apps::Dirs::from_env(&home);
    let found = dirs
        .data()
        .map(|dir| dir.join("applications").join(format!("{id}.desktop")))
        .find(|path| path.is_file())?;
    let text = mime_apps::entry::read_entry(&found)?;
    Some((found, text))
}

/// Brings `target` forward in this session: its window through the shell socket, else, when
/// asked, the application started from its desktop entry.
pub fn in_session(target: &Target) {
    let entry = target.desktop_entry.as_deref().and_then(desktop_file);
    let names = Names::of(target, entry.as_ref().map(|(_, text)| text.as_str()));
    if names.names.is_empty() {
        return;
    }
    match activate(&names) {
        Ok(true) => return,
        Ok(false) => tracing::debug!(?names, "no window of the application"),
        Err(error) => tracing::warn!(%error, "cannot bring the application forward"),
    }
    if target.launch
        && let (Some(id), Some((path, text))) = (&target.desktop_entry, &entry)
    {
        launch(id, path, text, target.token.as_deref());
    }
}

/// Starts the application of the desktop entry `id` (`path`, `text`), as the dock does: in a
/// scope of its own, given the activation token of the click.
fn launch(id: &str, path: &Path, text: &str, token: Option<&str>) {
    let Some(entry) = mime_apps::entry::parse(&format!("{id}.desktop"), path, text, &[]) else {
        return;
    };
    let Some((program, args)) = entry.command(&[]) else {
        return;
    };
    let mut command = mime_apps::launch::command(&entry.id, &program);
    command.args(&args).stdin(std::process::Stdio::null());
    if let Some(dir) = &entry.working_dir {
        command.current_dir(dir);
    }
    if let Some(token) = token {
        command
            .env("XDG_ACTIVATION_TOKEN", token)
            .env("DESKTOP_STARTUP_ID", token);
    }
    match command.spawn() {
        Ok(mut child) => {
            tracing::info!(id, "application started from its notification");
            // Waited for, so that it leaves no zombie behind.
            let _ = std::thread::Builder::new()
                .name(String::from("started"))
                .spawn(move || child.wait());
        }
        Err(error) => {
            tracing::warn!(id, %error, program = ?OsString::from(&program), "cannot start the application")
        }
    }
}

/// Brings forward the window of the application `names` through the shell socket. `Ok(false)`
/// when it has none.
fn activate(names: &Names) -> Result<bool, String> {
    let path = shell_protocol::socket_from_env().ok_or("no shell socket")?;
    let stream = UnixStream::connect(&path).map_err(|e| e.to_string())?;
    let connection = Connection::from_socket(stream).map_err(|e| e.to_string())?;
    activate_on(&connection, names)
}

/// `activate` on `connection`, a client of the shell socket.
pub fn activate_on(connection: &Connection, names: &Names) -> Result<bool, String> {
    let (globals, mut queue) =
        registry_queue_init::<Windows>(connection).map_err(|e| e.to_string())?;
    let manager: SherlockShellManagerV1 = globals
        .bind(&queue.handle(), 1..=10, ())
        .map_err(|e| e.to_string())?;
    let mut windows = Windows::default();
    queue.roundtrip(&mut windows).map_err(|e| e.to_string())?;
    let described: Vec<Window> = windows.list.iter().map(|(_, w)| w.clone()).collect();
    let picked = pick(&described, names);
    if let Some(index) = picked {
        windows.list[index].0.activate();
        tracing::debug!(app_id = described[index].app_id, "window brought forward");
        // Done before the application hears of the click.
        queue.roundtrip(&mut windows).map_err(|e| e.to_string())?;
    }
    for (handle, _) in windows.list.drain(..) {
        handle.destroy();
    }
    manager.destroy();
    let _ = connection.flush();
    Ok(picked.is_some())
}

/// The windows the shell lists.
#[derive(Default)]
struct Windows {
    list: Vec<(SherlockShellToplevelV1, Window)>,
}

impl Dispatch<WlRegistry, GlobalListContents> for Windows {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<SherlockShellManagerV1, ()> for Windows {
    fn event(
        state: &mut Self,
        _: &SherlockShellManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            let window = Window {
                app_id: String::new(),
                activated: false,
                minimized: false,
            };
            state.list.push((toplevel, window));
        }
    }

    event_created_child!(Windows, SherlockShellManagerV1, [
        manager::EVT_TOPLEVEL_OPCODE => (SherlockShellToplevelV1, ()),
    ]);
}

impl Dispatch<SherlockShellToplevelV1, ()> for Windows {
    fn event(
        state: &mut Self,
        proxy: &SherlockShellToplevelV1,
        event: toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(index) = state.list.iter().position(|(h, _)| h == proxy) else {
            return;
        };
        let window = &mut state.list[index].1;
        match event {
            toplevel::Event::AppId { app_id } => window.app_id = app_id,
            toplevel::Event::State { state: flags } => {
                let holds = |flag: toplevel::State| {
                    flags
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|c| u32::from_ne_bytes(*c) == flag as u32)
                };
                window.activated = holds(toplevel::State::Activated);
                window.minimized = holds(toplevel::State::Minimized);
            }
            toplevel::Event::Closed => state.list.remove(index).0.destroy(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(entry: Option<&str>, app: &str) -> Target {
        Target {
            desktop_entry: entry.map(str::to_owned),
            app_name: app.to_owned(),
            ..Target::default()
        }
    }

    fn window(app_id: &str, activated: bool, minimized: bool) -> Window {
        Window {
            app_id: app_id.to_owned(),
            activated,
            minimized,
        }
    }

    #[test]
    fn a_window_belongs_to_the_application_of_the_notification_as_to_an_icon_of_the_dock() {
        // Firefox's own entry: the program of `Exec` is the app_id of its windows.
        let firefox = "[Desktop Entry]\nName=Firefox\nExec=/usr/lib/firefox/firefox %u\n";
        let names = Names::of(
            &target(Some("org.mozilla.firefox"), "Firefox"),
            Some(firefox),
        );
        assert!(names.own("firefox") && names.own("org.mozilla.firefox"));
        assert!(!names.own("thunderbird") && !names.own(""));
        // Thunderbird's flatpak: the desktop file id, the application name.
        let names = Names::of(
            &target(Some("org.mozilla.Thunderbird"), "Thunderbird"),
            None,
        );
        assert!(names.own("thunderbird") && names.own("org.mozilla.Thunderbird"));
        // Steam under XWayland: its class, `StartupWMClass`.
        let steam = "[Desktop Entry]\nExec=/usr/bin/steam %U\nStartupWMClass=Steam\n\
                     [Desktop Action Store]\nExec=steam steam://store\n";
        let names = Names::of(&target(Some("steam"), "Steam"), Some(steam));
        assert!(names.own("steam") && names.own("Steam"));
        // Discord from Flathub, through the portal: `flatpak run` is no program of its own.
        let discord = "[Desktop Entry]\nExec=/usr/bin/flatpak run com.discordapp.Discord\n";
        let names = Names::of(
            &target(Some("com.discordapp.Discord"), "Discord"),
            Some(discord),
        );
        assert!(names.own("com.discordapp.Discord") && names.own("discord"));
        assert!(!names.own("flatpak"));
        // No hint: the application name, unless it is a phrase.
        assert!(Names::of(&target(None, "Firefox"), None).own("firefox"));
        assert!(
            Names::of(&target(None, "Mises à jour"), None)
                .names
                .is_empty()
        );
    }

    #[test]
    fn the_active_window_of_the_application_first_then_its_last_one_shown() {
        let names = Names::of(&target(Some("firefox"), "Firefox"), None);
        let windows = [
            window("firefox", false, false),
            window("thunderbird", true, false),
            window("firefox", false, false),
            window("firefox", false, true),
        ];
        assert_eq!(pick(&windows, &names), Some(2));
        let mut active = windows.clone();
        active[0].activated = true;
        assert_eq!(pick(&active, &names), Some(0));
        let minimized = [
            window("firefox", false, true),
            window("evidence", true, false),
        ];
        assert_eq!(pick(&minimized, &names), Some(0));
        assert_eq!(pick(&[window("evidence", true, false)], &names), None);
    }
}
