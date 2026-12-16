//! A saved server changed, starred and removed from Evidence (lot E-43), in the desktop's
//! vault Inquiry reads too: « Modifier… » opens a sheet with its name, group, favourite, its
//! machine, port and user for an SSH host saved here, and its bookmarks' names; the star of
//! its card and its menu make it a favourite; « Supprimer… » asks first.

use iced::Task;
use iced::widget::operation;
use sherlock_ui::texts::evidence as texts;

use super::{App, Command, MenuItem, Message, Notice};
use crate::hosts::{Change, Refused, SavedHost};
use remote_hosts::Bookmark;
use remote_hosts::store::Invalid;

/// The sheet's first field, focused when it opens.
pub const HOST_NAME_FIELD: &str = "host-name";
/// A bookmark's name, renamed in the sidebar.
pub const BOOKMARK_FIELD: &str = "bookmark-name";

/// A field of the sheet; a bookmark's by its place in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostField {
    Name,
    Group,
    Machine,
    Port,
    User,
    Bookmark(usize),
}

#[derive(Debug, Clone)]
pub enum HostMessage {
    /// A right click on a saved server, in the sidebar or on the page: its menu.
    Menu(String),
    /// « Modifier… »: the sheet of the host of that alias.
    Edit(String),
    Input(HostField, String),
    Favourite(bool),
    Save,
    Cancel,
    /// The star of a card, or the menu's entry: a favourite or not.
    Star(String, bool),
    /// « Supprimer… »: the question; then its answer.
    AskRemove(String),
    RemoveConfirm,
    RemoveCancel,
    /// A right click on a bookmark of the sidebar: its server's alias and its path.
    MarkMenu(String, String),
    /// Its name typed in the sidebar, then Enter (Escape gives up).
    MarkInput(String),
    MarkSubmit,
    /// The vault written: the hosts read again, or why it was not.
    Written(Result<Vec<SavedHost>, String>),
}

/// The sheet « Modifier… » of a saved server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostSheet {
    pub alias: String,
    /// Its name when the sheet opened, in the title.
    pub title: String,
    pub name: String,
    pub group: String,
    pub favourite: bool,
    pub machine: String,
    pub port: String,
    pub user: String,
    /// The machine's fields are shown: an SSH host saved here.
    pub ssh: bool,
    /// Written by hand in `~/.ssh/config`: its machine is the file's.
    pub by_hand: bool,
    /// Its bookmarks: each path on the server and its name.
    pub bookmarks: Vec<Bookmark>,
    pub error: Option<String>,
}

impl HostSheet {
    pub fn of(host: &SavedHost) -> Self {
        let ssh = host.address.protocol.is_ssh();
        let target = &host.target;
        Self {
            alias: host.alias.clone(),
            title: host.name.clone(),
            name: host.name.clone(),
            group: host.group.clone().unwrap_or_default(),
            favourite: host.favourite,
            machine: target.host.clone(),
            port: target.port.map(|p| p.to_string()).unwrap_or_default(),
            user: target.user.clone(),
            ssh,
            by_hand: host.by_hand,
            bookmarks: host.bookmarks.clone(),
            error: None,
        }
    }

    /// What the vault takes of it, or the field to look at.
    pub fn change(&self) -> Result<Change, String> {
        let machine = match self.ssh && !self.by_hand {
            false => None,
            true => {
                let port = match self.port.trim() {
                    "" => None,
                    port => Some(
                        port.parse::<u16>()
                            .ok()
                            .filter(|&p| p > 0)
                            .ok_or_else(|| texts::host_invalid(texts::CONNECT_PORT.get()))?,
                    ),
                };
                let user = Some(self.user.trim().to_owned()).filter(|u| !u.is_empty());
                Some((self.machine.trim().to_owned(), port, user))
            }
        };
        if self.name.trim().is_empty() {
            return Err(texts::host_invalid(texts::HOST_NAME.get()));
        }
        Ok(Change {
            name: self.name.clone(),
            group: Some(self.group.trim().to_owned()).filter(|g| !g.is_empty()),
            favourite: self.favourite,
            machine,
            bookmarks: self.bookmarks.clone(),
        })
    }
}

/// The field a refusal names, in words.
fn refused(why: Refused) -> String {
    let field = match why {
        Refused::Io(error) => {
            tracing::warn!(%error, "the server is not changed");
            return texts::HOST_NOT_SAVED.get().to_owned();
        }
        Refused::Field(Invalid::Hostname) => texts::CONNECT_HOST.get(),
        Refused::Field(Invalid::User) => texts::LOGIN_USER.get(),
        Refused::Field(Invalid::Group) => texts::HOST_GROUP.get(),
        Refused::Field(Invalid::Bookmark) => texts::HOST_BOOKMARKS.get(),
        Refused::Field(_) => texts::HOST_NAME.get(),
    };
    texts::host_invalid(field)
}

impl App {
    pub(super) fn host_message(&mut self, message: HostMessage) -> Task<Message> {
        match message {
            HostMessage::Menu(alias) => {
                self.renaming = None;
                self.remote.menu = Some(alias);
                self.open_menu(self.pointer);
            }
            HostMessage::Edit(alias) => {
                let Some(host) = self.remote.hosts.iter().find(|h| h.alias == alias) else {
                    return Task::none();
                };
                self.menu = None;
                self.remote.editing = Some(HostSheet::of(host));
                return operation::focus(HOST_NAME_FIELD);
            }
            HostMessage::Input(field, value) => {
                if let Some(sheet) = &mut self.remote.editing {
                    sheet.error = None;
                    match field {
                        HostField::Name => sheet.name = value,
                        HostField::Group => sheet.group = value,
                        HostField::Machine => sheet.machine = value,
                        HostField::Port => sheet.port = value,
                        HostField::User => sheet.user = value,
                        HostField::Bookmark(i) => {
                            if let Some(mark) = sheet.bookmarks.get_mut(i) {
                                mark.name = value;
                            }
                        }
                    }
                }
            }
            HostMessage::Favourite(on) => {
                if let Some(sheet) = &mut self.remote.editing {
                    sheet.favourite = on;
                }
            }
            HostMessage::MarkMenu(alias, path) => {
                self.renaming = None;
                self.remote.mark_menu = Some((alias, path));
                self.open_menu(self.pointer);
            }
            HostMessage::MarkInput(text) => {
                if let Some((_, _, name)) = &mut self.remote.renaming_mark {
                    *name = text;
                }
            }
            HostMessage::MarkSubmit => return self.rename_mark(),
            HostMessage::Save => return self.save_host(),
            HostMessage::Cancel => self.remote.editing = None,
            HostMessage::Star(alias, on) => {
                // Shown at once; the vault follows.
                if let Some(host) = self.remote.hosts.iter_mut().find(|h| h.alias == alias) {
                    host.favourite = on;
                }
                return self.write_hosts(move |places| {
                    crate::hosts::star(places, &alias, on).map_err(|error| {
                        tracing::warn!(%error, "the favourite is not kept");
                        texts::HOST_NOT_SAVED.get().to_owned()
                    })
                });
            }
            HostMessage::AskRemove(alias) => {
                self.menu = None;
                self.remote.editing = None;
                self.remote.confirm_remove =
                    self.remote.hosts.iter().find(|h| h.alias == alias).cloned();
            }
            HostMessage::RemoveCancel => self.remote.confirm_remove = None,
            HostMessage::RemoveConfirm => return self.remove_host(),
            // Written: the sheet's work is done.
            HostMessage::Written(Ok(hosts)) => {
                self.remote.hosts = hosts;
                self.remote.editing = None;
            }
            HostMessage::Written(Err(text)) => {
                match &mut self.remote.editing {
                    Some(sheet) => sheet.error = Some(text),
                    None => self.notice = Some(Notice { text, error: true }),
                }
                return self.reread_hosts();
            }
        }
        Task::none()
    }

    /// The menu of a saved server: « Ouvrir », « Modifier… », its star, « Supprimer… ».
    pub(super) fn host_menu_items(&self) -> Option<Vec<MenuItem>> {
        let alias = self.remote.menu.as_ref()?;
        let host = self.remote.hosts.iter().find(|h| &h.alias == alias)?;
        let star = match host.favourite {
            true => texts::REMOVE_FAVOURITE.get(),
            false => texts::ADD_FAVOURITE.get(),
        };
        Some(vec![
            MenuItem::action(texts::OPEN.get(), None, Command::HostOpen),
            MenuItem::action(
                texts::HOST_EDIT.get(),
                Some(texts::KEY_RENAME.get()),
                Command::HostEdit,
            ),
            MenuItem::action(star, None, Command::HostStar),
            MenuItem::Separator,
            MenuItem::Action {
                label: texts::HOST_REMOVE.get(),
                keys: Some(texts::KEY_TRASH.get()),
                command: Command::HostRemove,
                danger: true,
                checked: false,
            },
        ])
    }

    /// The menu of a bookmark: « Renommer », « Retirer des signets ».
    pub(super) fn mark_menu_items(&self) -> Option<Vec<MenuItem>> {
        self.remote.mark_menu.as_ref()?;
        Some(vec![
            MenuItem::action(
                texts::RENAME.get(),
                Some(texts::KEY_RENAME.get()),
                Command::MarkRename,
            ),
            MenuItem::action(texts::REMOVE_BOOKMARK.get(), None, Command::MarkRemove),
        ])
    }

    /// An entry of that menu, on its bookmark.
    pub(super) fn mark_command(&mut self, command: Command) -> Task<Message> {
        let Some((alias, path)) = self.remote.mark_menu.take() else {
            return Task::none();
        };
        let Some(host) = self.remote.hosts.iter().find(|h| h.alias == alias) else {
            return Task::none();
        };
        let Some(mark) = host
            .bookmarks
            .iter()
            .find(|b| crate::remote::clean_path(&b.path) == path)
            .cloned()
        else {
            return Task::none();
        };
        if command == Command::MarkRename {
            self.remote.renaming_mark = Some((alias, path, mark.name));
            return Task::batch([
                operation::focus(BOOKMARK_FIELD),
                operation::select_all(BOOKMARK_FIELD),
            ]);
        }
        let address = host.address.clone();
        self.write_hosts(move |places| {
            crate::hosts::bookmark(places, &address, mark, false)
                .map(|_| ())
                .map_err(|error| {
                    tracing::warn!(%error, "the bookmark is not removed");
                    texts::HOST_NOT_SAVED.get().to_owned()
                })
        })
    }

    /// Enter in a bookmark's field: its new name in the vault; empty, nothing changes.
    fn rename_mark(&mut self) -> Task<Message> {
        let Some((alias, path, name)) = self.remote.renaming_mark.take() else {
            return Task::none();
        };
        if name.trim().is_empty() {
            return Task::none();
        }
        // Shown at once; the vault follows.
        if let Some(host) = self.remote.hosts.iter_mut().find(|h| h.alias == alias)
            && let Some(mark) = host
                .bookmarks
                .iter_mut()
                .find(|b| crate::remote::clean_path(&b.path) == path)
        {
            mark.name = name.trim().to_owned();
        }
        self.write_hosts(move |places| {
            crate::hosts::rename_bookmark(places, &alias, &path, &name).map_err(refused)
        })
    }

    /// An entry of that menu, on its server.
    pub(super) fn host_command(&mut self, command: Command) -> Task<Message> {
        let Some(alias) = self.remote.menu.take() else {
            return Task::none();
        };
        let Some(host) = self.remote.hosts.iter().find(|h| h.alias == alias) else {
            return Task::none();
        };
        let message = match command {
            Command::HostOpen => {
                return self.update(Message::Server(super::ServerMessage::Go(
                    host.address.clone(),
                )));
            }
            Command::HostEdit => HostMessage::Edit(alias),
            Command::HostStar => HostMessage::Star(alias, !host.favourite),
            _ => HostMessage::AskRemove(alias),
        };
        self.host_message(message)
    }

    /// « Enregistrer »: the sheet's change in the vault, then the hosts read again.
    fn save_host(&mut self) -> Task<Message> {
        let Some(sheet) = &mut self.remote.editing else {
            return Task::none();
        };
        let change = match sheet.change() {
            Ok(change) => change,
            Err(error) => {
                sheet.error = Some(error);
                return Task::none();
            }
        };
        let alias = sheet.alias.clone();
        // Without a configuration folder (the tests), the list alone changes.
        let Some(places) = self.remote.places.clone() else {
            self.remote.editing = None;
            if let Some(host) = self.remote.hosts.iter_mut().find(|h| h.alias == alias) {
                host.name = change.name.trim().to_owned();
                host.group = change.group;
                host.favourite = change.favourite;
                host.bookmarks = change.bookmarks;
            }
            return Task::none();
        };
        Task::perform(
            async move {
                crate::hosts::edit(&places, &alias, change).map_err(refused)?;
                Ok(crate::hosts::read(&places))
            },
            |written| Message::Host(HostMessage::Written(written)),
        )
    }

    /// « Supprimer » in the question: out of the vault and OpenSSH's file, its secrets out of
    /// the keyring.
    fn remove_host(&mut self) -> Task<Message> {
        let Some(host) = self.remote.confirm_remove.take() else {
            return Task::none();
        };
        self.remote.hosts.retain(|h| h.alias != host.alias);
        self.write_hosts(move |places| {
            let removed = crate::hosts::remove(places, &host.address).map_err(|error| {
                tracing::warn!(%error, "the server is not removed");
                texts::HOST_NOT_SAVED.get().to_owned()
            })?;
            crate::hosts::forget_secrets(&host.address, removed.as_ref());
            Ok(())
        })
    }

    /// Runs `write` on the vault off the window's thread, then reads the hosts again.
    fn write_hosts(
        &self,
        write: impl FnOnce(&crate::hosts::Places) -> Result<(), String> + Send + 'static,
    ) -> Task<Message> {
        let Some(places) = self.remote.places.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                write(&places)?;
                Ok(crate::hosts::read(&places))
            },
            |written| Message::Host(HostMessage::Written(written)),
        )
    }

    /// The hosts as the vault has them, after a change refused.
    fn reread_hosts(&self) -> Task<Message> {
        let Some(places) = self.remote.places.clone() else {
            return Task::none();
        };
        Task::perform(async move { crate::hosts::read(&places) }, |hosts| {
            Message::Server(super::ServerMessage::Hosts(hosts))
        })
    }
}
