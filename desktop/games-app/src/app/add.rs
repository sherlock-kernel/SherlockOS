//! « Ajouter un jeu » (lot G-10), a page of the « Menu » panel: « Programme » opens the
//! desktop's file chooser (`crate::chooser`) and proposes a name, « Nom » opens the on-screen
//! keyboard beside the panel (a physical keyboard types into it too), « Image » chooses a cover,
//! « Ajouter le jeu » adds it to the list of `games::source::manual`, off the interface's
//! thread. The game then shows in the library; « Retirer de la bibliothèque », in its
//! « Options », takes it out again.

use std::path::PathBuf;

use games::source::{Id, manual};
use iced::Task;
use sherlock_ui::games::text as t;

use super::accounts::{Action, Line, Page};
use super::{App, Message, Screen};
use crate::focus::Focus;
use crate::input::Input;
use crate::notice::{self, Failure};
use crate::osk::{self, Keyboard};
use crate::pad::Press;

/// What the page holds until the game is added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub program: Option<PathBuf>,
    pub name: String,
    pub cover: Option<PathBuf>,
    /// The name proposed for the program chosen: replaced by the next one unless typed over.
    proposed: Option<String>,
    /// The keyboard of the name, while it is typed.
    pub keyboard: Option<Keyboard>,
}

impl Draft {
    pub fn ready(&self) -> bool {
        self.program.is_some() && !self.name.trim().is_empty()
    }
}

/// What the file chooser was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Program,
    Cover,
}

/// A file chosen, with the name it proposes (a program's); `None` when the user cancelled.
pub type Picked = Result<Option<(PathBuf, Option<String>)>, Failure>;

impl App {
    /// The page's draft, while it shows.
    pub fn draft(&self) -> Option<&Draft> {
        self.account_menu
            .as_ref()
            .filter(|m| m.page == Page::Add)
            .map(|m| &m.draft)
    }

    fn draft_mut(&mut self) -> Option<&mut Draft> {
        self.account_menu
            .as_mut()
            .filter(|m| m.page == Page::Add)
            .map(|m| &mut m.draft)
    }

    /// The name's keyboard is open.
    pub fn naming(&self) -> bool {
        self.draft().is_some_and(|d| d.keyboard.is_some())
    }

    /// The rows of the page.
    pub(super) fn add_lines(&self) -> Vec<Line> {
        let ready = self.draft().is_some_and(Draft::ready);
        vec![
            Line::Item(Action::AddProgram, true),
            Line::Item(Action::AddName, true),
            Line::Item(Action::AddCover, true),
            Line::Item(Action::AddConfirm, ready),
            Line::Help(t::ADD_HELP),
        ]
    }

    /// A row of the page chosen.
    pub(super) fn add_action(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::AddProgram => self.choose(Pick::Program),
            Action::AddCover => self.choose(Pick::Cover),
            Action::AddName => {
                let onscreen = self.input.now.marks();
                if let Some(draft) = self.draft_mut() {
                    let mut keyboard = Keyboard::new(&draft.name, false);
                    keyboard.onscreen = onscreen;
                    draft.keyboard = Some(keyboard);
                }
                self.focus = Focus::at(1, 0);
                Task::none()
            }
            Action::AddConfirm => self.add_game(),
            _ => Task::none(),
        }
    }

    /// Asks the desktop's file chooser for the program or the cover, off the interface's thread.
    fn choose(&self, pick: Pick) -> Task<Message> {
        let places = self.places.clone();
        let (title, filter) = match pick {
            Pick::Program => (
                t::ADD_CHOOSE_PROGRAM,
                crate::chooser::programs(t::ADD_PROGRAMS.get()),
            ),
            Pick::Cover => (
                t::ADD_CHOOSE_COVER,
                crate::chooser::images(t::ADD_IMAGES.get()),
            ),
        };
        let title = title.get().to_owned();
        Task::perform(
            async move {
                let chosen = crate::chooser::choose(title, filter)
                    .await
                    .map_err(|error| notice::failed(Failure::Chooser, &error))?;
                let Some(path) = chosen else {
                    return Ok(None);
                };
                if pick == Pick::Cover {
                    return Ok(Some((path, None)));
                }
                let places = places.ok_or(Failure::AddGame)?;
                let (_, _, _, name) = manual::program_of(&places, &path)
                    .map_err(|error| notice::failed(Failure::AddGame, &error))?;
                Ok(Some((path, Some(name))))
            },
            move |picked| Message::Picked(pick, picked),
        )
    }

    /// The file chosen: the program and the name it proposes, or the cover.
    pub(super) fn picked(&mut self, pick: Pick, picked: Picked) -> Task<Message> {
        let chosen = match picked {
            Ok(chosen) => chosen,
            Err(failure) => return self.fail(failure),
        };
        let Some((path, proposed)) = chosen else {
            return Task::none();
        };
        let Some(draft) = self.draft_mut() else {
            return Task::none();
        };
        match pick {
            Pick::Program => {
                if draft.name.is_empty() || draft.proposed.as_ref() == Some(&draft.name) {
                    draft.name = proposed.clone().unwrap_or_default();
                }
                draft.proposed = proposed;
                draft.program = Some(path);
            }
            Pick::Cover => draft.cover = Some(path),
        }
        Task::none()
    }

    /// « Ajouter le jeu »: the game written in the list, off the interface's thread.
    fn add_game(&mut self) -> Task<Message> {
        let (Some(draft), Some(places)) = (self.draft(), self.places.clone()) else {
            return Task::none();
        };
        let (Some(program), name, cover) = (
            draft.program.clone(),
            draft.name.clone(),
            draft.cover.clone(),
        ) else {
            return Task::none();
        };
        Task::perform(
            async move {
                manual::add(&places, &program, &name, cover.as_deref())
                    .map(|id| (id, name))
                    .map_err(|error| notice::failed(Failure::AddGame, &error))
            },
            Message::Added,
        )
    }

    /// The game added: the panel closes, the library is read again, the source found if it
    /// is the first game added by hand.
    pub(super) fn added(&mut self, result: Result<(Id, String), Failure>) -> Task<Message> {
        let (id, name) = match result {
            Ok(added) => added,
            Err(failure) => return self.fail(failure),
        };
        tracing::info!(game = id.as_str(), "a game added by hand");
        self.account_menu = None;
        if !self.sources.iter().any(|s| s.key() == manual::KEY) {
            self.sources = super::discover(self.places.as_ref(), &self.offload);
        }
        let shown = self.show(Screen::Tab(super::Tab::Library));
        let said = self.say(sherlock_ui::t!("games-added", game = name.as_str()));
        Task::batch([shown, said, self.load()])
    }

    /// A press while the name is typed: the cross and A on the keys, X erases, Y types a space,
    /// ≡ (or Enter on a physical keyboard) keeps it, B leaves it as it was.
    pub(super) fn naming_press(&mut self, press: Press) -> Task<Message> {
        let physical = self.input.now == Input::Keyboard;
        let Some(keyboard) = self.draft_mut().and_then(|d| d.keyboard.as_mut()) else {
            return Task::none();
        };
        let outcome = match press {
            Press::Move(direction) => {
                keyboard.focus = keyboard.focus.moved(&Keyboard::rows(), direction);
                let focus = keyboard.focus;
                self.focus = focus;
                self.motion.focus_moved();
                return Task::none();
            }
            Press::Select if physical => osk::Outcome::Done,
            Press::Select => match keyboard.key(keyboard.focus) {
                Some(key) => keyboard.press(key),
                None => osk::Outcome::Typed,
            },
            Press::Options | Press::Erase => keyboard.press(osk::Key::Backspace),
            Press::Search => keyboard.press(osk::Key::Space),
            Press::Menu => osk::Outcome::Done,
            Press::Back => return self.naming_done(false),
            _ => osk::Outcome::Typed,
        };
        if outcome == osk::Outcome::Done {
            return self.naming_done(true);
        }
        Task::none()
    }

    /// A key of the name's keyboard clicked or chosen.
    pub(super) fn naming_key(&mut self, row: usize, column: usize) -> Task<Message> {
        let Some(keyboard) = self.draft_mut().and_then(|d| d.keyboard.as_mut()) else {
            return Task::none();
        };
        keyboard.focus = Focus::at(row, column);
        let outcome = match keyboard.key(keyboard.focus) {
            Some(key) => keyboard.press(key),
            None => osk::Outcome::Typed,
        };
        if outcome == osk::Outcome::Done {
            return self.naming_done(true);
        }
        Task::none()
    }

    /// Text of a physical keyboard, typed into the name.
    pub(super) fn naming_typed(&mut self, text: &str) {
        if let Some(keyboard) = self.draft_mut().and_then(|d| d.keyboard.as_mut()) {
            keyboard.onscreen = false;
            keyboard.type_text(text);
        }
    }

    /// The keyboard closed, its text kept as the name when `keep`, the focus back on « Nom ».
    fn naming_done(&mut self, keep: bool) -> Task<Message> {
        if let Some(draft) = self.draft_mut()
            && let Some(keyboard) = draft.keyboard.take()
            && keep
        {
            draft.name = manual::clean_name(&keyboard.text).unwrap_or_default();
        }
        self.focus = Focus::at(1, 0).clamp(&self.rows());
        self.motion.focus_moved();
        Task::none()
    }
}
