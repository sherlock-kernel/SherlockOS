//! This very program, to start it again (a picker, a sheet, a new window, a decoder): its
//! installed path, even once an update replaced it under a running session.
//!
//! Linux names a program whose file was replaced `/usr/lib/sherlockos/x (deleted)` in
//! `/proc/self/exe`, so `std::env::current_exe` gives a path that does not exist: a portal
//! started before an update could no longer open its screen-share picker (Discord's « Partager
//! l'écran » failed with « No such file or directory »). The installed path is the program the
//! update put there; without one, `/proc/self/exe` still runs the old program, deleted or not.

use std::path::{Path, PathBuf};

/// What Linux adds to the name of a program whose file is gone.
const DELETED: &str = " (deleted)";

/// The path that starts this program again (see the module).
pub fn own() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(resolve(exe, |path| path.is_file()))
}

/// `exe` as `current_exe` gave it, with `exists` to look at the files: itself when it is
/// there, else the installed path without « (deleted) » when that one is, else `/proc/self/exe`.
pub fn resolve(exe: PathBuf, exists: impl Fn(&Path) -> bool) -> PathBuf {
    if exists(&exe) {
        return exe;
    }
    let installed = exe
        .to_str()
        .and_then(|text| text.strip_suffix(DELETED))
        .map(PathBuf::from)
        .unwrap_or(exe);
    if exists(&installed) {
        installed
    } else {
        PathBuf::from("/proc/self/exe")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSTALLED: &str = "/usr/lib/sherlockos/sherlock-portal";

    #[test]
    fn a_program_still_there_is_itself() {
        let exe = PathBuf::from(INSTALLED);
        assert_eq!(resolve(exe.clone(), |_| true), exe);
    }

    #[test]
    fn a_program_an_update_replaced_starts_from_its_installed_path() {
        let exe = PathBuf::from(format!("{INSTALLED}{DELETED}"));
        let installed = resolve(exe, |path| path == Path::new(INSTALLED));
        assert_eq!(installed, PathBuf::from(INSTALLED));
    }

    #[test]
    fn a_program_removed_runs_its_old_self() {
        let exe = PathBuf::from(format!("{INSTALLED}{DELETED}"));
        assert_eq!(resolve(exe, |_| false), PathBuf::from("/proc/self/exe"));
    }

    #[test]
    fn the_path_of_the_running_program_exists() {
        assert!(own().unwrap().is_file());
    }
}
