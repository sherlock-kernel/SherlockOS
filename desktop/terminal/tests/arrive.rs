//! What opens over Inquiry's window arrives (lot UX-11, `terminal::arrive`).

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sherlock_ui::motion::{self, Appear, Pose};
    use sherlock_ui::terminal as look;
    use terminal::app::{App, Message};
    use terminal::arrive::Overlay;
    use terminal::grid::{GridEvent, cell_size};
    use terminal::hosts::HostMsg;
    use terminal::input::Action;
    use terminal::pane::{GridSize, Launch, Pane};

    fn app() -> App {
        let mut app = App::new(Launch::default(), None);
        let size = GridSize {
            columns: 80,
            lines: 24,
        };
        app.add_tab(Pane::detached(1, size, cell_size(look::FONT_SIZE)));
        app
    }

    /// The palette grows into place while it fades in: at nothing when it opens, between the
    /// two halfway, at rest once `Appear::SHEET.enter` has passed, frames being asked until
    /// then. Typing in it does not start it again; closed, nothing is kept.
    #[test]
    fn the_palette_arrives_as_a_sheet() {
        motion::set_thread_still(Some(false));
        let mut app = app();
        assert_eq!(app.overlay_open(), None);
        let _ = app.update(Message::Action(Action::Palette));
        assert_eq!(app.overlay_open(), Some(Overlay::Palette));
        let (which, at) = app.overlay_arrived.unwrap();
        assert_eq!(which, Overlay::Palette);
        let enter = Appear::SHEET.enter;
        let first = app.overlay_pose_at(Overlay::Palette, at);
        assert_eq!((first.opacity, first.scale), (0.0, Appear::SHEET.scale));
        let half = app.overlay_pose_at(Overlay::Palette, at + enter / 2);
        assert!(half.opacity > 0.0 && half.opacity < 1.0, "{half:?}");
        assert!(half.scale > Appear::SHEET.scale && half.scale < 1.0);
        assert!(app.overlay_arriving(at + enter / 2));
        assert_eq!(
            app.overlay_pose_at(Overlay::Palette, at + enter),
            Pose::REST
        );
        assert!(!app.overlay_arriving(at + enter));
        // Another overlay is at rest meanwhile: one thing moves.
        assert_eq!(app.overlay_pose_at(Overlay::Menu, at), Pose::REST);

        let _ = app.update(Message::PaletteInput("onglet".into()));
        assert_eq!(app.overlay_arrived, Some((Overlay::Palette, at)));
        let _ = app.update(Message::ClosePalette);
        assert_eq!(app.overlay_open(), None);
        assert_eq!(app.overlay_arrived, None);
        motion::set_thread_still(None);
    }

    /// The context menu unfolds sooner than a sheet, and a host's form over the palette is
    /// the one that arrives.
    #[test]
    fn a_menu_is_quicker_and_the_overlay_on_top_is_the_one_that_arrives() {
        motion::set_thread_still(Some(false));
        let mut app = app();
        let _ = app.update(Message::Grid(
            1,
            GridEvent::Menu(iced::Point::new(120.0, 90.0), None),
        ));
        assert_eq!(app.overlay_open(), Some(Overlay::Menu));
        let (which, at) = app.overlay_arrived.unwrap();
        assert_eq!(which, Overlay::Menu);
        assert!(Appear::MENU.enter < Appear::SHEET.enter);
        assert!(app.overlay_arriving(at + Appear::MENU.enter / 2));
        assert_eq!(
            app.overlay_pose_at(Overlay::Menu, at + Appear::MENU.enter),
            Pose::REST
        );
        let _ = app.update(Message::CloseMenu);
        assert_eq!(app.overlay_arrived, None);

        let _ = app.update(Message::Action(Action::Palette));
        let _ = app.update(Message::Hosts(HostMsg::Edit(None)));
        assert_eq!(app.overlay_open(), Some(Overlay::HostEditor));
        assert!(matches!(
            app.overlay_arrived,
            Some((Overlay::HostEditor, _))
        ));
        motion::set_thread_still(None);
    }

    /// « Réduire les animations »: what opens is there at once, and no frame is asked.
    #[test]
    fn nothing_arrives_when_nothing_may_move() {
        motion::set_thread_still(Some(true));
        let mut app = app();
        let _ = app.update(Message::Action(Action::Palette));
        assert_eq!(app.overlay_open(), Some(Overlay::Palette));
        assert_eq!(app.overlay_arrived, None);
        let now = std::time::Instant::now();
        assert_eq!(app.overlay_pose_at(Overlay::Palette, now), Pose::REST);
        assert!(!app.overlay_arriving(now + Duration::from_millis(1)));
        motion::set_thread_still(None);
    }
}
