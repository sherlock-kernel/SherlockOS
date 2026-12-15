//! Sherlock's application follows the appearance file (lot UX-03): its theme, and the
//! Accessibility settings, among them « Réduire les animations ». Until this lot it read
//! neither: dark whatever the session, and moving whatever the setting.
//!
//! The theme and the settings are switches of the whole process: this test has a file, and
//! so a process, of its own.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use iced::futures::channel::mpsc::UnboundedReceiver;
    use sherlock_app::app::{App, Message};
    use sherlock_ui::color::{self, Theme};
    use sherlock_ui::motion;

    /// The next theme the file gives, within five seconds.
    fn next(themes: &mut UnboundedReceiver<Theme>) -> Theme {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(theme) = themes.try_recv() {
                return theme;
            }
            assert!(Instant::now() < until, "the file gave no theme");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_file_gives_its_theme_and_its_accessibility_to_the_application() {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("appearance-followed");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("appearance.conf");
        std::fs::write(&file, "[Appearance]\nTheme=light\nReduceMotion=true\n").unwrap();
        color::set_active(Theme::Dark);
        assert!(!motion::still());

        let mut themes = sherlock_app::shell::appearance(&file);
        let (mut app, _) = App::new(None, None);
        let theme = next(&mut themes);
        assert_eq!(theme, Theme::Light);
        let _ = app.update(Message::Theme(theme));
        assert_eq!(color::active(), Theme::Light);
        assert!(
            motion::still(),
            "« Réduire les animations » reaches the process"
        );

        // Changed while the application runs.
        std::fs::write(&file, "[Appearance]\nTheme=dark\nReduceMotion=false\n").unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while motion::still() || color::active() != Theme::Dark {
            if let Ok(theme) = themes.try_recv() {
                let _ = app.update(Message::Theme(theme));
            }
            assert!(Instant::now() < until, "the change was not followed");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
