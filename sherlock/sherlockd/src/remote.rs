//! MCP over HTTP (lot A-57): a server of the user at an address, as Claude Desktop, Claude
//! Code and Cursor speak to one.
//!
//! Streamable HTTP first (MCP 2025-06-18): each message is POSTed to the address; the answer
//! comes as one JSON message, or as an event stream (`text/event-stream`) that ends with it,
//! the server's own requests (`ping`) before. The session the server gives at `initialize`
//! (`Mcp-Session-Id`) goes with every message after, and is closed by a `DELETE`. A server that
//! refuses the POST of `initialize` (400, 404, 405) is an older one (MCP 2024-11-05, HTTP with
//! SSE): the address is opened with a GET, its first event names where to POST, and every
//! answer comes on that stream.
//!
//! What goes out and what comes in is bounded and checked, as for a program on its standard
//! input and output (`mcp`):
//! - the address is `https://`, or `http://` to this computer (`sherlock_mcp::check_address`);
//! - TLS is rustls, on aws-lc-rs and its post-quantum key exchange, the certificates checked against the system's
//!   roots (the platform's check, as reqwest's, reads `/etc/ssl/certs` on Linux): the roots that
//!   `ca-certificates` keeps up to date, and those the owner added, without rebuilding
//!   sherlockd, where `webpki-roots` would freeze Mozilla's list in the binary;
//! - no redirect is followed: the token goes to the address the user gave, and only there;
//! - the older transport's address to POST to must be on the same origin as the server's;
//! - every message read is `MAX_MESSAGE_BYTES` at most, an event stream's lines too;
//! - the token (`Authorization: Bearer`, from the keyring) is marked sensitive and never
//!   written in a log nor in an error.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, Response, StatusCode, Url};
use serde_json::Value;

/// The header of the session a server gives at `initialize`.
pub const SESSION: &str = "mcp-session-id";
/// The header of the protocol's version, on every message after `initialize`.
pub const VERSION: &str = "mcp-protocol-version";
/// The longest session identifier kept: past it, the server is refused.
pub const MAX_SESSION: usize = 256;
/// Time to connect, TLS included; a request's whole time is the client's (`McpClient`).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Time left to the `DELETE` of a session when the server is stopped.
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

/// Why a server at an address cannot be spoken to. The messages are in French, as
/// `McpError`'s: they reach the model and Control Room.
#[derive(Debug, thiserror::Error)]
pub enum RemoteError {
    #[error("adresse refusée : ni https, ni sur cet ordinateur")]
    Address,
    #[error("TLS impossible : {0}")]
    Tls(String),
    #[error("{0}")]
    Network(String),
    #[error("accès refusé (HTTP {0}) : jeton absent, expiré ou refusé")]
    Unauthorized(u16),
    #[error("le serveur répond HTTP {0}")]
    Status(u16),
    #[error("le serveur a fermé la session")]
    SessionLost,
    #[error("message de plus de {0} octets")]
    TooLong(usize),
    #[error("réponse de type {0}, ni JSON ni flux d'événements")]
    ContentType(String),
    #[error("le serveur n'envoie plus rien")]
    Closed,
    #[error("ancien transport HTTP + SSE : {0}")]
    Legacy(String),
}

impl RemoteError {
    fn network(error: reqwest::Error) -> Self {
        // Without the address: it is in the server's name already, and the error says enough.
        let error = error.without_url();
        let mut said = error.to_string();
        let mut source = std::error::Error::source(&error);
        while let Some(cause) = source {
            said = format!("{said} : {cause}");
            source = cause.source();
        }
        Self::Network(said)
    }
}

/// The HTTP client of the servers at an address: rustls on aws-lc-rs, the system's roots, no
/// redirect.
pub fn client() -> Result<Client, RemoteError> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let roots = rustls_platform_verifier::Verifier::new(provider.clone())
        .map_err(|e| RemoteError::Tls(e.to_string()))?;
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| RemoteError::Tls(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(roots))
        .with_no_client_auth();
    Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .user_agent(concat!("sherlockd/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(RemoteError::network)
}

/// A server at an address, as `McpClient` speaks to it: messages sent, messages read.
pub struct Remote {
    client: Client,
    /// The server's address.
    url: Url,
    /// Where messages are POSTed: the address, or the older transport's endpoint.
    post: Url,
    token: Option<String>,
    session: Option<String>,
    /// The protocol's version, sent with every message after `initialize`.
    version: String,
    limit: usize,
    /// Messages received and not read yet.
    inbox: VecDeque<Vec<u8>>,
    /// The event streams answering POSTs, read in their order.
    answers: VecDeque<Events>,
    /// The older transport's stream, every answer on it.
    legacy: Option<Events>,
}

impl Remote {
    /// The server at `url`, spoken to with `token` if there is one, in the protocol's
    /// `version` (the one `initialize` asks); nothing is sent yet. `limit` bounds every message
    /// read.
    pub fn new(
        url: &str,
        token: Option<String>,
        version: &str,
        limit: usize,
    ) -> Result<Self, RemoteError> {
        sherlock_mcp::check_address(url).map_err(|_| RemoteError::Address)?;
        let url = Url::parse(url).map_err(|_| RemoteError::Address)?;
        // Checked again as the client reads it: what it connects to must be what was checked.
        if !safe(&url) {
            return Err(RemoteError::Address);
        }
        Ok(Self {
            client: client()?,
            post: url.clone(),
            url,
            token: token.filter(|t| sherlock_mcp::token::valid(t)),
            session: None,
            version: version.to_owned(),
            limit,
            inbox: VecDeque::new(),
            answers: VecDeque::new(),
            legacy: None,
        })
    }

    /// Whether the server speaks the older transport (HTTP with SSE).
    pub fn legacy(&self) -> bool {
        self.legacy.is_some()
    }

    /// Sends `message`; what the server answers is read by `read`.
    pub async fn send(&mut self, message: &Value) -> Result<(), RemoteError> {
        let initialize = message.get("method").and_then(Value::as_str) == Some("initialize");
        let response = self.post(message, initialize).await?;
        let refused = matches!(response.status().as_u16(), 400 | 404 | 405);
        if initialize && refused && self.legacy.is_none() && self.session.is_none() {
            // An older server: HTTP with SSE, its answers on a stream of its own.
            // Without its address: a key may sit in its query.
            tracing::info!("an MCP server over HTTP with SSE");
            self.open_legacy().await?;
            let response = self.post(message, initialize).await?;
            return self.received(response, false).await;
        }
        self.received(response, initialize).await
    }

    /// The next message from the server: received already, or on a stream.
    pub async fn read(&mut self) -> Result<Vec<u8>, RemoteError> {
        loop {
            if let Some(message) = self.inbox.pop_front() {
                return Ok(message);
            }
            if let Some(stream) = self.answers.front_mut() {
                match stream.next().await? {
                    Some((event, data)) if event == "message" => return Ok(data),
                    Some(_) => continue,
                    None => {
                        self.answers.pop_front();
                        continue;
                    }
                }
            }
            let Some(stream) = self.legacy.as_mut() else {
                return Err(RemoteError::Closed);
            };
            match stream.next().await? {
                Some((event, data)) if event == "message" => return Ok(data),
                Some(_) => continue,
                None => return Err(RemoteError::Closed),
            }
        }
    }

    /// Ends the session, if the server gave one: a `DELETE`, its answer not awaited long.
    pub async fn close(&mut self) {
        self.answers.clear();
        self.legacy = None;
        let Some(session) = self.session.take() else {
            return;
        };
        let mut request = self
            .client
            .delete(self.url.clone())
            .header(SESSION, session)
            .header(VERSION, &self.version);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let _ = tokio::time::timeout(CLOSE_TIMEOUT, request.send()).await;
    }

    async fn post(&self, message: &Value, initialize: bool) -> Result<Response, RemoteError> {
        let mut request = self
            .client
            .post(self.post.clone())
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json, text/event-stream")
            .body(message.to_string());
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        if let Some(session) = &self.session {
            request = request.header(SESSION, session);
        }
        if !initialize {
            request = request.header(VERSION, &self.version);
        }
        request.send().await.map_err(RemoteError::network)
    }

    /// What the server answered a POST: nothing yet (202), a message, or a stream of them.
    async fn received(&mut self, response: Response, initialize: bool) -> Result<(), RemoteError> {
        let status = response.status();
        match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(RemoteError::Unauthorized(status.as_u16()));
            }
            StatusCode::NOT_FOUND if self.session.is_some() => {
                return Err(RemoteError::SessionLost);
            }
            _ if !status.is_success() => return Err(RemoteError::Status(status.as_u16())),
            _ => {}
        }
        if initialize && let Some(session) = response.headers().get(SESSION) {
            let session = session
                .to_str()
                .ok()
                .filter(|s| !s.is_empty() && s.len() <= MAX_SESSION)
                .filter(|s| s.bytes().all(|b| b.is_ascii_graphic()))
                .ok_or(RemoteError::SessionLost)?;
            self.session = Some(session.to_owned());
        }
        // The older transport answers on its own stream.
        if self.legacy.is_some() || status == StatusCode::ACCEPTED {
            return Ok(());
        }
        let kind = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if kind.starts_with("text/event-stream") {
            self.answers.push_back(Events::new(response, self.limit));
            return Ok(());
        }
        let body = body(response, self.limit).await?;
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        if !kind.starts_with("application/json") {
            return Err(RemoteError::ContentType(kind));
        }
        // One message, or a batch of them.
        match serde_json::from_slice::<Value>(&body) {
            Ok(Value::Array(messages)) => self
                .inbox
                .extend(messages.iter().map(|m| m.to_string().into_bytes())),
            _ => self.inbox.push_back(body),
        }
        Ok(())
    }

    /// The older transport: the address opened by a GET, whose first event `endpoint` says
    /// where to POST, on the same origin.
    async fn open_legacy(&mut self) -> Result<(), RemoteError> {
        let mut request = self
            .client
            .get(self.url.clone())
            .header(ACCEPT, "text/event-stream");
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.map_err(RemoteError::network)?;
        let status = response.status();
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return Err(RemoteError::Unauthorized(status.as_u16()));
        }
        if !status.is_success() {
            return Err(RemoteError::Status(status.as_u16()));
        }
        let mut events = Events::new(response, self.limit);
        let endpoint = loop {
            match events.next().await? {
                Some((event, data)) if event == "endpoint" => break data,
                Some(_) => continue,
                None => return Err(RemoteError::Legacy("pas d'adresse d'envoi".into())),
            }
        };
        let endpoint = String::from_utf8(endpoint)
            .map_err(|_| RemoteError::Legacy("adresse d'envoi illisible".into()))?;
        let post = self
            .url
            .join(endpoint.trim())
            .map_err(|_| RemoteError::Legacy("adresse d'envoi illisible".into()))?;
        if post.origin() != self.url.origin() {
            return Err(RemoteError::Legacy(
                "adresse d'envoi sur un autre serveur".into(),
            ));
        }
        self.post = post;
        self.legacy = Some(events);
        Ok(())
    }
}

/// Whether the parsed `url` is `https`, or `http` to this computer, without a user.
fn safe(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let here = host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    let scheme = url.scheme() == "https" || (url.scheme() == "http" && here);
    scheme && !host.is_empty() && url.username().is_empty() && url.password().is_none()
}

/// A response's body, `limit` bytes at most.
async fn body(mut response: Response, limit: usize) -> Result<Vec<u8>, RemoteError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(RemoteError::network)? {
        if body.len() + chunk.len() > limit {
            return Err(RemoteError::TooLong(limit));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// A stream of server-sent events, read as they come: each event's name and data.
struct Events {
    response: Response,
    /// What came and is not a whole line yet.
    buffer: Vec<u8>,
    event: String,
    data: Vec<u8>,
    limit: usize,
}

impl Events {
    fn new(response: Response, limit: usize) -> Self {
        Self {
            response,
            buffer: Vec::new(),
            event: String::new(),
            data: Vec::new(),
            limit,
        }
    }

    /// The next event (`message` when it has no name), none at the stream's end.
    async fn next(&mut self) -> Result<Option<(String, Vec<u8>)>, RemoteError> {
        loop {
            while let Some(end) = self.buffer.iter().position(|b| *b == b'\n') {
                let mut line: Vec<u8> = self.buffer.drain(..=end).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if let Some(event) = self.line(&line)? {
                    return Ok(Some(event));
                }
            }
            if self.buffer.len() > self.limit {
                return Err(RemoteError::TooLong(self.limit));
            }
            match self.response.chunk().await {
                Ok(Some(chunk)) => self.buffer.extend_from_slice(&chunk),
                Ok(None) => return Ok(None),
                Err(error) => return Err(RemoteError::network(error)),
            }
        }
    }

    /// One line of the stream; an event when it ends one.
    fn line(&mut self, line: &[u8]) -> Result<Option<(String, Vec<u8>)>, RemoteError> {
        if line.is_empty() {
            if self.data.is_empty() {
                self.event.clear();
                return Ok(None);
            }
            let mut data = std::mem::take(&mut self.data);
            data.pop();
            let event = match std::mem::take(&mut self.event) {
                event if event.is_empty() => String::from("message"),
                event => event,
            };
            return Ok(Some((event, data)));
        }
        // A comment: what keeps the stream open.
        if line.first() == Some(&b':') {
            return Ok(None);
        }
        let (field, value) = match line.iter().position(|b| *b == b':') {
            Some(at) => {
                let value = &line[at + 1..];
                (&line[..at], value.strip_prefix(b" ").unwrap_or(value))
            }
            None => (line, &[][..]),
        };
        match field {
            b"event" => self.event = String::from_utf8_lossy(value).into_owned(),
            b"data" => {
                if self.data.len() + value.len() + 1 > self.limit {
                    return Err(RemoteError::TooLong(self.limit));
                }
                self.data.extend_from_slice(value);
                self.data.push(b'\n');
            }
            _ => {}
        }
        Ok(None)
    }
}
