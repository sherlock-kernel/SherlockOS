//! « Outils » (lot L-13): the version of Rust, Node.js, Python and Java a project pins, read
//! from the files the managers read, whether it is installed, and the pin written. Rust goes
//! through rustup (`rust-toolchain.toml`), the others through mise (`.tool-versions`); both
//! are Arch packages of the Development module. Nothing here runs a shell: a version reaches a
//! command only as one argument, once checked by `valid_version`.

use std::ffi::{OsStr, OsString};
use std::io::{Read as _, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use sherlock_ui::i18n::Tr;
use sherlock_ui::lab::text as t;

pub mod install;

/// The largest pin file read or edited, and the longest version.
pub const MAX_FILE: u64 = 64 * 1024;
pub const MAX_VERSION: usize = 40;
/// The entries of a tool's installs folder looked at.
const MAX_INSTALLS: usize = 512;

/// A tool whose version a project pins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Rust,
    Node,
    Python,
    Java,
}

impl Tool {
    pub const ALL: [Self; 4] = [Self::Rust, Self::Node, Self::Python, Self::Java];

    pub fn name(self) -> Tr {
        match self {
            Self::Rust => t::TOOL_RUST,
            Self::Node => t::TOOL_NODE,
            Self::Python => t::TOOL_PYTHON,
            Self::Java => t::TOOL_JAVA,
        }
    }

    /// Its name for mise and in `.tool-versions`; Rust is rustup's.
    pub fn mise(self) -> Option<&'static str> {
        match self {
            Self::Rust => None,
            Self::Node => Some("node"),
            Self::Python => Some("python"),
            Self::Java => Some("java"),
        }
    }

    /// The names a file may give it (asdf's `nodejs` too).
    fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &[],
            Self::Node => &["node", "nodejs"],
            Self::Python => &["python"],
            Self::Java => &["java"],
        }
    }

    /// The version the form offers when nothing is pinned: those of the templates.
    pub fn suggested(self) -> &'static str {
        match self {
            Self::Rust => "stable",
            Self::Node => "22",
            Self::Python => "3.13",
            Self::Java => "temurin-21",
        }
    }
}

/// A version as rustup and mise take it: 1 to `MAX_VERSION` ASCII letters, digits, `.`, `_`,
/// `+` and `-`, a letter or a digit first (never an option). `stable`, `1.85.0`, `22`, `3.13`,
/// `temurin-21`, `nightly-2026-01-01`.
pub fn valid_version(version: &str) -> bool {
    let mut bytes = version.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
        && version.len() <= MAX_VERSION
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
}

/// What a project says of a tool's version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pinned {
    Nothing,
    Version {
        version: String,
        file: &'static str,
    },
    /// A file names the tool in a form the Lab does not read, or a version it refuses.
    Unreadable(&'static str),
}

/// A tool of the project: its pin, and whether that version is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub tool: Tool,
    pub pinned: Pinned,
    pub installed: bool,
}

/// A project's tools, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub folder: PathBuf,
    pub rows: Vec<Row>,
    /// rustup and mise are on the machine.
    pub rustup: bool,
    pub mise: bool,
}

impl Report {
    /// Whether the manager of `tool` is there.
    pub fn manager(&self, tool: Tool) -> bool {
        match tool {
            Tool::Rust => self.rustup,
            _ => self.mise,
        }
    }
}

/// The managers' programs and where they install, from the environment as they read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Env {
    pub rustup: OsString,
    pub mise: OsString,
    /// `$RUSTUP_HOME`, or `~/.rustup`.
    pub rustup_home: PathBuf,
    /// `$MISE_DATA_DIR`, or `$XDG_DATA_HOME/mise`, or `~/.local/share/mise`.
    pub mise_data: PathBuf,
}

impl Env {
    pub fn from_env() -> Self {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
        let home = var("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from);
        Self {
            rustup: "rustup".into(),
            mise: "mise".into(),
            rustup_home: var("RUSTUP_HOME").map_or_else(|| home.join(".rustup"), PathBuf::from),
            mise_data: var("MISE_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
                var("XDG_DATA_HOME")
                    .map_or_else(|| home.join(".local/share"), PathBuf::from)
                    .join("mise")
            }),
        }
    }
}

/// Reads the project in `folder`: each tool's pin and whether it is installed.
pub fn read(folder: &Path, env: &Env) -> Report {
    let rows = Tool::ALL
        .into_iter()
        .map(|tool| {
            let pinned = pinned(folder, tool);
            let installed = match &pinned {
                Pinned::Version { version, .. } => installed(env, tool, version),
                _ => false,
            };
            Row {
                tool,
                pinned,
                installed,
            }
        })
        .collect();
    Report {
        folder: folder.to_owned(),
        rows,
        rustup: found(&env.rustup),
        mise: found(&env.mise),
    }
}

/// `program` as a path, or in one of `$PATH`'s folders.
fn found(program: &OsStr) -> bool {
    let program = Path::new(program);
    if program.components().count() > 1 {
        return program.is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// The file `name` of `folder`: `None` when missing, `Err` when not a small UTF-8 file.
fn small_file(folder: &Path, name: &str) -> Option<Result<String, ()>> {
    let file = std::fs::File::open(folder.join(name)).ok()?;
    let ok = file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
    let mut content = String::new();
    Some(
        match ok && file.take(MAX_FILE).read_to_string(&mut content).is_ok() {
            true => Ok(content),
            false => Err(()),
        },
    )
}

/// Reads a pin file's content for a tool: `None` when it does not name the tool, `Some(None)`
/// when it does in a form not read.
type Parse = fn(&str, Tool) -> Option<Option<String>>;

/// The version `tool` gets in `folder`, from the file its manager reads first.
pub fn pinned(folder: &Path, tool: Tool) -> Pinned {
    let sources: &[(&'static str, Parse)] = match tool {
        Tool::Rust => &[
            ("rust-toolchain", legacy_toolchain),
            ("rust-toolchain.toml", |c, _| {
                toml_string(c, "toolchain", &["channel"])
            }),
        ],
        Tool::Node => &[
            ("mise.toml", mise_toml),
            (".mise.toml", mise_toml),
            (".tool-versions", tool_versions),
            (".nvmrc", |c, _| {
                Some(first_line(c).map(|v| v.trim_start_matches('v').to_owned()))
            }),
        ],
        Tool::Python => &[
            ("mise.toml", mise_toml),
            (".mise.toml", mise_toml),
            (".tool-versions", tool_versions),
            (".python-version", |c, _| {
                Some(first_line(c).map(str::to_owned))
            }),
        ],
        Tool::Java => &[
            ("mise.toml", mise_toml),
            (".mise.toml", mise_toml),
            (".tool-versions", tool_versions),
            ("pom.xml", |c, _| pom_java(c)),
        ],
    };
    for (file, parse) in sources {
        let Some(content) = small_file(folder, file) else {
            continue;
        };
        let found = match content {
            Ok(content) => parse(&content, tool),
            Err(()) => Some(None),
        };
        match found {
            None => continue,
            Some(Some(version)) if valid_version(&version) => {
                return Pinned::Version { version, file };
            }
            Some(_) => return Pinned::Unreadable(file),
        }
    }
    Pinned::Nothing
}

/// The first line that is neither empty nor a comment.
fn first_line(content: &str) -> Option<&str> {
    content
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
}

/// `rust-toolchain`: its TOML form, or a channel's name alone.
fn legacy_toolchain(content: &str, _: Tool) -> Option<Option<String>> {
    match content.contains('[') {
        true => toml_string(content, "toolchain", &["channel"]),
        false => Some(first_line(content).map(str::to_owned)),
    }
}

fn mise_toml(content: &str, tool: Tool) -> Option<Option<String>> {
    toml_string(content, "tools", tool.keys())
}

/// `.tool-versions`: `<tool> <version> [<fallback>…]`, a `#` starting a comment.
fn tool_versions(content: &str, tool: Tool) -> Option<Option<String>> {
    content.lines().find_map(|line| {
        let line = line.split('#').next().unwrap_or("");
        let mut words = line.split_whitespace();
        let key = words.next()?;
        tool.keys()
            .contains(&key)
            .then(|| words.next().map(str::to_owned))
    })
}

/// The key of a TOML line `key = value`, its quotes taken off.
fn toml_key(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    Some((key.trim().trim_matches('"'), value.trim()))
}

/// The string of one of `keys` in the table `[section]` of a TOML file: `None` when no key is
/// there, `Some(None)` when its value is not a plain string. Enough for the pins: the Lab never
/// reads more of the file.
fn toml_string(content: &str, section: &str, keys: &[&str]) -> Option<Option<String>> {
    let mut current = String::new();
    for line in content.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            current = header.split(']').next().unwrap_or("").trim().to_owned();
            continue;
        }
        let Some((key, value)) = toml_key(line) else {
            continue;
        };
        if current != section || !keys.contains(&key) {
            continue;
        }
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        return Some(quote.and_then(|q| {
            let rest = &value[1..];
            rest.find(q).map(|end| rest[..end].to_owned())
        }));
    }
    None
}

/// The Java a Maven project compiles for: `maven.compiler.release`, `.source` or
/// `java.version`; `1.8` is Java 8.
fn pom_java(content: &str) -> Option<Option<String>> {
    [
        "maven.compiler.release",
        "maven.compiler.source",
        "java.version",
    ]
    .iter()
    .find_map(|tag| {
        let start = content.find(&format!("<{tag}>"))? + tag.len() + 2;
        let end = content[start..].find(&format!("</{tag}>"))?;
        let value = content[start..start + end].trim();
        (!value.starts_with("${")).then(|| value.strip_prefix("1.").unwrap_or(value).to_owned())
    })
    .map(Some)
}

/// Whether `version` of `tool` is installed: a rustup toolchain of that name, a mise install
/// of that version or of one under it (`22` is `22.11.0`).
pub fn installed(env: &Env, tool: Tool, version: &str) -> bool {
    let Some(name) = tool.mise() else {
        let toolchains = env.rustup_home.join("toolchains");
        let host = format!("{version}-{}-unknown-linux-gnu", std::env::consts::ARCH);
        return toolchains.join(host).is_dir() || toolchains.join(version).is_dir();
    };
    let Ok(entries) = std::fs::read_dir(env.mise_data.join("installs").join(name)) else {
        return false;
    };
    let under = format!("{version}.");
    entries.take(MAX_INSTALLS).flatten().any(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        (name == version || name.starts_with(&under)) && entry.path().is_dir()
    })
}

/// Why a pin was not written. The file is left as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinFailure {
    Version,
    /// The tool is pinned in a file the Lab does not edit: change it there.
    Elsewhere(&'static str),
    Denied,
    Failed,
}

/// Pins `version` of `tool` in `folder`: `rust-toolchain.toml`'s channel for Rust, the tool's
/// line of `.tool-versions` for the others. Every other line is kept; the file is replaced
/// whole, by a rename, never half written. Returns the file written.
pub fn pin(folder: &Path, tool: Tool, version: &str) -> Result<&'static str, PinFailure> {
    if !valid_version(version) {
        return Err(PinFailure::Version);
    }
    if let Pinned::Version { file, .. } | Pinned::Unreadable(file) = pinned(folder, tool)
        && matches!(file, "rust-toolchain" | "mise.toml" | ".mise.toml")
    {
        return Err(PinFailure::Elsewhere(file));
    }
    let file = match tool {
        Tool::Rust => "rust-toolchain.toml",
        _ => ".tool-versions",
    };
    let path = folder.join(file);
    let link = std::fs::symlink_metadata(&path).ok();
    if link.as_ref().is_some_and(|m| !m.is_file()) {
        return Err(PinFailure::Failed);
    }
    let content = match small_file(folder, file) {
        None => String::new(),
        Some(Ok(content)) => content,
        Some(Err(())) => return Err(PinFailure::Failed),
    };
    let edited = match tool.mise() {
        None => set_channel(&content, version).ok_or(PinFailure::Elsewhere(file))?,
        Some(name) => set_tool_version(&content, tool, name, version),
    };
    let mode = link.map_or(0o644, |m| m.permissions().mode() & 0o7777);
    write_whole(&path, &edited, mode).map_err(|error| match error.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
            PinFailure::Denied
        }
        _ => {
            tracing::warn!(%error, file, "the pin was not written");
            PinFailure::Failed
        }
    })?;
    Ok(file)
}

/// `content` with its `[toolchain]` channel set to `version`; `None` when the table is written
/// in a form the Lab does not edit (dotted keys, inline table).
fn set_channel(content: &str, version: &str) -> Option<String> {
    let channel = format!("channel = \"{version}\"");
    let mut lines: Vec<&str> = content.lines().collect();
    if lines.iter().any(|l| {
        let l = l.trim_start();
        l.starts_with("toolchain.") || l.starts_with("toolchain =") || l.starts_with("[toolchain.")
    }) {
        return None;
    }
    match lines.iter().position(|l| l.trim() == "[toolchain]") {
        Some(header) => {
            let end = lines[header + 1..]
                .iter()
                .position(|l| l.trim_start().starts_with('['))
                .map_or(lines.len(), |n| header + 1 + n);
            match (header + 1..end)
                .find(|&n| toml_key(lines[n]).is_some_and(|(k, _)| k == "channel"))
            {
                Some(n) => lines[n] = &channel,
                None => lines.insert(header + 1, &channel),
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push("");
            }
            lines.extend(["[toolchain]", &channel]);
        }
    }
    Some(lines.join("\n") + "\n")
}

/// `content` with `tool`'s line of `.tool-versions` set to `version`, written under the name
/// the file gave it, added at the end otherwise.
fn set_tool_version(content: &str, tool: Tool, name: &str, version: &str) -> String {
    let mut lines: Vec<String> = content.lines().map(str::to_owned).collect();
    let line = lines.iter_mut().find(|line| {
        let words = line.split('#').next().unwrap_or("");
        words
            .split_whitespace()
            .next()
            .is_some_and(|key| tool.keys().contains(&key))
    });
    match line {
        Some(line) => {
            let key = line.split_whitespace().next().unwrap_or(name).to_owned();
            *line = format!("{key} {version}");
        }
        None => lines.push(format!("{name} {version}")),
    }
    lines.join("\n") + "\n"
}

/// Writes `content` to `path` through a file beside it, synced then renamed over it.
fn write_whole(path: &Path, content: &str, mode: u32) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let part = path.with_file_name(format!(".{name}.lab-{}", std::process::id()));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&part)
        .and_then(|mut file| {
            file.write_all(content.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&part, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_one_word_never_an_option() {
        for good in [
            "stable",
            "1.85.0",
            "22",
            "3.13",
            "temurin-21",
            "21.0.5+11",
            "nightly-2026-01-01",
        ] {
            assert!(valid_version(good), "{good}");
        }
        let long = "1".repeat(MAX_VERSION + 1);
        for bad in [
            "", "-v", "--help", ".1", "22 ; rm", "a/b", "$(x)", "lts/*", "é", "a\nb", &long,
        ] {
            assert!(!valid_version(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_pins_are_read_from_the_managers_files() {
        assert_eq!(
            toml_string(
                "[toolchain]\nchannel = \"1.85\" # pinned\n",
                "toolchain",
                &["channel"]
            ),
            Some(Some("1.85".into()))
        );
        assert_eq!(
            toml_string("[package]\nchannel = \"x\"\n", "toolchain", &["channel"]),
            None
        );
        assert_eq!(
            toml_string("[tools]\nnode = { version = \"22\" }\n", "tools", &["node"]),
            Some(None),
            "a form not read"
        );
        assert_eq!(
            tool_versions("# mine\nnodejs 20.1.0 system\npython 3.12\n", Tool::Node),
            Some(Some("20.1.0".into()))
        );
        assert_eq!(tool_versions("python 3.12\n", Tool::Java), None);
        let pom = "<properties><maven.compiler.release> 21 </maven.compiler.release></properties>";
        assert_eq!(pom_java(pom), Some(Some("21".into())));
        assert_eq!(
            pom_java("<java.version>1.8</java.version>"),
            Some(Some("8".into()))
        );
        assert_eq!(pom_java("<java.version>${v}</java.version>"), None);
    }

    #[test]
    fn a_pin_changes_its_line_only() {
        assert_eq!(
            set_channel("", "stable").unwrap(),
            "[toolchain]\nchannel = \"stable\"\n"
        );
        assert_eq!(
            set_channel(
                "[toolchain]\ncomponents = [\"clippy\"]\nchannel = \"1.80\"\n\n[x]\n",
                "1.85"
            )
            .unwrap(),
            "[toolchain]\ncomponents = [\"clippy\"]\nchannel = \"1.85\"\n\n[x]\n"
        );
        assert_eq!(
            set_channel("# mine\n[toolchain]\nprofile = \"minimal\"", "beta").unwrap(),
            "# mine\n[toolchain]\nchannel = \"beta\"\nprofile = \"minimal\"\n"
        );
        assert_eq!(set_channel("toolchain.channel = \"1.80\"\n", "1.85"), None);
        assert_eq!(
            set_tool_version("# mine\nnodejs 20\npython 3.12\n", Tool::Node, "node", "22"),
            "# mine\nnodejs 22\npython 3.12\n"
        );
        assert_eq!(
            set_tool_version("python 3.12", Tool::Java, "java", "temurin-21"),
            "python 3.12\njava temurin-21\n"
        );
    }
}
