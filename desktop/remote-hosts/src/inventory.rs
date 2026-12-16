//! What `~/.ssh` holds, listed for « Serveurs » (lot T-18): the keys (a private key and its
//! `.pub`), and the lines of `known_hosts`, each with its `SHA256:` fingerprint, which one can
//! remove. Fingerprints are computed here as OpenSSH does (the SHA-256 of the key's blob, in
//! base64 without padding), so a long `known_hosts` does not run a program per line.

use std::io;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use sha2::Digest as _;

/// Most bytes read from `known_hosts` or a public key.
const MAX_FILE: u64 = 4 << 20;
/// Most keys listed from `~/.ssh`.
const MAX_KEYS: usize = 200;

/// `SHA256:…` of a key's base64 blob, as `ssh-keygen -l` writes it; none for a blob that is
/// not base64.
pub fn fingerprint(blob: &str) -> Option<String> {
    let bytes = STANDARD.decode(blob.trim()).ok()?;
    let digest = sha2::Sha256::digest(&bytes);
    Some(format!("SHA256:{}", STANDARD_NO_PAD.encode(digest)))
}

/// The short name of a key's kind: `ED25519`, `RSA`, `ECDSA`…, as `ssh-keygen -l` says it.
pub fn kind_name(kind: &str) -> String {
    let short = kind
        .trim_start_matches("sk-")
        .trim_start_matches("ssh-")
        .split(['-', '@'])
        .next()
        .unwrap_or(kind);
    match short {
        "ecdsa" => "ECDSA".into(),
        other => other.to_ascii_uppercase(),
    }
}

/// A line of `known_hosts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownHost {
    /// Its index among the file's lines, and the line itself: a removal checks it is still
    /// there.
    pub line: usize,
    pub text: String,
    /// The machines it names (`nas.local`, `[nas.local]:2222`, `192.0.2.4`); empty when they
    /// are hashed.
    pub names: Vec<String>,
    pub hashed: bool,
    /// `@cert-authority` or `@revoked`.
    pub marker: Option<String>,
    pub kind: String,
    pub fingerprint: String,
}

/// The lines of a `known_hosts` text that name hosts, in their order.
pub fn known_hosts(text: &str) -> Vec<KnownHost> {
    let mut out = Vec::new();
    for (line, raw) in text.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut words = trimmed.split_whitespace();
        let mut first = words.next().unwrap_or_default();
        let marker = first.starts_with('@').then(|| first.to_owned());
        if marker.is_some() {
            first = words.next().unwrap_or_default();
        }
        let (Some(kind), Some(blob)) = (words.next(), words.next()) else {
            continue;
        };
        let hashed = first.starts_with("|1|");
        let names = if hashed {
            Vec::new()
        } else {
            first.split(',').map(str::to_owned).collect()
        };
        out.push(KnownHost {
            line,
            text: raw.to_owned(),
            names,
            hashed,
            marker,
            kind: kind_name(kind),
            fingerprint: fingerprint(blob).unwrap_or_default(),
        });
    }
    out
}

/// The lines of the file at `path`; none when it does not exist.
pub fn read_known_hosts(path: &Path) -> io::Result<Vec<KnownHost>> {
    match mime_apps::file::read_bounded(path, MAX_FILE) {
        Ok(text) => Ok(known_hosts(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Removes `entry`'s line from the file at `path`, if it is still the same line; the file as
/// it was is kept beside it as `known_hosts.old`, as `ssh-keygen -R` does.
pub fn remove_known_host(path: &Path, entry: &KnownHost) -> io::Result<()> {
    let text = mime_apps::file::read_bounded(path, MAX_FILE)?;
    let lines: Vec<&str> = text.lines().collect();
    if lines.get(entry.line) != Some(&entry.text.as_str()) {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "the line changed since it was read",
        ));
    }
    let kept: String = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != entry.line)
        .map(|(_, l)| format!("{l}\n"))
        .collect();
    let old = path.with_file_name(format!(
        "{}.old",
        path.file_name()
            .map_or("known_hosts".into(), |n| n.to_string_lossy())
    ));
    mime_apps::file::write_bytes_atomically(&old, text.as_bytes(), Some(0o600))?;
    mime_apps::file::write_bytes_atomically(path, kept.as_bytes(), Some(0o600))
}

/// A key of `~/.ssh`: a private key beside its `.pub`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyFile {
    pub private: PathBuf,
    pub public: PathBuf,
    pub kind: String,
    pub fingerprint: String,
    /// The `.pub`'s comment, often `user@machine`.
    pub comment: String,
}

impl KeyFile {
    /// Its file's name: `id_ed25519_nas`.
    pub fn name(&self) -> String {
        self.private
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// The keys of `ssh_dir`, by name: each `.pub` whose private key is beside it.
pub fn keys(ssh_dir: &Path) -> Vec<KeyFile> {
    let Ok(entries) = std::fs::read_dir(ssh_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let public = entry.path();
        if public.extension().is_none_or(|e| e != "pub") {
            continue;
        }
        let private = public.with_extension("");
        if !private.is_file() {
            continue;
        }
        let Ok(text) = mime_apps::file::read_bounded(&public, MAX_FILE) else {
            continue;
        };
        let mut words = text.split_whitespace();
        let (Some(kind), Some(blob)) = (words.next(), words.next()) else {
            continue;
        };
        let Some(fingerprint) = fingerprint(blob) else {
            continue;
        };
        out.push(KeyFile {
            private,
            public,
            kind: kind_name(kind),
            fingerprint,
            comment: words.collect::<Vec<_>>().join(" "),
        });
        if out.len() >= MAX_KEYS {
            break;
        }
    }
    out.sort_by_key(KeyFile::name);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key, its fingerprint as `ssh-keygen -lf` gives it.
    const ED25519: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";

    #[test]
    fn fingerprints_are_openssh_s() {
        assert_eq!(
            fingerprint(ED25519).unwrap(),
            "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU"
        );
        assert_eq!(fingerprint("not base64!"), None);
        assert_eq!(kind_name("ssh-ed25519"), "ED25519");
        assert_eq!(kind_name("ecdsa-sha2-nistp256"), "ECDSA");
        assert_eq!(kind_name("sk-ssh-ed25519@openssh.com"), "ED25519");
        assert_eq!(kind_name("ssh-rsa"), "RSA");
    }

    #[test]
    fn known_hosts_are_listed_and_one_is_removed_with_a_copy_kept() {
        let text = format!(
            "# mine\nnas.local,192.0.2.4 ssh-ed25519 {ED25519}\n\
             |1|abc=|def= ssh-ed25519 {ED25519}\n\
             @cert-authority *.example.org ssh-ed25519 {ED25519}\n\
             [vps.example.org]:2222 ssh-rsa {ED25519}\nbroken\n"
        );
        let list = known_hosts(&text);
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].names, ["nas.local", "192.0.2.4"]);
        assert!(list[1].hashed && list[1].names.is_empty());
        assert_eq!(list[2].marker.as_deref(), Some("@cert-authority"));
        assert_eq!(list[3].kind, "RSA");
        assert_eq!(list[0].fingerprint, fingerprint(ED25519).unwrap());
        let dir = std::env::temp_dir().join(format!("remote-hosts-known-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        std::fs::write(&path, &text).unwrap();
        remove_known_host(&path, &list[0]).unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(!after.contains("nas.local") && after.contains("vps.example.org"));
        assert_eq!(
            std::fs::read_to_string(dir.join("known_hosts.old")).unwrap(),
            text
        );
        // The same line again: it is not there any more, nothing else goes.
        assert!(remove_known_host(&path, &list[0]).is_err());
        assert_eq!(read_known_hosts(&path).unwrap().len(), 3);
        assert!(read_known_hosts(&dir.join("none")).unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_keys_of_ssh_are_those_with_both_halves() {
        let dir = std::env::temp_dir().join(format!("remote-hosts-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("id_ed25519"), "private").unwrap();
        std::fs::write(
            dir.join("id_ed25519.pub"),
            format!("ssh-ed25519 {ED25519} lea@portable\n"),
        )
        .unwrap();
        // A public key alone, and a file that is not one.
        std::fs::write(dir.join("other.pub"), format!("ssh-ed25519 {ED25519}\n")).unwrap();
        std::fs::write(dir.join("config"), "Host x\n").unwrap();
        let keys = keys(&dir);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].name(), "id_ed25519");
        assert_eq!(keys[0].comment, "lea@portable");
        assert_eq!(keys[0].kind, "ED25519");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
