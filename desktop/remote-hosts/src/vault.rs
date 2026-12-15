//! What the store holds beside the hosts, since its version 2 (lot T-16): identities apart from
//! hosts, port forwarding rules, snippets, the connections' history, bookmarks, the protocol
//! and the system of a host. See `docs/remote-hosts.md`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Most identities, snippets and entries of the history kept.
pub const MAX_IDENTITIES: usize = 500;
pub const MAX_SNIPPETS: usize = 2_000;
pub const MAX_HISTORY: usize = 200;
/// Most rules, variables and bookmarks of one host.
pub const MAX_PER_HOST: usize = 64;

/// How a server is spoken to. SSH hosts are written for OpenSSH; the others are Evidence's
/// servers (gvfs), never written there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    /// A shell, and SFTP through the same login.
    #[default]
    Ssh,
    Ftp,
    Ftps,
    Webdav,
    Webdavs,
    Smb,
}

impl Protocol {
    pub const ALL: [Self; 6] = [
        Self::Ssh,
        Self::Ftp,
        Self::Ftps,
        Self::Webdav,
        Self::Webdavs,
        Self::Smb,
    ];

    /// Whether a terminal can open on it.
    pub fn has_shell(self) -> bool {
        self == Self::Ssh
    }

    /// The port it is reached on when none is said.
    pub fn default_port(self) -> u16 {
        match self {
            Self::Ssh => 22,
            Self::Ftp | Self::Ftps => 21,
            Self::Webdav => 80,
            Self::Webdavs => 443,
            Self::Smb => 445,
        }
    }

    /// The scheme of its address (`sftp://`, `ftp://`…), as gvfs names it.
    pub fn scheme(self) -> &'static str {
        match self {
            Self::Ssh => "sftp",
            Self::Ftp => "ftp",
            Self::Ftps => "ftps",
            Self::Webdav => "dav",
            Self::Webdavs => "davs",
            Self::Smb => "smb",
        }
    }
}

/// The system a host runs, as its SSH banner or `/etc/os-release` says: its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Os {
    Debian,
    Ubuntu,
    Raspbian,
    Fedora,
    Rhel,
    Arch,
    Alpine,
    Opensuse,
    Nixos,
    Freebsd,
    Openbsd,
    Macos,
    Windows,
    /// Another Linux.
    Linux,
    /// A name this version does not know: kept unknown, the file still read.
    #[serde(other)]
    Other,
}

impl Os {
    /// The system an SSH banner names (`SSH-2.0-OpenSSH_9.2p1 Debian-2+deb12u3`), when it does.
    pub fn of_banner(banner: &str) -> Option<Self> {
        let lower = banner.to_ascii_lowercase();
        let software = lower.split_once('-').map_or("", |(_, rest)| rest);
        let words = [
            ("raspbian", Self::Raspbian),
            ("ubuntu", Self::Ubuntu),
            ("debian", Self::Debian),
            ("freebsd", Self::Freebsd),
            ("openbsd", Self::Openbsd),
            ("for_windows", Self::Windows),
            ("windows", Self::Windows),
        ];
        words
            .iter()
            .find(|(word, _)| software.contains(word))
            .map(|(_, os)| *os)
    }

    /// The system `/etc/os-release` describes, by its `ID` then its `ID_LIKE`.
    pub fn of_os_release(text: &str) -> Option<Self> {
        let value = |key: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim() == key)
                .map(|(_, v)| v.trim().trim_matches(['"', '\'']).to_ascii_lowercase())
        };
        let known = |id: &str| match id {
            "debian" => Some(Self::Debian),
            "ubuntu" => Some(Self::Ubuntu),
            "raspbian" => Some(Self::Raspbian),
            "fedora" => Some(Self::Fedora),
            "rhel" | "centos" | "rocky" | "almalinux" => Some(Self::Rhel),
            "arch" | "archarm" | "manjaro" | "endeavouros" | "sherlockos" => Some(Self::Arch),
            "alpine" => Some(Self::Alpine),
            "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" | "sles" => Some(Self::Opensuse),
            "nixos" => Some(Self::Nixos),
            _ => None,
        };
        let id = value("ID")?;
        known(&id)
            .or_else(|| value("ID_LIKE").and_then(|like| like.split_whitespace().find_map(known)))
            .or(Some(Self::Linux))
    }
}

/// A login apart from the hosts (Termius's « identities »): a user and a key, or a password in
/// the keyring under `keyring_alias`. Hosts that use it follow its changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// Unique, letters, digits, `.`, `_`, `-`.
    pub id: String,
    /// The name shown (« Léa, clé du travail »).
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// The private key; its passphrase in the keyring when kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_file: Option<PathBuf>,
}

impl Identity {
    /// Its id an alias could be, its name shown, its user and key writable for OpenSSH.
    pub fn check(&self) -> bool {
        let user_ok = self.user.as_deref().is_none_or(|u| {
            !u.is_empty()
                && u.len() <= 255
                && !u.starts_with('-')
                && u.chars()
                    .all(|c| !c.is_whitespace() && !c.is_control() && !"\"'#\\%@".contains(c))
        });
        let key_ok = self.key_file.as_ref().is_none_or(|path| {
            let text = path.to_string_lossy();
            !text.chars().any(|c| c.is_control() || c == '"')
                && (path.is_absolute() || text.starts_with("~/"))
        });
        crate::store::id_ok(&self.id)
            && !self.name.trim().is_empty()
            && !self.name.chars().any(char::is_control)
            && user_ok
            && key_ok
    }

    /// The name its secrets are kept under in the keyring: never a host's alias (`@` cannot be
    /// in one).
    pub fn keyring_alias(&self) -> String {
        format!("@{}", self.id)
    }
}

/// A port forwarding rule of a host, saved, started with its connection when `auto`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forward {
    pub kind: ForwardKind,
    /// The name shown (« Base de données »).
    #[serde(default)]
    pub name: String,
    /// The address listened on, `localhost` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind: Option<String>,
    /// The port listened on: here for local and dynamic rules, on the server for remote ones.
    pub port: u16,
    /// Where the connections go: `host:port`, seen from the server for a local rule, from here
    /// for a remote one. None for a dynamic rule (SOCKS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Started with each connection to the host.
    #[serde(default)]
    pub auto: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ForwardKind {
    /// `-L`: a port here reaches a machine through the server.
    Local,
    /// `-R`: a port of the server reaches a machine through here.
    Remote,
    /// `-D`: a SOCKS proxy here, out through the server.
    Dynamic,
}

impl Forward {
    /// Whether ssh reads it as one option, and nothing else.
    pub fn check(&self) -> bool {
        let word = |w: &str| {
            !w.is_empty()
                && w.len() <= 255
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-_:[]".contains(c))
                && !w.starts_with('-')
        };
        let to_ok = match (&self.to, self.kind) {
            (None, ForwardKind::Dynamic) => true,
            (Some(to), ForwardKind::Local | ForwardKind::Remote) => {
                word(to)
                    && to.rsplit_once(':').is_some_and(|(host, port)| {
                        !host.is_empty() && port.parse::<u16>().is_ok_and(|p| p > 0)
                    })
            }
            _ => false,
        };
        self.port > 0 && self.bind.as_deref().is_none_or(word) && to_ok
    }

    /// Its option for `ssh`: `-L 127.0.0.1:5432:db:5432`, as two words.
    pub fn args(&self) -> [String; 2] {
        let flag = match self.kind {
            ForwardKind::Local => "-L",
            ForwardKind::Remote => "-R",
            ForwardKind::Dynamic => "-D",
        };
        let mut spec = String::new();
        if let Some(bind) = &self.bind {
            spec.push_str(bind);
            spec.push(':');
        }
        spec.push_str(&self.port.to_string());
        if let Some(to) = &self.to {
            spec.push(':');
            spec.push_str(to);
        }
        [flag.to_owned(), spec]
    }
}

/// A variable given to the server's shell (`SetEnv`): the server must accept it (`AcceptEnv`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvVar {
    pub name: String,
    pub value: String,
}

impl EnvVar {
    /// A name of letters, digits and `_`, a value that is one OpenSSH word.
    pub fn check(&self) -> bool {
        let name = !self.name.is_empty()
            && self.name.len() <= 64
            && !self.name.starts_with(|c: char| c.is_ascii_digit())
            && self
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
        let value = self.value.len() <= 255
            && self
                .value
                .chars()
                .all(|c| !c.is_whitespace() && !c.is_control() && !"\"'#\\".contains(c));
        name && value
    }
}

/// A folder of a server kept to go back to (Transmit's « Places »).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub name: String,
    /// Absolute on the server.
    pub path: String,
}

impl Bookmark {
    pub fn check(&self) -> bool {
        !self.name.trim().is_empty()
            && !self.name.chars().any(char::is_control)
            && self.path.starts_with('/')
            && !self.path.chars().any(char::is_control)
    }
}

/// A command kept to run again (Termius's snippets): pasted on one pane or several, or run
/// there when the user chooses « Lancer ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub name: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The hosts it was last run on, offered again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
}

impl Snippet {
    pub fn check(&self) -> bool {
        !self.name.trim().is_empty()
            && !self.command.trim().is_empty()
            && self.command.len() <= 16_384
    }

    /// Whether `query` (lower case words) is in its name, command or tags.
    pub fn matches(&self, query: &str) -> bool {
        let haystack =
            format!("{} {} {}", self.name, self.command, self.tags.join(" ")).to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|w| haystack.contains(w))
    }
}

/// A connection made: the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    pub alias: String,
    /// Seconds since 1970.
    pub at: u64,
    /// Which program: `inquiry`, `evidence`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// It failed: refused, unreachable, the key changed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_is_read_from_the_banner_and_os_release() {
        assert_eq!(
            Os::of_banner("SSH-2.0-OpenSSH_9.2p1 Debian-2+deb12u3"),
            Some(Os::Debian)
        );
        assert_eq!(
            Os::of_banner("SSH-2.0-OpenSSH_9.6p1 Ubuntu-3ubuntu13.5"),
            Some(Os::Ubuntu)
        );
        assert_eq!(
            Os::of_banner("SSH-2.0-OpenSSH_for_Windows_9.5"),
            Some(Os::Windows)
        );
        assert_eq!(Os::of_banner("SSH-2.0-OpenSSH_9.9"), None);
        assert_eq!(Os::of_os_release("ID=arch\n"), Some(Os::Arch));
        assert_eq!(
            Os::of_os_release("ID=\"linuxmint\"\nID_LIKE=\"ubuntu debian\"\n"),
            Some(Os::Ubuntu)
        );
        assert_eq!(Os::of_os_release("ID=gentoo\n"), Some(Os::Linux));
        assert_eq!(Os::of_os_release("NAME=x\n"), None);
        // A system a newer version knows is kept unknown, the file still read.
        let os: Os = serde_json::from_str("\"haiku\"").unwrap();
        assert_eq!(os, Os::Other);
    }

    #[test]
    fn a_forwarding_rule_is_one_option_for_ssh() {
        let mut rule = Forward {
            kind: ForwardKind::Local,
            name: "Base".into(),
            bind: None,
            port: 5432,
            to: Some("db.internal:5432".into()),
            auto: true,
        };
        assert!(rule.check());
        assert_eq!(
            rule.args(),
            ["-L".to_owned(), "5432:db.internal:5432".to_owned()]
        );
        rule.bind = Some("127.0.0.1".into());
        assert_eq!(rule.args()[1], "127.0.0.1:5432:db.internal:5432");
        rule.to = Some("db -oProxyCommand=x:1".into());
        assert!(!rule.check());
        rule.to = Some("db".into());
        assert!(!rule.check());
        let socks = Forward {
            kind: ForwardKind::Dynamic,
            name: String::new(),
            bind: None,
            port: 1080,
            to: None,
            auto: false,
        };
        assert!(socks.check());
        assert_eq!(socks.args(), ["-D".to_owned(), "1080".to_owned()]);
    }

    #[test]
    fn variables_bookmarks_snippets_and_identities_are_checked() {
        let var = |name: &str, value: &str| EnvVar {
            name: name.into(),
            value: value.into(),
        };
        assert!(var("LANG", "fr_FR.UTF-8").check());
        assert!(!var("1X", "a").check());
        assert!(!var("A", "a b").check());
        assert!(!var("A", "a\"").check());
        let mark = |path: &str| Bookmark {
            name: "Site".into(),
            path: path.into(),
        };
        assert!(mark("/srv/www").check());
        assert!(!mark("srv").check());
        let snippet = Snippet {
            name: "Disque".into(),
            command: "df -h".into(),
            tags: vec!["admin".into()],
            hosts: Vec::new(),
        };
        assert!(snippet.check() && snippet.matches("ADMIN df"));
        let mut identity = Identity {
            id: "travail".into(),
            name: "Léa au travail".into(),
            user: Some("lea".into()),
            key_file: Some("~/.ssh/id_ed25519_travail".into()),
        };
        assert!(identity.check());
        assert_eq!(identity.keyring_alias(), "@travail");
        identity.user = Some("lea@x".into());
        assert!(!identity.check());
        assert_eq!(Protocol::Webdavs.scheme(), "davs");
        assert!(!Protocol::Smb.has_shell());
    }
}
