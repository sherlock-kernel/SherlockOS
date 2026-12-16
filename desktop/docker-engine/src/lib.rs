//! A client of the Docker Engine API on the system's socket, `/run/docker.sock` (group
//! `docker`, ADR 0009, #682): one HTTP/1.1 request per connection, bounded in time and size, as
//! sherlockd's containers server asks it (`sherlock/sherlockd/src/docker.rs`, ADR 0034). No
//! `docker` command, no shell. Its calls block: a program runs them off its interface thread.
//! Control Room's « Conteneurs » page (lot D-26s) and the Lab (lot L-10) read Docker through it.
//!
//! A container's logs and when it started are read by `logs` (lot L-11); the Lab's sandboxes
//! are made, frozen, cut from the network and thrown away by `sandbox` (lot L-12). Its images,
//! volumes and networks, and a container's processor and memory, by `resources` (lot L-20).
//!
//! Docker missing is a state of its own (ADR 0060): no `dockerd`, the Development module is not
//! there; its socket refusing, the service is stopped; the socket closed to this user, the
//! account is not (yet) in `docker`.

use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;

pub mod inspect;
pub mod logs;
pub mod resources;
pub mod sandbox;

pub use logs::{logs, started};

/// The API version asked for: Docker 20.10 and later.
pub const API: &str = "/v1.41";
/// Where Docker's documentation starts, opened with the default browser.
pub const DOCS: &str = "https://docs.docker.com/get-started/";
/// The longest wait for a read; for a start or a stop, which waits `STOP_SECONDS` for the
/// container to end before killing it.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const ACTION_TIMEOUT: Duration = Duration::from_secs(40);
const STOP_SECONDS: u32 = 10;
/// The longest wait for the room taken: Docker measures every volume.
pub(crate) const DISK_TIMEOUT: Duration = Duration::from_secs(60);
/// Bytes of a response body, of a header line, headers of a response, at most.
const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_LINE: usize = 8 * 1024;
const MAX_HEADERS: usize = 64;
/// Most containers shown, and the longest name or image kept.
pub const MAX_CONTAINERS: usize = 256;
const MAX_NAME: usize = 128;
/// Most ports kept for a container.
const MAX_PORTS: usize = 32;

/// Where Docker is: its socket, its daemon's program, and the `systemctl` that starts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub socket: PathBuf,
    pub dockerd: PathBuf,
    pub systemctl: OsString,
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            socket: PathBuf::from("/run/docker.sock"),
            dockerd: PathBuf::from("/usr/bin/dockerd"),
            systemctl: OsString::from("systemctl"),
        }
    }
}

/// What a container is doing, as Docker's `State` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    Paused,
    Restarting,
    Exited,
    Created,
    Other,
}

impl State {
    fn parse(text: &str) -> Self {
        match text {
            "running" => Self::Running,
            "paused" => Self::Paused,
            "restarting" => Self::Restarting,
            "exited" | "dead" => Self::Exited,
            "created" => Self::Created,
            _ => Self::Other,
        }
    }

    /// It can be stopped: « Arrêter », else « Démarrer ».
    pub fn running(self) -> bool {
        matches!(self, Self::Running | Self::Paused | Self::Restarting)
    }
}

/// A container, as `GET /containers/json?all=1` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    /// Its Compose project, when Compose made it.
    pub project: Option<String>,
    /// Where Compose ran for it, and its files: what `docker compose up` and `down` are given
    /// again (lot L-20).
    pub compose: Option<Compose>,
    pub state: State,
    /// The ports it publishes or exposes, each once.
    pub ports: Vec<Port>,
    /// When it last started, in seconds since 1970: only for a running one, once `started`
    /// asked Docker.
    pub started: Option<i64>,
    /// One of the Lab's sandboxes: it has their label (`sandbox::LABEL`).
    pub sandbox: bool,
    /// On a network other than `none`: it can reach out.
    pub networked: bool,
}

/// A Compose project's folder and files, from its containers' labels.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Compose {
    pub dir: PathBuf,
    pub files: Vec<PathBuf>,
}

/// A port of a container: published on the host's `public`, or only exposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    pub public: Option<u16>,
    pub private: u16,
    pub udp: bool,
}

/// Why Docker did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The container is gone (404).
    Gone,
    /// Docker refused, with its message (in English, bounded).
    Refused(String),
    /// The socket did not answer, or not in time.
    Silent,
}

/// The room Docker takes, in bytes (`GET /system/df`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Disk {
    pub images: u64,
    pub containers: u64,
    pub volumes: u64,
    pub cache: u64,
}

/// What a read finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Engine {
    /// No `dockerd`: the Development module is not installed (ADR 0060).
    Absent,
    /// Installed, but its socket is not there or refuses: the service is stopped.
    Stopped,
    /// The socket is closed to this user: not in the group `docker`, or not since the login.
    Denied,
    Running {
        version: String,
        containers: Vec<Container>,
    },
}

/// What a container is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Restart,
    /// Deleted, stopped first when it runs; its volumes kept (lot L-27).
    Remove,
}

/// Asks Docker to `action` the container `id` (64 hexadecimal digits, else nothing is asked):
/// done, or found already so; else why not.
pub fn act(socket: &Path, id: &str, action: Action) -> Result<(), Failure> {
    if !valid_id(id) {
        return Err(Failure::Gone);
    }
    let path = match action {
        Action::Start => format!("/containers/{id}/start"),
        Action::Stop => format!("/containers/{id}/stop?t={STOP_SECONDS}"),
        Action::Restart => format!("/containers/{id}/restart?t={STOP_SECONDS}"),
        Action::Remove => format!("/containers/{id}?force=true"),
    };
    let method = match action {
        Action::Remove => "DELETE",
        _ => "POST",
    };
    let answer = request(socket, method, &path, ACTION_TIMEOUT);
    let failure = match answer {
        Ok((204 | 304, _)) => return Ok(()),
        Ok((404, _)) => Failure::Gone,
        Ok((status, body)) => Failure::Refused(message(status, &body)),
        Err(_) => Failure::Silent,
    };
    tracing::warn!(container = %id, ?action, ?failure, "docker did not do it");
    Err(failure)
}

/// The `message` of an error Docker answers, one line of `MAX_NAME * 2` characters at most;
/// its status when it gives none.
pub(crate) fn message(status: u16, body: &[u8]) -> String {
    let text = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("message")?.as_str().map(str::to_owned))
        .unwrap_or_default();
    match text.lines().next().map(str::trim) {
        Some(line) if !line.is_empty() => clip(line, MAX_NAME * 2),
        _ => format!("HTTP {status}"),
    }
}

/// Starts `docker.service` without waiting for it: polkit asks an administrator's password
/// (systemd's `manage-units`), and a refusal is said at once.
pub fn start_service(systemctl: &OsStr) -> bool {
    let status = Command::new(systemctl)
        .args(["start", "--no-block", "docker.service"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    match status {
        Ok(status) => status.success(),
        Err(error) => {
            tracing::warn!(%error, "systemctl did not run");
            false
        }
    }
}

/// Docker as it is now: missing, stopped, closed to this user, or running with its containers.
pub fn read(paths: &Paths) -> Engine {
    use std::io::ErrorKind;
    let version = match request(&paths.socket, "GET", "/version", READ_TIMEOUT) {
        Ok((200, body)) => serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|v| v.get("Version")?.as_str().map(|s| clip(s, 32)))
            .unwrap_or_default(),
        Ok((status, _)) => {
            tracing::warn!(status, "docker answered /version with an error");
            String::new()
        }
        Err(error) => {
            return match error.kind() {
                _ if !paths.dockerd.exists() => Engine::Absent,
                ErrorKind::PermissionDenied => Engine::Denied,
                _ => Engine::Stopped,
            };
        }
    };
    let containers = match request(&paths.socket, "GET", "/containers/json?all=1", READ_TIMEOUT) {
        Ok((200, body)) => containers(&body),
        other => {
            tracing::warn!(?other, "docker did not list the containers");
            Vec::new()
        }
    };
    Engine::Running {
        version,
        containers,
    }
}

/// The containers of a `/containers/json` answer, running first, then by name.
pub fn containers(body: &[u8]) -> Vec<Container> {
    let Ok(Value::Array(list)) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let mut found: Vec<Container> = list
        .iter()
        .filter_map(|c| {
            let id = c.get("Id")?.as_str()?;
            if !valid_id(id) {
                return None;
            }
            let name = c
                .get("Names")
                .and_then(|n| n.get(0))
                .and_then(Value::as_str)
                .map_or_else(
                    || id[..12].to_owned(),
                    |n| n.trim_start_matches('/').to_owned(),
                );
            let image = c.get("Image").and_then(Value::as_str).unwrap_or_default();
            // An image without a tag is named by its digest: its first twelve digits.
            let image = match image.strip_prefix("sha256:") {
                Some(digest) => digest.chars().take(12).collect(),
                None => image.to_owned(),
            };
            let labels = c.get("Labels");
            let project = labels
                .and_then(|l| l.get("com.docker.compose.project"))
                .and_then(Value::as_str)
                .map(|p| clip(p, MAX_NAME));
            let label = |key: &str| labels.and_then(|l| l.get(key)).and_then(Value::as_str);
            let compose = label("com.docker.compose.project.working_dir").map(|dir| Compose {
                dir: PathBuf::from(dir),
                files: label("com.docker.compose.project.config_files")
                    .unwrap_or_default()
                    .split(',')
                    .filter(|f| !f.is_empty())
                    .take(8)
                    .map(PathBuf::from)
                    .collect(),
            });
            Some(Container {
                id: id.to_owned(),
                name: clip(&name, MAX_NAME),
                image: clip(&image, MAX_NAME),
                project,
                compose,
                state: State::parse(c.get("State").and_then(Value::as_str).unwrap_or("")),
                ports: ports(c.get("Ports")),
                started: None,
                sandbox: labels.and_then(|l| l.get(sandbox::LABEL)).is_some(),
                networked: c
                    .get("NetworkSettings")
                    .and_then(|n| n.get("Networks"))
                    .and_then(Value::as_object)
                    .is_some_and(|n| n.keys().any(|k| k != "none")),
            })
        })
        .take(MAX_CONTAINERS)
        .collect();
    found.sort_by(|a, b| (!a.state.running(), &a.name).cmp(&(!b.state.running(), &b.name)));
    found
}

/// The ports of a container's `Ports`: one per host port and protocol (Docker lists a port
/// published on IPv4 and IPv6 twice), sorted, a few dozen at most.
fn ports(list: Option<&Value>) -> Vec<Port> {
    let mut found: Vec<Port> = list
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let number = |key: &str| {
                p.get(key)
                    .and_then(Value::as_u64)
                    .and_then(|n| u16::try_from(n).ok())
            };
            Some(Port {
                public: number("PublicPort"),
                private: number("PrivatePort")?,
                udp: p.get("Type").and_then(Value::as_str) == Some("udp"),
            })
        })
        .take(MAX_PORTS * 4)
        .collect();
    found.sort();
    found.dedup();
    found.truncate(MAX_PORTS);
    found
}

/// The room Docker takes: `None` when it does not answer.
pub fn disk(socket: &Path) -> Option<Disk> {
    match request(socket, "GET", "/system/df", DISK_TIMEOUT) {
        Ok((200, body)) => disk_of(&body),
        _ => None,
    }
}

/// The room of a `/system/df` answer: the images' layers, each container's own layer, each
/// volume Docker could measure (`-1` otherwise), the build cache not shared with an image.
pub fn disk_of(body: &[u8]) -> Option<Disk> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let size = |v: Option<&Value>| v.and_then(Value::as_i64).map_or(0, |n| n.max(0) as u64);
    let sum = |list: &str, of: &dyn Fn(&Value) -> u64| -> u64 {
        value
            .get(list)
            .and_then(Value::as_array)
            .map_or(0, |items| items.iter().map(of).sum())
    };
    Some(Disk {
        images: size(value.get("LayersSize")),
        containers: sum("Containers", &|c| size(c.get("SizeRw"))),
        volumes: sum("Volumes", &|v| {
            size(v.get("UsageData").and_then(|u| u.get("Size")))
        }),
        cache: sum(
            "BuildCache",
            &|b| match b.get("Shared").and_then(Value::as_bool) {
                Some(true) => 0,
                _ => size(b.get("Size")),
            },
        ),
    })
}

/// A container's id as Docker gives it: 64 lowercase hexadecimal digits. Only such an id goes
/// into a request's path.
pub fn valid_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `text` cut to `max` characters.
pub(crate) fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// `method` on `path` (under [`API`]) through the socket, without a body: the status and the
/// body. An error says why the socket could not be asked: absent, refused, closed to this user.
pub fn request(
    socket: &Path,
    method: &str,
    path: &str,
    timeout: Duration,
) -> std::io::Result<(u16, Vec<u8>)> {
    send(socket, method, path, None, timeout)
}

/// As [`request`], with a JSON `body` when there is one.
pub fn send(
    socket: &Path,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout: Duration,
) -> std::io::Result<(u16, Vec<u8>)> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let body = body.unwrap_or_default();
    let kind = match body.is_empty() {
        true => "",
        false => "Content-Type: application/json\r\n",
    };
    let head = format!(
        "{method} {API}{path} HTTP/1.1\r\nHost: docker\r\nUser-Agent: sherlockos\r\n\
         Connection: close\r\n{kind}Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    read_response(BufReader::new(stream))
        .map_err(|why| std::io::Error::new(std::io::ErrorKind::InvalidData, why))
}

/// One line, CRLF or LF, of `MAX_LINE` bytes at most.
fn line(reader: &mut impl BufRead) -> Result<String, &'static str> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', &mut bytes)
        .map_err(|_| "read interrupted")?;
    if bytes.len() > MAX_LINE || !bytes.ends_with(b"\n") {
        return Err("line too long or cut");
    }
    let text = String::from_utf8(bytes).map_err(|_| "not text")?;
    Ok(text.trim_end_matches(['\r', '\n']).to_owned())
}

/// A response: its status line, its headers, its body (`Content-Length`, chunked, or up to
/// the end) within `MAX_BODY`.
pub fn read_response(mut reader: impl BufRead) -> Result<(u16, Vec<u8>), &'static str> {
    let status = line(&mut reader)?;
    let mut parts = status.splitn(3, ' ');
    let (Some(version), Some(code)) = (parts.next(), parts.next()) else {
        return Err("no status");
    };
    if !version.starts_with("HTTP/1.") {
        return Err("not HTTP/1");
    }
    let status: u16 = code.parse().map_err(|_| "invalid status")?;
    let (mut length, mut chunked) = (None, false);
    for n in 0.. {
        if n == MAX_HEADERS {
            return Err("too many headers");
        }
        let header = line(&mut reader)?;
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            return Err("invalid header");
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            let n: usize = value.parse().map_err(|_| "invalid length")?;
            if n > MAX_BODY {
                return Err("response too large");
            }
            length = Some(n);
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            chunked = value.eq_ignore_ascii_case("chunked");
        }
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            let size = line(&mut reader)?;
            let size = size.split(';').next().unwrap_or("").trim();
            if size.len() > 8 {
                return Err("chunk too large");
            }
            let size = usize::from_str_radix(size, 16).map_err(|_| "invalid chunk")?;
            if size == 0 {
                break;
            }
            if body.len() + size > MAX_BODY {
                return Err("response too large");
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader
                .read_exact(&mut body[start..])
                .map_err(|_| "chunk cut")?;
            line(&mut reader)?;
        }
    } else if let Some(length) = length {
        body.resize(length, 0);
        reader.read_exact(&mut body).map_err(|_| "response cut")?;
    } else if status != 204 && status != 304 {
        reader
            .take(MAX_BODY as u64 + 1)
            .read_to_end(&mut body)
            .map_err(|_| "response cut")?;
        if body.len() > MAX_BODY {
            return Err("response too large");
        }
    }
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_response_is_read_whole_chunked_or_bounded() {
        let read = |text: &[u8]| read_response(BufReader::new(text));
        assert_eq!(
            read(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK").unwrap(),
            (200, b"OK".to_vec())
        );
        assert_eq!(
            read(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n[]\r\n0\r\n\r\n")
                .unwrap(),
            (200, b"[]".to_vec())
        );
        assert_eq!(
            read(b"HTTP/1.1 204 No Content\r\n\r\n").unwrap(),
            (204, Vec::new())
        );
        assert!(read(b"SSH-2.0\r\n\r\n").is_err());
        assert!(read(b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n").is_err());
        assert!(read(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nOK").is_err());
    }

    #[test]
    fn the_containers_and_the_room_are_read_from_docker_s_answers() {
        let id = |c: char| c.to_string().repeat(64);
        let body = format!(
            r#"[{{"Id":"{}","Names":["/shop-db-1"],"Image":"postgres:16","State":"exited",
                "Labels":{{"com.docker.compose.project":"shop",
                    "com.docker.compose.project.working_dir":"/home/ana/shop",
                    "com.docker.compose.project.config_files":"/home/ana/shop/compose.yaml,/home/ana/shop/compose.dev.yaml"}}}},
               {{"Id":"{}","Names":["/front-next"],"Image":"sha256:0123456789abcdef0123","State":"running","Labels":{{}},
                "Ports":[{{"IP":"0.0.0.0","PrivatePort":3000,"PublicPort":3000,"Type":"tcp"}},
                         {{"IP":"::","PrivatePort":3000,"PublicPort":3000,"Type":"tcp"}},
                         {{"PrivatePort":9229,"Type":"tcp"}},{{"PrivatePort":99999,"Type":"tcp"}}]}},
               {{"Id":"../../x","Names":["/evil"],"Image":"x","State":"running"}}]"#,
            id('a'),
            id('b')
        );
        let found = containers(body.as_bytes());
        assert_eq!(found.len(), 2, "an id that is not Docker's is left out");
        assert_eq!(found[0].name, "front-next", "running first");
        assert_eq!(found[0].image, "0123456789ab");
        assert_eq!(found[0].state, State::Running);
        assert_eq!(found[1].project.as_deref(), Some("shop"));
        assert_eq!(
            found[1].compose,
            Some(Compose {
                dir: PathBuf::from("/home/ana/shop"),
                files: vec![
                    PathBuf::from("/home/ana/shop/compose.yaml"),
                    PathBuf::from("/home/ana/shop/compose.dev.yaml")
                ],
            })
        );
        assert_eq!(found[0].compose, None);
        assert_eq!(
            found[0].ports,
            [
                Port {
                    public: None,
                    private: 9229,
                    udp: false
                },
                Port {
                    public: Some(3000),
                    private: 3000,
                    udp: false
                },
            ],
            "IPv4 and IPv6 once, the exposed port first"
        );
        assert!(found[1].ports.is_empty());
        assert_eq!(found[1].state, State::Exited);
        assert!(containers(b"{}").is_empty());

        let df = br#"{"LayersSize":4200000000,"Containers":[{"SizeRw":1000},{"SizeRw":500}],
            "Volumes":[{"UsageData":{"Size":2000}},{"UsageData":{"Size":-1}}],
            "BuildCache":[{"Size":300,"Shared":false},{"Size":900,"Shared":true}]}"#;
        assert_eq!(
            disk_of(df),
            Some(Disk {
                images: 4_200_000_000,
                containers: 1500,
                volumes: 2000,
                cache: 300,
            })
        );
        assert_eq!(disk_of(b"nope"), None);
    }
}
