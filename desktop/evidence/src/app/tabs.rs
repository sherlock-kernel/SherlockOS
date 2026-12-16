//! Tabs (lot D-27b), as in the Finder: each tab keeps its folder, its history, its selection
//! and its search. One listing is live, the active tab's; switching saves it and reads the other
//! tab's folder again, off the interface thread like any navigation.
//!
//! Lot E-37 makes them found and complete, as the Finder's and Nautilus's: their entries in the
//! menus of the bar, a tab's right-click menu (close, close the others, duplicate, move to a new
//! window), « Ouvrir dans un nouvel onglet » on a folder and a place of the sidebar, the « + »
//! of the bar, the bar shown even with one tab when asked, and the tabs reopened at launch.

use std::path::PathBuf;

use iced::Task;
use sherlock_ui::motion::Fade;
use sherlock_ui::texts::evidence as texts;

use super::{App, Command, Location, MenuItem, Message, WindowAction};
use crate::listing::Kind;
use crate::session::Saved;

/// Tabs open at most.
pub const MAX_TABS: usize = 24;

/// What a tab keeps while another one is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub location: Location,
    history: Vec<Location>,
    future: Vec<Location>,
    selected: Vec<PathBuf>,
    search: String,
}

impl Tab {
    fn at(location: Location) -> Self {
        Self {
            location,
            history: Vec::new(),
            future: Vec::new(),
            selected: Vec::new(),
            search: String::new(),
        }
    }
}

/// The tabs of the window: the active one is live in `App`, its entry here only a placeholder.
#[derive(Debug, Clone)]
pub struct Tabs {
    pub list: Vec<Tab>,
    pub active: usize,
    /// The tab being dragged, by its place.
    pub dragging: Option<usize>,
    /// The tab bar coming in or going out.
    pub fade: Option<Fade>,
    /// « Afficher la barre d'onglets »: the bar shows with a single tab too (lot E-37).
    pub always: bool,
    /// « Rouvrir les onglets au lancement ».
    pub restore: bool,
    /// The tab whose right-click menu is open.
    pub menu: Option<usize>,
    /// The place of the sidebar whose right-click menu is open.
    pub place_menu: Option<Location>,
    /// Where the tabs are saved for the next launch, and what was saved last.
    pub file: Option<PathBuf>,
    saved: Option<Saved>,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            active: 0,
            dragging: None,
            fade: None,
            always: false,
            // Reopened unless turned off, as the Finder's windows.
            restore: true,
            menu: None,
            place_menu: None,
            file: None,
            saved: None,
        }
    }
}

impl App {
    /// The tabs as shown, the active one with its live location.
    pub(crate) fn tab_list(&self) -> Vec<Location> {
        if self.tabs.list.is_empty() {
            return vec![self.location.clone()];
        }
        self.tabs
            .list
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                if i == self.tabs.active {
                    self.location.clone()
                } else {
                    tab.location.clone()
                }
            })
            .collect()
    }

    /// How far the tab bar is in, from 0 to 1: it shows from two tabs on, or always when
    /// « Afficher la barre d'onglets » is chosen.
    pub(crate) fn tab_bar_level(&self) -> f32 {
        let rest = if self.bar_shown() { 1.0 } else { 0.0 };
        self.tabs
            .fade
            .as_ref()
            .map_or(rest, |f| f.value(self.now()))
    }

    /// The live state, as a tab.
    fn snapshot(&self) -> Tab {
        Tab {
            location: self.location.clone(),
            history: self.history.clone(),
            future: self.future.clone(),
            selected: self.selected_paths(),
            search: self.search.clone(),
        }
    }

    pub(crate) fn bar_shown(&self) -> bool {
        self.tabs.list.len() > 1 || self.tabs.always
    }

    /// How many tabs are open: one when the list is empty.
    pub(crate) fn tab_count(&self) -> usize {
        self.tabs.list.len().max(1)
    }

    fn fade_bar(&mut self, was: bool) {
        let now = self.bar_shown();
        if was != now {
            let from = self.tab_bar_level();
            let to = if now { 1.0 } else { 0.0 };
            self.tabs.fade = Some(Fade::new(from, to, self.now(), sherlock_ui::motion::FADE));
        }
    }

    /// Opens tabs on `locations` after the active one; `show`: the first becomes active.
    pub(super) fn open_tabs(&mut self, locations: Vec<Location>, show: bool) -> Task<Message> {
        let was = self.bar_shown();
        if self.tabs.list.is_empty() {
            self.tabs.list.push(self.snapshot());
        }
        let room = MAX_TABS.saturating_sub(self.tabs.list.len());
        let at = self.tabs.active + 1;
        let new: Vec<Tab> = locations.into_iter().take(room).map(Tab::at).collect();
        if new.is_empty() {
            return Task::none();
        }
        self.tabs.list.splice(at..at, new);
        self.fade_bar(was);
        if show {
            self.switch_tab(at)
        } else {
            Task::none()
        }
    }

    /// Shows tab `index`, the active one saved first.
    pub(super) fn switch_tab(&mut self, index: usize) -> Task<Message> {
        if index >= self.tabs.list.len() || index == self.tabs.active {
            return Task::none();
        }
        let current = self.snapshot();
        if let Some(slot) = self.tabs.list.get_mut(self.tabs.active) {
            *slot = current;
        }
        self.tabs.active = index;
        let tab = self.tabs.list[index].clone();
        self.location = tab.location;
        self.history = tab.history;
        self.future = tab.future;
        let task = self.reset_and_load(&tab.selected);
        self.search = tab.search;
        task
    }

    /// Closes tab `index`; the last one closes the window, as Ctrl+W does in the Finder.
    pub(super) fn close_tab(&mut self, index: usize) -> Task<Message> {
        if self.tabs.list.len() <= 1 {
            return self.update(Message::Window(WindowAction::Close));
        }
        let was = self.bar_shown();
        if index == self.tabs.active {
            // The neighbour on the right, else on the left, takes its place.
            let next = if index + 1 < self.tabs.list.len() {
                index + 1
            } else {
                index - 1
            };
            let task = self.switch_tab(next);
            self.tabs.list.remove(index);
            if self.tabs.active > index {
                self.tabs.active -= 1;
            }
            self.fade_bar(was);
            return task;
        }
        self.tabs.list.remove(index);
        if self.tabs.active > index {
            self.tabs.active -= 1;
        }
        self.fade_bar(was);
        Task::none()
    }

    /// The next or previous tab, around (Ctrl+Tab, Ctrl+Maj+Tab).
    pub(super) fn cycle_tab(&mut self, back: bool) -> Task<Message> {
        let count = self.tabs.list.len();
        if count < 2 {
            return Task::none();
        }
        let next = if back {
            (self.tabs.active + count - 1) % count
        } else {
            (self.tabs.active + 1) % count
        };
        self.switch_tab(next)
    }

    /// A dragged tab over place `to`: it moves there.
    pub(super) fn drag_tab(&mut self, to: usize) {
        let Some(from) = self.tabs.dragging else {
            return;
        };
        if to >= self.tabs.list.len() || to == from {
            return;
        }
        let tab = self.tabs.list.remove(from);
        self.tabs.list.insert(to, tab);
        if self.tabs.active == from {
            self.tabs.active = to;
        } else if from < self.tabs.active && to >= self.tabs.active {
            self.tabs.active -= 1;
        } else if from > self.tabs.active && to <= self.tabs.active {
            self.tabs.active += 1;
        }
        self.tabs.dragging = Some(to);
    }

    /// The tab a tab command is about: the one whose menu is open, else the one shown.
    fn tab_target(&self) -> usize {
        self.tabs
            .menu
            .filter(|i| *i < self.tab_count())
            .unwrap_or(self.tabs.active)
    }

    /// The tab commands, from the menus in the bar, the tab's menu and the keyboard.
    pub(super) fn tab_command(&mut self, command: Command) -> Task<Message> {
        let target = self.tab_target();
        self.tabs.menu = None;
        match command {
            Command::NewTab => {
                let here = self.location.clone();
                self.open_tabs(vec![here], true)
            }
            Command::CloseTab => self.close_tab(target),
            Command::CloseOtherTabs => self.close_other_tabs(target),
            Command::DuplicateTab => self.duplicate_tab(target),
            Command::TabToWindow => self.tab_to_window(target),
            Command::NextTab => self.cycle_tab(false),
            Command::PreviousTab => self.cycle_tab(true),
            Command::ToggleTabBar => {
                let was = self.bar_shown();
                self.tabs.always = !self.tabs.always;
                self.fade_bar(was);
                self.save_settings()
            }
            Command::ToggleRestoreTabs => {
                self.tabs.restore = !self.tabs.restore;
                self.save_settings()
            }
            Command::OpenInNewTab => {
                let targets = self.new_tab_targets();
                self.tabs.place_menu = None;
                self.open_tabs(targets, true)
            }
            _ => Task::none(),
        }
    }

    /// What « Ouvrir dans un nouvel onglet » opens: the place of the sidebar whose menu is
    /// open, a disk or a server mounted, else the folders selected.
    fn new_tab_targets(&self) -> Vec<Location> {
        if let Some(place) = &self.tabs.place_menu {
            return vec![place.clone()];
        }
        if let Some(volume) = self.menu_volume() {
            return volume
                .mount_point
                .iter()
                .map(|point| Location::Folder(point.clone()))
                .collect();
        }
        if let Some(host) = &self.server_menu {
            return self
                .mounted
                .get(host)
                .map(|folder| Location::Folder(folder.clone()))
                .into_iter()
                .collect();
        }
        // The folders of the trash do not open.
        match self.location {
            Location::Trash => Vec::new(),
            Location::Folder(_) => self.selected_folders(),
        }
    }

    /// Every tab but `index` closes; it is shown.
    fn close_other_tabs(&mut self, index: usize) -> Task<Message> {
        if self.tabs.list.len() < 2 || index >= self.tabs.list.len() {
            return Task::none();
        }
        let was = self.bar_shown();
        let task = self.switch_tab(index);
        let kept = self.tabs.list.swap_remove(index);
        self.tabs.list = vec![kept];
        self.tabs.active = 0;
        self.fade_bar(was);
        task
    }

    /// A copy of tab `index` beside it, with its history, shown.
    fn duplicate_tab(&mut self, index: usize) -> Task<Message> {
        let was = self.bar_shown();
        if self.tabs.list.is_empty() {
            self.tabs.list.push(self.snapshot());
        }
        if self.tabs.list.len() >= MAX_TABS || index >= self.tabs.list.len() {
            return Task::none();
        }
        let copy = match index == self.tabs.active {
            true => self.snapshot(),
            false => self.tabs.list[index].clone(),
        };
        self.tabs.list.insert(index + 1, copy);
        if self.tabs.active > index {
            self.tabs.active += 1;
        }
        self.fade_bar(was);
        self.switch_tab(index + 1)
    }

    /// Tab `index` opens in a window of its own, another Evidence, and closes here. A window
    /// of one tab has nothing to move.
    fn tab_to_window(&mut self, index: usize) -> Task<Message> {
        if self.tabs.list.len() < 2 {
            return Task::none();
        }
        let location = self.tab_list().swap_remove(index);
        let Some(program) = self.evidence_program.clone() else {
            return Task::none();
        };
        let mut command = std::process::Command::new(program);
        // Its own renderer choice, made from the user's environment (lot Q-294).
        sherlock_ui::gpu::for_child(&mut command);
        match &location {
            Location::Folder(dir) => command.arg(dir),
            Location::Trash => command.arg("trash:///"),
        };
        let launch = self.launch(command);
        let closed = self.close_tab(index);
        Task::batch([closed, launch])
    }

    /// The entries of a tab's right-click menu, or of a place's of the sidebar; none when
    /// neither menu is open.
    pub(super) fn tab_menu_items(&self) -> Option<Vec<MenuItem>> {
        if self.tabs.place_menu.is_some() {
            return Some(vec![
                MenuItem::action(texts::OPEN.get(), None, Command::PlaceOpen),
                MenuItem::action(texts::OPEN_IN_NEW_TAB.get(), None, Command::OpenInNewTab),
            ]);
        }
        let index = self.tabs.menu?;
        let several = self.tab_count() > 1;
        let when = |on: bool, item: MenuItem, label: &'static str| match on {
            true => item,
            false => MenuItem::Disabled(label),
        };
        let keys = |key: sherlock_ui::i18n::Tr| (index == self.tabs.active).then(|| key.get());
        Some(vec![
            MenuItem::action(
                texts::NEW_TAB.get(),
                Some(texts::KEY_NEW_TAB.get()),
                Command::NewTab,
            ),
            MenuItem::action(texts::DUPLICATE_TAB.get(), None, Command::DuplicateTab),
            MenuItem::Separator,
            when(
                several,
                MenuItem::action(texts::TAB_TO_WINDOW.get(), None, Command::TabToWindow),
                texts::TAB_TO_WINDOW.get(),
            ),
            MenuItem::Separator,
            MenuItem::action(
                texts::CLOSE_TAB.get(),
                keys(texts::KEY_CLOSE_TAB),
                Command::CloseTab,
            ),
            when(
                several,
                MenuItem::action(texts::CLOSE_OTHER_TABS.get(), None, Command::CloseOtherTabs),
                texts::CLOSE_OTHER_TABS.get(),
            ),
        ])
    }

    /// The choices of the settings file, written off the interface thread.
    pub(super) fn save_settings(&self) -> Task<Message> {
        let Some(path) = self.prefs.clone() else {
            return Task::none();
        };
        let settings = crate::prefs::Settings {
            preview: Some(self.show_preview),
            tab_bar: self.tabs.always,
            restore_tabs: self.tabs.restore,
        };
        Task::perform(
            async move {
                if let Err(error) = crate::prefs::write(&path, &settings) {
                    tracing::warn!(%error, "the settings are not remembered");
                }
            },
            |()| Message::Inert,
        )
    }

    /// The tabs as they are now, saved for the next launch when they changed, off the
    /// interface thread (lot E-37).
    pub(super) fn save_session(&mut self) -> Task<Message> {
        let Some(path) = self.tabs.file.clone() else {
            return Task::none();
        };
        let saved = Saved {
            tabs: self.tab_list(),
            active: self.tabs.active.min(self.tab_count() - 1),
        };
        if self.tabs.saved.as_ref() == Some(&saved) {
            return Task::none();
        }
        self.tabs.saved = Some(saved.clone());
        Task::perform(
            async move {
                if let Err(error) = crate::session::write(&path, &saved) {
                    tracing::warn!(%error, "the tabs are not remembered");
                }
            },
            |()| Message::Inert,
        )
    }

    /// Opens the saved tabs in place of the folder of the start, before the first listing:
    /// the ones still there, the one shown last shown again.
    pub(crate) fn restore_tabs(&mut self, saved: Saved) {
        let saved = saved.available(self.config.trash.is_some());
        let Some(shown) = saved.tabs.get(saved.active).cloned() else {
            return;
        };
        self.location = shown;
        self.tabs.saved = Some(saved.clone());
        if saved.tabs.len() > 1 {
            self.tabs.list = saved.tabs.into_iter().map(Tab::at).collect();
            self.tabs.active = saved.active;
        }
    }

    /// A place of the sidebar clicked: shown here, or in a new tab with Ctrl, as in the Finder.
    pub(super) fn open_place(&mut self, place: Location) -> Task<Message> {
        if self.modifiers.command() {
            return self.open_tabs(vec![place], true);
        }
        self.go(place)
    }

    /// The folders selected, each in a tab of its own (Enter on several folders, the middle
    /// click on one).
    pub(super) fn selected_folders(&self) -> Vec<Location> {
        self.selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .filter(|e| e.kind == Kind::Folder)
            .map(|e| Location::Folder(e.path.clone()))
            .collect()
    }
}
