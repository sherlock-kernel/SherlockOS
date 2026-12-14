//! The « Options » panel of a game (lot J-42), after the board `JeuOptions`: X, F2, the Menu
//! key or the page's « Options » open it over the screen, for the focused game. The favourite,
//! the group « Lancement » (« Version de Proton », « Compteur de performances », « Demander à
//! Sherlock »), the group « Fichiers » (« Vérifier les fichiers », « Ouvrir dans Steam »,
//! « Désinstaller »). A row its source cannot do is not shown. The Proton version and the
//! graphics card (lot J-43) open a second page; B goes back one page, then closes it. « Déplacer » and « Réparer » are gone: Steam's
//! own page moves a game, and Sherlock's fixes put a prefix aside where their cost is said.

use std::path::{Path, PathBuf};

use games::source::{Id, Runtime, Status};
use iced::Task;
use sherlock_ui::games::text as t;
use sherlock_ui::i18n::Tr;

use super::{App, Message, Screen, Sheet, Target};
use crate::focus::Focus;
use crate::offload::Card;
use crate::pad::Press;

/// What a row of the panel does when chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Favorite,
    /// « Version de Proton »: its page.
    Proton,
    /// A version chosen on that page, `None` for Steam's own choice.
    Tool(Option<String>),
    /// « Carte graphique »: its page, with two cards (lot J-43).
    Card,
    /// A card chosen on that page.
    ChooseCard(Card),
    /// « Compteur de performances »: MangoHud's overlay for this game, on or off.
    Counter,
    Sherlock,
    Verify,
    /// « Ouvrir dans Steam »: the game's page in its launcher.
    OpenIn,
    /// The sheet that asks first.
    Uninstall,
    /// A game added by hand taken out of the list, its files kept (lot G-10).
    Remove,
}

/// The page of the panel shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Main,
    Proton,
    Card,
}

/// A row of the panel, from top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Group(Tr),
    /// A part to choose; `false` while it can do nothing (Sherlock before a first launch).
    Item(Action, bool),
    Help(Tr),
}

/// The panel while it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub id: Id,
    pub page: Page,
    /// Where the focus was when it opened: given back when it closes.
    pub back_to: Focus,
}

/// The games whose « Compteur de performances » is on, one id per line in
/// `$XDG_CONFIG_HOME/sherlockos/games-counter`, and MangoHud's file when MangoHud is
/// installed. MangoHud runs, hidden, under every game Steam starts (`quick::limiter_variables`)
/// and reads that file again when it changes: the overlay is shown in it as a game of the list
/// starts, hidden as another starts or the game ends.
#[derive(Debug, Clone, Default)]
pub struct Counter {
    pub games: Vec<Id>,
    pub file: Option<PathBuf>,
    pub mangohud: Option<PathBuf>,
}

impl Counter {
    pub fn read(file: PathBuf, mangohud: Option<PathBuf>) -> Self {
        Self {
            games: crate::favorites::read(&file),
            file: Some(file),
            mangohud,
        }
    }

    pub fn on(&self, id: &Id) -> bool {
        self.games.contains(id)
    }

    pub(crate) fn toggle(&mut self, id: &Id) {
        if let Some(at) = self.games.iter().position(|g| g == id) {
            self.games.remove(at);
        } else {
            self.games.push(id.clone());
        }
        if let Some(file) = &self.file
            && let Err(error) = crate::favorites::write(file, &self.games)
        {
            tracing::warn!(%error, "the performance counters are not written");
        }
    }

    /// MangoHud's overlay shown for `game` starting or running, hidden for none.
    pub fn apply(&self, game: Option<&Id>) {
        let Some(file) = &self.mangohud else {
            return;
        };
        if let Err(error) = show(file, game.is_some_and(|g| self.on(g))) {
            tracing::warn!(%error, "MangoHud's file is not written");
        }
    }
}

/// Shows or hides the overlay in MangoHud's file, its frame limit kept.
fn show(file: &Path, shown: bool) -> std::io::Result<()> {
    crate::quick::write_mangohud(file, crate::quick::read_fps(file), shown)
}

impl App {
    /// The panel of `id` on its first page, its first row focused.
    pub(super) fn open_options(&mut self, id: Id) -> Task<Message> {
        self.options = Some(Options {
            id,
            page: Page::Main,
            back_to: self.focus,
        });
        self.focus = Focus::at(0, 0).clamp(&self.rows());
        self.motion.panel_opened();
        Task::none()
    }

    /// The panel closed, the focus back where it was.
    pub(super) fn close_options(&mut self) -> Task<Message> {
        if let Some(options) = self.options.take() {
            self.focus = options.back_to.clamp(&self.rows());
        }
        self.motion.focus_moved();
        Task::none()
    }

    /// The game X opens the panel of: the page's, or the one focused in a section.
    pub fn options_game(&self) -> Option<Id> {
        if self.sheet.is_some() {
            return None;
        }
        let id = match (&self.screen, self.focused()) {
            (Screen::Game(id), _) => id.clone(),
            (
                Screen::Tab(_),
                Some(
                    Target::Open(id)
                    | Target::Play(id)
                    | Target::Options(id)
                    | Target::CancelDownload(id)
                    | Target::ResumeIn(id)
                    | Target::Reinstall(id),
                ),
            ) => id,
            _ => return None,
        };
        self.game(&id).is_some().then_some(id)
    }

    /// Whether the « Compteur de performances » can be set for `id`: MangoHud is installed and
    /// the game starts with its variables: through Steam, whose client carries them, or started
    /// by the interface itself, a game added by hand (lot G-14e). Heroic, the RSI Launcher and
    /// Prism start theirs with their own environment.
    pub fn counter_offered(&self, id: &Id) -> bool {
        self.counter.mangohud.is_some()
            && self.source(id).is_some_and(|s| {
                [games::source::steam::KEY, games::source::manual::KEY].contains(&s.key())
            })
    }

    /// Whether a card can be chosen for `id`: two cards, the dedicated one with its driver, and
    /// a game Steam starts, whose launch options carry it, a game added by hand, which the
    /// interface starts itself with the card's variables (lot G-14), or a game of Heroic, whose
    /// settings `sherlockos-heroic` writes it into before Heroic starts (lot G-21).
    pub fn card_offered(&self, id: &Id) -> bool {
        self.gpu.choice()
            && self.source(id).is_some_and(|s| {
                [
                    games::source::steam::KEY,
                    games::source::manual::KEY,
                    games::source::heroic::KEY,
                ]
                .contains(&s.key())
            })
    }

    /// The rows of the page shown.
    pub fn option_lines(&self) -> Vec<Line> {
        let Some(options) = &self.options else {
            return Vec::new();
        };
        let id = &options.id;
        let Some(game) = self.game(id) else {
            return Vec::new();
        };
        let can = self.capabilities(id);
        if options.page == Page::Proton {
            let mut lines: Vec<Line> = std::iter::once(None)
                .chain(self.full.tools.iter().map(|t| Some(t.name.clone())))
                .map(|tool| Line::Item(Action::Tool(tool), true))
                .collect();
            lines.push(Line::Help(t::OPTIONS_PROTON_HELP));
            lines.push(Line::Help(t::PROTON_LINE));
            return lines;
        }
        if options.page == Page::Card {
            let mut lines: Vec<Line> = Card::ALL
                .into_iter()
                .map(|card| Line::Item(Action::ChooseCard(card), true))
                .collect();
            let key = self.source(id).map(|s| s.key());
            lines.push(Line::Help(match key {
                Some(games::source::steam::KEY) => t::OPTIONS_CARD_HELP,
                Some(games::source::heroic::KEY) => t::OPTIONS_CARD_HELP_HEROIC,
                _ => t::OPTIONS_CARD_HELP_OWN,
            }));
            return lines;
        }
        let status = self.progress(id).map(|p| p.status);
        let failed = matches!(status, Some(Status::Failed(_)));
        let settled = failed || matches!(status, None | Some(Status::Damaged));
        let mut lines = vec![Line::Item(Action::Favorite, true)];
        let mut launch = Vec::new();
        // A Linux game runs natively: no Proton to choose (the runtime is `Compat` once one is).
        let native = self.full.details.get(id).map(|d| d.runtime) == Some(Runtime::Native);
        if self.card_offered(id) {
            launch.push(Line::Item(Action::Card, true));
        }
        if can.compat_tools && !native {
            launch.push(Line::Item(Action::Proton, true));
        }
        if self.counter_offered(id) {
            launch.push(Line::Item(Action::Counter, true));
        }
        if game.installed && can.logs {
            launch.push(Line::Item(Action::Sherlock, game.last_played.is_some()));
        }
        if !launch.is_empty() {
            lines.push(Line::Group(t::OPTIONS_LAUNCH));
            lines.extend(launch);
        }
        let mut files = Vec::new();
        if game.installed && settled && can.verify {
            files.push(Line::Item(Action::Verify, true));
        }
        if self
            .source(id)
            .and_then(|s| s.open_in_launcher(id))
            .is_some()
        {
            files.push(Line::Item(Action::OpenIn, true));
        }
        // An install that failed is removed too, its files kept or not (lot G-08b).
        if (game.installed || failed) && settled && can.uninstall {
            files.push(Line::Item(Action::Uninstall, true));
        }
        if id.source() == games::source::manual::KEY {
            files.push(Line::Item(Action::Remove, true));
        }
        if !files.is_empty() {
            lines.push(Line::Group(t::OPTIONS_FILES));
            lines.extend(files);
        }
        lines
    }

    /// The rows that can be chosen, one a row.
    pub(super) fn option_targets(&self) -> Vec<Vec<Target>> {
        self.option_lines()
            .into_iter()
            .filter_map(|line| match line {
                Line::Item(action, true) => Some(vec![Target::Setting(action)]),
                _ => None,
            })
            .collect()
    }

    /// The controller in the panel: B goes back one page, then closes it; ≡ closes it.
    pub(super) fn options_press(&mut self, press: Press) -> Task<Message> {
        match press {
            Press::Back | Press::Erase => match self.options.as_ref().map(|o| o.page) {
                Some(Page::Proton) => self.options_page(Page::Main, Some(Action::Proton)),
                Some(Page::Card) => self.options_page(Page::Main, Some(Action::Card)),
                _ => self.close_options(),
            },
            Press::Menu | Press::Options => self.close_options(),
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

    /// Shows `page`, the focus on `on`'s row, or on its first.
    fn options_page(&mut self, page: Page, on: Option<Action>) -> Task<Message> {
        if let Some(options) = &mut self.options {
            options.page = page;
        }
        let row = self
            .option_targets()
            .iter()
            .position(|row| {
                on.as_ref()
                    .is_some_and(|a| row[0] == Target::Setting(a.clone()))
            })
            .unwrap_or(0);
        self.focus = Focus::at(row, 0).clamp(&self.rows());
        self.motion.focus_moved();
        Task::none()
    }

    /// A row of the panel chosen.
    pub(super) fn option_action(&mut self, action: Action) -> Task<Message> {
        let Some(id) = self.options.as_ref().map(|o| o.id.clone()) else {
            return Task::none();
        };
        match action {
            Action::Favorite => self.activate(Target::Favorite(id)),
            Action::Proton => {
                let chosen = self.source(&id).and_then(|s| s.chosen_tool(&id));
                self.options_page(Page::Proton, Some(Action::Tool(chosen)))
            }
            Action::Tool(tool) => {
                let chosen = self.source(&id).and_then(|s| s.chosen_tool(&id));
                let _ = self.options_page(Page::Main, Some(Action::Proton));
                if tool == chosen {
                    return Task::none();
                }
                // Steam's client is stopped to write the choice: it would end the game with it.
                if self.quick.running.is_some() {
                    self.notice = Some(t::OPTIONS_PROTON_RUNNING.get().to_owned());
                    return Task::none();
                }
                let failure = crate::notice::Failure::Proton;
                self.change(
                    id,
                    t::STEAM_RESTART.get().to_owned(),
                    None,
                    failure,
                    move |s, id| s.choose_tool(id, tool.as_deref()).map(|()| t::DONE),
                )
            }
            Action::Card => {
                let chosen = Action::ChooseCard(self.gpu.of(&id));
                self.options_page(Page::Card, Some(chosen))
            }
            // Kept now, written into the game's launch options at its next launch.
            Action::ChooseCard(card) => {
                self.gpu.choose(&id, card);
                self.options_page(Page::Main, Some(Action::Card))
            }
            Action::Counter => {
                self.counter.toggle(&id);
                // Shown or hidden at once over the game running, MangoHud reading its file again.
                if self.quick.running.as_ref() == Some(&id) {
                    self.counter.apply(Some(&id));
                }
                Task::none()
            }
            Action::Sherlock => {
                let _ = self.close_options();
                self.activate(Target::Sherlock(id))
            }
            Action::Verify => {
                let _ = self.close_options();
                self.activate(Target::Verify(id))
            }
            Action::OpenIn => {
                let _ = self.close_options();
                self.activate(Target::OpenIn(id))
            }
            Action::Uninstall => {
                let _ = self.close_options();
                self.open_uninstall(id)
            }
            Action::Remove => {
                let _ = self.close_options();
                self.remove_game(id)
            }
        }
    }

    /// Takes a game added by hand out of the list, off the interface's thread; its page, if it
    /// shows, is left for the section it came from.
    fn remove_game(&mut self, id: Id) -> Task<Message> {
        let Some(places) = self.places.clone() else {
            return Task::none();
        };
        let left = if self.screen == Screen::Game(id.clone()) {
            self.back()
        } else {
            Task::none()
        };
        let failure = crate::notice::Failure::Remove(self.name_of(&id));
        let removed = Task::perform(
            async move {
                games::source::manual::remove(&places, &id)
                    .map(|()| t::REMOVED)
                    .map_err(|error| crate::notice::failed(failure, &error))
            },
            Message::Done,
        );
        Task::batch([left, removed])
    }

    /// The sheet « Désinstaller … ? » over the game's page, « Annuler » focused.
    pub(super) fn open_uninstall(&mut self, id: Id) -> Task<Message> {
        self.leftovers = self.source(&id).and_then(|s| s.leftovers(&id));
        let shown = if self.screen == Screen::Game(id.clone()) {
            Task::none()
        } else {
            self.show(Screen::Game(id))
        };
        self.open_sheet(Sheet::Uninstall);
        if let Some(cancel) = self.place_of(&Target::Back) {
            self.focus = cancel;
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counter_is_kept_and_shown_for_its_game_only() {
        let dir = std::env::temp_dir().join(format!("games-counter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mangohud = dir.join("mangohud.conf");
        crate::quick::write_fps(&mangohud, 60).unwrap();
        let file = dir.join("sherlockos/games-counter");
        let mut counter = Counter::read(file.clone(), Some(mangohud.clone()));
        let (one, two) = (games::source::steam::id(620), games::source::steam::id(400));
        counter.toggle(&one);
        assert_eq!(
            Counter::read(file.clone(), None).games,
            std::slice::from_ref(&one)
        );
        counter.apply(Some(&one));
        assert_eq!(
            std::fs::read_to_string(&mangohud).unwrap(),
            "fps_limit=60\n",
            "shown, the frame limit kept"
        );
        counter.apply(Some(&two));
        assert!(!crate::quick::read_shown(&mangohud));
        counter.apply(Some(&one));
        counter.apply(None);
        assert!(!crate::quick::read_shown(&mangohud), "hidden once it ends");
        counter.toggle(&one);
        assert!(Counter::read(file, None).games.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Lot J-43: with two cards, « Carte graphique » in a Steam game's « Options » opens its
    /// page; the card chosen is kept for that game alone and is what its next launch gives it.
    /// What was seen of it after a launch is forgotten then. With one card, no row.
    #[test]
    fn the_card_is_chosen_per_game_and_given_at_its_next_launch() {
        let dir = std::env::temp_dir().join(format!("games-options-card-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = crate::app::tests::app();
        let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        app.gpu = crate::offload::Cards {
            dedicated: vec![pair("__NV_PRIME_RENDER_OFFLOAD", "1")],
            integrated: vec![pair("MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE", "1")],
            file: Some(dir.join("games-cards")),
            ..Default::default()
        };
        let (game, other) = (crate::app::tests::id(1), crate::app::tests::id(2));
        let _ = app.update(Message::CardSeen(game.clone(), Some(Card::Dedicated)));
        let _ = app.open_options(game.clone());
        let card = Line::Item(Action::Card, true);
        assert_eq!(
            app.option_lines()
                .iter()
                .position(|l| *l == card)
                .map(|at| app.option_lines()[at - 1].clone()),
            Some(Line::Group(t::OPTIONS_LAUNCH)),
            "first of « Lancement »"
        );
        let _ = app.option_action(Action::Card);
        assert_eq!(app.options.as_ref().map(|o| o.page), Some(Page::Card));
        assert_eq!(
            app.option_targets(),
            Card::ALL.map(|c| vec![Target::Setting(Action::ChooseCard(c))]),
            "the focus on « Automatique », the choice made"
        );
        assert_eq!(app.focus, Focus::at(0, 0));
        let _ = app.option_action(Action::ChooseCard(Card::Integrated));
        assert_eq!(app.options.as_ref().map(|o| o.page), Some(Page::Main));
        assert_eq!(app.focused(), Some(Target::Setting(Action::Card)));
        assert!(app.gpu.seen.is_empty(), "seen before the change");
        let given = app.gpu.given(&game, app.saved.card);
        assert_eq!(given[0].0, "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE");
        assert_eq!(
            app.gpu.given(&other, app.saved.card)[0].0,
            "__NV_PRIME_RENDER_OFFLOAD"
        );
        let kept = crate::offload::Cards::read(&dir.join("drm"), dir.join("games-cards"));
        assert_eq!(kept.of(&game), Card::Integrated);
        assert_eq!(kept.of(&other), Card::Automatic);
        // B on the page goes back to its row.
        let _ = app.option_action(Action::Card);
        let _ = app.options_press(Press::Back);
        assert_eq!(app.focused(), Some(Target::Setting(Action::Card)));
        app.gpu.dedicated.clear();
        assert!(!app.option_lines().contains(&card), "one card: no choice");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
