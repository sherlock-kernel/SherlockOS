//! The games added by hand (lot G-10): a program the user chose, a name, a cover if they want
//! one. Every game of SherlockOS runs on Proton: a Windows program (`.exe`) starts through umu
//! (`umu-run`, umu-launcher) with GE-Proton, in a prefix of its own under `~/Games/<slug>`; a
//! Linux program (an executable, an AppImage, the command of a `.desktop` file) starts as it is.
//!
//! The list is ours: `$XDG_DATA_HOME/sherlockos/games/manual.json`, versioned, read within
//! bounds, written whole (a temporary file renamed over it). Everything in it that ends up in a
//! command is checked again when it is read: absolute paths, a slug of `[a-z0-9-]`, umu's
//! variables of a known shape. Nothing goes through a shell.
//!
//! Each game's processes carry `SHERLOCKOS_GAME=manual:<slug>` in their environment, which Wine
//! and Proton hand down: that is how the game running is found in `/proc`, and how it is ended.
//! The play time is counted from « Jouer » to the end of the program the interface started.

use std::io::Read as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::{
    Art, Capabilities, Details, Error, Id, Install, LastPlayed, Launch, Launched, Listed, Places,
    Played, Runtime, Settings, Source, Starting,
};

pub const KEY: &str = "manual";
/// The list, under the user's data folder.
pub const FILE: &str = "sherlockos/games/manual.json";
/// The covers copied for the games, and the logs of their last run, under the data folder.
pub const COVERS: &str = "sherlockos/games/covers";
pub const LOGS: &str = "sherlockos/games/logs";
/// The prefixes, under the home: `~/Games/<slug>`, as the Star Citizen helper's.
pub const PREFIXES: &str = "Games";
/// The Proton umu runs a game with when none is chosen: GE-Proton's latest, which umu downloads.
pub const DEFAULT_PROTON: &str = "GE-Proton";
/// The variable that marks a game's processes.
pub const MARKER: &str = "SHERLOCKOS_GAME";
/// The version of the list this code writes; a newer one is read, never written over.
const VERSION: u64 = 1;
/// Bounds of what is read: the list, a `.desktop` file, a cover, the environment of a process.
const MAX_FILE: u64 = 1024 * 1024;
const MAX_ENTRY: u64 = 64 * 1024;
const MAX_COVER: u64 = 32 * 1024 * 1024;
const MAX_ENVIRON: u64 = 256 * 1024;
const MAX_LOG: u64 = 256 * 1024;
/// A log past `LOG_CAP` keeps only its last `LOG_KEPT` bytes, as Steam's games' (issue #934).
const LOG_CAP: u64 = 20 * 1024 * 1024;
const LOG_KEPT: u64 = 4 * 1024 * 1024;
const MAX_GAMES: usize = 500;
const MAX_NAME: usize = 128;
const MAX_ARGS: usize = 64;
const MAX_ARG: usize = 4096;
const MAX_PROCESSES: usize = 65_536;

/// One reading and writing of the list at a time, in this process.
static LIST: Mutex<()> = Mutex::new(());

/// A slug: `[a-z0-9-]`, 1 to 64, neither starting nor ending with `-`.
pub fn valid(local: &str) -> bool {
    (1..=64).contains(&local.len())
        && !local.starts_with('-')
        && !local.ends_with('-')
        && local
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// How a game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A Windows program, through umu and Proton.
    Windows,
    /// A Linux program, as it is.
    Native,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Native => "native",
        }
    }
}

/// A game of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub slug: String,
    pub name: String,
    pub kind: Kind,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cover: Option<PathBuf>,
    /// umu's `GAMEID`, `umu-<slug>` when none is given (umu's fixes for a known game).
    pub gameid: Option<String>,
    /// umu's `PROTONPATH`, `DEFAULT_PROTON` when none is given.
    pub proton: Option<String>,
    /// Seconds played in all.
    pub played: u64,
    /// The last start, seconds since 1970, and once it ended how long it ran and its exit code.
    pub last: Option<u64>,
    pub ended: Option<(u64, i64)>,
}

impl Game {
    pub fn id(&self) -> Id {
        Id::new(KEY, &self.slug)
    }

    pub fn gameid(&self) -> String {
        self.gameid
            .clone()
            .unwrap_or_else(|| format!("umu-{}", self.slug))
    }

    pub fn proton(&self) -> &str {
        self.proton.as_deref().unwrap_or(DEFAULT_PROTON)
    }
}

/// An absolute path without a NUL.
fn path(text: &str) -> Option<PathBuf> {
    (text.starts_with('/') && !text.contains('\0') && text.len() <= MAX_ARG)
        .then(|| PathBuf::from(text))
}

/// A name shown: its control characters out, trimmed, 1 to `MAX_NAME` characters.
pub fn clean_name(text: &str) -> Option<String> {
    let name: String = text.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= MAX_NAME).then(|| name.to_owned())
}

/// umu's `GAMEID`: `umu-` then `[A-Za-z0-9._-]`, 64 at most.
pub fn valid_gameid(text: &str) -> bool {
    text.strip_prefix("umu-").is_some_and(|rest| {
        (1..=64).contains(&rest.len())
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    })
}

/// umu's `PROTONPATH`: a name umu knows (`GE-Proton`, `GE-Proton10-25`, `UMU-Latest`), or the
/// absolute path of a Proton folder.
pub fn valid_proton(text: &str) -> bool {
    path(text).is_some()
        || ((1..=64).contains(&text.len())
            && !text.starts_with('-')
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
}

/// A game of the list's JSON, if every part of it is valid.
fn entry(value: &Value) -> Option<Game> {
    let text = |key: &str| value[key].as_str();
    let slug = text("slug").filter(|s| valid(s))?.to_owned();
    let kind = match text("kind")? {
        "windows" => Kind::Windows,
        "native" => Kind::Native,
        _ => return None,
    };
    let args = match &value["args"] {
        Value::Null => Vec::new(),
        Value::Array(args) if args.len() <= MAX_ARGS => args
            .iter()
            .map(|a| {
                a.as_str()
                    .filter(|a| a.len() <= MAX_ARG && !a.contains('\0'))
                    .map(str::to_owned)
            })
            .collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    let optional = |key: &str, check: fn(&str) -> bool| match &value[key] {
        Value::Null => Some(None),
        Value::String(s) if check(s) => Some(Some(s.clone())),
        _ => None,
    };
    let ended = match &value["ended"] {
        Value::Array(pair) if pair.len() == 2 => Some((pair[0].as_u64()?, pair[1].as_i64()?)),
        _ => None,
    };
    Some(Game {
        name: text("name").and_then(clean_name)?,
        program: text("program").and_then(path)?,
        cover: optional("cover", |s| path(s).is_some())?.map(PathBuf::from),
        gameid: optional("gameid", valid_gameid)?,
        proton: optional("proton", valid_proton)?,
        played: value["played"].as_u64().unwrap_or(0),
        last: value["last"].as_u64(),
        ended,
        slug,
        kind,
        args,
    })
}

/// The list's games and its version, from its text: a game not valid or named twice is left
/// out.
pub fn parse(text: &str) -> Option<(u64, Vec<Game>)> {
    let value: Value = serde_json::from_str(text).ok()?;
    let version = value["version"].as_u64()?;
    let mut games: Vec<Game> = Vec::new();
    for game in value["games"].as_array()?.iter().take(MAX_GAMES) {
        if let Some(game) = entry(game).filter(|g| games.iter().all(|o| o.slug != g.slug)) {
            games.push(game);
        }
    }
    Some((version, games))
}

/// The list's text, as this version writes it.
pub fn render(games: &[Game]) -> String {
    let games: Vec<Value> = games
        .iter()
        .map(|g| {
            let mut entry = json!({
                "slug": g.slug,
                "name": g.name,
                "kind": g.kind.key(),
                "program": g.program.to_string_lossy(),
                "played": g.played,
            });
            let mut set = |key: &str, value: Value| {
                entry[key] = value;
            };
            if !g.args.is_empty() {
                set("args", json!(g.args));
            }
            if let Some(cover) = &g.cover {
                set("cover", json!(cover.to_string_lossy()));
            }
            if let Some(gameid) = &g.gameid {
                set("gameid", json!(gameid));
            }
            if let Some(proton) = &g.proton {
                set("proton", json!(proton));
            }
            if let Some(last) = g.last {
                set("last", json!(last));
            }
            if let Some((ran, code)) = g.ended {
                set("ended", json!([ran, code]));
            }
            entry
        })
        .collect();
    let text = serde_json::to_string_pretty(&json!({ "version": VERSION, "games": games }));
    text.unwrap_or_default() + "\n"
}

/// A small regular file's bytes, never through a link, `max` at most.
fn small(path: &Path, max: u64) -> Option<Vec<u8>> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The list at `file`: its version and games; none when it is missing or unreadable.
pub fn read(file: &Path) -> (u64, Vec<Game>) {
    small(file, MAX_FILE)
        .and_then(|bytes| parse(&String::from_utf8_lossy(&bytes)))
        .unwrap_or((VERSION, Vec::new()))
}

/// Reads the list, changes it with `change`, writes it back whole; refused when a newer
/// version wrote it.
fn update<T>(
    places: &Places,
    change: impl FnOnce(&mut Vec<Game>) -> Result<T, Error>,
) -> Result<T, Error> {
    let _one = LIST.lock().unwrap_or_else(PoisonError::into_inner);
    let file = places.data_home.join(FILE);
    let (version, mut games) = read(&file);
    if version > VERSION {
        return Err(Error::Failed(format!(
            "{} is of a newer version",
            file.display()
        )));
    }
    let done = change(&mut games)?;
    let failed = |e: std::io::Error| Error::Failed(format!("{}: {e}", file.display()));
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, render(&games)).map_err(failed)?;
    std::fs::rename(&tmp, &file).map_err(failed)?;
    Ok(done)
}

/// A slug for `name` that none of `taken` has: its letters and digits, without accents, joined
/// by `-`.
pub fn slug(name: &str, taken: &[&str]) -> String {
    let mut base = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.is_empty() && !base.ends_with('-') {
            base.push('-');
        }
    }
    base.truncate(56);
    let base = base.trim_matches('-');
    let base = if base.is_empty() { "game" } else { base };
    let mut slug = base.to_owned();
    let mut n = 2;
    while taken.contains(&slug.as_str()) {
        slug = format!("{base}-{n}");
        n += 1;
    }
    slug
}

/// What a `.desktop` file starts: its name and its command, split as the specification says,
/// its field codes (`%f`, `%U`…) left out. `None` unless it is an application with a command.
pub fn desktop_entry(text: &str) -> Option<(Option<String>, Vec<String>)> {
    let (mut group, mut name, mut exec, mut application) = (false, None, None, false);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            group = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| group) else {
            continue;
        };
        match key.trim() {
            "Name" => name = clean_name(value),
            "Exec" => exec = Some(value.trim().to_owned()),
            "Type" => application = value.trim() == "Application",
            _ => {}
        }
    }
    let words = exec_words(&exec?)?;
    (application && !words.is_empty()).then_some((name, words))
}

/// The words of an `Exec` value: whitespace between them, a word in double quotes keeps its
/// spaces and `\"`, `` \` ``, `\$`, `\\` escaped; `%%` is `%`, every other field code goes.
fn exec_words(exec: &str) -> Option<Vec<String>> {
    // The string's own escapes first, then the quoting of the command.
    let mut value = String::new();
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            value.push(c);
            continue;
        }
        match chars.next()? {
            's' => value.push(' '),
            'n' => value.push('\n'),
            't' => value.push('\t'),
            'r' => value.push('\r'),
            '\\' => value.push('\\'),
            other => {
                value.push('\\');
                value.push(other);
            }
        }
    }
    // Each word, and whether it held more than field codes: one made of them only goes.
    let mut words = Vec::new();
    let mut word: Option<(String, bool)> = None;
    let mut chars = value.chars();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        let (w, kept) = word.get_or_insert_with(|| (String::new(), false));
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => {
                w.push(chars.next()?);
                *kept = true;
            }
            ' ' | '\t' | '\n' if !quoted => {
                if let Some((w, true)) = word.take() {
                    words.push(w);
                }
            }
            '%' => {
                if chars.next()? == '%' {
                    w.push('%');
                    *kept = true;
                }
            }
            c => {
                w.push(c);
                *kept = true;
            }
        }
    }
    if quoted {
        return None;
    }
    words.extend(word.filter(|(_, kept)| *kept).map(|(w, _)| w));
    (words.len() <= MAX_ARGS
        && words
            .iter()
            .all(|w| w.len() <= MAX_ARG && !w.contains('\0')))
    .then_some(words)
}

/// What the user chose: the game's kind, its program and arguments, the name it suggests.
pub fn program_of(
    places: &Places,
    chosen: &Path,
) -> Result<(Kind, PathBuf, Vec<String>, String), Error> {
    let refused = |why: &str| Error::Failed(format!("{}: {why}", chosen.display()));
    if !chosen.is_absolute() {
        return Err(refused("not an absolute path"));
    }
    // The file itself, past the links that lead to it: the user chose it.
    let chosen = &std::fs::canonicalize(chosen).map_err(|_| refused("not found"))?;
    let head = small(chosen, MAX_ENTRY).ok_or_else(|| refused("not a readable file"))?;
    let extension = chosen
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let stem = chosen
        .file_stem()
        .map(|s| s.to_string_lossy().replace(['_', '.'], " "))
        .and_then(|s| clean_name(&s))
        .unwrap_or_else(|| String::from("Game"));
    match extension.as_deref() {
        Some("exe") if head.starts_with(b"MZ") => Ok((
            Kind::Windows,
            chosen.to_owned(),
            Vec::new(),
            suggested(chosen, stem),
        )),
        Some("desktop") => {
            let (name, mut words) = desktop_entry(&String::from_utf8_lossy(&head))
                .ok_or_else(|| refused("not an application's entry"))?;
            let first = words.remove(0);
            let program = if first.contains('/') {
                path(&first).ok_or_else(|| refused("a relative command"))?
            } else {
                places
                    .program(&first)
                    .ok_or_else(|| refused("its command is not installed"))?
            };
            if program.to_string_lossy().contains('=') {
                return Err(refused("a command with `=`"));
            }
            Ok((Kind::Native, program, words, name.unwrap_or(stem)))
        }
        _ => {
            let executable = std::fs::metadata(chosen)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
            let program = head.starts_with(b"\x7fELF") || head.starts_with(b"#!");
            if !(executable && program) || chosen.to_string_lossy().contains('=') {
                return Err(refused("not a program"));
            }
            Ok((Kind::Native, chosen.to_owned(), Vec::new(), stem))
        }
    }
}

/// A Windows game's name: its folder's, past the generic ones (`Binaries/Win64`), unless the
/// program's own is all there is.
fn suggested(program: &Path, stem: String) -> String {
    const GENERIC: [&str; 10] = [
        "bin", "bin64", "bin32", "x64", "x86", "win64", "win32", "binaries", "release", "game",
    ];
    program
        .ancestors()
        .skip(1)
        .take(4)
        .filter_map(|dir| dir.file_name()?.to_str())
        .find(|name| !GENERIC.contains(&name.to_ascii_lowercase().as_str()))
        .filter(|name| {
            !matches!(
                *name,
                // check-language: allow-next-line, the names of the user's folders in French.
                "Downloads" | "Téléchargements" | "Desktop" | "Bureau"
            )
        })
        .and_then(clean_name)
        .unwrap_or(stem)
}

/// Copies the cover `chosen`, a PNG or a JPEG, as the game's `slug`'s.
fn copy_cover(places: &Places, slug: &str, chosen: &Path) -> Result<PathBuf, Error> {
    let refused = |why: &str| Error::Failed(format!("{}: {why}", chosen.display()));
    let chosen = &std::fs::canonicalize(chosen).map_err(|_| refused("not found"))?;
    let bytes = small(chosen, MAX_COVER + 1).ok_or_else(|| refused("not a readable file"))?;
    let extension = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpg"
    } else {
        return Err(refused("neither a PNG nor a JPEG"));
    };
    if bytes.len() as u64 > MAX_COVER {
        return Err(refused("too big"));
    }
    let dir = places.data_home.join(COVERS);
    let failed = |e: std::io::Error| Error::Failed(format!("{}: {e}", dir.display()));
    std::fs::create_dir_all(&dir).map_err(failed)?;
    let file = dir.join(format!("{slug}.{extension}"));
    let tmp = dir.join(format!("{slug}.tmp"));
    std::fs::write(&tmp, &bytes).map_err(failed)?;
    std::fs::rename(&tmp, &file).map_err(failed)?;
    Ok(file)
}

/// Adds the program `chosen` as `name`, with the cover `cover`; the game's id. A program
/// already in the list is not added twice: its id is given back.
pub fn add(places: &Places, chosen: &Path, name: &str, cover: Option<&Path>) -> Result<Id, Error> {
    let (kind, program, args, _) = program_of(places, chosen)?;
    let name = clean_name(name).ok_or_else(|| Error::Failed(String::from("no name")))?;
    update(places, |games| {
        if let Some(there) = games
            .iter()
            .find(|g| g.program == program && g.args == args)
        {
            return Ok(there.id());
        }
        if games.len() >= MAX_GAMES {
            return Err(Error::Failed(String::from("too many games")));
        }
        let taken: Vec<&str> = games.iter().map(|g| g.slug.as_str()).collect();
        let slug = slug(&name, &taken);
        let cover = cover.map(|c| copy_cover(places, &slug, c)).transpose()?;
        let game = Game {
            slug,
            name,
            kind,
            program,
            args,
            cover,
            gameid: None,
            proton: None,
            played: 0,
            last: None,
            ended: None,
        };
        let id = game.id();
        games.push(game);
        Ok(id)
    })
}

/// Takes `id` out of the list, with the cover copied for it. Its program, its prefix and its
/// saves stay where they are.
pub fn remove(places: &Places, id: &Id) -> Result<(), Error> {
    let covers = places.data_home.join(COVERS);
    update(places, |games| {
        let at = games
            .iter()
            .position(|g| g.id() == *id)
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        let game = games.remove(at);
        if let Some(cover) = game.cover.filter(|c| c.parent() == Some(covers.as_path())) {
            let _ = std::fs::remove_file(cover);
        }
        Ok(())
    })
}

/// The seconds since 1970, now.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The seconds the local time is ahead of UTC at `at`.
fn local_offset(at: u64) -> i64 {
    let time = libc::time_t::try_from(at).unwrap_or(0);
    // SAFETY: `tm` is plain data that `localtime_r` fills; both pointers are to live locals.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: as above; `localtime_r` is the thread-safe one and only writes `tm`.
    let filled = unsafe { !libc::localtime_r(&time, &mut tm).is_null() };
    if filled { tm.tm_gmtoff } else { 0 }
}

/// The user running this program.
fn own_uid() -> u32 {
    // SAFETY: getuid has no precondition and cannot fail.
    unsafe { libc::getuid() }
}

/// A process of a game added by hand: the game's slug, and whether it is the game's program
/// itself rather than umu or Proton preparing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub pid: i32,
    pub slug: String,
    pub program: bool,
}

/// Whether a process named `comm`, started as `first`, is the Windows program `exe`
/// (`/proc/<pid>/comm` keeps 15 bytes).
fn names(comm: &str, first: &str, exe: &str) -> bool {
    let cut: String = exe.chars().take(15).collect();
    let base = first.rsplit(['\\', '/']).next().unwrap_or(first);
    comm.trim_end().eq_ignore_ascii_case(&cut) || base.eq_ignore_ascii_case(exe)
}

/// The processes under `proc` of the user `uid` that carry the mark of one of `games`.
pub fn processes(proc: &Path, uid: u32, games: &[Game]) -> Vec<Seen> {
    use std::os::unix::fs::MetadataExt as _;
    let Ok(entries) = std::fs::read_dir(proc) else {
        return Vec::new();
    };
    let prefix = format!("{MARKER}={KEY}:");
    let mut seen = Vec::new();
    for entry in entries.take(MAX_PROCESSES).flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<i32>().ok())
        else {
            continue;
        };
        let dir = entry.path();
        if std::fs::metadata(&dir).ok().map(|m| m.uid()) != Some(uid) {
            continue;
        }
        let Some(environ) = std::fs::File::open(dir.join("environ")).ok().and_then(|f| {
            let mut bytes = Vec::new();
            f.take(MAX_ENVIRON).read_to_end(&mut bytes).ok()?;
            Some(bytes)
        }) else {
            continue;
        };
        let Some(slug) = environ
            .split(|b| *b == 0)
            .find_map(|v| std::str::from_utf8(v).ok()?.strip_prefix(prefix.as_str()))
        else {
            continue;
        };
        let Some(game) = games.iter().find(|g| g.slug == slug) else {
            continue;
        };
        let program = match game.kind {
            Kind::Native => true,
            Kind::Windows => {
                let exe = game
                    .program
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let comm = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
                let cmdline = std::fs::read(dir.join("cmdline")).unwrap_or_default();
                let first = cmdline.split(|b| *b == 0).next().unwrap_or_default();
                names(&comm, &String::from_utf8_lossy(first), &exe)
            }
        };
        seen.push(Seen {
            pid,
            slug: slug.to_owned(),
            program,
        });
    }
    seen
}

/// How a game starts: its program, its arguments, its folder, the variables it gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub dir: PathBuf,
    pub env: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct Manual {
    places: Places,
    file: PathBuf,
    proc: PathBuf,
    offload: Vec<(String, String)>,
    prepare: Option<fn(&mut Command) -> &mut Command>,
}

impl Manual {
    /// Found once the list exists: a game was added by hand.
    pub fn find(places: &Places) -> Option<Self> {
        let file = places.data_home.join(FILE);
        file.is_file().then(|| Self {
            places: places.clone(),
            file,
            proc: PathBuf::from("/proc"),
            offload: Vec::new(),
            prepare: None,
        })
    }

    /// Where the processes are read: a fake in the tests.
    pub fn with_proc(mut self, proc: &Path) -> Self {
        self.proc = proc.to_owned();
        self
    }

    pub fn list(&self) -> Vec<Game> {
        read(&self.file).1
    }

    fn game(&self, id: &Id) -> Result<Game, Error> {
        (id.source() == KEY && valid(id.local()))
            .then(|| self.list().into_iter().find(|g| g.slug == id.local()))
            .flatten()
            .ok_or_else(|| Error::NotFound(id.to_string()))
    }

    pub fn prefix(&self, slug: &str) -> PathBuf {
        self.places.home.join(PREFIXES).join(slug)
    }

    pub fn log_file(&self, slug: &str) -> PathBuf {
        self.places.data_home.join(LOGS).join(format!("{slug}.log"))
    }

    /// How `id` starts: a Windows game through `umu-run` with its prefix, `GAMEID` and
    /// `PROTONPATH`; a Linux one as it is. Both in the program's folder, marked.
    pub fn plan(&self, id: &Id) -> Result<Plan, Error> {
        let game = self.game(id)?;
        let dir = game
            .program
            .parent()
            .filter(|d| d.is_dir())
            .ok_or(Error::Missing("the game's folder"))?
            .to_owned();
        if !game.program.is_file() {
            return Err(Error::Missing("the game's program"));
        }
        let mut env = vec![(MARKER.to_owned(), id.to_string())];
        let (program, args) = match game.kind {
            Kind::Windows => {
                let umu = self
                    .places
                    .program("umu-run")
                    .ok_or(Error::Missing("umu-run"))?;
                let prefix = self.prefix(&game.slug);
                env.push(("WINEPREFIX".into(), prefix.to_string_lossy().into_owned()));
                env.push(("GAMEID".into(), game.gameid()));
                env.push(("PROTONPATH".into(), game.proton().to_owned()));
                let mut args = vec![game.program.to_string_lossy().into_owned()];
                args.extend(game.args);
                (umu, args)
            }
            Kind::Native => (game.program, game.args),
        };
        Ok(Plan {
            program,
            args,
            dir,
            env,
        })
    }

    /// The game's end: the time it ran added to its play time, its exit code kept.
    fn ended(places: &Places, slug: &str, ran: u64, code: i64) {
        let done = update(places, |games| {
            if let Some(game) = games.iter_mut().find(|g| g.slug == slug) {
                game.played = game.played.saturating_add(ran);
                game.ended = Some((ran, code));
            }
            Ok(())
        });
        if let Err(error) = done {
            tracing::warn!(%error, game = slug, "the play time is not written");
        }
    }
}

impl Source for Manual {
    fn key(&self) -> &'static str {
        KEY
    }

    fn install(&self) -> Install {
        Install::Native
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            logs: true,
            ..Capabilities::default()
        }
    }

    fn games(&self) -> Vec<Listed> {
        self.list()
            .into_iter()
            .map(|g| Listed {
                id: g.id(),
                installed: g.program.is_file(),
                size: None,
                last_played: g.last.map(LastPlayed::Seconds),
                playtime: (g.played > 0).then_some(Played::Minutes(g.played / 60)),
                install: Install::Native,
                name: g.name,
            })
            .collect()
    }

    fn stamp(&self) -> Option<u64> {
        use std::os::unix::fs::MetadataExt as _;
        let meta = std::fs::metadata(&self.file).ok()?;
        Some((meta.mtime() as u64).wrapping_mul(1_000_000_007) ^ meta.size())
    }

    fn art(&self, id: &Id, art: Art) -> Option<PathBuf> {
        if art == Art::Logo {
            return None;
        }
        self.game(id).ok()?.cover.filter(|c| c.is_file())
    }

    fn running(&self) -> Option<Id> {
        processes(&self.proc, own_uid(), &self.list())
            .into_iter()
            .find(|s| s.program)
            .map(|s| Id::new(KEY, &s.slug))
    }

    /// umu and Proton at work before the game's program: GE-Proton downloaded the first time,
    /// the prefix made.
    fn starting(&self, id: &Id) -> Option<Starting> {
        let seen = processes(&self.proc, own_uid(), &self.list());
        let ours = seen
            .iter()
            .filter(|s| s.slug == id.local() && id.source() == KEY);
        let (mut any, mut program) = (false, false);
        for s in ours {
            any = true;
            program |= s.program;
        }
        (any && !program).then_some(Starting::Launcher)
    }

    fn name(&self) -> &'static str {
        "Proton"
    }

    fn configure(&mut self, settings: &Settings) {
        self.offload = settings.offload.clone();
        self.prepare = Some(settings.prepare);
    }

    fn details(&self, id: &Id) -> Details {
        let runtime = match self.game(id).map(|g| g.kind) {
            Ok(Kind::Windows) => Runtime::Compat,
            Ok(Kind::Native) => Runtime::Native,
            Err(_) => Runtime::Unknown,
        };
        Details {
            runtime,
            documents_linked: None,
        }
    }

    /// Through `env`, which sets the folder and the variables: the program and the arguments
    /// of `Plan` as words, never through a shell (Sherlock's games server spawns it).
    fn launch(&self, id: &Id) -> Result<Launch, Error> {
        let plan = self.plan(id)?;
        let program = self.places.program("env").ok_or(Error::Missing("env"))?;
        let mut args = vec![String::from("-C"), plan.dir.to_string_lossy().into_owned()];
        args.extend(
            plan.env
                .iter()
                .map(|(name, value)| format!("{name}={value}")),
        );
        args.push(plan.program.to_string_lossy().into_owned());
        args.extend(plan.args);
        Ok(Launch { program, args })
    }

    /// Started here, so that its output goes to its log and its play time is counted when it
    /// ends: umu waits for the game. `card`, the graphics card chosen for it (lot J-43), takes
    /// the place of the dedicated card's variables when it is given.
    fn start_game(&self, id: &Id, card: &[(String, String)]) -> Option<Result<(), Error>> {
        Some(self.plan(id).and_then(|plan| {
            use std::os::unix::process::CommandExt as _;
            let failed = |e: std::io::Error| Error::Failed(e.to_string());
            if let Some((_, prefix)) = plan.env.iter().find(|(n, _)| n == "WINEPREFIX") {
                std::fs::create_dir_all(prefix).map_err(failed)?;
            }
            let log = self.log_file(id.local());
            if let Some(dir) = log.parent() {
                std::fs::create_dir_all(dir).map_err(failed)?;
            }
            // A new log at each start, written in append mode so that it can be cut.
            match std::fs::remove_file(&log) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(failed(e)),
                _ => {}
            }
            let out = std::fs::OpenOptions::new()
                .append(true)
                .create_new(true)
                .open(&log)
                .map_err(failed)?;
            let err = out.try_clone().map_err(failed)?;
            let mut command = Command::new(&plan.program);
            if let Some(prepare) = self.prepare {
                prepare(&mut command);
            }
            // MangoHud's variables (`Settings::offload`, hidden until the game's « Compteur de
            // performances » shows it, lot G-14e), then the card's over them.
            command
                .args(&plan.args)
                .current_dir(&plan.dir)
                .envs(self.offload.iter().cloned())
                .envs(card.iter().cloned())
                .envs(plan.env.iter().cloned())
                .stdin(Stdio::null())
                .stdout(out)
                .stderr(err)
                .process_group(0);
            let mut child = command.spawn().map_err(failed)?;
            let start = now();
            let slug = id.local().to_owned();
            update(&self.places, |games| {
                if let Some(game) = games.iter_mut().find(|g| g.slug == slug) {
                    game.last = Some(start);
                    game.ended = None;
                }
                Ok(())
            })?;
            let places = self.places.clone();
            let since = Instant::now();
            std::thread::spawn(move || {
                let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
                Self::ended(&places, &slug, since.elapsed().as_secs(), i64::from(code));
            });
            Ok(())
        }))
    }

    fn last_launch(&self, id: &Id) -> Option<Launched> {
        let game = self.game(id).ok()?;
        let at = game.last?;
        Some(Launched {
            at: at.saturating_add_signed(local_offset(at)),
            ended: game.ended,
        })
    }

    fn log(&self, id: &Id, lines: usize) -> Option<Vec<String>> {
        use std::io::{Seek as _, SeekFrom};
        use std::os::unix::fs::OpenOptionsExt as _;
        let game = self.game(id).ok()?;
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.log_file(&game.slug))
            .ok()?;
        let size = file.metadata().ok().filter(|m| m.is_file())?.len();
        file.seek(SeekFrom::Start(size.saturating_sub(MAX_LOG)))
            .ok()?;
        let mut bytes = Vec::new();
        file.take(MAX_LOG).read_to_end(&mut bytes).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        let all: Vec<&str> = text.lines().collect();
        Some(
            all[all.len().saturating_sub(lines)..]
                .iter()
                .map(|l| (*l).to_owned())
                .collect(),
        )
    }

    /// The log is written in append mode: what follows a cut goes after the end kept.
    fn bound_log(&self, id: &Id) {
        if id.source() != KEY || !valid(id.local()) {
            return;
        }
        if let Err(error) = super::steam::bound(&self.log_file(id.local()), LOG_CAP, LOG_KEPT) {
            tracing::warn!(%error, game = id.as_str(), "the game's log is not cut");
        }
    }

    /// Every process of the game, umu's and Proton's too (lot G-14): what « Revenir au jeu »
    /// finds its window by, what the card it renders on is read from.
    fn processes(&self, id: &Id) -> Vec<u32> {
        if id.source() != KEY {
            return Vec::new();
        }
        processes(&self.proc, own_uid(), &self.list())
            .into_iter()
            .filter(|s| s.slug == id.local())
            .filter_map(|s| u32::try_from(s.pid).ok())
            .collect()
    }

    /// Every process of the game, umu's and Proton's too, asked to end.
    fn stop(&self, id: &Id) -> Result<(), Error> {
        let seen = processes(&self.proc, own_uid(), &self.list());
        let pids: Vec<i32> = seen
            .iter()
            .filter(|s| id.source() == KEY && s.slug == id.local())
            .map(|s| s.pid)
            .collect();
        if pids.is_empty() {
            return Err(Error::NotFound(id.to_string()));
        }
        for pid in pids {
            // SAFETY: `kill` takes a pid and a signal number, no memory; a pid gone since is
            // only an error.
            let _ = unsafe { libc::kill(pid, libc::SIGTERM) };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> (Self, Places) {
            let dir =
                std::env::temp_dir().join(format!("games-manual-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("bin")).unwrap();
            let places = Places::at(&dir, &dir, &dir.join("bin"));
            (Self(dir), places)
        }

        fn file(&self, path: &str, bytes: &[u8], mode: u32) -> PathBuf {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            path
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn slugs_and_the_names_refused() {
        for good in ["hollow-knight", "a", "x2", "game-2"] {
            assert!(valid(good), "{good}");
        }
        for bad in [
            "",
            "-x",
            "x-",
            "Hollow",
            "a b",
            "a/b",
            "..",
            &"a".repeat(65),
        ] {
            assert!(!valid(bad), "{bad}");
        }
        assert_eq!(slug("Hollow Knight", &[]), "hollow-knight");
        assert_eq!(slug("Élite: Dangerous!", &[]), "elite-dangerous");
        assert_eq!(slug("--", &[]), "game");
        assert_eq!(slug("Celeste", &["celeste", "celeste-2"]), "celeste-3");
        assert!(valid(&slug(&"ü".repeat(300), &[])));
        assert_eq!(
            clean_name("  Nébuleuse\u{7}  ").as_deref(),
            Some("Nébuleuse")
        );
        assert_eq!(clean_name(" \n "), None);
        assert!(valid_gameid("umu-starcitizen") && valid_gameid("umu-1091500"));
        for bad in ["starcitizen", "umu-", "umu-a b", "umu-$(x)"] {
            assert!(!valid_gameid(bad), "{bad}");
        }
        assert!(valid_proton("GE-Proton") && valid_proton("GE-Proton10-25"));
        assert!(valid_proton("/opt/proton/GE-Proton10-25"));
        for bad in ["-x", "a b", "../GE", "GE;rm"] {
            assert!(!valid_proton(bad), "{bad}");
        }
    }

    #[test]
    fn the_list_is_read_within_its_rules_and_written_back() {
        let text = r#"{"version": 1, "games": [
            {"slug": "celeste", "name": "Celeste", "kind": "native",
             "program": "/jeux/celeste/Celeste", "played": 600, "last": 1795000000,
             "ended": [300, 0]},
            {"slug": "hk", "name": "Hollow Knight", "kind": "windows",
             "program": "/jeux/hk/hollow_knight.exe", "gameid": "umu-367520",
             "proton": "GE-Proton10-25", "cover": "/c/hk.png"},
            {"slug": "celeste", "name": "Twice", "kind": "native", "program": "/x"},
            {"slug": "rel", "name": "Relative", "kind": "native", "program": "bin/sh"},
            {"slug": "Bad", "name": "Bad", "kind": "native", "program": "/x"},
            {"slug": "id", "name": "Id", "kind": "windows", "program": "/x.exe",
             "gameid": "steam;x"},
            {"slug": "args", "name": "Args", "kind": "native", "program": "/x",
             "args": ["--fine", 3]},
            {"slug": "shell", "name": "Shell", "kind": "script", "program": "/x"}
        ]}"#;
        let (version, games) = parse(text).unwrap();
        assert_eq!(version, 1);
        let slugs: Vec<&str> = games.iter().map(|g| g.slug.as_str()).collect();
        assert_eq!(
            slugs,
            ["celeste", "hk"],
            "an invalid or second entry is left out"
        );
        assert_eq!(games[0].ended, Some((300, 0)));
        assert_eq!(games[1].gameid(), "umu-367520");
        assert_eq!(games[1].proton(), "GE-Proton10-25");
        assert_eq!(games[0].gameid(), "umu-celeste");
        assert_eq!(games[0].proton(), DEFAULT_PROTON);
        assert_eq!(parse(&render(&games)), Some((VERSION, games)));
        assert_eq!(parse("not json"), None);
        assert_eq!(parse(r#"{"games": []}"#), None, "no version");
    }

    #[test]
    fn a_newer_list_is_never_written_over() {
        let (home, places) = Home::new("newer");
        let exe = home.file("jeux/hk/hollow_knight.exe", b"MZ\x90\0", 0o644);
        let newer = r#"{"version": 2, "games": []}"#;
        home.file(
            ".local/share/sherlockos/games/manual.json",
            newer.as_bytes(),
            0o644,
        );
        assert!(add(&places, &exe, "Hollow Knight", None).is_err());
        let kept = std::fs::read_to_string(places.data_home.join(FILE)).unwrap();
        assert_eq!(kept, newer);
    }

    #[test]
    fn the_programs_one_can_add() {
        let (home, places) = Home::new("programs");
        let exe = home.file(
            "jeux/Hollow Knight/x64/hollow_knight.exe",
            b"MZ\x90\0",
            0o644,
        );
        let (kind, program, args, name) = program_of(&places, &exe).unwrap();
        assert_eq!((kind, program, args), (Kind::Windows, exe.clone(), vec![]));
        assert_eq!(name, "Hollow Knight", "the folder's name, past `x64`");
        let fake = home.file("Downloads/setup.exe", b"not a program", 0o644);
        assert!(program_of(&places, &fake).is_err(), "no MZ");
        let elf = home.file("jeux/celeste/Celeste", b"\x7fELF\x02\x01", 0o755);
        let (kind, _, _, name) = program_of(&places, &elf).unwrap();
        assert_eq!((kind, name.as_str()), (Kind::Native, "Celeste"));
        let image = home.file("jeux/Game.AppImage", b"\x7fELF\x02\x01", 0o755);
        assert_eq!(program_of(&places, &image).unwrap().0, Kind::Native);
        let not_executable = home.file("jeux/data.bin", b"\x7fELF\x02", 0o644);
        assert!(program_of(&places, &not_executable).is_err());
        let text = home.file("jeux/notes.txt", b"hello", 0o755);
        assert!(
            program_of(&places, &text).is_err(),
            "neither ELF nor a script"
        );
        let tricky = home.file("jeux/a=b/run", b"#!/bin/sh\n", 0o755);
        assert!(
            program_of(&places, &tricky).is_err(),
            "`=` would be a variable to env"
        );
        assert!(program_of(&places, Path::new("relative.exe")).is_err());
        // A `.desktop` file: its name and its command, its field codes out.
        let bin = home.file("bin/supertux2", b"", 0o755);
        let entry = home.file(
            "Bureau/supertux.desktop",
            b"[Desktop Entry]\nType=Application\nName=SuperTux\n\
              Exec=supertux2 --fullscreen \"%f\" %U \"a \\\\\"b\\\\\"\" 100%%\n\
              [Desktop Action x]\nExec=evil\n",
            0o644,
        );
        let (kind, program, args, name) = program_of(&places, &entry).unwrap();
        assert_eq!(
            (kind, program, name.as_str()),
            (Kind::Native, bin, "SuperTux")
        );
        assert_eq!(args, ["--fullscreen", "a \"b\"", "100%"]);
        let link = home.file("x.desktop", b"[Desktop Entry]\nType=Link\nExec=x\n", 0o644);
        assert!(program_of(&places, &link).is_err());
        let missing = home.file(
            "y.desktop",
            b"[Desktop Entry]\nType=Application\nExec=not-installed\n",
            0o644,
        );
        assert!(program_of(&places, &missing).is_err());
    }

    /// Lot G-14e: a game added by hand starts with MangoHud's variables (hidden until its
    /// « Compteur de performances » shows it) and, over them, the card chosen for it.
    #[test]
    fn mangohud_and_the_card_go_to_the_game_started() {
        let (home, places) = Home::new("mangohud");
        let seen = home.0.join("seen");
        let script = format!(
            "#!/bin/sh\nprintf 'M=%s C=%s P=%s\\n' \"$MANGOHUD\" \"$MANGOHUD_CONFIGFILE\" \"$DRI_PRIME\" > '{}.part'\nmv '{0}.part' '{0}'\n",
            seen.display()
        );
        let game = home.file("jeux/g/game", format!("\x7fELF{script}").as_bytes(), 0o755);
        // An ELF header for `add`, a script for the start: written over once added.
        let id = add(&places, &game, "Game", None).unwrap();
        std::fs::write(&game, &script).unwrap();
        let mut manual = Manual::find(&places).unwrap();
        manual.configure(&Settings {
            offload: vec![
                ("MANGOHUD".into(), "1".into()),
                ("MANGOHUD_CONFIGFILE".into(), "/m.conf".into()),
                ("DRI_PRIME".into(), "0".into()),
            ],
            prepare: |command| command,
            runner: None,
        });
        manual
            .start_game(&id, &[("DRI_PRIME".into(), "1".into())])
            .unwrap()
            .unwrap();
        let start = std::time::Instant::now();
        let text = loop {
            let text = std::fs::read_to_string(&seen).unwrap_or_default();
            if !text.is_empty() || start.elapsed().as_secs() > 10 {
                break text;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(
            text.trim(),
            "M=1 C=/m.conf P=1",
            "the card's over MangoHud's"
        );
        // Its end written by the thread that waits for it, before the folder goes.
        let start = std::time::Instant::now();
        let list = places.data_home.join(FILE);
        while read(&list).1.iter().all(|g| g.ended.is_none()) && start.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn added_listed_started_and_removed() {
        let (home, places) = Home::new("added");
        assert!(Manual::find(&places).is_none(), "nothing added yet");
        let umu = home.file("bin/umu-run", b"", 0o755);
        let env = home.file("bin/env", b"", 0o755);
        let exe = home.file("jeux/hk/hollow_knight.exe", b"MZ\x90\0", 0o644);
        let png = home.file("Images/hk.png", b"\x89PNG\r\n\x1a\nrest", 0o644);
        let id = add(&places, &exe, " Hollow Knight ", Some(&png)).unwrap();
        assert_eq!(id.as_str(), "manual:hollow-knight");
        assert_eq!(Id::parse(id.as_str()), Some(id.clone()));
        assert_eq!(add(&places, &exe, "Again", None).unwrap(), id, "added once");
        let gif = home.file("Images/x.gif", b"GIF89a", 0o644);
        let elf = home.file("jeux/celeste/Celeste", b"\x7fELF\x02", 0o755);
        assert!(
            add(&places, &elf, "Celeste", Some(&gif)).is_err(),
            "not a cover"
        );
        assert!(add(&places, &elf, "  ", None).is_err(), "no name");
        let native = add(&places, &elf, "Celeste", None).unwrap();

        let manual = Manual::find(&places)
            .unwrap()
            .with_proc(&home.0.join("proc"));
        let games = manual.games();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].name, "Hollow Knight");
        assert!(games[0].installed);
        let cover = manual.art(&id, Art::Portrait).unwrap();
        assert!(cover.starts_with(places.data_home.join(COVERS)), "copied");
        assert_eq!(manual.art(&id, Art::Logo), None);
        assert_eq!(manual.details(&id).runtime, Runtime::Compat);
        assert_eq!(manual.details(&native).runtime, Runtime::Native);

        let plan = manual.plan(&id).unwrap();
        assert_eq!(plan.program, umu);
        assert_eq!(plan.args, [exe.to_str().unwrap()]);
        assert_eq!(plan.dir, home.0.join("jeux/hk"));
        let prefix = home.0.join("Games/hollow-knight");
        let var = |name: &str| {
            plan.env
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(var("WINEPREFIX").as_deref(), prefix.to_str());
        assert_eq!(var("GAMEID").as_deref(), Some("umu-hollow-knight"));
        assert_eq!(var("PROTONPATH").as_deref(), Some("GE-Proton"));
        assert_eq!(var(MARKER).as_deref(), Some("manual:hollow-knight"));
        let launch = manual.launch(&id).unwrap();
        assert_eq!(launch.program, env);
        assert_eq!(
            launch.args[..2],
            ["-C", home.0.join("jeux/hk").to_str().unwrap()]
        );
        assert_eq!(
            launch.args[launch.args.len() - 2..],
            [umu.to_str().unwrap(), exe.to_str().unwrap()]
        );
        let plan = manual.plan(&native).unwrap();
        assert_eq!(
            (plan.program, plan.env.len()),
            (elf.clone(), 1),
            "as it is, marked"
        );
        assert!(manual.plan(&Id::new(KEY, "other")).is_err());
        assert!(manual.plan(&Id::new("steam", "70")).is_err());

        std::fs::remove_file(&umu).unwrap();
        assert!(matches!(manual.plan(&id), Err(Error::Missing("umu-run"))));
        std::fs::remove_file(&exe).unwrap();
        assert!(!manual.games()[0].installed, "its program gone");

        remove(&places, &id).unwrap();
        assert!(!cover.exists(), "its cover with it");
        assert_eq!(manual.games().len(), 1);
        assert!(remove(&places, &id).is_err());
    }

    #[test]
    fn its_play_time_and_its_last_start() {
        let (home, places) = Home::new("time");
        let elf = home.file("jeux/celeste/Celeste", b"\x7fELF\x02", 0o755);
        let id = add(&places, &elf, "Celeste", None).unwrap();
        let manual = Manual::find(&places).unwrap();
        assert_eq!(manual.last_launch(&id), None, "never started");
        update(&places, |games| {
            games[0].last = Some(1_795_000_000);
            Ok(())
        })
        .unwrap();
        Manual::ended(&places, "celeste", 125, 0);
        Manual::ended(&places, "celeste", 8, 3);
        let listed = &manual.games()[0];
        assert_eq!(listed.playtime, Some(Played::Minutes(2)));
        assert_eq!(listed.last_played, Some(LastPlayed::Seconds(1_795_000_000)));
        let launched = manual.last_launch(&id).unwrap();
        assert_eq!(launched.ended, Some((8, 3)));
    }

    #[test]
    fn the_game_running_by_the_mark_of_its_processes() {
        let (home, places) = Home::new("proc");
        let exe = home.file("jeux/hk/hollow_knight.exe", b"MZ\x90\0", 0o644);
        let elf = home.file("jeux/celeste/Celeste", b"\x7fELF\x02", 0o755);
        let hk = add(&places, &exe, "Hollow Knight", None).unwrap();
        let celeste = add(&places, &elf, "Celeste", None).unwrap();
        let manual = Manual::find(&places)
            .unwrap()
            .with_proc(&home.0.join("proc"));
        let process = |pid: u32, comm: &str, cmdline: &str, environ: &str| {
            home.file(
                &format!("proc/{pid}/comm"),
                format!("{comm}\n").as_bytes(),
                0o644,
            );
            home.file(&format!("proc/{pid}/cmdline"), cmdline.as_bytes(), 0o644);
            home.file(&format!("proc/{pid}/environ"), environ.as_bytes(), 0o644);
        };
        process(1, "systemd", "/sbin/init\0", "PATH=/bin\0");
        assert_eq!(manual.running(), None);
        assert_eq!(manual.starting(&hk), None);
        // umu preparing Proton: not the game yet.
        process(
            40,
            "umu-run",
            "/usr/bin/umu-run\0",
            "HOME=/h\0SHERLOCKOS_GAME=manual:hollow-knight\0",
        );
        assert_eq!(manual.running(), None);
        assert_eq!(manual.starting(&hk), Some(Starting::Launcher));
        assert_eq!(manual.starting(&celeste), None);
        process(
            41,
            "hollow_knight.e",
            "Z:\\home\\x\\jeux\\hk\\hollow_knight.exe\0",
            "SHERLOCKOS_GAME=manual:hollow-knight\0",
        );
        assert_eq!(manual.running(), Some(hk.clone()));
        assert_eq!(manual.starting(&hk), None);
        // Another program of the same name, unmarked, is not the game.
        let _ = std::fs::remove_dir_all(home.0.join("proc/40"));
        let _ = std::fs::remove_dir_all(home.0.join("proc/41"));
        process(
            42,
            "hollow_knight.e",
            "C:\\hollow_knight.exe\0",
            "HOME=/h\0",
        );
        assert_eq!(manual.running(), None);
        // A Linux game: any of its marked processes is the game.
        process(
            43,
            "Celeste",
            "/jeux/celeste/Celeste\0",
            "SHERLOCKOS_GAME=manual:celeste\0",
        );
        assert_eq!(manual.running(), Some(celeste.clone()));
        // Lot G-14: its processes, for « Revenir au jeu » and the card read back.
        assert_eq!(Source::processes(&manual, &celeste), [43]);
        assert!(
            Source::processes(&manual, &hk).is_empty(),
            "42 is not marked"
        );
        let seen = processes(
            &home.0.join("proc"),
            own_uid().wrapping_add(1),
            &manual.list(),
        );
        assert!(seen.is_empty(), "another user's");
        assert!(names("hollow_knight.e", "", "hollow_knight.exe"));
        assert!(!names(
            "hollow",
            "hollow_knight.exe.bak",
            "hollow_knight.exe"
        ));
    }
}
