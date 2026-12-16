//! The command line, as terminals take it: `-e`, `-x` or `--` then a program and its arguments
//! (all that follows is its own), `--working-directory`, `-d` or `--dir` then a folder. A
//! `.desktop` launcher passes `-e`, `xdg-terminal-exec` passes the program after `--`.
//!
//! A host's tab (lot T-25): `--host <alias> [--cwd <folder>]`, or one address
//! `ssh://[user@]alias[:port]/folder` (`sftp://` too, as Evidence names its servers). The tab is
//! the one « Serveurs » opens: the host's key checked, its secret from the keyring, its files
//! beside it, its colour on the tab; the shell starts in the folder.

use std::path::PathBuf;

use crate::pane::Launch;

pub const USAGE: &str = "sherlockos-terminal [--working-directory <folder>] [--sandbox <name>] \
     [--host <alias> [--cwd <folder>] | ssh://[user@]alias[:port]/folder] \
     [-e <program> [arguments…]]";

/// A host's tab asked on the command line (lot T-25).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostStart {
    /// A saved host's alias, or what ssh takes: `nas.local`, `ada@nas.local`.
    pub alias: String,
    /// The port of an address that names one (`ssh://nas.local:2222/`).
    pub port: Option<u16>,
    /// The folder the shell starts in, as the server names it; its home folder when none.
    pub folder: Option<String>,
}

/// `ssh://[user@]alias[:port]/folder` or `sftp://…`: the host and the folder, its
/// percent-encoding read (`%20` a space).
pub fn host_address(text: &str) -> Option<HostStart> {
    let (scheme, rest) = text.split_once("://")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "ssh" | "sftp") {
        return None;
    }
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let (alias, port) = match authority.rsplit_once(':') {
        Some((alias, port)) => (alias, Some(port.parse::<u16>().ok()?)),
        None => (authority, None),
    };
    let alias = decoded(alias);
    if alias.is_empty() || alias.starts_with('-') || alias.chars().any(char::is_whitespace) {
        return None;
    }
    Some(HostStart {
        alias,
        port,
        folder: (!path.is_empty()).then(|| decoded(path)),
    })
}

/// `%XX` read back into its byte, the rest as it is.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What is wrong with the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrong(pub String);

impl std::fmt::Display for Wrong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for Wrong {}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Launch, Wrong> {
    parse_start(args).map(|(launch, _)| launch)
}

/// The command line: what the first tab runs, or the host it connects to (lot T-25).
pub fn parse_start(
    args: impl IntoIterator<Item = String>,
) -> Result<(Launch, Option<HostStart>), Wrong> {
    let mut launch = Launch::default();
    let mut host: Option<HostStart> = None;
    let mut folder = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--host" => {
                let alias = args
                    .next()
                    .filter(|a| !a.is_empty() && !a.starts_with('-'))
                    .ok_or_else(|| Wrong(format!("{arg} needs a host")))?;
                host = Some(HostStart {
                    alias,
                    ..HostStart::default()
                });
            }
            "--cwd" => {
                folder = Some(
                    args.next()
                        .filter(|f| !f.is_empty())
                        .ok_or_else(|| Wrong(format!("{arg} needs a folder")))?,
                );
            }
            "-e" | "-x" | "--" | "--command" => {
                launch.command = args.by_ref().collect();
                if launch.command.is_empty() {
                    return Err(Wrong(format!("{arg} needs a program")));
                }
            }
            "--working-directory" | "-d" | "--dir" => {
                let folder = args
                    .next()
                    .ok_or_else(|| Wrong(format!("{arg} needs a folder")))?;
                launch.directory = Some(PathBuf::from(folder));
            }
            // The Lab opens a sandbox's shell this way: the tab says so (lot T-02).
            "--sandbox" => {
                let name = args
                    .next()
                    .ok_or_else(|| Wrong(format!("{arg} needs a name")))?;
                launch.inside = Some(crate::pane::Inside::Sandbox(name));
            }
            other => {
                if let Some(folder) = other.strip_prefix("--working-directory=") {
                    launch.directory = Some(PathBuf::from(folder));
                } else if let Some(address) = host_address(other) {
                    host = Some(address);
                } else if other.contains("://") {
                    return Err(Wrong(format!("not an ssh:// or sftp:// address: {other}")));
                } else {
                    return Err(Wrong(format!("unknown option {other}")));
                }
            }
        }
    }
    match (&mut host, folder) {
        (Some(host), Some(folder)) => host.folder = Some(folder),
        (None, Some(_)) => return Err(Wrong("--cwd needs --host".into())),
        _ => {}
    }
    if host.is_some() && !launch.command.is_empty() {
        return Err(Wrong(
            "--host runs a shell on the host, not a program".into(),
        ));
    }
    Ok((launch, host))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Launch, Wrong> {
        parse(args.iter().map(|a| (*a).to_owned()))
    }

    #[test]
    fn a_program_after_e_keeps_all_its_arguments() {
        let launch = parsed(&["--working-directory", "/tmp", "-e", "vim", "-e", "x"]).unwrap();
        assert_eq!(launch.command, ["vim", "-e", "x"]);
        assert_eq!(launch.directory, Some(PathBuf::from("/tmp")));
        assert_eq!(parsed(&["--", "htop"]).unwrap().command, ["htop"]);
        assert_eq!(parsed(&[]).unwrap(), Launch::default());
        assert!(parsed(&["-e"]).is_err());
        assert!(parsed(&["--nope"]).is_err());
        let sandbox = parsed(&["--sandbox", "essai", "-e", "sh"]).unwrap();
        assert_eq!(
            sandbox.inside,
            Some(crate::pane::Inside::Sandbox("essai".into()))
        );
    }

    fn host(args: &[&str]) -> Result<Option<HostStart>, Wrong> {
        parse_start(args.iter().map(|a| (*a).to_owned())).map(|(_, host)| host)
    }

    fn start(alias: &str, port: Option<u16>, folder: Option<&str>) -> Option<HostStart> {
        Some(HostStart {
            alias: alias.into(),
            port,
            folder: folder.map(Into::into),
        })
    }

    /// Lot T-25: a host's tab from the command line, as Evidence's « Ouvrir un terminal ici »
    /// asks it.
    #[test]
    fn a_host_and_its_folder_are_asked_by_option_or_by_address() {
        assert_eq!(
            host(&["--host", "nas", "--cwd", "/srv/www"]).unwrap(),
            start("nas", None, Some("/srv/www"))
        );
        assert_eq!(
            host(&["--cwd", "/srv", "--host", "nas"]).unwrap(),
            start("nas", None, Some("/srv"))
        );
        assert_eq!(host(&["--host", "nas"]).unwrap(), start("nas", None, None));
        assert_eq!(
            host(&["ssh://nas/srv/mes%20notes"]).unwrap(),
            start("nas", None, Some("/srv/mes notes"))
        );
        assert_eq!(
            host(&["sftp://ada@pi.local:2222/home/ada"]).unwrap(),
            start("ada@pi.local", Some(2222), Some("/home/ada"))
        );
        // The root is a folder; no path is the home folder.
        assert_eq!(
            host(&["ssh://nas/"]).unwrap(),
            start("nas", None, Some("/"))
        );
        assert_eq!(host(&["ssh://nas"]).unwrap(), start("nas", None, None));
        // A `%` at the very end is kept as it is; one before two digits is read.
        assert_eq!(
            host(&["ssh://nas/a%"]).unwrap(),
            start("nas", None, Some("/a%"))
        );
        assert_eq!(
            host(&["ssh://nas/a%41"]).unwrap(),
            start("nas", None, Some("/aA"))
        );
        // What is no host is refused, never handed to ssh as an option.
        assert!(host(&["--host"]).is_err());
        assert!(host(&["--host", "-oProxyCommand=x"]).is_err());
        assert!(host(&["ssh://-oProxyCommand=x/"]).is_err());
        assert!(host(&["ssh://nas:port/"]).is_err());
        assert!(host(&["--cwd", "/srv"]).is_err());
        assert!(host(&["https://example.org/"]).is_err());
        assert!(host(&["--host", "nas", "-e", "htop"]).is_err());
        // Without a host, nothing changes.
        assert_eq!(host(&["--working-directory", "/tmp"]).unwrap(), None);
    }
}
