//! The input model of the game mode (lot J-35, `docs/design/game-mode-ux.md` section 4): the
//! input used last (a controller, the keyboard or the pointer) and the keyboard's map onto the
//! controller's buttons.

use std::time::{Duration, Instant};

use iced::keyboard::{Key, Modifiers, key::Named};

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
        assert!(!used.now.rings());
        used.used(Input::Controller, false, t0);
        used.unplugged(t0);
        assert_eq!(used.now, Input::Keyboard, "no mark without a controller");
    }
}
