//! The list of saved hosts and its file.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use crate::vault::{
    Bookmark, EnvVar, Forward, ForwardKind, Identity, Os, Protocol, Snippet, Visit,
};
use crate::vault::{MAX_HISTORY, MAX_IDENTITIES, MAX_PER_HOST, MAX_SNIPPETS};

/// The file's version: a reader refuses a newer one rather than lose what it does not know.
/// Version 2 (lot T-16) added the protocol, group, system, identity, forwarding rules,
/// variables, startup command and bookmarks of a host, and the identities, snippets and history
/// beside the hosts; a file of version 1 is read as it is (every new field empty) and written
/// back as version 2 at its next change.
pub const VERSION: u32 = 2;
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
    /// How it is spoken to: SSH, or one of Evidence's other protocols (lot T-16).
    #[serde(default, skip_serializing_if = "is_default")]
    pub protocol: Protocol,
    /// Its group in the vault: `Travail/Production`, a `/` between nested groups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// The system it runs, detected or chosen: its icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<Os>,
    /// The identity it logs in with (`Identity::id`): its user and key, unless the host has
    /// its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    /// Port forwarding rules, started with a connection when `auto`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forwards: Vec<Forward>,
    /// Typed at the shell's first prompt, after the connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub startup: Option<String>,
    /// Variables given to the server's shell (`SetEnv`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<EnvVar>,
    /// The agent forwarded to the server (`ForwardAgent yes`): the server's admin could use it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub agent_forwarding: bool,
    /// The terminal's text size for this host, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u16>,
    /// The folder it opens on (`/srv/www`), or the share of an SMB server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Its folders kept to go back to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookmarks: Vec<Bookmark>,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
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
    Group,
    Identity,
    Forward,
    Env,
    Startup,
    Bookmark,
    FontSize,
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
            Self::Group => "invalid group",
            Self::Identity => "invalid identity",
            Self::Forward => "invalid forwarding rule",
            Self::Env => "invalid variable",
            Self::Startup => "invalid startup command",
            Self::Bookmark => "invalid bookmark",
            Self::FontSize => "invalid text size",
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
            protocol: Protocol::Ssh,
            group: None,
            os: None,
            identity: None,
            forwards: Vec::new(),
            startup: None,
            env: Vec::new(),
            agent_forwarding: false,
            font_size: None,
            path: None,
            bookmarks: Vec::new(),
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
        // An FTP or WebDAV login is often an e-mail address: `@` is refused only where
        // OpenSSH reads the user (`ssh_config`).
        let refused: &[char] = if self.protocol.has_shell() {
            &['%', '@']
        } else {
            &['%']
        };
        if self
            .user
            .as_deref()
            .is_some_and(|u| !word(u) || u.contains(refused))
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
        self.check_more()
    }

    /// The fields of version 2.
    fn check_more(&self) -> Result<(), Invalid> {
        let shown =
            |t: &str| !t.trim().is_empty() && t.len() <= 128 && !t.chars().any(char::is_control);
        if self
            .group
            .as_deref()
            .is_some_and(|g| !shown(g) || g.split('/').any(|p| p.trim().is_empty()))
        {
            return Err(Invalid::Group);
        }
        if self.identity.as_deref().is_some_and(|i| !id_ok(i)) {
            return Err(Invalid::Identity);
        }
        if self.forwards.len() > MAX_PER_HOST || !self.forwards.iter().all(Forward::check) {
            return Err(Invalid::Forward);
        }
        if self.env.len() > MAX_PER_HOST || !self.env.iter().all(EnvVar::check) {
            return Err(Invalid::Env);
        }
        // One line: typed then Enter, as the user would.
        if self.startup.as_deref().is_some_and(|c| {
            c.trim().is_empty() || c.len() > 4096 || c.chars().any(char::is_control)
        }) {
            return Err(Invalid::Startup);
        }
        if self.bookmarks.len() > MAX_PER_HOST
            || !self.bookmarks.iter().all(Bookmark::check)
            || self
                .path
                .as_deref()
                .is_some_and(|p| p.is_empty() || p.chars().any(char::is_control))
        {
            return Err(Invalid::Bookmark);
        }
        if self.font_size.is_some_and(|s| !(6..=48).contains(&s)) {
            return Err(Invalid::FontSize);
        }
        Ok(())
    }

    /// The port it is reached on.
    pub fn port_of_protocol(&self) -> u16 {
        self.port.unwrap_or(self.protocol.default_port())
    }

    /// Its groups, from the outermost: `Travail/Production` is in « Travail » then
    /// « Production ».
    pub fn groups(&self) -> Vec<&str> {
        self.group
            .as_deref()
            .map(|g| g.split('/').map(str::trim).collect())
            .unwrap_or_default()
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

    /// Whether `query` (lower case words) is in its name, alias, address, tags or group.
    pub fn matches(&self, query: &str) -> bool {
        let haystack = format!(
            "{} {} {} {} {}",
            self.name,
            self.alias,
            self.address(),
            self.tags.join(" "),
            self.group.as_deref().unwrap_or_default(),
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|w| haystack.contains(w))
    }
}

/// An identifier of an identity: what an alias may be.
pub(crate) fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with(['-', '.'])
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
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

/// The saved hosts, and what the vault keeps beside them (lot T-16).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    pub version: u32,
    pub hosts: Vec<Host>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub identities: Vec<Identity>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snippets: Vec<Snippet>,
    /// The connections made, the latest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Visit>,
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
                    ..Self::default()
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
        // Version 1 becomes 2 as it is: its hosts have no field of version 2.
        store.version = VERSION;
        // A host a hand edit broke is left out, not written into OpenSSH's files.
        store.hosts.retain(|h| h.check().is_ok());
        store.hosts.truncate(MAX_HOSTS);
        store.identities.retain(Identity::check);
        store.identities.truncate(MAX_IDENTITIES);
        store.snippets.retain(Snippet::check);
        store.snippets.truncate(MAX_SNIPPETS);
        let extra = store.history.len().saturating_sub(MAX_HISTORY);
        store.history.drain(..extra);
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

    /// Notes a connection to `alias` by the program `by` in the history, and as the host's
    /// last when it went through.
    pub fn record(&mut self, alias: &str, by: &str, failed: bool, now: u64) {
        if !failed {
            self.touch(alias, now);
        }
        self.history.push(Visit {
            alias: alias.to_owned(),
            at: now,
            by: by.to_owned(),
            failed,
        });
        let extra = self.history.len().saturating_sub(MAX_HISTORY);
        self.history.drain(..extra);
    }

    /// The history, the latest first.
    pub fn recent(&self) -> impl Iterator<Item = &Visit> {
        self.history.iter().rev()
    }

    pub fn identity(&self, id: &str) -> Option<&Identity> {
        self.identities.iter().find(|i| i.id == id)
    }

    /// Adds `identity`, or replaces the one of id `replacing`; the hosts that used the old id
    /// follow a rename.
    pub fn upsert_identity(
        &mut self,
        identity: Identity,
        replacing: Option<&str>,
    ) -> Result<(), Invalid> {
        if !identity.check() {
            return Err(Invalid::Identity);
        }
        let clash = self
            .identities
            .iter()
            .any(|i| i.id == identity.id && Some(i.id.as_str()) != replacing);
        if clash {
            return Err(Invalid::AliasTaken);
        }
        match replacing.and_then(|old| self.identities.iter().position(|i| i.id == old)) {
            Some(index) => {
                let old = std::mem::replace(&mut self.identities[index], identity);
                let new = self.identities[index].id.clone();
                for host in &mut self.hosts {
                    if host.identity.as_deref() == Some(old.id.as_str()) {
                        host.identity = Some(new.clone());
                    }
                }
            }
            None if self.identities.len() < MAX_IDENTITIES => self.identities.push(identity),
            None => {}
        }
        Ok(())
    }

    /// Removes an identity; the hosts that used it keep their own user and key.
    pub fn remove_identity(&mut self, id: &str) -> Option<Identity> {
        let index = self.identities.iter().position(|i| i.id == id)?;
        for host in &mut self.hosts {
            if host.identity.as_deref() == Some(id) {
                host.identity = None;
            }
        }
        Some(self.identities.remove(index))
    }

    /// `host` as it logs in: the user and key of its identity where it has none of its own.
    pub fn resolved(&self, host: &Host) -> Host {
        let mut out = host.clone();
        if let Some(identity) = host.identity.as_deref().and_then(|id| self.identity(id)) {
            if out.user.is_none() {
                out.user.clone_from(&identity.user);
            }
            if out.identity_file.is_none() && identity.key_file.is_some() {
                out.identity_file.clone_from(&identity.key_file);
                out.auth = Auth::Key;
            }
        }
        out
    }

    /// Adds a snippet, or replaces the one at `replacing`.
    pub fn upsert_snippet(&mut self, snippet: Snippet, replacing: Option<usize>) -> bool {
        if !snippet.check() {
            return false;
        }
        match replacing.filter(|i| *i < self.snippets.len()) {
            Some(index) => self.snippets[index] = snippet,
            None if self.snippets.len() < MAX_SNIPPETS => self.snippets.push(snippet),
            None => return false,
        }
        true
    }

    /// The groups of the hosts, each once, by name, a parent before its children.
    pub fn groups(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for host in &self.hosts {
            let parts = host.groups();
            for end in 1..=parts.len() {
                let group = parts[..end].join("/");
                if !out.contains(&group) {
                    out.push(group);
                }
            }
        }
        out.sort_by_key(|g| g.to_lowercase());
        out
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
        // An e-mail address logs into an FTP server, never into OpenSSH.
        let mut h = host("maison");
        h.user = Some("lea@example.org".into());
        assert_eq!(h.check(), Err(Invalid::User));
        h.protocol = Protocol::Ftp;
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
    fn a_file_of_version_1_is_read_and_written_as_version_2() {
        let dir = std::env::temp_dir().join(format!("remote-hosts-v1-{}", std::process::id()));
        let path = dir.join("remote-hosts.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            r#"{"version": 1, "hosts": [{"alias": "nas", "name": "NAS", "hostname": "nas.local",
                "auth": "key", "identity_file": "~/.ssh/id_ed25519", "favourite": true,
                "origin": "saved", "unknown": 3}]}"#,
        )
        .unwrap();
        let mut store = Store::load(&path).unwrap();
        assert_eq!(store.version, VERSION);
        let nas = store.get("nas").unwrap();
        assert!(nas.favourite && nas.forwards.is_empty() && nas.protocol == Protocol::Ssh);
        store.record("nas", "inquiry", false, 50);
        store.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 2"));
        // Empty fields are not written: a file of hosts alone stays as short as it was.
        assert!(!text.contains("forwards") && !text.contains("identities"));
        assert_eq!(Store::load(&path).unwrap(), store);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_identity_gives_its_user_and_key_and_follows_a_rename() {
        let mut store = Store::default();
        let identity = Identity {
            id: "travail".into(),
            name: "Travail".into(),
            user: Some("lea".into()),
            key_file: Some("~/.ssh/id_ed25519_travail".into()),
        };
        store.upsert_identity(identity.clone(), None).unwrap();
        assert_eq!(
            store.upsert_identity(identity.clone(), None),
            Err(Invalid::AliasTaken)
        );
        let mut h = host("vps");
        h.identity = Some("travail".into());
        store.upsert(h, None, &[]).unwrap();
        let resolved = store.resolved(store.get("vps").unwrap());
        assert_eq!(resolved.user.as_deref(), Some("lea"));
        assert_eq!(resolved.auth, Auth::Key);
        // Its own user wins.
        store.hosts[0].user = Some("root".into());
        assert_eq!(
            store.resolved(&store.hosts[0]).user.as_deref(),
            Some("root")
        );
        let mut renamed = identity;
        renamed.id = "bureau".into();
        store.upsert_identity(renamed, Some("travail")).unwrap();
        assert_eq!(store.hosts[0].identity.as_deref(), Some("bureau"));
        store.remove_identity("bureau");
        assert_eq!(store.hosts[0].identity, None);
    }

    #[test]
    fn the_history_is_bounded_and_groups_are_listed_once() {
        let mut store = Store::default();
        for at in 0..(MAX_HISTORY as u64 + 5) {
            store.record("nas", "evidence", at % 2 == 0, at);
        }
        assert_eq!(store.history.len(), MAX_HISTORY);
        assert_eq!(store.recent().next().unwrap().at, MAX_HISTORY as u64 + 4);
        let mut a = host("a");
        a.group = Some("Travail/Production".into());
        let mut b = host("b");
        b.group = Some("Maison".into());
        let mut bad = host("c");
        bad.group = Some("Travail//".into());
        assert_eq!(bad.check(), Err(Invalid::Group));
        store.upsert(a, None, &[]).unwrap();
        store.upsert(b, None, &[]).unwrap();
        assert_eq!(store.groups(), ["Maison", "Travail", "Travail/Production"]);
        assert!(store.get("a").unwrap().matches("production"));
        let mut startup = host("d");
        startup.startup = Some("tmux attach\nrm -rf /".into());
        assert_eq!(startup.check(), Err(Invalid::Startup));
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
