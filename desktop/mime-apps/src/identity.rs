//! Which application a window belongs to (lot D-74): the desktop entry the dock shows a window
//! under, with that entry's name and icon, and pins it as.
//!
//! A window says little of itself: a Wayland `app_id`, or an X11 class and instance, which an
//! application chooses as it likes (Electron after its `package.json`, Chromium's web apps after
//! a hash, Flatpak's applications often after their program rather than their id). The process
//! of its client, which the compositor gives (`sherlock_shell_v1` version 11), tells more: its
//! sandbox, the scope the session started it in, its program. `owner` tries, in this order:
//!
//! 1. The sandbox: a Flatpak (`/.flatpak-info` in the process's root, else its cgroup
//!    `app-flatpak-<id>-<n>.scope`) or a Snap (`snap.<name>.<app>…scope`) owns its windows; the
//!    rules below choose among its own entries, its main entry otherwise.
//! 2. The names, the X11 instance first (it is the more precise: `crx_<hash>` for a web app
//!    whose class is `Chromium`), then the `app_id` or class: an entry of that desktop id,
//!    ignoring case, then an entry whose `StartupWMClass` is that name.
//! 3. Chromium's web apps on Wayland: `chrome-<hash>-<profile>` is the entry whose
//!    `StartupWMClass` is `crx_<hash>`.
//! 4. Electron's `--class <name>` on the command line, as a name of rule 2.
//! 5. A reverse-DNS name against a short one: `konsole` and `org.kde.konsole` (lot D-21d).
//! 6. The scope our session started the application in (`app-sherlockos-<id>-<n>.scope`, lot
//!    D-53), when the process is the one started (or the program a wrapper script started): an
//!    application started from a terminal or by another application is in their scope, and is
//!    not theirs.
//! 7. An AppImage (`APPIMAGE` in its environment) or a program by its path: the entry whose
//!    `Exec` program is that file.
//! 8. The program's name against the name of the entries' `Exec` program, when it is not an
//!    interpreter or a runtime that many applications share.
//!
//! The process is read from a `/proc` that tests replace with a folder of their own.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// What the rules know of a desktop entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate<'a> {
    /// Desktop file id, without `.desktop`.
    pub id: &'a str,
    /// `StartupWMClass`.
    pub wm_class: Option<&'a str>,
    /// `Exec`.
    pub exec: Option<&'a str>,
    /// `NoDisplay`: never preferred to an entry that shows.
    pub no_display: bool,
}

/// What a window says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowKeys<'a> {
    /// Wayland `app_id`, or the X11 class.
    pub app_id: &'a str,
    /// The X11 instance, empty for a Wayland window.
    pub instance: &'a str,
    /// The process of its client, when the compositor knows it.
    pub pid: Option<u32>,
}

/// What `/proc` tells of the process of a window.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Process {
    pub pid: u32,
    /// The Flatpak application it runs in.
    pub flatpak: Option<String>,
    /// The Snap it runs in: its name and its application.
    pub snap: Option<(String, String)>,
    /// The desktop id of the scope our session started it in, when it is the process started
    /// there or the one its wrapper script started (rule 6).
    pub scope: Option<String>,
    /// Its program (`/proc/<pid>/exe`).
    pub exe: Option<PathBuf>,
    /// Its command line.
    pub args: Vec<String>,
    /// The AppImage it runs from (`APPIMAGE` in its environment).
    pub appimage: Option<PathBuf>,
}

/// Programs that run other ones, or that many applications share: their name says nothing of
/// the application (rule 8).
const GENERIC: [&str; 22] = [
    "sh",
    "bash",
    "dash",
    "zsh",
    "fish",
    "env",
    "python",
    "python2",
    "python3",
    "perl",
    "ruby",
    "node",
    "java",
    "mono",
    "electron",
    "flatpak",
    "bwrap",
    "wine",
    "wine64",
    "wine-preloader",
    "wine64-preloader",
    "sherlockos-gpu-run",
];

/// Interpreters a wrapper script runs in (rule 6).
const SHELLS: [&str; 6] = ["sh", "bash", "dash", "zsh", "env", "fish"];

/// The most read of a file of `/proc`: a command line or an environment is a few kilobytes.
const MAX_READ: u64 = 256 * 1024;

/// The unit prefix of the scopes the session starts applications in (`launch::unit`).
const SCOPE_PREFIX: &str = "app-sherlockos-";

/// Where the processes are read: `/proc`, or a folder laid out the same way.
#[derive(Debug, Clone)]
pub struct Proc {
    root: PathBuf,
}

impl Default for Proc {
    fn default() -> Self {
        Self::new("/proc")
    }
}

impl Proc {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn file(&self, pid: u32, name: &str) -> PathBuf {
        self.root.join(pid.to_string()).join(name)
    }

    /// Reads a small file of the process, its first `MAX_READ` bytes; `None` when it cannot.
    fn read(&self, pid: u32, name: &str) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(self.file(pid, name))
            .ok()?
            .take(MAX_READ)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(bytes)
    }

    /// The cgroup of `pid` (version 2: the line `0::<path>`), its last part.
    fn cgroup(&self, pid: u32) -> Option<String> {
        let text = String::from_utf8(self.read(pid, "cgroup")?).ok()?;
        let path = text
            .lines()
            .find_map(|l| l.strip_prefix("0::"))
            .or_else(|| text.lines().rev().find_map(|l| l.splitn(3, ':').nth(2)))?;
        Some(path.rsplit('/').next().unwrap_or(path).to_owned())
    }

    /// The parent of `pid` (the fourth field of `stat`, after the name in parentheses).
    pub fn parent(&self, pid: u32) -> Option<u32> {
        let stat = String::from_utf8(self.read(pid, "stat")?).ok()?;
        let after = &stat[stat.rfind(')')? + 1..];
        after.split_whitespace().nth(1)?.parse().ok()
    }

    fn exe(&self, pid: u32) -> Option<PathBuf> {
        let exe = std::fs::read_link(self.file(pid, "exe")).ok()?;
        // A program replaced while it runs reads `… (deleted)`.
        let text = exe.to_string_lossy();
        Some(match text.strip_suffix(" (deleted)") {
            Some(path) => PathBuf::from(path),
            None => exe,
        })
    }

    fn args(&self, pid: u32) -> Vec<String> {
        self.read(pid, "cmdline")
            .map(|bytes| {
                bytes
                    .split(|b| *b == 0)
                    .filter(|a| !a.is_empty())
                    .map(|a| String::from_utf8_lossy(a).into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn environment(&self, pid: u32, key: &str) -> Option<String> {
        let bytes = self.read(pid, "environ")?;
        bytes.split(|b| *b == 0).find_map(|pair| {
            let value = pair.strip_prefix(key.as_bytes())?.strip_prefix(b"=")?;
            Some(String::from_utf8_lossy(value).into_owned())
        })
    }

    /// The Flatpak application of `pid`: `[Application] name` in `/.flatpak-info` of its root,
    /// else its cgroup.
    fn flatpak(&self, pid: u32, cgroup: Option<&str>) -> Option<String> {
        if let Ok(text) =
            crate::file::read_bounded(&self.file(pid, "root/.flatpak-info"), 64 * 1024)
        {
            let mut group = "";
            for line in text.lines().map(str::trim) {
                if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                    group = name;
                } else if group == "Application"
                    && let Some(name) = line.strip_prefix("name=")
                    && !name.trim().is_empty()
                {
                    return Some(name.trim().to_owned());
                }
            }
        }
        let scope = cgroup?
            .strip_prefix("app-flatpak-")?
            .strip_suffix(".scope")?;
        let (id, _) = scope.rsplit_once('-')?;
        (!id.is_empty()).then(|| id.to_owned())
    }

    /// The desktop id of our scope `cgroup`, when `pid` is the process started in it, or the
    /// one a wrapper script started in it started.
    fn scope(&self, pid: u32, cgroup: &str) -> Option<String> {
        let id = scope_id(cgroup)?;
        let parent = self.parent(pid)?;
        let in_scope = |p: u32| self.cgroup(p).as_deref() == Some(cgroup);
        if !in_scope(parent) {
            return Some(id);
        }
        let grandparent = self.parent(parent)?;
        let wrapper = self
            .exe(parent)
            .as_deref()
            .and_then(base_name)
            .is_some_and(|name| SHELLS.contains(&name));
        (wrapper && !in_scope(grandparent)).then_some(id)
    }

    /// Everything the rules read of `pid`.
    pub fn process(&self, pid: u32) -> Process {
        let cgroup = self.cgroup(pid);
        Process {
            pid,
            flatpak: self.flatpak(pid, cgroup.as_deref()),
            snap: cgroup.as_deref().and_then(snap),
            scope: cgroup.as_deref().and_then(|c| self.scope(pid, c)),
            exe: self.exe(pid),
            args: self.args(pid),
            appimage: self
                .environment(pid, "APPIMAGE")
                .filter(|p| p.starts_with('/'))
                .map(PathBuf::from),
        }
    }
}

/// The desktop id in our scope's name `app-sherlockos-<escaped id>-<random>.scope`, unescaped
/// as `launch::unit` escaped it.
pub fn scope_id(cgroup: &str) -> Option<String> {
    let rest = cgroup.strip_prefix(SCOPE_PREFIX)?.strip_suffix(".scope")?;
    let (escaped, random) = rest.rsplit_once('-')?;
    if random.is_empty() || !random.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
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
    String::from_utf8(bytes).ok().filter(|id| !id.is_empty())
}

/// The Snap and its application in a cgroup `snap.<name>.<app>-<uuid>.scope` (or, with an older
/// snapd, `snap.<name>.<app>.<uuid>.scope`).
fn snap(cgroup: &str) -> Option<(String, String)> {
    let rest = cgroup.strip_prefix("snap.")?.strip_suffix(".scope")?;
    let mut parts = rest.splitn(3, '.');
    let (name, app) = (parts.next()?, parts.next()?);
    let app = match app.len().checked_sub(37) {
        Some(at) if app.as_bytes()[at] == b'-' && is_uuid(&app[at + 1..]) => &app[..at],
        _ => app,
    };
    (!name.is_empty() && !app.is_empty()).then(|| (name.to_owned(), app.to_owned()))
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn base_name(path: &Path) -> Option<&str> {
    path.file_name().and_then(OsStr::to_str)
}

/// The program an `Exec` line starts: its first word, past `env` and its assignments and past
/// `sherlockos-gpu-run`.
pub fn exec_program(exec: &str) -> Option<String> {
    let words = crate::entry::split(exec);
    let mut words = words.into_iter().peekable();
    while let Some(word) = words.next() {
        let name = word.rsplit('/').next().unwrap_or(&word);
        if name == "env" || name == crate::games::GPU_RUN {
            // `env` takes options and assignments before the program.
            while words
                .peek()
                .is_some_and(|w| w.starts_with('-') || w.contains('='))
            {
                words.next();
            }
            continue;
        }
        return Some(word);
    }
    None
}

/// The window's names for rule 2, the more precise first.
fn names<'a>(keys: &WindowKeys<'a>) -> Vec<&'a str> {
    let mut names = Vec::with_capacity(2);
    for name in [keys.instance, keys.app_id] {
        if !name.is_empty() && !names.iter().any(|n: &&str| n.eq_ignore_ascii_case(name)) {
            names.push(name);
        }
    }
    names
}

/// Rule 2 for one name among `entries` (by their indices in `all`): the entry of that desktop
/// id, else the entry whose `StartupWMClass` it is, one that shows first.
fn by_name(name: &str, all: &[Candidate], among: &[usize]) -> Option<usize> {
    let name = name.strip_suffix(".desktop").unwrap_or(name);
    if let Some(&i) = among
        .iter()
        .find(|&&i| all[i].id.eq_ignore_ascii_case(name))
    {
        return Some(i);
    }
    let classed: Vec<usize> = among
        .iter()
        .copied()
        .filter(|&i| {
            all[i]
                .wm_class
                .is_some_and(|c| c.eq_ignore_ascii_case(name))
        })
        .collect();
    classed
        .iter()
        .copied()
        .find(|&i| !all[i].no_display)
        .or_else(|| classed.first().copied())
}

/// Rules 2 to 4 among `among`.
fn by_names(
    keys: &WindowKeys,
    process: Option<&Process>,
    all: &[Candidate],
    among: &[usize],
) -> Option<usize> {
    if let Some(found) = names(keys).into_iter().find_map(|n| by_name(n, all, among)) {
        return Some(found);
    }
    if let Some(hash) = web_app(keys.app_id)
        && let Some(found) = by_name(&format!("crx_{hash}"), all, among)
    {
        return Some(found);
    }
    let class = process.and_then(|p| electron_class(&p.args))?;
    by_name(class, all, among)
}

/// The hash of a Chromium web app's Wayland `app_id`, `<browser>-<32 letters a to p>-<profile>`.
fn web_app(app_id: &str) -> Option<&str> {
    let (_, rest) = app_id.split_once('-')?;
    let (hash, profile) = rest.split_once('-')?;
    (hash.len() == 32 && hash.bytes().all(|b| (b'a'..=b'p').contains(&b)) && !profile.is_empty())
        .then_some(hash)
}

/// Electron's and Chromium's `--class=<name>` or `--class <name>`.
fn electron_class(args: &[String]) -> Option<&str> {
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        if let Some(class) = arg.strip_prefix("--class=") {
            return Some(class).filter(|c| !c.is_empty());
        }
        if arg == "--class" {
            return args.next().map(String::as_str).filter(|c| !c.is_empty());
        }
    }
    None
}

/// Rule 5: a short name and a reverse-DNS one, by the latter's last part.
fn by_last_part(app_id: &str, all: &[Candidate]) -> Option<usize> {
    if app_id.is_empty() {
        return None;
    }
    let last = |name: &str| name.rsplit('.').next().unwrap_or(name).to_owned();
    let short = |name: &str| !name.contains('.');
    all.iter().position(|e| {
        (short(app_id) && e.id.contains('.') && last(e.id).eq_ignore_ascii_case(app_id))
            || (short(e.id) && app_id.contains('.') && last(app_id).eq_ignore_ascii_case(e.id))
    })
}

/// Where `program`, as an `Exec` line names it, is: itself when it has a slash, else the first
/// file of that name in `path`.
fn locate(program: &str, path: &[PathBuf]) -> Option<PathBuf> {
    if program.contains('/') {
        return Some(PathBuf::from(program));
    }
    path.iter().map(|d| d.join(program)).find(|p| p.is_file())
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
}

/// The names rule 8 compares: the program's own, or, for an interpreter, the script it runs.
fn program_names(process: &Process) -> Vec<String> {
    let mut found = Vec::new();
    let exe = process.exe.as_deref().and_then(base_name);
    if let Some(name) = exe.filter(|n| !is_generic(n)) {
        found.push(name.to_owned());
    }
    if let Some(name) = process
        .args
        .first()
        .and_then(|a| a.rsplit('/').next())
        .filter(|n| !is_generic(n) && !n.is_empty())
    {
        found.push(name.to_owned());
    }
    if exe.is_some_and(is_generic)
        && let Some(script) = process.args.iter().skip(1).find(|a| !a.starts_with('-'))
        && let Some(name) = script.rsplit('/').next().filter(|n| !is_generic(n))
    {
        found.push(name.to_owned());
    }
    found
}

fn is_generic(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    GENERIC.contains(&name.as_str())
        || name.starts_with("python")
        || name.starts_with("electron")
        || name.starts_with("java")
}

/// The entry a window belongs to, by its index in `entries`: the rules of the module, in their
/// order. `process` is what `Proc::process` read of its pid; `path` the folders of `PATH`.
pub fn owner(
    keys: &WindowKeys,
    process: Option<&Process>,
    entries: &[Candidate],
    path: &[PathBuf],
) -> Option<usize> {
    let all: Vec<usize> = (0..entries.len()).collect();
    // 1. The sandbox.
    if let Some(process) = process {
        let sandboxed = |prefix: &str, main: &str| -> Option<usize> {
            let own: Vec<usize> = all
                .iter()
                .copied()
                .filter(|&i| entries[i].id == main || entries[i].id.starts_with(prefix))
                .collect();
            by_names(keys, Some(process), entries, &own)
                .or_else(|| own.iter().copied().find(|&i| entries[i].id == main))
        };
        if let Some(app) = &process.flatpak
            && let Some(found) = sandboxed(&format!("{app}."), app)
        {
            return Some(found);
        }
        if let Some((name, app)) = &process.snap
            && let Some(found) = sandboxed(&format!("{name}_"), &format!("{name}_{app}"))
        {
            return Some(found);
        }
    }
    // 2 to 5. The names.
    if let Some(found) = by_names(keys, process, entries, &all) {
        return Some(found);
    }
    if let Some(found) = by_last_part(keys.app_id, entries) {
        return Some(found);
    }
    let process = process?;
    // 6. Our scope.
    if let Some(id) = &process.scope
        && let Some(found) = all.iter().copied().find(|&i| entries[i].id == id)
    {
        return Some(found);
    }
    // 7. The AppImage or the program, by its file.
    let programs: Vec<(usize, String)> = all
        .iter()
        .filter_map(|&i| Some((i, exec_program(entries[i].exec?)?)))
        .collect();
    for file in [process.appimage.as_deref(), process.exe.as_deref()]
        .into_iter()
        .flatten()
    {
        if let Some((i, _)) = programs.iter().find(|(_, program)| {
            locate(program, path).is_some_and(|located| same_file(&located, file))
        }) {
            return Some(*i);
        }
    }
    // 8. The program's name.
    let names = program_names(process);
    programs
        .iter()
        .find(|(_, program)| {
            let name = program.rsplit('/').next().unwrap_or(program);
            !is_generic(name) && names.iter().any(|n| n.eq_ignore_ascii_case(name))
        })
        .map(|(i, _)| *i)
}

/// Entries kept in a `Resolver`'s memory before it forgets them all.
const CACHE: usize = 256;

/// `owner`, remembered by window: the same names and process give the same entry until the
/// entries change (`forget`). The processes are read once each.
#[derive(Debug, Default)]
pub struct Resolver {
    proc: Proc,
    path: Vec<PathBuf>,
    answers: HashMap<(String, String, u32), Option<String>>,
}

impl Resolver {
    /// Reads the processes in `proc`, the programs in the folders of `path`.
    pub fn new(proc: Proc, path: Vec<PathBuf>) -> Self {
        Self {
            proc,
            path,
            answers: HashMap::new(),
        }
    }

    /// Reads `/proc` and the session's `PATH`.
    pub fn system() -> Self {
        let path = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        Self::new(Proc::default(), path)
    }

    pub fn proc(&self) -> &Proc {
        &self.proc
    }

    /// A resolver that reads the same `/proc` and `PATH`, its memory empty: for new entries.
    pub fn fresh(&self) -> Self {
        Self::new(self.proc.clone(), self.path.clone())
    }

    /// The desktop id of the entry `keys` belongs to, among `entries`.
    pub fn resolve(&mut self, keys: &WindowKeys, entries: &[Candidate]) -> Option<String> {
        let key = (
            keys.app_id.to_owned(),
            keys.instance.to_owned(),
            keys.pid.unwrap_or(0),
        );
        if let Some(answer) = self.answers.get(&key) {
            return answer.clone();
        }
        let process = keys.pid.filter(|p| *p > 0).map(|p| self.proc.process(p));
        let answer =
            owner(keys, process.as_ref(), entries, &self.path).map(|i| entries[i].id.to_owned());
        if self.answers.len() >= CACHE {
            self.answers.clear();
        }
        self.answers.insert(key, answer.clone());
        answer
    }

    /// The entries changed: every answer is asked again.
    pub fn forget(&mut self) {
        self.answers.clear();
    }
}

/// A name for the file of a desktop entry made for a window (`sherlockos-pinned-<name>`): its
/// letters, digits, dots, dashes and underscores, lower case, the others as dashes.
pub fn pinned_id(name: &str) -> String {
    let mut id = String::from("sherlockos-pinned-");
    let mut last_dash = true;
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            id.push(c);
            last_dash = false;
        } else if !last_dash {
            id.push('-');
            last_dash = true;
        }
    }
    let trimmed = id.trim_end_matches('-').len();
    id.truncate(trimmed);
    if id.ends_with("pinned") {
        id.push_str("-app");
    }
    id
}

/// Quotes `arg` for an `Exec` line when it needs it, as the Desktop Entry specification says:
/// in double quotes, `"`, `` ` ``, `$` and `\` escaped; a `%` doubled.
pub fn exec_quote(arg: &str) -> String {
    let arg = arg.replace('%', "%%");
    let reserved = |c: char| " \t\n\"'\\><~|&;$*?#()`".contains(c);
    if !arg.is_empty() && !arg.chars().any(reserved) {
        return arg;
    }
    let mut quoted = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted
}

/// The text of a desktop entry for a window no entry owns, as GNOME makes one (lot D-74): its
/// `name`, the command line its process was started with (the AppImage rather than its mounted
/// program), its `class` as `StartupWMClass` so that its windows are its own, and `icon`.
/// `None` without a command to start.
pub fn entry_for_window(
    name: &str,
    class: &str,
    icon: Option<&str>,
    process: &Process,
) -> Option<String> {
    let mut args: Vec<String> = process.args.clone();
    if let Some(appimage) = &process.appimage {
        // The AppImage's program runs from a mount that goes with it.
        args = std::iter::once(appimage.to_string_lossy().into_owned())
            .chain(args.into_iter().skip(1))
            .collect();
    } else if let Some(first) = args.first_mut()
        && !first.contains('/')
        && let Some(exe) = &process.exe
    {
        // A bare name found again by `PATH` at the next start is kept as it is, unless it is not
        // there: then the program's own path.
        if !crate::entry::is_executable(first) {
            *first = exe.to_string_lossy().into_owned();
        }
    }
    if args.is_empty() {
        args.push(process.exe.as_ref()?.to_string_lossy().into_owned());
    }
    let exec: Vec<String> = args.iter().map(|a| exec_quote(a)).collect();
    let clean = |text: &str| text.replace(['\n', '\r'], " ");
    let mut text = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\n",
        clean(name),
        exec.join(" ")
    );
    if let Some(icon) = icon.filter(|i| !i.is_empty()) {
        text.push_str(&format!("Icon={}\n", clean(icon)));
    }
    if !class.is_empty() {
        text.push_str(&format!("StartupWMClass={}\n", clean(class)));
    }
    text.push_str("NoDisplay=true\nX-SherlockOS-Pinned=true\n");
    Some(text)
}

#[cfg(test)]
mod tests;
