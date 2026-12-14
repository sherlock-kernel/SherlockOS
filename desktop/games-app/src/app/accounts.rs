//! The « Menu » panel (lot J-36), built on the account menu of issue #868: ≡, F10 or the
//! header's round button. The Steam account, then the group « Mode jeu » (« Manettes »,
//! « Carte graphique » with two cards, « Discord », « Ouvrir Steam », « Premiers pas », « Ajouter un
//! jeu »), then « Ordinateur »
//! (« Revenir au bureau »). The account and the card open a second page inside the panel; B goes
//! back one page, then closes it. SherlockOS never changes a launcher's account itself: Steam has
//! no address that switches or signs out an account, so its own window is shown for both.

use iced::Task;
use sherlock_ui::games::text as t;
use sherlock_ui::i18n::Tr;
use system_services::machine::Machine;

use super::{App, Message, Target};
use crate::focus::Focus;
use crate::notice::Failure;
use crate::offload::Card;
use crate::onboarding::{Presence, Service};
use crate::pad::Press;
use crate::quick::DiscordState;

/// What a row of the menu does when chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Signed in: the page « Compte Steam »; otherwise Steam's sign-in, or its install.
    Account,
    /// « Manettes »: the controllers' page.
    Controllers,
    /// « Carte graphique »: its page, with two cards only.
    Card,
    /// Discord opened, shown, hidden or installed.
    Discord,
    /// « Ouvrir Steam »: Steam's own interface in our frame (ADR 0062).
    Steam,
    /// « Premiers pas »: the first start's three steps again (lot J-50).
    FirstSteps,
    /// « Ajouter un jeu »: its page (lot G-10), and the rows of that page.
    AddGame,
    AddProgram,
    AddName,
    AddCover,
    AddConfirm,
    /// « Paramètres » of the game mode (lot J-59): Wi-Fi, sound, power, the system.
    Settings,
    /// « Revenir au bureau ».
    Desktop,
    /// « Mettre en veille »: at once, through the lock (lot J-53).
    Sleep,
    /// « Éteindre »: held, never pressed (lot J-53).
    PowerOff,
    /// « Changer de compte » and « Se déconnecter »: both in Steam's own window.
    SwitchAccount,
    SignOut,
    /// A card chosen on the page « Carte graphique ».
    Choose(Card),
}

/// The page of the panel shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Main,
    Account,
    Card,
    /// « Ajouter un jeu » (lot G-10).
    Add,
}

/// A row of the panel, from top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// A group's title.
    Group(Tr),
    /// A part to choose; `false` while it can do nothing (Discord installing).
    Item(Action, bool),
    /// A sentence under the rows.
    Help(Tr),
}

/// The menu while it shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Menu {
    /// The name the Steam account shows to its friends, as read last.
    pub persona: Option<String>,
    /// Where the focus was when ≡ opened it: given back when it closes (lot J-35).
    pub back_to: Option<Focus>,
    pub page: Page,
    /// What « Ajouter un jeu » holds.
    pub draft: super::add::Draft,
    /// What logind said of sleep and power off: `None` while unread (shown), `Some(false)` for
    /// « na » or « no » (hidden: a row that would do nothing is not shown, lot J-53).
    pub sleep: Option<bool>,
    pub power_off: Option<bool>,
}

/// The longest persona name kept: Steam allows 32 characters.
const PERSONA_MAX: usize = 64;

/// The persona name of the account Steam signed in with last, from its `loginusers.vdf`.
pub fn persona(home: &std::path::Path) -> Option<String> {
    let account = games::steam::Steam::find(home)?.account()?;
    let name: String = account
        .persona
        .chars()
        .filter(|c| !c.is_control())
        .take(PERSONA_MAX)
        .collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

impl App {
    /// The menu opened on its first page, its first row focused, the services read again.
    pub(super) fn open_accounts(&mut self) -> Task<Message> {
        self.account_menu = Some(Menu::default());
        self.focus = Focus::at(0, 0).clamp(&self.rows());
        self.motion.panel_opened();
        Task::batch([self.probe(), self.read_offered()])
    }

    /// Whether logind lets the machine sleep and power off, read off the interface thread.
    fn read_offered(&self) -> Task<Message> {
        Task::perform(
            async {
                let Ok(bus) = system_services::bus::system().await else {
                    return (None, None);
                };
                let ask = |machine| {
                    let bus = bus.clone();
                    async move { system_services::machine::offered(&bus, machine).await.ok() }
                };
                (ask(Machine::Sleep).await, ask(Machine::PowerOff).await)
            },
            |(sleep, power_off)| Message::Offered(sleep, power_off),
        )
    }

    /// The menu closed, the focus back where ≡ was pressed, or on the round button.
    pub(super) fn close_accounts(&mut self) -> Task<Message> {
        if let Some(focus) = self.account_menu.take().and_then(|m| m.back_to) {
            self.focus = focus.clamp(&self.rows());
            self.motion.focus_moved();
            return Task::none();
        }
        let icon = self.targets().iter().enumerate().find_map(|(r, row)| {
            row.iter()
                .position(|t| *t == Target::Accounts)
                .map(|c| (r, c))
        });
        if let Some((row, column)) = icon {
            self.focus = Focus::at(row, column);
        }
        self.motion.focus_moved();
        Task::none()
    }

    /// The rows of the page shown.
    pub fn menu_lines(&self) -> Vec<Line> {
        let page = self
            .account_menu
            .as_ref()
            .map(|m| m.page)
            .unwrap_or_default();
        match page {
            Page::Account => vec![
                Line::Item(Action::SwitchAccount, true),
                Line::Item(Action::SignOut, true),
                Line::Help(t::ACCOUNT_STEAM_WHERE),
            ],
            Page::Card => {
                let mut lines: Vec<Line> = Card::ALL
                    .into_iter()
                    .map(|card| Line::Item(Action::Choose(card), true))
                    .collect();
                lines.push(Line::Help(t::MENU_CARD_HELP));
                lines
            }
            Page::Add => self.add_lines(),
            Page::Main => {
                let mut lines = vec![
                    Line::Item(Action::Account, true),
                    Line::Group(t::MENU_GAME_MODE),
                    Line::Item(Action::Controllers, true),
                ];
                if self.cards.1.is_some() {
                    lines.push(Line::Item(Action::Card, true));
                }
                let can = !matches!(
                    self.discord_state(),
                    DiscordState::Installing(_) | DiscordState::NoFlatpak
                );
                lines.push(Line::Item(Action::Discord, can));
                if self.steam_launcher().is_some() {
                    lines.push(Line::Item(Action::Steam, true));
                }
                // « Premiers pas » is in « Paramètres », « Système » (lot J-59).
                if self.places.is_some() {
                    lines.push(Line::Item(Action::AddGame, true));
                }
                lines.push(Line::Group(t::MENU_COMPUTER));
                lines.push(Line::Item(Action::Settings, true));
                lines.push(Line::Item(Action::Desktop, true));
                let (sleep, power_off) = self
                    .account_menu
                    .as_ref()
                    .map_or((None, None), |m| (m.sleep, m.power_off));
                if sleep != Some(false) {
                    lines.push(Line::Item(Action::Sleep, true));
                }
                if power_off != Some(false) {
                    lines.push(Line::Item(Action::PowerOff, true));
                }
                // What powering off would lose, said under the row, only when it is true.
                if power_off != Some(false) && self.quick_running() {
                    lines.push(Line::Help(t::MENU_POWER_OFF_GAME));
                }
                if power_off != Some(false) && !self.downloads().is_empty() {
                    lines.push(Line::Help(t::MENU_POWER_OFF_DOWNLOADS));
                }
                lines
            }
        }
    }

    /// The rows that can be chosen, one a row; the keys of the name's keyboard while it is open.
    pub(super) fn account_targets(&self) -> Vec<Vec<Target>> {
        if self.naming() {
            return crate::osk::LAYOUT
                .iter()
                .enumerate()
                .map(|(r, keys)| (0..keys.len()).map(|c| Target::Key(r, c)).collect())
                .collect();
        }
        self.menu_lines()
            .into_iter()
            .filter_map(|line| match line {
                Line::Item(action, true) => Some(vec![Target::Account(action)]),
                _ => None,
            })
            .collect()
    }

    /// The controller in the menu: B goes back one page, then closes it; ≡ closes it.
    pub(super) fn account_press(&mut self, press: Press) -> Task<Message> {
        if self.naming() {
            return self.naming_press(press);
        }
        match press {
            Press::Back | Press::Erase => match self.account_menu.as_ref().map(|m| m.page) {
                Some(Page::Account) => self.menu_page(Page::Main, Some(Action::Account)),
                Some(Page::Card) => self.menu_page(Page::Main, Some(Action::Card)),
                Some(Page::Add) => self.menu_page(Page::Main, Some(Action::AddGame)),
                _ => self.close_accounts(),
            },
            Press::Menu => self.close_accounts(),
            // « Éteindre » is held: `Message::Frame` powers off once the hold is over.
            Press::Select if self.holding_needed() => {
                if self.hold.is_none() {
                    self.hold = Some(std::time::Instant::now());
                    self.motion.now = std::time::Instant::now();
                }
                Task::none()
            }
            Press::Move(direction) => {
                let moved = self.focus.moved(&self.rows(), direction);
                if moved != self.focus {
                    self.focus = moved;
                    self.motion.focus_moved();
                    return self.menu_scroll();
                }
                Task::none()
            }
            Press::Select => match self.focused() {
                Some(target) => self.activate(target),
                None => Task::none(),
            },
            // « Quitter Discord » on its row while its Flatpak runs (ADR 0066).
            Press::Options if self.closes_discord() => self.close_discord(),
            _ => Task::none(),
        }
    }

    /// The panel's list scrolled so that the focused row shows, as far down as the row is in it:
    /// the menu grew with the two power rows (lot J-53) and scrolls on a short screen.
    fn menu_scroll(&self) -> Task<Message> {
        let rows = self.account_targets().len().saturating_sub(1).max(1);
        let y = self.focus.row.min(rows) as f32 / rows as f32;
        iced::widget::operation::snap_to(
            crate::view::PANEL_LIST,
            iced::widget::scrollable::RelativeOffset { x: 0.0, y },
        )
    }

    /// Shows `page`, the focus on `on`'s row, or on its first.
    fn menu_page(&mut self, page: Page, on: Option<Action>) -> Task<Message> {
        if let Some(menu) = &mut self.account_menu {
            menu.page = page;
        }
        let row = self
            .account_targets()
            .iter()
            .position(|row| on.is_some_and(|a| row[0] == Target::Account(a)))
            .unwrap_or(0);
        self.focus = Focus::at(row, 0).clamp(&self.rows());
        self.motion.focus_moved();
        Task::none()
    }

    /// A row of the menu chosen.
    pub(super) fn account_action(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Account if self.presence(Service::Steam) == Some(Presence::SignedIn) => {
                self.menu_page(Page::Account, None)
            }
            Action::Account => {
                let _ = self.close_accounts();
                self.connect(Service::Steam)
            }
            Action::Controllers => {
                let _ = self.close_accounts();
                self.open_controllers()
            }
            Action::Card => {
                let chosen = Action::Choose(self.saved.card);
                self.menu_page(Page::Card, Some(chosen))
            }
            Action::Choose(card) => {
                self.saved.card = card;
                self.store_saved();
                self.menu_page(Page::Main, Some(Action::Card))
            }
            Action::Discord => self.discord_from_menu(),
            Action::Steam | Action::SwitchAccount | Action::SignOut => {
                let _ = self.close_accounts();
                let launch = self.steam_launcher();
                self.open_launcher(games::source::steam::KEY, launch)
            }
            Action::Settings => {
                self.account_menu = None;
                self.open_settings(crate::settings::Origin::Menu, None)
            }
            // Asked first when something would be lost (lot J-48), the menu closed on leaving.
            Action::Desktop => self.ask_desktop(),
            Action::Sleep => {
                let _ = self.close_accounts();
                self.machine_now(Machine::Sleep, Failure::Sleep)
            }
            Action::AddGame => {
                if let Some(menu) = &mut self.account_menu {
                    menu.draft = super::add::Draft::default();
                }
                self.menu_page(Page::Add, None)
            }
            Action::AddProgram | Action::AddName | Action::AddCover | Action::AddConfirm => {
                self.add_action(action)
            }
            // Held, never pressed: `Message::Frame` powers off once the hold is over.
            Action::PowerOff => Task::none(),
            Action::FirstSteps => {
                let _ = self.close_accounts();
                self.onboarding = Some(crate::onboarding::Onboarding::first());
                self.motion.screen_changed();
                self.focus = Focus::at(0, 0).clamp(&self.rows());
                self.probe()
            }
        }
    }

    /// Powers off, after the hold of « Éteindre »: the menu closes, logind is asked.
    pub(super) fn power_off(&mut self) -> Task<Message> {
        let _ = self.close_accounts();
        self.machine_now(Machine::PowerOff, Failure::PowerOff)
    }

    /// Asks logind for `machine` off the interface thread. Sleep goes through the lock: the
    /// compositor locks the session on logind's `PrepareForSleep` (rule 9). A refusal is said.
    pub(super) fn machine_now(&self, machine: Machine, failure: Failure) -> Task<Message> {
        Task::perform(
            async move {
                let bus = system_services::bus::system_for_actions().await?;
                system_services::machine::run(&bus, machine).await
            },
            move |result| match result {
                Ok(()) => Message::Left,
                Err(error) => Message::Done(Err(crate::notice::failed(failure.clone(), &error))),
            },
        )
    }

    /// How Steam's own interface opens, when Steam is a source of the session.
    fn steam_launcher(&self) -> Option<games::source::Launch> {
        self.sources
            .iter()
            .find(|s| s.key() == games::source::steam::KEY)
            .and_then(|s| s.launcher())
    }

    /// The words of the row « Manettes »: « Aucune », « 1 connectée ».
    pub fn controllers_value(&self) -> String {
        match self.controllers.len() {
            0 => t::MENU_NO_CONTROLLER.get().to_owned(),
            count => sherlock_ui::t!("games-menu-controllers", count = count),
        }
    }

    /// Discord installed from Flathub (the menu stays, its row says so until it is there), or
    /// opened as the Quick Access menu opens it; its window over the screen hidden, or shown
    /// again once hidden (lot Q-220).
    fn discord_from_menu(&mut self) -> Task<Message> {
        let panel = self.discord_panel;
        if panel != crate::quick::Panel::Closed {
            let _ = self.close_accounts();
            return self.discord_panel_to(panel == crate::quick::Panel::Hidden);
        }
        let Some(places) = self.quick_places.clone() else {
            return Task::none();
        };
        let how = crate::quick::discord(&places);
        let Some((program, args)) = crate::quick::discord_command(&places, how) else {
            self.notice = Some(sherlock_ui::games::text::NO_FLATPAK.get().to_owned());
            return Task::none();
        };
        if how == crate::quick::Discord::Absent {
            self.accounts.retain(|(s, _)| *s != Service::Discord);
            self.accounts.push((Service::Discord, Presence::Installing));
            self.discord_install = Some(std::time::Instant::now());
            self.focus = self.focus.clamp(&self.rows());
            return Task::perform(
                async move { crate::quick::install_discord(&program, &args) },
                |done| Message::Installed(Service::Discord, done),
            );
        }
        let _ = self.close_accounts();
        super::run(program, args, Failure::Open("Discord".into()))
    }

    /// The persona name read off the interface thread, while the menu shows.
    pub(super) fn read_persona(&self) -> Task<Message> {
        let Some(home) = self.quick_places.as_ref().map(|p| p.home.clone()) else {
            return Task::none();
        };
        Task::perform(async move { persona(&home) }, Message::Persona)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persona_name_is_the_last_account_s() {
        let home = std::env::temp_dir().join(format!("games-persona-{}", std::process::id()));
        let steam = home.join(".local/share/Steam");
        std::fs::create_dir_all(steam.join("steamapps")).unwrap();
        std::fs::create_dir_all(steam.join("config")).unwrap();
        assert_eq!(persona(&home), None, "no account yet");
        std::fs::write(
            steam.join("config/loginusers.vdf"),
            "\"users\"\n{\n\t\"76561197960265738\"\n\t{\n\t\t\"AccountName\"\t\t\"someone\"\n\
             \t\t\"PersonaName\"\t\t\"  Watson\u{7}  \"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n}\n",
        )
        .unwrap();
        assert_eq!(persona(&home).as_deref(), Some("Watson"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
