//! What the « Menu » panel draws (lot J-36), after the board `JeuMenu`: the Steam account by its
//! initial and its name, the groups « Mode jeu » and « Ordinateur »; the pages « Compte Steam »,
//! « Carte graphique » and « Ajouter un jeu » (lot G-10), its name's keyboard beside the panel.

use sherlock_ui::games::text as t;
use sherlock_ui::i18n::Tr;
use sherlock_ui::icon::Icon;

use super::onboarding::service_icon;
use super::panel::{Choice, End, Lead, Row};
use crate::app::accounts::{Action, Line, Menu, Page};
use crate::app::{App, Target};
use crate::offload::Card;
use crate::onboarding::{Presence, Service};
use crate::quick::DiscordState;

type Part<'a> = iced::Element<'a, crate::app::Message>;

/// The words of a card's choice, in « Menu » and in a game's « Options ».
pub(super) fn card_words(card: Card) -> Tr {
    match card {
        Card::Automatic => t::MENU_CARD_AUTO,
        Card::Dedicated => t::MENU_CARD_DEDICATED,
        Card::Integrated => t::MENU_CARD_INTEGRATED,
    }
}

impl App {
    /// The menu's panel, on the page it shows.
    pub(super) fn menu_layer<'a>(&'a self, menu: &'a Menu) -> Part<'a> {
        let rows = self
            .menu_lines()
            .into_iter()
            .map(|line| match line {
                Line::Group(words) => Row::Group(words.get().to_owned()),
                Line::Help(words) => Row::Help(words.get().to_owned()),
                Line::Item(Action::PowerOff, enabled) => {
                    Row::Held(self.menu_choice(menu, Action::PowerOff, enabled))
                }
                Line::Item(action, enabled) => Row::Choice(self.menu_choice(menu, action, enabled)),
            })
            .collect();
        let heading = match menu.page {
            Page::Main => t::HINT_MENU,
            Page::Account => t::MENU_STEAM_ACCOUNT,
            Page::Card => t::MENU_CARD,
            Page::Add => t::MENU_ADD,
        };
        let keyboard = menu
            .draft
            .keyboard
            .as_ref()
            .filter(|_| menu.page == Page::Add);
        // The field shows the name with its row's icon, the panel names what is typed.
        let left = keyboard.map(|keyboard| self.keys(keyboard, Some(Icon::Document)));
        self.panel_beside(heading.get(), rows, left)
    }

    /// The file name of `path`, or `none`.
    fn file_value(path: Option<&std::path::Path>, none: Tr) -> String {
        path.and_then(|p| p.file_name()).map_or_else(
            || none.get().to_owned(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    fn menu_choice(&self, menu: &Menu, action: Action, enabled: bool) -> Choice {
        let target = enabled.then_some(Target::Account(action));
        let plain = |lead: Lead, words: &str, value: Option<String>, end: End| Choice {
            target: target.clone(),
            lead,
            label: words.to_owned(),
            line: None,
            value,
            end,
        };
        let line = |words: Tr| Some((words.get().to_owned(), false));
        match action {
            Action::Account => {
                let signed_in = self.presence(Service::Steam) == Some(Presence::SignedIn);
                let name = menu.persona.clone().filter(|_| signed_in);
                let lead = match name.as_ref().and_then(|n| n.chars().next()) {
                    Some(first) => Lead::Initial(first.to_uppercase().collect()),
                    None => Lead::Icon(Icon::Person),
                };
                let state = if signed_in {
                    t::MENU_SIGNED_IN
                } else {
                    t::MENU_SIGNED_OUT
                };
                Choice {
                    line: Some((state.get().to_owned(), signed_in)),
                    end: if signed_in {
                        End::Chevron
                    } else {
                        End::Nothing
                    },
                    ..plain(
                        lead,
                        name.as_deref().unwrap_or(t::MENU_STEAM_ACCOUNT.get()),
                        None,
                        End::Nothing,
                    )
                }
            }
            Action::Controllers => plain(
                Lead::Icon(Icon::Gamepad),
                t::CONTROLLERS.get(),
                Some(self.controllers_value()),
                End::Chevron,
            ),
            Action::Card => plain(
                Lead::Icon(Icon::Chip),
                t::MENU_CARD.get(),
                Some(card_words(self.saved.card).get().to_owned()),
                End::Chevron,
            ),
            // The same states as its tile in « Accès rapide » (lot J-49).
            Action::Discord => {
                let lead = Lead::Icon(service_icon(Service::Discord));
                let name = Service::Discord.name();
                match self.discord_state() {
                    DiscordState::NoFlatpak => Choice {
                        line: Some((self.discord_words(), false)),
                        ..plain(
                            Lead::Greyed(service_icon(Service::Discord)),
                            name,
                            None,
                            End::Nothing,
                        )
                    },
                    DiscordState::Installing(_) => Choice {
                        line: Some((self.discord_words(), false)),
                        ..plain(lead, name, None, End::Nothing)
                    },
                    DiscordState::Open => plain(lead, name, Some(self.discord_words()), End::Open),
                    _ => plain(lead, name, Some(self.discord_words()), End::Nothing),
                }
            }
            Action::Steam => plain(
                Lead::Icon(Icon::Maximize),
                t::MENU_OPEN_STEAM.get(),
                None,
                End::Nothing,
            ),
            Action::FirstSteps => plain(
                Lead::Icon(Icon::Information),
                t::MENU_FIRST_STEPS.get(),
                None,
                End::Chevron,
            ),
            Action::AddGame => Choice {
                line: line(t::MENU_ADD_LINE),
                ..plain(
                    Lead::Icon(Icon::Folder),
                    t::MENU_ADD.get(),
                    None,
                    End::Chevron,
                )
            },
            Action::AddProgram => plain(
                Lead::Icon(Icon::Folder),
                t::ADD_PROGRAM.get(),
                Some(Self::file_value(menu.draft.program.as_deref(), t::ADD_NONE)),
                End::Nothing,
            ),
            Action::AddName => {
                let name = Some(menu.draft.name.clone()).filter(|n| !n.is_empty());
                plain(
                    Lead::Icon(Icon::Document),
                    t::ADD_NAME.get(),
                    name,
                    End::Nothing,
                )
            }
            Action::AddCover => plain(
                Lead::Icon(Icon::Image),
                t::ADD_COVER.get(),
                Some(Self::file_value(
                    menu.draft.cover.as_deref(),
                    t::ADD_NO_COVER,
                )),
                End::Nothing,
            ),
            Action::AddConfirm => plain(
                if menu.draft.ready() {
                    Lead::Icon(Icon::Check)
                } else {
                    Lead::Greyed(Icon::Check)
                },
                t::ADD_CONFIRM.get(),
                None,
                End::Nothing,
            ),
            Action::Settings => plain(
                Lead::Icon(Icon::Gauge),
                sherlock_ui::games_settings::text::TITLE.get(),
                None,
                End::Chevron,
            ),
            Action::Desktop => plain(
                Lead::Icon(Icon::Desktop),
                t::BACK_TO_DESKTOP.get(),
                None,
                End::Nothing,
            ),
            Action::Sleep => plain(
                Lead::Icon(Icon::Sleep),
                t::MENU_SLEEP.get(),
                None,
                End::Nothing,
            ),
            Action::PowerOff => plain(
                Lead::Danger(Icon::Power),
                t::MENU_POWER_OFF.get(),
                None,
                End::Nothing,
            ),
            Action::SwitchAccount => Choice {
                line: line(t::MENU_SWITCH_ACCOUNT_LINE),
                ..plain(
                    Lead::Nothing,
                    t::MENU_SWITCH_ACCOUNT.get(),
                    None,
                    End::Nothing,
                )
            },
            Action::SignOut => Choice {
                line: line(t::MENU_SIGN_OUT_LINE),
                ..plain(Lead::Nothing, t::MENU_SIGN_OUT.get(), None, End::Nothing)
            },
            Action::Choose(card) => Choice {
                line: (card == Card::Automatic)
                    .then(|| {
                        line(if self.gpu.steam_only {
                            t::MENU_CARD_AUTO_LINE_STEAM
                        } else {
                            t::MENU_CARD_AUTO_LINE
                        })
                    })
                    .flatten(),
                ..plain(
                    Lead::Nothing,
                    card_words(card).get(),
                    None,
                    End::Chosen(self.saved.card == card),
                )
            },
        }
    }
}
