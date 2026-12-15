//! Which application a notification comes from (lot Q-292): the name and the icon its bubble,
//! its pile and the notification centre show, and the desktop entry a click brings forward
//! (lot Q-286, `bring`).
//!
//! The application name of `Notify` often says little: Electron and Chromium send an empty
//! one, `Electron` or `chromium`; the portal's backend, which notifies for every Flatpak
//! application, sends none. `Resolver::resolve` asks, in this order:
//!
//! 1. The `desktop-entry` hint, unless it is Electron's: the desktop file it names (its id, its
//!    `StartupWMClass`, the last part of a reverse-DNS id, or its `Name`), its name and icon in
//!    the user's language.
//! 2. The application name, unless it is generic (`GENERIC`), as the name of a desktop file: its
//!    id, its `StartupWMClass`, the last part of a reverse-DNS id, or its `Name`.
//! 3. The process that sent it (`GetConnectionUnixProcessID`): its Flatpak (`/.flatpak-info`
//!    in its root, else its cgroup `app-flatpak-<id>-<n>.scope`), then the rules of the dock
//!    (`mime_apps::identity::owner`: our scope, its program), then the systemd scope another
//!    launcher started it in (`app-<launcher>-<id>-<n>.scope`).
//! 4. The application name as it came, `discord` written `Discord`.
//! 5. Nothing: the bubble says « Application ».
//!
//! A relay that notifies for others (the portal's backend, `notify-send`, `gdbus`) is never
//! taken for the application by rule 3.
//!
//! The answers are kept by sender, hint and name, `MAX_ANSWERS` at most; the process of a
//! sender is read once, `MAX_SENDERS` at most. The desktop files are read on the first
//! question, and again when one of their folders changed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use mime_apps::identity::{self, Candidate, Proc, Process, WindowKeys};
use sherlock_ui::notifications as ui;

use crate::markup;
use crate::model::{self, Icon};

/// Application names and hints that say nothing of the application: a runtime, a toolkit, a
/// relay. Compared without case; anything that starts with `electron` too.
pub const GENERIC: [&str; 14] = [
    "electron",
    "chromium",
    "chromium-browser",
    "notify-send",
    "libnotify",
    "node",
    "nodejs",
    "python",
    "python3",
    "java",
    "gdbus",
    "dbus-send",
    "application",
    "app",
];

/// Programs that send notifications for others: never the application (rule 3).
const RELAYS: [&str; 8] = [
    "notify-send",
    "gdbus",
    "dbus-send",
    "busctl",
    "qdbus",
    "qdbus6",
    "dunstify",
    "kdialog",
];

/// Answers kept before they are all forgotten, and senders whose process is kept.
pub const MAX_ANSWERS: usize = 128;
pub const MAX_SENDERS: usize = 64;
/// Desktop files read at most: far more than any system has.
const MAX_APPS: usize = 8192;
/// Longest application name or hint kept as a key, in bytes.
const MAX_KEY_BYTES: usize = 255;
/// How often the folders of the desktop files are looked at again, at most.
const RECHECK: Duration = Duration::from_secs(2);

/// The application of a notification, as the daemon shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Origin {
    /// Its name; empty when unknown (the bubble says « Application »).
    pub name: String,
    /// Its desktop file id, without `.desktop`, when one was found or the hint named one.
    pub desktop_id: Option<String>,
    /// The `Icon` of its desktop file (a theme name or a path), or its Flatpak id: what the
    /// notification centre looks up.
    pub icon_name: Option<String>,
    /// That icon, read (`Icon::None` when there is none).
    pub icon: Icon,
}

impl Origin {
    /// Rules 4 and 5 only: the application name as it came, written sensibly, or nothing.
    pub fn plain(app_name: &str) -> Self {
        Self {
            name: pretty(app_name),
            ..Self::default()
        }
    }

    /// Whether no rule found the application.
    pub fn unknown(&self) -> bool {
        self.name.is_empty()
    }
}

/// Whether `name` says nothing of the application (`GENERIC`).
pub fn generic(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    name.is_empty() || name.starts_with("electron") || GENERIC.contains(&name.as_str())
}

/// The application name `app_name` as it is shown when no desktop file matches: empty when it
/// is generic; the last part of a reverse-DNS id (`com.discordapp.Discord`); a name all in
/// lower case starts with a capital, its dashes as spaces (`discord`, `telegram-desktop`).
pub fn pretty(app_name: &str) -> String {
    let name = app_name.trim();
    if generic(name) {
        return String::new();
    }
    let single = !name.contains(char::is_whitespace);
    let name = if single && name.matches('.').count() >= 2 {
        name.rsplit('.').next().unwrap_or(name)
    } else {
        name
    };
    let name = if single && !name.chars().any(char::is_uppercase) {
        let spaced = name.replace(['-', '_'], " ");
        let mut chars = spaced.trim().chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    } else {
        name.to_owned()
    };
    markup::clean(&name, ui::MAX_APP_NAME_CHARS)
}

/// What the resolver knows of a desktop file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct App {
    id: String,
    /// `Name` in the user's language, and as written.
    name: String,
    plain_name: Option<String>,
    icon: Option<String>,
    wm_class: Option<String>,
    exec: String,
    no_display: bool,
}

/// The value of `key` in the `[Desktop Entry]` group of a desktop file's `text`, untranslated.
pub(crate) fn entry_key(text: &str, key: &str) -> Option<String> {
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

/// The applications of the `applications` folders of `data`, the first of an id winning.
fn read_apps(data: &[PathBuf], locales: &[String]) -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in data {
        for (id, path) in mime_apps::entry::desktop_files(&dir.join("applications")) {
            if apps.len() >= MAX_APPS {
                return apps;
            }
            if !seen.insert(id.clone()) {
                continue;
            }
            let Some(text) = mime_apps::entry::read_entry(&path) else {
                continue;
            };
            let Some(entry) = mime_apps::entry::parse(&id, &path, &text, locales) else {
                continue;
            };
            apps.push(App {
                id: entry
                    .id
                    .strip_suffix(".desktop")
                    .unwrap_or(&entry.id)
                    .to_owned(),
                name: entry.name,
                plain_name: entry_key(&text, "Name"),
                icon: entry.icon.filter(|i| !i.trim().is_empty()),
                wm_class: entry_key(&text, "StartupWMClass"),
                exec: entry.exec,
                no_display: entry.no_display,
            });
        }
    }
    apps
}

/// When each `applications` folder of `data` last changed: the files are read again when it
/// differs.
fn stamp(data: &[PathBuf]) -> Vec<Option<SystemTime>> {
    data.iter()
        .map(|dir| {
            std::fs::metadata(dir.join("applications"))
                .and_then(|m| m.modified())
                .ok()
        })
        .collect()
}

/// The data folders of the session, the Flatpak exports added when the session lacks them.
fn session_data() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    let dirs = mime_apps::Dirs::from_env(&home);
    let mut data: Vec<PathBuf> = dirs.data().cloned().collect();
    for flatpak in [
        dirs.data_home.join("flatpak/exports/share"),
        PathBuf::from("/var/lib/flatpak/exports/share"),
    ] {
        if !data.contains(&flatpak) {
            data.push(flatpak);
        }
    }
    data
}

/// Locales to try for application names, most specific first: `fr_FR`, then `fr` (as the
/// launcher reads them).
fn session_locales() -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let base = raw.split(['.', '@']).next().unwrap_or_default();
    match base.split_once('_') {
        _ if base.is_empty() || base == "C" || base == "POSIX" => Vec::new(),
        Some((language, _)) => vec![base.to_owned(), language.to_owned()],
        None => vec![base.to_owned()],
    }
}

/// The desktop id of a systemd unit an application launcher started a program in, after the
/// XDG convention: `app-<launcher>-<id>-<random>.scope` or `app-<launcher>-<id>@<random>.service`
/// (the launcher is optional), the id escaped (`\x2d` for a dash).
pub fn unit_app_id(unit: &str) -> Option<String> {
    let rest = unit.strip_prefix("app-")?;
    let head = if let Some(scope) = rest.strip_suffix(".scope") {
        scope.rsplit_once('-')?.0
    } else {
        let service = rest.strip_suffix(".service")?;
        service.split_once('@').map_or(service, |(head, _)| head)
    };
    // Without a dash, the id alone; else the launcher and the id (an id's own dashes are
    // escaped).
    let escaped = head.split_once('-').map_or(head, |(_, id)| id);
    let mut bytes = Vec::with_capacity(escaped.len());
    let mut rest = escaped.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        if first == b'\\'
            && let Some(hex) = tail.strip_prefix(b"x").and_then(|t| t.get(..2))
            && let Ok(byte) = u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16)
        {
            bytes.push(byte);
            rest = &tail[3..];
        } else {
            bytes.push(first);
            rest = tail;
        }
    }
    let id = String::from_utf8(bytes).ok()?;
    model::desktop_id(&id).then_some(id)
}

/// What the resolver keeps of a sender.
#[derive(Debug, Clone, Default)]
struct Sender {
    pid: Option<u32>,
    /// Read on the first question that needs it.
    process: Option<Option<Process>>,
}

/// How icons are found: the session's themes, or folders of the tests.
enum Icons {
    Session,
    In(icon_theme::Lookup),
}

/// Finds the application of each notification. One per daemon, behind the core's lock.
pub struct Resolver {
    data: Vec<PathBuf>,
    locales: Vec<String>,
    proc: Proc,
    proc_root: PathBuf,
    path: Vec<PathBuf>,
    icons: Icons,
    apps: Option<Arc<Vec<App>>>,
    stamp: Vec<Option<SystemTime>>,
    checked: Option<Instant>,
    answers: HashMap<(String, Option<String>, String), Arc<Origin>>,
    senders: HashMap<String, Sender>,
}

impl std::fmt::Debug for Resolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resolver")
            .field("data", &self.data)
            .field("answers", &self.answers.len())
            .field("senders", &self.senders.len())
            .finish_non_exhaustive()
    }
}

impl Resolver {
    /// The session's: its data folders (and the Flatpak exports), its language, `/proc`,
    /// `PATH`, its icon themes.
    pub fn system() -> Self {
        let path = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        let data = session_data();
        Self::with_icons(
            data,
            session_locales(),
            "/proc".into(),
            path,
            Icons::Session,
        )
    }

    /// Desktop files and icons (hicolor) of `data`, names in `locales`, processes read in
    /// `proc_root` (a folder laid out as `/proc` in the tests), programs in `path`.
    pub fn new(
        data: Vec<PathBuf>,
        locales: Vec<String>,
        proc_root: impl Into<PathBuf>,
        path: Vec<PathBuf>,
    ) -> Self {
        let icons = Icons::In(icon_theme::Lookup::new(&data, None, None));
        Self::with_icons(data, locales, proc_root.into(), path, icons)
    }

    fn with_icons(
        data: Vec<PathBuf>,
        locales: Vec<String>,
        proc_root: PathBuf,
        path: Vec<PathBuf>,
        icons: Icons,
    ) -> Self {
        Self {
            icons,
            data,
            locales,
            proc: Proc::new(proc_root.clone()),
            proc_root,
            path,
            apps: None,
            stamp: Vec::new(),
            checked: None,
            answers: HashMap::new(),
            senders: HashMap::new(),
        }
    }

    /// Whether the process of `sender` is already known: the server asks the bus only once.
    pub fn knows(&self, sender: &str) -> bool {
        self.senders.contains_key(sender)
    }

    /// The application of a notification of `sender` (its unique bus name), with the
    /// `desktop-entry` hint `hint` and the application name `app_name`; `pid` is the process of
    /// the sender, when the server just asked the bus.
    pub fn resolve(
        &mut self,
        sender: &str,
        pid: Option<u32>,
        hint: Option<&str>,
        app_name: &str,
    ) -> Arc<Origin> {
        if !sender.is_empty() && !self.senders.contains_key(sender) {
            if self.senders.len() >= MAX_SENDERS {
                self.senders.clear();
            }
            let pid = pid.filter(|p| *p > 0);
            let known = Sender { pid, process: None };
            self.senders.insert(sender.to_owned(), known);
        }
        self.refresh();
        let bounded = |text: &str| text[..text.floor_char_boundary(MAX_KEY_BYTES)].to_owned();
        let app_name = bounded(app_name.trim());
        let hint = hint.map(bounded);
        let key = (sender.to_owned(), hint.clone(), app_name.clone());
        if let Some(answer) = self.answers.get(&key) {
            return Arc::clone(answer);
        }
        let answer = Arc::new(self.find(sender, hint.as_deref(), &app_name));
        if self.answers.len() >= MAX_ANSWERS {
            self.answers.clear();
        }
        self.answers.insert(key, Arc::clone(&answer));
        answer
    }

    /// The desktop files are read again, and the answers forgotten, when one of their folders
    /// changed; looked at every `RECHECK` at most.
    fn refresh(&mut self) {
        let now = Instant::now();
        if self
            .checked
            .is_some_and(|at| now.duration_since(at) < RECHECK)
        {
            return;
        }
        self.checked = Some(now);
        let stamp = stamp(&self.data);
        if self.apps.is_some() && stamp != self.stamp {
            self.apps = None;
            self.answers.clear();
        }
        self.stamp = stamp;
    }

    fn apps(&mut self) -> Arc<Vec<App>> {
        let apps = self
            .apps
            .get_or_insert_with(|| Arc::new(read_apps(&self.data, &self.locales)));
        Arc::clone(apps)
    }

    /// The rules of the module, in their order.
    fn find(&mut self, sender: &str, hint: Option<&str>, app_name: &str) -> Origin {
        let apps = self.apps();
        // `chromium` is Chromium's own hint: only Electron's says nothing.
        let hint = hint
            .filter(|h| !h.trim().is_empty() && !h.to_ascii_lowercase().starts_with("electron"));
        // 1. The hint.
        if let Some(found) = hint.and_then(|h| by_name(&apps, h)) {
            return self.origin(&apps[found]);
        }
        // 2. The application name.
        let name = Some(app_name).filter(|n| !generic(n));
        if let Some(found) = name.and_then(|n| by_name(&apps, n)) {
            return self.origin(&apps[found]);
        }
        // 3. The sender's process.
        if let Some(found) = self.by_process(sender, &apps) {
            return found;
        }
        // 4 and 5. The name as it came, or nothing; a hint that named no file is still the
        // entry a click looks for.
        let mut plain = Origin::plain(app_name);
        let hint = hint.and_then(model::desktop_entry);
        if plain.unknown()
            && let Some(hint) = &hint
        {
            plain.name = pretty(hint);
        }
        plain.desktop_id = hint;
        plain
    }

    /// Rule 3.
    fn by_process(&mut self, sender: &str, apps: &[App]) -> Option<Origin> {
        let known = self.senders.get_mut(sender)?;
        let pid = known.pid?;
        let process = known
            .process
            .get_or_insert_with(|| Some(self.proc.process(pid)))
            .clone()?;
        let program = process
            .exe
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if program.starts_with("xdg-desktop-portal") || RELAYS.contains(&program.as_str()) {
            return None;
        }
        let candidates: Vec<Candidate> = apps.iter().map(candidate).collect();
        let keys = WindowKeys {
            app_id: "",
            instance: "",
            pid: Some(pid),
        };
        if let Some(found) = identity::owner(&keys, Some(&process), &candidates, &self.path) {
            return Some(self.origin(&apps[found]));
        }
        // A Flatpak without a desktop file of its own: its id, its icon by that id.
        if let Some(id) = process.flatpak.filter(|id| model::desktop_id(id)) {
            return Some(Origin {
                name: pretty(&id),
                icon: self.icon(&id),
                icon_name: Some(id.clone()),
                desktop_id: Some(id),
            });
        }
        // The scope another launcher started it in.
        let unit = self.unit(pid)?;
        let parent_unit = self.proc.parent(pid).and_then(|p| self.unit(p));
        if parent_unit.as_deref() == Some(unit.as_str()) {
            // Started by another program of that scope (a shell in a terminal): not its own.
            return None;
        }
        let id = unit_app_id(&unit)?;
        let found = apps.iter().position(|a| a.id.eq_ignore_ascii_case(&id))?;
        Some(self.origin(&apps[found]))
    }

    /// The last part of the cgroup of `pid` (version 2).
    fn unit(&self, pid: u32) -> Option<String> {
        let file = self.proc_root.join(pid.to_string()).join("cgroup");
        let text = mime_apps::file::read_bounded(&file, 64 * 1024).ok()?;
        let path = text.lines().find_map(|l| l.strip_prefix("0::"))?;
        Some(path.rsplit('/').next().unwrap_or(path).to_owned())
    }

    fn origin(&self, app: &App) -> Origin {
        let name = markup::clean(&app.name, ui::MAX_APP_NAME_CHARS);
        let name = if name.is_empty() {
            pretty(&app.id)
        } else {
            name
        };
        Origin {
            name,
            desktop_id: Some(app.id.clone()),
            icon: app.icon.as_deref().map_or(Icon::None, |i| self.icon(i)),
            icon_name: app.icon.clone(),
        }
    }

    /// The icon `value` of a desktop file: a path, or a name of the themes.
    fn icon(&self, value: &str) -> Icon {
        match &self.icons {
            Icons::Session => model::named(value),
            Icons::In(lookup) => model::named_in(value, lookup),
        }
    }
}

fn candidate(app: &App) -> Candidate<'_> {
    Candidate {
        id: &app.id,
        wm_class: app.wm_class.as_deref(),
        exec: Some(&app.exec),
        no_display: app.no_display,
    }
}

/// Rules 1 and 2 for `name`: the desktop file of that id, `StartupWMClass` or reverse-DNS last
/// part (the dock's rules, `mime_apps::identity`), else of that `Name`.
fn by_name(apps: &[App], name: &str) -> Option<usize> {
    let name = name.trim();
    // `org.telegram.desktop` is an id of its own; `firefox.desktop` names `firefox`.
    std::iter::once(name)
        .chain(name.strip_suffix(".desktop"))
        .filter(|n| !n.is_empty())
        .find_map(|n| by_exact_name(apps, n))
}

fn by_exact_name(apps: &[App], name: &str) -> Option<usize> {
    if let Some(found) = apps.iter().position(|a| a.id.eq_ignore_ascii_case(name)) {
        return Some(found);
    }
    let candidates: Vec<Candidate> = apps.iter().map(candidate).collect();
    let keys = WindowKeys {
        app_id: name,
        ..WindowKeys::default()
    };
    identity::owner(&keys, None, &candidates, &[]).or_else(|| {
        let named = |a: &App| {
            a.name.eq_ignore_ascii_case(name)
                || a.plain_name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
        };
        apps.iter()
            .position(|a| named(a) && !a.no_display)
            .or_else(|| apps.iter().position(named))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_names_say_nothing() {
        for name in [
            "",
            " ",
            "Electron",
            "electron",
            "electron28",
            "chromium",
            "notify-send",
        ] {
            assert!(generic(name), "{name}");
            assert_eq!(pretty(name), "", "{name}");
        }
        assert!(!generic("Discord") && !generic("Chromium Web Browser"));
    }

    #[test]
    fn a_name_as_it_came_is_written_sensibly() {
        assert_eq!(pretty("discord"), "Discord");
        assert_eq!(pretty("com.discordapp.Discord"), "Discord");
        assert_eq!(pretty("telegram-desktop"), "Telegram desktop");
        assert_eq!(pretty("Telegram Desktop"), "Telegram Desktop");
        assert_eq!(pretty("iTerm"), "iTerm");
        assert_eq!(pretty("  Mises à jour "), "Mises à jour");
        assert_eq!(pretty("node.js"), "Node.js");
        // A hint that names no desktop file: its name, the entry a click looks for.
        let (dir, mut resolver) = catalog("plain", &[]);
        let origin = resolver.resolve("", None, Some("telegram-desktop.desktop"), "");
        assert_eq!(origin.name, "Telegram desktop");
        assert_eq!(origin.desktop_id.as_deref(), Some("telegram-desktop"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_unit_a_launcher_started_a_program_in_names_its_entry() {
        let id = |unit: &str| unit_app_id(unit);
        assert_eq!(
            id("app-gnome-org.signal.Signal-4242.scope").as_deref(),
            Some("org.signal.Signal")
        );
        assert_eq!(
            id("app-flatpak-com.discordapp.Discord-12345.scope").as_deref(),
            Some("com.discordapp.Discord")
        );
        assert_eq!(
            id("app-gnome-google\\x2dchrome-999.scope").as_deref(),
            Some("google-chrome")
        );
        assert_eq!(
            id("app-dbus\\x2d:1.2\\x2dorg.gnome.Nautilus@0.service").as_deref(),
            None,
            "a launcher with an escaped dash is no id"
        );
        assert_eq!(
            id("app-kde-org.telegram.desktop@a1b2.service").as_deref(),
            Some("org.telegram.desktop")
        );
        assert_eq!(
            id("app-code@1.service").as_deref(),
            Some("code"),
            "no launcher"
        );
        for refused in [
            "session-2.scope",
            "app-.scope",
            "app-gnome-a b-1.scope",
            "user@1000.service",
        ] {
            assert_eq!(id(refused), None, "{refused}");
        }
    }

    /// A folder of desktop files `(id, name, exec, wm_class)`, and its resolver.
    fn catalog(name: &str, apps: &[(&str, &str, &str, Option<&str>)]) -> (PathBuf, Resolver) {
        let dir = std::env::temp_dir().join(format!("notifications-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let applications = dir.join("data/applications");
        std::fs::create_dir_all(&applications).unwrap();
        for (id, name, exec, class) in apps {
            let mut text =
                format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\nIcon={id}\n");
            if let Some(class) = class {
                text.push_str(&format!("StartupWMClass={class}\n"));
            }
            std::fs::write(applications.join(format!("{id}.desktop")), text).unwrap();
        }
        let resolver = Resolver::new(
            vec![dir.join("data")],
            Vec::new(),
            dir.join("proc"),
            Vec::new(),
        );
        (dir, resolver)
    }

    /// What the usual applications send, natively and as Flatpaks: their name, often generic,
    /// and their `desktop-entry` hint, which does not always name their desktop file.
    #[test]
    fn the_usual_applications_are_found_native_or_flatpak() {
        let (native_dir, mut native) = catalog(
            "native",
            &[
                ("firefox", "Firefox", "/usr/lib/firefox/firefox %u", None),
                ("chromium", "Chromium", "/usr/bin/chromium %U", None),
                (
                    "google-chrome",
                    "Google Chrome",
                    "/usr/bin/google-chrome-stable %U",
                    None,
                ),
                ("slack", "Slack", "/usr/bin/slack %U", Some("Slack")),
                (
                    "signal-desktop",
                    "Signal",
                    "signal-desktop -- %u",
                    Some("Signal"),
                ),
                (
                    "org.telegram.desktop",
                    "Telegram",
                    "Telegram -- %u",
                    Some("TelegramDesktop"),
                ),
                ("spotify", "Spotify", "spotify %U", Some("spotify")),
                ("steam", "Steam", "/usr/bin/steam %U", Some("Steam")),
                (
                    "code",
                    "Visual Studio Code",
                    "/usr/share/code/code %F",
                    Some("Code"),
                ),
                (
                    "org.mozilla.Thunderbird",
                    "Thunderbird",
                    "thunderbird %u",
                    None,
                ),
                ("discord", "Discord", "/usr/bin/discord", Some("discord")),
            ],
        );
        let flatpak_exec = "/usr/bin/flatpak run app";
        let (flatpak_dir, mut flatpak) = catalog(
            "flatpak",
            &[
                (
                    "org.mozilla.firefox",
                    "Firefox",
                    flatpak_exec,
                    Some("firefox"),
                ),
                ("org.chromium.Chromium", "Chromium", flatpak_exec, None),
                ("com.google.Chrome", "Google Chrome", flatpak_exec, None),
                ("com.slack.Slack", "Slack", flatpak_exec, None),
                ("org.signal.Signal", "Signal", flatpak_exec, None),
                ("org.telegram.desktop", "Telegram", flatpak_exec, None),
                ("com.spotify.Client", "Spotify", flatpak_exec, None),
                ("com.valvesoftware.Steam", "Steam", flatpak_exec, None),
                (
                    "com.visualstudio.code",
                    "Visual Studio Code",
                    flatpak_exec,
                    None,
                ),
                ("org.mozilla.Thunderbird", "Thunderbird", flatpak_exec, None),
                (
                    "com.discordapp.Discord",
                    "Discord",
                    flatpak_exec,
                    Some("discord"),
                ),
            ],
        );
        // Application name, hint; the name shown, natively then as a Flatpak.
        let sent = [
            ("Firefox", Some("firefox"), "Firefox"),
            ("", Some("org.mozilla.firefox"), "Firefox"),
            ("Chromium", Some("chromium"), "Chromium"),
            ("chromium", Some("org.chromium.Chromium"), "Chromium"),
            ("Google Chrome", Some("google-chrome"), "Google Chrome"),
            ("Google Chrome", Some("com.google.Chrome"), "Google Chrome"),
            ("Slack", Some("slack"), "Slack"),
            ("Electron", Some("slack.desktop"), "Slack"),
            ("Signal", Some("signal-desktop"), "Signal"),
            ("signal", None, "Signal"),
            ("Telegram Desktop", Some("org.telegram.desktop"), "Telegram"),
            ("Spotify", Some("spotify"), "Spotify"),
            ("Steam", Some("steam"), "Steam"),
            ("Code", Some("code"), "Visual Studio Code"),
            (
                "Thunderbird",
                Some("org.mozilla.Thunderbird"),
                "Thunderbird",
            ),
            ("Thunderbird", Some("thunderbird"), "Thunderbird"),
            ("", Some("discord"), "Discord"),
            ("discord", None, "Discord"),
            ("Electron", Some("com.discordapp.Discord"), "Discord"),
        ];
        for (app, hint, expected) in sent {
            for (catalog, resolver) in [("native", &mut native), ("flatpak", &mut flatpak)] {
                let origin = resolver.resolve(":1.9", None, hint, app);
                assert_eq!(origin.name, expected, "{catalog}: {app:?} {hint:?}");
                assert!(origin.desktop_id.is_some(), "{catalog}: {app:?} {hint:?}");
                assert_eq!(origin.icon_name, origin.desktop_id, "{catalog}");
            }
        }
        // Remembered, and bounded.
        assert!(native.knows(":1.9") && !native.knows(":1.10"));
        for i in 0..(MAX_ANSWERS + 10) {
            native.resolve(&format!(":2.{i}"), None, None, "Firefox");
        }
        assert!(native.answers.len() <= MAX_ANSWERS && native.senders.len() <= MAX_SENDERS);
        std::fs::remove_dir_all(native_dir).unwrap();
        std::fs::remove_dir_all(flatpak_dir).unwrap();
    }
}
