//! The servers the user saved with « Enregistrer » (lot E-33): one address per line, without
//! any password (those are in the keyring), in `$XDG_CONFIG_HOME/evidence/servers`. SSH hosts
//! are meant to live in the desktop's one store of hosts, shared with Inquiry
//! (`desktop/remote-hosts`, lot T-04), once it lands: this file then keeps the other protocols
//! only (ADR 0069).

use std::io;
use std::path::{Path, PathBuf};

use crate::remote::Address;

/// Longest file read: a few hundred servers.
const MAX_SIZE: u64 = 64 * 1024;
/// Servers kept at most.
pub const MAX_SERVERS: usize = 200;

/// The file under the configuration folder.
pub fn path(config_home: &Path) -> PathBuf {
    config_home.join("evidence").join("servers")
}

/// The servers saved, in the order they were saved; a line that is not an address is skipped.
pub fn read(path: &Path) -> Vec<Address> {
    let Ok(text) = mime_apps::file::read_bounded(path, MAX_SIZE) else {
        return Vec::new();
    };
    let mut servers: Vec<Address> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Ok((address, _)) = Address::parse(line)
            && !servers.iter().any(|s| s.same_server(&address))
            && servers.len() < MAX_SERVERS
        {
            servers.push(address);
        }
    }
    servers
}

fn write(path: &Path, servers: &[Address]) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let mut text = String::new();
    for server in servers {
        text.push_str(&server.uri());
        text.push('\n');
    }
    mime_apps::file::write_atomically(path, &text)
}

/// Saves `address`, in place of the same server and user saved before.
pub fn save(path: &Path, address: &Address) -> io::Result<()> {
    let mut servers = read(path);
    match servers.iter().position(|s| s.same_server(address)) {
        Some(i) => servers[i] = address.clone(),
        None if servers.len() < MAX_SERVERS => servers.push(address.clone()),
        None => return Err(io::ErrorKind::StorageFull.into()),
    }
    write(path, &servers)
}

/// Forgets the server of `address` and its user.
pub fn remove(path: &Path, address: &Address) -> io::Result<()> {
    let mut servers = read(path);
    servers.retain(|s| !s.same_server(address));
    write(path, &servers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn servers_are_saved_once_each_without_a_password() {
        let tmp = TempDir::new("servers");
        let file = path(tmp.path());
        assert!(read(&file).is_empty());
        let (nas, _) = Address::parse("sftp://ada:secret@nas.local:2222/srv").expect("address");
        save(&file, &nas).expect("save");
        let (ftp, _) = Address::parse("ftp://ftp.example.org/pub").expect("address");
        save(&file, &ftp).expect("save");
        // The same server and user again, another folder: replaced, not doubled.
        let (other_folder, _) = Address::parse("sftp://ada@nas.local:2222/home").expect("address");
        save(&file, &other_folder).expect("save");
        let text = std::fs::read_to_string(&file).expect("read");
        assert!(!text.contains("secret"));
        assert_eq!(
            text,
            "sftp://ada@nas.local:2222/home\nftp://ftp.example.org/pub\n"
        );
        assert_eq!(read(&file), vec![other_folder.clone(), ftp.clone()]);
        remove(&file, &nas).expect("remove");
        assert_eq!(read(&file), vec![ftp]);
        // A line that is no address is skipped.
        std::fs::write(&file, "n'importe quoi\n# note\nsmb://nas/photos\n").expect("write");
        assert_eq!(read(&file).len(), 1);
    }
}
