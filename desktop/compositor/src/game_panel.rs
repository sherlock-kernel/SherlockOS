//! Discord's window in the game mode (lot Q-220). The game mode has no bar and no dock: an
//! ordinary window opened there sat behind the full-screen Games interface, with no way back.
//! Discord's window (Wayland app id `com.discordapp.Discord` of its Flatpak, X11 class `discord`)
//! is the game mode's panel instead: above every window, a game's included, centred over
//! `DISCORD_PANEL` of the screen, with the keyboard when it shows.
//!
//! Discord is one of the game mode's companions (ADR 0066, lot G-12), with the RSI Launcher: a
//! close request or a minimize on a companion's window hides it instead, the application running
//! on, since the mode has no dock nor tray to bring it back. The Games interface hides one and
//! shows it again by writing `show <companion>` or `hide <companion>` in
//! `$XDG_RUNTIME_DIR/sherlockos-companion-request`, read twice a second with the other requests
//! of the game mode (`mode_switch.rs`). Hidden, a window is out of the space: it draws nothing and
//! takes no input, but its application runs on, a call with it. The compositor writes where each
//! companion stands in `$XDG_RUNTIME_DIR/sherlockos-companions`, a line each while it has a
//! window: `discord shown`, `rsi-launcher hidden`, `ea shown`. The Windows launchers on Proton
//! (the EA app, lot G-16) are companions as the RSI Launcher is, by the classes Wine gives
//! their programs' windows.

use std::io::Read as _;
use std::path::Path;

use sherlock_ui::games::DISCORD_PANEL;
use smithay::{
    desktop::{Window, space::RenderZindex},
    utils::{IsAlive as _, Logical, Point, Rectangle, Size},
};

use crate::State;

/// The file the Games interface writes to show or hide a companion.
pub const REQUEST_FILE: &str = "sherlockos-companion-request";
/// The file the compositor writes: where each companion stands.
pub const STATE_FILE: &str = "sherlockos-companions";

/// Discord's names: its Flatpak's app id, and the class of its X11 window.
const NAMES: [&str; 2] = ["com.discordapp.Discord", "discord"];

/// The longest request read, in bytes.
const MAX_REQUEST: u64 = 64;

/// An application of the game mode that closing never loses (ADR 0066).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Companion {
    /// Its window is the mode's panel.
    Discord,
    /// Star Citizen's launcher (lot G-08), an ordinary window over the Games interface.
    RsiLauncher,
    /// The EA app on Proton (lot G-16), the same.
    EaApp,
    /// Ubisoft Connect on Proton (lot G-17), the same.
    UbisoftConnect,
    /// Battle.net on Proton (lot G-18), the same.
    BattleNet,
    /// The Rockstar Games Launcher on Proton (lot G-19), the same; its program's name,
    /// `Launcher.exe`, is any launcher's: its windows are its own only with its mark.
    Rockstar,
}

/// The Rockstar Games Launcher's programs, as Wine names their X11 windows
/// (`games::source::wine::rockstar`).
const ROCKSTAR: [&str; 5] = [
    "launcher.exe",
    "launcherpatcher.exe",
    "rockstarservice.exe",
    "socialclubhelper.exe",
    "rockstarerrorhandler.exe",
];

/// Battle.net's programs with windows, as Wine names their X11 windows
/// (`games::source::wine::battlenet`).
const BATTLE_NET: [&str; 5] = [
    "battle.net launcher.exe",
    "battle.net.exe",
    "battle.net helper.exe",
    "blizzarderror.exe",
    "blizzardbrowser.exe",
];

/// Ubisoft Connect's programs, as Wine names their X11 windows
/// (`games::source::wine::ubisoft`).
const UBISOFT_CONNECT: [&str; 7] = [
    "ubisoftconnect.exe",
    "upc.exe",
    "uplaywebcore.exe",
    "ubisoftgamelauncher.exe",
    "ubisoftgamelauncher64.exe",
    "uplayservice.exe",
    "uplaycrashreporter.exe",
];

/// The EA app's programs, as Wine names their X11 windows (`games::source::wine::ea`).
const EA_APP: [&str; 8] = [
    "ealauncher.exe",
    "eadesktop.exe",
    "eabackgroundservice.exe",
    "ealocalhostsvc.exe",
    "eaconnect_microsoft.exe",
    "qtwebengineprocess.exe",
    "link2ea.exe",
    "igoproxy64.exe",
];

impl Companion {
    pub const ALL: [Self; 6] = [
        Self::Discord,
        Self::RsiLauncher,
        Self::EaApp,
        Self::UbisoftConnect,
        Self::BattleNet,
        Self::Rockstar,
    ];

    /// Its word in the request and state files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Discord => "discord",
            Self::RsiLauncher => "rsi-launcher",
            Self::EaApp => "ea",
            Self::UbisoftConnect => "ubisoft",
            Self::BattleNet => "battlenet",
            Self::Rockstar => "rockstar",
        }
    }

    fn names(self) -> &'static [&'static str] {
        match self {
            Self::Discord => &NAMES,
            Self::RsiLauncher => &[crate::game_front::RSI_LAUNCHER],
            Self::EaApp => &EA_APP,
            Self::UbisoftConnect => &UBISOFT_CONNECT,
            Self::BattleNet => &BATTLE_NET,
            Self::Rockstar => &ROCKSTAR,
        }
    }

    /// Whether its windows are known by their names only with the mark its helper gives its
    /// programs, `SHERLOCKOS_LAUNCHER=<key>`: names other programs have too.
    fn needs_mark(self) -> bool {
        self == Self::Rockstar
    }

    /// The companion whose window has `names`, an app id, or an X11 class and instance; one
    /// known only with its mark (`needs_mark`) never.
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str> + Clone) -> Option<Self> {
        Self::marked(names, None)
    }

    /// The companion whose window has `names` and whose process carries the launcher's mark
    /// `mark` (`SHERLOCKOS_LAUNCHER`, lot G-16), if any.
    pub fn marked<'a>(
        names: impl IntoIterator<Item = &'a str> + Clone,
        mark: Option<&str>,
    ) -> Option<Self> {
        Self::ALL.into_iter().find(|companion| {
            (!companion.needs_mark() || mark == Some(companion.key()))
                && names.clone().into_iter().any(|name| {
                    companion
                        .names()
                        .iter()
                        .any(|own| name.eq_ignore_ascii_case(own))
                })
        })
    }
}

/// Whether `names`, an app id, or an X11 class and instance, are Discord's.
pub fn is_discord<'a>(names: impl IntoIterator<Item = &'a str>) -> bool {
    let names: Vec<&str> = names.into_iter().collect();
    Companion::of(names) == Some(Companion::Discord)
}

/// Whether a close request or a minimize on a window of `companion` hides it instead: a
/// companion's, in the game mode only.
pub fn hides_instead(game_mode: bool, companion: Option<Companion>) -> bool {
    game_mode && companion.is_some()
}

/// Whether a window with these names is the panel: Discord's, in the game mode only.
pub fn is_panel<'a>(game_mode: bool, names: impl IntoIterator<Item = &'a str>) -> bool {
    game_mode && is_discord(names)
}

/// Where the panel goes on `screen`, its decoration included: centred, at its share.
pub fn place(screen: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    let share =
        |side: i32, share: f32| ((side as f32 * share).round() as i32).clamp(1, side.max(1));
    let size = Size::from((
        share(screen.size.w, DISCORD_PANEL.0),
        share(screen.size.h, DISCORD_PANEL.1),
    ));
    Rectangle::new(crate::layout::centered(screen, size), size)
}

/// Where the panel stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stand {
    /// Discord has no window.
    Closed,
    Shown,
    /// Out of the space, Discord running.
    Hidden,
}

impl Stand {
    /// From the count of Discord's windows in the space and out of it.
    pub fn of(shown: usize, hidden: usize) -> Self {
        match (shown, hidden) {
            (1.., _) => Self::Shown,
            (0, 1..) => Self::Hidden,
            _ => Self::Closed,
        }
    }

    /// The word of the state file; none while closed.
    pub fn word(self) -> Option<&'static str> {
        match self {
            Self::Closed => None,
            Self::Shown => Some("shown"),
            Self::Hidden => Some("hidden"),
        }
    }
}

/// What the Games interface asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Show,
    Hide,
}

impl Request {
    /// `show discord`, `hide rsi-launcher`: what to do, and to which companion.
    pub fn parse(text: &str) -> Option<(Self, Companion)> {
        let mut words = text.split_ascii_whitespace();
        let request = match words.next()? {
            "show" => Self::Show,
            "hide" => Self::Hide,
            _ => return None,
        };
        let key = words.next()?;
        let companion = Companion::ALL.into_iter().find(|c| c.key() == key)?;
        words.next().is_none().then_some((request, companion))
    }
}

/// The windows the compositor hid, each with its place, and what the state file says.
#[derive(Debug, Default)]
pub struct Panel {
    hidden: Vec<(Window, Point<i32, Logical>)>,
    published: Option<String>,
}

/// The state file's text: a line per companion with windows.
pub fn state_text(stands: &[(Companion, Stand)]) -> String {
    stands
        .iter()
        .filter_map(|(companion, stand)| {
            stand
                .word()
                .map(|word| format!("{} {word}\n", companion.key()))
        })
        .collect()
}

/// The names a window is known by: its app id, or its X11 class and instance.
fn names(window: &Window) -> [String; 2] {
    match window.x11_surface() {
        Some(surface) => [surface.class(), surface.instance()],
        None => [crate::shell::app_id(window), String::new()],
    }
}

/// The companion `window` belongs to, whatever the mode: by its names, and its process's
/// launcher mark for the companions that need it.
pub(crate) fn companion_of(window: &Window) -> Option<Companion> {
    let names = names(window);
    let names = names.iter().map(String::as_str);
    Companion::of(names.clone()).or_else(|| {
        let mark = crate::game_front::launcher_mark(window)?;
        Companion::marked(names, Some(&mark))
    })
}

impl State {
    /// A window mapping: Discord's in the game mode goes above the others, and its main window
    /// is asked for the panel's size. Its content's place, when it is the panel.
    pub(crate) fn adopt_panel(&mut self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let names = names(window);
        if !is_panel(
            crate::mode_switch::in_game_mode(),
            names.iter().map(String::as_str),
        ) {
            return None;
        }
        window.override_z_index(RenderZindex::Top as u8);
        let child = match (window.toplevel(), window.x11_surface()) {
            (Some(toplevel), _) => toplevel.parent().is_some(),
            (_, Some(surface)) => surface.is_transient_for().is_some(),
            _ => false,
        };
        if child {
            return None;
        }
        let content = self.panel_content(window)?;
        tracing::info!(?content, "Discord's window is the game mode's panel");
        self.request_size(window, Some(content.size));
        Some(content)
    }

    /// The place of `window`'s content as the panel, on the game mode's screen, the main one
    /// (`placement_output`, lot G-04).
    fn panel_content(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let output = self.placement_output()?;
        let rect = place(self.space.output_geometry(&output)?);
        let inset = crate::decorations::inset(window);
        Some(Rectangle::new(
            rect.loc + Point::from((0, inset)),
            Size::from((rect.size.w, (rect.size.h - inset).max(1))),
        ))
    }

    /// A companion's windows in the space, the minimized ones included.
    fn companion_windows(&self, companion: Companion) -> Vec<Window> {
        self.space
            .elements()
            .filter(|w| !crate::is_override_redirect(w) && companion_of(w) == Some(companion))
            .cloned()
            .collect()
    }

    /// Where Discord's panel stands now.
    pub fn panel_stand(&self) -> Stand {
        self.companion_stand(Companion::Discord)
    }

    /// Where a companion stands now: a minimized window counts as hidden.
    pub fn companion_stand(&self, companion: Companion) -> Stand {
        let (minimized, shown): (Vec<_>, Vec<_>) = self
            .companion_windows(companion)
            .into_iter()
            .partition(|w| self.is_minimized(w));
        let hidden = self
            .game_panel
            .hidden
            .iter()
            .filter(|(w, _)| w.alive() && companion_of(w) == Some(companion))
            .count();
        Stand::of(shown.len(), hidden + minimized.len())
    }

    /// Hides Discord's windows, Discord running on, or shows them again at the panel's place
    /// with the keyboard.
    pub fn panel_request(&mut self, request: Request) {
        self.companion_request(Companion::Discord, request);
    }

    /// In the game mode, a close request or a minimize on a companion's window hides its
    /// windows instead (ADR 0066): `true` when it did.
    pub(crate) fn hid_instead(&mut self, window: &Window) -> bool {
        let companion = companion_of(window);
        let Some(companion) =
            companion.filter(|_| hides_instead(crate::mode_switch::in_game_mode(), companion))
        else {
            return false;
        };
        tracing::info!(
            companion = companion.key(),
            "a companion hidden, not closed"
        );
        self.companion_request(companion, Request::Hide);
        true
    }

    /// Hides a companion's windows, the application running on, or shows them again with the
    /// keyboard: Discord at the panel's place, the others where they were; a minimized one
    /// comes back too.
    pub fn companion_request(&mut self, companion: Companion, request: Request) {
        match request {
            Request::Hide => {
                let focused = self.focused_window();
                let shown: Vec<_> = self
                    .companion_windows(companion)
                    .into_iter()
                    .filter(|w| !self.is_minimized(w))
                    .collect();
                let had_keyboard = shown.iter().any(|w| Some(w) == focused.as_ref());
                for window in shown {
                    let loc = self.space.element_location(&window).unwrap_or_default();
                    self.space.unmap_elem(&window);
                    self.game_panel.hidden.push((window, loc));
                }
                if had_keyboard {
                    self.focus(self.top_window());
                }
            }
            Request::Show => {
                let (hidden, kept) = std::mem::take(&mut self.game_panel.hidden)
                    .into_iter()
                    .partition(|(w, _)| companion_of(w) == Some(companion));
                self.game_panel.hidden = kept;
                for (window, was) in hidden.into_iter().filter(|(w, _)| w.alive()) {
                    let loc = if companion == Companion::Discord {
                        window.override_z_index(RenderZindex::Top as u8);
                        match self.panel_content(&window) {
                            Some(content) => {
                                self.request_size(&window, Some(content.size));
                                if let Some(toplevel) = window.toplevel() {
                                    toplevel.send_pending_configure();
                                }
                                content.loc
                            }
                            None => Point::default(),
                        }
                    } else {
                        was
                    };
                    self.move_window(&window, loc, true);
                    self.focus(Some(window));
                }
                // Shown already, or minimized: raised, with the keyboard.
                if let Some(window) = self.companion_windows(companion).pop() {
                    self.activate(&window);
                }
            }
        }
        self.queue_redraw();
    }

    /// Reads the Games interface's request in `runtime`, then writes where the panel stands
    /// when it changed.
    pub fn game_panel_tick(&mut self, runtime: &Path) {
        let file = runtime.join(REQUEST_FILE);
        if let Ok(opened) = std::fs::File::open(&file) {
            let mut text = String::new();
            let read = opened.take(MAX_REQUEST).read_to_string(&mut text);
            let _ = std::fs::remove_file(&file);
            match read.ok().and_then(|_| Request::parse(&text)) {
                Some((request, companion)) => self.companion_request(companion, request),
                None => tracing::warn!("a request for a companion that says nothing"),
            }
        }
        self.game_panel.hidden.retain(|(w, _)| w.alive());
        let stands: Vec<_> = Companion::ALL
            .into_iter()
            .map(|c| (c, self.companion_stand(c)))
            .collect();
        let text = state_text(&stands);
        if self.game_panel.published.as_ref() == Some(&text) {
            return;
        }
        match publish(&runtime.join(STATE_FILE), &text) {
            Ok(()) => self.game_panel.published = Some(text),
            Err(err) => tracing::warn!("writing where the companions stand: {err}"),
        }
    }
}

/// Writes `text` in `file`, whole or not at all; no file when it is empty.
fn publish(file: &Path, text: &str) -> std::io::Result<()> {
    if text.is_empty() {
        return match std::fs::remove_file(file) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_discord_in_the_game_mode_is_the_panel() {
        assert!(is_panel(true, ["com.discordapp.Discord"]));
        assert!(is_panel(true, ["discord", "discord"]), "its X11 window");
        assert!(is_panel(true, ["Other", "Discord"]));
        assert!(!is_panel(false, ["com.discordapp.Discord"]), "the desktop");
        assert!(!is_panel(true, ["sherlockos-games"]));
        assert!(!is_panel(true, ["steam_app_70"]));
        assert!(!is_panel(true, ["com.discordapp.DiscordCanary"]));
        assert!(!is_panel(true, []));
    }

    #[test]
    fn the_panel_is_centred_at_its_share() {
        let screen = Rectangle::new((0, 0).into(), (1920, 1080).into());
        let rect = place(screen);
        assert_eq!(rect.size, Size::from((1382, 864)));
        assert_eq!(rect.loc, Point::from((269, 108)));
        // The band under it, where the Games interface's hint is, as large as the one above.
        assert_eq!(
            screen.size.h - (rect.loc.y + rect.size.h),
            rect.loc.y,
            "centred"
        );
        let laptop = Rectangle::new((1920, 0).into(), (1366, 768).into());
        let rect = place(laptop);
        assert!(laptop.contains_rect(rect));
        assert_eq!(rect.size, Size::from((984, 614)));
    }

    #[test]
    fn the_stand_follows_the_windows_and_its_file() {
        assert_eq!(Stand::of(0, 0), Stand::Closed);
        assert_eq!(Stand::of(1, 0), Stand::Shown);
        assert_eq!(
            Stand::of(1, 2),
            Stand::Shown,
            "a new window over hidden ones"
        );
        assert_eq!(Stand::of(0, 1), Stand::Hidden);
        assert_eq!(
            Request::parse("hide discord\n"),
            Some((Request::Hide, Companion::Discord))
        );
        assert_eq!(
            Request::parse("show rsi-launcher"),
            Some((Request::Show, Companion::RsiLauncher))
        );
        for bad in [
            "show",
            "close discord",
            "show steam",
            "show discord now",
            "",
        ] {
            assert_eq!(Request::parse(bad), None, "{bad}");
        }

        let text = state_text(&[
            (Companion::Discord, Stand::Shown),
            (Companion::RsiLauncher, Stand::Closed),
        ]);
        assert_eq!(text, "discord shown\n");
        let both = state_text(&[
            (Companion::Discord, Stand::Hidden),
            (Companion::RsiLauncher, Stand::Hidden),
        ]);
        assert_eq!(both, "discord hidden\nrsi-launcher hidden\n");

        let dir = std::env::temp_dir().join(format!("game-panel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(STATE_FILE);
        publish(&file, &text).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "discord shown\n");
        publish(&file, &both).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), both);
        publish(&file, "").unwrap();
        assert!(!file.exists(), "no companion has a window");
        publish(&file, "").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn closing_a_companion_in_the_game_mode_hides_it() {
        assert!(hides_instead(
            true,
            Companion::of(["com.discordapp.Discord"])
        ));
        assert!(hides_instead(true, Companion::of(["discord", "discord"])));
        assert!(hides_instead(
            true,
            Companion::of(["rsi launcher.exe", "RSI Launcher.exe"])
        ));
        assert!(
            !hides_instead(false, Companion::of(["rsi launcher.exe"])),
            "the desktop"
        );
        assert!(
            !hides_instead(false, Companion::of(["com.discordapp.Discord"])),
            "the desktop"
        );
        assert!(
            !hides_instead(true, Companion::of(["starcitizen.exe"])),
            "the game closes"
        );
        assert!(
            !hides_instead(true, Companion::of(["steam"])),
            "Steam keeps its rules"
        );
        assert!(!hides_instead(true, Companion::of(["sherlockos-games"])));
        assert_eq!(
            Companion::of(["Rsi Launcher.exe", ""]),
            Some(Companion::RsiLauncher)
        );
        assert_eq!(
            Companion::of(["eadesktop.exe", "EADesktop.exe"]),
            Some(Companion::EaApp)
        );
        assert_eq!(
            Companion::of(["upc.exe", "upc.exe"]),
            Some(Companion::UbisoftConnect)
        );
        assert_eq!(
            Companion::of(["battle.net.exe", "Battle.net.exe"]),
            Some(Companion::BattleNet)
        );
        assert_eq!(
            Companion::of(["launcher.exe", "Launcher.exe"]),
            None,
            "any launcher's name"
        );
        assert_eq!(
            Companion::marked(["launcher.exe", "Launcher.exe"], Some("rockstar")),
            Some(Companion::Rockstar)
        );
        assert_eq!(
            Companion::marked(["launcher.exe", "Launcher.exe"], Some("ea")),
            None
        );
        assert_eq!(
            Companion::marked(["upc.exe"], Some("rockstar")),
            Some(Companion::UbisoftConnect),
            "by its names alone"
        );
        assert_eq!(
            Request::parse("show ea"),
            Some((Request::Show, Companion::EaApp))
        );
    }
}
