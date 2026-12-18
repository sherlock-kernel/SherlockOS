//! Super + P (lot D-39) on two virtual screens, without a backend: the chooser opens on the
//! choice after the current one, Super + P again and the arrows move it, Enter applies it; each
//! of the four choices gives its configuration (Duplicate scales the second screen to show the
//! whole of the first); the second screen is projected on as last time when it comes back; Do
//! not disturb is switched for the time of the projection; unplugged while the laptop's screen
//! is off, the laptop's lights again.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use compositor::{State, render};
    use desktop_config::displays::Projection;
    use smithay::{
        backend::input::KeyState,
        input::keyboard::Keycode,
        output::Output,
        reexports::calloop::EventLoop,
        utils::{Logical, Rectangle},
    };

    const KEY_SUPER: u32 = 125 + 8;
    const KEY_P: u32 = 25 + 8;
    const KEY_RIGHT: u32 = 106 + 8;
    const KEY_ENTER: u32 = 28 + 8;
    const KEY_ESCAPE: u32 = 1 + 8;
    const KEY_SPACE: u32 = 57 + 8;

    struct Harness {
        event_loop: EventLoop<'static, State>,
        state: State,
        dir: PathBuf,
        time: u32,
    }

    impl Harness {
        /// The laptop's screen, 1920 × 1200, and a projector of 1920 × 1080 to its right.
        fn start(name: &str) -> Self {
            let event_loop = EventLoop::try_new().unwrap();
            let mut state = State::new(&event_loop).unwrap();
            state.add_output((1920, 1200).into(), 1.0);
            state.add_output((1920, 1080).into(), 1.0);
            let dir =
                std::env::temp_dir().join(format!("projection-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self {
                event_loop,
                state,
                dir,
                time: 0,
            }
        }

        /// The text of `file` once it holds `wanted`, the loop turning meanwhile; what it holds
        /// after 10 s otherwise, for the assertion to show.
        fn wait_for(&mut self, file: &std::path::Path, wanted: &str) -> String {
            let until = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                self.turn();
                let text = std::fs::read_to_string(file).unwrap_or_default();
                if text.contains(wanted) || std::time::Instant::now() > until {
                    return text;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        fn turn(&mut self) {
            for _ in 0..3 {
                self.event_loop
                    .dispatch(Some(Duration::from_millis(1)), &mut self.state)
                    .unwrap();
            }
        }

        fn key(&mut self, code: u32, pressed: bool) {
            self.time += 1;
            let state = if pressed {
                KeyState::Pressed
            } else {
                KeyState::Released
            };
            self.state
                .keyboard_key(Keycode::new(code), state, self.time);
        }

        fn tap(&mut self, code: u32) {
            self.key(code, true);
            self.key(code, false);
        }

        fn outputs(&self) -> Vec<Output> {
            self.state.space.outputs().cloned().collect()
        }

        fn geometry(&self, name: &str) -> Option<Rectangle<i32, Logical>> {
            let output = self.outputs().into_iter().find(|o| o.name() == name)?;
            self.state.space.output_geometry(&output)
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn super_p_opens_moves_and_applies_the_choice() {
        let mut h = Harness::start("keys");
        assert_eq!(h.state.projection_now(), Some(Projection::Extend));
        // Super + P: the panel opens on the projection in use (lot D-39c), then the next.
        h.key(KEY_SUPER, true);
        h.tap(KEY_P);
        assert_eq!(h.state.projection_selected(), Some(Projection::Extend));
        h.tap(KEY_P);
        assert_eq!(h.state.projection_selected(), Some(Projection::Second));
        // Again, Super held: around to the laptop's screen alone; the arrow, to Duplicate.
        h.tap(KEY_P);
        h.key(KEY_SUPER, false);
        assert_eq!(h.state.projection_selected(), Some(Projection::Laptop));
        h.tap(KEY_RIGHT);
        assert_eq!(h.state.projection_selected(), Some(Projection::Duplicate));
        // Drawn on the laptop's screen, in front, as one picture on its glass.
        let output = h.outputs()[0].clone();
        let views = h.state.views();
        let (items, animating) =
            render::items(&h.state, (&output, &views[0].1), None, false, h.state.now());
        assert!(
            format!("{:?}", items[0]).contains("Picture"),
            "{:?}",
            items[0]
        );
        assert!(animating, "the highlight slides");
        // Enter: duplicated; the projector, the smaller, keeps its scale of 1 and is the
        // desktop both show, centred on the laptop's screen, which mirrors it (lot Q-322).
        h.tap(KEY_ENTER);
        assert!(!h.state.projection_open());
        assert_eq!(h.state.projection_now(), Some(Projection::Duplicate));
        assert_eq!(
            h.geometry("virtual-1"),
            Some(Rectangle::from_size((1920, 1200).into()))
        );
        let projector = h.geometry("virtual-2").unwrap();
        assert_eq!(projector.size, (1920, 1080).into());
        assert_eq!(projector.loc, (0, 60).into());
        // Escape closes without a change.
        h.key(KEY_SUPER, true);
        h.tap(KEY_P);
        h.key(KEY_SUPER, false);
        h.tap(KEY_ESCAPE);
        assert!(!h.state.projection_open());
        assert_eq!(h.state.projection_now(), Some(Projection::Duplicate));
    }

    #[test]
    fn each_choice_gives_its_screens_and_the_laptop_comes_back() {
        let mut h = Harness::start("choices");
        h.state.project(Projection::Laptop, false);
        assert_eq!(h.outputs().len(), 1);
        assert_eq!(h.state.projection_now(), Some(Projection::Laptop));
        h.state.project(Projection::Extend, false);
        assert_eq!(h.geometry("virtual-2").unwrap().loc, (1920, 0).into());
        h.state.project(Projection::Second, false);
        let lit: Vec<String> = h.outputs().iter().map(Output::name).collect();
        assert_eq!(lit, ["virtual-2"]);
        // The projector unplugged while the laptop's screen is off: it lights again.
        let projector = h.outputs()[0].clone();
        h.state.remove_screen(&projector);
        h.turn();
        let lit: Vec<String> = h.outputs().iter().map(Output::name).collect();
        assert_eq!(lit, ["virtual-1"], "never black");
        // A single screen: Super + P opens nothing.
        h.state.toggle_projection();
        assert!(!h.state.projection_open());
    }

    #[test]
    fn the_projector_is_projected_on_as_last_time_and_quiet_meanwhile() {
        let mut h = Harness::start("saved");
        let displays = h.dir.join("displays.conf");
        let notifications = h.dir.join("notifications.conf");
        h.state.remember_screens(Some(displays.clone()));
        h.state
            .set_projection_notifications(Some(notifications.clone()));
        // Through the panel, Do not disturb proposed: Space would turn it off, twice keeps it.
        h.state.toggle_projection();
        h.tap(KEY_SPACE);
        h.tap(KEY_SPACE);
        while h.state.projection_selected() != Some(Projection::Duplicate) {
            h.tap(KEY_RIGHT);
        }
        h.tap(KEY_ENTER);
        let quiet = std::fs::read_to_string(&notifications).unwrap();
        assert!(quiet.contains("DoNotDisturb=true"), "{quiet}");
        h.state.save_screens();
        // Saved in the background: waited for until it is written, never a fixed delay (a slow
        // runner took more than 100 ms, lot J-56).
        let saved = h.wait_for(&displays, "projection = duplicate");
        assert!(saved.contains("projection = duplicate"), "{saved}");
        // Unplugged, plugged again: duplicated again, without a key.
        let projector = h.outputs()[1].clone();
        h.state.remove_screen(&projector);
        h.state.add_output((1920, 1080).into(), 1.0);
        h.turn();
        assert_eq!(h.state.projection_now(), Some(Projection::Duplicate));
        // Back to the laptop's screen alone: Do not disturb goes off again.
        h.state.project(Projection::Laptop, true);
        let quiet = std::fs::read_to_string(&notifications).unwrap();
        assert!(quiet.contains("DoNotDisturb=false"), "{quiet}");
    }

    /// Lot D-39b: while presenting, the notifications (and the media keys' display) show on
    /// the laptop's screen only, wherever the pointer is.
    #[test]
    fn notifications_stay_on_the_laptops_screen_while_presenting() {
        let mut h = Harness::start("presenting");
        let names = |o: Option<Output>| o.map(|o| o.name());
        // The pointer on the projector: the launcher goes there, the notifications stay on the
        // main screen, presenting or not (lot G-04).
        h.state.pointer_motion((2500.0, 500.0).into(), 1);
        assert_eq!(
            names(h.state.screen_for_layer("notifications")).as_deref(),
            Some("virtual-1")
        );
        assert_eq!(
            names(h.state.screen_for_layer("launcher")).as_deref(),
            Some("virtual-2")
        );
        h.state.project(Projection::Extend, false);
        assert_eq!(
            names(h.state.presentation_screen()).as_deref(),
            Some("virtual-1")
        );
        assert_eq!(
            names(h.state.screen_for_layer("notifications")).as_deref(),
            Some("virtual-1"),
            "the laptop's screen while presenting"
        );
        assert_eq!(
            names(h.state.screen_for_layer("launcher")).as_deref(),
            Some("virtual-2")
        );
        // Duplicated, the laptop's screen mirrors the smaller projector: the notifications go
        // to the desktop both show (lot Q-322).
        h.state.project(Projection::Duplicate, false);
        assert_eq!(
            names(h.state.screen_for_layer("notifications")).as_deref(),
            Some("virtual-2")
        );
        // Back to the laptop's screen alone: no presentation any more.
        h.state.project(Projection::Laptop, false);
        assert_eq!(h.state.presentation_screen(), None);
    }

    /// Lots Q-67, D-39c: the chooser shows in front of everything on the main screen, at its
    /// scale and inside it, and stays open until a choice: Super released, the pointer moving,
    /// time passing (under `IDLE_CLOSE`) and other keys close nothing.
    #[test]
    fn the_chooser_shows_on_the_main_screen_and_stays_until_a_choice() {
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        state.add_output((2560, 1600).into(), 1.5);
        state.add_output((1920, 1080).into(), 1.0);
        let mut h = Harness {
            event_loop,
            state,
            dir: std::env::temp_dir().join(format!("projection-q67-{}", std::process::id())),
            time: 0,
        };
        h.key(KEY_SUPER, true);
        h.tap(KEY_P);
        h.key(KEY_SUPER, false);
        h.state.pointer_motion((2000.0, 500.0).into(), 1);
        h.tap(57 + 8 + 100); // a key of no use to it
        h.turn();
        assert!(h.state.projection_open(), "open until a choice");
        let later = h.state.now() + Duration::from_secs(2);
        let main = h.state.projection_main().unwrap();
        for (output, view) in h.state.views() {
            let (items, _) = render::items(&h.state, (&output, &view), None, false, later);
            let first = format!("{:?}", items.first().unwrap());
            if output != main {
                assert!(h.state.projection_layout(&output).is_none());
                continue;
            }
            assert!(
                first.contains("Projection"),
                "{}: in front of everything: {first}",
                output.name()
            );
            let panel = h.state.projection_layout(&output).unwrap().panel;
            let rect = view.rect(panel);
            assert!(
                view.frame.contains_rect(rect),
                "{}: {rect:?} out of {:?}",
                output.name(),
                view.frame
            );
            let expected = (panel.size.w * view.scale).round() as i32;
            assert!(
                (rect.size.w - expected).abs() <= 1,
                "{}: at its scale",
                output.name()
            );
        }
        h.tap(KEY_ENTER);
        assert!(!h.state.projection_open());
    }

    /// Lot D-39c: a click outside closes without a change; without a change of the choice for
    /// `IDLE_CLOSE`, the panel closes by itself, without applying it; the card under the
    /// pointer is lit; a change of the screens comes back from black; a screen plugged in says
    /// so in a bubble whose « Changer » opens the panel.
    #[test]
    fn the_panel_closes_without_a_change_and_a_screen_plugged_in_says_so() {
        let mut h = Harness::start("d39c");
        let main = h.state.projection_main().unwrap();
        assert_eq!(main.name(), "virtual-1");
        h.key(KEY_SUPER, true);
        h.tap(KEY_P);
        h.key(KEY_SUPER, false);
        h.tap(KEY_RIGHT);
        // A click outside: closed, nothing changed.
        h.state.projection_click((10.0, 10.0).into());
        assert!(!h.state.projection_open());
        assert_eq!(h.state.projection_now(), Some(Projection::Extend));
        // Open again, the choice moved, then nothing: closed by itself after `IDLE_CLOSE`.
        h.key(KEY_SUPER, true);
        h.tap(KEY_P);
        h.key(KEY_SUPER, false);
        h.tap(KEY_RIGHT);
        let layout = h.state.projection_layout(&main).unwrap();
        let card = layout.tiles[0];
        h.state
            .pointer_motion(card.loc + card.size.downscale(2.0).to_point(), 5);
        std::thread::sleep(sherlock_ui::projection::IDLE_CLOSE + Duration::from_millis(100));
        h.turn();
        assert!(!h.state.projection_open(), "closed after a while");
        assert_eq!(
            h.state.projection_now(),
            Some(Projection::Extend),
            "and nothing applied"
        );
        // A click on a card applies it: the screens come back from black.
        h.key(KEY_SUPER, true);
        h.tap(KEY_P);
        h.key(KEY_SUPER, false);
        let layout = h.state.projection_layout(&main).unwrap();
        let card = layout.tiles[0];
        h.state
            .projection_click(card.loc + card.size.downscale(2.0).to_point());
        assert_eq!(h.state.projection_now(), Some(Projection::Laptop));
        let views = h.state.views();
        let (items, moving) = render::items(
            &h.state,
            (&views[0].0, &views[0].1),
            None,
            false,
            h.state.now(),
        );
        assert!(
            moving && format!("{items:?}").contains("Projection(9)"),
            "the black"
        );
        // The projector plugged in again: a bubble on the main screen; « Changer » opens.
        h.state.project(Projection::Extend, false);
        let projector = h.outputs()[1].clone();
        h.state.remove_screen(&projector);
        h.turn();
        h.state.add_output((1920, 1080).into(), 1.0);
        h.turn();
        let bubble = h.state.plugged_layout(&main).expect("the bubble");
        let button = bubble.button;
        h.state
            .pointer_motion(button.loc + button.size.downscale(2.0).to_point(), 9);
        h.state
            .pointer_button(0x110, smithay::backend::input::ButtonState::Pressed, 10);
        assert!(h.state.projection_open(), "« Changer » opens the panel");
        assert!(h.state.plugged_layout(&main).is_none());
    }

    /// The author's laptop, 1920 × 1080, and the classroom's projector, 1024 × 768 (4:3), to
    /// its right; `displays.conf` in the test's folder, with `saved` in it first.
    fn classroom(name: &str, saved: &str) -> (Harness, PathBuf) {
        let event_loop = EventLoop::try_new().unwrap();
        let mut state = State::new(&event_loop).unwrap();
        let dir = std::env::temp_dir().join(format!("projection-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let displays = dir.join("displays.conf");
        std::fs::write(&displays, saved).unwrap();
        state.remember_screens(Some(displays.clone()));
        state.add_output((1920, 1080).into(), 1.0);
        state.add_output((1024, 768).into(), 1.0);
        let mut h = Harness {
            event_loop,
            state,
            dir,
            time: 0,
        };
        h.turn();
        (h, displays)
    }

    fn output(h: &Harness, name: &str) -> Output {
        h.outputs().into_iter().find(|o| o.name() == name).unwrap()
    }

    fn scale(h: &Harness, name: &str) -> f64 {
        output(h, name).current_scale().fractional_scale()
    }

    /// Lot Q-322: « Dupliquer » on the projector of 1024 × 768. The projector is the desktop at
    /// scale 1, sharp, centred on the laptop's screen; the laptop's mirrors it, scaled up to its
    /// height with black bars on the sides; the bar's screen, the pointer and the windows go to
    /// the projector. Before, the projector was put at 0.5 and showed the laptop's 1920 × 1080
    /// shrunk into 960 × 540, its text 6 pixels high.
    #[test]
    fn duplicated_on_the_classrooms_projector_the_projector_is_the_sharp_desktop() {
        let (mut h, _) = classroom("q322-duplicate", "");
        let (laptop, projector) = (output(&h, "virtual-1"), output(&h, "virtual-2"));
        // A window in the laptop screen's corner, which the projector does not cover.
        h.state.pointer_motion((100.0, 100.0).into(), 1);
        h.state.project(Projection::Duplicate, false);
        assert_eq!(h.state.projection_now(), Some(Projection::Duplicate));
        assert_eq!(scale(&h, "virtual-2"), 1.0, "the projector at 1");
        assert_eq!(scale(&h, "virtual-1"), 1.0, "the laptop's keeps its own");
        assert_eq!(
            h.geometry("virtual-2"),
            Some(Rectangle::new((448, 156).into(), (1024, 768).into()))
        );
        assert_eq!(h.state.mirror_of(&laptop), Some(projector.clone()));
        assert_eq!(h.state.mirror_of(&projector), None);
        // The laptop's screen draws the projector's scene, 1440 × 1080, bars of 240 on the
        // sides; the projector draws its own at 1, pixel for pixel.
        let views = h.state.views();
        let view = |o: &Output| views.iter().find(|(v, _)| v == o).unwrap().1;
        let (shown, mirror) = h.state.shown_as(&laptop, view(&laptop));
        assert_eq!(shown, projector);
        assert_eq!(mirror.frame.size, (1440, 1080).into());
        assert_eq!(mirror.frame.loc.x - view(&laptop).frame.loc.x, 240);
        assert!((mirror.scale - 1.406_25).abs() < 1e-9);
        let (own, sharp) = h.state.shown_as(&projector, view(&projector));
        assert_eq!((own, sharp.scale), (projector.clone(), 1.0));
        // The bar, the notifications, the chooser and the pointer: on the projector.
        assert_eq!(h.state.main_screen(), Some(projector.clone()));
        assert_eq!(
            h.state.screen_for_layer("notifications"),
            Some(projector.clone())
        );
        assert_eq!(h.state.projection_main(), Some(projector.clone()));
        let pointer = h.state.seat.get_pointer().unwrap().current_location();
        let area = h.geometry("virtual-2").unwrap().to_f64();
        assert!(area.contains(pointer), "{pointer:?} on the projector");
        assert_eq!(h.state.pointer_output(), Some(projector));
    }

    /// Lot Q-322: « Étendre » after « Dupliquer » gives the projector its own scale, never the
    /// mirror's: 1, its 1024 × 768 points to the right of the laptop's screen.
    #[test]
    fn extend_after_duplicate_does_not_inherit_the_scale() {
        let (mut h, _) = classroom("q322-extend", "");
        h.state.project(Projection::Duplicate, false);
        h.state.project(Projection::Extend, false);
        assert_eq!(h.state.projection_now(), Some(Projection::Extend));
        assert_eq!(scale(&h, "virtual-2"), 1.0);
        assert_eq!(
            h.geometry("virtual-2"),
            Some(Rectangle::new((1920, 0).into(), (1024, 768).into()))
        );
        let laptop = output(&h, "virtual-1");
        assert_eq!(h.state.mirror_of(&laptop), None);
        assert_eq!(h.state.main_screen(), Some(laptop));
        // And back again: the same.
        h.state.project(Projection::Duplicate, false);
        h.state.project(Projection::Second, false);
        assert_eq!(scale(&h, "virtual-2"), 1.0);
    }

    /// Lot Q-322: `displays.conf` never keeps a scale under 1 for a screen other than the
    /// laptop's. The 0.5 the « Dupliquer » of before saved is left aside when the projector
    /// comes back, which is duplicated again the new way; what is saved then is 1; and a client
    /// asking for 0.5 is refused.
    #[test]
    fn displays_conf_never_keeps_a_scale_under_1_for_another_screen() {
        let saved = "[screen]\nmake = compositor\nmodel = virtual\nserial = 1\n\
                     mode = 1024x768@60.000\nscale = 0.5\nposition = -64,-228\n\
                     transform = normal\nenabled = true\nprojection = duplicate\n";
        let (mut h, displays) = classroom("q322-saved", saved);
        assert_eq!(scale(&h, "virtual-2"), 1.0, "the saved 0.5 left aside");
        assert_eq!(h.state.projection_now(), Some(Projection::Duplicate));
        assert_eq!(
            h.geometry("virtual-2"),
            Some(Rectangle::new((448, 156).into(), (1024, 768).into())),
            "duplicated again, the new way"
        );
        let projector = output(&h, "virtual-2");
        let refused = h.state.apply_screens(&[compositor::displays::Wanted {
            output: projector,
            on: Some(compositor::displays::Setting {
                scale: Some(0.5),
                ..Default::default()
            }),
        }]);
        assert!(refused.is_err(), "{refused:?}");
        h.state.save_screens();
        let text = h.wait_for(&displays, "position = 448,156");
        let (config, _) = desktop_config::displays::Config::parse_lenient(&text);
        assert!(!config.screens.is_empty(), "{text}");
        for screen in &config.screens {
            assert!(screen.scale >= 1.0, "{text}");
        }
    }

    /// Lot Q-323: the projector crops the borders (its EDID says so). Its connector offers
    /// nothing (NVIDIA's driver): the compositor draws it inset by 2.5 % on each side. Told the
    /// picture is a computer's (`content type`) and nothing more: whole. With the card's
    /// underscan (amdgpu): the card is asked, out of the backend's way. « Ajuster les bords »
    /// in `screen-edges.conf` decides over all of it, and is followed at once.
    #[test]
    fn the_projectors_edges_are_kept_on_the_wall() {
        use compositor::overscan::{Edges, Offers, Sink};
        use std::{cell::RefCell, rc::Rc};
        let (mut h, _) = classroom("q323-edges", "");
        let projector = output(&h, "virtual-2");
        let crops = Sink {
            cea: true,
            crops: true,
        };
        h.state
            .set_screen_sink(&projector, crops, Offers::default());
        assert_eq!(
            h.state.screen_edges_of(&projector),
            Edges::Inset { percent: 2.5 }
        );
        let views = h.state.views();
        let view = views.iter().find(|(o, _)| *o == projector).unwrap().1;
        let (_, inset) = h.state.shown_as(&projector, view);
        assert_eq!(inset.frame.size, (973, 730).into());
        assert_eq!(inset.frame.loc - view.frame.loc, (25, 19).into());
        assert!((inset.scale - 0.95).abs() < 1e-9);
        // `content type` alone: the projector is told, nothing more.
        let content_type = Offers {
            content_type: true,
            underscan: false,
        };
        h.state.set_screen_sink(&projector, crops, content_type);
        assert_eq!(h.state.screen_edges_of(&projector), Edges::None);
        assert_eq!(h.state.shown_as(&projector, view).1, view);
        // The card's underscan: asked of the card, never drawn inset.
        let asked = Rc::new(RefCell::new(Vec::new()));
        let seen = asked.clone();
        h.state.set_edges_driver(Box::new(move |output, percent| {
            seen.borrow_mut().push((output.name(), percent));
            Ok(())
        }));
        let amdgpu = Offers {
            content_type: true,
            underscan: true,
        };
        h.state.set_screen_sink(&projector, crops, amdgpu);
        h.turn();
        assert_eq!(*asked.borrow(), [("virtual-2".to_owned(), 2.5)]);
        assert_eq!(h.state.shown_as(&projector, view).1, view);
        // « Ajuster les bords »: 4 %, then none.
        let file = h.dir.join("screen-edges.conf");
        let write = |edges: &str| {
            let text = format!(
                "[screen]\nmake = compositor\nmodel = virtual\nserial = 1\nedges = {edges}\n"
            );
            std::fs::write(&file, text).unwrap();
        };
        write("4");
        let handle = h.event_loop.handle();
        h.state.watch_screen_edges(&handle, Some(file.clone()));
        assert_eq!(
            h.state.screen_edges_of(&projector),
            Edges::Underscan { percent: 4.0 }
        );
        h.turn();
        assert_eq!(asked.borrow().last(), Some(&("virtual-2".to_owned(), 4.0)));
        // Rewritten: followed by the next look (the length changes, whatever the clock).
        write("0.0");
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while h.state.screen_edges_of(&projector) != Edges::None
            && std::time::Instant::now() < until
        {
            h.turn();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(h.state.screen_edges_of(&projector), Edges::None);
        h.turn();
        assert_eq!(asked.borrow().last(), Some(&("virtual-2".to_owned(), 0.0)));
        // The laptop's screen, which crops nothing, was never touched.
        let laptop = output(&h, "virtual-1");
        assert_eq!(h.state.screen_edges_of(&laptop), Edges::None);
    }
}
