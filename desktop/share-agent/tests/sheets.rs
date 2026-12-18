//! Lot AN-13: the sheets of receiving from Android devices. The choice of devices when one card
//! cannot do both, a Quick Share request with its four digits; what they answer, and the
//! captures `share-sheet-*` in `target/tmp`.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

    use iced_test::simulator::Simulator;
    use share_agent::controller::{Choice, Command, Show};
    use share_agent::nearby::Request;
    use share_agent::outgoing::{Apple, Shown};
    use share_agent::{Message, Sheet};
    use sherlock_ui::i18n::{self, Language};
    use sherlock_ui::{color, theme};

    fn request() -> Request {
        Request {
            id: 41,
            sender: String::from("Galaxy S24 de Camille"),
            kind: quick_share::Kind::Phone,
            pin: String::from("4821"),
            items: vec![
                String::from("IMG_20261218_142501.jpg"),
                String::from("IMG_20261218_142533.jpg"),
                String::from("Rendez-vous.pdf"),
            ],
            count: 3,
            size: 6_200_000,
        }
    }

    /// A sheet showing `show`, its main button armed.
    fn sheet(show: Show) -> (Sheet, mpsc::Receiver<Command>) {
        let (commands, answers) = mpsc::channel();
        let mut sheet = Sheet::new(commands);
        sheet.opaque = false;
        let _ = sheet.show(show);
        sheet.at(Duration::from_secs(9));
        (sheet, answers)
    }

    #[test]
    fn the_choice_of_devices_answers_by_its_rows_once_armed() {
        let (commands, answers) = mpsc::channel();
        let mut early = Sheet::new(commands);
        let _ = early.show(Show::Choose { minutes: 1 });
        // A click already on its way chooses nothing, Enter neither.
        let _ = early.update(Message::Choose(Choice::Android));
        let _ = early.update(Message::Primary);
        assert!(answers.try_recv().is_err());
        assert_eq!(early.cards.len(), 1);

        let (mut sheet, answers) = sheet(Show::Choose { minutes: 1 });
        let _ = sheet.update(Message::Choose(Choice::Android));
        assert_eq!(answers.try_recv(), Ok(Command::Choose(Choice::Android)));
        assert!(sheet.cards.is_empty());

        // « Annuler », or Escape, at once.
        let (mut sheet, answers) = self::sheet(Show::Choose { minutes: 1 });
        let _ = sheet.update(Message::Secondary);
        assert_eq!(answers.try_recv(), Ok(Command::Choose(Choice::Cancel)));
        // Closed by the agent (its wait over): gone.
        let (mut sheet, _) = self::sheet(Show::Choose { minutes: 1 });
        let _ = sheet.show(Show::CloseChoose);
        assert!(sheet.cards.is_empty());
    }

    #[test]
    fn a_quick_share_request_shows_its_code_and_is_answered() {
        let (mut sheet, answers) = sheet(Show::NearbyRequest(request()));
        {
            let mut ui =
                Simulator::with_size(launcher::settings(), (960.0, 600.0), sheet.view_sheet());
            assert!(ui.find("4821").is_ok());
            assert!(
                ui.find("Galaxy S24 de Camille veut t'envoyer 3 éléments")
                    .is_ok()
            );
            assert!(ui.find("Rendez-vous.pdf").is_ok());
        }
        let _ = sheet.update(Message::Primary);
        assert_eq!(
            answers.try_recv(),
            Ok(Command::NearbyAnswer {
                id: 41,
                accept: true
            })
        );
        let (mut sheet, answers) = self::sheet(Show::NearbyRequest(request()));
        let _ = sheet.update(Message::Secondary);
        assert_eq!(
            answers.try_recv(),
            Ok(Command::NearbyAnswer {
                id: 41,
                accept: false
            })
        );
        // The phone stopped, or the time is over: the sheet goes.
        let (mut sheet, _) = self::sheet(Show::NearbyRequest(request()));
        let _ = sheet.show(Show::CloseNearby(41));
        assert!(sheet.cards.is_empty());
    }

    /// `share-sheet-choose-dark`, `share-sheet-choose-light`, `share-sheet-quick-share-dark`,
    /// `share-sheet-quick-share-light`, and a hidden sender in English.
    #[test]
    fn captures_of_the_sheets() {
        let capture = |name: &str, sheet: &Sheet, theme: color::Theme, language: Language| {
            color::set_active(theme);
            i18n::set_thread_language(Some(language));
            let mut ui =
                Simulator::with_size(launcher::settings(), (960.0, 600.0), sheet.view_sheet());
            let snapshot = ui.snapshot(&theme::theme()).expect("a snapshot");
            let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
            let _ = std::fs::remove_file(path.with_file_name(format!("{name}-tiny-skia.png")));
            assert!(snapshot.matches_image(&path).expect("written"), "{name}");
            i18n::set_thread_language(None);
        };
        for (theme, suffix) in [(color::Theme::Dark, "dark"), (color::Theme::Light, "light")] {
            let (sheet, _) = sheet(Show::Choose { minutes: 1 });
            capture(
                &format!("share-sheet-choose-{suffix}"),
                &sheet,
                theme,
                Language::French,
            );
            let (sheet, _) = self::sheet(Show::NearbyRequest(request()));
            capture(
                &format!("share-sheet-quick-share-{suffix}"),
                &sheet,
                theme,
                Language::French,
            );
        }
        // Lot AN-14: the picker with a linked phone, two Quick Share devices and an iPhone;
        // then sending to one, its four digits shown until it answers.
        let device = |id: &str, name: &str| owly_session::event::Device {
            id: id.to_owned(),
            name: name.to_owned(),
        };
        for (theme, suffix) in [(color::Theme::Dark, "dark"), (color::Theme::Light, "light")] {
            let (sheet, _) = self::sheet(Show::Send(Shown::Picker {
                count: 2,
                wifi_cut: false,
                phones: vec![device("4f3a9c1e2b7d4e8f9a0b1c2d3e4f5a6b", "Galaxy S24")],
                devices: vec![device("abc", "iPhone de Camille")],
                // The spinner turns with the clock: the capture shows the looking ended.
                searching: false,
                apple: Apple::Looked,
                nearby: vec![
                    device("quickshare:a", "Pixel 9 de Louis"),
                    device("quickshare:b", "Galaxy Tab S9"),
                ],
                quick: true,
            }));
            capture(
                &format!("share-sheet-picker-android-{suffix}"),
                &sheet,
                theme,
                Language::French,
            );
            // Lot AN-15: the QR code a Galaxy scans; a fixed key so the capture stays the same.
            let (sheet, _) = self::sheet(Show::Send(Shown::Code {
                count: 2,
                url: format!(
                    "{}AAICxqJv7gK3l0mY5mY0c1nq0u3cJ3fJ1Gd3m3cVxkqf3w",
                    quick_share::qr::URL
                ),
            }));
            capture(
                &format!("share-sheet-code-{suffix}"),
                &sheet,
                theme,
                Language::French,
            );
            let (sheet, _) = self::sheet(Show::Send(Shown::Progress {
                name: String::from("Pixel 9 de Louis"),
                accepted: false,
                sent: 0,
                total: 0,
                pin: Some(String::from("7310")),
            }));
            capture(
                &format!("share-sheet-sending-code-{suffix}"),
                &sheet,
                theme,
                Language::French,
            );
        }
        let hidden = Request {
            sender: String::new(),
            items: vec![String::from("https://example.org")],
            count: 1,
            ..request()
        };
        let (sheet, _) = sheet(Show::NearbyRequest(hidden));
        capture(
            "share-sheet-quick-share-english-dark",
            &sheet,
            color::Theme::Dark,
            Language::English,
        );
        color::set_active(color::Theme::Dark);
    }
}
