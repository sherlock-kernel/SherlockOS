//! The first start of the game mode (lot J-34): a welcome, « Tes comptes », « Ta manette »,
//! « Où installer tes jeux », « Prêt », each one skippable. It shows by itself once, at the
//! first start of the game mode's session, and again from « Comptes et services » in the header.
//!
//! A service is always signed in through its own window: SherlockOS never asks for a password.
//! Steam's sign-in window shows over our frame while the compositor's mark is there; Discord's
//! window is an ordinary one. What is read here: Steam's `loginusers.vdf` (through the `games`
//! crate), whether Discord is installed and whether its socket is there.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sherlock_ui::games::Button;

use crate::pad::Press;
use crate::quick::{self, Places};

/// The steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    Welcome,
    Accounts,
    Controller,
    Library,
    Ready,
}

impl Step {
    pub const ALL: [Self; 5] = [
        Self::Welcome,
        Self::Accounts,
        Self::Controller,
        Self::Library,
        Self::Ready,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }

    pub fn previous(self) -> Option<Self> {
        self.index().checked_sub(1).map(|i| Self::ALL[i])
    }
}

/// A game service of « Tes comptes ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Service {
    Steam,
    Discord,
    Epic,
    Gog,
    BattleNet,
    Ea,
    Ubisoft,
    Minecraft,
}

impl Service {
    /// The services that work in this version.
    pub const NOW: [Self; 2] = [Self::Steam, Self::Discord];
    /// Those whose sources come with beta 4: shown « Bientôt », without an action.
    pub const SOON: [Self; 6] = [
        Self::Epic,
        Self::Gog,
        Self::BattleNet,
        Self::Ea,
        Self::Ubisoft,
        Self::Minecraft,
    ];

    /// Its name, as its maker writes it: never translated, never its logo.
    pub fn name(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Discord => "Discord",
            Self::Epic => "Epic Games",
            Self::Gog => "GOG",
            Self::BattleNet => "Battle.net",
            Self::Ea => "EA app",
            Self::Ubisoft => "Ubisoft Connect",
            Self::Minecraft => "Minecraft",
        }
    }
}

/// Where a service stands in the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// Not installed: « Installer ».
    Absent,
    /// Being installed from here.
    Installing,
    /// Installed, no account signed in (Steam).
    SignedOut,
    /// Installed; whether an account is signed in cannot be read (Discord keeps it in a store
    /// we do not open).
    Installed,
    /// Running: its socket is there (Discord).
    Open,
    /// An account signed in that signs in by itself (Steam).
    SignedIn,
}

impl Presence {
    /// Whether the service needs nothing more.
    pub fn fine(self) -> bool {
        matches!(self, Self::SignedIn | Self::Open)
    }
}

/// Steam: signed in when `loginusers.vdf` names the last account and it signs in by itself;
/// installed when its folder or its program is there.
pub fn steam(places: &Places) -> Presence {
    match games::steam::Steam::find(&places.home) {
        Some(steam) if steam.signed_in() => Presence::SignedIn,
        Some(_) => Presence::SignedOut,
        None if places.program("steam").is_some() => Presence::SignedOut,
        None => Presence::Absent,
    }
}

/// Discord: open when one of its sockets is there (native, or the Flatpak's), installed
/// otherwise. Its sign-in is never read: its store holds a token.
pub fn discord(places: &Places) -> Presence {
    if quick::discord(places) == quick::Discord::Absent {
        return Presence::Absent;
    }
    let open = (0..10).any(|n| {
        let name = format!("discord-ipc-{n}");
        places.runtime.join(&name).exists()
            || places
                .runtime
                .join("app")
                .join(quick::DISCORD_FLATPAK)
                .join(&name)
                .exists()
    });
    if open {
        Presence::Open
    } else {
        Presence::Installed
    }
}

/// What « Tes comptes » shows, read off the interface thread.
pub fn read(places: &Places) -> Vec<(Service, Presence)> {
    vec![
        (Service::Steam, steam(places)),
        (Service::Discord, discord(places)),
    ]
}

/// How long Steam's sign-in window is awaited before the frame says it is late (issue #876):
/// while no window of Steam can show (its web helper is not running), and while one can (the
/// user may be signing in). An update of the client starts the wait again once it ends.
pub const OPENING: Duration = Duration::from_secs(60);
pub const SIGNING_IN: Duration = Duration::from_secs(300);

/// What Steam does while its sign-in window is awaited, read off the interface thread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Opening {
    /// Its updater at work: on a first start, the whole client downloads before any window.
    pub update: Option<games::steam::update::Update>,
    /// Its web helper runs: its windows can show.
    pub helper: bool,
}

/// What the frame over Steam's sign-in says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// « La fenêtre de Steam s'ouvre… »
    Opening,
    /// Steam updates itself, how far once it says it.
    Updating(Option<u8>),
    /// Nothing came: « Réessayer » or « Plus tard ».
    Late,
}

impl Opening {
    /// What the frame says `waited` after the sign-in began or the update was last seen.
    pub fn wait(&self, waited: Duration) -> Wait {
        if let Some(update) = self.update {
            return Wait::Updating(update.percent());
        }
        let patience = if self.helper { SIGNING_IN } else { OPENING };
        if waited >= patience {
            Wait::Late
        } else {
            Wait::Opening
        }
    }
}

/// Steam's updater and web helper, read now.
pub fn opening(places: &Places) -> Opening {
    Opening {
        update: games::steam::update::updating(&places.home, SystemTime::now()),
        helper: games::steam::update::web_helper(Path::new("/proc")),
    }
}

/// What is kept between two starts: the onboarding shown, the library chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    pub done: bool,
    /// Where « Installer » goes first.
    pub library: Option<PathBuf>,
}

/// `$XDG_STATE_HOME/sherlockos/games-onboarding`, `~/.local/state` by default.
pub fn state_file(home: &Path) -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/state"))
        .join("sherlockos/games-onboarding")
}

/// Reads the state; a missing or unreadable file is a first start.
pub fn load(file: &Path) -> Saved {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut saved = Saved::default();
    for line in text.lines().take(16) {
        match line.split_once('=') {
            Some(("done", value)) => saved.done = value.trim() == "1",
            Some(("library", value)) if value.starts_with('/') => {
                saved.library = Some(PathBuf::from(value));
            }
            _ => {}
        }
    }
    saved
}

/// Writes the state: a temporary file renamed over the old one.
pub fn store(file: &Path, saved: &Saved) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = format!("done={}\n", u8::from(saved.done));
    if let Some(library) = &saved.library {
        text.push_str(&format!("library={}\n", library.display()));
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file)
}

/// Whether the onboarding shows by itself: in the game mode's session, never done before.
pub fn shows_by_itself(session: bool, saved: &Saved) -> bool {
    session && !saved.done
}

/// What the user chose on a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// « Commencer », « Continuer », « Aller à la bibliothèque ».
    Next,
    /// « Plus tard »: the step skipped; on the welcome, the whole onboarding.
    Later,
    /// B: the step before; out of the onboarding from its first step.
    Back,
}

/// Where the onboarding goes after a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    /// Done or skipped: the library.
    Leave,
}

/// The onboarding under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Onboarding {
    pub step: Step,
    /// Opened from « Comptes et services »: it starts at « Tes comptes ».
    pub again: bool,
    /// The buttons pressed in « Ta manette », lit as they are tried.
    pub tried: Vec<Button>,
    /// The library chosen, by its path.
    pub library: Option<PathBuf>,
}

impl Onboarding {
    /// At the first start of the game mode.
    pub fn first(library: Option<PathBuf>) -> Self {
        Self {
            step: Step::Welcome,
            again: false,
            tried: Vec::new(),
            library,
        }
    }

    /// From « Comptes et services ».
    pub fn again(library: Option<PathBuf>) -> Self {
        Self {
            step: Step::Accounts,
            again: true,
            ..Self::first(library)
        }
    }

    pub fn choose(&mut self, choice: Choice) -> Outcome {
        let first = if self.again {
            Step::Accounts
        } else {
            Step::Welcome
        };
        let next = match choice {
            Choice::Later if self.step == Step::Welcome => None,
            Choice::Next | Choice::Later => self.step.next(),
            Choice::Back if self.step == first => None,
            Choice::Back => self.step.previous(),
        };
        match next {
            Some(step) => {
                self.step = step;
                Outcome::Stay
            }
            None => Outcome::Leave,
        }
    }

    /// A press of the controller in « Ta manette »: its button lit. Whether it was its first
    /// press, which does nothing else (B tried does not leave the step).
    pub fn try_press(&mut self, press: Press) -> bool {
        let button = match press {
            Press::Select => Button::South,
            Press::Back => Button::East,
            Press::Options => Button::West,
            Press::Sherlock => Button::North,
            Press::Previous | Press::Next => Button::Shoulders,
            Press::Menu => Button::Start,
            _ => return false,
        };
        if self.step != Step::Controller || self.tried.contains(&button) {
            return false;
        }
        self.tried.push(button);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(dir: &Path) -> Places {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.join("run")).unwrap();
        Places {
            runtime: dir.join("run"),
            home: dir.join("home"),
            path: vec![bin],
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("onboarding-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_step_goes_on_back_or_out() {
        let mut o = Onboarding::first(None);
        assert_eq!(o.choose(Choice::Back), Outcome::Leave, "nothing before");
        assert_eq!(o.choose(Choice::Next), Outcome::Stay);
        assert_eq!(o.step, Step::Accounts);
        assert_eq!(o.choose(Choice::Later), Outcome::Stay, "a step skipped");
        assert_eq!(o.step, Step::Controller);
        assert_eq!(o.choose(Choice::Back), Outcome::Stay);
        assert_eq!(o.step, Step::Accounts);
        for step in [Step::Controller, Step::Library, Step::Ready] {
            o.choose(Choice::Next);
            assert_eq!(o.step, step);
        }
        assert_eq!(o.choose(Choice::Next), Outcome::Leave, "past « Prêt »");
        // « Plus tard » on the welcome skips everything.
        let mut o = Onboarding::first(None);
        assert_eq!(o.choose(Choice::Later), Outcome::Leave);
        // From « Comptes et services »: B on « Tes comptes » goes out.
        let mut o = Onboarding::again(None);
        assert_eq!(o.step, Step::Accounts);
        assert_eq!(o.choose(Choice::Back), Outcome::Leave);
    }

    #[test]
    fn the_buttons_tried_are_lit_once_on_their_step() {
        let mut o = Onboarding::first(None);
        assert!(!o.try_press(Press::Select));
        assert!(o.tried.is_empty(), "only in « Ta manette »");
        o.step = Step::Controller;
        let first: Vec<bool> = [Press::Select, Press::Select, Press::Next, Press::Previous]
            .into_iter()
            .map(|p| o.try_press(p))
            .collect();
        assert_eq!(first, [true, false, true, false], "then it acts as usual");
        assert!(!o.try_press(Press::Move(crate::focus::Direction::Up)));
        assert_eq!(o.tried, vec![Button::South, Button::Shoulders]);
    }

    #[test]
    fn shown_by_itself_once_in_the_session() {
        let dir = temp("state");
        let file = dir.join("state/sherlockos/games-onboarding");
        let first = load(&file);
        assert_eq!(first, Saved::default());
        assert!(shows_by_itself(true, &first));
        assert!(!shows_by_itself(false, &first), "not from a terminal");
        let saved = Saved {
            done: true,
            library: Some(PathBuf::from("/games")),
        };
        store(&file, &saved).unwrap();
        assert_eq!(load(&file), saved);
        assert!(!shows_by_itself(true, &load(&file)));
        std::fs::write(&file, "done=1\nlibrary=relative\nlibrary\n").unwrap();
        assert_eq!(load(&file).library, None, "a relative path is left out");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn steam_is_read_from_its_folder() {
        let dir = temp("steam");
        let places = places(&dir);
        assert_eq!(steam(&places), Presence::Absent);
        // The program installed, never started: no folder yet.
        std::fs::write(dir.join("bin/steam"), "").unwrap();
        assert_eq!(steam(&places), Presence::SignedOut);
        let root = places.home.join(".local/share/Steam");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        let users = |remember: &str| {
            format!(
                "\"users\"\n{{\n\t\"76561197960265738\"\n\t{{\n\t\t\"AccountName\"\t\t\"someone\"\n\t\t\"RememberPassword\"\t\t\"{remember}\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}}\n}}\n"
            )
        };
        assert_eq!(steam(&places), Presence::SignedOut);
        std::fs::write(root.join("config/loginusers.vdf"), users("0")).unwrap();
        assert_eq!(steam(&places), Presence::SignedOut, "asks again each time");
        std::fs::write(root.join("config/loginusers.vdf"), users("1")).unwrap();
        assert_eq!(steam(&places), Presence::SignedIn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn steam_signed_in_as_the_client_writes_it_now() {
        // `loginusers.vdf` as Steam 1.0.0.87 writes it at a sign-in with « remember me »:
        // no `MostRecent`, `AutoLogin` rather than `AllowAutoLogin` (issue #841).
        let dir = temp("steam-now");
        let places = places(&dir);
        let root = places.home.join(".local/share/Steam");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(
            root.join("config/loginusers.vdf"),
            "\"users\"\n{\n\t\"76561197960265738\"\n\t{\n\t\t\"AccountName\"\t\t\"someone\"\n\t\t\"PersonaName\"\t\t\"Watson\"\n\t\t\"RememberPassword\"\t\t\"1\"\n\t\t\"WantsOfflineMode\"\t\t\"0\"\n\t\t\"SkipOfflineModeWarning\"\t\t\"0\"\n\t\t\"AutoLogin\"\t\t\"1\"\n\t\t\"timestamp\"\t\t\"1796483604\"\n\t}\n}\n",
        )
        .unwrap();
        assert_eq!(steam(&places), Presence::SignedIn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_wait_for_steam_ends() {
        let quiet = Opening::default();
        assert_eq!(quiet.wait(Duration::ZERO), Wait::Opening);
        assert_eq!(quiet.wait(OPENING), Wait::Late, "no window, no update");
        let helper = Opening {
            helper: true,
            ..quiet
        };
        assert_eq!(helper.wait(OPENING), Wait::Opening, "maybe signing in");
        assert_eq!(helper.wait(SIGNING_IN), Wait::Late);
        let update = Opening {
            update: Some(games::steam::update::Update {
                progress: Some((250, 1000)),
            }),
            helper: false,
        };
        assert_eq!(update.wait(SIGNING_IN), Wait::Updating(Some(25)));
    }

    #[test]
    fn discord_is_open_when_its_socket_is_there() {
        let dir = temp("discord");
        let places = places(&dir);
        assert_eq!(discord(&places), Presence::Absent);
        std::fs::write(dir.join("bin/flatpak"), "").unwrap();
        assert_eq!(discord(&places), Presence::Absent, "Flatpak alone");
        std::fs::create_dir_all(places.home.join(".var/app").join(quick::DISCORD_FLATPAK)).unwrap();
        assert_eq!(discord(&places), Presence::Installed);
        let inside = places.runtime.join("app").join(quick::DISCORD_FLATPAK);
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("discord-ipc-0"), "").unwrap();
        assert_eq!(discord(&places), Presence::Open);
        assert!(discord(&places).fine());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
