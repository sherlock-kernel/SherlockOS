//! A host's key checked before connecting (lot T-04): OpenSSH's own question (« Are you sure
//! you want to continue connecting (yes/no/[fingerprint])? ») and its warning of a changed key
//! are lines in a terminal that many read past. The keys the server offers are read with
//! `ssh-keyscan`, compared with `known_hosts` by `ssh-keygen -F`, and the window says plainly
//! whether the host is new, known, or changed. Trusting it writes the keys the user saw, then
//! the connection runs with `StrictHostKeyChecking=yes`: ssh asks nothing more about keys.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Longest wait for `ssh-keyscan` (its own `-T`).
const SCAN_TIMEOUT: Duration = Duration::from_secs(6);

/// A key a server offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// `ssh-ed25519`, `ecdsa-sha2-nistp256`, `ssh-rsa`…
    pub kind: String,
    /// Its base64 blob.
    pub blob: String,
    /// `SHA256:…`, as `ssh` shows it.
    pub fingerprint: String,
}

/// What `known_hosts` says of the keys a server offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// One of its keys is known: nothing to ask.
    Known,
    /// Never seen: its fingerprints, to compare with what its owner says.
    New(Vec<Key>),
    /// Known with other keys: someone may stand between, or the server was reinstalled.
    Changed(Vec<Key>),
    /// The keys could not be read (behind a jump host, unreachable): ssh asks itself.
    Unknown,
}

/// `~/.ssh/known_hosts`.
pub fn default_file() -> Option<PathBuf> {
    crate::ssh_config::ssh_dir().map(|d| d.join("known_hosts"))
}

/// The name of `hostname` in `known_hosts`: `[host]:port` off port 22.
pub fn name(hostname: &str, port: u16) -> String {
    if port == 22 {
        hostname.to_owned()
    } else {
        format!("[{hostname}]:{port}")
    }
}

/// The keys of a `known_hosts` text (or of `ssh-keyscan`'s output): kind and blob of each line
/// that names a host, markers (`@revoked`, `@cert-authority`) and comments left out.
pub fn keys_of(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with(['#', '@']))
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let (_, kind, blob) = (words.next()?, words.next()?, words.next()?);
            Some((kind.to_owned(), blob.to_owned()))
        })
        .collect()
}

/// The verdict for the keys `offered` against those `known` for the host.
pub fn judge(offered: Vec<Key>, known: &[(String, String)]) -> Verdict {
    if offered.is_empty() {
        return Verdict::Unknown;
    }
    if offered.iter().any(|k| {
        known
            .iter()
            .any(|(kind, blob)| *kind == k.kind && *blob == k.blob)
    }) {
        return Verdict::Known;
    }
    if known.is_empty() {
        Verdict::New(offered)
    } else {
        Verdict::Changed(offered)
    }
}

/// Checks `hostname`:`port` against `known_hosts` (`file`). Runs programs and waits on the
/// network: never on an interface thread.
pub fn check(hostname: &str, port: u16, file: &Path) -> Verdict {
    let offered = scan(hostname, port).unwrap_or_default();
    let known = known(hostname, port, file).unwrap_or_default();
    judge(offered, &known)
}

/// The keys `ssh-keyscan` reads from the server, with their fingerprints.
pub fn scan(hostname: &str, port: u16) -> io::Result<Vec<Key>> {
    if hostname.starts_with('-') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let output = Command::new("ssh-keyscan")
        .args([
            "-T",
            &SCAN_TIMEOUT.as_secs().to_string(),
            "-p",
            &port.to_string(),
        ])
        .arg("--")
        .arg(hostname)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut keys = Vec::new();
    for (kind, blob) in keys_of(&text) {
        if keys.iter().any(|k: &Key| k.kind == kind) {
            continue;
        }
        let fingerprint = fingerprint(&kind, &blob).unwrap_or_default();
        keys.push(Key {
            kind,
            blob,
            fingerprint,
        });
    }
    // The strongest first, as ssh prefers them.
    keys.sort_by_key(|k| match k.kind.as_str() {
        "ssh-ed25519" => 0,
        k if k.starts_with("ecdsa") => 1,
        _ => 2,
    });
    Ok(keys)
}

/// `SHA256:…` of a key, by `ssh-keygen -l`.
pub fn fingerprint(kind: &str, blob: &str) -> io::Result<String> {
    let mut child = Command::new("ssh-keygen")
        .args(["-l", "-E", "sha256", "-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(format!("{kind} {blob}\n").as_bytes())?;
    }
    let output = child.wait_with_output()?;
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .find(|w| w.starts_with("SHA256:"))
        .map(str::to_owned)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// The keys `file` knows for the host, hashed names included (`ssh-keygen -F`).
pub fn known(hostname: &str, port: u16, file: &Path) -> io::Result<Vec<(String, String)>> {
    if !file.exists() {
        return Ok(Vec::new());
    }
    let output = Command::new("ssh-keygen")
        .arg("-F")
        .arg(name(hostname, port))
        .arg("-f")
        .arg(file)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    Ok(keys_of(&String::from_utf8_lossy(&output.stdout)))
}

/// Writes `keys` for the host in `file`, after the user saw them: for a changed key, the old
/// ones go first (`ssh-keygen -R`, which keeps a `.old` copy).
pub fn trust(
    hostname: &str,
    port: u16,
    keys: &[Key],
    file: &Path,
    changed: bool,
) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
    if let Some(dir) = file.parent()
        && !dir.exists()
    {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    if changed && file.exists() {
        let status = Command::new("ssh-keygen")
            .arg("-R")
            .arg(name(hostname, port))
            .arg("-f")
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if !status.success() {
            return Err(io::Error::other("ssh-keygen -R failed"));
        }
    }
    let mut out = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(file)?;
    let host = name(hostname, port);
    for key in keys {
        writeln!(out, "{host} {} {}", key.kind, key.blob)?;
    }
    out.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(kind: &str, blob: &str) -> Key {
        Key {
            kind: kind.into(),
            blob: blob.into(),
            fingerprint: String::new(),
        }
    }

    #[test]
    fn a_host_is_new_known_or_changed() {
        let offered = vec![key("ssh-ed25519", "AAAA1"), key("ssh-rsa", "BBBB1")];
        assert_eq!(judge(offered.clone(), &[]), Verdict::New(offered.clone()));
        let known = vec![("ssh-rsa".to_owned(), "BBBB1".to_owned())];
        assert_eq!(judge(offered.clone(), &known), Verdict::Known);
        let other = vec![("ssh-ed25519".to_owned(), "ZZZZ".to_owned())];
        assert_eq!(judge(offered.clone(), &other), Verdict::Changed(offered));
        assert_eq!(judge(Vec::new(), &other), Verdict::Unknown);
    }

    #[test]
    fn names_and_lines() {
        assert_eq!(name("nas", 22), "nas");
        assert_eq!(name("nas", 2222), "[nas]:2222");
        let text = "# nas:22 SSH-2.0-OpenSSH_9.9\nnas ssh-ed25519 AAAA1\n@revoked * ssh-rsa X\n";
        assert_eq!(
            keys_of(text),
            [("ssh-ed25519".to_owned(), "AAAA1".to_owned())]
        );
    }

    /// With OpenSSH installed: a key made here, its fingerprint read, written as trusted,
    /// found again; then replaced as a changed key.
    #[test]
    fn a_trusted_key_is_found_again_and_a_changed_one_replaces_it() {
        let dir = std::env::temp_dir().join(format!("remote-hosts-kh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let made = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(dir.join("k"))
            .status();
        if !made.is_ok_and(|s| s.success()) {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let public = std::fs::read_to_string(dir.join("k.pub")).unwrap();
        let (kind, blob) = keys_of(&format!("x {public}"))[0].clone();
        let fp = fingerprint(&kind, &blob).unwrap();
        assert!(fp.starts_with("SHA256:"), "{fp}");
        let file = dir.join("known_hosts");
        let first = Key {
            kind: kind.clone(),
            blob: blob.clone(),
            fingerprint: fp,
        };
        trust(
            "nas.local",
            2222,
            std::slice::from_ref(&first),
            &file,
            false,
        )
        .unwrap();
        let known = known("nas.local", 2222, &file).unwrap();
        assert_eq!(judge(vec![first.clone()], &known), Verdict::Known);
        assert!(super::known("nas.local", 22, &file).unwrap().is_empty());
        let second = key("ssh-ed25519", "AAAAC3NzaC1lZDI1NTE5AAAAIDifferent");
        assert_eq!(
            judge(vec![second.clone()], &known),
            Verdict::Changed(vec![second.clone()])
        );
        trust(
            "nas.local",
            2222,
            std::slice::from_ref(&second),
            &file,
            true,
        )
        .unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            !text.contains(&blob) && text.contains(&second.blob),
            "{text}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
