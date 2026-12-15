//! The folder a sandbox may be given (ADR 0069): one, chosen by the user, never the home
//! folder itself nor a folder that holds it, never a place of secrets nor a folder of the
//! system.

use std::path::{Path, PathBuf};

/// The places of secrets under the home folder: keys, keyrings, passwords, the settings of
/// every program (tokens among them), the browsers' and the AI agents' profiles.
const SECRETS: [&str; 17] = [
    ".ssh",
    ".gnupg",
    ".pki",
    ".password-store",
    ".config",
    ".local/share",
    ".local/state",
    ".mozilla",
    ".var/app",
    ".docker",
    ".aws",
    ".kube",
    ".netrc",
    ".claude",
    ".claude.json",
    ".codex",
    ".cache",
];

/// The system's folders: never given whole nor in part.
const SYSTEM: [&str; 12] = [
    "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/boot", "/proc", "/sys", "/dev", "/run",
    "/var",
];

/// Why a folder is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Not there, or not a folder.
    Missing,
    /// The home folder, or a folder that holds it (`/`, `/home`).
    Home,
    /// In a place of secrets, or holding one.
    Secrets(PathBuf),
    /// A folder of the system.
    System,
}

/// The folder, canonical (every link followed once, here), or why it is refused.
pub fn check(folder: &Path, home: &Path) -> Result<PathBuf, Refusal> {
    let folder = std::fs::canonicalize(folder).map_err(|_| Refusal::Missing)?;
    if !folder.is_dir() {
        return Err(Refusal::Missing);
    }
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    judge(&folder, &home)
}

/// `check` on paths already canonical: what the tests reach without the folders.
pub fn judge(folder: &Path, home: &Path) -> Result<PathBuf, Refusal> {
    if home.starts_with(folder) {
        return Err(Refusal::Home);
    }
    for secret in SECRETS.iter().map(|s| home.join(s)) {
        if folder.starts_with(&secret) {
            return Err(Refusal::Secrets(secret));
        }
    }
    if SYSTEM.iter().any(|s| folder.starts_with(s)) {
        return Err(Refusal::System);
    }
    Ok(folder.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_given_and_the_rest_refused() {
        let home = Path::new("/home/ana");
        let ok = |p: &str| judge(Path::new(p), home);
        assert_eq!(
            ok("/home/ana/Projets/site"),
            Ok("/home/ana/Projets/site".into())
        );
        assert_eq!(ok("/mnt/data/projets"), Ok("/mnt/data/projets".into()));
        for refused in ["/home/ana", "/home", "/"] {
            assert_eq!(ok(refused), Err(Refusal::Home), "{refused}");
        }
        assert_eq!(
            ok("/home/ana/.ssh"),
            Err(Refusal::Secrets("/home/ana/.ssh".into()))
        );
        assert_eq!(
            ok("/home/ana/.config/gh"),
            Err(Refusal::Secrets("/home/ana/.config".into()))
        );
        assert!(matches!(
            ok("/home/ana/.local/share/keyrings"),
            Err(Refusal::Secrets(_))
        ));
        // A name that only starts like a secret is not one.
        assert_eq!(
            ok("/home/ana/.sshd-notes"),
            Ok("/home/ana/.sshd-notes".into())
        );
        for system in ["/etc", "/usr/share", "/var/lib/docker", "/run/user/1000"] {
            assert_eq!(ok(system), Err(Refusal::System), "{system}");
        }
    }

    #[test]
    fn a_link_is_judged_where_it_leads() {
        let dir = std::env::temp_dir().join(format!("sandbox-places-{}", std::process::id()));
        let home = dir.join("home");
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(home.join("Projets/site")).unwrap();
        std::os::unix::fs::symlink(home.join(".ssh"), home.join("Projets/innocent")).unwrap();
        std::fs::write(home.join("Projets/file.txt"), "x").unwrap();
        assert!(matches!(
            check(&home.join("Projets/innocent"), &home),
            Err(Refusal::Secrets(_))
        ));
        assert!(check(&home.join("Projets/site"), &home).is_ok());
        assert_eq!(
            check(&home.join("Projets/file.txt"), &home),
            Err(Refusal::Missing)
        );
        assert_eq!(check(&home.join("nope"), &home), Err(Refusal::Missing));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
