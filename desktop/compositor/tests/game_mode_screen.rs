//! Lot G-04: in the game mode, the Games interface, its panel and the games open on the main
//! screen, wherever the pointer was left. Its own test binary: it runs the compositor in the game
//! mode (`SHERLOCKOS_MODE=game`), set before any thread starts.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use compositor::State;
    use smithay::{
        output::{Mode, Output, PhysicalProperties, Subpixel},
        reexports::calloop::EventLoop,
    };

    #[test]
    fn the_game_mode_opens_on_the_main_screen() {
        // SAFETY: set before any other thread of this test binary starts; its only test.
        unsafe { std::env::set_var("SHERLOCKOS_MODE", "game") };
        let event_loop: EventLoop<'static, State> = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        // The card lists the Apple first; the Acer, the main screen, placed at the origin.
        let screen = |name: &str, w: i32, h: i32, refresh: i32| {
            let properties = PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "test".into(),
                model: name.into(),
            };
            let output = Output::new(name.into(), properties);
            let mode = Mode {
                size: (w, h).into(),
                refresh,
            };
            output.change_current_state(Some(mode), None, None, None);
            output
        };
        let apple = screen("HDMI-A-2", 1680, 1050, 59_883);
        let acer = screen("DP-2", 1920, 1080, 74_973);
        state.add_screen(apple.clone(), (1680, 1050).into(), 1.0);
        state.add_screen(acer.clone(), (1920, 1080).into(), 1.0);
        let wanted = |output: &Output, x: i32| compositor::displays::Wanted {
            output: output.clone(),
            on: Some(compositor::displays::Setting {
                position: Some((x, 0).into()),
                ..Default::default()
            }),
        };
        state
            .apply_screens(&[wanted(&acer, 0), wanted(&apple, 1920)])
            .unwrap();
        assert_eq!(state.main_screen().as_ref(), Some(&acer));
        // The pointer left on the Apple: a new window still goes to the Acer, in its area.
        state.pointer_motion((2500.0, 500.0).into(), 1);
        assert_eq!(state.pointer_output().as_ref(), Some(&apple));
        assert_eq!(state.placement_output().as_ref(), Some(&acer));
        let area = state.output_area().unwrap();
        let acer_area = state.space.output_geometry(&acer).unwrap();
        assert!(
            acer_area.contains_rect(area),
            "{area:?} not in {acer_area:?}"
        );
        // At the Acer's own refresh.
        assert_eq!(acer.current_mode().map(|m| m.refresh), Some(74_973));
    }
}
