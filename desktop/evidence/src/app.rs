//! Application state and the response to each message: navigation, selection, operations,
//! keyboard. The view lives in `view`.

use std::path::{Path, PathBuf};
use std::process::Command as Process;

/// The sandboxes' command (`docs/sandboxes.md`), there when the module Development is.
const SANDBOX_COMMAND: &str = "/usr/bin/sherlockos-sandbox";
/// The sharing agent (ADR 0072): `--send -- FILES` asks it to send them to an Apple device.
const SHARE_COMMAND: &str = "/usr/lib/sherlockos/sherlockos-share";
/// The files sent at once, at most (the agent's own bound).
const SHARE_FILES_MAX: usize = 100;

mod drag;
pub(crate) use drag::{Place as DropPlace, crumb_id, device_id, place_id, tab_id};

use iced::futures::channel::mpsc::UnboundedReceiver;
use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::{operation, scrollable};
use iced::{Event, Point, Size, Subscription, Task, event, mouse, window};
use iced_exwlshell::to_layer_message;
use sherlock_ui::ask::About;
use sherlock_ui::click::DoubleClick;
use sherlock_ui::color::{Theme, ThemeFade};
use sherlock_ui::evidence as more;
use sherlock_ui::focus::{self, Direction};
use sherlock_ui::metrics;
use sherlock_ui::texts::evidence as texts;

use crate::devices::{DeviceError, DeviceSource, Volume};
use crate::git::{self, Repo};
use crate::icons::AppIcon;
use crate::listing::{self, Column, Entry, Kind, Sort};
use crate::menu::{Closing, MenuMotion};
use crate::ops;
use crate::places::{self, Place};
use crate::preview::{self, Preview};
use crate::probe::{Probe, Step};
use crate::selection::{Click, Lasso, Selection, edge_scroll};
use crate::trash::Trash;
use crate::udisks::UDisks;
use crate::undo::Step as Undoable;
use sherlock_ui::motion::{self, Animation, Fade};

mod archives;
mod properties;
pub use archives::{AskPassword, PASSWORD_FIELD};
pub use properties::Properties;
mod network;
pub(crate) use network::shown_servers;
pub use network::{Field, Login};
/// A server's folder: its bookmarks, a terminal there (lot E-41).
mod here;
/// A saved server changed, starred, removed (lot E-43).
mod host_edit;
/// iCloud Drive: its account followed, its menu (lot IC-07).
mod icloud;
mod servers;
/// The two panes, a local folder beside a server's (lot E-39).
mod side;
/// The queue of transfers (lot E-40).
mod transfers;
pub use here::ssh_terminal;
pub use host_edit::{BOOKMARK_FIELD, HOST_NAME_FIELD, HostField, HostMessage, HostSheet};
pub use servers::{
    ADDRESS_FIELD as CONNECT_ADDRESS_FIELD, ConnectSheet, PAGE_CARDS as SERVERS_CARDS,
    PAGE_SEARCH as SERVERS_SEARCH, PASSWORD_FIELD as CONNECT_PASSWORD_FIELD, Section, ServerField,
    ServerMessage, ServerRow, card_places,
};
pub use side::{SIDE_ROWS, Side, SideMessage, side_id};
pub use transfers::TransferMessage;
mod hint;
mod path;
pub mod pick;
pub use pick::{PICK_NAME, PickMessage, Picking};
pub mod popup;
pub use hint::HintTarget;
mod columns;
mod disclose;
mod groups;
pub use groups::GroupBy;
pub(crate) mod search;
pub use search::Token;
mod tabs;
pub(crate) use tabs::MAX_TABS;
mod tag;
mod thumbnails;
mod type_icons;
mod view_mode;
mod widths;
pub use crate::views::ViewMode;
pub use columns::DirColumn;
pub use path::{FoldedMenu, PathEdit};
pub use popup::Popups;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// The themes of the appearance file at `path`, live (`appearance_config::follow_themes`).
pub fn appearance(path: &Path) -> UnboundedReceiver<Theme> {
    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
    let follow = appearance_config::follow_themes(path.to_path_buf(), move |theme| {
        sender.unbounded_send(theme).is_ok()
    });
    if let Err(error) = follow {
        tracing::warn!(%error, "Evidence will not follow the appearance file");
    }
    receiver
}

/// The icon theme chosen in the appearance file at `path`, live (lot PZ-11).
pub fn icon_themes(path: &Path) -> UnboundedReceiver<Option<String>> {
    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
    let follow = appearance_config::follow_icon_theme(path.to_path_buf(), move |theme| {
        sender.unbounded_send(theme).is_ok()
    });
    if let Err(error) = follow {
        tracing::warn!(%error, "Evidence will not follow the icon theme");
    }
    receiver
}

/// What the start log reports once.
static OPENED: AtomicBool = AtomicBool::new(false);
static LISTED: AtomicBool = AtomicBool::new(false);
static CATALOG: AtomicBool = AtomicBool::new(false);
static DEVICES: AtomicBool = AtomicBool::new(false);
pub(crate) static FIRST_VIEW: AtomicBool = AtomicBool::new(false);

/// Identifiers of the widgets the application drives.
pub const LIST: &str = "list";
/// The gallery's strip (lot E-13c).
pub const STRIP: &str = "gallery-strip";
pub const SEARCH: &str = "search";
pub const RENAME: &str = "rename";
pub const CHOOSER_SEARCH: &str = "chooser-search";
pub const PATH: &str = "path";
pub const SUGGESTIONS: &str = "path-suggestions";

/// What the application receives at startup.
#[derive(Debug, Clone)]
pub struct Config {
    pub home: PathBuf,
    pub start: PathBuf,
    /// Opens on the trash (`trash:///` as argument, lot D-21j), when there is one.
    pub start_trash: bool,
    pub favorites: Vec<Place>,
    /// The folders with a face of their own: home, desktop, documents… (lot E-16).
    pub faces: Vec<(PathBuf, sherlock_ui::folder::Folder)>,
    pub trash: Option<Trash>,
    /// `--measure <folder> [--maximized]`: measures smoothness on this folder, then quits.
    pub measure: Option<PathBuf>,
    /// The measure runs in a maximized window.
    pub maximized: bool,
    /// Disks, keys and cards, and what can be done to them.
    pub devices: Option<Arc<dyn DeviceSource>>,
    /// Follow UDisks2 signals so that devices appear and disappear by themselves.
    pub watch_devices: bool,
    /// Where applications and associations are read and written; none disables « Ouvrir
    /// avec » (tests that do not need it).
    pub xdg: Option<mime_apps::Dirs>,
    /// Current desktop names, lower case (`XDG_CURRENT_DESKTOP`), and locales to try for
    /// application names.
    pub desktops: Vec<String>,
    pub locales: Vec<String>,
    /// The freedesktop cache of thumbnails, `$XDG_CACHE_HOME/thumbnails` (lot E-14); none
    /// keeps them in memory only (tests).
    pub thumbnails: Option<PathBuf>,
    /// A file given as the argument (`evidence %U`, from another application's « Ouvrir »):
    /// shown selected in its folder, and an archive extracted beside itself (lot E-28).
    pub open: Option<PathBuf>,
    /// A server's address given as the argument (`evidence sftp://nas/srv`, lot E-41):
    /// connected at start, its folder shown.
    pub server: Option<crate::remote::Address>,
}

/// Evidence was started to show an item (`--select`, `false`) or its information
/// (`--properties`, `true`): selected in its folder, never opened nor extracted.
static REVEAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// A server's address as the argument: one of Evidence's protocols, said with its scheme;
/// never `http`, which a browser opens.
pub fn server_argument(arg: &str) -> Option<crate::remote::Address> {
    let (scheme, _) = arg.split_once("://")?;
    if matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "file"
    ) {
        return None;
    }
    crate::remote::Protocol::from_scheme(scheme)?;
    crate::remote::Address::parse(arg)
        .ok()
        .map(|(address, _)| address)
}

impl Config {
    /// Home folder, folder given as argument, the user's trash.
    pub fn from_env() -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let mut args: Vec<_> = std::env::args_os().skip(1).collect();
        let measure = match args.first() {
            Some(flag) if flag == "--measure" => {
                args.remove(0);
                args.first().and_then(|p| std::path::absolute(p).ok())
            }
            _ => None,
        };
        let maximized = measure.is_some() && args.iter().any(|a| a == "--maximized");
        // `--select <path>` and `--properties <path>` (the desktop's « Afficher dans Evidence »
        // and « Lire les informations », lot DK-02): its folder opens, the item selected, a
        // folder too; its sheet open with the second.
        let reveal = match args.first().and_then(|a| a.to_str()) {
            Some("--select") => Some(false),
            Some("--properties") => Some(true),
            _ => None,
        };
        if reveal.is_some() && measure.is_none() {
            args.remove(0);
            let _ = REVEAL.set(reveal == Some(true));
        }
        // `trash:///`, as the dock's trash asks (lot D-21j): Evidence opens on the trash.
        let start_trash = measure.is_none() && args.first().is_some_and(|a| a == "trash:///");
        // A server's address: connected once the window is there, home meanwhile (lot E-41).
        let server = match measure {
            Some(_) => None,
            None => args
                .first()
                .and_then(|a| server_argument(&a.to_string_lossy())),
        };
        let start = match measure {
            Some(_) => home.clone(),
            None if start_trash || server.is_some() => home.clone(),
            None => args
                .first()
                .and_then(|p| {
                    // A `file://` address, as `%U` gives it, or a path.
                    let text = p.to_string_lossy();
                    crate::transfer::path_of(&text).or_else(|| std::path::absolute(p).ok())
                })
                .unwrap_or_else(|| home.clone()),
        };
        // A file: its folder opens, the file selected.
        let (start, open) = match start.is_file() || REVEAL.get().is_some() {
            true => (
                start.parent().map_or_else(|| home.clone(), PathBuf::from),
                Some(start),
            ),
            false => (start, None),
        };
        let user_dirs = places::read_user_dirs(&home);
        let favorites = places::favorites(&home, user_dirs.as_deref());
        let faces = places::faces(&home, user_dirs.as_deref());
        let home_for_xdg = home.clone();
        let home_for_cache = home.clone();
        Self {
            home,
            start,
            start_trash,
            favorites,
            faces,
            trash: Trash::user(),
            measure,
            maximized,
            // Not connected yet: the bus is reached off the interface thread, on first use.
            devices: Some(Arc::new(UDisks::system()) as Arc<dyn DeviceSource>),
            watch_devices: true,
            xdg: Some(mime_apps::Dirs::from_env(&home_for_xdg)),
            desktops: std::env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .split(':')
                .filter(|d| !d.is_empty())
                .map(str::to_lowercase)
                .collect(),
            locales: locales(),
            open,
            server,
            thumbnails: Some(
                std::env::var_os("XDG_CACHE_HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .unwrap_or_else(|| home_for_cache.join(".cache"))
                    .join("thumbnails"),
            ),
        }
    }
}

/// Where we are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Folder(PathBuf),
    Trash,
}

/// The commands of the menu and of the shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// The search's tokens (lot E-15): a kind kept or not, a date, a size.
    FilterKind(crate::filter::KindFilter),
    /// How the list groups its items (lot E-15b).
    GroupBy(GroupBy),
    FilterDate(Option<crate::filter::DateFilter>),
    FilterSize(Option<crate::filter::SizeFilter>),
    Open,
    OpenTerminal,
    /// « Ouvrir dans un bac à sable » (lot L-19): the file examined in a throwaway microVM.
    OpenInSandbox,
    /// « Envoyer à un appareil Apple… » (lot AD-06): the files selected, to the sharing agent.
    SendToApple,
    Rename,
    Duplicate,
    /// Archives (lot E-28): the ones selected extracted beside themselves, or a zip made.
    ExtractHere,
    /// « Propriétés » of the item selected (lot E-29).
    Properties,
    ExtractFolder,
    Compress,
    CopyPath,
    Copy,
    Cut,
    Paste,
    NewFolder,
    ToggleHidden,
    Trash,
    Restore,
    EmptyTrash,
    Refresh,
    TogglePreview,
    /// « Ajuster la largeur des colonnes », « Largeur des colonnes par défaut » (lot E-46).
    FitColumns,
    ResetColumns,
    SelectAll,
    /// « Autre application… »: the chooser of every application.
    ChooseApp,
    /// "Always open this type with the chosen application", on or off.
    ToggleAlways,
    /// On the device whose menu is open: open (mounting first), unmount, eject.
    DeviceOpen,
    DeviceUnmount,
    DeviceEject,
    /// On the server whose menu is open: open it, connect with a name and a password,
    /// disconnect (lot Q-56).
    ServerOpen,
    ServerLoginAs,
    ServerEject,
    /// On a network machine that announces SFTP: the sheet filled with its address (lot E-35).
    ServerSftp,
    /// On the saved server whose menu is open: open it, change it, star it, remove it (E-43).
    HostOpen,
    HostEdit,
    HostStar,
    HostRemove,
    /// On the bookmark whose menu is open: renamed in place, or removed (lot E-43).
    MarkRename,
    MarkRemove,
    /// Sort by a column, from the « Trier par » submenu: the same column again reverses.
    SortBy(Column),
    /// Undo the last step done to the disk, or redo the last undone (lot E-10).
    Undo,
    Redo,
    /// The large preview of the item under the cursor, opened or closed (lot E-12).
    QuickLook,
    /// The list view, from the « Vue » submenu: the only view so far.
    /// A view of the folder (lot E-13), from the « Vue » submenu.
    View(ViewMode),
    /// The path bar as a field (Ctrl+L), and the « Aller au dossier » sheet (Maj+Ctrl+G).
    EditPath,
    GoToFolder,
    /// « Se connecter à un serveur… » (Ctrl+K, lot E-33).
    ConnectServer,
    /// « Serveurs » (Ctrl+Maj+K): the page of the servers saved and connected (lot E-38).
    ShowServers,
    /// « Deux volets », and F6 « Copier dans l'autre volet » (lot E-39).
    ToggleDual,
    CopyAcross,
    /// « Ajouter aux signets » or « Retirer des signets » on a saved server's folder (E-41).
    ToggleBookmark,
    /// « Transferts », the queue's list (lot E-40).
    ShowTransfers,
    /// The tag of this colour given to the selection, or taken from it when every item has
    /// it (lot E-18).
    ToggleTag(usize),
    /// The tag of this colour kept by the search's « Étiquette » token, or no longer.
    FilterTag(usize),
    /// « Demander à Sherlock » on the selection (lot A-32): his panel, the paths in the request.
    AskSherlock(About),
    /// The tabs (lot E-37): a new one on this folder; the one shown, or the one whose menu is
    /// open, closed, kept alone, duplicated, moved to a window of its own; the next or the
    /// previous shown; the bar shown with one tab or not; the tabs reopened at launch or not.
    NewTab,
    CloseTab,
    CloseOtherTabs,
    DuplicateTab,
    TabToWindow,
    NextTab,
    PreviousTab,
    ToggleTabBar,
    ToggleRestoreTabs,
    /// « Ouvrir dans un nouvel onglet »: the folders selected, or the place, disk or server
    /// whose menu is open.
    OpenInNewTab,
    /// « Ouvrir » on a place of the sidebar whose menu is open.
    PlaceOpen,
    /// iCloud Drive (lot IC-07): « Télécharger maintenant », « Conserver le
    /// téléchargement » on or off, « Libérer de l'espace » for the selection.
    ICloud(crate::icloud::Ask),
    /// Control Room's « Compte Apple », to sign in or see why iCloud refuses.
    ICloudAccount,
    /// « Copier dans Images »: photos of Photos iCloud copied into the Pictures folder (IC-09).
    CopyToPictures,
}

/// What the menu's row of tags does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagRow {
    /// Gives the tag to the selection, or takes it away.
    Give,
    /// Keeps the items with the tag in the search.
    Filter,
}

impl Command {
    /// A check box of a menu: the menu stays open after it (the "always" switch, a kind of the
    /// search's « Type » token).
    pub fn keeps_menu(self) -> bool {
        matches!(
            self,
            Self::ToggleAlways | Self::FilterKind(_) | Self::FilterTag(_)
        )
    }
}

/// The submenus of the right-click menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    OpenWith,
    /// « Demander à Sherlock » (lot A-32): what he can do with the selection.
    AskSherlock,
    SortBy,
    View,
    /// « Grouper par », in the « Présentation » menu (lot E-15b).
    GroupBy,
}

/// An entry of the right-click menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Action {
        label: &'static str,
        keys: Option<&'static str>,
        command: Command,
        danger: bool,
        checked: bool,
    },
    /// Opens a submenu: « Ouvrir avec », « Trier par », « Vue ».
    Submenu(Sub),
    /// An application of the « Ouvrir avec » submenu, by its place in `App::open_with`.
    App(usize),
    /// The tags' colours, one dot each, in a row (lot E-18): to give them, or to search them.
    Tags(TagRow),
    /// Planned, not available yet.
    Disabled(&'static str),
    Separator,
}

impl MenuItem {
    pub(crate) const fn action(
        label: &'static str,
        keys: Option<&'static str>,
        command: Command,
    ) -> Self {
        Self::Action {
            label,
            keys,
            command,
            danger: false,
            checked: false,
        }
    }

    fn selectable(self) -> bool {
        matches!(self, Self::Action { .. } | Self::Submenu(_) | Self::App(_))
    }
}

/// The open right-click menu.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    /// Top left corner, in the window.
    pub at: Point,
    /// Opened on the selection, or on the background of the listing.
    pub on_selection: bool,
    pub submenu: Option<Sub>,
    /// Entry highlighted from the keyboard, in the menu or in the submenu.
    pub highlight: Option<usize>,
}

/// Status bar message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

/// End of an operation run off the interface thread: text to show and items to select, or
/// the error.
pub type Outcome = Result<(String, Vec<PathBuf>), String>;

/// Which list a finished step goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// Done by the user: undoable, and nothing to redo any more.
    Done,
    /// Undone: it can be redone.
    Undone,
    /// Redone: it can be undone again.
    Redone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Drag,
    Minimize,
    Maximize,
    Close,
}

/// The first state of the menus in the bar: the subscription starts once, whatever it holds.
struct MenubarStart(crate::menubar::State);

impl std::hash::Hash for MenubarStart {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        "menubar".hash(state);
    }
}

/// On Wayland, the messages also carry the surface requests of `iced_exwlshell` (ADR 0029):
/// the window, and later the menus as popups.
#[to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    /// The menus in the bar: served, or an entry clicked there (lot D-36c).
    MenuBar(crate::menubar::Event),
    /// Sherlock's panel beside the files (lot SH-10).
    Sherlock(crate::sherlock::Msg),
    Go(Location),
    Back,
    Forward,
    Up,
    Click(usize),
    RightClick(Option<usize>),
    Sort(Column),
    Search(String),
    /// Enter in the search (lot SH-11): a sentence read as the tokens it names, else the
    /// selection opened; then back to the sentence as typed.
    SearchSubmit,
    SearchAsTyped,
    Run(Command),
    Submenu(Option<Sub>),
    CloseMenu,
    /// A right click while the menu is open: it opens again where the pointer is.
    Reopen,
    /// What a closing menu's entries send: nothing.
    Inert,
    /// Click on the background of the listing.
    Blank,
    /// A view of the folder, from the toolbar's buttons (lot E-13).
    SetView(ViewMode),
    /// The slider of the icons' size, moved, then let go (it is remembered then).
    IconSize(u8),
    IconSizeDone,
    /// The columns view (lot E-13b): the folders above the one shown, read for the listing of
    /// this generation; the content of the folder selected; a click in either.
    Columns(u64, Vec<DirColumn>),
    Peeked(DirColumn),
    ColumnClick(usize, usize),
    PeekClick(usize),
    /// The triangle of a folder in the list, pressed: unfold or fold it (lot E-13d); its items,
    /// read.
    Disclose(PathBuf),
    Unfolded(PathBuf, Vec<Entry>),
    /// The tags written, and how many files refused them (lot E-18).
    TagsWritten(usize),
    /// The sidebar's tags: one searched; one renamed, its name typed and kept.
    ShowTag(usize),
    RenameTag(usize),
    RenameTagInput(String),
    RenameTagSubmit,
    /// A thumbnail made, or that cannot be, for a file as it was (lot E-14).
    Thumbnail(
        PathBuf,
        Option<std::time::SystemTime>,
        Option<iced::widget::image::Handle>,
    ),
    /// The search's tokens (lot E-15): a token's menu, where it looks, all forgotten; what
    /// the walk through the subfolders found.
    TokenMenu(Token),
    /// The toolbar's « Présentation » button: its menu (lot E-15b).
    PresentationMenu,
    SetScope(crate::filter::Scope),
    ClearFilters,
    DeepFound(u64, Vec<Entry>),
    /// The gallery's strip scrolled sideways (lot E-13c).
    StripScrolled(f32),
    Key(keyboard::Event),
    Modifiers(Modifiers),
    /// The pointer, in the window, read by the view itself: it arrives before a press in the
    /// same batch of events, where a subscription's message would come after it.
    Cursor(Point),
    /// The left button went up, wherever the pointer is: a lasso ends.
    Released,
    /// The edge of a column taken by the pointer, to drag (lot E-46).
    ColumnEdge(crate::widths::Edge),
    /// A double click on the edge of a column: it fits its content.
    ColumnFit(crate::widths::Edge),
    Resized(Size),
    /// The window exists (for the start log).
    Opened,
    Scrolled(f32, f32),
    RenameInput(String),
    RenameSubmit,
    ConfirmEmpty,
    CancelEmpty,
    Done(Outcome),
    /// An operation that can be undone is over: its outcome, and its step for the history.
    Stepped(Outcome, Option<crate::undo::Step>, Recorded),
    /// The names a paste would take, found off the interface thread: the items, where they
    /// go, whether they move, and the names already there (lot E-11).
    Taken(Vec<PathBuf>, PathBuf, bool, Vec<String>),
    /// The choice for the taken names; none: the paste is called off.
    TakenChoice(Option<crate::transfer_job::Taken>),
    /// Stop the copy or the move under way.
    StopTransfer,
    Git(PathBuf, Option<Repo>),
    Window(WindowAction),
    /// A frame of the window, during an animation or a measurement.
    Frame(Instant),
    /// The theme of the appearance file, at start then at each change.
    Theme(Theme),
    /// Content of a location, read off the interface thread. The number discards a read
    /// overtaken by a more recent navigation.
    Loaded(u64, Result<Vec<Entry>, ()>),
    /// Preview prepared off the interface thread.
    Preview(PathBuf, Preview, Option<preview::Real>),
    /// A program was started, or could not be.
    Launched(bool),
    /// A program or a launcher was not handed to xdg-open.
    ProgramRefused,
    /// Installed applications and associations, read off the interface thread.
    Catalog(Arc<mime_apps::Catalog>),
    /// Application icons, decoded off the interface thread.
    Icons(Arc<HashMap<String, AppIcon>>),
    /// The icon theme chosen in Control Room (lot PZ-11), `None` for SherlockOS's.
    IconTheme(Option<String>),
    /// Types and icons of files found (lot E-16).
    TypeIcons(type_icons::Found),
    /// Open the selection with this application (desktop id).
    OpenWithApp(String),
    /// The chooser's search field.
    ChooserSearch(String),
    /// Close the chooser.
    CloseChooser,
    /// The chooser's "always" switch.
    Always(bool),
    /// A default application was written to mimeapps.list, or could not be.
    DefaultSet(bool),
    /// Which favourites exist, checked off the interface thread.
    Places(Vec<bool>),
    /// The volumes of the sidebar, as UDisks2 sees them now.
    Devices(Vec<Volume>),
    /// A click on a volume: open it, mounting it first if needed.
    OpenDevice(String),
    /// A right click on a volume.
    DeviceMenu(String),
    /// The eject button beside a volume.
    EjectDevice(String),
    /// Tabs (lot D-27b): a new one on this folder, one closed, one shown, one pressed (to
    /// drag), the pointer over one while dragging, a folder opened in a tab by the middle
    /// button.
    NewTab,
    CloseTab(usize),
    SwitchTab(usize),
    PressTab(usize),
    OverTab(usize),
    MiddleClick(usize),
    /// A right click on a tab: its menu (lot E-37).
    TabMenu(usize),
    /// A place of the sidebar: clicked (with Ctrl, in a new tab), its menu, the middle button
    /// (in a tab behind).
    OpenPlace(Location),
    PlaceMenu(Location),
    PlaceTab(Location),
    /// The folder shown changed, by another program (lot E-09).
    FolderChanged(PathBuf),
    /// The Apple account, as `sherlockos-icloud` says it now (lot IC-07).
    ICloud(crate::icloud::Account),
    /// A request of iCloud's menu was made: the folder is reread to show the new states.
    ICloudAsked,
    /// The file servers of the network, found now (lot E-07).
    Servers(Vec<crate::network::Server>),
    /// A click on a server: connect to it, or open it when it is.
    OpenServer(String),
    /// The eject button beside a connected server.
    EjectServer(String),
    /// « Tous les appareils »: the « Réseau » section shows all its servers, or a few (E-32).
    AllServers(bool),
    /// A right click on a server (lot Q-56).
    ServerMenu(String),
    /// « Se connecter en tant que… » on a server: the sheet, even when the guest gets in.
    LoginAs(String),
    /// A server connected (its folder), or not; disconnected, or not.
    ServerMounted(String, Result<PathBuf, crate::smb::Error>),
    ServerUnmounted(String, Result<(), crate::smb::Error>),
    /// The sheet of a server's name and password: typed, the keyring switch, sent, closed.
    LoginInput(Field, String),
    LoginRemember(bool),
    LoginSubmit,
    LoginCancel,
    /// Servers reached by address (lot E-33).
    Server(ServerMessage),
    /// The local pane of the two panes (lot E-39).
    Side(SideMessage),
    /// The queue of transfers (lot E-40).
    Transfers(TransferMessage),
    /// A saved server changed, starred, removed (lot E-43).
    Host(HostMessage),
    /// An archive extracted beside itself, or why not (lot E-28): the archive, whether into a
    /// folder, the outcome.
    Extracted(PathBuf, bool, archives::Made),
    /// A zip made of the selection, or why not.
    Compressed(archives::Made),
    /// The archive's password sheet: its field, « Extraire », « Annuler ».
    PasswordInput(String),
    PasswordSubmit,
    PasswordCancel,
    /// The « Propriétés » sheet (lot E-29): a folder's size counted, who may do what, whether
    /// a file runs, closed.
    PropertiesCounted(PathBuf, (u64, usize)),
    SetAccess(crate::properties::Who, crate::properties::Access),
    SetExecutable(bool),
    PropertiesClose,
    /// An action on a device is over.
    DeviceDone(DeviceAction, Result<Option<PathBuf>, DeviceError>),
    /// The window's Wayland handles, for drag and drop with the other applications (lot E-03).
    DndReady(Option<crate::dnd::Handles>),
    /// Drag and drop and the clipboard of files, from the Wayland side.
    Dnd(crate::dnd::Event),
    /// Where the sidebar's places are, for the drops on them (lot E-19).
    PlaceBounds(Vec<(drag::Place, iced::Rectangle)>),
    /// The path field: typed, Enter, a suggestion clicked, closed.
    PathInput(String),
    PathSubmit,
    PathPick(usize),
    PathCancel,
    /// Subfolders read for the completion, with the number of the read.
    PathFolders(u64, Option<crate::pathbar::Folders>),
    /// What the typed path leads to: a folder, something else, nothing.
    PathResolved(PathBuf, crate::pathbar::Found),
    /// A window closed: the main one, or a menu's popup (`popup_done`).
    WindowClosed(window::Id),
    /// The pointer came onto a toolbar button whose tooltip is a popup, or left it (E-02c).
    Hover(Option<HintTarget>),
    /// Escape, taken by a focused field: it still closes the path field.
    Escaped,
    /// The menu of the folders folded behind « … », opened or closed.
    Folded(bool),
    /// The completion list scrolled to this offset.
    PathScrolled(f32),
    /// A recent folder clicked in the « Aller au dossier » sheet.
    PathRecent(usize),
    /// The search, folded to its icon in a narrow window, opens.
    OpenSearch,
    /// The bar of the file picker (lot D-75).
    Pick(PickMessage),
}

/// What was asked of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAction {
    Open,
    Unmount,
    Eject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clip {
    Copy,
    Cut,
}

/// The Evidence application.
pub struct App {
    /// The `xdg_toplevel` opened by the Wayland daemon (`shell`); none under winit.
    main: Option<window::Id>,
    /// The popups of the menu and its submenu, on Wayland (`popup`).
    pub(crate) popups: Popups,
    /// The completion list and the tooltip, popups without a grab (lot E-02c), and the button
    /// the pointer rests on.
    pub(crate) unfocused: hint::Unfocused,
    pub(crate) hover: Option<hint::Hover>,
    /// The menus exported to the bar, once served (lot D-36c).
    menubar: Option<crate::menubar::MenuBar>,
    pub(crate) config: Config,
    pub(crate) location: Location,
    history: Vec<Location>,
    future: Vec<Location>,
    /// The whole folder, then what the listing shows (search applied, sorted).
    all: Vec<Entry>,
    pub(crate) entries: Vec<Entry>,
    pub(crate) selection: Selection,
    /// The rectangle being dragged on the background of the listing.
    pub(crate) lasso: Option<Lasso>,
    /// The last frame that scrolled under the lasso.
    lasso_frame: Option<Instant>,
    pub(crate) sort: Sort,
    pub(crate) show_hidden: bool,
    /// Sherlock's panel beside the files and the conversations' service it asks (lot SH-10).
    pub(crate) sherlock_panel: Option<crate::sherlock::Panel>,
    pub(crate) sherlock_client: Option<sherlock_conversations::client::Client>,
    pub(crate) show_preview: bool,
    /// The preview sliding in or out (lot E-08), and the file that remembers it.
    pub(crate) preview_slide: Option<Fade>,
    pub(crate) prefs: Option<PathBuf>,
    /// The edge of a column being dragged (lot E-46); the widths are in `view_memory`.
    pub(crate) resizing: Option<crate::widths::Resize>,
    /// The view shown, the views remembered for each folder, and their file (lot E-13).
    pub(crate) view_mode: ViewMode,
    pub(crate) view_memory: crate::views::Memory,
    views_file: Option<PathBuf>,
    /// The columns above the folder shown, and the one on its right (lot E-13b).
    pub(crate) column_dirs: Vec<DirColumn>,
    pub(crate) peek: Option<DirColumn>,
    /// How far the gallery's strip is scrolled (lot E-13c).
    strip_offset: f32,
    /// The folders unfolded in the list (lot E-13d).
    unfolded: disclose::Unfolded,
    /// The search's tokens, what the walk through the subfolders found, how to stop it, and
    /// the token whose menu is open (lot E-15).
    pub(crate) filters: crate::filter::Filters,
    /// The sentence read as tokens, and the tokens before it (lot SH-11).
    pub(crate) understood: Option<(String, crate::filter::Filters)>,
    deep: Option<Vec<Entry>>,
    deep_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    deep_generation: u64,
    token_menu: Option<Token>,
    /// How the list groups its items, where each group starts, and whether the
    /// « Présentation » menu is the one open (lot E-15b).
    pub(crate) group_by: GroupBy,
    pub(crate) groups: Vec<(usize, &'static str)>,
    presentation_menu: bool,
    /// The thumbnails of the grid and of the gallery (lot E-14).
    pub(crate) thumbnails: thumbnails::Thumbnails,
    /// The large preview is open, and its zoom in or out (lot E-12).
    pub(crate) looking: bool,
    pub(crate) look_fade: Option<Fade>,
    /// The preview was asked for while the width had folded it: it stays, the columns fold.
    pub(crate) preview_pinned: bool,
    pub(crate) search: String,
    pub(crate) repo: Option<Repo>,
    pub(crate) preview: Preview,
    /// What the selected file really is, when its name hides it (audit I-3).
    pub(crate) disguise: Option<preview::Real>,
    clipboard: Option<(Clip, Vec<PathBuf>)>,
    /// Item being renamed and its new name.
    pub(crate) renaming: Option<(PathBuf, String)>,
    pub(crate) menu: Option<Menu>,
    /// The menu unfolding or folding back, and the menu that is closing.
    pub(crate) menu_motion: MenuMotion,
    pub(crate) closing: Option<Closing>,
    pub(crate) confirm_empty: bool,
    pub(crate) notice: Option<Notice>,
    pub(crate) busy: usize,
    pointer: Point,
    /// Presses on the rows, by path, to recognise a double click whatever the first click
    /// changes in the view or a reload in the order of the rows.
    pub(crate) clicks: DoubleClick<PathBuf>,
    modifiers: Modifiers,
    pub(crate) size: Size,
    /// Scroll of the listing and visible height, to keep the cursor in view.
    pub(crate) scroll: (f32, f32),
    probe: Option<Probe>,
    /// Number of the last requested read, items to select when it arrives, and rename to
    /// open then (new folder).
    generation: u64,
    pending: Vec<PathBuf>,
    pending_rename: bool,
    /// The sheet of « Propriétés » opens once the item given is selected (`--properties`).
    pending_properties: bool,
    /// The location just changed: its content will fade in.
    fresh: bool,
    /// Item whose preview is shown or awaited.
    preview_path: Option<PathBuf>,
    /// Time origin of the animations.
    origin: Instant,
    /// Vertical position of the selection highlight, which glides from one row to another.
    pub(crate) highlight: Option<Animation>,
    /// Fade of the content of a folder that opens, and of the preview.
    pub(crate) content_fade: Option<Fade>,
    pub(crate) preview_fade: Option<Fade>,
    /// Volumes of the sidebar, and the one whose menu is open.
    pub(crate) volumes: Vec<Volume>,
    /// iCloud (lot IC-07): the account as the service says it, and whether the sidebar shows
    /// its section (always with the live sources; the tests that show it say so).
    pub(crate) icloud: crate::icloud::Account,
    pub(crate) icloud_section: bool,
    /// Where the photo library stands, read with each listing of Photos iCloud (lot IC-09).
    pub(crate) photos_library: crate::icloud::Library,
    /// The tabs of the window (lot D-27b).
    pub(crate) tabs: tabs::Tabs,
    /// The program a tab moved to a new window runs: Evidence itself, in the application
    /// only (lot E-37).
    pub(crate) evidence_program: Option<PathBuf>,
    /// What can be undone and redone (lot E-10).
    pub(crate) steps: crate::undo::History,
    /// The folder shown changed on disk: reread once nothing is being done in it (a menu, a
    /// rename, a lasso).
    folder_changed: bool,
    /// The copy or move under way, and the paste waiting for a choice on taken names.
    pub(crate) progress: Option<Arc<crate::transfer_job::Progress>>,
    /// The transfers asked, one under way at a time, and whether their list is open (E-40).
    pub(crate) queue: crate::transfer_queue::Queue,
    pub(crate) transfers_open: bool,
    /// The file the transfers left unfinished are kept in for the next start (lot E-44): the
    /// window started without a folder only, as for its tabs; none in the tests.
    pub(crate) transfers_file: Option<PathBuf>,
    /// What was written there last (`None`: no file), the number of the last write, and the
    /// mark of the transfer under way when it was written, with its time.
    transfers_saved: Option<Option<String>>,
    transfers_writes: u64,
    transfers_mark: Option<(u64, usize, Option<PathBuf>)>,
    transfers_saved_at: Option<Instant>,
    pub(crate) pending_paste: Option<(Vec<PathBuf>, PathBuf, bool, Vec<String>)>,
    /// The sheet that asks an archive's password (lot E-28).
    pub(crate) ask_password: Option<AskPassword>,
    /// The « Propriétés » sheet (lot E-29).
    pub(crate) properties: Option<Properties>,
    /// The servers of the network, and the folders of those connected, by host.
    pub(crate) servers: Vec<crate::network::Server>,
    pub(crate) mounted: HashMap<String, PathBuf>,
    /// Whether the « Réseau » section shows all its servers (lot E-32).
    pub(crate) all_servers: bool,
    /// The sheet that asks a server's name and password, its fade, and the last name typed.
    pub(crate) login: Option<Login>,
    pub(crate) login_fade: Option<Fade>,
    /// The dialog that just opened and when: it arrives as every sheet of the desktop does
    /// (`view::sheets`, lot UX-11). Kept once it is in place: it is then drawn at rest.
    pub(crate) dialog_arrived: Option<(crate::view::Dialog, Duration)>,
    login_user: String,
    /// Servers reached by address: the sheet, the connections (lot E-33).
    pub(crate) remote: servers::Servers,
    /// The local pane beside the listing, while the two panes are shown (lot E-39).
    pub(crate) side: Option<Side>,
    device_menu: Option<String>,
    /// The server whose menu is open (lot Q-56).
    server_menu: Option<String>,
    /// Which favourites exist, as last checked off the interface thread.
    pub(crate) available: Vec<bool>,
    /// The trash items shown when the user was asked to empty it: only those are deleted.
    empty_ids: Vec<String>,
    /// Installed applications, file types and associations.
    pub(crate) catalog: Option<Arc<mime_apps::Catalog>>,
    /// Applications of the open « Ouvrir avec » submenu, the default first.
    pub(crate) open_with: Vec<mime_apps::DesktopEntry>,
    /// "Always open this type with the chosen application".
    pub(crate) always: bool,
    /// The sandboxes' command, offered in « Ouvrir avec » when installed (lot L-19).
    pub(crate) sandbox_command: PathBuf,
    /// The sharing agent, and the file that says the card can (lot AD-06): the entry shows
    /// only then, absent rather than greyed out.
    pub(crate) share_command: PathBuf,
    pub(crate) share_marker: Option<PathBuf>,
    /// The chooser of every application is open, with its search.
    pub(crate) chooser: Option<String>,
    /// Application icons, by desktop id.
    pub(crate) icons: Arc<HashMap<String, AppIcon>>,
    /// The icons of the files by their type, from the icon theme (lot E-16).
    pub(crate) type_icons: type_icons::Known,
    /// The icon theme chosen in Control Room, once told (lot PZ-11).
    icon_theme: Option<Option<String>>,
    /// The names of the tags' colours, and where they are kept (lot E-18).
    pub(crate) tag_names: crate::tags::Names,
    pub(crate) tag_names_file: Option<PathBuf>,
    /// The colour being renamed in the sidebar, and the name typed.
    pub(crate) renaming_tag: Option<(usize, String)>,
    /// The theme of the appearance file, shown with a fade.
    pub(crate) theme: ThemeFade,
    /// Drag and drop and the clipboard of files with the other applications (lot E-03).
    pub(crate) dnd: drag::Dnd,
    /// The path field, open or fading out, and how far it has come in.
    pub(crate) path_edit: Option<PathEdit>,
    pub(crate) path_leaving: Option<PathEdit>,
    path_fade: Option<Fade>,
    /// The completion list: what it last showed, kept while it fades out, and its fade.
    pub(crate) suggestions_shown: Vec<String>,
    pub(crate) suggest_fade: Option<Fade>,
    /// The folder the completion last read, and the number of the last read asked.
    folders: Option<crate::pathbar::Folders>,
    folders_generation: u64,
    /// The menu of the folded folders, the completion list's scroll, the folders last
    /// reached by the field (with their labels), and the search opened from its icon.
    pub(crate) folded: FoldedMenu,
    suggest_offset: f32,
    pub(crate) recent: Vec<(PathBuf, String)>,
    pub(crate) search_open: bool,
    /// What was typed on the list to reach an item by its name, and when (lot E-30).
    pub(crate) typed: (String, Option<Instant>),
    /// Evidence as the file picker of the portal (`evidence --choose`, lot D-75).
    pub(crate) picking: Option<Picking>,
}

impl App {
    pub fn new(config: Config) -> (Self, Task<Message>) {
        let built = Instant::now();
        let start = match config.start_trash && config.trash.is_some() {
            true => Location::Trash,
            false => Location::Folder(config.start.clone()),
        };
        let (width, height) = metrics::REFERENCE_WINDOW;
        let icloud_section = config.watch_devices;
        let mut app = Self {
            main: None,
            popups: Popups::default(),
            unfocused: hint::Unfocused::default(),
            hover: None,
            menubar: None,
            config,
            location: start,
            history: Vec::new(),
            future: Vec::new(),
            all: Vec::new(),
            entries: Vec::new(),
            selection: Selection::default(),
            lasso: None,
            lasso_frame: None,
            sort: Sort::default(),
            show_hidden: false,
            sherlock_panel: None,
            sherlock_client: sherlock_app::conversations::client(),
            show_preview: true,
            preview_slide: None,
            prefs: None,
            resizing: None,
            view_mode: ViewMode::List,
            view_memory: crate::views::Memory::default(),
            views_file: None,
            column_dirs: Vec::new(),
            peek: None,
            strip_offset: 0.0,
            unfolded: disclose::Unfolded::new(),
            filters: crate::filter::Filters::default(),
            understood: None,
            deep: None,
            deep_stop: std::sync::Arc::default(),
            deep_generation: 0,
            token_menu: None,
            group_by: GroupBy::None,
            groups: Vec::new(),
            presentation_menu: false,
            thumbnails: thumbnails::Thumbnails::default(),
            looking: false,
            look_fade: None,
            preview_pinned: false,
            search: String::new(),
            repo: None,
            preview: Preview::Info,
            disguise: None,
            clipboard: None,
            renaming: None,
            menu: None,
            menu_motion: MenuMotion::default(),
            closing: None,
            confirm_empty: false,
            notice: None,
            busy: 0,
            pointer: Point::ORIGIN,
            clicks: DoubleClick::default(),
            modifiers: Modifiers::default(),
            size: Size::new(width, height),
            scroll: (0.0, height),
            probe: None,
            generation: 0,
            pending: Vec::new(),
            pending_rename: false,
            pending_properties: false,
            fresh: true,
            preview_path: None,
            origin: Instant::now(),
            highlight: None,
            content_fade: None,
            preview_fade: None,
            volumes: Vec::new(),
            icloud: crate::icloud::Account::default(),
            icloud_section,
            photos_library: crate::icloud::Library::default(),
            tabs: tabs::Tabs::default(),
            evidence_program: crate::menubar::enabled()
                .then(|| std::env::current_exe().ok())
                .flatten(),
            steps: crate::undo::History::default(),
            folder_changed: false,
            progress: None,
            queue: Default::default(),
            transfers_open: false,
            transfers_file: None,
            transfers_saved: None,
            transfers_writes: 0,
            transfers_mark: None,
            transfers_saved_at: None,
            pending_paste: None,
            ask_password: None,
            properties: None,
            servers: Vec::new(),
            mounted: HashMap::new(),
            all_servers: false,
            login: None,
            login_fade: None,
            dialog_arrived: None,
            login_user: String::new(),
            remote: servers::Servers::default(),
            side: None,
            device_menu: None,
            server_menu: None,
            available: Vec::new(),
            empty_ids: Vec::new(),
            catalog: None,
            open_with: Vec::new(),
            always: false,
            sandbox_command: PathBuf::from(SANDBOX_COMMAND),
            share_command: PathBuf::from(SHARE_COMMAND),
            share_marker: std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join("sherlockos-share").join("available")),
            chooser: None,
            icons: Arc::default(),
            type_icons: type_icons::Known::default(),
            icon_theme: None,
            tag_names: crate::tags::Names::default(),
            tag_names_file: None,
            renaming_tag: None,
            theme: ThemeFade::default(),
            dnd: drag::Dnd::default(),
            path_edit: None,
            path_leaving: None,
            path_fade: None,
            suggestions_shown: Vec::new(),
            suggest_fade: None,
            folders: None,
            folders_generation: 0,
            folded: FoldedMenu::default(),
            suggest_offset: 0.0,
            recent: Vec::new(),
            search_open: false,
            typed: (String::new(), None),
            picking: None,
        };
        app.probe = app.config.measure.clone().map(Probe::new);
        // The preview as it was left (lot E-08): a file of a few bytes, read before the first
        // frame so that the window opens as it was.
        app.prefs = app
            .config
            .xdg
            .as_ref()
            .map(|dirs| crate::prefs::path(&dirs.config_home));
        if let Some(file) = app.prefs.as_deref() {
            let settings = crate::prefs::read(file);
            if let Some(shown) = settings.preview {
                app.show_preview = shown;
            }
            app.tabs.always = settings.tab_bar;
            app.tabs.restore = settings.restore_tabs;
        }
        // The tabs of last time, when the application starts without a folder (lot E-37):
        // reopened if the setting allows, then kept for the next launch.
        if crate::session::enabled()
            && let Some(dirs) = &app.config.xdg
        {
            let file = crate::session::path(&dirs.config_home);
            if app.tabs.restore {
                app.restore_tabs(crate::session::read(&file));
            }
            app.tabs.file = Some(file);
        }
        // The transfers left unfinished last time, offered again (lot E-44).
        if crate::session::enabled()
            && let Some(dir) = desktop_config::session::state_dir(|v| std::env::var_os(v))
        {
            app.restore_transfers(crate::transfer_saved::path(&dir));
        }
        // The views chosen folder by folder (lot E-13), read the same way.
        app.views_file = app
            .config
            .xdg
            .as_ref()
            .map(|dirs| crate::views::path(&dirs.config_home));
        if let Some(file) = &app.views_file {
            app.view_memory = crate::views::read(file);
        }
        app.recall_view();
        // The tags' names, and the file of the tags the file systems cannot keep (lot E-18).
        if let Some(dirs) = &app.config.xdg {
            let file = dirs.config_home.join("evidence").join("tags");
            app.tag_names = crate::tags::Names::read(&file);
            app.tag_names_file = Some(file);
            crate::tags::use_store(dirs.data_home.join("evidence").join("tags"));
            // The servers saved are the desktop's vault, shared with Inquiry (lot E-38).
            app.remote.places = Some(crate::hosts::Places::new(
                &dirs.config_home,
                &app.config.home,
            ));
        }
        let hosts = app.read_hosts();
        let task = app.load(&[]);
        let devices = app.refresh_devices();
        let catalog = app.load_catalog();
        let dnd = app.dnd_early();
        crate::startup::step("application built", built.elapsed());
        // A file given to open: selected, and an archive extracted (lot E-28).
        let opened = match app.config.open.clone() {
            Some(file) if REVEAL.get().is_some() => {
                app.pending = vec![file];
                app.pending_properties = REVEAL.get() == Some(&true);
                Task::none()
            }
            Some(file) if crate::archive::is_archive(&file) => app.extract(file, false, None),
            Some(file) => {
                app.pending = vec![file];
                Task::none()
            }
            None => Task::none(),
        };
        // A server's address given: connected, its folder shown (lot E-41).
        let server = match app.config.server.take() {
            Some(address) => app.connect_address(address),
            None => Task::none(),
        };
        (
            app,
            Task::batch([task, devices, catalog, dnd, opened, hosts, server]),
        )
    }

    /// Keyboard, pointer and window size.
    pub fn subscription(&self) -> Subscription<Message> {
        // Frames tick only during an animation or a measurement, never at rest.
        let measuring = self.probe.as_ref().is_some_and(Probe::active);
        let frames = if measuring || self.animating(self.now()) {
            window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        };
        let events = event::listen_with(|event, status, _| match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                Some(Message::Modifiers(modifiers))
            }
            Event::Keyboard(key) if status == event::Status::Ignored => Some(Message::Key(key)),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) => Some(Message::Escaped),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(Message::Released)
            }
            // The side buttons of a mouse, as in every file manager.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => Some(Message::Back),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => {
                Some(Message::Forward)
            }
            Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
            Event::Window(window::Event::Opened { .. }) => Some(Message::Opened),
            // The compositor closed the window (Wayland daemon): the program ends with it.
            _ => None,
        });
        // The folder shown, watched for the changes of other programs (lot E-09); only with
        // the live sources, never in the tests.
        let folder = match &self.location {
            // iCloud Drive sends none either, and its files change state: it is read again every
            // few seconds (lot IC-07).
            Location::Folder(dir) if self.config.watch_devices && crate::icloud::is_icloud(dir) => {
                Subscription::run_with(crate::watch::Watched(dir.clone()), crate::icloud::looks)
                    .map(Message::FolderChanged)
            }
            // A server's folder sends no inotify event: it is reread after each operation.
            Location::Folder(dir)
                if self.config.watch_devices && !crate::remote::is_remote(dir) =>
            {
                Subscription::run_with(crate::watch::Watched(dir.clone()), crate::watch::changes)
                    .map(Message::FolderChanged)
            }
            _ => Subscription::none(),
        };
        // A window closed: the main one ends the program, a menu's popup closes its menu.
        let closed = window::close_events().map(Message::WindowClosed);
        // The Apple account, as `sherlockos-icloud` says it (lot IC-07).
        let icloud = if self.config.watch_devices {
            Subscription::run(crate::icloud::stream).map(Message::ICloud)
        } else {
            Subscription::none()
        };
        let devices = if self.config.watch_devices && self.config.devices.is_some() {
            Subscription::run(crate::udisks::stream).map(Message::Devices)
        } else {
            Subscription::none()
        };
        let appearance = match appearance_config::path() {
            Some(path) => Subscription::batch([
                Subscription::run_with(path.clone(), |path| appearance(path)).map(Message::Theme),
                Subscription::run_with(path, |path| icon_themes(path)).map(Message::IconTheme),
            ]),
            None => Subscription::none(),
        };
        let menubar = if crate::menubar::enabled() {
            let state = self.menubar_state();
            Subscription::run_with(MenubarStart(state), |start| {
                crate::menubar::events(start.0.clone())
            })
            .map(Message::MenuBar)
        } else {
            Subscription::none()
        };
        // The network is listened to only with the live sources (not in the tests).
        let network = if self.config.watch_devices {
            Subscription::run(crate::network::stream).map(Message::Servers)
        } else {
            Subscription::none()
        };
        // The servers gvfs has mounted, by whatever program (lot E-35).
        let mounts = if self.config.watch_devices {
            Subscription::run(crate::remote::mounts_stream)
                .map(|mounts| Message::Server(ServerMessage::Mounts(mounts)))
        } else {
            Subscription::none()
        };
        // The SSH hosts, which Inquiry may change meanwhile (lot E-35).
        let ssh_hosts = match (&self.remote.places, self.config.watch_devices) {
            (Some(places), true) => Subscription::run_with(places.clone(), crate::hosts::stream)
                .map(|hosts| Message::Server(ServerMessage::Hosts(hosts))),
            _ => Subscription::none(),
        };
        Subscription::batch([
            closed,
            events,
            frames,
            folder,
            devices,
            appearance,
            menubar,
            network,
            mounts,
            ssh_hosts,
            icloud,
            self.sherlock_subscription(),
        ])
    }

    /// Asks the Wayland daemon for the window (`shell`), and keeps its id.
    pub fn open_window(
        &mut self,
        settings: iced_exwlshell::actions::IcedXdgWindowSettings,
    ) -> Task<Message> {
        let (id, open) = Message::base_window_open(settings);
        self.main = Some(id);
        open
    }

    /// `act` on the main window: the one opened on Wayland (`shell`), else iced's only window.
    fn on_window(
        &self,
        act: impl Fn(window::Id) -> Task<Message> + Send + 'static,
    ) -> Task<Message> {
        match self.main {
            Some(id) => act(id),
            None => window::latest().and_then(act),
        }
    }

    /// The view of a window of the Wayland daemon: the main window or a popup. Its fields have
    /// the primary selection (lot E-17).
    pub fn view_window(&self, window: window::Id) -> iced::Element<'_, Message> {
        let view = self
            .unfocused_view(window)
            .or_else(|| self.popup_view(window))
            .unwrap_or_else(|| self.view());
        sherlock_ui::primary::primary(view).into()
    }

    /// Window title: the application name only. The folder is shown in the drawn title bar.
    pub fn title(&self) -> String {
        // The picker's window says what it asks (lot D-75).
        if let Some(picking) = &self.picking {
            return picking.title();
        }
        texts::APP_NAME.get().to_owned()
    }

    /// Name of the current folder, for the title bar and the search.
    pub fn location_name(&self) -> String {
        self.name_of(&self.location)
    }

    /// Name of a location: « Accueil », « Corbeille », « Disque », or its folder's name.
    pub fn name_of(&self, location: &Location) -> String {
        match location {
            Location::Trash => texts::TRASH.into(),
            Location::Folder(dir) if *dir == self.config.home => texts::HOME.into(),
            // iCloud Drive at its root, by its name (lot IC-07), and Photos iCloud (IC-09).
            Location::Folder(dir) if crate::icloud::root().as_ref() == Some(dir) => {
                texts::ICLOUD_DRIVE.into()
            }
            Location::Folder(dir) if crate::icloud::photos_root().as_ref() == Some(dir) => {
                texts::ICLOUD_PHOTOS.into()
            }
            // A server's folder at its root: the server's name (lot E-34).
            Location::Folder(dir)
                if let Some((address, mount)) = crate::remote::mount_of(dir)
                    && mount == *dir =>
            {
                address.display()
            }
            Location::Folder(dir) => dir
                .file_name()
                .map_or_else(|| texts::ROOT.into(), |n| n.to_string_lossy().into_owned()),
        }
    }

    /// The panes and columns the window's width leaves room for (lot E-05).
    pub fn panes(&self) -> crate::layout::Panes {
        // The columns show the preview in their last column (lot E-13b): no pane beside.
        // Sherlock's panel takes the preview's place, and its width (lot SH-10).
        let sherlock = self.sherlock_panel.is_some();
        let preview = self.show_preview
            && !sherlock
            && !matches!(self.view_mode, ViewMode::Columns | ViewMode::Gallery);
        let width = self.panes_width();
        let widths = self.view_memory.widths.list;
        if self.dual() {
            return crate::layout::Panes::dual(width, widths);
        }
        crate::layout::Panes::at(width, preview, self.preview_pinned, widths)
    }

    /// The width the panes share: the window's, but Sherlock's panel.
    pub fn panes_width(&self) -> f32 {
        if self.sherlock_panel.is_some() {
            self.size.width - crate::sherlock::WIDTH
        } else {
            self.size.width
        }
    }

    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.future.is_empty()
    }

    /// Shows or hides the preview, sliding, and remembers it off the interface thread.
    fn toggle_preview(&mut self) -> Task<Message> {
        let from = self.preview_level();
        self.show_preview = !self.show_preview;
        self.preview_pinned = false;
        let now = self.now();
        let to = if self.panes().preview { 1.0 } else { 0.0 };
        self.preview_slide = Some(Fade::new(from, to, now, more::PREVIEW_SLIDE));
        self.save_settings()
    }

    /// How far the preview is in, from 0 (hidden) to 1 (shown).
    pub(crate) fn preview_level(&self) -> f32 {
        // What the width leaves room for (E-05), at rest.
        let rest = if self.panes().preview { 1.0 } else { 0.0 };
        self.preview_slide
            .as_ref()
            .map_or(rest, |f| f.value(self.now()))
    }

    /// Opens or closes the large preview, zooming in or out. It opens on one item only.
    fn quick_look(&mut self, open: bool) {
        if open && self.single().is_none() {
            return;
        }
        let now = self.now();
        let from = self.look_level();
        self.looking = open;
        let to = if open { 1.0 } else { 0.0 };
        self.look_fade = Some(Fade::new(from, to, now, more::QUICK_LOOK_ZOOM));
    }

    /// How far the large preview has come in, from 0 to 1.
    pub(crate) fn look_level(&self) -> f32 {
        let rest = if self.looking { 1.0 } else { 0.0 };
        self.look_fade
            .as_ref()
            .map_or(rest, |f| f.value(self.now()))
    }

    /// Animation time.
    pub fn now(&self) -> Duration {
        self.origin.elapsed()
    }

    /// An animation of the application is still running.
    pub fn animating(&self, now: Duration) -> bool {
        let spring = |a: &Option<Animation>, precision| {
            a.as_ref().is_some_and(|a| !a.is_done(now, precision))
        };
        let fade = |f: &Option<Fade>| f.as_ref().is_some_and(|f| !f.is_done(now));
        self.theme.running()
            || self.lasso_speed() != 0.0
            || ((self.menu.is_some() || self.closing.is_some()) && self.menu_motion.running(now))
            || spring(&self.highlight, motion::GEOMETRY_PRECISION)
            || fade(&self.content_fade)
            || fade(&self.preview_fade)
            || self.hint_pending()
            || fade(&self.tabs.fade)
            || fade(&self.login_fade)
            || self.dialog_arriving(now)
            || fade(&self.remote.fade)
            || fade(&self.preview_slide)
            || fade(&self.look_fade)
            || self.progress.is_some()
            || self.dnd_waiting()
            || fade(&self.path_fade)
            || fade(&self.suggest_fade)
            || fade(&self.folded.fade)
            || self
                .path_edit
                .as_ref()
                .and_then(|e| e.shake)
                .is_some_and(|at| now < at + more::PATH_SHAKE)
    }

    /// Sets every animation to its end. For captures.
    pub fn settle(&mut self) {
        let now = self.now();
        self.dialog_arrived = None;
        self.content_fade = None;
        self.preview_fade = None;
        self.preview_slide = None;
        self.look_fade = None;
        self.path_fade = None;
        self.path_leaving = None;
        self.suggest_fade = None;
        self.folded.fade = None;
        if let Some(hover) = &mut self.hover {
            hover.settled = true;
        }
        if let Some(edit) = &mut self.path_edit {
            edit.shake = None;
        }
        self.menu_motion = MenuMotion::default();
        self.closing = None;
        if let Some(over) = &mut self.dnd.over {
            over.steady = true;
        }
        if let Some(target) = self.highlight.as_ref().map(Animation::target) {
            self.highlight = Some(Animation::new(motion::PREVIEW_SPRING, target, target, now));
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        // What the open menu shows, to draw it while it folds back if this message closes it.
        let shown = self.menu.as_ref().map(|menu| Closing {
            menu: menu.clone(),
            items: self.menu_items(menu.on_selection),
            sub: menu
                .submenu
                .map(|s| self.submenu_items(s))
                .unwrap_or_default(),
        });
        // A click or a move elsewhere gives the breadcrumb back, as in Nautilus.
        let elsewhere = matches!(
            message,
            Message::Click(_)
                | Message::Blank
                | Message::RightClick(_)
                | Message::Back
                | Message::Forward
                | Message::Up
                | Message::Go(_)
                | Message::OpenPlace(_)
        );
        if elsewhere && self.path_edit.as_ref().is_some_and(|e| !e.sheet) {
            self.close_path_edit();
        }
        if elsewhere {
            self.folded_menu(false);
        }
        let dialog = self.dialog_open();
        let task = self.handle(message);
        self.dialog_changed(dialog);
        self.sync_menubar();
        // The tabs, kept for the next launch when they changed (lot E-37).
        let task = Task::batch([task, self.save_session()]);
        let now = self.now();
        if self.menu.is_some() {
            self.closing = None;
        } else if shown.is_some() && !std::mem::take(&mut self.popups.dismissed) {
            // Folds back, unless the compositor already took its popup away.
            self.closing = shown;
            self.menu_motion.close(now);
        } else if self.closing.is_some() && self.menu_motion.gone(now) {
            self.closing = None;
        }
        // The highlight follows the item when it is selected alone, in the list.
        let list = self.view_mode == ViewMode::List;
        let target = self
            .selection
            .single()
            .filter(|_| list)
            .map(|i| f64::from(self.row_top(i)));
        match (target, &mut self.highlight) {
            (None, _) => self.highlight = None,
            (Some(y), Some(anim)) if (anim.target() - y).abs() > f64::EPSILON => {
                anim.retarget(now, y)
            }
            (Some(_), Some(_)) => {}
            (Some(y), None) => {
                self.highlight = Some(Animation::new(motion::PREVIEW_SPRING, y, y, now))
            }
        }
        if self.menu.is_none() {
            self.device_menu = None;
            self.token_menu = None;
            self.presentation_menu = false;
            self.server_menu = None;
            self.remote.menu = None;
            self.remote.mark_menu = None;
            self.tabs.menu = None;
            self.tabs.place_menu = None;
            // Closing the menu (or the chooser) forgets the "always" switch.
            if self.chooser.is_none() {
                self.always = false;
            }
        }
        // Nor while files hover over the listing: the folder lit under them stays where it is
        // (lot E-25).
        let reread = if self.folder_changed
            && self.menu.is_none()
            && self.renaming.is_none()
            && self.lasso.is_none()
            && self.dnd.over.is_none()
        {
            self.folder_changed = false;
            self.load(&[])
        } else {
            Task::none()
        };
        let popups = self.sync_popups();
        let peek = self.peek_task();
        let thumbnails = self.thumbnail_tasks();
        let types = self.type_icon_tasks();
        Task::batch([
            task,
            self.preview_task(),
            reread,
            popups,
            peek,
            thumbnails,
            types,
        ])
    }

    /// Requests the preview of the selected item, if it changed.
    fn preview_task(&mut self) -> Task<Message> {
        let wanted = self.single().cloned();
        let path = wanted.as_ref().map(|e| e.path.clone());
        if path == self.preview_path {
            return Task::none();
        }
        self.preview_path.clone_from(&path);
        self.preview = Preview::Info;
        self.disguise = None;
        match (wanted, path) {
            (Some(entry), Some(path)) => Task::perform(
                async move { (preview::load(&entry), preview::disguise(&entry)) },
                move |(preview, disguise)| Message::Preview(path.clone(), preview, disguise),
            ),
            _ => Task::none(),
        }
    }

    /// What the menus in the bar depend on, now.
    pub fn menubar_state(&self) -> crate::menubar::State {
        crate::menubar::State {
            selection: !self.selection.is_empty(),
            in_trash: self.location == Location::Trash,
            show_hidden: self.show_hidden,
            show_preview: self.show_preview,
            sizable_columns: self.sizable_columns(),
            dual: self.dual(),
            ssh_here: self.ssh_here(),
            bookmark: self.bookmark_here().map(|(_, _, kept)| kept),
            can_undo: !self.steps.undo.is_empty(),
            can_redo: !self.steps.redo.is_empty(),
            can_back: self.can_go_back(),
            can_forward: self.can_go_forward(),
            tabs: self.tab_count(),
            tab_bar: self.tabs.always,
            restore_tabs: self.tabs.restore,
            folder_selected: self.location != Location::Trash
                && !self.selected_folders().is_empty(),
            places: self
                .config
                .favorites
                .iter()
                .map(|p| (p.label, p.path.clone()))
                .collect(),
        }
    }

    /// Tells the menus in the bar what changed.
    fn sync_menubar(&self) {
        if let Some(menubar) = &self.menubar {
            menubar.update(self.menubar_state());
        }
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Sherlock(msg) => return self.sherlock(msg),
            Message::MenuBar(crate::menubar::Event::Ready(menubar)) => self.menubar = Some(menubar),
            Message::MenuBar(crate::menubar::Event::Click(action)) => {
                use crate::menubar::Action;
                let message = match action {
                    Action::Run(command) => Message::Run(command),
                    Action::Back => Message::Back,
                    Action::Forward => Message::Forward,
                    Action::Up => Message::Up,
                    Action::Go(Some(path)) => Message::Go(Location::Folder(path)),
                    Action::Go(None) => Message::Go(Location::Trash),
                    Action::Window(action) => Message::Window(action),
                };
                return self.update(message);
            }
            Message::Go(location) => return self.go(location),
            Message::Pick(message) => return self.pick(message),
            Message::SetView(mode) => return self.set_view(mode),
            Message::IconSize(value) => self.set_icon_slider(value),
            Message::IconSizeDone => return self.save_views(),
            Message::Columns(generation, columns) => self.columns_read(generation, columns),
            Message::Peeked(column) => self.peeked(column),
            Message::ColumnClick(depth, index) => return self.column_click(depth, index),
            Message::PeekClick(index) => return self.peek_click(index),
            Message::StripScrolled(x) => self.strip_offset = x,
            Message::Disclose(path) => {
                let open = !self.is_unfolded(&path);
                return self.disclose(path, open);
            }
            Message::Unfolded(dir, children) => self.unfolded_read(dir, children),
            Message::TagsWritten(refused) => self.tags_written(refused),
            Message::ShowTag(color) => {
                self.renaming_tag = None;
                return self.show_tag(color);
            }
            Message::RenameTag(color) => {
                let name = self.tag_names.0.get(color).cloned().unwrap_or_default();
                self.renaming_tag = Some((color, name));
                return Task::batch([
                    iced::widget::operation::focus(tag::TAG_NAME),
                    iced::widget::operation::select_all(tag::TAG_NAME),
                ]);
            }
            Message::RenameTagInput(value) => {
                if let Some((_, typed)) = &mut self.renaming_tag {
                    *typed = value;
                }
            }
            Message::RenameTagSubmit => return self.rename_tag(),
            Message::Thumbnail(path, modified, handle) => {
                self.thumbnail_made(path, modified, handle);
            }
            Message::Back => {
                if let Some(previous) = self.history.pop() {
                    let current = std::mem::replace(&mut self.location, previous);
                    self.future.push(current);
                    return self.reset_and_load(&[]);
                }
            }
            Message::Forward => {
                if let Some(next) = self.future.pop() {
                    let current = std::mem::replace(&mut self.location, next);
                    self.history.push(current);
                    return self.reset_and_load(&[]);
                }
            }
            Message::Up => {
                if let Location::Folder(dir) = &self.location
                    && let Some(parent) = dir.parent()
                {
                    let (child, parent) = (dir.clone(), parent.to_path_buf());
                    return self.go_select(Location::Folder(parent), vec![child]);
                }
            }
            Message::Click(index) => {
                self.menu = None;
                self.renaming = None;
                self.side_activate(false);
                let how = Click::new(self.modifiers.command(), self.modifiers.shift());
                // A press on an item, anywhere on its row or tile, takes it: moved, it becomes
                // a drag out of the window (lot E-03), never a lasso, which starts on the
                // background only, as in the Finder and the Explorer (lot E-21).
                self.lasso = None;
                if !self.dnd_press(index, how) {
                    self.selection.click(index, how);
                }
                // Saving, a file clicked gives its name (lot D-75).
                if self.picking.is_some() {
                    self.pick_clicked();
                }
                // The first click selects, which changes the view: the second is recognised
                // here, not by the row widget, whose state that change may drop.
                let position = (self.pointer.x, self.pointer.y);
                let target = self.entries.get(index).map(|e| e.path.clone());
                if let Some(target) = target
                    && self.clicks.press(target, position, self.now())
                {
                    self.dnd_forget();
                    self.select_only(index);
                    // With Ctrl, a folder opens in a new tab, as with Cmd in the Finder (E-37).
                    if self.modifiers.command() {
                        let folders = self.selected_folders();
                        if !folders.is_empty() && self.location != Location::Trash {
                            return self.open_tabs(folders, true);
                        }
                    }
                    return self.open();
                }
            }
            Message::RightClick(index) => {
                self.renaming = None;
                match index {
                    Some(index) if self.selection.contains(index) => self.selection.point(index),
                    Some(index) => self.select_only(index),
                    None => {}
                }
                if index.is_none() {
                    self.clear_selection();
                }
                self.open_menu(self.pointer);
            }
            Message::Sort(column) => {
                self.sort = self.sort.toggle(column);
                self.refilter();
            }
            Message::SearchSubmit => return self.read_sentence(),
            Message::SearchAsTyped => return self.search_as_typed(),
            Message::Search(text) => {
                self.understood = None;
                self.search = text;
                self.refilter();
                if self.filters.scope == crate::filter::Scope::Subfolders {
                    return self.walk_subfolders();
                }
            }
            Message::PresentationMenu => {
                self.renaming = None;
                self.presentation_menu = true;
                self.open_menu(self.pointer);
            }
            Message::TokenMenu(token) => {
                self.renaming = None;
                self.token_menu = Some(token);
                self.open_menu(self.pointer);
            }
            Message::SetScope(scope) => {
                self.filters.scope = scope;
                return self.walk_subfolders();
            }
            Message::ClearFilters => {
                self.clear_filters();
                self.refilter();
            }
            Message::DeepFound(generation, found) => self.deep_found(generation, found),
            Message::Run(command) => {
                // The "always" switch stays in its open menu, like a check box.
                if !command.keeps_menu() {
                    self.menu = None;
                }
                return self.run(command);
            }
            Message::Submenu(sub) => self.open_submenu(sub, None),
            Message::CloseMenu => self.menu = None,
            Message::Reopen => return self.reopen(),
            Message::Inert => {}
            Message::Blank => {
                self.menu = None;
                self.renaming = None;
                self.side_activate(false);
                // A press on the background may start a lasso; with Ctrl or Shift held, it
                // adds to the selection.
                let base = self.lasso_base();
                self.selection = base.clone();
                let at = self.in_list(self.pointer);
                self.lasso = Some(Lasso::new(at, base));
            }
            Message::Released => {
                self.tabs.dragging = None;
                self.dnd_release();
                self.lasso = None;
                self.lasso_frame = None;
                return self.release_edge();
            }
            Message::ColumnEdge(edge) => self.grab_edge(edge),
            Message::ColumnFit(edge) => return self.fit_edge(edge),
            Message::Key(event) => return self.key(event),
            Message::Modifiers(modifiers) => {
                self.modifiers = modifiers;
                self.dnd_modifiers();
            }
            Message::Cursor(position) => {
                self.pointer = position;
                self.drag_edge();
                self.dnd_moved();
                self.drag_lasso();
            }
            Message::Resized(size) => self.size = size,
            Message::Opened => {
                crate::startup::first(&OPENED, "window opened");
                self.pick_shown();
                return window::latest().and_then(|id| {
                    window::run(id, |window| crate::dnd::handles(window)).map(Message::DndReady)
                });
            }
            Message::DndReady(handles) => return self.dnd_ready(handles),
            Message::Dnd(event) => return self.dnd_event(event),
            Message::PlaceBounds(places) => self.dnd.places = places,
            Message::Scrolled(offset, height) => {
                self.scroll = (offset, height);
                self.drag_lasso();
            }
            Message::RenameInput(name) => {
                if let Some((_, value)) = &mut self.renaming {
                    *value = name;
                }
            }
            Message::RenameSubmit => return self.finish_rename(),
            Message::ConfirmEmpty => {
                self.confirm_empty = false;
                return self.empty_trash();
            }
            Message::CancelEmpty => self.confirm_empty = false,
            Message::Stepped(outcome, step, how) => {
                if let (Ok(_), Some(step)) = (&outcome, step) {
                    match how {
                        Recorded::Done => self.steps.done(step),
                        Recorded::Undone => self.steps.undone(step),
                        Recorded::Redone => self.steps.redone(step),
                    }
                }
                return self.handle(Message::Done(outcome));
            }
            Message::Taken(sources, dest, moving, names) => {
                if names.is_empty() {
                    return self.transfer(
                        sources,
                        dest,
                        moving,
                        crate::transfer_job::Taken::KeepBoth,
                    );
                }
                tracing::info!(
                    taken = names.len(),
                    "names taken where the files go: the user chooses"
                );
                self.pending_paste = Some((sources, dest, moving, names));
            }
            Message::TakenChoice(choice) => {
                if let (Some(taken), Some((sources, dest, moving, _))) =
                    (choice, self.pending_paste.take())
                {
                    return self.transfer(sources, dest, moving, taken);
                }
                self.pending_paste = None;
            }
            Message::StopTransfer => {
                if let Some(progress) = &self.progress {
                    progress.stop();
                }
            }
            Message::Done(outcome) => {
                self.busy = self.busy.saturating_sub(1);
                if self.busy == 0 {
                    self.progress = None;
                }
                let select = match outcome {
                    // A quiet operation (rename, new folder) leaves no message behind.
                    Ok((text, select)) => {
                        self.notice = (!text.is_empty()).then_some(Notice { text, error: false });
                        select
                    }
                    Err(text) => {
                        self.pending_rename = false;
                        self.notice = Some(Notice { text, error: true });
                        Vec::new()
                    }
                };
                // The local pane may have taken or given files (lot E-39).
                return Task::batch([self.load(&select), self.side_read()]);
            }
            Message::Git(dir, repo) => {
                if self.location == Location::Folder(dir) {
                    self.repo = repo;
                    self.apply_repo();
                    self.refilter();
                }
            }
            Message::Frame(now) => {
                self.theme.tick(now);
                let spring = self.dnd_spring();
                let kept = self.save_running_transfer();
                return Task::batch([spring, self.frame(now), kept]);
            }
            Message::Theme(theme) => self.theme.set(theme, Instant::now()),
            Message::Devices(volumes) => {
                crate::startup::first(&DEVICES, "devices read");
                self.volumes = volumes;
            }
            Message::Places(available) => self.available = available,
            Message::Catalog(catalog) => {
                crate::startup::first(&CATALOG, "applications read");
                self.catalog = Some(catalog.clone());
                // The picker's filters by type can now be applied (lot D-75).
                if self.picking.is_some() {
                    self.refilter();
                }
                // The types and icons are found again with what was read (lot E-16).
                self.type_icons.reset();
                return Task::perform(
                    async move { Arc::new(crate::icons::load_all(&catalog)) },
                    Message::Icons,
                );
            }
            Message::Icons(icons) => self.icons = icons,
            // Another icon theme (lot PZ-11): the applications' icons are found again, as when
            // they are read again; not for the one told at start.
            Message::IconTheme(theme) => {
                let before = self.icon_theme.replace(theme.clone());
                if before.is_some_and(|b| b != theme)
                    && let Some(catalog) = self.catalog.clone()
                {
                    return self.update(Message::Catalog(catalog));
                }
            }
            Message::TypeIcons(found) => self.type_icons_found(found),
            Message::OpenWithApp(id) => {
                self.menu = None;
                self.chooser = None;
                return self.open_with_app(&id);
            }
            Message::ChooserSearch(text) => self.chooser = Some(text),
            Message::CloseChooser => self.chooser = None,
            Message::Always(on) => self.always = on,
            Message::DefaultSet(written) => {
                if written {
                    return self.load_catalog();
                }
                self.notice = Some(Notice {
                    text: texts::DEFAULT_NOT_SAVED.into(),
                    error: true,
                });
            }
            Message::ProgramRefused => {
                self.notice = Some(Notice {
                    text: texts::IS_PROGRAM.into(),
                    error: true,
                });
            }
            Message::Launched(started) => {
                if !started {
                    self.notice = Some(Notice {
                        text: texts::CANNOT_OPEN.into(),
                        error: true,
                    });
                }
            }
            Message::OpenDevice(id) => return self.device(DeviceAction::Open, id),
            Message::EjectDevice(id) => return self.device(DeviceAction::Eject, id),
            Message::DeviceMenu(id) => {
                self.renaming = None;
                self.device_menu = Some(id);
                self.open_menu(self.pointer);
            }
            Message::DeviceDone(action, result) => return self.device_done(action, result),
            Message::NewTab => return self.tab_command(Command::NewTab),
            Message::TabMenu(index) => {
                self.renaming = None;
                self.tabs.menu = Some(index);
                self.open_menu(self.pointer);
            }
            Message::OpenPlace(place) => return self.open_place(place),
            Message::PlaceMenu(place) => {
                self.renaming = None;
                self.tabs.place_menu = Some(place);
                self.open_menu(self.pointer);
            }
            Message::PlaceTab(place) => return self.open_tabs(vec![place], false),
            Message::CloseTab(index) => return self.close_tab(index),
            Message::SwitchTab(index) => return self.switch_tab(index),
            Message::PressTab(index) => {
                self.tabs.dragging = Some(index);
                return self.switch_tab(index);
            }
            Message::OverTab(index) => self.drag_tab(index),
            Message::MiddleClick(index) => {
                if let Some(entry) = self.entries.get(index)
                    && entry.kind == Kind::Folder
                    && self.location != Location::Trash
                {
                    let folder = Location::Folder(entry.path.clone());
                    return self.open_tabs(vec![folder], false);
                }
            }
            Message::Servers(servers) => self.servers = servers,
            Message::OpenServer(host) => return self.open_server(&host),
            Message::EjectServer(host) => return self.eject_server(&host),
            Message::AllServers(all) => self.all_servers = all,
            Message::ServerMenu(host) => {
                self.renaming = None;
                self.server_menu = Some(host);
                self.open_menu(self.pointer);
            }
            Message::LoginAs(host) => self.ask_login(host),
            Message::ServerMounted(host, result) => return self.server_mounted(host, result),
            Message::ServerUnmounted(host, result) => self.server_unmounted(&host, result),
            Message::LoginInput(field, value) => self.login_input(field, value),
            Message::LoginRemember(on) => self.login_remember(on),
            Message::LoginSubmit => return self.login_submit(),
            Message::LoginCancel => self.login = None,
            Message::Server(message) => return self.server_message(message),
            Message::Side(message) => return self.side_message(message),
            Message::Transfers(message) => return self.transfer_message(message),
            Message::Host(message) => return self.host_message(message),
            Message::Extracted(archive, into_folder, made) => {
                return self.archive_done(made, Some((archive, into_folder)));
            }
            Message::Compressed(made) => return self.archive_done(made, None),
            Message::PasswordInput(text) => self.password_input(text),
            Message::PasswordSubmit => return self.password_submit(),
            Message::PasswordCancel => self.ask_password = None,
            Message::PropertiesCounted(path, counted) => self.properties_counted(path, counted),
            Message::SetAccess(who, access) => self.set_access(who, access),
            Message::SetExecutable(on) => self.set_executable(on),
            Message::PropertiesClose => self.close_properties(),
            Message::PathInput(text) => return self.path_input(text),
            Message::PathSubmit => return self.path_submit(),
            Message::PathPick(index) => return self.path_pick(index),
            Message::PathCancel => self.close_path_edit(),
            Message::PathFolders(generation, folders) => {
                return self.path_folders(generation, folders);
            }
            Message::PathResolved(path, found) => return self.path_resolved(path, found),
            Message::Escaped => {
                // In the picker, Escape in its name's field (or in the search, emptied) cancels.
                let open = self.path_edit.is_some()
                    || self.remote.renaming_mark.is_some()
                    || self.login.is_some()
                    || self.ask_password.is_some()
                    || self.properties.is_some();
                // Escape in the search of the « Serveurs » page leaves the page (lot E-38).
                if !open
                    && self.remote.sheet.is_none()
                    && self.remote.confirm_delete.is_none()
                    && self.remote.editing.is_none()
                    && self.remote.confirm_remove.is_none()
                    && self.remote.page.take().is_some()
                {
                    return Task::none();
                }
                if !open && let Some(task) = self.pick_escape() {
                    return task;
                }
                self.close_path_edit();
                self.login = None;
                self.remote.sheet = None;
                self.remote.confirm_delete = None;
                self.remote.editing = None;
                self.remote.confirm_remove = None;
                self.remote.renaming_mark = None;
                self.ask_password = None;
                self.close_properties();
                self.folded_menu(false);
            }
            Message::Folded(open) => self.folded_menu(open),
            Message::Hover(target) => self.hover(target),
            Message::PathScrolled(offset) => self.suggest_offset = offset,
            Message::PathRecent(index) => return self.path_recent(index),
            Message::OpenSearch => {
                self.search_open = true;
                return operation::focus(SEARCH);
            }
            Message::FolderChanged(dir) => {
                if self.location == Location::Folder(dir) {
                    self.folder_changed = true;
                }
            }
            Message::ICloud(account) => return self.icloud_changed(account),
            Message::ICloudAsked => {
                if self.in_icloud() {
                    self.folder_changed = true;
                }
            }
            Message::Loaded(generation, result) => {
                crate::startup::first(&LISTED, "folder listed");
                if generation == self.generation {
                    return self.loaded(result);
                }
            }
            Message::Preview(path, preview, disguise) => {
                if self.preview_path.as_ref() == Some(&path) {
                    self.preview = preview;
                    self.disguise = disguise;
                    self.preview_fade = Some(Fade::new(0.0, 1.0, self.now(), motion::FADE));
                }
            }
            // Closing the window ends the program, whichever runtime holds it: the Wayland
            // daemon would otherwise go on with no window.
            Message::Window(WindowAction::Close) if self.picking.is_some() => {
                return self.pick_finish(None);
            }
            Message::Window(WindowAction::Close) => return iced::exit(),
            Message::Window(action) => {
                return self.on_window(move |id| match action {
                    WindowAction::Drag => window::drag(id),
                    WindowAction::Minimize => window::minimize(id, true),
                    WindowAction::Maximize => window::toggle_maximize(id),
                    WindowAction::Close => window::close(id),
                });
            }
            Message::WindowClosed(id) => {
                if self.main.is_none_or(|main| main == id) {
                    // The picker closed by the compositor: cancelled.
                    if self.picking.is_some() {
                        return self.pick_finish(None);
                    }
                    return iced::exit();
                }
                self.popup_closed(id);
            }
            // The surface requests of `iced_exwlshell`, which its runtime takes before `update`.
            _ => {}
        }
        Task::none()
    }

    fn frame(&mut self, now: Instant) -> Task<Message> {
        // A finished animation is dropped: the frame subscription stops.
        let t = self.now();
        // A lasso held near an edge of the listing scrolls it, at a pace in pixels per second
        // whatever the frame rate.
        let speed = self.lasso_speed();
        let last = if speed == 0.0 {
            self.lasso_frame.take()
        } else {
            self.lasso_frame.replace(now)
        };
        let step = last.map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
        let step = step
            .min(sherlock_ui::evidence::LASSO_LONGEST_STEP)
            .as_secs_f32();
        let scroll = if speed == 0.0 || step == 0.0 {
            Task::none()
        } else {
            let by = scrollable::AbsoluteOffset {
                x: 0.0,
                y: speed * step,
            };
            operation::scroll_by(LIST, by)
        };
        if self.content_fade.as_ref().is_some_and(|f| f.is_done(t)) {
            self.content_fade = None;
        }
        if self.preview_fade.as_ref().is_some_and(|f| f.is_done(t)) {
            self.preview_fade = None;
        }
        if self.preview_slide.as_ref().is_some_and(|f| f.is_done(t)) {
            self.preview_slide = None;
        }
        if self.path_fade.as_ref().is_some_and(|f| f.is_done(t)) {
            self.path_fade = None;
            self.path_leaving = None;
        }
        if self.suggest_fade.as_ref().is_some_and(|f| f.is_done(t)) {
            self.suggest_fade = None;
        }
        if self.folded.fade.as_ref().is_some_and(|f| f.is_done(t)) {
            self.folded.fade = None;
        }
        let Some(probe) = &mut self.probe else {
            return scroll;
        };
        let target = Location::Folder(probe.target.clone());
        let loaded = self.location == target && !self.entries.is_empty();
        match probe.frame(now, loaded) {
            Step::Open if self.config.maximized => Task::batch([
                self.go(target),
                self.on_window(|id| window::maximize(id, true)),
            ]),
            Step::Open => self.go(target),
            Step::Scroll => operation::scroll_by(
                LIST,
                scrollable::AbsoluteOffset {
                    x: 0.0,
                    y: crate::probe::SCROLL_STEP,
                },
            ),
            Step::Select => {
                let next = self.selection.cursor().map_or(0, |c| c + 1);
                self.move_cursor(next % self.entries.len().max(1), false)
            }
            Step::Wait | Step::Idle => Task::none(),
            Step::Exit => iced::exit(),
        }
    }

    // Devices.

    /// How many items the open "empty the trash" question is about.
    pub fn empty_ids_len(&self) -> usize {
        self.empty_ids.len()
    }

    /// The volume whose menu is open.
    fn menu_volume(&self) -> Option<&Volume> {
        let id = self.device_menu.as_ref()?;
        self.volumes.iter().find(|v| &v.id == id)
    }

    /// Asks the source for the volumes, off the interface thread.
    fn refresh_devices(&self) -> Task<Message> {
        match self.config.devices.clone() {
            Some(source) => Task::perform(async move { source.volumes() }, |result| {
                Message::Devices(result.unwrap_or_default())
            }),
            None => Task::none(),
        }
    }

    /// Opens, unmounts or ejects a volume. Opening a mounted volume only navigates.
    fn device(&mut self, action: DeviceAction, id: String) -> Task<Message> {
        let Some(volume) = self.volumes.iter().find(|v| v.id == id).cloned() else {
            return Task::none();
        };
        let Some(source) = self.config.devices.clone() else {
            return Task::none();
        };
        match action {
            DeviceAction::Open if volume.locked => {
                return self.device_done(action, Err(DeviceError::Locked));
            }
            DeviceAction::Open => {
                if let Some(point) = volume.mount_point {
                    return self.go(Location::Folder(point));
                }
            }
            DeviceAction::Unmount | DeviceAction::Eject => {
                // Leave the volume before it goes away.
                if let (Some(point), Location::Folder(dir)) = (&volume.mount_point, &self.location)
                    && dir.starts_with(point)
                {
                    let home = self.config.home.clone();
                    let _ = self.go(Location::Folder(home));
                }
            }
        }
        self.busy += 1;
        Task::perform(
            async move {
                match action {
                    DeviceAction::Open => source.mount(&id).map(Some),
                    DeviceAction::Unmount => source.unmount(&id).map(|()| None),
                    DeviceAction::Eject => source.eject(&id).map(|()| None),
                }
            },
            move |result| Message::DeviceDone(action, result),
        )
    }

    fn device_done(
        &mut self,
        action: DeviceAction,
        result: Result<Option<PathBuf>, DeviceError>,
    ) -> Task<Message> {
        self.busy = self.busy.saturating_sub(1);
        let refresh = self.refresh_devices();
        match result {
            Ok(Some(point)) => {
                let go = self.go(Location::Folder(point));
                Task::batch([go, refresh])
            }
            Ok(None) => {
                let text = match action {
                    DeviceAction::Eject => texts::EJECTED,
                    _ => texts::UNMOUNTED,
                };
                self.notice = Some(Notice {
                    text: text.into(),
                    error: false,
                });
                refresh
            }
            Err(error) => {
                tracing::warn!(?error, "device action refused");
                self.notice = Some(Notice {
                    text: error.to_string(),
                    error: true,
                });
                refresh
            }
        }
    }

    // Navigation.

    fn go(&mut self, location: Location) -> Task<Message> {
        self.go_select(location, Vec::new())
    }

    fn go_select(&mut self, location: Location, select: Vec<PathBuf>) -> Task<Message> {
        // A place chosen leaves the « Serveurs » page, the folder it showed over included.
        self.remote.page = None;
        if location == self.location {
            return Task::none();
        }
        let previous = std::mem::replace(&mut self.location, location);
        self.history.push(previous);
        self.future.clear();
        self.reset_and_load(&select)
    }

    fn reset_and_load(&mut self, select: &[PathBuf]) -> Task<Message> {
        self.remote.page = None;
        self.search.clear();
        self.clear_filters();
        self.search_open = false;
        self.clear_selection();
        self.repo = None;
        self.notice = None;
        self.fresh = true;
        self.scroll.0 = 0.0;
        self.unfolded.clear();
        self.recall_view();
        let load = self.load(select);
        Task::batch([
            load,
            operation::scroll_to(LIST, scrollable::AbsoluteOffset { x: 0.0, y: 0.0 }),
        ])
    }

    /// Rereads the location, keeps the selection (or selects `select`), and requests the git
    /// status off the interface thread.
    fn load(&mut self, select: &[PathBuf]) -> Task<Message> {
        self.menu = None;
        self.renaming = None;
        self.pending = if select.is_empty() {
            self.selected_paths()
        } else {
            select.to_vec()
        };
        self.generation += 1;
        let generation = self.generation;
        let location = self.location.clone();
        let hidden = self.show_hidden;
        let trash = self.config.trash.clone();
        let listing = Task::perform(
            async move { read_location(&location, hidden, trash.as_ref()) },
            move |result| Message::Loaded(generation, result),
        );
        // No git on a server: it would read every folder up to the root over the network.
        let git = match self.location.clone() {
            Location::Folder(dir)
                if !crate::remote::is_remote(&dir) && !crate::icloud::is_icloud(&dir) =>
            {
                let target = dir.clone();
                Task::perform(async move { git::status(&target) }, move |repo| {
                    Message::Git(dir.clone(), repo)
                })
            }
            Location::Folder(_) | Location::Trash => Task::none(),
        };
        let places: Vec<PathBuf> = self
            .config
            .favorites
            .iter()
            .map(|p| p.path.clone())
            .collect();
        let check = Task::perform(
            async move { places.iter().map(|p| p.is_dir()).collect() },
            Message::Places,
        );
        // The folders above it, in the columns view (lot E-13b).
        let columns = self.load_columns();
        let unfolded = self.reread_unfolded();
        Task::batch([listing, git, check, columns, unfolded])
    }

    /// The content of the location has arrived.
    fn loaded(&mut self, result: Result<Vec<Entry>, ()>) -> Task<Message> {
        // Where the photo library stands, for its banner (lot IC-09): the mount's own
        // attribute, answered without Apple.
        if self.in_photos() {
            self.photos_library = crate::icloud::library();
        }
        match result {
            Ok(entries) => self.all = entries,
            // iCloud Drive without an account is not mounted: its card says why (IC-07).
            Err(()) if self.icloud_card_shown() => self.all.clear(),
            Err(()) => {
                self.all.clear();
                self.notice = Some(Notice {
                    text: texts::UNREADABLE.into(),
                    error: true,
                });
                // A share the guest may not read: the sheet asks for a name (lot Q-56).
                if let Some(host) = self.server_of_location() {
                    self.ask_login(host);
                }
            }
        }
        self.apply_repo();
        self.refilter();
        let pending = std::mem::take(&mut self.pending);
        self.select_paths(&pending);
        // The gallery always shows an item large (lot E-13c).
        if self.view_mode == ViewMode::Gallery
            && self.selection.is_empty()
            && !self.entries.is_empty()
        {
            self.select_only(0);
        }
        if std::mem::take(&mut self.fresh) {
            self.highlight = None;
            self.content_fade = Some(Fade::new(0.0, 1.0, self.now(), motion::FADE));
        }
        if std::mem::take(&mut self.pending_rename) {
            return self.start_rename();
        }
        if std::mem::take(&mut self.pending_properties) && !self.selection.is_empty() {
            return self.open_properties();
        }
        Task::none()
    }

    fn apply_repo(&mut self) {
        for entry in &mut self.all {
            entry.git = self.repo.as_ref().and_then(|repo| repo.status(&entry.name));
        }
    }

    /// Applies the search and the sort, keeping the selection.
    fn refilter(&mut self) {
        let keep = self.selected_paths();
        let needle = self.search.to_lowercase();
        // The subfolders' items too, once the walk found them (lot E-15).
        let base = match &self.deep {
            Some(found) if self.filters.scope == crate::filter::Scope::Subfolders => found,
            _ => &self.all,
        };
        let now = std::time::SystemTime::now();
        let midnight = crate::filter::midnight(now);
        self.entries = base
            .iter()
            .filter(|e| needle.is_empty() || e.labels.lower.contains(&needle))
            .filter(|e| self.filters.keep(e, now, midnight))
            .filter(|e| self.pick_shows(e))
            .cloned()
            .collect();
        listing::sort(&mut self.entries, self.sort);
        // The unfolded folders' items under each (lot E-13d); not while searching.
        let searching = !needle.is_empty() || self.filters.any();
        let grouping = self.group_by != GroupBy::None && self.view_mode == ViewMode::List;
        if !searching && !grouping && self.view_mode == ViewMode::List && !self.unfolded.is_empty()
        {
            let top = std::mem::take(&mut self.entries);
            self.entries = disclose::flatten(top, &self.unfolded);
        }
        // In groups, each under its header (lot E-15b): the list only.
        self.groups = if grouping {
            groups::arrange(&mut self.entries, self.group_by)
        } else {
            Vec::new()
        };
        self.select_paths(&keep);
    }

    // Selection.

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .map(|e| e.path.clone())
            .collect()
    }

    fn select_paths(&mut self, paths: &[PathBuf]) {
        let found = self.entries.iter().enumerate();
        let found = found
            .filter(|(_, e)| paths.contains(&e.path))
            .map(|(i, _)| i);
        self.selection.set(found);
    }

    fn select_only(&mut self, index: usize) {
        self.selection.only(index);
    }

    fn clear_selection(&mut self) {
        self.selection.clear();
        self.lasso = None;
    }

    /// The selected item, if it is alone.
    pub fn single(&self) -> Option<&Entry> {
        self.selection.single().and_then(|i| self.entries.get(i))
    }

    /// Moves the cursor from the keyboard, alone or extending the selection from its anchor
    /// (Shift), and keeps the row visible.
    /// Whether a name is being typed: the last key less than `TYPE_AHEAD_PAUSE` ago.
    fn typing(&self) -> bool {
        self.typed
            .1
            .is_some_and(|at| at.elapsed() < more::TYPE_AHEAD_PAUSE)
            && !self.typed.0.is_empty()
    }

    /// Adds `text` to the name being typed and selects the first item whose name starts with
    /// it, case and accents aside. The same letter again goes to the next item with it, as in
    /// the Explorer and Dolphin.
    fn type_ahead(&mut self, text: &str) -> Task<Message> {
        if !self.typing() {
            self.typed.0.clear();
        }
        self.typed.0.push_str(text);
        self.typed.1 = Some(Instant::now());
        let typed = fold(&self.typed.0);
        let mut letters = typed.chars();
        let first = letters.next();
        let repeated = first.is_some_and(|f| typed.chars().count() > 1 && letters.all(|c| c == f));
        let names: Vec<String> = self.entries.iter().map(|e| fold(&e.name)).collect();
        let found = if repeated {
            // « aaa »: the next item starting with « a », from the one selected.
            let prefix = first.map(String::from).unwrap_or_default();
            let from = self.selection.cursor().map_or(0, |c| c + 1);
            (from..names.len())
                .chain(0..from)
                .find(|&i| names[i].starts_with(&prefix))
        } else {
            names.iter().position(|n| n.starts_with(&typed))
        };
        match found {
            Some(index) => self.move_cursor(index, false),
            None => Task::none(),
        }
    }

    fn move_cursor(&mut self, to: usize, extend: bool) -> Task<Message> {
        if self.entries.is_empty() {
            return Task::none();
        }
        let index = to.min(self.entries.len() - 1);
        if extend {
            self.selection.extend_to(index);
        } else {
            self.select_only(index);
        }
        if self.view_mode == ViewMode::Gallery {
            return self.reveal_in_strip(index);
        }
        let (top, row) = self.item_span(index);
        let (offset, height) = self.scroll;
        let y = if top < offset {
            top
        } else if top + row > offset + height {
            top + row - height
        } else {
            return Task::none();
        };
        operation::scroll_to(LIST, scrollable::AbsoluteOffset { x: 0.0, y })
    }

    // Lasso.

    /// Top left corner of the listing's rows in the window, below its column headers.
    fn list_origin(&self) -> Point {
        // The tab bar, when shown, pushes the listing down (D-27b).
        let tabs = match self.tab_bar_level() {
            level if level > 0.0 => (more::TAB_BAR_HEIGHT * level).round() + metrics::BORDER_WIDTH,
            _ => 0.0,
        };
        Point::new(
            self.panes().left_width() + metrics::LIST_PADDING,
            metrics::TITLE_BAR_HEIGHT
                + metrics::TOOLBAR_HEIGHT
                + metrics::LIST_HEADER_HEIGHT
                + 3.0 * metrics::BORDER_WIDTH
                + tabs
                + self.filter_bar_height()
                + self.icloud_banner_height(),
        )
    }

    /// Height of the visible part of the listing.
    pub(crate) fn list_height(&self) -> f32 {
        let below = metrics::BORDER_WIDTH + metrics::STATUS_BAR_HEIGHT;
        self.size.height - self.list_origin().y - below
    }

    /// A point of the window in the content of the listing, scroll included.
    fn in_list(&self, at: Point) -> (f32, f32) {
        let origin = self.list_origin();
        (at.x - origin.x, at.y - origin.y + self.scroll.0)
    }

    /// What a lasso starting now keeps: the selection with Ctrl or Shift held, else nothing.
    fn lasso_base(&self) -> Selection {
        if self.modifiers.command() || self.modifiers.shift() {
            self.selection.clone()
        } else {
            Selection::default()
        }
    }

    /// The lasso follows the pointer, and selects the rows it crosses once it is a drag.
    fn drag_lasso(&mut self) {
        let end = self.in_list(self.pointer);
        let count = self.entries.len();
        let Some(lasso) = &mut self.lasso else {
            return;
        };
        lasso.end = end;
        let (dx, dy) = (end.0 - lasso.start.0, end.1 - lasso.start.1);
        lasso.dragging |= dx.hypot(dy) > sherlock_ui::evidence::LASSO_THRESHOLD;
        if lasso.dragging {
            let lasso = lasso.clone();
            let (top, row) = (metrics::LIST_TOP_GAP, metrics::LIST_ROW_HEIGHT);
            self.selection = match self.view_mode {
                // The gallery has no lasso: its strip is a single line.
                ViewMode::Gallery => lasso.base.clone(),
                ViewMode::Icons => lasso.selection_with(&self.tiles_in(lasso.rect())),
                // In groups, the items of the rows crossed, headers left out (lot E-15b).
                _ if self.grouped() => {
                    let (_, y, _, h) = lasso.rect();
                    let first = ((y - top) / row).floor().max(0.0) as usize;
                    let last = ((y + h - top) / row).floor().max(0.0) as usize;
                    let crossed: Vec<usize> =
                        (first..=last).filter_map(|r| self.item_of_row(r)).collect();
                    lasso.selection_with(&crossed)
                }
                _ => lasso.selection(top, row, count),
            };
        }
    }

    /// How fast the listing scrolls, in pixels per second, under a lasso held near one of its
    /// edges.
    /// Files hovering near those edges scroll it too, inside the listing only: a folder out of
    /// sight can be reached (lot E-27).
    pub(crate) fn lasso_speed(&self) -> f32 {
        let origin = self.list_origin();
        let y = if self.lasso.as_ref().is_some_and(|l| l.dragging) {
            self.pointer.y - origin.y
        } else if let Some(at) = self.dnd_hover()
            && at.x >= origin.x
            && (0.0..=self.list_height()).contains(&(at.y - origin.y))
        {
            at.y - origin.y
        } else {
            return 0.0;
        };
        let (offset, height) = (self.scroll.0, self.list_height());
        let content = self.content_height();
        let speed = edge_scroll(
            y,
            height,
            sherlock_ui::evidence::LASSO_EDGE,
            sherlock_ui::evidence::LASSO_SCROLL,
        );
        // Nothing left to scroll that way.
        let room = if speed < 0.0 {
            offset
        } else {
            content - height - offset
        };
        if room > 0.5 { speed } else { 0.0 }
    }

    // Right-click menu.

    /// Menu entries: on the selection or on the background, in a folder or the trash.
    pub fn menu_items(&self, on_selection: bool) -> Vec<MenuItem> {
        use MenuItem::{Action, Separator, Submenu};
        if let Some(token) = self.token_menu {
            return self.token_items(token);
        }
        if let Some(items) = self.tab_menu_items() {
            return items;
        }
        if self.presentation_menu {
            return vec![
                Submenu(Sub::SortBy),
                Submenu(Sub::GroupBy),
                Submenu(Sub::View),
            ];
        }
        if let Some(items) = self.host_menu_items() {
            return items;
        }
        if let Some(items) = self.mark_menu_items() {
            return items;
        }
        if let Some(host) = &self.server_menu {
            let server = self.servers.iter().find(|s| &s.host == host);
            let mut items = vec![MenuItem::action(
                texts::OPEN.get(),
                None,
                Command::ServerOpen,
            )];
            // Over SMB, as someone; over SFTP, by the sheet (lot E-35).
            if !server.is_some_and(|s| s.sftp_only) {
                items.push(MenuItem::action(
                    texts::LOGIN_AS.get(),
                    None,
                    Command::ServerLoginAs,
                ));
            }
            if server.is_some_and(|s| s.sftp.is_some() && !s.sftp_only) {
                items.push(MenuItem::action(
                    texts::CONNECT_SFTP.get(),
                    None,
                    Command::ServerSftp,
                ));
            }
            if self.mounted.contains_key(host) {
                items.insert(1, Self::open_in_tab_item());
                items.push(Separator);
                items.push(MenuItem::action(
                    texts::EJECT.get(),
                    None,
                    Command::ServerEject,
                ));
            }
            return items;
        }
        if let Some(volume) = self.menu_volume() {
            let open = if volume.mount_point.is_some() {
                texts::OPEN
            } else {
                texts::MOUNT
            };
            let mut items = vec![MenuItem::action(open.get(), None, Command::DeviceOpen)];
            if volume.mount_point.is_some() {
                items.push(Self::open_in_tab_item());
            }
            if volume.mount_point.is_some() || volume.ejectable {
                items.push(Separator);
            }
            if volume.mount_point.is_some() {
                items.push(MenuItem::action(
                    texts::UNMOUNT.get(),
                    None,
                    Command::DeviceUnmount,
                ));
            }
            if volume.ejectable {
                items.push(MenuItem::action(
                    texts::EJECT.get(),
                    None,
                    Command::DeviceEject,
                ));
            }
            return items;
        }
        // Files copied here, or in another application (the session's clipboard, lot E-25).
        let paste = match self.clipboard.is_some() || self.dnd.session_files {
            true => MenuItem::action(
                texts::PASTE.get(),
                Some(texts::KEY_PASTE.get()),
                Command::Paste,
            ),
            false => MenuItem::Disabled(texts::PASTE.get()),
        };
        let empty = Action {
            label: texts::EMPTY_TRASH.get(),
            keys: None,
            command: Command::EmptyTrash,
            danger: true,
            checked: false,
        };
        match (&self.location, on_selection) {
            (Location::Trash, true) => vec![
                MenuItem::action(texts::RESTORE.get(), None, Command::Restore),
                Separator,
                empty,
            ],
            (Location::Trash, false) => vec![empty],
            (Location::Folder(_), true) => {
                let mut items = vec![
                    MenuItem::action(
                        texts::OPEN.get(),
                        Some(texts::KEY_OPEN.get()),
                        Command::Open,
                    ),
                    Submenu(Sub::OpenWith),
                    Submenu(Sub::AskSherlock),
                    Separator,
                    MenuItem::action(
                        texts::COPY.get(),
                        Some(texts::KEY_COPY.get()),
                        Command::Copy,
                    ),
                    MenuItem::action(texts::CUT.get(), Some(texts::KEY_CUT.get()), Command::Cut),
                    paste,
                    Separator,
                    MenuItem::action(
                        texts::RENAME.get(),
                        Some(texts::KEY_RENAME.get()),
                        Command::Rename,
                    ),
                    MenuItem::action(
                        texts::DUPLICATE.get(),
                        Some(texts::KEY_DUPLICATE.get()),
                        Command::Duplicate,
                    ),
                    MenuItem::action(more::COMPRESS.get(), None, Command::Compress),
                    MenuItem::action(
                        texts::COPY_PATH.get(),
                        Some(texts::KEY_COPY_PATH.get()),
                        Command::CopyPath,
                    ),
                    match self.selection.len() {
                        1 => MenuItem::action(
                            more::PROPERTIES.get(),
                            Some(texts::KEY_PROPERTIES.get()),
                            Command::Properties,
                        ),
                        _ => MenuItem::Disabled(more::PROPERTIES.get()),
                    },
                    Separator,
                    MenuItem::Tags(TagRow::Give),
                    Separator,
                    Action {
                        // A server has no trash (lot E-34); iCloud Drive has its own (IC-07).
                        label: if self.in_icloud() {
                            texts::ICLOUD_DELETE_MENU.get()
                        } else if self
                            .current_dir()
                            .is_some_and(|d| crate::remote::is_remote(&d))
                        {
                            texts::DELETE_FOR_GOOD_MENU.get()
                        } else {
                            texts::MOVE_TO_TRASH.get()
                        },
                        keys: Some(texts::KEY_TRASH.get()),
                        command: Command::Trash,
                        danger: true,
                        checked: false,
                    },
                ];
                // iCloud Drive (lot IC-07): download, keep, free up, after « Ouvrir avec »,
                // as the Finder puts them.
                let icloud = self.icloud_items();
                if !icloud.is_empty() {
                    let at = items
                        .iter()
                        .position(|i| matches!(i, Separator))
                        .unwrap_or(items.len());
                    items.splice(at..at, [vec![Separator], icloud].concat());
                }
                // Files with Apple devices and Android phones (lots AD-06, AN-10), after
                // « Demander à Sherlock ».
                if self.apple_offered() {
                    items.insert(
                        3,
                        MenuItem::action(
                            sherlock_ui::share::text::SEND_TO.get(),
                            None,
                            Command::SendToApple,
                        ),
                    );
                }
                // Archives (lot E-28): extracted beside themselves, after « Ouvrir avec ».
                if !self.selected_archives().is_empty() {
                    let extract = [
                        MenuItem::action(texts::EXTRACT_HERE.get(), None, Command::ExtractHere),
                        MenuItem::action(texts::EXTRACT_FOLDER.get(), None, Command::ExtractFolder),
                    ];
                    items.splice(2..2, extract);
                }
                // A folder selected opens in a tab of its own too (lot E-37).
                if !self.selected_folders().is_empty() {
                    items.insert(1, Self::open_in_tab_item());
                }
                // A server's folder alone: its bookmark, a terminal there (lot E-41).
                if self.selected_folders().len() == 1 {
                    let here = self.here_items();
                    let at = items
                        .iter()
                        .position(|i| matches!(i, Separator))
                        .unwrap_or(items.len());
                    items.splice(at..at, here);
                }
                // Photos iCloud is read only (lot IC-09).
                if self.in_photos() {
                    return self.photos_menu(items);
                }
                items
            }
            (Location::Folder(_), false) => [
                // Nothing is made in Photos iCloud, which is read only (lot IC-09).
                match self.in_photos() {
                    true => Vec::new(),
                    false => vec![
                        MenuItem::action(
                            texts::NEW_FOLDER.get(),
                            Some(texts::KEY_NEW_FOLDER.get()),
                            Command::NewFolder,
                        ),
                        paste,
                    ],
                },
                // The folder shown, on a server: its bookmark, a terminal there (lot E-41).
                self.here_items(),
                vec![
                    Separator,
                    Action {
                        label: texts::SHOW_HIDDEN.get(),
                        keys: Some(texts::KEY_HIDDEN.get()),
                        command: Command::ToggleHidden,
                        danger: false,
                        checked: self.show_hidden,
                    },
                    Submenu(Sub::SortBy),
                    Submenu(Sub::View),
                ],
            ]
            .concat(),
        }
    }

    /// The entries of a server's folder (lot E-41): « Ouvrir un terminal ici » on an SSH
    /// server, « Ajouter aux signets » or « Retirer des signets » on a saved one.
    fn here_items(&self) -> Vec<MenuItem> {
        let mut items = Vec::new();
        if self.ssh_here() {
            items.push(MenuItem::action(
                texts::OPEN_TERMINAL_HERE.get(),
                None,
                Command::OpenTerminal,
            ));
        }
        if let Some((_, _, kept)) = self.bookmark_here() {
            let label = match kept {
                true => texts::REMOVE_BOOKMARK,
                false => texts::ADD_BOOKMARK,
            };
            items.push(MenuItem::action(label.get(), None, Command::ToggleBookmark));
        }
        items
    }

    /// « Ouvrir dans un nouvel onglet » (lot E-37).
    fn open_in_tab_item() -> MenuItem {
        MenuItem::action(texts::OPEN_IN_NEW_TAB.get(), None, Command::OpenInNewTab)
    }

    /// Entries of a submenu.
    pub fn submenu_items(&self, sub: Sub) -> Vec<MenuItem> {
        match sub {
            Sub::OpenWith => self.open_with_items(),
            Sub::AskSherlock => self.ask_items(),
            Sub::GroupBy => GroupBy::ALL
                .into_iter()
                .map(|by| MenuItem::Action {
                    label: by.label(),
                    keys: None,
                    command: Command::GroupBy(by),
                    danger: false,
                    checked: self.group_by == by,
                })
                .collect(),
            Sub::SortBy => {
                let in_trash = self.location == Location::Trash;
                let columns = [
                    (texts::COLUMN_NAME, Column::Name),
                    (texts::COLUMN_MODIFIED, Column::Modified),
                    (texts::COLUMN_SIZE, Column::Size),
                    (texts::COLUMN_KIND, Column::Kind),
                    (texts::COLUMN_GIT, Column::Git),
                ];
                columns
                    .into_iter()
                    .filter(|(_, column)| !(in_trash && *column == Column::Git))
                    .map(|(label, column)| MenuItem::Action {
                        label: label.get(),
                        keys: None,
                        command: Command::SortBy(column),
                        danger: false,
                        checked: self.sort.column == column,
                    })
                    .collect()
            }
            Sub::View => {
                let mut items: Vec<MenuItem> = ViewMode::ALL
                    .into_iter()
                    .map(|mode| {
                        let label = view_label(mode);
                        if !self.view_available(mode) {
                            return MenuItem::Disabled(label);
                        }
                        MenuItem::Action {
                            label,
                            keys: None,
                            command: Command::View(mode),
                            danger: false,
                            checked: self.view_mode == mode,
                        }
                    })
                    .collect();
                // The widths of the columns (lot E-46), where the view has columns.
                if self.sizable_columns() {
                    items.extend([
                        MenuItem::Separator,
                        MenuItem::action(texts::FIT_COLUMNS.get(), None, Command::FitColumns),
                        MenuItem::action(texts::RESET_COLUMNS.get(), None, Command::ResetColumns),
                    ]);
                }
                items
            }
        }
    }

    /// Entries of « Demander à Sherlock » for the selection: what applies to it, by what its
    /// items are (lot A-32, `crate::ask`).
    fn ask_items(&self) -> Vec<MenuItem> {
        let kinds = self
            .selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .map(|e| (e.kind, e.path.as_path()));
        crate::ask::offered(kinds)
            .into_iter()
            .map(|about| {
                MenuItem::action(crate::ask::label(about), None, Command::AskSherlock(about))
            })
            .collect()
    }

    /// Entries of the « Ouvrir avec » submenu: the applications that open the selected files'
    /// type, the default first and checked, then a terminal here, the chooser of every
    /// application, and the "always" switch.
    fn open_with_items(&self) -> Vec<MenuItem> {
        let mut items: Vec<MenuItem> = (0..self.open_with.len()).map(MenuItem::App).collect();
        if self.open_with.is_empty() {
            items.push(MenuItem::action(
                texts::DEFAULT_APP.get(),
                None,
                Command::Open,
            ));
        }
        items.push(MenuItem::Separator);
        items.push(MenuItem::action(
            texts::TERMINAL_HERE.get(),
            None,
            Command::OpenTerminal,
        ));
        if self.sandbox_offered() {
            items.push(MenuItem::action(
                texts::OPEN_IN_SANDBOX.get(),
                None,
                Command::OpenInSandbox,
            ));
        }
        let other = if self.catalog.is_some() {
            MenuItem::action(texts::OTHER_APP.get(), None, Command::ChooseApp)
        } else {
            MenuItem::Disabled(texts::OTHER_APP.get())
        };
        items.push(other);
        items.push(MenuItem::Separator);
        items.push(MenuItem::Action {
            label: texts::ALWAYS_SHORT.get(),
            keys: None,
            command: Command::ToggleAlways,
            danger: false,
            checked: self.always,
        });
        items
    }

    /// « Envoyer à un appareil… », in a folder's menu (never the trash's): files only, on this
    /// computer, and the sharing agent saying the card can (ADR 0072) or an Android phone linked
    /// (ADR 0079, lot AN-10).
    fn apple_offered(&self) -> bool {
        let selected: Vec<_> = self
            .selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .collect();
        !selected.is_empty()
            && selected.len() <= SHARE_FILES_MAX
            && selected.iter().all(|entry| entry.kind != Kind::Folder)
            && !self
                .current_dir()
                .is_some_and(|dir| crate::remote::is_remote(&dir))
            && self.share_command.exists()
            && self
                .share_marker
                .as_ref()
                .is_some_and(|marker| sherlock_ui::share::send_offered(marker))
    }

    /// « Ouvrir dans un bac à sable »: one file selected, not in the trash, and the sandboxes'
    /// command installed (the module Development, ADR 0069).
    fn sandbox_offered(&self) -> bool {
        let mut selected = self.selection.iter().filter_map(|i| self.entries.get(i));
        let one_file = matches!(
            (selected.next(), selected.next()),
            (Some(entry), None) if entry.kind != Kind::Folder
        );
        one_file && self.location != Location::Trash && self.sandbox_command.exists()
    }

    /// MIME type of the selected files, from their names, when they all share it.
    fn selected_type(&self) -> Option<String> {
        let catalog = self.catalog.as_ref()?;
        let mut types = self
            .selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .map(|e| catalog.mime.type_of(&e.path, e.kind == Kind::Folder));
        let first = types.next()?;
        types.all(|t| t == first).then_some(first)
    }

    /// Fills the « Ouvrir avec » submenu for the selection, at most eight applications.
    fn prepare_open_with(&mut self) {
        self.open_with = match (self.selected_type(), &self.catalog) {
            (Some(mime), Some(catalog)) => catalog
                .handlers(&mime)
                .into_iter()
                .take(self.open_with_room())
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
    }

    /// How many applications the « Ouvrir avec » submenu lists: at most `OPEN_WITH_MAX`, and
    /// no more than the window's height holds with the submenu's other entries; the others
    /// are in « Autre application… ».
    fn open_with_room(&self) -> usize {
        let others = Self::menu_height(&self.open_with_items()) - metrics::MENU_ITEM_HEIGHT;
        let room = ((self.size.height - others) / metrics::MENU_ITEM_HEIGHT).floor();
        (room.max(1.0) as usize).min(metrics::OPEN_WITH_MAX)
    }

    /// Height of the list of the application chooser: as on the design, less in a window too
    /// low for it, never less than a few rows; the list scrolls.
    pub fn chooser_list_height(&self) -> f32 {
        let room = self.size.height - more::chooser_chrome();
        let least = more::CHOOSER_MIN_ROWS * metrics::MENU_ITEM_HEIGHT;
        room.clamp(least, metrics::CHOOSER_LIST_HEIGHT)
    }

    /// Reads the applications and associations off the interface thread.
    fn load_catalog(&self) -> Task<Message> {
        let Some(dirs) = self.config.xdg.clone() else {
            return Task::none();
        };
        let (desktops, locales) = (self.config.desktops.clone(), self.config.locales.clone());
        Task::perform(
            async move { Arc::new(mime_apps::Catalog::load(dirs, &desktops, &locales)) },
            Message::Catalog,
        )
    }

    /// Opens the selection with an application; with "always" on, makes it the default for
    /// the selection's type in mimeapps.list first.
    fn open_with_app(&mut self, id: &str) -> Task<Message> {
        let paths = self.selected_paths();
        let Some(catalog) = self.catalog.clone().filter(|_| !paths.is_empty()) else {
            return Task::none();
        };
        let Some(app) = catalog.application(id).cloned() else {
            return Task::none();
        };
        // "Always" applies to this one choice only: it goes back off at once, so that a
        // later "open once with" never rewrites the defaults shared with the desktop.
        let always = std::mem::replace(&mut self.always, false);
        let save = match (always, self.selected_type(), self.config.xdg.clone()) {
            (true, Some(mime), Some(dirs)) => {
                let id = app.id.clone();
                let desktops = self.config.desktops.clone();
                Task::perform(
                    async move { mime_apps::set_default(&dirs, &desktops, &mime, &id).is_ok() },
                    Message::DefaultSet,
                )
            }
            _ => Task::none(),
        };
        let launch = match catalog.command(&app, &paths) {
            Some((program, args)) => {
                let mut command = mime_apps::launch::command(&app.id, program);
                command.args(args);
                self.launch(command)
            }
            None => Task::none(),
        };
        Task::batch([save, launch])
    }

    /// Height of a menu, so that it fits in the window.
    pub fn menu_height(items: &[MenuItem]) -> f32 {
        let (top, _) = metrics::MENU_SEPARATOR_MARGIN;
        let rows: f32 = items
            .iter()
            .map(|item| match item {
                MenuItem::Separator => 2.0 * top + metrics::BORDER_WIDTH,
                _ => metrics::MENU_ITEM_HEIGHT,
            })
            .sum();
        rows + 2.0 * (metrics::MENU_PADDING + metrics::BORDER_WIDTH)
    }

    fn open_menu(&mut self, at: Point) {
        let on_selection = !self.selection.is_empty()
            && self.device_menu.is_none()
            && self.token_menu.is_none()
            && self.server_menu.is_none()
            && self.remote.menu.is_none()
            && self.remote.mark_menu.is_none()
            && self.tabs.menu.is_none()
            && self.tabs.place_menu.is_none()
            && !self.presentation_menu;
        let height = Self::menu_height(&self.menu_items(on_selection));
        // Inside the window; a submenu opens on the left when the right has no room. A popup
        // is placed by the compositor instead, which flips it at the screen's edges.
        let at = if self.menus_in_popups() {
            at
        } else {
            Point::new(
                at.x.min(self.size.width - metrics::context_menu_width())
                    .max(0.0),
                // Above the status bar, when the menu fits there.
                at.y.min(
                    self.size.height - metrics::BORDER_WIDTH - metrics::STATUS_BAR_HEIGHT - height,
                )
                .max(0.0),
            )
        };
        self.menu = Some(Menu {
            at,
            on_selection,
            submenu: None,
            highlight: None,
        });
        self.menu_motion = MenuMotion::opening(self.now());
    }

    /// Opens the menu from the keyboard, under the cursor row.
    fn open_menu_at_cursor(&mut self) {
        let row = self
            .selection
            .cursor()
            .map_or(0.0, |i| (self.row_of(i) + 1) as f32)
            * metrics::LIST_ROW_HEIGHT;
        let top = metrics::TITLE_BAR_HEIGHT
            + metrics::TOOLBAR_HEIGHT
            + metrics::LIST_HEADER_HEIGHT
            + 3.0 * metrics::BORDER_WIDTH
            + metrics::LIST_TOP_GAP
            + self.icloud_banner_height();
        let left = self.panes().left_width() + metrics::LIST_PADDING + metrics::LIST_ROW_HEIGHT;
        self.open_menu(Point::new(left, top + row - self.scroll.0));
    }

    /// A right click while the menu is open: on a row of the listing, or its background, the
    /// menu opens again there, as in any file manager; elsewhere it only closes.
    fn reopen(&mut self) -> Task<Message> {
        self.menu = None;
        let origin = self.list_origin();
        let right = self.size.width - self.panes().preview_width() - metrics::LIST_PADDING;
        let (x, y) = (self.pointer.x, self.pointer.y);
        let inside = x >= origin.x && x < right && y >= origin.y;
        if !inside || y >= origin.y + self.list_height() {
            return Task::none();
        }
        let (x, y) = self.in_list(self.pointer);
        let index = self.item_at(x, y);
        self.handle(Message::RightClick(index))
    }

    /// Arrows, Enter and Escape in the open menu.
    fn menu_key(&mut self, key: &Key) -> Task<Message> {
        let Some(menu) = &self.menu else {
            return Task::none();
        };
        let items = match menu.submenu {
            Some(sub) => self.submenu_items(sub),
            None => self.menu_items(menu.on_selection),
        };
        let selectable: Vec<usize> = (0..items.len())
            .filter(|&i| items[i].selectable())
            .collect();
        let position = menu
            .highlight
            .and_then(|h| selectable.iter().position(|&i| i == h));
        let step = |forward: bool| {
            let count = selectable.len();
            let next = match (position, forward) {
                (None, true) => 0,
                (None, false) => count.saturating_sub(1),
                (Some(p), true) => (p + 1) % count,
                (Some(p), false) => (p + count - 1) % count,
            };
            selectable.get(next).copied()
        };
        let highlighted = menu.highlight.and_then(|h| items.get(h).copied());
        let Some(menu) = &mut self.menu else {
            return Task::none();
        };
        let mut open_submenu = None;
        match key {
            Key::Named(Named::ArrowDown) => menu.highlight = step(true),
            Key::Named(Named::ArrowUp) => menu.highlight = step(false),
            Key::Named(Named::ArrowRight) => {
                if let Some(MenuItem::Submenu(sub)) = highlighted {
                    open_submenu = Some(sub);
                }
            }
            Key::Named(Named::ArrowLeft) if menu.submenu.is_some() => {
                menu.submenu = None;
                menu.highlight = None;
            }
            Key::Named(Named::Escape) => self.menu = None,
            Key::Named(Named::Enter | Named::Space) => match highlighted {
                Some(MenuItem::Action { command, .. }) => {
                    if !command.keeps_menu() {
                        self.menu = None;
                    }
                    return self.run(command);
                }
                Some(MenuItem::App(index)) => {
                    let id = self.open_with.get(index).map(|app| app.id.clone());
                    self.menu = None;
                    return id.map_or_else(Task::none, |id| self.open_with_app(&id));
                }
                Some(MenuItem::Submenu(sub)) => open_submenu = Some(sub),
                _ => {}
            },
            _ => {}
        }
        if open_submenu.is_some() {
            self.open_submenu(open_submenu, Some(0));
        }
        Task::none()
    }

    /// Opens a submenu, or closes it, with an entry highlighted from the keyboard.
    fn open_submenu(&mut self, sub: Option<Sub>, highlight: Option<usize>) {
        if sub == Some(Sub::OpenWith) {
            self.prepare_open_with();
        }
        if let Some(menu) = &mut self.menu {
            menu.submenu = sub;
            menu.highlight = highlight;
        }
    }

    // Keyboard.

    fn key(&mut self, event: keyboard::Event) -> Task<Message> {
        let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
            return Task::none();
        };
        // The picker's « Le remplacer ? » holds the keyboard while it is open (lot D-75).
        if self.picking.as_ref().is_some_and(|p| p.replace.is_some()) {
            return match key {
                Key::Named(Named::Escape) => self.pick(PickMessage::Replace(false)),
                Key::Named(Named::Enter) => self.pick(PickMessage::Replace(true)),
                Key::Named(Named::Tab) => focus::advance(direction(modifiers)),
                _ => Task::none(),
            };
        }
        if self.confirm_empty {
            return match key {
                Key::Named(Named::Escape) => {
                    self.confirm_empty = false;
                    Task::none()
                }
                Key::Named(Named::Tab) => focus::advance(direction(modifiers)),
                _ => Task::none(),
            };
        }
        // The sheet « Se connecter à un serveur… » holds the keyboard (lot E-33).
        if self.remote.sheet.is_some()
            || self.remote.confirm_delete.is_some()
            || self.remote.editing.is_some()
            || self.remote.confirm_remove.is_some()
        {
            return match key {
                Key::Named(Named::Escape) => {
                    self.remote.sheet = None;
                    self.remote.confirm_delete = None;
                    self.remote.editing = None;
                    self.remote.confirm_remove = None;
                    Task::none()
                }
                Key::Named(Named::Tab) => focus::advance(direction(modifiers)),
                _ => Task::none(),
            };
        }
        // « Propriétés » holds the keyboard while it is open (lot E-29).
        if self.properties.is_some() {
            return match key {
                Key::Named(Named::Escape | Named::Enter) => {
                    self.close_properties();
                    Task::none()
                }
                Key::Named(Named::Tab) => focus::advance(direction(modifiers)),
                _ => Task::none(),
            };
        }
        if self.chooser.is_some() {
            return match key {
                Key::Named(Named::Escape) => {
                    self.chooser = None;
                    Task::none()
                }
                Key::Named(Named::Tab) => focus::advance(direction(modifiers)),
                _ => Task::none(),
            };
        }
        if self.menu.is_some() {
            return self.menu_key(&key);
        }
        // Escape gives up renaming a bookmark in the sidebar (lot E-43).
        if self.remote.renaming_mark.is_some() && key == Key::Named(Named::Escape) {
            self.remote.renaming_mark = None;
            return Task::none();
        }
        // Escape closes the list of transfers (lot E-40).
        if self.transfers_open && key == Key::Named(Named::Escape) {
            self.transfers_open = false;
            return Task::none();
        }
        // The « Serveurs » page takes the arrows, Enter and Escape (lot E-38).
        if self.remote.page.is_some()
            && let Some(task) = self.servers_page_key(&key, modifiers)
        {
            return task;
        }
        // The local pane of the two panes, when it has the keyboard (lot E-39).
        if self.dual()
            && let Some(task) = self.side_key(&key, modifiers)
        {
            return task;
        }
        // The large preview: Space or Escape close it, the arrows go to the next item and it
        // follows (lot E-12).
        if self.looking {
            match key.as_ref() {
                Key::Named(Named::Space | Named::Escape) => {
                    self.quick_look(false);
                    return Task::none();
                }
                Key::Named(Named::ArrowDown | Named::ArrowRight) => {
                    let to = self.selection.cursor().map_or(0, |c| c + 1);
                    return self.move_cursor(to.min(self.entries.len().saturating_sub(1)), false);
                }
                Key::Named(Named::ArrowUp | Named::ArrowLeft) => {
                    let to = self.selection.cursor().map_or(0, |c| c.saturating_sub(1));
                    return self.move_cursor(to, false);
                }
                _ => return Task::none(),
            }
        }
        if self.path_edit.is_some() {
            return self.path_key(&key, modifiers);
        }
        if self.renaming.is_some() && key == Key::Named(Named::Escape) {
            // The field already gave the keyboard back on the first Escape: this one cancels.
            self.renaming = None;
            return Task::none();
        }
        // Escape with nothing to close cancels the picker (lot D-75).
        if key == Key::Named(Named::Escape)
            && let Some(task) = self.pick_escape()
        {
            return task;
        }
        let ctrl = modifiers.command();
        let shift = modifiers.shift();
        let last = self.entries.len().saturating_sub(1);
        match key.as_ref() {
            // Ctrl+Tab and Ctrl+Maj+Tab go from tab to tab (D-27b).
            Key::Named(Named::Tab) if ctrl => self.cycle_tab(shift),
            // And Ctrl+Page Up and Ctrl+Page Down, as in Nautilus (lot E-37).
            Key::Named(Named::PageUp) if ctrl => self.cycle_tab(true),
            Key::Named(Named::PageDown) if ctrl => self.cycle_tab(false),
            // Tab goes from the listing to the local pane of the two panes (lot E-39).
            Key::Named(Named::Tab) if self.dual() => {
                self.side_activate(true);
                Task::none()
            }
            Key::Named(Named::Tab) => focus::advance(direction(modifiers)),
            Key::Named(Named::F6) if self.dual() => self.copy_across(),
            Key::Named(Named::ArrowLeft) if modifiers.alt() => self.update(Message::Back),
            Key::Named(Named::ArrowRight) if modifiers.alt() => self.update(Message::Forward),
            Key::Named(Named::ArrowUp) if modifiers.alt() => self.update(Message::Up),
            // A line of the grid holds several tiles: down and up go a whole line (lot E-13).
            Key::Named(Named::ArrowDown) => {
                let step = self.line_step();
                let to = self.selection.cursor().map_or(0, |c| c + step);
                self.move_cursor(to, shift)
            }
            Key::Named(Named::ArrowUp) => {
                let step = self.line_step();
                let to = self
                    .selection
                    .cursor()
                    .map_or(last, |c| c.saturating_sub(step));
                self.move_cursor(to, shift)
            }
            Key::Named(Named::Home) => self.move_cursor(0, shift),
            Key::Named(Named::End) => self.move_cursor(last, shift),
            Key::Named(Named::Backspace) => self.update(Message::Up),
            Key::Named(Named::Enter) => self.run(Command::Open),
            Key::Named(Named::F2) => self.run(Command::Rename),
            Key::Named(Named::F5) => self.run(Command::Refresh),
            Key::Named(Named::Delete) => self.run(Command::Trash),
            // Space opens the large preview, as Quick Look in the Finder (lot E-12).
            // A space in the middle of a name being typed is part of it (lot E-30).
            Key::Named(Named::Space) if self.typing() => self.type_ahead(" "),
            Key::Named(Named::Space) => self.run(Command::QuickLook),
            Key::Named(Named::ContextMenu) => {
                self.open_menu_at_cursor();
                Task::none()
            }
            Key::Named(Named::F10) if shift => {
                self.open_menu_at_cursor();
                Task::none()
            }
            Key::Named(Named::Escape) => {
                self.search_open = false;
                self.clear_filters();
                self.folded_menu(false);
                self.search.clear();
                self.notice = None;
                self.refilter();
                self.clear_selection();
                Task::none()
            }
            // As Cmd+1 to Cmd+4 in the Finder (lot E-13).
            Key::Character(c) if ctrl && let Some(mode) = ViewMode::from_digit(c) => {
                self.set_view(mode)
            }
            // In the list, right unfolds the folder selected, left folds it (lot E-13d).
            Key::Named(Named::ArrowRight) if self.view_mode == ViewMode::List => {
                self.disclose_key(true)
            }
            Key::Named(Named::ArrowLeft) if self.view_mode == ViewMode::List => {
                self.disclose_key(false)
            }
            // In the columns, right opens the folder selected and left goes up (lot E-13b).
            Key::Named(Named::ArrowRight)
                if self.view_mode == ViewMode::Columns
                    && self.single().is_some_and(|e| e.kind == Kind::Folder) =>
            {
                self.run(Command::Open)
            }
            Key::Named(Named::ArrowLeft) if self.view_mode == ViewMode::Columns => {
                self.update(Message::Up)
            }
            // In the grid, the arrows go from tile to tile, a line up or down.
            Key::Named(Named::ArrowRight)
                if matches!(self.view_mode, ViewMode::Icons | ViewMode::Gallery) =>
            {
                let to = self.selection.cursor().map_or(0, |c| c + 1);
                self.move_cursor(to, shift)
            }
            Key::Named(Named::ArrowLeft)
                if matches!(self.view_mode, ViewMode::Icons | ViewMode::Gallery) =>
            {
                let to = self.selection.cursor().map_or(0, |c| c.saturating_sub(1));
                self.move_cursor(to, shift)
            }
            // As Alt+Cmd+P in the Finder (lot E-08).
            Key::Character(c) if ctrl && modifiers.alt() && c.eq_ignore_ascii_case("p") => {
                self.run(Command::TogglePreview)
            }
            Key::Character(c) if ctrl => match (c.to_lowercase().as_str(), shift) {
                ("c", true) => self.run(Command::CopyPath),
                ("c", false) => self.run(Command::Copy),
                ("x", _) => self.run(Command::Cut),
                ("v", _) => self.run(Command::Paste),
                ("d", true) => self.run(Command::ToggleDual),
                ("d", false) => self.run(Command::Duplicate),
                // As in Files and the Finder (Cmd+I).
                ("i", _) => self.run(Command::Properties),
                ("n", true) => self.run(Command::NewFolder),
                ("b", true) => self.run(Command::ToggleBookmark),
                // As the downloads of the browsers (lot E-40).
                ("j", false) => self.run(Command::ShowTransfers),
                ("h", _) => self.run(Command::ToggleHidden),
                ("a", _) => self.run(Command::SelectAll),
                ("t", _) => self.run(Command::NewTab),
                // Ctrl+Maj+W closes the window whatever its tabs, as in the Finder (lot E-37).
                ("w", true) => self.update(Message::Window(WindowAction::Close)),
                ("w", false) => self.run(Command::CloseTab),
                ("z", false) => self.run(Command::Undo),
                ("z", true) | ("y", _) => self.run(Command::Redo),
                ("f", _) => {
                    self.search_open = true;
                    operation::focus(SEARCH)
                }
                ("r", _) => self.run(Command::Refresh),
                ("l", _) => self.run(Command::EditPath),
                ("g", true) => self.run(Command::GoToFolder),
                // As in the Finder (Cmd+K).
                ("k", false) => self.run(Command::ConnectServer),
                // As in Inquiry (lot SH-10).
                ("s", true) => self.update(Message::Sherlock(crate::sherlock::Msg::Toggle)),
                ("k", true) => self.run(Command::ShowServers),
                _ => Task::none(),
            },
            // Typing a path starts the field, as in Nautilus.
            Key::Character(c @ ("/" | "~")) => self.start_path_edit(false, Some(c.to_owned())),
            // Typing a name goes to the item, as in every file manager (lot E-30).
            Key::Character(c) if !modifiers.alt() && !modifiers.logo() => self.type_ahead(c),
            _ => Task::none(),
        }
    }

    // Commands.

    fn current_dir(&self) -> Option<PathBuf> {
        match &self.location {
            Location::Folder(dir) => Some(dir.clone()),
            Location::Trash => None,
        }
    }

    fn run(&mut self, command: Command) -> Task<Message> {
        if self.refused_in_photos(&command) {
            return Task::none();
        }
        let selected = self.selected_paths();
        let in_trash = self.location == Location::Trash;
        match command {
            Command::Open if in_trash => {}
            Command::Open => return self.open(),
            Command::NewTab
            | Command::CloseTab
            | Command::CloseOtherTabs
            | Command::DuplicateTab
            | Command::TabToWindow
            | Command::NextTab
            | Command::PreviousTab
            | Command::ToggleTabBar
            | Command::ToggleRestoreTabs
            | Command::OpenInNewTab => return self.tab_command(command),
            Command::PlaceOpen => {
                if let Some(place) = self.tabs.place_menu.take() {
                    return self.go(place);
                }
            }
            Command::ICloud(ask) if !in_trash && !selected.is_empty() => {
                return Task::perform(
                    async move {
                        if let Err(error) = crate::icloud::ask(ask, &selected) {
                            tracing::warn!("iCloud did not take the request: {error}");
                        }
                    },
                    |()| Message::ICloudAsked,
                );
            }
            Command::CopyToPictures => return self.copy_to_pictures(selected),
            Command::ICloudAccount => {
                let mut settings = Process::new("control-room");
                settings.arg("--page").arg("apple");
                return self.launch(settings);
            }
            // On an SSH server, Inquiry opens a shell there (lots E-34, E-41).
            Command::OpenTerminal => return self.terminal_here(),
            Command::ToggleBookmark => return self.toggle_bookmark(),
            Command::ShowTransfers => {
                return self.transfer_message(TransferMessage::Toggle);
            }
            Command::OpenInSandbox if !in_trash && selected.len() == 1 => {
                // In Inquiry, its tab named after the file: the sandbox made, the file copied
                // to /suspect, a shell there; thrown away when the shell ends (`docs/sandboxes.md`).
                let file = &selected[0];
                let shown = file.file_name().map_or_else(
                    || file.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                let mut terminal = Process::new("sherlockos-terminal");
                terminal
                    .arg("--sandbox")
                    .arg(shown)
                    .arg("-e")
                    .arg(&self.sandbox_command)
                    .arg("open")
                    .arg(file);
                return self.launch(terminal);
            }
            Command::SendToApple if !in_trash && !selected.is_empty() => {
                // The agent shows the devices nearby and the progress; this ends at once.
                let mut send = Process::new(&self.share_command);
                send.arg("--send").arg("--").args(&selected);
                return self.launch(send);
            }
            Command::Rename if !in_trash => return self.start_rename(),
            Command::Duplicate if !in_trash && !selected.is_empty() => {
                let text = texts::copying(selected.len());
                return self.spawn_step(text, move || made(ops::duplicate(&selected)?));
            }
            Command::ExtractHere if !in_trash => return self.extract_selected(false),
            Command::ExtractFolder if !in_trash => return self.extract_selected(true),
            Command::Compress if !in_trash => return self.compress_selected(),
            Command::Properties if !in_trash && selected.len() == 1 => {
                return self.open_properties();
            }
            Command::ToggleTag(color) => return self.toggle_tag(color),
            // The request goes to Sherlock's panel beside the files (lot SH-10), written in its
            // field, not sent: he reads the paths only through his own tools, after the user
            // sends it, and changes nothing without the consent window.
            Command::AskSherlock(about) if !in_trash && !selected.is_empty() => {
                return self.sherlock(crate::sherlock::Msg::Quick(about));
            }
            Command::CopyPath if !selected.is_empty() => {
                let paths: Vec<String> = selected.iter().map(|p| p.display().to_string()).collect();
                self.notice = Some(Notice {
                    text: texts::PATH_COPIED.into(),
                    error: false,
                });
                return iced::clipboard::write(paths.join("\n"));
            }
            Command::Copy if !in_trash && !selected.is_empty() => {
                self.dnd_clip(Clip::Copy, &selected);
                // Nothing on screen changes when files are copied: the status bar says it
                // (lot UX-33).
                self.notice = Some(Notice {
                    text: sherlock_ui::t!("evidence-items-copied", count = selected.len()),
                    error: false,
                });
                self.clipboard = Some((Clip::Copy, selected));
            }
            Command::Cut if !in_trash && !selected.is_empty() => {
                self.dnd_clip(Clip::Cut, &selected);
                self.clipboard = Some((Clip::Cut, selected));
            }
            // The session's clipboard first: it may hold files of another application.
            Command::Paste if self.dnd_paste() => {}
            Command::Paste => return self.paste(),
            Command::NewFolder => return self.new_folder(),
            Command::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                return Task::batch([self.load(&[]), self.side_read()]);
            }
            Command::Trash if !in_trash && !selected.is_empty() => {
                return self.trash_paths(selected);
            }
            Command::Restore if in_trash => return self.restore(),
            Command::EmptyTrash if in_trash => {
                self.empty_ids = self
                    .all
                    .iter()
                    .filter_map(|e| e.path.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .collect();
                self.confirm_empty = !self.empty_ids.is_empty();
            }
            Command::Refresh => return self.load(&[]),
            Command::SortBy(column) => {
                self.sort = self.sort.toggle(column);
                self.refilter();
            }
            Command::View(mode) => return self.set_view(mode),
            Command::Undo => return self.undo(false),
            Command::Redo => return self.undo(true),
            Command::QuickLook => self.quick_look(!self.looking),
            Command::EditPath => return self.start_path_edit(false, None),
            Command::GoToFolder => return self.start_path_edit(true, None),
            Command::ConnectServer => return self.open_connect(None),
            Command::ShowServers => return self.show_servers_page(),
            Command::ToggleDual => return self.side_message(SideMessage::Toggle),
            Command::CopyAcross => return self.copy_across(),
            // A preview the width had folded comes back, pinned, rather than a hidden one
            // being hidden (E-05); it slides in (E-08).
            Command::TogglePreview if self.show_preview && !self.panes().preview => {
                let from = self.preview_level();
                self.preview_pinned = true;
                let now = self.now();
                self.preview_slide = Some(Fade::new(from, 1.0, now, more::PREVIEW_SLIDE));
            }
            Command::TogglePreview => return self.toggle_preview(),
            Command::FitColumns => return self.fit_columns(),
            Command::ResetColumns => return self.reset_columns(),
            Command::DeviceOpen | Command::DeviceUnmount | Command::DeviceEject => {
                let Some(id) = self.device_menu.clone() else {
                    return Task::none();
                };
                let action = match command {
                    Command::DeviceUnmount => DeviceAction::Unmount,
                    Command::DeviceEject => DeviceAction::Eject,
                    _ => DeviceAction::Open,
                };
                return self.device(action, id);
            }
            Command::GroupBy(by) => {
                self.group_by = by;
                self.highlight = None;
                self.refilter();
            }
            Command::FilterTag(color) => {
                if let Some(name) = self.tag_names.0.get(color).cloned()
                    && !self.filters.tags.remove(&name)
                {
                    self.filters.tags.insert(name);
                }
                return self.filters_changed();
            }
            Command::FilterKind(kind) => {
                if !self.filters.kinds.remove(&kind) {
                    self.filters.kinds.insert(kind);
                }
                return self.filters_changed();
            }
            Command::FilterDate(date) => {
                self.filters.date = date;
                return self.filters_changed();
            }
            Command::FilterSize(size) => {
                self.filters.size = size;
                return self.filters_changed();
            }
            Command::ServerOpen
            | Command::ServerLoginAs
            | Command::ServerEject
            | Command::ServerSftp => {
                let Some(host) = self.server_menu.take() else {
                    return Task::none();
                };
                return match command {
                    Command::ServerOpen => self.open_server(&host),
                    Command::ServerEject => self.eject_server(&host),
                    Command::ServerSftp => self.connect_sftp(&host),
                    _ => {
                        self.ask_login(host);
                        Task::none()
                    }
                };
            }
            Command::HostOpen | Command::HostEdit | Command::HostStar | Command::HostRemove => {
                return self.host_command(command);
            }
            Command::MarkRename | Command::MarkRemove => return self.mark_command(command),
            Command::ChooseApp => {
                self.chooser = Some(String::new());
                return operation::focus(CHOOSER_SEARCH);
            }
            Command::ToggleAlways => self.always = !self.always,
            Command::SelectAll => {
                self.selection.all(self.entries.len());
            }
            _ => {}
        }
        Task::none()
    }

    /// Runs an operation off the interface thread, and keeps its step for Ctrl+Z (lot E-10).
    /// Puts `paths` in the trash, off the interface thread; undone by Ctrl+Z.
    pub(super) fn trash_paths(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        // A server has no trash: deleting asks first, then deletes for good (lot E-34). iCloud
        // Drive keeps what it deletes 30 days in « Suppressions récentes »: it asks too, rather
        // than download everything into the trash here (lot IC-07).
        if paths
            .iter()
            .any(|p| crate::remote::is_remote(p) || crate::icloud::is_icloud(p))
        {
            self.remote.confirm_delete = Some(paths);
            return Task::none();
        }
        let Some(trash) = self.config.trash.clone() else {
            return Task::none();
        };
        let count = paths.len();
        self.spawn_step(texts::MOVE_TO_TRASH.into(), move || {
            let ids = paths
                .iter()
                .map(|path| trash.put(path))
                .collect::<ops::Result<Vec<_>>>()?;
            Ok((
                texts::trashed(count),
                Vec::new(),
                Some(Undoable::Trashed(ids)),
            ))
        })
    }

    pub(super) fn spawn_step(
        &mut self,
        text: String,
        job: impl FnOnce() -> ops::Result<(String, Vec<PathBuf>, Option<Undoable>)> + Send + 'static,
    ) -> Task<Message> {
        self.spawn_recorded(text, Recorded::Done, job)
    }

    fn spawn_recorded(
        &mut self,
        text: String,
        how: Recorded,
        job: impl FnOnce() -> ops::Result<(String, Vec<PathBuf>, Option<Undoable>)> + Send + 'static,
    ) -> Task<Message> {
        self.busy += 1;
        self.notice = (!text.is_empty()).then_some(Notice { text, error: false });
        Task::perform(
            async move {
                match job() {
                    Ok((text, select, step)) => (Ok((text, select)), step),
                    Err(error) => {
                        tracing::warn!(%error, "operation refused");
                        (Err(error.to_string()), None)
                    }
                }
            },
            move |(outcome, step)| Message::Stepped(outcome, step, how),
        )
    }

    /// Undoes the last step (Ctrl+Z), or redoes the last undone (Ctrl+Maj+Z, Ctrl+Y).
    fn undo(&mut self, redo: bool) -> Task<Message> {
        let list = if redo {
            &mut self.steps.redo
        } else {
            &mut self.steps.undo
        };
        let Some(step) = list.pop() else {
            self.notice = Some(Notice {
                text: texts::NOTHING_TO_UNDO.into(),
                error: false,
            });
            return Task::none();
        };
        let trash = self.config.trash.clone();
        let (text, how) = if redo {
            (texts::REDONE, Recorded::Redone)
        } else {
            (texts::UNDONE, Recorded::Undone)
        };
        self.spawn_recorded(String::new(), how, move || {
            let back = step.undo(trash.as_ref())?;
            Ok((text.get().to_owned(), back.shown(), Some(back)))
        })
    }

    /// Runs an operation off the interface thread: big copies do not block it.
    fn spawn(
        &mut self,
        text: String,
        job: impl FnOnce() -> ops::Result<(String, Vec<PathBuf>)> + Send + 'static,
    ) -> Task<Message> {
        self.busy += 1;
        self.notice = (!text.is_empty()).then_some(Notice { text, error: false });
        Task::perform(
            async move {
                job().map_err(|error| {
                    tracing::warn!(%error, "operation refused");
                    error.to_string()
                })
            },
            Message::Done,
        )
    }

    fn open(&mut self) -> Task<Message> {
        if self.picking.is_some() {
            return self.pick_open();
        }
        let Some(entry) = self.selection.focus().and_then(|i| self.entries.get(i)) else {
            return Task::none();
        };
        if entry.kind == Kind::Folder && self.location != Location::Trash {
            // Several folders selected: each in a tab of its own, the first shown (D-27b).
            let folders = self.selected_folders();
            if folders.len() > 1 {
                return self.open_tabs(folders, true);
            }
            let path = entry.path.clone();
            return self.go(Location::Folder(path));
        }
        // The default application for the type, as mimeapps.list says; xdg-open when there
        // is none or the catalog is not read yet.
        let default = self.selected_type().and_then(|mime| {
            self.catalog
                .as_ref()?
                .default_for(&mime)
                .map(|a| a.id.clone())
        });
        // An archive no other application opens is extracted beside itself, as the Finder does
        // (lot E-28): Evidence is the handler of the archive types (`evidence.desktop`).
        let default = default.filter(|id| id != "evidence.desktop");
        if default.is_none()
            && let Some(entry) = self.selection.focus().and_then(|i| self.entries.get(i))
            && entry.kind != Kind::Folder
            && crate::archive::is_archive(&entry.path)
        {
            let archive = entry.path.clone();
            return self.extract(archive, false, None);
        }
        if let Some(id) = default {
            return self.open_with_app_once(&id);
        }
        let Some(entry) = self.selection.focus().and_then(|i| self.entries.get(i)) else {
            return Task::none();
        };
        let path = entry.path.clone();
        self.open_blind(path)
    }

    /// Opens a file no application was chosen for, with `xdg-open`, unless it is a program or
    /// a launcher: `xdg-open` may run those, depending on the desktop (audit I-14).
    pub(crate) fn open_blind(&mut self, path: PathBuf) -> Task<Message> {
        let mut command = mime_apps::launch::command("xdg-open", "xdg-open");
        command.arg(&path);
        if let Some(parent) = path.parent() {
            command.current_dir(parent);
        }
        sherlock_ui::gpu::for_child(&mut command);
        let (ask, token) = self.activation_token();
        ask.chain(Task::perform(
            async move {
                if preview::is_program(&path) {
                    return None;
                }
                give_token(&mut command, received(token).await.as_deref());
                Some(spawn_reaped(&mut command))
            },
            |started| started.map_or(Message::ProgramRefused, Message::Launched),
        ))
    }

    /// Opens with an application without touching the defaults.
    fn open_with_app_once(&mut self, id: &str) -> Task<Message> {
        let always = std::mem::replace(&mut self.always, false);
        let task = self.open_with_app(id);
        self.always = always;
        task
    }

    /// Starts a program off the interface thread, without waiting for it; a thread reaps
    /// it when it ends. `command` comes from `mime_apps::launch::command`: the program runs in
    /// a systemd scope of its own, its output in the user's journal (lot D-53).
    fn launch(&mut self, mut command: Process) -> Task<Message> {
        // The program gets the environment Evidence started with, not its renderer choice.
        sherlock_ui::gpu::for_child(&mut command);
        let (ask, token) = self.activation_token();
        ask.chain(Task::perform(
            async move {
                give_token(&mut command, received(token).await.as_deref());
                spawn_reaped(&mut command)
            },
            Message::Launched,
        ))
    }

    /// Asks the compositor for an activation token on behalf of the window, where the click that
    /// opens something was (lot Q-52d): the application started, or one already open that gets
    /// the file, brings its window forward with it. On Wayland only, where Evidence runs on
    /// `iced_exwlshell` and its window has an id (`main`); under X11 there is none to ask, and
    /// the program starts at once.
    fn activation_token(&self) -> (Task<Message>, Option<oneshot::Receiver<String>>) {
        let Some(id) = self.main else {
            return (Task::none(), None);
        };
        let (sender, token) = oneshot::channel();
        let sender = std::sync::Mutex::new(Some(sender));
        let sink = iced_exwlshell::reexport::ActivationTokenSink::callback(move |state| {
            use iced_exwlshell::reexport::XdgActivationTokenV1State;
            // Taken once: without a token (no surface, no protocol), the sender goes and the
            // launch goes on without one.
            let taken = sender.lock().ok().and_then(|mut s| s.take());
            if let (Some(sender), XdgActivationTokenV1State::Ready(token)) = (taken, state) {
                let _ = sender.send(token.token().to_owned());
            }
        });
        (
            Task::done(Message::RequestActivationToken { id, sink }),
            Some(token),
        )
    }

    fn paste(&mut self) -> Task<Message> {
        let (Some(dest), Some((mode, sources))) = (self.current_dir(), self.clipboard.clone())
        else {
            return Task::none();
        };
        // A cut item is pasted only once.
        let moving = mode == Clip::Cut;
        if moving {
            self.clipboard = None;
        }
        // The names already taken there are looked for first, off the interface thread: if
        // any, the user chooses (lot E-11).
        Task::perform(
            async move {
                let names = crate::transfer_job::taken(&sources, &dest);
                (sources, dest, names)
            },
            move |(sources, dest, names)| Message::Taken(sources, dest, moving, names),
        )
    }

    fn new_folder(&mut self) -> Task<Message> {
        let Some(dir) = self.current_dir() else {
            return Task::none();
        };
        // The folder is created empty, the search would hide it. The rename opens when the
        // reread listing has selected it.
        self.search.clear();
        self.pending_rename = true;
        self.spawn_step(String::new(), move || {
            let path = ops::new_folder(&dir)?;
            Ok((
                String::new(),
                vec![path.clone()],
                Some(Undoable::Made(vec![path])),
            ))
        })
    }

    fn start_rename(&mut self) -> Task<Message> {
        // With several items selected, F2 renames the one under the cursor (or right-clicked),
        // alone; never an item that is not selected.
        let Some(index) = self.selection.focus() else {
            return Task::none();
        };
        let Some(entry) = self.entries.get(index).cloned() else {
            return Task::none();
        };
        self.select_only(index);
        // The name is selected without its extension, as everywhere else.
        let stem = match (entry.kind, entry.name.rfind('.')) {
            (Kind::File, Some(dot)) if dot > 0 => entry.name[..dot].chars().count(),
            _ => entry.name.chars().count(),
        };
        self.renaming = Some((entry.path.clone(), entry.name));
        Task::batch([
            operation::focus(RENAME),
            operation::select_range(RENAME, 0, stem),
        ])
    }

    fn finish_rename(&mut self) -> Task<Message> {
        // The item is kept by its path: a sort or a search during the rename moves the rows,
        // never the target.
        let Some((path, name)) = self.renaming.take() else {
            return Task::none();
        };
        self.spawn_step(String::new(), move || {
            let renamed = ops::rename(&path, &name)?;
            let step = (renamed != path).then(|| Undoable::Renamed {
                from: path,
                to: renamed.clone(),
            });
            Ok((String::new(), vec![renamed], step))
        })
    }

    fn restore(&mut self) -> Task<Message> {
        let Some(trash) = self.config.trash.clone() else {
            return Task::none();
        };
        let ids: Vec<String> = self
            .selected_paths()
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        let count = ids.len();
        self.spawn(String::new(), move || {
            for id in &ids {
                trash.restore(id)?;
            }
            Ok((texts::restored(count), Vec::new()))
        })
    }

    fn empty_trash(&mut self) -> Task<Message> {
        let Some(trash) = self.config.trash.clone() else {
            return Task::none();
        };
        // Only what the user saw when asked is deleted.
        let ids = std::mem::take(&mut self.empty_ids);
        self.spawn(texts::EMPTY_TRASH.into(), move || {
            trash.remove(&ids)?;
            // The rustle of paper, if the desktop's sounds are on (lot PZ-12); never from the
            // tests.
            if !ids.is_empty() && !cfg!(test) {
                let _ = desktop_config::sounds::play(desktop_config::sounds::Event::Trash);
            }
            Ok((texts::TRASH_EMPTIED.into(), Vec::new()))
        })
    }

    /// The path shown by the breadcrumb: segments and the folder of each. Under the home
    /// folder, the path starts from "Accueil".
    pub fn breadcrumb(&self) -> Vec<(String, Location)> {
        let dir = match &self.location {
            Location::Trash => return vec![(texts::TRASH.into(), Location::Trash)],
            Location::Folder(dir) => dir,
        };
        let home = &self.config.home;
        // A folder of iCloud Drive starts at « iCloud Drive » (lot IC-07), one of Photos iCloud
        // at « Photos iCloud » (lot IC-09).
        let icloud = [
            (crate::icloud::root(), texts::ICLOUD_DRIVE),
            (crate::icloud::photos_root(), texts::ICLOUD_PHOTOS),
        ]
        .into_iter()
        .find_map(|(root, name)| Some((root.filter(|root| dir.starts_with(root))?, name)));
        if let Some((root, name)) = icloud {
            let mut crumbs = vec![(name.get().to_owned(), Location::Folder(root.clone()))];
            let mut path = root.clone();
            for part in dir.strip_prefix(&root).unwrap_or(Path::new("")).iter() {
                path.push(part);
                crumbs.push((
                    part.to_string_lossy().into_owned(),
                    Location::Folder(path.clone()),
                ));
            }
            return crumbs;
        }
        // A server's folder starts at the server, by its name (lot E-34).
        if let Some((address, mount)) = crate::remote::mount_of(dir) {
            let mut crumbs = vec![(address.display(), Location::Folder(mount.clone()))];
            let mut path = mount.clone();
            for part in dir.strip_prefix(&mount).unwrap_or(Path::new("")).iter() {
                path.push(part);
                crumbs.push((
                    part.to_string_lossy().into_owned(),
                    Location::Folder(path.clone()),
                ));
            }
            return crumbs;
        }
        let (mut path, mut crumbs, rest) = match dir.strip_prefix(home) {
            Ok(rest) => (
                home.clone(),
                vec![(texts::HOME.get().to_owned(), Location::Folder(home.clone()))],
                rest,
            ),
            Err(_) => (
                PathBuf::from("/"),
                vec![(
                    texts::ROOT.get().to_owned(),
                    Location::Folder(PathBuf::from("/")),
                )],
                dir.strip_prefix("/").unwrap_or(dir),
            ),
        };
        for part in rest.iter() {
            path.push(part);
            crumbs.push((
                part.to_string_lossy().into_owned(),
                Location::Folder(path.clone()),
            ));
        }
        crumbs
    }

    /// The original folder of a trash item, for the listing.
    pub fn origin_label(&self, origin: &Path) -> String {
        let parent = origin.parent().unwrap_or(origin);
        match parent.strip_prefix(&self.config.home) {
            Ok(rest) if rest.as_os_str().is_empty() => texts::HOME.into(),
            Ok(rest) => rest.display().to_string(),
            Err(_) => parent.display().to_string(),
        }
    }
}

fn direction(modifiers: Modifiers) -> Direction {
    if modifiers.shift() {
        Direction::Previous
    } else {
        Direction::Next
    }
}

/// Reads a location: a folder, or the trash with the original name and place of each item.
/// Off the interface thread.
fn read_location(
    location: &Location,
    hidden: bool,
    trash: Option<&Trash>,
) -> Result<Vec<Entry>, ()> {
    let now = crate::clock::now();
    match location {
        Location::Folder(dir) => listing::read_dir(dir, hidden).map_err(|_| ()),
        Location::Trash => {
            let items = trash.and_then(|t| t.list().ok()).unwrap_or_default();
            Ok(items
                .into_iter()
                .filter_map(|item| {
                    let mut entry = Entry::read(&item.path, true).ok()?;
                    if let Some(name) = item.original.file_name() {
                        entry.name = name.to_string_lossy().into_owned();
                    }
                    entry.modified = item.deleted;
                    entry.origin = Some(item.original);
                    entry.relabel(now);
                    Some(entry)
                })
                .collect())
        }
    }
}

/// A copy as a step: what it made, which an undo puts in the trash.
fn made(report: ops::Report) -> ops::Result<(String, Vec<PathBuf>, Option<Undoable>)> {
    let step = Undoable::Made(report.paths.clone());
    let (text, select) = done(report)?;
    Ok((text, select, Some(step)))
}

/// Starts a program without waiting for it; a thread reaps it when it ends.
/// The token `token` brings, if one was asked for and came; at most `MAX_TOKEN_BYTES`.
async fn received(token: Option<oneshot::Receiver<String>>) -> Option<String> {
    let token = token?.await.ok()?;
    (token.len() <= MAX_TOKEN_BYTES).then_some(token)
}

/// Longest activation token handed on: the compositor's are far shorter.
const MAX_TOKEN_BYTES: usize = 256;

/// Gives a started program the activation `token`, under Wayland's and X11's names, as the
/// launcher does (lot Q-52).
fn give_token(process: &mut Process, token: Option<&str>) {
    if let Some(token) = token {
        process
            .env("XDG_ACTIVATION_TOKEN", token)
            .env("DESKTOP_STARTUP_ID", token);
    }
}

fn spawn_reaped(command: &mut Process) -> bool {
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(error) => {
            tracing::warn!(%error, "launch failed");
            false
        }
    }
}

/// The message of a finished copy or move, and what to select.
fn done(report: ops::Report) -> ops::Result<(String, Vec<PathBuf>)> {
    let text = match report.skipped {
        0 => texts::DONE.get().to_owned(),
        n => texts::done_skipping(n),
    };
    Ok((text, report.paths))
}

/// Locales to try for application names, most specific first: `fr_FR`, then `fr`.
fn locales() -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let base = raw.split(['.', '@']).next().unwrap_or_default().to_owned();
    let mut out = Vec::new();
    if !base.is_empty() && base != "C" && base != "POSIX" {
        if let Some((language, _)) = base.split_once('_') {
            out.push(base.clone());
            out.push(language.to_owned());
        } else {
            out.push(base);
        }
    }
    out
}

/// The name of a view, in the « Vue » submenu and on the toolbar's buttons (lot E-13).
pub fn view_label(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::List => more::VIEW_LIST.get(),
        ViewMode::Icons => more::VIEW_ICONS.get(),
        ViewMode::Columns => more::VIEW_COLUMNS.get(),
        ViewMode::Gallery => more::VIEW_GALLERY.get(),
    }
}

/// A name as type-ahead compares it: lower case, the accents of French taken off.
fn fold(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ÿ' => 'y',
            other => other,
        })
        .collect()
}
