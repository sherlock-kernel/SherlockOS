//! What Steam's client does before its first window: its updater, which on a first start
//! downloads the whole client behind no window at all, and its web helper, which draws the
//! windows (issue #876). Read from `logs/bootstrap_log.txt` and `/proc`, never from the network.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::FLATPAK;

/// Bytes read of the updater's log, from its end.
const MAX_LOG: u64 = 16 * 1024;
/// A log not written for this long tells nothing of now: the updater writes several lines a
/// second while it downloads, and unpacks in a few seconds.
const QUIET: Duration = Duration::from_secs(120);
/// Processes looked at, at most.
const MAX_PROCESSES: usize = 65_536;

/// Steam's updater at work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    /// Kilobytes downloaded and in all, while it says them.
    pub progress: Option<(u64, u64)>,
}

impl Update {
    /// How far it is, from 0 to 100, once it says it.
    pub fn percent(self) -> Option<u8> {
        let (done, total) = self.progress.filter(|(_, total)| *total > 0)?;
        u8::try_from(done.min(total) * 100 / total).ok()
    }
}

/// What the updater of the user whose home is `home` does now: the native client's, then the
/// Flatpak's, whether or not their folders are complete yet (a first start updates first).
pub fn updating(home: &Path, now: SystemTime) -> Option<Update> {
    let roots = [
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".var/app")
            .join(FLATPAK)
            .join(".local/share/Steam"),
    ];
    roots.iter().find_map(|root| {
        let file = root.join("logs/bootstrap_log.txt");
        let modified = std::fs::metadata(&file).ok()?.modified().ok()?;
        if now.duration_since(modified).unwrap_or_default() > QUIET {
            return None;
        }
        of_log(&tail(&file)?)
    })
}

fn tail(file: &Path) -> Option<String> {
    let mut file = std::fs::File::open(file).ok()?;
    let size = file.metadata().ok().filter(|m| m.is_file())?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(MAX_LOG)))
        .ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_LOG).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The update the end of a log tells of: its last line that starts or ends one decides.
fn of_log(log: &str) -> Option<Update> {
    const UNDER_WAY: [&str; 9] = [
        "Downloading Update",
        "Downloaded new manifest",
        "Add pending download",
        "Package file",
        "Download Complete",
        "uninstalled manifest found",
        "Extracting package",
        "Installing update",
        "Cleaning up",
    ];
    const OVER: [&str; 6] = [
        "Startup",
        "Update complete",
        "Shutdown",
        "Nothing to do",
        "Download skipped",
        "Verification complete",
    ];
    for line in log.lines().rev() {
        // `[2026-12-05 16:11:32] Downloading update (18,867 of 504,927 KB)...`
        let message = line.split_once("] ").map_or(line, |(_, m)| m);
        if let Some(rest) = message.strip_prefix("Downloading update (") {
            return Some(Update {
                progress: kilobytes(rest),
            });
        }
        if UNDER_WAY.iter().any(|m| message.starts_with(m)) {
            return Some(Update { progress: None });
        }
        if OVER.iter().any(|m| message.starts_with(m)) {
            return None;
        }
    }
    None
}

/// `18,867 of 504,927 KB)...`
fn kilobytes(text: &str) -> Option<(u64, u64)> {
    let (done, rest) = text.split_once(" of ")?;
    let (total, _) = rest.split_once(" KB")?;
    let number = |t: &str| t.replace(',', "").trim().parse::<u64>().ok();
    Some((number(done)?, number(total)?))
}

/// Whether Steam's web helper runs under `proc`: it draws every window of the client, its
/// sign-in included. The user's own processes only are readable.
pub fn web_helper(proc: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(proc) else {
        return false;
    };
    entries
        .flatten()
        .take(MAX_PROCESSES)
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .any(|e| {
            std::fs::read(e.path().join("comm"))
                .is_ok_and(|comm| comm.trim_ascii_end() == b"steamwebhelper")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The updater's lines at a first start (Steam of 2026), the path made up.
    const FIRST_START: &str = "\
[2026-12-05 16:11:31] Startup - updater built Jun 24 2026 23:24:37
[2026-12-05 16:11:31] Startup - Steam Client launched with: '/home/someone/.local/share/Steam/ubuntu12_32/steam' '-silent'
[2026-12-05 16:11:31] Verifying installation...
[2026-12-05 16:11:31] Verification complete
[2026-12-05 16:11:31] Downloading Update...
[2026-12-05 16:11:31] Checking for available update...
[2026-12-05 16:11:31] Downloaded new manifest: /steam_client_ubuntu12 version 1792618285, installed version 0, existing pending version 0
[2026-12-05 16:11:31] Manifest download: send request
";

    fn and(lines: &[&str]) -> String {
        let mut log = FIRST_START.to_owned();
        for line in lines {
            log.push_str("[2026-12-05 16:11:40] ");
            log.push_str(line);
            log.push('\n');
        }
        log
    }

    #[test]
    fn an_update_under_way_and_how_far() {
        assert_eq!(of_log(FIRST_START), Some(Update { progress: None }));
        let downloading = of_log(&and(&["Downloading update (18,867 of 504,927 KB)..."]));
        assert_eq!(downloading.and_then(Update::percent), Some(3));
        for line in [
            "Download Complete.",
            "Extracting package...",
            "Installing update...",
        ] {
            assert_eq!(
                of_log(&and(&[line])),
                Some(Update { progress: None }),
                "{line}"
            );
        }
        assert_eq!(
            of_log(&and(&["Cleaning up...", "Update complete, launching..."])),
            None
        );
        assert_eq!(
            of_log(&and(&["Update complete, launching...", "Shutdown"])),
            None
        );
        // Stopped halfway, started again: not yet updating.
        let again = and(&[
            "Downloading update (18,867 of 504,927 KB)...",
            "Startup - updater built Oct 21 2026 21:09:45",
        ]);
        assert_eq!(of_log(&again), None);
    }

    #[test]
    fn a_start_without_update_is_none() {
        let log = "\
[2026-12-05 22:35:17] Startup - Steam Client launched with: '/x/steam' '-silent'
[2026-12-05 22:35:17] Checking for available updates...
[2026-12-05 22:35:17] Manifest download: finished
[2026-12-05 22:35:17] Download skipped: /steam_client_steamrt64 version 1, installed version 1, existing pending version 0
[2026-12-05 22:35:17] Nothing to do
[2026-12-05 22:35:17] Verifying installation...
[2026-12-05 22:35:18] Verification complete
[2026-12-05 22:37:20] Background update loop checking for update. . .
[2026-12-05 22:37:20] Manifest download: send request
";
        assert_eq!(of_log(log), None);
        assert_eq!(of_log(""), None);
    }

    #[test]
    fn read_from_the_client_folder_while_it_is_written() {
        let home = std::env::temp_dir().join(format!("games-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let logs = home.join(".local/share/Steam/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let now = SystemTime::now();
        assert_eq!(updating(&home, now), None);
        std::fs::write(logs.join("bootstrap_log.txt"), FIRST_START).unwrap();
        assert!(updating(&home, now).is_some());
        assert_eq!(
            updating(&home, now + QUIET * 2),
            None,
            "an update left halfway"
        );
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_web_helper_by_its_name() {
        let proc = std::env::temp_dir().join(format!("games-helper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&proc);
        for (pid, comm) in [
            ("10", "bash\n"),
            ("11", "steam\n"),
            ("self", "steamwebhelper\n"),
        ] {
            std::fs::create_dir_all(proc.join(pid)).unwrap();
            std::fs::write(proc.join(pid).join("comm"), comm).unwrap();
        }
        assert!(!web_helper(&proc));
        std::fs::create_dir_all(proc.join("12")).unwrap();
        std::fs::write(proc.join("12/comm"), "steamwebhelper\n").unwrap();
        assert!(web_helper(&proc));
        std::fs::remove_dir_all(&proc).unwrap();
    }
}
