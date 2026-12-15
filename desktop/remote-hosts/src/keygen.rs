//! An ed25519 key made in one click (lot T-04), by `ssh-keygen`. Its passphrase is typed on a
//! pseudo-terminal, as a person would: on the command line (`-N`), any program of the machine
//! could read it in `/proc`.

use std::io::{self, Read as _, Write as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Longest wait for ssh-keygen (making an ed25519 key takes milliseconds).
const PATIENCE: Duration = Duration::from_secs(20);

/// A free path for a new key in `ssh_dir`: `id_ed25519_<alias>`, numbered when taken.
pub fn free_path(ssh_dir: &Path, alias: &str) -> PathBuf {
    let base = format!("id_ed25519_{}", crate::store::alias_of(alias));
    let mut path = ssh_dir.join(&base);
    let mut n = 2;
    while path.exists() || path.with_extension("pub").exists() {
        path = ssh_dir.join(format!("{base}_{n}"));
        n += 1;
    }
    path
}

/// Makes an ed25519 key at `path` (and `path.pub`), commented `comment`, protected by
/// `passphrase` (none when empty). Never writes over a file. Waits for ssh-keygen: not on an
/// interface thread.
pub fn generate(path: &Path, comment: &str, passphrase: &str) -> io::Result<()> {
    if path.exists() || public_path(path).exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if comment.starts_with('-') || comment.chars().any(char::is_control) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if passphrase.contains(['\n', '\r']) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if let Some(dir) = path.parent() {
        use std::os::unix::fs::DirBuilderExt as _;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    let mut command = Command::new("ssh-keygen");
    command
        .args(["-q", "-t", "ed25519", "-C", comment, "-f"])
        .arg(path);
    if passphrase.is_empty() {
        let status = command
            .args(["-N", ""])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        return if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("ssh-keygen failed"))
        };
    }
    let (master, slave) = open_pty()?;
    let fd = slave.as_raw_fd();
    command
        .stdin(Stdio::from(slave.try_clone()?))
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave));
    // SAFETY: between fork and exec, only async-signal-safe calls (setsid, ioctl) on the
    // child's own descriptors: the pseudo-terminal becomes its controlling terminal, where
    // ssh-keygen asks (`/dev/tty`).
    unsafe {
        command.pre_exec(move || {
            if libc::setsid() < 0 || libc::ioctl(fd, libc::TIOCSCTTY, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    drop(command);
    let mut terminal = std::fs::File::from(master);
    let start = Instant::now();
    let mut seen = String::new();
    let mut typed = 0;
    let mut piece = [0u8; 1024];
    while typed < 2 && start.elapsed() < PATIENCE {
        if !readable(terminal.as_raw_fd(), Duration::from_millis(200)) {
            if child.try_wait()?.is_some() {
                break;
            }
            continue;
        }
        let n = match terminal.read(&mut piece) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        seen.push_str(&String::from_utf8_lossy(&piece[..n]).to_lowercase());
        // « Enter passphrase (empty for no passphrase): », then « Enter same passphrase again: ».
        if seen.contains("passphrase") && seen.trim_end().ends_with(':') {
            terminal.write_all(passphrase.as_bytes())?;
            terminal.write_all(b"\n")?;
            typed += 1;
            seen.clear();
        }
    }
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() && typed == 2 {
                Ok(())
            } else {
                Err(io::Error::other("ssh-keygen failed"))
            };
        }
        if start.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::ErrorKind::TimedOut.into());
        }
        // Keep the pseudo-terminal drained.
        if readable(terminal.as_raw_fd(), Duration::from_millis(50)) {
            let _ = terminal.read(&mut piece);
        }
    }
}

/// `path.pub`.
pub fn public_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".pub");
    PathBuf::from(name)
}

/// The public key of the private key at `path`, one line, for « Copier la clé publique ».
pub fn public_key(path: &Path) -> io::Result<String> {
    let text = mime_apps::file::read_bounded(&public_path(path), 16 << 10)?;
    Ok(text.trim().to_owned())
}

/// The command that installs the public key of `key` on the host `alias` (« Installer sur le
/// serveur »): `ssh-copy-id`, run in a terminal where it asks the password once.
pub fn copy_id_command(alias: &str, key: &Path) -> Vec<String> {
    vec![
        "ssh-copy-id".into(),
        "-i".into(),
        public_path(key).to_string_lossy().into_owned(),
        "--".into(),
        alias.into(),
    ]
}

fn open_pty() -> io::Result<(OwnedFd, OwnedFd)> {
    let (mut master, mut slave) = (-1, -1);
    // SAFETY: two out-parameters on the stack; null name, termios and size are allowed.
    let done = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if done < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both descriptors were just opened by openpty and are owned by nothing else.
    Ok(unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) })
}

fn readable(fd: i32, wait: Duration) -> bool {
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: one valid `pollfd`, on the stack, for the duration of the call.
    unsafe { libc::poll(&mut poll, 1, ms) > 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("remote-hosts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn have_keygen() -> bool {
        Command::new("ssh-keygen")
            .arg("-?")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    }

    /// A key with a passphrase: made, its public key read, and the passphrase opens it (and
    /// only it does), checked by `ssh-keygen -y -P`.
    #[test]
    fn a_key_is_made_with_its_passphrase_typed_on_a_terminal() {
        if !have_keygen() {
            return;
        }
        let dir = scratch("keygen");
        let path = free_path(&dir, "Serveur maison");
        assert_eq!(path, dir.join("id_ed25519_serveur-maison"));
        generate(&path, "lea@portable", "très secret").unwrap();
        let public = public_key(&path).unwrap();
        assert!(public.starts_with("ssh-ed25519 ") && public.ends_with(" lea@portable"));
        let opens = |pass: &str| {
            Command::new("ssh-keygen")
                .args(["-y", "-P", pass, "-f"])
                .arg(&path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        assert!(opens("très secret"));
        assert!(!opens(""));
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // Never over a key that is there.
        assert_eq!(
            generate(&path, "x", "").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            free_path(&dir, "Serveur maison"),
            dir.join("id_ed25519_serveur-maison_2")
        );
        generate(&free_path(&dir, "vide"), "x", "").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_install_command_names_the_public_key() {
        assert_eq!(
            copy_id_command("nas", Path::new("/home/lea/.ssh/id_ed25519_nas")),
            [
                "ssh-copy-id",
                "-i",
                "/home/lea/.ssh/id_ed25519_nas.pub",
                "--",
                "nas"
            ]
        );
    }
}
