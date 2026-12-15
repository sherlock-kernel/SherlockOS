//! The SSH hosts saved for the whole desktop (`desktop/remote-hosts`, lot T-04), as Evidence
//! shows and saves its SFTP servers (lot E-35, ADR 0069): one list shared with Inquiry. A host
//! is reached by its alias, which OpenSSH resolves through the file `remote-hosts` writes and
//! `~/.ssh/config` includes, so its machine, port, user, key and jump host come with it. Its
//! password, or its key's passphrase, is in the keyring under the host's alias.

use std::io;
use std::path::{Path, PathBuf};

use remote_hosts::keyring::{self as host_keyring, Kind};
use remote_hosts::store::{Auth, Host, Origin, Store};

use crate::remote::{Address, Protocol};

/// Where the hosts are: the list, and `~/.ssh` (for the file OpenSSH reads).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Places {
    pub store: PathBuf,
    pub ssh_dir: PathBuf,
}

impl Places {
    /// `$XDG_CONFIG_HOME/sherlockos/remote-hosts.json`, as `remote_hosts::Store` puts it, and
    /// `~/.ssh`.
    pub fn new(config_home: &Path, home: &Path) -> Self {
        Self {
            store: config_home.join("sherlockos").join("remote-hosts.json"),
            ssh_dir: home.join(".ssh"),
        }
    }
}

/// A saved SSH host, as « Serveurs » shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshHost {
    /// `sftp://<alias>/`: OpenSSH resolves the rest.
    pub address: Address,
    /// The machine it is, as gvfs names it when it was mounted by its address
    /// (`sftp://ada@nas.local:2222/`).
    pub target: Address,
    /// The name the user gave it.
    pub name: String,
}

impl SshHost {
    fn of(host: &Host) -> Option<Self> {
        let address = Address::new(Protocol::Sftp, &host.alias);
        address.check().ok()?;
        let mut target = Address::new(Protocol::Sftp, &host.hostname);
        target.port = host.port.filter(|&p| p != Protocol::Sftp.default_port());
        target.user = host.user.clone().unwrap_or_default();
        let name = if host.name.trim().is_empty() {
            host.address()
        } else {
            host.name.clone()
        };
        Some(Self {
            address,
            target,
            name,
        })
    }

    /// Whether `other` is this host, by its alias or by its machine.
    pub fn is(&self, other: &Address) -> bool {
        self.address.same_server(other) || self.target.same_server(other)
    }
}

/// The hosts saved, favourites and the most recent first; none when the list cannot be read.
pub fn read(places: &Places) -> Vec<SshHost> {
    match Store::load(&places.store) {
        Ok(store) => store
            .ordered()
            .into_iter()
            .filter_map(SshHost::of)
            .collect(),
        Err(error) => {
            tracing::info!(%error, "the saved SSH hosts are not read");
            Vec::new()
        }
    }
}

/// The saved host that `address` reaches, by its alias or by its machine.
fn find<'a>(store: &'a Store, address: &Address) -> Option<&'a Host> {
    store
        .hosts
        .iter()
        .find(|h| SshHost::of(h).is_some_and(|host| host.is(address)))
}

/// The secret kept for the host `address` reaches: its password, else its key's passphrase
/// (the question gvfs asks is the same « Password »).
pub fn secret(places: &Places, address: &Address) -> Option<String> {
    let store = Store::load(&places.store).ok()?;
    let alias = &find(&store, address)?.alias;
    host_keyring::find(alias, Kind::Password)
        .or_else(|| host_keyring::find(alias, Kind::Passphrase))
}

/// Saves the SFTP server of `address` as an SSH host of the desktop (Inquiry lists it too),
/// and `password` in the keyring under its alias. A host already saved for that machine is
/// kept as it is, its password replaced when one is given.
pub fn save(places: &Places, address: &Address, password: Option<&str>) -> io::Result<String> {
    let mut store = Store::load(&places.store)?;
    if let Some(host) = find(&store, address) {
        let alias = host.alias.clone();
        if let Some(password) = password {
            host_keyring::keep(&alias, Kind::Password, &address.display(), password);
        }
        return Ok(alias);
    }
    let taken = remote_hosts::ssh_config::taken_aliases(&places.ssh_dir);
    let mut host = Host::new(&address.host);
    host.port = address.port.filter(|&p| p != Protocol::Sftp.default_port());
    host.user = (!address.user.is_empty()).then(|| address.user.clone());
    host.auth = if password.is_some() {
        Auth::Password
    } else {
        Auth::Default
    };
    host.origin = Origin::Saved;
    host.name = address.display();
    let base = remote_hosts::store::alias_of(&host.name.replace(['@', ':'], "-"));
    let mut alias = base.clone();
    let mut n = 2;
    while store.get(&alias).is_some() || taken.contains(&alias) {
        alias = format!("{base}-{n}");
        n += 1;
    }
    host.alias.clone_from(&alias);
    store
        .upsert(host, None, &taken)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    store.save(&places.store)?;
    remote_hosts::ssh_config::install(&places.ssh_dir, &store)?;
    if let Some(password) = password {
        host_keyring::keep(&alias, Kind::Password, &address.display(), password);
    }
    Ok(alias)
}

/// How often the list is looked at again: Inquiry may change it while Evidence runs.
const READ_EVERY: std::time::Duration = std::time::Duration::from_secs(3);

/// The hosts saved, now and each time their file changes, from a thread of their own.
pub fn stream(places: &Places) -> impl iced::futures::Stream<Item = Vec<SshHost>> + use<> {
    use iced::futures::{SinkExt, StreamExt};
    let places = places.clone();
    iced::stream::channel(
        2,
        |mut output: iced::futures::channel::mpsc::Sender<Vec<SshHost>>| async move {
            let (sender, mut receiver) = iced::futures::channel::mpsc::unbounded();
            let spawned = std::thread::Builder::new()
                .name("evidence-ssh-hosts".into())
                .spawn(move || {
                    let mut last = None;
                    loop {
                        let changed = std::fs::metadata(&places.store)
                            .and_then(|m| m.modified())
                            .ok();
                        if last != Some(changed) {
                            last = Some(changed);
                            if sender.unbounded_send(read(&places)).is_err() {
                                break;
                            }
                        }
                        std::thread::sleep(READ_EVERY);
                    }
                });
            if spawned.is_err() {
                return;
            }
            while let Some(hosts) = receiver.next().await {
                if output.send(hosts).await.is_err() {
                    break;
                }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host saved by Inquiry is read by its alias and its machine; a server saved from
    /// Evidence becomes a host, once, under a free alias, and OpenSSH's file names it.
    #[test]
    fn ssh_hosts_are_shared_with_inquiry() {
        let dir = std::env::temp_dir().join(format!("evidence-ssh-hosts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let places = Places::new(&dir.join("config"), &dir.join("home"));
        assert!(read(&places).is_empty());
        let mut store = Store::load(&places.store).expect("empty");
        let mut nas = Host::new("nas.local");
        nas.alias = "nas".into();
        nas.name = "NAS du salon".into();
        nas.user = Some("ada".into());
        nas.port = Some(2222);
        store.upsert(nas, None, &[]).expect("saved");
        store.save(&places.store).expect("written");
        let hosts = read(&places);
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].name, "NAS du salon");
        assert_eq!(hosts[0].address.uri(), "sftp://nas/");
        assert_eq!(hosts[0].target.uri(), "sftp://ada@nas.local:2222/");
        let by_machine = Address::parse("sftp://ada@nas.local:2222/srv")
            .expect("address")
            .0;
        assert!(hosts[0].is(&by_machine));
        assert!(!hosts[0].is(&Address::parse("sftp://nas.local/").expect("address").0));
        // Saved again by its machine: the same host.
        assert_eq!(save(&places, &by_machine, None).expect("kept"), "nas");
        // A new one: a host of its own, written for OpenSSH.
        let pi = Address::parse("sftp://pi@pi.local/").expect("address").0;
        let alias = save(&places, &pi, None).expect("saved");
        assert_eq!(alias, "pi-pi.local");
        assert_eq!(save(&places, &pi, None).expect("kept"), alias);
        assert_eq!(read(&places).len(), 2);
        let managed = std::fs::read_to_string(places.ssh_dir.join("sherlockos-hosts"))
            .expect("OpenSSH's file");
        assert!(managed.contains("Host pi-pi.local"), "{managed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
