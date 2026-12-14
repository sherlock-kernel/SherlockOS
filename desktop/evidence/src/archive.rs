//! Archives (lot E-28): extract a zip, 7z, rar or tar archive, compress a selection to a zip.
//! The work is libarchive's `bsdtar`, always on the system (pacman needs libarchive), which
//! reads zip, 7z, rar (4 and 5), tar and its compressions (gz, bz2, xz, zst, lz4, lzma, lz),
//! keeps the permissions (an AppImage in a zip stays executable), and refuses by default the
//! names that leave the folder (absolute, `..`) and the links that would lead writes outside
//! it. No iced here.
//!
//! An extraction writes into a hidden folder of its own beside the archive, then moves the
//! result in place: a single item at the archive's top level comes out under its own name,
//! several come out in a folder named after the archive, as in Files and the Finder. Stopped
//! or failed, the hidden folder goes and nothing half-written is left. Names of a zip without
//! the UTF-8 flag are read as CP437, the zips of Windows; a zip with a password asks for it.

use std::ffi::OsStr;
use std::io::{BufRead as _, BufReader};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ops;
use crate::transfer_job::Progress;

/// The program that does the work.
const BSDTAR: &str = "bsdtar";

/// The endings of the archives Evidence extracts, the longest first.
const ENDINGS: [&str; 18] = [
    ".tar.gz",
    ".tar.bz2",
    ".tar.xz",
    ".tar.zst",
    ".tar.lz4",
    ".tar.lzma",
    ".tar.lz",
    ".tar.z",
    ".tgz",
    ".tbz2",
    ".tbz",
    ".txz",
    ".tzst",
    ".zip",
    ".7z",
    ".rar",
    ".tar",
    ".cpio",
];

/// Why an archive was not extracted or made.
#[derive(Debug)]
pub enum Error {
    /// `bsdtar` is not there.
    Missing,
    /// Encrypted: no password given, or a wrong one.
    Password {
        wrong: bool,
    },
    /// Stopped by the user; nothing is left.
    Stopped,
    /// What `bsdtar` said, its last line.
    Failed(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use sherlock_ui::texts::evidence as t;
        match self {
            Self::Missing => f.write_str(t::ARCHIVE_TOOL_MISSING.get()),
            Self::Password { wrong: true } => f.write_str(t::ARCHIVE_PASSWORD_WRONG.get()),
            Self::Password { wrong: false } => f.write_str(t::ARCHIVE_PASSWORD_DETAIL.get()),
            Self::Stopped => f.write_str(t::STOPPED.get()),
            Self::Failed(reason) => f.write_str(&t::archive_unreadable(reason)),
            Self::Io(error) => {
                ops::Error::Io(std::io::Error::new(error.kind(), error.to_string())).fmt(f)
            }
        }
    }
}

/// Whether `path` is named as an archive Evidence extracts.
pub fn is_archive(path: &Path) -> bool {
    ending(path.file_name().unwrap_or_default()).is_some()
}

fn ending(name: &OsStr) -> Option<&'static str> {
    let lower = name.to_string_lossy().to_lowercase();
    ENDINGS
        .into_iter()
        .find(|e| lower.len() > e.len() && lower.ends_with(e))
}

/// The archive's name without its ending: the folder it extracts to.
pub fn stem(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    let shown = name.to_string_lossy();
    match ending(name) {
        Some(e) => shown[..shown.len() - e.len()].to_owned(),
        None => shown.into_owned(),
    }
}

/// `bsdtar` with stable messages (names stay UTF-8), no input, and no terminal: asked for a
/// password it cannot read, it gives up instead of waiting.
fn bsdtar() -> Command {
    let mut command = Command::new(BSDTAR);
    command
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: `setsid` is async-signal-safe; it only detaches the child from the terminal.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command
}

fn spawn(command: &mut Command) -> Result<std::process::Child, Error> {
    command.spawn().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Error::Missing,
        _ => Error::Io(error),
    })
}

/// The entries of `archive`, and whether its names are read as CP437.
fn list(archive: &Path) -> Result<(usize, bool), Error> {
    let run = |cp437: bool| -> Result<(String, String, bool), Error> {
        let mut command = bsdtar();
        if cp437 {
            command.args(["--options", "zip:hdrcharset=CP437"]);
        }
        let output = spawn(command.arg("-tf").arg(archive))?.wait_with_output()?;
        Ok((
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
            output.status.success(),
        ))
    };
    let (names, errors, ok) = run(false)?;
    if !ok {
        return Err(failure(&errors));
    }
    // A byte that is not UTF-8 is listed as `\ooo`: a zip of Windows, in CP437.
    let cp437 = names.as_bytes().windows(4).any(|w| {
        w[0] == b'\\' && (b'2'..=b'3').contains(&w[1]) && w[2..].iter().all(u8::is_ascii_digit)
    });
    let count = names.lines().filter(|l| !l.is_empty()).count();
    Ok((count, cp437))
}

/// What `bsdtar`'s messages mean.
fn failure(errors: &str) -> Error {
    if errors.contains("Incorrect passphrase") {
        return Error::Password { wrong: true };
    }
    if errors.contains("passphrase") || errors.contains("Passphrase") {
        return Error::Password { wrong: false };
    }
    let last = errors
        .lines()
        .rev()
        .find(|l| !l.contains("Error exit delayed"))
        .unwrap_or("")
        .trim_start_matches("bsdtar: ")
        .to_owned();
    Error::Failed(last)
}

/// A hidden folder of its own in `dest`.
fn work_dir(dest: &Path, what: &str) -> std::io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = dest.join(format!(".{what}.evidence-{}-{n}", std::process::id()));
    std::fs::create_dir(&dir)?;
    Ok(dir)
}

/// Runs `command`, counting its `-v` lines (one per entry) into `progress`, killed when asked
/// to stop. Its messages, when it fails.
fn run_counted(mut command: Command, progress: &Progress) -> Result<(), Error> {
    let mut child = spawn(&mut command)?;
    let stderr = child.stderr.take().map(BufReader::new);
    let mut errors = String::new();
    if let Some(stderr) = stderr {
        for line in stderr.split(b'\n').map_while(Result::ok) {
            if progress.stopped() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Stopped);
            }
            if line.starts_with(b"x ") || line.starts_with(b"a ") {
                progress.done.fetch_add(1, Ordering::Relaxed);
            }
            // The messages' end, for a failure: « x name: Incorrect passphrase » is an entry's
            // line too.
            errors.push_str(&String::from_utf8_lossy(&line));
            errors.push('\n');
            if errors.len() > 8192 {
                let cut = errors.len() - 4096;
                let cut = (cut..errors.len())
                    .find(|&i| errors.is_char_boundary(i))
                    .unwrap_or(cut);
                errors.drain(..cut);
            }
        }
    }
    let status = child.wait()?;
    if progress.stopped() {
        return Err(Error::Stopped);
    }
    if !status.success() {
        return Err(failure(&errors));
    }
    Ok(())
}

/// Extracts `archive` into `dest`: its single top-level item under its own name, else a
/// folder named after the archive; always that folder with `into_folder`. Returns what was
/// made. A name already taken gets « nom (copie) ».
pub fn extract(
    archive: &Path,
    dest: &Path,
    into_folder: bool,
    password: Option<&str>,
    progress: Arc<Progress>,
) -> Result<PathBuf, Error> {
    let (count, cp437) = list(archive)?;
    progress.total.store(count as u64, Ordering::Relaxed);
    let stem = stem(archive);
    let work = work_dir(dest, &stem)?;
    let mut command = bsdtar();
    command.arg("-xvf").arg(archive).arg("-C").arg(&work);
    if cp437 {
        command.args(["--options", "zip:hdrcharset=CP437"]);
    }
    if let Some(password) = password {
        command.arg("--passphrase").arg(password);
    }
    let placed =
        run_counted(command, &progress).and_then(|()| place(&work, dest, &stem, into_folder));
    if placed.is_err() {
        let _ = std::fs::remove_dir_all(&work);
    }
    placed
}

/// Moves what was extracted into `work` to its place in `dest`.
fn place(work: &Path, dest: &Path, stem: &str, into_folder: bool) -> Result<PathBuf, Error> {
    let items: Vec<_> = std::fs::read_dir(work)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    if let [single] = items.as_slice()
        && !into_folder
    {
        let name = single.file_name().unwrap_or_default();
        let is_dir = std::fs::symlink_metadata(single)?.is_dir();
        let target = dest.join(ops::free_name(dest, name, is_dir));
        ops::rename_noreplace(single, &target)?;
        std::fs::remove_dir(work)?;
        return Ok(target);
    }
    let name = if stem.is_empty() { "Archive" } else { stem };
    let target = dest.join(ops::free_name(dest, OsStr::new(name), true));
    ops::rename_noreplace(work, &target)?;
    Ok(target)
}

/// The name of the zip made from `sources`: the item's, or « Archive » for several.
pub fn zip_name(sources: &[PathBuf]) -> String {
    match sources {
        [one] => format!(
            "{}.zip",
            one.file_name().unwrap_or_default().to_string_lossy()
        ),
        _ => format!("{}.zip", sherlock_ui::texts::evidence::ARCHIVE_NAME.get()),
    }
}

/// Makes a zip in `dest` of `sources`, all in `dest` (a selection of the folder shown), the
/// permissions kept. Written under a hidden name, then renamed: stopped, nothing is left.
pub fn compress(
    sources: &[PathBuf],
    dest: &Path,
    progress: Arc<Progress>,
) -> Result<PathBuf, Error> {
    progress
        .total
        .store(count_entries(sources), Ordering::Relaxed);
    let name = zip_name(sources);
    let target = dest.join(ops::free_name(dest, OsStr::new(&name), false));
    let part = dest.join(format!(".{name}.evidence-{}.part", std::process::id()));
    let mut command = bsdtar();
    command
        .args(["--format", "zip", "-cvf"])
        .arg(&part)
        .arg("-C")
        .arg(dest)
        .arg("--");
    for source in sources {
        command.arg(source.file_name().ok_or(Error::Failed(String::new()))?);
    }
    let made = run_counted(command, &progress).and_then(|()| {
        ops::rename_noreplace(&part, &target)?;
        Ok(target)
    });
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    made
}

/// The entries under `sources`, as `bsdtar -v` counts them, at most 200 000.
fn count_entries(sources: &[PathBuf]) -> u64 {
    let mut stack = sources.to_vec();
    let mut seen = 0u64;
    while let Some(path) = stack.pop() {
        seen += 1;
        if seen > 200_000 {
            break;
        }
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir())
            && let Ok(items) = std::fs::read_dir(&path)
        {
            stack.extend(items.filter_map(Result::ok).map(|i| i.path()));
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    fn p() -> Arc<Progress> {
        Arc::new(Progress::default())
    }

    #[test]
    fn archives_are_known_by_their_names() {
        assert!(is_archive(Path::new("/t/Etcher-linux-x64-2.1.12.zip")));
        assert!(is_archive(Path::new("a.TAR.GZ")));
        assert!(is_archive(Path::new("b.7z")) && is_archive(Path::new("c.rar")));
        assert!(!is_archive(Path::new("rapport.pdf")) && !is_archive(Path::new(".zip")));
        assert_eq!(
            stem(Path::new("/t/Etcher-linux-x64-2.1.12.zip")),
            "Etcher-linux-x64-2.1.12"
        );
        assert_eq!(stem(Path::new("src.tar.zst")), "src");
    }

    /// The owner's case: a zip holding one AppImage comes out beside it, still executable; a
    /// zip of several items comes out in a folder named after it; compressed again, read back.
    #[test]
    fn a_zip_comes_out_whole_and_executable() {
        let tmp = TempDir::new("archive-zip");
        let dir = tmp.path();
        let app = dir.join("balenaEtcher.AppImage");
        fs::write(&app, "#!/bin/sh\necho ok\n").expect("write");
        fs::set_permissions(&app, fs::Permissions::from_mode(0o755)).expect("mode");
        let zip = compress(std::slice::from_ref(&app), dir, p()).expect("compress");
        assert_eq!(zip, dir.join("balenaEtcher.AppImage.zip"));
        fs::remove_file(&app).expect("remove");

        let progress = p();
        let out = extract(&zip, dir, false, None, progress.clone()).expect("extract");
        assert_eq!(out, app);
        assert_eq!(
            fs::metadata(&app).expect("out").permissions().mode() & 0o111,
            0o111
        );
        assert_eq!(progress.fraction(), 1.0);
        // Again: the name is taken, « (copie) ».
        let again = extract(&zip, dir, false, None, p()).expect("again");
        assert_ne!(again, app);
        assert!(again.exists());
        // Into a folder of its name.
        let folder = extract(&zip, dir, true, None, p()).expect("folder");
        assert!(folder.is_dir() && folder.join("balenaEtcher.AppImage").exists());
        // No hidden work folder left.
        assert!(fs::read_dir(dir).expect("list").all(|e| {
            !e.expect("entry")
                .file_name()
                .to_string_lossy()
                .starts_with('.')
        }));
    }

    #[test]
    fn several_items_come_out_in_a_folder_and_tars_too() {
        let tmp = TempDir::new("archive-tar");
        let dir = tmp.path();
        fs::create_dir(dir.join("docs")).expect("folder");
        fs::write(dir.join("docs/a.txt"), "a").expect("write");
        fs::write(dir.join("b.txt"), "b").expect("write");
        let status = Command::new(BSDTAR)
            .args(["-czf", "projet.tar.gz", "docs", "b.txt"])
            .current_dir(dir)
            .status()
            .expect("bsdtar");
        assert!(status.success());
        let out = extract(&dir.join("projet.tar.gz"), dir, false, None, p()).expect("extract");
        assert_eq!(out, dir.join("projet"));
        assert_eq!(
            fs::read_to_string(out.join("docs/a.txt")).expect("read"),
            "a"
        );
        assert_eq!(fs::read_to_string(out.join("b.txt")).expect("read"), "b");
        // Several selected items: « Archive.zip ».
        let zip = compress(&[dir.join("docs"), dir.join("b.txt")], dir, p()).expect("zip");
        assert_eq!(zip.extension(), Some(OsStr::new("zip")));
    }

    /// A zip of Windows names its files in CP437, without the UTF-8 flag: « cafés.txt ».
    #[test]
    fn names_of_a_windows_zip_are_read_as_cp437() {
        let tmp = TempDir::new("archive-cp437");
        let dir = tmp.path();
        fs::write(dir.join("cafQQ.txt"), "x").expect("write");
        let zip = compress(&[dir.join("cafQQ.txt")], dir, p()).expect("zip");
        fs::remove_file(dir.join("cafQQ.txt")).expect("remove");
        // The name's bytes as Windows writes them: « é » is 0x82 in CP437.
        let bytes = fs::read(&zip).expect("read");
        fs::write(&zip, replace(&bytes, b"cafQQ", b"caf\x82s")).expect("write");
        let out = extract(&zip, dir, false, None, p()).expect("extract");
        assert_eq!(out, dir.join("cafés.txt"));
    }

    fn replace(haystack: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < haystack.len() {
            if haystack[i..].starts_with(from) {
                out.extend_from_slice(to);
                i += from.len();
            } else {
                out.push(haystack[i]);
                i += 1;
            }
        }
        out
    }

    #[test]
    fn a_zip_with_a_password_asks_for_it() {
        let tmp = TempDir::new("archive-password");
        let dir = tmp.path();
        fs::write(dir.join("secret.txt"), "chut").expect("write");
        let status = Command::new(BSDTAR)
            .args(["--format", "zip", "--options", "zip:encryption=zipcrypt"])
            .args(["--passphrase", "sesame", "-cf", "coffre.zip", "secret.txt"])
            .current_dir(dir)
            .status()
            .expect("bsdtar");
        assert!(status.success());
        fs::remove_file(dir.join("secret.txt")).expect("remove");
        let zip = dir.join("coffre.zip");
        assert!(matches!(
            extract(&zip, dir, false, None, p()),
            Err(Error::Password { wrong: false })
        ));
        assert!(matches!(
            extract(&zip, dir, false, Some("faux"), p()),
            Err(Error::Password { wrong: true })
        ));
        let out = extract(&zip, dir, false, Some("sesame"), p()).expect("extract");
        assert_eq!(fs::read_to_string(out).expect("read"), "chut");
        assert_eq!(
            fs::read_dir(dir).expect("list").count(),
            2,
            "nothing else left"
        );
    }

    #[test]
    fn a_stopped_extraction_leaves_nothing() {
        let tmp = TempDir::new("archive-stop");
        let dir = tmp.path();
        fs::write(dir.join("a.txt"), "a").expect("write");
        let zip = compress(&[dir.join("a.txt")], dir, p()).expect("zip");
        let stopped = p();
        stopped.stop();
        let out = tmp.path().join("out");
        fs::create_dir(&out).expect("folder");
        assert!(matches!(
            extract(&zip, &out, false, None, stopped),
            Err(Error::Stopped)
        ));
        assert_eq!(fs::read_dir(&out).expect("list").count(), 0);
    }
}
