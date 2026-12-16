//! « Clés et identités » and « Hôtes connus », two pages of « Serveurs » (lot T-18), as
//! Termius's keychain: the identities (a user and a key several hosts share, the key's
//! passphrase in the keyring), the keys of `~/.ssh` with their fingerprints, copied or
//! installed on a server in one click, a new ed25519 key made in one more; and the servers'
//! keys this machine accepted, each forgotten on its own.

use std::path::PathBuf;

use iced::Task;
use remote_hosts::inventory::{self, KeyFile, KnownHost};
use remote_hosts::keyring::{self, Kind};
use remote_hosts::{Identity, keygen};

use crate::app::{App, Message};
use crate::hosts::HostMsg;
use crate::servers::HomeMsg;

pub mod text {
    use sherlock_ui::i18n::Tr;

    pub const KEYS: Tr = Tr("terminal-keys");
    pub const KNOWN: Tr = Tr("terminal-known");
    pub const IDENTITIES: Tr = Tr("terminal-keys-identities");
    pub const IDENTITIES_LINE: Tr = Tr("terminal-keys-identities-line");
    pub const NEW_IDENTITY: Tr = Tr("terminal-keys-new-identity");
    pub const FILES: Tr = Tr("terminal-keys-files");
    pub const NO_KEYS: Tr = Tr("terminal-keys-none");
    pub const COPY: Tr = Tr("terminal-keys-copy");
    pub const INSTALL: Tr = Tr("terminal-keys-install");
    pub const INSTALL_ON: Tr = Tr("terminal-keys-install-on");
    pub const NO_HOSTS: Tr = Tr("terminal-keys-no-hosts");
    pub const TITLE_NEW: Tr = Tr("terminal-identity-new");
    pub const TITLE_EDIT: Tr = Tr("terminal-identity-edit");
    pub const NAME: Tr = Tr("terminal-identity-name");
    pub const NAME_HINT: Tr = Tr("terminal-identity-name-hint");
    pub const USER: Tr = Tr("terminal-identity-user");
    pub const KEY: Tr = Tr("terminal-identity-key");
    pub const NO_KEY: Tr = Tr("terminal-identity-no-key");
    pub const GENERATE: Tr = Tr("terminal-identity-generate");
    pub const INVALID: Tr = Tr("terminal-identity-invalid");
    pub const IDENTITY: Tr = Tr("terminal-identity");
    pub const NO_IDENTITY: Tr = Tr("terminal-identity-none");
    pub const IDENTITY_HINT: Tr = Tr("terminal-identity-hint");
    pub const KNOWN_LINE: Tr = Tr("terminal-known-line");
    pub const KNOWN_NONE: Tr = Tr("terminal-known-none");
    pub const KNOWN_UNREAD: Tr = Tr("terminal-known-unread");
    pub const HASHED: Tr = Tr("terminal-known-hashed");
    pub const FORGET: Tr = Tr("terminal-known-forget");
    pub const FORGOTTEN: Tr = Tr("terminal-known-forgotten");
    pub const NOT_FORGOTTEN: Tr = Tr("terminal-known-not-forgotten");
}

/// What the two pages ask.
#[derive(Debug, Clone)]
pub enum KeysMsg {
    /// Reads `~/.ssh` again, off the window's thread.
    Scan,
    Scanned(Vec<KeyFile>, Result<Vec<KnownHost>, String>),
    CopyPublic(usize),
    /// The hosts a key may go to, shown under it; `None` hides them.
    InstallOn(Option<usize>),
    /// Opens a tab running `ssh-copy-id` with that key for that host.
    Install(usize, String),
    /// Asks before a known host's line goes; `None` cancels.
    Forget(Option<usize>),
    ConfirmForget,
    Forgotten(Result<(), String>),
    Identity(IdMsg),
}

/// What the form of an identity asks.
#[derive(Debug, Clone)]
pub enum IdMsg {
    /// The form, for an identity (its id) or a new one.
    Edit(Option<String>),
    Name(String),
    User(String),
    Key(KeyChoice),
    Secret(String),
    Generate,
    Generated(Result<PathBuf, String>),
    Save,
    Delete,
    Close,
}

/// A key offered by the form's list: a file of `~/.ssh`, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChoice {
    pub path: Option<PathBuf>,
    pub label: String,
}

impl std::fmt::Display for KeyChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// The form of an identity.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdEditor {
    /// The id of the identity edited; `None` for a new one.
    pub original: Option<String>,
    pub name: String,
    pub user: String,
    pub key: Option<PathBuf>,
    /// The key's passphrase, to the keyring on « Enregistrer »; empty keeps the one kept.
    pub secret: String,
    pub generating: bool,
    pub error: Option<String>,
}

/// The pages' state.
#[derive(Debug, Default)]
pub struct Keys {
    pub keys: Vec<KeyFile>,
    pub known: Vec<KnownHost>,
    pub known_unread: bool,
    pub installing: Option<usize>,
    pub forgetting: Option<usize>,
    pub editor: Option<IdEditor>,
}

/// The id of the identity form's first field, for the focus.
pub const IDENTITY_FIRST: &str = "identity-name";

/// An id for `name`: its letters without accents, the rest as dashes; `identite` for none.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        let plain = match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if plain != '-' || !out.ends_with('-') {
            out.push(plain);
        }
    }
    let out = out.trim_matches('-');
    let out: String = out.chars().take(48).collect();
    if out.is_empty() {
        "identite".into()
    } else {
        out.trim_end_matches('-').to_owned()
    }
}

impl IdEditor {
    pub fn of(identity: &Identity) -> Self {
        Self {
            original: Some(identity.id.clone()),
            name: identity.name.clone(),
            user: identity.user.clone().unwrap_or_default(),
            key: identity.key_file.clone(),
            ..Self::default()
        }
    }

    /// The identity the form gives, its id `id`; `None` when a field cannot be written.
    pub fn identity(&self, id: String) -> Option<Identity> {
        let identity = Identity {
            id,
            name: self.name.trim().to_owned(),
            user: Some(self.user.trim().to_owned()).filter(|u| !u.is_empty()),
            key_file: self.key.clone(),
        };
        identity.check().then_some(identity)
    }
}

impl App {
    pub fn keys_update(&mut self, message: KeysMsg) -> Task<Message> {
        let keys = &mut self.home.keys;
        match message {
            KeysMsg::Scan => return self.scan_ssh(),
            KeysMsg::Scanned(found, known) => {
                keys.keys = found;
                keys.known_unread = known.is_err();
                keys.known = known.unwrap_or_default();
                keys.installing = None;
                keys.forgetting = None;
            }
            KeysMsg::CopyPublic(index) => {
                let Some(key) = keys.keys.get(index) else {
                    return Task::none();
                };
                match keygen::public_key(&key.private) {
                    Ok(public) => {
                        self.notice = Some(crate::hosts::text::PUBLIC_COPIED.get().to_owned());
                        return iced::clipboard::write(public);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "no public key to copy");
                        self.notice = Some(
                            sherlock_ui::i18n::Tr("terminal-host-no-public")
                                .get()
                                .to_owned(),
                        );
                    }
                }
            }
            KeysMsg::InstallOn(index) => keys.installing = index,
            KeysMsg::Install(index, alias) => {
                keys.installing = None;
                let key = keys.keys.get(index).map(|k| k.private.clone());
                if let (Some(key), Some(host)) = (key, self.hosts.store.get(&alias).cloned()) {
                    // The hosts written for OpenSSH first: ssh-copy-id connects by the alias,
                    // then asks the server's password once, in the tab.
                    self.hosts.save_quietly();
                    let mut launch = crate::remote::launch(&host, false, None);
                    launch.command = keygen::copy_id_command(&host.alias, &key);
                    self.open_tab(&launch);
                }
            }
            KeysMsg::Forget(index) => keys.forgetting = index,
            KeysMsg::ConfirmForget => {
                let entry = keys
                    .forgetting
                    .take()
                    .and_then(|i| keys.known.get(i).cloned());
                let (Some(entry), Some(ssh)) = (entry, self.hosts.ssh_dir.clone()) else {
                    return Task::none();
                };
                return Task::perform(
                    async move {
                        inventory::remove_known_host(&ssh.join("known_hosts"), &entry)
                            .map_err(|e| e.to_string())
                    },
                    |done| Message::Home(HomeMsg::Keys(KeysMsg::Forgotten(done))),
                );
            }
            KeysMsg::Forgotten(Ok(())) => {
                self.notice = Some(text::FORGOTTEN.get().to_owned());
                return self.scan_ssh();
            }
            KeysMsg::Forgotten(Err(error)) => {
                tracing::warn!(%error, "a known host is not forgotten");
                self.notice = Some(text::NOT_FORGOTTEN.get().to_owned());
                return self.scan_ssh();
            }
            KeysMsg::Identity(message) => return self.identity_update(message),
        }
        Task::none()
    }

    /// The keys of `~/.ssh` and the lines of its `known_hosts`, read off the window's thread.
    pub fn scan_ssh(&self) -> Task<Message> {
        let ssh = self.hosts.ssh_dir.clone();
        Task::perform(
            async move {
                let Some(ssh) = ssh else {
                    return (Vec::new(), Ok(Vec::new()));
                };
                let known = inventory::read_known_hosts(&ssh.join("known_hosts"))
                    .map_err(|e| e.to_string());
                (inventory::keys(&ssh), known)
            },
            |(keys, known)| Message::Home(HomeMsg::Keys(KeysMsg::Scanned(keys, known))),
        )
    }

    fn identity_update(&mut self, message: IdMsg) -> Task<Message> {
        let store = &mut self.hosts.store;
        if let IdMsg::Edit(id) = message {
            let editor = match id.as_deref().and_then(|id| store.identity(id)) {
                Some(identity) => IdEditor::of(identity),
                None => IdEditor::default(),
            };
            self.home.keys.editor = Some(editor);
            return iced::widget::operation::focus(IDENTITY_FIRST);
        }
        let Some(editor) = &mut self.home.keys.editor else {
            return Task::none();
        };
        match message {
            IdMsg::Edit(_) => {}
            IdMsg::Name(name) => editor.name = name,
            IdMsg::User(user) => editor.user = user,
            IdMsg::Key(choice) => editor.key = choice.path,
            IdMsg::Secret(secret) => editor.secret = secret,
            IdMsg::Close => self.home.keys.editor = None,
            IdMsg::Generate => {
                let Some(ssh) = self.hosts.ssh_dir.clone() else {
                    return Task::none();
                };
                let path = keygen::free_path(&ssh, &slug(&editor.name));
                let passphrase = editor.secret.clone();
                editor.generating = true;
                editor.error = None;
                return Task::perform(
                    async move {
                        keygen::generate(&path, &crate::hosts::key_comment(), &passphrase)
                            .map(|()| path)
                            .map_err(|e| e.to_string())
                    },
                    |made| Message::Home(HomeMsg::Keys(KeysMsg::Identity(IdMsg::Generated(made)))),
                );
            }
            IdMsg::Generated(made) => {
                editor.generating = false;
                match made {
                    Ok(path) => {
                        self.notice = Some(sherlock_ui::t!(
                            "terminal-host-key-made",
                            path = crate::context::tilde(&path)
                        ));
                        editor.key = Some(path);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "no key made");
                        editor.error = Some(
                            sherlock_ui::i18n::Tr("terminal-host-key-failed")
                                .get()
                                .to_owned(),
                        );
                    }
                }
                return self.scan_ssh();
            }
            IdMsg::Save => {
                let id = match &editor.original {
                    Some(id) => id.clone(),
                    None => {
                        let base = slug(&editor.name);
                        let mut id = base.clone();
                        let mut n = 2;
                        while store.identity(&id).is_some() {
                            id = format!("{base}-{n}");
                            n += 1;
                        }
                        id
                    }
                };
                let saved = editor.identity(id).filter(|identity| {
                    store
                        .upsert_identity(identity.clone(), editor.original.as_deref())
                        .is_ok()
                });
                let Some(identity) = saved else {
                    editor.error = Some(text::INVALID.get().to_owned());
                    return Task::none();
                };
                let secret = std::mem::take(&mut editor.secret);
                self.home.keys.editor = None;
                if !self.hosts.save() {
                    self.notice = Some(crate::hosts::text::NOT_SAVED.get().to_owned());
                }
                if secret.is_empty() || identity.key_file.is_none() {
                    return Task::none();
                }
                let label =
                    sherlock_ui::t!("terminal-host-secret-label", host = identity.name.clone());
                let alias = identity.keyring_alias();
                return Task::perform(
                    async move { keyring::keep(&alias, Kind::Passphrase, &label, &secret) },
                    |kept| Message::Hosts(HostMsg::Kept(kept)),
                );
            }
            IdMsg::Delete => {
                let removed = editor
                    .original
                    .as_deref()
                    .and_then(|id| store.remove_identity(id));
                self.home.keys.editor = None;
                if let Some(identity) = removed {
                    if !self.hosts.save() {
                        self.notice = Some(crate::hosts::text::NOT_SAVED.get().to_owned());
                    }
                    let alias = identity.keyring_alias();
                    return Task::perform(
                        async move { keyring::forget(&alias, Kind::Passphrase) },
                        |()| Message::Hosts(HostMsg::Kept(true)),
                    );
                }
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_takes_an_id_of_its_name_and_says_when_it_cannot_be_written() {
        assert_eq!(slug("Léa, clé du travail"), "lea-cle-du-travail");
        assert_eq!(slug("  !!  "), "identite");
        let mut editor = IdEditor {
            name: "Léa, clé du travail".into(),
            user: " lea ".into(),
            key: Some(PathBuf::from("/home/lea/.ssh/id_ed25519_travail")),
            ..IdEditor::default()
        };
        let identity = editor.identity(slug(&editor.name)).unwrap();
        assert_eq!(identity.user.as_deref(), Some("lea"));
        assert_eq!(
            IdEditor::of(&identity).identity(identity.id.clone()),
            Some(identity)
        );
        editor.user = "lea bob".into();
        assert_eq!(editor.identity("x".into()), None);
    }
}
