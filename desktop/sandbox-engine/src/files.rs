//! A sandbox's files (lot L-24): a folder's entries, read by the guest with the image's own
//! `stat`; a file of the machine put into a folder, and one taken out, by `podman cp`, which
//! reads and writes the container's root on the host (krun shares it with the VM).

use std::path::{Path, PathBuf};
use std::time::Duration;

use sandbox_guest::wire::Request;

use crate::engine::{Engine, container};
use crate::podman::{Failure, QUICK};

/// The entries listed of a folder at most: a folder of a million files lists its first.
pub const MAX_ENTRIES: usize = 2000;
/// What the guest may write for that many entries.
const LIMIT: usize = 512 * 1024;

/// Each entry of the folder `$1`, hidden ones included: its kind, size, change time and name,
/// a tab between, by `stat`, which GNU and BusyBox both have. Nothing when it is no folder.
const LIST: &str = r#"cd -- "$1" || exit 3
for f in * .[!.]* ..?*; do
  if [ -e "$f" ] || [ -L "$f" ]; then
    stat -c '%F	%s	%Y	%n' -- "$f" 2>/dev/null
  fi
done"#;

/// An entry of a sandbox's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// When it changed, in seconds since 1970.
    pub modified: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
    Link,
    Other,
}

/// The entries `stat` wrote, folders first, then by name; a line it did not write is left out.
pub fn parse(out: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = out
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, '\t');
            let kind = match fields.next()? {
                "directory" => Kind::Folder,
                "symbolic link" => Kind::Link,
                kind if kind.contains("regular") => Kind::File,
                _ => Kind::Other,
            };
            let size = fields.next()?.parse().ok()?;
            let modified = fields.next()?.parse().ok()?;
            let name = fields.next()?.to_owned();
            (!name.is_empty() && name != "." && name != "..").then_some(Entry {
                name,
                kind,
                size,
                modified,
            })
        })
        .take(MAX_ENTRIES)
        .collect();
    entries.sort_by(|a, b| {
        (a.kind != Kind::Folder)
            .cmp(&(b.kind != Kind::Folder))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries
}

/// `dir/name`, a path of the sandbox, when `dir` is absolute and `name` one entry's name.
pub fn inside(dir: &str, name: &str) -> Option<String> {
    let fits = dir.starts_with('/')
        && !dir.contains('\0')
        && !name.is_empty()
        && !matches!(name, "." | "..")
        && !name.contains(['/', '\0']);
    fits.then(|| format!("{}/{name}", dir.trim_end_matches('/')))
}

/// The folder above `dir`; `/` stays `/`.
pub fn parent(dir: &str) -> String {
    match dir.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/".to_owned(),
        Some((above, _)) => above.to_owned(),
    }
}

/// `name` in `folder`, else `name (2)`, `name (3)`… before its extension: never over a file.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| folder.join(format!("{stem} ({n}){extension}")))
        .find(|path| !path.exists())
        .unwrap_or(first)
}

impl Engine {
    /// The entries of `dir`, a folder of the running sandbox `name`.
    pub fn files(&self, name: &str, dir: &str) -> Result<Vec<Entry>, Failure> {
        if !dir.starts_with('/') || dir.contains('\0') {
            return Err(Failure::Io(format!("{dir} is not a folder of the sandbox")));
        }
        let request = Request {
            argv: ["/bin/sh", "-c", LIST, "sh", dir]
                .map(str::to_owned)
                .to_vec(),
            // `stat`'s kinds in English, whatever the image's language.
            env: vec![("LC_ALL".into(), "C".into())],
            ..Request::default()
        };
        let out = self.run(name, &request, b"", LIMIT, Duration::from_secs(10))?;
        match out.status.map(|s| s.code()) {
            Some(0) => Ok(parse(&String::from_utf8_lossy(&out.stdout))),
            Some(3) => Err(Failure::Io(format!("{dir} is not a folder of the sandbox"))),
            _ => Err(Failure::Guest(
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            )),
        }
    }

    /// The file or folder `file` of the machine copied into `dir` of the sandbox; its path
    /// there.
    pub fn put(&self, name: &str, file: &Path, dir: &str) -> Result<String, Failure> {
        let file_name = file
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Failure::Io(format!("{} has no name", file.display())))?;
        let target = inside(dir, file_name)
            .ok_or_else(|| Failure::Io(format!("{dir} is not a folder of the sandbox")))?;
        if !file.exists() {
            return Err(Failure::Io(format!("{} is not there", file.display())));
        }
        self.get(name)?;
        let source = file.to_string_lossy().into_owned();
        let to = format!("{}:{target}", container(name));
        self.podman.run(&["cp", "--", &source, &to], QUICK)?;
        Ok(target)
    }

    /// The file or folder `path` of the sandbox copied into `folder` of the machine, under a
    /// name no file has there; its path.
    pub fn take(&self, name: &str, path: &str, folder: &Path) -> Result<PathBuf, Failure> {
        let file_name = path
            .rsplit_once('/')
            .map(|(_, n)| n)
            .filter(|n| inside("/", n).is_some() && path.starts_with('/'))
            .ok_or_else(|| Failure::Io(format!("{path} is not a file of the sandbox")))?;
        self.get(name)?;
        let target = free_path(folder, file_name);
        let from = format!("{}:{path}", container(name));
        let to = target.to_string_lossy().into_owned();
        self.podman.run(&["cp", "--", &from, &to], QUICK)?;
        Ok(target)
    }
}
