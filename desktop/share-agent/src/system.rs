//! What the agent asks of the computer: whether it has a Wi-Fi card at all, where files land,
//! the name others see, the sleep (logind) and the Wi-Fi coming back (NetworkManager).

use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use crate::controller::Command;

/// The longest `user-dirs.dirs` read.
const MAX_USER_DIRS: u64 = 64 * 1024;

/// Whether the computer has a Wi-Fi interface: without one, `owlyd` is never asked anything
/// and stays stopped (ADR 0072, a machine that cannot is left as it was).
pub fn has_wireless(net: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(net) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry.path().join("wireless").exists() || entry.path().join("phy80211").exists()
    })
}

/// The folder files land in: `XDG_DOWNLOAD_DIR` of `$XDG_CONFIG_HOME/user-dirs.dirs`
/// (« Téléchargements » in French), else `~/Downloads`, as the dock's downloads stack reads it,
/// so that what comes shows there.
pub fn downloads(home: &Path, config_home: &Path) -> PathBuf {
    user_dir(home, config_home, "XDG_DOWNLOAD_DIR").unwrap_or_else(|| home.join("Downloads"))
}

/// The desktop's folder: `XDG_DESKTOP_DIR`, else « Bureau » in the home folder, as the
/// desktop's icons read it (lot DK-05).
pub fn desktop(home: &Path, config_home: &Path) -> PathBuf {
    user_dir(home, config_home, "XDG_DESKTOP_DIR")
        .unwrap_or_else(|| home.join(sherlock_ui::texts::evidence::DESKTOP.get()))
}

/// The folder `key` of `user-dirs.dirs`, never the home folder itself.
fn user_dir(home: &Path, config_home: &Path, key: &str) -> Option<PathBuf> {
    use std::io::Read;
    let mut text = String::new();
    let read = std::fs::File::open(config_home.join("user-dirs.dirs"))
        .and_then(|file| file.take(MAX_USER_DIRS).read_to_string(&mut text));
    read.ok().and_then(|_| {
        text.lines().find_map(|line| {
            let value = line.trim().strip_prefix(key)?.strip_prefix('=')?;
            let value = value.trim().trim_matches('"');
            let path = match value.strip_prefix("$HOME") {
                Some(rest) => home.join(rest.trim_start_matches('/')),
                None => PathBuf::from(value),
            };
            (path.is_absolute() && path != home).then_some(path)
        })
    })
}

/// The home folder and the configuration folder of the session's user.
fn session_dirs() -> Option<(PathBuf, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    Some((home, config))
}

/// The folder of the session's user.
pub fn downloads_of_session() -> Option<PathBuf> {
    let (home, config) = session_dirs()?;
    Some(downloads(&home, &config))
}

/// Where files may land instead, when the owner chooses it: the desktop, and the file that
/// says so, `desktop.conf` (lot DK-05).
pub fn desktop_of_session() -> Option<crate::controller::Desktop> {
    let (home, config) = session_dirs()?;
    Some(crate::controller::Desktop {
        folder: desktop(&home, &config),
        settings: desktop_config::desktop::config_file(|key| std::env::var_os(key))?,
    })
}

/// The name Apple devices show for this computer: its host name, as Owly's own default.
pub fn device_name() -> String {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is valid for its length; gethostname writes at most that.
    let done = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    let name = String::from_utf8_lossy(&buffer[..end]).trim().to_owned();
    if done == 0 && !name.is_empty() {
        name
    } else {
        String::from("SherlockOS")
    }
}

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";

/// The sleep, as logind tells it: a delay inhibitor held while a window is open, so that the
/// radio is given back before the computer sleeps, and `PrepareForSleep` heard.
pub struct Sleep {
    bus: Option<zbus::blocking::Connection>,
    inhibitor: Option<OwnedFd>,
    listening: bool,
}

impl Sleep {
    pub fn new() -> Sleep {
        Sleep {
            bus: None,
            inhibitor: None,
            listening: false,
        }
    }

    fn bus(&mut self) -> Option<zbus::blocking::Connection> {
        if self.bus.is_none() {
            self.bus = zbus::blocking::Connection::system()
                .inspect_err(|error| tracing::warn!(%error, "no system bus: no sleep inhibitor"))
                .ok();
        }
        self.bus.clone()
    }

    /// Holds the inhibitor, and listens for the sleep from now on, `Command::Sleep` sent to
    /// `commands`.
    pub fn hold(&mut self, commands: &Sender<Command>) {
        let Some(bus) = self.bus() else {
            return;
        };
        if !self.listening {
            self.listening = true;
            let commands = commands.clone();
            let bus = bus.clone();
            let _ = std::thread::Builder::new()
                .name(String::from("share-sleep"))
                .spawn(move || listen_sleep(&bus, &commands));
        }
        if self.inhibitor.is_none() {
            let what = (
                "sleep",
                "SherlockOS",
                "Give the Wi-Fi back before sleep",
                "delay",
            );
            let taken: zbus::Result<zbus::zvariant::OwnedFd> = bus
                .call_method(
                    Some(LOGIND),
                    LOGIND_PATH,
                    Some(LOGIND_MANAGER),
                    "Inhibit",
                    &what,
                )
                .and_then(|reply| reply.body().deserialize());
            match taken {
                Ok(fd) => self.inhibitor = Some(fd.into()),
                Err(error) => tracing::warn!(%error, "no sleep inhibitor"),
            }
        }
    }

    /// Lets the sleep go on.
    pub fn release(&mut self) {
        self.inhibitor = None;
    }

    pub fn held(&self) -> bool {
        self.inhibitor.is_some()
    }
}

impl Default for Sleep {
    fn default() -> Self {
        Self::new()
    }
}

fn listen_sleep(bus: &zbus::blocking::Connection, commands: &Sender<Command>) {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(LOGIND)
        .and_then(|rule| rule.interface(LOGIND_MANAGER))
        .and_then(|rule| rule.member("PrepareForSleep"))
        .map(|rule| rule.build());
    let messages =
        rule.and_then(|rule| zbus::blocking::MessageIterator::for_match_rule(rule, bus, Some(8)));
    let messages = match messages {
        Ok(messages) => messages,
        Err(error) => {
            tracing::warn!(%error, "the sleep is not heard");
            return;
        }
    };
    for message in messages.flatten() {
        if let Ok(true) = message.body().deserialize::<bool>()
            && commands.send(Command::Sleep).is_err()
        {
            return;
        }
    }
}

/// How long the Wi-Fi is waited for after the radio is given back (ADR 0072).
pub const WIFI_WAIT: Duration = Duration::from_secs(60);

/// Follows NetworkManager until the Wi-Fi is connected again, `WIFI_WAIT` at most, then sends
/// `Command::WifiBack`. Off the agent's thread.
pub fn watch_wifi(commands: Sender<Command>) {
    let _ = std::thread::Builder::new()
        .name(String::from("share-wifi"))
        .spawn(move || {
            let until = Instant::now() + WIFI_WAIT;
            let bus = zbus::blocking::Connection::system().ok();
            let back = loop {
                let connected = bus.as_ref().is_some_and(|bus| {
                    zbus::block_on(system_services::network::read(bus.inner()))
                        .is_ok_and(|wifi| wifi.connected().is_some())
                });
                if connected {
                    break true;
                }
                if Instant::now() >= until {
                    break false;
                }
                std::thread::sleep(Duration::from_secs(1));
            };
            let _ = commands.send(Command::WifiBack(back));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("share-agent-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        dir
    }

    #[test]
    fn the_downloads_folder_is_the_users_own() {
        let home = scratch("home");
        let config = home.join(".config");
        std::fs::create_dir_all(&config).expect("config");
        assert_eq!(downloads(&home, &config), home.join("Downloads"));
        std::fs::write(
            config.join("user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME/T\u{e9}l\u{e9}chargements\"\n",
        )
        .expect("written");
        assert_eq!(
            downloads(&home, &config),
            home.join("T\u{e9}l\u{e9}chargements")
        );
        // `$HOME` itself is no downloads folder.
        std::fs::write(
            config.join("user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME\"\n",
        )
        .expect("written");
        assert_eq!(downloads(&home, &config), home.join("Downloads"));
    }

    #[test]
    fn a_wireless_interface_is_found_by_its_folder() {
        let net = scratch("net");
        std::fs::create_dir_all(net.join("lo")).expect("lo");
        std::fs::create_dir_all(net.join("enp3s0")).expect("ethernet");
        assert!(!has_wireless(&net));
        std::fs::create_dir_all(net.join("wlp2s0/phy80211")).expect("wifi");
        assert!(has_wireless(&net));
        assert!(!has_wireless(&net.join("missing")));
    }
}
