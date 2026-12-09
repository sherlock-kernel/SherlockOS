//! « Bibliothèque » (lot J-39, `docs/design/game-mode-ux.md` 6.3): every game in a grid of as
//! many columns as the width holds, filtered by « Tous », « Installés » or « Favoris » and sorted
//! by « Dernière partie », « Nom », « Taille » or « Temps de jeu » from the bar above it (⧉, F3,
//! or up from its first line). And the search: Y, Ctrl + F, the header's field, or a letter typed
//! at the top level. A controller types on the on-screen keyboard, the results above it; a
//! physical keyboard types without it, the grid filtered as it types. B clears the text and goes
//! back to where the search started; leaving the section clears it.

use std::cmp::Reverse;

use games::source::{LastPlayed, Listed, Played};
use iced::Task;
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::i18n::Tr;

use super::{App, Message, Screen, Tab, Target};
use crate::focus::{Direction, Focus};
use crate::osk::{self, Keyboard, Outcome};
use crate::pad::Press;
use crate::quick;

/// The row of the bar, above the lines of covers.
pub const BAR: usize = 0;
/// The bar's height: a filter's height in its group.
pub const BAR_HEIGHT: f32 = look::TAB_HEIGHT + 2.0 * look::TABS_PADDING;

/// Which games the grid shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Filter {
    #[default]
    All,
    Installed,
    Favorites,
}

impl Filter {
    pub const ALL: [Self; 3] = [Self::All, Self::Installed, Self::Favorites];

    pub fn label(self) -> Tr {
        match self {
            Self::All => t::FILTER_ALL,
            Self::Installed => t::FILTER_INSTALLED,
            Self::Favorites => t::FILTER_FAVORITES,
        }
    }
}

/// In which order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Sort {
    #[default]
    LastPlayed,
    Name,
    Size,
    Playtime,
}

impl Sort {
    pub fn label(self) -> Tr {
        match self {
            Self::LastPlayed => t::SORT_LAST_PLAYED,
            Self::Name => t::SORT_NAME,
            Self::Size => t::SORT_SIZE,
            Self::Playtime => t::SORT_PLAYTIME,
        }
    }

    /// The next order, A on « Trier par »; after the last, the first.
    pub fn next(self) -> Self {
        match self {
            Self::LastPlayed => Self::Name,
            Self::Name => Self::Size,
            Self::Size => Self::Playtime,
            Self::Playtime => Self::LastPlayed,
        }
    }
}

/// A last start as seconds, a time written by the launcher as never: it sorts after.
fn seconds(last: Option<&LastPlayed>) -> u64 {
    match last {
        Some(LastPlayed::Seconds(seconds)) => *seconds,
        _ => 0,
    }
}

fn minutes(played: Option<&Played>) -> u64 {
    match played {
        Some(Played::Minutes(minutes)) => *minutes,
        _ => 0,
    }
}

impl App {
    /// The games of « Bibliothèque »: those of the filter that the search finds, in the sort's
    /// order. Games alike keep the order their source gave.
    pub fn grid(&self) -> Vec<&Listed> {
        let query = osk::fold(&self.search);
        let mut games: Vec<&Listed> = self
            .full
            .games
            .iter()
            .filter(|g| match self.filter {
                Filter::All => true,
                Filter::Installed => g.installed,
                Filter::Favorites => self.favorites.contains(&g.id),
            })
            .filter(|g| query.is_empty() || osk::fold(&g.name).contains(&query))
            .collect();
        match self.sort {
            Sort::LastPlayed => games.sort_by_key(|g| Reverse(seconds(g.last_played.as_ref()))),
            Sort::Name => games.sort_by_cached_key(|g| osk::fold(&g.name)),
            Sort::Size => games.sort_by_key(|g| Reverse(g.size.unwrap_or(0))),
            Sort::Playtime => games.sort_by_key(|g| Reverse(minutes(g.playtime.as_ref()))),
        }
        games
    }

    /// How many covers fit across: as many as `LIBRARY_COVER_MIN` wide at least, between the
    /// margins: 6 at 1280 × 720, 7 at 1440 × 900 and 1920 × 1080, 9 at 4K with a scale of 2.
    pub fn columns(&self) -> usize {
        let room = self.logical().width - 2.0 * self.margin() + look::GRID_GAP;
        ((room / (look::LIBRARY_COVER_MIN + look::GRID_GAP)).floor() as usize).max(1)
    }

    /// A cover of the grid: its width, the height of its picture.
    pub fn library_cover(&self) -> (f32, f32) {
        let columns = self.columns() as f32;
        let width = (self.logical().width - 2.0 * self.margin() - (columns - 1.0) * look::GRID_GAP)
            / columns;
        (width, width * look::COVER_RATIO)
    }

    /// The rows of « Bibliothèque »: its bar, « Effacer la recherche » when the search finds
    /// nothing, then its lines of covers.
    pub fn library_targets(&self) -> Vec<Vec<Target>> {
        let bar = Filter::ALL.into_iter().map(Target::Filter);
        let mut rows = vec![bar.chain([Target::Sort]).collect()];
        let games = self.grid();
        if games.is_empty() && !self.search.is_empty() {
            rows.push(vec![Target::ClearSearch]);
        }
        rows.extend(
            games
                .chunks(self.columns())
                .map(|line| line.iter().map(|g| Target::Open(g.id.clone())).collect()),
        );
        rows
    }

    /// Where « Bibliothèque » opens and where B leads at its root: its first cover, or what
    /// shows when there is none.
    pub fn library_top(&self) -> Focus {
        Focus::at(BAR + 1, 0).clamp(&self.rows())
    }

    /// ⧉ or F3: the focus on the bar, on the filter chosen; from the bar, back to the grid.
    pub(super) fn sort_and_filter(&mut self) -> Task<Message> {
        if self.screen != Screen::Tab(Tab::Library) {
            return Task::none();
        }
        self.focus = if self.focus.row == BAR {
            self.library_top()
        } else {
            let chosen = Filter::ALL.iter().position(|f| *f == self.filter);
            Focus::at(BAR, chosen.unwrap_or(0))
        };
        self.focus_changed()
    }

    /// A filter, « Trier par » or « Effacer la recherche » chosen.
    pub(super) fn bar_chosen(&mut self, target: Target) -> Task<Message> {
        match target {
            Target::Filter(filter) => self.filter = filter,
            Target::Sort => self.sort = self.sort.next(),
            Target::ClearSearch => {
                self.search.clear();
                self.focus = self.library_top();
            }
            _ => return Task::none(),
        }
        self.focus = self.focus.clamp(&self.rows());
        self.focus_changed()
    }

    /// Y, Ctrl + F or the header's field: « Bibliothèque », where the results show, the
    /// on-screen keyboard when a controller was used last. A search already typed goes on, and
    /// where it started is kept to give back.
    pub(super) fn open_search(&mut self) -> Task<Message> {
        if self.search.is_empty() {
            self.search_from = (self.screen.clone(), self.focus, self.last_tab);
        }
        let library = Screen::Tab(Tab::Library);
        let shown = if self.screen == library {
            Task::none()
        } else {
            self.show(library)
        };
        let mut keyboard = Keyboard::new(&self.search, false);
        keyboard.onscreen = self.input.now.marks();
        self.keyboard = Some(keyboard);
        Task::batch([shown, self.keyboard_typed(Outcome::Typed)])
    }

    /// Text of a physical keyboard: typed into the search, the on-screen keyboard gone; at the
    /// top level a letter or a digit starts the search.
    pub(super) fn search_typed(&mut self, text: &str) -> Task<Message> {
        if self.keyboard.is_none() {
            let free = matches!(self.screen, Screen::Tab(_))
                && self.sheet.is_none()
                && self.account_menu.is_none()
                && self.menu.is_none()
                && self.onboarding.is_none()
                && self.connecting.is_none()
                && self.discord_panel != quick::Panel::Shown;
            if !free || !text.chars().any(char::is_alphanumeric) {
                return Task::none();
            }
            let _ = self.open_search();
        }
        let Some(keyboard) = &mut self.keyboard else {
            return Task::none();
        };
        keyboard.onscreen = false;
        keyboard.type_text(text);
        self.keyboard_typed(Outcome::Typed)
    }

    /// A press while the search is typed. With a controller the focus moves on the keys, A
    /// types, X erases, Y types a space, ≡ shows the results. A physical keyboard's keys drop
    /// the on-screen keyboard: Enter or Down shows the results, Backspace erases. B cancels.
    pub(super) fn keyboard_press(&mut self, press: Press) -> Task<Message> {
        let Some(keyboard) = &mut self.keyboard else {
            return Task::none();
        };
        keyboard.onscreen = self.input.now.marks();
        let onscreen = keyboard.onscreen;
        let outcome = match press {
            Press::Move(direction) if onscreen => {
                keyboard.focus = keyboard.focus.moved(&Keyboard::rows(), direction);
                self.focus = keyboard.focus;
                self.motion.focus_moved();
                return Task::none();
            }
            Press::Move(Direction::Down) | Press::Select if !onscreen => Outcome::Done,
            Press::Select => match keyboard.key(keyboard.focus) {
                Some(key) => keyboard.press(key),
                None => Outcome::Typed,
            },
            Press::Options | Press::Erase => keyboard.press(osk::Key::Backspace),
            Press::Search if onscreen => keyboard.press(osk::Key::Space),
            Press::Menu => Outcome::Done,
            Press::Back => return self.cancel_search(),
            _ => Outcome::Typed,
        };
        self.keyboard_typed(outcome)
    }

    /// After the text changed: the library filtered; once done, its results as the grid, the
    /// focus on the first.
    pub(super) fn keyboard_typed(&mut self, outcome: Outcome) -> Task<Message> {
        let Some(keyboard) = &self.keyboard else {
            return Task::none();
        };
        self.search = keyboard.text.trim().to_owned();
        if keyboard.onscreen && outcome == Outcome::Typed {
            self.focus = keyboard.focus;
            return Task::none();
        }
        if outcome == Outcome::Done {
            self.keyboard = None;
        }
        self.focus = self.library_top();
        self.focus_changed()
    }

    /// « Annuler », or B over the results: the text cleared, the screen and the focus where the
    /// search started given back.
    pub(super) fn cancel_search(&mut self) -> Task<Message> {
        self.keyboard = None;
        self.search.clear();
        let (screen, focus, tab) = self.search_from.clone();
        let shown = self.show_at(screen, focus);
        self.last_tab = tab;
        shown
    }
}

#[cfg(test)]
mod tests {
    use games::source::{Progress, Status};
    use sherlock_ui::games::Button;

    use super::*;
    use crate::app::tests::{app, id};
    use crate::view::library::Tone;

    fn names(app: &App) -> Vec<String> {
        app.grid().iter().map(|g| g.name.clone()).collect()
    }

    #[test]
    fn the_columns_follow_the_width() {
        let mut app = app();
        for (size, columns) in [
            ((1280.0, 720.0), 6),
            ((1440.0, 900.0), 7),
            ((1920.0, 1080.0), 7),
            ((3840.0, 2160.0), 9),
        ] {
            app.screen_size = iced::Size::new(size.0, size.1);
            assert_eq!(app.columns(), columns, "{size:?}");
            let (width, height) = app.library_cover();
            assert!(width >= look::LIBRARY_COVER_MIN && height == width * 1.5);
        }
        let _ = app.update(Message::Press(Press::Next));
        let rows = app.targets();
        assert_eq!(rows[BAR].len(), 4, "three filters and the sort");
        assert_eq!(rows[1].len(), 9);
        assert_eq!(rows[2].len(), 3, "twelve games");
    }

    #[test]
    fn the_bar_filters_and_sorts() {
        let mut app = app();
        let _ = app.update(Message::Press(Press::Next));
        assert_eq!(
            app.focused(),
            Some(Target::Open(id(1))),
            "on the first cover"
        );
        assert!(hinted(&app).contains(&(Button::View, t::HINT_SORT)));
        // Up from the first line, or ⧉: the bar, on the filter chosen.
        let _ = app.update(Message::Press(Press::Move(Direction::Up)));
        assert_eq!(app.focused(), Some(Target::Filter(Filter::All)));
        assert!(!hinted(&app).contains(&(Button::View, t::HINT_SORT)));
        let _ = app.update(Message::Press(Press::View));
        assert_eq!(app.focused(), Some(Target::Open(id(1))));
        let _ = app.update(Message::Press(Press::View));
        let _ = app.update(Message::Press(Press::Move(Direction::Right)));
        let _ = app.update(Message::Press(Press::Select));
        assert_eq!(names(&app), ["Jeu 1", "Jeu 2", "Jeu 3", "Jeu 4"]);
        assert_eq!(app.focused(), Some(Target::Filter(Filter::Installed)));
        let _ = app.update(Message::Activate(Target::Filter(Filter::Favorites)));
        assert!(app.grid().is_empty());
        assert_eq!(app.targets().len(), 1, "only the bar");
        app.favorites = vec![id(9)];
        assert_eq!(names(&app), ["Jeu 9"]);
        // « Trier par »: by name, by size, by play time, then the last played again.
        let _ = app.update(Message::Activate(Target::Filter(Filter::All)));
        let _ = app.update(Message::Activate(Target::Sort));
        assert_eq!(app.sort, Sort::Name);
        assert_eq!(&names(&app)[..4], ["Jeu 1", "Jeu 10", "Jeu 11", "Jeu 12"]);
        app.full.games[2].size = Some(80_000_000_000);
        let _ = app.update(Message::Activate(Target::Sort));
        assert_eq!(names(&app)[0], "Jeu 3");
        let _ = app.update(Message::Activate(Target::Sort));
        assert_eq!(&names(&app)[..4], ["Jeu 4", "Jeu 3", "Jeu 2", "Jeu 1"]);
        let _ = app.update(Message::Activate(Target::Sort));
        assert_eq!(app.sort, Sort::LastPlayed);
        assert_eq!(&names(&app)[..2], ["Jeu 1", "Jeu 2"]);
        // B on the bar: back to the first cover.
        let _ = app.update(Message::Press(Press::Back));
        assert_eq!(app.focused(), Some(Target::Open(id(1))));
    }

    #[test]
    fn the_count_agrees_with_its_numbers() {
        use sherlock_ui::i18n::{Language, set_thread_language};
        set_thread_language(Some(Language::French));
        let count = |count: usize, installed: usize| {
            sherlock_ui::t!("games-library-count", count = count, installed = installed)
        };
        assert_eq!(count(1, 1), "1 jeu, 1 installé");
        assert_eq!(count(14, 8), "14 jeux, 8 installés");
        assert_eq!(count(3, 0), "3 jeux, 0 installé");
        set_thread_language(None);
    }

    fn hinted(app: &App) -> Vec<(Button, Tr)> {
        app.hints().iter().map(|h| (h.button, h.words)).collect()
    }

    #[test]
    fn a_cover_says_its_state_only_when_there_is_one() {
        let mut app = app();
        let state = |app: &App, n: u32| {
            let game = app.game(&id(n)).expect("listed").clone();
            app.cover_state(&game)
        };
        let ready = state(&app, 1);
        assert_eq!((ready.line, ready.bar, ready.dimmed), (None, None, false));
        let owned = state(&app, 9);
        assert_eq!(owned.line.as_deref(), Some(t::COVER_NOT_INSTALLED.get()));
        assert!(owned.dimmed);
        app.quick.running = Some(id(2));
        assert_eq!(state(&app, 2).tone, Tone::Running);
        let downloading = state(&app, 5);
        let percent = sherlock_ui::t!("games-percent", value = 25);
        assert_eq!(downloading.line, Some(percent));
        assert_eq!(downloading.bar, Some((0.25, false)));
        assert!(!downloading.dimmed);
        let progress = |status| Progress {
            status,
            done: 40,
            total: 100,
        };
        app.quick.downloads = vec![
            (id(3), progress(Status::Queued)),
            (id(4), progress(Status::Damaged)),
            (id(5), progress(Status::Paused)),
            (id(6), progress(Status::Validating)),
        ];
        assert_eq!(state(&app, 3).line.as_deref(), Some(t::COVER_UPDATE.get()));
        assert_eq!(state(&app, 4).tone, Tone::Warning);
        assert_eq!(state(&app, 5).bar, Some((0.4, true)), "grey while paused");
        assert_eq!(state(&app, 6).line.as_deref(), Some(t::VALIDATING.get()));
        app.queue.push_back(id(7));
        let waiting = state(&app, 7);
        assert_eq!(waiting.line.as_deref(), Some(t::QUEUED.get()));
        assert!(waiting.dimmed);
    }

    #[test]
    fn typing_searches_without_the_on_screen_keyboard() {
        let mut app = app();
        // A letter typed on the home: « Bibliothèque » filtered, no on-screen keyboard.
        let _ = app.update(Message::Typed("j".into()));
        let _ = app.update(Message::Typed("eu 1".into()));
        assert_eq!(app.screen, Screen::Tab(Tab::Library));
        assert!(app.keyboard.as_ref().is_some_and(|k| !k.onscreen));
        assert_eq!(names(&app), ["Jeu 1", "Jeu 10", "Jeu 11", "Jeu 12"]);
        assert_eq!(app.targets()[1].len(), 4, "the grid, not the keys");
        assert_eq!(
            hinted(&app),
            [(Button::South, t::HINT_RESULTS), (Button::East, t::CANCEL)]
        );
        let _ = app.update(Message::Key(Press::Erase));
        let _ = app.update(Message::Typed("2".into()));
        // Enter: the results, focus on the first; B clears and goes back to the home.
        let _ = app.update(Message::Key(Press::Select));
        assert!(app.keyboard.is_none());
        assert_eq!(app.search, "jeu 2");
        assert_eq!(app.focused(), Some(Target::Open(id(2))));
        assert!(hinted(&app).contains(&(Button::East, t::CLEAR_SEARCH)));
        let _ = app.update(Message::Key(Press::Back));
        assert!(app.search.is_empty());
        assert_eq!(app.screen, Screen::Tab(Tab::Home));
        assert_eq!(app.focused(), Some(Target::Play(id(1))));
        // Nothing found: « Effacer la recherche ».
        let _ = app.update(Message::Typed("xyz".into()));
        let _ = app.update(Message::Key(Press::Move(Direction::Down)));
        assert_eq!(app.focused(), Some(Target::ClearSearch));
        let _ = app.update(Message::Key(Press::Select));
        assert!(app.search.is_empty() && app.grid().len() == 12);
        assert_eq!(app.screen, Screen::Tab(Tab::Library));
        // Not over a sheet, nor one level down.
        let _ = app.update(Message::Activate(Target::Open(id(3))));
        let _ = app.update(Message::Typed("a".into()));
        assert!(app.keyboard.is_none() && app.search.is_empty());
    }

    #[test]
    fn a_controller_types_on_the_keys_and_leaving_clears_the_search() {
        let mut app = app();
        // Y: the on-screen keyboard, the focus on its keys.
        let _ = app.update(Message::Press(Press::Search));
        assert!(app.keyboard.as_ref().is_some_and(|k| k.onscreen));
        assert_eq!(app.targets().len(), osk::LAYOUT.len());
        let _ = app.update(Message::Activate(Target::Key(1, 1)));
        assert_eq!(app.search, "z");
        // A physical keyboard's letter: the keys leave; a controller's press brings them back.
        let _ = app.update(Message::Typed("u".into()));
        assert!(app.keyboard.as_ref().is_some_and(|k| !k.onscreen));
        let _ = app.update(Message::Press(Press::Options));
        assert!(app.keyboard.as_ref().is_some_and(|k| k.onscreen));
        assert_eq!(app.search, "z", "X erases");
        let _ = app.update(Message::Press(Press::Options));
        let _ = app.update(Message::Typed("jeu".into()));
        let _ = app.update(Message::Press(Press::Search));
        assert_eq!(
            app.keyboard.as_ref().map(|k| k.text.as_str()),
            Some("jeu "),
            "Y: a space"
        );
        let _ = app.update(Message::Typed("1".into()));
        // ≡: the results as the grid.
        let _ = app.update(Message::Press(Press::Menu));
        assert!(app.keyboard.is_none());
        assert_eq!(app.focused(), Some(Target::Open(id(1))));
        // A game's page and back: the search is kept; another section: it is cleared.
        let _ = app.update(Message::Press(Press::Select));
        let _ = app.update(Message::Press(Press::Back));
        assert_eq!(app.search, "jeu 1");
        let _ = app.update(Message::Press(Press::Previous));
        assert!(app.search.is_empty());
        let _ = app.update(Message::Press(Press::Next));
        assert_eq!(app.grid().len(), 12);
    }
}
