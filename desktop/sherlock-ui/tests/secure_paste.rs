//! A password field takes a paste (lot Q-288): Ctrl+V and the middle button bring the
//! clipboard's text into a secure field, as into any other; Ctrl+C and Ctrl+X never take its
//! text out, nor does a selection made in it reach the primary selection.

use iced::advanced::clipboard::{Clipboard, Kind};
use iced::advanced::renderer::Headless as _;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::column;
use iced::{Event, Point, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};
use sherlock_ui::component as ui;
use sherlock_ui::primary::primary;
use sherlock_ui::typography;

const SIZE: Size = Size::new(300.0, 80.0);
const INSIDE: Point = Point::new(150.0, 16.0);

/// A clipboard that keeps what is written, by kind.
#[derive(Default)]
struct Kept {
    standard: Option<String>,
    primary: Option<String>,
}

impl Clipboard for Kept {
    fn read(&self, kind: Kind) -> Option<String> {
        match kind {
            Kind::Standard => self.standard.clone(),
            Kind::Primary => self.primary.clone(),
        }
    }

    fn write(&mut self, kind: Kind, contents: String) {
        match kind {
            Kind::Standard => self.standard = Some(contents),
            Kind::Primary => self.primary = Some(contents),
        }
    }
}

fn typed(value: String) -> String {
    value
}

/// Sherlock's password field of `value` at the top of a window wrapped by `primary`, as the
/// bar's Wi-Fi menu and Control Room's pages are; the messages it sends after `events`.
fn run(value: &str, events: &[Event], clipboard: &mut Kept) -> Vec<String> {
    let Some(mut renderer) = iced::futures::executor::block_on(iced::Renderer::new(
        typography::ui(),
        iced::Pixels(typography::ui_size()),
        Some("tiny-skia"),
    )) else {
        panic!("tiny-skia starts without a screen");
    };
    let field = ui::text_field("Mot de passe", value, Some(typed)).secure(true);
    let view = primary(column![field]);
    let mut ui = UserInterface::build(view, SIZE, Cache::default(), &mut renderer);
    let mut messages = Vec::new();
    for event in events {
        let _ = ui.update(
            std::slice::from_ref(event),
            mouse::Cursor::Available(INSIDE),
            &mut renderer,
            clipboard,
            &mut messages,
        );
    }
    messages
}

fn left(pressed: bool) -> Event {
    Event::Mouse(if pressed {
        mouse::Event::ButtonPressed(mouse::Button::Left)
    } else {
        mouse::Event::ButtonReleased(mouse::Button::Left)
    })
}

fn physical() -> keyboard::key::Physical {
    keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified)
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: physical(),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

fn release(key: Key, modifiers: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::KeyReleased {
        key: key.clone(),
        modified_key: key,
        physical_key: physical(),
        location: keyboard::Location::Standard,
        modifiers,
    })
}

/// Ctrl + `letter`, pressed and released, Ctrl held around it.
fn ctrl(letter: &str) -> Vec<Event> {
    let key = Key::Character(letter.into());
    vec![
        Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::CTRL)),
        press(key.clone(), Modifiers::CTRL),
        release(key, Modifiers::CTRL),
        Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::empty())),
    ]
}

/// A click in the field, then `then`.
fn focused(then: Vec<Event>) -> Vec<Event> {
    let mut events = vec![left(true), left(false)];
    events.extend(then);
    events
}

#[test]
fn ctrl_v_pastes_into_a_password_field() {
    let mut clipboard = Kept {
        standard: Some(String::from("correct horse")),
        ..Kept::default()
    };
    let messages = run("", &focused(ctrl("v")), &mut clipboard);
    assert_eq!(
        messages.last().map(String::as_str),
        Some("correct horse"),
        "{messages:?}"
    );
}

#[test]
fn the_middle_button_pastes_into_a_password_field() {
    let mut clipboard = Kept {
        primary: Some(String::from("battery staple")),
        ..Kept::default()
    };
    let middle = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle));
    let messages = run("", &[middle], &mut clipboard);
    assert_eq!(
        messages.last().map(String::as_str),
        Some("battery staple"),
        "{messages:?}"
    );
}

#[test]
fn a_password_field_never_copies_nor_cuts_out() {
    let mut clipboard = Kept::default();
    let mut then = Vec::new();
    // Everything selected, with the keyboard and then with Shift+Home.
    then.extend(ctrl("a"));
    then.extend(ctrl("c"));
    then.extend(ctrl("x"));
    then.push(press(Key::Named(Named::End), Modifiers::empty()));
    then.push(release(Key::Named(Named::End), Modifiers::empty()));
    then.push(Event::Keyboard(keyboard::Event::ModifiersChanged(
        Modifiers::SHIFT,
    )));
    then.push(press(Key::Named(Named::Home), Modifiers::SHIFT));
    then.push(release(Key::Named(Named::Home), Modifiers::SHIFT));
    let messages = run("hunter2", &focused(then), &mut clipboard);
    assert_eq!(
        clipboard.standard, None,
        "Ctrl+C or Ctrl+X copied the password"
    );
    assert_eq!(
        clipboard.primary, None,
        "the selection reached the primary selection"
    );
    assert!(
        messages.iter().all(|m| m == "hunter2"),
        "Ctrl+X cut the password: {messages:?}"
    );
}
