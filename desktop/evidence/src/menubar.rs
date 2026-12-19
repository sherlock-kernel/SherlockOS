//! Evidence's menus in the bar (lot D-36c): « Fichier », « Édition », « Présentation »,
//! « Aller », « Fenêtre », exported with `com.canonical.dbusmenu` on the session bus at
//! `/MenuBar`, then registered with `com.canonical.AppMenu.Registrar` when the session has one
//! (the bar's). The compositor gives the menu to Evidence's window by its process.
//!
//! The entries run what the shortcuts and the right-click menu run: a click comes back to the
//! application as an `Action`. Their state (a selection, the hidden files shown, the history)
//! follows the application: a change sends `LayoutUpdated`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use iced::futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use sherlock_ui::texts::evidence as texts;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, fdo};

use crate::app::{Command, WindowAction};

/// Where the menus are exported.
pub const PATH: &str = "/MenuBar";
/// The registrar of the session, and its object.
const REGISTRAR: &str = "com.canonical.AppMenu.Registrar";
const REGISTRAR_PATH: &str = "/com/canonical/AppMenu/Registrar";

/// What an entry runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Run(Command),
    Back,
    Forward,
    Up,
    /// A folder of the sidebar, or the trash (`None`).
    Go(Option<PathBuf>),
    Window(WindowAction),
}

/// What the entries depend on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// Something is selected.
    pub selection: bool,
    /// The trash is shown.
    pub in_trash: bool,
    pub show_hidden: bool,
    pub show_preview: bool,
    /// The view's columns can be sized: the list or the columns view (lot E-46).
    pub sizable_columns: bool,
    /// Something can be undone, or redone (lot E-10).
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_back: bool,
    pub can_forward: bool,
    /// The places of « Aller »: label and folder.
    pub places: Vec<(&'static str, PathBuf)>,
    /// The tabs open, at least one (lot E-37); the bar shown with one tab; the tabs reopened
    /// at launch; a folder selected, to open in a tab.
    pub tabs: usize,
    pub tab_bar: bool,
    pub restore_tabs: bool,
    pub folder_selected: bool,
    /// The two panes are shown (lot E-39).
    pub dual: bool,
    /// The folder here is on an SSH server; on a saved server, whether it is a bookmark
    /// already (lot E-41).
    pub ssh_here: bool,
    pub bookmark: Option<bool>,
}

/// One entry of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: i32,
    pub label: &'static str,
    pub action: Option<Action>,
    pub enabled: bool,
    pub separator: bool,
    /// `Some(on)` for an entry with a check mark.
    pub check: Option<bool>,
    /// Key names as D-Bus menus give them, such as `["Control", "c"]`.
    pub keys: &'static [&'static str],
    pub children: Vec<Node>,
}

fn entry(id: i32, label: &'static str, action: Action, keys: &'static [&'static str]) -> Node {
    Node {
        id,
        label,
        action: Some(action),
        enabled: true,
        separator: false,
        check: None,
        keys,
        children: Vec::new(),
    }
}

fn separator(id: i32) -> Node {
    Node {
        separator: true,
        action: None,
        ..entry(id, "", Action::Up, &[])
    }
}

fn menu(id: i32, label: &'static str, children: Vec<Node>) -> Node {
    Node {
        action: None,
        children,
        ..entry(id, label, Action::Up, &[])
    }
}

fn usable(node: Node, on: bool) -> Node {
    Node {
        enabled: on,
        ..node
    }
}

fn checked(node: Node, on: bool) -> Node {
    Node {
        check: Some(on),
        ..node
    }
}

/// The menus for `state`. The ids are fixed: an id names the same entry whatever the state.
pub fn tree(state: &State) -> Node {
    let run = Action::Run;
    let some = state.selection;
    let folder = !state.in_trash;
    let several = state.tabs > 1;
    let file = menu(
        1,
        texts::MENU_FILE.get(),
        vec![
            usable(
                entry(
                    10,
                    texts::NEW_FOLDER.get(),
                    run(Command::NewFolder),
                    &["Control", "Shift", "n"],
                ),
                folder,
            ),
            entry(
                21,
                texts::NEW_TAB.get(),
                run(Command::NewTab),
                &["Control", "t"],
            ),
            usable(
                entry(11, texts::OPEN.get(), run(Command::Open), &["Return"]),
                some,
            ),
            usable(
                entry(
                    24,
                    texts::OPEN_IN_NEW_TAB.get(),
                    run(Command::OpenInNewTab),
                    &[],
                ),
                state.folder_selected,
            ),
            usable(
                entry(
                    12,
                    // On an SSH server, a shell there (lot E-41).
                    match state.ssh_here {
                        true => texts::OPEN_TERMINAL_HERE.get(),
                        false => texts::TERMINAL_HERE.get(),
                    },
                    run(Command::OpenTerminal),
                    &[],
                ),
                folder,
            ),
            usable(
                entry(
                    25,
                    match state.bookmark {
                        Some(true) => texts::REMOVE_BOOKMARK.get(),
                        _ => texts::ADD_BOOKMARK.get(),
                    },
                    run(Command::ToggleBookmark),
                    &["Control", "Shift", "b"],
                ),
                state.bookmark.is_some(),
            ),
            separator(13),
            usable(
                entry(14, texts::RENAME.get(), run(Command::Rename), &["F2"]),
                some && folder,
            ),
            usable(
                entry(
                    15,
                    texts::DUPLICATE.get(),
                    run(Command::Duplicate),
                    &["Control", "d"],
                ),
                some && folder,
            ),
            usable(
                entry(
                    16,
                    texts::COPY_PATH.get(),
                    run(Command::CopyPath),
                    &["Control", "Shift", "c"],
                ),
                some,
            ),
            separator(17),
            usable(
                entry(
                    18,
                    texts::MOVE_TO_TRASH.get(),
                    run(Command::Trash),
                    &["Delete"],
                ),
                some && folder,
            ),
            usable(
                entry(19, texts::RESTORE.get(), run(Command::Restore), &[]),
                some && !folder,
            ),
            usable(
                entry(20, texts::EMPTY_TRASH.get(), run(Command::EmptyTrash), &[]),
                !folder,
            ),
            separator(23),
            entry(
                22,
                texts::CLOSE_TAB.get(),
                run(Command::CloseTab),
                &["Control", "w"],
            ),
        ],
    );
    let edit = menu(
        2,
        texts::MENU_EDIT.get(),
        vec![
            usable(
                entry(36, texts::UNDO.get(), run(Command::Undo), &["Control", "z"]),
                state.can_undo,
            ),
            usable(
                entry(
                    37,
                    texts::REDO.get(),
                    run(Command::Redo),
                    &["Control", "Shift", "z"],
                ),
                state.can_redo,
            ),
            separator(38),
            usable(
                entry(30, texts::CUT.get(), run(Command::Cut), &["Control", "x"]),
                some && folder,
            ),
            usable(
                entry(31, texts::COPY.get(), run(Command::Copy), &["Control", "c"]),
                some,
            ),
            usable(
                entry(
                    32,
                    texts::PASTE.get(),
                    run(Command::Paste),
                    &["Control", "v"],
                ),
                folder,
            ),
            separator(33),
            entry(
                34,
                texts::SELECT_ALL.get(),
                run(Command::SelectAll),
                &["Control", "a"],
            ),
        ],
    );
    let view = menu(
        3,
        texts::MENU_VIEW.get(),
        vec![
            checked(
                entry(
                    40,
                    texts::SHOW_HIDDEN.get(),
                    run(Command::ToggleHidden),
                    &["Control", "h"],
                ),
                state.show_hidden,
            ),
            checked(
                entry(
                    41,
                    texts::SHOW_PREVIEW.get(),
                    run(Command::TogglePreview),
                    &[],
                ),
                state.show_preview,
            ),
            // The widths of the columns (lot E-46), as the Explorer's « Ajuster toutes les
            // colonnes »: the keyboard's way to what a double click on an edge does.
            usable(
                entry(48, texts::FIT_COLUMNS.get(), run(Command::FitColumns), &[]),
                state.sizable_columns,
            ),
            usable(
                entry(
                    49,
                    texts::RESET_COLUMNS.get(),
                    run(Command::ResetColumns),
                    &[],
                ),
                state.sizable_columns,
            ),
            // A local folder beside a server's (lot E-39).
            checked(
                entry(
                    46,
                    texts::TWO_PANES.get(),
                    run(Command::ToggleDual),
                    &["Control", "Shift", "d"],
                ),
                state.dual,
            ),
            usable(
                entry(
                    47,
                    texts::COPY_ACROSS.get(),
                    run(Command::CopyAcross),
                    &["F6"],
                ),
                state.dual,
            ),
            separator(44),
            // Its words say what it does, as in the Finder (lot E-37).
            entry(
                45,
                match state.tab_bar {
                    true => texts::HIDE_TAB_BAR.get(),
                    false => texts::SHOW_TAB_BAR.get(),
                },
                run(Command::ToggleTabBar),
                &[],
            ),
            separator(42),
            entry(43, texts::REFRESH.get(), run(Command::Refresh), &["F5"]),
        ],
    );
    let mut places = vec![
        usable(
            entry(50, texts::BACK.get(), Action::Back, &["Alt", "Left"]),
            state.can_back,
        ),
        usable(
            entry(51, texts::FORWARD.get(), Action::Forward, &["Alt", "Right"]),
            state.can_forward,
        ),
        entry(52, texts::PARENT_FOLDER.get(), Action::Up, &["Alt", "Up"]),
        entry(
            54,
            texts::GO_TO_FOLDER_MENU.get(),
            Action::Run(Command::GoToFolder),
            &["Control", "Shift", "g"],
        ),
        entry(
            55,
            texts::CONNECT_SERVER.get(),
            Action::Run(Command::ConnectServer),
            &["Control", "k"],
        ),
        // The page of the servers, Transmit's favourites (lot E-38).
        entry(
            56,
            texts::SERVERS.get(),
            Action::Run(Command::ShowServers),
            &["Control", "Shift", "k"],
        ),
        separator(53),
    ];
    for (i, (label, path)) in state.places.iter().enumerate() {
        let id = 60 + i32::try_from(i).unwrap_or(0);
        places.push(entry(id, label, Action::Go(Some(path.clone())), &[]));
    }
    places.push(entry(59, texts::TRASH.get(), Action::Go(None), &[]));
    let go = menu(4, texts::MENU_GO.get(), places);
    let window = menu(
        5,
        texts::MENU_WINDOW.get(),
        vec![
            entry(
                80,
                texts::MINIMIZE.get(),
                Action::Window(WindowAction::Minimize),
                &[],
            ),
            entry(
                81,
                texts::MAXIMIZE.get(),
                Action::Window(WindowAction::Maximize),
                &[],
            ),
            // The list of transfers (lot E-40), as the browsers' downloads.
            entry(
                84,
                texts::TRANSFERS.get(),
                run(Command::ShowTransfers),
                &["Control", "j"],
            ),
            separator(82),
            usable(
                entry(
                    90,
                    texts::PREVIOUS_TAB.get(),
                    run(Command::PreviousTab),
                    &["Control", "Shift", "Tab"],
                ),
                several,
            ),
            usable(
                entry(
                    91,
                    texts::NEXT_TAB.get(),
                    run(Command::NextTab),
                    &["Control", "Tab"],
                ),
                several,
            ),
            usable(
                entry(
                    92,
                    texts::MOVE_TAB_TO_WINDOW.get(),
                    run(Command::TabToWindow),
                    &[],
                ),
                several,
            ),
            separator(93),
            checked(
                entry(
                    94,
                    texts::RESTORE_TABS.get(),
                    run(Command::ToggleRestoreTabs),
                    &[],
                ),
                state.restore_tabs,
            ),
            separator(95),
            // Ctrl+W closes the tab, the window with its last one (lot E-37).
            entry(
                83,
                texts::CLOSE_WINDOW.get(),
                Action::Window(WindowAction::Close),
                &["Control", "Shift", "w"],
            ),
        ],
    );
    menu(0, "", vec![file, edit, view, go, window])
}

impl Node {
    fn find(&self, id: i32) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(id))
    }

    /// The node as `GetLayout` gives it: `(ia{sv}av)`, children to `depth` (-1: all).
    fn layout(
        &self,
        depth: i32,
    ) -> zbus::Result<(i32, HashMap<String, OwnedValue>, Vec<OwnedValue>)> {
        let mut properties: HashMap<String, OwnedValue> = HashMap::new();
        let mut put = |name: &str, value: Value<'_>| -> zbus::Result<()> {
            properties.insert(name.to_owned(), value.try_to_owned()?);
            Ok(())
        };
        if self.separator {
            put("type", Value::from("separator"))?;
        } else if self.id != 0 {
            put("label", Value::from(self.label))?;
        }
        if !self.enabled {
            put("enabled", Value::from(false))?;
        }
        if let Some(on) = self.check {
            put("toggle-type", Value::from("checkmark"))?;
            put("toggle-state", Value::from(i32::from(on)))?;
        }
        if !self.keys.is_empty() {
            put("shortcut", Value::from(vec![self.keys.to_vec()]))?;
        }
        if !self.children.is_empty() {
            put("children-display", Value::from("submenu"))?;
        }
        let mut children = Vec::new();
        if depth != 0 {
            for child in &self.children {
                let node = child.layout(depth - 1)?;
                children.push(OwnedValue::try_from(Value::from(node))?);
            }
        }
        Ok((self.id, properties, children))
    }
}

/// The exported menus: the state they show, and where a click goes.
struct Menus {
    state: Arc<Mutex<(u32, State)>>,
    clicks: UnboundedSender<Action>,
}

type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menus {
    fn get_layout(
        &self,
        parent: i32,
        depth: i32,
        _names: Vec<String>,
    ) -> fdo::Result<(u32, Layout)> {
        let (revision, state) = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let root = tree(&state);
        let node = root
            .find(parent)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("no entry {parent}")))?;
        let layout = node
            .layout(depth)
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok((revision, layout))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _names: Vec<String>,
    ) -> fdo::Result<Vec<(i32, HashMap<String, OwnedValue>)>> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .1
            .clone();
        let root = tree(&state);
        let nodes = ids.iter().filter_map(|id| root.find(*id));
        let properties = nodes.map(|n| n.layout(0).map(|(id, properties, _)| (id, properties)));
        properties
            .collect::<zbus::Result<_>>()
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        if event_id != "clicked" {
            return;
        }
        let state = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .1
            .clone();
        let root = tree(&state);
        let action = root
            .find(id)
            .filter(|n| n.enabled)
            .and_then(|n| n.action.clone());
        if let Some(action) = action {
            tracing::debug!(id, ?action, "menu entry clicked in the bar");
            let _ = self.clicks.unbounded_send(action);
        }
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn status(&self) -> String {
        String::from("normal")
    }

    #[zbus(signal)]
    async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;
}

/// The menus served on a bus: a new state changes what they show.
#[derive(Clone)]
pub struct MenuBar {
    bus: Connection,
    state: Arc<Mutex<(u32, State)>>,
}

impl MenuBar {
    /// The unique name of the connection that exports the menus.
    pub fn service(&self) -> String {
        self.bus
            .unique_name()
            .map(ToString::to_string)
            .unwrap_or_default()
    }

    /// Exports the menus on a connection made from `builder` and registers them when a
    /// registrar answers there. The clicks come on the receiver.
    ///
    /// Served from the builder (lot Q-59b), which returns once zbus reads the calls of the
    /// menus: the bar reads them as soon as they are registered, and a call that came before
    /// zbus subscribed was lost.
    pub async fn serve(
        builder: zbus::connection::Builder<'_>,
        state: State,
    ) -> zbus::Result<(Self, UnboundedReceiver<Action>)> {
        let (clicks, receiver) = unbounded();
        let shared = Arc::new(Mutex::new((1, state)));
        let menus = Menus {
            state: Arc::clone(&shared),
            clicks,
        };
        let bus = builder.serve_at(PATH, menus)?.build().await?;
        let registrar = fdo::DBusProxy::new(&bus).await?;
        let name = zbus::names::BusName::try_from(REGISTRAR)?;
        if registrar.name_has_owner(name).await? {
            // Under Wayland the window id names nothing: the compositor finds the window by
            // the process of this connection.
            bus.call_method(
                Some(REGISTRAR),
                REGISTRAR_PATH,
                Some(REGISTRAR),
                "RegisterWindow",
                &(0u32, zbus::zvariant::ObjectPath::try_from(PATH)?),
            )
            .await?;
            tracing::info!("menus registered with the bar");
        } else {
            tracing::debug!("no menu registrar on the session bus: menus exported only");
        }
        Ok((Self { bus, state: shared }, receiver))
    }

    /// Shows `state`; when it changed, the bar is told the menus changed.
    pub fn update(&self, state: State) {
        let revision = {
            let mut shared = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if shared.1 == state {
                return;
            }
            shared.0 = shared.0.wrapping_add(1);
            shared.1 = state;
            shared.0
        };
        let bus = self.bus.clone();
        let told = async move {
            let Ok(emitter) = SignalEmitter::new(&bus, PATH) else {
                return;
            };
            if let Err(error) = Menus::layout_updated(&emitter, revision, 0).await {
                tracing::debug!(%error, "LayoutUpdated not sent");
            }
        };
        self.bus.executor().spawn(told, "menubar-updated").detach();
    }
}

/// What the menus tell the application.
#[derive(Clone)]
pub enum Event {
    /// The menus are served: their handle, for the state.
    Ready(MenuBar),
    Click(Action),
}

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ready(_) => f.write_str("Ready"),
            Self::Click(action) => f.debug_tuple("Click").field(action).finish(),
        }
    }
}

static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The application exports its menus: `main` says so. Tests never take the session bus.
pub fn enable() {
    ENABLED.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Serves the menus on the session bus with `state`, then gives the clicks. Without a session
/// bus, nothing: Evidence keeps its own shortcuts and right-click menu.
pub fn events(state: State) -> iced::futures::stream::BoxStream<'static, Event> {
    use iced::futures::{FutureExt, StreamExt, stream};
    let served = async move {
        let builder =
            zbus::connection::Builder::session()?.method_timeout(std::time::Duration::from_secs(5));
        MenuBar::serve(builder, state).await
    };
    served
        .map(|served| match served {
            Ok((menubar, clicks)) => stream::once(async move { Event::Ready(menubar) })
                .chain(clicks.map(Event::Click))
                .boxed(),
            Err(error) => {
                tracing::warn!(%error, "the menus are not exported to the bar");
                stream::empty().boxed()
            }
        })
        .flatten_stream()
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entries_follow_the_state() {
        let mut state = State::default();
        let root = tree(&state);
        let labels: Vec<_> = root.children.iter().map(|m| m.label).collect();
        assert_eq!(
            labels,
            ["Fichier", "Édition", "Présentation", "Aller", "Fenêtre"]
        );
        // Nothing selected: « Copier » is disabled, « Coller » and « Nouveau dossier » are not.
        assert!(!root.find(31).unwrap().enabled);
        assert!(root.find(32).unwrap().enabled && root.find(10).unwrap().enabled);
        assert!(!root.find(50).unwrap().enabled, "no history");
        assert_eq!(root.find(56).unwrap().label, "Serveurs");
        state.selection = true;
        state.show_hidden = true;
        state.can_back = true;
        let root = tree(&state);
        assert!(root.find(31).unwrap().enabled && root.find(50).unwrap().enabled);
        assert_eq!(root.find(40).unwrap().check, Some(true));
        // In the trash: restore and empty, no new folder.
        state.in_trash = true;
        let root = tree(&state);
        assert!(root.find(19).unwrap().enabled && root.find(20).unwrap().enabled);
        assert!(!root.find(10).unwrap().enabled && !root.find(18).unwrap().enabled);
    }

    #[test]
    fn a_layout_carries_labels_checks_and_shortcuts() {
        let state = State {
            show_hidden: true,
            ..State::default()
        };
        let (id, properties, children) = tree(&state).find(3).unwrap().layout(-1).unwrap();
        assert_eq!(id, 3);
        assert_eq!(
            properties["label"],
            Value::from("Présentation").try_to_owned().unwrap()
        );
        // Hidden files, the preview, the columns' widths (lot E-46), the two panes and their
        // copy (lot E-39), the tab bar (lot E-37), refresh, and two separators.
        assert_eq!(children.len(), 10);
        let (_, hidden, _): Layout = children[0].try_clone().unwrap().try_into().unwrap();
        assert_eq!(
            hidden["toggle-state"],
            Value::from(1i32).try_to_owned().unwrap()
        );
        let shortcut: Vec<Vec<String>> =
            hidden["shortcut"].try_clone().unwrap().try_into().unwrap();
        assert_eq!(shortcut, [["Control", "h"]]);
    }

    /// Lot E-41: a server's folder offers its bookmark and a shell there.
    #[test]
    fn a_servers_folder_has_its_bookmark_and_terminal() {
        let mut state = State::default();
        let root = tree(&state);
        assert!(!root.find(25).unwrap().enabled);
        assert_eq!(
            root.find(25).unwrap().keys.to_vec(),
            ["Control", "Shift", "b"]
        );
        assert_eq!(root.find(12).unwrap().label, "Terminal, dans ce dossier");
        state.ssh_here = true;
        state.bookmark = Some(true);
        let root = tree(&state);
        let mark = root.find(25).unwrap();
        assert!(mark.enabled && mark.label == "Retirer des signets");
        assert_eq!(root.find(12).unwrap().label, "Ouvrir un terminal ici");
    }

    /// Lot E-39: « Deux volets » with Ctrl+Maj+D, and its copy across with F6 while shown.
    #[test]
    fn the_two_panes_have_their_entries() {
        let mut state = State::default();
        let root = tree(&state);
        let two = root.find(46).unwrap();
        assert_eq!((two.label, two.check), ("Deux volets", Some(false)));
        assert_eq!(two.keys.to_vec(), ["Control", "Shift", "d"]);
        assert!(!root.find(47).unwrap().enabled);
        state.dual = true;
        let root = tree(&state);
        assert_eq!(root.find(46).unwrap().check, Some(true));
        let across = root.find(47).unwrap();
        assert!(across.enabled && across.keys.to_vec() == ["F6"]);
        assert_eq!(across.action, Some(Action::Run(Command::CopyAcross)));
    }

    /// Lot E-37: the tabs in « Fichier », « Présentation » and « Fenêtre », with their
    /// shortcuts; Ctrl+W closes the tab, Ctrl+Maj+W the window.
    #[test]
    fn the_tabs_have_their_entries() {
        let mut state = State {
            tabs: 1,
            restore_tabs: true,
            ..State::default()
        };
        let root = tree(&state);
        let keys = |root: &Node, id: i32| root.find(id).map(|n| n.keys.to_vec()).unwrap();
        assert_eq!(keys(&root, 21), ["Control", "t"]);
        assert_eq!(keys(&root, 22), ["Control", "w"]);
        assert_eq!(keys(&root, 83), ["Control", "Shift", "w"]);
        assert_eq!(keys(&root, 91), ["Control", "Tab"]);
        assert_eq!(keys(&root, 90), ["Control", "Shift", "Tab"]);
        // One tab: nothing to go to, nothing to move; no folder selected to open in a tab.
        assert!(!root.find(90).unwrap().enabled && !root.find(92).unwrap().enabled);
        assert!(!root.find(24).unwrap().enabled);
        assert_eq!(root.find(94).unwrap().check, Some(true));
        assert_eq!(root.find(45).unwrap().label, "Afficher la barre d'onglets");
        state.tabs = 3;
        state.tab_bar = true;
        state.folder_selected = true;
        let root = tree(&state);
        assert!(root.find(91).unwrap().enabled && root.find(92).unwrap().enabled);
        assert!(root.find(24).unwrap().enabled);
        assert_eq!(root.find(45).unwrap().label, "Masquer la barre d'onglets");
        assert_eq!(
            root.find(92).unwrap().action,
            Some(Action::Run(Command::TabToWindow))
        );
    }
}
