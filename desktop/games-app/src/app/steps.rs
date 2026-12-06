//! The onboarding in the interface (lot J-34): its parts for the controller, its steps, the
//! services read again every second while it shows, and a service signed in through its own
//! window over our frame.

use std::time::Instant;

use iced::Task;

use super::{App, Message, Target, sign_in_mark};
use crate::focus::Focus;
use crate::notice::Failure;
use crate::onboarding::{self as onboard, Choice, Onboarding, Outcome, Presence, Service, Step};
use crate::pad::Press;
use crate::quick::Panel;

impl App {
    /// The parts of a step, in rows: the cards' actions, the controllers that vibrate, the
    /// libraries, then « Continuer » and « Plus tard ».
    pub(super) fn onboarding_targets(&self, onboarding: &Onboarding) -> Vec<Vec<Target>> {
        let mut rows: Vec<Vec<Target>> = match onboarding.step {
            Step::Welcome | Step::Ready => Vec::new(),
            Step::Accounts => Service::NOW
                .into_iter()
                .filter(|s| self.presence(*s).is_some_and(|p| actionable(*s, p)))
                .map(|s| vec![Target::Connect(s)])
                .collect(),
            Step::Controller => {
                let vibrating: Vec<Target> = self
                    .controllers
                    .iter()
                    .filter(|c| c.rumble)
                    .map(|c| Target::Rumble(c.device.clone()))
                    .collect();
                if vibrating.is_empty() {
                    Vec::new()
                } else {
                    vec![vibrating]
                }
            }
            Step::Library => (0..self.full.libraries.len())
                .map(|i| vec![Target::Place(i)])
                .collect(),
        };
        rows.push(match onboarding.step {
            Step::Ready => vec![Target::Onboard(Choice::Next)],
            _ => vec![
                Target::Onboard(Choice::Next),
                Target::Onboard(Choice::Later),
            ],
        });
        rows
    }

    /// The controller in the onboarding and under a service's own window: B goes back or
    /// cancels; the cross and A as everywhere.
    pub(super) fn onboarding_press(&mut self, press: Press) -> Task<Message> {
        match press {
            Press::Back | Press::Erase if self.connecting.is_some() => self.end_connect(true),
            Press::Back | Press::Erase => self.onboard(Choice::Back),
            Press::Move(direction) => {
                let moved = self.focus.moved(&self.rows(), direction);
                if moved != self.focus {
                    self.focus = moved;
                    self.motion.focus_moved();
                }
                Task::none()
            }
            Press::Select => match self.focused() {
                Some(target) => self.activate(target),
                None => Task::none(),
            },
            _ => Task::none(),
        }
    }

    /// A step's choice: the next step, the one before, or the library once done or skipped.
    /// « Continuer » on « Où installer tes jeux » keeps the library chosen.
    pub(super) fn onboard(&mut self, choice: Choice) -> Task<Message> {
        let Some(onboarding) = &mut self.onboarding else {
            return Task::none();
        };
        if choice == Choice::Next && onboarding.step == Step::Library {
            self.saved.library = onboarding.library.clone();
        }
        let outcome = onboarding.choose(choice);
        self.motion.screen_changed();
        if outcome == Outcome::Stay {
            self.focus = Focus::at(0, 0).clamp(&self.rows());
            return self.probe();
        }
        self.onboarding = None;
        self.saved.done = true;
        self.store_saved();
        self.focus = Focus::default().clamp(&self.rows());
        Task::batch([self.load(), self.focus_changed()])
    }

    /// What is kept between two starts, written: the onboarding done, the library and the
    /// card chosen.
    pub(super) fn store_saved(&self) {
        if let Some(file) = &self.state_file
            && let Err(error) = onboard::store(file, &self.saved)
        {
            tracing::warn!(%error, "the game mode's state is not written");
        }
    }

    /// The services read again, off the interface thread, while they are shown; Steam's
    /// updater and web helper while its sign-in window is awaited; the account menu's Steam
    /// name with them.
    pub(super) fn probe(&self) -> Task<Message> {
        if self.onboarding.is_none() && self.connecting.is_none() && self.account_menu.is_none() {
            return Task::none();
        }
        let Some(places) = self.quick_places.clone() else {
            return Task::none();
        };
        let opening = matches!(self.connecting, Some((Service::Steam, _))).then(|| {
            let places = places.clone();
            Task::perform(async move { onboard::opening(&places) }, Message::Opened)
        });
        let read = Task::perform(async move { onboard::read(&places) }, Message::Probed);
        let persona = self.account_menu.is_some().then(|| self.read_persona());
        Task::batch([Some(read), opening, persona].into_iter().flatten())
    }

    /// What Steam does under its sign-in: while it updates, the wait starts again.
    pub(super) fn opened(&mut self, opening: onboard::Opening) {
        if let Some((Service::Steam, since)) = &mut self.connecting {
            if opening.update.is_some() {
                *since = Instant::now();
            }
            self.opening = opening;
            self.focus = self.focus.clamp(&self.rows());
        }
    }

    /// What the frame over Steam's sign-in says now (issue #876).
    pub fn steam_wait(&self) -> Option<onboard::Wait> {
        match self.connecting {
            Some((Service::Steam, since)) => Some(
                self.opening
                    .wait(Instant::now().saturating_duration_since(since)),
            ),
            _ => None,
        }
    }

    /// « Réessayer » once Steam's sign-in is late: its client started again, the wait anew.
    pub(super) fn retry_connect(&mut self) -> Task<Message> {
        if !matches!(self.connecting, Some((Service::Steam, _))) {
            return Task::none();
        }
        self.connecting = None;
        self.connect(Service::Steam)
    }

    /// How a service stands, as read last.
    pub fn presence(&self, service: Service) -> Option<Presence> {
        self.accounts
            .iter()
            .find(|(s, _)| *s == service)
            .map(|(_, p)| *p)
    }

    /// The services read: Steam signed in under its own window ends the frame, with a fade and
    /// « Connecté »; its folder made by its first start brings its library.
    pub(super) fn probed(&mut self, accounts: Vec<(Service, Presence)>) -> Task<Message> {
        let installing: Vec<(Service, Presence)> = self
            .accounts
            .iter()
            .filter(|(_, p)| *p == Presence::Installing)
            .copied()
            .collect();
        self.accounts = accounts;
        for (service, presence) in installing {
            if let Some(slot) = self.accounts.iter_mut().find(|(s, _)| *s == service) {
                slot.1 = presence;
            }
        }
        let mut tasks = Vec::new();
        if let Some((Service::Steam, _)) = self.connecting
            && self.presence(Service::Steam) == Some(Presence::SignedIn)
        {
            self.connecting = None;
            self.connected = Some((Service::Steam, Instant::now()));
            sign_in_mark(false);
            self.motion.screen_changed();
            self.notice = Some(sherlock_ui::t!("games-connected", service = "Steam"));
            self.focus = Focus::at(0, 0).clamp(&self.rows());
            if self.sources.is_empty() {
                self.sources = super::discover(self.places.as_ref(), &self.offload);
            }
            tasks.push(self.load());
        }
        self.focus = self.focus.clamp(&self.rows());
        Task::batch(tasks)
    }

    /// « Se connecter », « Installer » or « Afficher » on a service's card. The service's own
    /// window signs in; SherlockOS never asks for a password.
    pub(super) fn connect(&mut self, service: Service) -> Task<Message> {
        let places = self.quick_places.clone();
        let program = |name: &str| places.as_ref().and_then(|p| p.program(name));
        let presence = self.presence(service).unwrap_or(Presence::SignedOut);
        match (service, presence) {
            (Service::Steam, Presence::Absent) => match program("control-room") {
                // Steam comes with the Gaming module, added in Control Room.
                Some(control_room) => super::run(
                    control_room,
                    vec!["--page".into(), "modules".into()],
                    Failure::Open("Control Room".into()),
                ),
                None => Task::none(),
            },
            (Service::Steam, Presence::SignedIn) => Task::none(),
            (Service::Steam, _) => {
                // The compositor shows Steam's windows that map while the mark is there.
                sign_in_mark(true);
                self.connecting = Some((Service::Steam, Instant::now()));
                self.opening = onboard::Opening::default();
                self.motion.screen_changed();
                self.focus = Focus::at(0, 0);
                let steam = self
                    .sources
                    .iter()
                    .any(|s| s.key() == games::source::steam::KEY);
                if !steam {
                    // Never started: its first start makes its folder, then signs in.
                    return match program("steam") {
                        Some(steam) => {
                            super::run(steam, vec!["-silent".into()], Failure::Open("Steam".into()))
                        }
                        None => Task::none(),
                    };
                }
                let sources = self.sources.clone();
                Task::perform(
                    async move {
                        for source in sources.iter() {
                            source.sign_in(true).map_err(|error| {
                                let failure = Failure::Launcher(source.name().to_owned());
                                crate::notice::failed(failure, &error)
                            })?;
                        }
                        Ok(())
                    },
                    |done: Result<(), Failure>| match done {
                        Ok(()) => Message::Left,
                        Err(failure) => Message::Done(Err(failure)),
                    },
                )
            }
            (Service::Discord, Presence::Installing) => Task::none(),
            (Service::Discord, _) => {
                let Some(places) = places else {
                    return Task::none();
                };
                let how = crate::quick::discord(&places);
                let Some((program, args)) = crate::quick::discord_command(&places, how) else {
                    self.notice = Some(sherlock_ui::games::text::NO_FLATPAK.get().to_owned());
                    return Task::none();
                };
                if how == crate::quick::Discord::Absent {
                    // From Flathub first, then opened as below.
                    self.accounts.retain(|(s, _)| *s != Service::Discord);
                    self.accounts.push((Service::Discord, Presence::Installing));
                    self.discord_install = Some(Instant::now());
                    return Task::perform(
                        async move { crate::quick::install_discord(&program, &args) },
                        |done| Message::Installed(Service::Discord, done),
                    );
                }
                self.connecting = Some((Service::Discord, Instant::now()));
                self.motion.screen_changed();
                self.focus = Focus::at(0, 0);
                // Hidden by us, Discord's window is still open for Discord: shown again.
                if self.discord_panel == Panel::Hidden {
                    return self.discord_panel_to(true);
                }
                super::run(program, args, Failure::Open("Discord".into()))
            }
        }
    }

    /// Out of a service's frame: « Terminé », or B. Steam cancelled is stopped, its window
    /// with it, while no account is signed in.
    pub(super) fn end_connect(&mut self, cancel: bool) -> Task<Message> {
        let Some((service, _)) = self.connecting.take() else {
            return Task::none();
        };
        // Signed in in Discord's window: it goes out of sight, Discord running (lot Q-220).
        let hide = if service == Service::Discord && self.discord_panel == Panel::Shown {
            self.discord_panel_to(false)
        } else {
            Task::none()
        };
        self.motion.screen_changed();
        self.focus = Focus::at(0, 0).clamp(&self.rows());
        if service != Service::Steam || !cancel {
            return Task::batch([hide, self.probe()]);
        }
        sign_in_mark(false);
        let sources = self.sources.clone();
        Task::batch([
            Task::perform(
                async move {
                    for source in sources.iter() {
                        if let Err(error) = source.sign_in(false) {
                            tracing::warn!(%error, "the sign-in is not closed");
                        }
                    }
                },
                |()| Message::Left,
            ),
            self.probe(),
        ])
    }

    /// How far « Connecté » still glows on a card, from 1 down to 0.
    pub fn glow(&self, service: Service) -> f32 {
        match self.connected {
            Some((s, at)) if s == service => {
                1.0 - crate::motion::progress(
                    at,
                    sherlock_ui::games::CONNECTED_GLOW,
                    self.motion.now,
                )
            }
            _ => 0.0,
        }
    }
}

/// Whether a card has a button: Steam signed in needs none.
pub fn actionable(service: Service, presence: Presence) -> bool {
    !(service == Service::Steam && presence == Presence::SignedIn)
}
