//! Lot UX-09: the slider, the dropdown and the list button at the keyboard. Until then Tab
//! passed them by: a volume, a choice among a few, could be changed with the pointer only.
//! Each is a stop of Tab with the focus ring; the arrows change it in place; Enter opens the
//! list button's list where the field is.

#[cfg(test)]
mod tests {
    use iced::advanced::clipboard;
    use iced::advanced::widget::{Operation, operation};
    use iced::keyboard::{Key, key::Named};
    use iced::widget::column;
    use iced::{Element, Event, Pixels, Rectangle, Size, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};
    use iced_test::simulator;
    use sherlock_ui::component as ui;
    use sherlock_ui::focus::{Arrow, Stops};
    use sherlock_ui::list_button::{List, list_button};
    use sherlock_ui::typography;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Volume(u8),
        Released,
        Chosen(&'static str),
        Open(Option<usize>, Rectangle),
    }

    type Ui<'a> = UserInterface<'a, Msg, iced::Theme, iced::Renderer>;

    const CHOICES: [&str; 3] = ["Paris", "Londres", "Tokyo"];

    /// A slider that tells when it is let go, a dropdown and a list button on the same choices,
    /// and a slider that does nothing.
    fn view<'a>(volume: u8, chosen: Option<&'static str>) -> Element<'a, Msg> {
        let open = |list: List<Msg>| Msg::Open(list.chosen, list.field);
        column![
            ui::held_slider(volume, Some(Msg::Volume), Some(Msg::Released)),
            ui::dropdown(CHOICES.to_vec(), chosen, Msg::Chosen, 200.0),
            list_button(CHOICES.to_vec(), chosen, Msg::Chosen, 200.0, open),
            ui::slider::<Msg>(40, None),
        ]
        .spacing(20)
        .padding(20)
        .into()
    }

    fn software() -> iced::Renderer {
        use iced::advanced::renderer::Headless;
        iced::futures::executor::block_on(iced::Renderer::new(
            typography::ui(),
            Pixels(typography::ui_size()),
            Some("tiny-skia"),
        ))
        .expect("tiny-skia starts without a screen")
    }

    fn build<'a>(view: Element<'a, Msg>, renderer: &mut iced::Renderer) -> Ui<'a> {
        UserInterface::build(view, Size::new(400.0, 300.0), Cache::default(), renderer)
    }

    fn focus_next(ui: &mut Ui<'_>, renderer: &iced::Renderer) {
        let mut current: Option<Box<dyn Operation>> =
            Some(Box::new(operation::focusable::focus_next()));
        while let Some(mut op) = current.take() {
            ui.operate(renderer, op.as_mut());
            if let operation::Outcome::Chain(next) = op.finish() {
                current = Some(next);
            }
        }
    }

    /// `view` with the focus on its stop at `stop`, and what `key` sends there.
    fn pressed(view: Element<'_, Msg>, stop: usize, key: Named) -> Vec<Msg> {
        let mut renderer = software();
        let mut ui = build(view, &mut renderer);
        for _ in 0..=stop {
            focus_next(&mut ui, &renderer);
        }
        let mut stops = Stops::default();
        ui.operate(&renderer, &mut stops);
        assert_eq!(stops.focused, Some(stop));
        let events: Vec<Event> = simulator::tap_key(Key::Named(key), None).collect();
        let mut messages = Vec::new();
        let _ = ui.update(
            &events,
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
    }

    #[test]
    fn the_three_are_stops_of_tab_and_what_does_nothing_is_not() {
        let mut renderer = software();
        let mut ui = build(view(50, Some("Londres")), &mut renderer);
        let mut stops = Stops::default();
        ui.operate(&renderer, &mut stops);
        assert_eq!(
            stops.bounds.len(),
            3,
            "the slider without an action is no stop"
        );
        // In the order of the page.
        assert!(stops.bounds.windows(2).all(|pair| pair[1].y > pair[0].y));
    }

    #[test]
    fn the_arrows_move_a_slider_by_its_step_and_let_it_go() {
        let step = ui::SLIDER_STEP;
        for (key, to) in [
            (Named::ArrowRight, 50 + step),
            (Named::ArrowUp, 50 + step),
            (Named::ArrowLeft, 50 - step),
            (Named::ArrowDown, 50 - step),
        ] {
            let sent = pressed(view(50, None), 0, key);
            assert_eq!(sent, [Msg::Volume(to), Msg::Released], "{key:?}");
        }
        // Never past its ends, and nothing sent when nothing moves.
        assert_eq!(
            pressed(view(98, None), 0, Named::ArrowRight),
            [Msg::Volume(100), Msg::Released]
        );
        assert_eq!(pressed(view(100, None), 0, Named::ArrowRight), []);
        assert_eq!(
            pressed(view(3, None), 0, Named::ArrowLeft),
            [Msg::Volume(0), Msg::Released]
        );
        assert_eq!(pressed(view(0, None), 0, Named::ArrowDown), []);
        assert_eq!(ui::slider_step(250, Arrow::Up), 100, "no overflow");
    }

    #[test]
    fn the_arrows_change_the_choice_of_a_dropdown_and_of_a_list_button_in_place() {
        for stop in [1, 2] {
            let at = |chosen, key| pressed(view(50, chosen), stop, key);
            assert_eq!(
                at(Some("Londres"), Named::ArrowDown),
                [Msg::Chosen("Tokyo")]
            );
            assert_eq!(at(Some("Londres"), Named::ArrowUp), [Msg::Chosen("Paris")]);
            // Nothing past the ends; the first choice when none is made.
            assert_eq!(at(Some("Tokyo"), Named::ArrowDown), []);
            assert_eq!(at(Some("Paris"), Named::ArrowUp), []);
            assert_eq!(at(None, Named::ArrowDown), [Msg::Chosen("Paris")]);
            assert_eq!(at(None, Named::ArrowUp), []);
        }
    }

    #[test]
    fn enter_opens_the_list_of_a_list_button_where_its_field_is() {
        let mut renderer = software();
        let mut ui = build(view(50, Some("Londres")), &mut renderer);
        let mut stops = Stops::default();
        ui.operate(&renderer, &mut stops);
        let field = stops.bounds[2];
        for key in [Named::Enter, Named::Space] {
            let sent = pressed(view(50, Some("Londres")), 2, key);
            assert_eq!(sent, [Msg::Open(Some(1), field)], "{key:?}");
        }
        // Enter on the slider and on iced's list is nobody's: nothing is sent.
        assert_eq!(pressed(view(50, Some("Londres")), 0, Named::Enter), []);
        assert_eq!(pressed(view(50, Some("Londres")), 1, Named::Enter), []);
    }
}
