//! A host's files over the connection a terminal already holds (lot T-21): Inquiry's tabs run
//! `ssh` as a ControlMaster (`master_options`), and `sftp` goes through that master's socket,
//! asking for no password a second time. Without a master, `sftp` connects alone with the
//! keys and the agent (`BatchMode`): it never asks anything, it fails and says why.
//!
//! `sftp -b -` reads the commands on its input and writes each one before its output
//! (`sftp> pwd`): the listing is read from there. `ls -lan` is drawn by `sftp` itself, the
//! same whatever the server. Every call blocks: never on an interface thread.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// How long a connection may take to open, and a silent server to be given up on.
const CONNECT_TIMEOUT: u32 = 10;
const ALIVE_INTERVAL: u32 = 10;
/// How long the master stays after its last tab, for the files' panel and a new tab.
const PERSIST: u32 = 60;
/// Most entries kept of a folder.
const MAX_ENTRIES: usize = 20_000;

/// The folder of the masters' sockets: `$XDG_RUNTIME_DIR/inquiry-ssh`, made 0700.
pub fn control_dir() -> Option<PathBuf> {
    use std::os::unix::fs::DirBuilderExt as _;
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    if !run.is_absolute() {
        return None;
    }
    let dir = run.join("inquiry-ssh");
    if !dir.is_dir() {
        std::fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
    }
    Some(dir)
}

/// The options that make a tab's `ssh` the master of its host's connection, or a client of
/// the one already there; the master stays `PERSIST` seconds after its last client.
pub fn master_options(dir: &Path) -> Vec<String> {
    vec![
        "-o".into(),
        "ControlMaster=auto".into(),
        "-o".into(),
        format!("ControlPath={}", dir.join("%C").display()),
        "-o".into(),
        format!("ControlPersist={PERSIST}"),
    ]
}

/// A host to reach: its alias, and the options before it (the master's socket; in the tests,
/// their own configuration).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub alias: String,
    pub options: Vec<String>,
}

impl Target {
    /// `alias`, through the master of `dir` when one is open.
    pub fn of(alias: &str, dir: Option<&Path>) -> Self {
        let mut options = Vec::new();
        if let Some(dir) = dir {
            options.extend([
                "-o".to_owned(),
                "ControlMaster=no".to_owned(),
                "-o".to_owned(),
                format!("ControlPath={}", dir.join("%C").display()),
            ]);
        }
        Self {
            alias: alias.to_owned(),
            options,
        }
    }
}

/// What went wrong, said to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The machine does not answer, or refuses the connection.
    Unreachable,
    /// It wants a password or a passphrase, and no tab holds its connection.
    Login,
    NotFound,
    Denied,
    /// A name `sftp` could not be given: a line break in it.
    Name,
    /// Anything else: `sftp`'s last line.
    Other(String),
}

impl Error {
    fn of(stderr: &str) -> Self {
        let lower = stderr.to_lowercase();
        if lower.contains("permission denied (") || lower.contains("too many authentication") {
            Self::Login
        } else if lower.contains("connection refused")
            || lower.contains("timed out")
            || lower.contains("could not resolve")
            || lower.contains("no route to host")
            || lower.contains("connection closed")
        {
            Self::Unreachable
        } else if lower.contains("no such file") || lower.contains("not found") {
            Self::NotFound
        } else if lower.contains("permission denied") {
            Self::Denied
        } else {
            let last = stderr.lines().rev().find(|l| !l.trim().is_empty());
            Self::Other(last.unwrap_or("sftp").trim().to_owned())
        }
    }
}

/// An entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub link: bool,
    pub size: u64,
    /// `drwxr-xr-x`.
    pub mode: String,
}

/// A folder read: where it is, and its entries, folders first, hidden ones after, then by
/// name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    pub path: String,
    pub entries: Vec<Entry>,
}

/// `path` for `sftp`'s command line: in double quotes, `"` and `\` escaped. Inside quotes
/// `sftp` expands no `*`, `?` or `[`: a file named `*.log` is that file alone.
pub fn quoted(path: &str) -> Result<String, Error> {
    if path.contains(['\n', '\r']) {
        return Err(Error::Name);
    }
    let mut out = String::from("\"");
    for c in path.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    Ok(out)
}

/// Runs `commands` in `sftp`'s batch mode; its output, or what went wrong.
fn batch(target: &Target, commands: &str) -> Result<String, Error> {
    let mut child = Command::new("sftp")
        // Not `-q`: ssh's own words (« Permission denied (publickey) ») say what went wrong.
        .args(["-b", "-"])
        .args(["-o", "BatchMode=yes"])
        .arg("-o")
        .arg(format!("ConnectTimeout={CONNECT_TIMEOUT}"))
        .arg("-o")
        .arg(format!("ServerAliveInterval={ALIVE_INTERVAL}"))
        .args(["-o", "ServerAliveCountMax=2"])
        .args(&target.options)
        .arg("--")
        .arg(&target.alias)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Other(e.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(commands.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|e: io::Error| Error::Other(e.to_string()))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        Ok(stdout)
    } else {
        Err(Error::of(&String::from_utf8_lossy(&output.stderr)))
    }
}

/// The folder `path` (the user's home when `None`) and its entries.
pub fn list(target: &Target, path: Option<&str>) -> Result<Listing, Error> {
    let mut commands = String::new();
    if let Some(path) = path {
        commands.push_str(&format!("cd {}\n", quoted(path)?));
    }
    commands.push_str("pwd\nls -lan\n");
    Ok(listing(&batch(target, &commands)?))
}

/// The listing of `sftp`'s output: the folder of `pwd`, the lines of `ls -lan`.
pub fn listing(output: &str) -> Listing {
    let mut out = Listing::default();
    let mut in_ls = false;
    for line in output.lines() {
        if let Some(command) = line.strip_prefix("sftp> ") {
            in_ls = command.starts_with("ls");
            continue;
        }
        if let Some(path) = line.strip_prefix("Remote working directory: ") {
            out.path = path.to_owned();
            continue;
        }
        if in_ls
            && out.entries.len() < MAX_ENTRIES
            && let Some(entry) = entry(line)
            && entry.name != "."
            && entry.name != ".."
        {
            out.entries.push(entry);
        }
    }
    // Folders first, hidden names after the others, then by name.
    out.entries.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| a.name.starts_with('.').cmp(&b.name.starts_with('.')))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// A line of `ls -ln`: the mode, the links, the owner, the group, the size, three words of
/// date, then the name, spaces kept.
fn entry(line: &str) -> Option<Entry> {
    let mut rest = line;
    let mut fields = Vec::with_capacity(8);
    for _ in 0..8 {
        rest = rest.trim_start_matches(' ');
        let end = rest.find(' ')?;
        fields.push(&rest[..end]);
        rest = &rest[end..];
    }
    let name = rest.strip_prefix(' ')?.trim_start_matches(' ');
    let mode = fields[0];
    if name.is_empty() || mode.len() != 10 {
        return None;
    }
    Some(Entry {
        name: name.to_owned(),
        folder: mode.starts_with('d'),
        link: mode.starts_with('l'),
        size: fields[4].parse().ok()?,
        mode: mode.to_owned(),
    })
}

/// `remote` (a file or a folder) copied into the folder `local`, its dates and modes kept.
pub fn download(target: &Target, remote: &str, local: &Path) -> Result<(), Error> {
    let local = local.to_str().ok_or(Error::Name)?;
    let commands = format!(
        "get -pR {} {}\n",
        quoted(remote)?,
        quoted(&format!("{}/", local.trim_end_matches('/')))?
    );
    batch(target, &commands).map(drop)
}

/// `local` (a file or a folder) copied into the remote folder `remote`.
pub fn upload(target: &Target, local: &Path, remote: &str) -> Result<(), Error> {
    let local = local.to_str().ok_or(Error::Name)?;
    let commands = format!(
        "put -pR {} {}\n",
        quoted(local)?,
        quoted(&format!("{}/", remote.trim_end_matches('/')))?
    );
    batch(target, &commands).map(drop)
}

/// A new folder at `path`.
pub fn mkdir(target: &Target, path: &str) -> Result<(), Error> {
    batch(target, &format!("mkdir {}\n", quoted(path)?)).map(drop)
}

/// The parent of a remote folder: `/srv` for `/srv/www`, `/` for `/`.
pub fn parent(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => trimmed[..i].to_owned(),
    }
}

/// `name` inside the remote folder `path`.
pub fn join(path: &str, name: &str) -> String {
    format!("{}/{name}", path.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listing_is_read_from_sftp_s_output() {
        let output = "sftp> pwd\nRemote working directory: /home/ada\nsftp> ls -lan\n\
            drwxr-xr-x    5 1000     1000         4096 Dec 15 10:00 .\n\
            drwxr-xr-x    3 0        0            4096 Dec  1  2025 ..\n\
            -rw-r--r--    1 1000     1000          220 Dec 15 10:00 .profile\n\
            -rw-r--r--    1 1000     1000      1048576 Dec 15 10:00 notes  de travail.txt\n\
            drwxr-xr-x    2 1000     1000         4096 Dec 15 10:00 www\n\
            lrwxrwxrwx    1 1000     1000            9 Dec 15 10:00 site\n";
        let listing = listing(output);
        assert_eq!(listing.path, "/home/ada");
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["www", "notes  de travail.txt", "site", ".profile"]);
        assert_eq!(listing.entries[1].size, 1_048_576);
        assert!(listing.entries[0].folder && listing.entries[2].link);
    }

    #[test]
    fn paths_are_quoted_for_sftp_and_a_line_break_refused() {
        assert_eq!(quoted("/srv/a b").unwrap(), "\"/srv/a b\"");
        assert_eq!(quoted("say \"hi\"").unwrap(), "\"say \\\"hi\\\"\"");
        assert_eq!(quoted("*.log").unwrap(), "\"*.log\"");
        assert_eq!(quoted("a\nrm x"), Err(Error::Name));
        assert_eq!(parent("/srv/www/"), "/srv");
        assert_eq!(parent("/srv"), "/");
        assert_eq!(join("/srv/", "www"), "/srv/www");
    }

    #[test]
    fn errors_are_said_plainly() {
        assert_eq!(
            Error::of("lea@nas: Permission denied (publickey,password).\r\nConnection closed"),
            Error::Login
        );
        assert_eq!(
            Error::of("ssh: connect to host nas port 22: Connection refused"),
            Error::Unreachable
        );
        assert_eq!(
            Error::of("Couldn't canonicalize: No such file or directory"),
            Error::NotFound
        );
        assert_eq!(
            Error::of("remote open(\"/root/x\"): Permission denied"),
            Error::Denied
        );
        let master = Target::of("nas", Some(Path::new("/run/user/1000/inquiry-ssh")));
        assert_eq!(
            master.options,
            [
                "-o",
                "ControlMaster=no",
                "-o",
                "ControlPath=/run/user/1000/inquiry-ssh/%C"
            ]
        );
    }
}
