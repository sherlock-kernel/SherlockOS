//! The password sheet (lot UX-01): a question shown and answered, a wrong password, Escape, the
//! fingerprint reader, the application that asks, and the captures `auth-sheet-*` in
//! `target/tmp`.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use auth_agent::app::{Hint, Message, Phase, Reader, on_event};
    use auth_agent::who::{Apps, Asker};
    use auth_agent::{Sheet, surface};
    use iced::futures::channel::oneshot::Receiver;
    use iced::keyboard::{self, key::Named};
    use iced::window::Id;
    use iced_exwlshell::reexport::{KeyboardInteractivity, Layer};
    use iced_test::simulator::Simulator;
    use sherlock_ui::auth as look;
    use sherlock_ui::i18n::{self, Language};
    use sherlock_ui::{color, motion, theme};
    use system_services::agent::{Asked, Event, Said};
    use system_services::secret::Secret;

    /// No application installed: the tests that want one give their own.
    fn no_apps() -> Apps {
        Apps::default()
    }

    fn sheet() -> Sheet {
        let mut sheet = Sheet::new(no_apps);
        // The session's account, whatever the test runs as.
        sheet.user = Some("dorian".into());
        sheet
    }

    /// « Réduire les animations » is a setting of the whole process: the tests that turn it
    /// on, and those that watch something move, run one after the other.
    fn motion_alone() -> std::sync::MutexGuard<'static, ()> {
        static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        ALONE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// polkit's question `cookie`, and where its answer arrives.
    fn question(cookie: &str, again: bool) -> (Asked, Receiver<Option<Secret>>) {
        Asked::new(
            cookie,
            "org.sherlockos.update.settings",
            "Ton mot de passe est nécessaire pour changer les réglages des mises à jour automatiques",
            "dorian",
            again,
        )
    }

    /// The answer the agent received, if any.
    fn answered(receiver: &mut Receiver<Option<Secret>>) -> Option<Option<String>> {
        receiver
            .try_recv()
            .ok()
            .flatten()
            .map(|password| password.map(|p| p.as_str().to_owned()))
    }

    /// Shows `asked` and plays the surface's arrival, the opening settled.
    fn show(sheet: &mut Sheet, asked: Asked) {
        let _ = sheet.update(Message::Polkit(Event::Asked(asked)));
        let id = sheet.surface.expect("a surface for the question");
        let _ = sheet.update(Message::Surface(id));
        // A surface with alpha, whatever drew before in this process.
        sheet.opaque = false;
        sheet.at(Duration::from_secs(5));
    }

    #[test]
    fn the_surface_covers_the_screen_and_takes_the_keyboard() {
        let surface = surface();
        assert_eq!(surface.layer, Layer::Overlay);
        assert_eq!(
            surface.keyboard_interactivity,
            KeyboardInteractivity::Exclusive
        );
        assert_eq!(surface.namespace.as_deref(), Some("sherlockos-auth"));
    }

    #[test]
    fn a_question_opens_the_sheet_and_the_password_typed_answers_it() {
        let _alone = motion_alone();
        let mut sheet = sheet();
        assert!(sheet.surface.is_none(), "no surface without a question");
        let (asked, mut answer) = question("c1", false);
        show(&mut sheet, asked);
        assert!((sheet.presence() - 1.0).abs() < 0.01, "open");
        // Nothing typed: Enter sends nothing.
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), None);
        let _ = sheet.update(Message::Typed("s3cret".into()));
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), Some(Some("s3cret".into())));
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.phase, Phase::Checking);
        assert!(shown.password.is_empty(), "the field no longer holds it");
        assert_eq!(shown.hint().map(|(kind, _)| kind), Some(Hint::Checking));
        // While PAM checks, nothing more is typed.
        let _ = sheet.update(Message::Typed("more".into()));
        assert!(sheet.question.as_ref().unwrap().password.is_empty());
    }

    #[test]
    fn a_wrong_password_is_said_shakes_the_field_and_is_asked_again() {
        let _alone = motion_alone();
        let mut sheet = sheet();
        let (asked, _first) = question("c1", false);
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Typed("faux".into()));
        let _ = sheet.update(Message::Submit);
        let (again, mut answer) = question("c1", true);
        let _ = sheet.update(Message::Polkit(Event::Asked(again)));
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.phase, Phase::Asking);
        assert!(shown.wrong && shown.password.is_empty());
        let (kind, line) = shown.hint().unwrap();
        assert_eq!(kind, Hint::Problem);
        assert_eq!(line, "Mot de passe incorrect. Réessaie.");
        // The field swings, then rests.
        let start = Duration::from_secs(5);
        let swings: Vec<f32> = [40, 110, 190, 440, 460]
            .into_iter()
            .map(|ms| {
                sheet.at(start + Duration::from_millis(ms));
                sheet.shake()
            })
            .collect();
        assert!(swings[0] > 1.0, "{swings:?}");
        assert!(swings[1] < -1.0, "{swings:?}");
        assert!(swings[3].abs() < 1.0, "{swings:?}");
        assert_eq!(swings[4], 0.0);
        // « Réduire les animations »: the sentence says it, nothing moves.
        motion::set_thread_still(Some(true));
        sheet.at(start + Duration::from_millis(40));
        assert_eq!(sheet.shake(), 0.0);
        motion::set_thread_still(None);
        // The second try is answered as the first.
        let _ = sheet.update(Message::Typed("juste".into()));
        assert_eq!(sheet.question.as_ref().unwrap().hint(), None);
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), Some(Some("juste".into())));
    }

    #[test]
    fn escape_cancels_and_the_sheet_leaves() {
        let _alone = motion_alone();
        let mut sheet = sheet();
        let (asked, mut answer) = question("c1", false);
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Typed("half".into()));
        let escape = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Escape),
            modified_key: keyboard::Key::Named(Named::Escape),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        });
        let message = on_event(escape, iced::event::Status::Ignored, Id::unique()).unwrap();
        assert!(matches!(message, Message::Cancel));
        let _ = sheet.update(message);
        assert_eq!(answered(&mut answer), Some(None), "polkit is told no");
        assert!(sheet.question.as_ref().unwrap().password.is_empty());
        // The agent ends the question: the card goes, the surface after its fade.
        let _ = sheet.update(Message::Polkit(Event::Done("c1".into(), false)));
        assert!(sheet.question.is_none());
        assert!(sheet.surface.is_some(), "still fading out");
        sheet.at(Duration::from_secs(5) + look::CLOSE / 2);
        let _ = sheet.settle();
        assert!(sheet.surface.is_some());
        assert!(sheet.presence() < 1.0 && sheet.presence() > 0.0);
        sheet.at(Duration::from_secs(5) + look::CLOSE + Duration::from_millis(1));
        let _ = sheet.settle();
        assert!(sheet.surface.is_none(), "gone");
    }

    #[test]
    fn a_question_polkit_takes_back_closes_the_sheet() {
        let _alone = motion_alone();
        let mut sheet = sheet();
        let (asked, _answer) = question("c1", false);
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Polkit(Event::Cancelled("c1".into())));
        assert!(sheet.question.is_none());
        // Another question's end changes nothing.
        let (asked, _answer) = question("c2", false);
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Polkit(Event::Done("c1".into(), false)));
        assert!(sheet.question.is_some());
    }

    #[test]
    fn an_accepted_password_is_said_then_the_sheet_leaves() {
        let _alone = motion_alone();
        let mut sheet = sheet();
        let (asked, _answer) = question("c1", false);
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Typed("juste".into()));
        let _ = sheet.update(Message::Submit);
        let _ = sheet.update(Message::Polkit(Event::Done("c1".into(), true)));
        let shown = sheet.question.as_ref().unwrap();
        assert!(matches!(shown.phase, Phase::Allowed(_)));
        assert_eq!(shown.hint().unwrap().0, Hint::Allowed);
        // Escape no longer cancels what is done.
        let _ = sheet.update(Message::Cancel);
        assert!(sheet.question.is_some());
        let mut now = Duration::from_secs(5) + look::SUCCESS / 2;
        sheet.at(now);
        let _ = sheet.settle();
        assert!(sheet.question.is_some(), "its check still shows");
        now += look::SUCCESS;
        sheet.at(now);
        let _ = sheet.settle();
        assert!(sheet.question.is_none() && sheet.surface.is_some());
        sheet.at(now + look::CLOSE + Duration::from_millis(1));
        let _ = sheet.settle();
        assert!(sheet.surface.is_none());
    }

    #[test]
    fn under_reduced_motion_the_sheet_comes_and_goes_at_once() {
        let _alone = motion_alone();
        motion::set_thread_still(Some(true));
        let mut sheet = sheet();
        let (asked, _answer) = question("c1", false);
        let _ = sheet.update(Message::Polkit(Event::Asked(asked)));
        let id = sheet.surface.unwrap();
        let _ = sheet.update(Message::Surface(id));
        assert_eq!(sheet.presence(), 1.0);
        assert_eq!(sheet.scale(), 1.0);
        let _ = sheet.update(Message::Polkit(Event::Done("c1".into(), true)));
        assert!(sheet.question.is_none() && sheet.surface.is_none());
        motion::set_thread_still(None);
    }

    #[test]
    fn the_fingerprint_reader_is_said_and_its_failure_too() {
        let _alone = motion_alone();
        let mut sheet = sheet();
        let (asked, mut answer) = question("c1", false);
        show(&mut sheet, asked);
        let say = |sheet: &mut Sheet, said: Said| {
            let _ = sheet.update(Message::Polkit(Event::Said("c1".into(), said)));
        };
        say(&mut sheet, Said::Fingerprint);
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.reader, Reader::Waiting);
        assert_eq!(shown.hint().unwrap().0, Hint::Fingerprint);
        // The password can be typed meanwhile: it waits for PAM to ask.
        let _ = sheet.update(Message::Typed("juste".into()));
        say(&mut sheet, Said::Error("Verification timed out".into()));
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.reader, Reader::Failed);
        assert_eq!(
            shown.hint().unwrap(),
            (
                Hint::Problem,
                "Empreinte non reconnue. Saisis ton mot de passe.".into()
            )
        );
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), Some(Some("juste".into())));
        // A finger taken ends the question without any password.
        let (asked, _answer) = question("c2", false);
        let mut sheet = self::sheet();
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Polkit(Event::Said("c2".into(), Said::Fingerprint)));
        let _ = sheet.update(Message::Polkit(Event::Done("c2".into(), true)));
        assert!(matches!(
            sheet.question.as_ref().unwrap().phase,
            Phase::Allowed(_)
        ));
        // What PAM says besides is shown in its own words; another question's is not.
        let (asked, _answer) = question("c3", false);
        let mut sheet = self::sheet();
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Polkit(Event::Said(
            "other".into(),
            Said::Info("Not for this one".into()),
        )));
        assert_eq!(sheet.question.as_ref().unwrap().hint(), None);
        let _ = sheet.update(Message::Polkit(Event::Said(
            "c3".into(),
            Said::Info("Account locked for 10 minutes".into()),
        )));
        assert_eq!(
            sheet.question.as_ref().unwrap().hint(),
            Some((Hint::Said, "Account locked for 10 minutes".into()))
        );
    }

    /// Lot UX-05: a secret NetworkManager asks is a question of the same sheet, in its own
    /// words. Until then nobody asked it, and the connection failed.
    #[test]
    fn a_connection_s_password_is_asked_in_the_words_of_a_network() {
        use system_services::network_agent as agent;
        let new_sheet = sheet;
        let asked_for = |action: &str, secret: &str, again: bool| {
            let (mut asked, answer) = Asked::new("network-0", action, "", "dorian", again);
            let details = [
                (agent::DETAIL_NETWORK, "Bureau"),
                (agent::DETAIL_SECRET, secret),
            ];
            for (key, value) in details {
                asked.details.insert(key.to_owned(), value.to_owned());
            }
            (asked, answer)
        };
        let mut sheet = new_sheet();
        let (asked, mut answer) = asked_for(agent::ACTION_VPN, "password", false);
        show(&mut sheet, asked);
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.title(), "Mot de passe du VPN");
        assert_eq!(
            shown.needed(),
            "Le VPN «\u{a0}Bureau\u{a0}» demande son mot de passe pour se connecter."
        );
        assert_eq!(shown.hint(), None);
        assert_eq!(shown.answer_label(), Some("Se connecter"));
        assert_eq!(
            shown.detail_lines(),
            [
                ("Connexion", "Bureau".to_owned()),
                ("Secret demandé", "password".to_owned())
            ]
        );
        // The session's own account is not named, and nothing of polkit shows.
        {
            let mut ui =
                Simulator::with_size(launcher::settings(), (1280.0, 720.0), sheet.view_sheet());
            assert!(ui.find("Se connecter").is_ok() && ui.find("Autoriser").is_err());
            assert!(ui.find("Mot de passe du VPN").is_ok());
            assert!(ui.find("Pour le compte\u{a0}: dorian").is_err());
        }
        // Typed and sent: NetworkManager's agent receives it; its « Done » closes the sheet
        // without « Autorisé ».
        let _ = sheet.update(Message::Typed("not-a-real-key".into()));
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), Some(Some("not-a-real-key".into())));
        let _ = sheet.update(Message::Polkit(Event::Done("network-0".into(), false)));
        assert!(sheet.question.is_none());

        // Asked again because the password was refused: said at once, in a network's words.
        let mut sheet = new_sheet();
        let (asked, _answer) = asked_for(agent::ACTION_VPN, "password", true);
        show(&mut sheet, asked);
        let (kind, line) = sheet.question.as_ref().unwrap().hint().unwrap();
        assert_eq!(kind, Hint::Problem);
        assert_eq!(line, "Le mot de passe a été refusé. Réessaie.");

        // The other kinds, and a secret that is not the usual password.
        for (action, secret, title, needed) in [
            (
                agent::ACTION_ENTERPRISE,
                "password",
                "Mot de passe du réseau d'entreprise",
                "Le réseau «\u{a0}Bureau\u{a0}» demande le mot de passe de ton compte.",
            ),
            (
                agent::ACTION_VPN,
                "otp",
                "Mot de passe du VPN",
                "«\u{a0}Bureau\u{a0}» demande\u{a0}: otp",
            ),
            (
                agent::ACTION_OTHER,
                "password",
                "Mot de passe de la connexion",
                "La connexion «\u{a0}Bureau\u{a0}» demande son mot de passe.",
            ),
        ] {
            let mut sheet = new_sheet();
            let (asked, _answer) = asked_for(action, secret, false);
            show(&mut sheet, asked);
            let shown = sheet.question.as_ref().unwrap();
            assert_eq!(
                (shown.title().as_str(), shown.needed().as_str()),
                (title, needed)
            );
        }
        // What a VPN's plugin says itself is the sentence.
        let mut sheet = new_sheet();
        let (mut asked, _answer) = asked_for(agent::ACTION_VPN, "otp", false);
        asked.message = "Code de ton application".into();
        show(&mut sheet, asked);
        assert_eq!(
            sheet.question.as_ref().unwrap().needed(),
            "Code de ton application"
        );
        // The kit's names of the actions are the agent's.
        assert_eq!(look::network::ENTERPRISE, agent::ACTION_ENTERPRISE);
        assert_eq!(look::network::VPN, agent::ACTION_VPN);
        assert_eq!(look::network::OTHER, agent::ACTION_OTHER);
    }

    /// A question of the keyring's prompter, as `gnome-keyring-daemon` words the unlocking of
    /// a keyring.
    fn keyring(action: &str, again: bool) -> (Asked, Receiver<Option<Secret>>) {
        use system_services::agent::Choice;
        use system_services::prompter;
        let message = "Déverrouiller le trousseau de connexion";
        let (mut asked, answer) = Asked::new("keyring-0", action, message, "dorian", again);
        let details = [
            (prompter::DETAIL_TITLE, "Déverrouiller le trousseau"),
            (
                prompter::DETAIL_DESCRIPTION,
                "Le trousseau de connexion n'a pas été déverrouillé à l'ouverture de la session.",
            ),
            (prompter::DETAIL_CALLER, "gnome-keyring-daemon"),
        ];
        for (key, value) in details {
            asked.details.insert(key.to_owned(), value.to_owned());
        }
        if again {
            let warning = "Le mot de passe de déverrouillage est incorrect";
            asked
                .details
                .insert(prompter::DETAIL_WARNING.to_owned(), warning.to_owned());
        }
        if action == prompter::ACTION_PASSWORD {
            let label = "Déverrouiller ce trousseau à chaque connexion";
            asked.choice = Some(Choice::new(label, false));
        }
        (asked, answer)
    }

    /// Lot UX-04: what the keyring asks through gcr's prompter is a question of the same
    /// sheet, in the keyring's own words, with its box to tick. Until then GNOME's dialog
    /// asked it.
    #[test]
    fn the_keyring_s_password_is_asked_in_its_words_with_its_box() {
        use system_services::prompter;
        // The kit names the questions as the prompter does.
        assert_eq!(look::keyring::PASSWORD, prompter::ACTION_PASSWORD);
        assert_eq!(look::keyring::NEW, prompter::ACTION_NEW);
        assert_eq!(look::keyring::CONFIRM, prompter::ACTION_CONFIRM);
        let mut sheet = sheet();
        let (asked, mut answer) = keyring(prompter::ACTION_PASSWORD, false);
        let choice = asked.choice.clone().unwrap();
        show(&mut sheet, asked);
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.title(), "Déverrouiller le trousseau de connexion");
        assert_eq!(
            shown.needed(),
            "Le trousseau de connexion n'a pas été déverrouillé à l'ouverture de la session."
        );
        assert_eq!(shown.hint(), None);
        assert_eq!(shown.answer_label(), Some("Déverrouiller"));
        assert_eq!(shown.cancel_label(), "Annuler");
        assert_eq!(
            shown.detail_lines(),
            [
                ("Demandé par", "gnome-keyring-daemon".to_owned()),
                ("Sujet", "Déverrouiller le trousseau".to_owned())
            ]
        );
        {
            let mut ui =
                Simulator::with_size(launcher::settings(), (1280.0, 720.0), sheet.view_sheet());
            assert!(ui.find("Déverrouiller").is_ok() && ui.find("Autoriser").is_err());
            assert!(
                ui.find("Déverrouiller ce trousseau à chaque connexion")
                    .is_ok()
            );
            // Not the administrator's password: no account is named.
            assert!(ui.find("Pour le compte\u{a0}: dorian").is_err());
        }
        // Nothing typed: nothing to send. The box ticked, a password typed: both go back.
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), None);
        let _ = sheet.update(Message::Choice(true));
        let _ = sheet.update(Message::Typed("not-a-real-password".into()));
        let _ = sheet.update(Message::Submit);
        assert_eq!(
            answered(&mut answer),
            Some(Some("not-a-real-password".into()))
        );
        assert!(choice.chosen());
        // Refused by the keyring: the same question again, said in the keyring's words.
        let (asked, _answer) = keyring(prompter::ACTION_PASSWORD, true);
        let _ = sheet.update(Message::Polkit(Event::Asked(asked)));
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(
            shown.hint(),
            Some((
                Hint::Problem,
                "Le mot de passe de déverrouillage est incorrect".to_owned()
            ))
        );
        assert!(shown.password.is_empty());
        // The prompt stopped: the sheet leaves, without « Autorisé » (nobody knows here
        // whether the password was right).
        let _ = sheet.update(Message::Polkit(Event::Done("keyring-0".into(), false)));
        assert!(sheet.question.is_none());

        // A caller that says nothing: our words, and the program by its name.
        let mut sheet = self::sheet();
        let (mut asked, _answer) = Asked::new("keyring-1", look::keyring::PASSWORD, "", "", false);
        asked
            .details
            .insert(prompter::DETAIL_CALLER.to_owned(), "pinentry-gnome3".into());
        asked
            .details
            .insert(prompter::DETAIL_CANCEL.to_owned(), "Plus tard".into());
        show(&mut sheet, asked);
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.title(), "Mot de passe demandé");
        assert_eq!(
            shown.needed(),
            "«\u{a0}pinentry-gnome3\u{a0}» attend ta réponse."
        );
        assert_eq!(shown.cancel_label(), "Plus tard");
    }

    /// A new password is typed twice, and sent once the two are the same; a yes or a no has
    /// no field, and a click accepts it only once it was seen.
    #[test]
    fn a_new_password_is_typed_twice_and_a_yes_waits_to_be_seen() {
        use system_services::prompter;
        let mut sheet = sheet();
        let (asked, mut answer) = keyring(prompter::ACTION_NEW, false);
        show(&mut sheet, asked);
        assert_eq!(
            sheet.question.as_ref().unwrap().answer_label(),
            Some("Continuer")
        );
        {
            let mut ui =
                Simulator::with_size(launcher::settings(), (1280.0, 720.0), sheet.view_sheet());
            assert!(ui.find("Nouveau mot de passe").is_ok());
            assert!(ui.find("Encore une fois").is_ok());
        }
        let _ = sheet.update(Message::Typed("not-a-real-password".into()));
        let _ = sheet.update(Message::TypedAgain("not-a-real".into()));
        assert_eq!(
            sheet.question.as_ref().unwrap().hint(),
            Some((
                Hint::Problem,
                "Les deux mots de passe ne sont pas les mêmes.".to_owned()
            ))
        );
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), None, "two different passwords");
        let _ = sheet.update(Message::TypedAgain("not-a-real-password".into()));
        assert_eq!(sheet.question.as_ref().unwrap().hint(), None);
        let _ = sheet.update(Message::Submit);
        assert_eq!(
            answered(&mut answer),
            Some(Some("not-a-real-password".into()))
        );
        let question = sheet.question.as_ref().unwrap();
        assert!(question.password.is_empty() && question.again.is_empty());

        // A yes or a no: no field; a click at once accepts nothing.
        let mut sheet = self::sheet();
        let start = Duration::from_secs(3);
        sheet.at(start);
        let (asked, mut answer) = keyring(prompter::ACTION_CONFIRM, false);
        show(&mut sheet, asked);
        sheet.at(start + Duration::from_millis(100));
        {
            let mut ui =
                Simulator::with_size(launcher::settings(), (1280.0, 720.0), sheet.view_sheet());
            assert!(ui.find("Mot de passe").is_err(), "no field");
            assert!(ui.find("Continuer").is_ok());
        }
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), None, "not seen yet");
        sheet.at(start + look::keyring::ARMING);
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), Some(Some(String::new())));
    }

    /// A question of the Bluetooth agent about the fictitious device « Clavier de test ».
    fn bluetooth(
        action: &str,
        code: Option<&str>,
        service: Option<&str>,
    ) -> (Asked, Receiver<Option<Secret>>) {
        use system_services::bluetooth_agent as agent;
        let (mut asked, answer) = Asked::new("bluetooth-0", action, "", "dorian", false);
        let details = [
            (agent::DETAIL_DEVICE, Some("Clavier de test")),
            (agent::DETAIL_ADDRESS, Some("AA:BB:CC:00:00:01")),
            (agent::DETAIL_CODE, code),
            (agent::DETAIL_SERVICE, service),
        ];
        for (key, value) in details {
            if let Some(value) = value {
                asked.details.insert(key.to_owned(), value.to_owned());
            }
        }
        (asked, answer)
    }

    /// Lot UX-06: a device that asks to pair is a question of the same sheet, with its code
    /// and no password. It comes without having been asked for: nothing accepts it but a
    /// click, and not at once.
    #[test]
    fn a_device_that_asks_to_pair_shows_its_code_and_waits_for_a_click() {
        use system_services::bluetooth_agent as agent;
        let mut sheet = sheet();
        let (asked, mut answer) = bluetooth(agent::ACTION_CONFIRM, Some("004271"), None);
        // Shown at the fifth second of the sheet's clock.
        let start = Duration::from_secs(5);
        sheet.at(start);
        show(&mut sheet, asked);
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.title(), "Appairage Bluetooth");
        assert_eq!(
            shown.needed(),
            "«\u{a0}Clavier de test\u{a0}» demande à s'appairer. Vérifie qu'il affiche le même code."
        );
        assert_eq!(shown.code().as_deref(), Some("004 271"));
        assert_eq!(shown.answer_label(), Some("Confirmer"));
        assert_eq!(shown.cancel_label(), "Refuser");
        let (kind, line) = shown.hint().unwrap();
        assert_eq!(kind, Hint::Said);
        assert_eq!(line, "N'accepte que si cette demande vient de toi.");
        assert_eq!(
            shown.detail_lines(),
            [
                ("Appareil", "Clavier de test".to_owned()),
                ("Adresse", "AA:BB:CC:00:00:01".to_owned()),
            ]
        );
        {
            let mut ui =
                Simulator::with_size(launcher::settings(), (1280.0, 720.0), sheet.view_sheet());
            assert!(ui.find("004 271").is_ok() && ui.find("Confirmer").is_ok());
            // No password field, no eye.
            assert!(ui.find("Mot de passe").is_err());
            assert!(ui.find("Autoriser").is_err() && ui.find("Annuler").is_err());
        }
        // Just shown: a click on « Confirmer » does nothing yet, whatever sends it; Enter in
        // a field cannot, there is none.
        assert!(!shown.armed(start) && !shown.ready(start));
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), None);
        assert_eq!(sheet.question.as_ref().unwrap().phase, Phase::Asking);
        {
            let mut ui =
                Simulator::with_size(launcher::settings(), (1280.0, 720.0), sheet.view_sheet());
            let _ = ui.click("Confirmer");
            assert!(
                ui.into_messages().next().is_none(),
                "the button is not alive yet"
            );
        }
        // Past the delay, the click accepts: an empty answer, no password.
        let later = start + look::bluetooth::ARMING;
        sheet.at(later);
        assert!(sheet.question.as_ref().unwrap().ready(later));
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut answer), Some(Some(String::new())));

        // « Refuser », or Escape, refuses at once.
        let mut sheet = self::sheet();
        let (asked, mut answer) = bluetooth(agent::ACTION_TYPE, Some("123456"), None);
        show(&mut sheet, asked);
        assert_eq!(
            sheet.question.as_ref().unwrap().needed(),
            "«\u{a0}Clavier de test\u{a0}» demande à s'appairer. Saisis ce code sur l'appareil, puis confirme."
        );
        let _ = sheet.update(Message::Cancel);
        assert_eq!(answered(&mut answer), Some(None));

        // A code the device asks for: shown, with « Fermer » alone.
        let mut sheet = self::sheet();
        let (asked, _answer) = bluetooth(agent::ACTION_SHOW, Some("4071"), None);
        show(&mut sheet, asked);
        sheet.at(Duration::from_secs(9));
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.code().as_deref(), Some("4071"));
        assert_eq!(shown.answer_label(), None);
        assert_eq!(shown.cancel_label(), "Fermer");
        assert_eq!(shown.hint(), None);
        assert!(!shown.ready(Duration::from_secs(9)), "nothing to accept");
        // The agent's « Done » (the device is paired) closes it.
        let _ = sheet.update(Message::Polkit(Event::Done("bluetooth-0".into(), false)));
        assert!(sheet.question.is_none());
        // The kit's names of the actions are the agent's.
        assert_eq!(look::bluetooth::CONFIRM, agent::ACTION_CONFIRM);
        assert_eq!(look::bluetooth::TYPE, agent::ACTION_TYPE);
        assert_eq!(look::bluetooth::SHOW, agent::ACTION_SHOW);
        assert_eq!(look::bluetooth::SERVICE, agent::ACTION_SERVICE);
    }

    #[test]
    fn a_service_that_asks_to_connect_is_said_by_what_it_is_for() {
        use system_services::bluetooth_agent as agent;
        for (uuid, needed) in [
            (
                "0000110b-0000-1000-8000-00805f9b34fb",
                "«\u{a0}Clavier de test\u{a0}» demande à se connecter pour le son.",
            ),
            (
                "00001124-0000-1000-8000-00805f9b34fb",
                "«\u{a0}Clavier de test\u{a0}» demande à se connecter comme clavier ou souris.",
            ),
            (
                "00001105-0000-1000-8000-00805f9b34fb",
                "«\u{a0}Clavier de test\u{a0}» demande à échanger des fichiers.",
            ),
            (
                "0000112f-0000-1000-8000-00805f9b34fb",
                "«\u{a0}Clavier de test\u{a0}» demande l'accès aux contacts et aux messages.",
            ),
            (
                "6e400001-b5a3-f393-e0a9-e50e24dcca9e",
                "«\u{a0}Clavier de test\u{a0}» demande à utiliser un service Bluetooth.",
            ),
        ] {
            let mut sheet = sheet();
            let (asked, _answer) = bluetooth(agent::ACTION_SERVICE, None, Some(uuid));
            show(&mut sheet, asked);
            let shown = sheet.question.as_ref().unwrap();
            assert_eq!(shown.title(), "Connexion Bluetooth");
            assert_eq!(shown.needed(), needed);
            assert_eq!(shown.code(), None);
            assert_eq!(shown.answer_label(), Some("Autoriser"));
            assert_eq!(
                shown.detail_lines().last().unwrap(),
                &("Service", uuid.to_owned())
            );
        }
    }

    /// A question of polkit asked again as its first is not said wrong: only its second try
    /// is, as before the lot.
    #[test]
    fn a_first_question_of_polkit_is_never_said_wrong() {
        let mut sheet = sheet();
        let (asked, _answer) = question("c1", true);
        show(&mut sheet, asked);
        assert_eq!(sheet.question.as_ref().unwrap().hint(), None);
    }

    #[test]
    fn a_second_question_waits_for_the_first() {
        let _alone = motion_alone();
        let mut sheet = sheet();
        let (first, _a) = question("c1", false);
        let (second, mut b) = question("c2", false);
        let (third, _c) = question("c3", false);
        show(&mut sheet, first);
        let _ = sheet.update(Message::Polkit(Event::Asked(second)));
        let _ = sheet.update(Message::Polkit(Event::Asked(third)));
        assert_eq!(sheet.question.as_ref().unwrap().asked.cookie, "c1");
        assert_eq!(sheet.waiting.len(), 2);
        // One that waits is taken back: it never shows.
        let _ = sheet.update(Message::Polkit(Event::Cancelled("c3".into())));
        assert_eq!(sheet.waiting.len(), 1);
        let surface = sheet.surface;
        let _ = sheet.update(Message::Polkit(Event::Done("c1".into(), false)));
        // The next one takes the place of the first, on the same surface, its field empty.
        let shown = sheet.question.as_ref().unwrap();
        assert_eq!(shown.asked.cookie, "c2");
        assert!(shown.password.is_empty() && !shown.wrong);
        assert_eq!(sheet.surface, surface);
        let _ = sheet.update(Message::Typed("x".into()));
        let _ = sheet.update(Message::Submit);
        assert_eq!(answered(&mut b), Some(Some("x".into())));
    }

    #[test]
    fn the_title_says_what_is_asked_in_a_plain_sentence() {
        i18n::set_thread_language(Some(Language::French));
        let title = |action: &str, message: &str, details: &[(&str, &str)]| {
            let (asked, _) = Asked::new("c", action, message, "dorian", false);
            let details: HashMap<String, String> = details
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            let mut sheet = sheet();
            show(&mut sheet, asked.from("", &details));
            let shown = sheet.question.as_ref().unwrap();
            (shown.title(), shown.detail_lines())
        };
        // An action SherlockOS knows: its own sentence, polkit's kept in the details.
        let (text, details) = title(
            "org.sherlockos.update.settings",
            "Authentication is required to change the settings of the automatic updates",
            &[("polkit.subject-pid", "4242")],
        );
        assert_eq!(text, "Changer les réglages des mises à jour automatiques");
        assert_eq!(
            details,
            [
                ("Action", "org.sherlockos.update.settings".to_owned()),
                (
                    "Message du système",
                    "Authentication is required to change the settings of the automatic updates"
                        .to_owned()
                ),
            ]
        );
        // A service: what is asked of it, and its unit in the details.
        let (text, details) = title(
            "org.freedesktop.systemd1.manage-units",
            "Authentication is required to restart 'cups.service'.",
            &[("unit", "cups.service"), ("verb", "restart")],
        );
        assert_eq!(text, "Redémarrer le service cups");
        assert_eq!(details[0], ("Service", "cups.service".to_owned()));
        // pkexec: the command in the details.
        let (text, details) = title(
            "org.freedesktop.policykit.exec",
            "Authentication is needed to run `/usr/bin/true' as the super user",
            &[
                ("program", "/usr/bin/true"),
                ("command_line", "/usr/bin/true --now"),
            ],
        );
        assert_eq!(text, "Lancer une commande en tant qu'administrateur");
        assert_eq!(details[0], ("Commande", "/usr/bin/true --now".to_owned()));
        // An action nobody knows: polkit's own message, without its period, said once.
        let (text, details) = title(
            "com.example.do",
            "Authentication is required to do it.",
            &[],
        );
        assert_eq!(text, "Authentication is required to do it");
        assert_eq!(details, [("Action", "com.example.do".to_owned())]);
        let (text, _) = title("com.example.do", "", &[]);
        assert_eq!(text, "Mot de passe demandé");
        i18n::set_thread_language(None);
    }

    /// A folder laid out as `/proc` and as the data directories, for `who`.
    struct Machine(PathBuf);

    impl Machine {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("auth-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, relative: &str, content: &str) {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }

        /// A process: its parent, its program, its cgroup.
        fn process(&self, pid: u32, parent: u32, exe: &str, cgroup: &str) {
            let name = Path::new(exe).file_name().unwrap().to_string_lossy();
            self.write(
                &format!("proc/{pid}/stat"),
                &format!("{pid} ({name}) S {parent} {pid} {pid} 0 -1"),
            );
            self.write(&format!("proc/{pid}/cmdline"), &format!("{exe}\0"));
            self.write(&format!("proc/{pid}/cgroup"), &format!("0::{cgroup}\n"));
            std::os::unix::fs::symlink(exe, self.0.join(format!("proc/{pid}/exe"))).unwrap();
        }

        fn apps(&self) -> Apps {
            let dirs = mime_apps::Dirs {
                config_home: self.0.join("config"),
                config_dirs: Vec::new(),
                data_home: self.0.join("data"),
                data_dirs: vec![self.0.join("usr/share")],
            };
            Apps {
                entries: mime_apps::read_applications(&dirs, &[String::from("fr")]),
                proc: mime_apps::identity::Proc::new(self.0.join("proc")),
                path: vec![PathBuf::from("/usr/bin")],
                icons: None,
            }
        }
    }

    impl Drop for Machine {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_application_that_asks_is_found_from_its_process_or_its_parents() {
        let machine = Machine::new("who");
        machine.write(
            "usr/share/applications/org.sherlockos.ControlRoom.desktop",
            "[Desktop Entry]\nType=Application\nName=Control Room\nName[fr]=Control Room\n\
             Exec=/opt/sherlockos/control-room\nIcon=control-room\n",
        );
        machine.write(
            "usr/share/applications/inquiry.desktop",
            "[Desktop Entry]\nType=Application\nName=Inquiry\nExec=/opt/sherlockos/inquiry\n",
        );
        let session = "/user.slice/user-1000.slice/session-2.scope";
        // Control Room asks through `pkexec`: polkit names Control Room itself.
        machine.process(200, 100, "/opt/sherlockos/control-room", session);
        // A command typed in Inquiry: `systemctl`, child of the shell, child of the terminal.
        machine.process(300, 100, "/opt/sherlockos/inquiry", session);
        machine.process(310, 300, "/usr/bin/zsh", session);
        machine.process(320, 310, "/usr/bin/systemctl", session);
        // The session itself, and a daemon of the system.
        machine.process(100, 1, "/usr/bin/sherlockos-compositor", session);
        machine.process(
            50,
            1,
            "/usr/lib/udisks2/udisksd",
            "/system.slice/udisks2.service",
        );
        let apps = machine.apps();
        assert_eq!(apps.entries.len(), 2);
        let name = |pid| apps.asker(pid).map(|asker| asker.name);
        assert_eq!(name(200).as_deref(), Some("Control Room"));
        assert_eq!(name(320).as_deref(), Some("Inquiry"));
        assert_eq!(name(310).as_deref(), Some("Inquiry"));
        // Nobody to name: the sheet then names no application.
        assert_eq!(name(100), None);
        assert_eq!(name(50), None);
        assert_eq!(name(1), None);
        assert_eq!(name(999), None, "a process that is gone");
    }

    #[test]
    fn the_sheet_names_the_application_once_found() {
        i18n::set_thread_language(Some(Language::French));
        let mut sheet = sheet();
        let (asked, _answer) = question("c1", false);
        show(&mut sheet, asked);
        assert_eq!(
            sheet.question.as_ref().unwrap().needed(),
            "Ton mot de passe est nécessaire pour continuer."
        );
        let asker = Asker {
            name: "Control Room".into(),
            icon: None,
        };
        // The answer of another question is not this one's.
        let _ = sheet.update(Message::Asker("other".into(), Some(asker.clone())));
        assert!(sheet.question.as_ref().unwrap().asker.is_none());
        let _ = sheet.update(Message::Asker("c1".into(), Some(asker)));
        assert_eq!(
            sheet.question.as_ref().unwrap().needed(),
            "Control Room a besoin de ton mot de passe."
        );
        i18n::set_thread_language(None);
    }

    /// The bounds of the first glass of a view that asks for the blur behind it.
    struct Glass;

    impl iced_test::selector::Selector for Glass {
        type Output = iced::Rectangle;

        fn select(
            &mut self,
            candidate: iced_test::selector::Candidate<'_>,
        ) -> Option<Self::Output> {
            match candidate {
                iced_test::selector::Candidate::Custom { state, bounds, .. }
                    if state
                        .downcast_ref::<iced_exwlshell::BlurRegions>()
                        .is_some() =>
                {
                    Some(bounds)
                }
                _ => None,
            }
        }

        fn description(&self) -> String {
            String::from("glass asking for the blur")
        }
    }

    #[test]
    fn the_card_is_glass_in_the_middle_of_the_screen() {
        let mut sheet = sheet();
        let (asked, _answer) = question("c1", false);
        show(&mut sheet, asked);
        let mut ui =
            Simulator::with_size(launcher::settings(), (1280.0, 720.0), sheet.view_sheet());
        let bounds = ui.find(Glass).expect("a glass");
        assert_eq!(bounds.width, look::WIDTH);
        assert!((bounds.center_x() - 640.0).abs() < 1.0, "{bounds:?}");
        assert!((bounds.center_y() - 360.0).abs() < 1.0, "{bounds:?}");
    }

    /// Lot D-80d: « Verr. Maj activé » under the password while Caps Lock is on, read in the
    /// compositor's file when the sheet opens and at each key, its release included; a problem
    /// to say takes its place. `auth-sheet-caps-lock-dark`, `auth-sheet-caps-lock-light`.
    #[test]
    fn caps_lock_shows_under_the_password() {
        use sherlock_ui::caps_lock::{self, CapsLock};
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("auth-caps");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(caps_lock::FILE);
        std::fs::write(&file, "caps\n").unwrap();
        let mut sheet = self::sheet();
        sheet.caps_lock = CapsLock::at(Some(file.clone()));
        let (asked, _answer) = question("c1", false);
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Typed("correct horse".into()));
        let shows = |sheet: &Sheet| {
            let mut ui =
                Simulator::with_size(launcher::settings(), (960.0, 600.0), sheet.view_sheet());
            ui.find(caps_lock::ON.get()).is_ok()
        };
        assert!(shows(&sheet), "on as the sheet opens");
        for (theme, name) in [(color::Theme::Dark, "dark"), (color::Theme::Light, "light")] {
            color::set_active(theme);
            let mut ui =
                Simulator::with_size(launcher::settings(), (960.0, 600.0), sheet.view_sheet());
            let snapshot = ui.snapshot(&theme::theme()).unwrap();
            let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("auth-sheet-caps-lock-{name}.png"));
            assert!(snapshot.matches_image(&path).unwrap(), "{name}");
        }
        color::set_active(color::Theme::Dark);
        // Released, the key reads the file again.
        std::fs::write(&file, "").unwrap();
        let release = iced::Event::Keyboard(keyboard::Event::KeyReleased {
            key: keyboard::Key::Named(Named::CapsLock),
            modified_key: keyboard::Key::Named(Named::CapsLock),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::CapsLock),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
        });
        let message = on_event(release, iced::event::Status::Ignored, Id::unique()).unwrap();
        assert!(matches!(message, Message::Keys));
        let _ = sheet.update(message);
        assert!(!shows(&sheet), "off at the release");
        std::fs::write(&file, "caps\n").unwrap();
        let _ = sheet.update(Message::Keys);
        assert!(shows(&sheet));
        // Nothing else to say: the question itself has no line.
        assert_eq!(sheet.question.as_ref().unwrap().hint(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The sheet as it shows: `auth-sheet-dark`, `auth-sheet-light`, a wrong password with
    /// the details unfolded (`auth-sheet-wrong-dark`), a VPN's password refused once
    /// (`auth-sheet-network-dark`), a device that asks to pair and a code it asks for
    /// (`auth-sheet-bluetooth-dark`, `auth-sheet-bluetooth-code-light`), the keyring's
    /// password with its box and a new password (`auth-sheet-keyring-dark`,
    /// `auth-sheet-keyring-new-light`), the fingerprint reader without a known
    /// application (`auth-sheet-fingerprint-light`, and `auth-sheet-opaque-light` on a surface
    /// without alpha), and in English (`auth-sheet-english-dark`).
    #[test]
    fn captures_of_the_sheet() {
        let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../sherlock-ui/icons/hicolor/scalable/apps/control-room.svg");
        assert!(icon.is_file(), "Control Room's icon");
        let control_room = Asker {
            name: "Control Room".into(),
            icon: Some(icon),
        };
        let capture = |name: &str, sheet: &Sheet, theme: color::Theme, language: Language| {
            color::set_active(theme);
            i18n::set_thread_language(Some(language));
            let mut ui =
                Simulator::with_size(launcher::settings(), (960.0, 600.0), sheet.view_sheet());
            let snapshot = ui.snapshot(&theme::theme()).unwrap();
            let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
            assert!(snapshot.matches_image(&path).unwrap(), "{name}");
            i18n::set_thread_language(None);
        };
        // A question of Control Room, a password typed.
        let mut sheet = self::sheet();
        let (asked, _answer) = question("c1", false);
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Asker("c1".into(), Some(control_room.clone())));
        let _ = sheet.update(Message::Typed("correct horse".into()));
        capture(
            "auth-sheet-dark",
            &sheet,
            color::Theme::Dark,
            Language::French,
        );
        capture(
            "auth-sheet-light",
            &sheet,
            color::Theme::Light,
            Language::French,
        );
        capture(
            "auth-sheet-english-dark",
            &sheet,
            color::Theme::Dark,
            Language::English,
        );
        // A wrong password, the details unfolded: a service restarted from Inquiry.
        let details = HashMap::from([
            ("unit".to_owned(), "cups.service".to_owned()),
            ("verb".to_owned(), "restart".to_owned()),
        ]);
        let unit = |again| {
            let (asked, answer) = Asked::new(
                "c2",
                "org.freedesktop.systemd1.manage-units",
                "Authentification requise pour redémarrer « cups.service ».",
                "dorian",
                again,
            );
            (asked.from("", &details), answer)
        };
        let mut sheet = self::sheet();
        let (asked, _first) = unit(false);
        show(&mut sheet, asked);
        let (again, _second) = unit(true);
        let _ = sheet.update(Message::Polkit(Event::Asked(again)));
        let _ = sheet.update(Message::Details);
        // Past the shake.
        sheet.at(Duration::from_secs(9));
        capture(
            "auth-sheet-wrong-dark",
            &sheet,
            color::Theme::Dark,
            Language::French,
        );
        // A VPN's password NetworkManager asks (lot UX-05), refused once: « Se connecter ».
        {
            use system_services::network_agent as agent;
            let mut sheet = self::sheet();
            let (mut asked, _answer) = Asked::new("n1", agent::ACTION_VPN, "", "dorian", true);
            for (key, value) in [
                (agent::DETAIL_NETWORK, "Bureau"),
                (agent::DETAIL_SECRET, "password"),
            ] {
                asked.details.insert(key.to_owned(), value.to_owned());
            }
            show(&mut sheet, asked);
            sheet.at(Duration::from_secs(9));
            capture(
                "auth-sheet-network-dark",
                &sheet,
                color::Theme::Dark,
                Language::French,
            );
        }
        // The keyring's password, refused once, its box ticked; then a new keyring's (lot
        // UX-04).
        {
            use system_services::prompter;
            let mut sheet = self::sheet();
            let (asked, _answer) = keyring(prompter::ACTION_PASSWORD, true);
            show(&mut sheet, asked);
            let _ = sheet.update(Message::Choice(true));
            capture(
                "auth-sheet-keyring-dark",
                &sheet,
                color::Theme::Dark,
                Language::French,
            );
            let mut sheet = self::sheet();
            let (mut asked, _answer) = keyring(prompter::ACTION_NEW, false);
            asked.message = "Choisis le mot de passe du nouveau trousseau".into();
            asked.details.remove(prompter::DETAIL_DESCRIPTION);
            show(&mut sheet, asked);
            let _ = sheet.update(Message::Typed("not-a-real-password".into()));
            let _ = sheet.update(Message::TypedAgain("not-a-real".into()));
            capture(
                "auth-sheet-keyring-new-light",
                &sheet,
                color::Theme::Light,
                Language::French,
            );
        }
        // A keyboard that asks to pair (lot UX-06): its code to check, then one it asks for.
        {
            use system_services::bluetooth_agent as agent;
            let mut sheet = self::sheet();
            let (asked, _answer) = bluetooth(agent::ACTION_CONFIRM, Some("004271"), None);
            show(&mut sheet, asked);
            sheet.at(Duration::from_secs(9));
            capture(
                "auth-sheet-bluetooth-dark",
                &sheet,
                color::Theme::Dark,
                Language::French,
            );
            let mut sheet = self::sheet();
            let (asked, _answer) = bluetooth(agent::ACTION_SHOW, Some("4071"), None);
            show(&mut sheet, asked);
            sheet.at(Duration::from_secs(9));
            capture(
                "auth-sheet-bluetooth-code-light",
                &sheet,
                color::Theme::Light,
                Language::French,
            );
        }
        // The fingerprint reader, no application known, another account's password.
        let mut sheet = self::sheet();
        let (asked, _answer) = Asked::new(
            "c3",
            "org.freedesktop.udisks2.encrypted-unlock",
            "Authentication is required to unlock the encrypted device",
            "marie",
            false,
        );
        show(&mut sheet, asked);
        let _ = sheet.update(Message::Polkit(Event::Said("c3".into(), Said::Fingerprint)));
        capture(
            "auth-sheet-fingerprint-light",
            &sheet,
            color::Theme::Light,
            Language::French,
        );
        // Without alpha (software rendering): a plain background instead of the scrim.
        sheet.opaque = true;
        capture(
            "auth-sheet-opaque-light",
            &sheet,
            color::Theme::Light,
            Language::French,
        );
        color::set_active(color::Theme::Dark);
    }
}
