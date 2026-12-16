//! What Evidence offers on a server's folder (lot E-41): « Ajouter aux signets » keeps it among
//! the saved server's bookmarks, in the vault Inquiry reads too, and « Ouvrir un terminal ici »
//! opens Inquiry on an SSH server, in that folder, by the host's alias when it is saved.

use std::path::{Path, PathBuf};
use std::process::Command as Process;

use iced::Task;

use super::{App, Location, Message, ServerMessage};
use crate::hosts::{Bookmark, SavedHost};
use crate::listing::Kind;
use crate::remote::{self, Address};

/// The terminal's program and arguments for a shell in `dir`: on an SSH server (`mount`, the
/// server and its FUSE folder), Inquiry's tab of that host in the same folder (lot E-42, the
/// options of lot T-25): `--host <alias> --cwd <folder>` when the vault has it, which
/// « Serveurs » connects with its key checked, its secret, its colour and its files beside it;
/// else `ssh://ada@nas.local:2222/<folder>`, what ssh knows by that name. Elsewhere `None`,
/// the desktop's terminal opening in the folder itself.
pub fn ssh_terminal(
    dir: &Path,
    mount: Option<(Address, PathBuf)>,
    alias: Option<&str>,
) -> Option<(&'static str, Vec<String>)> {
    let (address, mount) = mount.filter(|(a, _)| a.protocol.is_ssh())?;
    let folder = remote::server_path(&address, &mount, dir);
    let args = match alias {
        Some(alias) => vec![
            "--host".to_owned(),
            alias.to_owned(),
            "--cwd".to_owned(),
            folder,
        ],
        // An IPv6 machine in brackets has no `ssh://` Inquiry reads: ssh in a plain tab.
        None if address.host.contains(':') => {
            let mut args = vec!["-e".to_owned()];
            args.extend(remote::ssh_command(&address, None, &folder));
            args
        }
        None => vec![inquiry_address(&address, &folder)],
    };
    Some(("sherlockos-terminal", args))
}

/// `ssh://[user@]machine[:port]/folder`, the folder percent-encoded, as Inquiry reads it.
fn inquiry_address(address: &Address, folder: &str) -> String {
    let mut text = String::from("ssh://");
    if !address.user.is_empty() {
        text.push_str(&encoded(&address.user));
        text.push('@');
    }
    text.push_str(&address.host);
    if let Some(port) = address.port.filter(|&p| p != 22) {
        text.push_str(&format!(":{port}"));
    }
    if !folder.starts_with('/') {
        text.push('/');
    }
    text.push_str(&encoded(folder));
    text
}

/// Every byte but letters, digits, `/` and `-_.~` as `%XX`.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

impl App {
    /// The folder a command is about: the folder selected alone, else the one shown.
    pub(crate) fn folder_here(&self) -> Option<PathBuf> {
        let selected: Vec<_> = self
            .selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .collect();
        match (&self.location, selected.as_slice()) {
            (Location::Folder(_), [one]) if one.kind == Kind::Folder => Some(one.path.clone()),
            (Location::Folder(dir), _) => Some(dir.clone()),
            (Location::Trash, _) => None,
        }
    }

    /// The saved server `address` is, if any.
    fn saved_host(&self, address: &Address) -> Option<&SavedHost> {
        self.remote.hosts.iter().find(|h| h.is(address))
    }

    /// The folder here as a bookmark of its saved server: the host, the bookmark, and whether
    /// it is kept already. `None` off a server, or on one not saved.
    pub(crate) fn bookmark_here(&self) -> Option<(SavedHost, Bookmark, bool)> {
        let dir = self.folder_here()?;
        let (address, mount) = remote::mount_of(&dir)?;
        let host = self.saved_host(&address)?;
        let path = remote::server_path(&address, &mount, &dir);
        let name = match dir.strip_prefix(&mount) {
            Ok(below) if below.as_os_str().is_empty() => host.name.clone(),
            _ => dir
                .file_name()
                .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned()),
        };
        let kept = host.bookmarks.iter().any(|b| b.path == path);
        Some((host.clone(), Bookmark { name, path }, kept))
    }

    /// Whether « Ouvrir un terminal ici » opens a shell on an SSH server.
    pub(crate) fn ssh_here(&self) -> bool {
        self.folder_here()
            .and_then(|dir| remote::mount_of(&dir))
            .is_some_and(|(a, _)| a.protocol.is_ssh())
    }

    /// « Ajouter aux signets » or « Retirer des signets »: written in the vault off the
    /// interface thread, then read again.
    pub(super) fn toggle_bookmark(&mut self) -> Task<Message> {
        let (Some((host, bookmark, kept)), Some(places)) =
            (self.bookmark_here(), self.remote.places.clone())
        else {
            return Task::none();
        };
        tracing::info!(keep = !kept, "a server's bookmark");
        Task::perform(
            async move {
                if let Err(error) = crate::hosts::bookmark(&places, &host.address, bookmark, !kept)
                {
                    tracing::warn!(%error, "the bookmark is not written");
                }
                crate::hosts::read(&places)
            },
            |hosts| Message::Server(ServerMessage::Hosts(hosts)),
        )
    }

    /// « Ouvrir un terminal ici »: on an SSH server, Inquiry's tab of that host in the same
    /// folder; elsewhere the desktop's terminal, in the folder.
    pub(super) fn terminal_here(&mut self) -> Task<Message> {
        let Some(dir) = self.folder_here() else {
            return Task::none();
        };
        let mount = remote::mount_of(&dir);
        let alias = mount
            .as_ref()
            .and_then(|(address, _)| self.saved_host(address))
            .map(|h| h.alias.clone());
        let command = match ssh_terminal(&dir, mount, alias.as_deref()) {
            Some((program, args)) => {
                let mut command = Process::new(program);
                command.args(args);
                command
            }
            None => {
                let terminal = "x-terminal-emulator";
                let mut command = mime_apps::launch::command(terminal, terminal);
                command.current_dir(dir);
                command
            }
        };
        self.launch(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `evidence sftp://nas/srv`: a server to connect at start, never a web address nor a
    /// local file (lot E-41).
    #[test]
    fn a_servers_address_is_an_argument_of_its_own() {
        let server = |arg: &str| crate::app::server_argument(arg).map(|a| a.uri());
        assert_eq!(
            server("sftp://nas/srv/www"),
            Some("sftp://nas/srv/www".into())
        );
        assert_eq!(
            server("ssh://ada@pi.local/"),
            Some("sftp://ada@pi.local/".into())
        );
        assert_eq!(
            server("smb://nas.local/photos"),
            Some("smb://nas.local/photos".into())
        );
        assert_eq!(
            server("davs://cloud.example.org/"),
            Some("davs://cloud.example.org/".into())
        );
        for other in [
            "https://example.org/",
            "file:///home/ada",
            "/home/ada",
            "trash:///",
        ] {
            assert_eq!(server(other), None, "{other}");
        }
    }

    /// Lot E-42: Inquiry's tab of the host (its options of lot T-25), not a bare ssh.
    #[test]
    fn a_terminal_on_an_ssh_server_is_inquiry_s_tab_of_that_host() {
        let address = Address::parse("sftp://ada@nas.local:2222/")
            .expect("an address")
            .0;
        let mount = PathBuf::from("/run/gvfs/sftp:host=nas.local,port=2222,user=ada");
        let dir = mount.join("srv/l'été");
        let (program, args) =
            ssh_terminal(&dir, Some((address.clone(), mount.clone())), Some("nas")).unwrap();
        assert_eq!(program, "sherlockos-terminal");
        assert_eq!(args, ["--host", "nas", "--cwd", "/srv/l'été"]);
        // Not saved: the machine, its port and user in the address, the folder encoded.
        let (_, args) = ssh_terminal(&dir, Some((address, mount.clone())), None).unwrap();
        assert_eq!(args, ["ssh://ada@nas.local:2222/srv/l%27%C3%A9t%C3%A9"]);
        let plain = Address::parse("sftp://pi.local/").expect("an address").0;
        let (_, args) = ssh_terminal(&mount, Some((plain, mount.clone())), None).unwrap();
        assert_eq!(args, ["ssh://pi.local/"]);
        // A machine Inquiry's address cannot name (IPv6): ssh in a plain tab, as before.
        let v6 = Address::parse("sftp://ada@[fe80::1]/")
            .expect("an address")
            .0;
        let (_, args) = ssh_terminal(&mount, Some((v6, mount.clone())), None).unwrap();
        assert_eq!(args[..3], ["-e", "ssh", "-t"]);
        // Another protocol, or a local folder: the desktop's terminal.
        let ftp = Address::parse("ftp://ftp.example.org/")
            .expect("an address")
            .0;
        assert!(ssh_terminal(&mount, Some((ftp, mount.clone())), None).is_none());
        assert!(ssh_terminal(Path::new("/home/ada"), None, None).is_none());
    }
}
