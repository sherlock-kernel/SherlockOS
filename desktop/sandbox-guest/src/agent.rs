//! The guest's server: in the sandbox's VM, the entrypoint of its image. It runs the commands the
//! host asks for, behind the sandbox's key, with a terminal (a shell in Inquiry) or with pipes (a
//! command whose output and code are read: the CLI's `run`, Sherlock's tools).
//!
//! krun refuses `podman exec`, which would run on the host beside the VM rather than in it: this
//! is the way in. The port it listens on is published by Podman on the host's `127.0.0.1` only,
//! and the key is the sandbox's own, random, kept in the container's environment (readable by
//! the user only, who owns the rootless Podman).

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use crate::wire::{self, Kind, Request, Status};

/// How long the host has to say who it is.
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// After a command ended, how long its output may still come (a child that kept the terminal).
const OUTPUT_GRACE: Duration = Duration::from_millis(500);
/// After the host left, how long a command has between `SIGHUP` and `SIGKILL`.
const HANGUP_GRACE: Duration = Duration::from_secs(3);
/// One read of a command's output.
const CHUNK: usize = 32 * 1024;

/// Serves the host on `listener` until it closes, each connection in a thread of its own.
pub fn serve(listener: TcpListener, key: Vec<u8>, waits: Waits) {
    let key = Arc::new(key);
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let key = Arc::clone(&key);
        let waits = waits.clone();
        thread::spawn(move || {
            if let Err(e) = handle(stream, &key, &waits) {
                log(&format!("connection: {e}"));
            }
        });
    }
}

/// The most of a refused request read before closing.
const REFUSED_READ: u64 = 1 << 20;
/// The most of the host's input read after the command's end, before closing: past it, the
/// connection is reset, and the host reads the end it was sent.
const ENDED_READ: u64 = 1 << 20;

/// Says why the host is refused (its key, its command), then reads what it sent after, to its
/// end or `REFUSED_READ`, before closing: unread, it would make the close a reset, and the host
/// writing its request or its input would see a broken pipe rather than the refusal.
fn refuse(mut stream: &TcpStream, why: &[u8]) -> io::Result<()> {
    wire::write_frame(&mut stream, Kind::Error, why)?;
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(HELLO_TIMEOUT));
    let _ = io::copy(&mut stream.take(REFUSED_READ), &mut io::sink());
    Ok(())
}

/// Writes a line on the guest's standard error: the sandbox's log, `podman logs`.
pub fn log(line: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "sherlockos-sandbox-guest: {line}");
}

fn handle(mut stream: TcpStream, key: &[u8], waits: &Waits) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(HELLO_TIMEOUT))?;
    // The guest speaks first: the host sends nothing before the whole way to the VM is open
    // (bytes sent through krun's socket path before the guest accepted were lost).
    stream.write_all(wire::MAGIC)?;
    let mut magic = [0u8; 4];
    stream.read_exact(&mut magic)?;
    if &magic != wire::MAGIC {
        return Ok(());
    }
    match wire::read_frame(&mut stream)? {
        Some((Kind::Hello, given)) if wire::same_key(&given, key) => {}
        _ => return refuse(&stream, b"key refused"),
    }
    let request = match wire::read_frame(&mut stream)? {
        Some((Kind::Spawn, bytes)) => Request::decode(&bytes)?,
        _ => return Ok(()),
    };
    stream.set_read_timeout(None)?;
    let out = Arc::new(Mutex::new(stream.try_clone()?));
    let running = match spawn(&request, waits) {
        Ok(running) => running,
        Err(e) => {
            let program = request.argv.first().map_or("the shell", String::as_str);
            return refuse(&stream, format!("{program}: {e}").as_bytes());
        }
    };
    let Running {
        pid,
        input,
        outputs,
        pty,
        ended,
    } = running;
    let finished = Arc::new(AtomicBool::new(false));

    // The outputs, each read in its thread; the end once the command is waited and they ran dry.
    let (dry, outputs_done) = mpsc::channel::<()>();
    let count = outputs.len();
    for (kind, mut output) in outputs {
        let out = Arc::clone(&out);
        let dry = dry.clone();
        thread::spawn(move || {
            let mut buffer = vec![0u8; CHUNK];
            loop {
                match output.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        if !send(&out, kind, &buffer[..n]) {
                            break;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    // A terminal whose last holder closed answers EIO.
                    Err(_) => break,
                }
            }
            let _ = dry.send(());
        });
    }
    drop(dry);
    // Rings once the end is sent, for the loop below that waits on the connection.
    let (ring, bell) = UnixStream::pair()?;
    {
        let out = Arc::clone(&out);
        let finished = Arc::clone(&finished);
        thread::spawn(move || {
            let status = ended.recv().unwrap_or(Status::Signal(libc::SIGKILL));
            finished.store(true, Ordering::SeqCst);
            for _ in 0..count {
                if outputs_done.recv_timeout(OUTPUT_GRACE).is_err() {
                    break;
                }
            }
            send(&out, Kind::Exit, &status.encode());
            // Only the writing side: shut for reading, the connection would stop telling the
            // host it has room, and a host still sending its input would wait on a closed
            // window until the kernel dropped the connection, a minute or two later.
            if let Ok(stream) = out.lock() {
                let _ = stream.shutdown(Shutdown::Write);
            }
            let _ = (&ring).write_all(&[1]);
        });
    }

    // What the host sends, until it leaves; after the end, until it leaves, `ENDED_READ` or
    // `HELLO_TIMEOUT` without a byte.
    let mut input = Some(input);
    let mut polled = Polled {
        stream: &stream,
        bell: &bell,
        left: None,
    };
    loop {
        if polled.left.is_some() {
            // Ended: nothing reads the input any more.
            input = None;
        }
        match wire::read_frame(&mut polled) {
            Ok(Some((Kind::Stdin, data))) => {
                if let Some(writer) = input.as_mut()
                    && writer
                        .write_all(&data)
                        .and_then(|()| writer.flush())
                        .is_err()
                {
                    input = None;
                }
            }
            Ok(Some((Kind::StdinEnd, _))) => {
                if pty.is_some() {
                    // A terminal's end of file is its EOF character, as a key would type it.
                    if let Some(writer) = input.as_mut() {
                        let _ = writer.write_all(&[4]);
                    }
                } else {
                    input = None;
                }
            }
            Ok(Some((Kind::Resize, size))) => {
                if let (Some(master), Some((cols, rows))) = (&pty, wire::decode_size(&size)) {
                    resize(master, cols, rows);
                }
            }
            Ok(Some((Kind::Signal, signal))) => {
                if let Ok(bytes) = <[u8; 4]>::try_from(signal.as_slice()) {
                    let signal = i32::from_be_bytes(bytes);
                    if matches!(
                        signal,
                        libc::SIGINT | libc::SIGTERM | libc::SIGKILL | libc::SIGHUP
                    ) {
                        kill_group(pid, signal);
                    }
                }
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
    if !finished.load(Ordering::SeqCst) {
        // The host left first: the command goes as a terminal's would.
        kill_group(pid, libc::SIGHUP);
        let finished = Arc::clone(&finished);
        thread::spawn(move || {
            thread::sleep(HANGUP_GRACE);
            if !finished.load(Ordering::SeqCst) {
                kill_group(pid, libc::SIGKILL);
            }
        });
    }
    Ok(())
}

/// Sends a frame; `false` once the host is gone.
/// Reads the host's connection once it has bytes. Under krun (TSI, the VM's sockets carried by
/// the VMM) a thread blocked in `recv` holds the socket, and the output the other threads send
/// waits for it: the command's output stayed unsent until the host typed. `poll` holds nothing.
struct Polled<'a> {
    stream: &'a TcpStream,
    /// Rings once the command's end is sent.
    bell: &'a UnixStream,
    /// Once it rang: how much more is read.
    left: Option<u64>,
}

impl Read for Polled<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut fds = [
            libc::pollfd {
                fd: self.stream.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: self.bell.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        loop {
            let (count, timeout) = match self.left {
                None => (2, -1),
                Some(0) => return Ok(0),
                Some(_) => (1, HELLO_TIMEOUT.as_millis() as i32),
            };
            // SAFETY: `count` valid `pollfd`s, for descriptors alive for the call.
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), count, timeout) };
            if ready < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if ready == 0 {
                // A host that neither sends nor leaves after the end.
                return Ok(0);
            }
            if self.left.is_none() && fds[1].revents != 0 {
                self.left = Some(ENDED_READ);
            }
            if fds[0].revents != 0 {
                break;
            }
        }
        let mut stream = self.stream;
        let room = match self.left {
            Some(left) => buffer
                .len()
                .min(usize::try_from(left).unwrap_or(usize::MAX)),
            None => buffer.len(),
        };
        let read = stream.read(&mut buffer[..room])?;
        if let Some(left) = self.left.as_mut() {
            *left = left.saturating_sub(read as u64);
        }
        Ok(read)
    }
}

fn send(out: &Mutex<TcpStream>, kind: Kind, payload: &[u8]) -> bool {
    match out.lock() {
        Ok(mut stream) => wire::write_frame(&mut *stream, kind, payload).is_ok(),
        Err(_) => false,
    }
}

/// A command started: its process group, where its input goes, its outputs, its terminal.
struct Running {
    pid: i32,
    input: Box<dyn Write + Send>,
    outputs: Vec<(Kind, Box<dyn Read + Send>)>,
    pty: Option<OwnedFd>,
    ended: mpsc::Receiver<Status>,
}

/// The program asked, or the image's shell; the image's environment without the key.
fn command(request: &Request) -> Command {
    let argv = match request.argv.is_empty() {
        true => vec![shell().to_owned()],
        false => request.argv.clone(),
    };
    let mut command = Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .env_remove(wire::KEY_VAR)
        .env_remove(wire::FIXED_MOUNTS_VAR);
    if request.tty.is_some() {
        command.env("TERM", "xterm-256color");
    }
    for (key, value) in &request.env {
        command.env(key, value);
    }
    if let Some(cwd) = &request.cwd {
        command.current_dir(cwd);
    }
    command
}

/// bash when the image has it, sh otherwise.
pub fn shell() -> &'static str {
    match std::path::Path::new("/bin/bash").exists() {
        true => "/bin/bash",
        false => "/bin/sh",
    }
}

fn spawn(request: &Request, waits: &Waits) -> io::Result<Running> {
    let mut command = command(request);
    match request.tty {
        Some((cols, rows)) => {
            let (master, slave) = open_pty(cols, rows)?;
            command
                .stdin(Stdio::from(slave.try_clone()?))
                .stdout(Stdio::from(slave.try_clone()?))
                .stderr(Stdio::from(slave));
            // SAFETY: between fork and exec, only async-signal-safe calls: setsid, and ioctl on
            // the descriptor 0 the terminal was just made.
            unsafe {
                command.pre_exec(|| {
                    if libc::setsid() < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    if libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let (pid, ended) = waits.spawn(&mut command)?;
            // The parent's copies of the terminal's side go with the command.
            drop(command);
            let reader = File::from(master.try_clone()?);
            let writer = File::from(master.try_clone()?);
            Ok(Running {
                pid,
                input: Box::new(writer),
                outputs: vec![(Kind::Stdout, Box::new(reader))],
                pty: Some(master),
                ended,
            })
        }
        None => {
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            // SAFETY: setsid is async-signal-safe; the command leads a process group of its
            // own, which `Signal` and the host's leaving reach whole.
            unsafe {
                command.pre_exec(|| match libc::setsid() {
                    -1 => Err(io::Error::last_os_error()),
                    _ => Ok(()),
                });
            }
            let mut child = None;
            let (pid, ended) = waits.spawn_with(&mut command, &mut child)?;
            let child = child.ok_or_else(|| io::Error::other("no child"))?;
            let mut child = child;
            let input = child
                .stdin
                .take()
                .ok_or_else(|| io::Error::other("no stdin"))?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("no stdout"))?;
            let stderr = child
                .stderr
                .take()
                .ok_or_else(|| io::Error::other("no stderr"))?;
            Ok(Running {
                pid,
                input: Box::new(input),
                outputs: vec![
                    (Kind::Stdout, Box::new(stdout)),
                    (Kind::Stderr, Box::new(stderr)),
                ],
                pty: None,
                ended,
            })
        }
    }
}

/// A terminal of that size: its master side, and the side the command gets (the engine gives
/// one to `podman pull`, lot L-21).
pub fn open_pty(cols: u16, rows: u16) -> io::Result<(OwnedFd, OwnedFd)> {
    let mut master = -1;
    let mut slave = -1;
    let size = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: openpty writes two descriptors into the integers given; no name buffer, no
    // termios, the size read only.
    let done = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            &size,
        )
    };
    if done < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openpty succeeded: both are open descriptors that nothing else owns.
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    for fd in [&master, &slave] {
        // SAFETY: fcntl on a descriptor owned above; the commands spawned do not inherit it
        // (std dups the slave onto 0, 1, 2 itself).
        unsafe {
            libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC);
        }
    }
    Ok((master, slave))
}

fn resize(master: &OwnedFd, cols: u16, rows: u16) {
    let size = libc::winsize {
        ws_row: rows.max(1),
        ws_col: cols.max(1),
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: TIOCSWINSZ reads a winsize from the pointer, on the terminal's master we own.
    unsafe {
        libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ, &size);
    }
}

fn kill_group(pid: i32, signal: i32) {
    if pid > 1 {
        // SAFETY: kill only sends a signal; the group is the command's own (setsid).
        unsafe {
            libc::kill(-pid, signal);
        }
    }
}

/// Who waits for the commands. In the VM the guest adopts every orphan (it is the image's
/// first process) and one reaper waits for all: a status it reads for a command is handed to
/// that command's connection. In a test, among other children of the test's process, each
/// command is waited alone.
#[derive(Clone)]
pub struct Waits(Arc<WaitsMode>);

/// The reaper's book: who waits for which process, and how many were started, so the reaper
/// with no child sleeps until the next one instead of polling (each command answered up to
/// 100 ms late before lot L-22).
#[derive(Default)]
struct Reaped {
    waiting: HashMap<i32, mpsc::Sender<Status>>,
    started: u64,
}

/// `CAP_SYS_ADMIN` (`linux/capability.h`): mount, unmount, and much else.
const CAP_SYS_ADMIN: libc::c_ulong = 21;

/// Keeps the sandbox's mounts as they were made (lot L-34): `CAP_SYS_ADMIN` dropped from the
/// bounding set, so that neither the agent nor any command it starts, root in the VM, may
/// unmount the read-only `.git` to write beneath it, nor mount anything. A user namespace
/// made by a command gets the capability back only over mounts it cannot take away (the
/// kernel locks those it inherits). Said in the journal: done, or why not.
pub fn fix_mounts() -> io::Result<()> {
    // SAFETY: prctl with integer arguments.
    let dropped = unsafe { libc::prctl(libc::PR_CAPBSET_DROP, CAP_SYS_ADMIN, 0, 0, 0) };
    if dropped != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above; a later execve gives no capability back.
    unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    }
    Ok(())
}

/// Whether this process holds `CAP_SYS_ADMIN` now (`CapEff` of `/proc/self/status`): a user
/// of the image without it cannot unmount anything, the drop refused or not.
pub fn holds_sys_admin() -> bool {
    std::fs::read_to_string("/proc/self/status").is_ok_and(|status| effective(&status, 21))
}

/// Whether capability `bit` is in the `CapEff` line of `status`.
pub fn effective(status: &str, bit: u32) -> bool {
    status
        .lines()
        .find_map(|l| l.strip_prefix("CapEff:"))
        .and_then(|hex| u64::from_str_radix(hex.trim(), 16).ok())
        .is_some_and(|caps| caps >> bit & 1 == 1)
}

enum WaitsMode {
    PerCommand,
    Reaper(Mutex<Reaped>, Condvar),
}

impl Waits {
    /// Each command waited alone: the way of a process with other children.
    pub fn per_command() -> Self {
        Self(Arc::new(WaitsMode::PerCommand))
    }

    /// The guest as the image's first process: it adopts the orphans and reaps them all.
    pub fn reaper() -> Self {
        // SAFETY: prctl with an integer argument; the orphans of the commands come to the
        // guest instead of the VM's init, and are reaped below.
        unsafe {
            libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0);
        }
        let waits = Self(Arc::new(WaitsMode::Reaper(
            Mutex::new(Reaped::default()),
            Condvar::new(),
        )));
        let reaper = waits.clone();
        thread::spawn(move || reaper.reap());
        waits
    }

    fn spawn(&self, command: &mut Command) -> io::Result<(i32, mpsc::Receiver<Status>)> {
        let mut child = None;
        let spawned = self.spawn_with(command, &mut child)?;
        // The pipes' ends, if any, are not wanted: a terminal's command has none.
        drop(child);
        Ok(spawned)
    }

    /// Starts the command and arranges for its status; the child is given back for its pipes.
    fn spawn_with(
        &self,
        command: &mut Command,
        child: &mut Option<std::process::Child>,
    ) -> io::Result<(i32, mpsc::Receiver<Status>)> {
        let (tell, ended) = mpsc::channel();
        match &*self.0 {
            WaitsMode::PerCommand => {
                let spawned = command.spawn()?;
                let pid = spawned.id() as i32;
                *child = Some(spawned);
                thread::spawn(move || {
                    let _ = tell.send(wait_pid(pid));
                });
                Ok((pid, ended))
            }
            WaitsMode::Reaper(book, started) => {
                // Held while spawning: the reaper cannot hand out this command's status before
                // it is registered.
                let mut book = book.lock().map_err(|_| io::Error::other("poisoned"))?;
                let spawned = command.spawn()?;
                let pid = spawned.id() as i32;
                *child = Some(spawned);
                book.waiting.insert(pid, tell);
                book.started += 1;
                started.notify_all();
                Ok((pid, ended))
            }
        }
    }

    fn reap(&self) {
        let WaitsMode::Reaper(book, started) = &*self.0 else {
            return;
        };
        loop {
            let seen = book.lock().map_or(0, |book| book.started);
            let mut raw = 0;
            // SAFETY: waitpid writes the status into the integer given.
            let pid = unsafe { libc::waitpid(-1, &mut raw, 0) };
            if pid < 0 {
                // No child at all for now: asleep until one is started (or an orphan comes,
                // seen within the second).
                if let Ok(book) = book.lock() {
                    let _ = started.wait_timeout_while(book, Duration::from_secs(1), |book| {
                        book.started == seen
                    });
                }
                continue;
            }
            let status = decode_status(raw);
            if let Ok(mut book) = book.lock()
                && let Some(tell) = book.waiting.remove(&pid)
            {
                let _ = tell.send(status);
            }
        }
    }
}

fn wait_pid(pid: i32) -> Status {
    loop {
        let mut raw = 0;
        // SAFETY: waitpid writes the status into the integer given, for our own child.
        let done = unsafe { libc::waitpid(pid, &mut raw, 0) };
        if done == pid {
            return decode_status(raw);
        }
        if done < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return Status::Signal(libc::SIGKILL);
        }
    }
}

fn decode_status(raw: i32) -> Status {
    match libc::WIFSIGNALED(raw) {
        true => Status::Signal(libc::WTERMSIG(raw)),
        false => Status::Code(libc::WEXITSTATUS(raw)),
    }
}

/// The image's own command, kept running beside the guest (a server the sandbox is for): its
/// output is the sandbox's log.
pub fn run_service(argv: &[String], waits: &Waits) -> io::Result<()> {
    let Some((program, args)) = argv.split_first() else {
        return Ok(());
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .env_remove(wire::KEY_VAR)
        .env_remove(wire::FIXED_MOUNTS_VAR);
    let (_, ended) = waits.spawn(&mut command)?;
    let program = program.clone();
    thread::spawn(move || {
        if let Ok(status) = ended.recv() {
            log(&format!("{program} ended: {}", status.code()));
        }
    });
    Ok(())
}
