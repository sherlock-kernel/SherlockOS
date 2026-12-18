//! The iCloud contacts in the launcher (lot IC-12): their section after the applications, a
//! person found by name, address or number, Enter and the actions handing `mailto:` and `tel:`
//! to `xdg-open` (a recorder: nothing starts), and the panel's captures in both themes.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use iced_test::simulator::Simulator;
    use launcher::app::{self, Clipboard, Launcher, Message};
    use launcher::apps::Apps;
    use launcher::ask::Ask;
    use launcher::contacts::{self, Contact, Contacts};
    use launcher::files::Files;
    use launcher::source::Command;
    use mime_apps::Catalog;
    use sherlock_ui::color::{self, Theme};
    use sherlock_ui::launcher::{self as look, text as texts};
    use sherlock_ui::theme;

    fn people() -> Vec<Contact> {
        let contact = |name: &str, organization: &str, emails: &[&str], phones: &[&str]| Contact {
            name: name.into(),
            organization: organization.into(),
            emails: emails.iter().map(|e| (*e).to_owned()).collect(),
            phones: phones.iter().map(|p| (*p).to_owned()).collect(),
        };
        vec![
            contact(
                "Léa Martin",
                "Atelier Martin",
                &["lea.martin@example.org", "lea@atelier-martin.example"],
                &["+33 6 12 34 56 78"],
            ),
            contact("Marc Dubois", "", &[], &["04 72 98 76 54"]),
            contact(
                "Martine Leroy",
                "Mairie de Lyon",
                &["m.leroy@example.fr"],
                &[],
            ),
        ]
    }

    type Started = Arc<Mutex<Vec<Vec<String>>>>;

    fn opened() -> (Launcher, Started) {
        let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("contacts-home");
        let _ = std::fs::create_dir_all(&home);
        let mut sources = launcher::arrange(
            Apps::new(Vec::new(), None),
            Files::ready(home, Catalog::default()),
            Ask,
        );
        launcher::with_contacts(&mut sources, Contacts::new(contacts::Live::fixed(people())));
        let started: Started = Arc::default();
        let kept = Arc::clone(&started);
        let spawn: app::Spawn = Arc::new(move |command: &Command, _: Option<&str>| {
            let mut line = vec![command.program.to_string_lossy().into_owned()];
            line.extend(
                command
                    .args
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned()),
            );
            kept.lock().unwrap().push(line);
            Ok(1)
        });
        let launcher = Launcher::new(sources, spawn)
            .with_conversations(None)
            .with_clipboard(Clipboard::Toolkit);
        (launcher, started)
    }

    fn settled(launcher: &mut Launcher) {
        let later = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let _ = launcher.update(Message::Frame(later));
    }

    fn capture(launcher: &Launcher, name: &str) {
        let size = (look::WIDTH, launcher.height());
        let mut ui = Simulator::with_size(launcher::settings(), size, launcher.view_panel());
        let snapshot = ui.snapshot(&theme::theme()).unwrap();
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
        let written = path.with_file_name(format!("{name}-tiny-skia.png"));
        let _ = std::fs::remove_file(&written);
        let _ = snapshot.matches_image(&path);
        assert!(std::fs::metadata(&written).unwrap().len() > 2_000);
    }

    #[test]
    fn a_person_is_found_and_written_to_or_called() {
        let (mut launcher, started) = opened();
        let _ = launcher.update(Message::Query("mart".into()));
        let titles: Vec<&str> = launcher.sections.iter().map(|s| s.title).collect();
        assert_eq!(titles[0], texts::CONTACTS.get());
        let names: Vec<String> = launcher.hits().map(|h| h.title.clone()).take(2).collect();
        assert_eq!(names, ["Léa Martin", "Martine Leroy"]);
        // By number, as typed in France.
        let _ = launcher.update(Message::Query("06 12 34".into()));
        assert_eq!(launcher.hits().next().unwrap().title, "Léa Martin");
        settled(&mut launcher);
        let _ = launcher.update(Message::Key(app::Key::Enter));
        assert_eq!(
            *started.lock().unwrap(),
            [["xdg-open", "mailto:lea.martin@example.org"]]
        );
        assert!(launcher.closing);
        // « Appeler » among the actions.
        let (mut launcher, started) = opened();
        let _ = launcher.update(Message::Query("lea".into()));
        settled(&mut launcher);
        let _ = launcher.update(Message::Key(app::Key::Actions));
        let call = launcher
            .hits()
            .position(|h| h.title.starts_with(&texts::contact_call("")))
            .unwrap();
        for _ in 0..call {
            let _ = launcher.update(Message::Key(app::Key::Down));
        }
        let _ = launcher.update(Message::Key(app::Key::Enter));
        assert_eq!(*started.lock().unwrap(), [["xdg-open", "tel:+33612345678"]]);
    }

    /// `launcher-contacts-{dark,light}` and `launcher-contacts-actions-{dark,light}`.
    #[test]
    fn captures_of_the_contacts() {
        for (which, name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
            color::set_active(which);
            let (mut launcher, _) = opened();
            let _ = launcher.update(Message::Query("mart".into()));
            settled(&mut launcher);
            capture(&launcher, &format!("launcher-contacts-{name}"));
            let _ = launcher.update(Message::Key(app::Key::Actions));
            settled(&mut launcher);
            capture(&launcher, &format!("launcher-contacts-actions-{name}"));
        }
        color::set_active(Theme::Dark);
    }
}
