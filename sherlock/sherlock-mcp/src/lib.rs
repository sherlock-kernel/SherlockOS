//! The user's MCP servers (lot A-43, ADR 0070).
//!
//! They live in `$XDG_CONFIG_HOME/sherlock/mcp.json`, in the shape of Claude Desktop's
//! `claude_desktop_config.json`, which every MCP server's documentation gives and which Cursor,
//! VS Code and Zed read too:
//!
//! ```json
//! { "mcpServers": { "github": { "command": "npx", "args": ["-y", "@example/github"],
//!                               "env": { "GITHUB_TOKEN": "…" } } } }
//! ```
//!
//! Two keys of our own, as Cursor has them: `"disabled": true` switches a server off, and
//! `"disabledTools": ["name"]` switches tools off. Anything else of an entry or of the file is
//! kept as it is when the file is written again. sherlockd reads the file at each request
//! (`Config::running`) and starts each server as a third-party one: every call asks the user
//! (ADR 0015, 0031). Control Room's « Serveurs MCP » page changes it (lot A-44).
//!
//! The file holds the servers' keys (`env`): it is written for its owner alone (0600), in a
//! folder of its own (0700), whole, then renamed over the old one.

use std::fmt;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub mod token;

/// The file, under `$XDG_CONFIG_HOME`.
pub const FILE: &str = "sherlock/mcp.json";

/// Claude Desktop's file, under `$XDG_CONFIG_HOME`: what « Importer » reads.
pub const CLAUDE_DESKTOP: &str = "Claude/claude_desktop_config.json";

/// The longest file read, in bytes.
pub const MAX_BYTES: u64 = 256 * 1024;

/// Servers started at most; the ones after are left, and said so.
pub const MAX_SERVERS: usize = 32;

/// The longest name of a server.
pub const MAX_NAME: usize = 32;

/// Between a server's name and its tool's in the name the model sees: `github__create_issue`.
pub const SEPARATOR: &str = "__";

/// The longest name the model sees: tool names are 64 characters at most, and Claude Code
/// puts `mcp__sherlock__` before ours.
pub const MAX_TOOL_NAME: usize = 64 - "mcp__sherlock__".len();

/// The names of Sherlock's own servers (`sherlockd`'s `servers()`), and `sherlock`, the proxy
/// Claude Code sees: a server of the user never takes them.
pub const OURS: [&str; 14] = [
    "sherlock",
    "test",
    "files",
    "containers",
    "packages",
    "services",
    "system",
    "memory",
    "notifications",
    "sandboxes",
    "settings",
    "games",
    "clipboard",
    "windows",
];

/// The longest log of a server kept: past it, the log starts again.
pub const MAX_LOG_BYTES: u64 = 256 * 1024;

/// How a server is reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// A program started by sherlockd, spoken to on its standard input and output.
    Command {
        command: String,
        args: Vec<String>,
        /// Variables given to it, on top of the few sherlockd keeps (`mcp::ENV_ALLOWED`).
        env: Vec<(String, String)>,
    },
    /// A server at an address (`url`, lot A-57): `https://`, or `http://` on this computer
    /// only (`check_address`). sherlockd speaks to it over Streamable HTTP, or over the older
    /// HTTP with SSE when it refuses that; its access token, if it needs one, is in the keyring
    /// (`token`), never in this file.
    Url(String),
}

/// One server of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub transport: Transport,
    /// `"disabled": true`: kept, not started.
    pub disabled: bool,
    /// The tools switched off, by the server's own names.
    pub disabled_tools: Vec<String>,
}

impl Server {
    /// A server started by `command` with `args`, switched on.
    pub fn command(name: &str, command: &str, args: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            transport: Transport::Command {
                command: command.to_owned(),
                args: args.iter().map(|a| (*a).to_owned()).collect(),
                env: Vec::new(),
            },
            disabled: false,
            disabled_tools: Vec::new(),
        }
    }

    /// Whether sherlockd starts it, or connects to it: switched on.
    pub fn runs(&self) -> bool {
        !self.disabled
    }

    /// Whether its tool `tool` is offered to Sherlock.
    pub fn offers(&self, tool: &str) -> bool {
        !self.disabled_tools.iter().any(|t| t == tool)
    }
}

/// Why an entry of the file is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Its name is empty, too long, or has other characters than letters, digits, `-` and a
    /// single `_`.
    Name,
    /// Its name is one of Sherlock's own servers (`OURS`).
    Reserved,
    /// Neither `command` nor `url`, or a value of the wrong type.
    Invalid,
    /// Past `MAX_SERVERS`.
    TooMany,
    /// An address that is neither `https://` nor `http://` on this computer, or not one
    /// (`check_address`).
    Address,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => "invalid name",
            Self::Reserved => "name of one of Sherlock's own servers",
            Self::Invalid => "neither a command nor an address",
            Self::TooMany => "too many servers",
            Self::Address => "an address neither https nor on this computer",
        })
    }
}

/// An entry of the file: its name, and the server or why it is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub server: Result<Server, Problem>,
}

/// Why the file cannot be read.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// Longer than `MAX_BYTES`.
    TooLong,
    /// Not JSON, or not an object.
    Json(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::TooLong => write!(f, "longer than {MAX_BYTES} bytes"),
            Self::Json(error) => write!(f, "not a JSON object: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The file, as read: changed in place, so that what it holds besides stays.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    root: Map<String, Value>,
}

impl Config {
    /// The user's file: `$XDG_CONFIG_HOME/sherlock/mcp.json`.
    pub fn path() -> Option<PathBuf> {
        config_home().map(|home| home.join(FILE))
    }

    /// Claude Desktop's file, where it keeps it on Linux.
    pub fn claude_desktop() -> Option<PathBuf> {
        config_home().map(|home| home.join(CLAUDE_DESKTOP))
    }

    /// Reads the file at `path`; none is an empty one.
    pub fn read(path: &Path) -> Result<Self, Error> {
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error.into()),
        };
        let mut text = String::new();
        file.take(MAX_BYTES + 1).read_to_string(&mut text)?;
        if text.len() as u64 > MAX_BYTES {
            return Err(Error::TooLong);
        }
        Self::parse(&text)
    }

    /// The file's text; blank is an empty file.
    pub fn parse(text: &str) -> Result<Self, Error> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        match serde_json::from_str(text) {
            Ok(Value::Object(root)) => Ok(Self { root }),
            Ok(_) => Err(Error::Json(String::from("not an object"))),
            Err(error) => Err(Error::Json(error.to_string())),
        }
    }

    fn servers_map(&self) -> Option<&Map<String, Value>> {
        self.root.get("mcpServers").and_then(Value::as_object)
    }

    fn servers_map_mut(&mut self) -> &mut Map<String, Value> {
        object(self.root.entry("mcpServers").or_insert(Value::Null))
    }

    /// Every entry, by name, each with its server or why it is left out.
    pub fn entries(&self) -> Vec<Entry> {
        let Some(servers) = self.servers_map() else {
            return Vec::new();
        };
        servers
            .iter()
            .enumerate()
            .map(|(index, (name, value))| Entry {
                name: name.clone(),
                server: if index >= MAX_SERVERS {
                    Err(Problem::TooMany)
                } else {
                    server(name, value)
                },
            })
            .collect()
    }

    /// The servers sherlockd starts: valid, switched on, started by a command.
    pub fn running(&self) -> Vec<Server> {
        self.entries()
            .into_iter()
            .filter_map(|entry| entry.server.ok())
            .filter(Server::runs)
            .collect()
    }

    /// The server named `name`, valid.
    pub fn get(&self, name: &str) -> Option<Server> {
        self.entries()
            .into_iter()
            .find(|entry| entry.name == name)
            .and_then(|entry| entry.server.ok())
    }

    /// Adds `server`, or changes the one of its name: what the entry held besides stays.
    pub fn put(&mut self, server: &Server) -> Result<(), Problem> {
        check_name(&server.name)?;
        let servers = self.servers_map_mut();
        if !servers.contains_key(&server.name) && servers.len() >= MAX_SERVERS {
            return Err(Problem::TooMany);
        }
        let entry = object(servers.entry(server.name.clone()).or_insert(Value::Null));
        match &server.transport {
            Transport::Command { command, args, env } => {
                entry.remove("url");
                entry.remove("type");
                entry.insert("command".into(), Value::String(command.clone()));
                entry.insert(
                    "args".into(),
                    Value::Array(args.iter().cloned().map(Value::String).collect()),
                );
                if env.is_empty() {
                    entry.remove("env");
                } else {
                    let env = env
                        .iter()
                        .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                        .collect();
                    entry.insert("env".into(), Value::Object(env));
                }
            }
            Transport::Url(url) => {
                check_address(url)?;
                entry.remove("command");
                entry.remove("args");
                entry.insert("url".into(), Value::String(url.clone()));
            }
        }
        set_flag(entry, "disabled", server.disabled);
        if server.disabled_tools.is_empty() {
            entry.remove("disabledTools");
        } else {
            let tools = server.disabled_tools.iter().cloned().map(Value::String);
            entry.insert("disabledTools".into(), Value::Array(tools.collect()));
        }
        Ok(())
    }

    /// Removes the server named `name`; whether it was there.
    pub fn remove(&mut self, name: &str) -> bool {
        self.servers_map_mut().remove(name).is_some()
    }

    /// Switches the server named `name` off, or on again; whether it is there.
    pub fn set_disabled(&mut self, name: &str, disabled: bool) -> bool {
        match self
            .servers_map_mut()
            .get_mut(name)
            .and_then(Value::as_object_mut)
        {
            Some(entry) => {
                set_flag(entry, "disabled", disabled);
                true
            }
            None => false,
        }
    }

    /// Offers the tool `tool` of the server `name` to Sherlock, or not; whether the server is
    /// there.
    pub fn set_tool(&mut self, name: &str, tool: &str, offered: bool) -> bool {
        let Some(entry) = self
            .servers_map_mut()
            .get_mut(name)
            .and_then(Value::as_object_mut)
        else {
            return false;
        };
        let mut off: Vec<String> = strings(entry.get("disabledTools")).unwrap_or_default();
        off.retain(|t| t != tool);
        if !offered {
            off.push(tool.to_owned());
        }
        if off.is_empty() {
            entry.remove("disabledTools");
        } else {
            let off = off.into_iter().map(Value::String).collect();
            entry.insert("disabledTools".into(), Value::Array(off));
        }
        true
    }

    /// Takes the servers of `other` (Claude Desktop's file) whose names are not here yet, as
    /// they are written there; returns their names. A name of Sherlock's own servers, or past
    /// `MAX_SERVERS`, is left.
    pub fn import(&mut self, other: &Self) -> Vec<String> {
        let Some(theirs) = other.servers_map() else {
            return Vec::new();
        };
        let mut taken = Vec::new();
        for (name, value) in theirs {
            let servers = self.servers_map_mut();
            if servers.contains_key(name)
                || servers.len() >= MAX_SERVERS
                || check_name(name).is_err()
                || !value.is_object()
            {
                continue;
            }
            servers.insert(name.clone(), value.clone());
            taken.push(name.clone());
        }
        taken
    }

    /// The file's text: indented JSON, ending with a new line.
    pub fn to_text(&self) -> String {
        let mut text = serde_json::to_string_pretty(&Value::Object(self.root.clone()))
            .unwrap_or_else(|_| String::from("{}"));
        text.push('\n');
        text
    }

    /// Writes the file at `path` for its owner alone: its folder made 0700 when missing, a new
    /// file 0600 written whole, then renamed over the old one.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let temporary = dir.join(format!(".{name}.{}", std::process::id()));
        let written = (|| {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(O_NOFOLLOW)
                .open(&temporary)?;
            file.write_all(self.to_text().as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&temporary, path)
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        written
    }
}

/// `O_NOFOLLOW` on Linux: the temporary file is never a link put there by someone else.
const O_NOFOLLOW: i32 = 0o400_000;

/// `value` as an object, made one when it is not.
fn object(value: &mut Value) -> &mut Map<String, Value> {
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    match value {
        Value::Object(map) => map,
        _ => unreachable!("made an object above"),
    }
}

fn set_flag(entry: &mut Map<String, Value>, key: &str, on: bool) {
    if on {
        entry.insert(key.into(), Value::Bool(true));
    } else {
        entry.remove(key);
    }
}

/// A list of strings; `None` for anything else.
fn strings(value: Option<&Value>) -> Option<Vec<String>> {
    match value {
        None => Some(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect(),
        Some(_) => None,
    }
}

/// The server of entry `name`.
fn server(name: &str, value: &Value) -> Result<Server, Problem> {
    check_name(name)?;
    let entry = value.as_object().ok_or(Problem::Invalid)?;
    let disabled = match entry.get("disabled") {
        None => false,
        Some(value) => value.as_bool().ok_or(Problem::Invalid)?,
    };
    let disabled_tools = strings(entry.get("disabledTools")).ok_or(Problem::Invalid)?;
    let transport = match (entry.get("command"), entry.get("url")) {
        (Some(command), _) => {
            let command = command
                .as_str()
                .filter(|c| !c.trim().is_empty())
                .ok_or(Problem::Invalid)?;
            let args = strings(entry.get("args")).ok_or(Problem::Invalid)?;
            let env = match entry.get("env") {
                None => Vec::new(),
                Some(Value::Object(env)) => env
                    .iter()
                    .map(|(k, v)| {
                        let value = v.as_str().ok_or(Problem::Invalid)?;
                        valid_variable(k)
                            .then(|| (k.clone(), value.to_owned()))
                            .ok_or(Problem::Invalid)
                    })
                    .collect::<Result<_, _>>()?,
                Some(_) => return Err(Problem::Invalid),
            };
            Transport::Command {
                command: command.to_owned(),
                args,
                env,
            }
        }
        (None, Some(url)) => {
            let url = url.as_str().ok_or(Problem::Invalid)?;
            check_address(url)?;
            Transport::Url(url.to_owned())
        }
        (None, None) => return Err(Problem::Invalid),
    };
    Ok(Server {
        name: name.to_owned(),
        transport,
        disabled,
        disabled_tools,
    })
}

/// Whether `name` can name a server of the user: 1 to `MAX_NAME` letters, digits, `-` or
/// `_`, never `__` (it parts the server's name from its tool's), never one of `OURS`.
pub fn check_name(name: &str) -> Result<(), Problem> {
    let characters = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if name.is_empty() || name.len() > MAX_NAME || !characters || name.contains(SEPARATOR) {
        return Err(Problem::Name);
    }
    if OURS.iter().any(|ours| ours.eq_ignore_ascii_case(name)) {
        return Err(Problem::Reserved);
    }
    Ok(())
}

/// The longest address of a server.
pub const MAX_ADDRESS: usize = 2048;

/// Whether `url` can be a server's address (lot A-57): `https://` and a host, or `http://` to
/// this computer alone (`localhost`, `127.x.x.x`, `[::1]`): a server elsewhere is never spoken
/// to in clear, its token and its answers being readable on the way. No user and password in
/// it (`user:pass@`), no space nor control character, `MAX_ADDRESS` bytes at most.
pub fn check_address(url: &str) -> Result<(), Problem> {
    if url.len() > MAX_ADDRESS || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Problem::Address);
    }
    let lower = url.to_ascii_lowercase();
    let (secure, rest) = match (
        lower.strip_prefix("https://"),
        lower.strip_prefix("http://"),
    ) {
        (Some(rest), _) => (true, rest),
        (None, Some(rest)) => (false, rest),
        (None, None) => return Err(Problem::Address),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err(Problem::Address);
    }
    let host = match authority.strip_prefix('[') {
        // An IPv6 address, its port after the bracket.
        Some(v6) => match v6.split_once(']') {
            Some((host, port)) if port.is_empty() || valid_port(port) => host,
            _ => return Err(Problem::Address),
        },
        None => match authority.split_once(':') {
            Some((host, port)) if valid_port(&format!(":{port}")) => host,
            Some(_) => return Err(Problem::Address),
            None => authority,
        },
    };
    if host.is_empty() {
        return Err(Problem::Address);
    }
    if secure || on_this_computer(host) {
        Ok(())
    } else {
        Err(Problem::Address)
    }
}

/// `:` and a port, 1 to 65535.
fn valid_port(port: &str) -> bool {
    port.strip_prefix(':')
        .and_then(|p| p.parse::<u16>().ok())
        .is_some_and(|p| p > 0)
}

/// Whether `host` is this computer: `localhost`, `127.0.0.0/8` or `::1`.
fn on_this_computer(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => false,
    }
}

/// An environment variable's name: a letter or `_`, then letters, digits and `_`.
fn valid_variable(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The name Sherlock sees for the tool `tool` of the server `server`:
/// `<server>__<tool>`, `MAX_TOOL_NAME` at most, letters, digits, `-` and `_` only; `None`
/// otherwise (the tool is left out).
pub fn tool_name(server: &str, tool: &str) -> Option<String> {
    let name = format!("{server}{SEPARATOR}{tool}");
    let valid = !tool.is_empty()
        && name.len() <= MAX_TOOL_NAME
        && tool
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    valid.then_some(name)
}

/// What a server wrote on its error output, kept for Control Room's page:
/// `$XDG_STATE_HOME/sherlock/mcp/<name>.log`.
pub fn log_path(server: &str) -> Option<PathBuf> {
    check_name(server).ok()?;
    state_home().map(|home| home.join("sherlock/mcp").join(format!("{server}.log")))
}

/// The end of a log: its last `max` bytes, from a line's start.
pub fn log_tail(path: &Path, max: u64) -> io::Result<String> {
    use std::io::{Seek as _, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    let start = length.saturating_sub(max);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if start == 0 {
        return Ok(text);
    }
    // The line cut by the start of the reading is left out.
    Ok(text
        .split_once('\n')
        .map_or_else(String::new, |(_, rest)| rest.to_owned()))
}

/// `$XDG_CONFIG_HOME`, else `~/.config`; an absolute path only.
fn config_home() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config")
}

/// `$XDG_STATE_HOME`, else `~/.local/state`; an absolute path only.
fn state_home() -> Option<PathBuf> {
    xdg("XDG_STATE_HOME", ".local/state")
}

fn xdg(variable: &str, under_home: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|home| home.join(under_home))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = r#"{
        "globalShortcut": "Alt+Space",
        "mcpServers": {
            "filesystem": {
                "command": "npx",
                "args": ["-y", "@modelcontextprotocol/server-filesystem", "/home/camille"]
            },
            "github": {
                "command": "npx",
                "args": ["-y", "@modelcontextprotocol/server-github"],
                "env": { "GITHUB_PERSONAL_ACCESS_TOKEN": "ghp_x" }
            },
            "remote": { "type": "http", "url": "https://example.com/mcp" },
            "files": { "command": "ours" },
            "bad name": { "command": "x" },
            "broken": { "args": ["x"] }
        }
    }"#;

    #[test]
    fn an_address_is_https_or_on_this_computer() {
        for good in [
            "https://example.com/mcp",
            "https://mcp.example.com:8443/v1?x=1",
            "HTTPS://Example.com",
            "http://localhost:3000/mcp",
            "http://127.0.0.1:8080/sse",
            "http://[::1]:9000/mcp",
            "https://[2001:db8::1]/mcp",
        ] {
            assert_eq!(check_address(good), Ok(()), "{good}");
        }
        for bad in [
            "http://example.com/mcp",
            "http://192.168.1.10/mcp",
            "http://localhost.example.com/mcp",
            "https://user:secret@example.com/mcp",
            "https:///mcp",
            "ftp://example.com",
            "example.com/mcp",
            "https://example.com/ mcp",
            "https://example.com:0/mcp",
            "https://example.com:99999/mcp",
            "http://[::1/mcp",
        ] {
            assert_eq!(check_address(bad), Err(Problem::Address), "{bad}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_ADDRESS));
        assert_eq!(check_address(&long), Err(Problem::Address));
        let config = Config::parse(r#"{"mcpServers": {"x": {"url": "http://example.com"}}}"#);
        let entries = config.unwrap().entries();
        assert_eq!(entries[0].server, Err(Problem::Address));
        let mut file = Config::default();
        let mut server = Server::command("y", "x", &[]);
        server.transport = Transport::Url("http://example.com".into());
        assert_eq!(file.put(&server), Err(Problem::Address));
    }

    #[test]
    fn reads_claude_desktop_s_shape() {
        let config = Config::parse(CLAUDE).unwrap();
        let entries = config.entries();
        let by = |name: &str| {
            entries
                .iter()
                .find(|e| e.name == name)
                .unwrap()
                .server
                .clone()
        };
        let github = by("github").unwrap();
        assert_eq!(
            github.transport,
            Transport::Command {
                command: "npx".into(),
                args: vec!["-y".into(), "@modelcontextprotocol/server-github".into()],
                env: vec![("GITHUB_PERSONAL_ACCESS_TOKEN".into(), "ghp_x".into())],
            }
        );
        assert!(github.runs());
        assert_eq!(
            by("remote").unwrap().transport,
            Transport::Url("https://example.com/mcp".into())
        );
        assert!(by("remote").unwrap().runs(), "an address is connected to");
        assert_eq!(by("files"), Err(Problem::Reserved));
        assert_eq!(by("bad name"), Err(Problem::Name));
        assert_eq!(by("broken"), Err(Problem::Invalid));
        let running: Vec<_> = config.running().into_iter().map(|s| s.name).collect();
        assert_eq!(running, ["filesystem", "github", "remote"]);
    }

    #[test]
    fn a_missing_or_blank_file_is_empty_and_a_wrong_one_is_said() {
        let dir = std::env::temp_dir().join(format!("sherlock-mcp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            Config::read(&dir.join("mcp.json")).unwrap(),
            Config::default()
        );
        assert!(Config::parse("  \n").unwrap().entries().is_empty());
        assert!(matches!(Config::parse("[1]"), Err(Error::Json(_))));
        assert!(matches!(Config::parse("{"), Err(Error::Json(_))));
        std::fs::create_dir_all(&dir).unwrap();
        let long = dir.join("long.json");
        std::fs::write(&long, " ".repeat(MAX_BYTES as usize + 1)).unwrap();
        assert!(matches!(Config::read(&long), Err(Error::TooLong)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn switches_and_tools_are_written_and_the_rest_kept() {
        let mut config = Config::parse(CLAUDE).unwrap();
        assert!(config.set_disabled("github", true));
        assert!(!config.set_disabled("nobody", true));
        assert!(config.set_tool("filesystem", "write_file", false));
        assert!(config.set_tool("filesystem", "move_file", false));
        assert!(config.set_tool("filesystem", "move_file", true));
        let again = Config::parse(&config.to_text()).unwrap();
        let github = again.get("github").unwrap();
        assert!(github.disabled && !github.runs());
        let files = again.get("filesystem").unwrap();
        assert_eq!(files.disabled_tools, ["write_file"]);
        assert!(!files.offers("write_file") && files.offers("move_file"));
        assert!(again.to_text().contains("globalShortcut"), "the rest stays");
        let mut on = again.clone();
        on.set_disabled("github", false);
        assert!(!on.to_text().contains("\"disabled\""));
    }

    #[test]
    fn put_adds_or_changes_and_refuses_bad_names() {
        let mut config = Config::default();
        let mut server = Server::command("notes", "/usr/bin/notes-mcp", &["--stdio"]);
        config.put(&server).unwrap();
        server.transport = Transport::Command {
            command: "notes-mcp".into(),
            args: Vec::new(),
            env: vec![("TOKEN".into(), "x".into())],
        };
        config.put(&server).unwrap();
        assert_eq!(config.get("notes"), Some(server));
        assert_eq!(
            config.put(&Server::command("windows", "x", &[])),
            Err(Problem::Reserved)
        );
        for bad in ["", "a__b", "é", "a b", &"x".repeat(MAX_NAME + 1)] {
            assert_eq!(
                config.put(&Server::command(bad, "x", &[])),
                Err(Problem::Name)
            );
        }
        assert!(config.remove("notes") && !config.remove("notes"));
        for i in 0..MAX_SERVERS {
            config
                .put(&Server::command(&format!("s{i}"), "x", &[]))
                .unwrap();
        }
        assert_eq!(
            config.put(&Server::command("one-more", "x", &[])),
            Err(Problem::TooMany)
        );
    }

    #[test]
    fn imports_claude_desktop_s_servers_once() {
        let claude = Config::parse(CLAUDE).unwrap();
        let mut config = Config::default();
        config.put(&Server::command("github", "mine", &[])).unwrap();
        let taken = config.import(&claude);
        assert_eq!(taken, ["broken", "filesystem", "remote"]);
        assert_eq!(
            config.get("github").map(|s| s.transport),
            Some(Transport::Command {
                command: "mine".into(),
                args: Vec::new(),
                env: Vec::new()
            }),
            "a name already here stays as it is"
        );
        assert!(
            config.import(&claude).is_empty(),
            "a second import takes nothing"
        );
        assert!(
            !config.to_text().contains("globalShortcut"),
            "only the servers"
        );
    }

    #[test]
    fn the_file_is_its_owner_s_alone() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("sherlock-mcp-w-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sherlock/mcp.json");
        let mut config = Config::default();
        config
            .put(&Server::command("notes", "notes-mcp", &[]))
            .unwrap();
        config.write(&path).unwrap();
        config.write(&path).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(Config::read(&path).unwrap(), config);
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["mcp.json"], "no temporary file left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tool_names_carry_their_server_and_fit() {
        assert_eq!(
            tool_name("github", "create_issue").as_deref(),
            Some("github__create_issue")
        );
        assert_eq!(tool_name("github", "a.b"), None);
        assert_eq!(tool_name("github", ""), None);
        assert_eq!(tool_name("github", &"x".repeat(MAX_TOOL_NAME)), None);
        assert_eq!(MAX_TOOL_NAME, 49);
    }

    #[test]
    fn a_log_s_tail_starts_at_a_line() {
        let dir = std::env::temp_dir().join(format!("sherlock-mcp-l-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("a.log");
        std::fs::write(&log, "first line\nsecond\nthird\n").unwrap();
        assert_eq!(log_tail(&log, 1024).unwrap(), "first line\nsecond\nthird\n");
        assert_eq!(log_tail(&log, 12).unwrap(), "third\n");
        assert_eq!(log_path("bad name"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
