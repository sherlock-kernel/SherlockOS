//! What the « Options » panel of a game draws (lot J-42), after the board `JeuOptions`: the
//! title and the game's name under it, the favourite, the groups « Lancement » and « Fichiers »;
//! the pages « Version de Proton » and « Carte graphique » (lot J-43).

use sherlock_ui::games::text as t;
use sherlock_ui::icon::Icon;

use super::menu::card_words;
use super::panel::{Choice, End, Lead, Row};
use crate::app::options::{Action, Line, Options, Page};
use crate::app::{App, Target};
use crate::offload::Card;

type Part<'a> = iced::Element<'a, crate::app::Message>;

impl App {
    /// The panel of `options`' game, on the page it shows.
    pub(super) fn options_layer<'a>(&'a self, options: &'a Options) -> Part<'a> {
        let rows = self
            .option_lines()
            .into_iter()
            .map(|line| match line {
                Line::Group(words) => Row::Group(words.get().to_owned()),
                Line::Help(words) => Row::Help(words.get().to_owned()),
                Line::Item(action, enabled) => {
                    Row::Choice(self.option_choice(options, action, enabled))
                }
            })
            .collect();
        let heading = match options.page {
            Page::Main => t::OPTIONS,
            Page::Proton => t::PROTON_CHOICE,
            Page::Card => t::MENU_CARD,
        };
        let name = self.game(&options.id).map(|g| g.name.clone());
        self.panel_of(heading.get(), name, rows)
    }

    fn option_choice(&self, options: &Options, action: Action, enabled: bool) -> Choice {
        let id = &options.id;
        let plain = |lead: Lead, label: String| Choice {
            target: enabled.then(|| Target::Setting(action.clone())),
            lead,
            label,
            line: None,
            value: None,
            end: End::Nothing,
        };
        match &action {
            Action::Favorite => {
                let words = if self.favorites.contains(id) {
                    t::FAVORITE_REMOVE
                } else {
                    t::FAVORITE_ADD
                };
                plain(Lead::Icon(Icon::Star), words.get().to_owned())
            }
            Action::Proton => Choice {
                value: Some(self.tool_value(id)),
                end: End::Chevron,
                ..plain(
                    Lead::Icon(Icon::Maximize),
                    t::PROTON_CHOICE.get().to_owned(),
                )
            },
            Action::Tool(tool) => {
                let chosen = self.source(id).and_then(|s| s.chosen_tool(id));
                let words = match tool {
                    None => t::OPTIONS_PROTON_STEAM.get().to_owned(),
                    Some(name) => self.tool_display(name),
                };
                Choice {
                    end: End::Chosen(*tool == chosen),
                    ..plain(Lead::Nothing, words)
                }
            }
            Action::Card => Choice {
                value: Some(card_words(self.gpu.of(id)).get().to_owned()),
                end: End::Chevron,
                ..plain(Lead::Icon(Icon::Chip), t::MENU_CARD.get().to_owned())
            },
            Action::ChooseCard(card) => {
                // « Automatique » says what it follows: the card of « Menu ».
                let line = match card {
                    Card::Automatic
                        if Card::Automatic.resolve(self.saved.card, self.gpu.automatic(id))
                            == Card::Integrated =>
                    {
                        Some(t::OPTIONS_CARD_AUTO_INTEGRATED)
                    }
                    Card::Automatic => Some(t::OPTIONS_CARD_AUTO_DEDICATED),
                    Card::Integrated => Some(t::OPTIONS_CARD_INTEGRATED_LINE),
                    Card::Dedicated => None,
                };
                Choice {
                    line: line.map(|l| (l.get().to_owned(), false)),
                    end: End::Chosen(self.gpu.of(id) == *card),
                    ..plain(Lead::Nothing, card_words(*card).get().to_owned())
                }
            }
            Action::Counter => Choice {
                // Over the game running started without MangoHud: at its next launch (lot
                // Q-321).
                line: Some((
                    if self.mangohud_later(id) {
                        t::OPTIONS_COUNTER_NEXT
                    } else {
                        t::OPTIONS_COUNTER_LINE
                    }
                    .get()
                    .to_owned(),
                    false,
                )),
                end: End::Switch(self.counter.on(id)),
                ..plain(Lead::Icon(Icon::Gauge), t::OPTIONS_COUNTER.get().to_owned())
            },
            Action::Sherlock => {
                let line = if enabled {
                    t::OPTIONS_SHERLOCK_LINE
                } else {
                    t::OPTIONS_SHERLOCK_NEVER
                };
                Choice {
                    line: Some((line.get().to_owned(), false)),
                    end: End::Chevron,
                    ..plain(Lead::Icon(Icon::Search), t::ASK_SHERLOCK.get().to_owned())
                }
            }
            Action::Verify => plain(Lead::Icon(Icon::Check), t::VERIFY.get().to_owned()),
            Action::OpenIn => plain(
                Lead::Icon(Icon::Maximize),
                sherlock_ui::t!(
                    "games-open-in",
                    launcher = self.source(id).map_or("", |s| s.name())
                ),
            ),
            Action::Uninstall => plain(Lead::Danger(Icon::Close), t::UNINSTALL.get().to_owned()),
            Action::Remove => plain(
                Lead::Danger(Icon::Trash),
                t::OPTIONS_REMOVE.get().to_owned(),
            ),
        }
    }

    /// The row's value: the version chosen for the game, « Celle de Steam » otherwise.
    fn tool_value(&self, id: &games::source::Id) -> String {
        match self.source(id).and_then(|s| s.chosen_tool(id)) {
            Some(name) => self.tool_display(&name),
            None => t::OPTIONS_PROTON_STEAM.get().to_owned(),
        }
    }

    /// The name a tool shows, its own when the source does not list it.
    fn tool_display(&self, name: &str) -> String {
        self.full
            .tools
            .iter()
            .find(|t| t.name == name)
            .map_or_else(|| name.to_owned(), |t| t.display.clone())
    }

    /// Under « Désinstaller … ? »: the room freed, and that the game stays in its launcher.
    pub(super) fn uninstall_line(&self, id: &games::source::Id) -> String {
        // What « Désinstaller » keeps, and what « Tout supprimer » removes too (lot G-08b).
        if let Some(leftovers) = self.leftovers {
            let launcher = self.source(id).map_or("", |s| s.name());
            let (first, all) = match leftovers.kept {
                Some(Some(size)) => (
                    sherlock_ui::t!(
                        "games-uninstall-keep",
                        launcher = launcher,
                        size = sherlock_ui::games::bytes(size)
                    ),
                    t::UNINSTALL_ALL_FILES,
                ),
                Some(None) => (
                    t::UNINSTALL_KEPT_UNSIZED.get().to_owned(),
                    t::UNINSTALL_ALL_FILES,
                ),
                None => (
                    t::UNINSTALL_FILES_UNSIZED.get().to_owned(),
                    t::UNINSTALL_ALL_OLD,
                ),
            };
            return format!("{first} {}", all.get());
        }
        let files = match self.game(id).and_then(|g| g.size) {
            Some(size) => {
                sherlock_ui::t!(
                    "games-uninstall-files",
                    size = sherlock_ui::games::bytes(size)
                )
            }
            None => t::UNINSTALL_FILES_UNSIZED.get().to_owned(),
        };
        let launcher = self.source(id).map_or("", |s| s.name());
        let kept = sherlock_ui::t!("games-uninstall-kept", launcher = launcher);
        format!("{files} {kept}")
    }
}
