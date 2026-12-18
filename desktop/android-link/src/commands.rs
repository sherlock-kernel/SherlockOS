//! The commands the phone runs on the desktop (ADR 0079, lot AN-11), as KDE Connect's « Run
//! command »: the phone shows the commands the user listed in `phone-commands.conf`
//! (`desktop_config::phone_commands`), none by default, and runs one with a touch; its output
//! comes back to the phone's screen.
//!
//! Only a command of the list runs, by its name: the phone never sends a command line. Each
//! runs as the user, by `/bin/sh -c`, in the home folder, without input, in its own process
//! group, which the phone's « stop » ends.
//!
//! KDE Connect's packets (kdeconnect-kde `plugins/runcommand/runcommandplugin.cpp`):
//!
//! - `kdeconnect.runcommand`, to the phone at the link and when the file changes:
//!   `commandList`, a JSON text `{"<key>": {"name", "command"}}`, and `canAddCommand`;
//! - `kdeconnect.runcommand.request`, from the phone: `requestCommandList`, `key` (run it),
//!   `setup` (its « add a command » button: the file opens on the desktop), `stop`;
//! - `kdeconnect.runcommand.output`, to the phone: `commandStarted` with `command` and `id`,
//!   `commandOutput` with up to 5 lines of `stdout` or `stderr`, `commandFinished` with
//!   `success` and `exitCode`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, SystemTime};

use desktop_config::phone_commands::{self, Command as Listed};
use kdeconnect::{Own, Packet};
use serde_json::{Value as Json, json};

use crate::service::{Command, Event, Peer, Plugin};

pub const LIST: &str = "kdeconnect.runcommand";
pub const REQUEST: &str = "kdeconnect.runcommand.request";
pub const OUTPUT: &str = "kdeconnect.runcommand.output";

/// Lines a packet of output, as kdeconnect-kde sends them.
const LINES: usize = 5;
/// The most lines of a command sent to the phone, and the longest line, in characters.
pub const MAX_LINES: usize = 2000;
pub const MAX_LINE: usize = 1000;
/// How often the file is looked at.
const WATCH: Duration = Duration::from_secs(2);

/// Opens the file of the commands for the user to edit.
pub type Opener = Box<dyn Fn(&Path) + Send>;

/// The plugin.
pub struct Commands {
    file: Option<PathBuf>,
    home: PathBuf,
    open: Option<Opener>,
    jobs: Option<Sender<Job>>,
}

enum Job {
    Linked(Peer),
    Request(String, Packet),
    Gone(String),
    Finished(u32),
}

impl Commands {
    /// The commands of `file`, run in `home`; `open` shows the file when the phone asks to add
    /// one.
    pub fn new(file: Option<PathBuf>, home: PathBuf, open: Opener) -> Commands {
        Commands {
            file,
            home,
            open: Some(open),
            jobs: None,
        }
    }

    /// The commands of the session: `phone-commands.conf` in the desktop's settings, run in the
    /// home folder, opened by `xdg-open`.
    pub fn session() -> Commands {
        let file = phone_commands::config_file(|key| std::env::var_os(key));
        let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from);
        Commands::new(file, home, Box::new(open_with_xdg))
    }

    fn job(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

fn open_with_xdg(path: &Path) {
    match std::process::Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        // Reaped by a thread: no zombie while the service runs.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => tracing::warn!(%error, "the phone's commands not opened"),
    }
}

impl Plugin for Commands {
    fn incoming(&self) -> &'static [&'static str] {
        &[REQUEST]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[LIST, OUTPUT]
    }

    fn start(&mut self, _own: Arc<Own>, events: Sender<Event>) {
        let Some(open) = self.open.take() else {
            return;
        };
        let (jobs, receiver) = channel();
        let worker = Worker {
            file: self.file.clone(),
            home: self.home.clone(),
            open,
            events,
            jobs: jobs.clone(),
            linked: Vec::new(),
            running: Vec::new(),
            next: 0,
            seen: None,
        };
        self.jobs = Some(jobs);
        std::thread::spawn(move || worker.run(&receiver));
    }

    fn linked(&mut self, peer: &Peer) {
        self.job(Job::Linked(peer.clone()));
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        self.job(Job::Request(peer.id.clone(), packet));
    }

    fn unlinked(&mut self, device_id: &str) {
        self.job(Job::Gone(device_id.to_owned()));
    }

    fn unpaired(&mut self, device_id: &str) {
        self.job(Job::Gone(device_id.to_owned()));
    }
}

/// A command running: the phone that asked it, its id, its process group.
struct Running {
    device: String,
    id: u32,
    group: i32,
}

struct Worker {
    file: Option<PathBuf>,
    home: PathBuf,
    open: Opener,
    events: Sender<Event>,
    jobs: Sender<Job>,
    linked: Vec<String>,
    running: Vec<Running>,
    next: u32,
    /// The file's modification time when last read.
    seen: Option<Option<SystemTime>>,
}

/// The list as the phone reads it: a JSON text, keyed by the commands' names.
pub fn list_packet(commands: &[Listed]) -> Packet {
    let list: BTreeMap<&str, Json> = commands
        .iter()
        .map(|c| {
            (
                c.name.as_str(),
                json!({"name": c.name, "command": c.command}),
            )
        })
        .collect();
    let text = serde_json::to_string(&list).unwrap_or_else(|_| "{}".into());
    Packet::with(LIST, json!({"commandList": text, "canAddCommand": true}))
}

impl Worker {
    fn send(&self, device: &str, packet: Packet) {
        let _ = self
            .events
            .send(Event::Command(Command::Send(device.to_owned(), packet)));
    }

    fn commands(&self) -> Vec<Listed> {
        let Some(file) = &self.file else {
            return Vec::new();
        };
        phone_commands::read(file).unwrap_or_else(|error| {
            tracing::warn!(%error, "the phone's commands not read");
            Vec::new()
        })
    }

    fn modified(&self) -> Option<SystemTime> {
        let file = self.file.as_ref()?;
        std::fs::metadata(file).and_then(|m| m.modified()).ok()
    }

    fn send_list(&self, device: &str) {
        self.send(device, list_packet(&self.commands()));
    }

    fn run(mut self, jobs: &Receiver<Job>) {
        self.seen = Some(self.modified());
        loop {
            match jobs.recv_timeout(WATCH) {
                Ok(job) => self.handle(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            // The list changed: the phones linked get it again.
            let modified = self.modified();
            if self.seen != Some(modified) {
                self.seen = Some(modified);
                for device in &self.linked {
                    self.send_list(device);
                }
            }
        }
        for running in &self.running {
            terminate(running.group);
        }
    }

    fn handle(&mut self, job: Job) {
        match job {
            Job::Linked(peer) => {
                self.linked.retain(|d| *d != peer.id);
                self.send_list(&peer.id);
                self.linked.push(peer.id);
            }
            Job::Gone(device) => self.linked.retain(|d| *d != device),
            Job::Finished(id) => self.running.retain(|r| r.id != id),
            Job::Request(device, packet) => {
                let body = &packet.body;
                if body.get("requestCommandList").and_then(Json::as_bool) == Some(true) {
                    self.send_list(&device);
                } else if let Some(key) = body.get("key").and_then(Json::as_str) {
                    self.start(&device, key);
                } else if body.get("setup").is_some() {
                    self.setup();
                } else if body.get("stop").is_some() {
                    for running in self.running.iter().filter(|r| r.device == device) {
                        terminate(running.group);
                    }
                }
            }
        }
    }

    /// The phone's « add a command »: the file, made with its explanation when missing, opens
    /// on the desktop.
    fn setup(&self) {
        let Some(file) = &self.file else {
            return;
        };
        if !file.exists() {
            let made = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(file, header()));
            if let Err(error) = made {
                tracing::warn!(%error, "the phone's commands file not made");
                return;
            }
        }
        (self.open)(file);
    }

    fn start(&mut self, device: &str, key: &str) {
        let Some(listed) = self.commands().into_iter().find(|c| c.name == key) else {
            tracing::warn!(key, "the phone asked a command that is not listed");
            return;
        };
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        let spawned = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(&listed.command)
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                tracing::warn!(%error, name = listed.name, "the phone's command not started");
                return;
            }
        };
        tracing::info!(name = listed.name, "a command run from the phone");
        self.send(
            device,
            Packet::with(
                OUTPUT,
                json!({"commandStarted": true, "command": listed.command, "id": id}),
            ),
        );
        let group = i32::try_from(child.id()).unwrap_or(0);
        self.running.push(Running {
            device: device.to_owned(),
            id,
            group,
        });
        let readers = [
            child
                .stdout
                .take()
                .map(|out| self.reader(device, id, out, "stdout")),
            child
                .stderr
                .take()
                .map(|err| self.reader(device, id, err, "stderr")),
        ];
        let (events, jobs, device) = (self.events.clone(), self.jobs.clone(), device.to_owned());
        std::thread::spawn(move || {
            let packet = finished(&mut child, id, readers);
            let _ = events.send(Event::Command(Command::Send(device, packet)));
            let _ = jobs.send(Job::Finished(id));
        });
    }

    /// A thread sending the lines of `stream` to the phone, `LINES` a packet.
    fn reader(
        &self,
        device: &str,
        id: u32,
        stream: impl Read + Send + 'static,
        channel: &'static str,
    ) -> std::thread::JoinHandle<()> {
        let (events, device) = (self.events.clone(), device.to_owned());
        std::thread::spawn(move || {
            let send = |lines: &mut Vec<String>| {
                let mut body = json!({"commandOutput": true, "stdout": [], "stderr": [], "id": id});
                body[channel] = json!(std::mem::take(lines));
                let packet = Packet::with(OUTPUT, body);
                let _ = events.send(Event::Command(Command::Send(device.clone(), packet)));
            };
            let mut lines = Vec::new();
            let mut sent = 0;
            for line in BufReader::new(stream).split(b'\n') {
                let Ok(line) = line else {
                    break;
                };
                // Read to the end, so the command never blocks on a full pipe.
                if sent >= MAX_LINES {
                    continue;
                }
                let line = String::from_utf8_lossy(&line);
                lines.push(line.trim_end_matches('\r').chars().take(MAX_LINE).collect());
                sent += 1;
                if lines.len() == LINES {
                    send(&mut lines);
                }
            }
            if !lines.is_empty() {
                send(&mut lines);
            }
        })
    }
}

/// Waits for the command and its output; the packet of its end.
fn finished(
    child: &mut Child,
    id: u32,
    readers: [Option<std::thread::JoinHandle<()>>; 2],
) -> Packet {
    let status = child.wait();
    for reader in readers.into_iter().flatten() {
        let _ = reader.join();
    }
    let code = match &status {
        Ok(status) => status
            .code()
            .or_else(|| status.signal().map(|s| 128 + s))
            .unwrap_or(-1),
        Err(_) => -1,
    };
    Packet::with(
        OUTPUT,
        json!({"commandFinished": true, "success": code == 0, "exitCode": code, "id": id}),
    )
}

/// Ends a command and what it started.
fn terminate(group: i32) {
    if group <= 1 {
        return;
    }
    // SAFETY: kill only sends a signal; the negative number names the process group the
    // command was started in (`process_group(0)`), which no other program shares.
    let _ = unsafe { libc::kill(-group, libc::SIGTERM) };
}

/// The explanation at the top of a new file, in the user's language, and an example to
/// uncomment.
pub fn header() -> String {
    let explanation = sherlock_ui::t!("android-commands-file");
    let example = sherlock_ui::t!("android-commands-example");
    let mut text: String = explanation
        .lines()
        .map(|line| format!("# {line}\n"))
        .collect();
    text.push_str(&format!("# {example} = loginctl lock-session\n"));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_a_json_text_keyed_by_names() {
        let packet = list_packet(&[Listed {
            name: "Veille".into(),
            command: "systemctl suspend".into(),
        }]);
        assert_eq!(packet.kind, LIST);
        assert_eq!(packet.body["canAddCommand"], true);
        let text = packet.body["commandList"].as_str().unwrap();
        let list: Json = serde_json::from_str(text).unwrap();
        assert_eq!(list["Veille"]["command"], "systemctl suspend");
        assert_eq!(list_packet(&[]).body["commandList"], "{}");
    }

    #[test]
    fn the_header_is_only_comments() {
        let header = header();
        assert!(header.lines().count() >= 2);
        assert!(header.lines().all(|l| l.starts_with("# ")));
        assert!(phone_commands::parse(&header).is_empty());
    }
}
