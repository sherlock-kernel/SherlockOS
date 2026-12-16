//! Servers reached by address (lot E-33): the sheet « Se connecter à un serveur… » (Ctrl+K,
//! « Aller »), the connections made, their place in the sidebar's « Serveurs » and on its page
//! (lot E-38), and their disconnection. The work is in `crate::remote` and runs off the
//! interface thread; the servers saved go to the desktop's vault (`crate::hosts`), their
//! passwords to the keyring.

use std::path::PathBuf;

use iced::Task;
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::widget::operation;
use sherlock_ui::motion::Fade;
use sherlock_ui::texts::evidence as texts;

use super::{App, Location, Message, Notice};
use crate::hosts::{Places, SavedHost};
use crate::remote::{self, Address, Answers, Mounted, Protocol, Question};

/// The id of the search field of the « Serveurs » page, and of its scrolled cards.
pub const PAGE_SEARCH: &str = "servers-search";
pub const PAGE_CARDS: &str = "servers-cards";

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
    /// The servers saved in the desktop's vault, read again (lots E-35, E-38).
    Hosts(Vec<SavedHost>),
    /// « Tous les serveurs »: the page of the servers in place of the files (lot E-38).
    ShowPage,
    /// Its search field, and Enter there.
    Query(String),
    OpenChosen,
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
    /// Items of a server to delete for good, once the user says so (lot E-34).
    pub confirm_delete: Option<Vec<PathBuf>>,
    /// The servers saved in the desktop's vault, shared with Inquiry, every protocol (E-38).
    pub hosts: Vec<SavedHost>,
    /// Where the vault is, if there is a configuration folder.
    pub places: Option<Places>,
    /// The « Serveurs » page, when it is shown in place of the files (lot E-38).
    pub page: Option<ServersPage>,
    /// A server opened from the page: its folder comes with the local pane beside (lot E-39).
    pub two_panes: bool,
    /// The saved server whose menu is open, its sheet « Modifier… », and the one to remove
    /// once the user says so (lot E-43).
    pub menu: Option<String>,
    pub editing: Option<super::HostSheet>,
    pub confirm_remove: Option<SavedHost>,
    /// The bookmark whose menu is open (its server's alias, its path), and the one renamed in
    /// the sidebar with its name as typed.
    pub mark_menu: Option<(String, String)>,
    pub renaming_mark: Option<(String, String, String)>,
}

/// The « Serveurs » page: what is searched, and the card the keyboard chose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServersPage {
    pub query: String,
    pub chosen: Option<usize>,
}

/// Where a server is on the page: the favourites, a group, the others.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Favourites,
    Group(String),
    Others,
}

/// A server of the sidebar's « Serveurs »: saved, connected, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerRow {
    /// What a click connects to.
    pub address: Address,
    /// What it is called: an SSH host's name, else its address.
    pub name: String,
    pub saved: bool,
    /// Its alias in the vault, when it is saved (lot E-43).
    pub alias: Option<String>,
    /// Its connection, when it is connected.
    pub connected: Option<Connected>,
    /// The machine, as shown under its name (`ada@nas.local`).
    pub target: Address,
    /// Its group in the vault, and whether it is a favourite.
    pub group: Option<String>,
    pub favourite: bool,
    /// Its bookmarks: each name, and the address a click connects to (lot E-41).
    pub bookmarks: Vec<(String, Address)>,
}

impl ServerRow {
    pub fn section(&self) -> Section {
        match (&self.group, self.favourite) {
            (_, true) => Section::Favourites,
            (Some(group), false) => Section::Group(group.clone()),
            (None, false) => Section::Others,
        }
    }

    /// Whether each word of `query` (lower case) is in its name, machine, protocol or group.
    fn matches(&self, query: &str) -> bool {
        let haystack = format!(
            "{} {} {} {}",
            self.name,
            self.target.display(),
            self.target.protocol.label(),
            self.group.as_deref().unwrap_or_default()
        )
        .to_lowercase();
        query.split_whitespace().all(|w| haystack.contains(w))
    }
}

impl Servers {
    /// The rows of « Serveurs »: the servers saved, favourites and the most recent first, each
    /// with its state, then the servers connected that are none of those.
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
        for host in &self.hosts {
            rows.push(ServerRow {
                address: host.address.clone(),
                name: host.name.clone(),
                saved: true,
                alias: Some(host.alias.clone()),
                connected: find(&|a| host.is(a)),
                target: host.target.clone(),
                group: host.group.clone(),
                favourite: host.favourite,
                bookmarks: host
                    .bookmarks
                    .iter()
                    .map(|b| (b.name.clone(), host.at(b)))
                    .collect(),
            });
        }
        for (connected, taken) in self.connected.iter().zip(taken) {
            if !taken {
                rows.push(ServerRow {
                    address: connected.address.clone(),
                    name: connected.address.display(),
                    saved: false,
                    alias: None,
                    connected: Some(connected.clone()),
                    target: connected.address.clone(),
                    group: None,
                    favourite: false,
                    bookmarks: Vec::new(),
                });
            }
        }
        rows
    }

    /// The cards of the page: those its search finds, the favourites first, then each group
    /// by name, the others last; in each, the order of `rows`.
    pub fn page_rows(&self) -> Vec<ServerRow> {
        let query = self
            .page
            .as_ref()
            .map(|p| p.query.to_lowercase())
            .unwrap_or_default();
        let mut rows: Vec<ServerRow> = self
            .rows()
            .into_iter()
            .filter(|r| r.matches(&query))
            .collect();
        rows.sort_by_cached_key(|r| match r.section() {
            Section::Group(group) => Section::Group(group.to_lowercase()),
            other => other,
        });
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
            ServerMessage::Go(address) => {
                // Opened from the page, it comes with the local pane beside (lot E-39).
                self.remote.two_panes = self.remote.page.is_some();
                return self.connect_address(address);
            }
            ServerMessage::Disconnect(address) => return self.disconnect(&address),
            ServerMessage::Forget => return self.forget_server(),
            ServerMessage::Mounts(mounts) => {
                self.remote.connected = mounts
                    .into_iter()
                    .map(|(address, root)| Connected { address, root })
                    .collect();
            }
            ServerMessage::Hosts(hosts) => self.remote.hosts = hosts,
            ServerMessage::ShowPage => return self.show_servers_page(),
            ServerMessage::OpenChosen => return self.open_chosen(),
            ServerMessage::Query(query) => {
                if let Some(page) = &mut self.remote.page {
                    page.query = query;
                    page.chosen = None;
                }
            }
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
                // An SSH host is edited and removed in Inquiry, with its keys and jump hosts.
                saved: self
                    .remote
                    .hosts
                    .iter()
                    .any(|h| h.is(address) && !h.address.protocol.is_ssh()),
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
        // A saved SSH host is reached by its alias, its connection named after its machine:
        // the same server (lot E-41), never mounted twice.
        let saved = self.remote.hosts.iter().find(|h| h.is(&address));
        if let Some(connected) =
            self.remote.connected.iter().find(|c| {
                c.address.same_server(&address) || saved.is_some_and(|h| h.is(&c.address))
            })
        {
            let folder = remote::folder_below(&address, &connected.root);
            return self.show_server_folder(folder);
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
        // In the vault's history, as Inquiry notes its own (lot E-43); a question is no
        // outcome yet.
        let failed = match &result {
            Ok(_) => Some(false),
            Err(remote::Error::Question(_)) => None,
            Err(_) => Some(true),
        };
        let noted = failed.map_or_else(Task::none, |failed| self.note_visit(&address, failed));
        let shown = self.server_outcome(address, result);
        Task::batch([noted, shown])
    }

    /// The vault's history notes the connection to `address`, if it is a saved server's, then
    /// the hosts are read again (their last connection).
    fn note_visit(&self, address: &Address, failed: bool) -> Task<Message> {
        let Some(places) = self.remote.places.clone() else {
            return Task::none();
        };
        let address = address.clone();
        Task::perform(
            async move {
                if let Err(error) = crate::hosts::record(&places, &address, failed) {
                    tracing::warn!(%error, "the connection is not noted");
                }
                crate::hosts::read(&places)
            },
            |hosts| Message::Server(ServerMessage::Hosts(hosts)),
        )
    }

    fn server_outcome(
        &mut self,
        address: Address,
        result: Result<Mounted, remote::Error>,
    ) -> Task<Message> {
        match result {
            Ok(mounted) => {
                self.notice = None;
                // Saved: in « Serveurs » from now on (lots E-35, E-38), read again from the
                // vault it was saved in.
                let mut reread = Task::none();
                if self.remote.sheet.as_ref().is_some_and(|s| s.save)
                    && let Some(places) = self.remote.places.clone()
                {
                    reread = Task::perform(async move { crate::hosts::read(&places) }, |hosts| {
                        Message::Server(ServerMessage::Hosts(hosts))
                    });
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
                Task::batch([reread, self.show_server_folder(mounted.folder)])
            }
            Err(error) => {
                self.notice = None;
                self.remote.two_panes = false;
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
            places: self.remote.places.clone(),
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

    /// Forgets the saved server of the sheet: out of the vault (Inquiry's list too), its
    /// password out of the keyring.
    fn forget_server(&mut self) -> Task<Message> {
        let Some(address) = self
            .remote
            .sheet
            .take()
            .and_then(|sheet| sheet.to_address().ok())
        else {
            return Task::none();
        };
        self.remote.hosts.retain(|h| !h.is(&address));
        // Without a configuration folder (the tests), nothing was kept anywhere.
        let Some(places) = self.remote.places.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                match crate::hosts::remove(&places, &address) {
                    Ok(removed) => crate::hosts::forget_secrets(&address, removed.as_ref()),
                    Err(error) => tracing::warn!(%error, "the server is not forgotten"),
                }
                crate::hosts::read(&places)
            },
            |hosts| Message::Server(ServerMessage::Hosts(hosts)),
        )
    }

    /// The vault read at start, off the window's thread, once Evidence's old file of servers
    /// is folded into it (lot E-38).
    pub(super) fn read_hosts(&self) -> Task<Message> {
        let (Some(places), Some(dirs)) = (self.remote.places.clone(), self.config.xdg.as_ref())
        else {
            return Task::none();
        };
        let old = crate::saved_servers::path(&dirs.config_home);
        Task::perform(
            async move {
                match crate::saved_servers::fold(&old, &places) {
                    Ok(0) => {}
                    Ok(added) => tracing::info!(added, "the saved servers are in the vault"),
                    Err(error) => tracing::warn!(%error, "the saved servers are not folded"),
                }
                crate::hosts::read(&places)
            },
            |hosts| Message::Server(ServerMessage::Hosts(hosts)),
        )
    }

    /// The « Serveurs » page in place of the files, its search emptied and focused.
    pub(super) fn show_servers_page(&mut self) -> Task<Message> {
        self.menu = None;
        self.clear_selection();
        self.remote.page = Some(ServersPage::default());
        operation::focus(PAGE_SEARCH)
    }

    /// Enter on the page: the card chosen, else the first the search finds, connected first
    /// if needed, and its folder shown.
    pub(super) fn open_chosen(&mut self) -> Task<Message> {
        let chosen = self
            .remote
            .page
            .as_ref()
            .and_then(|p| p.chosen)
            .unwrap_or(0);
        match self.remote.page_rows().into_iter().nth(chosen) {
            Some(row) => {
                self.remote.two_panes = true;
                self.connect_address(row.address)
            }
            None => Task::none(),
        }
    }

    /// Cards on a line of the page, at the window's width.
    pub(crate) fn servers_columns(&self) -> usize {
        use sherlock_ui::evidence::{SERVER_CARD_GAP, SERVER_CARD_WIDTH, SERVERS_PADDING};
        let room = self.size.width - self.panes().sidebar_width() - 2.0 * SERVERS_PADDING;
        (((room + SERVER_CARD_GAP) / (SERVER_CARD_WIDTH + SERVER_CARD_GAP)).floor() as usize).max(1)
    }

    /// The keyboard on the page: the arrows go from card to card (up and down a line), Enter
    /// opens the one chosen, Escape leaves the page. None for the keys it leaves to the window
    /// (Ctrl's shortcuts).
    pub(super) fn servers_page_key(
        &mut self,
        key: &Key,
        modifiers: Modifiers,
    ) -> Option<Task<Message>> {
        let rows = self.remote.page_rows();
        let places = card_places(&rows, self.servers_columns());
        let page = self.remote.page.as_mut()?;
        let last = places.len().checked_sub(1);
        let step = |by: isize| -> Option<usize> {
            let last = last?;
            Some(match page.chosen {
                None => 0,
                Some(at) => at.saturating_add_signed(by).min(last),
            })
        };
        // Up and down: the card of the line above or below, in the same column or the last
        // of a shorter line.
        let line = |below: bool| -> Option<Option<usize>> {
            let (line, column) = *places.get(page.chosen?)?;
            let to = if below {
                line + 1
            } else {
                line.checked_sub(1)?
            };
            let cards: Vec<usize> = (0..places.len()).filter(|&i| places[i].0 == to).collect();
            Some(Some(
                cards
                    .get(column)
                    .or(cards.last())
                    .copied()
                    .unwrap_or(page.chosen?),
            ))
        };
        let to = match key {
            Key::Named(Named::Escape) => {
                self.remote.page = None;
                return Some(Task::none());
            }
            Key::Named(Named::Enter) => return Some(self.open_chosen()),
            // The saved server chosen: changed, or removed after the question (lot E-43).
            Key::Named(Named::F2 | Named::Delete) => {
                let alias = page.chosen.and_then(|i| rows.get(i)?.alias.clone());
                let Some(alias) = alias else {
                    return Some(Task::none());
                };
                let message = match key {
                    Key::Named(Named::F2) => super::HostMessage::Edit(alias),
                    _ => super::HostMessage::AskRemove(alias),
                };
                return Some(self.host_message(message));
            }
            Key::Named(Named::ArrowRight) => step(1),
            Key::Named(Named::ArrowLeft) => step(-1),
            Key::Named(Named::ArrowDown) => line(true).unwrap_or_else(|| step(0)),
            Key::Named(Named::ArrowUp) => match line(false) {
                Some(to) => to,
                // From the first line, up goes back to the search.
                None => {
                    page.chosen = None;
                    return Some(operation::focus(PAGE_SEARCH));
                }
            },
            Key::Named(Named::Home) => last.map(|_| 0),
            Key::Named(Named::End) => last,
            Key::Named(Named::Tab) => return None,
            _ if modifiers.command() => return None,
            _ => return Some(Task::none()),
        };
        page.chosen = to;
        // The card chosen in sight: the cards scrolled in proportion.
        let share = match (to, last) {
            (Some(at), Some(last)) if last > 0 => at as f32 / last as f32,
            _ => 0.0,
        };
        Some(Task::batch([
            iced::advanced::widget::operate(iced::advanced::widget::operation::focusable::unfocus()),
            operation::snap_to(
                PAGE_CARDS,
                iced::widget::scrollable::RelativeOffset { x: 0.0, y: share },
            ),
        ]))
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

/// The line and the column of each card of the page, `columns` a line: a section starts a
/// line of its own, as the page draws them.
pub fn card_places(rows: &[ServerRow], columns: usize) -> Vec<(usize, usize)> {
    let mut places = Vec::with_capacity(rows.len());
    let (mut line, mut column) = (0, 0);
    for (i, row) in rows.iter().enumerate() {
        let new_section = i > 0 && rows[i - 1].section() != row.section();
        if i > 0 && (new_section || column == columns) {
            line += 1;
            column = 0;
        }
        places.push((line, column));
        column += 1;
    }
    places
}

/// Where a connection's server is kept: the desktop's vault, whatever its protocol, the
/// passwords in the keyring.
#[derive(Debug, Clone, Default)]
struct Keep {
    /// Whether the server is to be saved; otherwise only the passwords kept are read.
    save: bool,
    places: Option<Places>,
}

/// Connects `address` with the password typed, else the one kept (an SSH host's under its
/// alias, else gvfs's); saves it when asked.
fn connect(
    address: &Address,
    typed: Option<String>,
    accepted: Option<String>,
    keep: &Keep,
) -> Result<Mounted, remote::Error> {
    let ssh = keep.places.as_ref().filter(|_| address.protocol.is_ssh());
    let password = typed
        .clone()
        .or_else(|| ssh.and_then(|places| crate::hosts::secret(places, address)))
        .or_else(|| crate::keyring::find_password(address));
    let answers = Answers {
        password: password.clone(),
        accepted,
    };
    let mounted = remote::mount(address, &answers)?;
    if !keep.save {
        return Ok(mounted);
    }
    if let Some(places) = &keep.places
        && let Err(error) = crate::hosts::save(places, address, typed.as_deref())
    {
        tracing::warn!(%error, "the server is not saved");
    }
    Ok(mounted)
}
