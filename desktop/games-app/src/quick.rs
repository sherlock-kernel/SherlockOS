//! « Accès rapide », the Quick Access panel of the game mode (lots J-29 and J-46), opened by the
//! guide button of a controller or Super + G, over a game and in the interface alike: the game
//! running (« Revenir au jeu », « Quitter le jeu » held), the sound, the brightness, the Wi-Fi
//! and its networks, Bluetooth, « Performances » (the frame limit, the power profile, the game's
//! counter), « Outils » (a screenshot, Discord) and « Revenir au bureau ». It is a surface of the
//! overlay layer, in front of a game in full screen; the keyboard is its own only while it is
//! open.
//!
//! Every setting goes through `system-services`, as the bar's quick settings do: the mixer
//! (`pactl` or `wpctl`), logind for the brightness, NetworkManager, BlueZ, power-profiles-daemon.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use system_services::audio::{Device, Mixer, Sound};
use system_services::battery::{self, Battery};
use system_services::network::{self, Network, Outcome, Wifi};
use system_services::power::{self, Power, Profile};
use system_services::{backlight, bluetooth};

use crate::focus::{Direction, Focus, Rows};
use crate::notice::{self, Failure};

/// The frame limits offered, 0 for none.
pub const FPS: [u32; 6] = [0, 30, 40, 60, 90, 120];
/// Steps of the sound and the brightness, in percent.
const STEP: u16 = 5;
/// Networks listed at most.
const MAX_NETWORKS: usize = 8;

/// A part of the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// « Revenir au jeu »: closes the panel, the game in front.
    Resume,
    /// « Quitter le jeu »: held.
    Quit,
    Volume,
    /// An output of the page « Sortie audio », by its place.
    OutputChoice(usize),
    Brightness,
    Wifi,
    /// A network of the page « Wi-Fi », by its place.
    Network(usize),
    Bluetooth,
    Fps,
    /// A frame limit of the page « Limite d'images ».
    Rate(u32),
    Power,
    /// A profile of the page « Énergie ».
    Profile(Profile),
    /// The « Compteur de performances » of the game running.
    Counter,
    Screenshot,
    Discord,
    /// A launcher, a companion of the game mode, while it runs (ADR 0066): its word in
    /// `COMPANIONS`.
    Launcher(&'static str),
    /// An icon of the notification area, by its place (lot G-12b).
    Tray(usize),
    /// An entry of the menu of an icon of the notification area, by its place in its page.
    MenuEntry(usize),
    /// Another window of the game mode, by its place in « Fenêtres » (lot J-47).
    Window(usize),
    /// « Paramètres » (lot J-59), on a section's rows when it names one (« Plus de réglages »
    /// under the networks).
    Settings(Option<crate::settings::Section>),
    Desktop,
}

/// The page the panel shows: its first, or a second one opened from a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main,
    Networks,
    /// « Sortie audio »: the outputs (lot J-61).
    Outputs,
    Fps,
    Power,
    /// The menu of an icon of the notification area (lot G-12b).
    TrayMenu,
}

/// What the machine is, as last read.
#[derive(Debug, Clone, Default)]
pub struct Status {
    pub sound: Option<Sound>,
    /// The outputs PipeWire lists and the one sound goes to (lot J-61).
    pub outputs: Vec<system_services::audio::Endpoint>,
    pub output: Option<String>,
    pub brightness: Option<u8>,
    pub wifi: Option<Wifi>,
    pub bluetooth: Option<bool>,
    pub battery: Option<Battery>,
    pub power: Option<Power>,
    /// MangoHud is installed: the frame limit can be set.
    pub limiter: bool,
    pub fps: u32,
    pub discord: Discord,
    /// The launchers that run, companions of the game mode, each with its window as the
    /// compositor says (ADR 0066).
    pub launchers: Vec<(Companion, Panel)>,
    /// The other windows of the game mode, as the compositor lists them (lot J-47).
    pub windows: Vec<OtherWindow>,
    /// The icons of the notification area, as the watcher lists them (lot G-12b).
    pub tray: Vec<crate::tray::Item>,
}

/// The menu of an icon of the notification area, open as a page (lot G-12b): its levels, the
/// first one the menu itself, the last one shown.
#[derive(Debug, Clone, Default)]
pub struct TrayMenu {
    /// The item's key and the object path of its menu.
    pub key: String,
    pub menu: String,
    /// Each level opened: its title and its entries.
    pub levels: Vec<(String, Vec<crate::tray::Entry>)>,
}

impl TrayMenu {
    /// The level shown: its title and its entries.
    pub fn shown(&self) -> Option<&(String, Vec<crate::tray::Entry>)> {
        self.levels.last()
    }
}

/// Another window open in the game mode: a browser from Steam, a program a game started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherWindow {
    /// The compositor's id of the window.
    pub id: u32,
    pub title: String,
}

/// Discord, as the session has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Discord {
    #[default]
    Absent,
    /// Its Flatpak, which Flathub can install.
    Flatpak,
    /// The program `discord` of the distribution.
    Native,
}

/// Discord's window in the game mode, as the compositor says (lot Q-220).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Panel {
    /// Discord has no window.
    #[default]
    Closed,
    /// Over the screen, with the keyboard.
    Shown,
    /// Out of sight, Discord running: a call goes on.
    Hidden,
}

/// What the tile « Discord » does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscordPress {
    Install,
    Open,
    Show,
    Hide,
}

/// The tile « Discord »: installs it, opens it, or shows and hides its window.
pub fn discord_press(how: Discord, panel: Panel) -> DiscordPress {
    match (how, panel) {
        (_, Panel::Shown) => DiscordPress::Hide,
        (_, Panel::Hidden) => DiscordPress::Show,
        (Discord::Absent, Panel::Closed) => DiscordPress::Install,
        (_, Panel::Closed) => DiscordPress::Open,
    }
}

/// Discord as every place that shows it says it (lot J-49): the tile of « Accès rapide », the
/// row of « Menu », the card of the first start. Whether an account is signed in is never
/// read: Discord keeps it in a store of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiscordState {
    /// Not installed: A installs its Flatpak.
    #[default]
    Absent,
    /// Not installed, and no `flatpak` to install it with: shown greyed, nothing to do.
    NoFlatpak,
    /// Its Flatpak installing; how far, when flatpak said it.
    Installing(Option<u8>),
    /// Installed, neither its window nor its socket there.
    Installed,
    /// Running: its socket or its window is there.
    Open,
}

/// Discord's state from what was read: `presence` (`onboarding::discord`), its window as the
/// compositor says, an install running, `flatpak` found.
pub fn discord_state(
    presence: crate::onboarding::Presence,
    panel: Panel,
    installing: bool,
    flatpak: bool,
) -> DiscordState {
    use crate::onboarding::Presence;
    if installing || presence == Presence::Installing {
        return DiscordState::Installing(install_progress());
    }
    if panel != Panel::Closed || presence == Presence::Open {
        return DiscordState::Open;
    }
    match presence {
        Presence::Absent if !flatpak => DiscordState::NoFlatpak,
        Presence::Absent => DiscordState::Absent,
        _ => DiscordState::Installed,
    }
}

/// Discord's state read now: its program, its sockets, its window, an install running, flatpak.
/// Off the interface thread, or once a second at most: it looks at files.
pub fn discord_now(places: &Places) -> DiscordState {
    discord_state(
        crate::onboarding::discord(places),
        discord_panel(places),
        INSTALLING.load(Ordering::Relaxed),
        places.program("flatpak").is_some(),
    )
}

/// The panel « Accès rapide »: what it shows and where its focus is.
#[derive(Debug, Clone, Default)]
pub struct Quick {
    pub status: Status,
    pub focus: Focus,
    pub page: Page,
    /// The focus of the first page, given back when a second one closes.
    back_to: Focus,
    /// A game runs: its strip at the top, « Quitter le jeu ».
    pub game: bool,
    /// The game running's « Compteur de performances », when it can be set (lot J-42).
    pub counter: Option<bool>,
    /// The menu of an icon of the notification area, while its page shows (lot G-12b).
    pub tray_menu: Option<TrayMenu>,
}

/// What a press in the panel asks the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Nothing,
    Volume(u16),
    /// Sound to this output, by its name, the streams playing moved (lot J-61).
    Output(String),
    Brightness(u8),
    Wifi(bool),
    Bluetooth(bool),
    Fps(u32),
    Power(Profile),
    /// Joins a network; `true` when a password must be typed first.
    Join(Network, bool),
    /// Turns the game running's « Compteur de performances » over.
    Counter,
    Screenshot,
    Discord,
    /// Shows another window of the game mode, by its id: the panel closes.
    ShowWindow(u32),
    /// Asks another window's application to close it.
    CloseWindow(u32),
    /// Ends Discord's Flatpak (X on its tile while it runs): « Quitter Discord ».
    CloseDiscord,
    /// Brings a launcher back (ADR 0066): its word in `COMPANIONS`.
    Launcher(&'static str),
    /// « Paramètres » shown in the panel's surface (lot J-59).
    Settings(Option<crate::settings::Section>),
    /// A on an icon of the notification area: `Activate`, by its key (lot G-12b).
    TrayActivate(String),
    /// X on an icon, or A on one that is only a menu: its menu read, by its place.
    TrayMenu(usize),
    /// A on an entry that opens a menu of its own: its entries read, by its id and its label.
    TraySubmenu(i32, String),
    /// A on an entry: `Event` « clicked », by its id.
    TrayClicked(i32),
    Desktop,
    /// Ends the game: held, never pressed.
    HoldQuit,
    /// Closes the panel, the game running back in front.
    Close,
}

impl Quick {
    /// The rows of parts of the page shown, as the view draws them: on the first, the game's
    /// strip while one runs, the sliders, the switches side by side, « Performances »,
    /// « Outils », « Revenir au bureau ». A part the machine cannot do is not there.
    pub fn rows(&self) -> Vec<Vec<Item>> {
        match self.page {
            Page::Networks => {
                let mut rows = vec![vec![Item::Wifi]];
                rows.extend((0..self.networks().len()).map(|i| vec![Item::Network(i)]));
                rows.push(vec![Item::Settings(Some(crate::settings::Section::Wifi))]);
                return rows;
            }
            Page::Outputs => {
                return (0..self.status.outputs.len())
                    .map(|i| vec![Item::OutputChoice(i)])
                    .collect();
            }
            Page::Fps => return FPS.iter().map(|f| vec![Item::Rate(*f)]).collect(),
            Page::TrayMenu => {
                let count = self.tray_menu.as_ref().and_then(TrayMenu::shown);
                let count = count.map_or(0, |(_, entries)| entries.len());
                return (0..count).map(|i| vec![Item::MenuEntry(i)]).collect();
            }
            Page::Power => {
                let available = self.status.power.as_ref().map(|p| p.available.clone());
                return available
                    .unwrap_or_default()
                    .into_iter()
                    .map(|p| vec![Item::Profile(p)])
                    .collect();
            }
            Page::Main => {}
        }
        let mut rows = Vec::new();
        if self.game {
            rows.push(vec![Item::Resume, Item::Quit]);
        }
        rows.push(vec![Item::Volume]);
        if self.status.brightness.is_some() {
            rows.push(vec![Item::Brightness]);
        }
        let mut switches = Vec::new();
        if self
            .status
            .wifi
            .as_ref()
            .is_some_and(|w| w.device.is_some())
        {
            switches.push(Item::Wifi);
        }
        if self.status.bluetooth.is_some() {
            switches.push(Item::Bluetooth);
        }
        if !switches.is_empty() {
            rows.push(switches);
        }
        rows.extend(self.performances().into_iter().map(|item| vec![item]));
        rows.push(vec![Item::Screenshot, Item::Discord]);
        // The companions that run beside the game, under Discord (ADR 0066).
        rows.extend(
            self.status
                .launchers
                .iter()
                .map(|(companion, _)| vec![Item::Launcher(companion.key)]),
        );
        // The icons of the notification area (lot G-12b).
        rows.extend((0..self.status.tray.len()).map(|i| vec![Item::Tray(i)]));
        rows.extend((0..self.status.windows.len()).map(|i| vec![Item::Window(i)]));
        rows.push(vec![Item::Settings(None)]);
        rows.push(vec![Item::Desktop]);
        rows
    }

    /// The rows of the group « Performances »: the frame limit and the counter only with
    /// MangoHud, the counter only for the game running.
    pub fn performances(&self) -> Vec<Item> {
        let mut items = Vec::new();
        if self.status.limiter {
            items.push(Item::Fps);
        }
        if self.status.power.is_some() {
            items.push(Item::Power);
        }
        if self.game && self.status.limiter && self.counter.is_some() {
            items.push(Item::Counter);
        }
        items
    }

    /// The networks listed, the one connected first.
    pub fn networks(&self) -> &[Network] {
        self.status.wifi.as_ref().map_or(&[][..], |w| {
            &w.networks[..w.networks.len().min(MAX_NETWORKS)]
        })
    }

    pub fn focused(&self) -> Option<Item> {
        let rows = self.rows();
        let focus = self.focus.clamp(&Rows(rows.iter().map(Vec::len).collect()));
        rows.get(focus.row)?.get(focus.column).cloned()
    }

    /// The focus on `item`, when it is shown.
    pub fn focus_on(&mut self, item: &Item) {
        if let Some((row, column)) = self
            .rows()
            .iter()
            .enumerate()
            .find_map(|(r, line)| line.iter().position(|i| i == item).map(|c| (r, c)))
        {
            self.focus = Focus::at(row, column);
        }
    }

    /// A second page, its first row focused.
    fn open(&mut self, page: Page) {
        self.back_to = self.focus;
        self.page = page;
        self.focus = Focus::default();
    }

    /// Back to the first page, on the row the second one was opened from: `false` when the
    /// first page shows already.
    pub fn back(&mut self) -> bool {
        if self.page == Page::Main {
            return false;
        }
        // A submenu goes back to the level it was opened from.
        if let Some(menu) = &mut self.tray_menu
            && menu.levels.len() > 1
        {
            menu.levels.pop();
            self.focus = Focus::default();
            return true;
        }
        self.tray_menu = None;
        self.page = Page::Main;
        self.focus = self.back_to;
        true
    }

    /// A move: up and down between the rows; left and right change the value of a slider or a
    /// choice, or move along a row of two parts.
    pub fn moved(&mut self, direction: Direction) -> Ask {
        let sideways = matches!(direction, Direction::Left | Direction::Right);
        let up = direction == Direction::Right;
        match self.focused() {
            Some(Item::Volume) if sideways => {
                let now = self.status.sound.map_or(0, |s| s.volume);
                return Ask::Volume(step(now, up).min(100));
            }
            Some(Item::Brightness) if sideways => {
                let now = u16::from(self.status.brightness.unwrap_or(0));
                return Ask::Brightness(step(now, up).clamp(5, 100) as u8);
            }
            Some(Item::Fps) if sideways => {
                let at = FPS.iter().position(|f| *f == self.status.fps).unwrap_or(0);
                let next = if up {
                    (at + 1).min(FPS.len() - 1)
                } else {
                    at.saturating_sub(1)
                };
                return Ask::Fps(FPS[next]);
            }
            Some(Item::Power) if sideways => {
                if let Some(power) = &self.status.power {
                    let at = power
                        .active
                        .and_then(|a| power.available.iter().position(|p| *p == a))
                        .unwrap_or(0);
                    let next = if up {
                        (at + 1).min(power.available.len().saturating_sub(1))
                    } else {
                        at.saturating_sub(1)
                    };
                    if let Some(profile) = power.available.get(next) {
                        return Ask::Power(*profile);
                    }
                }
                return Ask::Nothing;
            }
            _ => {}
        }
        let rows = Rows(self.rows().iter().map(Vec::len).collect());
        self.focus = self.focus.moved(&rows, direction);
        Ask::Nothing
    }

    /// Speakers, a television's HDMI, a headset: X on the volume opens them when there are two
    /// or more, on the one sound goes to (lot J-61). The panel has no room for a row of its own.
    pub fn outputs_offered(&self) -> bool {
        self.page == Page::Main
            && self.focused() == Some(Item::Volume)
            && self.status.outputs.len() > 1
    }

    /// X on the volume: the outputs' page.
    pub fn outputs_asked(&mut self) -> Ask {
        if !self.outputs_offered() {
            return Ask::Nothing;
        }
        let chosen = self.status.output.clone();
        self.open(Page::Outputs);
        if let Some(at) = self
            .status
            .outputs
            .iter()
            .position(|e| Some(&e.name) == chosen.as_ref())
        {
            self.focus = Focus::at(at, 0);
        }
        Ask::Nothing
    }

    /// The bottom button on the focused part.
    pub fn select(&mut self) -> Ask {
        match self.focused() {
            Some(Item::Resume) => Ask::Close,
            Some(Item::Quit) => Ask::HoldQuit,
            Some(Item::Volume) => {
                let muted = self.status.sound.is_some_and(|s| s.muted);
                // Unmuted at once by a volume; muted by its button.
                if muted {
                    Ask::Volume(self.status.sound.map_or(50, |s| s.volume))
                } else {
                    Ask::Volume(0)
                }
            }
            // On: its networks, on their page, which turns it off on its first row.
            Some(Item::Wifi) => {
                let on = self.status.wifi.as_ref().is_some_and(|w| w.enabled);
                if on && self.page == Page::Main {
                    self.open(Page::Networks);
                    Ask::Nothing
                } else if on {
                    self.back();
                    Ask::Wifi(false)
                } else {
                    Ask::Wifi(true)
                }
            }
            Some(Item::Network(i)) => match self.networks().get(i) {
                Some(network) if network.active => Ask::Nothing,
                Some(network) => {
                    let password =
                        !network.saved && !matches!(network.security, network::Security::Open);
                    Ask::Join(network.clone(), password)
                }
                None => Ask::Nothing,
            },
            Some(Item::Bluetooth) => Ask::Bluetooth(!self.status.bluetooth.unwrap_or(false)),
            Some(Item::Fps) => {
                self.open(Page::Fps);
                let at = FPS.iter().position(|f| *f == self.status.fps).unwrap_or(0);
                self.focus = Focus::at(at, 0);
                Ask::Nothing
            }
            Some(Item::Power) => {
                let active = self.status.power.as_ref().and_then(|p| p.active);
                self.open(Page::Power);
                if let Some(active) = active {
                    self.focus_on(&Item::Profile(active));
                }
                Ask::Nothing
            }
            Some(Item::OutputChoice(i)) => {
                let name = self.status.outputs.get(i).map(|e| e.name.clone());
                self.back();
                name.map_or(Ask::Nothing, Ask::Output)
            }
            Some(Item::Rate(fps)) => {
                self.back();
                Ask::Fps(fps)
            }
            Some(Item::Profile(profile)) => {
                self.back();
                Ask::Power(profile)
            }
            Some(Item::Counter) => Ask::Counter,
            Some(Item::Screenshot) => Ask::Screenshot,
            Some(Item::Discord) => Ask::Discord,
            Some(Item::Launcher(key)) => Ask::Launcher(key),
            Some(Item::Tray(i)) => match self.status.tray.get(i) {
                Some(item) if item.item_is_menu && item.menu.is_some() => Ask::TrayMenu(i),
                Some(item) => Ask::TrayActivate(item.key.clone()),
                None => Ask::Nothing,
            },
            Some(Item::MenuEntry(i)) => {
                let entry = self.tray_menu.as_ref().and_then(TrayMenu::shown);
                match entry.and_then(|(_, entries)| entries.get(i)) {
                    Some(entry) if !entry.enabled => Ask::Nothing,
                    Some(entry) if entry.submenu => Ask::TraySubmenu(entry.id, entry.label.clone()),
                    Some(entry) => Ask::TrayClicked(entry.id),
                    None => Ask::Nothing,
                }
            }
            Some(Item::Window(i)) => self
                .status
                .windows
                .get(i)
                .map_or(Ask::Nothing, |w| Ask::ShowWindow(w.id)),
            Some(Item::Settings(section)) => Ask::Settings(section),
            Some(Item::Desktop) => Ask::Desktop,
            Some(Item::Brightness) | None => Ask::Nothing,
        }
    }
}

impl Quick {
    /// X on an icon of the notification area: its menu (lot G-12b).
    pub fn tray_menu_asked(&self) -> Ask {
        match self.focused() {
            Some(Item::Tray(i)) if i < self.status.tray.len() => Ask::TrayMenu(i),
            _ => Ask::Nothing,
        }
    }

    /// A level of an icon's menu read: the page opened on its first level, or the level pushed
    /// over the one shown, its first entry focused.
    pub fn tray_menu_read(
        &mut self,
        key: String,
        menu: String,
        title: String,
        entries: Vec<crate::tray::Entry>,
    ) {
        match &mut self.tray_menu {
            Some(open) if self.page == Page::TrayMenu && open.key == key => {
                open.levels.push((title, entries));
                self.focus = Focus::default();
            }
            _ => {
                if self.page == Page::Main {
                    self.open(Page::TrayMenu);
                } else {
                    self.page = Page::TrayMenu;
                    self.focus = Focus::default();
                }
                self.tray_menu = Some(TrayMenu {
                    key,
                    menu,
                    levels: vec![(title, entries)],
                });
            }
        }
    }

    /// X on a window of « Fenêtres »: closed, its row gone at once; the focus stays on the
    /// row now in its place.
    pub fn close_window(&mut self) -> Ask {
        let Some(Item::Window(i)) = self.focused() else {
            return Ask::Nothing;
        };
        if i >= self.status.windows.len() {
            return Ask::Nothing;
        }
        let window = self.status.windows.remove(i);
        Ask::CloseWindow(window.id)
    }
}

fn step(now: u16, up: bool) -> u16 {
    if up {
        now.saturating_add(STEP)
    } else {
        now.saturating_sub(STEP)
    }
}

/// Where the session's things are: the frame limit's file, the programs looked for.
#[derive(Debug, Clone)]
pub struct Places {
    /// `$XDG_RUNTIME_DIR`.
    pub runtime: PathBuf,
    pub home: PathBuf,
    /// `$XDG_STATE_HOME`, `~/.local/state` by default: under the home, which Steam's container
    /// shares (the runtime folder it does not).
    pub state: PathBuf,
    pub path: Vec<PathBuf>,
}

impl Places {
    pub fn of_session() -> Option<Self> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/state"));
        Some(Self {
            runtime: PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?),
            home,
            state,
            path: std::env::var_os("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default(),
        })
    }

    pub fn program(&self, name: &str) -> Option<PathBuf> {
        self.path.iter().map(|d| d.join(name)).find(|p| p.is_file())
    }

    /// The configuration MangoHud reads, and reads again when it changes: the frame limit.
    pub fn mangohud(&self) -> PathBuf {
        self.state.join(MANGOHUD_FILE)
    }
}

/// The file of the frame limit, in the state folder: Steam's container (pressure-vessel) shares
/// the home, not `$XDG_RUNTIME_DIR`, so MangoHud could not read a file kept there (#921).
pub const MANGOHUD_FILE: &str = "sherlockos/mangohud.conf";
/// The variable that turns MangoHud's Vulkan layer on.
pub const MANGOHUD: &str = "MANGOHUD";
pub const DISCORD_FLATPAK: &str = "com.discordapp.Discord";

/// The variables that put MangoHud under one game, with our file: its overlay and its frame
/// limit can change while the game runs. Nothing without MangoHud. Given to a game alone, when
/// its « Compteur de performances » is on or a frame limit is chosen (lot Q-321,
/// `App::game_variables`), never to Steam's client: its Vulkan layer then hooked every game's
/// swapchain, hidden, for nothing.
pub fn limiter_variables(places: &Places) -> Vec<(String, String)> {
    if !limiter_installed(places) {
        return Vec::new();
    }
    let file = places.mangohud();
    if !file.exists() {
        let _ = write_fps(&file, 0);
    }
    vec![
        (MANGOHUD.into(), "1".into()),
        ("MANGOHUD_CONFIGFILE".into(), file.display().to_string()),
    ]
}

pub fn limiter_installed(places: &Places) -> bool {
    places.program("mangohud").is_some()
}

/// The frame limit of the file, 0 for none.
pub fn read_fps(file: &Path) -> u32 {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("fps_limit="))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

/// Whether the file shows MangoHud's overlay: the « Compteur de performances » of the game
/// started last (lot J-42).
pub fn read_shown(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|text| !text.lines().any(|l| l == "no_display"))
}

/// Writes the frame limit, MangoHud's overlay shown or hidden as it was.
pub fn write_fps(file: &Path, fps: u32) -> std::io::Result<()> {
    write_mangohud(file, fps, read_shown(file))
}

/// Writes the frame limit and whether MangoHud's overlay shows; nothing when the file says so
/// already. Each Vulkan instance MangoHud is in (the game's, Proton's xalia…) watches the file and
/// reads it again when it changes, all at once and without a lock: a write it did not need could
/// corrupt a game's memory (MangoHud issue 2253, 0.8.4 with NVIDIA 620, lot Q-321).
pub fn write_mangohud(file: &Path, fps: u32, shown: bool) -> std::io::Result<()> {
    let hidden = if shown { "" } else { "no_display\n" };
    let text = format!("{hidden}fps_limit={fps}\n");
    if std::fs::read_to_string(file).is_ok_and(|now| now == text) {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file)
}

/// How Discord is installed.
pub fn discord(places: &Places) -> Discord {
    if places.program("flatpak").is_some()
        && (places.home.join(".var/app").join(DISCORD_FLATPAK).is_dir()
            || Path::new("/var/lib/flatpak/app")
                .join(DISCORD_FLATPAK)
                .is_dir()
            || places
                .home
                .join(".local/share/flatpak/app")
                .join(DISCORD_FLATPAK)
                .is_dir())
    {
        Discord::Flatpak
    } else if places.program("discord").is_some() {
        Discord::Native
    } else {
        Discord::Absent
    }
}

/// Lets the games reach the Flatpak's Discord for their « Rich Presence »: its socket is under
/// `app/<id>/` of the runtime folder, where the games look for it at the top. A link is made,
/// for each of the ten sockets Discord may open, when nothing is there yet.
pub fn link_discord_sockets(places: &Places) -> usize {
    let mut made = 0;
    for n in 0..10 {
        let name = format!("discord-ipc-{n}");
        let inside = places.runtime.join("app").join(DISCORD_FLATPAK).join(&name);
        let top = places.runtime.join(&name);
        if inside.exists()
            && std::fs::symlink_metadata(&top).is_err()
            && std::os::unix::fs::symlink(&inside, &top).is_ok()
        {
            made += 1;
        }
    }
    made
}

/// The file where the compositor says where each companion's windows stand, a line each while
/// it has one: `discord shown`, `rsi-launcher hidden` (`desktop/compositor/src/game_panel.rs`).
pub const COMPANIONS_FILE: &str = "sherlockos-companions";
/// The file that asks the compositor to `show` or `hide` a companion's windows.
pub const COMPANION_REQUEST_FILE: &str = "sherlockos-companion-request";
/// The companions' words in those files.
pub const DISCORD_KEY: &str = "discord";
pub const RSI_LAUNCHER_KEY: &str = "rsi-launcher";

/// A launcher that is a companion of the game mode (ADR 0066).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Companion {
    /// Its word in the compositor's files (`desktop/compositor/src/game_panel.rs`).
    pub key: &'static str,
    /// The key of its source of games.
    pub source: &'static str,
    pub name: &'static str,
    /// What its tray item's id or title holds, in lower case.
    pub tray: &'static str,
}

/// The launchers that are companions: the RSI Launcher (lot G-08), the Windows launchers on
/// Proton (lot G-16).
pub const COMPANIONS: [Companion; 5] = [
    Companion {
        key: RSI_LAUNCHER_KEY,
        source: games::source::rsi::KEY,
        name: "RSI Launcher",
        tray: "rsi launcher",
    },
    Companion {
        key: games::source::wine::ea::LAUNCHER.key,
        source: games::source::wine::ea::LAUNCHER.key,
        name: games::source::wine::ea::LAUNCHER.name,
        tray: "ea app",
    },
    Companion {
        key: games::source::wine::ubisoft::LAUNCHER.key,
        source: games::source::wine::ubisoft::LAUNCHER.key,
        name: games::source::wine::ubisoft::LAUNCHER.name,
        tray: "ubisoft",
    },
    Companion {
        key: games::source::wine::battlenet::LAUNCHER.key,
        source: games::source::wine::battlenet::LAUNCHER.key,
        name: games::source::wine::battlenet::LAUNCHER.name,
        tray: "battle.net",
    },
    Companion {
        key: games::source::wine::rockstar::LAUNCHER.key,
        source: games::source::wine::rockstar::LAUNCHER.key,
        name: games::source::wine::rockstar::LAUNCHER.name,
        tray: "rockstar",
    },
];

/// The companion of `key`.
pub fn companion(key: &str) -> Option<Companion> {
    COMPANIONS.into_iter().find(|c| c.key == key)
}

/// Whether the launcher `companion` runs now, the user's.
fn companion_runs(companion: &Companion) -> bool {
    if companion.source == games::source::rsi::KEY {
        return games::source::rsi::processes(Path::new("/proc"), own_uid()).launcher;
    }
    games::source::wine::launcher(companion.source).is_some_and(games::source::wine::runs)
}

/// Where a companion's windows stand in `text`, the compositor's file.
pub fn panel_in(text: &str, key: &str) -> Panel {
    let word = text.lines().find_map(|line| {
        let (name, word) = line.split_once(' ')?;
        (name == key).then_some(word.trim())
    });
    match word {
        Some("shown") => Panel::Shown,
        Some("hidden") => Panel::Hidden,
        _ => Panel::Closed,
    }
}

/// Where a companion's windows stand, as the compositor wrote it.
pub fn companion_panel(places: &Places, key: &str) -> Panel {
    use std::io::Read as _;
    let mut text = String::new();
    let read = std::fs::File::open(places.runtime.join(COMPANIONS_FILE))
        .and_then(|file| file.take(256).read_to_string(&mut text));
    match read {
        Ok(_) => panel_in(&text, key),
        Err(_) => Panel::Closed,
    }
}

/// Where Discord's window stands, as the compositor wrote it: for the Quick Access menu, the
/// hint over Discord and the account menu.
pub fn discord_panel(places: &Places) -> Panel {
    companion_panel(places, DISCORD_KEY)
}

/// Asks the compositor to show Discord's window again, or to hide it.
pub fn ask_panel(places: &Places, show: bool) -> std::io::Result<()> {
    ask_companion(places, DISCORD_KEY, show)
}

/// Asks the compositor to show a companion's windows again (raised, with the keyboard), or to
/// hide them.
pub fn ask_companion(places: &Places, key: &str, show: bool) -> std::io::Result<()> {
    let word = if show { "show" } else { "hide" };
    std::fs::write(
        places.runtime.join(COMPANION_REQUEST_FILE),
        format!("{word} {key}\n"),
    )
}

/// The names of Discord's process: the Electron program of its Flatpak and of the
/// distribution's package.
const DISCORD_PROCESSES: [&str; 2] = ["Discord", "discord"];

/// Whether a process of the user named one of `names` runs, among those of `proc`.
pub fn runs(proc: &Path, uid: u32, names: &[&str]) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let Ok(entries) = std::fs::read_dir(proc) else {
        return false;
    };
    entries.flatten().take(100_000).any(|entry| {
        let name = entry.file_name();
        if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if entry.metadata().map(|m| m.uid()).ok() != Some(uid) {
            return false;
        }
        std::fs::read_to_string(entry.path().join("comm"))
            .is_ok_and(|comm| names.contains(&comm.trim_end()))
    })
}

/// Whether Discord's process runs, the user's.
pub fn discord_runs() -> bool {
    runs(Path::new("/proc"), own_uid(), &DISCORD_PROCESSES)
}

fn own_uid() -> u32 {
    // SAFETY: getuid has no precondition and cannot fail.
    unsafe { libc::getuid() }
}

/// Discord started again at most this many times in `RESTART_SPAN` (ADR 0066).
pub const RESTARTS: usize = 3;
pub const RESTART_SPAN: Duration = Duration::from_secs(600);

/// Whether Discord must be started again now: it ran at the last look and runs no more, the
/// player did not ask « Quitter Discord », and it was not started again `RESTARTS` times in
/// `RESTART_SPAN` already. A restart is counted in `restarts`.
pub fn restart_due(
    ran: bool,
    runs: bool,
    quit: bool,
    restarts: &mut Vec<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    if !ran || runs || quit {
        return false;
    }
    restarts.retain(|at| now.saturating_duration_since(*at) < RESTART_SPAN);
    if restarts.len() >= RESTARTS {
        return false;
    }
    restarts.push(now);
    true
}

/// The OOM score adjustment of an application (`mime_apps::launch::OOM_SCORE_ADJUST`), written
/// as the kernel reads it.
const OOM_SCORE_ADJUST: &[u8] = b"300";

/// Gives the program `command` starts the OOM score of an application (lot Q-330,
/// `docs/memory.md`): the session runs at -900, and a game or its launcher started from here is,
/// like an application of the desktop, what the kernel stops first when memory runs out, never
/// the compositor, the bus or the sound. Raising it needs no privilege; a failure leaves the
/// session's score.
pub fn as_application(command: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::unix::process::CommandExt as _;
    // SAFETY: between fork and exec, only open(2), write(2) and close(2) on static data: no
    // allocation, no lock.
    unsafe {
        command.pre_exec(|| {
            let fd = libc::open(
                c"/proc/self/oom_score_adj".as_ptr(),
                libc::O_WRONLY | libc::O_CLOEXEC,
            );
            if fd >= 0 {
                libc::write(fd, OOM_SCORE_ADJUST.as_ptr().cast(), OOM_SCORE_ADJUST.len());
                libc::close(fd);
            }
            Ok(())
        })
    }
}

/// Starts a program apart from the interface, as its launchers are.
pub fn spawn(program: &Path, args: &[String]) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    let mut command = std::process::Command::new(program);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    sherlock_ui::gpu::for_child(&mut command);
    as_application(&mut command);
    let mut child = command.process_group(0).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Brings back a companion that runs without a window, hidden in its tray (ADR 0066): its tray
/// item's `Activate` when a watcher has it, otherwise its own start command again, which an
/// Electron application's single instance turns into « show your window ». Blocking.
pub fn bring_back(tray: &str, command: Option<(PathBuf, Vec<String>)>) -> std::io::Result<()> {
    if crate::tray::activate(tray) {
        return Ok(());
    }
    match command {
        Some((program, args)) => spawn(&program, &args),
        None => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
    }
}

/// The file where the compositor lists the other windows of the game mode, one per line: its
/// id, a tab, its title (`desktop/compositor/src/game_windows.rs`); no file while there are
/// none.
pub const WINDOWS_FILE: &str = "sherlockos-game-windows";
/// The file that asks the compositor to `show <id>` or `close <id>` one of them.
pub const WINDOW_REQUEST_FILE: &str = "sherlockos-game-window-request";
/// The longest list read, in bytes, and the windows kept at most.
const MAX_WINDOWS_FILE: u64 = 4096;
const MAX_WINDOWS: usize = 12;

/// The other windows of the game mode, as the compositor wrote them.
pub fn other_windows(places: &Places) -> Vec<OtherWindow> {
    use std::io::Read as _;
    let mut text = String::new();
    let read = std::fs::File::open(places.runtime.join(WINDOWS_FILE))
        .and_then(|file| file.take(MAX_WINDOWS_FILE).read_to_string(&mut text));
    if read.is_err() {
        return Vec::new();
    }
    text.lines()
        .filter_map(|line| {
            let (id, title) = line.split_once('\t')?;
            let id = id.parse().ok().filter(|id| *id != 0)?;
            let title = title.trim();
            (!title.is_empty()).then(|| OtherWindow {
                id,
                title: title.to_owned(),
            })
        })
        .take(MAX_WINDOWS)
        .collect()
}

/// Asks the compositor to show the window `id` in front, with the keyboard, or to close it.
pub fn ask_window(places: &Places, id: u32, show: bool) -> std::io::Result<()> {
    let word = if show { "show" } else { "close" };
    std::fs::write(
        places.runtime.join(WINDOW_REQUEST_FILE),
        format!("{word} {id}\n"),
    )
}

/// The file that asks the compositor to bring the game running back in front (issue #916).
pub const GAME_FRONT_FILE: &str = "sherlockos-game-front";

/// The word that names Star Citizen's window to the compositor, in place of a Steam app id.
pub const STAR_CITIZEN_FRONT: &str = "star-citizen";

/// What names any other game's window to the compositor (lot G-14): its processes, `pid <pid>`
/// a line, then its Windows programs, `exe <program>` a line, as Wine names their windows.
/// Nothing when there is neither.
pub fn processes_front(pids: &[u32], programs: &[String]) -> Option<String> {
    let mut text = String::new();
    for pid in pids.iter().filter(|p| **p > 1).take(200) {
        text.push_str(&format!("pid {pid}\n"));
    }
    for program in programs.iter().take(50) {
        text.push_str(&format!("exe {program}\n"));
    }
    (!text.is_empty()).then_some(text)
}

/// Asks the compositor to bring the window of the game running back in front: out of its
/// minimized state, raised, with the keyboard. `game` is a Steam app id, `STAR_CITIZEN_FRONT`
/// (lot G-08), or any other game's processes (`processes_front`, lot G-14).
pub fn ask_game_front(places: &Places, game: &str) -> std::io::Result<()> {
    let mut text = game.to_owned();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    std::fs::write(places.runtime.join(GAME_FRONT_FILE), text)
}

/// The command that opens Discord, or installs its Flatpak from Flathub when it is absent.
pub fn discord_command(places: &Places, how: Discord) -> Option<(PathBuf, Vec<String>)> {
    let flatpak = || places.program("flatpak");
    match how {
        Discord::Flatpak => Some((flatpak()?, vec!["run".into(), DISCORD_FLATPAK.into()])),
        Discord::Native => Some((places.program("discord")?, Vec::new())),
        Discord::Absent => Some((
            flatpak()?,
            vec![
                "install".into(),
                "--user".into(),
                "--noninteractive".into(),
                "flathub".into(),
                DISCORD_FLATPAK.into(),
            ],
        )),
    }
}

/// The command that ends Discord's Flatpak, its window and its calls with it.
pub fn discord_kill(places: &Places) -> Option<(PathBuf, Vec<String>)> {
    Some((
        places.program("flatpak")?,
        vec!["kill".into(), DISCORD_FLATPAK.into()],
    ))
}

/// Where Flathub describes itself, for the user installation.
pub const FLATHUB_REPO: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";
/// The longest reason shown for a failed install, in characters.
const MAX_REASON: usize = 200;
/// The end of what flatpak writes kept while it runs, in bytes.
const MAX_STDERR: usize = 16 * 1024;

/// How far the install of Discord's Flatpak is, as flatpak last wrote it; `NO_PROGRESS` before
/// it says. One install at a time: the tile, the menu and the first start all wait for it.
static PROGRESS: AtomicU8 = AtomicU8::new(NO_PROGRESS);
/// An install of Discord's Flatpak is running.
static INSTALLING: AtomicBool = AtomicBool::new(false);
const NO_PROGRESS: u8 = u8::MAX;

/// How far the install of Discord is, in percent, once flatpak said it (lot J-49).
pub fn install_progress() -> Option<u8> {
    let percent = PROGRESS.load(Ordering::Relaxed);
    (percent <= 100).then_some(percent)
}

/// How far the install shows, for the captures.
#[cfg(test)]
pub fn show_progress(percent: Option<u8>) {
    PROGRESS.store(percent.unwrap_or(NO_PROGRESS), Ordering::Relaxed);
}

/// The last percentage in what flatpak wrote: « Installing 1/1… ████ 40%  1.2 MB/s ».
fn progress_in(text: &str) -> Option<u8> {
    text.split(|c: char| c.is_whitespace() || c == '…')
        .filter_map(|word| word.strip_suffix('%'))
        .filter_map(|n| n.parse::<u8>().ok())
        .rfind(|n| *n <= 100)
}

/// Installs Discord's Flatpak: `install` is the command `discord_command` gives when Discord is
/// absent. Flathub comes with the system installation only (Arch's `flatpak` package), so it is
/// added to the user installation first. Blocking: off the interface thread. How far it is can
/// be read meanwhile (`install_progress`). On failure, the last line flatpak wrote, logged too.
pub fn install_discord(flatpak: &Path, install: &[String]) -> Result<(), String> {
    PROGRESS.store(NO_PROGRESS, Ordering::Relaxed);
    INSTALLING.store(true, Ordering::Relaxed);
    let remote: Vec<String> = [
        "remote-add",
        "--user",
        "--if-not-exists",
        "flathub",
        FLATHUB_REPO,
    ]
    .map(String::from)
    .into();
    let done =
        run_flatpak(flatpak, &remote, false).and_then(|()| run_flatpak(flatpak, install, true));
    PROGRESS.store(NO_PROGRESS, Ordering::Relaxed);
    INSTALLING.store(false, Ordering::Relaxed);
    match &done {
        Ok(()) => tracing::info!("Discord's Flatpak installed from Flathub"),
        Err(reason) => tracing::warn!(%reason, "Discord's Flatpak is not installed"),
    }
    done
}

/// Runs flatpak, its output and its errors on one pipe; with `follow`, the percentages it writes
/// are kept for `install_progress`. On failure, its last error line, or its exit code when it
/// wrote none.
fn run_flatpak(flatpak: &Path, args: &[String], follow: bool) -> Result<(), String> {
    use std::io::Read as _;
    let (mut output, writer) = std::io::pipe().map_err(|e| format!("pipe: {e}"))?;
    let errors = writer.try_clone().map_err(|e| format!("pipe: {e}"))?;
    let mut command = std::process::Command::new(flatpak);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(writer)
        .stderr(errors);
    let mut child = command.spawn().map_err(|e| format!("flatpak: {e}"))?;
    // Our ends of the pipe closed, so that it ends with flatpak.
    drop(command);
    // Read to its end, so that flatpak never waits on a full pipe, keeping only the end.
    let mut tail = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match output.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if follow && let Some(percent) = progress_in(&String::from_utf8_lossy(&chunk[..n]))
                {
                    PROGRESS.store(percent, Ordering::Relaxed);
                }
                tail.extend_from_slice(&chunk[..n]);
                if tail.len() > MAX_STDERR {
                    tail.drain(..tail.len() - MAX_STDERR);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    let status = child.wait().map_err(|e| format!("flatpak: {e}"))?;
    if status.success() {
        return Ok(());
    }
    Err(last_line(&String::from_utf8_lossy(&tail))
        .unwrap_or_else(|| format!("flatpak {}", status.code().unwrap_or(-1))))
}

/// The last error line, else the last line that says something, bounded (flatpak rewrites its
/// progress with `\r`).
fn last_line(text: &str) -> Option<String> {
    let lines = || text.split(['\n', '\r']).map(str::trim);
    let line = lines()
        .rfind(|l| l.starts_with("error:"))
        .or_else(|| lines().rfind(|l| !l.is_empty()))?;
    let mut bounded: String = line
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_REASON)
        .collect();
    if line.chars().count() > MAX_REASON {
        bounded.push('…');
    }
    Some(bounded)
}

/// Opens a page with the default browser: the login page of a captive portal (lot J-59).
pub const BROWSER: &str = "xdg-open";

/// The file that asks the compositor for a screenshot of the screen, in the runtime folder.
pub const SCREENSHOT_FILE: &str = "sherlockos-screenshot-request";

/// Reads what the menu shows. Off the interface thread: it asks the session's services.
pub async fn read(places: Option<Places>) -> Status {
    let mixer = Mixer::find();
    let pactl = system_services::audio::Pactl::default();
    let mut status = Status {
        sound: mixer.sound(Device::Output).ok(),
        outputs: pactl.endpoints(Device::Output).unwrap_or_default(),
        output: pactl.default_name(Device::Output).ok(),
        brightness: backlight::find(Path::new(backlight::SYSFS))
            .ok()
            .map(|b| b.percent()),
        battery: battery::read(Path::new(battery::SYSFS)),
        ..Status::default()
    };
    if let Some(places) = &places {
        status.limiter = limiter_installed(places);
        status.fps = read_fps(&places.mangohud());
        status.discord = discord(places);
        status.launchers = COMPANIONS
            .into_iter()
            .filter_map(|companion| {
                let panel = companion_panel(places, companion.key);
                (panel != Panel::Closed || companion_runs(&companion)).then_some((companion, panel))
            })
            .collect();
        status.windows = other_windows(places);
        status.tray = crate::tray::items().await;
    }
    if let Ok(bus) = zbus::Connection::system().await {
        status.wifi = network::read(&bus).await.ok();
        status.bluetooth = bluetooth::read(&bus).await.ok().map(|b| b.powered);
        status.power = power::read(&bus).await.ok();
    }
    status
}

/// `NM_STATE_CONNECTED_SITE`: a default route at least. Below, no network leads anywhere.
const NM_ROUTED: u32 = 60;

/// Whether a network leads somewhere, for the header of the interface (lot J-37): read every
/// second from NetworkManager's state, on one connection to the system bus kept for it.
/// Unknown without NetworkManager.
pub async fn online() -> Option<bool> {
    static BUS: std::sync::OnceLock<zbus::Connection> = std::sync::OnceLock::new();
    let bus = match BUS.get() {
        Some(bus) => bus.clone(),
        None => {
            let bus = zbus::Connection::system().await.ok()?;
            BUS.get_or_init(|| bus).clone()
        }
    };
    let state: u32 = system_services::bus::get(
        &bus,
        network::SERVICE,
        network::PATH,
        network::MANAGER,
        "State",
    )
    .await
    .ok()?;
    Some(state >= NM_ROUTED)
}

/// Applies one change; on failure, the case that says it, the raw error in the journal
/// (issue #872).
pub async fn apply(ask: Ask, status: Status, places: Option<Places>) -> Result<(), Failure> {
    let failure = match &ask {
        Ask::Volume(_) | Ask::Output(_) => Failure::Sound,
        Ask::Brightness(_) => Failure::Brightness,
        Ask::Wifi(_) => Failure::NetworkManager,
        Ask::Bluetooth(_) => Failure::Bluetooth,
        Ask::Power(_) => Failure::Power,
        Ask::Fps(_) => Failure::FrameLimit,
        _ => return Ok(()),
    };
    change(ask, status, places)
        .await
        .map_err(|error| notice::failed(failure, &error))
}

async fn change(ask: Ask, status: Status, places: Option<Places>) -> Result<(), String> {
    let failed = |e: system_services::Problem| e.to_string();
    match ask {
        Ask::Volume(0) => Mixer::find().mute(Device::Output, true).map_err(failed),
        Ask::Volume(percent) => Mixer::find().set_volume(percent).map_err(failed),
        Ask::Output(name) => system_services::audio::Pactl::default()
            .set_default_moving(Device::Output, &name)
            .map_err(failed),
        Ask::Brightness(percent) => {
            let bus = zbus::Connection::system()
                .await
                .map_err(|e| e.to_string())?;
            let light = backlight::find(Path::new(backlight::SYSFS)).map_err(failed)?;
            backlight::set(&bus, &light, percent).await.map_err(failed)
        }
        Ask::Wifi(on) => {
            let bus = zbus::Connection::system()
                .await
                .map_err(|e| e.to_string())?;
            network::enable(&bus, on).await.map_err(failed)
        }
        Ask::Bluetooth(on) => {
            let bus = zbus::Connection::system()
                .await
                .map_err(|e| e.to_string())?;
            let adapter = bluetooth::read(&bus).await.map_err(failed)?.adapter;
            bluetooth::power(&bus, &adapter, on).await.map_err(failed)
        }
        Ask::Power(profile) => {
            let bus = zbus::Connection::system()
                .await
                .map_err(|e| e.to_string())?;
            let state = status
                .power
                .ok_or_else(|| String::from("no power profiles"))?;
            power::choose(&bus, &state, profile).await.map_err(failed)
        }
        Ask::Fps(fps) => {
            let places = places.ok_or_else(|| String::from("no XDG_RUNTIME_DIR"))?;
            write_fps(&places.mangohud(), fps).map_err(|e| e.to_string())
        }
        _ => Ok(()),
    }
}

/// Joins `network`, with `password` when one was typed; NetworkManager not reached is said.
pub async fn join(network: Network, password: Option<String>) -> Result<Outcome, Failure> {
    let joined = async {
        let bus = zbus::Connection::system()
            .await
            .map_err(|e| e.to_string())?;
        let wifi = network::read(&bus).await.map_err(|e| e.to_string())?;
        let device = wifi.device.ok_or_else(|| String::from("no Wi-Fi device"))?;
        network::join(&bus, &device, &network, password.as_deref())
            .await
            .map_err(|e| e.to_string())
    };
    joined
        .await
        .map_err(|error| notice::failed(Failure::NetworkManager, &error))
}

/// Asks the compositor for a capture of the screen through `file`, once the menu has left the
/// screen, and waits for it to take the request: it removes the file when it draws the screen
/// (`compositor/src/mode_switch.rs`). A request not taken in `CAPTURE_WAIT` is taken back, so
/// that no capture comes later. Whether it was taken; why not in the journal. Blocking: off the
/// interface thread.
pub fn screenshot(file: Option<&Path>, delay: Duration) -> bool {
    ask_capture(file, delay, CAPTURE_WAIT)
}

fn ask_capture(file: Option<&Path>, delay: Duration, wait: Duration) -> bool {
    let Some(file) = file else {
        tracing::warn!("no capture: no XDG_RUNTIME_DIR");
        return false;
    };
    std::thread::sleep(delay);
    if let Err(error) = std::fs::write(file, b"") {
        tracing::warn!(%error, "no capture: its request is not written");
        return false;
    }
    let asked = std::time::Instant::now();
    while asked.elapsed() < wait {
        if !file.exists() {
            return true;
        }
        std::thread::sleep(CAPTURE_POLL);
    }
    let _ = std::fs::remove_file(file);
    tracing::warn!("no capture: the compositor did not take its request");
    false
}

/// How long the compositor may take to take a capture asked for: it reads its requests every
/// half second. How often the request is looked at meanwhile.
const CAPTURE_WAIT: Duration = Duration::from_secs(3);
const CAPTURE_POLL: Duration = Duration::from_millis(100);

#[cfg(test)]
mod tests {
    use super::*;
    use system_services::network::Security;

    /// Lot G-14: any game other than Steam's and Star Citizen is named by its processes.
    #[test]
    fn another_game_is_named_to_the_compositor_by_its_processes() {
        assert_eq!(
            processes_front(&[4242, 1, 4300], &["hades.exe".to_owned()]).as_deref(),
            Some("pid 4242\npid 4300\nexe hades.exe\n")
        );
        assert_eq!(processes_front(&[1], &[]), None, "nothing to name it by");
    }

    fn status() -> Status {
        Status {
            sound: Some(Sound {
                volume: 40,
                muted: false,
            }),
            outputs: Vec::new(),
            output: None,
            brightness: Some(70),
            wifi: Some(Wifi {
                enabled: true,
                hardware_off: false,
                device: Some("/wlan0".into()),
                networks: vec![
                    Network {
                        ssid: "Maison".into(),
                        strength: 80,
                        security: Security::Psk,
                        active: true,
                        saved: true,
                        path: "/ap/1".into(),
                    },
                    Network {
                        ssid: "Voisin".into(),
                        strength: 40,
                        security: Security::Psk,
                        active: false,
                        saved: false,
                        path: "/ap/2".into(),
                    },
                ],
            }),
            bluetooth: Some(true),
            battery: None,
            power: Some(Power::new(
                Some(Profile::Balanced),
                vec![Profile::Saver, Profile::Balanced, Profile::Performance],
            )),
            limiter: true,
            fps: 0,
            discord: Discord::Absent,
            launchers: Vec::new(),
            windows: Vec::new(),
            tray: Vec::new(),
        }
    }

    /// The capture of « Accès rapide » is said saved only once the compositor took its
    /// request; a request left untaken is said failed and taken back (issue #881).
    #[test]
    fn a_capture_is_said_saved_once_the_compositor_takes_it() {
        let dir = std::env::temp_dir().join(format!("games-capture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(SCREENSHOT_FILE);
        let watched = file.clone();
        let compositor = std::thread::spawn(move || {
            for _ in 0..100 {
                if std::fs::remove_file(&watched).is_ok() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        assert!(ask_capture(
            Some(&file),
            Duration::ZERO,
            Duration::from_secs(2)
        ));
        compositor.join().unwrap();
        let short = Duration::from_millis(250);
        assert!(!ask_capture(Some(&file), Duration::ZERO, short));
        assert!(!file.exists(), "the request is taken back");
        assert!(!ask_capture(None, Duration::ZERO, short));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The tile « Discord » hides Discord's window shown over the screen, shows it again once
    /// hidden, and opens Discord only when it has no window (lot Q-220).
    #[test]
    fn the_discord_tile_shows_and_hides_its_window() {
        let dir = std::env::temp_dir().join(format!("games-panel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let places = Places {
            runtime: dir.clone(),
            home: dir.join("home"),
            state: dir.join("home/.local/state"),
            path: Vec::new(),
        };
        assert_eq!(discord_panel(&places), Panel::Closed);
        let flatpak = Discord::Flatpak;
        assert_eq!(discord_press(flatpak, Panel::Closed), DiscordPress::Open);
        assert_eq!(
            discord_press(Discord::Absent, Panel::Closed),
            DiscordPress::Install
        );

        std::fs::write(dir.join(COMPANIONS_FILE), "discord shown\n").unwrap();
        let panel = discord_panel(&places);
        assert_eq!(panel, Panel::Shown);
        assert_eq!(discord_press(flatpak, panel), DiscordPress::Hide);
        ask_panel(&places, false).unwrap();
        let request = dir.join(COMPANION_REQUEST_FILE);
        assert_eq!(std::fs::read_to_string(&request).unwrap(), "hide discord\n");

        let both = "rsi-launcher shown\ndiscord hidden\n";
        std::fs::write(dir.join(COMPANIONS_FILE), both).unwrap();
        let panel = discord_panel(&places);
        assert_eq!(panel, Panel::Hidden);
        assert_eq!(companion_panel(&places, RSI_LAUNCHER_KEY), Panel::Shown);
        assert_eq!(discord_press(flatpak, panel), DiscordPress::Show);
        ask_panel(&places, true).unwrap();
        assert_eq!(std::fs::read_to_string(&request).unwrap(), "show discord\n");
        ask_companion(&places, RSI_LAUNCHER_KEY, true).unwrap();
        let asked = std::fs::read_to_string(&request).unwrap();
        assert_eq!(asked, "show rsi-launcher\n");

        std::fs::write(dir.join(COMPANIONS_FILE), "discord anything\n").unwrap();
        assert_eq!(discord_panel(&places), Panel::Closed);
        assert_eq!(panel_in("discordx shown\n", DISCORD_KEY), Panel::Closed);
        assert_eq!(panel_in("", RSI_LAUNCHER_KEY), Panel::Closed);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// ADR 0066: Discord gone without « Quitter Discord » is started again, three times in ten
    /// minutes at most; never when it still runs, never ran, or was quit in words.
    #[test]
    fn discord_gone_is_started_again_a_few_times() {
        let start = std::time::Instant::now();
        let mut restarts = Vec::new();
        assert!(
            !restart_due(false, false, false, &mut restarts, start),
            "never ran"
        );
        assert!(
            !restart_due(true, true, false, &mut restarts, start),
            "runs"
        );
        assert!(
            !restart_due(true, false, true, &mut restarts, start),
            "quit"
        );
        assert!(restarts.is_empty());
        for n in 0..RESTARTS as u64 {
            let at = start + Duration::from_secs(60 * n);
            assert!(restart_due(true, false, false, &mut restarts, at), "{n}");
        }
        let later = start + Duration::from_secs(300);
        assert!(
            !restart_due(true, false, false, &mut restarts, later),
            "enough"
        );
        let past = start + RESTART_SPAN + Duration::from_secs(1);
        assert!(
            restart_due(true, false, false, &mut restarts, past),
            "the first left the span"
        );
    }

    /// ADR 0066: a process is found by its name among the user's, a folder that is not a
    /// process left out.
    #[test]
    fn a_companion_runs_when_its_process_is_there() {
        let dir = std::env::temp_dir().join(format!("games-proc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("42")).unwrap();
        std::fs::create_dir_all(dir.join("self")).unwrap();
        std::fs::write(dir.join("42/comm"), "Discord\n").unwrap();
        std::fs::write(dir.join("self/comm"), "RSI Launcher.ex\n").unwrap();
        let uid = own_uid();
        assert!(runs(&dir, uid, &DISCORD_PROCESSES));
        assert!(!runs(&dir, uid, &["RSI Launcher.ex"]), "not a process");
        assert!(
            !runs(&dir, uid.wrapping_add(1), &DISCORD_PROCESSES),
            "another user's"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// ADR 0066: a launcher's row, only while it runs, under « Outils »; A brings it back.
    #[test]
    fn a_launcher_has_a_row_while_it_runs() {
        let mut quick = Quick {
            status: status(),
            ..Quick::default()
        };
        assert!(
            !quick
                .rows()
                .iter()
                .flatten()
                .any(|i| matches!(i, Item::Launcher(_)))
        );
        quick.status.launchers = vec![
            (COMPANIONS[0], Panel::Closed),
            (companion("ea").unwrap(), Panel::Shown),
        ];
        let rows = quick.rows();
        let at = rows
            .iter()
            .position(|r| r == &[Item::Launcher(RSI_LAUNCHER_KEY)])
            .unwrap();
        assert_eq!(rows[at - 1], [Item::Screenshot, Item::Discord]);
        assert_eq!(rows[at + 1], [Item::Launcher("ea")]);
        assert_eq!(rows[at + 2], [Item::Settings(None)]);
        assert_eq!(rows[at + 3], [Item::Desktop]);
        quick.focus_on(&Item::Launcher("ea"));
        assert_eq!(quick.select(), Ask::Launcher("ea"));
    }

    /// Lot G-12b: the icons of the notification area under the companions; A activates one, X
    /// (or A on an icon that is only a menu) reads its menu; a submenu is a level of its own,
    /// which B leaves for the level before, then for the first page.
    #[test]
    fn the_notification_area_s_icons_and_their_menus() {
        use crate::tray::{Entry, Item as TrayItem};
        let icon = |key: &str, name: &str, menu: bool, only: bool| TrayItem {
            key: key.to_owned(),
            name: name.to_owned(),
            icon: None,
            menu: menu.then(|| String::from("/MenuBar")),
            item_is_menu: only,
        };
        let mut quick = Quick {
            status: status(),
            ..Quick::default()
        };
        quick.status.launchers = vec![(COMPANIONS[0], Panel::Hidden)];
        quick.status.tray = vec![
            icon(":1.4/StatusNotifierItem", "Discord", true, false),
            icon(":1.9/StatusNotifierItem", "Wine", true, true),
        ];
        let rows = quick.rows();
        let at = rows.iter().position(|r| r == &[Item::Tray(0)]).unwrap();
        assert_eq!(rows[at - 1], [Item::Launcher(RSI_LAUNCHER_KEY)]);
        assert_eq!(rows[at + 1], [Item::Tray(1)]);
        quick.focus_on(&Item::Tray(0));
        assert_eq!(
            quick.select(),
            Ask::TrayActivate(String::from(":1.4/StatusNotifierItem"))
        );
        assert_eq!(quick.tray_menu_asked(), Ask::TrayMenu(0));
        quick.focus_on(&Item::Tray(1));
        assert_eq!(quick.select(), Ask::TrayMenu(1), "only a menu: A opens it");

        let entry = |id, label: &str, enabled, submenu| Entry {
            id,
            label: label.to_owned(),
            enabled,
            toggle: None,
            submenu,
        };
        let key = String::from(":1.4/StatusNotifierItem");
        let path = String::from("/MenuBar");
        quick.focus_on(&Item::Tray(0));
        quick.tray_menu_read(
            key.clone(),
            path.clone(),
            String::from("Discord"),
            vec![
                entry(1, "Couper le micro", true, false),
                entry(2, "Grisé", false, false),
                entry(3, "Plus", true, true),
            ],
        );
        assert_eq!(quick.page, Page::TrayMenu);
        assert_eq!(
            quick.rows(),
            vec![
                vec![Item::MenuEntry(0)],
                vec![Item::MenuEntry(1)],
                vec![Item::MenuEntry(2)]
            ]
        );
        assert_eq!(quick.select(), Ask::TrayClicked(1));
        quick.focus = Focus::at(1, 0);
        assert_eq!(quick.select(), Ask::Nothing, "greyed");
        quick.focus = Focus::at(2, 0);
        assert_eq!(quick.select(), Ask::TraySubmenu(3, String::from("Plus")));
        quick.tray_menu_read(
            key,
            path,
            String::from("Plus"),
            vec![entry(9, "Aide", true, false)],
        );
        assert_eq!(quick.rows(), vec![vec![Item::MenuEntry(0)]]);
        assert_eq!(quick.select(), Ask::TrayClicked(9));
        assert!(quick.back(), "back to the menu");
        assert_eq!(quick.rows().len(), 3);
        assert!(quick.back(), "back to the first page");
        assert_eq!((quick.page, quick.tray_menu.is_none()), (Page::Main, true));
        assert_eq!(
            quick.focused(),
            Some(Item::Tray(0)),
            "on the icon it opened from"
        );
        assert!(!quick.back());
    }

    /// Lot J-46: the game's strip only while one runs, the switches side by side, the group
    /// « Performances » as the machine has it, « Outils » without « Terminal », the way back to
    /// the desktop last.
    #[test]
    fn the_rows_follow_what_the_machine_has() {
        let mut quick = Quick {
            status: status(),
            game: true,
            counter: Some(false),
            ..Quick::default()
        };
        assert_eq!(
            quick.rows(),
            vec![
                vec![Item::Resume, Item::Quit],
                vec![Item::Volume],
                vec![Item::Brightness],
                vec![Item::Wifi, Item::Bluetooth],
                vec![Item::Fps],
                vec![Item::Power],
                vec![Item::Counter],
                vec![Item::Screenshot, Item::Discord],
                vec![Item::Settings(None)],
                vec![Item::Desktop],
            ]
        );
        assert_eq!(quick.focused(), Some(Item::Resume), "the game first");
        assert_eq!(quick.select(), Ask::Close, "« Revenir au jeu »");
        quick.game = false;
        assert_eq!(quick.rows().len(), 8, "no strip, no counter");
        assert_eq!(quick.rows().last().unwrap(), &[Item::Desktop]);
        quick.status.brightness = None;
        quick.status.power = None;
        quick.status.limiter = false;
        assert_eq!(
            quick.rows(),
            vec![
                vec![Item::Volume],
                vec![Item::Wifi, Item::Bluetooth],
                vec![Item::Screenshot, Item::Discord],
                vec![Item::Settings(None)],
                vec![Item::Desktop],
            ],
            "no brightness on a desktop, no daemon, no MangoHud"
        );
    }

    /// Issue #878: a window opened in the game mode can be brought back and closed from here.
    #[test]
    fn the_other_windows_are_shown_and_closed_from_their_group() {
        let dir = std::env::temp_dir().join(format!("games-windows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let places = Places {
            runtime: dir.clone(),
            home: dir.join("home"),
            state: dir.join("home/.local/state"),
            path: Vec::new(),
        };
        assert!(other_windows(&places).is_empty(), "no file, no window");
        std::fs::write(
            dir.join(WINDOWS_FILE),
            "4\tAide de Nébuleuse\nnot a line\n0\tZéro\n9\t \n12\tNavigateur\n",
        )
        .unwrap();
        let windows = other_windows(&places);
        assert_eq!(
            windows,
            vec![
                OtherWindow {
                    id: 4,
                    title: "Aide de Nébuleuse".into()
                },
                OtherWindow {
                    id: 12,
                    title: "Navigateur".into()
                },
            ]
        );

        let mut quick = Quick {
            status: Status {
                windows,
                ..status()
            },
            ..Quick::default()
        };
        let rows = quick.rows();
        assert_eq!(
            rows[rows.len() - 4..],
            [
                vec![Item::Window(0)],
                vec![Item::Window(1)],
                vec![Item::Settings(None)],
                vec![Item::Desktop]
            ],
            "after « Outils », before the last row"
        );
        quick.focus_on(&Item::Window(1));
        assert_eq!(quick.select(), Ask::ShowWindow(12));
        assert_eq!(quick.close_window(), Ask::CloseWindow(12));
        assert_eq!(quick.status.windows.len(), 1, "its row gone at once");
        assert_eq!(quick.focused(), Some(Item::Settings(None)));
        assert_eq!(
            quick.close_window(),
            Ask::Nothing,
            "X elsewhere does nothing"
        );

        ask_window(&places, 4, true).unwrap();
        let asked = std::fs::read_to_string(dir.join(WINDOW_REQUEST_FILE)).unwrap();
        assert_eq!(asked, "show 4\n");
        ask_window(&places, 4, false).unwrap();
        let asked = std::fs::read_to_string(dir.join(WINDOW_REQUEST_FILE)).unwrap();
        assert_eq!(asked, "close 4\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sideways_changes_the_values() {
        let mut quick = Quick {
            status: status(),
            game: true,
            counter: Some(false),
            ..Quick::default()
        };
        quick.moved(Direction::Down);
        assert_eq!(quick.moved(Direction::Right), Ask::Volume(45));
        assert_eq!(quick.moved(Direction::Down), Ask::Nothing);
        assert_eq!(quick.moved(Direction::Left), Ask::Brightness(65));
        // Down to the switches, along them, then to the frame limit.
        quick.moved(Direction::Down);
        assert_eq!(quick.focused(), Some(Item::Wifi));
        quick.moved(Direction::Right);
        assert_eq!(quick.focused(), Some(Item::Bluetooth));
        assert_eq!(quick.select(), Ask::Bluetooth(false));
        quick.moved(Direction::Down);
        assert_eq!(quick.focused(), Some(Item::Fps));
        assert_eq!(quick.moved(Direction::Right), Ask::Fps(30));
        quick.status.fps = 120;
        assert_eq!(quick.moved(Direction::Right), Ask::Fps(120));
        quick.moved(Direction::Down);
        assert_eq!(
            quick.moved(Direction::Right),
            Ask::Power(Profile::Performance)
        );
        quick.moved(Direction::Down);
        assert_eq!(quick.select(), Ask::Counter);
        quick.moved(Direction::Down);
        assert_eq!(quick.moved(Direction::Right), Ask::Nothing);
        assert_eq!(quick.focused(), Some(Item::Discord));
        assert_eq!(quick.select(), Ask::Discord);
        quick.moved(Direction::Down);
        assert_eq!(quick.select(), Ask::Settings(None));
        quick.moved(Direction::Down);
        assert_eq!(quick.select(), Ask::Desktop);
        quick.focus = Focus::at(0, 1);
        assert_eq!(quick.select(), Ask::HoldQuit, "never at a press");
    }

    /// « Limite d'images » and « Énergie » open their choices as a second page, on the one
    /// chosen; a choice made, B or not, the first page shows again on the same row.
    #[test]
    fn the_frame_limit_and_the_energy_have_their_pages() {
        let mut quick = Quick {
            status: Status {
                fps: 60,
                ..status()
            },
            ..Quick::default()
        };
        quick.focus_on(&Item::Fps);
        let row = quick.focus;
        assert_eq!(quick.select(), Ask::Nothing);
        assert_eq!(quick.page, Page::Fps);
        assert_eq!(quick.focused(), Some(Item::Rate(60)), "the one chosen");
        quick.moved(Direction::Down);
        assert_eq!(quick.select(), Ask::Fps(90));
        assert_eq!((quick.page, quick.focus), (Page::Main, row));
        quick.moved(Direction::Down);
        assert_eq!(quick.select(), Ask::Nothing);
        assert_eq!(quick.page, Page::Power);
        assert_eq!(quick.rows().len(), 3);
        assert_eq!(quick.focused(), Some(Item::Profile(Profile::Balanced)));
        assert!(quick.back());
        assert!(!quick.back(), "the first page already");
        assert_eq!(quick.focused(), Some(Item::Power));
    }

    /// Lot J-61: with two outputs or more, X on the volume opens them; A on one sends the sound
    /// there and comes back.
    #[test]
    fn the_sound_output_is_chosen_on_its_page() {
        use system_services::audio::Endpoint;
        let endpoint = |name: &str| Endpoint {
            name: name.into(),
            description: name.to_uppercase(),
        };
        let mut quick = Quick {
            status: status(),
            ..Quick::default()
        };
        quick.focus_on(&Item::Volume);
        assert!(
            !quick.outputs_offered(),
            "one output or none: nothing to choose"
        );
        quick.status.outputs = vec![endpoint("speakers"), endpoint("hdmi")];
        quick.status.output = Some("hdmi".into());
        assert!(quick.outputs_offered());
        assert_eq!(quick.outputs_asked(), Ask::Nothing);
        assert_eq!(quick.page, Page::Outputs);
        assert_eq!(
            quick.focused(),
            Some(Item::OutputChoice(1)),
            "on the one chosen"
        );
        quick.moved(Direction::Up);
        assert_eq!(quick.select(), Ask::Output("speakers".into()));
        assert_eq!(quick.page, Page::Main);
        assert_eq!(quick.focused(), Some(Item::Volume));
    }

    #[test]
    fn the_wifi_opens_its_networks_and_asks_a_password() {
        let mut quick = Quick {
            status: status(),
            ..Quick::default()
        };
        quick.focus_on(&Item::Wifi);
        assert_eq!(quick.select(), Ask::Nothing);
        assert_eq!(quick.page, Page::Networks);
        assert_eq!(
            quick.rows().len(),
            4,
            "the switch, two networks, « Plus de réglages »"
        );
        quick.moved(Direction::Down);
        assert_eq!(quick.select(), Ask::Nothing, "the one connected");
        quick.moved(Direction::Down);
        let Ask::Join(network, true) = quick.select() else {
            panic!("a password is asked");
        };
        assert_eq!(network.ssid, "Voisin");
        // Under the networks, the Wi-Fi's page of « Paramètres » (lot J-59).
        quick.moved(Direction::Down);
        assert_eq!(
            quick.select(),
            Ask::Settings(Some(crate::settings::Section::Wifi))
        );
        quick.focus = Focus::default();
        assert_eq!(
            quick.select(),
            Ask::Wifi(false),
            "its first row turns it off"
        );
        assert_eq!(quick.page, Page::Main);
        assert_eq!(quick.focused(), Some(Item::Wifi));
        quick.status.wifi.as_mut().unwrap().enabled = false;
        assert_eq!(quick.select(), Ask::Wifi(true));
    }

    #[test]
    fn the_frame_limit_file_and_discord_sockets() {
        let dir = std::env::temp_dir().join(format!("games-quick-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let places = Places {
            runtime: dir.clone(),
            home: dir.join("home"),
            state: dir.join("home/.local/state"),
            path: vec![bin.clone()],
        };
        assert!(
            limiter_variables(&places).is_empty(),
            "no MangoHud, nothing"
        );
        std::fs::write(bin.join("mangohud"), "").unwrap();
        let vars = limiter_variables(&places);
        assert_eq!(vars[0], ("MANGOHUD".into(), "1".into()));
        // #921: the file is under the home Steam's container shares, never under the runtime
        // folder it does not, and it holds `no_display` from the start.
        let file = PathBuf::from(&vars[1].1);
        assert!(file.starts_with(places.home.join(".local/state")));
        assert_ne!(file.parent(), Some(places.runtime.as_path()));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "no_display\nfps_limit=0\n"
        );
        assert_eq!(read_fps(&places.mangohud()), 0);
        write_fps(&places.mangohud(), 60).unwrap();
        assert_eq!(read_fps(&places.mangohud()), 60);
        assert_eq!(
            std::fs::read_to_string(places.mangohud()).unwrap(),
            "no_display\nfps_limit=60\n"
        );
        assert!(!read_shown(&places.mangohud()));
        // Lot Q-321: the same values leave the file as it is, never replaced under MangoHud's
        // watchers (its issue 2253).
        let inode = |p: &Path| std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(p).unwrap());
        let before = inode(&places.mangohud());
        write_fps(&places.mangohud(), 60).unwrap();
        write_mangohud(&places.mangohud(), 60, false).unwrap();
        assert_eq!(inode(&places.mangohud()), before, "rewritten for nothing");
        // A game's « Compteur de performances » (lot J-42): the overlay shown, the limit kept.
        write_mangohud(&places.mangohud(), 60, true).unwrap();
        write_fps(&places.mangohud(), 30).unwrap();
        assert_eq!(
            std::fs::read_to_string(places.mangohud()).unwrap(),
            "fps_limit=30\n"
        );
        assert!(read_shown(&places.mangohud()));
        assert_eq!(discord(&places), Discord::Absent);
        assert!(
            discord_command(&places, Discord::Absent).is_none(),
            "no flatpak"
        );
        std::fs::write(bin.join("flatpak"), "").unwrap();
        let (_, args) = discord_command(&places, Discord::Absent).unwrap();
        assert_eq!(args[0], "install");
        std::fs::create_dir_all(places.home.join(".var/app").join(DISCORD_FLATPAK)).unwrap();
        assert_eq!(discord(&places), Discord::Flatpak);
        let inside = dir.join("app").join(DISCORD_FLATPAK);
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("discord-ipc-0"), "").unwrap();
        assert_eq!(link_discord_sockets(&places), 1);
        assert_eq!(link_discord_sockets(&places), 0, "already there");
        assert!(dir.join("discord-ipc-0").is_symlink());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A `flatpak` as on a fresh system: Flathub is a remote of the system installation only,
    /// the user installation has none until `remote-add --user` adds it. Next to an `offline`
    /// file, Flathub cannot be reached.
    const FLATPAK: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$*" >> "$here/calls"
case "$1 $2" in
"remote-add --user")
    [ "$3" = --if-not-exists ] || [ ! -e "$here/user-flathub" ] || exit 1
    [ -e "$here/offline" ] && { printf 'Adding…\nerror: Unable to load summary from remote flathub: Could not resolve hostname\n\n' >&2; exit 1; }
    touch "$here/user-flathub"; exit 0 ;;
"install --user")
    [ -e "$here/user-flathub" ] || { echo 'error: Remote "flathub" not found in the user installation' >&2; exit 1; }
    printf 'Installing 1/1… ████████             40%%  1.2 MB/s\r' ; echo "Installing $5"; exit 0 ;;
esac
exit 2
"#;

    #[test]
    fn discord_installs_from_flathub_into_an_empty_user_installation() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("games-flathub-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let flatpak = bin.join("flatpak");
        std::fs::write(&flatpak, FLATPAK).unwrap();
        std::fs::set_permissions(&flatpak, std::fs::Permissions::from_mode(0o755)).unwrap();
        let places = Places {
            runtime: dir.clone(),
            home: dir.join("home"),
            state: dir.join("home/.local/state"),
            path: vec![bin.clone()],
        };
        let (program, args) = discord_command(&places, Discord::Absent).unwrap();
        assert_eq!(
            std::process::Command::new(&program)
                .args(&args)
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .code(),
            Some(1),
            "the install alone fails, as on the machine"
        );

        assert_eq!(install_discord(&program, &args), Ok(()));
        let calls = std::fs::read_to_string(bin.join("calls")).unwrap();
        assert!(
            calls.ends_with(&format!(
                "remote-add --user --if-not-exists flathub {FLATHUB_REPO}\n\
                 install --user --noninteractive flathub {DISCORD_FLATPAK}\n"
            )),
            "{calls}"
        );
        assert_eq!(install_discord(&program, &args), Ok(()), "once more");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_install_says_flatpaks_last_line() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("games-flathub-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let flatpak = dir.join("flatpak");
        std::fs::write(&flatpak, FLATPAK).unwrap();
        std::fs::write(dir.join("offline"), "").unwrap();
        std::fs::set_permissions(&flatpak, std::fs::Permissions::from_mode(0o755)).unwrap();
        let install = [
            "install",
            "--user",
            "--noninteractive",
            "flathub",
            DISCORD_FLATPAK,
        ]
        .map(String::from);
        assert_eq!(
            install_discord(&flatpak, &install),
            Err(
                "error: Unable to load summary from remote flathub: Could not resolve hostname"
                    .into()
            )
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(last_line(" \r\n"), None);
        let long = last_line(&"x".repeat(1000)).unwrap();
        assert_eq!(long.chars().count(), MAX_REASON + 1, "bounded, then …");
        assert_eq!(
            last_line("error: Unable to pull\nInstalling 1/1… 0%\r"),
            Some("error: Unable to pull".into()),
            "its error, though its progress follows on the same pipe"
        );
    }

    /// How far the install is, from what flatpak writes as it goes (lot J-49).
    #[test]
    fn the_install_says_how_far_it_is() {
        assert_eq!(
            progress_in("Installing 1/1… ████              40%  1.2 MB/s"),
            Some(40)
        );
        assert_eq!(
            progress_in("Installing 1/1…  10%\rInstalling 1/1…  57%\r"),
            Some(57)
        );
        assert_eq!(progress_in("Installing 1/1… 100%  done"), Some(100));
        assert_eq!(progress_in("Looking for matches…"), None);
        assert_eq!(progress_in("150%"), None);
    }

    /// Discord says the same in every place from what is read: installing first, then open
    /// (its window or its socket), then installed, absent, or impossible without flatpak.
    #[test]
    fn discord_has_one_state_everywhere() {
        use crate::onboarding::Presence;
        let state = |presence, panel, installing, flatpak| {
            discord_state(presence, panel, installing, flatpak)
        };
        assert_eq!(
            state(Presence::Absent, Panel::Closed, false, true),
            DiscordState::Absent
        );
        assert_eq!(
            state(Presence::Absent, Panel::Closed, false, false),
            DiscordState::NoFlatpak
        );
        assert!(matches!(
            state(Presence::Absent, Panel::Closed, true, true),
            DiscordState::Installing(_)
        ));
        assert!(matches!(
            state(Presence::Installing, Panel::Closed, false, true),
            DiscordState::Installing(_)
        ));
        assert_eq!(
            state(Presence::Installed, Panel::Closed, false, true),
            DiscordState::Installed
        );
        assert_eq!(
            state(Presence::Installed, Panel::Closed, false, false),
            DiscordState::Installed,
            "the program of the distribution needs no flatpak"
        );
        assert_eq!(
            state(Presence::Open, Panel::Closed, false, true),
            DiscordState::Open
        );
        assert_eq!(
            state(Presence::Installed, Panel::Hidden, false, true),
            DiscordState::Open,
            "hidden, it runs"
        );

        let dir = std::env::temp_dir().join(format!("games-discord-now-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let places = Places {
            runtime: dir.clone(),
            home: dir.join("home"),
            state: dir.join("home/.local/state"),
            path: vec![bin.clone()],
        };
        assert_eq!(discord_now(&places), DiscordState::NoFlatpak);
        std::fs::write(bin.join("flatpak"), "").unwrap();
        assert_eq!(discord_now(&places), DiscordState::Absent);
        std::fs::create_dir_all(dir.join("home/.var/app").join(DISCORD_FLATPAK)).unwrap();
        assert_eq!(discord_now(&places), DiscordState::Installed);
        let sockets = dir.join("app").join(DISCORD_FLATPAK);
        std::fs::create_dir_all(&sockets).unwrap();
        std::fs::write(sockets.join("discord-ipc-0"), "").unwrap();
        assert_eq!(discord_now(&places), DiscordState::Open);
        assert_eq!(
            discord_kill(&places).map(|(_, args)| args),
            Some(vec!["kill".to_owned(), DISCORD_FLATPAK.to_owned()])
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Lot Q-330: a game started from here gets an application's score, not the session's.
    #[test]
    fn a_game_gets_the_score_of_an_application() {
        assert_eq!(
            OOM_SCORE_ADJUST,
            mime_apps::launch::OOM_SCORE_ADJUST.to_string().as_bytes()
        );
        let mut command = std::process::Command::new("cat");
        command.arg("/proc/self/oom_score_adj");
        let output = as_application(&mut command).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "300");
    }
}
