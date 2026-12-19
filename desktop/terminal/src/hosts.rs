//! The saved SSH hosts in Inquiry (lot T-05), as Termius does: Ctrl + Shift + H lists them
//! (favourites, then the most recent), Enter opens a tab connected to one, named and colored
//! after it. Its key is checked first, and a new or changed key is shown plainly before
//! anything is sent. A form adds and edits hosts, makes an ed25519 key, copies its public key
//! and installs it on the server. The hosts are `remote_hosts`'s, shared with Evidence.

use std::path::PathBuf;

use iced::Task;
use remote_hosts::known_hosts::{self, Key, Verdict};
use remote_hosts::{Auth, Color, Host, Origin, Store, keygen, keyring, ssh_config};
use sherlock_ui::i18n::Tr;

use crate::app::{App, Message};

pub mod text {
    use sherlock_ui::i18n::Tr;

    pub const FIELD: Tr = Tr("terminal-hosts-field");
    pub const ACTION: Tr = Tr("terminal-action-hosts");
    pub const NEW: Tr = Tr("terminal-hosts-new");
    pub const IMPORT: Tr = Tr("terminal-hosts-import");
    pub const NOTHING_NEW: Tr = Tr("terminal-hosts-nothing-new");
    pub const EDIT: Tr = Tr("terminal-hosts-edit");
    pub const TITLE_NEW: Tr = Tr("terminal-host-title-new");
    pub const TITLE_EDIT: Tr = Tr("terminal-host-title-edit");
    pub const NAME: Tr = Tr("terminal-host-name");
    pub const HOSTNAME: Tr = Tr("terminal-host-hostname");
    pub const HOSTNAME_HINT: Tr = Tr("terminal-host-hostname-hint");
    pub const PORT: Tr = Tr("terminal-host-port");
    pub const USER: Tr = Tr("terminal-host-user");
    pub const AUTH: Tr = Tr("terminal-host-auth");
    pub const AUTH_DEFAULT: Tr = Tr("terminal-host-auth-default");
    pub const AUTH_KEY: Tr = Tr("terminal-host-auth-key");
    pub const AUTH_PASSWORD: Tr = Tr("terminal-host-auth-password");
    pub const KEY: Tr = Tr("terminal-host-key");
    pub const PASSWORD: Tr = Tr("terminal-host-password");
    pub const PASSPHRASE: Tr = Tr("terminal-host-passphrase");
    pub const SECRET_HINT: Tr = Tr("terminal-host-secret-hint");
    pub const JUMP: Tr = Tr("terminal-host-jump");
    pub const JUMP_HINT: Tr = Tr("terminal-host-jump-hint");
    pub const TAGS: Tr = Tr("terminal-host-tags");
    pub const TAGS_HINT: Tr = Tr("terminal-host-tags-hint");
    pub const COLOR: Tr = Tr("terminal-host-color");
    pub const NO_COLOR: Tr = Tr("terminal-host-no-color");
    pub const FAVOURITE: Tr = Tr("terminal-host-favourite");
    pub const GENERATE: Tr = Tr("terminal-host-generate");
    pub const COPY_PUBLIC: Tr = Tr("terminal-host-copy-public");
    pub const INSTALL: Tr = Tr("terminal-host-install");
    pub const SAVE: Tr = Tr("terminal-host-save");
    pub const DELETE: Tr = Tr("terminal-host-delete");
    pub const CANCEL: Tr = Tr("terminal-host-cancel");
    pub const BY_HAND: Tr = Tr("terminal-host-by-hand");
    pub const TAKEN: Tr = Tr("terminal-host-taken");
    pub const BAD_PORT: Tr = Tr("terminal-host-bad-port");
    pub const NEW_KEY_BODY: Tr = Tr("terminal-host-new-key-body");
    pub const CHANGED_BODY: Tr = Tr("terminal-host-changed-body");
    pub const TRUST: Tr = Tr("terminal-host-trust");
    pub const REPLACE: Tr = Tr("terminal-host-replace");
    pub const PUBLIC_COPIED: Tr = Tr("terminal-host-public-copied");
    pub const NO_KEYRING: Tr = Tr("terminal-host-no-keyring");
    pub const NOT_SAVED: Tr = Tr("terminal-host-not-saved");
}

/// A field of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Hostname,
    Port,
    User,
    Identity,
    Secret,
    Jump,
    Tags,
    Group,
    Startup,
}

/// What the hosts' palette, form and key card ask.
#[derive(Debug, Clone)]
pub enum HostMsg {
    Connect(String),
    /// The key checked, and whether the keyring holds the host's secret.
    Checked(String, Verdict, bool),
    Trust,
    Trusted(String, Result<(), String>, bool),
    CancelPrompt,
    /// The form, for a host (its alias) or a new one.
    Edit(Option<String>),
    Field(Field, String),
    Auth(Auth),
    Color(Option<Color>),
    Favourite(bool),
    /// The identity chosen in the form (lot T-18).
    Identity(Option<String>),
    /// A port forward of the form changed, one added (lot T-19).
    Forward(usize, crate::forwards::RowEdit),
    AddForward,
    /// Opens the rule `usize` of the host alone, in a tunnel's tab, its key checked first.
    Tunnel(String, usize),
    Save,
    Delete,
    CloseEditor,
    GenerateKey,
    Generated(Result<PathBuf, String>),
    CopyPublicKey,
    InstallKey,
    Import,
    /// The secret kept, or not, in the keyring.
    Kept(bool),
}

/// The form of a host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Editor {
    /// The alias of the host edited; `None` for a new one.
    pub original: Option<String>,
    pub origin: Origin,
    pub name: String,
    pub hostname: String,
    pub port: String,
    pub user: String,
    pub identity: String,
    /// The password or the key's passphrase typed, kept in the keyring on « Enregistrer »;
    /// never in the file. Empty: the one kept stays.
    pub secret: String,
    pub jump: String,
    pub tags: String,
    pub auth: Auth,
    pub color: Option<Color>,
    pub favourite: bool,
    pub error: Option<String>,
    /// ssh-keygen is running.
    pub generating: bool,
    /// The host edited as it was: what the form does not show is kept (lot T-16).
    pub base: Option<Host>,
    /// The identity whose user and key it takes where it has none (lot T-18).
    pub identity_id: Option<String>,
    /// Its group (`Travail/Production`), startup command and port forwards (lot T-19).
    pub group: String,
    pub startup: String,
    pub forwards: Vec<crate::forwards::ForwardRow>,
}

impl Editor {
    pub fn of(host: &Host) -> Self {
        Self {
            original: Some(host.alias.clone()),
            origin: host.origin,
            name: host.name.clone(),
            hostname: host.hostname.clone(),
            port: host.port.map(|p| p.to_string()).unwrap_or_default(),
            user: host.user.clone().unwrap_or_default(),
            identity: host
                .identity_file
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            secret: String::new(),
            jump: host.jump.clone().unwrap_or_default(),
            tags: host.tags.join(", "),
            auth: host.auth,
            color: host.color,
            favourite: host.favourite,
            error: None,
            generating: false,
            base: Some(host.clone()),
            identity_id: host.identity.clone(),
            group: host.group.clone().unwrap_or_default(),
            startup: host.startup.clone().unwrap_or_default(),
            forwards: host
                .forwards
                .iter()
                .map(crate::forwards::ForwardRow::of)
                .collect(),
        }
    }

    /// The host the form describes, with the alias `alias`.
    pub fn host(&self, alias: String) -> Result<Host, String> {
        let trimmed = |s: &str| {
            let s = s.trim();
            (!s.is_empty()).then(|| s.to_owned())
        };
        let port = match self.port.trim() {
            "" => None,
            p => Some(
                p.parse::<u16>()
                    .ok()
                    .filter(|p| *p > 0)
                    .ok_or_else(|| text::BAD_PORT.get().to_owned())?,
            ),
        };
        let hostname = self.hostname.trim().to_owned();
        let name = trimmed(&self.name).unwrap_or_else(|| hostname.clone());
        let base = self.base.clone().unwrap_or_else(|| Host::new(&hostname));
        let mut forwards = Vec::new();
        for row in &self.forwards {
            let forward = row.forward().ok_or_else(|| {
                sherlock_ui::t!(
                    "terminal-host-invalid",
                    field = crate::forwards::text::TITLE.get()
                )
            })?;
            forwards.push(forward);
        }
        let host = Host {
            alias,
            name,
            hostname,
            port,
            user: trimmed(&self.user),
            auth: self.auth,
            identity_file: trimmed(&self.identity).map(PathBuf::from),
            jump: trimmed(&self.jump),
            tags: self
                .tags
                .split(',')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect(),
            color: self.color,
            favourite: self.favourite,
            last_used: base.last_used,
            origin: self.origin,
            identity: self.identity_id.clone(),
            group: trimmed(&self.group).map(|g| {
                g.split('/')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>()
                    .join("/")
            }),
            startup: trimmed(&self.startup),
            forwards,
            ..base
        };
        host.check().map_err(|why| invalid(&why))?;
        Ok(host)
    }
}

/// What is wrong with a host, said to the user.
fn invalid(why: &remote_hosts::store::Invalid) -> String {
    use remote_hosts::store::Invalid;
    let field = match why {
        Invalid::AliasTaken => return text::TAKEN.get().to_owned(),
        Invalid::Alias | Invalid::Name => text::NAME,
        Invalid::Hostname => text::HOSTNAME,
        Invalid::User => text::USER,
        Invalid::Jump => text::JUMP,
        Invalid::IdentityFile => text::KEY,
        Invalid::Group => crate::forwards::text::GROUP,
        Invalid::Startup => crate::forwards::text::STARTUP,
        Invalid::Forward => crate::forwards::text::TITLE,
        // Not in this form: kept from the host as it was read, which was checked then.
        Invalid::Identity | Invalid::Env | Invalid::Bookmark | Invalid::FontSize => text::NAME,
    };
    sherlock_ui::t!("terminal-host-invalid", field = field.get())
}

/// A host's key to show before connecting: new, or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPrompt {
    pub host: Host,
    pub keys: Vec<Key>,
    pub changed: bool,
    /// The keyring holds the host's secret.
    pub secret: bool,
}

/// The hosts, their form and the key card.
#[derive(Debug, Default)]
pub struct Hosts {
    pub store: Store,
    /// The file and `~/.ssh`; `None` before the first use, or without a home.
    pub path: Option<PathBuf>,
    pub ssh_dir: Option<PathBuf>,
    loaded: bool,
    pub editor: Option<Editor>,
    pub prompt: Option<KeyPrompt>,
    /// The rule to open alone once the host's key is checked, instead of a shell (lot T-19).
    pub tunnel: Option<usize>,
    /// The host's tab asked on the command line, opened once the window is ready (lot T-25).
    pub start: Option<crate::args::HostStart>,
    /// The folder the next tab of this host starts in: the alias, then the folder.
    pub folder: Option<(String, String)>,
}

impl Hosts {
    /// The hosts of `path`, written for OpenSSH in `ssh_dir`: the tests' own folders.
    pub fn at(path: PathBuf, ssh_dir: PathBuf) -> Self {
        let mut hosts = Self {
            path: Some(path),
            ssh_dir: Some(ssh_dir),
            ..Self::default()
        };
        hosts.load();
        hosts
    }

    /// Reads the file the first time the hosts are wanted.
    pub fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        if self.path.is_none() {
            self.path = Store::default_path();
            self.ssh_dir = ssh_config::ssh_dir();
        }
        self.load();
    }

    fn load(&mut self) {
        self.loaded = true;
        if let Some(path) = &self.path {
            match Store::load(path) {
                Ok(store) => self.store = store,
                Err(error) => tracing::warn!(%error, "the saved hosts are not read"),
            }
        }
    }

    /// Writes the file, then OpenSSH's managed file. False when it could not.
    pub(crate) fn save(&self) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        if let Err(error) = self.store.save(path) {
            tracing::warn!(%error, "the saved hosts are not written");
            return false;
        }
        if let Some(ssh) = &self.ssh_dir
            && let Err(error) = ssh_config::install(ssh, &self.store)
        {
            tracing::warn!(%error, "the hosts are not written for OpenSSH");
            return false;
        }
        true
    }

    /// Writes the file and OpenSSH's, a failure in the log only: a detail learned (a host's
    /// system).
    pub fn save_quietly(&self) {
        let _ = self.save();
    }

    /// The aliases written by hand in `~/.ssh/config`.
    fn taken(&self) -> Vec<String> {
        self.ssh_dir
            .as_deref()
            .map(ssh_config::taken_aliases)
            .unwrap_or_default()
    }

    /// A free alias for a new host named `name`.
    fn new_alias(&self, name: &str) -> String {
        let base = remote_hosts::store::alias_of(name);
        let taken = self.taken();
        let free = |alias: &String| self.store.get(alias).is_none() && !taken.contains(alias);
        let mut alias = base.clone();
        let mut n = 2;
        while !free(&alias) {
            alias = format!("{base}-{n}");
            n += 1;
        }
        alias
    }
}

/// The color of a host's tab: the terminal's own colors, which keep their contrast.
pub fn tint(color: Color) -> sherlock_ui::color::Color {
    let ansi = &sherlock_ui::terminal::colors().ansi;
    match color {
        Color::Green => ansi[2],
        Color::Amber => ansi[3],
        Color::Salmon => ansi[1],
        Color::Blue => ansi[4],
        Color::Violet => ansi[5],
        Color::Grey => ansi[8],
    }
}

/// The name of a color, for its swatch's tooltip.
pub fn color_name(color: Color) -> &'static str {
    match color {
        Color::Green => Tr("terminal-color-green").get(),
        Color::Amber => Tr("terminal-color-amber").get(),
        Color::Salmon => Tr("terminal-color-salmon").get(),
        Color::Blue => Tr("terminal-color-blue").get(),
        Color::Violet => Tr("terminal-color-violet").get(),
        Color::Grey => Tr("terminal-color-grey").get(),
    }
}

/// `user@machine`, the comment of a new key.
pub(crate) fn key_comment() -> String {
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    let machine = std::fs::read_to_string("/etc/hostname")
        .map(|h| h.trim().to_owned())
        .unwrap_or_default();
    let comment = if machine.is_empty() {
        user
    } else {
        format!("{user}@{machine}")
    };
    comment
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim_start_matches('-')
        .to_owned()
}

impl App {
    pub fn hosts_update(&mut self, message: HostMsg) -> Task<Message> {
        self.hosts.ensure_loaded();
        match message {
            HostMsg::Connect(alias) => return self.check_host(&alias),
            HostMsg::Checked(alias, verdict, secret) => {
                self.notice = None;
                let Some(host) = self.hosts.store.get(&alias).cloned() else {
                    return Task::none();
                };
                match verdict {
                    Verdict::Known => self.connect(&host, true, secret),
                    // Unreachable or behind a jump host: ssh asks itself, in the terminal.
                    Verdict::Unknown => self.connect(&host, false, false),
                    Verdict::New(keys) => {
                        self.hosts.prompt = Some(KeyPrompt {
                            host,
                            keys,
                            changed: false,
                            secret,
                        });
                    }
                    Verdict::Changed(keys) => {
                        self.hosts.prompt = Some(KeyPrompt {
                            host,
                            keys,
                            changed: true,
                            secret,
                        });
                    }
                }
            }
            HostMsg::Trust => {
                let Some(prompt) = self.hosts.prompt.take() else {
                    return Task::none();
                };
                let Some(file) = self.hosts.ssh_dir.as_ref().map(|d| d.join("known_hosts")) else {
                    return Task::none();
                };
                let KeyPrompt {
                    host,
                    keys,
                    changed,
                    secret,
                } = prompt;
                let alias = host.alias.clone();
                return Task::perform(
                    async move {
                        known_hosts::trust(
                            &host.hostname,
                            host.port_or_default(),
                            &keys,
                            &file,
                            changed,
                        )
                        .map_err(|e| e.to_string())
                    },
                    move |done| Message::Hosts(HostMsg::Trusted(alias.clone(), done, secret)),
                );
            }
            HostMsg::Trusted(alias, done, secret) => match done {
                Ok(()) => {
                    if let Some(host) = self.hosts.store.get(&alias).cloned() {
                        self.connect(&host, true, secret);
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, "the host's key is not written");
                    self.notice = Some(text::NOT_SAVED.get().to_owned());
                }
            },
            HostMsg::CancelPrompt => {
                self.hosts.prompt = None;
                self.hosts.tunnel = None;
            }
            HostMsg::Edit(alias) => {
                self.palette = None;
                let editor = match alias.and_then(|a| self.hosts.store.get(&a).cloned()) {
                    Some(host) => Editor::of(&host),
                    None => Editor::default(),
                };
                self.hosts.editor = Some(editor);
                return iced::widget::operation::focus(EDITOR_FIRST);
            }
            HostMsg::Field(field, value) => {
                if let Some(editor) = &mut self.hosts.editor {
                    let slot = match field {
                        Field::Name => &mut editor.name,
                        Field::Hostname => &mut editor.hostname,
                        Field::Port => &mut editor.port,
                        Field::User => &mut editor.user,
                        Field::Identity => &mut editor.identity,
                        Field::Secret => &mut editor.secret,
                        Field::Jump => &mut editor.jump,
                        Field::Tags => &mut editor.tags,
                        Field::Group => &mut editor.group,
                        Field::Startup => &mut editor.startup,
                    };
                    *slot = value;
                    editor.error = None;
                }
            }
            HostMsg::Auth(auth) => {
                if let Some(editor) = &mut self.hosts.editor {
                    editor.auth = auth;
                }
            }
            HostMsg::Color(color) => {
                if let Some(editor) = &mut self.hosts.editor {
                    editor.color = color;
                }
            }
            HostMsg::Forward(index, edit) => {
                if let Some(editor) = &mut self.hosts.editor
                    && index < editor.forwards.len()
                {
                    if matches!(edit, crate::forwards::RowEdit::Remove) {
                        editor.forwards.remove(index);
                    } else {
                        editor.forwards[index].apply(edit);
                    }
                    editor.error = None;
                }
            }
            HostMsg::AddForward => {
                if let Some(editor) = &mut self.hosts.editor
                    && editor.forwards.len() < remote_hosts::vault::MAX_PER_HOST
                {
                    editor.forwards.push(crate::forwards::ForwardRow::default());
                }
            }
            HostMsg::Tunnel(alias, index) => {
                self.hosts.tunnel = Some(index);
                return self.check_host(&alias);
            }
            HostMsg::Identity(id) => {
                if let Some(editor) = &mut self.hosts.editor {
                    editor.identity_id = id;
                }
            }
            HostMsg::Favourite(on) => {
                if let Some(editor) = &mut self.hosts.editor {
                    editor.favourite = on;
                }
            }
            HostMsg::Save => return self.save_host().0,
            HostMsg::Delete => {
                let Some(alias) = self.hosts.editor.take().and_then(|e| e.original) else {
                    return Task::none();
                };
                self.hosts.store.remove(&alias);
                if !self.hosts.save() {
                    self.notice = Some(text::NOT_SAVED.get().to_owned());
                }
                return Task::perform(
                    async move {
                        keyring::forget(&alias, keyring::Kind::Password);
                        keyring::forget(&alias, keyring::Kind::Passphrase);
                    },
                    |()| Message::Nothing,
                );
            }
            HostMsg::CloseEditor => {
                // Escape closes the card first, then the form.
                if self.hosts.prompt.take().is_none() {
                    self.hosts.editor = None;
                }
            }
            HostMsg::GenerateKey => {
                let Some(editor) = &mut self.hosts.editor else {
                    return Task::none();
                };
                let Some(ssh) = self.hosts.ssh_dir.clone() else {
                    return Task::none();
                };
                let name = match editor.original.clone() {
                    Some(alias) => alias,
                    None if !editor.name.trim().is_empty() => editor.name.clone(),
                    None => editor.hostname.clone(),
                };
                let path = keygen::free_path(&ssh, &name);
                let passphrase = editor.secret.clone();
                editor.generating = true;
                editor.error = None;
                return Task::perform(
                    async move {
                        keygen::generate(&path, &key_comment(), &passphrase)
                            .map(|()| path)
                            .map_err(|e| e.to_string())
                    },
                    |made| Message::Hosts(HostMsg::Generated(made)),
                );
            }
            HostMsg::Generated(made) => {
                if let Some(editor) = &mut self.hosts.editor {
                    editor.generating = false;
                    match made {
                        Ok(path) => {
                            editor.identity = path.to_string_lossy().into_owned();
                            editor.auth = Auth::Key;
                            self.notice = Some(sherlock_ui::t!(
                                "terminal-host-key-made",
                                path = crate::context::tilde(&path)
                            ));
                        }
                        Err(error) => {
                            tracing::warn!(%error, "no key made");
                            editor.error = Some(Tr("terminal-host-key-failed").get().to_owned());
                        }
                    }
                }
            }
            HostMsg::CopyPublicKey => {
                let Some(editor) = &self.hosts.editor else {
                    return Task::none();
                };
                match keygen::public_key(std::path::Path::new(editor.identity.trim())) {
                    Ok(public) => {
                        self.notice = Some(text::PUBLIC_COPIED.get().to_owned());
                        return iced::clipboard::write(public);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "no public key to copy");
                        if let Some(editor) = &mut self.hosts.editor {
                            editor.error = Some(Tr("terminal-host-no-public").get().to_owned());
                        }
                    }
                }
            }
            HostMsg::InstallKey => {
                // The host saved first: ssh-copy-id connects to it by its alias, then asks
                // its password once, in the tab.
                let (task, saved) = self.save_host();
                if let Some(host) = saved.and_then(|a| self.hosts.store.get(&a).cloned())
                    && let Some(key) = &host.identity_file
                {
                    let mut launch = crate::remote::launch(&host, false, None);
                    launch.command = keygen::copy_id_command(&host.alias, key);
                    self.open_tab(&launch);
                }
                return task;
            }
            HostMsg::Import => {
                self.palette = None;
                let found = self
                    .hosts
                    .ssh_dir
                    .as_deref()
                    .map(ssh_config::import)
                    .unwrap_or_default();
                let added = self.hosts.store.import(found);
                if added == 0 {
                    self.notice = Some(text::NOTHING_NEW.get().to_owned());
                } else if self.hosts.save() {
                    self.notice = Some(sherlock_ui::t!("terminal-hosts-imported", count = added));
                } else {
                    self.notice = Some(text::NOT_SAVED.get().to_owned());
                }
            }
            HostMsg::Kept(true) => {}
            HostMsg::Kept(false) => self.notice = Some(text::NO_KEYRING.get().to_owned()),
        }
        Task::none()
    }

    /// The form saved: the host in the file and OpenSSH's, its secret in the keyring. The
    /// form closes. Gives the host's alias once saved.
    fn save_host(&mut self) -> (Task<Message>, Option<String>) {
        let Some(editor) = self.hosts.editor.clone() else {
            return (Task::none(), None);
        };
        let alias = match &editor.original {
            Some(alias) => alias.clone(),
            None => {
                let name = if editor.name.trim().is_empty() {
                    &editor.hostname
                } else {
                    &editor.name
                };
                self.hosts.new_alias(name)
            }
        };
        let mut host = match editor.host(alias) {
            Ok(host) => host,
            Err(error) => {
                if let Some(e) = &mut self.hosts.editor {
                    e.error = Some(error);
                }
                return (Task::none(), None);
            }
        };
        let old = editor
            .original
            .as_deref()
            .and_then(|a| self.hosts.store.get(a));
        host.last_used = Some(remote_hosts::store::now());
        // A host written by hand keeps what its file says: only its name, tags, color and
        // favourite are Inquiry's.
        if let Some(old) = old.filter(|h| h.origin == Origin::SshConfig) {
            host = Host {
                name: host.name,
                tags: host.tags,
                color: host.color,
                favourite: host.favourite,
                last_used: host.last_used,
                auth: host.auth,
                ..old.clone()
            };
        }
        let taken = self.hosts.taken();
        if let Err(why) = self
            .hosts
            .store
            .upsert(host.clone(), editor.original.as_deref(), &taken)
        {
            if let Some(e) = &mut self.hosts.editor {
                e.error = Some(invalid(&why));
            }
            return (Task::none(), None);
        }
        if !self.hosts.save() {
            if let Some(e) = &mut self.hosts.editor {
                e.error = Some(text::NOT_SAVED.get().to_owned());
            }
            return (Task::none(), None);
        }
        self.hosts.editor = None;
        let saved = Some(host.alias.clone());
        let (Some(kind), false) = (crate::remote::secret_kind(&host), editor.secret.is_empty())
        else {
            return (Task::none(), saved);
        };
        let label = sherlock_ui::t!("terminal-host-secret-label", host = host.name.clone());
        let secret = editor.secret;
        let alias = host.alias;
        let task = Task::perform(
            async move { keyring::keep(&alias, kind, &label, &secret) },
            |kept| Message::Hosts(HostMsg::Kept(kept)),
        );
        (task, saved)
    }

    /// Reads the host's keys and whether the keyring holds its secret, off the window's
    /// thread; the hosts are written for OpenSSH first, so that `ssh <alias>` knows it.
    fn check_host(&mut self, alias: &str) -> Task<Message> {
        self.palette = None;
        let Some(host) = self.hosts.store.get(alias).cloned() else {
            return Task::none();
        };
        self.notice = Some(sherlock_ui::t!(
            "terminal-host-checking",
            host = host.name.clone()
        ));
        let ssh = self.hosts.ssh_dir.clone();
        let store = self.hosts.store.clone();
        let alias = alias.to_owned();
        Task::perform(
            async move {
                if let Some(ssh) = &ssh
                    && let Err(error) = ssh_config::install(ssh, &store)
                {
                    tracing::warn!(%error, "the hosts are not written for OpenSSH");
                }
                let file = ssh.map(|d| d.join("known_hosts"));
                // Behind a jump host the machine is not reachable from here: ssh checks.
                let verdict = match (&host.jump, file) {
                    (None, Some(file)) => {
                        known_hosts::check(&host.hostname, host.port_or_default(), &file)
                    }
                    _ => Verdict::Unknown,
                };
                // An identity's key: its passphrase is the identity's (lot T-18).
                let alias = crate::remote::secret_alias(&store, &host);
                let secret = crate::remote::secret_kind(&store.resolved(&host))
                    .is_some_and(|kind| keyring::find(&alias, kind).is_some());
                (verdict, secret)
            },
            move |(verdict, secret)| {
                Message::Hosts(HostMsg::Checked(alias.clone(), verdict, secret))
            },
        )
    }

    /// A new tab connected to `host`; `checked`, its key known; `secret`, ssh asks Inquiry.
    fn connect(&mut self, host: &Host, checked: bool, secret: bool) {
        let helper = secret.then(|| sherlock_ui::program::own().ok()).flatten();
        let resolved = self.hosts.store.resolved(host);
        let tunnel = self.hosts.tunnel.take().and_then(|index| {
            crate::forwards::tunnel(&resolved, index, checked, helper.as_deref())
        });
        let tunnel_tab = tunnel.is_some();
        // The folder asked on the command line, for this host's tab only (lot T-25).
        let folder = self
            .hosts
            .folder
            .take()
            .filter(|(alias, _)| *alias == host.alias && !tunnel_tab)
            .map(|(_, folder)| folder);
        let mut launch = tunnel.unwrap_or_else(|| {
            crate::remote::launch_in(&resolved, checked, helper.as_deref(), folder.as_deref())
        });
        // A host the store does not know gives its port on the line (lot T-25).
        if self.hosts.store.get(&host.alias).is_none()
            && let Some(port) = host.port
        {
            launch
                .command
                .splice(1..1, ["-p".to_owned(), port.to_string()]);
        }
        // A shell's tab holds the host's connection for the files' panel (lot T-21).
        if !tunnel_tab && let Some(dir) = remote_hosts::sftp::control_dir() {
            launch
                .command
                .splice(1..1, remote_hosts::sftp::master_options(&dir));
        }
        // The helper reads the identity's passphrase when the identity gives the key (lot T-18).
        let secret_alias = crate::remote::secret_alias(&self.hosts.store, host);
        if let Some(crate::pane::Inside::Remote(remote)) = &mut launch.inside {
            for (name, value) in &mut remote.env {
                if name == crate::remote::ASKPASS_HOST {
                    value.clone_from(&secret_alias);
                }
            }
        }
        // In the history, shared with Evidence (lot T-17); a host not saved has none.
        if self.hosts.store.get(&host.alias).is_some() {
            self.hosts
                .store
                .record(&host.alias, "inquiry", false, remote_hosts::store::now());
            if let Some(path) = &self.hosts.path
                && let Err(error) = self.hosts.store.save(path)
            {
                tracing::warn!(%error, "the last connection is not noted");
            }
        }
        self.open_tab(&launch);
    }

    /// The host's tab asked on the command line (lot T-25): a saved host as « Serveurs »
    /// connects it, its key checked and its secret from the keyring; another as ssh knows it
    /// (`~/.ssh/config`, `ada@nas.local`), ssh asking in the terminal. Its folder is where the
    /// shell starts. None when none was asked: the first tab is then this machine's.
    pub fn start_host(&mut self) -> Option<Task<Message>> {
        let start = self.hosts.start.take()?;
        self.hosts.ensure_loaded();
        if let Some(folder) = start.folder.clone() {
            self.hosts.folder = Some((start.alias.clone(), folder));
        }
        if self.hosts.store.get(&start.alias).is_some() && start.port.is_none() {
            return Some(self.check_host(&start.alias));
        }
        let host = ad_hoc(&start);
        self.connect(&host, false, false);
        Some(Task::none())
    }
}

/// A host the store does not know, for one tab: ssh resolves its alias, the port given
/// apart (`ssh://ada@nas.local:2222/`).
fn ad_hoc(start: &crate::args::HostStart) -> Host {
    let machine = start
        .alias
        .rsplit_once('@')
        .map_or(start.alias.as_str(), |(_, machine)| machine);
    let mut host = Host::new(machine);
    host.alias.clone_from(&start.alias);
    host.name.clone_from(&start.alias);
    host.port = start.port;
    host
}

/// The id of the form's first field, for the focus.
pub const EDITOR_FIRST: &str = "host-name";

#[cfg(test)]
mod tests {
    use super::*;

    /// Lot T-25: a host the store does not know, as ssh takes it.
    #[test]
    fn a_host_not_saved_is_named_as_asked() {
        let host = ad_hoc(&crate::args::HostStart {
            alias: "ada@pi.local".into(),
            port: Some(2222),
            folder: None,
        });
        assert_eq!(host.alias, "ada@pi.local");
        assert_eq!(host.name, "ada@pi.local");
        assert_eq!(host.hostname, "pi.local");
        assert_eq!(host.port, Some(2222));
    }

    #[test]
    fn the_form_gives_a_valid_host_or_says_why() {
        let mut editor = Editor {
            name: "Serveur maison".into(),
            hostname: " nas.local ".into(),
            port: "2222".into(),
            user: "lea".into(),
            tags: "maison, , perso".into(),
            ..Editor::default()
        };
        let host = editor.host("serveur-maison".into()).unwrap();
        assert_eq!(host.hostname, "nas.local");
        assert_eq!(host.port, Some(2222));
        assert_eq!(host.tags, ["maison", "perso"]);
        editor.port = "abc".into();
        assert!(editor.host("x".into()).is_err());
        editor.port.clear();
        editor.hostname = "nas.local\n  ProxyCommand x".into();
        assert!(editor.host("x".into()).is_err());
        // The form of a saved host gives it back.
        editor.hostname = "nas.local".into();
        let host = editor.host("nas".into()).unwrap();
        assert_eq!(Editor::of(&host).host("nas".into()).unwrap(), host);
    }
}
