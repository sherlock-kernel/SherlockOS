//! While a game runs (ADR 0062, lot J-25): the performance power profile, the running
//! containers paused (the Lab's sandboxes are containers too, ADR 0009) and the game scheduler
//! started (`crate::scheduler`, issue #875); each put back as it was found when the game ends. The notifications need nothing: the game mode's session runs no
//! notification daemon; `notifications_shown` reads whether one is there. Through the programs
//! the user has, so that a missing one is skipped: `powerprofilesctl` (power-profiles-daemon)
//! and `docker`.

use std::process::{Command, Stdio};

/// What was changed, to be put back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// The profile active before, when it was not performance already.
    pub profile: Option<String>,
    /// The containers paused here, and only those.
    pub containers: Vec<String>,
}

/// The output of a program, when it ran and succeeded.
fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run(program: &str, args: &[&str]) -> bool {
    output(program, args).is_some()
}

/// The ids `docker ps -q` printed: one per line, hexadecimal.
pub fn ids(listed: &str) -> Vec<String> {
    listed
        .lines()
        .map(str::trim)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned)
        .collect()
}

/// Prepares the machine for a game.
pub fn enter() -> Kept {
    let mut kept = Kept::default();
    if let Some(profile) = output("powerprofilesctl", &["get"]) {
        let profile = profile.trim().to_owned();
        if profile != "performance" && run("powerprofilesctl", &["set", "performance"]) {
            kept.profile = Some(profile);
        }
    }
    if let Some(listed) = output("docker", &["ps", "-q", "--filter", "status=running"]) {
        for id in ids(&listed) {
            if run("docker", &["pause", &id]) {
                kept.containers.push(id);
            }
        }
    }
    crate::scheduler::start(&crate::scheduler::Machine::here());
    tracing::info!(?kept, "the machine is ready for the game");
    kept
}

/// Puts back what `enter` changed.
pub fn leave(kept: Kept) {
    for id in &kept.containers {
        if !run("docker", &["unpause", id]) {
            tracing::warn!(%id, "a container paused for the game is not resumed");
        }
    }
    if let Some(profile) = &kept.profile
        && ["power-saver", "balanced", "performance"].contains(&profile.as_str())
        && !run("powerprofilesctl", &["set", profile])
    {
        tracing::warn!(%profile, "the power profile is not put back");
    }
    crate::scheduler::stop(&crate::scheduler::Machine::here());
    tracing::info!(?kept, "the machine is back as it was");
}

/// The name a notification daemon owns on the session bus.
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";

/// Whether a notification would show now: a daemon owns its name on the session bus and Do not
/// disturb is off. `None` when the session bus cannot be asked. Blocking: off the interface
/// thread.
pub fn notifications_shown() -> Option<bool> {
    let bus = zbus::blocking::Connection::session().ok()?;
    let dbus = zbus::blocking::fdo::DBusProxy::new(&bus).ok()?;
    let name = zbus::names::BusName::try_from(NOTIFICATIONS).ok()?;
    let daemon = dbus.name_has_owner(name).ok()?;
    Some(shown(daemon, do_not_disturb()))
}

/// Do not disturb, as the notifications' settings file says now: off when it cannot be read,
/// as the daemon reads it.
fn do_not_disturb() -> bool {
    notifications_config::path()
        .and_then(|path| notifications_config::NotificationsConfig::load(&path).ok())
        .is_some_and(|(config, _)| config.active_now())
}

/// A notification shows only with a daemon to show it and Do not disturb off.
fn shown(daemon: bool, do_not_disturb: bool) -> bool {
    daemon && !do_not_disturb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_container_ids() {
        assert_eq!(ids("3f2a1b\n\n9c0d\n"), ["3f2a1b", "9c0d"]);
        assert!(ids("Cannot connect to the Docker daemon\n").is_empty());
        assert!(ids("").is_empty());
    }

    #[test]
    fn notifications_show_only_with_a_daemon_and_do_not_disturb_off() {
        // The game mode's session: no daemon, so nothing shows whatever the setting says.
        assert!(!shown(false, false));
        assert!(!shown(true, true));
        assert!(shown(true, false));
    }
}
