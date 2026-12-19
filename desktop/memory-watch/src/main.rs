//! `sherlockos-memory-watch` (lot Q-330, `docs/memory.md`): follows the user's journal and
//! shows a notification for each application systemd-oomd or the kernel stopped because memory
//! was full. Started by `sherlockos-session`, which starts it again when it stops.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

use memory_watch::{KERNEL_KILL, OOMD_KILL, Told};
use tracing_subscriber::EnvFilter;
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const APP: &str = "SherlockOS";
const ICON: &str = "dialog-warning";

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    sherlock_ui::i18n::init();
    let bus = match zbus::blocking::Connection::session() {
        Ok(bus) => bus,
        Err(error) => {
            tracing::error!(%error, "no session bus");
            return ExitCode::FAILURE;
        }
    };
    // The lines to come only, of the two messages; journalctl ends with this process's group.
    let child = Command::new("journalctl")
        .args(["--user", "--follow", "--lines=0", "--output=json"])
        .arg(format!("MESSAGE_ID={OOMD_KILL}"))
        .arg(format!("MESSAGE_ID={KERNEL_KILL}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            tracing::error!(%error, "journalctl cannot be started");
            return ExitCode::FAILURE;
        }
    };
    let Some(stdout) = child.stdout.take() else {
        return ExitCode::FAILURE;
    };
    let mut told = Told::default();
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        let Some(kill) = memory_watch::parse(&line) else {
            continue;
        };
        if !told.first(&kill.unit, Instant::now()) {
            continue;
        }
        // Read at each stop, which is rare: the applications installed since are known.
        let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
        let entries = mime_apps::read_applications(
            &mime_apps::Dirs::from_env(&home),
            &memory_watch::locales(),
        );
        let app = memory_watch::name(&kill.unit, &entries);
        tracing::warn!(unit = kill.unit, ?kill.by, app, "stopped because memory was full");
        let (summary, body) = memory_watch::notice(&app);
        let hints: HashMap<&str, Value<'_>> = HashMap::from([("urgency", Value::U8(1))]);
        let actions: &[&str] = &[];
        if let Err(error) = bus.call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(
                APP,
                0u32,
                ICON,
                summary.as_str(),
                body.as_str(),
                actions,
                hints,
                -1i32,
            ),
        ) {
            tracing::warn!(%error, "the notification could not be shown");
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    tracing::warn!("journalctl stopped");
    ExitCode::FAILURE
}
