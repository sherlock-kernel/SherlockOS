//! Servers reached by address (lot E-33): the sheet « Se connecter à un serveur… » (Ctrl+K,
//! « Aller »), the connections made, their place in the sidebar's « Serveurs » and their
//! disconnection. The work is in `crate::remote` and runs off the interface thread; the
//! passwords go to the keyring (`crate::keyring`), the servers saved to `crate::saved_servers`.

use std::path::PathBuf;

use iced::Task;
use iced::widget::operation;
use sherlock_ui::motion::Fade;
use sherlock_ui::texts::evidence as texts;

use super::{App, Location, Message, Notice};
use crate::remote::{self, Address, Answers, Mounted, Protocol, Question};
use crate::ssh_hosts::{Places, SshHost};

/// The id of the sheet's address field, focused when it opens.
pub const ADDRESS_FIELD: &str = "connect-address";
/// The id of its password field, focused when the password is refused.
pub const PASSWORD_FIELD: &str = "connect-password";

/// A field of the sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerField {
    Address,
    Host,
    Port,
    User,
    Domain,
    Password,
    Folder,
}

/// The sheet « Se connecter à un serveur… »: the address as typed, and the same split in
/// fields, each following the other.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ConnectSheet {
    pub address: String,
    pub protocol: Option<Protocol>,
    pub host: String,
    pub port: String,
    pub user: String,
    pub domain: String,
    pub password: String,
    pub folder: String,
    /// « Enregistrer »: the server in the list, its password in the keyring.
    pub save: bool,
    /// Why the last try failed, shown under the fields.
    pub error: Option<String>,
    /// The server's identity, for the user to accept.
    pub question: Option<Question>,
    /// A connection runs: the button waits.
    pub waiting: bool,
    /// The server is one of those saved: the sheet offers to forget it (lot E-35).
    pub saved: bool,
}

impl std::fmt::Debug for ConnectSheet {
    /// Never the password in a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectSheet")
            .field("address", &self.address)
            .field("waiting", &self.waiting)
            .finish_non_exhaustive()
    }
}

impl ConnectSheet {
    /// A sheet filled from `address`.
    pub fn from_address(address: &Address) -> Self {
        let mut sheet = Self {
            save: true,
            ..Self::default()
        };
        sheet.fill(address);
        sheet.address = address.uri();
        sheet
    }

    /// The fields from an address.
    fn fill(&mut self, address: &Address) {
        self.protocol = Some(address.protocol);
        self.host.clone_from(&address.host);
        self.port = address.port.map(|p| p.to_string()).unwrap_or_default();
        self.user.clone_from(&address.user);
        self.domain.clone_from(&address.domain);
        self.folder = if address.path == "/" {
            String::new()
        } else {
            address.path.clone()
        };
    }

    /// The protocol chosen, SFTP until one is.
    pub fn protocol(&self) -> Protocol {
        self.protocol.unwrap_or(Protocol::Sftp)
    }

    /// The address the fields make.
    pub fn to_address(&self) -> Result<Address, remote::AddressError> {
        let host = self.host.trim();
        if host.is_empty() {
            // Only the address field was used and it does not read: say why.
            return if self.address.trim().is_empty() {
                Err(remote::AddressError::Empty)
            } else {
                Address::parse(&self.address).map(|(a, _)| a)
            };
        }
        let port = match self.port.trim() {
            "" => None,
            p => Some(
                p.parse::<u16>()
                    .ok()
                    .filter(|&p| p != 0)
                    .ok_or(remote::AddressError::Port)?,
            ),
        };
        let mut address = Address::new(self.protocol(), host.trim_matches(['[', ']']));
        address.port = port;
        address.user = self.user.trim().to_owned();
        if self.protocol().has_domain() {
            address.domain = self.domain.trim().to_owned();
        }
        address.path = remote::clean_path(self.folder.trim());
        address.check()?;
        Ok(address)
    }

    /// The address field rewritten from the fields, when they make one.
    fn sync_address(&mut self) {
        if let Ok(address) = self.to_address() {
            self.address = address.uri();
        }
    }
}

/// A server connected through gvfs: its address (at its root) and the folder that shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    pub address: Address,
    pub root: PathBuf,
}

/// The messages of servers reached by address.
#[derive(Debug, Clone)]
pub enum ServerMessage {
    /// « Se connecter à un serveur… »: the sheet, empty.
    Open,
    Input(ServerField, String),
    Protocol(Protocol),
    Save(bool),
    Submit,
    /// « Se connecter quand même » on the server's identity.
    Accept,
    Cancel,
    /// A connection's outcome: the address asked, whether it was to be saved.
    Mounted(Address, Result<Mounted, remote::Error>),
    /// A click on a server of « Serveurs »: its folder, connecting it first if needed.
    Go(Address),
    /// Its eject button: disconnected.
    Disconnect(Address),
    /// « Oublier ce serveur » on the sheet of a saved server: out of the list and the keyring.
    Forget,
    /// The servers gvfs has mounted now (lot E-35), by whatever program.
    Mounts(Vec<(Address, PathBuf)>),
    /// The SSH hosts saved for the desktop, read again (lot E-35).
    SshHosts(Vec<SshHost>),
    Disconnected(Address, Result<(), remote::Error>),
    /// « Supprimer » and « Annuler » on deleting a server's items for good.
    DeleteConfirm,
    DeleteCancel,
}

/// What the application keeps of servers reached by address.
#[derive(Debug, Default)]
pub struct Servers {
    pub sheet: Option<ConnectSheet>,
    pub fade: Option<Fade>,
    pub connected: Vec<Connected>,
    /// The file of the servers saved, if there is a configuration folder.
    pub saved_file: Option<PathBuf>,
    /// Items of a server to delete for good, once the user says so (lot E-34).
    pub confirm_delete: Option<Vec<PathBuf>>,
    /// The servers saved (lot E-35), in the order they were: those that are not SFTP.
    pub saved: Vec<Address>,
    /// The SSH hosts saved for the desktop, shared with Inquiry: the SFTP servers saved.
    pub ssh: Vec<SshHost>,
    /// Where those are, if there is a configuration folder.
    pub ssh_places: Option<Places>,
}

/// A server of the sidebar's « Serveurs »: saved, connected, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerRow {
    /// What a click connects to.
    pub address: Address,
    /// What it is called: an SSH host's name, else its address.
    pub name: String,
    pub saved: bool,
    /// Its connection, when it is connected.
    pub connected: Option<Connected>,
}

impl Servers {
    /// The rows of « Serveurs »: the SSH hosts saved, the other servers saved, each with its
    /// state, then the servers connected that are none of those.
    pub fn rows(&self) -> Vec<ServerRow> {
        let mut taken = vec![false; self.connected.len()];
        let mut find = |is: &dyn Fn(&Address) -> bool| {
            let index = self
                .connected
                .iter()
                .enumerate()
                .position(|(i, c)| !taken[i] && is(&c.address))?;
            taken[index] = true;
            Some(self.connected[index].clone())
        };
        let mut rows = Vec::new();
        for host in &self.ssh {
            rows.push(ServerRow {
                address: host.address.clone(),
                name: host.name.clone(),
                saved: true,
                connected: find(&|a| host.is(a)),
            });
        }
        for address in &self.saved {
            rows.push(ServerRow {
                address: address.clone(),
                name: address.display(),
                saved: true,
                connected: find(&|a| a.same_server(address)),
            });
        }
        for (connected, taken) in self.connected.iter().zip(taken) {
            if !taken {
                rows.push(ServerRow {
                    address: connected.address.clone(),
                    name: connected.address.display(),
                    saved: false,
                    connected: Some(connected.clone()),
                });
            }
        }
        rows
    }
}

impl App {
    pub(super) fn server_message(&mut self, message: ServerMessage) -> Task<Message> {
        match message {
            ServerMessage::Open => return self.open_connect(None),
            ServerMessage::Input(field, value) => self.connect_input(field, value),
            ServerMessage::Protocol(protocol) => {
                if let Some(sheet) = &mut self.remote.sheet {
                    sheet.protocol = Some(protocol);
                    sheet.error = None;
                    sheet.sync_address();
                }
            }
            ServerMessage::Save(on) => {
                if let Some(sheet) = &mut self.remote.sheet {
                    sheet.save = on;
                }
            }
            ServerMessage::Submit => return self.connect_submit(),
            ServerMessage::Accept => return self.connect_accept(),
            ServerMessage::Cancel => self.remote.sheet = None,
            ServerMessage::Mounted(address, result) => {
                return self.server_connected(address, result);
            }
            ServerMessage::Go(address) => return self.connect_address(address),
            ServerMessage::Disconnect(address) => return self.disconnect(&address),
            ServerMessage::Forget => return self.forget_server(),
            ServerMessage::Mounts(mounts) => {
                self.remote.connected = mounts
                    .into_iter()
                    .map(|(address, root)| Connected { address, root })
                    .collect();
            }
            ServerMessage::SshHosts(hosts) => self.remote.ssh = hosts,
            ServerMessage::DeleteCancel => self.remote.confirm_delete = None,
            ServerMessage::DeleteConfirm => {
                let Some(paths) = self.remote.confirm_delete.take() else {
                    return Task::none();
                };
                let count = paths.len();
                return self.spawn_step(texts::DELETE_FOR_GOOD.get().to_owned(), move || {
                    crate::ops::delete_for_good(&paths)?;
                    Ok((texts::deleted(count), Vec::new(), None))
                });
            }
            ServerMessage::Disconnected(address, result) => {
                self.busy = self.busy.saturating_sub(1);
                let (text, error) = match result {
                    Ok(()) => {
                        self.remote
                            .connected
                            .retain(|c| !c.address.same_server(&address));
                        (texts::DISCONNECTED.get().to_owned(), false)
                    }
                    Err(error) => (error.to_string(), true),
                };
                self.notice = Some(Notice { text, error });
            }
        }
        Task::none()
    }

    /// Opens the sheet, filled from `address` when given (a server to log in to again).
    pub(super) fn open_connect(&mut self, address: Option<&Address>) -> Task<Message> {
        self.close_menus_for_sheet();
        self.remote.sheet = Some(match address {
            Some(address) => ConnectSheet {
                saved: self.remote.saved.iter().any(|s| s.same_server(address)),
                ..ConnectSheet::from_address(address)
            },
            None => ConnectSheet {
                save: true,
                ..ConnectSheet::default()
            },
        });
        self.remote.fade = Some(Fade::new(0.0, 1.0, self.now(), sherlock_ui::motion::FADE));
        let field = if address.is_some() {
            PASSWORD_FIELD
        } else {
            ADDRESS_FIELD
        };
        operation::focus(field)
    }

    fn close_menus_for_sheet(&mut self) {
        self.menu = None;
        self.login = None;
    }

    fn connect_input(&mut self, field: ServerField, value: String) {
        let Some(sheet) = &mut self.remote.sheet else {
            return;
        };
        sheet.error = None;
        match field {
            ServerField::Address => {
                // What is typed there fills the fields as soon as it reads as an address.
                if let Ok((address, password)) = Address::parse(&value) {
                    sheet.fill(&address);
                    if let Some(password) = password {
                        sheet.password = password;
                    }
                }
                sheet.address = value;
                return;
            }
            ServerField::Host => sheet.host = value,
            ServerField::Port => sheet.port = value,
            ServerField::User => sheet.user = value,
            ServerField::Domain => sheet.domain = value,
            ServerField::Password => {
                sheet.password = value;
                return;
            }
            ServerField::Folder => sheet.folder = value,
        }
        sheet.sync_address();
    }

    fn connect_submit(&mut self) -> Task<Message> {
        self.connect_with(None)
    }

    fn connect_accept(&mut self) -> Task<Message> {
        let accepted = self
            .remote
            .sheet
            .as_mut()
            .and_then(|s| s.question.take())
            .map(|q| q.message);
        self.connect_with(accepted)
    }

    /// Connects with what the sheet holds; `accepted` is the question the user said yes to.
    fn connect_with(&mut self, accepted: Option<String>) -> Task<Message> {
        let Some(sheet) = &mut self.remote.sheet else {
            return Task::none();
        };
        if sheet.waiting {
            return Task::none();
        }
        let address = match sheet.to_address() {
            Ok(address) => address,
            Err(error) => {
                sheet.error = Some(error.to_string());
                return Task::none();
            }
        };
        sheet.waiting = true;
        sheet.error = None;
        let typed = (!sheet.password.is_empty()).then(|| sheet.password.clone());
        let save = sheet.save;
        self.busy += 1;
        self.notice = Some(Notice {
            text: texts::connecting(&address.display()),
            error: false,
        });
        let keep = Keep {
            save,
            ..self.keep()
        };
        let asked = address.clone();
        Task::perform(
            async move { connect(&address, typed, accepted, &keep) },
            move |result| Message::Server(ServerMessage::Mounted(asked.clone(), result)),
        )
    }

    /// Connects a saved server, or one of the network: the keyring's password, else the sheet.
    pub(super) fn connect_address(&mut self, address: Address) -> Task<Message> {
        if let Some(connected) = self
            .remote
            .connected
            .iter()
            .find(|c| c.address.same_server(&address))
        {
            let root = connected.root.clone();
            let below = address.path.trim_start_matches('/');
            let folder = root.join(below);
            return self.go(Location::Folder(if folder.is_dir() {
                folder
            } else {
                root
            }));
        }
        self.busy += 1;
        self.notice = Some(Notice {
            text: texts::connecting(&address.display()),
            error: false,
        });
        let asked = address.clone();
        let keep = self.keep();
        Task::perform(
            async move { connect(&address, None, None, &keep) },
            move |result| Message::Server(ServerMessage::Mounted(asked.clone(), result)),
        )
    }

    fn server_connected(
        &mut self,
        address: Address,
        result: Result<Mounted, remote::Error>,
    ) -> Task<Message> {
        self.busy = self.busy.saturating_sub(1);
        if let Some(sheet) = &mut self.remote.sheet {
            sheet.waiting = false;
        }
        match result {
            Ok(mounted) => {
                self.notice = None;
                // Saved: in « Serveurs » from now on (lot E-35); an SFTP server as an SSH host,
                // read again from the list it was saved in.
                let mut reread = Task::none();
                if self.remote.sheet.as_ref().is_some_and(|s| s.save) {
                    let keep = self.keep();
                    if let (true, Some(places)) = (address.protocol.is_ssh(), keep.ssh) {
                        reread = Task::perform(
                            async move { crate::ssh_hosts::read(&places) },
                            |hosts| Message::Server(ServerMessage::SshHosts(hosts)),
                        );
                    } else if keep.file.is_some()
                        && !self.remote.saved.iter().any(|s| s.same_server(&address))
                    {
                        self.remote.saved.push(address.clone());
                    }
                }
                self.remote.sheet = None;
                let server = address.server();
                self.remote
                    .connected
                    .retain(|c| !c.address.same_server(&server));
                self.remote.connected.push(Connected {
                    address: server,
                    root: mounted.root,
                });
                Task::batch([reread, self.go(Location::Folder(mounted.folder))])
            }
            Err(error) => {
                self.notice = None;
                if self.remote.sheet.is_none() {
                    // A saved server or one of the network: the sheet comes, filled.
                    let _ = self.open_connect(Some(&address));
                }
                let Some(sheet) = &mut self.remote.sheet else {
                    return Task::none();
                };
                match error {
                    remote::Error::Question(question) => {
                        sheet.question = Some(question);
                        Task::none()
                    }
                    remote::Error::Credentials => {
                        sheet.error = Some(if sheet.password.is_empty() {
                            texts::NETWORK_CREDENTIALS.get().to_owned()
                        } else {
                            texts::SERVER_REFUSED.get().to_owned()
                        });
                        operation::focus(PASSWORD_FIELD)
                    }
                    error => {
                        tracing::warn!(?error, "server not connected");
                        sheet.error = Some(error.to_string());
                        Task::none()
                    }
                }
            }
        }
    }

    /// Where a connection keeps its server, when it is to be saved.
    fn keep(&self) -> Keep {
        Keep {
            save: false,
            file: self.remote.saved_file.clone(),
            ssh: self.remote.ssh_places.clone(),
        }
    }

    /// Disconnects a server, leaving its folder first.
    fn disconnect(&mut self, address: &Address) -> Task<Message> {
        let Some(connected) = self
            .remote
            .connected
            .iter()
            .find(|c| c.address.same_server(address))
            .cloned()
        else {
            return Task::none();
        };
        let leave = match &self.location {
            Location::Folder(dir) if dir.starts_with(&connected.root) => {
                let home = self.config.home.clone();
                self.go(Location::Folder(home))
            }
            _ => Task::none(),
        };
        self.busy += 1;
        let address = connected.address;
        let asked = address.clone();
        let unmount = Task::perform(async move { remote::unmount(&address) }, move |result| {
            Message::Server(ServerMessage::Disconnected(asked.clone(), result))
        });
        Task::batch([leave, unmount])
    }

    /// Forgets the saved server of the sheet: out of the list, its password out of the keyring.
    fn forget_server(&mut self) -> Task<Message> {
        let Some(address) = self
            .remote
            .sheet
            .take()
            .and_then(|sheet| sheet.to_address().ok())
        else {
            return Task::none();
        };
        self.remote.saved.retain(|s| !s.same_server(&address));
        let file = self.remote.saved_file.clone();
        Task::perform(
            async move {
                // Without a configuration folder (the tests), nothing was kept anywhere.
                let Some(file) = file else { return };
                if let Err(error) = crate::saved_servers::remove(&file, &address) {
                    tracing::warn!(%error, "the server is not forgotten");
                }
                crate::keyring::forget_password(&address);
            },
            |()| Message::Server(ServerMessage::Mounts(crate::remote::mounted())),
        )
    }

    /// The folder of the server shown, if the location is on one.
    pub(crate) fn server_shown(&self) -> Option<PathBuf> {
        let Location::Folder(dir) = &self.location else {
            return None;
        };
        self.remote
            .connected
            .iter()
            .find(|c| dir.starts_with(&c.root))
            .map(|c| c.root.clone())
    }
}

/// Connects `address`: with the password typed, else the keyring's, else none (keys, a
/// guest); keeps the server and its password when it worked and `save` names the file.
/// Where a connection's server is kept: SFTP among the SSH hosts of the desktop, the others in
/// Evidence's list, their passwords in the keyring.
#[derive(Debug, Clone, Default)]
struct Keep {
    /// Whether the server is to be saved; otherwise only the passwords kept are read.
    save: bool,
    file: Option<PathBuf>,
    ssh: Option<Places>,
}

/// Connects `address` with the password typed, else the one kept (an SSH host's under its
/// alias, else gvfs's); saves it when asked.
fn connect(
    address: &Address,
    typed: Option<String>,
    accepted: Option<String>,
    keep: &Keep,
) -> Result<Mounted, remote::Error> {
    let ssh = keep.ssh.as_ref().filter(|_| address.protocol.is_ssh());
    let password = typed
        .clone()
        .or_else(|| ssh.and_then(|places| crate::ssh_hosts::secret(places, address)))
        .or_else(|| crate::keyring::find_password(address));
    let answers = Answers {
        password: password.clone(),
        accepted,
    };
    let mounted = remote::mount(address, &answers)?;
    if !keep.save {
        return Ok(mounted);
    }
    if let Some(places) = ssh {
        if let Err(error) = crate::ssh_hosts::save(places, address, typed.as_deref()) {
            tracing::warn!(%error, "the SSH host is not saved");
        }
    } else if let Some(file) = &keep.file {
        if let Err(error) = crate::saved_servers::save(file, address) {
            tracing::warn!(%error, "the server is not saved");
        }
        if let Some(password) = &typed
            && !crate::keyring::keep_password(address, password)
        {
            tracing::info!("the password is not kept: no keyring, or a locked one");
        }
    }
    Ok(mounted)
}
