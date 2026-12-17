//! Sherlock's application drawn without a screen (`iced_test`). Captures in
//! `target/tmp/sherlock-app-*`.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced_test::Simulator;
    use serde_json::json;
    use sherlock_app::app::{App, Message, PanelPlace};
    use sherlock_conversations::client::Client;
    use sherlock_conversations::service::{self, Service};
    use sherlock_conversations::{Id, Source, Store};
    use sherlock_ui::sherlock_app as look;
    use sherlock_ui::theme;

    /// A service in a folder of its own, answered by `script`.
    fn service(name: &str, script: &str) -> Client {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("app-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("run")).unwrap();
        let fake = dir.join("sherlockd");
        std::fs::write(&fake, format!("#!/bin/sh\ncat > /dev/null\n{script}")).unwrap();
        let status = std::process::Command::new("chmod")
            .arg("+x")
            .arg(&fake)
            .status()
            .unwrap();
        assert!(status.success());
        let store = Store::open(&dir.join("data/sherlock")).unwrap();
        let listening = service::listen(&dir.join("run")).unwrap().unwrap();
        let served = Service::new(store, fake);
        std::thread::spawn(move || served.serve(&listening.listener));
        Client::new(&service::socket(&dir.join("run")))
    }

    /// The theme is the process's: the captures and the test that changes it hold this.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Lot A-50: the window follows the appearance file, light or dark: the first theme at
    /// once, the next one faded in over the frames.
    #[test]
    fn the_window_follows_the_appearance_file() {
        use sherlock_ui::color::{MIX_STEPS, Theme, mix_step, set_active};
        let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Theme(Theme::Light));
        assert_eq!(mix_step(), MIX_STEPS, "the first theme at once");
        let _ = app.update(Message::Theme(Theme::Dark));
        assert_eq!(mix_step(), MIX_STEPS, "the next one fades");
        let later = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let _ = app.update(Message::Frame(later));
        assert_eq!(mix_step(), 0, "faded to dark");
        set_active(Theme::Dark);
    }

    /// Writes the window's captures to `target/tmp/<name>-<theme>-<size>-tiny-skia.png`:
    /// dark at the window's first size, light at a narrow one (lot A-34); still, what comes in
    /// at rest (« Réduire les animations »). The theme is the process's: one capture at a time.
    fn capture(app: &mut App, name: &str) {
        let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        sherlock_ui::motion::set_thread_still(Some(true));
        for (theme_name, theme, size) in [
            ("dark-wide", sherlock_ui::color::Theme::Dark, look::WINDOW),
            ("light-narrow", sherlock_ui::color::Theme::Light, NARROW),
        ] {
            sherlock_ui::color::set_active(theme);
            // The window's size as the compositor would tell it: the list folds when narrow.
            let _ = app.update(Message::Resized(iced::Size::new(size.0, size.1)));
            let name = format!("{name}-{theme_name}");
            let mut ui = Simulator::with_size(sherlock_app::settings(), size, app.view());
            let snapshot = ui.snapshot(&theme::theme()).unwrap();
            let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
            let _ = snapshot.matches_image(&path);
            assert!(
                path.with_file_name(format!("{name}-tiny-skia.png"))
                    .exists()
            );
        }
        sherlock_ui::color::set_active(sherlock_ui::color::Theme::Dark);
        let (width, height) = look::WINDOW;
        let _ = app.update(Message::Resized(iced::Size::new(width, height)));
    }

    /// The narrow window of the captures: a laptop's half screen.
    const NARROW: (f32, f32) = (820.0, 600.0);

    /// Whether Sherlock said `what`, ended or being written: his words are rich text, which
    /// the simulator's selector does not read; the captures show them.
    fn said(app: &App, what: &str) -> bool {
        use sherlock_app::thread::Part;
        app.thread.writing.contains(what)
            || app
                .thread
                .parts
                .iter()
                .any(|p| matches!(p, Part::Said(s) if s.contains(what)))
    }

    fn found(app: &App, what: &str) -> bool {
        let mut ui = Simulator::with_size(sherlock_app::settings(), look::WINDOW, app.view());
        ui.find(what).is_ok()
    }

    /// Lot A-36: the keys of the window; « Échap » closes one thing at a time, then stops; on a
    /// narrow window the list folds behind a button of the title bar.
    #[test]
    fn the_keys_close_one_thing_at_a_time_and_the_list_folds_when_narrow() {
        use iced::keyboard::{Key, Modifiers, key::Named};
        use sherlock_app::app::{Shortcut, shortcut};
        let ctrl = Modifiers::CTRL;
        let key = |c: &str| Key::Character(c.into());
        assert!(matches!(shortcut(&key("n"), ctrl), Some(Message::New)));
        assert!(matches!(
            shortcut(&key("k"), ctrl),
            Some(Message::Key(Shortcut::Search))
        ));
        assert!(matches!(
            shortcut(&key("f"), ctrl),
            Some(Message::Key(Shortcut::Search))
        ));
        assert!(matches!(
            shortcut(&key("l"), ctrl),
            Some(Message::Key(Shortcut::Field))
        ));
        assert!(matches!(
            shortcut(&key("C"), ctrl | Modifiers::SHIFT),
            Some(Message::Key(Shortcut::CopyLast))
        ));
        assert!(
            shortcut(&key("c"), ctrl).is_none(),
            "Ctrl + C stays the field's"
        );
        assert!(shortcut(&key("k"), Modifiers::empty()).is_none());
        assert!(matches!(
            shortcut(&Key::Named(Named::Escape), Modifiers::empty()),
            Some(Message::Key(Shortcut::Escape))
        ));

        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        let _ = app.update(Message::Event(json!({"event": "request", "text": "x"})));
        let _ = app.update(Message::Rename);
        let _ = app.update(Message::Journal);
        let _ = app.update(Message::Key(Shortcut::Escape));
        assert!(
            app.renaming.is_none() && app.journal.is_some() && app.panel,
            "the new name first"
        );
        // Lot SH-02: the journal is in the context panel. Beside the conversation it stays;
        // over it, on a window too narrow for both, « Échap » closes it.
        let _ = app.update(Message::Resized(iced::Size::new(900.0, 720.0)));
        assert_eq!(app.panel_place(), PanelPlace::Over);
        let _ = app.update(Message::Key(Shortcut::Escape));
        assert!(
            app.journal.is_none() && !app.panel && app.thread.running,
            "then the panel"
        );
        let _ = app.update(Message::Resized(iced::Size::new(1100.0, 720.0)));

        assert!(!app.narrow());
        let _ = app.update(Message::Resized(iced::Size::new(700.0, 600.0)));
        assert!(app.narrow());
        assert!(!found_at(&app, "Nouveau projet", (700.0, 600.0)), "folded");
        let _ = app.update(Message::Key(Shortcut::Search));
        assert!(app.sidebar, "Ctrl + K shows the list to search it");
        assert!(found_at(&app, "Nouveau projet", (700.0, 600.0)));
        capture(&mut app, "sherlock-app-list-folded");
        let _ = app.update(Message::Resized(iced::Size::new(700.0, 600.0)));
        let _ = app.update(Message::Key(Shortcut::Search));
        let _ = app.update(Message::Key(Shortcut::Escape));
        assert!(!app.sidebar, "Échap folds it again");
        let _ = app.update(Message::New);
        assert!(!app.sidebar);
        let _ = app.update(Message::Resized(iced::Size::new(1100.0, 720.0)));
        assert!(!app.narrow());
    }

    /// Lot A-38: a failure is a card with the button that fixes it; the notice under the
    /// field closes, and goes by itself once the service answers again.
    #[test]
    fn a_failure_offers_its_fix_and_the_notice_closes() {
        use sherlock_app::outside::Fix;
        assert_eq!(
            Fix::Login.command(),
            Some(("sherlockos-terminal", &["-e", "claude"][..]))
        );
        assert_eq!(
            Fix::Network.command(),
            Some(("control-room", &["--page", "network"][..]))
        );
        assert_eq!(Fix::Install.command(), None, "a page, opened as a link");
        assert!(sherlock_app::outside::openable(
            sherlock_app::outside::INSTALL_PAGE
        ));

        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        for event in [
            json!({"event": "request", "text": "Où en est front-next ?"}),
            json!({"event": "failed", "reason": "not-logged-in"}),
            json!({"event": "request", "text": "Et maintenant ?"}),
            json!({"event": "failed", "reason": "offline"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(found(&app, "Ouvrir Claude Code"));
        assert!(found(&app, "Réglages réseau"));
        assert!(
            app.last_answer_actions().contains(&"Réessayer"),
            "under the last"
        );
        let _ = app.update(Message::Asked(Err("io".into()), String::new()));
        assert!(app.notice.is_some());
        capture(&mut app, "sherlock-app-failed");
        let _ = app.update(Message::Dismiss);
        assert!(app.notice.is_none());
        let _ = app.update(Message::Asked(Err("io".into()), String::new()));
        let _ = app.update(Message::Listed(Ok(Vec::new())));
        assert!(app.notice.is_none(), "the service answers again");
        let _ = app.update(Message::Asked(Err("busy".into()), String::new()));
        let _ = app.update(Message::Listed(Ok(Vec::new())));
        assert!(app.notice.is_some(), "only its absence goes by itself");
    }

    /// Lot A-37: the pinned conversations first, under « Épinglées », then the others by day;
    /// a search ranks them all; the header's title renames, its star pins.
    #[test]
    fn the_pinned_conversations_come_first_and_the_header_is_quiet() {
        let (mut app, _) = App::new(None, None);
        // Long ago, so that the capture does not follow the clock.
        let now = 1_700_000_000;
        let summary = |title: &str, updated: i64, pinned| sherlock_conversations::Summary {
            id: Id::new().unwrap().as_str().to_owned(),
            title: title.into(),
            created: updated,
            updated,
            project: None,
            source: Source::App,
            pinned,
        };
        let list = vec![
            summary("Disque plein", now, false),
            summary("Pilotes NVIDIA", now - 86_400, true),
        ];
        let pinned = Id::parse(&list[1].id).unwrap();
        let _ = app.update(Message::Listed(Ok(list)));
        let y = |app: &App, what: &str| {
            let mut ui = Simulator::with_size(sherlock_app::settings(), look::WINDOW, app.view());
            ui.find(what).expect(what).bounds().y
        };
        let (head, pin, rest) = (
            y(&app, "Épinglées"),
            y(&app, "Pilotes NVIDIA"),
            y(&app, "Disque plein"),
        );
        assert!(head < pin && pin < rest, "{head} {pin} {rest}");
        let _ = app.update(Message::Open(pinned));
        assert!(
            !found(&app, "Renommer") && !found(&app, "Supprimer"),
            "icons now"
        );
        capture(&mut app, "sherlock-app-pinned");
        let _ = app.update(Message::Rename);
        assert!(app.renaming.is_some());
    }

    fn found_at(app: &App, what: &str, size: (f32, f32)) -> bool {
        let mut ui = Simulator::with_size(sherlock_app::settings(), size, app.view());
        ui.find(what).is_ok()
    }

    #[test]
    fn with_nothing_open_sherlock_welcomes() {
        let (mut app, _) = App::new(None, None);
        assert!(found(&app, "Que puis-je faire pour toi\u{a0}?"));
        assert!(found(
            &app,
            "Aucune conversation. Écris à Sherlock pour en commencer une."
        ));
        // Lot SH-03: four cards from the machine around the composer; one clicked is in the
        // field, not sent.
        let _ = app.update(Message::Machine(sherlock_app::welcome::Machine {
            free: Some(12_400_000_000),
            wifi: true,
        }));
        assert!(found(&app, "Libère de la place"));
        assert!(found(&app, "12,4 Go libres dans ton dossier personnel"));
        assert!(found(&app, "Pourquoi mon Wi-Fi est lent\u{a0}?"));
        let _ = app.update(Message::Suggest("Libère de la place sur le disque".into()));
        assert_eq!(app.composer, "Libère de la place sur le disque");
        assert!(!app.sending);
        let _ = app.update(Message::Compose(String::new()));
        assert!(found(&app, "Nouvelle conversation"));
        capture(&mut app, "sherlock-app-empty");
    }

    /// Lot A-53: Sherlock's settings show in place of the conversation; the model chosen is
    /// written alone in Sherlock's file, the rest kept; « Échap » closes them.
    #[test]
    fn the_model_chosen_in_the_settings_is_written_in_sherlock_s_file() {
        use desktop_config::sherlock::Model;
        use sherlock_app::app::Shortcut;
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("app-settings");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sherlockos/sherlock.conf");
        let (mut app, _) = App::new(None, None);
        app.config_path = Some(path.clone());
        app.model = Model::Default;
        let _ = app.update(Message::Settings);
        assert!(found(&app, "Réglages de Sherlock") && found(&app, "Sonnet"));
        // Lot SH-08a: the user's MCP servers with their state, what asks the user and where,
        // and the version.
        assert!(found(&app, look::text::NO_SERVERS.get()));
        use sherlock_app::servers::{Server, State};
        let _ = app.update(Message::Servers(vec![
            Server {
                name: "notes".into(),
                state: State::On,
            },
            Server {
                name: "github".into(),
                state: State::Off,
            },
        ]));
        assert!(found(&app, "notes") && found(&app, look::text::SERVER_OFF.get()));
        assert!(found(&app, look::text::PERMISSIONS_ACT.get()));
        assert!(found(&app, &look::text::about(env!("CARGO_PKG_VERSION"))));
        capture(&mut app, "sherlock-app-settings");
        let _ = app.update(Message::Model(Model::Haiku));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "model = haiku\n");
        std::fs::write(&path, "# mine\nbar = off\nmodel = haiku\n").unwrap();
        let _ = app.update(Message::Model(Model::Opus));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# mine\nbar = off\nmodel = opus\n"
        );
        assert_eq!(app.model, Model::Opus);
        let _ = app.update(Message::Key(Shortcut::Escape));
        assert!(!app.prefs && found(&app, "Que puis-je faire pour toi\u{a0}?"));
    }

    /// Lot A-52: a row's actions show under the pointer or held by a right click (« Échap »
    /// closes them); renaming or deleting opens the conversation and asks in its header.
    #[test]
    fn a_row_s_actions_show_on_hover_and_act_on_its_conversation() {
        use sherlock_app::app::{RowAction, Shortcut};
        let (mut app, _) = App::new(None, None);
        let (a, b) = (Id::new().unwrap(), Id::new().unwrap());
        let summary = |id: &Id, title: &str, pinned: bool| {
            serde_json::from_value(json!({"id": id.as_str(), "title": title, "created": 1,
                "updated": 2, "project": null, "source": "app", "pinned": pinned}))
            .unwrap()
        };
        let _ = app.update(Message::Listed(Ok(vec![
            summary(&a, "Pilotes NVIDIA", true),
            summary(&b, "Disque plein", false),
        ])));
        let (a, b) = (a.as_str().to_owned(), b.as_str().to_owned());
        assert!(app.row_actions(&a).is_empty());
        let _ = app.update(Message::Hover(a.clone()));
        assert_eq!(
            app.row_actions(&a),
            [
                "Retirer des conversations épinglées",
                "Renommer",
                "Supprimer"
            ]
        );
        assert!(app.row_actions(&b).is_empty());
        capture(&mut app, "sherlock-app-row-actions");
        let _ = app.update(Message::Unhover(a.clone()));
        assert!(app.row_actions(&a).is_empty());
        let _ = app.update(Message::RowMenu(b.clone()));
        assert_eq!(app.row_actions(&b)[0], "Épingler la conversation");
        let _ = app.update(Message::Key(Shortcut::Escape));
        assert!(app.row_actions(&b).is_empty(), "« Échap » closes them");
        let _ = app.update(Message::Row(a.clone(), RowAction::Rename));
        assert_eq!(app.open.as_ref().map(Id::as_str), Some(a.as_str()));
        assert_eq!(app.renaming.as_deref(), Some("Pilotes NVIDIA"));
        let _ = app.update(Message::Row(b.clone(), RowAction::Delete));
        assert_eq!(app.open.as_ref().map(Id::as_str), Some(b.as_str()));
        assert!(app.confirm_delete && app.renaming.is_none());
    }

    /// Lot A-52: the words a search found, told apart in the line under a conversation, as
    /// the search compares them: without case nor accents.
    #[test]
    fn the_words_found_are_told_apart() {
        use sherlock_app::view::highlights;
        let on = |pieces: Vec<(String, bool)>| -> Vec<String> {
            pieces
                .into_iter()
                .filter(|(_, f)| *f)
                .map(|(w, _)| w)
                .collect()
        };
        assert_eq!(
            on(highlights("Le pilote NVIDIA plante", "nvidia pilote")),
            ["pilote", "NVIDIA"]
        );
        assert_eq!(
            highlights("Été chaud", "ete"),
            [("Été".to_owned(), true), (" chaud".to_owned(), false)]
        );
        assert!(on(highlights("Rien", "steam")).is_empty());
    }

    /// Lot A-51: an ended stream of steps folds into one line (« 2 étapes »), which opens it;
    /// live, each step shows.
    #[test]
    fn the_steps_fold_once_the_request_ended() {
        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        for event in [
            json!({"event": "request", "text": "Prépare tout pour lancer Steam"}),
            json!({"event": "plan", "steps": [
                {"title": "Vérifier les paquets", "description": "La liste des paquets.", "tool": "lister_paquets"},
                {"title": "Installer Steam", "description": "steam et la pile 32 bits.", "tool": "installer_paquets"}]}),
            json!({"event": "step", "id": "a", "tool": "lister_paquets", "summary": "{}", "state": "waiting", "plan": 0}),
            json!({"event": "state", "id": "a", "state": "granted", "level": "lecture"}),
            json!({"event": "state", "id": "a", "state": "done"}),
            json!({"event": "step", "id": "b", "tool": "installer_paquets", "summary": "{}", "state": "waiting", "plan": 1}),
            json!({"event": "state", "id": "b", "state": "granted", "level": "action"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(found(&app, "Vérifier les paquets"), "live, each step shows");
        assert!(!found(&app, "2 étapes"));
        for event in [
            json!({"event": "state", "id": "b", "state": "done"}),
            json!({"event": "answer", "text": "Steam est prêt."}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(found(&app, "2 étapes"), "ended, folded");
        assert!(!found(&app, "Installer Steam"));
        capture(&mut app, "sherlock-app-steps-folded");
        let place = app
            .thread
            .parts
            .iter()
            .position(|p| matches!(p, sherlock_app::thread::Part::Steps(_)))
            .unwrap();
        let _ = app.update(Message::Fold(place));
        assert!(
            found(&app, "2 étapes") && found(&app, "Installer Steam"),
            "opened"
        );
        let _ = app.update(Message::Fold(place));
        assert!(!found(&app, "Installer Steam"), "folded again");
    }

    /// Lot SH-03: the composer's row. « Joindre des fichiers » (Ctrl + O) attaches what the
    /// portal's chooser gives, as a drop; a chooser that does not answer says how else; the
    /// model is chosen there as in the settings.
    #[test]
    fn the_composer_attaches_files_and_chooses_the_model() {
        use iced::keyboard::{Key, Modifiers};
        use sherlock_app::app::shortcut;
        assert!(matches!(
            shortcut(&Key::Character("o".into()), Modifiers::CTRL),
            Some(Message::Attach)
        ));
        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        let _ = app.update(Message::Chosen(Ok(vec![
            PathBuf::from("/home/toi/Documents/facture.pdf"),
            PathBuf::from("/home/toi/notes.md"),
        ])));
        assert_eq!(
            app.attached,
            ["/home/toi/Documents/facture.pdf", "/home/toi/notes.md"]
        );
        assert!(found(&app, "facture.pdf"));
        let _ = app.update(Message::Chosen(Err("no portal".into())));
        assert!(found(
            &app,
            "Impossible d'ouvrir le sélecteur de fichiers. Glisse les fichiers sur la fenêtre pour les joindre."
        ));
        let _ = app.update(Message::Dismiss);
        let _ = app.update(Message::Compose(
            "Résume ces deux fichiers\nen trois lignes".into(),
        ));
        // The keys' hint in the composer's row, beside the model's dropdown.
        assert!(found(&app, look::text::HINT.get()));
        capture(&mut app, "sherlock-app-composer");
    }

    /// Lot SH-06a: « Agir » or « Expliquer » in the composer's row, « Ctrl + Maj + E » swaps
    /// them; in the second, a line under the card says that only reads run.
    #[test]
    fn the_mode_explain_is_chosen_in_the_composer() {
        use iced::keyboard::{Key, Modifiers};
        use sherlock_app::app::shortcut;
        assert!(matches!(
            shortcut(
                &Key::Character("e".into()),
                Modifiers::CTRL | Modifiers::SHIFT
            ),
            Some(Message::ToggleExplain)
        ));
        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        assert!(!app.explain);
        assert!(found(&app, look::text::MODE_ACT.get()));
        assert!(found(&app, look::text::MODE_EXPLAIN.get()));
        assert!(!found(&app, look::text::EXPLAIN_LINE.get()));
        let _ = app.update(Message::Explain(true));
        assert!(app.explain && found(&app, look::text::EXPLAIN_LINE.get()));
        let _ = app.update(Message::Compose("Pourquoi le Wi-Fi coupe ?".into()));
        capture(&mut app, "sherlock-app-explain");
        let _ = app.update(Message::ToggleExplain);
        assert!(!app.explain);
    }

    /// Lot SH-06b: « @ » in the field offers the files and folders of the project's folder; the
    /// arrows move in the list, « Entrée » picks: a folder is entered, a file attached and
    /// written in the field; « Échap » closes the list.
    #[test]
    fn a_mention_offers_the_projects_files_and_attaches_the_one_picked() {
        use iced::widget::text_editor::{Action, Edit};
        use sherlock_app::project::Edit as ProjectEdit;
        use sherlock_conversations::projects::Project;
        use std::sync::Arc;
        let folder = std::env::temp_dir().join(format!("sherlock-app-at-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("docs")).unwrap();
        for file in [
            "docker-compose.yml",
            "Dockerfile",
            "docs/install.md",
            "README.md",
        ] {
            std::fs::write(folder.join(file), "x").unwrap();
        }
        let (mut app, _) = App::new(None, None);
        let id = Id::new().unwrap().as_str().to_owned();
        let project = Project {
            id: id.clone(),
            name: "Site".into(),
            folder: Some(folder.display().to_string()),
            instructions: String::new(),
            created: 0,
        };
        let _ = app.update(Message::Project(ProjectEdit::Listed(Ok(vec![project]))));
        let _ = app.update(Message::Project(ProjectEdit::Pick(Some(id))));
        let typed = |app: &mut App, words: &str| {
            let _ = app.update(Message::Edit(Action::Edit(Edit::Paste(Arc::new(
                words.to_owned(),
            )))));
        };
        typed(&mut app, "Pourquoi @doc");
        let mention = app.mention.clone().expect("a list under « @doc »");
        let written: Vec<_> = mention.entries.iter().map(|e| e.written.as_str()).collect();
        assert_eq!(written, ["docs/", "docker-compose.yml", "Dockerfile"]);
        assert!(found(&app, "docker-compose.yml"));
        capture(&mut app, "sherlock-app-mention");
        let _ = app.update(Message::Key(sherlock_app::app::Shortcut::Escape));
        assert!(app.mention.is_none());
        typed(&mut app, "k");
        let _ = app.update(Message::MentionMove(1));
        let _ = app.update(Message::MentionPick(None));
        assert_eq!(app.composer, "Pourquoi @Dockerfile ");
        assert_eq!(
            app.attached,
            [folder.join("Dockerfile").display().to_string()]
        );
        assert!(app.mention.is_none());
        typed(&mut app, "et @do");
        let _ = app.update(Message::MentionPick(Some(0)));
        assert_eq!(app.composer, "Pourquoi @Dockerfile et @docs/");
        let inside = app.mention.clone().expect("the folder's files offered");
        assert_eq!(inside.entries[0].written, "docs/install.md");
        typed(&mut app, "../");
        assert!(app.mention.is_none(), "never above the project's folder");
    }

    /// Lot SH-08c: Claude Code missing or not logged in, the welcome is three steps, the
    /// first left with its button; logged in, the welcome as usual.
    #[test]
    fn the_welcome_says_the_steps_left_before_the_first_request() {
        use sherlock_app::setup::Setup;
        let (mut app, _) = App::new(None, None);
        let welcome = "Que puis-je faire pour toi\u{a0}?";
        assert!(found(&app, welcome), "unknown: the welcome as usual");
        let _ = app.update(Message::Setup(Setup::Missing));
        assert!(found(&app, look::text::SETUP_INSTALL.get()));
        assert!(!found(&app, look::text::SETUP_LOGIN.get()));
        let _ = app.update(Message::Setup(Setup::LoggedOut));
        assert!(found(&app, look::text::SETUP_TITLE.get()));
        assert!(found(&app, look::text::SETUP_LOGIN.get()));
        assert!(!found(&app, look::text::SETUP_INSTALL.get()));
        assert!(found(&app, look::text::SETUP_CHECK.get()) && !found(&app, welcome));
        capture(&mut app, "sherlock-app-setup");
        let _ = app.update(Message::Setup(Setup::Ready));
        assert!(found(&app, welcome));
    }

    /// Lot SH-08b: « Projets » opens the projects as cards, each with its folder, its
    /// conversations and their last day; a card chooses its project; « Échap » closes them.
    #[test]
    fn the_projects_show_as_cards_and_one_is_chosen() {
        use sherlock_app::project::Edit;
        use sherlock_conversations::Summary;
        use sherlock_conversations::projects::Project;
        let (mut app, _) = App::new(None, None);
        let project = |name: &str, folder: Option<&str>| Project {
            id: Id::new().unwrap().as_str().to_owned(),
            name: name.into(),
            folder: folder.map(str::to_owned),
            instructions: String::new(),
            created: 0,
        };
        let site = project("Site de Camille", Some("/srv/camille/site"));
        let id = site.id.clone();
        let summary = |title: &str| Summary {
            id: Id::new().unwrap().as_str().to_owned(),
            title: title.into(),
            created: 0,
            updated: 0,
            project: Some(id.clone()),
            source: Source::App,
            pinned: false,
        };
        let _ = app.update(Message::Listed(Ok(vec![
            summary("Corriger le menu"),
            summary("La page de contact"),
        ])));
        let _ = app.update(Message::Project(Edit::Listed(Ok(vec![
            site,
            project("Notes de cours", None),
        ]))));
        let _ = app.update(Message::ProjectGrid);
        assert!(found(&app, "/srv/camille/site") && found(&app, "2 conversations · Plus tôt"));
        assert!(found(&app, look::text::NO_FOLDER.get()) && found(&app, "Aucune conversation"));
        capture(&mut app, "sherlock-app-projects");
        let _ = app.update(Message::Key(sherlock_app::app::Shortcut::Escape));
        assert!(!app.grid);
        let _ = app.update(Message::ProjectGrid);
        let _ = app.update(Message::Project(Edit::Pick(Some(id.clone()))));
        assert!(!app.grid && app.project.as_deref() == Some(id.as_str()));
    }

    /// Lot SH-02: three zones. Ctrl + B folds the list away on a wide window and the header
    /// shows it again; Ctrl + Maj + P shows the context panel beside the conversation, or over
    /// it when both do not fit: the project, the plan as a checklist that follows the broker,
    /// the files attached, the journal.
    #[test]
    fn the_list_folds_and_the_context_panel_shows_the_plan() {
        use iced::keyboard::{Key, Modifiers};
        use sherlock_app::app::shortcut;
        let key = |c: &str| Key::Character(c.into());
        assert!(matches!(
            shortcut(&key("b"), Modifiers::CTRL),
            Some(Message::Sidebar)
        ));
        assert!(matches!(
            shortcut(&key("P"), Modifiers::CTRL | Modifiers::SHIFT),
            Some(Message::Panel)
        ));
        let (mut app, _) = App::new(None, None);
        let id = Id::new().unwrap();
        let summary = json!({"id": id.as_str(), "title": "Prépare tout pour Steam",
            "created": 1, "updated": 2, "project": null, "source": "app"});
        let _ = app.update(Message::Listed(Ok(vec![
            serde_json::from_value(summary).unwrap(),
        ])));
        let _ = app.update(Message::Open(id));
        for event in [
            json!({"event": "request", "text": "Prépare tout pour lancer Steam",
                "attachments": ["/home/toi/Jeux/steam-erreur.log"]}),
            json!({"event": "plan", "steps": [
                {"title": "Vérifier les paquets", "description": "", "tool": "lister_paquets"},
                {"title": "Installer Steam", "description": "", "tool": "installer_paquets"},
                {"title": "Activer la pile 32 bits", "description": "", "tool": "installer_paquets"}]}),
            json!({"event": "step", "id": "a", "tool": "lister_paquets", "summary": "{}", "state": "waiting", "plan": 0}),
            json!({"event": "state", "id": "a", "state": "granted", "level": "lecture"}),
            json!({"event": "state", "id": "a", "state": "done"}),
            json!({"event": "step", "id": "b", "tool": "installer_paquets", "summary": "{}", "state": "waiting", "plan": 1}),
            json!({"event": "live", "running": true}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(app.list_beside());
        let _ = app.update(Message::Sidebar);
        assert!(!app.list_beside(), "Ctrl + B folds the list");
        assert!(!found(&app, "Nouveau projet"));
        let _ = app.update(Message::Sidebar);
        assert!(found(&app, "Nouveau projet"), "and shows it again");

        assert_eq!(app.panel_place(), PanelPlace::Hidden);
        let _ = app.update(Message::Panel);
        assert_eq!(app.panel_place(), PanelPlace::Beside);
        for shown in [
            "Contexte",
            "Plan",
            "1 sur 3",
            "Activer la pile 32 bits",
            "Fichiers joints",
            "steam-erreur.log",
            "Journal",
        ] {
            assert!(found(&app, shown), "{shown}");
        }
        capture(&mut app, "sherlock-app-panel");
        let _ = app.update(Message::Panel);
        assert!(!app.panel && app.journal.is_none());
    }

    /// Lot SH-04: no header above his answer; a code block in colour, with « Insérer », which
    /// puts the code in the field without sending it, and « Copier ».
    #[test]
    fn a_code_block_is_inserted_in_the_field() {
        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        let answer = "Lance ceci pour voir ce qui prend la place :\n\n```sh\n# les plus gros dossiers\ndu -h --max-depth=1 ~ | sort -h | tail -n 5\n```\n\n| Dossier | Taille |\n|---|---|\n| ~/Vidéos | 41 Go |\n| ~/.cache | 6,2 Go |";
        for event in [
            json!({"event": "request", "text": "Qu'est-ce qui prend de la place ?"}),
            json!({"event": "answer", "text": answer}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(found(&app, "Insérer") && found(&app, "Copier"));
        assert!(!found(&app, "Sherlock réfléchit…"));
        let _ = app.update(Message::Compose("Et ensuite".into()));
        let _ = app.update(Message::Insert(
            "du -h --max-depth=1 ~ | sort -h | tail -n 5".into(),
        ));
        assert_eq!(
            app.composer,
            "Et ensuite\ndu -h --max-depth=1 ~ | sort -h | tail -n 5"
        );
        assert!(app.thread.parts.len() == 2, "nothing was sent");
        let _ = app.update(Message::Compose(String::new()));
        capture(&mut app, "sherlock-app-code");
    }

    /// Lot SH-07: a file Sherlock writes shows its changes on its card, opened, as a diff
    /// whose lines added and taken off are in their colours.
    #[test]
    fn a_file_written_shows_its_diff_on_its_card() {
        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        let diff = "Fichier écrit : \"/home/toi/site/nginx.conf\"\n@@ -3,5 +3,5 @@\n server {\n     listen 80;\n-    server_name exemple.local;\n+    server_name site.local;\n     root /srv/site;\n }";
        for event in [
            json!({"event": "request", "text": "Change le nom du serveur en site.local", "at": 100}),
            json!({"event": "step", "id": "a", "tool": "ecrire_fichier",
                "summary": "{\"chemin\":\"~/site/nginx.conf\"}", "state": "waiting", "at": 100}),
            json!({"event": "state", "id": "a", "state": "done", "at": 101, "output": diff}),
            json!({"event": "text", "text": "C'est fait : le serveur s'appelle site.local."}),
            json!({"event": "answer", "text": "C'est fait : le serveur s'appelle site.local."}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        let _ = app.update(Message::Card(1, 0));
        capture(&mut app, "sherlock-app-diff");
    }

    /// Lot SH-05: the calls of one tool that follow each other are one card with its
    /// duration; a click opens it on what each call gave back; a call waiting for the consent
    /// is an amber card of its own, without any button.
    #[test]
    fn the_calls_are_cards_opened_by_a_click() {
        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        let read = |id: &str, path: &str, at: i64| {
            json!({"event": "step", "id": id, "tool": "lire_fichier",
                "summary": format!("{{\"chemin\":\"{path}\"}}"), "state": "waiting", "at": at})
        };
        let done = |id: &str, at: i64, output: &str| json!({"event": "state", "id": id, "state": "done", "at": at, "output": output});
        for event in [
            json!({"event": "request", "text": "Pourquoi mon jeu ne se lance pas ?", "at": 100}),
            read("a", "~/.steam/steam/logs/content_log.txt", 100),
            done(
                "a",
                101,
                "[2026-12-15 20:41:07] AppID 1091500 update canceled : Failed (Disk write failure)",
            ),
            read("b", "~/.steam/steam/logs/stderr.txt", 101),
            done(
                "b",
                103,
                "ld.so: object 'libgamemodeauto.so.0' cannot be preloaded",
            ),
            json!({"event": "step", "id": "c", "tool": "redemarrer_conteneur",
                "summary": "{\"conteneur\":\"steam-runtime\"}", "state": "waiting", "at": 104}),
            json!({"event": "live", "running": true}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(found(&app, "3\u{a0}s"));
        assert!(!found(
            &app,
            "ld.so: object 'libgamemodeauto.so.0' cannot be preloaded"
        ));
        let _ = app.update(Message::Card(1, 0));
        assert!(found(
            &app,
            "ld.so: object 'libgamemodeauto.so.0' cannot be preloaded"
        ));
        assert!(!found(&app, "Autoriser"), "no control for the consent");
        capture(&mut app, "sherlock-app-cards");
        let _ = app.update(Message::Card(1, 0));
        assert!(!found(
            &app,
            "ld.so: object 'libgamemodeauto.so.0' cannot be preloaded"
        ));
    }

    #[test]
    fn a_request_runs_its_words_come_and_stop_shows() {
        let (mut app, _) = App::new(None, None);
        let id = Id::new().unwrap();
        let summary = json!({"id": id.as_str(), "title": "Prépare tout pour Steam",
            "created": 1, "updated": 2, "project": null, "source": "app"});
        let _ = app.update(Message::Listed(Ok(vec![
            serde_json::from_value(summary).unwrap(),
        ])));
        let _ = app.update(Message::Open(id));
        for event in [
            json!({"event": "request", "text": "Prépare tout pour lancer Steam"}),
            json!({"event": "plan", "steps": [
                {"title": "Vérifier les paquets", "description": "La liste des paquets.", "tool": "lister_paquets"},
                {"title": "Installer Steam", "description": "steam et la pile 32 bits.", "tool": "installer_paquets"}]}),
            json!({"event": "step", "id": "a", "tool": "lister_paquets", "summary": "{}", "state": "waiting", "plan": 0}),
            json!({"event": "state", "id": "a", "state": "granted", "level": "lecture"}),
            json!({"event": "state", "id": "a", "state": "done"}),
            json!({"event": "step", "id": "b", "tool": "installer_paquets", "summary": "{\"paquets\":[\"steam\"]}", "state": "waiting", "plan": 1}),
            json!({"event": "step", "id": "c", "tool": "redemarrer_conteneur", "summary": "{\"conteneur\":\"front-next\"}", "state": "waiting"}),
            json!({"event": "state", "id": "c", "state": "refused", "level": "action"}),
            json!({"event": "delta", "text": "Il me faut ton accord pour "}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(app.thread.running);
        assert_eq!(app.title(), "Prépare tout pour Steam — Sherlock");
        // The plan's steps as lines of the stream (lot A-31): the first done, the second
        // waiting for the consent window.
        assert_eq!(app.composer_action(), "Arrêter");
        for shown in [
            "Attend ton accord",
            "La fenêtre du système te demande ton accord. Sherlock ne peut ni la voir ni y répondre.",
            "Vérifier les paquets",
            "Installer Steam",
            "Je relance front-next",
            "Refusée",
        ] {
            assert!(found(&app, shown), "{shown}");
        }
        assert!(said(&app, "Il me faut ton accord pour "));
        capture(&mut app, "sherlock-app-running");
        let _ = app.update(Message::Event(json!({"event": "stopped"})));
        assert!(
            found(&app, "Tu as arrêté Sherlock avant la fin de sa réponse.")
                && app.composer_action() == "Envoyer"
        );
    }

    /// Lot A-28d2: Sherlock's words as Markdown: a title, emphasis, a list, a table, inline
    /// code, a code block with its « Copier », a link; while written too.
    #[test]
    fn sherlock_s_words_are_formatted() {
        let (mut app, _) = App::new(None, None);
        let id = Id::new().unwrap();
        let _ = app.update(Message::Open(id));
        let answer = "## Ce qui tourne\n\nLe conteneur **front-next** tourne, la base *aussi*.\n\n\
            - `front-next` : en marche\n- `db` : en marche\n\n\
            | Conteneur | État |\n| --- | --- |\n| front-next | en marche |\n| db | arrêté |\n\n\
            ```sh\ndocker compose up -d db\n```\n\n\
            Voir [la doc](https://docs.docker.com).";
        for event in [
            json!({"event": "request", "text": "Où en sont mes conteneurs ?"}),
            json!({"event": "answer", "text": answer}),
            json!({"event": "request", "text": "Et la base ?"}),
            json!({"event": "delta", "text": "Je la **relance"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(found(&app, "Copier"), "the code block's button");
        assert!(found(&app, "sh"), "the code block's language");
        let first = app
            .thread
            .parts
            .iter()
            .position(|p| matches!(p, sherlock_app::thread::Part::Request(_)))
            .unwrap();
        let under = sherlock_app::view::answer_actions_of(&app.thread, first, false);
        assert!(
            under
                .iter()
                .any(|(_, label, _)| *label == "Copier la réponse"),
            "under the first answer (lot A-34)"
        );
        assert!(app.last_answer_actions().is_empty(), "not while he answers");
        assert_eq!(app.thread.rendered.len(), 1);
        let items = app.thread.rendered.values().next().unwrap().items().len();
        assert_eq!(items, 6, "title, paragraph, list, table, code, paragraph");
        assert!(
            !app.thread.writing_rendered.items().is_empty(),
            "written as it comes"
        );
        capture(&mut app, "sherlock-app-markdown");
        // Ended, the last request can be sent again.
        let _ = app.update(Message::Event(
            json!({"event": "answer", "text": "Relancée."}),
        ));
        assert!(app.last_answer_actions().contains(&"Réessayer"));
        capture(&mut app, "sherlock-app-answered");
        assert!(!sherlock_app::outside::openable("file:///etc/passwd"));
    }

    /// Issue #834: a request with code fences (Inquiry's « Expliquer ») shows them as code
    /// blocks with « Copier », not as raw backticks.
    #[test]
    fn a_request_with_fences_shows_code_blocks() {
        let (mut app, _) = App::new(None, None);
        let _ = app.update(Message::Open(Id::new().unwrap()));
        let asked = "Explique cette erreur.\n\n```sh\nmake test\n```\n\n```\nerror: boom\n```";
        let _ = app.update(Message::Event(json!({"event": "request", "text": asked})));
        assert!(found(&app, "Copier"), "the request's code blocks");
        capture(&mut app, "sherlock-app-request-fences");
    }

    /// Lot A-28d3: the list searched, its excerpt; the conversation open renamed and deleted,
    /// the deletion confirmed first.
    #[test]
    fn the_list_is_searched_and_a_conversation_renamed_then_deleted() {
        let client = service(
            "search",
            "echo '{\"event\":\"answer\",\"text\":\"Fait.\"}'\n",
        );
        for request in ["Installe Steam", "Le réseau est lent"] {
            let made = client.create(Source::App, None).unwrap();
            let id = Id::parse(&made.id).unwrap();
            client.ask(&id, request).unwrap();
            let end = client
                .follow(&id)
                .unwrap()
                .find(|e| e["event"] == "answer" || e["event"] == "failed");
            assert_eq!(end.unwrap()["event"], "answer");
        }
        let (mut app, _) = App::new(Some(client.clone()), None);
        let _ = app.update(Message::Listed(Ok(client.list().unwrap())));
        let _ = app.update(Message::Search("STEAM".into()));
        let found = client.search("STEAM").unwrap();
        // An answer for a query no longer typed changes nothing.
        let _ = app.update(Message::Found(Ok(Vec::new()), "ste".into()));
        assert!(app.hits.is_none());
        let _ = app.update(Message::Found(Ok(found), "STEAM".into()));
        assert_eq!(app.hits.as_ref().map(Vec::len), Some(1));
        // The title found is drawn in pieces, « Steam » told apart (lot A-52).
        let hits = app.hits.as_ref().unwrap();
        assert_eq!(hits[0].0.title, "Installe Steam");
        assert_eq!(
            sherlock_app::view::highlights(&hits[0].0.title, &app.query),
            [("Installe ".to_owned(), false), ("Steam".to_owned(), true)]
        );
        assert!(!found_text(&app, "Le réseau est lent"));
        capture(&mut app, "sherlock-app-search");
        let _ = app.update(Message::Search(String::new()));
        assert!(app.hits.is_none() && found_text(&app, "Le réseau est lent"));
        let id = Id::parse(&app.list[0].id).unwrap();
        let _ = app.update(Message::Open(id.clone()));
        // The title renames it, an icon deletes it (lot A-37).
        let _ = app.update(Message::Rename);
        assert_eq!(app.renaming.as_deref(), Some(app.list[0].title.as_str()));
        let _ = app.update(Message::RenameInput("Le Wi-Fi".into()));
        let _ = app.update(Message::RenameDone);
        assert!(app.renaming.is_none());
        let _ = app.update(Message::Delete);
        assert!(found_text(&app, "Supprimer définitivement"));
        assert!(found_text(
            &app,
            "Le journal des actions de Sherlock est conservé."
        ));
        let _ = app.update(Message::ConfirmDelete);
        client.delete(&id).unwrap();
        let _ = app.update(Message::Deleted(Ok(())));
        assert!(app.open.is_none() && !app.confirm_delete);
    }

    fn found_text(app: &App, what: &str) -> bool {
        found(app, what)
    }

    /// Lot A-28f: files attached show above the field by their name, each taken off by its
    /// button, four at most, each once; they come back when the conversation opens again.
    #[test]
    fn attached_files_show_above_the_field() {
        use sherlock_app::instance::Asked;
        let (mut app, _) = App::new(None, None);
        for path in [
            "/home/camille/notes.txt",
            "/home/camille/notes.txt",
            "/home/camille/plan.md",
        ] {
            let _ = app.update(Message::Instance(Asked::Attach(path.into())));
        }
        assert_eq!(
            app.attached,
            ["/home/camille/notes.txt", "/home/camille/plan.md"]
        );
        assert!(found(
            &app,
            "Ces fichiers sont envoyés à Sherlock avec ta demande."
        ));
        capture(&mut app, "sherlock-app-attached");
        let _ = app.update(Message::Remove(0));
        assert_eq!(app.attached, ["/home/camille/plan.md"]);
        for n in 0..6 {
            let _ = app.update(Message::Instance(Asked::Attach(format!("/tmp/{n}").into())));
        }
        assert_eq!(app.attached.len(), 4);
        // Another conversation: its own files, those of its last request.
        let _ = app.update(Message::Open(Id::new().unwrap()));
        assert!(app.attached.is_empty());
        let request =
            json!({"event": "request", "text": "Lis-le", "attachments": ["/home/camille/plan.md"]});
        let _ = app.update(Message::Event(request));
        let _ = app.update(Message::Event(json!({"event": "answer", "text": "Lu."})));
        let _ = app.update(Message::Event(json!({"event": "live", "running": false})));
        assert_eq!(app.attached, ["/home/camille/plan.md"]);
        // Started with `--attach`: the file is there at once.
        let (app, _) = App::new(None, Some(Asked::Attach("/home/camille/a.txt".into())));
        assert_eq!(app.attached, ["/home/camille/a.txt"]);
    }

    /// Lot A-28g: the projects in the list, one chosen with its welcome, then its settings
    /// with its memory's facts; a conversation of the launcher marked.
    #[test]
    fn projects_show_in_the_list_and_their_settings() {
        use sherlock_app::project::Edit;
        use sherlock_conversations::Summary;
        use sherlock_conversations::projects::Project;
        let (mut app, _) = App::new(None, None);
        let id = Id::new().unwrap().as_str().to_owned();
        let project = Project {
            id: id.clone(),
            name: "Site de Camille".into(),
            folder: Some("/home/camille/Code/site".into()),
            instructions: "Utilise pnpm.\nCite les fichiers que tu lis.".into(),
            created: 0,
        };
        let summary = |title: &str, project: Option<&str>, source| Summary {
            id: Id::new().unwrap().as_str().to_owned(),
            title: title.into(),
            created: 0,
            updated: 0,
            project: project.map(str::to_owned),
            source,
            pinned: false,
        };
        let _ = app.update(Message::Listed(Ok(vec![
            summary("Corriger le menu", Some(&id), Source::App),
            summary("Quelle heure à Tokyo ?", None, Source::Launcher),
        ])));
        let _ = app.update(Message::Project(Edit::Listed(Ok(vec![project]))));
        assert!(found(&app, "Projets") && found(&app, "Nouveau projet"));
        assert!(
            found(&app, "Depuis le lanceur"),
            "a launcher's question is marked"
        );
        assert!(found(&app, "Plus tôt"), "under its day (lot A-31c)");
        let _ = app.update(Message::Project(Edit::Pick(Some(id.clone()))));
        assert!(found(&app, "Toutes les conversations"));
        assert!(found(&app, "Réglages du projet"));
        assert!(!found(&app, "Quelle heure à Tokyo ?"));
        capture(&mut app, "sherlock-app-project");
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("app-project-window");
        let _ = std::fs::remove_dir_all(&dir);
        app.root = Some(dir.clone());
        let memory = app.memory_of(&id).unwrap();
        sherlock_memory::remember(&memory, "Le site se déploie le vendredi.").unwrap();
        let _ = app.update(Message::Project(Edit::Open(Some(id.clone()))));
        assert!(found(&app, "MÉMOIRE DU PROJET"));
        assert!(found(&app, "Le site se déploie le vendredi."));
        assert!(found(&app, "Supprimer le projet"));
        capture(&mut app, "sherlock-app-project-settings");
        let _ = app.update(Message::Project(Edit::Delete));
        assert!(found(&app, "Les garder hors projet"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Lot A-28e: the journal of the conversation open, then all of it, as in the launcher.
    #[test]
    fn the_journal_shows_the_conversation_s_decisions_then_all() {
        let (mut app, _) = App::new(None, None);
        let id = Id::new().unwrap();
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("app-journal");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("journal.jsonl");
        let lines = [
            json!({"time": 10, "id": 1, "tool": "lire_fichier", "level": "lecture",
                   "arguments": "{\"chemin\":\"~/notes.txt\"}",
                   "decision": "granted", "session": id.as_str()}),
            json!({"time": 20, "id": 2, "tool": "redemarrer_conteneur", "level": "action",
                   "arguments": "{\"conteneur\":\"front-next\"}",
                   "decision": "granted", "session": id.as_str()}),
            json!({"time": 30, "id": 1, "tool": "vider_corbeille", "level": "destructif",
                   "decision": "denied", "session": "another"}),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&path, text).unwrap();
        app.journal_path = Some(path.clone());
        let _ = app.update(Message::Open(id.clone()));
        let _ = app.update(Message::Event(
            json!({"event": "request", "text": "Relance le site"}),
        ));
        let _ = app.update(Message::Event(json!({"event": "live", "running": false})));
        let _ = app.update(Message::Journal);
        let _ = app.update(Message::JournalRead(sherlock_app::journal::read(&path)));
        assert_eq!(app.journal_shown().len(), 2, "only this conversation's");
        assert!(found(
            &app,
            "Toutes les actions de Sherlock sont enregistrées."
        ));
        // What was done, in the consent window's words (lot A-35), not the tools' names.
        assert!(found(&app, "Lecture\u{a0}: Lire ~/notes.txt"));
        assert!(found(
            &app,
            "Redémarrer le conteneur front-next, avec ton accord"
        ));
        assert!(!found(&app, "vider_corbeille\u{a0}: refusé"));
        capture(&mut app, "sherlock-app-journal");
        let _ = app.update(Message::JournalAll(true));
        assert!(found(&app, "vider_corbeille\u{a0}: refusé"));
        // Shown again, the conversation comes back.
        let _ = app.update(Message::Journal);
        assert!(app.journal.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
