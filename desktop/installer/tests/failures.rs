//! Lot UX-08: a failure is said in the window's words, the line of the program that failed
//! is under « Détails », and what stopped before anything started is asked again from the
//! page instead of by restarting the machine.

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced::Size;
    use iced_test::simulator::Simulator;
    use install_engine::Step;
    use install_engine::disks::{Disk, Kind, Partition};
    use install_engine::run::Cause;
    use installer::app::{Installer, Message};
    use installer::failure::{Failure, Said};
    use installer::model::Page;
    use installer::system::Event;
    use sherlock_ui::i18n;

    const GIB: u64 = 1024 * 1024 * 1024;
    const SIZE: (f32, f32) = (1366.0, 768.0);

    fn installer() -> Installer {
        let disks = vec![Disk {
            path: PathBuf::from("/dev/nvme0n1"),
            model: "SSD NVMe".into(),
            bytes: 1000 * GIB,
            removable: false,
            partitions: vec![Partition {
                path: PathBuf::from("/dev/nvme0n1p1"),
                bytes: GIB / 10,
                fstype: Some("vfat".into()),
                label: None,
                kind: Kind::Efi,
            }],
        }];
        let mut installer = Installer::new(disks, 10 * GIB, installer::model::Link::Offline);
        let _ = installer.update(Message::Disk(0));
        let _ = installer.update(Message::FullName("Alex Martin".into()));
        installer.show(Page::Summary);
        let _ = installer.update(Message::Install);
        installer
    }

    fn shows(installer: &Installer, text: &str) -> bool {
        let mut ui = Simulator::with_size(lock::settings(), Size::from(SIZE), installer.view());
        ui.find(text).is_ok()
    }

    /// Clicks `label` and gives the window what it answers.
    fn click(installer: &mut Installer, label: &str) {
        let messages: Vec<Message> = {
            let mut ui = Simulator::with_size(lock::settings(), Size::from(SIZE), installer.view());
            ui.click(label)
                .unwrap_or_else(|_| panic!("« {label} » is on the page"));
            ui.into_messages().collect()
        };
        assert!(!messages.is_empty(), "« {label} » answers");
        for message in messages {
            let _ = installer.update(message);
        }
    }

    /// The bug of the audit: the question of the password closed showed « L'installation
    /// s'est arrêtée. exit status: 126 », and the only button restarted the machine.
    #[test]
    fn a_question_closed_is_said_and_asked_again_from_the_page() {
        i18n::set_thread_language(Some(i18n::Language::French));
        let mut installer = installer();
        let closed = Failure::of_pkexec(Some(126), "exit status: 126", Said::Ended);
        let _ = installer.update(Message::Engine(Event::Stopped(closed)));
        assert!(shows(
            &installer,
            "Tu as fermé la demande du mot de passe. Rien n'a été écrit sur le disque."
        ));
        assert!(!shows(&installer, "exit status: 126"), "the line is folded");
        assert!(shows(
            &installer,
            "Rien n'a commencé. On réessaie quand tu veux."
        ));
        assert!(!shows(&installer, "Redémarrer"));

        // « Détails » unfolds the line, and folds it again.
        click(&mut installer, "Détails");
        assert!(shows(&installer, "exit status: 126"));
        click(&mut installer, "Masquer les détails");
        assert!(!shows(&installer, "exit status: 126"));

        // « Réessayer » asks again: the page is clean, the installation under way.
        click(&mut installer, "Détails");
        click(&mut installer, "Réessayer");
        assert_eq!(installer.page(), Page::Installing);
        assert_eq!(installer.progress().failed, None);
        assert!(!shows(
            &installer,
            "Tu as fermé la demande du mot de passe."
        ));
        assert!(
            !shows(&installer, "exit status: 126"),
            "folded for the next one"
        );
        i18n::set_thread_language(None);
    }

    /// A step that fails for a reason the window knows: its sentence, not the tool's line;
    /// the disk may have been written to, so the way out is to restart.
    #[test]
    fn a_step_that_fails_is_said_by_its_cause() {
        i18n::set_thread_language(Some(i18n::Language::French));
        let mut installer = installer();
        let line = "`mkfs.btrfs /dev/nvme0n1p2` failed: No space left on device";
        for event in [
            Event::Step {
                step: Step::Partition,
                index: 2,
                count: 12,
            },
            Event::Failed {
                step: Step::Partition,
                message: line.into(),
                cause: Some(Cause::Full),
            },
        ] {
            let _ = installer.update(Message::Engine(event));
        }
        assert!(shows(
            &installer,
            "Le disque est plein\u{a0}: l'installation n'a pas pu finir d'écrire."
        ));
        assert!(shows(&installer, "Création des partitions"), "the step");
        assert!(!shows(&installer, line));
        assert!(shows(&installer, "Redémarrer"));
        assert!(!shows(&installer, "Réessayer"));
        click(&mut installer, "Détails");
        assert!(shows(&installer, line));
        i18n::set_thread_language(None);
    }

    /// Any other failure of a step names nothing it does not know: the step is on the page,
    /// the line under « Détails ».
    #[test]
    fn a_step_that_fails_for_an_unknown_reason_keeps_its_line_for_the_details() {
        i18n::set_thread_language(Some(i18n::Language::English));
        let mut installer = installer();
        let line = "`sfdisk /dev/nvme0n1` failed: exit status: 1";
        let _ = installer.update(Message::Engine(Event::Failed {
            step: Step::Partition,
            message: line.into(),
            cause: None,
        }));
        assert!(shows(&installer, "The installation stopped at this step."));
        assert!(!shows(&installer, line));
        click(&mut installer, "Details");
        assert!(shows(&installer, line));
        i18n::set_thread_language(None);
    }

    /// What the engine writes is what the window reads: a failure with its cause, and one
    /// of an engine that knows no cause.
    #[test]
    fn the_engine_s_failure_is_read_with_or_without_its_cause() {
        let read = |line: &str| serde_json::from_str::<Event>(line).unwrap();
        assert_eq!(
            read(r#"{"event":"failed","step":"partition","message":"m","cause":"network"}"#),
            Event::Failed {
                step: Step::Partition,
                message: "m".into(),
                cause: Some(Cause::Network),
            }
        );
        assert_eq!(
            read(r#"{"event":"failed","step":"partition","message":"m"}"#),
            Event::Failed {
                step: Step::Partition,
                message: "m".into(),
                cause: None,
            }
        );
    }
}
