//! The Games interface's state (ADR 0062, lots J-24 and J-27): the games of every source
//! (`games::source`, never a launcher's files), the screen shown and where the controller's
//! focus is, the pictures, the movements, and every change run off the interface thread.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

use games::source::{
    self, Art, Capabilities, Health, Id, Library, Listed, Progress, Source, Status, Tool,
};
use iced::{Event, Size, Subscription, Task, event, keyboard, window};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::i18n::Tr;

use crate::focus::{Direction, Focus, Rows};
use crate::input::Input;
use crate::motion::Motion;
use crate::notice::{self, Failure};
use crate::onboarding::{self as onboard, Choice, Onboarding, Presence, Service};
use crate::osk::{self, Keyboard};
use crate::pad::{self, Controller, Kind, Press};
use crate::quick::{self, Ask, Item, Quick as Menu};

/// How often the downloads are read again, and the whole library.
const QUICK: Duration = Duration::from_secs(1);
const FULL: Duration = Duration::from_secs(60);
/// How long a download may stay without a byte before its card says it is stuck, and why.
pub const DOWNLOAD_STALL: Duration = Duration::from_secs(180);
/// How long a game may take to show up as running before the launch screen says it did not
/// start, counted from the launcher's last step (lot J-44).
pub const START_SECONDS: u64 = 90;
const START_TIMEOUT: Duration = Duration::from_secs(START_SECONDS);
/// A keyboard arrow this soon after the same move of a controller is Steam's copy of it (its
/// desktop configuration turns the cross into arrows): left out.
pub const ECHO: Duration = Duration::from_millis(150);
/// The service other `sherlockos-games` hand the Quick Access menu's toggle to.
pub const SERVICE: &str = "sherlockos-games";
/// How long the menu takes to leave the screen before a screenshot.
const SCREENSHOT_DELAY: Duration = Duration::from_millis(350);

/// The Quick Access menu's surface: the whole screen, in front of a game in full screen, its
/// keyboard taken while it is open.
fn quick_surface() -> iced_exwlshell::reexport::NewLayerShellSettings {
    use iced_exwlshell::reexport::{
        Anchor, KeyboardInteractivity, Layer, LayerSize, NewLayerShellSettings,
    };
    NewLayerShellSettings {
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        layer: Layer::Overlay,
        size: LayerSize::FILL,
        exclusive_zone: Some(-1),
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        namespace: Some(String::from("sherlockos-quick-access")),
        ..NewLayerShellSettings::default()
    }
}

/// Starts `program` with `args`, in a process group of its own, reaped on a thread; `failure`
/// says it when it cannot start.
fn run(program: PathBuf, args: Vec<String>, failure: Failure) -> Task<Message> {
    use std::os::unix::process::CommandExt;
    let mut command = std::process::Command::new(&program);
    command
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    sherlock_ui::gpu::for_child(&mut command);
    crate::quick::as_application(&mut command);
    match command.process_group(0).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            Task::none()
        }
        Err(error) => Task::done(Message::Done(Err(notice::failed(failure, &error)))),
    }
}

/// A call to an icon of the notification area (lot G-12b), its failure said with its name.
fn tray_task(
    name: String,
    call: impl std::future::Future<Output = zbus::Result<()>> + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            call.await
                .map_err(|error| notice::failed(Failure::Open(name), &error))
        },
        Message::QuickDone,
    )
}

/// The entries under `parent` of the menu `path` of the item `key`, read off the interface
/// thread, for a page titled `title` (lot G-12b).
fn tray_menu_task(key: String, path: String, title: String, parent: i32) -> Task<Message> {
    let failure = Failure::Open(title.clone());
    Task::perform(
        async move {
            let read = crate::tray::menu(key.clone(), path.clone(), parent).await;
            read.map(|entries| (key, path, title, entries))
                .map_err(|error| notice::failed(failure, &error))
        },
        |read| match read {
            Ok((key, path, title, entries)) => Message::TrayMenuRead(key, path, title, entries),
            Err(failure) => Message::QuickDone(Err(failure)),
        },
    )
}

/// Asks the compositor to show another window of the game mode, or to close it (lot J-47). A
/// request that cannot be written is only logged: the row stays, or comes back, as it is.
fn ask_window(places: Option<quick::Places>, id: u32, show: bool) -> Task<Message> {
    let Some(places) = places else {
        return Task::none();
    };
    Task::perform(
        async move {
            if let Err(error) = quick::ask_window(&places, id, show) {
                tracing::warn!(id, show, "asking for a window of the game mode: {error}");
            }
        },
        |()| Message::QuickDone(Ok(())),
    )
}

/// The vibrations: their length in milliseconds, their strong and weak motors out of 65535.
const RUMBLE_TEST: (u16, u16, u16) = (400, 40_000, 20_000);
const RUMBLE_DONE: (u16, u16, u16) = (120, 24_000, 12_000);
/// The file that lets the compositor show Steam's sign-in window (ADR 0062).
const SIGN_IN_MARK: &str = "sherlockos-steam-signin";

pub type Sources = Arc<Vec<Box<dyn Source>>>;

/// The id of the grids' scrollable, which the focus moves.
pub const GRID: &str = "games-grid";
/// Sherlock's sheet: its frame, and what scrolls in it (issue #964).
pub const SHERLOCK_FRAME: &str = "games-sherlock-frame";
pub const SHERLOCK_SHEET: &str = "games-sherlock-sheet";

/// The three sections of the header (lot J-37): resume, find, follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    /// « Accueil »: « Reprendre », then the shelves « Récents », « Favoris », « Lanceurs ».
    Home,
    /// « Bibliothèque »: every game, and the search's results.
    Library,
    Downloads,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Home, Self::Library, Self::Downloads];

    pub fn label(self) -> Tr {
        match self {
            Self::Home => t::HOME,
            Self::Library => t::LIBRARY,
            Self::Downloads => t::DOWNLOADS,
        }
    }
}

/// What is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    /// No source of games is installed.
    NoSource,
    /// No account signed in yet (Steam).
    SignIn,
    /// The launcher running in the background crashed twice in a row or hung (issue #863).
    LauncherDown,
    Tab(Tab),
    Game(Id),
    /// « Manettes », one level under « Menu »: B goes back to the section it was opened over.
    Controllers,
}

/// A sheet over a game's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    /// « Désinstaller … ? », from the « Options » panel (lot J-42).
    Uninstall,
    /// Sherlock's « Rendre compatible »: why the game fails, and the fixes to try (lot J-31).
    Sherlock,
    /// « Installer »: the size, the free space, the library, then Steam (issue #897).
    Install,
}

/// What a part of the screen does when chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Desktop,
    Tab(Tab),
    Open(Id),
    Play(Id),
    /// « Installer »: our sheet, then the game's launcher (#862, #897).
    Install(Id),
    CancelDownload(Id),
    Verify(Id),
    /// The « Options » panel of a game (lot J-42), and a row of it.
    Options(Id),
    Setting(options::Action),
    Confirm,
    /// « Tout supprimer » on the uninstall's sheet, held: the game's files kept by
    /// « Désinstaller » go too, with older installs (lot G-08b).
    ConfirmAll,
    Back,
    SignIn,
    /// Puts the game in « Favoris », or takes it out.
    Favorite(Id),
    /// Asks Sherlock why the game fails.
    Sherlock(Id),
    /// A fix of Sherlock's diagnosis, by its place: made, or tried again.
    Fix(usize),
    /// « Voir le journal » in Sherlock's sheet, and « Annuler le correctif » (lot J-51).
    Journal,
    Undo,
    /// « Jouer quand même » on the launch screen, after the checks found something.
    PlayAnyway(Id),
    /// Opens a launcher's own interface, by its source's key.
    Launcher(&'static str),
    /// « Quitter le jeu » on the home's hero, held: ends the game running (lot J-38).
    Quit,
    /// Opens the game's page in its launcher.
    OpenIn(Id),
    /// « Reprendre »: a download Steam paused, or left without its manifest, taken up again in
    /// Steam, unseen (issue #913).
    ResumeIn(Id),
    /// Opens the keyboard to search the library.
    Search,
    /// A filter of the library's bar, « Trier par », « Effacer la recherche » (lot J-39).
    Filter(library::Filter),
    Sort,
    ClearSearch,
    /// A key of the on-screen keyboard, by its row and column.
    Key(usize, usize),
    /// Makes a controller vibrate, by its event device.
    Rumble(String),
    /// « Appairer une manette Bluetooth » and its page (lot J-52b).
    Pair(controllers::Pick),
    /// A choice on a step of the onboarding (lot J-34).
    Onboard(Choice),
    /// « Se connecter », « Installer » or « Afficher » on a service's card.
    Connect(Service),
    /// « Terminé » under a service's own window.
    ConnectDone,
    /// « Réessayer » under Steam's sign-in, once it is late.
    ConnectRetry,
    /// The round button in the header: the « Menu » panel (lot J-36).
    Accounts,
    /// A row of the « Menu » panel.
    Account(accounts::Action),
    /// « Réessayer » once the background launcher crashed or hung.
    Retry,
    /// « Plus tard »: the library without it, until it comes back.
    Later,
    /// « Fermer » on a banner: the failure it said is put away (lot J-40).
    Dismiss,
    /// « Wi-Fi » on the banner of no network: « Accès rapide ».
    QuickAccess,
    /// « Réessayer » on the banner of Discord's failed install (lot J-49).
    InstallDiscord,
    /// « Réessayer » on a game whose install failed: its source's launcher installs it again
    /// (the RSI Launcher's helper, lot G-08b).
    Reinstall(Id),
}

/// What the checks before a launch found (lot J-44).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// Bytes left on the game's library.
    Space(u64),
    /// A dedicated card, without the driver that runs games on it.
    Driver,
    /// Files of the game to verify.
    Damaged,
}

/// A change under way.
#[derive(Debug, Clone)]
pub struct Busy {
    pub label: String,
    /// Bytes done and in all, for a move.
    pub bytes: Option<(Arc<AtomicU64>, u64)>,
}

/// The whole library, read now and then.
#[derive(Debug, Clone, Default)]
pub struct Full {
    pub games: Vec<Listed>,
    pub libraries: Vec<Library>,
    pub tools: Vec<Tool>,
    pub signed_in: bool,
    /// What each source can do, by its key.
    pub capabilities: HashMap<String, Capabilities>,
    /// Proton or native, the Documents' link, of each game, read with the library.
    pub details: HashMap<Id, source::Details>,
}

/// What is read every second.
#[derive(Debug, Clone, Default)]
pub struct Quick {
    pub downloads: Vec<(Id, Progress)>,
    pub running: Option<Id>,
    pub signed_in: bool,
    /// How each source's background launcher is doing, by the source's key.
    pub health: Vec<(&'static str, Health)>,
    /// A network leads somewhere, as NetworkManager says; unknown without it (lot J-37).
    pub online: Option<bool>,
    /// What the launcher does for the game asked to start (lot J-44).
    pub starting: Option<source::Starting>,
    /// What the sources say changed in their libraries, together (issue #930).
    pub stamp: Option<u64>,
}

/// The speed of a download, from the bytes seen a moment ago.
#[derive(Debug, Clone, Copy)]
pub struct Rate {
    pub seen: (Instant, u64),
    /// Bytes per second, smoothed.
    pub speed: f64,
}

/// A game's pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Picture {
    Cover,
    Hero,
    /// The hero, small and blurred: the background of the screens.
    Backdrop,
    Logo,
    /// The wide picture of a home shelf's tile (lot J-38).
    Header,
}

#[iced_exwlshell::to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    Loaded(Box<Full>),
    Refreshed(Box<Quick>),
    Tick(Instant),
    Frame(Instant),
    /// The theme of the appearance file changed (lot UX-03).
    Theme(sherlock_ui::color::Theme),
    Press(Press),
    Key(Press),
    Activate(Target),
    Picture(Id, Picture, Option<crate::picture::Pic>),
    /// A change ended: what to say, or what failed (lot J-40).
    Done(Result<Tr, Failure>),
    /// The machine made ready for a game (J-25), and put back.
    Entered(crate::surroundings::Kept),
    Left,
    /// A window's size, when it opens and when it changes.
    Resized(window::Id, Size),
    Closed(window::Id),
    /// A window got the keyboard, or lost it.
    Front(window::Id, bool),
    /// A controller pressed, released, came or went.
    Pad(pad::Event),
    /// What BlueZ answers while a controller is paired (lot J-52b).
    Bluetooth(controllers::Bt),
    /// A button or key let go.
    Released(Press),
    /// Text typed on a physical keyboard.
    Typed(String),
    /// The pointer pressed a button: the last input (lot J-35).
    Pointer,
    /// The wheel turned or the touchpad scrolled: the last input too, and the grid is left
    /// where it is put (lot J-58).
    Wheel,
    /// The grid's scrollable is at this offset, as it says.
    GridScrolled(f32),
    /// The pointer pressed or let go the confirmation held.
    HoldStart,
    HoldEnd,
    /// An answer of « Revenir au bureau ? » clicked (lot J-48).
    Leave(leave::Answer),
    /// A press on « Éteindre » of the menu: the row is focused, then held (lot J-53).
    HoldPowerOff,
    /// Another `sherlockos-games` asked something: the guide button's or Super + G's
    /// Quick Access menu.
    Service(launcher::service::Request),
    /// The Quick Access menu: opened or closed, what it shows read, a change made, a network
    /// joined.
    QuickToggle,
    /// A part of the menu clicked, or its value changed by the pointer.
    QuickItem(quick::Item),
    QuickAdjust(quick::Item, bool),
    QuickRead(Box<quick::Status>),
    QuickDone(Result<(), Failure>),
    /// A level of the menu of an icon of the notification area read (lot G-12b): the item's
    /// key, its menu's path, the level's title and its entries.
    TrayMenuRead(String, String, String, Vec<crate::tray::Entry>),
    /// A network joined, by its name.
    Joined(String, Result<system_services::network::Outcome, Failure>),
    /// « Paramètres » (lot J-59): what it shows read, a change done, a row or a section
    /// clicked, a value moved by the pointer.
    SettingsRead(Box<crate::settings::Status>),
    SettingsDone(settings::Done),
    SettingsItem(crate::settings::Item),
    SettingsAdjust(crate::settings::Item, bool),
    SettingsSection(crate::settings::Section),
    /// What the session's polkit agent says (lot J-60).
    Polkit(system_services::agent::Event),
    /// The capture of « Accès rapide » taken by the compositor, or not (lot J-40).
    Captured(bool),
    /// Sherlock's diagnosis of a game, and the end of its journal.
    Diagnosed(Id, Box<games::compat::Diagnosis>, Option<Vec<String>>),
    /// A fix of Sherlock's sheet made, and what undoes it; or undone (lot J-51).
    Fixed(Id, Result<Option<games::compat::Undo>, Failure>),
    /// The services of « Tes comptes », read again.
    Probed(Vec<(Service, Presence)>),
    /// Steam's updater and web helper, read while its sign-in window is awaited.
    Opened(onboard::Opening),
    /// A service installed from its card.
    Installed(Service, Result<(), String>),
    /// The persona name of Steam's account, read for the account menu.
    Persona(Option<String>),
    /// What logind lets the menu offer: sleep, power off (lot J-53).
    Offered(Option<bool>, Option<bool>),
    /// Discord installed from the Quick Access menu: opened then.
    DiscordInstalled(Result<(), String>),
    /// Discord's window shown again (`true`) or hidden, from the band under it.
    DiscordPanel(bool),
    /// The facts of a game's « Sur cet ordinateur », read as its page opens.
    Facts(Id, Box<page::Facts>),
    /// The card a game was seen rendering on after its launch, if it was (lot J-43).
    CardSeen(Id, Option<crate::offload::Card>),
    /// A file chosen for « Ajouter un jeu », and the game added (lot G-10).
    Picked(add::Pick, add::Picked),
    Added(Result<(Id, String), Failure>),
}

pub struct App {
    pub sources: Sources,
    pub full: Full,
    pub quick: Quick,
    /// The library was read once.
    pub loaded: bool,
    pub screen: Screen,
    pub sheet: Option<Sheet>,
    /// What the uninstall of the sheet can leave behind, read when it opened (lot G-08b): it
    /// then offers « Tout supprimer » beside « Désinstaller ».
    pub leftovers: Option<source::Leftovers>,
    pub focus: Focus,
    /// The focus of each section and the part it was on, given back when it shows again.
    tab_focus: HashMap<Tab, (Focus, Option<Target>)>,
    /// The section a level below goes back to, which its back button names.
    pub last_tab: Tab,
    /// Where the focus was when a sheet opened: given back when it closes.
    sheet_from: Focus,
    /// The screen « Manettes » was opened over, and its focus: where B leads.
    controllers_from: Option<(Screen, Focus)>,
    pub pictures: HashMap<(Id, Picture), crate::picture::Pic>,
    /// Pictures asked for, so that each is decoded once.
    asked: std::collections::HashSet<(Id, Picture)>,
    pub busy: Option<Busy>,
    /// The toast: a result that needs no answer, shown `games::TOAST` from `notice_since`
    /// (lot J-40).
    pub notice: Option<String>,
    /// What failed last, said in a banner until it is closed or another action starts (lot
    /// J-40).
    pub failure: Option<Failure>,
    /// The banner's action has the focus: up from the content reaches it.
    pub banner_focus: bool,
    notice_since: Option<Instant>,
    /// The surface of a toast over a game or another window.
    toast_window: Option<window::Id>,
    /// Installs asked while a change is under way: handed to the launcher once it is free.
    pub queue: VecDeque<Id>,
    /// The downloads that left the list since the interface started, and at what time:
    /// « Terminés » (lot J-45).
    pub finished: Vec<(Id, String)>,
    pub rates: HashMap<Id, Rate>,
    /// Each download's bytes as last seen changing, and since when.
    pub moved: HashMap<Id, (u64, Instant)>,
    /// « Plus tard » chosen on the screen of a launcher down: not shown again until it is back.
    pub down_later: bool,
    /// The launch screen, from « Jouer » until the game ran or failed (lot J-44).
    pub launch: Option<launch::Launch>,
    /// A launch cancelled, and when: the game is ended if it starts all the same.
    pub cancelled: Option<(Id, Instant)>,
    /// What was changed for the game running, to be put back when it ends.
    pub kept: Option<crate::surroundings::Kept>,
    /// A first look at the running game was taken since the interface started.
    pub looked: bool,
    /// When the game running was seen starting; `None` when it ran before the library was read.
    pub game_since: Option<Instant>,
    /// The game whose play time the interface counts, its launcher keeping none (lot G-14), and
    /// since when it runs.
    played: Option<(Id, Instant)>,
    /// The machine has a dedicated card.
    pub dedicated: bool,
    /// The input used last: the hints' marks or key caps, the focus ring (lot J-35).
    pub input: crate::input::Used,
    /// The main window has the keyboard: no game nor other window in front (issue #867).
    pub front: bool,
    last_pad: Option<(Press, Instant)>,
    last_full: Instant,
    /// The sources' library stamp last seen, to read the library again when it changes.
    stamp: Option<u64>,
    pub documents: PathBuf,
    /// The window's size at a scale of 1.
    pub screen_size: Size,
    pub motion: Motion,
    /// The games the user put in « Favoris », in our own file (every source alike).
    pub favorites: Vec<Id>,
    favorites_file: Option<PathBuf>,
    /// The vendors of the integrated and the dedicated cards (« AMD », « NVIDIA »).
    pub cards: (Option<&'static str>, Option<&'static str>),
    /// The controllers plugged in, the family of the one used last.
    pub controllers: Vec<Controller>,
    pub kind: Kind,
    /// What « Manettes » says besides their names (lot J-52).
    pub pads: controllers::Pads,
    /// A destructive confirmation held since then.
    pub hold: Option<Instant>,
    /// What was last chosen and when (lot UX-32d): drawn pressed for `look::PRESS_HELD`, so
    /// that A or Enter is seen as a click is.
    pub pressed: Option<(Target, Instant)>,
    /// When A or Enter was last pressed: what has the focus is drawn pressed until
    /// `look::PRESS_HELD` after it, in a panel too (lot UX-32d).
    pub selected_at: Option<Instant>,
    /// « Revenir au bureau ? », while it asks (lot J-48).
    pub leave: Option<leave::Leave>,
    /// When the switch to the desktop was asked: the compositor stops in a moment.
    pub switching: Option<Instant>,
    /// The on-screen keyboard, when open.
    pub keyboard: Option<Keyboard>,
    /// The library's search.
    pub search: String,
    /// The library's filter and sort (lot J-39).
    pub filter: library::Filter,
    pub sort: library::Sort,
    /// Where the search opened, the focus there and the section it went back to: given back
    /// when it is cancelled.
    search_from: (Screen, Focus, Tab),
    /// The Quick Access menu, when open, and its surface; the keyboard of a Wi-Fi password.
    pub menu: Option<Menu>,
    quick_window: Option<window::Id>,
    pub quick_keyboard: Option<(Keyboard, system_services::network::Network)>,
    pub quick_places: Option<quick::Places>,
    /// « Paramètres », while it shows (lot J-59).
    pub settings: Option<crate::settings::Settings>,
    /// The password polkit asks for, while it shows (lot J-60).
    pub auth: Option<polkit::Auth>,
    /// Sherlock asked about a game, while his sheet shows (lot J-51).
    pub sherlock: Option<sherlock::Case>,
    /// The facts of the page's game, read as it opened.
    pub facts: Option<(Id, page::Facts)>,
    /// The session's places, as the sources read them.
    pub places: Option<source::Places>,
    /// Requests of the other `sherlockos-games` (`--quick-access`).
    service: Option<launcher::service::Inbox>,
    /// The time shown in the header, the clock's when `None` (the captures fix it).
    pub clock: Option<String>,
    /// The pictures cropped to the boxes they fill, by picture and size.
    crops: std::cell::RefCell<HashMap<(usize, u32, u32), iced::widget::image::Handle>>,
    pub window: Option<window::Id>,
    /// Started by the session of the game mode: « Bureau » switches the session.
    session: bool,
    /// The onboarding, while shown (lot J-34), and what it keeps between two starts.
    pub onboarding: Option<Onboarding>,
    pub saved: onboard::Saved,
    state_file: Option<PathBuf>,
    /// The services of « Tes comptes », as read last.
    pub accounts: Vec<(Service, Presence)>,
    /// A service signing in through its own window, over our frame, since then (for Steam,
    /// since its update was last seen), and what Steam does meanwhile.
    pub connecting: Option<(Service, Instant)>,
    pub opening: onboard::Opening,
    /// A service just signed in: its card glows.
    pub connected: Option<(Service, Instant)>,
    /// Discord's window in the game mode, as the compositor said last (lot Q-220).
    pub discord_panel: quick::Panel,
    /// Discord's Flatpak installing, since then.
    pub discord_install: Option<Instant>,
    /// Discord as read last, once a second (lot J-49): `discord_state` says it.
    pub discord: quick::DiscordState,
    /// Discord's process ran at the last look, in the game mode's session (ADR 0066).
    discord_ran: bool,
    /// The player asked « Quitter Discord »: it is not started again.
    discord_quit: bool,
    /// When Discord was started again after it went away.
    discord_restarts: Vec<Instant>,
    /// The variables Steam's client gets, for the sources found again: never the card's nor
    /// MangoHud's (lot Q-321).
    offload: Vec<(String, String)>,
    /// The game last started with MangoHud's variables: its counter and its frame limit change
    /// at once while it runs; another game's only at its next launch (lot Q-321).
    pub mangohud_in: Option<Id>,
    /// The card of each game: chosen, given in its launch options, seen after a launch (lot
    /// J-43).
    pub gpu: crate::offload::Cards,
    /// The « Menu » panel of ≡, F10 or the header's round button, while it shows.
    pub account_menu: Option<accounts::Menu>,
    /// The « Options » panel of a game, while it shows (lot J-42).
    pub options: Option<options::Options>,
    /// The games whose « Compteur de performances » is on.
    pub counter: options::Counter,
    /// The file through which Steam's install dialog is answered unseen (`install.rs`).
    pub install_mark: Option<PathBuf>,
    /// The game whose install was asked for unseen, and since when, until the answer is said.
    pub install_asked: Option<(u32, Instant)>,
    /// The request is a paused download's « Reprendre », not an install (issue #913).
    pub install_resume: bool,
    /// When the compositor said it pressed Steam's button: the download is then looked for.
    pub install_accepted: Option<Instant>,
}

/// A press made at `at` is still drawn: less than `look::PRESS_HELD` ago. Never in a capture,
/// which shows the screen at rest (`AtRest`).
fn held(at: Instant) -> bool {
    at.elapsed() < look::PRESS_HELD && !AtRest::now()
}

/// While one is held, on this thread, a press is not drawn: the captures show the screen at
/// rest, not the press of the choice that led to it (lot UX-32d).
#[cfg(test)]
pub(crate) struct AtRest;

#[cfg(test)]
thread_local! {
    static AT_REST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
impl AtRest {
    pub(crate) fn hold() -> Self {
        AT_REST.with(|cell| cell.set(true));
        Self
    }

    fn now() -> bool {
        AT_REST.with(std::cell::Cell::get)
    }
}

#[cfg(test)]
impl Drop for AtRest {
    fn drop(&mut self) {
        AT_REST.with(|cell| cell.set(false));
    }
}

#[cfg(not(test))]
struct AtRest;

#[cfg(not(test))]
impl AtRest {
    fn now() -> bool {
        false
    }
}

impl App {
    pub fn new(session: bool) -> (Self, Task<Message>) {
        let places = source::Places::of_session();
        let home = places.as_ref().map(|p| p.home.clone()).unwrap_or_default();
        let config = places
            .as_ref()
            .map(|p| p.config_home.clone())
            .unwrap_or_default();
        let drm = std::path::Path::new("/sys/class/drm");
        let offload = crate::offload::variables(drm);
        let quick_places = quick::Places::of_session();
        // Nothing for every game: MangoHud's variables go to each game alone, in its launch
        // options with its card's (`game_variables`); on Steam's client they hooked every
        // game's swapchain, its counter off. The client itself starts on the dedicated card
        // through its runner, as the desktop starts it (`offload::steam_runner`, lot Q-321).
        let variables: Vec<(String, String)> = Vec::new();
        let mut app = Self::with_sources(discover(places.as_ref(), &variables), session);
        app.offload = variables;
        app.quick_places = quick_places;
        app.install_mark = install::mark_file();
        // Steam shown by the user in a previous run: hidden again until he opens it.
        steam_shown(false);
        app.places = places.clone();
        app.service = launcher::instance::runtime_dir().and_then(|dir| {
            match launcher::service::listen(&dir, SERVICE)
                .and_then(|s| s.map(|s| s.spawn()).transpose())
            {
                Ok(inbox) => inbox,
                Err(error) => {
                    tracing::warn!(%error, "no Quick Access menu from Super + G");
                    None
                }
            }
        });
        app.dedicated = !offload.is_empty();
        app.documents = games::documents::folder(&home, &config);
        let file = config.join("sherlockos/games-favorites");
        app.favorites = crate::favorites::read(&file);
        app.favorites_file = Some(file);
        let mangohud = app
            .quick_places
            .as_ref()
            .filter(|p| quick::limiter_installed(p))
            .map(quick::Places::mangohud);
        app.counter = options::Counter::read(config.join("sherlockos/games-counter"), mangohud);
        app.cards = crate::offload::vendors(drm);
        app.gpu = crate::offload::Cards::read(drm, config.join("sherlockos/games-cards"));
        // Steam installed, never started: its folder comes with its first sign-in.
        if app.sources.is_empty()
            && app
                .quick_places
                .as_ref()
                .is_some_and(|p| p.program("steam").is_some())
        {
            app.screen = Screen::SignIn;
        }
        let state = onboard::state_file(&home);
        app.saved = onboard::load(&state);
        app.state_file = Some(state);
        if onboard::shows_by_itself(session, &app.saved) {
            app.onboarding = Some(Onboarding::first());
            app.focus = Focus::at(0, 0);
        }
        let load = Task::batch([app.load(), app.probe()]);
        (app, load)
    }

    /// The interface on `sources`, nothing read yet.
    pub fn with_sources(sources: Sources, session: bool) -> Self {
        let now = Instant::now();
        Self {
            screen: if sources.is_empty() {
                Screen::NoSource
            } else {
                Screen::Tab(Tab::Home)
            },
            sources,
            full: Full::default(),
            quick: Quick::default(),
            loaded: false,
            sheet: None,
            focus: Focus::default(),
            tab_focus: HashMap::new(),
            last_tab: Tab::Home,
            sheet_from: Focus::default(),
            controllers_from: None,
            pictures: HashMap::new(),
            asked: std::collections::HashSet::new(),
            busy: None,
            notice: None,
            failure: None,
            banner_focus: false,
            notice_since: None,
            toast_window: None,
            queue: VecDeque::new(),
            finished: Vec::new(),
            rates: HashMap::new(),
            moved: HashMap::new(),
            down_later: false,
            launch: None,
            cancelled: None,
            kept: None,
            looked: false,
            game_since: None,
            played: None,
            dedicated: false,
            input: crate::input::Used::default(),
            front: true,
            last_pad: None,
            last_full: now,
            stamp: None,
            documents: PathBuf::new(),
            screen_size: Size::new(look::REFERENCE.0, look::REFERENCE.1),
            motion: Motion::new(now),
            favorites: Vec::new(),
            favorites_file: None,
            controllers: Vec::new(),
            kind: Kind::default(),
            pads: controllers::Pads::default(),
            hold: None,
            pressed: None,
            selected_at: None,
            leftovers: None,
            leave: None,
            switching: None,
            keyboard: None,
            search: String::new(),
            filter: library::Filter::All,
            sort: library::Sort::LastPlayed,
            search_from: (Screen::Tab(Tab::Home), Focus::default(), Tab::Home),
            menu: None,
            quick_window: None,
            quick_keyboard: None,
            quick_places: None,
            settings: None,
            auth: None,
            service: None,
            sherlock: None,
            facts: None,
            places: None,
            cards: (None, None),
            clock: None,
            crops: std::cell::RefCell::new(HashMap::new()),
            window: None,
            session,
            onboarding: None,
            saved: onboard::Saved::default(),
            state_file: None,
            accounts: Vec::new(),
            connecting: None,
            opening: onboard::Opening::default(),
            discord_panel: quick::Panel::Closed,
            discord_install: None,
            discord: quick::DiscordState::default(),
            discord_ran: false,
            discord_quit: false,
            discord_restarts: Vec::new(),
            connected: None,
            offload: Vec::new(),
            mangohud_in: None,
            gpu: crate::offload::Cards::default(),
            account_menu: None,
            options: None,
            counter: options::Counter::default(),
            install_mark: None,
            install_asked: None,
            install_resume: false,
            install_accepted: None,
        }
    }

    pub fn open_window(
        &mut self,
        settings: iced_exwlshell::actions::IcedXdgWindowSettings,
    ) -> Task<Message> {
        let (id, open) = Message::base_window_open(settings);
        self.window = Some(id);
        // After the window is asked for: the runtime drops a maximize for a window it does not
        // know yet, and a batch could give it first (lot Q-210).
        open.chain(window::maximize(id, true))
    }

    /// The interface's scale: the board's sizes grow with the screen (a television at 1080p),
    /// never below 1.
    pub fn scale_factor(&self) -> f32 {
        let (w, h) = look::REFERENCE;
        (self.screen_size.width / w)
            .min(self.screen_size.height / h)
            .clamp(1.0, look::MAX_SCALE)
    }

    /// The margin around the interface: wider on a television than on a Steam Deck (lot G-13).
    pub fn margin(&self) -> f32 {
        look::margin(self.logical().width)
    }

    /// The window's size as the view lays it out.
    pub fn logical(&self) -> Size {
        let scale = self.scale_factor();
        Size::new(
            self.screen_size.width / scale,
            self.screen_size.height / scale,
        )
    }

    fn load(&self) -> Task<Message> {
        if self.sources.is_empty() {
            return Task::none();
        }
        let sources = self.sources.clone();
        Task::perform(
            async move {
                let mut full = Full {
                    signed_in: sources.iter().all(|s| s.signed_in()),
                    ..Full::default()
                };
                for source in sources.iter() {
                    let games = source.games();
                    for game in games.iter().filter(|g| g.installed) {
                        full.details
                            .insert(game.id.clone(), source.details(&game.id));
                    }
                    full.games.extend(games);
                    full.libraries.extend(source.libraries());
                    full.tools.extend(source.tools());
                    full.capabilities
                        .insert(source.key().to_owned(), source.capabilities());
                }
                sort(&mut full.games);
                Box::new(full)
            },
            Message::Loaded,
        )
    }

    fn refresh(&self) -> Task<Message> {
        if self.sources.is_empty() {
            return Task::none();
        }
        let sources = self.sources.clone();
        let launching = self
            .launch
            .as_ref()
            .filter(|l| l.phase == launch::Phase::Starting)
            .map(|l| l.id.clone());
        Task::perform(
            async move {
                let starting = launching
                    .and_then(|id| Some((source::source_of(&sources, &id)?, id)))
                    .and_then(|(source, id)| source.starting(&id));
                let running = sources.iter().find_map(|s| s.running());
                // The journal of the game running stays under its cap (issue #934).
                if let Some(id) = &running
                    && let Some(source) = source::source_of(&sources, id)
                {
                    source.bound_log(id);
                }
                Box::new(Quick {
                    downloads: sources.iter().flat_map(|s| s.downloads()).collect(),
                    running,
                    signed_in: sources.iter().all(|s| s.signed_in()),
                    health: sources.iter().map(|s| (s.key(), s.health())).collect(),
                    online: quick::online().await,
                    starting,
                    stamp: library_stamp(&sources),
                })
            },
            Message::Refreshed,
        )
    }

    pub fn source(&self, id: &Id) -> Option<&dyn Source> {
        source::source_of(&self.sources, id)
    }

    /// The name of `id`, for a sentence: its own, or its id when it is not read.
    fn name_of(&self, id: &Id) -> String {
        self.game(id)
            .map_or_else(|| id.to_string(), |g| g.name.clone())
    }

    /// The launcher `id` comes from, by its name: « Steam » when it is not known.
    fn launcher_of(&self, id: &Id) -> String {
        self.source(id).map_or("Steam", |s| s.name()).to_owned()
    }

    pub fn capabilities(&self, id: &Id) -> Capabilities {
        self.full
            .capabilities
            .get(id.source())
            .copied()
            .unwrap_or_default()
    }

    /// The game of `id`, as last read.
    pub fn game(&self, id: &Id) -> Option<&Listed> {
        self.full.games.iter().find(|g| &g.id == id)
    }

    /// The name of the first source whose background launcher crashed or hung, and how.
    pub fn trouble(&self) -> Option<(&'static str, Health)> {
        self.quick.health.iter().find_map(|(key, health)| {
            matches!(health, Health::Stalled | Health::Crashing).then(|| {
                let name = self.sources.iter().find(|s| s.key() == *key);
                (name.map_or("Steam", |s| s.name()), *health)
            })
        })
    }

    /// How the background launcher of `id`'s source is doing.
    pub fn health(&self, id: &Id) -> Health {
        self.quick
            .health
            .iter()
            .find(|(key, _)| *key == id.source())
            .map_or(Health::Fine, |(_, h)| *h)
    }

    /// How long the download of `id` has received nothing, once that is `DOWNLOAD_STALL` or more
    /// and no other download moves meanwhile (it would only wait its turn).
    pub fn stalled(&self, id: &Id) -> Option<Duration> {
        if !matches!(
            self.progress(id).map(|p| p.status),
            Some(Status::Downloading | Status::Queued)
        ) {
            return None;
        }
        let since = self.moved.get(id)?.1.elapsed();
        let others_move = self
            .moved
            .iter()
            .any(|(other, (_, at))| other != id && at.elapsed() < DOWNLOAD_STALL);
        (since >= DOWNLOAD_STALL && !others_move).then_some(since)
    }

    /// Where the download of `id` stands, as read a second ago.
    pub fn progress(&self, id: &Id) -> Option<Progress> {
        self.quick
            .downloads
            .iter()
            .find(|(d, _)| d == id)
            .map(|(_, p)| *p)
    }

    pub fn queued(&self, id: &Id) -> bool {
        self.queue.iter().any(|q| q == id)
    }

    /// Ready to play: installed, and no download of it under way.
    pub fn playable(&self, id: &Id) -> bool {
        self.game(id).is_some_and(|g| g.installed) && self.progress(id).is_none()
    }

    /// The shelves of « Accueil » under its hero, one line of wide tiles each (lot J-38):
    /// « Récents » without the hero's game, then « Favoris », each shown when it holds a game.
    pub fn shelves(&self) -> Vec<(Tr, Vec<&Listed>)> {
        let hero = self.hero().map(|g| &g.id);
        let recent = self
            .full
            .games
            .iter()
            .filter(|g| g.last_played.is_some() && Some(&g.id) != hero)
            .take(look::RECENT_MAX)
            .collect();
        let favorites = self
            .full
            .games
            .iter()
            .filter(|g| self.favorites.contains(&g.id))
            .take(look::RECENT_MAX)
            .collect();
        [(t::RECENT, recent), (t::FAVORITES, favorites)]
            .into_iter()
            .filter(|(_, games): &(Tr, Vec<&Listed>)| !games.is_empty())
            .collect()
    }

    /// The lines of the part of a section that scrolls: the library's lines of covers, the
    /// home's shelves and its launchers.
    pub fn grid_lines(&self) -> usize {
        match self.screen {
            Screen::Tab(Tab::Home) => {
                self.shelves().len() + usize::from(!self.launchers().is_empty())
            }
            Screen::Tab(Tab::Library) => self.grid().len().div_ceil(self.columns()),
            _ => 0,
        }
    }

    /// The height of one of those lines: covers and their names, or a shelf's tiles under its
    /// title on the home.
    pub fn line_height(&self) -> f32 {
        match self.screen {
            Screen::Tab(Tab::Home) => {
                look::GRID_TITLE + look::TILE.1 + look::UNDER_TILE + look::GRID_GAP
            }
            Screen::Tab(Tab::Library) => {
                self.library_cover().1 + look::UNDER_LIBRARY_COVER + look::GRID_GAP
            }
            _ => look::COVER_HEIGHT + look::UNDER_COVER + look::GRID_GAP,
        }
    }

    /// How many of those lines show at once, under the hero (`under_hero`) or alone.
    pub fn grid_shown(&self, under_hero: bool) -> usize {
        let mut room = self.page_room();
        if self.screen != Screen::Tab(Tab::Home) {
            // The library's bar over its grid.
            room -= library::BAR_HEIGHT + look::SMALL_GAP;
        }
        if under_hero {
            room -= self.hero_height() + look::GAP;
        }
        ((room / self.line_height()).floor() as usize).max(1)
    }

    /// The row where a section's grid starts: after the hero on the home, the bar in the
    /// library.
    pub fn grid_start(&self) -> usize {
        match self.screen {
            Screen::Tab(Tab::Home | Tab::Library) => 1,
            _ => 0,
        }
    }

    /// Whether the home shows its hero: while the focus is above the shelves, or on the first
    /// one when it fits whole under the hero, its names included (issue #854).
    pub fn hero_shown(&self) -> bool {
        let start = self.grid_start();
        let left = self.page_room() - self.hero_height() - look::GAP - look::GRID_TITLE;
        self.focus.row < start
            || (self.focus.row == start && left >= look::TILE.1 + look::UNDER_TILE)
    }

    /// The game of the hero (lot J-38): the one running, else the last played that is ready,
    /// else the first ready, never played yet. None while nothing is installed: the hero then
    /// says how to get a game.
    pub fn hero(&self) -> Option<&Listed> {
        self.quick
            .running
            .as_ref()
            .and_then(|id| self.game(id))
            .or_else(|| {
                self.full
                    .games
                    .iter()
                    .find(|g| g.last_played.is_some() && self.playable(&g.id))
            })
            .or_else(|| self.full.games.iter().find(|g| self.playable(&g.id)))
    }

    /// The downloads, the one under way first, then the queue.
    pub fn downloads(&self) -> Vec<&Listed> {
        let mut shown: Vec<&Listed> = self
            .quick
            .downloads
            .iter()
            .filter_map(|(id, _)| self.game(id))
            .collect();
        shown.extend(self.queue.iter().filter_map(|id| self.game(id)));
        shown
    }

    /// The parts of the screen, in rows, as the view draws them.
    pub fn targets(&self) -> Vec<Vec<Target>> {
        if let Some((service, _)) = self.connecting {
            return vec![match service {
                Service::Steam if self.steam_wait() == Some(onboard::Wait::Late) => {
                    vec![Target::ConnectRetry, Target::Back]
                }
                Service::Steam => vec![Target::Back],
                _ => vec![Target::ConnectDone],
            }];
        }
        if let Some(onboarding) = &self.onboarding {
            return self.onboarding_targets(onboarding);
        }
        if let Some(launch) = &self.launch {
            return launch.targets();
        }
        if self.account_menu.is_some() {
            return self.account_targets();
        }
        if self.options.is_some() {
            return self.option_targets();
        }
        if self.keyboard.as_ref().is_some_and(|k| k.onscreen) {
            return osk::LAYOUT
                .iter()
                .enumerate()
                .map(|(r, keys)| (0..keys.len()).map(|c| Target::Key(r, c)).collect())
                .collect();
        }
        if let (Screen::Game(_), Some(sheet)) = (&self.screen, self.sheet) {
            return self.sheet_targets(sheet);
        }
        // The header is not in the focus path (lot J-37): LB RB, Y and ≡ reach its parts.
        let open = |games: &[&Listed]| -> Vec<Target> {
            games.iter().map(|g| Target::Open(g.id.clone())).collect()
        };
        match &self.screen {
            Screen::NoSource => vec![vec![Target::Desktop]],
            Screen::SignIn => vec![vec![Target::SignIn, Target::Desktop]],
            Screen::LauncherDown => vec![match self.trouble() {
                Some((_, Health::Stalled)) => vec![Target::Retry, Target::Later],
                _ => vec![Target::Retry, Target::Later, Target::Desktop],
            }],
            Screen::Tab(Tab::Home) => {
                let mut rows = vec![match self.hero() {
                    // « Revenir au jeu » first (issue #916), « Quitter le jeu » held.
                    Some(hero) if self.quick.running.as_ref() == Some(&hero.id) => {
                        vec![Target::Play(hero.id.clone()), Target::Quit]
                    }
                    Some(hero) => {
                        vec![
                            Target::Play(hero.id.clone()),
                            Target::Options(hero.id.clone()),
                        ]
                    }
                    None if self.full.games.is_empty() => {
                        vec![Target::Launcher(games::source::steam::KEY)]
                    }
                    None => vec![Target::Tab(Tab::Library)],
                }];
                rows.extend(self.shelves().iter().map(|(_, games)| open(games)));
                let launchers = self.launchers();
                if !launchers.is_empty() {
                    rows.push(
                        launchers
                            .into_iter()
                            .map(|(key, _)| Target::Launcher(key))
                            .collect(),
                    );
                }
                rows
            }
            Screen::Tab(Tab::Library) => self.library_targets(),
            Screen::Controllers => self.controllers_rows(),
            Screen::Tab(Tab::Downloads) => self.download_targets(),
            Screen::Game(id) => self.game_targets(id),
        }
    }

    fn sheet_targets(&self, sheet: Sheet) -> Vec<Vec<Target>> {
        let mut rows: Vec<Vec<Target>> = match sheet {
            Sheet::Uninstall if self.leftovers.is_some() => {
                vec![vec![Target::Confirm], vec![Target::ConfirmAll]]
            }
            Sheet::Uninstall | Sheet::Install => vec![vec![Target::Confirm]],
            Sheet::Sherlock => return self.sherlock_targets(),
        };
        rows.push(vec![Target::Back]);
        rows
    }

    pub fn rows(&self) -> Rows {
        Rows(self.targets().iter().map(Vec::len).collect())
    }

    /// The part the focus is on.
    pub fn focused(&self) -> Option<Target> {
        let focus = self.focus.clamp(&self.rows());
        self.targets()
            .get(focus.row)
            .and_then(|row| row.get(focus.column))
            .cloned()
    }

    /// Whether `target` shows the focus ring: focused, and the last input not the pointer.
    /// Whether `target` is drawn pressed (lot UX-32d): chosen less than `look::PRESS_HELD`
    /// ago, or focused when A or Enter was pressed.
    pub fn shows_press(&self, target: &Target) -> bool {
        let chosen = self
            .pressed
            .as_ref()
            .is_some_and(|(t, at)| t == target && held(*at));
        chosen || (self.is_focused(target) && self.just_selected())
    }

    /// A or Enter was pressed less than `look::PRESS_HELD` ago.
    pub fn just_selected(&self) -> bool {
        self.selected_at.is_some_and(held)
    }

    pub fn is_focused(&self, target: &Target) -> bool {
        self.input.now.rings() && !self.banner_focus && self.focused().as_ref() == Some(target)
    }

    /// The game the focus is on, or the page's.
    pub fn focused_game(&self) -> Option<Id> {
        if let Screen::Game(id) = &self.screen {
            return Some(id.clone());
        }
        match self.focused() {
            Some(Target::Open(id) | Target::Play(id) | Target::CancelDownload(id)) => Some(id),
            _ => self.hero().map(|g| g.id.clone()),
        }
    }

    /// Shows `screen` with the focus on its main action; a section with the part it was left
    /// on, found again where it moved.
    fn show(&mut self, screen: Screen) -> Task<Message> {
        if let Screen::Tab(tab) = self.screen {
            self.tab_focus.insert(tab, (self.focus, self.focused()));
        }
        // The search is the library's: leaving the section clears it (lot J-39).
        if matches!(screen, Screen::Tab(tab) if tab != Tab::Library) {
            self.search.clear();
            self.keyboard = None;
        }
        if let Screen::Tab(tab) = screen {
            self.last_tab = tab;
        }
        self.screen = screen;
        self.sheet = None;
        let (focus, part) = match &self.screen {
            Screen::Tab(tab) => match self.tab_focus.get(tab) {
                Some(kept) => kept.clone(),
                None => (self.top(), None),
            },
            _ => (Focus::default(), None),
        };
        let targets = self.targets();
        let at = |f: Focus| targets.get(f.row).and_then(|row| row.get(f.column));
        self.focus = match part {
            Some(part) if at(focus) != Some(&part) => self.place_of(&part).unwrap_or(focus),
            _ => focus,
        }
        .clamp(&self.rows());
        self.motion.screen_changed();
        let facts = match &self.screen {
            Screen::Game(id) => self.read_facts(id.clone()),
            _ => Task::none(),
        };
        Task::batch([facts, self.focus_changed()])
    }

    /// Shows `screen` with the focus at `focus`: where B or « Annuler » leads back to.
    fn show_at(&mut self, screen: Screen, focus: Focus) -> Task<Message> {
        if self.screen != screen {
            let _ = self.show(screen);
        }
        self.focus = focus.clamp(&self.rows());
        self.focus_changed()
    }

    /// Where `target` is on the screen.
    fn place_of(&self, target: &Target) -> Option<Focus> {
        self.targets().iter().enumerate().find_map(|(r, row)| {
            row.iter()
                .position(|t| t == target)
                .map(|c| Focus::at(r, c))
        })
    }

    fn open_sheet(&mut self, sheet: Sheet) {
        self.sheet_from = self.focus;
        self.sheet = Some(sheet);
        self.focus = Focus::at(0, 0).clamp(&self.rows());
        self.motion.focus_moved();
    }

    /// A sheet done with: the focus back on the part that opened it.
    fn close_sheet(&mut self) {
        self.sheet = None;
        self.focus = self.sheet_from.clamp(&self.rows());
    }

    /// « Manettes », one level under the menu, over the screen it was opened on.
    pub(crate) fn open_controllers(&mut self) -> Task<Message> {
        self.controllers_from = Some((self.screen.clone(), self.focus));
        self.show(Screen::Controllers)
    }

    /// B (lot J-37): a sheet closes on the part that opened it; a level below goes back to
    /// where it was opened, on the part left; a section goes back to its top, and once there B
    /// does nothing.
    fn back(&mut self) -> Task<Message> {
        if self.sheet.is_some() {
            self.close_sheet();
            self.motion.focus_moved();
            return Task::none();
        }
        match &self.screen {
            Screen::Game(_) => self.show(Screen::Tab(self.last_tab)),
            Screen::Controllers if self.pads.search.is_some() => {
                self.search_back().unwrap_or_else(Task::none)
            }
            Screen::Controllers => match self.controllers_from.take() {
                Some((screen, focus)) => self.show_at(screen, focus),
                None => self.show(Screen::Tab(self.last_tab)),
            },
            Screen::LauncherDown => self.activate(Target::Later),
            Screen::Tab(Tab::Library) if !self.search.is_empty() => self.cancel_search(),
            Screen::Tab(_) if !self.at_top() => {
                self.focus = self.top();
                self.focus_changed()
            }
            _ => Task::none(),
        }
    }

    /// Whether the focus is on the first row of its section, its top, where B does nothing.
    pub fn at_top(&self) -> bool {
        self.focus.clamp(&self.rows()).row == self.top().row
    }

    /// The first row of a section: the library's first line of covers, under its bar.
    fn top(&self) -> Focus {
        if self.screen == Screen::Tab(Tab::Library) {
            self.library_top()
        } else {
            Focus::default().clamp(&self.rows())
        }
    }

    /// What the back button of a level below names: where B leads.
    pub fn back_label(&self) -> Tr {
        match (&self.screen, &self.controllers_from) {
            (Screen::Controllers, _) if self.pads.search.is_some() => t::CONTROLLERS,
            (Screen::Controllers, Some((Screen::Tab(tab), _))) => tab.label(),
            (Screen::Controllers, Some(_)) => t::BACK,
            _ => self.last_tab.label(),
        }
    }

    /// After the focus moved: the cover grows, the background follows, the shelf slides, the
    /// pictures of the game come.
    fn focus_changed(&mut self) -> Task<Message> {
        self.motion.focus_moved();
        let game = self.focused_game();
        self.motion
            .show_backdrop(game.as_ref().map(|g| g.as_str().to_owned()));
        self.motion.parallax_to(self.focus.column);
        let mut scroll = Task::none();
        if let Screen::Tab(tab @ (Tab::Home | Tab::Library)) = self.screen {
            let start = self.grid_start();
            let visible = self.grid_shown(tab == Tab::Home && self.hero_shown());
            let first = first_shown(
                self.focus.row.saturating_sub(start),
                self.grid_lines(),
                visible,
            );
            self.motion.slide_to(start, first, self.line_height());
            scroll = self.scroll_grid();
        }
        if self.sheet == Some(Sheet::Sherlock) {
            scroll = self.scroll_sherlock();
        }
        match game {
            Some(id) => {
                let mut wanted = vec![Picture::Backdrop];
                if matches!(self.screen, Screen::Game(_)) {
                    wanted.extend([Picture::Hero, Picture::Logo]);
                }
                if self.hero().is_some_and(|h| h.id == id) {
                    wanted.extend([Picture::Hero, Picture::Logo]);
                }
                let pictures: Vec<Task<Message>> =
                    wanted.into_iter().map(|p| self.picture(&id, p)).collect();
                Task::batch(pictures.into_iter().chain([scroll]))
            }
            None => scroll,
        }
    }

    /// Sherlock's sheet scrolled so that the part focused shows, on a screen too short for it
    /// whole (issue #964): its rows from the first fix to « Annuler », top to bottom.
    fn scroll_sherlock(&self) -> Task<Message> {
        let rows = self.sheet_targets(Sheet::Sherlock).len();
        let y = if rows > 1 {
            (self.focus.row as f32 / (rows - 1) as f32).clamp(0.0, 1.0)
        } else {
            1.0
        };
        iced::widget::operation::snap_to(
            SHERLOCK_SHEET,
            iced::widget::scrollable::RelativeOffset { x: 0.0, y },
        )
    }

    fn pointer_used(&mut self) {
        // Steam's desktop configuration clicks with the controller: its copy left out.
        let echo = self.last_pad.is_some_and(|(_, at)| at.elapsed() < ECHO);
        if !echo {
            self.input
                .used(Input::Pointer, self.hold.is_some(), Instant::now());
        }
    }

    /// Moves the grid to where its slide is now.
    fn scroll_grid(&self) -> Task<Message> {
        let offset = iced::widget::scrollable::AbsoluteOffset {
            x: 0.0,
            y: self.motion.slide(self.grid_start()),
        };
        iced::widget::operation::scroll_to(GRID, offset)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let (sheet, notice) = (self.sheet, self.notice.clone());
        let task = self.update_one(message);
        self.arrivals(sheet, notice.as_deref());
        task
    }

    /// After a message: a sheet that was not there, or a toast that says something else,
    /// arrives from now (lot UX-11). The clock is brought to now first: at rest no frame
    /// comes, and it is as old as the last one.
    fn arrivals(&mut self, sheet: Option<Sheet>, notice: Option<&str>) {
        let opened = self.sheet.is_some() && self.sheet != sheet;
        let said = self.notice.is_some() && self.notice.as_deref() != notice;
        if !(opened || said) {
            return;
        }
        self.motion.now = self.motion.now.max(Instant::now());
        if opened {
            self.motion.sheet_opened();
        }
        if said {
            self.motion.toast_shown();
        }
    }

    fn update_one(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Loaded(full) => return self.loaded(*full),
            Message::Refreshed(quick) => return self.refreshed(*quick),
            Message::Tick(now) if self.menu.is_some() => {
                if let Some(places) = &self.quick_places {
                    quick::link_discord_sockets(places);
                    self.discord_panel = quick::discord_panel(places);
                    self.discord = quick::discord_now(places);
                }
                self.launch_tick(now);
                let toast = self.toast_tick(now);
                let restart = self.discord_watch(now);
                return Task::batch([self.refresh(), self.read_quick(), toast, restart]);
            }
            Message::Tick(now) => {
                let toast = self.toast_tick(now);
                if let Some(places) = &self.quick_places {
                    quick::link_discord_sockets(places);
                    self.discord_panel = quick::discord_panel(places);
                    self.discord = quick::discord_now(places);
                }
                self.launch_tick(now);
                let restart = self.discord_watch(now);
                let settings = self.read_settings();
                if now.duration_since(self.last_full) > FULL {
                    self.last_full = now;
                    return Task::batch([
                        self.load(),
                        self.refresh(),
                        self.probe(),
                        toast,
                        restart,
                        settings,
                    ]);
                }
                return Task::batch([self.refresh(), self.probe(), toast, restart, settings]);
            }
            Message::Theme(theme) => sherlock_ui::color::set_active(theme),
            Message::Frame(now) => {
                self.motion.now = now;
                if let Some(since) = self.hold
                    && now.saturating_duration_since(since) >= look::HOLD
                {
                    self.hold = None;
                    pad::rumble(None, RUMBLE_DONE.0, RUMBLE_DONE.1, RUMBLE_DONE.2);
                    if self.leave.is_some() {
                        return self.leave_now();
                    }
                    if self.settings_active() {
                        return self.settings_held();
                    }
                    if self.focused() == Some(Target::Account(accounts::Action::PowerOff)) {
                        return self.power_off();
                    }
                    if self.menu.is_some() {
                        return self.quit_game();
                    }
                    match self.focused() {
                        Some(Target::Quit) => return self.stop_game(),
                        Some(Target::CancelDownload(id)) => return self.cancel_download(id),
                        _ => return self.confirm(),
                    }
                }
                if self.motion.sliding(self.grid_start()) {
                    return self.scroll_grid();
                }
            }
            Message::Press(press) => {
                let now = Instant::now();
                self.input.used(Input::Controller, self.hold.is_some(), now);
                self.last_pad = Some((press, now));
                return self.press(press);
            }
            Message::Key(press) => {
                let echo = self
                    .last_pad
                    .is_some_and(|(p, at)| p == press && at.elapsed() < ECHO);
                if !echo {
                    self.input
                        .used(Input::Keyboard, self.hold.is_some(), Instant::now());
                    return self.press(press);
                }
            }
            Message::Pointer => self.pointer_used(),
            Message::Wheel => {
                self.pointer_used();
                self.motion.wheel(self.grid_start());
            }
            Message::GridScrolled(offset) => self.motion.scrolled(offset),
            Message::Activate(target) => return self.activate(target),
            Message::Picture(id, kind, Some(handle)) => {
                self.pictures.insert((id, kind), handle);
            }
            Message::Picture(..) => {}
            Message::Done(result) => {
                self.busy = None;
                if result.is_err() {
                    // Steam was not reached: no answer will come.
                    self.install_asked = None;
                }
                let said = match result {
                    Ok(said) => self.say(said.get().to_owned()),
                    Err(failure) => self.fail(failure),
                };
                return Task::batch([self.load(), self.refresh(), said]);
            }
            Message::Entered(kept) => {
                if self.quick.running.is_some() {
                    self.kept = Some(kept);
                } else {
                    // The game ended before the machine was ready: put back at once.
                    return Task::perform(async move { crate::surroundings::leave(kept) }, |()| {
                        Message::Left
                    });
                }
            }
            Message::Left => {}
            // Only the main window's: the Quick Access menu's surface says nothing of the screen.
            Message::Resized(id, size) if Some(id) == self.window => {
                // The size at a scale of 1, whatever scale the window has now.
                let scale = self.scale_factor();
                self.screen_size = Size::new(size.width * scale, size.height * scale);
            }
            Message::Resized(..) => {}
            Message::Closed(id) if Some(id) == self.window => return iced::exit(),
            Message::Front(id, front) if Some(id) == self.window => self.front = front,
            Message::Front(..) => {}
            // Steam shown over the interface (« Ouvrir dans Steam », or its window shown as a
            // last resort): B hides it again and gives the interface back (issue #913).
            Message::Pad(pad::Event::Press(Press::Back, _)) if !self.front && steam_is_shown() => {
                steam_shown(false);
            }
            // The game reads the controller too: over it, only the guide button. Steam's
            // sign-in window, in our frame, has the keyboard: B still cancels it. So has
            // Discord's window over the screen: B hides it (lot Q-220).
            Message::Pad(pad::Event::Press(press, _))
                if !pad::heeded(
                    press,
                    self.front
                        || self.connecting.is_some()
                        || self.discord_panel == quick::Panel::Shown,
                    self.quick_running(),
                    self.menu.is_some(),
                ) => {}
            Message::Pad(pad::Event::Press(press, kind)) => {
                self.kind = kind;
                // « Ta manette »: a button's first press only lights it.
                if self.connecting.is_none()
                    && self.onboarding.as_mut().is_some_and(|o| o.try_press(press))
                {
                    self.input
                        .used(Input::Controller, self.hold.is_some(), Instant::now());
                    return Task::none();
                }
                return self.update(Message::Press(press));
            }
            Message::Pad(pad::Event::Release(press)) | Message::Released(press) => {
                if press == Press::Select {
                    self.hold = None;
                }
            }
            Message::Pad(pad::Event::Connected(controller)) => {
                self.input.plugged(Instant::now());
                self.kind = controller.kind;
                self.controllers.retain(|c| c.device != controller.device);
                self.controllers.push(controller);
                self.focus = self.focus.clamp(&self.rows());
            }
            Message::Pad(event @ (pad::Event::Details(..) | pad::Event::Used(_))) => {
                self.pads.event(event);
            }
            Message::Bluetooth(message) => return self.bluetooth(message),
            Message::Pad(pad::Event::Gone(device)) => {
                self.pads.event(pad::Event::Gone(device.clone()));
                self.controllers.retain(|c| c.device != device);
                if self.controllers.is_empty() {
                    self.input.unplugged(Instant::now());
                }
                self.focus = self.focus.clamp(&self.rows());
            }
            // Space is A, but while a text is typed.
            Message::Typed(text)
                if text == " "
                    && self.keyboard.is_none()
                    && self.quick_keyboard.is_none()
                    && !self.naming() =>
            {
                return self.update(Message::Key(Press::Select));
            }
            Message::Typed(text) if self.naming() => {
                self.input
                    .used(Input::Keyboard, self.hold.is_some(), Instant::now());
                self.naming_typed(&text);
            }
            Message::Picked(pick, picked) => return self.picked(pick, picked),
            Message::Added(result) => return self.added(result),
            Message::Typed(text) if self.quick_keyboard.is_some() => {
                self.input
                    .used(Input::Keyboard, self.hold.is_some(), Instant::now());
                if let Some((keyboard, _)) = &mut self.quick_keyboard {
                    keyboard.type_text(&text);
                }
            }
            Message::Typed(text) => {
                self.input
                    .used(Input::Keyboard, self.hold.is_some(), Instant::now());
                if let Some(auth) = self.auth.as_mut().filter(|a| !a.checking) {
                    auth.keyboard.onscreen = false;
                    auth.keyboard.type_text(&text);
                    return Task::none();
                }
                return self.search_typed(&text);
            }
            Message::Leave(answer) => return self.answer_leave(Some(answer)),
            Message::HoldStart => {
                // The pointer on « Revenir au bureau » held: that answer focused.
                if let Some(leave) = &mut self.leave {
                    leave.focus = leave::Answer::Go;
                }
                if self.holding_needed() && self.hold.is_none() {
                    self.hold = Some(Instant::now());
                    self.motion.now = Instant::now();
                }
            }
            Message::HoldEnd => self.hold = None,
            Message::HoldPowerOff => {
                if let Some(place) = self.place_of(&Target::Account(accounts::Action::PowerOff)) {
                    self.focus = place;
                }
                return self.update(Message::HoldStart);
            }
            Message::Service(launcher::service::Request::Toggle) | Message::QuickToggle => {
                return self.toggle_quick_to_game();
            }
            Message::Service(_) => {}
            Message::CardSeen(id, Some(card)) => {
                self.gpu.seen.insert(id, card);
            }
            Message::CardSeen(_, None) => {}
            Message::Facts(id, facts) => {
                if self.screen == Screen::Game(id.clone()) {
                    let focused = self.focused();
                    self.facts = Some((id, *facts));
                    self.focus = focused
                        .and_then(|part| self.place_of(&part))
                        .unwrap_or(self.focus)
                        .clamp(&self.rows());
                }
            }
            Message::Diagnosed(id, found, journal) => self.diagnosed(id, *found, journal),
            Message::Fixed(id, result) => return self.fixed(id, result),
            Message::Probed(accounts) => return self.probed(accounts),
            Message::Opened(opening) => self.opened(opening),
            Message::Installed(service, Ok(())) if self.account_menu.is_some() => {
                // From the menu: its row says so once it is read there.
                self.discord_install = None;
                self.accounts.retain(|(s, _)| *s != service);
                return self.probe();
            }
            Message::Installed(service, Ok(())) => {
                self.discord_install = None;
                self.accounts.retain(|(s, _)| *s != service);
                return self.connect(service);
            }
            Message::Persona(persona) => {
                if let Some(menu) = &mut self.account_menu {
                    menu.persona = persona;
                }
            }
            Message::Offered(sleep, power_off) => {
                if let Some(menu) = &mut self.account_menu {
                    menu.sleep = sleep;
                    menu.power_off = power_off;
                }
                self.focus = self.focus.clamp(&self.rows());
            }
            Message::Installed(service, Err(_)) => {
                // Flatpak's words are in the journal (`quick::install_discord`).
                self.discord_install = None;
                self.accounts.retain(|(s, _)| *s != service);
                let said = self.fail(Failure::Discord);
                return Task::batch([self.probe(), said]);
            }
            Message::DiscordPanel(show) => return self.discord_panel_to(show),
            Message::DiscordInstalled(done) => {
                self.discord_install = None;
                return match done {
                    Ok(()) => self.quick_discord(quick::Discord::Flatpak),
                    Err(_) => {
                        let said = self.fail(Failure::Discord);
                        Task::batch([self.read_quick(), said])
                    }
                };
            }
            Message::QuickItem(item) => return self.quick_at(item, None),
            Message::QuickAdjust(item, up) => return self.quick_at(item, Some(up)),
            Message::QuickRead(status) => {
                if let Some(menu) = &mut self.menu {
                    menu.status = *status;
                }
            }
            Message::TrayMenuRead(key, path, title, entries) => {
                if let Some(menu) = &mut self.menu {
                    menu.tray_menu_read(key, path, title, entries);
                }
            }
            Message::Captured(saved) => {
                let said = if saved {
                    t::CAPTURE_SAVED
                } else {
                    t::CAPTURE_FAILED
                };
                return self.say(said.get().to_owned());
            }
            Message::QuickDone(result) => {
                let said = match result {
                    Err(failure) => self.fail(failure),
                    Ok(()) => Task::none(),
                };
                return Task::batch([self.read_quick(), said]);
            }
            Message::SettingsRead(status) => self.settings_read(*status),
            Message::SettingsDone(done) => return self.settings_done(done),
            Message::SettingsItem(item) => return self.settings_at(item, None),
            Message::SettingsAdjust(item, up) => return self.settings_at(item, Some(up)),
            Message::SettingsSection(section) => {
                if let Some(page) = &mut self.settings {
                    page.point_section(section);
                }
            }
            Message::Polkit(event) => return self.polkit(event),
            Message::Joined(network, result) => {
                use system_services::network::Outcome;
                let said = match result {
                    Ok(Outcome::Joined) => self.say(t::DONE.get().to_owned()),
                    Ok(Outcome::WrongPassword) => self.fail(Failure::WrongPassword(network)),
                    Ok(_) => self.say(t::NOT_JOINED.get().to_owned()),
                    Err(failure) => self.fail(failure),
                };
                return Task::batch([self.read_quick(), said]);
            }

            _ => {}
        }
        Task::none()
    }

    fn loaded(&mut self, full: Full) -> Task<Message> {
        self.last_full = Instant::now();
        let first = !self.loaded;
        self.loaded = true;
        if !full.signed_in && self.screen != Screen::NoSource {
            self.screen = Screen::SignIn;
            self.focus = Focus::default();
        }
        let covers: Vec<Id> = full.games.iter().map(|g| g.id.clone()).collect();
        self.full = full;
        self.focus = self.focus.clamp(&self.rows());
        // The game of the open page is gone from the library (removed outside the app).
        let vanished = matches!(&self.screen, Screen::Game(id) if self.game(id).is_none());
        let back = vanished.then(|| self.show(Screen::Tab(Tab::Library)));
        let mut tasks: Vec<Task<Message>> = back
            .into_iter()
            .chain(covers.iter().map(|id| self.picture(id, Picture::Cover)))
            .collect();
        if let Some(hero) = self.hero().map(|g| g.id.clone()) {
            tasks.push(self.picture(&hero, Picture::Hero));
            tasks.push(self.picture(&hero, Picture::Logo));
        }
        let tiles: Vec<Id> = self
            .shelves()
            .iter()
            .flat_map(|(_, games)| games.iter().map(|g| g.id.clone()))
            .collect();
        tasks.extend(tiles.iter().map(|id| self.picture(id, Picture::Header)));
        if first {
            self.motion.screen_changed();
            tasks.push(self.focus_changed());
        }
        if self.session && self.full.signed_in {
            let sources = self.sources.clone();
            tasks.push(Task::perform(
                async move {
                    for source in sources.iter() {
                        if let Err(error) = source.start_background() {
                            tracing::warn!(%error, source = source.key(), "not started");
                        }
                    }
                },
                |()| Message::Left,
            ));
        }
        Task::batch(tasks)
    }

    pub fn refreshed(&mut self, quick: Quick) -> Task<Message> {
        let now = Instant::now();
        self.moved
            .retain(|id, _| quick.downloads.iter().any(|(d, _)| d == id));
        for (id, progress) in &quick.downloads {
            let moved = self.moved.entry(id.clone()).or_insert((progress.done, now));
            // Paused by Steam, nothing is expected: the wait starts again once it runs.
            if moved.0 != progress.done || progress.status == Status::Paused {
                *moved = (progress.done, now);
            }
        }
        for (id, progress) in &quick.downloads {
            if progress.total == 0 {
                self.rates.remove(id);
                continue;
            }
            let done = progress.done;
            let rate = self.rates.entry(id.clone()).or_insert(Rate {
                seen: (now, done),
                speed: 0.0,
            });
            let seconds = now.duration_since(rate.seen.0).as_secs_f64();
            if seconds >= 0.9 {
                let speed = done.saturating_sub(rate.seen.1) as f64 / seconds;
                rate.speed = if rate.speed == 0.0 {
                    speed
                } else {
                    rate.speed * 0.8 + speed * 0.2
                };
                rate.seen = (now, done);
            }
        }
        let new_game = quick
            .downloads
            .iter()
            .any(|(id, _)| self.game(id).is_none());
        let finished = self
            .quick
            .downloads
            .iter()
            .any(|(id, _)| !quick.downloads.iter().any(|(d, _)| d == id));
        let signed_in_now = quick.signed_in && !self.quick.signed_in;
        // A game installed or removed in the launcher itself: the library is read again.
        let changed = quick.stamp.is_some() && self.stamp.is_some() && quick.stamp != self.stamp;
        if quick.stamp.is_some() {
            self.stamp = quick.stamp;
        }
        let mut tasks = vec![self.count_played(quick.running.as_ref())];
        match (&self.quick.running, &quick.running) {
            (None, Some(id)) => {
                tracing::info!(game = id.as_str(), "a game started");
                self.game_since = self.loaded.then(Instant::now);
                tasks.push(Task::perform(
                    async { crate::surroundings::enter() },
                    Message::Entered,
                ));
            }
            (Some(id), None) => {
                tracing::info!(game = id.as_str(), "the game ended");
                // How it went shows on its page.
                if self.screen == Screen::Game(id.clone()) {
                    tasks.push(self.read_facts(id.clone()));
                }
                self.counter.apply(None);
                if let Some(kept) = self.kept.take() {
                    tasks.push(Task::perform(
                        async move { crate::surroundings::leave(kept) },
                        |()| Message::Left,
                    ));
                }
            }
            // The first look, no game: a scheduler left running by an interface that ended
            // during a game is stopped (issue #875).
            (None, None) if !self.looked => {
                tasks.push(Task::perform(
                    async { crate::scheduler::stop(&crate::scheduler::Machine::here()) },
                    |()| Message::Left,
                ));
            }
            _ => {}
        }
        self.looked = true;
        let before = self.quick.running.clone();
        tasks.push(self.launch_read(before.as_ref(), quick.running.as_ref(), quick.starting, now));
        self.note_finished(&quick);
        self.quick = quick;
        self.quick_sync();
        self.follow_install();
        if self.screen == Screen::SignIn && self.quick.signed_in {
            sign_in_mark(false);
            tasks.push(self.show(Screen::Tab(Tab::Home)));
        }
        match self.trouble() {
            Some(_) if !self.down_later && matches!(self.screen, Screen::Tab(_)) => {
                tasks.push(self.show(Screen::LauncherDown));
            }
            Some(_) => {}
            None => {
                self.down_later = false;
                if self.screen == Screen::LauncherDown {
                    tasks.push(self.show(Screen::Tab(Tab::Home)));
                }
            }
        }
        if new_game || finished || signed_in_now || changed {
            tasks.push(self.load());
        }
        // The next install of the queue, once the launcher is free: it queues the downloads
        // itself.
        if self.busy.is_none()
            && let Some(id) = self.queue.pop_front()
        {
            tasks.push(self.install_now(id));
        }
        self.focus = self.focus.clamp(&self.rows());
        Task::batch(tasks)
    }

    /// Counts the play time of the game running when its launcher keeps none (lot G-14): its
    /// start, then how long it ran, in the ledger of `games::played`.
    fn count_played(&mut self, running: Option<&Id>) -> Task<Message> {
        if self.played.as_ref().map(|(id, _)| id) == running {
            return Task::none();
        }
        let ended = self
            .played
            .take()
            .map(|(id, since)| (id, since.elapsed().as_secs()));
        let started = running
            .filter(|id| self.source(id).is_some_and(|s| !s.keeps_play_time()))
            .cloned();
        if let Some(id) = &started {
            self.played = Some((id.clone(), Instant::now()));
        }
        let Some(file) = self
            .places
            .as_ref()
            .map(|p| games::played::file(&p.data_home))
        else {
            return Task::none();
        };
        if ended.is_none() && started.is_none() {
            return Task::none();
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Task::perform(
            async move {
                if let Some((id, seconds)) = ended
                    && let Err(error) = games::played::ended(&file, &id, seconds)
                {
                    tracing::warn!(%error, game = id.as_str(), "its play time is not counted");
                }
                if let Some(id) = started
                    && let Err(error) = games::played::started(&file, &id, now)
                {
                    tracing::warn!(%error, game = id.as_str(), "its start is not counted");
                }
            },
            |()| Message::Left,
        )
    }

    fn press(&mut self, press: Press) -> Task<Message> {
        if press == Press::Select {
            self.selected_at = Some(Instant::now());
        }
        if self.auth.is_some() {
            return self.auth_press(press);
        }
        if press == Press::Home {
            return self.toggle_quick_to_game();
        }
        if self.leave.is_some() {
            return self.leave_press(press);
        }
        if self.settings_active() {
            return self.settings_press(press);
        }
        if self.menu.is_some() {
            return self.quick_press(press);
        }
        if self.launch.is_some() {
            return self.launch_press(press);
        }
        if self.keyboard.is_some() {
            return self.keyboard_press(press);
        }
        if self.discord_panel == quick::Panel::Shown {
            // Discord's window covers the screen: B hides it, and so does A in its sign-in frame,
            // which it ends. Nothing moves unseen behind it.
            let signing_in = matches!(self.connecting, Some((Service::Discord, _)));
            return match press {
                Press::Back | Press::Erase | Press::Select if signing_in => self.end_connect(false),
                Press::Back | Press::Erase => self.discord_panel_to(false),
                _ => Task::none(),
            };
        }
        if self.onboarding.is_some() || self.connecting.is_some() {
            return self.onboarding_press(press);
        }
        if self.account_menu.is_some() {
            return self.account_press(press);
        }
        if self.options.is_some() {
            return self.options_press(press);
        }
        if self.sheet == Some(Sheet::Sherlock) {
            return self.sherlock_press(press);
        }
        if self.banner_focus {
            match (press, self.banner()) {
                (Press::Select, Some(banner)) => return self.activate(banner.action),
                (Press::Move(Direction::Up | Direction::Left | Direction::Right), Some(_)) => {
                    return Task::none();
                }
                // Down, B, or the banner gone: back to the content.
                (Press::Move(_) | Press::Back | Press::Erase, _) | (_, None) => {
                    self.banner_focus = false;
                    return Task::none();
                }
                _ => {}
            }
        }
        match press {
            Press::Move(direction) => {
                let moved = self.focus.moved(&self.rows(), direction);
                if moved != self.focus {
                    self.focus = moved;
                    return self.focus_changed();
                }
                // Up from the content's top reaches the banner's action.
                if direction == Direction::Up && self.banner().is_some() {
                    self.banner_focus = true;
                    self.motion.focus_moved();
                }
            }
            Press::Select if self.holding_needed() => {
                if self.hold.is_none() {
                    self.hold = Some(Instant::now());
                    self.motion.now = Instant::now();
                }
            }
            Press::Select => {
                if let Some(target) = self.focused() {
                    return self.activate(target);
                }
            }
            Press::Back | Press::Erase => return self.back(),
            Press::Search => {
                if matches!(self.screen, Screen::Tab(_) | Screen::Game(_)) && self.sheet.is_none() {
                    return self.open_search();
                }
            }
            // The « Options » panel of the focused game, or of the page's (lot J-42).
            Press::Options => {
                if let Some(id) = self.options_game() {
                    return self.open_options(id);
                }
            }
            Press::Menu => {
                if self.sheet.is_none() {
                    let from = self.focus;
                    let open = self.open_accounts();
                    if let Some(menu) = &mut self.account_menu {
                        menu.back_to = Some(from);
                    }
                    return open;
                }
            }
            Press::View => return self.sort_and_filter(),
            Press::PageUp | Press::PageDown | Press::First | Press::Last => {
                if self.pages_or_ends() {
                    let start = self.grid_start();
                    let grid = start..start + self.grid_lines();
                    let rows = self.rows();
                    let shown = self.grid_shown(false);
                    let moved = match press {
                        Press::PageUp => self.focus.paged(&rows, grid, false, shown),
                        Press::PageDown => self.focus.paged(&rows, grid, true, shown),
                        _ => self.focus.edge(&rows, grid, press == Press::Last),
                    };
                    if moved != self.focus {
                        self.focus = moved;
                        return self.focus_changed();
                    }
                }
            }
            // The sections, from the top level only.
            Press::Previous | Press::Next => {
                let Screen::Tab(tab) = self.screen else {
                    return Task::none();
                };
                let i = Tab::ALL.iter().position(|t| *t == tab).unwrap_or(0);
                let next = match press {
                    Press::Next => (i + 1).min(Tab::ALL.len() - 1),
                    _ => i.saturating_sub(1),
                };
                if Screen::Tab(Tab::ALL[next]) != self.screen {
                    return self.show(Screen::Tab(Tab::ALL[next]));
                }
            }
            Press::Home => return self.show(Screen::Tab(Tab::Home)),
        }
        Task::none()
    }

    fn open_game(&mut self, id: Id) -> Task<Message> {
        self.show(Screen::Game(id))
    }

    /// Whether the focus is in a grid, where the page keys and Home, End move it.
    fn pages_or_ends(&self) -> bool {
        if self.screen != Screen::Tab(Tab::Library) {
            return false;
        }
        let start = self.grid_start();
        (start..start + self.grid_lines()).contains(&self.focus.row)
    }

    fn activate(&mut self, target: Target) -> Task<Message> {
        self.pressed = Some((target.clone(), Instant::now()));
        self.notice = None;
        // Another action starts: the failure said before is put away.
        self.failure = None;
        self.banner_focus = false;
        if self.launch.is_some() {
            return self.launch_chosen(target);
        }
        // The focus follows a click, so that the controller goes on from there.
        if let Some(place) = self.place_of(&target) {
            self.focus = place;
        }
        if self.sheet == Some(Sheet::Sherlock) {
            return self.sherlock_chosen(target);
        }
        match target {
            Target::Desktop => return self.ask_desktop(),
            Target::Tab(tab) => {
                if self.screen != Screen::Tab(tab) {
                    return self.show(Screen::Tab(tab));
                }
            }
            Target::Open(id) => return self.open_game(id),
            Target::Play(id) => return self.play(id),
            Target::Options(id) => return self.open_options(id),
            Target::Setting(action) => return self.option_action(action),
            Target::Install(id) => return self.open_install(id),
            // A download under way is held (lot J-45): `Message::Frame` cancels it once the
            // hold is over. A click starts the hold.
            Target::CancelDownload(id) if self.under_way(&id) => {
                if self.hold.is_none() {
                    self.hold = Some(Instant::now());
                    self.motion.now = Instant::now();
                }
            }
            Target::CancelDownload(id) => return self.cancel_download(id),
            Target::ResumeIn(id) => return self.resume_in(id),
            Target::Verify(id) => {
                let (game, launcher) = (self.name_of(&id), self.launcher_of(&id));
                // Steam refuses it while it downloads the game: said without asking it.
                if self.progress(&id).is_some_and(|p| {
                    matches!(
                        p.status,
                        Status::Downloading | Status::Queued | Status::Paused
                    )
                }) {
                    return self.fail(Failure::VerifyBusy { game, launcher });
                }
                let failure = Failure::Launcher(launcher);
                return self.change(
                    id,
                    t::VALIDATING.get().to_owned(),
                    None,
                    failure,
                    |s, id| s.verify(id).map(|()| t::VALIDATING),
                );
            }
            Target::Confirm => return self.confirm(),
            // Held, as « Désinstaller »: `Message::Frame` confirms once the hold is over. A
            // click starts the hold.
            Target::ConfirmAll => {
                if self.hold.is_none() {
                    self.hold = Some(Instant::now());
                    self.motion.now = Instant::now();
                }
            }
            Target::Reinstall(id) => {
                let key = self.source(&id).map_or("", |s| s.key());
                let launch = self.source(&id).and_then(|s| s.launcher());
                return self.open_launcher(key, launch);
            }
            Target::Sherlock(id) => return self.ask_sherlock(id),
            Target::Launcher(key) => {
                let launch = self
                    .sources
                    .iter()
                    .find(|s| s.key() == key)
                    .and_then(|s| s.launcher());
                return self.open_launcher(key, launch);
            }
            Target::OpenIn(id) => {
                let launch = self.source(&id).and_then(|s| s.open_in_launcher(&id));
                let key = self.source(&id).map_or("", |s| s.key());
                return self.open_launcher(key, launch);
            }
            // Chosen in Sherlock's sheet only.
            Target::Fix(_) | Target::Journal | Target::Undo => {}
            Target::PlayAnyway(id) => return self.play(id),
            Target::Search => return self.open_search(),
            Target::Filter(_) | Target::Sort | Target::ClearSearch => {
                return self.bar_chosen(target);
            }
            Target::Key(row, column) if self.keyboard.is_none() && self.naming() => {
                return self.naming_key(row, column);
            }
            Target::Key(row, column) => {
                let Some(keyboard) = &mut self.keyboard else {
                    return Task::none();
                };
                keyboard.focus = Focus::at(row, column);
                let outcome = match keyboard.key(keyboard.focus) {
                    Some(key) => keyboard.press(key),
                    None => osk::Outcome::Typed,
                };
                return self.keyboard_typed(outcome);
            }
            Target::Pair(pick) => return self.pick(pick),
            Target::Rumble(device) => {
                pad::rumble(Some(&device), RUMBLE_TEST.0, RUMBLE_TEST.1, RUMBLE_TEST.2)
            }
            Target::Favorite(id) => {
                if let Some(at) = self.favorites.iter().position(|f| *f == id) {
                    self.favorites.remove(at);
                } else {
                    self.favorites.push(id);
                }
                if let Some(file) = &self.favorites_file
                    && let Err(error) = crate::favorites::write(file, &self.favorites)
                {
                    tracing::warn!(%error, "the favorites are not written");
                }
            }
            Target::Back if self.connecting.is_some() => return self.end_connect(true),
            Target::Back if self.account_menu.is_some() => return self.close_accounts(),
            Target::Back if self.options.is_some() => return self.close_options(),
            Target::Back => return self.back(),
            Target::SignIn => return self.connect(Service::Steam),
            Target::Retry => {
                return self.on_sources(
                    "",
                    |s| matches!(s.health(), Health::Stalled | Health::Crashing),
                    |s| s.retry_background(),
                    t::DONE,
                );
            }
            Target::Later => {
                self.down_later = true;
                return self.show(Screen::Tab(Tab::Home));
            }
            Target::Dismiss => {}
            Target::QuickAccess => return self.toggle_quick(),
            Target::InstallDiscord => return self.quick_discord(quick::Discord::Absent),
            Target::Onboard(choice) => return self.onboard(choice),
            Target::Connect(service) => return self.connect(service),
            Target::ConnectDone => return self.end_connect(false),
            Target::ConnectRetry => return self.retry_connect(),
            Target::Accounts => return self.open_accounts(),
            Target::Account(action) => return self.account_action(action),
            // Held, never pressed: `Message::Frame` ends the game once the hold is over.
            Target::Quit => {}
        }
        Task::none()
    }

    /// Whether the focused part is a destructive confirmation, which is held, not pressed.
    pub fn holding_needed(&self) -> bool {
        if let Some(leave) = &self.leave {
            return leave.held() && leave.focus == leave::Answer::Go;
        }
        if self.settings_active() {
            return self.settings.as_ref().is_some_and(|s| s.holds());
        }
        if self.sheet == Some(Sheet::Sherlock) {
            return self.sherlock_holding();
        }
        if let Some(menu) = &self.menu {
            return self.quick_keyboard.is_none() && menu.focused() == Some(Item::Quit);
        }
        if self.account_menu.is_some() {
            return self.focused() == Some(Target::Account(accounts::Action::PowerOff));
        }
        if self.sheet.is_none()
            && self.keyboard.is_none()
            && self.account_menu.is_none()
            && self.options.is_none()
        {
            return match self.focused() {
                Some(Target::Quit) => true,
                Some(Target::CancelDownload(id)) => self.under_way(&id),
                _ => false,
            };
        }
        self.sheet == Some(Sheet::Uninstall)
            && matches!(self.focused(), Some(Target::Confirm | Target::ConfirmAll))
    }

    /// How far the confirmation held is, from 0 to 1.
    pub fn held(&self) -> f32 {
        self.hold.map_or(0.0, |since| {
            crate::motion::progress(since, look::HOLD, self.motion.now)
        })
    }

    pub fn is_quick_window(&self, id: window::Id) -> bool {
        self.quick_window == Some(id)
    }

    /// Whether a game runs now.
    pub fn quick_running(&self) -> bool {
        self.quick.running.is_some()
    }

    /// Opens the Quick Access menu over everything, or closes it.
    pub(crate) fn toggle_quick(&mut self) -> Task<Message> {
        // The question of « Revenir au bureau » goes with the panel, and with the one it covers.
        self.leave = None;
        if let Some(id) = self.quick_window.take() {
            self.menu = None;
            self.quick_keyboard = None;
            if self
                .settings
                .as_ref()
                .is_some_and(|s| s.from == crate::settings::Origin::Quick)
            {
                self.settings = None;
            }
            self.hold = None;
            return Task::done(Message::RemoveWindow(id));
        }
        self.menu = Some(Menu::default());
        self.quick_sync();
        self.motion.panel_opened();
        let (id, open) = Message::layershell_open(quick_surface());
        self.quick_window = Some(id);
        // The game running's cover, for its strip.
        let cover = match self.quick.running.clone() {
            Some(game) => self.picture(&game, Picture::Cover),
            None => Task::none(),
        };
        Task::batch([open, self.read_quick(), cover])
    }

    /// The panel told whether a game runs and how its « Compteur de performances » stands.
    fn quick_sync(&mut self) {
        let running = self.quick.running.clone();
        let counter = running
            .as_ref()
            .filter(|id| self.counter_offered(id))
            .map(|id| self.counter.on(id));
        if let Some(menu) = &mut self.menu {
            menu.game = running.is_some();
            menu.counter = counter;
        }
    }

    /// The tile « Discord »: installs it from Flathub, then opens it; shows or hides its
    /// window over the screen (lot Q-220).
    fn quick_discord(&mut self, how: quick::Discord) -> Task<Message> {
        if matches!(
            self.discord_state(),
            quick::DiscordState::Installing(_) | quick::DiscordState::NoFlatpak
        ) {
            return Task::none();
        }
        let places = self.quick_places.clone();
        // Opened by the player: started again if it goes away (ADR 0066).
        self.discord_quit = false;
        match quick::discord_press(how, self.discord_panel) {
            quick::DiscordPress::Show => {
                let close = self.toggle_quick();
                Task::batch([close, self.discord_panel_to(true)])
            }
            quick::DiscordPress::Hide => {
                let close = self.toggle_quick();
                Task::batch([close, self.discord_panel_to(false)])
            }
            press => {
                let command = places.as_ref().and_then(|p| quick::discord_command(p, how));
                let Some((program, args)) = command else {
                    self.notice = Some(t::NO_FLATPAK.get().to_owned());
                    return Task::none();
                };
                if press == quick::DiscordPress::Install {
                    self.discord_install = Some(Instant::now());
                    return Task::perform(
                        async move { quick::install_discord(&program, &args) },
                        Message::DiscordInstalled,
                    );
                }
                let close = if self.menu.is_some() {
                    self.toggle_quick()
                } else {
                    Task::none()
                };
                // Running without a window, hidden in its tray: its tray item first, then its
                // command again, which Discord's single instance turns into its window shown.
                if self.discord_state() == quick::DiscordState::Open {
                    let bring = Task::perform(
                        async move {
                            quick::bring_back("discord", Some((program, args))).map_err(|error| {
                                notice::failed(Failure::Open("Discord".into()), &error)
                            })
                        },
                        Message::QuickDone,
                    );
                    return Task::batch([close, bring]);
                }
                Task::batch([close, run(program, args, Failure::Open("Discord".into()))])
            }
        }
    }

    /// Discord started again when its process went away while the player had not asked
    /// « Quitter Discord » (ADR 0066): in the game mode's session only, three times in ten
    /// minutes at most.
    fn discord_watch(&mut self, now: Instant) -> Task<Message> {
        if !self.session || self.discord_install.is_some() {
            return Task::none();
        }
        let runs = quick::discord_runs();
        let ran = std::mem::replace(&mut self.discord_ran, runs);
        if !quick::restart_due(
            ran,
            runs,
            self.discord_quit,
            &mut self.discord_restarts,
            now,
        ) {
            return Task::none();
        }
        let how = self.menu.as_ref().map_or_else(
            || {
                self.quick_places
                    .as_ref()
                    .map_or(quick::Discord::Absent, quick::discord)
            },
            |menu| menu.status.discord,
        );
        let command = self
            .quick_places
            .as_ref()
            .filter(|_| how != quick::Discord::Absent)
            .and_then(|places| quick::discord_command(places, how));
        let Some((program, args)) = command else {
            return Task::none();
        };
        tracing::info!("Discord went away: it is started again");
        run(program, args, Failure::Open("Discord".into()))
    }

    /// Brings a launcher back (ADR 0066): its windows hidden or behind, shown again by the
    /// compositor; without a window (in its tray), its tray item, then the launcher started
    /// again, which brings the one running in front.
    fn quick_launcher(&mut self, key: &str, panel: quick::Panel) -> Task<Message> {
        let (Some(places), Some(companion)) = (self.quick_places.clone(), quick::companion(key))
        else {
            return Task::none();
        };
        let close = self.toggle_quick();
        let failure = move || Failure::Open(companion.name.into());
        let bring = if panel == quick::Panel::Closed {
            let launch = self
                .sources
                .iter()
                .find(|s| s.key() == companion.source)
                .and_then(|s| s.launcher())
                .map(|l| (l.program, l.args));
            Task::perform(
                async move {
                    quick::bring_back(companion.tray, launch)
                        .map_err(|error| notice::failed(failure(), &error))
                },
                Message::QuickDone,
            )
        } else {
            // A small file: written at once.
            match quick::ask_companion(&places, companion.key, true) {
                Ok(()) => Task::none(),
                Err(error) => {
                    Task::done(Message::QuickDone(Err(notice::failed(failure(), &error))))
                }
            }
        };
        Task::batch([close, bring])
    }

    /// Discord's state, the same in every place that shows it (lot J-49): the tile of « Accès
    /// rapide », the row of « Menu », the card of the first start. An install started here
    /// shows at once; the rest is read once a second (`quick::discord_now`).
    pub fn discord_state(&self) -> quick::DiscordState {
        let installing = self.discord_install.is_some()
            || self.presence(Service::Discord) == Some(Presence::Installing);
        if installing {
            return quick::DiscordState::Installing(quick::install_progress());
        }
        if self.discord_panel != quick::Panel::Closed {
            return quick::DiscordState::Open;
        }
        self.discord
    }

    /// Whether X says « Quitter Discord » and ends it: its tile focused in « Accès rapide », or
    /// its row in « Menu », its Flatpak running.
    pub fn closes_discord(&self) -> bool {
        let on_its_tile = self.menu.as_ref().is_some_and(|menu| {
            menu.focused() == Some(Item::Discord) && menu.status.discord == quick::Discord::Flatpak
        });
        let on_its_row = self.account_menu.is_some()
            && self.focused() == Some(Target::Account(accounts::Action::Discord))
            && self
                .quick_places
                .as_ref()
                .is_some_and(|p| quick::discord(p) == quick::Discord::Flatpak);
        (on_its_tile || on_its_row) && self.discord_state() == quick::DiscordState::Open
    }

    /// Ends Discord's Flatpak, its window and its calls with it: X on its tile while it runs.
    fn close_discord(&mut self) -> Task<Message> {
        let command = self.quick_places.as_ref().and_then(quick::discord_kill);
        let (true, Some((program, args))) = (self.closes_discord(), command) else {
            return Task::none();
        };
        self.discord_panel = quick::Panel::Closed;
        self.discord = quick::DiscordState::Installed;
        // Asked in words: never started again behind the player's back (ADR 0066).
        self.discord_quit = true;
        run(program, args, Failure::Open("Discord".into()))
    }

    /// How long Discord's Flatpak has been installing, as shown (lot Q-220).
    pub fn discord_installing(&self) -> Option<String> {
        let seconds = self.discord_install?.elapsed().as_secs();
        Some(sherlock_ui::t!(
            "games-discord-installing-for",
            minutes = seconds / 60,
            seconds = seconds % 60
        ))
    }

    /// Asks the compositor to show Discord's window again, or to hide it; Discord runs on.
    pub(crate) fn discord_panel_to(&mut self, show: bool) -> Task<Message> {
        let Some(places) = self.quick_places.clone() else {
            return Task::none();
        };
        // At once here; the compositor's file says it again at the next tick.
        self.discord_panel = if show {
            quick::Panel::Shown
        } else {
            quick::Panel::Hidden
        };
        Task::perform(
            async move {
                quick::ask_panel(&places, show)
                    .map_err(|error| notice::failed(Failure::Open("Discord".into()), &error))
            },
            Message::QuickDone,
        )
    }

    fn read_quick(&self) -> Task<Message> {
        if self.menu.is_none() {
            return Task::none();
        }
        let places = self.quick_places.clone();
        Task::perform(
            async move { Box::new(quick::read(places).await) },
            Message::QuickRead,
        )
    }

    /// A press while the Quick Access menu is open.
    fn quick_press(&mut self, press: Press) -> Task<Message> {
        if let Some((keyboard, network)) = &mut self.quick_keyboard {
            let outcome = match press {
                Press::Move(direction) => {
                    keyboard.focus = keyboard.focus.moved(&Keyboard::rows(), direction);
                    return Task::none();
                }
                // A physical keyboard types the password: Enter joins.
                Press::Select if self.input.now == Input::Keyboard => osk::Outcome::Done,
                Press::Select => match keyboard.key(keyboard.focus) {
                    Some(key) => keyboard.press(key),
                    None => osk::Outcome::Typed,
                },
                Press::Options | Press::Erase => keyboard.press(osk::Key::Backspace),
                Press::Search => keyboard.press(osk::Key::Space),
                Press::Menu => osk::Outcome::Done,
                Press::Back => {
                    self.quick_keyboard = None;
                    return Task::none();
                }
                _ => osk::Outcome::Typed,
            };
            if outcome == osk::Outcome::Done {
                let (password, network) = (keyboard.text.clone(), network.clone());
                self.quick_keyboard = None;
                self.notice = Some(t::JOINING.get().to_owned());
                let name = network.ssid.clone();
                return Task::perform(quick::join(network, Some(password)), move |r| {
                    Message::Joined(name, r)
                });
            }
            return Task::none();
        }
        let Some(menu) = &mut self.menu else {
            return Task::none();
        };
        let ask = match press {
            Press::Move(direction) => {
                let ask = menu.moved(direction);
                self.motion.focus_moved();
                return Task::batch([self.quick_ask(ask), self.quick_scroll()]);
            }
            Press::Select if self.hold.is_none() => menu.select(),
            Press::Options if menu.focused() == Some(Item::Discord) => Ask::CloseDiscord,
            // X on the volume: the outputs (lot J-61).
            Press::Options if menu.outputs_offered() => menu.outputs_asked(),
            // X on an icon of the notification area: its menu (lot G-12b).
            Press::Options if matches!(menu.focused(), Some(Item::Tray(_))) => {
                menu.tray_menu_asked()
            }
            // X closes the window of « Fenêtres » focused (lot J-47).
            Press::Options => menu.close_window(),
            // B goes back from a second page, then closes.
            Press::Back if menu.back() => Ask::Nothing,
            Press::Back | Press::Menu => Ask::Close,
            _ => Ask::Nothing,
        };
        self.quick_ask(ask)
    }

    /// The panel's list scrolled so that the focused row shows: as far down as the row is in
    /// it (it scrolls only on a short screen, by little).
    fn quick_scroll(&self) -> Task<Message> {
        let Some(menu) = &self.menu else {
            return Task::none();
        };
        let rows = menu.rows().len().saturating_sub(1).max(1);
        let y = menu.focus.row.min(rows) as f32 / rows as f32;
        iced::widget::operation::snap_to(
            crate::view::QUICK_LIST,
            iced::widget::scrollable::RelativeOffset { x: 0.0, y },
        )
    }

    /// The pointer on a part of the menu: chosen, or its value moved (`up`).
    fn quick_at(&mut self, item: Item, up: Option<bool>) -> Task<Message> {
        let Some(menu) = &mut self.menu else {
            return Task::none();
        };
        menu.focus_on(&item);
        let ask = match up {
            Some(up) => menu.moved(if up {
                Direction::Right
            } else {
                Direction::Left
            }),
            // Held with the pointer: its own press and release.
            None if item == Item::Quit => Ask::Nothing,
            None => menu.select(),
        };
        self.quick_ask(ask)
    }

    /// Does what the menu asked.
    fn quick_ask(&mut self, ask: Ask) -> Task<Message> {
        let Some(menu) = &mut self.menu else {
            return Task::none();
        };
        let places = self.quick_places.clone();
        match ask {
            Ask::Nothing => Task::none(),
            Ask::Close => self.toggle_quick_to_game(),
            Ask::HoldQuit => {
                self.hold = Some(Instant::now());
                self.motion.now = Instant::now();
                Task::none()
            }
            Ask::Join(network, true) => {
                self.quick_keyboard = Some((Keyboard::new("", true), network));
                Task::none()
            }
            Ask::Join(network, false) => {
                self.notice = Some(t::JOINING.get().to_owned());
                let name = network.ssid.clone();
                Task::perform(quick::join(network, None), move |r| {
                    Message::Joined(name, r)
                })
            }
            Ask::Screenshot => {
                let close = self.toggle_quick();
                let file = places.map(|p| p.runtime.join(quick::SCREENSHOT_FILE));
                // The menu gone from the screen first; the toast once the compositor took it.
                let shot = Task::perform(
                    async move { quick::screenshot(file.as_deref(), SCREENSHOT_DELAY) },
                    Message::Captured,
                );
                Task::batch([close, shot])
            }
            Ask::Discord => {
                let how = menu.status.discord;
                self.quick_discord(how)
            }
            // Another window of the game mode in front, with the keyboard: the panel closes.
            Ask::ShowWindow(id) => {
                let close = self.toggle_quick();
                Task::batch([close, ask_window(places, id, true)])
            }
            Ask::CloseWindow(id) => ask_window(places, id, false),
            Ask::CloseDiscord => self.close_discord(),
            Ask::Launcher(key) => {
                let panel = menu
                    .status
                    .launchers
                    .iter()
                    .find(|(c, _)| c.key == key)
                    .map(|(_, panel)| *panel)
                    .unwrap_or_default();
                self.quick_launcher(key, panel)
            }
            Ask::TrayActivate(key) => {
                let name = menu.status.tray.iter().find(|i| i.key == key);
                let name = name.map(|i| i.name.clone()).unwrap_or_default();
                // The panel out of the way of the window the application shows.
                let close = self.toggle_quick();
                Task::batch([close, tray_task(name, crate::tray::activate_item(key))])
            }
            Ask::TrayMenu(i) => {
                let Some(item) = menu.status.tray.get(i).cloned() else {
                    return Task::none();
                };
                match item.menu {
                    Some(path) => tray_menu_task(item.key, path, item.name, 0),
                    // No menu on the bus: the application shows its own.
                    None => {
                        let close = self.toggle_quick();
                        let asked = crate::tray::context_menu(item.key);
                        Task::batch([close, tray_task(item.name, asked)])
                    }
                }
            }
            Ask::TraySubmenu(id, label) => match &menu.tray_menu {
                Some(open) => tray_menu_task(open.key.clone(), open.menu.clone(), label, id),
                None => Task::none(),
            },
            Ask::TrayClicked(id) => {
                let Some(open) = menu.tray_menu.clone() else {
                    return Task::none();
                };
                let name = open
                    .levels
                    .first()
                    .map(|(t, _)| t.clone())
                    .unwrap_or_default();
                let close = self.toggle_quick();
                let clicked = crate::tray::clicked(open.key, open.menu, id);
                Task::batch([close, tray_task(name, clicked)])
            }
            // Shown or hidden at once over the game, kept for it as in its « Options ».
            Ask::Counter => {
                if let Some(id) = self.quick.running.clone() {
                    self.counter.toggle(&id);
                    self.counter.apply(Some(&id));
                }
                self.quick_sync();
                Task::none()
            }
            Ask::Desktop => self.ask_desktop(),
            Ask::Settings(section) => self.open_settings(crate::settings::Origin::Quick, section),
            change => {
                // Shown at once, made off the interface thread, then read again.
                match &change {
                    Ask::Volume(v) => {
                        if let Some(sound) = &mut menu.status.sound {
                            sound.volume = *v;
                            sound.muted = *v == 0;
                        }
                    }
                    Ask::Brightness(b) => menu.status.brightness = Some(*b),
                    Ask::Output(name) => menu.status.output = Some(name.clone()),
                    Ask::Fps(f) => menu.status.fps = *f,
                    _ => {}
                }
                let status = menu.status.clone();
                Task::perform(quick::apply(change, status, places), Message::QuickDone)
            }
        }
    }

    /// Ends the game running, as Steam's « Arrêter » does.
    fn quit_game(&mut self) -> Task<Message> {
        let close = self.toggle_quick();
        Task::batch([close, self.stop_game()])
    }

    /// Asks the game running's launcher to end it.
    fn stop_game(&mut self) -> Task<Message> {
        let Some(id) = self.quick.running.clone() else {
            return Task::none();
        };
        let failure = Failure::Quit(self.name_of(&id));
        self.change(id, t::QUITTING.get().to_owned(), None, failure, |s, id| {
            s.stop(id).map(|()| t::DONE)
        })
    }

    fn confirm(&mut self) -> Task<Message> {
        if self.sheet == Some(Sheet::Sherlock)
            && let Some(Target::Fix(i)) = self.focused()
        {
            return self.make_fix(i);
        }
        let (Screen::Game(id), Some(sheet)) = (self.screen.clone(), self.sheet) else {
            return Task::none();
        };
        let all = self.focused() == Some(Target::ConfirmAll);
        self.close_sheet();
        match sheet {
            Sheet::Install => {
                if self.busy.is_some() {
                    if !self.queued(&id) {
                        self.queue.push_back(id);
                    }
                    self.notice = Some(t::QUEUED.get().to_owned());
                    Task::none()
                } else {
                    self.install_now(id)
                }
            }
            Sheet::Uninstall => {
                let said = uninstall_said(self.source(&id));
                let shown = self.show(Screen::Tab(self.last_tab));
                let failure = Failure::Uninstall(self.name_of(&id));
                let change = self.change(
                    id,
                    t::UNINSTALLING.get().to_owned(),
                    None,
                    failure,
                    move |s, id| {
                        if all {
                            s.uninstall_all(id)
                        } else {
                            s.uninstall(id)
                        }
                        .map(|()| said)
                    },
                );
                Task::batch([shown, change])
            }
            _ => Task::none(),
        }
    }

    /// Asks the source of `id` to install it. With one library and room, Steam's install dialog
    /// is answered unseen (`install.rs`, issue #897); otherwise it is one of Steam's questions,
    /// which the compositor shows in front of the interface (ADR 0062, amended for #862, #865).
    fn install_now(&mut self, id: Id) -> Task<Message> {
        if self.busy.is_some() {
            self.notice = Some(t::WORKING.get().to_owned());
            return Task::none();
        }
        let said = if self.ask_unseen(&id) {
            t::INSTALL_STARTING
        } else {
            t::INSTALL_ASKED
        };
        let failure = Failure::Launcher(self.launcher_of(&id));
        self.change(
            id,
            t::WORKING.get().to_owned(),
            None,
            failure,
            move |s, id| s.install_game(id).map(|()| said),
        )
    }

    /// « Jouer », or « Revenir au jeu » on the game running.
    pub fn play_label(&self, id: &Id) -> Tr {
        if self.quick.running.as_ref() == Some(id) {
            t::BACK_TO_GAME
        } else {
            t::PLAY
        }
    }

    /// Asks the compositor to bring the game running back in front (issue #916): a game that
    /// lost the keyboard often minimizes itself, and the game mode has no dock to bring it back.
    fn back_to_game(&mut self) {
        let (Some(id), Some(places)) = (&self.quick.running, &self.quick_places) else {
            return;
        };
        let game = match games::source::steam::appid(id) {
            Some(appid) => appid.to_string(),
            None if id.source() == games::source::rsi::KEY => quick::STAR_CITIZEN_FRONT.to_owned(),
            // Any other game, by its processes (lot G-14): its window is one of theirs, or one
            // Wine names after one of its programs.
            None => {
                let pids = self.source(id).map(|s| s.processes(id)).unwrap_or_default();
                let programs =
                    games::source::windows_programs(std::path::Path::new("/proc"), &pids);
                match quick::processes_front(&pids, &programs) {
                    Some(text) => text,
                    None => {
                        tracing::warn!(game = id.as_str(), "no process: not brought back");
                        return;
                    }
                }
            }
        };
        if let Err(error) = quick::ask_game_front(places, &game) {
            tracing::warn!(%error, "the game is not brought back");
        }
    }

    /// Opens the Quick Access menu, or closes it: closed while a game runs, the game comes back
    /// in front, as it may have minimized itself when the menu took the keyboard (issue #916).
    fn toggle_quick_to_game(&mut self) -> Task<Message> {
        let closing = self.quick_window.is_some();
        let toggled = self.toggle_quick();
        if closing {
            self.back_to_game();
        }
        toggled
    }

    /// The launchers of the session that open their own interface: their key and name.
    /// Steam's is « Ouvrir Steam » in « Menu » (lot J-38).
    pub fn launchers(&self) -> Vec<(&'static str, &'static str)> {
        self.sources
            .iter()
            .filter(|s| s.key() != games::source::steam::KEY && s.launcher().is_some())
            .map(|s| (s.key(), s.name()))
            .collect()
    }

    /// The words of a launcher's tile: its name, then what pressing it does, installing it
    /// first when it is missing (Heroic, lot G-11).
    pub fn launcher_words(&self, key: &str, name: &str) -> (String, String) {
        let label = if key == games::source::heroic::KEY {
            t::HEROIC_LAUNCHER.get().to_owned()
        } else {
            name.to_owned()
        };
        let state = self
            .sources
            .iter()
            .find(|s| s.key() == key)
            .map(|s| s.launcher_state())
            .unwrap_or_default();
        let note = match state {
            _ if self.launcher_failed(key) => t::INSTALL_FAILED.get().to_owned(),
            source::LauncherState::Ready => t::OPEN_LAUNCHER.get().to_owned(),
            source::LauncherState::Missing => t::INSTALL_LAUNCHER.get().to_owned(),
            source::LauncherState::Installing(Some(percent)) => look::installing_launcher(percent),
            source::LauncherState::Installing(None) => t::INSTALLING_LAUNCHER.get().to_owned(),
        };
        (label, note)
    }

    /// Opens a launcher as it is, in our frame: Steam's windows show while the user has it
    /// open himself (ADR 0062, amended by lot J-32).
    fn open_launcher(&mut self, key: &str, launch: Option<source::Launch>) -> Task<Message> {
        let Some(launch) = launch else {
            return Task::none();
        };
        if key == games::source::steam::KEY {
            steam_shown(true);
        }
        let name = self.sources.iter().find(|s| s.key() == key);
        let failure = Failure::Open(name.map_or("Steam", |s| s.name()).to_owned());
        run(launch.program, launch.args, failure)
    }

    fn desktop(&mut self) -> Task<Message> {
        if !self.session {
            return iced::exit();
        }
        let program = std::env::var_os("SHERLOCKOS_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/usr/lib/sherlockos"))
            .join("sherlockos-mode");
        match std::process::Command::new(&program).arg("desktop").spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(error) => {
                self.switching = None;
                tracing::warn!(?program, "cannot go back to the desktop");
                return self.fail(notice::failed(Failure::Desktop, &error));
            }
        }
        Task::none()
    }

    /// Runs `call` on every source that `which` keeps, off the interface thread.
    fn on_sources(
        &mut self,
        _label: &str,
        which: fn(&dyn Source) -> bool,
        call: fn(&dyn Source) -> Result<(), source::Error>,
        said: Tr,
    ) -> Task<Message> {
        if self.busy.is_some() {
            self.notice = Some(t::WORKING.get().to_owned());
            return Task::none();
        }
        self.busy = Some(Busy {
            label: t::WORKING.get().to_owned(),
            bytes: None,
        });
        let sources = self.sources.clone();
        Task::perform(
            async move {
                for source in sources.iter().filter(|s| which(s.as_ref())) {
                    call(source.as_ref()).map_err(|error| {
                        notice::failed(Failure::Launcher(source.name().to_owned()), &error)
                    })?;
                }
                Ok(said)
            },
            Message::Done,
        )
    }

    /// Runs a change of `id`'s source off the interface thread, shown under way; `failure`
    /// says it when it fails, the source's error going to the journal.
    fn change(
        &mut self,
        id: Id,
        label: String,
        bytes: Option<(Arc<AtomicU64>, u64)>,
        failure: Failure,
        call: impl FnOnce(&dyn Source, &Id) -> Result<Tr, source::Error> + Send + 'static,
    ) -> Task<Message> {
        if self.busy.is_some() {
            self.notice = Some(t::WORKING.get().to_owned());
            return Task::none();
        }
        self.busy = Some(Busy { label, bytes });
        let sources = self.sources.clone();
        Task::perform(
            async move {
                let Some(source) = source::source_of(&sources, &id) else {
                    return Err(notice::failed(failure, &format!("no source for {id}")));
                };
                call(source, &id).map_err(|error| notice::failed(failure, &error))
            },
            Message::Done,
        )
    }

    /// Decodes a picture of `id` off the interface thread, once.
    fn picture(&mut self, id: &Id, kind: Picture) -> Task<Message> {
        let key = (id.clone(), kind);
        if self.asked.contains(&key) {
            return Task::none();
        }
        self.asked.insert(key);
        let art = match kind {
            Picture::Cover => Art::Portrait,
            Picture::Hero | Picture::Backdrop => Art::Hero,
            Picture::Logo => Art::Logo,
            Picture::Header => Art::Header,
        };
        let path = self.source(id).and_then(|s| {
            s.art(id, art).or_else(|| {
                (kind == Picture::Backdrop)
                    .then(|| s.art(id, Art::Header))
                    .flatten()
            })
        });
        let Some(path) = path else {
            return Task::none();
        };
        let id = id.clone();
        Task::perform(
            async move {
                match kind {
                    Picture::Backdrop => crate::picture::backdrop(&path),
                    Picture::Hero => crate::picture::decode(&path, look::HERO_PIXELS),
                    Picture::Logo => crate::picture::decode(&path, look::LOGO_PIXELS),
                    Picture::Cover => crate::picture::decode(&path, look::COVER_PIXELS),
                    Picture::Header => crate::picture::decode(&path, look::TILE_PIXELS),
                }
            },
            move |handle| Message::Picture(id, kind, handle),
        )
    }

    /// `pic` cropped to fill a `width` by `height` box, made once per size.
    pub fn fitted(
        &self,
        pic: &crate::picture::Pic,
        width: f32,
        height: f32,
        radius: f32,
    ) -> iced::widget::image::Handle {
        let key = (
            pic.key(),
            width.round() as u32,
            height.round() as u32 * 64 + radius.round() as u32,
        );
        let mut crops = self.crops.borrow_mut();
        if crops.len() > look::CROPS_KEPT {
            crops.clear();
        }
        crops
            .entry(key)
            .or_insert_with(|| pic.cropped(width, height, radius))
            .clone()
    }

    pub fn handle(&self, id: &Id, kind: Picture) -> Option<&crate::picture::Pic> {
        self.pictures.get(&(id.clone(), kind))
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let tick =
            if self.sources.is_empty() && self.onboarding.is_none() && self.connecting.is_none() {
                Subscription::none()
            } else {
                Subscription::run(ticks).map(Message::Tick)
            };
        let diagnosing = self
            .sherlock
            .as_ref()
            .is_some_and(|case| case.moving(self.motion.now));
        let glowing = self
            .connected
            .is_some_and(|(_, at)| at.elapsed() < look::CONNECTED_GLOW);
        let frames = if self.motion.moving(!self.loaded)
            || self.hold.is_some()
            || diagnosing
            || glowing
            || self.connecting.is_some()
            || self.input.fade(Instant::now()) < 1.0
            || self
                .pressed
                .as_ref()
                .is_some_and(|(_, at)| at.elapsed() < look::PRESS_HELD)
            || self.just_selected()
        {
            window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        };
        let keys = event::listen_with(on_event);
        let service = match &self.service {
            Some(inbox) => Subscription::run_with(inbox.clone(), launcher::service::Inbox::stream)
                .map(Message::Service),
            None => Subscription::none(),
        };
        Subscription::batch([
            tick,
            service,
            frames,
            keys,
            Subscription::run(pad::events).map(Message::Pad),
            match appearance_config::path() {
                Some(path) => {
                    Subscription::run_with(path, crate::shell::appearance).map(Message::Theme)
                }
                None => Subscription::none(),
            },
            if self.pads.search.is_some() {
                Subscription::run(controllers::changes)
            } else {
                Subscription::none()
            },
            // The session's polkit agent: the game mode's only (lot J-60).
            if self.session {
                Subscription::run(polkit::questions)
            } else {
                Subscription::none()
            },
        ])
    }

    /// The bytes per second and the seconds left of a download.
    pub fn rate(&self, id: &Id) -> Option<(f64, Option<u64>)> {
        let rate = self.rates.get(id)?;
        let progress = self.progress(id)?;
        let left = (rate.speed > 1.0)
            .then(|| (progress.total.saturating_sub(progress.done) as f64 / rate.speed) as u64);
        Some((rate.speed, left))
    }
}

/// The first cover shown of a shelf of `count` covers, `shown` at once, `focus` focused: the
/// focused one is kept away from the right edge, one cover before it peeking.
pub fn first_shown(focus: usize, count: usize, shown: usize) -> usize {
    if count <= shown {
        return 0;
    }
    let keep = shown.saturating_sub(2);
    focus.saturating_sub(keep).min(count - shown)
}

/// What the interface makes of an event of its windows: keys, sizes, closing.
pub(crate) fn on_event(event: Event, status: event::Status, id: window::Id) -> Option<Message> {
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
            if status == event::Status::Ignored =>
        {
            let key = key.as_ref();
            if let Some(press) = crate::input::key(key.clone(), modifiers) {
                return Some(Message::Key(press));
            }
            match key {
                _ if !crate::input::typed(&key, modifiers) => None,
                keyboard::Key::Character(c) => Some(Message::Typed(c.to_string())),
                _ => Some(Message::Typed(String::from(" "))),
            }
        }
        Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => Some(Message::Pointer),
        Event::Mouse(iced::mouse::Event::WheelScrolled { .. }) => Some(Message::Wheel),
        Event::Keyboard(keyboard::Event::KeyReleased { key, .. }) => match key.as_ref() {
            keyboard::Key::Named(keyboard::key::Named::Enter | keyboard::key::Named::Space) => {
                Some(Message::Released(Press::Select))
            }
            _ => None,
        },
        // A window made at the screen's size (the game mode's session, full screen from its
        // first frame) is never resized: its size is read when it opens (issue #854).
        Event::Window(window::Event::Opened { size, .. } | window::Event::Resized(size)) => {
            Some(Message::Resized(id, size))
        }
        Event::Window(window::Event::Closed) => Some(Message::Closed(id)),
        Event::Window(window::Event::Focused) => Some(Message::Front(id, true)),
        Event::Window(window::Event::Unfocused) => Some(Message::Front(id, false)),
        _ => None,
    }
}

/// The sources of the session, each configured with `variables` (the dedicated card's, the
/// frame limit's).
fn discover(places: Option<&source::Places>, variables: &[(String, String)]) -> Sources {
    let settings = source::Settings {
        offload: variables.to_vec(),
        prepare: sherlock_ui::gpu::for_child,
        // Steam's client on the dedicated card, as the desktop starts it (lot Q-321).
        runner: places.and_then(|p| crate::offload::steam_runner(&p.home)),
    };
    let mut found = places.map(source::discover).unwrap_or_default();
    for source in &mut found {
        source.configure(&settings);
    }
    Arc::new(found)
}

/// The last played first, then by name.
fn sort(games: &mut [Listed]) {
    let played = |g: &Listed| match g.last_played {
        Some(source::LastPlayed::Seconds(s)) => s,
        Some(source::LastPlayed::Text(_)) => 1,
        None => 0,
    };
    games.sort_by(|a, b| {
        played(b)
            .cmp(&played(a))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Starts a game's launcher, in a process group of its own, reaped on a thread. A Steam client
/// it starts is a background one: its library stays hidden on the desktop too.
fn spawn(launch: &source::Launch) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let mut command = std::process::Command::new(&launch.program);
    command
        .args(&launch.args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    sherlock_ui::gpu::for_child(&mut command);
    command.env(games::client::BACKGROUND_VAR, "1");
    crate::quick::as_application(&mut command);
    let mut child = command
        .process_group(0)
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// An instant every `QUICK`, on a thread that ends once nobody listens.
/// The sources' stamps in one, `None` when none can tell.
fn library_stamp(sources: &[Box<dyn Source>]) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let stamps: Vec<u64> = sources.iter().filter_map(|s| s.stamp()).collect();
    (!stamps.is_empty()).then(|| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        stamps.hash(&mut hasher);
        hasher.finish()
    })
}

fn ticks() -> impl iced::futures::Stream<Item = Instant> + use<> {
    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("games-ticks".into())
        .spawn(move || {
            while !sender.is_closed() {
                std::thread::sleep(QUICK);
                if sender.unbounded_send(Instant::now()).is_err() {
                    return;
                }
            }
        });
    if let Err(error) = started {
        tracing::warn!(%error, "the library will not be read again");
    }
    receiver
}

/// The file that lets the compositor show Steam's own interface, opened by the user.
const STEAM_SHOWN: &str = "sherlockos-steam-shown";

/// Whether the file is there: Steam's windows show.
fn steam_is_shown() -> bool {
    std::env::var_os("XDG_RUNTIME_DIR")
        .is_some_and(|dir| PathBuf::from(dir).join(STEAM_SHOWN).exists())
}

/// Creates or removes it.
fn steam_shown(shown: bool) {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(STEAM_SHOWN);
    let done = if shown {
        std::fs::write(&path, b"")
    } else {
        std::fs::remove_file(&path)
    };
    if let Err(error) = done
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "the mark of Steam shown is not changed");
    }
}

/// Creates or removes the file that lets the compositor show Steam's sign-in window.
fn sign_in_mark(shown: bool) {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(SIGN_IN_MARK);
    let done = if shown {
        std::fs::write(&path, b"")
    } else {
        std::fs::remove_file(&path)
    };
    if let Err(error) = done
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "the sign-in mark is not changed");
    }
}

/// What is said once an uninstall is handed to the game's source: Steam asks in its own window
/// first (issue #864).
fn uninstall_said(source: Option<&dyn Source>) -> Tr {
    if source.is_some_and(|s| s.key() == games::source::steam::KEY) {
        t::UNINSTALL_ASKED
    } else {
        t::DONE
    }
}

pub(crate) mod accounts;
pub(crate) mod add;
pub(crate) mod controllers;
pub(crate) mod downloads;
pub(crate) mod install;
pub(crate) mod launch;
pub(crate) mod leave;
pub(crate) mod library;
pub(crate) mod notices;
pub(crate) mod options;
pub(crate) mod page;
pub(crate) mod polkit;
pub(crate) mod settings;
pub(crate) mod sherlock;
pub(crate) mod steps;
#[cfg(test)]
pub(crate) mod tests;
pub(crate) mod toast;
