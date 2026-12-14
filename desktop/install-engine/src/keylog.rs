//! The install key's own journal, kept with the installation's log (issue #838).
//!
//! Once the installed system restarts, nothing is left of what the key itself said: the errors
//! of its screen at boot, how long it took to show the installer, what the installer's update
//! answered. The `finish` step writes them into the installed system's `/var/log/sherlockos/`,
//! readable by root only, as the journal may name networks. Nothing is filtered: the journal
//! holds neither the Wi-Fi's password nor the recovery key, by design.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where the files go, in the installed system.
pub const TARGET_DIR: &str = "/var/log/sherlockos";

/// At most this much of a file is kept (its end): a journal is bounded.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// What `systemd-analyze` and the journal say, as `(file, program, arguments)`.
pub const COMMANDS: &[(&str, &str, &[&str])] = &[
    (
        "key-journal.log",
        "journalctl",
        &["-b", "--no-pager", "-o", "short-iso"],
    ),
    ("key-analyze.txt", "systemd-analyze", &["--no-pager"]),
    (
        "key-analyze-blame.txt",
        "systemd-analyze",
        &["--no-pager", "blame"],
    ),
];

/// The installer update's state, a file of the key, and its name in the installed system.
pub const STATE: (&str, &str) = (
    "/run/sherlockos-installer-update.state",
    "key-installer-update.state",
);

/// Writes the key's journal into `dir`, which is made readable by root only. Nothing here may
/// stop an installation: what could not be written is returned, one line each, for the journal.
pub fn save(dir: &Path, commands: &[(&str, &str, &[&str])], state: (&Path, &str)) -> Vec<String> {
    let mut notes = Vec::new();
    if let Err(err) = fs::create_dir_all(dir)
        .and_then(|()| fs::set_permissions(dir, fs::Permissions::from_mode(0o700)))
    {
        notes.push(format!("the key's journal: {}: {err}", dir.display()));
        return notes;
    }
    for (file, program, args) in commands {
        if let Err(err) = capture(&dir.join(file), program, args) {
            notes.push(format!("the key's journal: {program}: {err}"));
        }
    }
    let (from, name) = state;
    if let Err(err) = fs::read(from).and_then(|bytes| write_private(&dir.join(name), &bytes)) {
        notes.push(format!("the key's journal: {}: {err}", from.display()));
    }
    notes
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    // A file that already existed keeps its old mode otherwise.
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)
}

/// Runs a program and keeps the end of its output in `path`, mode 0600.
fn capture(path: &Path, program: &str, args: &[&str]) -> io::Result<()> {
    let scratch: PathBuf = path.with_extension("part");
    let mut out = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .read(true)
        .mode(0o600)
        .open(&scratch)?;
    let status = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(Stdio::null())
        .status();
    let kept = status.and_then(|status| {
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("{status}")))
        }
    });
    let result = kept
        .and_then(|()| tail(&mut out, MAX_BYTES))
        .and_then(|bytes| {
            drop(out);
            write_private(path, &bytes)
        });
    let _ = fs::remove_file(&scratch);
    result
}

fn tail(file: &mut File, max: u64) -> io::Result<Vec<u8>> {
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(max)))?;
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("keylog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn the_key_journal_is_kept_for_root_only() {
        let root = scratch("kept");
        let state = root.join("state");
        fs::write(&state, "result=updated\n").unwrap();
        let dir = root.join("sherlockos");
        let commands: &[(&str, &str, &[&str])] = &[
            ("key-journal.log", "echo", &["warning: network HomeNet"]),
            ("key-analyze.txt", "echo", &["Startup finished"]),
        ];
        let notes = save(&dir, commands, (&state, "key-installer-update.state"));
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(mode(&dir), 0o700);
        for file in [
            "key-journal.log",
            "key-analyze.txt",
            "key-installer-update.state",
        ] {
            assert_eq!(mode(&dir.join(file)), 0o600, "{file}");
        }
        assert_eq!(
            fs::read_to_string(dir.join("key-journal.log")).unwrap(),
            "warning: network HomeNet\n"
        );
        assert_eq!(
            fs::read_to_string(dir.join("key-installer-update.state")).unwrap(),
            "result=updated\n"
        );
        // No scratch file is left beside them.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn what_cannot_be_read_is_said_and_stops_nothing() {
        let root = scratch("missing");
        let dir = root.join("sherlockos");
        let commands: &[(&str, &str, &[&str])] = &[
            ("key-journal.log", "sherlockos-no-such-program", &[]),
            ("key-analyze.txt", "echo", &["ok"]),
        ];
        let notes = save(&dir, commands, (&root.join("absent"), "state"));
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(dir.join("key-analyze.txt").is_file());
        assert!(!dir.join("key-journal.log").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn only_the_end_of_a_long_file_is_kept() {
        let root = scratch("tail");
        let path = root.join("long");
        fs::write(&path, "0123456789").unwrap();
        let mut file = File::open(&path).unwrap();
        assert_eq!(tail(&mut file, 4).unwrap(), b"6789");
        let _ = fs::remove_dir_all(&root);
    }
}
