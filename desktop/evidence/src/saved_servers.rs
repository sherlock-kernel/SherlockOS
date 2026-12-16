//! The file of the servers saved with « Enregistrer » before lot E-38: one address per line,
//! without any password (those are in the keyring), in `$XDG_CONFIG_HOME/evidence/servers`.
//! Since E-38 every server is in the desktop's one vault, shared with Inquiry (`crate::hosts`,
//! ADR 0069): this file is folded into it once, at start and off the window's thread, then
//! renamed `servers.migrated` (kept, never deleted).

use std::io;
use std::path::{Path, PathBuf};

use remote_hosts::store::Store;

use crate::hosts::Places;
use crate::remote::Address;

/// Longest file read: a few hundred servers.
const MAX_SIZE: u64 = 64 * 1024;
/// Servers kept at most.
pub const MAX_SERVERS: usize = 200;

/// The file under the configuration folder.
pub fn path(config_home: &Path) -> PathBuf {
    config_home.join("evidence").join("servers")
}

/// What the file becomes once folded into the vault.
pub fn migrated(file: &Path) -> PathBuf {
    file.with_file_name("servers.migrated")
}

/// The servers of `text`, in the order they were saved; a line that is not an address is
/// skipped, the same server and user once.
fn parse(text: &str) -> Vec<Address> {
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

/// Folds the file into the vault: each server not saved there yet becomes a host of its
/// protocol (the same server and user once), the SFTP ones written for OpenSSH too; then the
/// file is renamed. Without the file, nothing: it runs at each start and does its work once.
/// A vault that cannot be read (a newer SherlockOS wrote it) leaves the file as it is. Returns
/// how many hosts were added.
pub fn fold(file: &Path, places: &Places) -> io::Result<usize> {
    let text = match mime_apps::file::read_bounded(file, MAX_SIZE) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut store = Store::load(&places.store)?;
    let taken = remote_hosts::ssh_config::taken_aliases(&places.ssh_dir);
    let (mut added, mut ssh) = (0, false);
    for address in parse(&text) {
        if crate::hosts::find(&store, &address).is_some() {
            continue;
        }
        let host = crate::hosts::new_host(&store, &taken, &address, false);
        match store.upsert(host, None, &taken) {
            Ok(()) => {
                added += 1;
                ssh |= address.protocol.is_ssh();
            }
            Err(error) => tracing::warn!(%error, "a saved server is not folded into the vault"),
        }
    }
    if added > 0 {
        store.save(&places.store)?;
        if ssh {
            remote_hosts::ssh_config::install(&places.ssh_dir, &store)?;
        }
    }
    std::fs::rename(file, migrated(file))?;
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_line_that_is_no_address_is_skipped_and_a_server_read_once() {
        let servers = parse(
            "n'importe quoi\n# note\nsmb://nas/photos\nsftp://ada@nas.local:2222/srv\n\
             sftp://ada@nas.local:2222/home\n",
        );
        let uris: Vec<String> = servers.iter().map(Address::uri).collect();
        assert_eq!(uris, ["smb://nas/photos", "sftp://ada@nas.local:2222/srv"]);
    }

    /// Lot E-38: the old file's servers become hosts of the vault, of their protocol, the one
    /// already there kept once; the file is renamed, and a second start changes nothing.
    #[test]
    fn the_old_file_is_folded_into_the_vault_once() {
        let tmp = TempDir::new("fold-servers");
        let config = tmp.path().join("config");
        let places = Places::new(&config, &tmp.path().join("home"));
        let file = path(&config);
        // Nothing to fold: nothing written.
        assert_eq!(fold(&file, &places).expect("nothing"), 0);
        assert!(!places.store.exists());
        std::fs::create_dir_all(file.parent().expect("folder")).expect("folder");
        std::fs::write(
            &file,
            "ftp://lea@ftp.example.org/pub\ndavs://cloud.example.org/\n\
             smb://MAISON;ada@nas.local/photos\nsftp://pi@pi.local/\n",
        )
        .expect("the old file");
        // The Raspberry was saved in Inquiry already.
        let mut store = Store::load(&places.store).expect("empty");
        let mut pi = remote_hosts::Host::new("pi.local");
        pi.alias = "pi".into();
        pi.user = Some("pi".into());
        store.upsert(pi, None, &[]).expect("saved");
        store.save(&places.store).expect("written");
        assert_eq!(fold(&file, &places).expect("folded"), 3);
        assert!(!file.exists());
        let kept = std::fs::read_to_string(migrated(&file)).expect("kept, renamed");
        assert!(kept.contains("ftp.example.org"));
        let hosts = crate::hosts::read(&places);
        let mut uris: Vec<String> = hosts.iter().map(|h| h.address.uri()).collect();
        uris.sort();
        assert_eq!(
            uris,
            [
                "davs://cloud.example.org/",
                "ftp://lea@ftp.example.org/pub",
                "sftp://pi/",
                "smb://MAISON;ada@nas.local/photos",
            ]
        );
        // Started again: the file is gone, the vault unchanged; started again with the file
        // back (a copy from a backup), the hosts are not doubled.
        let before = std::fs::read_to_string(&places.store).expect("vault");
        assert_eq!(fold(&file, &places).expect("nothing"), 0);
        std::fs::copy(migrated(&file), &file).expect("back");
        assert_eq!(fold(&file, &places).expect("nothing new"), 0);
        assert_eq!(
            std::fs::read_to_string(&places.store).expect("vault"),
            before
        );
        // No SFTP server added: OpenSSH's file was not written.
        assert!(!places.ssh_dir.join("sherlockos-hosts").exists());
    }
}
