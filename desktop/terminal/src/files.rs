//! A `file://` link of the grid opened on Ctrl+click (lot T-07): `ls --hyperlink`, a build's
//! report, a program that names its output. A folder opens in the session's file manager
//! (Evidence), a document in its application; a program or a launcher is never started: its
//! folder opens instead, the file in it. Only this machine's files, from a pane that runs here.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// What a click on `url` opens: the path, or its folder for what would run. `None`: not a
/// local file, or nothing there.
pub fn target(url: &str) -> Option<PathBuf> {
    path_target(crate::dropped::local_path(url)?)
}

/// What a click on the path `path` opens (lot T-07b, a path an output names): as `target`.
pub fn path_target(path: PathBuf) -> Option<PathBuf> {
    let meta = std::fs::metadata(&path).ok()?;
    if meta.is_dir() || !runs(&path, meta.permissions().mode()) {
        return Some(path);
    }
    path.parent().map(Path::to_path_buf)
}

/// Whether opening `path` could start something: an executable, a launcher, a script.
fn runs(path: &Path, mode: u32) -> bool {
    let launcher = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "desktop" | "sh" | "appimage"
        )
    });
    launcher || mode & 0o111 != 0
}

/// Opens `path` with `xdg-open`, in a systemd scope of its own (as the links of the web).
pub fn open(path: &Path) {
    let started = mime_apps::launch::command("xdg-open", "xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => tracing::warn!(%error, "the file cannot be opened"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_link_opens_the_file_and_never_runs_a_program() {
        let home = std::env::temp_dir().join(format!("inquiry-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Mes documents")).unwrap();
        let note = home.join("Mes documents/note.txt");
        std::fs::write(&note, "x").unwrap();
        let program = home.join("Mes documents/lancer");
        std::fs::write(&program, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let launcher = home.join("Mes documents/jeu.desktop");
        std::fs::write(&launcher, "[Desktop Entry]\n").unwrap();
        let url = |p: &Path| format!("file://{}", p.display()).replace(' ', "%20");

        assert_eq!(target(&url(&note)), Some(note.clone()));
        assert_eq!(target(&url(&home)), Some(home.clone()));
        let folder = home.join("Mes documents");
        assert_eq!(target(&url(&program)), Some(folder.clone()));
        assert_eq!(target(&url(&launcher)), Some(folder));
        assert_eq!(target(&url(&home.join("absent"))), None);
        assert_eq!(target("file://elsewhere.example/etc/hosts"), None);
        assert_eq!(target("https://example.org/"), None);
        let _ = std::fs::remove_dir_all(&home);
    }
}
