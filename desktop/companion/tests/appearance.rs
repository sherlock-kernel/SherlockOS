//! The companion follows the appearance file (lot UX-03). It read the theme once, at its
//! start, and never the Accessibility settings: « Réduire les animations » turned on while
//! it showed left Sherlock's head following the pointer.
//!
//! The file is found through the environment, and the theme and the settings are switches of
//! the whole process: this test has a file, and so a process, of its own.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use companion::{Companion, Files, Message};
    use iced::futures::StreamExt;
    use sherlock_ui::color::{self, Theme};
    use sherlock_ui::motion;

    #[test]
    fn the_file_gives_its_theme_and_its_accessibility_to_the_companion() {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("companion-appearance");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("appearance")).unwrap();
        let file = dir.join("appearance/appearance.conf");
        std::fs::write(&file, "[Appearance]\nTheme=light\nReduceMotion=true\n").unwrap();
        // SAFETY: the only test of this file, and so the only thread of its process when
        // the variable is set; the thread that follows the file starts after it.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir) };
        color::set_active(Theme::Dark);
        assert!(!motion::still());

        let mut companion = Companion::new(Files {
            settings: None,
            state: None,
            place: None,
        });
        let mut themes = Box::pin(launcher::appearance());
        let mut next = || iced::futures::executor::block_on(themes.next()).unwrap();
        let theme = next();
        assert_eq!(theme, Theme::Light);
        let _ = companion.update(Message::Theme(theme));
        assert_eq!(color::active(), Theme::Light);
        assert!(
            motion::still(),
            "« Réduire les animations » reaches the process"
        );

        // Changed while the companion shows.
        std::fs::write(&file, "[Appearance]\nTheme=dark\nReduceMotion=false\n").unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while motion::still() || color::active() != Theme::Dark {
            let _ = companion.update(Message::Theme(next()));
            assert!(Instant::now() < until, "the change was not followed");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
