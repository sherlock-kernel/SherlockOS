//! The input model of the game mode (lot J-35, `docs/design/game-mode-ux.md` section 4): the
//! input used last (a controller, the keyboard or the pointer), the keyboard's map onto the
//! controller's buttons, and the hint bar computed from the focused part, drawn with the
//! controller's marks or with key caps after the input used last.

use std::time::{Duration, Instant};

use iced::keyboard::{Key, Modifiers, key::Named};
use sherlock_ui::games::{Button, text as t};
use sherlock_ui::i18n::Tr;

use crate::app::{App, Screen, Tab, Target};
use crate::focus::Direction;
use crate::pad::Press;

/// The marks cross-fade over this when the input changes.
pub const FADE: Duration = sherlock_ui::motion::GLYPH_FADE;

/// The kind of input used last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Input {
    /// A controller, of the family `App::kind` says: its marks, the focus ring.
    Controller,
    /// The keyboard: key caps, the focus ring.
    #[default]
    Keyboard,
    /// The pointer: key caps, no focus ring until a key or a button is pressed.
    Pointer,
}

impl Input {
    /// Whether the hints draw a controller's marks rather than key caps.
    pub fn marks(self) -> bool {
        self == Self::Controller
    }

    /// Whether the focused part shows its ring.
    pub fn rings(self) -> bool {
        self != Self::Pointer
    }
}

/// The input used last, the one before it and since when, for the marks' cross-fade.
#[derive(Debug, Clone, Copy, Default)]
pub struct Used {
    pub now: Input,
    pub before: Input,
    at: Option<Instant>,
    /// An input was used: a controller plugged in later does not take the marks.
    touched: bool,
}

impl Used {
    /// `input` used at `at`. The marks never change while a button is `held`.
    pub fn used(&mut self, input: Input, held: bool, at: Instant) {
        self.touched = true;
        if !held {
            self.switch(input, at);
        }
    }

    /// A controller plugged in: its marks, as long as nothing was used yet (at start, a
    /// controller if one is connected, the keyboard otherwise).
    pub fn plugged(&mut self, at: Instant) {
        if !self.touched {
            self.switch(Input::Controller, at);
        }
    }

    /// The last controller gone: key caps, no mark of a controller that is not there.
    pub fn unplugged(&mut self, at: Instant) {
        if self.now == Input::Controller {
            self.switch(Input::Keyboard, at);
        }
    }

    fn switch(&mut self, input: Input, at: Instant) {
        if input != self.now {
            self.before = self.now;
            self.now = input;
            self.at = Some(at);
        }
    }

    /// How far the cross-fade from `before` to `now` is at `now`, from 0 to 1.
    pub fn fade(&self, now: Instant) -> f32 {
        self.at
            .map_or(1.0, |at| crate::motion::progress(at, FADE, now))
    }
}

/// What a key asks, after the map of section 4: the arrows move, Enter is A, Escape and
/// Backspace are B, F2 and the Menu key are X, Ctrl + F is Y, F10 is ≡, F3 is ⧉, Tab and
/// Shift + Tab are RB and LB, the page keys are LT and RT, Home and End the ends of the list.
/// Space and the letters are typed (`None`): the caller types them, or takes Space as A.
pub fn key(key: Key<&str>, modifiers: Modifiers) -> Option<Press> {
    Some(match key {
        Key::Named(Named::ArrowUp) => Press::Move(Direction::Up),
        Key::Named(Named::ArrowDown) => Press::Move(Direction::Down),
        Key::Named(Named::ArrowLeft) => Press::Move(Direction::Left),
        Key::Named(Named::ArrowRight) => Press::Move(Direction::Right),
        Key::Named(Named::Enter) => Press::Select,
        Key::Named(Named::Escape) => Press::Back,
        Key::Named(Named::Backspace) => Press::Erase,
        Key::Named(Named::F2 | Named::ContextMenu) => Press::Options,
        Key::Named(Named::F10) => Press::Menu,
        Key::Named(Named::F3) => Press::View,
        Key::Named(Named::Tab) if modifiers.shift() => Press::Previous,
        Key::Named(Named::Tab) => Press::Next,
        Key::Named(Named::PageUp) => Press::PageUp,
        Key::Named(Named::PageDown) => Press::PageDown,
        Key::Named(Named::Home) => Press::First,
        Key::Named(Named::End) => Press::Last,
        Key::Character(c) if modifiers.control() && c.eq_ignore_ascii_case("f") => Press::Search,
        _ => return None,
    })
}

/// Whether a key's text is typed: not with Ctrl, Alt or Super held.
pub fn typed(key: &Key<&str>, modifiers: Modifiers) -> bool {
    matches!(key, Key::Character(_) | Key::Named(Named::Space))
        && !(modifiers.control() || modifiers.alt() || modifiers.logo())
}

/// One hint of the bar: the button, what it does here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hint {
    pub button: Button,
    pub words: Tr,
}

const fn hint(button: Button, words: Tr) -> Hint {
    Hint { button, words }
}

impl App {
    /// The hints of the main window, computed from the focused part, the main one first. A
    /// button that would do nothing here has no hint.
    pub fn hints(&self) -> Vec<Hint> {
        use Button::*;
        if let Some(keyboard) = &self.keyboard {
            return if keyboard.onscreen {
                vec![
                    hint(South, t::HINT_TYPE),
                    hint(West, t::HINT_ERASE),
                    hint(North, t::KEY_SPACE),
                    hint(Start, t::HINT_RESULTS),
                    hint(East, t::CANCEL),
                ]
            } else {
                // A physical keyboard types its letters: Enter shows the results.
                vec![hint(South, t::HINT_RESULTS), hint(East, t::CANCEL)]
            };
        }
        // « Revenir au bureau ? » (lot J-48): B stays.
        if self.leave.is_some() {
            let main = if self.holding_needed() {
                t::HINT_HOLD
            } else {
                t::HINT_SELECT
            };
            return vec![hint(South, main), hint(East, t::LEAVE_STAY)];
        }
        // The launch screen (lot J-44): its buttons, or B to cancel the wait.
        if let Some(launch) = &self.launch {
            return if launch.choosing() {
                vec![hint(South, t::HINT_SELECT), hint(East, t::HINT_BACK)]
            } else {
                vec![hint(East, t::LAUNCH_CANCEL)]
            };
        }
        // Sherlock's sheet (lot J-51): its hints follow his answer and the fix running.
        if self.sheet == Some(crate::app::Sheet::Sherlock) {
            return self.sherlock_hints();
        }
        if self.naming() {
            return if self.input.now.marks() {
                // The panel's width holds three, as under a Wi-Fi password's keyboard.
                vec![
                    hint(South, t::HINT_TYPE),
                    hint(Start, t::HINT_DONE),
                    hint(East, t::CANCEL),
                ]
            } else {
                vec![hint(South, t::HINT_DONE), hint(East, t::CANCEL)]
            };
        }
        if let Some(menu) = &self.account_menu {
            let back = if menu.page == crate::app::accounts::Page::Main {
                t::HINT_CLOSE
            } else {
                t::HINT_BACK
            };
            // « Éteindre » is held: the hint says so (lot J-53).
            let main = if self.holding_needed() {
                t::HINT_HOLD
            } else {
                t::HINT_SELECT
            };
            if self.closes_discord() {
                return vec![
                    hint(South, main),
                    hint(West, t::DISCORD_CLOSE),
                    hint(East, back),
                ];
            }
            return vec![hint(South, main), hint(East, back)];
        }
        if let Some(options) = &self.options {
            let back = if options.page == crate::app::options::Page::Main {
                t::HINT_CLOSE
            } else {
                t::HINT_BACK
            };
            return vec![hint(South, t::HINT_SELECT), hint(East, back)];
        }
        if self.holding_needed() {
            // « Quitter le jeu » on the home's hero: B does nothing there.
            if self.focused() == Some(Target::Quit) {
                return vec![
                    hint(South, t::HINT_HOLD),
                    hint(North, t::SEARCH),
                    hint(Start, t::HINT_MENU),
                ];
            }
            return vec![hint(South, t::HINT_HOLD), hint(East, t::HINT_BACK)];
        }
        if self.banner_focus {
            return vec![hint(South, t::HINT_SELECT), hint(East, t::HINT_BACK)];
        }
        let focused = self.focused();
        let mut hints = Vec::new();
        let main = match &focused {
            Some(Target::Play(id)) => self.play_label(id),
            Some(Target::Open(_)) => t::HINT_OPEN,
            Some(Target::Rumble(_)) => t::RUMBLE_TEST,
            Some(Target::Pair(crate::app::controllers::Pick::Device(_))) => t::PAIR_HINT,
            Some(Target::Pair(crate::app::controllers::Pick::Confirm)) => t::PAIR_CONFIRM,
            // On a page, or a download's row: what its button says (lots J-41, J-45).
            Some(target)
                if matches!(self.screen, Screen::Game(_) | Screen::Tab(Tab::Downloads)) =>
            {
                self.page_word(target).unwrap_or(t::HINT_SELECT)
            }
            Some(_) => t::HINT_SELECT,
            None => t::HINT_SELECT,
        };
        if focused.is_some() {
            hints.push(hint(South, main));
        }
        match &self.screen {
            Screen::Tab(tab) => {
                if self.options_game().is_some() {
                    hints.push(hint(West, t::HINT_OPTIONS));
                }
                hints.push(hint(North, t::SEARCH));
                let library = *tab == Tab::Library;
                if library && !matches!(focused, Some(Target::Filter(_) | Target::Sort)) {
                    hints.push(hint(View, t::HINT_SORT));
                }
                if self.pages() {
                    hints.push(hint(Triggers, t::HINT_PAGE));
                }
                // LB and RB are drawn at the ends of the header's sections.
                hints.push(hint(Start, t::HINT_MENU));
                if library && !self.search.is_empty() {
                    hints.push(hint(East, t::CLEAR_SEARCH));
                } else if !self.at_top() {
                    hints.push(hint(East, t::HINT_TOP));
                }
            }
            Screen::Game(_) if self.sheet.is_none() => {
                let targets = self.targets();
                if targets
                    .iter()
                    .flatten()
                    .any(|t| matches!(t, Target::Options(_)))
                {
                    hints.push(hint(West, t::HINT_OPTIONS));
                }
                hints.push(hint(East, self.back_label()));
            }
            Screen::Game(_) => hints.push(hint(East, t::HINT_BACK)),
            Screen::Controllers => hints.push(hint(East, self.back_label())),
            Screen::LauncherDown => hints.push(hint(East, t::LATER)),
            Screen::NoSource | Screen::SignIn => {}
        }
        hints
    }

    /// Whether LT and RT move the focus a screen: it is in a grid taller than the screen.
    pub fn pages(&self) -> bool {
        if self.screen != Screen::Tab(Tab::Library) {
            return false;
        }
        let lines = self.grid_lines();
        let start = self.grid_start();
        (start..start + lines).contains(&self.focus.row) && lines > self.grid_shown(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_keys_onto_the_buttons() {
        let none = Modifiers::empty();
        let named = |n| key(Key::Named(n), none);
        assert_eq!(named(Named::Enter), Some(Press::Select));
        assert_eq!(named(Named::Escape), Some(Press::Back));
        assert_eq!(named(Named::Backspace), Some(Press::Erase));
        assert_eq!(named(Named::F2), Some(Press::Options));
        assert_eq!(named(Named::ContextMenu), Some(Press::Options));
        assert_eq!(named(Named::F10), Some(Press::Menu));
        assert_eq!(named(Named::F3), Some(Press::View));
        assert_eq!(named(Named::Tab), Some(Press::Next));
        assert_eq!(
            key(Key::Named(Named::Tab), Modifiers::SHIFT),
            Some(Press::Previous)
        );
        assert_eq!(named(Named::PageUp), Some(Press::PageUp));
        assert_eq!(named(Named::PageDown), Some(Press::PageDown));
        assert_eq!(named(Named::Home), Some(Press::First));
        assert_eq!(named(Named::End), Some(Press::Last));
        assert_eq!(named(Named::ArrowLeft), Some(Press::Move(Direction::Left)));
        assert_eq!(
            key(Key::Character("f"), Modifiers::CTRL),
            Some(Press::Search)
        );
        // Typed, not pressed.
        assert_eq!(key(Key::Character("f"), none), None);
        assert_eq!(named(Named::Space), None);
        assert!(typed(&Key::Character("f"), none));
        assert!(typed(&Key::Named(Named::Space), none));
        assert!(!typed(&Key::Character("f"), Modifiers::CTRL));
        assert!(!typed(&Key::Named(Named::Enter), none));
    }

    #[test]
    fn the_last_input_names_the_marks() {
        let t0 = Instant::now();
        let mut used = Used::default();
        assert_eq!(used.now, Input::Keyboard, "no controller at start");
        used.plugged(t0);
        assert_eq!(
            used.now,
            Input::Controller,
            "one connected before any input"
        );
        used.used(Input::Keyboard, false, t0);
        assert_eq!(
            (used.before, used.now),
            (Input::Controller, Input::Keyboard)
        );
        assert_eq!(used.fade(t0), 0.0);
        assert_eq!(used.fade(t0 + FADE), 1.0);
        used.plugged(t0);
        assert_eq!(
            used.now,
            Input::Keyboard,
            "a controller plugged in is not used"
        );
        used.used(Input::Controller, false, t0);
        used.used(Input::Pointer, true, t0);
        assert_eq!(used.now, Input::Controller, "never while a button is held");
        used.used(Input::Pointer, false, t0);
        assert!(!used.now.rings() && !used.now.marks());
        used.used(Input::Controller, false, t0);
        used.unplugged(t0);
        assert_eq!(used.now, Input::Keyboard, "no mark without a controller");
    }
}
