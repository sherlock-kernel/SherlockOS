//! « Serveurs », Inquiry's home of remote machines (lot T-17), as Termius's vault: a tab of its
//! own, opened from the title bar's button, the new tab's menu, the palette or Ctrl + Shift + H.
//! The hosts by group, searched by name, address, tag or group, each on a card with its system,
//! its colour, its tags, whether it answers and its last connection; a click connects. The
//! connections' history beside them. The hosts are `remote_hosts`'s, shared with Evidence.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use iced::Task;
use remote_hosts::Host;
use remote_hosts::probe::{self, Reach};

use crate::app::{App, Message};
use crate::hosts::HostMsg;

pub mod text {
    use sherlock_ui::i18n::Tr;

    pub const TITLE: Tr = Tr("terminal-servers");
    pub const HOSTS: Tr = Tr("terminal-servers-hosts");
    pub const HISTORY: Tr = Tr("terminal-servers-history");
    pub const SEARCH: Tr = Tr("terminal-servers-search");
    pub use crate::hosts::text::{IMPORT, NEW};
    pub const EMPTY_TITLE: Tr = Tr("terminal-servers-empty-title");
    pub const EMPTY_LINE: Tr = Tr("terminal-servers-empty-line");
    pub const FAVOURITES: Tr = Tr("terminal-servers-favourites");
    pub const UNGROUPED: Tr = Tr("terminal-servers-ungrouped");
    pub const UP: Tr = Tr("terminal-servers-up");
    pub const DOWN: Tr = Tr("terminal-servers-down");
    pub const CHECKING: Tr = Tr("terminal-servers-checking");
    pub const NEVER: Tr = Tr("terminal-servers-never");
    pub const EDIT: Tr = Tr("terminal-servers-edit");
    pub const HISTORY_EMPTY: Tr = Tr("terminal-servers-history-empty");
    pub const FAILED: Tr = Tr("terminal-servers-failed");
    pub const NOW: Tr = Tr("terminal-servers-now");
    pub const YESTERDAY: Tr = Tr("terminal-servers-yesterday");
    pub const NEW_TAB: Tr = Tr("terminal-servers-new-tab");
    pub const MORE: Tr = Tr("terminal-servers-more");
    pub const HINT_MOVE: Tr = Tr("terminal-servers-hint-move");
    pub const HINT_CONNECT: Tr = Tr("terminal-servers-hint-connect");
    pub const HINT_BACK: Tr = Tr("terminal-servers-hint-back");
}

/// The sections of the home's sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Hosts,
    /// The identities and the keys of `~/.ssh` (lot T-18).
    Keys,
    /// The servers' keys of `known_hosts` (lot T-18).
    Known,
    /// Every host's port forwards (lot T-19).
    Forwards,
    /// The snippets (lot T-20).
    Snippets,
    History,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::Hosts,
        Self::Keys,
        Self::Known,
        Self::Forwards,
        Self::Snippets,
        Self::History,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hosts => text::HOSTS.get(),
            Self::Keys => crate::keys::text::KEYS.get(),
            Self::Known => crate::keys::text::KNOWN.get(),
            Self::Forwards => crate::forwards::text::TITLE.get(),
            Self::Snippets => crate::snippets::text::TITLE.get(),
            Self::History => text::HISTORY.get(),
        }
    }

    /// Its page reads `~/.ssh`.
    fn reads_ssh(self) -> bool {
        matches!(self, Self::Keys | Self::Known)
    }
}

/// Whether a host answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Checking,
    Reached(Reach),
}

/// What the home asks.
#[derive(Debug, Clone)]
pub enum HomeMsg {
    /// Opens the home's tab, or shows it.
    Open,
    Show,
    Close,
    Section(Section),
    Query(String),
    /// The arrows: a card to the side (±1) or a row away (±2).
    Move(i32),
    /// Escape: back to the terminal's tab.
    Hide,
    /// Enter: connects to the card chosen.
    Submit,
    Connect(String),
    Edit(String),
    New,
    Import,
    Reached(String, Reach),
    /// The new tab's menu, opened under the pointer of the tab bar.
    NewTabMenu,
    CloseNewTabMenu,
    /// Where the pointer is along the tab bar, for that menu.
    TabBarPointer(f32),
    /// The pages of keys and known hosts (lot T-18).
    Keys(crate::keys::KeysMsg),
    /// Opens a host's rule alone, in a tunnel's tab (lot T-19).
    Tunnel(String, usize),
    /// The page of snippets and their form (lot T-20).
    Snippet(crate::snippets::SnippetMsg),
}

/// The id of the search field, focused when the home shows.
pub const SEARCH_FIELD: &str = "servers-search";
/// How long a host's answer is trusted before it is asked again.
const FRESH: Duration = Duration::from_secs(30);
/// How long a host may take to answer.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
/// Recent hosts in the new tab's menu.
pub const MENU_RECENT: usize = 5;

/// The home's state.
#[derive(Debug, Default)]
pub struct Home {
    /// Its tab is there.
    pub open: bool,
    /// Its tab is the one shown.
    pub shown: bool,
    pub section: Section,
    pub query: String,
    /// The card chosen with the keyboard, among those shown.
    pub chosen: usize,
    pub status: HashMap<String, Status>,
    probed: Option<Instant>,
    /// The new tab's menu, at that x along the tab bar.
    pub menu: Option<f32>,
    pub pointer: f32,
    pub keys: crate::keys::Keys,
    /// A snippet's form (lot T-20).
    pub snippet: Option<crate::snippets::SnippetEditor>,
}

impl Home {
    /// The hosts shown, in the order of the cards: favourites first, then by group, each by
    /// recent use then name; only those matching the search.
    pub fn shown_hosts<'a>(&self, hosts: &'a [Host]) -> Vec<&'a Host> {
        let mut out: Vec<&Host> = hosts
            .iter()
            .filter(|h| h.protocol.has_shell())
            .filter(|h| self.query.trim().is_empty() || h.matches(&self.query))
            .collect();
        out.sort_by(|a, b| {
            b.favourite
                .cmp(&a.favourite)
                .then_with(|| group_key(a).cmp(&group_key(b)))
                .then(b.last_used.cmp(&a.last_used))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        out
    }
}

/// The group a card goes under: favourites apart, then the groups by name, those without last.
pub fn group_key(host: &Host) -> (bool, String) {
    match &host.group {
        Some(group) => (false, group.to_lowercase()),
        None => (true, String::new()),
    }
}

/// When something happened, said shortly: « à l'instant », « il y a 5 min », « hier »…
pub fn ago(then: u64, now: u64) -> String {
    let seconds = now.saturating_sub(then);
    match seconds {
        0..60 => text::NOW.get().to_owned(),
        60..3600 => sherlock_ui::t!("terminal-servers-minutes", count = seconds / 60),
        3600..86_400 => sherlock_ui::t!("terminal-servers-hours", count = seconds / 3600),
        86_400..172_800 => text::YESTERDAY.get().to_owned(),
        _ => sherlock_ui::t!("terminal-servers-days", count = seconds / 86_400),
    }
}

impl App {
    pub fn home_update(&mut self, message: HomeMsg) -> Task<Message> {
        match message {
            HomeMsg::Open => {
                self.hosts.ensure_loaded();
                self.palette = None;
                self.menu = None;
                self.home.menu = None;
                self.home.open = true;
                self.home.shown = true;
                return Task::batch([self.probe_hosts(), focus_search(), self.scan_if_read()]);
            }
            HomeMsg::Show => {
                self.home.shown = true;
                return Task::batch([self.probe_hosts(), focus_search(), self.scan_if_read()]);
            }
            HomeMsg::Hide if !self.tabs.is_empty() => {
                self.home.shown = false;
                self.after_focus_change();
            }
            HomeMsg::Hide => {}
            HomeMsg::Close => {
                self.home.open = false;
                self.home.shown = false;
                if self.tabs.is_empty() {
                    return self.close_window();
                }
                self.after_focus_change();
            }
            HomeMsg::Section(section) => {
                self.home.section = section;
                return self.scan_if_read();
            }
            HomeMsg::Keys(message) => return self.keys_update(message),
            HomeMsg::Snippet(message) => return self.snippets_update(message),
            HomeMsg::Tunnel(alias, index) => {
                return self.hosts_update(HostMsg::Tunnel(alias, index));
            }
            // The arrows and Enter choose among the hosts' cards only.
            HomeMsg::Move(_) | HomeMsg::Submit if self.home.section != Section::Hosts => {}
            HomeMsg::Query(query) => {
                self.home.query = query;
                self.home.chosen = 0;
            }
            HomeMsg::Move(by) => {
                let count = self.home.shown_hosts(&self.hosts.store.hosts).len();
                if count > 0 {
                    let step = match by {
                        -1 | 1 => by,
                        _ => by.signum() * self.home_columns() as i32,
                    };
                    let next = self.home.chosen as i32 + step;
                    self.home.chosen = next.clamp(0, count as i32 - 1) as usize;
                }
            }
            HomeMsg::Submit => {
                let alias = self
                    .home
                    .shown_hosts(&self.hosts.store.hosts)
                    .get(self.home.chosen)
                    .map(|h| h.alias.clone());
                if let Some(alias) = alias {
                    return self.home_update(HomeMsg::Connect(alias));
                }
            }
            HomeMsg::Connect(alias) => {
                self.home.menu = None;
                return self.hosts_update(HostMsg::Connect(alias));
            }
            HomeMsg::Edit(alias) => return self.hosts_update(HostMsg::Edit(Some(alias))),
            HomeMsg::New => return self.hosts_update(HostMsg::Edit(None)),
            HomeMsg::Import => return self.hosts_update(HostMsg::Import),
            HomeMsg::Reached(alias, reach) => {
                // A system the banner names, for a host that has none yet: its icon.
                if let Some(os) = reach.os()
                    && let Some(host) = self.hosts.store.hosts.iter_mut().find(|h| h.alias == alias)
                    && host.os.is_none()
                {
                    host.os = Some(os);
                    self.hosts.save_quietly();
                }
                self.home.status.insert(alias, Status::Reached(reach));
            }
            HomeMsg::NewTabMenu => {
                self.hosts.ensure_loaded();
                self.menu = None;
                self.home.menu = Some(self.home.pointer);
            }
            HomeMsg::CloseNewTabMenu => self.home.menu = None,
            HomeMsg::TabBarPointer(x) => self.home.pointer = x,
        }
        Task::none()
    }

    /// `~/.ssh` read again when the page shown lists it.
    fn scan_if_read(&self) -> Task<Message> {
        if self.home.section.reads_ssh() {
            self.scan_ssh()
        } else {
            Task::none()
        }
    }

    /// Asks every SSH host reached directly whether it answers, off the window's thread; not
    /// again within `FRESH`.
    fn probe_hosts(&mut self) -> Task<Message> {
        if self.home.probed.is_some_and(|at| at.elapsed() < FRESH) {
            return Task::none();
        }
        self.home.probed = Some(Instant::now());
        let tasks: Vec<Task<Message>> = self
            .hosts
            .store
            .hosts
            .iter()
            .filter(|h| h.protocol.has_shell())
            .map(|host| {
                self.home
                    .status
                    .entry(host.alias.clone())
                    .or_insert(Status::Checking);
                let host = host.clone();
                let alias = host.alias.clone();
                Task::perform(
                    async move { probe::probe(&host, PROBE_TIMEOUT) },
                    move |reach| Message::Home(HomeMsg::Reached(alias.clone(), reach)),
                )
            })
            .collect();
        Task::batch(tasks)
    }
}

fn focus_search() -> Task<Message> {
    iced::widget::operation::focus(SEARCH_FIELD)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(alias: &str, group: Option<&str>, favourite: bool, last: Option<u64>) -> Host {
        let mut h = Host::new(&format!("{alias}.example.org"));
        h.alias = alias.into();
        h.name = alias.into();
        h.group = group.map(str::to_owned);
        h.favourite = favourite;
        h.last_used = last;
        h
    }

    #[test]
    fn the_cards_come_favourites_first_then_by_group_and_the_search_filters() {
        let mut files = host("files", None, false, None);
        files.protocol = remote_hosts::Protocol::Webdavs;
        let hosts = vec![
            host("vps", None, false, Some(5)),
            host("prod", Some("Travail"), false, Some(1)),
            host("nas", Some("Maison"), false, None),
            host("pi", Some("Maison"), true, None),
            files,
        ];
        let mut home = Home::default();
        let order: Vec<&str> = home
            .shown_hosts(&hosts)
            .iter()
            .map(|h| h.alias.as_str())
            .collect();
        // Evidence's WebDAV server has no shell: not a card here.
        assert_eq!(order, ["pi", "nas", "prod", "vps"]);
        home.query = "travail".into();
        let found: Vec<&str> = home
            .shown_hosts(&hosts)
            .iter()
            .map(|h| h.alias.as_str())
            .collect();
        assert_eq!(found, ["prod"]);
    }

    #[test]
    fn times_are_said_shortly() {
        assert_eq!(ago(100, 110), text::NOW.get());
        assert!(ago(0, 300).contains('5'));
        assert_eq!(ago(0, 90_000), text::YESTERDAY.get());
    }
}
