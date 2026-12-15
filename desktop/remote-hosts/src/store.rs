//! The list of saved hosts and its file.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file's version: a reader refuses a newer one rather than lose what it does not know.
pub const VERSION: u32 = 1;
/// Most bytes read from the file: thousands of hosts.
pub const MAX_FILE: u64 = 4 << 20;
/// Most hosts kept.
pub const MAX_HOSTS: usize = 5_000;

/// How a host is logged into. The secret of a password or of a key's passphrase is in the
/// keyring (`keyring`), under the host's alias; never here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Auth {
    /// OpenSSH's own way: the agent, the default keys, then a password asked in the terminal.
    #[default]
    Default,
    /// The key of `identity_file`; its passphrase in the keyring, when kept.
    Key,
    /// A password, kept in the keyring.
    Password,
}

/// The color of a host: its tabs are marked with it. The identity's colors, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Color {
    Green,
    Amber,
    Salmon,
    Blue,
    Violet,
    Grey,
}

impl Color {
    pub const ALL: [Self; 6] = [
        Self::Green,
        Self::Amber,
        Self::Salmon,
        Self::Blue,
        Self::Violet,
        Self::Grey,
    ];
}

/// Where a host comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// Saved here: written for OpenSSH in the managed file (`ssh_config`).
    #[default]
    Saved,
    /// Written by hand in `~/.ssh/config`, imported: connected to by its alias, never written
    /// again (the user's file stays theirs).
    SshConfig,
}

/// A saved host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Host {
    /// The name OpenSSH knows it by: `ssh <alias>`. Unique, letters, digits, `.`, `_`, `-`.
    pub alias: String,
    /// The name shown (« Serveur de la maison »).
    pub name: String,
    /// The machine: a name or an address.
    pub hostname: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default)]
    pub auth: Auth,
    /// The private key, for `Auth::Key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_file: Option<PathBuf>,
    /// The host to go through (`ProxyJump`): another alias, or `user@host:port`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default)]
    pub favourite: bool,
    /// The last connection, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<u64>,
    #[serde(default)]
    pub origin: Origin,
}

/// Why a host cannot be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    Alias,
    Hostname,
    User,
    Jump,
    IdentityFile,
    Name,
    /// Another host, saved or written by hand, has this alias.
    AliasTaken,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self {
            Self::Alias => "invalid alias",
            Self::Hostname => "invalid host name",
            Self::User => "invalid user",
            Self::Jump => "invalid jump host",
            Self::IdentityFile => "invalid key file",
            Self::Name => "invalid name",
            Self::AliasTaken => "alias taken",
        };
        f.write_str(what)
    }
}

/// A word OpenSSH reads as one token, that cannot end its line or start an option.
fn word(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && !value.starts_with('-')
        && value
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && !"\"'#\\".contains(c))
}

impl Host {
    /// A host to `hostname`, named and aliased after it.
    pub fn new(hostname: &str) -> Self {
        Self {
            alias: alias_of(hostname),
            name: hostname.to_owned(),
            hostname: hostname.to_owned(),
            port: None,
            user: None,
            auth: Auth::Default,
            identity_file: None,
            jump: None,
            tags: Vec::new(),
            color: None,
            favourite: false,
            last_used: None,
            origin: Origin::Saved,
        }
    }

    /// Whether every field can be written in an OpenSSH file as it is: a line end, a space
    /// or a quote in a value would write another option (`ProxyCommand`) into the user's
    /// configuration.
    pub fn check(&self) -> Result<(), Invalid> {
        let alias_ok = !self.alias.is_empty()
            && self.alias.len() <= 64
            && !self.alias.starts_with(['-', '.'])
            && self
                .alias
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
        if !alias_ok {
            return Err(Invalid::Alias);
        }
        if self.name.trim().is_empty() || self.name.chars().any(char::is_control) {
            return Err(Invalid::Name);
        }
        if !word(&self.hostname) || self.hostname.contains(['%', '@']) {
            return Err(Invalid::Hostname);
        }
        if self
            .user
            .as_deref()
            .is_some_and(|u| !word(u) || u.contains(['%', '@']))
        {
            return Err(Invalid::User);
        }
        if self.jump.as_deref().is_some_and(|j| !word(j)) {
            return Err(Invalid::Jump);
        }
        if let Some(path) = &self.identity_file {
            let text = path.to_string_lossy();
            if text.is_empty()
                || text.chars().any(|c| c.is_control() || c == '"')
                || !(path.is_absolute() || text.starts_with("~/"))
            {
                return Err(Invalid::IdentityFile);
            }
        }
        Ok(())
    }

    /// `user@hostname:port`, as shown under the name.
    pub fn address(&self) -> String {
        let mut out = String::new();
        if let Some(user) = &self.user {
            out.push_str(user);
            out.push('@');
        }
        out.push_str(&self.hostname);
        if let Some(port) = self.port.filter(|p| *p != 22) {
            out.push_str(&format!(":{port}"));
        }
        out
    }

    /// The port connected to.
    pub fn port_or_default(&self) -> u16 {
        self.port.unwrap_or(22)
    }

    /// Whether `query` (lower case words) is in its name, alias, address or tags.
    pub fn matches(&self, query: &str) -> bool {
        let haystack = format!(
            "{} {} {} {}",
            self.name,
            self.alias,
            self.address(),
            self.tags.join(" ")
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|w| haystack.contains(w))
    }
}

/// An alias made from `text`: lower case letters, digits, `.`, `_` and `-`, the rest as `-`.
pub fn alias_of(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() || "._".contains(c) {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out
        .trim_matches(['-', '.'])
        .chars()
        .take(64)
        .collect::<String>();
    if out.is_empty() { "hote".into() } else { out }
}

/// The saved hosts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    pub version: u32,
    pub hosts: Vec<Host>,
}

impl Store {
    /// `$XDG_CONFIG_HOME/sherlockos/remote-hosts.json`, else under `~/.config`.
    pub fn default_path() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(config.join("sherlockos").join("remote-hosts.json"))
    }

    /// The file at `path`; empty when there is none. A file that cannot be read, or that a
    /// newer SherlockOS wrote, is an error: it is never written over.
    pub fn load(path: &Path) -> io::Result<Self> {
        let text = match mime_apps::file::read_bounded(path, MAX_FILE) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    version: VERSION,
                    hosts: Vec::new(),
                });
            }
            Err(e) => return Err(e),
        };
        let mut store: Self = serde_json::from_str(&text)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if store.version > VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "written by a newer version",
            ));
        }
        store.version = VERSION;
        // A host a hand edit broke is left out, not written into OpenSSH's files.
        store.hosts.retain(|h| h.check().is_ok());
        store.hosts.truncate(MAX_HOSTS);
        Ok(store)
    }

    /// Writes the file atomically, readable by its owner only.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        text.push('\n');
        mime_apps::file::write_bytes_atomically(path, text.as_bytes(), Some(0o600))
    }

    pub fn get(&self, alias: &str) -> Option<&Host> {
        self.hosts.iter().find(|h| h.alias == alias)
    }

    /// Adds `host`, or replaces the one of alias `replacing` (its old alias when renamed).
    /// `taken` are the aliases written by hand in `~/.ssh/config`, which a saved host may not
    /// take.
    pub fn upsert(
        &mut self,
        host: Host,
        replacing: Option<&str>,
        taken: &[String],
    ) -> Result<(), Invalid> {
        host.check()?;
        let clash = self
            .hosts
            .iter()
            .any(|h| h.alias == host.alias && Some(h.alias.as_str()) != replacing);
        let by_hand = host.origin == Origin::Saved
            && taken.contains(&host.alias)
            && self
                .get(&host.alias)
                .is_none_or(|h| h.origin == Origin::Saved && replacing.is_none());
        if clash || by_hand {
            return Err(Invalid::AliasTaken);
        }
        match replacing.and_then(|old| self.hosts.iter().position(|h| h.alias == old)) {
            Some(index) => self.hosts[index] = host,
            None if self.hosts.len() < MAX_HOSTS => self.hosts.push(host),
            None => {}
        }
        Ok(())
    }

    pub fn remove(&mut self, alias: &str) -> Option<Host> {
        let index = self.hosts.iter().position(|h| h.alias == alias)?;
        Some(self.hosts.remove(index))
    }

    /// Notes a connection to `alias` now.
    pub fn touch(&mut self, alias: &str, now: u64) {
        if let Some(host) = self.hosts.iter_mut().find(|h| h.alias == alias) {
            host.last_used = Some(now);
        }
    }

    /// The hosts in the order they are offered: favourites, then the most recent, then by
    /// name.
    pub fn ordered(&self) -> Vec<&Host> {
        let mut hosts: Vec<&Host> = self.hosts.iter().collect();
        hosts.sort_by(|a, b| {
            b.favourite
                .cmp(&a.favourite)
                .then(b.last_used.cmp(&a.last_used))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        hosts
    }

    /// Adds the hosts `found` (by `ssh_config::import`) that are not here yet, by alias or by
    /// machine and port. Returns how many were added.
    pub fn import(&mut self, found: Vec<Host>) -> usize {
        let mut added = 0;
        for host in found {
            let known = self.hosts.iter().any(|h| {
                h.alias == host.alias
                    || (h.hostname == host.hostname
                        && h.port_or_default() == host.port_or_default()
                        && (h.user == host.user || host.user.is_none()))
            });
            if known || host.check().is_err() || self.hosts.len() >= MAX_HOSTS {
                continue;
            }
            self.hosts.push(host);
            added += 1;
        }
        added
    }
}

/// Seconds since 1970, now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(alias: &str) -> Host {
        let mut h = Host::new(&format!("{alias}.example.org"));
        h.alias = alias.into();
        h.name = alias.into();
        h
    }

    #[test]
    fn a_value_that_would_write_another_option_is_refused() {
        let mut h = host("maison");
        h.hostname = "a\n  ProxyCommand evil".into();
        assert_eq!(h.check(), Err(Invalid::Hostname));
        let mut h = host("maison");
        h.user = Some("lea extra".into());
        assert_eq!(h.check(), Err(Invalid::User));
        let mut h = host("maison");
        h.jump = Some("-oProxyCommand=x".into());
        assert_eq!(h.check(), Err(Invalid::Jump));
        let mut h = host("mai son");
        h.alias = "mai son".into();
        assert_eq!(h.check(), Err(Invalid::Alias));
        let mut h = host("maison");
        h.identity_file = Some("relative/key".into());
        assert_eq!(h.check(), Err(Invalid::IdentityFile));
        h.identity_file = Some("~/.ssh/id_ed25519".into());
        assert_eq!(h.check(), Ok(()));
    }

    #[test]
    fn the_file_is_read_back_as_written_and_kept_private() {
        let dir = std::env::temp_dir().join(format!("remote-hosts-{}", std::process::id()));
        let path = dir.join("remote-hosts.json");
        let mut store = Store::load(&path).unwrap();
        assert!(store.hosts.is_empty());
        let mut h = host("nas");
        h.port = Some(2222);
        h.user = Some("lea".into());
        h.tags = vec!["maison".into()];
        h.color = Some(Color::Amber);
        store.upsert(h, None, &[]).unwrap();
        store.save(&path).unwrap();
        let back = Store::load(&path).unwrap();
        assert_eq!(back, store);
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // A newer version's file is not taken, so never written over.
        std::fs::write(&path, r#"{"version": 9, "hosts": []}"#).unwrap();
        assert!(Store::load(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_alias_written_by_hand_or_saved_already_is_not_taken() {
        let mut store = Store::default();
        store.upsert(host("nas"), None, &[]).unwrap();
        assert_eq!(
            store.upsert(host("nas"), None, &[]),
            Err(Invalid::AliasTaken)
        );
        assert_eq!(
            store.upsert(host("perso"), None, &["perso".into()]),
            Err(Invalid::AliasTaken)
        );
        // Editing a host keeps its alias, or renames it.
        let mut edited = host("nas");
        edited.port = Some(2200);
        store.upsert(edited, Some("nas"), &[]).unwrap();
        store.upsert(host("nas2"), Some("nas"), &[]).unwrap();
        assert_eq!(store.hosts.len(), 1);
        assert_eq!(store.hosts[0].alias, "nas2");
    }

    #[test]
    fn favourites_come_first_then_the_most_recent() {
        let mut store = Store::default();
        for alias in ["alpha", "beta", "gamma", "delta"] {
            store.upsert(host(alias), None, &[]).unwrap();
        }
        store.touch("beta", 10);
        store.touch("gamma", 20);
        store.hosts[3].favourite = true;
        let order: Vec<&str> = store.ordered().iter().map(|h| h.alias.as_str()).collect();
        assert_eq!(order, ["delta", "gamma", "beta", "alpha"]);
    }

    #[test]
    fn aliases_and_queries() {
        assert_eq!(alias_of("Serveur de la Maison!"), "serveur-de-la-maison");
        assert_eq!(alias_of("--"), "hote");
        let mut h = host("nas");
        h.tags = vec!["maison".into()];
        h.user = Some("lea".into());
        assert!(h.matches("Maison lea"));
        assert!(!h.matches("bureau"));
        assert_eq!(h.address(), "lea@nas.example.org");
    }

    #[test]
    fn an_import_adds_only_what_is_new() {
        let mut store = Store::default();
        store.upsert(host("nas"), None, &[]).unwrap();
        let mut same_machine = Host::new("nas.example.org");
        same_machine.alias = "autre".into();
        let added = store.import(vec![host("nas"), same_machine, host("vps")]);
        assert_eq!(added, 1);
        assert!(store.get("vps").is_some());
    }
}
