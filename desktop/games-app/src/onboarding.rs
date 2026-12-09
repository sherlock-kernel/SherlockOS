//! The first start of the game mode (lots J-34 and J-50): three steps, « Tes comptes », « Ta
//! manette », « Trois boutons à connaître », each one skippable. It shows by itself once, at the
//! first start of the game mode's session; « Premiers pas », in « Menu », opens it again.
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
    /// Every service, each signed in through its own window.
    Accounts,
    /// The controller seen last, its buttons tried.
    Controller,
    /// A, B and the guide button: the last step, which ends on « Terminer ».
    Buttons,
}

impl Step {
    pub const ALL: [Self; 3] = [Self::Accounts, Self::Controller, Self::Buttons];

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

/// A game service of « Tes comptes ». The others come with their sources, not before: a
/// service shown without an action is a promise (issue #868).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Service {
    Steam,
    Discord,
}

impl Service {
    /// The services that work in this version.
    pub const NOW: [Self; 2] = [Self::Steam, Self::Discord];

    /// Its name, as its maker writes it: never translated, never its logo.
    pub fn name(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Discord => "Discord",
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
/// user may be signing in). An update of the client starts the wait again each time it moves
/// and once it ends; one that stays where it is this long is late too.
pub const OPENING: Duration = Duration::from_secs(60);
pub const SIGNING_IN: Duration = Duration::from_secs(300);
pub const UPDATE_STALLED: Duration = Duration::from_secs(300);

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
    /// What the frame says `waited` after the sign-in began, or the update last moved or ended.
    pub fn wait(&self, waited: Duration) -> Wait {
        let patience = match self.update {
            Some(update) if waited < UPDATE_STALLED => return Wait::Updating(update.percent()),
            Some(_) => UPDATE_STALLED,
            None if self.helper => SIGNING_IN,
            None => OPENING,
        };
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

/// What is kept between two starts: the onboarding shown, the card chosen in « Menu ». The
/// `library=` line of lot J-34 (« Où installer tes jeux ») is read past and no longer written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    pub done: bool,
    pub card: crate::offload::Card,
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
            Some(("card", value)) => {
                saved.card = crate::offload::Card::from_key(value.trim()).unwrap_or_default();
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
    let text = format!("done={}\ncard={}\n", u8::from(saved.done), saved.card.key());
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
    /// « Continuer », and « Terminer » on the last step.
    Next,
    /// « Plus tard »: the step skipped.
    Later,
    /// B: the step before; out of the onboarding from its first step, as skipped.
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
    /// The buttons pressed in « Ta manette », lit as they are tried.
    pub tried: Vec<Button>,
}

impl Onboarding {
    /// At the first start of the game mode, or opened again from « Menu ».
    pub fn first() -> Self {
        Self {
            step: Step::Accounts,
            tried: Vec::new(),
        }
    }

    pub fn choose(&mut self, choice: Choice) -> Outcome {
        let next = match choice {
            Choice::Next | Choice::Later => self.step.next(),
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
            Press::Search => Button::North,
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
            state: dir.join("home/.local/state"),
            path: vec![bin],
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("onboarding-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Lot J-50: three steps, no welcome, no « Où installer tes jeux », no « Prêt ».
    #[test]
    fn three_steps_each_skipped_or_gone_back_from() {
        let mut o = Onboarding::first();
        assert_eq!(o.step, Step::Accounts, "the accounts first");
        assert_eq!(o.choose(Choice::Later), Outcome::Stay, "a step skipped");
        assert_eq!(o.step, Step::Controller);
        assert_eq!(o.choose(Choice::Back), Outcome::Stay);
        assert_eq!(o.step, Step::Accounts);
        assert_eq!(o.choose(Choice::Back), Outcome::Leave, "nothing before");
        let mut o = Onboarding::first();
        for step in [Step::Controller, Step::Buttons] {
            assert_eq!(o.choose(Choice::Next), Outcome::Stay);
            assert_eq!(o.step, step);
        }
        assert_eq!(o.choose(Choice::Next), Outcome::Leave, "« Terminer »");
        assert_eq!(Step::ALL.len(), 3);
    }

    #[test]
    fn the_buttons_tried_are_lit_once_on_their_step() {
        let mut o = Onboarding::first();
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
            card: crate::offload::Card::Integrated,
        };
        store(&file, &saved).unwrap();
        assert_eq!(load(&file), saved, "the card chosen in « Menu » kept");
        assert!(!shows_by_itself(true, &load(&file)));
        // A file of lot J-34, with the library « Où installer tes jeux » chose.
        std::fs::write(&file, "done=1\nlibrary=/games\ncard=integrated\n").unwrap();
        assert_eq!(load(&file), saved, "the library line read past");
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
        assert_eq!(update.wait(OPENING), Wait::Updating(Some(25)));
        assert_eq!(
            update.wait(UPDATE_STALLED),
            Wait::Late,
            "an update that no longer moves"
        );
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
