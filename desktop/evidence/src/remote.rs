//! Servers reached by address (lot E-33): SFTP, FTP, FTPS, WebDAV and SMB, connected through
//! gvfs (ADR 0069). An address is read from what the user types (`sftp://ada@nas:2222/srv`,
//! `ada@nas:/srv`, `smb://nas/photos`) or built from the fields of the sheet; `gio mount`
//! mounts it in the user's FUSE folder (`$XDG_RUNTIME_DIR/gvfs`), where Evidence then browses
//! it as any folder. `gio` runs on a pseudo-terminal, so that its questions come as it asks
//! them: the name, the domain, the password, and the server's identity, which the user decides
//! on. No iced here; every call blocks and runs off the interface thread.

use std::fmt;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sherlock_ui::texts::evidence as texts;

/// Longest a connection may take (a slow server, the user's keys tried one by one).
const TIMEOUT: Duration = Duration::from_secs(30);
/// Longest wait for `gio info` and `gio mount --unmount`.
const SHORT: Duration = Duration::from_secs(15);
/// Longest wait for gio to stop echoing before a password is written (lot Q-302).
const ECHO_OFF: Duration = Duration::from_secs(2);
/// Most of gio's output kept.
const MAX_OUTPUT: usize = 64 * 1024;
/// Longest host name (RFC 1035) and user name kept.
const MAX_HOST: usize = 253;
const MAX_USER: usize = 128;
const MAX_PATH: usize = 4096;

/// The protocols Evidence reaches a server by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Protocol {
    Sftp,
    Ftp,
    /// FTP over TLS (explicit, `AUTH TLS`), as gvfs does it.
    Ftps,
    /// WebDAV over HTTP.
    Dav,
    /// WebDAV over HTTPS.
    Davs,
    Smb,
}

impl Protocol {
    /// Every protocol, in the order of the sheet.
    pub const ALL: [Protocol; 6] = [
        Protocol::Sftp,
        Protocol::Ftp,
        Protocol::Ftps,
        Protocol::Davs,
        Protocol::Dav,
        Protocol::Smb,
    ];

    /// The scheme gvfs knows it by.
    pub fn scheme(self) -> &'static str {
        match self {
            Self::Sftp => "sftp",
            Self::Ftp => "ftp",
            Self::Ftps => "ftps",
            Self::Dav => "dav",
            Self::Davs => "davs",
            Self::Smb => "smb",
        }
    }

    /// Its name for people.
    pub fn label(self) -> &'static str {
        match self {
            Self::Sftp => "SFTP",
            Self::Ftp => "FTP",
            Self::Ftps => "FTPS",
            Self::Dav => "WebDAV",
            Self::Davs => "WebDAV (HTTPS)",
            Self::Smb => "SMB",
        }
    }

    /// Its name on the sheet's choice, where both WebDAV are one.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Dav | Self::Davs => "WebDAV",
            other => other.label(),
        }
    }

    /// The port a server listens on when the address names none.
    pub fn default_port(self) -> u16 {
        match self {
            Self::Sftp => 22,
            Self::Ftp | Self::Ftps => 21,
            Self::Dav => 80,
            Self::Davs => 443,
            Self::Smb => 445,
        }
    }

    /// The protocol of a scheme, with the names other programs give it.
    pub fn from_scheme(scheme: &str) -> Option<Self> {
        Some(match scheme.to_ascii_lowercase().as_str() {
            "sftp" | "ssh" | "scp" | "fish" => Self::Sftp,
            "ftp" => Self::Ftp,
            "ftps" | "ftpes" => Self::Ftps,
            "dav" | "webdav" | "http" => Self::Dav,
            "davs" | "webdavs" | "https" => Self::Davs,
            "smb" | "cifs" => Self::Smb,
            _ => return None,
        })
    }

    /// Whether a name and a domain are asked (Windows shares).
    pub fn has_domain(self) -> bool {
        self == Self::Smb
    }

    /// Whether it is SSH, whose hosts Inquiry opens a terminal on.
    pub fn is_ssh(self) -> bool {
        self == Self::Sftp
    }
}

/// Where a server is: protocol, host, port, user and folder. Never a password.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Address {
    pub protocol: Protocol,
    /// A host name or an address; an IPv6 address without its brackets.
    pub host: String,
    /// None for the protocol's own.
    pub port: Option<u16>,
    /// Empty when the server is asked as a guest or the user is the session's.
    pub user: String,
    /// The Windows domain (SMB), else empty.
    pub domain: String,
    /// The folder opened, from the server's root: always starts with `/`.
    pub path: String,
}

/// Why an address is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressError {
    Empty,
    /// The scheme is none of `Protocol`'s.
    Scheme,
    /// No host, a host with spaces or control characters, or one that would read as an option
    /// of `ssh` (`-oProxyCommand=…`).
    Host,
    Port,
    User,
}

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => texts::SERVER_ADDRESS_EMPTY.get(),
            Self::Scheme => texts::SERVER_ADDRESS_SCHEME.get(),
            Self::Host => texts::SERVER_ADDRESS_HOST.get(),
            Self::Port => texts::SERVER_ADDRESS_PORT.get(),
            Self::User => texts::SERVER_ADDRESS_USER.get(),
        })
    }
}

impl Address {
    /// An address on `host` by `protocol`, at the server's root.
    pub fn new(protocol: Protocol, host: &str) -> Self {
        Self {
            protocol,
            host: host.to_owned(),
            port: None,
            user: String::new(),
            domain: String::new(),
            path: "/".into(),
        }
    }

    /// Reads what the user typed: a URL (`sftp://ada@nas:2222/srv`), the form `scp` and `ssh`
    /// know (`ada@nas:/srv`, SFTP), or a bare host (SFTP). A password written in the URL is
    /// returned apart, never kept in the address.
    pub fn parse(text: &str) -> Result<(Self, Option<String>), AddressError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(AddressError::Empty);
        }
        let (protocol, rest) = match text.split_once("://") {
            Some((scheme, rest)) => (
                Protocol::from_scheme(scheme).ok_or(AddressError::Scheme)?,
                rest,
            ),
            None => {
                // `ada@nas:/srv` or `nas:srv`: the folder after the first colon that is not a
                // port's.
                return Self::parse_scp(text).map(|a| (a, None));
            }
        };
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (userinfo, hostport) = match authority.rfind('@') {
            Some(i) => (Some(&authority[..i]), &authority[i + 1..]),
            None => (None, authority),
        };
        let (mut user, mut password) = (String::new(), None);
        let mut domain = String::new();
        if let Some(info) = userinfo {
            let (name, secret) = match info.split_once(':') {
                Some((n, s)) => (n, Some(decode(s))),
                None => (info, None),
            };
            let name = decode(name);
            // `DOMAINE;ada`, as gvfs and Nautilus write a Windows domain.
            match name.split_once(';') {
                Some((d, u)) => {
                    domain = d.to_owned();
                    user = u.to_owned();
                }
                None => user = name,
            }
            password = secret.filter(|s| !s.is_empty());
        }
        let (host, port) = split_host_port(hostport)?;
        let address = Self {
            protocol,
            host,
            port,
            user,
            domain,
            path: clean_path(&decode(path.split(['?', '#']).next().unwrap_or("/"))),
        };
        address.check()?;
        Ok((address, password))
    }

    fn parse_scp(text: &str) -> Result<Self, AddressError> {
        let (user, rest) = match text.rsplit_once('@') {
            Some((u, r)) => (u.to_owned(), r),
            None => (String::new(), text),
        };
        // An IPv6 address is in brackets: `[::1]:/srv`.
        let (host, path) = if let Some(inner) = rest.strip_prefix('[') {
            let end = inner.find(']').ok_or(AddressError::Host)?;
            let after = &inner[end + 1..];
            let path = after.strip_prefix(':').unwrap_or(after);
            (inner[..end].to_owned(), path)
        } else {
            match rest.split_once(':') {
                Some((h, p)) => (h.to_owned(), p),
                None => (rest.to_owned(), ""),
            }
        };
        // `nas:srv` is relative to the home folder for scp; gvfs knows no home folder, so a
        // relative folder starts at the root.
        let address = Self {
            protocol: Protocol::Sftp,
            host,
            port: None,
            user,
            domain: String::new(),
            path: clean_path(path),
        };
        address.check()?;
        Ok(address)
    }

    /// Refuses what would be read as something else down the line.
    pub fn check(&self) -> Result<(), AddressError> {
        let bad = |c: char| c.is_whitespace() || c.is_control() || "/\\@?#\"'`$".contains(c);
        if self.host.is_empty()
            || self.host.len() > MAX_HOST
            || self.host.starts_with('-')
            || self.host.chars().any(bad)
        {
            return Err(AddressError::Host);
        }
        if self.port == Some(0) {
            return Err(AddressError::Port);
        }
        let bad_user = |s: &str| {
            s.len() > MAX_USER
                || s.starts_with('-')
                || s.chars().any(|c| c.is_control() || c == '/' || c == '\n')
        };
        if bad_user(&self.user) || bad_user(&self.domain) {
            return Err(AddressError::User);
        }
        if self.path.len() > MAX_PATH || self.path.chars().any(char::is_control) {
            return Err(AddressError::Host);
        }
        Ok(())
    }

    /// The port it is reached on.
    pub fn port_or_default(&self) -> u16 {
        self.port.unwrap_or(self.protocol.default_port())
    }

    /// The host as a URL writes it: an IPv6 address in brackets.
    fn url_host(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        }
    }

    /// The folder's address: `sftp://ada@nas:2222/srv/www`. Never a password.
    pub fn uri(&self) -> String {
        self.uri_with_path(&self.path)
    }

    fn uri_with_path(&self, path: &str) -> String {
        let mut uri = format!("{}://", self.protocol.scheme());
        if !self.user.is_empty() {
            if !self.domain.is_empty() {
                uri.push_str(&encode(&self.domain, USERINFO));
                uri.push(';');
            }
            uri.push_str(&encode(&self.user, USERINFO));
            uri.push('@');
        }
        uri.push_str(&self.url_host());
        if let Some(port) = self.port.filter(|&p| p != self.protocol.default_port()) {
            uri.push_str(&format!(":{port}"));
        }
        uri.push_str(&encode(path, PATH_KEEP));
        uri
    }

    /// The folder gvfs mounts: the server's root, or for SMB the share (`/photos/`).
    pub fn mount_path(&self) -> String {
        match self.protocol {
            Protocol::Smb => match self.path.trim_start_matches('/').split('/').next() {
                Some(share) if !share.is_empty() => format!("/{share}/"),
                _ => "/".into(),
            },
            _ => "/".into(),
        }
    }

    /// What `gio mount` is given: `sftp://ada@nas/`, `smb://nas/photos/`.
    pub fn mount_uri(&self) -> String {
        self.uri_with_path(&self.mount_path())
    }

    /// What the sidebar and the messages call it: `ada@nas`, or `nas:2222`.
    pub fn display(&self) -> String {
        let mut name = String::new();
        if !self.user.is_empty() {
            name.push_str(&self.user);
            name.push('@');
        }
        name.push_str(&self.host);
        if let Some(port) = self.port.filter(|&p| p != self.protocol.default_port()) {
            name.push_str(&format!(":{port}"));
        }
        crate::pathbar::visible(&name).into_owned()
    }

    /// Whether `other` is the same server reached as the same user, whatever folder.
    pub fn same_server(&self, other: &Self) -> bool {
        self.protocol == other.protocol
            && self.host.eq_ignore_ascii_case(&other.host)
            && self.port_or_default() == other.port_or_default()
            && self.user == other.user
            && self.mount_path() == other.mount_path()
    }

    /// The same server, whatever folder: what a connection is known by.
    pub fn server(&self) -> Self {
        Self {
            path: "/".into(),
            ..self.clone()
        }
    }
}

/// Splits `host[:port]` or `[v6][:port]`.
fn split_host_port(text: &str) -> Result<(String, Option<u16>), AddressError> {
    let (host, port) = if let Some(inner) = text.strip_prefix('[') {
        let end = inner.find(']').ok_or(AddressError::Host)?;
        let after = &inner[end + 1..];
        let port = match after.strip_prefix(':') {
            Some(p) => Some(p),
            None if after.is_empty() => None,
            None => return Err(AddressError::Host),
        };
        (inner[..end].to_owned(), port)
    } else {
        match text.rsplit_once(':') {
            Some((h, p)) => (h.to_owned(), Some(p)),
            None => (text.to_owned(), None),
        }
    };
    let port = match port {
        None | Some("") => None,
        Some(p) => Some(p.parse::<u16>().map_err(|_| AddressError::Port)?),
    };
    Ok((decode(&host).to_lowercase(), port))
}

/// A folder from the server's root: `/` first, no `.` nor `..`, no doubled `/`.
pub fn clean_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/"))
}

/// Characters written as they are in a user name and in a path.
const USERINFO: &str = "-._~!$&'()*+,=";
const PATH_KEEP: &str = "-._~!$&'()*+,=:@/";

/// Percent-encodes `text`, keeping letters, digits and `keep`.
fn encode(text: &str, keep: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        let c = byte as char;
        if byte.is_ascii_alphanumeric() || (byte.is_ascii() && keep.contains(c)) {
            out.push(c);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Decodes `%XX`; a broken escape stays as it is.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // Two hexadecimal digits, the last two of the text included; never a sign, which
        // `from_str_radix` would take (`%+5`), lot E-45.
        if bytes[i] == b'%'
            && let Some(hex) = bytes.get(i + 1..i + 3)
            && hex.iter().all(u8::is_ascii_hexdigit)
            && let Some(byte) = std::str::from_utf8(hex)
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a connection is given before it starts: the user's answers to the questions gvfs may
/// ask.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Answers {
    /// Sent once, when gvfs asks for a password; none to try without (keys, a guest).
    pub password: Option<String>,
    /// The question the user already accepted (the server's identity), word for word.
    pub accepted: Option<String>,
}

impl fmt::Debug for Answers {
    /// Never the password in a log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answers")
            .field("password", &self.password.as_ref().map(|_| "…"))
            .field("accepted", &self.accepted.is_some())
            .finish()
    }
}

/// A question of gvfs the user decides on: the identity of an SSH server seen for the first
/// time, a certificate that cannot be checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// What gvfs said, word for word (English: gio runs with `LC_ALL=C`).
    pub message: String,
    /// What the user may answer, in gvfs's order.
    pub choices: Vec<String>,
}

impl Question {
    /// The SSH key's fingerprint, or the certificate's reasons, as gvfs wrote them.
    pub fn detail(&self) -> String {
        // « The identity sent by the remote computer is SHA256:…. If you want… »
        if let Some(rest) = self
            .message
            .split("identity sent by the remote computer is")
            .nth(1)
        {
            let print = rest.split_whitespace().next().unwrap_or_default();
            return print.trim_end_matches('.').to_owned();
        }
        self.message
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Whether it is about an SSH server's key (else a certificate).
    pub fn is_ssh_key(&self) -> bool {
        self.message.contains("remote computer")
    }

    /// The answer that goes on: « Log In Anyway », « Try Anyway », the first that is not
    /// « Cancel ».
    fn go_on(&self) -> Option<usize> {
        self.choices
            .iter()
            .position(|c| !c.to_lowercase().contains("cancel"))
    }
}

/// How a connection may fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// gvfs's `gio` is not installed.
    NoGio,
    /// The server wants a name and a password, or refused those given.
    Credentials,
    /// gvfs asks the user something: the server's identity.
    Question(Question),
    /// It did not answer in time.
    Timeout,
    /// The server is reached but gvfs shows no folder for it: no FUSE.
    NoFolder,
    /// Anything else, with what `gio` said (its first line).
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoGio => f.write_str(texts::NETWORK_NO_GIO.get()),
            Self::Credentials => f.write_str(texts::NETWORK_CREDENTIALS.get()),
            Self::Question(_) => f.write_str(texts::SERVER_IDENTITY_UNKNOWN.get()),
            Self::Timeout => f.write_str(texts::NETWORK_TIMEOUT.get()),
            Self::NoFolder => f.write_str(texts::NETWORK_NO_FOLDER.get()),
            Self::Failed(why) => f.write_str(&texts::network_failed(why)),
        }
    }
}

/// A prompt of `gio mount` at the end of what it wrote: `User: `, `Domain [WORKGROUP]: `,
/// `Password: `, `Choice: `.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prompt {
    User,
    Domain,
    Password,
    Choice,
}

fn prompt_at_end(text: &str) -> Option<Prompt> {
    let line = text.rsplit('\n').next()?.trim_end_matches(' ');
    let line = line.strip_suffix(':')?;
    // A default in brackets: `User [ada]`.
    let word = match line.find(" [") {
        Some(i) if line.ends_with(']') => &line[..i],
        _ => line,
    };
    match word.trim() {
        "User" => Some(Prompt::User),
        "Domain" => Some(Prompt::Domain),
        "Password" => Some(Prompt::Password),
        "Choice" => Some(Prompt::Choice),
        _ => None,
    }
}

/// The question gio printed before `Choice: `: its message, then `[1] Log In Anyway` lines.
fn read_question(text: &str) -> Question {
    let mut lines: Vec<&str> = text.lines().collect();
    lines.pop(); // `Choice: `
    let mut choices = Vec::new();
    while let Some(line) = lines.last() {
        let Some(choice) = line
            .trim()
            .strip_prefix('[')
            .and_then(|l| l.split_once("] "))
            .filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit()))
        else {
            break;
        };
        choices.insert(0, choice.1.trim().to_owned());
        lines.pop();
    }
    // The message is what came since the last answer.
    let message = lines
        .iter()
        .map(|l| l.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned();
    Question { message, choices }
}

/// The number gio numbers its first choice with (`[1]` or `[0]`).
fn first_number(text: &str) -> usize {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix('['))
        .filter_map(|l| l.split_once(']'))
        .filter_map(|(n, _)| n.parse().ok())
        .min()
        .unwrap_or(1)
}

/// Whether what `gio mount` said means the server refused or wants a name and a password.
fn wants_credentials(output: &str) -> bool {
    let lower = output.to_lowercase();
    [
        "password",
        "authentication",
        "permission denied",
        "login incorrect",
        "logon failure",
        "access denied",
        "not permitted",
        "nt_status_access",
        "nt_status_logon",
        "nt_status_wrong_password",
        "unauthorized",
        "530 ",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// A pseudo-terminal: its controller side, and the side given to gio.
fn open_pty() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let (mut controller, mut child) = (-1, -1);
    // SAFETY: openpty writes two descriptors it opened into the two integers; no name, no
    // terminal settings nor size asked.
    let status = unsafe {
        libc::openpty(
            &mut controller,
            &mut child,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if status != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: both descriptors were just opened by openpty and are owned by nobody else.
    let (controller, child) = unsafe {
        (
            OwnedFd::from_raw_fd(controller),
            OwnedFd::from_raw_fd(child),
        )
    };
    // The controller is not passed to gio.
    // SAFETY: fcntl on a descriptor we own.
    unsafe { libc::fcntl(controller.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
    Ok((controller, child))
}

/// Waits at most `wait` for something to read on `fd`.
fn readable(fd: &impl AsRawFd, wait: Duration) -> bool {
    let mut poll = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let millis = wait.as_millis().min(i32::MAX as u128) as i32;
    // SAFETY: one pollfd, valid for the call.
    let ready = unsafe { libc::poll(&mut poll, 1, millis) };
    ready > 0 && poll.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0
}

/// Whether the terminal of `fd` still echoes what is typed.
fn echoes(fd: &impl AsRawFd) -> bool {
    // SAFETY: termios is plain integers and arrays, for which all zeroes is a valid value.
    let mut attributes: libc::termios = unsafe { std::mem::zeroed() };
    // SAFETY: tcgetattr on a descriptor we own writes into `attributes` and nothing else.
    let read = unsafe { libc::tcgetattr(fd.as_raw_fd(), &mut attributes) };
    read == 0 && attributes.c_lflag & libc::ECHO != 0
}

/// Waits until gio has turned the terminal's echo off for its `Password: `, at most
/// [`ECHO_OFF`]. gio prints the prompt first and only then turns echo off with `TCSAFLUSH`,
/// which throws away what was typed in between: a password written as soon as the prompt shows
/// could be lost, and gio would wait for it until the connection's time ran out (lot Q-302,
/// the flaky `servers_are_reached_browsed_and_left`).
fn wait_echo_off(fd: &impl AsRawFd) {
    let start = Instant::now();
    while echoes(fd) && start.elapsed() < ECHO_OFF {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The `gio` command, in C so that its prompts and gvfs's messages are read in one language.
fn gio() -> Command {
    let mut command = Command::new("gio");
    command
        .env("LC_ALL", "C.UTF-8")
        .env_remove("LANGUAGE")
        // Never a graphical password program of ssh: the questions come through gio.
        .env_remove("SSH_ASKPASS");
    command
}

/// Runs `gio` with `args` on a pseudo-terminal for `limit` at most, answering its prompts with
/// `answers`: whether it succeeded, and what it wrote.
fn run_gio(
    args: &[&str],
    address: &Address,
    answers: &Answers,
    limit: Duration,
) -> Result<(bool, String), Error> {
    let mut command = gio();
    command.args(args);
    run_on_pty(command, address, answers, limit)
}

/// Runs `command` on a pseudo-terminal as [`run_gio`] runs gio: its prompts answered.
fn run_on_pty(
    mut command: Command,
    address: &Address,
    answers: &Answers,
    limit: Duration,
) -> Result<(bool, String), Error> {
    let (controller, child_side) = open_pty().map_err(|e| Error::Failed(e.to_string()))?;
    let side = |fd: &OwnedFd| -> Result<Stdio, Error> {
        fd.try_clone()
            .map(Stdio::from)
            .map_err(|e| Error::Failed(e.to_string()))
    };
    let mut child = command
        .stdin(side(&child_side)?)
        .stdout(side(&child_side)?)
        .stderr(side(&child_side)?)
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Error::NoGio,
            _ => Error::Failed(error.to_string()),
        })?;
    drop(child_side);
    let mut file = std::fs::File::from(controller);
    let start = Instant::now();
    let mut text = String::new();
    // Where the last answer was written: a prompt is looked for only after it.
    let mut answered_at = 0;
    let mut password_sent = false;
    let mut outcome: Option<Error> = None;
    let mut buffer = [0u8; 4096];
    loop {
        if start.elapsed() > limit {
            outcome = Some(Error::Timeout);
            break;
        }
        if readable(&file, Duration::from_millis(100)) {
            match file.read(&mut buffer) {
                // EIO: gio closed its side, it ended.
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if text.len() < MAX_OUTPUT {
                        // The terminal ends its lines with `\r\n`.
                        text.push_str(&String::from_utf8_lossy(&buffer[..n]).replace('\r', ""));
                    }
                }
            }
        } else if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        let Some(prompt) = prompt_at_end(&text[answered_at..]) else {
            continue;
        };
        let reply = match prompt {
            Prompt::User if !address.user.is_empty() => address.user.clone(),
            Prompt::Domain => address.domain.clone(),
            Prompt::Password => match (&answers.password, password_sent) {
                (Some(password), false) => {
                    password_sent = true;
                    // Not before gio stops echoing: it would throw the password away.
                    wait_echo_off(&file);
                    password.clone()
                }
                // None given, or refused: the user is asked.
                _ => {
                    outcome = Some(Error::Credentials);
                    break;
                }
            },
            Prompt::User => {
                outcome = Some(Error::Credentials);
                break;
            }
            Prompt::Choice => {
                let question = read_question(&text[answered_at..]);
                match (&answers.accepted, question.go_on()) {
                    (Some(accepted), Some(index)) if *accepted == question.message => {
                        (index + first_number(&text[answered_at..])).to_string()
                    }
                    _ => {
                        outcome = Some(Error::Question(question));
                        break;
                    }
                }
            }
        };
        if file.write_all(format!("{reply}\n").as_bytes()).is_err() {
            break;
        }
        answered_at = text.len();
    }
    if outcome.is_some() {
        let _ = child.kill();
    }
    // The terminal echoes nothing typed after `Password: ` (gio turns echo off), but a name
    // or a choice is: neither is a secret.
    let status = wait_for(&mut child, SHORT);
    if let Some(error) = outcome {
        return Err(error);
    }
    Ok((status.unwrap_or(false), text))
}

/// Waits for `child` at most `limit`, then kills it: whether it succeeded.
fn wait_for(child: &mut std::process::Child, limit: Duration) -> Option<bool> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return None,
        }
    }
}

/// A server mounted: the folder of what gvfs mounted (the server, or the SMB share), and the
/// folder the address asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mounted {
    pub root: PathBuf,
    pub folder: PathBuf,
}

/// Mounts the server of `address` with `answers`.
pub fn mount(address: &Address, answers: &Answers) -> Result<Mounted, Error> {
    address.check().map_err(|e| Error::Failed(e.to_string()))?;
    let uri = address.mount_uri();
    let mut args = vec!["mount"];
    // A server asked without a name: as a guest (`anonymous` for FTP), as browsers do.
    if address.user.is_empty()
        && answers.password.is_none()
        && matches!(
            address.protocol,
            Protocol::Ftp | Protocol::Ftps | Protocol::Smb
        )
    {
        args.push("--anonymous");
    }
    args.push(&uri);
    let (ok, output) = run_gio(&args, address, answers, TIMEOUT)?;
    let already = output.to_lowercase().contains("already mounted");
    if !ok && !already {
        if wants_credentials(&output) {
            return Err(Error::Credentials);
        }
        let first = output
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty() && prompt_at_end(l).is_none())
            .unwrap_or_default();
        return Err(Error::Failed(crate::pathbar::visible(first).into_owned()));
    }
    let root = local_path(&uri)?;
    // The folder asked, under the mount: gvfs's FUSE folder keeps the server's names.
    let folder = folder_below(address, &root);
    Ok(Mounted { root, folder })
}

/// The FUSE folder of a mounted address, from `gio info`.
pub fn local_path(uri: &str) -> Result<PathBuf, Error> {
    let output = gio()
        .args(["info", "-a", "standard::name", uri])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Error::NoGio,
            _ => Error::Failed(error.to_string()),
        })?;
    let text = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr);
        let first = why.lines().next().unwrap_or_default();
        return Err(Error::Failed(crate::pathbar::visible(first).into_owned()));
    }
    text.lines()
        .find_map(|line| line.strip_prefix("local path: "))
        .map(|path| PathBuf::from(path.trim()))
        .ok_or(Error::NoFolder)
}

/// Unmounts the server of `address`.
pub fn unmount(address: &Address) -> Result<(), Error> {
    let uri = address.mount_uri();
    let (ok, output) = run_gio(
        &["mount", "--unmount", &uri],
        address,
        &Answers::default(),
        SHORT,
    )?;
    if ok {
        return Ok(());
    }
    let first = output.lines().next().unwrap_or_default();
    Err(Error::Failed(crate::pathbar::visible(first).into_owned()))
}

/// The folder gvfs shows its mounts in: `$XDG_RUNTIME_DIR/gvfs`.
pub fn fuse_root() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(root) = TEST_ROOT.with(|r| r.borrow().clone()) {
        return Some(root);
    }
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("gvfs"))
}

#[cfg(test)]
thread_local! {
    /// gvfs's folder as this test thread sees it: a temporary folder (no environment changed
    /// under the other tests).
    static TEST_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Makes `root` gvfs's folder for the tests of this thread.
#[cfg(test)]
pub fn set_test_root(root: &Path) {
    TEST_ROOT.with(|r| *r.borrow_mut() = Some(root.to_path_buf()));
}

/// Whether `path` is on a server mounted by gvfs: no inotify there, no trash, and each look at
/// a file goes over the network.
pub fn is_remote(path: &Path) -> bool {
    fuse_root().is_some_and(|root| path.starts_with(root))
}

/// The server a folder of gvfs's FUSE folder shows, from its name:
/// `sftp:host=nas,port=2222,user=ada`, `ftp:host=…`, `dav:host=…,ssl=true`,
/// `smb-share:server=nas,share=photos,user=ada`. None for what gvfs mounts that is no server.
pub fn address_of_mount(name: &str) -> Option<Address> {
    let (kind, spec) = name.split_once(':')?;
    let mut keys = std::collections::HashMap::new();
    for pair in spec.split(',') {
        let (key, value) = pair.split_once('=')?;
        keys.insert(key, decode(value));
    }
    let get = |key: &str| keys.get(key).cloned().unwrap_or_default();
    let ssl = get("ssl") == "true";
    let protocol = match kind {
        "sftp" => Protocol::Sftp,
        "ftp" if ssl => Protocol::Ftps,
        "ftp" => Protocol::Ftp,
        "ftps" => Protocol::Ftps,
        "dav" if ssl => Protocol::Davs,
        "dav" => Protocol::Dav,
        "davs" => Protocol::Davs,
        "smb-share" => Protocol::Smb,
        _ => return None,
    };
    let host = if protocol == Protocol::Smb {
        get("server")
    } else {
        get("host")
    };
    let mut address = Address::new(protocol, &host);
    address.port = get("port").parse().ok();
    address.user = get("user");
    address.domain = get("domain");
    if protocol == Protocol::Smb {
        address.path = format!("/{}", get("share"));
    }
    address.check().ok()?;
    Some(address)
}

/// The servers gvfs has mounted now, with their folders: those Evidence connected, and those
/// another program did (Nautilus, a file chooser, an earlier Evidence).
pub fn mounted() -> Vec<(Address, PathBuf)> {
    let Some(root) = fuse_root() else {
        return Vec::new();
    };
    let Ok(items) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut found: Vec<(Address, PathBuf)> = items
        .filter_map(Result::ok)
        .filter_map(|item| {
            let name = item.file_name();
            address_of_mount(&name.to_string_lossy()).map(|a| (a, item.path()))
        })
        .collect();
    found.sort_by_key(|(a, _)| a.display());
    found
}

/// How often the servers mounted are looked at again: gvfs says nothing when another program
/// mounts or unmounts one.
const MOUNTS_EVERY: Duration = Duration::from_secs(3);

/// The servers gvfs has mounted, now and each time they change, from a thread of their own.
pub fn mounts_stream() -> impl iced::futures::Stream<Item = Vec<(Address, PathBuf)>> {
    use iced::futures::{SinkExt, StreamExt};
    iced::stream::channel(
        4,
        |mut output: iced::futures::channel::mpsc::Sender<Vec<(Address, PathBuf)>>| async move {
            let (sender, mut receiver) = iced::futures::channel::mpsc::unbounded();
            let spawned = std::thread::Builder::new()
                .name("evidence-mounts".into())
                .spawn(move || {
                    let mut last = None;
                    loop {
                        let now = mounted();
                        if last.as_ref() != Some(&now) {
                            if sender.unbounded_send(now.clone()).is_err() {
                                break;
                            }
                            last = Some(now);
                        }
                        std::thread::sleep(MOUNTS_EVERY);
                    }
                });
            if spawned.is_err() {
                return;
            }
            while let Some(mounts) = receiver.next().await {
                if output.send(mounts).await.is_err() {
                    break;
                }
            }
        },
    )
}

/// The folder of gvfs's FUSE folder that holds `path`, and the server it shows.
pub fn mount_of(path: &Path) -> Option<(Address, PathBuf)> {
    let root = fuse_root()?;
    let name = path.strip_prefix(&root).ok()?.components().next()?;
    let name = name.as_os_str().to_string_lossy();
    address_of_mount(&name).map(|a| (a, root.join(name.as_ref())))
}

/// The folder of the server `path` is, from the server's root: `/srv/www`.
pub fn server_path(address: &Address, mount: &Path, path: &Path) -> String {
    let below = path.strip_prefix(mount).unwrap_or(Path::new(""));
    let base = address.mount_path();
    clean_path(&format!("{base}/{}", below.to_string_lossy()))
}

/// The command that opens a shell on the SSH server of `address`, in `folder`, for a terminal:
/// `ssh -t -p 2222 -l ada -- nas 'cd -- '\''/srv'\'' && exec "${SHELL:-/bin/sh}" -l'`. With
/// the server's `alias` in the vault, ssh is given the alias alone (lot E-41): OpenSSH's file
/// says the rest, its jump hosts and keys included.
pub fn ssh_command(address: &Address, alias: Option<&str>, folder: &str) -> Vec<String> {
    let mut command = vec!["ssh".to_owned(), "-t".to_owned()];
    match alias {
        Some(alias) => command.extend(["--".to_owned(), alias.to_owned()]),
        None => {
            if let Some(port) = address.port.filter(|&p| p != 22) {
                command.extend(["-p".to_owned(), port.to_string()]);
            }
            if !address.user.is_empty() {
                command.extend(["-l".to_owned(), address.user.clone()]);
            }
            command.push("--".to_owned());
            command.push(address.host.clone());
        }
    }
    let quoted = format!("'{}'", folder.replace('\'', "'\\''"));
    command.push(format!("cd -- {quoted} && exec \"${{SHELL:-/bin/sh}}\" -l"));
    command
}

/// The folder of `address`'s path under the FUSE folder `root` gvfs mounted it at: the path
/// past the mount's own (an SMB share), the root itself when that folder is not there.
pub fn folder_below(address: &Address, root: &Path) -> PathBuf {
    let below = address
        .path
        .strip_prefix(address.mount_path().as_str())
        .unwrap_or_default()
        .trim_start_matches('/');
    let folder = root.join(below);
    if below.is_empty() || folder.is_dir() {
        folder
    } else {
        root.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Address {
        Address::parse(text).expect("an address").0
    }

    #[test]
    fn addresses_are_read_as_people_type_them() {
        let a = parse("sftp://ada@nas.local:2222/srv/www");
        assert_eq!(
            (
                a.protocol,
                a.host.as_str(),
                a.port,
                a.user.as_str(),
                a.path.as_str()
            ),
            (Protocol::Sftp, "nas.local", Some(2222), "ada", "/srv/www")
        );
        assert_eq!(a.uri(), "sftp://ada@nas.local:2222/srv/www");
        assert_eq!(a.mount_uri(), "sftp://ada@nas.local:2222/");
        assert_eq!(a.display(), "ada@nas.local:2222");
        // The names other programs give the protocols.
        assert_eq!(parse("ssh://h").protocol, Protocol::Sftp);
        assert_eq!(parse("webdavs://h").protocol, Protocol::Davs);
        assert_eq!(parse("https://h/dav").protocol, Protocol::Davs);
        assert_eq!(parse("FTP://h").protocol, Protocol::Ftp);
        // scp's form, and a bare host: SFTP.
        let a = parse("ada@nas:/srv");
        assert_eq!(
            (a.protocol, a.user.as_str(), a.path.as_str()),
            (Protocol::Sftp, "ada", "/srv")
        );
        assert_eq!(parse("nas").uri(), "sftp://nas/");
        // IPv6 in brackets, a port, a password apart and never in the address.
        let (a, password) = Address::parse("ftp://ada:s%40cret@[fe80::1]:2121/pub").expect("ok");
        assert_eq!((a.host.as_str(), a.port), ("fe80::1", Some(2121)));
        assert_eq!(password.as_deref(), Some("s@cret"));
        assert_eq!(a.uri(), "ftp://ada@[fe80::1]:2121/pub");
        // A Windows domain, a share.
        let a = parse("smb://MAISON;ada@nas/photos/2024");
        assert_eq!((a.domain.as_str(), a.user.as_str()), ("MAISON", "ada"));
        assert_eq!(a.mount_uri(), "smb://MAISON;ada@nas/photos/");
        // The protocol's own port is not written; names with spaces are encoded.
        let a = parse("ftps://h:21/Mes documents/../Photos");
        assert_eq!(a.uri(), "ftps://h/Photos");
        let a = parse("dav://h/Mes%20documents");
        assert_eq!(a.path, "/Mes documents");
        assert_eq!(a.uri(), "dav://h/Mes%20documents");
    }

    /// Lot E-45: `%XX` read back wherever it is, the end of the text included; what is not
    /// two hexadecimal digits after `%` kept as it was typed.
    #[test]
    fn percent_escapes_are_read_to_the_last_one() {
        assert_eq!(decode("/a%41"), "/aA");
        assert_eq!(decode("%41"), "A");
        assert_eq!(decode("/notes%20"), "/notes ");
        assert_eq!(decode("/l%C3%A9a"), "/léa");
        assert_eq!(decode("/100%"), "/100%");
        assert_eq!(decode("/a%4"), "/a%4");
        assert_eq!(decode("/a%zz"), "/a%zz");
        assert_eq!(decode("/a%+5b"), "/a%+5b");
        assert_eq!(decode("/a%%41"), "/a%A");
        assert_eq!(
            Address::parse("sftp://nas/srv/a%41").expect("ok").0.path,
            "/srv/aA"
        );
    }

    /// Lot Q-302: gio prints `Password: ` and only then turns echo off with `TCSAFLUSH`, which
    /// throws away what was typed in between. A stand-in does the same with a pause between
    /// the two: the password must reach it, not be lost while it waits until the time runs out
    /// (what made `servers_are_reached_browsed_and_left` fail now and then on the CI).
    #[test]
    fn a_password_is_written_once_gio_stops_echoing() {
        const LIKE_GIO: &str = "import sys, termios, time\n\
            sys.stdout.write('Password: '); sys.stdout.flush()\n\
            time.sleep(0.5)\n\
            a = termios.tcgetattr(0); a[3] &= ~termios.ECHO\n\
            termios.tcsetattr(0, termios.TCSAFLUSH, a)\n\
            print('\\ngot:' + sys.stdin.readline().strip())\n";
        let python = Command::new("python3")
            .arg("--version")
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !python {
            eprintln!("skipped: python3 is not installed");
            return;
        }
        let mut like_gio = Command::new("python3");
        like_gio.args(["-I", "-c", LIKE_GIO]);
        let address = Address::parse("sftp://ada@nas/").expect("an address").0;
        let answers = Answers {
            password: Some("s3cret".into()),
            accepted: None,
        };
        let (ok, output) = run_on_pty(like_gio, &address, &answers, Duration::from_secs(10))
            .expect("answered before the time runs out");
        assert!(ok, "{output}");
        assert!(output.contains("got:s3cret"), "{output}");
    }

    #[test]
    fn what_would_be_read_as_something_else_is_refused() {
        let error = |text: &str| Address::parse(text).err();
        assert_eq!(error(""), Some(AddressError::Empty));
        assert_eq!(error("gopher://h"), Some(AddressError::Scheme));
        // A host that ssh would read as an option.
        assert_eq!(
            error("sftp://-oProxyCommand=touch%20x/"),
            Some(AddressError::Host)
        );
        assert_eq!(error("-oProxyCommand=x"), Some(AddressError::Host));
        assert_eq!(error("sftp://-l@h/"), Some(AddressError::User));
        assert_eq!(error("sftp://a b/"), Some(AddressError::Host));
        assert_eq!(error("sftp://h:0/"), Some(AddressError::Port));
        assert_eq!(error("sftp://h:99999/"), Some(AddressError::Port));
        assert_eq!(error("sftp:///srv"), Some(AddressError::Host));
    }

    #[test]
    fn gios_prompts_and_questions_are_read() {
        assert_eq!(
            prompt_at_end("Authentication Required\nPassword: "),
            Some(Prompt::Password)
        );
        assert_eq!(prompt_at_end("User [ada]: "), Some(Prompt::User));
        assert_eq!(prompt_at_end("Domain [WORKGROUP]: "), Some(Prompt::Domain));
        assert_eq!(prompt_at_end("Password: \nsomething else"), None);
        // gvfs's SFTP question, as gio prints it.
        let text = "The identity of the remote computer (nas) is unknown.\nThis happens when you \
            log in to a computer the first time.\n\nThe identity sent by the remote computer is \
            SHA256:abcDEF012. If you want to be absolutely sure it is safe to continue, contact \
            the system administrator.\n[0] Log In Anyway\n[1] Cancel Login\nChoice: ";
        assert_eq!(prompt_at_end(text), Some(Prompt::Choice));
        let question = read_question(text);
        assert_eq!(question.choices, ["Log In Anyway", "Cancel Login"]);
        assert!(question.is_ssh_key());
        assert_eq!(question.detail(), "SHA256:abcDEF012");
        assert_eq!(question.go_on(), Some(0));
        assert_eq!(first_number(text), 0);
        assert!(
            question
                .message
                .starts_with("The identity of the remote computer")
        );
        assert!(!question.message.contains("[0]"));
    }

    #[test]
    fn refusals_are_told_apart() {
        assert!(wants_credentials("gio: sftp://h/: Permission denied"));
        assert!(wants_credentials("gio: ftp://h/: 530 Login incorrect."));
        assert!(!wants_credentials("gio: sftp://h/: Connection refused"));
        let answers = Answers {
            password: Some("secret".into()),
            accepted: None,
        };
        assert!(!format!("{answers:?}").contains("secret"));
    }

    #[test]
    fn gvfs_folders_name_their_servers() {
        let a = address_of_mount("sftp:host=nas.local,port=2222,user=ada").expect("sftp");
        assert_eq!(a.uri(), "sftp://ada@nas.local:2222/");
        let a = address_of_mount("dav:host=127.0.0.1,port=8080,ssl=false,user=ada").expect("dav");
        assert_eq!(a.protocol, Protocol::Dav);
        let a = address_of_mount("dav:host=cloud.example.org,ssl=true,user=ada").expect("davs");
        assert_eq!(a.uri(), "davs://ada@cloud.example.org/");
        let a = address_of_mount("smb-share:server=nas,share=photos,user=ada").expect("smb");
        assert_eq!(a.mount_uri(), "smb://ada@nas/photos/");
        assert_eq!(
            server_path(
                &a,
                Path::new("/run/gvfs/x"),
                Path::new("/run/gvfs/x/2024/juin")
            ),
            "/photos/2024/juin"
        );
        assert_eq!(address_of_mount("mtp:host=Pixel"), None);
        assert_eq!(address_of_mount("sftp:host=-oProxyCommand=x"), None);
    }

    #[test]
    fn a_terminal_opens_ssh_in_the_folder() {
        let a = parse("sftp://ada@nas:2222/");
        assert_eq!(
            ssh_command(&a, None, "/srv/l'été"),
            [
                "ssh",
                "-t",
                "-p",
                "2222",
                "-l",
                "ada",
                "--",
                "nas",
                "cd -- '/srv/l'\\''été' && exec \"${SHELL:-/bin/sh}\" -l"
            ]
        );
        // A host of the vault: its alias, OpenSSH's file says the rest (lot E-41).
        assert_eq!(
            ssh_command(&a, Some("nas"), "/"),
            [
                "ssh",
                "-t",
                "--",
                "nas",
                "cd -- '/' && exec \"${SHELL:-/bin/sh}\" -l"
            ]
        );
    }

    #[test]
    fn a_server_path_is_found_under_its_mount() {
        let root = std::env::temp_dir().join(format!("evidence-below-{}", std::process::id()));
        std::fs::create_dir_all(root.join("2024")).expect("folders");
        let smb = parse("smb://nas/photos/2024");
        assert_eq!(folder_below(&smb, &root), root.join("2024"));
        let gone = parse("sftp://nas/srv/gone");
        assert_eq!(folder_below(&gone, &root), root);
        assert_eq!(folder_below(&parse("sftp://nas/"), &root), root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remote_folders_are_those_under_gvfs() {
        let Some(root) = fuse_root() else { return };
        assert!(is_remote(&root.join("sftp:host=nas/srv")));
        assert!(!is_remote(Path::new("/home")));
    }
}
