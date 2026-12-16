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
    /// A part of its path became a link since it was given, or its `.git` is one (lot L-34):
    /// a link is never followed when the sandbox mounts it.
    Link(PathBuf),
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

/// Nothing in the path of `folder` (canonical when it was given) is a link now: checked right
/// before each mount (lot L-34, ADR 0061's guarantee), so that a folder swapped for a link
/// since (by a sandbox that could write in its parent) is refused, not followed.
pub fn unlinked(folder: &Path) -> Result<(), Refusal> {
    if !folder.is_absolute() {
        return Err(Refusal::Missing);
    }
    let mut path = PathBuf::new();
    for part in folder.components() {
        path.push(part);
        let meta = std::fs::symlink_metadata(&path).map_err(|_| Refusal::Missing)?;
        if meta.file_type().is_symlink() {
            return Err(Refusal::Link(path));
        }
    }
    match std::fs::symlink_metadata(folder) {
        Ok(meta) if meta.is_dir() => Ok(()),
        _ => Err(Refusal::Missing),
    }
}

/// The `.git` of `folder` to mount read only, when there is one: a folder, or a worktree's
/// file. A link there is refused: a read-only mount of it would protect where it leads, not
/// the folder's own.
pub fn git(folder: &Path) -> Result<Option<PathBuf>, Refusal> {
    let git = folder.join(".git");
    match std::fs::symlink_metadata(&git) {
        Err(_) => Ok(None),
        Ok(meta) if meta.file_type().is_symlink() => Err(Refusal::Link(git)),
        Ok(_) => Ok(Some(git)),
    }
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
    fn a_folder_turned_into_a_link_is_refused_at_its_mount() {
        let dir = std::env::temp_dir().join(format!("sandbox-unlinked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let project = dir.join("Projets/site");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(dir.join(".ssh")).unwrap();
        assert_eq!(unlinked(&project), Ok(()));
        assert_eq!(git(&project), Ok(None));
        // Its `.git`: a folder or a worktree's file is mounted read only, a link refused.
        std::fs::create_dir(project.join(".git")).unwrap();
        assert_eq!(git(&project), Ok(Some(project.join(".git"))));
        std::fs::remove_dir(project.join(".git")).unwrap();
        std::fs::write(project.join(".git"), "gitdir: /elsewhere\n").unwrap();
        assert_eq!(git(&project), Ok(Some(project.join(".git"))));
        std::fs::remove_file(project.join(".git")).unwrap();
        std::os::unix::fs::symlink(dir.join(".ssh"), project.join(".git")).unwrap();
        assert_eq!(git(&project), Err(Refusal::Link(project.join(".git"))));
        // The folder swapped for a link, or one of its parents: refused, never followed.
        std::fs::remove_dir_all(dir.join("Projets")).unwrap();
        std::fs::create_dir_all(dir.join("Projets")).unwrap();
        std::os::unix::fs::symlink(dir.join(".ssh"), &project).unwrap();
        assert_eq!(unlinked(&project), Err(Refusal::Link(project.clone())));
        std::fs::remove_dir_all(dir.join("Projets")).unwrap();
        std::os::unix::fs::symlink(dir.join(".ssh"), dir.join("Projets")).unwrap();
        assert_eq!(unlinked(&project), Err(Refusal::Link(dir.join("Projets"))));
        assert_eq!(unlinked(&dir.join("absent")), Err(Refusal::Missing));
        assert_eq!(unlinked(Path::new("relative")), Err(Refusal::Missing));
        std::fs::remove_dir_all(&dir).unwrap();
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
