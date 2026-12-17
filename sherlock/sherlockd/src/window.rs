//! Asking the user through the compositor's consent window (lot A-11c, ADR 0031): the
//! [`Consent`] of a session.
//!
//! One connection per request to the compositor's consent socket, `<Wayland socket>-consent`:
//! the request written as one line of JSON, the answer read as one. The connection goes with the
//! request: when the broker stops waiting (`CONSENT_TIMEOUT`), the future that holds it is
//! dropped, the socket closes, and the compositor withdraws the window. The socket's peer must
//! be the compositor of this user ([`peer_is`]: `SO_PEERCRED`, the program's name, and the
//! process that serves the Wayland socket beside it): a process that took the path first gets no
//! question, and grants nothing.
//!
//! Every failure is `Decision::Unavailable`: no socket, a peer that is not the compositor, a
//! connection lost, an answer that cannot be read. Only `"granted"` for this request's id
//! grants.

use std::future::Future;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::broker::{Consent, Decision, PlanDecision, PlanRequest, Request};
use crate::mcp::Level;

/// Bytes of an answer at most: more is not an answer.
const MAX_ANSWER: usize = 1024;
/// The compositor's program name.
const COMPOSITOR: &str = "compositor";

/// The compositor's consent window, at `path`.
#[derive(Debug, Clone)]
pub struct CompositorWindow {
    path: PathBuf,
    /// The program the socket's peer must be (`compositor`; anything in the tests).
    peer: Option<String>,
}

impl CompositorWindow {
    /// The window of the compositor whose socket is at `path`.
    pub fn at(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            peer: Some(COMPOSITOR.to_owned()),
        }
    }

    /// The window of the session: next to the Wayland socket of `XDG_RUNTIME_DIR` and
    /// `WAYLAND_DISPLAY`. `None` outside a Wayland session.
    pub fn of_session() -> Option<Self> {
        let display = PathBuf::from(std::env::var_os("WAYLAND_DISPLAY")?);
        let socket = if display.is_absolute() {
            display
        } else {
            PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join(display)
        };
        let mut name = socket.file_name()?.to_owned();
        name.push("-consent");
        Some(Self::at(&socket.with_file_name(name)))
    }

    /// Where its socket is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The compositor's windows socket, next to this one: `<Wayland socket>-sherlock`, for
    /// the windows server (A-12).
    pub fn windows_socket(&self) -> Option<PathBuf> {
        let name = self.path.file_name()?.to_str()?.strip_suffix("-consent")?;
        Some(self.path.with_file_name(format!("{name}-sherlock")))
    }

    /// The compositor's shell socket, next to this one (ADR 0021), for the clipboard server
    /// (A-26): `<Wayland socket>-shell`.
    pub fn shell_socket(&self) -> Option<PathBuf> {
        let name = self.path.file_name()?.to_str()?.strip_suffix("-consent")?;
        Some(shell_protocol::socket_path(&self.path.with_file_name(name)))
    }

    /// Any process of this user may answer: for the tests, whose fake compositor is the test.
    pub fn trusting_any_program(mut self) -> Self {
        self.peer = None;
        self
    }

    async fn ask_once(&self, request: &Request) -> Option<Decision> {
        let level = match request.level {
            // A read is never asked: refused if it ever is.
            Level::Read => return Some(Decision::Denied),
            Level::Action => "action",
            Level::Destructive => "destructive",
        };
        let stream = UnixStream::connect(&self.path).await.ok()?;
        if !peer_is(&stream, &self.path, self.peer.as_deref()) {
            tracing::error!(path = ?self.path, "consent socket held by another program");
            return None;
        }
        let (read, mut write) = stream.into_split();
        let line = json!({
            "id": request.id,
            "tool": request.tool,
            "level": level,
            "arguments": request.shown,
        });
        write.write_all(format!("{line}\n").as_bytes()).await.ok()?;
        let mut reader = BufReader::new(read).take(MAX_ANSWER as u64);
        let mut answer = String::new();
        reader.read_line(&mut answer).await.ok()?;
        let answer: Value = serde_json::from_str(answer.trim()).ok()?;
        if answer["id"].as_u64() != Some(request.id) {
            return None;
        }
        Some(match answer["decision"].as_str() {
            Some("granted") => Decision::Granted,
            _ => Decision::Denied,
        })
    }
}

impl CompositorWindow {
    /// Sends `line` and reads the one-line answer for `id`.
    async fn exchange(&self, line: &Value, id: u64) -> Option<Value> {
        let stream = UnixStream::connect(&self.path).await.ok()?;
        if !peer_is(&stream, &self.path, self.peer.as_deref()) {
            tracing::error!(path = ?self.path, "consent socket held by another program");
            return None;
        }
        let (read, mut write) = stream.into_split();
        write.write_all(format!("{line}\n").as_bytes()).await.ok()?;
        let mut reader = BufReader::new(read).take(MAX_ANSWER as u64);
        let mut answer = String::new();
        reader.read_line(&mut answer).await.ok()?;
        let answer: Value = serde_json::from_str(answer.trim()).ok()?;
        (answer["id"].as_u64() == Some(id)).then_some(answer)
    }

    /// A plan (lot A-21): `{"id", "plan": [{"tool", "level", "arguments"}]}`, answered
    /// `{"id", "decision", "held": [bool]}`, `held` naming each destructive step whose own
    /// button was held. A compositor that does not know plans closes the connection: nobody
    /// was asked, each call will be.
    async fn ask_plan_once(&self, plan: &PlanRequest) -> Option<PlanDecision> {
        let steps: Vec<Value> = plan
            .steps
            .iter()
            .map(|s| {
                let level = match s.level {
                    Level::Read => "read",
                    Level::Action => "action",
                    Level::Destructive => "destructive",
                };
                json!({ "tool": s.tool, "level": level, "arguments": s.shown })
            })
            .collect();
        let answer = self
            .exchange(&json!({ "id": plan.id, "plan": steps }), plan.id)
            .await?;
        let held: Vec<bool> = (0..plan.steps.len())
            .map(|i| answer["held"].get(i).and_then(Value::as_bool) == Some(true))
            .collect();
        Some(PlanDecision {
            decision: match answer["decision"].as_str() {
                Some("granted") => Decision::Granted,
                _ => Decision::Denied,
            },
            held,
        })
    }
}

impl Consent for CompositorWindow {
    fn ask_plan<'a>(
        &'a mut self,
        plan: &'a PlanRequest,
    ) -> Pin<Box<dyn Future<Output = PlanDecision> + Send + 'a>> {
        Box::pin(async move {
            self.ask_plan_once(plan)
                .await
                .unwrap_or_else(|| PlanDecision::refused(Decision::Unavailable, plan.steps.len()))
        })
    }

    fn ask<'a>(
        &'a mut self,
        request: &'a Request,
    ) -> Pin<Box<dyn Future<Output = Decision> + Send + 'a>> {
        Box::pin(async move {
            self.ask_once(request)
                .await
                .unwrap_or(Decision::Unavailable)
        })
    }
}

/// Whether the peer of `stream`, connected to `socket`, is a process of this user and, when
/// `program` is given, the compositor of `socket`'s Wayland display running `program`: the consent
/// socket here, the windows socket for the windows server (A-12), the shell socket for the
/// clipboard server (A-26).
///
/// The compositor is not dumpable (ADR 0023, lot Q-293): the kernel shows its executable,
/// `/proc/<pid>/exe`, to no other process of the user (`PTRACE_MODE_READ`), and reading it there
/// failed, which refused every action of Sherlock (lot Q-319). So the program is its executable
/// when the kernel shows it (a compositor built by hand, in a window), its name otherwise
/// (`/proc/<pid>/comm`, which the kernel sets at `execve`, readable whatever the dumpability);
/// and the process must also be the one that serves the Wayland socket beside `socket`, the
/// display the user sees: a program of the user that took the path of a private socket first,
/// whatever its name, is not the one that serves `wayland-1`. ADR 0031, amended by lot Q-319, says
/// what this protects against and what it does not.
pub(crate) fn peer_is(stream: &impl AsFd, socket: &Path, program: Option<&str>) -> bool {
    let Ok(peer) = rustix::net::sockopt::socket_peercred(stream) else {
        return false;
    };
    if peer.uid != rustix::process::getuid() {
        return false;
    }
    let Some(program) = program else {
        return true;
    };
    let pid = peer.pid.as_raw_nonzero().get();
    runs(pid, program) && display_of(socket).and_then(|d| server_of(&d)) == Some(pid)
}

/// Whether the process `pid` runs `program`: the name of its executable, or, when the kernel
/// does not show it because the process is not dumpable, the name the kernel gave it at
/// `execve`, cut to 15 bytes as the kernel keeps it.
fn runs(pid: i32, program: &str) -> bool {
    match std::fs::read_link(format!("/proc/{pid}/exe")) {
        Ok(exe) => exe
            .file_name()
            .and_then(|n| n.to_str())
            // A program replaced on disk while it runs (an update) reads ` (deleted)`.
            .is_some_and(|n| n.strip_suffix(" (deleted)").unwrap_or(n) == program),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
            let kept = program.get(..COMM_LENGTH).unwrap_or(program);
            comm.strip_suffix('\n') == Some(kept)
        }
        Err(_) => false,
    }
}

/// Bytes of a process's name the kernel keeps (`TASK_COMM_LEN`, less its NUL).
const COMM_LENGTH: usize = 15;

/// The Wayland socket beside a private socket of the compositor: `wayland-1` for
/// `wayland-1-consent`, `wayland-1-sherlock` and `wayland-1-shell` (`wayland-1-shell.x` for a
/// Wayland socket `wayland-1.x`, `shell_protocol::socket_path`).
fn display_of(socket: &Path) -> Option<PathBuf> {
    let name = socket.file_name()?.to_str()?;
    let suffixes = ["-consent", "-sherlock", shell_protocol::SOCKET_SUFFIX];
    if let Some(display) = suffixes.iter().find_map(|s| name.strip_suffix(s)) {
        return Some(socket.with_file_name(display));
    }
    let (stem, extension) = name.rsplit_once('.')?;
    let stem = stem.strip_suffix(shell_protocol::SOCKET_SUFFIX)?;
    Some(socket.with_file_name(format!("{stem}.{extension}")))
}

/// The process that serves the Unix socket at `path`, as a connection to it says
/// (`SO_PEERCRED`): the one that listens. Never waits: a full backlog is no answer. The
/// connection closes at once; a Wayland compositor sees a client come and go.
fn server_of(path: &Path) -> Option<i32> {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    let socket = rustix::net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )
    .ok()?;
    rustix::net::connect(&socket, &SocketAddrUnix::new(path).ok()?).ok()?;
    let peer = rustix::net::sockopt::socket_peercred(&socket).ok()?;
    Some(peer.pid.as_raw_nonzero().get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wayland_socket_beside_each_private_socket() {
        let display = |s: &str| display_of(Path::new(s));
        let wayland = Some(PathBuf::from("/run/user/1000/wayland-1"));
        assert_eq!(display("/run/user/1000/wayland-1-consent"), wayland);
        assert_eq!(display("/run/user/1000/wayland-1-sherlock"), wayland);
        assert_eq!(display("/run/user/1000/wayland-1-shell"), wayland);
        assert_eq!(
            display("/tmp/wayland.sock-consent"),
            Some(PathBuf::from("/tmp/wayland.sock"))
        );
        assert_eq!(
            display("/tmp/wayland-shell.sock"),
            Some(PathBuf::from("/tmp/wayland.sock"))
        );
        assert_eq!(display("/run/user/1000/wayland-1"), None);
        assert_eq!(display("/run/user/1000/consent"), None);
    }

    /// A Unix address for `path`, made before a `fork`: the child allocates nothing.
    fn address(path: &Path) -> libc::sockaddr_un {
        // SAFETY: an all-zero sockaddr_un is valid: family 0, empty path.
        let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
        address.sun_family = libc::AF_UNIX as libc::sa_family_t;
        let bytes = std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str());
        assert!(bytes.len() < address.sun_path.len(), "{path:?} too long");
        for (to, from) in address.sun_path.iter_mut().zip(bytes) {
            *to = *from as libc::c_char;
        }
        address
    }

    /// A fake compositor in a child process, not dumpable as the real one is since lot Q-293:
    /// it listens on `display` when given, and on `consent`, where it answers `answer` to each
    /// request. Killed when dropped. Its name is the test's thread's, which `fork` copies.
    struct Fake(libc::pid_t);

    impl Fake {
        fn start(consent: &Path, display: Option<&Path>, answer: &'static [u8]) -> Self {
            let consent = address(consent);
            let display = display.map(address);
            let mut ends = [0; 2];
            // SAFETY: `ends` holds the two descriptors pipe(2) writes.
            assert_eq!(unsafe { libc::pipe(ends.as_mut_ptr()) }, 0);
            // SAFETY: the child makes only system calls on memory prepared before the fork,
            // never returns into the test harness, and waits to be killed.
            let child = unsafe { libc::fork() };
            assert!(child >= 0);
            if child == 0 {
                // SAFETY: system calls only, on the addresses and buffers above, which outlive
                // them; the child never leaves this block.
                unsafe {
                    let listen = |address: &libc::sockaddr_un| {
                        let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0);
                        let length = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
                        libc::bind(fd, (address as *const libc::sockaddr_un).cast(), length);
                        libc::listen(fd, 8);
                        fd
                    };
                    libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
                    if let Some(display) = &display {
                        listen(display);
                    }
                    let consent = listen(&consent);
                    libc::write(ends[1], b"r".as_ptr().cast(), 1);
                    let mut request = [0u8; 1024];
                    loop {
                        let connection =
                            libc::accept(consent, std::ptr::null_mut(), std::ptr::null_mut());
                        if connection < 0 {
                            libc::pause();
                            continue;
                        }
                        libc::read(connection, request.as_mut_ptr().cast(), request.len());
                        let (bytes, length) = (answer.as_ptr().cast(), answer.len());
                        libc::send(connection, bytes, length, libc::MSG_NOSIGNAL);
                        libc::close(connection);
                    }
                }
            }
            let mut ready = 0u8;
            // SAFETY: one byte into a valid buffer, from the pipe's reading end; both ends
            // closed after.
            unsafe {
                libc::read(ends[0], (&raw mut ready).cast(), 1);
                libc::close(ends[0]);
                libc::close(ends[1]);
            }
            assert_eq!(ready, b'r', "the fake compositor listens");
            Self(child)
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            // SAFETY: kills and reaps the child forked by `start`.
            unsafe {
                libc::kill(self.0, libc::SIGKILL);
                libc::waitpid(self.0, std::ptr::null_mut(), 0);
            }
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sherlockd-peer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The name of this thread, which a child it forks starts with.
    fn own_name() -> String {
        let comm = std::fs::read_to_string("/proc/thread-self/comm").unwrap();
        comm.trim_end_matches('\n').to_owned()
    }

    const GRANTED: &[u8] = b"{\"id\": 7, \"decision\": \"granted\"}\n";

    fn trash_request() -> Request {
        Request {
            id: 7,
            tool: String::from("mettre_a_la_corbeille"),
            level: Level::Action,
            summary: String::from("{\"chemin\":\"~/Documents/a.txt\"}"),
            shown: String::from("chemin : ~/Documents/a.txt"),
        }
    }

    fn root() -> bool {
        // SAFETY: no argument, no failure.
        unsafe { libc::geteuid() == 0 }
    }

    /// The owner's « Action impossible » (lot Q-319): the compositor is not dumpable since lot
    /// Q-293, so its `/proc/<pid>/exe` is closed to the user's processes, and `sherlockd`, which
    /// named its peer by it, took it for another program: every action was refused. A peer not
    /// dumpable, with the right name, serving the display beside the socket, is the compositor.
    #[tokio::test]
    async fn a_compositor_that_is_not_dumpable_is_asked() {
        let dir = folder("closed");
        let consent = dir.join("wayland-9-consent");
        let fake = Fake::start(&consent, Some(&dir.join("wayland-9")), GRANTED);
        let exe = std::fs::read_link(format!("/proc/{}/exe", fake.0));
        if root() {
            // root holds CAP_SYS_PTRACE: the executable shows, the test binary's.
            return;
        }
        let error = exe.expect_err("the executable of a process not dumpable is closed");
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        let mut window = CompositorWindow {
            path: consent,
            peer: Some(own_name()),
        };
        let decision = window.ask(&trash_request()).await;
        assert_eq!(decision, Decision::Granted);
        drop(fake);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_program_of_another_name_is_not_asked() {
        let dir = folder("named");
        let consent = dir.join("wayland-9-consent");
        let _fake = Fake::start(&consent, Some(&dir.join("wayland-9")), GRANTED);
        let mut window = CompositorWindow::at(&consent);
        assert_eq!(window.ask(&trash_request()).await, Decision::Unavailable);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A program of the user that took the consent socket's path, named as the compositor and
    /// not dumpable, is still not the process that serves the user's display.
    #[tokio::test]
    async fn a_squatter_that_does_not_serve_the_display_is_not_asked() {
        let dir = folder("squatter");
        let consent = dir.join("wayland-9-consent");
        // The display, served by another process: this test.
        let _display = std::os::unix::net::UnixListener::bind(dir.join("wayland-9")).unwrap();
        let _fake = Fake::start(&consent, None, GRANTED);
        let mut window = CompositorWindow {
            path: consent.clone(),
            peer: Some(own_name()),
        };
        assert_eq!(window.ask(&trash_request()).await, Decision::Unavailable);
        // No display at all: not asked either.
        drop(_display);
        let _ = std::fs::remove_file(dir.join("wayland-9"));
        assert_eq!(window.ask(&trash_request()).await, Decision::Unavailable);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
