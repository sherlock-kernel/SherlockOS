//! A private bus for the tests: its own `dbus-daemon`, never the machine's buses.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#![allow(dead_code)]

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// A private bus, its socket in a folder of its own, killed on drop.
pub struct Bus {
    daemon: Child,
    pub address: String,
    dir: PathBuf,
    /// The connections of the fakes, closed before the daemon.
    pub served: Vec<zbus::blocking::Connection>,
}

impl Bus {
    pub fn start(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("phone-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>system</type><listen>unix:dir={}</listen>\
                 <auth>EXTERNAL</auth><policy context=\"default\">\
                 <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                 <allow own=\"*\"/></policy></busconfig>",
                dir.display()
            ),
        )
        .unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon (package dbus-daemon) is needed by these tests");
        let mut address = String::new();
        let stdout = daemon.stdout.take().unwrap();
        BufReader::new(stdout).read_line(&mut address).unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
            dir,
            served: Vec::new(),
        }
    }

    pub fn connect(&self) -> zbus::Connection {
        zbus::block_on(async {
            zbus::connection::Builder::address(self.address.as_str())
                .unwrap()
                .build()
                .await
                .unwrap()
        })
    }

    pub fn connect_blocking(&self) -> zbus::blocking::Connection {
        zbus::blocking::connection::Builder::address(self.address.as_str())
            .unwrap()
            // A service that never answers fails the test instead of hanging it.
            // A reply lost on a loaded runner costs 2 s and a new try (`read`, `act`), not the
            // test.
            .method_timeout(std::time::Duration::from_secs(2))
            .build()
            .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.served.clear();
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub mod bluez;
pub mod notifications;
pub mod obexd;
pub mod telephony;

fn timed_out(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::InputOutput(e) if e.kind() == std::io::ErrorKind::TimedOut)
}

/// A read of a service through the reader: asked again when its reply does not come.
pub fn read(mut call: impl FnMut() -> zbus::Result<zbus::Message>) -> zbus::Result<zbus::Message> {
    for _ in 0..10 {
        match call() {
            Err(error) if timed_out(&error) => continue,
            other => return other,
        }
    }
    call()
}

/// An action asked of a service through the reader: a reply that does not come is not a
/// failure (asking again would act twice); the test waits for its effect.
pub fn act(call: impl FnOnce() -> zbus::Result<zbus::Message>) -> zbus::Result<()> {
    match call() {
        Err(error) if !timed_out(&error) => Err(error),
        _ => Ok(()),
    }
}

/// Waits up to 30 s for `done`.
pub fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !done() {
        assert!(
            std::time::Instant::now() < until,
            "waited too long for {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
