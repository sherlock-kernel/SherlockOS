//! A window without a screen, for the tests of a program at the keyboard (lot UX-09, feature
//! `probe`, turned on by `[dev-dependencies]` only).
//!
//! `Probe::new(app.view(), size)` lays the interface out as iced does, with the kit's fonts.
//! `stops` lists what Tab reaches, `tab` and `focus` move the focus as the program's
//! `focus::advance` does, `press` sends a key to it. Two sweeps say what a person can do:
//! `by_keyboard` presses Enter on every stop, `by_pointer` clicks all over the window. A
//! program can be used without a pointer when the first holds everything of the second.

use std::borrow::Cow;

use iced::advanced::widget::operation::{Operation, Outcome, focusable};
use iced::keyboard::{self, Key, key::Named};
use iced::{Element, Event, Point, Size, Theme, mouse};
use iced_test::core::renderer::Headless;
use iced_test::renderer::Renderer;
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use crate::focus::{Direction, Stops};
use crate::typography;

/// The interface of a program, laid out without a screen.
pub struct Probe<'a, Message> {
    ui: UserInterface<'a, Message, Theme, Renderer>,
    renderer: Renderer,
    size: Size,
}

impl<'a, Message: 'a> Probe<'a, Message> {
    /// `view` in a window of `size`.
    pub fn new(view: impl Into<Element<'a, Message, Theme, Renderer>>, size: (f32, f32)) -> Self {
        let settings = iced::Settings {
            fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
            default_font: typography::ui(),
            default_text_size: typography::ui_size().into(),
            ..iced::Settings::default()
        };
        // The fonts of the interface, loaded once for the process as the Simulator does.
        let _ = iced_test::Simulator::<'_, (), Theme, Renderer>::with_size(
            settings,
            Size::new(10.0, 10.0),
            iced::widget::Space::new(),
        );
        let made = Renderer::new(typography::ui(), typography::ui_size().into(), None);
        #[allow(clippy::expect_used)]
        let mut renderer =
            iced::futures::executor::block_on(made).expect("a renderer without a screen");
        let size = Size::new(size.0, size.1);
        let ui = UserInterface::build(view, size, Cache::default(), &mut renderer);
        Self { ui, renderer, size }
    }

    /// Runs `operation` over the interface, and the ones it chains to.
    pub fn operate(&mut self, operation: impl Operation + 'static) {
        let mut current: Box<dyn Operation> = Box::new(operation);
        loop {
            self.ui.operate(&self.renderer, current.as_mut());
            match current.finish() {
                Outcome::Chain(next) => current = next,
                _ => return,
            }
        }
    }

    /// What Tab reaches, in its order, with what has the focus and what shows.
    pub fn stops(&mut self) -> Stops {
        let mut stops = Stops::default();
        self.ui.operate(&self.renderer, &mut stops);
        stops
    }

    /// Tab, or Shift + Tab, `steps` times: what `focus::advance` runs.
    pub fn tab(&mut self, direction: Direction, steps: usize) {
        for _ in 0..steps {
            match direction {
                Direction::Next => self.operate(focusable::focus_next::<()>()),
                Direction::Previous => self.operate(focusable::focus_previous::<()>()),
            }
        }
    }

    /// Tab until the stop at `index` has the focus. False when it never takes it.
    pub fn focus(&mut self, index: usize) -> bool {
        let count = self.stops().bounds.len();
        for _ in 0..=count + 1 {
            if self.stops().focused == Some(index) {
                return true;
            }
            self.tab(Direction::Next, 1);
        }
        false
    }

    /// What `focus::seen` runs after a move of the focus: scrolled into view.
    pub fn reveal(&mut self) {
        self.operate(crate::focus::reveal());
    }

    fn send(&mut self, events: &[Event], cursor: mouse::Cursor) -> Vec<Message> {
        let mut messages = Vec::new();
        let _ = self.ui.update(
            events,
            cursor,
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        messages
    }

    /// A key pressed and released, without a modifier: what the interface sends.
    pub fn press(&mut self, named: Named) -> Vec<Message> {
        let key = Key::Named(named);
        let physical =
            keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified);
        let pressed = Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key: physical,
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        });
        let released = Event::Keyboard(keyboard::Event::KeyReleased {
            key: key.clone(),
            modified_key: key,
            physical_key: physical,
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
        });
        self.send(&[pressed, released], mouse::Cursor::Unavailable)
    }

    /// Enter on every stop, in the order of Tab: everything the keyboard can ask for, and the
    /// stop that asked. The focus ends on the last stop.
    pub fn by_keyboard(&mut self) -> Vec<(usize, Message)> {
        let count = self.stops().bounds.len();
        let mut sent = Vec::new();
        for index in 0..count {
            if !self.focus(index) {
                continue;
            }
            let messages = self.press(Named::Enter);
            sent.extend(messages.into_iter().map(|message| (index, message)));
        }
        sent
    }

    /// A click every `step` pixels of the window: everything the pointer can ask for where
    /// the window stands now, and where it was asked. Nothing is scrolled.
    pub fn by_pointer(&mut self, step: f32) -> Vec<(Point, Message)> {
        let mut sent = Vec::new();
        let mut y = step / 2.0;
        while y < self.size.height {
            let mut x = step / 2.0;
            while x < self.size.width {
                let at = Point::new(x, y);
                let events = [
                    Event::Mouse(mouse::Event::CursorMoved { position: at }),
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ];
                let messages = self.send(&events, mouse::Cursor::Available(at));
                sent.extend(messages.into_iter().map(|message| (at, message)));
                x += step;
            }
            y += step;
        }
        sent
    }

    /// The window drawn, as RGBA: to look at the focus ring.
    pub fn picture(&mut self) -> Vec<u8> {
        let theme = crate::theme::theme();
        let style = iced::advanced::renderer::Style {
            text_color: theme.palette().text,
        };
        self.ui.draw(
            &mut self.renderer,
            &theme,
            &style,
            mouse::Cursor::Unavailable,
        );
        let size = Size::new(self.size.width as u32, self.size.height as u32);
        self.renderer.screenshot(size, 1.0, iced::Color::BLACK)
    }
}

/// Clicks `text` in `ui`, a window of `size`, as a person would: first brought into sight with
/// the wheel when it is beyond the window's edge (lot L-38). iced_test's own `click` refuses a
/// target out of sight, and the tests made their window taller to reach one.
///
/// The wheel turns over the middle of the window, in the target's column: down first, then
/// up, three lines a notch, until the target shows. Then, as on a screen, the wheel rests, the
/// pointer moves onto the target and a frame is drawn before the click: the scroller keeps the
/// pointer from its content while the wheel turns, and the kit's controls take the pointer
/// where they were last drawn.
pub fn click_seen<Message>(
    ui: &mut iced_test::Simulator<'_, Message>,
    text: &str,
    size: (f32, f32),
) -> Result<(), iced_test::Error> {
    const NOTCHES: usize = 60;
    let target = ui.find(text)?;
    if target.visible_bounds().is_none() {
        let x = target.bounds().center_x().clamp(1.0, size.0 - 1.0);
        ui.point_at(Point::new(x, size.1 / 2.0));
        'wheel: for lines in [-3.0, 3.0] {
            for _ in 0..NOTCHES {
                let wheel = Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Lines { x: 0.0, y: lines },
                });
                let _ = ui.simulate([wheel]);
                if ui.find(text)?.visible_bounds().is_some() {
                    break 'wheel;
                }
            }
        }
        // The scroller lets the pointer through to its content once the wheel has rested
        // 100 ms and the pointer moves; then a frame is drawn.
        std::thread::sleep(std::time::Duration::from_millis(120));
        let seen = ui.find(text)?.visible_bounds().unwrap_or_default().center();
        ui.point_at(seen);
        let _ = ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: seen })]);
        ui.snapshot(&crate::theme::window_theme())?;
    }
    ui.click(text).map(|_| ())
}
