//! The servers saved for the whole desktop (`desktop/remote-hosts`, lots T-04 and T-16), as
//! Evidence shows and saves them (lots E-35 and E-38, ADR 0069): one vault shared with Inquiry,
//! every protocol of Evidence in it.
//!
//! - An SSH host is reached by its alias, which OpenSSH resolves through the file `remote-hosts`
//!   writes and `~/.ssh/config` includes, so its machine, port, user, key and jump host come with
//!   it. Its password, or its key's passphrase, is in the keyring under the host's alias.
//! - A host of another protocol (FTP, FTPS, WebDAV, SMB) is reached by its machine, port, user
//!   and folder; it is never written for OpenSSH. Its password stays in the keyring under gvfs's
//!   own schema (`crate::keyring`), where gvfs and Nautilus find it when they mount the server.
//!   An SMB login in a Windows domain is kept as `DOMAINE;ada`, as gvfs writes it.

use std::io;
use std::path::{Path, PathBuf};

pub use remote_hosts::Bookmark;
use remote_hosts::Protocol as Spoken;
use remote_hosts::keyring::{self as host_keyring, Kind};
use remote_hosts::store::{Auth, Host, Origin, Store};

use crate::remote::{self, Address, Protocol};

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

/// Evidence's protocol of the store's.
pub fn protocol_of(spoken: Spoken) -> Protocol {
    match spoken {
        Spoken::Ssh => Protocol::Sftp,
        Spoken::Ftp => Protocol::Ftp,
        Spoken::Ftps => Protocol::Ftps,
        Spoken::Webdav => Protocol::Dav,
        Spoken::Webdavs => Protocol::Davs,
        Spoken::Smb => Protocol::Smb,
    }
}

/// The store's protocol of Evidence's.
pub fn spoken_of(protocol: Protocol) -> Spoken {
    match protocol {
        Protocol::Sftp => Spoken::Ssh,
        Protocol::Ftp => Spoken::Ftp,
        Protocol::Ftps => Spoken::Ftps,
        Protocol::Dav => Spoken::Webdav,
        Protocol::Davs => Spoken::Webdavs,
        Protocol::Smb => Spoken::Smb,
    }
}

/// A saved server, as « Serveurs » shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedHost {
    /// What a click connects to: `sftp://<alias>/` for an SSH host (OpenSSH resolves the
    /// rest), the server's own address for the others.
    pub address: Address,
    /// The machine it is, as gvfs names it when it was mounted by its address
    /// (`sftp://ada@nas.local:2222/`).
    pub target: Address,
    /// The name the user gave it.
    pub name: String,
    /// Its alias in the store.
    pub alias: String,
    /// Its group in the vault (`Travail/Production`).
    pub group: Option<String>,
    pub favourite: bool,
    /// Its folders kept to go back to, absolute on the server (lot E-41).
    pub bookmarks: Vec<Bookmark>,
    /// Written by hand in `~/.ssh/config`: its machine, port and user stay the file's
    /// (lot E-43).
    pub by_hand: bool,
}

impl SavedHost {
    pub fn of(host: &Host) -> Option<Self> {
        let protocol = protocol_of(host.protocol);
        let mut target = Address::new(protocol, &host.hostname);
        target.port = host.port.filter(|&p| p != protocol.default_port());
        let user = host.user.clone().unwrap_or_default();
        match user.split_once(';') {
            Some((domain, name)) if protocol.has_domain() => {
                target.domain = domain.to_owned();
                target.user = name.to_owned();
            }
            _ => target.user = user,
        }
        let folder = host.path.as_deref().map(remote::clean_path);
        let address = if protocol.is_ssh() {
            let mut address = Address::new(Protocol::Sftp, &host.alias);
            if let Some(folder) = folder {
                address.path = folder;
            }
            address
        } else {
            if let Some(folder) = folder {
                target.path = folder;
            }
            target.clone()
        };
        address.check().ok()?;
        target.check().ok()?;
        let name = if host.name.trim().is_empty() {
            target.display()
        } else {
            host.name.clone()
        };
        Some(Self {
            address,
            target,
            name,
            alias: host.alias.clone(),
            group: host.group.clone(),
            favourite: host.favourite,
            bookmarks: host.bookmarks.clone(),
            by_hand: host.origin == Origin::SshConfig,
        })
    }

    /// The address a click on its bookmark connects to: the host's, at the bookmark's folder.
    pub fn at(&self, bookmark: &Bookmark) -> Address {
        let mut address = self.address.clone();
        address.path = remote::clean_path(&bookmark.path);
        address
    }

    /// Whether `other` is this host, by its alias or by its machine.
    pub fn is(&self, other: &Address) -> bool {
        self.address.same_server(other) || self.target.same_server(other)
    }
}

/// The hosts saved, favourites and the most recent first; none when the list cannot be read.
pub fn read(places: &Places) -> Vec<SavedHost> {
    match Store::load(&places.store) {
        Ok(store) => store
            .ordered()
            .into_iter()
            .filter_map(SavedHost::of)
            .collect(),
        Err(error) => {
            tracing::info!(%error, "the saved hosts are not read");
            Vec::new()
        }
    }
}

/// The saved host that `address` reaches, by its alias or by its machine.
pub(crate) fn find<'a>(store: &'a Store, address: &Address) -> Option<&'a Host> {
    store
        .hosts
        .iter()
        .find(|h| SavedHost::of(h).is_some_and(|host| host.is(address)))
}

/// The secret kept for the SSH host `address` reaches: its password, else its key's
/// passphrase (the question gvfs asks is the same « Password »).
pub fn secret(places: &Places, address: &Address) -> Option<String> {
    let store = Store::load(&places.store).ok()?;
    let host = find(&store, address).filter(|h| h.protocol.has_shell())?;
    host_keyring::find(&host.alias, Kind::Password)
        .or_else(|| host_keyring::find(&host.alias, Kind::Passphrase))
}

/// A new host of the store for `address`, under an alias that none has (`taken`: those
/// written by hand in `~/.ssh/config`).
pub(crate) fn new_host(store: &Store, taken: &[String], address: &Address, password: bool) -> Host {
    let mut host = Host::new(&address.host);
    host.protocol = spoken_of(address.protocol);
    host.port = address
        .port
        .filter(|&p| p != address.protocol.default_port());
    host.user = match (address.user.as_str(), address.domain.as_str()) {
        ("", _) => None,
        (user, "") => Some(user.to_owned()),
        (user, domain) => Some(format!("{domain};{user}")),
    };
    host.auth = if password {
        Auth::Password
    } else {
        Auth::Default
    };
    host.origin = Origin::Saved;
    host.name = address.display();
    host.path = (address.path != "/").then(|| address.path.clone());
    // `pi-pi.local` for SFTP, as before lot E-38; the other protocols after their scheme.
    let label = match address.protocol {
        Protocol::Sftp => host.name.clone(),
        other => format!("{}-{}", other.scheme(), host.name),
    };
    let base = remote_hosts::store::alias_of(&label.replace(['@', ':', ';'], "-"));
    let mut alias = base.clone();
    let mut n = 2;
    while store.get(&alias).is_some() || taken.contains(&alias) {
        alias = format!("{base}-{n}");
        n += 1;
    }
    host.alias = alias;
    host
}

fn refused(error: remote_hosts::store::Invalid) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, error.to_string())
}

/// Saves the server of `address` in the desktop's vault (Inquiry lists it too) with its
/// protocol, and `password` in the keyring: an SSH host's under its alias, another's under
/// gvfs's schema. A host already saved for that server is kept as it is, its password replaced
/// when one is given. Returns its alias.
pub fn save(places: &Places, address: &Address, password: Option<&str>) -> io::Result<String> {
    let mut store = Store::load(&places.store)?;
    let alias = match find(&store, address) {
        Some(host) => host.alias.clone(),
        None => {
            let taken = remote_hosts::ssh_config::taken_aliases(&places.ssh_dir);
            let host = new_host(&store, &taken, address, password.is_some());
            let alias = host.alias.clone();
            store.upsert(host, None, &taken).map_err(refused)?;
            store.save(&places.store)?;
            if address.protocol.is_ssh() {
                remote_hosts::ssh_config::install(&places.ssh_dir, &store)?;
            }
            alias
        }
    };
    if let Some(password) = password {
        let kept = if address.protocol.is_ssh() {
            host_keyring::keep(&alias, Kind::Password, &address.display(), password)
        } else {
            crate::keyring::keep_password(address, password)
        };
        if !kept {
            tracing::info!("the password is not kept: no keyring, or a locked one");
        }
    }
    Ok(alias)
}

/// Keeps `bookmark` among the folders of the saved host `address` reaches, or takes the one at
/// its path away (`keep: false`), in the vault Inquiry reads too (lot E-41). `false`: no saved
/// host for that server.
pub fn bookmark(
    places: &Places,
    address: &Address,
    bookmark: Bookmark,
    keep: bool,
) -> io::Result<bool> {
    let mut store = Store::load(&places.store)?;
    let Some(alias) = find(&store, address).map(|h| h.alias.clone()) else {
        return Ok(false);
    };
    let Some(host) = store.hosts.iter_mut().find(|h| h.alias == alias) else {
        return Ok(false);
    };
    host.bookmarks.retain(|b| b.path != bookmark.path);
    if keep {
        host.bookmarks.push(bookmark);
    }
    host.check().map_err(refused)?;
    store.save(&places.store)?;
    Ok(true)
}

/// What « Modifier… » changes of a saved host (lot E-43): its name, group and favourite, and
/// for an SSH host saved here its machine, port and user. Its bookmarks' names, by path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub name: String,
    pub group: Option<String>,
    pub favourite: bool,
    /// `None`: kept as they are (another protocol, or a host written by hand).
    pub machine: Option<(String, Option<u16>, Option<String>)>,
    pub bookmarks: Vec<Bookmark>,
}

/// Why a change is refused: the field to look at, or a file that could not be written.
#[derive(Debug)]
pub enum Refused {
    Field(remote_hosts::store::Invalid),
    Io(io::Error),
}

impl From<io::Error> for Refused {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Applies `change` to the saved host `alias` in the vault Inquiry reads too, then writes
/// OpenSSH's file again for an SSH host, as Inquiry's own form does (`terminal/src/hosts.rs`):
/// the alias stays, and a host written by hand keeps what its file says.
pub fn edit(places: &Places, alias: &str, change: Change) -> Result<(), Refused> {
    let mut store = Store::load(&places.store)?;
    let Some(old) = store.get(alias).cloned() else {
        return Err(Refused::Io(io::ErrorKind::NotFound.into()));
    };
    let mut host = old.clone();
    host.name = change.name.trim().to_owned();
    host.group = change.group.filter(|g| !g.trim().is_empty());
    host.favourite = change.favourite;
    if let Some((hostname, port, user)) = change.machine
        && old.protocol.has_shell()
        && old.origin == Origin::Saved
    {
        host.hostname = hostname.trim().to_owned();
        host.port = port.filter(|&p| p != 22);
        host.user = user.filter(|u| !u.trim().is_empty());
    }
    // Only their names: a bookmark's path is the server's own.
    for mark in &mut host.bookmarks {
        if let Some(named) = change.bookmarks.iter().find(|b| b.path == mark.path)
            && !named.name.trim().is_empty()
        {
            mark.name = named.name.trim().to_owned();
        }
    }
    let taken = remote_hosts::ssh_config::taken_aliases(&places.ssh_dir);
    store
        .upsert(host, Some(alias), &taken)
        .map_err(Refused::Field)?;
    store.save(&places.store)?;
    if old.protocol.has_shell() {
        remote_hosts::ssh_config::install(&places.ssh_dir, &store)?;
    }
    Ok(())
}

/// Names again the bookmark at `path` (as `remote::clean_path` gives it) of the saved host
/// `alias`, in the vault Inquiry reads too (lot E-43).
pub fn rename_bookmark(
    places: &Places,
    alias: &str,
    path: &str,
    name: &str,
) -> Result<(), Refused> {
    let mut store = Store::load(&places.store)?;
    let Some(host) = store.hosts.iter_mut().find(|h| h.alias == alias) else {
        return Err(Refused::Io(io::ErrorKind::NotFound.into()));
    };
    let Some(mark) = host
        .bookmarks
        .iter_mut()
        .find(|b| remote::clean_path(&b.path) == path)
    else {
        return Err(Refused::Io(io::ErrorKind::NotFound.into()));
    };
    mark.name = name.trim().to_owned();
    host.check().map_err(Refused::Field)?;
    store.save(&places.store)?;
    Ok(())
}

/// Marks the saved host `alias` a favourite, or not: in the vault, for Inquiry too.
pub fn star(places: &Places, alias: &str, on: bool) -> io::Result<()> {
    let mut store = Store::load(&places.store)?;
    if let Some(host) = store.hosts.iter_mut().find(|h| h.alias == alias) {
        host.favourite = on;
        store.save(&places.store)?;
    }
    Ok(())
}

/// Notes a connection by Evidence to the saved host `address` reaches in the vault's history,
/// as Inquiry notes its own (`by: "evidence"`, lot E-43). `false`: no saved host for it.
pub fn record(places: &Places, address: &Address, failed: bool) -> io::Result<bool> {
    let mut store = Store::load(&places.store)?;
    let Some(alias) = find(&store, address).map(|h| h.alias.clone()) else {
        return Ok(false);
    };
    store.record(&alias, "evidence", failed, remote_hosts::store::now());
    store.save(&places.store)?;
    Ok(true)
}

/// Takes the server of `address` out of the vault (Inquiry's list too); an SSH host out of
/// OpenSSH's file. Returns the host removed, for `forget_secrets`.
pub fn remove(places: &Places, address: &Address) -> io::Result<Option<Host>> {
    let mut store = Store::load(&places.store)?;
    let Some(alias) = find(&store, address).map(|h| h.alias.clone()) else {
        return Ok(None);
    };
    let removed = store.remove(&alias);
    store.save(&places.store)?;
    if removed.as_ref().is_some_and(|h| h.protocol.has_shell()) {
        remote_hosts::ssh_config::install(&places.ssh_dir, &store)?;
    }
    Ok(removed)
}

/// Forgets the secrets of a server forgotten: an SSH host's under its alias, the others'
/// under gvfs's schema.
pub fn forget_secrets(address: &Address, removed: Option<&Host>) {
    match removed {
        Some(host) if host.protocol.has_shell() => {
            host_keyring::forget(&host.alias, Kind::Password);
            host_keyring::forget(&host.alias, Kind::Passphrase);
        }
        _ => crate::keyring::forget_password(address),
    }
}

/// How often the list is looked at again: Inquiry may change it while Evidence runs.
const READ_EVERY: std::time::Duration = std::time::Duration::from_secs(3);

/// The hosts saved, now and each time their file changes, from a thread of their own.
pub fn stream(places: &Places) -> impl iced::futures::Stream<Item = Vec<SavedHost>> + use<> {
    use iced::futures::{SinkExt, StreamExt};
    let places = places.clone();
    iced::stream::channel(
        2,
        |mut output: iced::futures::channel::mpsc::Sender<Vec<SavedHost>>| async move {
            let (sender, mut receiver) = iced::futures::channel::mpsc::unbounded();
            let spawned = std::thread::Builder::new()
                .name("evidence-hosts".into())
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
    use crate::testing::TempDir;

    fn places(tmp: &TempDir) -> Places {
        Places::new(&tmp.path().join("config"), &tmp.path().join("home"))
    }

    fn parse(text: &str) -> Address {
        Address::parse(text).expect("an address").0
    }

    /// A host saved by Inquiry is read by its alias and its machine; a server saved from
    /// Evidence becomes a host, once, under a free alias, and OpenSSH's file names it.
    #[test]
    fn ssh_hosts_are_shared_with_inquiry() {
        let tmp = TempDir::new("ssh-hosts");
        let places = places(&tmp);
        assert!(read(&places).is_empty());
        let mut store = Store::load(&places.store).expect("empty");
        let mut nas = Host::new("nas.local");
        nas.alias = "nas".into();
        nas.name = "NAS du salon".into();
        nas.user = Some("ada".into());
        nas.port = Some(2222);
        nas.group = Some("Maison".into());
        store.upsert(nas, None, &[]).expect("saved");
        store.save(&places.store).expect("written");
        let hosts = read(&places);
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].name, "NAS du salon");
        assert_eq!(hosts[0].group.as_deref(), Some("Maison"));
        assert_eq!(hosts[0].address.uri(), "sftp://nas/");
        assert_eq!(hosts[0].target.uri(), "sftp://ada@nas.local:2222/");
        let by_machine = parse("sftp://ada@nas.local:2222/srv");
        assert!(hosts[0].is(&by_machine));
        assert!(!hosts[0].is(&parse("sftp://nas.local/")));
        // Saved again by its machine: the same host.
        assert_eq!(save(&places, &by_machine, None).expect("kept"), "nas");
        // A new one: a host of its own, written for OpenSSH, its folder kept.
        let pi = parse("sftp://pi@pi.local/srv/www");
        let alias = save(&places, &pi, None).expect("saved");
        assert_eq!(alias, "pi-pi.local");
        assert_eq!(save(&places, &pi, None).expect("kept"), alias);
        let hosts = read(&places);
        assert_eq!(hosts.len(), 2);
        let saved = hosts
            .iter()
            .find(|h| h.alias == alias)
            .expect("the new host");
        assert_eq!(saved.address.uri(), "sftp://pi-pi.local/srv/www");
        let managed = std::fs::read_to_string(places.ssh_dir.join("sherlockos-hosts"))
            .expect("OpenSSH's file");
        assert!(managed.contains("Host pi-pi.local"), "{managed}");
        // Forgotten: out of the list and of OpenSSH's file.
        let removed = remove(&places, &pi).expect("removed").expect("a host");
        assert_eq!(removed.alias, alias);
        let managed = std::fs::read_to_string(places.ssh_dir.join("sherlockos-hosts"))
            .expect("OpenSSH's file");
        assert!(!managed.contains("pi-pi.local"), "{managed}");
        assert_eq!(read(&places).len(), 1);
    }

    /// Every protocol of the store is the address of its own protocol, host, port, user and
    /// folder (lot E-38); a server of another protocol saved from Evidence is a host of that
    /// protocol, never written for OpenSSH.
    /// Lot E-41: a folder kept for a saved server, in the vault Inquiry reads; kept once,
    /// taken away by its path; none for a server not saved.
    /// Lot E-43: a host changed, starred, its connections noted and removed from Evidence, in
    /// the vault and OpenSSH's file Inquiry reads.
    #[test]
    fn a_saved_server_is_changed_starred_noted_and_removed() {
        let tmp = TempDir::new("hosts-edit");
        let places = places(&tmp);
        let nas = parse("sftp://ada@nas.local:2222/srv");
        let alias = save(&places, &nas, None).expect("saved");
        assert!(
            bookmark(
                &places,
                &nas,
                Bookmark {
                    name: "www".into(),
                    path: "/srv/www".into()
                },
                true
            )
            .expect("kept")
        );
        let change = Change {
            name: "Serveur de la maison".into(),
            group: Some("Maison".into()),
            favourite: true,
            machine: Some(("nas.lan".into(), Some(2200), Some("bob".into()))),
            bookmarks: vec![Bookmark {
                name: "Site".into(),
                path: "/srv/www".into(),
            }],
        };
        edit(&places, &alias, change.clone()).expect("changed");
        let store = Store::load(&places.store).expect("the vault");
        let host = store.get(&alias).expect("the same alias");
        assert_eq!(
            (
                host.name.as_str(),
                host.group.as_deref(),
                host.favourite,
                host.hostname.as_str(),
                host.port,
                host.user.as_deref(),
                host.bookmarks[0].name.as_str(),
            ),
            (
                "Serveur de la maison",
                Some("Maison"),
                true,
                "nas.lan",
                Some(2200),
                Some("bob"),
                "Site"
            )
        );
        let written = std::fs::read_to_string(places.ssh_dir.join("sherlockos-hosts"))
            .expect("OpenSSH's file");
        assert!(written.contains("HostName nas.lan") && written.contains("Port 2200"));
        // A space in the machine: the field is said, nothing written.
        let bad = Change {
            machine: Some(("nas lan".into(), None, None)),
            ..change
        };
        assert!(matches!(
            edit(&places, &alias, bad),
            Err(Refused::Field(remote_hosts::store::Invalid::Hostname))
        ));
        star(&places, &alias, false).expect("starred");
        let address = Address::new(Protocol::Sftp, &alias);
        assert!(record(&places, &address, false).expect("noted"));
        assert!(record(&places, &address, true).expect("noted"));
        let store = Store::load(&places.store).expect("the vault");
        assert!(!store.get(&alias).expect("host").favourite);
        let by: Vec<(&str, bool)> = store.recent().map(|v| (v.by.as_str(), v.failed)).collect();
        assert_eq!(by, [("evidence", true), ("evidence", false)]);
        assert!(store.get(&alias).expect("host").last_used.is_some());
        // Removed: out of the vault and OpenSSH's file.
        assert!(remove(&places, &address).expect("removed").is_some());
        let written =
            std::fs::read_to_string(places.ssh_dir.join("sherlockos-hosts")).unwrap_or_default();
        assert!(!written.contains("nas.lan"));
    }

    #[test]
    fn a_saved_server_keeps_its_bookmarks() {
        let tmp = TempDir::new("hosts-bookmarks");
        let places = places(&tmp);
        let mut store = Store::load(&places.store).expect("empty");
        let mut smb = Host::new("nas.local");
        smb.alias = "photos".into();
        smb.protocol = Spoken::Smb;
        smb.path = Some("/photos".into());
        store.upsert(smb, None, &[]).expect("saved");
        store.save(&places.store).expect("written");
        let address = Address::parse("smb://nas.local/photos")
            .expect("an address")
            .0;
        let mark = |name: &str, path: &str| Bookmark {
            name: name.into(),
            path: path.into(),
        };
        assert!(bookmark(&places, &address, mark("Juin", "/photos/2024/juin"), true).unwrap());
        assert!(bookmark(&places, &address, mark("Juin", "/photos/2024/juin"), true).unwrap());
        assert!(bookmark(&places, &address, mark("Noël", "/photos/2023/noel"), true).unwrap());
        let host = read(&places).pop().expect("the host");
        assert_eq!(host.bookmarks.len(), 2, "kept once");
        assert_eq!(
            host.at(&host.bookmarks[0]).uri(),
            "smb://nas.local/photos/2024/juin"
        );
        assert!(bookmark(&places, &address, mark("", "/photos/2024/juin"), false).unwrap());
        let host = read(&places).pop().expect("the host");
        assert_eq!(host.bookmarks, [mark("Noël", "/photos/2023/noel")]);
        // A path that is not absolute is refused; a server not saved has none.
        assert!(bookmark(&places, &address, mark("x", "relatif"), true).is_err());
        let other = Address::parse("ftp://ftp.example.org/")
            .expect("an address")
            .0;
        assert!(!bookmark(&places, &other, mark("x", "/pub"), true).unwrap());
    }

    #[test]
    fn every_protocol_of_the_store_is_its_own_address() {
        for spoken in Spoken::ALL {
            assert_eq!(spoken_of(protocol_of(spoken)), spoken);
            assert_eq!(protocol_of(spoken).scheme(), spoken.scheme());
            assert_eq!(protocol_of(spoken).default_port(), spoken.default_port());
        }
        let tmp = TempDir::new("hosts-protocols");
        let places = places(&tmp);
        let mut store = Store::load(&places.store).expect("empty");
        let mut ftp = Host::new("ftp.example.org");
        ftp.protocol = Spoken::Ftp;
        ftp.user = Some("lea@example.org".into());
        ftp.port = Some(2121);
        ftp.path = Some("/pub".into());
        let mut smb = Host::new("nas.local");
        smb.alias = "photos".into();
        smb.protocol = Spoken::Smb;
        smb.user = Some("MAISON;ada".into());
        smb.path = Some("/photos".into());
        let mut dav = Host::new("cloud.example.org");
        dav.protocol = Spoken::Webdavs;
        dav.port = Some(443);
        for host in [ftp, smb, dav] {
            store.upsert(host, None, &[]).expect("saved");
        }
        store.save(&places.store).expect("written");
        let hosts = read(&places);
        let of = |alias: &str| {
            hosts
                .iter()
                .find(|h| h.alias == alias)
                .expect("a host")
                .address
                .clone()
        };
        let ftp = of("ftp.example.org");
        assert_eq!(ftp.protocol, Protocol::Ftp);
        assert_eq!(
            (
                ftp.host.as_str(),
                ftp.port,
                ftp.user.as_str(),
                ftp.path.as_str()
            ),
            ("ftp.example.org", Some(2121), "lea@example.org", "/pub")
        );
        let smb = of("photos");
        assert_eq!(smb.uri(), "smb://MAISON;ada@nas.local/photos");
        assert_eq!(smb.mount_uri(), "smb://MAISON;ada@nas.local/photos/");
        assert_eq!(of("cloud.example.org").uri(), "davs://cloud.example.org/");
        // Saved from Evidence: of its protocol, under an alias after its scheme.
        let share = parse("smb://MAISON;ada@nas.local/photos");
        assert_eq!(save(&places, &share, None).expect("kept"), "photos");
        let other = parse("smb://nas.local/musique");
        let alias = save(&places, &other, None).expect("saved");
        assert_eq!(alias, "smb-nas.local");
        let store = Store::load(&places.store).expect("read");
        let host = store.get(&alias).expect("saved");
        assert_eq!(host.protocol, Spoken::Smb);
        assert_eq!(host.path.as_deref(), Some("/musique"));
        // None of them is written for OpenSSH.
        let managed =
            std::fs::read_to_string(places.ssh_dir.join("sherlockos-hosts")).unwrap_or_default();
        assert!(!managed.contains("nas.local"), "{managed}");
        assert_eq!(
            remove(&places, &ftp).expect("removed").map(|h| h.alias),
            Some("ftp.example.org".to_owned())
        );
        assert_eq!(remove(&places, &ftp).expect("nothing"), None);
        assert_eq!(read(&places).len(), 3);
    }
}
