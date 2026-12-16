//! Minimal MCP client: JSON-RPC 2.0 over a server's standard input and output, or over HTTP
//! for a server of the user at an address (`remote`, lot A-57).
//!
//! The bare minimum of the protocol: `initialize`, `notifications/initialized`, `tools/list`
//! and `tools/call`, one JSON message per line. The server is a child process, or an address. Everything it
//! sends is external data: nothing may make the client panic or grow without bound, and any
//! doubt about a level resolves to the most restrictive one.

use crate::broker::{Broker, Decision, MAX_PLAN_STEPS, PlannedCall, Refusal};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt;
use std::future::Future;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// MCP protocol version requested from the server.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// Maximum size of a message read, line ending included: 4 MiB. Beyond it, the server is lost.
/// Bounds memory against a hostile server, while leaving room for a large but legitimate tool
/// result.
pub const MAX_MESSAGE_BYTES: usize = 4 * 1024 * 1024;

/// Maximum number of `tools/list` pages. Beyond it, the list is refused.
pub const MAX_TOOL_PAGES: usize = 16;

/// Maximum number of tools of one server. Beyond it, the list is refused.
pub const MAX_TOOLS_PER_SERVER: usize = 256;

/// Longest tool description handed to the model, in bytes: what is past it is cut. A server's
/// description goes to the model as it is, so a long one is room for instructions (tool
/// poisoning), even for a tool that never runs.
pub const MAX_TOOL_DESCRIPTION: usize = 1024;

/// Longest input schema of a tool, serialized, in bytes. Beyond it, the list is refused.
pub const MAX_TOOL_SCHEMA: usize = 16 * 1024;

/// Time left to the server to stop on its own, input closed, before `SIGKILL`.
pub const SHUTDOWN_GRACE: Duration = Duration::from_millis(500);

/// Default timeout of a request to the server.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// Timeout of a request to a server of the user (lot A-43): `npx` may download it first.
pub const USER_TIMEOUT: Duration = Duration::from_secs(60);

/// Maximum length of a server message copied into a log.
const LOG_PREVIEW_BYTES: usize = 200;

/// Environment variables passed to the processes started by `sherlockd`: paths, session
/// identity, language (`LC_*` too), terminal, log level. No key, no token, no variable that
/// changes where a request goes: everything else is removed.
pub const ENV_ALLOWED: [&str; 16] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LANGUAGE",
    "TZ",
    "TERM",
    "TMPDIR",
    "XDG_RUNTIME_DIR",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "RUST_LOG",
];

/// Keeps, from `vars`, the variables of [`ENV_ALLOWED`], the `LC_*` ones and those of `extra`.
pub fn clean_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
    extra: &[&str],
) -> Vec<(OsString, OsString)> {
    vars.into_iter()
        .filter(|(name, _)| {
            name.to_str().is_some_and(|name| {
                ENV_ALLOWED.contains(&name) || extra.contains(&name) || name.starts_with("LC_")
            })
        })
        .collect()
}

/// Level of a tool, which decides the consent rule (context, « Les trois niveaux »).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Reads without changing anything. Free, logged.
    Read,
    /// Changes the system state. User consent.
    Action,
    /// Erases or destroys. Reinforced consent. Also the level of any doubtful tool.
    Destructive,
}

impl Level {
    /// Reads the level from the tool's standard annotations (ADR 0015).
    ///
    /// `readOnlyHint: true` gives read, `destructiveHint: false` action. Everything else is
    /// destructive: no annotations, a value that is not a boolean, or a contradiction
    /// (`readOnlyHint` and `destructiveHint` both true).
    ///
    /// A read that reaches outside the machine (`openWorldHint: true`: a web search, a page
    /// read) is an action (S-11, rule of A-11 in `docs/sherlockd.md`): its arguments come from
    /// the model, and an injection read in a file or a page could send out what Sherlock read.
    pub fn from_annotations(annotations: Option<&Value>) -> Self {
        // `None`: absent; `Some(None)`: present but not a boolean.
        let hint = |name| annotations.and_then(|a| a.get(name)).map(Value::as_bool);
        let open_world = hint("openWorldHint");
        match (hint("readOnlyHint"), hint("destructiveHint")) {
            (Some(Some(true)), None | Some(Some(false))) if open_world == Some(Some(true)) => {
                Self::Action
            }
            (Some(Some(true)), None | Some(Some(false)))
                if open_world.is_some_and(|o| o.is_none()) =>
            {
                Self::Destructive
            }
            (Some(Some(true)), None | Some(Some(false))) => Self::Read,
            (None | Some(Some(false)), Some(Some(false))) => Self::Action,
            _ => Self::Destructive,
        }
    }
}

impl Level {
    /// Standard annotations that give back this level, to expose the tool to an MCP client.
    pub fn annotations(self) -> Value {
        match self {
            Self::Read => json!({ "readOnlyHint": true }),
            Self::Action => json!({ "readOnlyHint": false, "destructiveHint": false }),
            Self::Destructive => json!({ "readOnlyHint": false, "destructiveHint": true }),
        }
    }
}

// In French: the model reads the level in refusals, and the demo prints it.
impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Read => "lecture",
            Self::Action => "action",
            Self::Destructive => "destructif",
        })
    }
}

/// Trust granted to a server's annotations (ADR 0015).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Trust {
    /// Third-party server: its annotations are ignored, all its tools are destructive.
    #[default]
    ThirdParty,
    /// Server shipped with the OS: its annotations are project code, read as they are.
    Ours,
}

/// How to start an MCP server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Server name, in logs and errors.
    pub name: String,
    /// Program to start.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// Timeout of each request.
    pub timeout: Duration,
    /// Third party by default: only an explicit mark makes its annotations trusted.
    pub trust: Trust,
    /// Variables given on top of [`ENV_ALLOWED`]: a server of the user's file and its keys
    /// (lot A-43, ADR 0070).
    pub env: Vec<(String, String)>,
    /// Put before each tool's name, which the model sees (`github__`), and taken off before
    /// the server is called: a server of the user never takes the name of another's tool.
    pub prefix: Option<String>,
    /// Tools left out, by the server's own names: the user switched them off.
    pub hidden: Vec<String>,
    /// Where its error output goes; the session's log otherwise.
    pub log: Option<std::path::PathBuf>,
    /// A server at an address instead of a program (lot A-57): spoken to over HTTP.
    pub address: Option<String>,
    /// Its access token, from the keyring: sent to that address alone.
    pub token: Option<Token>,
}

/// An access token: never written by `Debug`, so never in a log.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(pub String);

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(…)")
    }
}

impl ServerConfig {
    /// A third-party server, with the default timeout.
    pub fn new(name: &str, program: &str, args: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            program: program.to_owned(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            timeout: DEFAULT_TIMEOUT,
            trust: Trust::ThirdParty,
            env: Vec::new(),
            prefix: None,
            hidden: Vec::new(),
            log: None,
            address: None,
            token: None,
        }
    }

    /// A server of the user's file (lot A-43, ADR 0070): third-party, its tools named after
    /// it, those switched off left out, its error output in its log.
    /// A server at an address (lot A-57) gets no token here: the caller reads it from the
    /// keyring (`sherlock_mcp::token`).
    pub fn of_user(server: &sherlock_mcp::Server) -> Option<Self> {
        let (program, args, env, address) = match &server.transport {
            sherlock_mcp::Transport::Command { command, args, env } => {
                (command.clone(), args.clone(), env.clone(), None)
            }
            sherlock_mcp::Transport::Url(url) => {
                (String::new(), Vec::new(), Vec::new(), Some(url.clone()))
            }
        };
        Some(Self {
            name: server.name.clone(),
            program,
            args,
            timeout: USER_TIMEOUT,
            trust: Trust::ThirdParty,
            env,
            prefix: Some(format!("{}{}", server.name, sherlock_mcp::SEPARATOR)),
            hidden: server.disabled_tools.clone(),
            log: sherlock_mcp::log_path(&server.name),
            address,
            token: None,
        })
    }

    /// Marks the server as one of ours.
    pub fn ours(mut self) -> Self {
        self.trust = Trust::Ours;
        self
    }

    /// Changes the request timeout.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// A tool exposed by an MCP server.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Unique tool name.
    pub name: String,
    /// Description meant for the model.
    pub description: String,
    /// JSON schema of the arguments.
    pub input_schema: Value,
    /// Level read from the annotations, or destructive for a third-party server.
    pub level: Level,
}

/// Result of a tool call.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolOutput {
    /// The text blocks of the result, joined together.
    pub text: String,
    /// True if the server reports that the tool failed.
    pub is_error: bool,
}

/// MCP client error. The messages are in French: an error of a tool call is returned to the
/// model as its result.
#[derive(Debug, thiserror::Error)]
pub enum McpError {
    /// The server program could not be started.
    #[error("le serveur {server} ne se lance pas : {source}")]
    Spawn {
        server: String,
        source: std::io::Error,
    },
    /// The server closed its output: it stopped or crashed.
    #[error("le serveur {0} s'est arrêté")]
    Closed(String),
    /// The server was stopped after an error, it receives nothing anymore.
    #[error("le serveur {0} est perdu")]
    Lost(String),
    /// The server did not answer in time.
    #[error("le serveur {server} n'a pas répondu à {method} en {delay:?}")]
    Timeout {
        server: String,
        method: String,
        delay: Duration,
    },
    /// The server sent a message the client refuses.
    #[error("réponse invalide du serveur {server} : {detail}")]
    Protocol { server: String, detail: String },
    /// The server answered with a JSON-RPC error.
    #[error("le serveur {server} refuse {method} : {message} (code {code})")]
    Rpc {
        server: String,
        method: String,
        code: i64,
        message: String,
    },
    /// A tool name appears twice, within one server or across two servers.
    #[error("l'outil {0} est exposé deux fois")]
    DuplicateTool(String),
    /// No server exposes this tool.
    #[error("outil inconnu : {0}")]
    UnknownTool(String),
    /// The tool's level requires consent, and the broker (lot A-11) does not exist yet.
    #[error(
        "courtier d'accords absent : l'outil {tool} est de niveau {level}, \
         seuls les outils de lecture s'exécutent"
    )]
    BrokerAbsent { tool: String, level: Level },
    /// Not asked: the user already refused `broker::MAX_REFUSALS` times in this session (A-20).
    #[error(
        "appel refusé sans rien demander : l'utilisateur a déjà refusé {} fois dans cette \
         conversation. N'insiste pas ; dis-lui ce que tu voulais faire et pourquoi.",
        crate::broker::MAX_REFUSALS
    )]
    StoppedAsking { tool: String, level: Level },
    /// A server at an address cannot be spoken to, or answered what HTTP refuses (A-57).
    #[error("le serveur {server} : {source}")]
    Remote {
        server: String,
        source: crate::remote::RemoteError,
    },
    /// The user refused the call, closed the window, or did not answer in time (A-11).
    #[error("appel refusé : l'utilisateur n'a pas donné son accord pour l'outil {tool} ({level})")]
    Refused { tool: String, level: Level },
    /// Not asked: the request is in the mode « Expliquer » (lot SH-06a).
    #[error(
        "appel non fait : la demande est en mode Expliquer, où seuls les outils de lecture \
         s'exécutent. N'essaie pas d'agir : explique ce qu'il faudrait faire ; l'utilisateur \
         repassera en mode Agir s'il le veut."
    )]
    ReadOnly { tool: String, level: Level },
}

impl McpError {
    /// True if, after this error, the exchange with the server is no longer reliable.
    fn loses_server(&self) -> bool {
        matches!(
            self,
            Self::Closed(_) | Self::Timeout { .. } | Self::Protocol { .. } | Self::Remote { .. }
        )
    }
}

#[derive(Deserialize)]
struct RpcError {
    code: i64,
    message: String,
}

#[derive(Deserialize)]
struct Incoming {
    id: Option<Value>,
    method: Option<String>,
    result: Option<Value>,
    error: Option<RpcError>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTool {
    name: String,
    #[serde(default)]
    description: String,
    input_schema: Value,
    annotations: Option<Value>,
}

#[allow(
    clippy::large_enum_variant,
    reason = "one per server, never copied: a box would only add a pointer to follow"
)]
enum Connection {
    /// A program, on its standard input and output.
    Process {
        child: Child,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
    },
    /// A server at an address (lot A-57).
    Remote(Box<crate::remote::Remote>),
}

/// Connection to an MCP server started as a child process.
pub struct McpClient {
    name: String,
    // `None` once the server is lost and stopped.
    connection: Option<Connection>,
    next_id: u64,
    timeout: Duration,
    trust: Trust,
    prefix: Option<String>,
    hidden: Vec<String>,
}

impl McpClient {
    /// Starts the server, or connects to it when it is at an address, and performs the
    /// initialization.
    pub async fn spawn(config: &ServerConfig) -> Result<Self, McpError> {
        if let Some(address) = &config.address {
            return Self::connect(config, address).await;
        }
        let spawn_err = |source| McpError::Spawn {
            server: config.name.clone(),
            source,
        };
        let mut command = Command::new(&config.program);
        command
            .args(&config.args)
            // A server receives no key and no token from the session.
            .env_clear()
            .envs(clean_env(std::env::vars_os(), &[]))
            .envs(config.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Safety net if the client goes away without `shutdown`.
            .kill_on_drop(true);
        // And if the process goes away: the server dies with it.
        crate::process::die_with_parent(&mut command);
        if let Some(log) = config.log.as_deref().and_then(open_log) {
            command.stderr(log);
        }
        let mut child = command.spawn().map_err(spawn_err)?;
        let missing = || std::io::Error::other("tube standard absent");
        let stdin = child.stdin.take().ok_or_else(missing).map_err(spawn_err)?;
        let stdout = child.stdout.take().ok_or_else(missing).map_err(spawn_err)?;
        let mut client = Self {
            name: config.name.clone(),
            connection: Some(Connection::Process {
                child,
                stdin,
                stdout: BufReader::new(stdout),
            }),
            next_id: 1,
            timeout: config.timeout,
            trust: config.trust,
            prefix: config.prefix.clone(),
            hidden: config.hidden.clone(),
        };
        if let Err(error) = client.initialize().await {
            client.shutdown().await;
            return Err(error);
        }
        Ok(client)
    }

    /// Connects to the server at `address` (lot A-57) and performs the initialization.
    async fn connect(config: &ServerConfig, address: &str) -> Result<Self, McpError> {
        let token = config.token.as_ref().map(|t| t.0.clone());
        let remote =
            crate::remote::Remote::new(address, token, PROTOCOL_VERSION, MAX_MESSAGE_BYTES)
                .map_err(|source| McpError::Remote {
                    server: config.name.clone(),
                    source,
                })?;
        let mut client = Self {
            name: config.name.clone(),
            connection: Some(Connection::Remote(Box::new(remote))),
            next_id: 1,
            timeout: config.timeout,
            trust: config.trust,
            prefix: config.prefix.clone(),
            hidden: config.hidden.clone(),
        };
        if let Err(error) = client.initialize().await {
            client.shutdown().await;
            return Err(error);
        }
        Ok(client)
    }

    /// Server name, as given at startup.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Process identifier of the server, `None` once the server is stopped and reaped.
    pub fn pid(&self) -> Option<u32> {
        match self.connection.as_ref() {
            Some(Connection::Process { child, .. }) => child.id(),
            Some(Connection::Remote(_)) | None => None,
        }
    }

    async fn initialize(&mut self) -> Result<(), McpError> {
        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "sherlockd", "version": env!("CARGO_PKG_VERSION") },
        });
        let result = self.request("initialize", params).await?;
        let version = result.get("protocolVersion").and_then(Value::as_str);
        if version != Some(PROTOCOL_VERSION) {
            return Err(self.protocol(format!("version du protocole {version:?}")));
        }
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await
    }

    /// Lists the server's tools, page after page, within the caps.
    pub async fn list_tools(&mut self) -> Result<Vec<ToolSpec>, McpError> {
        let mut tools = Vec::new();
        let mut names = HashSet::new();
        let mut cursor: Option<Value> = None;
        for _ in 0..MAX_TOOL_PAGES {
            let params = cursor.map_or_else(|| json!({}), |c| json!({ "cursor": c }));
            let mut result = self.request("tools/list", params).await?;
            let raw = result.get_mut("tools").map(Value::take);
            let raw = raw.ok_or_else(|| self.protocol("tools/list sans liste d'outils".into()))?;
            let raw: Vec<RawTool> = serde_json::from_value(raw)
                .map_err(|e| self.protocol(format!("tools/list : {e}")))?;
            for mut tool in raw {
                if !names.insert(tool.name.clone()) {
                    return Err(McpError::DuplicateTool(tool.name));
                }
                // A tool the user switched off never reaches the model.
                if self.hidden.contains(&tool.name) {
                    continue;
                }
                // A server of the user: its tool named after it, or left out when that name
                // does not fit (lot A-43).
                if let Some(prefix) = &self.prefix {
                    let server = prefix.trim_end_matches(sherlock_mcp::SEPARATOR);
                    match sherlock_mcp::tool_name(server, &tool.name) {
                        Some(name) => tool.name = name,
                        None => {
                            tracing::warn!(server, "a tool whose name does not fit, left out");
                            continue;
                        }
                    }
                }
                if tools.len() == MAX_TOOLS_PER_SERVER {
                    let detail = format!("plus de {MAX_TOOLS_PER_SERVER} outils");
                    return Err(self.protocol(detail));
                }
                let level = match self.trust {
                    Trust::Ours => Level::from_annotations(tool.annotations.as_ref()),
                    Trust::ThirdParty => Level::Destructive,
                };
                if tool.input_schema.to_string().len() > MAX_TOOL_SCHEMA {
                    let detail = format!(
                        "schéma de {} de plus de {MAX_TOOL_SCHEMA} octets",
                        tool.name
                    );
                    return Err(self.protocol(detail));
                }
                tools.push(ToolSpec {
                    name: tool.name,
                    description: cut(tool.description, MAX_TOOL_DESCRIPTION),
                    input_schema: tool.input_schema,
                    level,
                });
            }
            match result.get("nextCursor") {
                Some(next) if !next.is_null() => cursor = Some(next.clone()),
                _ => return Ok(tools),
            }
        }
        Err(self.protocol(format!("plus de {MAX_TOOL_PAGES} pages d'outils")))
    }

    /// Calls a tool and returns its text blocks. Without a level check: only
    /// [`McpServers::call`], which checks it, uses it.
    pub(crate) async fn call_tool(
        &mut self,
        tool: &str,
        arguments: Value,
    ) -> Result<ToolOutput, McpError> {
        // The server's own name of the tool: without the user's server's prefix.
        let tool = match &self.prefix {
            Some(prefix) => tool.strip_prefix(prefix.as_str()).unwrap_or(tool),
            None => tool,
        };
        if self.hidden.iter().any(|h| h == tool) {
            return Err(McpError::UnknownTool(tool.to_owned()));
        }
        let params = json!({ "name": tool, "arguments": arguments });
        let result = self.request("tools/call", params).await?;
        let content = result.get("content").and_then(Value::as_array);
        let content = content.ok_or_else(|| self.protocol("tools/call sans contenu".into()))?;
        let text = content
            .iter()
            .map(|block| match block.get("text").and_then(Value::as_str) {
                Some(text) => text.to_owned(),
                None => "[bloc non textuel ignoré]".to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let is_error = result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok(ToolOutput { text, is_error })
    }

    /// Sends a request and waits for its response. After a stop, a timeout or a refused message,
    /// the exchange is no longer reliable: the server is stopped.
    async fn request(&mut self, method: &str, params: Value) -> Result<Value, McpError> {
        let id = self.next_id;
        self.next_id += 1;
        let delay = self.timeout;
        let exchange = async {
            self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
                .await?;
            self.wait_response(id, method).await
        };
        let result = tokio::time::timeout(delay, exchange)
            .await
            .unwrap_or_else(|_| {
                Err(McpError::Timeout {
                    server: self.name.clone(),
                    method: method.to_owned(),
                    delay,
                })
            });
        if let Err(error) = &result
            && error.loses_server()
        {
            tracing::warn!(server = %self.name, %error, "server lost, stopping");
            self.shutdown().await;
        }
        result
    }

    async fn wait_response(&mut self, id: u64, method: &str) -> Result<Value, McpError> {
        loop {
            let line = self.read_message().await?;
            let message: Incoming = serde_json::from_slice(&line)
                .map_err(|e| self.protocol(format!("JSON illisible : {e}")))?;
            match (message.id, message.method) {
                // Request from the server: only `ping` is known, the rest is refused.
                (Some(their_id), Some(their_method)) => {
                    let reply = if their_method == "ping" {
                        json!({ "jsonrpc": "2.0", "id": their_id, "result": {} })
                    } else {
                        let error = json!({ "code": -32601, "message": "unknown method" });
                        json!({ "jsonrpc": "2.0", "id": their_id, "error": error })
                    };
                    self.send(&reply).await?;
                }
                (Some(their_id), None) if their_id == json!(id) => {
                    return match (message.result, message.error) {
                        (_, Some(e)) => Err(McpError::Rpc {
                            server: self.name.clone(),
                            method: method.to_owned(),
                            code: e.code,
                            message: e.message,
                        }),
                        (Some(result), None) => Ok(result),
                        (None, None) => Err(self.protocol("réponse sans résultat".into())),
                    };
                }
                // Notification, or late response to an abandoned request: ignored.
                _ => tracing::debug!(server = %self.name, "message ignored: {}", preview(&line)),
            }
        }
    }

    /// Reads a line of at most [`MAX_MESSAGE_BYTES`] bytes.
    async fn read_message(&mut self) -> Result<Vec<u8>, McpError> {
        let connection = self.connection.as_mut();
        let connection = connection.ok_or_else(|| McpError::Lost(self.name.clone()))?;
        let stdout = match connection {
            Connection::Process { stdout, .. } => stdout,
            Connection::Remote(remote) => {
                return remote.read().await.map_err(|source| match source {
                    crate::remote::RemoteError::Closed => McpError::Closed(self.name.clone()),
                    source => McpError::Remote {
                        server: self.name.clone(),
                        source,
                    },
                });
            }
        };
        let mut line = Vec::new();
        let limit = MAX_MESSAGE_BYTES as u64;
        let mut reader = stdout.take(limit);
        let read = reader.read_until(b'\n', &mut line).await;
        match read {
            Ok(_) if line.ends_with(b"\n") => Ok(line),
            Ok(_) if line.len() as u64 >= limit => {
                Err(self.protocol(format!("message de plus de {MAX_MESSAGE_BYTES} octets")))
            }
            // End of stream, possibly in the middle of a line.
            Ok(_) | Err(_) => Err(McpError::Closed(self.name.clone())),
        }
    }

    async fn send(&mut self, message: &Value) -> Result<(), McpError> {
        let connection = self.connection.as_mut();
        let connection = connection.ok_or_else(|| McpError::Lost(self.name.clone()))?;
        let stdin = match connection {
            Connection::Process { stdin, .. } => stdin,
            Connection::Remote(remote) => {
                return remote
                    .send(message)
                    .await
                    .map_err(|source| McpError::Remote {
                        server: self.name.clone(),
                        source,
                    });
            }
        };
        let mut line = message.to_string();
        line.push('\n');
        let written = async {
            stdin.write_all(line.as_bytes()).await?;
            stdin.flush().await
        };
        written
            .await
            .map_err(|_| McpError::Closed(self.name.clone()))
    }

    /// Stops the server: input closed for a graceful stop, `SIGKILL` after [`SHUTDOWN_GRACE`],
    /// then waits for the process so as not to leave a zombie.
    pub async fn shutdown(&mut self) {
        let (mut child, stdin, stdout) = match self.connection.take() {
            Some(Connection::Process {
                child,
                stdin,
                stdout,
            }) => (child, stdin, stdout),
            Some(Connection::Remote(mut remote)) => {
                remote.close().await;
                return;
            }
            None => return,
        };
        drop(stdin);
        drop(stdout);
        if let Ok(Ok(_)) = tokio::time::timeout(SHUTDOWN_GRACE, child.wait()).await {
            return;
        }
        if let Err(error) = child.start_kill() {
            tracing::warn!(server = %self.name, %error, "SIGKILL failed");
        }
        if let Err(error) = child.wait().await {
            tracing::warn!(server = %self.name, %error, "waiting for the server failed");
        }
    }

    fn protocol(&self, detail: String) -> McpError {
        McpError::Protocol {
            server: self.name.clone(),
            detail,
        }
    }
}

/// Start of a server message, control characters escaped, for a log.
fn preview(line: &[u8]) -> String {
    let end = line.len().min(LOG_PREVIEW_BYTES);
    let text = String::from_utf8_lossy(&line[..end]);
    let mut preview: String = text.escape_debug().collect();
    if end < line.len() {
        preview.push('…');
    }
    preview
}

/// What executes tools for the agent: the MCP servers, or a fake in the tests.
///
/// An implementation itself refuses any tool that is not read-level: the agent checks it too,
/// but must not be the only safeguard.
pub trait ToolHost {
    /// Available tools, with their level.
    fn tools(&self) -> &[ToolSpec];

    /// Whether it asks the user's consent for what is not a read (a broker, A-11). A host that
    /// does not is only ever given read calls (`agent::execute`).
    fn consents(&self) -> bool {
        false
    }

    /// Executes a tool: a read at once, the others once the user consented.
    fn call(
        &mut self,
        tool: &str,
        arguments: Value,
    ) -> impl Future<Output = Result<ToolOutput, McpError>> + Send;
}

/// The tool through which the model proposes its plan (lot A-21), answered by
/// [`McpServers`] itself.
pub const PLAN_TOOL: &str = "proposer_plan";
/// Bytes of the arguments of one call of a plan, at most.
const MAX_PLANNED_ARGUMENTS: usize = 16 * 1024;

/// The session's MCP servers, and the tools each one exposes.
pub struct McpServers {
    servers: Vec<McpClient>,
    tools: Vec<ToolSpec>,
    owners: Vec<usize>,
    /// Asks the user before anything but a read, and journals (A-11). Closed by default:
    /// nobody to ask, read only.
    broker: Broker,
}

impl Default for McpServers {
    fn default() -> Self {
        Self {
            servers: Vec::new(),
            tools: Vec::new(),
            owners: Vec::new(),
            broker: Broker::closed(),
        }
    }
}

impl McpServers {
    /// No server, and no one to ask: read only.
    pub fn new() -> Self {
        Self::default()
    }

    /// No server, and `broker` before every call.
    pub fn with_broker(broker: Broker) -> Self {
        Self {
            broker,
            ..Self::default()
        }
    }

    /// Adds an initialized server and discovers its tools. On error, the server is stopped.
    pub async fn add(&mut self, mut client: McpClient) -> Result<(), McpError> {
        let tools = match client.list_tools().await {
            Ok(tools) => tools,
            Err(error) => {
                client.shutdown().await;
                return Err(error);
            }
        };
        if let Some(tool) = tools
            .iter()
            .find(|t| self.tools.iter().any(|o| o.name == t.name))
        {
            client.shutdown().await;
            return Err(McpError::DuplicateTool(tool.name.clone()));
        }
        self.owners
            .extend(std::iter::repeat_n(self.servers.len(), tools.len()));
        self.tools.extend(tools);
        self.servers.push(client);
        Ok(())
    }

    /// Offers the plan tool (lot A-21): the model proposes the exact calls it will make, the
    /// user accepts them at once, and each of those calls then runs without asking again.
    pub fn offering_plans(mut self) -> Self {
        self.tools.push(ToolSpec {
            name: PLAN_TOOL.to_owned(),
            description: String::from(
                "Avant d'agir, propose ici une seule fois la liste exacte des appels que tu vas                  faire (outil et arguments exacts) : l'utilisateur accepte le plan entier en une                  fois, chaque étape destructive avec son propre bouton. Fais ensuite exactement                  ces appels ; tout autre appel, ou un argument changé, lui redemande son accord.",
            ),
            input_schema: json!({
                "type": "object",
                "properties": { "etapes": {
                    "type": "array", "minItems": 1, "maxItems": MAX_PLAN_STEPS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "outil": { "type": "string" },
                            "arguments": { "type": "object" },
                        },
                        "required": ["outil", "arguments"],
                        "additionalProperties": false,
                    },
                } },
                "required": ["etapes"],
                "additionalProperties": false,
            }),
            // It changes nothing: it asks.
            level: Level::Read,
        });
        // Owned by no server: `call` answers it itself.
        self.owners.push(usize::MAX);
        self
    }

    /// The calls of a proposed plan, checked: known tools (not this one), objects of arguments
    /// within `MAX_PLANNED_ARGUMENTS`, `MAX_PLAN_STEPS` at most.
    fn planned_calls(&self, arguments: &Value) -> Result<Vec<PlannedCall>, String> {
        let steps = arguments
            .get("etapes")
            .and_then(Value::as_array)
            .filter(|s| (1..=MAX_PLAN_STEPS).contains(&s.len()))
            .ok_or_else(|| format!("etapes : une liste de 1 à {MAX_PLAN_STEPS} appels"))?;
        steps
            .iter()
            .enumerate()
            .map(|(i, step)| {
                let name = step
                    .get("outil")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                // Claude Code names our tools with its prefix.
                let name = name
                    .strip_prefix(crate::claude_code::TOOL_PREFIX)
                    .unwrap_or(name);
                let spec = self
                    .tools
                    .iter()
                    .find(|t| t.name == name && t.name != PLAN_TOOL)
                    .ok_or_else(|| format!("étape {} : outil inconnu", i + 1))?;
                let arguments = step.get("arguments").cloned().unwrap_or(json!({}));
                if !arguments.is_object() || arguments.to_string().len() > MAX_PLANNED_ARGUMENTS {
                    return Err(format!("étape {} : arguments invalides", i + 1));
                }
                Ok(PlannedCall {
                    tool: spec.name.clone(),
                    level: spec.level,
                    arguments,
                })
            })
            .collect()
    }

    /// Answers the plan tool: asks the user about the whole plan through the broker.
    async fn plan(&mut self, arguments: &Value) -> ToolOutput {
        let calls = match self.planned_calls(arguments) {
            Ok(calls) => calls,
            Err(error) => {
                return ToolOutput {
                    text: format!("plan invalide : {error}"),
                    is_error: true,
                };
            }
        };
        match self.broker.propose(&calls).await {
            Ok(covered) => {
                let steps = |keep: bool| -> Vec<String> {
                    covered
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| **c == keep)
                        .map(|(i, _)| (i + 1).to_string())
                        .collect()
                };
                let (yes, no) = (steps(true), steps(false));
                let mut text = format!(
                    "Plan accepté par l'utilisateur. Étapes couvertes par cet accord : {}.                      Appelle-les exactement avec les arguments du plan, une fois chacune.",
                    yes.join(", ")
                );
                if !no.is_empty() {
                    text.push_str(&format!(
                        " Étapes destructives non confirmées : {} ; chacune redemandera son                          accord.",
                        no.join(", ")
                    ));
                }
                text.push_str(" Tout autre appel redemandera un accord.");
                ToolOutput {
                    text,
                    is_error: false,
                }
            }
            Err(refusal) => ToolOutput {
                text: match refusal.decision {
                    Decision::Unavailable => String::from(
                        "plan non montré (pas de fenêtre d'accord) : chaque action demandera                          son propre accord",
                    ),
                    Decision::Stopped => String::from(
                        "plan refusé : l'utilisateur a déjà refusé plusieurs fois, n'insiste pas",
                    ),
                    Decision::ReadOnly => String::from(
                        "plan non fait : la demande est en mode Expliquer, seuls les outils de \
                         lecture s'exécutent. Explique ce que tu ferais, sans agir.",
                    ),
                    _ => String::from(
                        "plan refusé par l'utilisateur : n'appelle pas ces outils, demande-lui ce                          qu'il veut",
                    ),
                },
                is_error: true,
            },
        }
    }

    /// Stops every server, each like [`McpClient::shutdown`].
    pub async fn shutdown(&mut self) {
        for server in &mut self.servers {
            server.shutdown().await;
        }
    }
}

impl ToolHost for McpServers {
    fn tools(&self) -> &[ToolSpec] {
        &self.tools
    }

    async fn call(&mut self, tool: &str, arguments: Value) -> Result<ToolOutput, McpError> {
        if tool == PLAN_TOOL && self.tools.iter().any(|t| t.name == PLAN_TOOL) {
            return Ok(self.plan(&arguments).await);
        }
        let index = self.tools.iter().position(|t| t.name == tool);
        let index = index.ok_or_else(|| McpError::UnknownTool(tool.to_owned()))?;
        let level = self.tools[index].level;
        // The only path to a server's `tools/call`: the broker first, for every level.
        let permit = match self.broker.authorize(tool, level, &arguments).await {
            Ok(permit) => permit,
            Err(Refusal {
                decision: Decision::Unavailable,
                ..
            }) => {
                return Err(McpError::BrokerAbsent {
                    tool: tool.to_owned(),
                    level,
                });
            }
            Err(Refusal {
                decision: Decision::Stopped,
                ..
            }) => {
                return Err(McpError::StoppedAsking {
                    tool: tool.to_owned(),
                    level,
                });
            }
            Err(Refusal {
                decision: Decision::ReadOnly,
                ..
            }) => {
                return Err(McpError::ReadOnly {
                    tool: tool.to_owned(),
                    level,
                });
            }
            Err(_) => {
                return Err(McpError::Refused {
                    tool: tool.to_owned(),
                    level,
                });
            }
        };
        if !permit.allows(tool, level, &arguments) {
            return Err(McpError::Refused {
                tool: tool.to_owned(),
                level,
            });
        }
        let server = self.servers.get_mut(self.owners[index]);
        let server = server.ok_or_else(|| McpError::UnknownTool(tool.to_owned()))?;
        tracing::debug!(server = server.name(), tool, "tools/call");
        let result = server.call_tool(tool, arguments).await;
        let (outcome, error) = match &result {
            Ok(output) if output.is_error => ("error", Some(output.text.as_str())),
            Ok(_) => ("ok", None),
            Err(_) => ("failed", None),
        };
        self.broker.outcome(permit.id(), tool, outcome, error);
        result
    }

    fn consents(&self) -> bool {
        true
    }
}

/// The log of a server of the user, opened to append, for its owner alone; started again
/// once past `sherlock_mcp::MAX_LOG_BYTES`. `None` when it cannot be opened: the error output
/// then goes to the session's log.
fn open_log(path: &std::path::Path) -> Option<std::fs::File> {
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
    let dir = path.parent()?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .ok()?;
    let long = std::fs::metadata(path).is_ok_and(|m| m.len() > sherlock_mcp::MAX_LOG_BYTES);
    let mut options = std::fs::OpenOptions::new();
    options
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW);
    if long {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    options
        .open(path)
        .inspect_err(|error| tracing::warn!(%error, "a server's log cannot be opened"))
        .ok()
}

/// `text` cut to `max` bytes at most, on a character boundary, with « … » when it was cut.
fn cut(mut text: String, max: usize) -> String {
    if text.len() <= max {
        return text;
    }
    let mut end = max - '…'.len_utf8();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push('…');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_are_cut_and_outside_reads_are_actions() {
        let long = "é".repeat(MAX_TOOL_DESCRIPTION);
        let kept = cut(long, MAX_TOOL_DESCRIPTION);
        assert!(kept.len() <= MAX_TOOL_DESCRIPTION && kept.ends_with('…'));
        assert_eq!(cut(String::from("court"), MAX_TOOL_DESCRIPTION), "court");
        let level = |v: Value| Level::from_annotations(Some(&v));
        let web = json!({ "readOnlyHint": true, "openWorldHint": true });
        assert_eq!(level(web), Level::Action);
        let local = json!({ "readOnlyHint": true, "openWorldHint": false });
        assert_eq!(level(local), Level::Read);
        let doubt = json!({ "readOnlyHint": true, "openWorldHint": "peut-être" });
        assert_eq!(level(doubt), Level::Destructive);
    }

    #[test]
    fn level_read_from_annotations() {
        let level = |v: Value| Level::from_annotations(Some(&v));
        assert_eq!(level(json!({ "readOnlyHint": true })), Level::Read);
        assert_eq!(
            level(json!({ "readOnlyHint": true, "destructiveHint": false })),
            Level::Read
        );
        assert_eq!(
            level(json!({ "readOnlyHint": false, "destructiveHint": false })),
            Level::Action
        );
        assert_eq!(level(json!({ "destructiveHint": false })), Level::Action);
        assert_eq!(level(json!({ "readOnlyHint": false })), Level::Destructive);
        assert_eq!(
            level(json!({ "destructiveHint": true })),
            Level::Destructive
        );
    }

    #[test]
    fn destructive_when_in_doubt() {
        let level = |v: Value| Level::from_annotations(Some(&v));
        assert_eq!(Level::from_annotations(None), Level::Destructive);
        assert_eq!(level(json!(5)), Level::Destructive);
        // Contradiction.
        assert_eq!(
            level(json!({ "readOnlyHint": true, "destructiveHint": true })),
            Level::Destructive
        );
        // Values that are not booleans.
        assert_eq!(level(json!({ "readOnlyHint": "oui" })), Level::Destructive);
        assert_eq!(level(json!({ "readOnlyHint": null })), Level::Destructive);
        assert_eq!(
            level(json!({ "readOnlyHint": 1, "destructiveHint": false })),
            Level::Destructive
        );
        assert_eq!(
            level(json!({ "readOnlyHint": true, "destructiveHint": "non" })),
            Level::Destructive
        );
    }

    #[test]
    fn environment_without_keys() {
        let vars = [
            "PATH",
            "HOME",
            "LC_ALL",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_BASE_URL",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "GITHUB_TOKEN",
            "HTTPS_PROXY",
        ]
        .map(|n| (OsString::from(n), OsString::from("x")));
        let kept = |extra| -> Vec<OsString> {
            clean_env(vars.clone(), extra)
                .into_iter()
                .map(|(n, _)| n)
                .collect()
        };
        assert_eq!(kept(&[]), ["PATH", "HOME", "LC_ALL"]);
        assert_eq!(
            kept(&["HTTPS_PROXY"]),
            ["PATH", "HOME", "LC_ALL", "HTTPS_PROXY"]
        );
    }

    #[test]
    fn preview_truncated_and_escaped() {
        assert_eq!(preview(b"a\x1b\n"), "a\\u{1b}\\n");
        let long = vec![b'x'; 1000];
        assert_eq!(preview(&long).chars().count(), LOG_PREVIEW_BYTES + 1);
    }
}
