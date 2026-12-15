//! The session's sources of lot A-55 in the launcher: their sections among the others, Enter
//! on a window or an item of the clipboard's history handed to the desktop (a recorder: no
//! real window nor clipboard is touched), an emoji copied, and the panel's rendering.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use dock::windows::Window;
    use iced_test::simulator::Simulator;
    use launcher::app::{self, Clipboard, Desktop, Launcher, Message};
    use launcher::apps::Apps;
    use launcher::ask::Ask;
    use launcher::clips::{self, Clip, Clips, Kind};
    use launcher::files::Files;
    use launcher::open_windows::{self, OpenWindows};
    use launcher::source::{Action, Command, Tile};
    use mime_apps::Catalog;
    use sherlock_ui::launcher::{self as look, text as texts};
    use sherlock_ui::theme;

    /// What the launcher asked of the desktop.
    #[derive(Default)]
    struct Asked {
        windows: Mutex<Vec<u64>>,
        clips: Mutex<Vec<u32>>,
    }

    struct Recorder(Arc<Asked>);

    impl Desktop for Recorder {
        fn activate(&self, window: u64) {
            self.0.windows.lock().unwrap().push(window);
        }

        fn put_back(&self, item: u32) {
            self.0.clips.lock().unwrap().push(item);
        }
    }

    fn opened() -> (Launcher, Arc<Asked>) {
        let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("session-sources-home");
        let _ = std::fs::create_dir_all(&home);
        let mut sources = launcher::arrange(
            Apps::new(Vec::new(), None),
            Files::ready(home, Catalog::default()),
            Ask,
        );
        let windows = vec![Window {
            title: "Rapport annuel — Mozilla Firefox".into(),
            ..Window::new(7, "org.mozilla.firefox", false)
        }];
        let clips = vec![Clip {
            id: 42,
            kind: Kind::Text,
            pinned: false,
            time: 1,
            app: "org.kde.kate".into(),
            preview: "Rapport à rendre jeudi".into(),
        }];
        launcher::session_sources(
            &mut sources,
            OpenWindows::new(open_windows::Live::fixed(windows), Default::default()),
            Clips::new(clips::Live::fixed(clips)),
        );
        let asked = Arc::new(Asked::default());
        let spawn: app::Spawn = Arc::new(|_: &Command, _: Option<&str>| Ok(1));
        let launcher = Launcher::new(sources, spawn)
            .with_conversations(None)
            .with_desktop(Arc::new(Recorder(Arc::clone(&asked))))
            .with_clipboard(Clipboard::Toolkit);
        (launcher, asked)
    }

    fn sections(launcher: &Launcher) -> Vec<&'static str> {
        launcher.sections.iter().map(|s| s.title).collect()
    }

    fn settled(launcher: &mut Launcher) {
        let later = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let _ = launcher.update(Message::Frame(later));
    }

    fn choose(launcher: &mut Launcher, title: &str) {
        let index = launcher
            .hits()
            .position(|h| h.title.starts_with(title))
            .unwrap_or_else(|| panic!("no {title}"));
        for _ in 0..index {
            let _ = launcher.update(Message::Key(app::Key::Down));
        }
        let _ = launcher.update(Message::Key(app::Key::Enter));
    }

    #[test]
    fn windows_come_after_the_applications_and_the_history_and_emoji_after_the_files() {
        let (mut launcher, _) = opened();
        let _ = launcher.update(Message::Query("rapport".into()));
        assert_eq!(
            sections(&launcher),
            [
                texts::WINDOWS.get(),
                texts::CLIPBOARD.get(),
                texts::SHERLOCK.get()
            ]
        );
        let _ = launcher.update(Message::Query("fusee".into()));
        assert_eq!(
            sections(&launcher),
            [texts::EMOJI.get(), texts::SHERLOCK.get()]
        );
        let emoji = launcher.hits().next().unwrap();
        assert_eq!(emoji.tile, Tile::Emoji("🚀".into()));
        assert_eq!(emoji.action, Action::Copy("🚀".into()));
    }

    #[test]
    fn enter_brings_the_window_forward_or_puts_the_copy_back() {
        let (mut launcher, asked) = opened();
        let _ = launcher.update(Message::Query("rapport".into()));
        settled(&mut launcher);
        choose(&mut launcher, "Rapport annuel");
        assert_eq!(*asked.windows.lock().unwrap(), [7]);
        assert!(launcher.closing);
        let (mut launcher, asked) = opened();
        let _ = launcher.update(Message::Query("jeudi".into()));
        settled(&mut launcher);
        choose(&mut launcher, "Rapport à rendre");
        assert_eq!(*asked.clips.lock().unwrap(), [42]);
        assert!(asked.windows.lock().unwrap().is_empty());
        assert!(launcher.closing);
    }

    #[test]
    fn the_rows_render_with_their_tiles() {
        let (mut launcher, _) = opened();
        let _ = launcher.update(Message::Query("coeur".into()));
        settled(&mut launcher);
        let size = (look::WIDTH, launcher.height());
        let mut ui = Simulator::with_size(launcher::settings(), size, launcher.view_panel());
        let snapshot = ui.snapshot(&theme::theme()).unwrap();
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("launcher-emoji.png");
        let written = path.with_file_name("launcher-emoji-tiny-skia.png");
        let _ = std::fs::remove_file(&written);
        let _ = snapshot.matches_image(&path);
        assert!(std::fs::metadata(&written).unwrap().len() > 2_000);
    }
}
