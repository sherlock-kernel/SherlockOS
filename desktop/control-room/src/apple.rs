//! The « Appareils Apple » page's view of the sharing agent (lot AD-07, ADR 0072,
//! `docs/apple-devices.md`). The page is shown only while the agent says the card can: its file
//! `$XDG_RUNTIME_DIR/sherlockos-share/available`, read without waking anything. The page then
//! reads the agent's properties on the session bus (`org.sherlockos.Share1`), each call in a task
//! with a time limit, and asks it to open or close the receiving window. Nothing here touches the
//! card: the agent and `owlyd` do.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iced::Task;
use zbus::zvariant::OwnedValue;

/// The agent on the session bus.
const NAME: &str = "org.sherlockos.Share1";
const PATH: &str = "/org/sherlockos/Share1";

/// Longest wait for a call.
const TIMEOUT: Duration = Duration::from_secs(5);

/// What the agent says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// `closed`, `asking`, `starting`, `open`, `receiving`, `finishing`, `restoring`, `sending`,
    /// `checking`, `unavailable`.
    pub state: String,
    /// When the window closes, in seconds since the epoch; 0 when it is not open.
    pub until: u64,
    /// The Wi-Fi is down while the window is open.
    pub wifi_cut: bool,
    /// What the card can: `ready`, `ready-wifi-cut`, or why not.
    pub card: String,
}

impl Read {
    /// A window is open, or opening, or a sending is under way: « Arrêter » rather than
    /// « Recevoir ».
    pub fn busy(&self) -> bool {
        matches!(
            self.state.as_str(),
            "asking" | "starting" | "open" | "receiving" | "finishing" | "restoring" | "sending"
        )
    }

    /// The seconds left of the window at `now`.
    pub fn left(&self, now: SystemTime) -> Option<u64> {
        let now = now.duration_since(UNIX_EPOCH).ok()?.as_secs();
        (self.until > now).then(|| self.until - now)
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Read again: the page opens, or a tick while it is shown.
    Tick,
    Read(Option<Read>),
    Receive,
    Stop,
    /// A call ended.
    Done,
}

/// The page's state.
#[derive(Debug)]
pub struct Apple {
    /// The agent's file; `None` without `XDG_RUNTIME_DIR` (never shown).
    pub marker: Option<PathBuf>,
    /// The file was there at the last look.
    pub available: bool,
    pub read: Option<Read>,
    /// The name the devices see: the computer's (`owly` takes the host name).
    pub name: String,
}

impl Default for Apple {
    fn default() -> Self {
        let marker = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join("sherlockos-share").join("available"));
        let mut apple = Self {
            marker,
            available: false,
            read: None,
            name: host_name(),
        };
        apple.look();
        apple
    }
}

impl Apple {
    /// The page is shown in the sidebar.
    pub fn found(&self) -> bool {
        self.available
    }

    /// Looks for the agent's file again.
    pub fn look(&mut self) {
        self.available = self.marker.as_ref().is_some_and(|marker| marker.exists());
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            // Without AirDrop too: « Recevoir » opens Quick Share's window alone (lot AN-13),
            // whose state the agent says when it runs.
            Msg::Tick => {
                self.look();
                Task::perform(read(), Msg::Read)
            }
            Msg::Read(read) => {
                self.read = read;
                Task::none()
            }
            Msg::Receive => Task::perform(call("Receive"), |()| Msg::Done),
            Msg::Stop => Task::perform(call("Stop"), |()| Msg::Done),
            Msg::Done => Task::perform(read(), Msg::Read),
        }
    }
}

/// The computer's name, as the kernel has it.
fn host_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

/// The session bus, with the time limit.
async fn bus() -> zbus::Result<zbus::Connection> {
    zbus::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()
        .await
}

/// The agent's properties, when it runs: never started from here.
async fn read() -> Option<Read> {
    let bus = bus().await.ok()?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await.ok()?;
    let name = zbus::names::BusName::try_from(NAME).ok()?;
    if !dbus.name_has_owner(name).await.ok()? {
        return None;
    }
    let reply = bus
        .call_method(
            Some(NAME),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(NAME,),
        )
        .await
        .ok()?;
    let all: HashMap<String, OwnedValue> = reply.body().deserialize().ok()?;
    let text = |key: &str| {
        all.get(key)
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default()
    };
    Some(Read {
        state: text("State"),
        until: all
            .get("Until")
            .and_then(|v| u64::try_from(v.clone()).ok())
            .unwrap_or(0),
        wifi_cut: all
            .get("WifiCut")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(false),
        card: text("Card"),
    })
}

/// `Receive()` or `Stop()`; a failure is only logged: the next read shows the state.
async fn call(method: &'static str) {
    let called = async {
        let bus = bus().await?;
        bus.call_method(Some(NAME), PATH, Some(NAME), method, &())
            .await?;
        zbus::Result::Ok(())
    };
    if let Err(error) = called.await {
        tracing::warn!(%error, method, "the sharing agent");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_waits_for_the_agent_s_file() {
        let dir = std::env::temp_dir().join(format!("cr-apple-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let mut apple = Apple {
            marker: Some(dir.join("available")),
            available: false,
            read: None,
            name: String::new(),
        };
        apple.look();
        assert!(!apple.found());
        std::fs::write(dir.join("available"), b"").expect("file");
        apple.look();
        assert!(apple.found());
        let _ = std::fs::remove_dir_all(&dir);
        let none = Apple {
            marker: None,
            available: false,
            read: None,
            name: String::new(),
        };
        assert!(!none.found());
    }

    #[test]
    fn a_window_counts_down_and_is_stopped() {
        let now = UNIX_EPOCH + Duration::from_secs(1000);
        let mut read = Read {
            state: String::from("open"),
            until: 1060,
            ..Read::default()
        };
        assert!(read.busy());
        assert_eq!(read.left(now), Some(60));
        read.until = 900;
        assert_eq!(read.left(now), None);
        read.state = String::from("closed");
        assert!(!read.busy());
    }
}
