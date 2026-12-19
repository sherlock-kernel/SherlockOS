//! Inquiry drawn without a screen (`iced_test`), its panes fed as a shell would write, and real
//! shells on pseudo-terminals. Captures in `target/tmp/terminal-*`; two of them are visual
//! references (`desktop/visual-check/references`).

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line, Point};
    use alacritty_terminal::term::cell::Flags;
    use iced::futures::channel::mpsc;
    use iced::{Event, mouse};
    use iced_test::Simulator;
    use serde_json::json;
    use sherlock_ui::color::{self, Theme};
    use sherlock_ui::terminal as look;
    use sherlock_ui::{theme, typography};
    use terminal::app::{App, BlockAction, Message};
    use terminal::grid::{GridEvent, cell_size};
    use terminal::input::Action;
    use terminal::pane::{GridSize, Launch, Note, Pane};

    /// What a session shows: a prompt, colored output, styles, 256 colors and true color, a
    /// frame, and an error.
    const SESSION: &str = concat!(
        "\x1b[32mlea@portable\x1b[0m:\x1b[34m~/projets/api\x1b[0m$ ls --color\r\n",
        "\x1b[1;34mdocs\x1b[0m  \x1b[1;34msrc\x1b[0m  Cargo.toml  \x1b[1;32mrun.sh\x1b[0m  README.md\r\n",
        "\x1b[32mlea@portable\x1b[0m:\x1b[34m~/projets/api\x1b[0m$ cargo build\r\n",
        "   \x1b[1;32mCompiling\x1b[0m api v0.1.0\r\n",
        "\x1b[1;31merror[E0425]\x1b[0m\x1b[1m: cannot find value `port` in this scope\x1b[0m\r\n",
        "  \x1b[1;34m-->\x1b[0m src/main.rs:12:5\r\n",
        "\x1b[2mdim\x1b[0m \x1b[3mitalic\x1b[0m \x1b[4munderline\x1b[0m \x1b[9mstrike\x1b[0m \x1b[7m inverse \x1b[0m \x1b[1mbold\x1b[0m\r\n",
        "\x1b[30m■\x1b[31m■\x1b[32m■\x1b[33m■\x1b[34m■\x1b[35m■\x1b[36m■\x1b[37m■ ",
        "\x1b[90m■\x1b[91m■\x1b[92m■\x1b[93m■\x1b[94m■\x1b[95m■\x1b[96m■\x1b[97m■\x1b[0m\r\n",
        "┌──────────┐ voir https://example.org/docs. \r\n",
        "│ Mémoire  │ \x1b[48;5;24m 256 \x1b[0m \x1b[48;2;133;197;149;38;2;11;18;32m vrai \x1b[0m\r\n",
        "└──────────┘\r\n",
        "\x1b[32mlea@portable\x1b[0m:\x1b[34m~/projets/api\x1b[0m$ ",
    );

    fn size() -> (f32, f32) {
        look::WINDOW
    }

    /// A pane without shell, fed `text`.
    fn fed(id: u64, text: &str) -> Pane {
        let cell = cell_size(look::FONT_SIZE);
        let pane = Pane::detached(
            id,
            GridSize {
                columns: 110,
                lines: 30,
            },
            cell,
        );
        pane.feed(text.as_bytes());
        pane
    }

    fn app_with(text: &str) -> App {
        let mut app = App::new(Launch::default(), None);
        app.add_tab(fed(1, text));
        app
    }

    /// Lays the window out once, so that the grids take their size, as the window would.
    fn settle(app: &mut App) {
        let mut ui = Simulator::with_size(terminal::settings(), size(), app.view());
        ui.point_at(iced::Point::new(1.0, 1.0));
        let _ = ui.simulate([Event::Mouse(mouse::Event::CursorMoved {
            position: iced::Point::new(1.0, 1.0),
        })]);
        let messages: Vec<Message> = ui.into_messages().collect();
        for message in messages {
            let _ = app.update(message);
        }
    }

    /// Writes the window's capture to `target/tmp/<name>-tiny-skia.png`.
    fn capture(app: &App, name: &str) {
        capture_at(app, name, size());
    }

    fn capture_at(app: &App, name: &str, size: (f32, f32)) {
        // What just opened is drawn in place, not on its way in (lot UX-11).
        sherlock_ui::motion::set_thread_still(Some(true));
        let mut ui = Simulator::with_size(terminal::settings(), size, app.view());
        sherlock_ui::motion::set_thread_still(None);
        let snapshot = ui.snapshot(&theme::theme()).unwrap();
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
        // `matches_image` only writes a capture that is not there yet: one left by an older
        // run would be read back instead of this one.
        let _ = std::fs::remove_file(path.with_file_name(format!("{name}-tiny-skia.png")));
        let _ = snapshot.matches_image(&path);
        assert!(
            path.with_file_name(format!("{name}-tiny-skia.png"))
                .exists()
        );
    }

    fn found(app: &App, what: &str) -> bool {
        let mut ui = Simulator::with_size(terminal::settings(), size(), app.view());
        ui.find(what).is_ok()
    }

    #[test]
    fn the_cell_is_the_advance_of_jetbrains_mono() {
        // The fonts of the window, loaded as the window loads them, then a run measured.
        let app = app_with("");
        let _ui = Simulator::with_size(terminal::settings(), size(), app.view());
        let sample = "M".repeat(64);
        let measured = sherlock_ui::ellipsis::width(&sample, typography::code(), look::FONT_SIZE);
        let (width, height) = cell_size(look::FONT_SIZE);
        assert!((measured / 64.0 - width).abs() < 0.01, "{measured}");
        assert_eq!(height, look::cell_height(look::FONT_SIZE));
    }

    #[test]
    fn a_session_in_both_themes() {
        let _turn = theme_turn();
        let mut app = app_with(SESSION);
        settle(&mut app);
        let pane = app.focused().unwrap();
        assert!(pane.size().columns > 80, "{:?}", pane.size());
        color::set_active(Theme::Dark);
        capture(&app, "terminal-dark");
        color::set_active(Theme::Light);
        capture(&app, "terminal-light");
        color::set_active(Theme::Dark);
    }

    #[test]
    fn wide_characters_and_emoji_take_two_cells_and_marks_join_their_letter() {
        let pane = fed(1, "a漢b🎉c e\u{301}");
        let term = pane.term.lock();
        let line = &term.grid()[Line(0)];
        assert_eq!(line[Column(1)].c, '漢');
        assert!(line[Column(1)].flags.contains(Flags::WIDE_CHAR));
        assert!(line[Column(2)].flags.contains(Flags::WIDE_CHAR_SPACER));
        assert_eq!(line[Column(3)].c, 'b');
        assert!(line[Column(4)].flags.contains(Flags::WIDE_CHAR));
        assert_eq!(line[Column(6)].c, 'c');
        assert_eq!(line[Column(8)].zerowidth(), Some(&['\u{301}'][..]));
        drop(term);
        let mut app = App::new(Launch::default(), None);
        app.add_tab(pane);
        capture(&app, "terminal-wide");
    }

    #[test]
    fn the_other_screen_and_the_modes_programs_ask_for() {
        let pane = fed(1, "avant\r\n");
        // vim: the other screen, the cursor keys in application mode, SGR mouse reports.
        pane.feed(b"\x1b[?1049h\x1b[?1h\x1b[?1000h\x1b[?1006h\x1b[2J\x1b[Hvim");
        let mode = pane.mode();
        use alacritty_terminal::term::TermMode;
        assert!(mode.contains(TermMode::ALT_SCREEN | TermMode::APP_CURSOR | TermMode::SGR_MOUSE));
        assert!(mode.intersects(TermMode::MOUSE_MODE));
        // Leaving it gives the screen back as it was.
        pane.feed(b"\x1b[?1049l\x1b[?1l\x1b[?1000l");
        let term = pane.term.lock();
        let text = term.bounds_to_string(
            Point::new(Line(0), Column(0)),
            Point::new(Line(0), Column(4)),
        );
        assert_eq!(text, "avant");
        assert!(!term.mode().contains(TermMode::ALT_SCREEN));
        assert_eq!(term.screen_lines(), 30);
    }

    #[test]
    fn a_drag_selects_and_the_selection_goes_to_the_primary_one() {
        let mut app = app_with(SESSION);
        settle(&mut app);
        let (width, height) = cell_size(look::FONT_SIZE);
        let top = sherlock_ui::metrics::TITLE_BAR_HEIGHT
            + look::TAB_BAR_HEIGHT
            + sherlock_ui::metrics::BORDER_WIDTH
            + look::PADDING;
        let at = |column: f32, line: f32| {
            iced::Point::new(
                look::GRID_INSET + column * width + 1.0,
                top + line * height + 2.0,
            )
        };
        let mut ui = Simulator::with_size(terminal::settings(), size(), app.view());
        let moved = |position| Event::Mouse(mouse::Event::CursorMoved { position });
        ui.point_at(at(3.0, 3.0));
        let _ = ui.simulate([moved(at(3.0, 3.0))]);
        let _ = ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        ui.point_at(at(11.5, 3.0));
        let _ = ui.simulate([moved(at(11.5, 3.0))]);
        let _ = ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))]);
        let messages: Vec<Message> = ui.into_messages().collect();
        let selected = messages.iter().find_map(|m| match m {
            Message::Grid(_, GridEvent::Selected(text)) => Some(text.clone()),
            _ => None,
        });
        assert_eq!(selected.as_deref(), Some("Compiling"));
        for message in messages {
            let _ = app.update(message);
        }
        capture(&app, "terminal-selection");
    }

    #[test]
    fn the_search_finds_every_match_and_chooses_the_last() {
        let mut app = app_with(SESSION);
        settle(&mut app);
        let _ = app.update(Message::Action(Action::Search));
        let _ = app.update(Message::SearchInput("projets".into()));
        let search = app.search.as_ref().unwrap();
        assert_eq!(search.count, 3);
        let current = search.current.clone().unwrap();
        let highlights = app.highlights().unwrap();
        assert_eq!(highlights.matches.len(), 3);
        // From the bottom up: the last prompt first, then the one before.
        assert_eq!(current.start().line, highlights.matches[2].start().line);
        let _ = app.update(Message::SearchNext(false));
        let before = app.search.as_ref().unwrap().current.clone().unwrap();
        assert_eq!(before.start().line, highlights.matches[1].start().line);
        assert!(found(&app, "3 résultats"));
        capture(&app, "terminal-search");
        let _ = app.update(Message::SearchInput("PROJETS".into()));
        assert_eq!(
            app.search.as_ref().unwrap().count,
            0,
            "a capital matches its case"
        );
        assert!(found(&app, "Aucun résultat"));
    }

    #[test]
    fn tabs_split_panes_and_the_menu() {
        let mut app = app_with(SESSION);
        app.add_tab(fed(2, "$ htop\r\n"));
        app.add_split(
            fed(3, "$ less journal.txt\r\n"),
            iced::widget::pane_grid::Axis::Vertical,
        );
        settle(&mut app);
        assert!(found(&app, "Onglet 1") && found(&app, "Onglet 2"));
        assert_eq!(app.tabs[1].panes.len(), 2);
        // The new pane has the keyboard, and the shortcut moves it back.
        assert_eq!(app.focused().unwrap().id, 3);
        let _ = app.update(Message::Action(Action::Focus(
            terminal::input::Direction::Left,
        )));
        assert_eq!(app.focused().unwrap().id, 2);
        let link = Some("https://example.org/docs".to_owned());
        let _ = app.update(Message::Grid(
            2,
            GridEvent::Menu(iced::Point::new(260.0, 180.0), link),
        ));
        assert!(found(&app, "Ouvrir le lien") && found(&app, "Diviser à droite"));
        assert!(found(&app, "Ctrl+Maj+X"));
        capture(&app, "terminal-tabs-menu");
        let _ = app.update(Message::CloseMenu);
        let _ = app.update(Message::Action(Action::PreviousTab));
        assert_eq!(app.active, 0);
        let _ = app.update(Message::CloseTab(1));
        assert_eq!(app.tabs.len(), 1);
        assert!(!app.panes.contains_key(&2) && !app.panes.contains_key(&3));
    }

    #[test]
    fn the_link_under_the_pointer_without_its_full_stop() {
        let pane = fed(1, SESSION);
        let term = pane.term.lock();
        let mut links = terminal::urls::Links::default();
        let line = (0..30)
            .find(|l| {
                term.bounds_to_string(
                    Point::new(Line(*l), Column(0)),
                    Point::new(Line(*l), Column(40)),
                )
                .contains("https")
            })
            .unwrap();
        let link = links
            .at(&*term, Point::new(Line(line), Column(25)))
            .unwrap();
        assert_eq!(link.url, "https://example.org/docs");
        assert_eq!(links.at(&*term, Point::new(Line(line), Column(2))), None);
    }

    #[test]
    fn a_link_a_program_marks_opens_its_address_from_its_text() {
        // OSC 8 (lot T-08), as `ls --hyperlink` writes it: the address is not on screen.
        let pane = fed(
            1,
            "voir \x1b]8;id=a;file:///home/lea/notes.txt\x1b\\notes.txt\x1b]8;;\x1b\\ et \
             \x1b]8;;https://example.org/rapport\x07le rapport\x1b]8;;\x07.\r\n",
        );
        let term = pane.term.lock();
        let mut links = terminal::urls::Links::default();
        let at = |column| Point::new(Line(0), Column(column));
        let notes = links.at(&*term, at(7)).unwrap();
        assert_eq!(notes.url, "file:///home/lea/notes.txt");
        assert_eq!(notes.range, at(5)..=at(13));
        let report = links.at(&*term, at(20)).unwrap();
        assert_eq!(report.url, "https://example.org/rapport");
        assert_eq!(report.range, at(18)..=at(27));
        assert_eq!(links.at(&*term, at(15)), None);
        assert_eq!(links.at(&*term, at(28)), None);
    }

    #[test]
    fn sherlock_s_panel_shows_his_answer_in_steps() {
        let mut app = app_with(SESSION);
        settle(&mut app);
        let _ = app.update(Message::Action(Action::Explain));
        assert!(app.panel.is_some());
        let id = sherlock_conversations::Id::new().unwrap();
        let _ = app.update(Message::Asked(Ok(id)));
        for event in [
            json!({"event": "request", "text": "Une commande a échoué"}),
            json!({"event": "plan", "steps": [
                {"title": "Lire l'erreur", "description": "E0425 : la variable port n'existe pas ici", "tool": "lecture"},
                {"title": "Proposer un correctif", "description": "Déclarer port avant la ligne 12", "tool": "aucun"}
            ]}),
            json!({"event": "answer", "text": "La variable `port` n'est pas déclarée. Ajoute :\n\n```\nlet port = 8080;\n```"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(found(&app, "Lire l'erreur"));
        capture(&app, "terminal-sherlock");
        let _ = app.update(Message::ClosePanel);
        assert!(app.panel.is_none());
    }

    /// Lot SH-09: Ctrl + Maj + S shows the tab's panel, its field with the keyboard; the last
    /// command goes with a question only when the user joins it; each tab keeps its panel.
    #[test]
    fn each_tab_has_its_sherlock_panel_and_joins_only_what_is_chosen() {
        let mut app = app_with(SESSION);
        settle(&mut app);
        let _ = app.update(Message::Action(Action::Ask));
        let panel = app.panel.as_ref().unwrap();
        assert!(panel.shown && panel.typing && panel.id.is_none());
        assert!(found(&app, look::text::PANEL_EMPTY.get()));
        assert!(found(&app, look::text::PANEL_CONTEXT.get()));
        assert!(found(&app, "$ cargo build"));
        let _ = app.update(Message::PanelInput("Pourquoi port n'existe pas ?".into()));
        capture(&app, "terminal-sherlock-panel");

        // Without the choice, the question goes alone; with it, the command and its output.
        let alone = app.question("Pourquoi ?", false);
        assert!(!alone.contains("cargo build"));
        let joined = app.question("Pourquoi ?", true);
        assert!(joined.contains("cargo build") && joined.contains("E0425"));

        // Another tab has none; back on the first, the panel and its question are there.
        app.add_tab(fed(2, "$ "));
        assert!(app.panel.is_none());
        let _ = app.update(Message::SelectTab(0));
        let panel = app.panel.as_ref().unwrap();
        assert_eq!(panel.field, "Pourquoi port n'existe pas ?");
        assert!(
            panel.shown && !panel.typing,
            "the pane has the keyboard back"
        );

        // Hidden then shown again, the panel keeps its conversation; « Échap » leaves the field.
        let _ = app.update(Message::TogglePanel);
        assert!(!app.panel.as_ref().unwrap().shown);
        let _ = app.update(Message::TogglePanel);
        assert!(app.panel.as_ref().unwrap().typing);
        let _ = app.update(Message::PanelLeave);
        assert!(!app.panel.as_ref().unwrap().typing);
        let _ = app.update(Message::PanelContext(true));
        let _ = app.update(Message::PanelSubmit);
        let panel = app.panel.as_ref().unwrap();
        assert!(
            panel.field.is_empty() && !panel.context,
            "the choice is made each time"
        );
    }

    /// Lot SH-09: a selection joins a question only by « Demander à Sherlock », masked and
    /// removable; a one-line shell command of his has « Exécuter », which runs nothing before
    /// « Lancer » in the panel's strip.
    #[test]
    fn a_selection_is_asked_about_and_his_command_waits_for_the_user() {
        use terminal::app::{Menu, MenuAction};
        let mut app = app_with(SESSION);
        settle(&mut app);
        app.selected = Some("cannot find value `port`\nAPI_TOKEN=s3cr3t-value".into());
        let pane = app.focused().unwrap().id;
        let at = iced::Point::new(40.0, 40.0);
        let _ = app.update(Message::Grid(pane, GridEvent::Menu(at, None)));
        assert!(app.menu.as_ref().is_some_and(|m: &Menu| m.selection));
        assert!(found(&app, look::text::ACTION_ASK.get()));
        let _ = app.update(Message::Menu(MenuAction::AskSherlock));
        let panel = app.panel.as_ref().unwrap();
        assert!(panel.shown && panel.typing);
        let quote = panel.quote.as_deref().unwrap();
        assert!(
            quote.contains("port") && !quote.contains("s3cr3t"),
            "{quote}"
        );
        let said = sherlock_ui::t!("terminal-panel-quote", lines = 2);
        assert!(found(&app, &said), "{said}");
        capture(&app, "terminal-sherlock-selection");
        let _ = app.update(Message::PanelUnquote);
        assert!(app.panel.as_ref().unwrap().quote.is_none());

        let id = sherlock_conversations::Id::new().unwrap();
        let _ = app.update(Message::Asked(Ok(id)));
        for event in [
            json!({"event": "request", "text": "Pourquoi port n'existe pas ?"}),
            json!({"event": "answer", "text": "Relance la compilation :\n\n```sh\ncargo build\n```\n\nPuis :\n\n```sh\ncd api\ncargo test\n```"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        // Only the one-line block has « Exécuter ».
        assert!(found(&app, sherlock_ui::sherlock_app::text::RUN.get()));
        let _ = app.update(Message::RunAsked("cargo build".into()));
        assert!(found(&app, look::text::RUN_CONFIRM.get()));
        assert!(found(&app, look::text::RUN_KEYS.get()));
        assert!(
            app.panel.as_ref().unwrap().typing,
            "Ctrl + Entrée goes to the strip"
        );
        capture(&app, "terminal-sherlock-run");
        // « Échap » takes the command back, the field keeps the keyboard.
        let _ = app.update(Message::PanelLeave);
        let panel = app.panel.as_ref().unwrap();
        assert!(panel.confirm.is_none() && panel.typing);
        let _ = app.update(Message::RunAsked("cargo build".into()));
        let _ = app.update(Message::RunCancelled);
        assert!(app.panel.as_ref().unwrap().confirm.is_none());
        let _ = app.update(Message::RunAsked("cargo build".into()));
        let _ = app.update(Message::RunConfirmed);
        assert!(app.panel.as_ref().unwrap().confirm.is_none());
    }

    #[test]
    fn without_a_command_there_is_nothing_to_explain() {
        let mut app = app_with("$ ");
        let _ = app.update(Message::Action(Action::Explain));
        assert!(app.panel.is_none());
        assert_eq!(
            app.notice.as_deref(),
            Some("Rien à expliquer\u{a0}: lance d'abord une commande.")
        );
    }

    /// Notes of the panes until `done` says so, or a few seconds.
    fn wait_for(
        receiver: &mut mpsc::UnboundedReceiver<(u64, Note)>,
        mut done: impl FnMut(&Note) -> bool,
    ) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            match receiver.try_recv() {
                Ok((_, note)) if done(&note) => return true,
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        false
    }

    #[test]
    fn a_real_shell_reads_what_is_typed_and_its_end_is_told() {
        let (sender, mut receiver) = mpsc::unbounded();
        let launch = Launch {
            command: [
                "sh",
                "-c",
                "printf 'pret\\n'; read ligne; printf 'lu:%s\\n' \"$ligne\"; exit 3",
            ]
            .map(String::from)
            .to_vec(),
            directory: Some(std::env::temp_dir()),
            inside: None,
            read_back: false,
        };
        let size = GridSize {
            columns: 40,
            lines: 10,
        };
        let pane = Pane::spawn(7, &launch, size, (8.0, 18.0), sender).unwrap();
        assert!(wait_for(&mut receiver, |n| matches!(n, Note::Wakeup)));
        pane.woken();
        // The program asks the cursor's place: the reading thread answers by itself.
        pane.write(b"bonjour\r".to_vec());
        let exited = wait_for(&mut receiver, |n| matches!(n, Note::Exited(_)));
        assert!(exited);
        let term = pane.term.lock();
        let all = (0..10)
            .map(|l| {
                term.bounds_to_string(
                    Point::new(Line(l), Column(0)),
                    Point::new(Line(l), Column(39)),
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains("pret") && all.contains("lu:bonjour"), "{all}");
        drop(term);
    }

    /// A pane that runs `sh`, reads one line and prints it back: what a drop types.
    fn reader(id: u64, sender: mpsc::UnboundedSender<(u64, Note)>) -> Pane {
        let launch = Launch {
            command: [
                "sh",
                "-c",
                "printf 'pret\\n'; read -r ligne; printf 'lu:%s|\\n' \"$ligne\"; sleep 5",
            ]
            .map(String::from)
            .to_vec(),
            directory: Some(std::env::temp_dir()),
            inside: None,
            read_back: false,
        };
        let size = GridSize {
            columns: 60,
            lines: 10,
        };
        Pane::spawn(id, &launch, size, (8.0, 18.0), sender).unwrap()
    }

    /// The text pane `id` shows, its wrapped rows joined.
    fn shown(app: &App, id: u64) -> String {
        let term = app.panes[&id].term.lock();
        (0..10)
            .map(|l| {
                term.bounds_to_string(
                    Point::new(Line(l), Column(0)),
                    Point::new(Line(l), Column(59)),
                )
            })
            .collect::<Vec<_>>()
            .join("")
    }

    /// Lot T-03: a drop is typed in the pane under the pointer, which takes the keyboard:
    /// files as their paths quoted for the shell, separated by spaces.
    #[test]
    fn files_dropped_on_a_pane_are_typed_there_as_quoted_paths() {
        use terminal::dnd::Drop;
        use terminal::dropped::Dropped;
        let (sender, mut receiver) = mpsc::unbounded();
        let mut app = App::new(Launch::default(), None);
        app.add_tab(reader(1, sender.clone()));
        app.add_split(reader(2, sender), iced::widget::pane_grid::Axis::Vertical);
        // The left pane takes the keyboard back; the drop lands on the right one.
        let _ = app.update(Message::Grid(1, GridEvent::Focus));
        assert_eq!(app.tabs[0].panes.get(app.tabs[0].focus), Some(&1));
        // A frame drawn notes where the panes are.
        {
            let mut ui = Simulator::with_size(terminal::settings(), size(), app.view());
            let _ = ui.snapshot(&theme::theme()).unwrap();
        }
        let right = app.places.borrow()[&2];
        let left = app.places.borrow()[&1];
        assert!(right.x > left.x, "{left:?} {right:?}");
        let mut ready = 0;
        assert!(wait_for(&mut receiver, |n| {
            ready += usize::from(matches!(n, Note::Wakeup));
            ready >= 2
        }));
        let dropped = Dropped::Paths(vec![
            PathBuf::from("/home/lea/notes.txt"),
            PathBuf::from("/home/lea/Mes captures/l'écran.png"),
        ]);
        let at = (right.x + right.width / 2.0, right.y + right.height / 2.0);
        let _ = app.update(Message::Dropped(Drop {
            window: None,
            at,
            dropped,
            asked: false,
        }));
        assert_eq!(app.tabs[0].panes.get(app.tabs[0].focus), Some(&2));
        app.panes[&2].write(b"\r".to_vec());
        let deadline = Instant::now() + Duration::from_secs(10);
        let want = r"lu:/home/lea/notes.txt '/home/lea/Mes captures/l'\''écran.png'|";
        while Instant::now() < deadline && !shown(&app, 2).contains("lu:") {
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = shown(&app, 2);
        // What the shell read back: the typed words, quotes included (`read -r` keeps them;
        // it drops the space typed after the last path).
        assert!(text.contains(want), "{text}");
        assert!(!shown(&app, 1).contains("lu:"));
    }

    /// Lot T-23: Ctrl + Shift + M in a tab of two panes: a paste goes to both shells, a band
    /// says so with « Arrêter »; what Inquiry writes itself stays in its pane; alone, a pane
    /// is told to split first.
    #[test]
    fn what_is_typed_goes_to_every_pane_of_a_tab_that_broadcasts() {
        use terminal::broadcast::text;
        use terminal::input::Action;
        let _turn = theme_turn();
        let (sender, mut receiver) = mpsc::unbounded();
        let mut app = App::new(Launch::default(), None);
        app.add_tab(reader(1, sender.clone()));
        // Alone, a pane says how to have several.
        let _ = app.update(Message::Action(Action::Broadcast));
        assert!(!app.tabs[0].broadcast);
        assert_eq!(app.notice.as_deref(), Some(text::ALONE.get()));
        app.add_split(reader(2, sender), iced::widget::pane_grid::Axis::Vertical);
        let mut ready = 0;
        assert!(wait_for(&mut receiver, |n| {
            ready += usize::from(matches!(n, Note::Wakeup));
            ready >= 2
        }));
        let _ = app.update(Message::Action(Action::Broadcast));
        assert!(app.tabs[0].broadcast && app.notice.is_none());
        assert_eq!(app.panes[&1].echoes.len(), 1);
        assert_eq!(app.panes[&2].echoes.len(), 1);
        for theme in [Theme::Dark, Theme::Light] {
            color::set_active(theme);
            let (name, at) = match theme {
                Theme::Dark => ("terminal-broadcast-dark", size()),
                Theme::Light => ("terminal-broadcast-light", size()),
            };
            assert!(found_at(&app, text::STOP.get(), at));
            capture_at(&app, name, at);
        }
        color::set_active(Theme::Dark);
        // Inquiry's own words stay in the pane; a paste goes to both.
        app.panes[&2].write(b"seul ".to_vec());
        let _ = app.update(Message::Pasted(Some("df -h\n".into())));
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline
            && !(shown(&app, 1).contains("lu:") && shown(&app, 2).contains("lu:"))
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            shown(&app, 2).contains("lu:seul df -h|"),
            "{}",
            shown(&app, 2)
        );
        assert!(shown(&app, 1).contains("lu:df -h|"), "{}", shown(&app, 1));
        // « Arrêter »: each pane its own again.
        let _ = app.update(Message::Action(Action::Broadcast));
        assert!(!app.tabs[0].broadcast);
        assert!(app.panes[&1].echoes.is_empty() && app.panes[&2].echoes.is_empty());
    }

    #[test]
    fn a_shell_that_fails_keeps_its_pane_and_one_that_ends_well_closes_it() {
        let mut app = app_with("$ make\r\nmake: *** Pas de règle\r\n");
        app.add_split(fed(2, "$ "), iced::widget::pane_grid::Axis::Horizontal);
        let _ = app.update(Message::Note(1, Note::Exited(Some(2))));
        assert!(app.panes.contains_key(&1));
        assert_eq!(app.panes[&1].exited, Some(Some(2)));
        // The end of the reading, after the code, leaves it.
        let _ = app.update(Message::Note(1, Note::Exited(None)));
        assert!(app.panes.contains_key(&1));
        let _ = app.update(Message::Note(2, Note::Exited(Some(0))));
        assert!(!app.panes.contains_key(&2));
        assert_eq!(app.tabs[0].panes.len(), 1);
    }

    /// The Terminal board's window.
    const BOARD: (f32, f32) = (1140.0, 676.0);

    /// A folder whose name is longer than a tab (`look::TAB_MAX_WIDTH`).
    const LONG_NAME: &str = "un-dossier-au-nom-bien-trop-long-pour-tenir-dans-un-onglet";

    /// The screen of the laptop of issue #833.
    const LAPTOP: (f32, f32) = (1920.0, 1080.0);

    /// Three tabs as bash with our integration names them (#833): a project, a folder whose
    /// name is too long for a tab, a pane without folder (its number); the second one active.
    fn named_tabs() -> App {
        let mut app = App::new(Launch::default(), None);
        let size = GridSize {
            columns: 100,
            lines: 22,
        };
        let cell = cell_size(look::FONT_SIZE);
        let mut project = Pane::detached(1, size, cell);
        project.context.root = Some(format!("{}/Projets/api", home()).into());
        app.add_tab(project);
        marked(&mut app, 1, b"\x1b]133;A\x07");
        let mut long = Pane::detached(2, size, cell);
        long.title = Some(LONG_NAME.into());
        app.add_tab(long);
        app.add_tab(Pane::detached(3, size, cell));
        let _ = app.update(Message::SelectTab(1));
        app
    }

    /// The capture `name`, as written by `capture_at`.
    fn captured(name: &str) -> image::RgbaImage {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-tiny-skia.png"));
        image::open(&path).unwrap().to_rgba8()
    }

    /// The pixels of `bounds` (logical, the capture being at scale 2) that stand out from the
    /// most common color there, the background: the ink of a text.
    fn ink(image: &image::RgbaImage, bounds: iced::Rectangle) -> usize {
        let scale = 2.0;
        let x0 = (bounds.x * scale).floor().max(0.0) as u32;
        let y0 = (bounds.y * scale).floor().max(0.0) as u32;
        let x1 = (((bounds.x + bounds.width) * scale).ceil() as u32).min(image.width());
        let y1 = (((bounds.y + bounds.height) * scale).ceil() as u32).min(image.height());
        let mut counts = std::collections::HashMap::new();
        for y in y0..y1 {
            for x in x0..x1 {
                *counts.entry(image.get_pixel(x, y).0).or_insert(0usize) += 1;
            }
        }
        let Some((background, _)) = counts.iter().max_by_key(|(_, n)| **n) else {
            return 0;
        };
        let far = |p: &[u8; 4]| {
            (0..3)
                .map(|i| i32::from(p[i]).abs_diff(i32::from(background[i])))
                .sum::<u32>()
                > 96
        };
        counts.iter().filter(|(p, _)| far(p)).map(|(_, n)| n).sum()
    }

    /// The tab bar's band, from the top of the window.
    fn tab_bar() -> std::ops::Range<f32> {
        let top = sherlock_ui::metrics::TITLE_BAR_HEIGHT;
        top..top + look::TAB_BAR_HEIGHT
    }

    /// Where a tab's name is laid out in the tab bar (the title bar shows the active one too):
    /// its whole text, even when « … » cuts it.
    fn name_bounds(app: &App, name: &str, size: (f32, f32)) -> Option<iced::Rectangle> {
        use iced_test::selector::Candidate;
        let mut ui = Simulator::with_size(terminal::settings(), size, app.view());
        let band = tab_bar();
        ui.find(move |candidate: Candidate<'_>| match candidate {
            Candidate::Text {
                bounds,
                visible_bounds,
                content,
                ..
            } if content == name && band.contains(&bounds.center_y()) => {
                Some(visible_bounds.unwrap_or_default())
            }
            _ => None,
        })
        .ok()
    }

    #[test]
    fn every_tab_shows_its_name_in_both_themes() {
        let _turn = theme_turn();
        let mut app = named_tabs();
        assert_eq!(app.tabs.len(), 3);
        for (size, label) in [(LAPTOP, "1920x1080"), (size(), "small")] {
            settle_at(&mut app, size);
            for theme in [Theme::Dark, Theme::Light] {
                color::set_active(theme);
                let name = format!("terminal-tab-names-{label}-{theme:?}").to_lowercase();
                capture_at(&app, &name, size);
                let image = captured(&name);
                for tab in ["api", LONG_NAME, "Onglet 3"] {
                    let bounds = name_bounds(&app, tab, size)
                        .unwrap_or_else(|| panic!("{tab} not in the tab bar at {label}"));
                    assert!(
                        bounds.width > 10.0 && bounds.width <= look::TAB_MAX_WIDTH,
                        "{tab} at {label}: {bounds:?}"
                    );
                    let drawn = ink(&image, bounds);
                    assert!(
                        drawn > 100,
                        "{tab} not drawn at {label} {theme:?}: {drawn} pixels"
                    );
                }
            }
        }
        color::set_active(Theme::Dark);
    }

    /// #833 on the laptop: two tabs in the home folder, one with our integration (its project
    /// is the home folder), one whose shell titles it `lea@portable:~`, read « ~ » and « ● ~ ».
    /// The first takes the home folder's name, the title names neither.
    #[test]
    fn a_tab_in_the_home_folder_shows_its_name_not_a_tilde() {
        let _turn = theme_turn();
        let home_name = PathBuf::from(home())
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "lea".into());
        let mut app = App::new(Launch::default(), None);
        let grid = GridSize {
            columns: 100,
            lines: 22,
        };
        let cell = cell_size(look::FONT_SIZE);
        let mut integrated = Pane::detached(1, grid, cell);
        integrated.context.directory = Some(home().into());
        app.add_tab(integrated);
        marked(&mut app, 1, b"\x1b]133;A\x07");
        let mut titled = Pane::detached(2, grid, cell);
        titled.title = Some("lea@portable:~".into());
        app.add_tab(titled);
        let _ = app.update(Message::SelectTab(0));
        for (size, label) in [(LAPTOP, "1920x1080"), (size(), "small")] {
            settle_at(&mut app, size);
            for theme in [Theme::Dark, Theme::Light] {
                color::set_active(theme);
                let name = format!("terminal-tab-home-{label}-{theme:?}").to_lowercase();
                capture_at(&app, &name, size);
                let image = captured(&name);
                for tab in [home_name.as_str(), "Onglet 2"] {
                    let bounds = name_bounds(&app, tab, size)
                        .unwrap_or_else(|| panic!("{tab} not in the tab bar at {label}"));
                    let drawn = ink(&image, bounds);
                    assert!(drawn > 50, "{tab} not drawn at {label} {theme:?}: {drawn}");
                }
                for nameless in ["~", "lea@portable:~"] {
                    assert!(
                        name_bounds(&app, nameless, size).is_none(),
                        "a tab named {nameless} at {label}"
                    );
                }
            }
        }
        color::set_active(Theme::Dark);
    }

    /// Where the cross of the tab named `name` sits: after its name.
    /// A tab pressed is shown at once and held, to be dragged (`tabs`); its right-click menu
    /// moves it into a window of its own, as in the browsers; the tab bar notes where each tab
    /// is, for a tab dropped on it.
    #[test]
    fn a_tab_is_held_at_the_press_and_its_menu_moves_it_to_a_window() {
        let _turn = theme_turn();
        let mut app = named_tabs();
        // The prompt's time, fixed for the captures.
        app.clock = Some("21:46".into());
        settle_at(&mut app, LAPTOP);
        let on = name_bounds(&app, "api", LAPTOP).unwrap().center();
        let press = [button(mouse::Event::ButtonPressed, mouse::Button::Left)];
        let messages = pointer_at(&app, on, LAPTOP, &press);
        assert!(messages.iter().any(|m| matches!(m, Message::TabPress(0))));
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!(app.active, 0);
        assert!(app.tab_press.is_some());
        let _ = app.update(Message::TabRelease);
        assert!(app.tab_press.is_none());
        // Its menu.
        let on = name_bounds(&app, "Onglet 3", LAPTOP).unwrap().center();
        let right = [button(mouse::Event::ButtonPressed, mouse::Button::Right)];
        let messages = pointer_at(&app, on, LAPTOP, &right);
        assert!(messages.iter().any(|m| matches!(m, Message::TabMenu(2))));
        for message in messages {
            let _ = app.update(message);
        }
        assert!(found(&app, "Déplacer vers une nouvelle fenêtre"));
        assert!(found(&app, "Fermer l'onglet"));
        capture_at(&app, "terminal-tab-menu", LAPTOP);
        // Each tab's place as drawn, left to right, for a drop on the bar.
        let places = app.tab_places.borrow().clone();
        assert_eq!(places.len(), 3);
        assert!(places[&0].x < places[&1].x && places[&1].x < places[&2].x);
        assert_eq!(
            terminal::place::tab_slot(&app.tab_places, 3, places[&1].x + 1.0),
            1
        );
        assert_eq!(terminal::place::tab_slot(&app.tab_places, 3, 1900.0), 3);
        let _ = app.update(Message::MoveTabToWindow(2));
        assert!(app.tab_menu.is_none());
        assert_eq!(
            app.outbox,
            vec![terminal::tabs::Out::Detach {
                index: 2,
                grab: None
            }]
        );
        // A tab carried over the bar: where it would go is marked.
        app.tab_slot = Some(1);
        capture_at(&app, "terminal-tab-slot", LAPTOP);
    }

    fn cross_of(app: &App, name: &str, size: (f32, f32)) -> iced::Rectangle {
        let bounds = name_bounds(app, name, size).unwrap();
        let side = look::TAB_CLOSE;
        iced::Rectangle {
            x: bounds.x + bounds.width + look::TAB_CLOSE_GAP,
            y: bounds.center_y() - side / 2.0,
            width: side,
            height: side,
        }
    }

    /// What the window asks for when the pointer moves to `at`, then `events` happen there.
    fn pointer_at(app: &App, at: iced::Point, size: (f32, f32), events: &[Event]) -> Vec<Message> {
        let mut ui = Simulator::with_size(terminal::settings(), size, app.view());
        ui.point_at(at);
        let _ = ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: at })]);
        let _ = ui.simulate(events.iter().cloned());
        ui.into_messages().collect()
    }

    fn button(event: fn(mouse::Button) -> mouse::Event, which: mouse::Button) -> Event {
        Event::Mouse(event(which))
    }

    #[test]
    fn a_cross_closes_the_tab_under_the_pointer_and_the_active_one() {
        let _turn = theme_turn();
        let mut app = named_tabs();
        settle_at(&mut app, LAPTOP);
        let press = [
            button(mouse::Event::ButtonPressed, mouse::Button::Left),
            button(mouse::Event::ButtonReleased, mouse::Button::Left),
        ];
        // A click on the cross of the tab under the pointer closes it, without choosing it: the
        // pointer comes over the tab first, as it always does.
        let cross = cross_of(&app, "api", LAPTOP).center();
        for message in pointer_at(&app, cross, LAPTOP, &[]) {
            let _ = app.update(message);
        }
        let messages = pointer_at(&app, cross, LAPTOP, &press);
        assert!(messages.iter().any(|m| matches!(m, Message::CloseTab(0))));
        assert!(!messages.iter().any(|m| matches!(m, Message::SelectTab(_))));
        // The active tab's cross, the pointer coming straight to it.
        let cross = cross_of(&app, LONG_NAME, LAPTOP).center();
        let messages = pointer_at(&app, cross, LAPTOP, &press);
        assert!(messages.iter().any(|m| matches!(m, Message::CloseTab(1))));
        for (size, label) in [(LAPTOP, "1920x1080"), (size(), "small")] {
            settle_at(&mut app, size);
            // The pointer over « api », which is not the active tab: its cross fades in.
            let over = name_bounds(&app, "api", size).unwrap().center();
            for message in pointer_at(&app, over, size, &[]) {
                let _ = app.update(message);
            }
            assert!(app.tabs[0].hovered.on() && !app.tabs[2].hovered.on());
            std::thread::sleep(sherlock_ui::motion::FADE + Duration::from_millis(50));
            for theme in [Theme::Dark, Theme::Light] {
                color::set_active(theme);
                let name = format!("terminal-tab-cross-{label}-{theme:?}").to_lowercase();
                let mut ui = Simulator::with_size(terminal::settings(), size, app.view());
                ui.point_at(over);
                let snapshot = ui.snapshot(&theme::theme()).unwrap();
                let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
                let _ = std::fs::remove_file(path.with_file_name(format!("{name}-tiny-skia.png")));
                let _ = snapshot.matches_image(&path);
                let image = captured(&name);
                for tab in ["api", LONG_NAME] {
                    let drawn = ink(&image, cross_of(&app, tab, size));
                    assert!(
                        drawn > 20,
                        "no cross on {tab} at {label} {theme:?}: {drawn}"
                    );
                }
                // Neither active nor under the pointer: no cross.
                let hidden = ink(&image, cross_of(&app, "Onglet 3", size));
                assert!(
                    hidden < 5,
                    "a cross on « Onglet 3 » at {label} {theme:?}: {hidden}"
                );
                // The names keep their room beside the crosses.
                for tab in ["api", LONG_NAME, "Onglet 3"] {
                    let bounds = name_bounds(&app, tab, size).unwrap();
                    assert!(ink(&image, bounds) > 100, "{tab} at {label} {theme:?}");
                }
            }
            color::set_active(Theme::Dark);
        }
        let size = LAPTOP;
        settle_at(&mut app, size);
        // The middle click still closes a tab, anywhere on it.
        let middle = [button(mouse::Event::ButtonPressed, mouse::Button::Middle)];
        let on = name_bounds(&app, "Onglet 3", size).unwrap().center();
        let messages = pointer_at(&app, on, size, &middle);
        assert!(messages.iter().any(|m| matches!(m, Message::CloseTab(2))));
        // The pointer leaving takes the cross away.
        let over = name_bounds(&app, "api", size).unwrap().center();
        let below = iced::Point::new(over.x, size.1 / 2.0);
        let mut ui = Simulator::with_size(terminal::settings(), size, app.view());
        for at in [over, below] {
            ui.point_at(at);
            let _ = ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: at })]);
        }
        let messages: Vec<Message> = ui.into_messages().collect();
        for message in messages {
            let _ = app.update(message);
        }
        assert!(!app.tabs[0].hovered.on());
        let _ = app.update(Message::CloseTab(0));
        assert_eq!(app.tabs.len(), 2);
    }

    fn home() -> String {
        std::env::var("HOME").unwrap_or_else(|_| "/home/lea".into())
    }

    /// The board's session, as a shell with our integration writes it: a check that passes
    /// with a long output, a run that fails on libseat, then `git st` typed at the prompt.
    fn board_session() -> Vec<u8> {
        let folder = format!("{}/Projets/compositeur", home());
        let mut out =
            format!("\x1b]7;file://{folder}\x07\x1b]133;A\x07\x1b]133;B\x07just verifier\r\n")
                .into_bytes();
        out.extend_from_slice(b"\x1b]133;C;cmdline_url=just%20verifier\x07");
        for crate_name in [
            "sherlock-ui",
            "compositeur",
            "barre",
            "dock",
            "lanceur",
            "notifications",
            "terminal",
            "fichiers",
            "reglages",
            "labo",
            "jeux",
            "sherlockd",
            "courtier",
        ] {
            for step in ["Checking", "Compiling", "Finished"] {
                out.extend_from_slice(
                    format!("\x1b[1;32m{step:>12}\x1b[0m {crate_name} v0.1.0\r\n").as_bytes(),
                );
            }
        }
        out.extend_from_slice("fmt, clippy et 14 tests : tout passe\r\n".as_bytes());
        out.extend_from_slice(b"\x1b]133;D;0\x07\x1b]133;A\x07\x1b]133;B\x07");
        out.extend_from_slice(b"cargo run -p compositeur -- --session\r\n");
        out.extend_from_slice(
            b"\x1b]133;C;cmdline_url=cargo%20run%20-p%20compositeur%20--%20--session\x07",
        );
        out.extend_from_slice("\x1b[1;32mFinished\x1b[0m profil dev\r\n".as_bytes());
        out.extend_from_slice(
            "\x1b[1;32mRunning\x1b[0m target/debug/compositeur --session\r\n".as_bytes(),
        );
        out.extend_from_slice(
            "\x1b[91mErreur : impossible d'ouvrir la session graphique (libseat) : accès refusé\x1b[0m\r\n"
                .as_bytes(),
        );
        out.extend_from_slice(b"\x1b]133;D;1\x07\x1b]133;A\x07\x1b]133;B\x07git st");
        out
    }

    fn board_context(folder: &str) -> terminal::context::Context {
        use terminal::project::{GitState, Service, ServiceState, Toolchain};
        use terminal::recipes::{Found, Recipe, Source};
        let recipe = |name: &str, description: &str| Recipe {
            source: Source::Just,
            name: name.into(),
            description: Some(description.into()),
        };
        let service = |name: &str| Service {
            name: name.into(),
            container: Some(format!("compositeur-{name}-1")),
            state: ServiceState::Running,
        };
        terminal::context::Context {
            directory: Some(folder.into()),
            root: Some(folder.into()),
            git: Some(GitState {
                branch: Some("main".into()),
                detached: None,
                changed: 2,
                ahead: 1,
                behind: 0,
            }),
            toolchain: Some(Toolchain::Rust {
                channel: Some("stable".into()),
            }),
            recipes: Some(Found {
                file: format!("{folder}/justfile").into(),
                source: Source::Just,
                recipes: vec![
                    recipe("verifier", "Format, clippy, tests"),
                    recipe("builder", "Construit l'image de build"),
                    recipe("test-boot", "Boot dans QEMU"),
                ],
            }),
            compose: Some(format!("{folder}/compose.yaml").into()),
            services: vec![service("builder"), service("registre"), service("cache")],
        }
    }

    /// A pane fed `bytes` with its marks followed, its notes given to `app`.
    fn marked(app: &mut App, id: u64, bytes: &[u8]) {
        let pane = app.panes.get(&id).unwrap();
        pane.feed_marked(bytes);
        for note in pane.drain_notes() {
            let _ = app.update(Message::Note(id, note));
        }
    }

    /// The board: three tabs, the blocks of the session, Sherlock under the failure, the
    /// suggestion, the sidebar.
    fn board_app() -> App {
        let folder = format!("{}/Projets/compositeur", home());
        let mut app = App::new(Launch::default(), None);
        app.clock = Some("21:46".into());
        app.size = iced::Size::new(BOARD.0, BOARD.1);
        app.history.push("git status");
        let size = GridSize {
            columns: 100,
            lines: 22,
        };
        let cell = cell_size(look::FONT_SIZE);
        let mut pane = Pane::detached(1, size, cell);
        pane.context = board_context(&folder);
        pane.shell = terminal::integration::Shell::Zsh;
        app.add_tab(pane);
        let mut api = Pane::detached(2, size, cell);
        api.context.directory = Some(format!("{}/Projets/api-spring", home()).into());
        api.context.root = api.context.directory.clone();
        app.add_tab(api);
        marked(&mut app, 2, b"\x1b]133;A\x07");
        let mut sandbox = Pane::detached(3, size, cell);
        sandbox.inside = Some(terminal::pane::Inside::Sandbox("essai-smithay".into()));
        app.add_tab(sandbox);
        let _ = app.update(Message::SelectTab(0));
        marked(&mut app, 1, &board_session());
        let pane = app.panes.get_mut(&1).unwrap();
        pane.session.blocks[0].duration = Duration::from_secs(12);
        pane.session.blocks[1].duration = Duration::from_secs(2);
        app
    }

    #[test]
    fn the_keyboard_goes_from_block_to_block_and_takes_the_one_chosen() {
        use terminal::place::Spot;
        let mut app = board_app();
        settle_at(&mut app, BOARD);
        let chosen = |app: &App| {
            let session = &app.panes[&1].session;
            session
                .chosen
                .and_then(|id| session.block(id))
                .map(|b| b.command.clone())
        };
        // Every block measured at layout, and the area that shows them.
        {
            let heights = app.heights.borrow();
            let blocks = &app.panes[&1].session.blocks;
            assert!(
                blocks
                    .iter()
                    .all(|b| heights[&(1, Spot::Block(b.id))] > 20.0)
            );
            assert!(heights[&(1, Spot::Area)] > 100.0);
        }
        let _ = app.update(Message::Action(Action::PreviousBlock));
        assert_eq!(
            chosen(&app).as_deref(),
            Some("cargo run -p compositeur -- --session")
        );
        let _ = app.update(Message::Action(Action::PreviousBlock));
        assert_eq!(chosen(&app).as_deref(), Some("just verifier"));
        capture_at(&app, "terminal-block-chosen", BOARD);
        // Copying the output and running again take the chosen block, not the last.
        let block = app.panes[&1].session.chosen_or_last().unwrap();
        assert!(block.output.text().contains("tout passe"));
        let _ = app.update(Message::Action(Action::NextBlock));
        let _ = app.update(Message::Action(Action::NextBlock));
        assert_eq!(chosen(&app), None);
        // A click on a header chooses its block; a second gives the keyboard back.
        let first = app.panes[&1].session.blocks[0].id;
        let _ = app.update(Message::Block(1, first, BlockAction::Choose));
        assert_eq!(chosen(&app).as_deref(), Some("just verifier"));
        let _ = app.update(Message::Block(1, first, BlockAction::Choose));
        assert_eq!(chosen(&app), None);
    }

    /// A copy says that it is done (lot UX-33): the block's « Copier » becomes « Copié »
    /// once pressed and sends its copy; the palette's « Copier la sortie du bloc », which
    /// leaves no button on screen, is said by the pill at the bottom of the window.
    #[test]
    fn a_copy_says_that_it_is_done() {
        let mut app = board_app();
        settle_at(&mut app, BOARD);
        sherlock_ui::motion::set_thread_still(Some(true));
        let mut ui = Simulator::with_size(terminal::settings(), BOARD, app.view());
        assert!(ui.find("Copié").is_err(), "nothing copied yet");
        ui.click("Copier").expect("the first block's button");
        assert!(ui.find("Copié").is_ok(), "the button says so");
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(
            sent.iter()
                .any(|m| matches!(m, Message::Block(1, _, BlockAction::Copy))),
            "{sent:?}"
        );
        assert_eq!(app.said.count(), 0);
        let _ = app.update(Message::Action(Action::CopyOutput));
        assert_eq!((app.said.count(), app.said.words()), (1, "Copié"));
        // A link copied from the menu, and the selection or the chosen block by « Copier ».
        let _ = app.update(Message::Action(Action::PreviousBlock));
        let _ = app.update(Message::Action(Action::Copy));
        assert_eq!(app.said.count(), 2);
        sherlock_ui::motion::set_thread_still(None);
    }

    #[test]
    fn powerline_separators_are_drawn_on_the_cells() {
        // A prompt of Starship or Powerlevel10k: arrows, halves of circles, slopes.
        let mut app = app_with(concat!(
            "\x1b[30;42m ~/projets \x1b[32;44m\u{e0b0}\x1b[30;44m main \x1b[34;49m\u{e0b0}\x1b[0m",
            " \u{e0b1} \u{e0b3} ",
            "\x1b[35m\u{e0b6}\x1b[30;45m 12:04 \x1b[35;49m\u{e0b4}\x1b[0m ",
            "\x1b[33m\u{e0b8}\u{e0ba}\u{e0bc}\u{e0be}\x1b[0m\r\n",
            "a -> b != c => d\r\n",
        ));
        settle(&mut app);
        capture(&app, "terminal-powerline");
    }

    fn base64(data: &[u8]) -> String {
        const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let n =
                chunk.iter().fold(0u32, |n, &b| (n << 8) | u32::from(b)) << (8 * (3 - chunk.len()));
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(char::from(ABC[((n >> (18 - 6 * i)) & 63) as usize]));
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    #[test]
    fn a_picture_shows_where_a_program_puts_it() {
        // A PNG as `kitten icat` sends it: in chunks of 4096, then the text goes on below.
        let picture = image::RgbaImage::from_fn(160, 90, |x, y| {
            image::Rgba([(x * 255 / 160) as u8, (y * 255 / 90) as u8, 200, 255])
        });
        let mut png = Vec::new();
        picture
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let data = base64(&png);
        let mut bytes = b"$ icat degrade.png\r\n".to_vec();
        let chunks: Vec<&[u8]> = data.as_bytes().chunks(4096).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            let more = u8::from(i + 1 < chunks.len());
            let keys = if i == 0 {
                format!("a=T,f=100,q=2,m={more}")
            } else {
                format!("m={more}")
            };
            bytes.extend_from_slice(format!("\x1b_G{keys};").as_bytes());
            bytes.extend_from_slice(chunk);
            bytes.extend_from_slice(b"\x1b\\");
        }
        bytes.extend_from_slice(b"\r\n$ ");
        let mut app = App::new(Launch::default(), None);
        let cell = cell_size(look::FONT_SIZE);
        let pane = Pane::detached(
            1,
            GridSize {
                columns: 110,
                lines: 30,
            },
            cell,
        );
        pane.feed_marked(&bytes);
        let placements = pane.images().lock().unwrap().placements.len();
        assert_eq!(placements, 1);
        let cursor = pane.term.lock().grid().cursor.point;
        let rows = (90.0 / cell.1).ceil() as i32;
        assert_eq!(
            cursor.line.0,
            rows + 1,
            "the text goes on under the picture"
        );
        app.add_tab(pane);
        settle(&mut app);
        capture(&app, "terminal-picture");
    }

    fn settle_at(app: &mut App, size: (f32, f32)) {
        let mut ui = Simulator::with_size(terminal::settings(), size, app.view());
        ui.point_at(iced::Point::new(1.0, 1.0));
        let _ = ui.simulate([Event::Mouse(mouse::Event::CursorMoved {
            position: iced::Point::new(1.0, 1.0),
        })]);
        let messages: Vec<Message> = ui.into_messages().collect();
        for message in messages {
            let _ = app.update(message);
        }
    }

    #[test]
    fn the_board_s_blocks_in_both_themes() {
        let _turn = theme_turn();
        let mut app = board_app();
        settle_at(&mut app, BOARD);
        let pane = app.panes.get(&1).unwrap();
        let blocks = &pane.session.blocks;
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].command, "just verifier");
        assert_eq!(blocks[0].code, Some(0));
        assert_eq!(blocks[0].branch.as_deref(), Some("main"));
        assert_eq!(blocks[0].output.len(), 40);
        assert_eq!(blocks[1].code, Some(1));
        assert!(pane.session.at_prompt());
        assert_eq!(pane.typed(), Some(("git st".into(), true)));
        for text in [
            "réussi en 12 s",
            "code 1, après 2 s",
            "Afficher les 39 lignes repliées",
            "Corriger",
            "Expliquer",
            "main, 2 modifiés, 1 à pousser",
            "Rust stable",
            "3 conteneurs",
            "Flèche droite pour accepter",
            "RECETTES DU PROJET",
            "just verifier",
            "Ouvrir un terminal dedans",
            "bac à sable\u{a0}: essai-smithay",
            "api-spring",
            "Ctrl+K\u{a0}: palette de commandes",
            "21:46",
        ] {
            assert!(found(&app, text) || found_at(&app, text, BOARD), "{text}");
        }
        assert!(found_at(&app, look::text::SHERLOCK_SEAT.get(), BOARD));
        color::set_active(Theme::Dark);
        capture_at(&app, "terminal-blocks-dark", BOARD);
        color::set_active(Theme::Light);
        capture_at(&app, "terminal-blocks-light", BOARD);
        color::set_active(Theme::Dark);
    }

    /// Lot L-15a: a Cargo project without justfile offers Cargo's commands, one `run` per
    /// binary, and its aliases, read from a real folder.
    #[test]
    fn a_cargo_project_offers_cargo_s_commands() {
        let scratch =
            std::env::temp_dir().join(format!("inquiry-render-cargo-{}", std::process::id()));
        let root = scratch.join("releve");
        let _ = std::fs::remove_dir_all(&scratch);
        for dir in [".git", "src/bin", ".cargo"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
        write(
            "Cargo.toml",
            "[package]\nname = \"releve\"\nversion = \"0.1.0\"\n",
        );
        write("src/main.rs", "fn main() {}");
        write("src/bin/import.rs", "fn main() {}");
        write(
            ".cargo/config.toml",
            "[alias]\nxtask = \"run --package xtask --\"\n",
        );
        let mut app = board_app();
        app.panes.get_mut(&1).unwrap().context = terminal::context::read(&root);
        let _ = std::fs::remove_dir_all(&scratch);
        for text in [
            "cargo build",
            "cargo run --bin releve",
            "cargo run --bin import",
            "cargo clippy",
            "cargo xtask",
            "run --package xtask --",
            &look::recipes_note("Cargo.toml"),
        ] {
            assert!(found_at(&app, text, BOARD), "{text}");
        }
        // The theme is left alone: it is global, and the tests that read pixels back switch it.
        for (size, name) in [
            ((1920.0, 1080.0), "terminal-cargo-1920x1080"),
            ((980.0, 620.0), "terminal-cargo-small"),
        ] {
            app.size = iced::Size::new(size.0, size.1);
            settle_at(&mut app, size);
            assert!(found_at(&app, "cargo test", size));
            capture_at(&app, name, size);
        }
    }

    fn found_at(app: &App, what: &str, size: (f32, f32)) -> bool {
        let mut ui = Simulator::with_size(terminal::settings(), size, app.view());
        ui.find(what).is_ok()
    }

    #[test]
    fn a_folded_output_unfolds_and_folds_again() {
        let mut app = board_app();
        let _ = app.update(Message::Block(1, 1, BlockAction::Fold));
        assert!(app.panes[&1].session.blocks[0].expanded);
        assert!(found_at(&app, "Replier la sortie", BOARD));
        capture_at(&app, "terminal-unfolded", BOARD);
        let _ = app.update(Message::Block(1, 1, BlockAction::Fold));
        assert!(!app.panes[&1].session.blocks[0].expanded);
    }

    #[test]
    fn sherlock_s_fix_waits_for_the_user() {
        let mut app = board_app();
        let _ = app.update(Message::Block(1, 2, BlockAction::Fix));
        assert_eq!(app.help.get(&(1, 2)), Some(&terminal::help::Help::Asking));
        // Without the conversations' service, the panel says so; with it, the answer comes.
        let id = sherlock_conversations::Id::new().unwrap();
        let _ = app.update(Message::Asked(Ok(id)));
        for event in [
            json!({"event": "request", "text": "Une commande a échoué"}),
            json!({"event": "answer", "text": "Ajoute ton utilisateur au groupe seat :\n\n```sh\nsudo usermod -aG seat lea\n```"}),
            json!({"event": "state", "state": "done"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        let help = app.help.get(&(1, 2)).cloned();
        assert!(
            matches!(&help, Some(terminal::help::Help::Proposed { command, destructive: true }) if command == "sudo usermod -aG seat lea"),
            "{help:?}"
        );
        assert!(found_at(&app, "Lancer", BOARD));
        assert!(found_at(
            &app,
            look::text::SHERLOCK_DESTRUCTIVE.get(),
            BOARD
        ));
        capture_at(&app, "terminal-fix", BOARD);
        let _ = app.update(Message::Block(1, 2, BlockAction::Dismiss));
        assert_eq!(
            app.help.get(&(1, 2)),
            Some(&terminal::help::Help::Dismissed)
        );
    }

    /// Lot SH-09c: « Corriger » asks in the tab's conversation rather than a new one; only
    /// the answer to its own request is read for the block's command, once.
    #[test]
    fn a_fix_goes_on_in_the_tabs_conversation() {
        use terminal::help::Help;
        let mut app = board_app();
        let _ = app.update(Message::Action(Action::Ask));
        let id = sherlock_conversations::Id::new().unwrap();
        let _ = app.update(Message::Asked(Ok(id.clone())));
        for event in [
            json!({"event": "request", "text": "Que fait seat ?"}),
            json!({"event": "answer", "text": "Il donne l'écran :\n\n```sh\nsystemctl status seatd\n```"}),
            json!({"event": "state", "state": "done"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        let _ = app.update(Message::Block(1, 2, BlockAction::Fix));
        let panel = app.panel.as_ref().unwrap();
        assert_eq!(panel.id.as_ref(), Some(&id), "the same conversation");
        assert!(panel.fix && panel.fix_after == 1);
        // His earlier answer is not the fix.
        let _ = app.update(Message::Event(json!({"event": "state", "state": "done"})));
        assert_eq!(app.help.get(&(1, 2)), Some(&Help::Asking));
        for event in [
            json!({"event": "request", "text": "Une commande a échoué"}),
            json!({"event": "answer", "text": "Ajoute-toi au groupe :\n\n```sh\nsudo usermod -aG seat lea\n```"}),
            json!({"event": "state", "state": "done"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(matches!(
            app.help.get(&(1, 2)),
            Some(Help::Proposed { command, .. }) if command == "sudo usermod -aG seat lea"
        ));
        assert!(!app.panel.as_ref().unwrap().fix, "read once");
        // What the user asks next is not the block's fix.
        let _ = app.update(Message::PanelInput("Et ensuite ?".into()));
        let _ = app.update(Message::PanelSubmit);
        for event in [
            json!({"event": "request", "text": "Et ensuite ?"}),
            json!({"event": "answer", "text": "```sh\nreboot\n```"}),
            json!({"event": "state", "state": "done"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(matches!(
            app.help.get(&(1, 2)),
            Some(Help::Proposed { command, .. }) if command == "sudo usermod -aG seat lea"
        ));
    }

    #[test]
    fn a_command_asked_in_words_is_typed_only_on_insert() {
        use terminal::help::{Help, PROMPT};
        let mut app = board_app();
        // Over the board's `git st`.
        marked(
            &mut app,
            1,
            "\r\x1b[K# trouve les plus gros fichiers d'ici".as_bytes(),
        );
        // Without Sherlock's service (none in the tests), off: nothing is asked.
        app.apply_prefs(terminal::prefs::Prefs::default());
        assert!(!app.words);
        let _ = app.update(Message::Action(Action::Words));
        assert_eq!(app.help.get(&(1, PROMPT)), None);
        let _ = app.update(Message::Action(Action::ToggleWords));
        assert!(app.words);
        // The first time, a card says what is sent where; nothing is asked before « Demander ».
        let _ = app.update(Message::Action(Action::Words));
        assert_eq!(app.help.get(&(1, PROMPT)), Some(&Help::Explained));
        assert!(found_at(&app, look::text::WORDS_FIRST.get(), BOARD));
        capture_at(&app, "terminal-words-first", BOARD);
        let _ = app.update(Message::Block(1, PROMPT, BlockAction::RunFix));
        assert_eq!(app.prefs.words_explained, Some(true));
        assert_eq!(app.help.get(&(1, PROMPT)), Some(&Help::Asking));
        let id = sherlock_conversations::Id::new().unwrap();
        let _ = app.update(Message::Asked(Ok(id)));
        for event in [
            json!({"event": "request", "text": "Voici ce que je veux faire"}),
            json!({"event": "answer", "text": "Les vingt plus gros, du plus lourd au plus léger :\n\n```sh\ndu -ah . | sort -rh | head -20\n```"}),
            json!({"event": "state", "state": "done"}),
        ] {
            let _ = app.update(Message::Event(event));
        }
        assert!(
            matches!(app.help.get(&(1, PROMPT)), Some(Help::Proposed { command, destructive: false }) if command == "du -ah . | sort -rh | head -20")
        );
        assert!(found_at(&app, look::text::SHERLOCK_INSERT.get(), BOARD));
        capture_at(&app, "terminal-words", BOARD);
        let _ = app.update(Message::Block(1, PROMPT, BlockAction::RunFix));
        assert_eq!(app.help.get(&(1, PROMPT)), None);
    }

    #[test]
    fn the_empty_prompt_says_how_to_ask_and_the_card_turns_the_requests_off() {
        use terminal::help::{Help, PROMPT};
        let mut app = board_app();
        let _ = app.update(Message::Action(Action::ToggleWords));
        assert!(app.words);
        marked(&mut app, 1, b"\r\x1b[K");
        assert!(found_at(&app, look::text::WORDS_HINT.get(), BOARD));
        capture_at(&app, "terminal-words-hint", BOARD);
        marked(&mut app, 1, "# liste les ports ouverts".as_bytes());
        assert!(!found_at(&app, look::text::WORDS_HINT.get(), BOARD));
        let _ = app.update(Message::Action(Action::Words));
        assert_eq!(app.help.get(&(1, PROMPT)), Some(&Help::Explained));
        // « Désactiver »: off, kept as the user's choice, the card away, nothing asked.
        let _ = app.update(Message::Block(1, PROMPT, BlockAction::TurnOff));
        assert!(!app.words);
        assert_eq!(app.prefs.words, Some(false));
        assert_eq!(app.help.get(&(1, PROMPT)), None);
        let _ = app.update(Message::Action(Action::Words));
        assert_eq!(app.help.get(&(1, PROMPT)), None);
    }

    #[test]
    fn the_palette_lists_the_recipes_and_the_actions() {
        let mut app = board_app();
        let _ = app.update(Message::Action(Action::Palette));
        let entries = app.palette_entries();
        assert!(matches!(&entries[0], terminal::app::Entry::Recipe(c, _) if c == "just verifier"));
        let _ = app.update(Message::PaletteInput("onglet".into()));
        assert!(
            app.palette_entries()
                .iter()
                .all(|e| e.label().to_lowercase().contains("onglet"))
        );
        let _ = app.update(Message::PaletteInput(String::new()));
        let _ = app.update(Message::PaletteMove(1));
        assert_eq!(app.palette.as_ref().unwrap().chosen, 1);
        capture_at(&app, "terminal-palette", BOARD);
        let _ = app.update(Message::ClosePalette);
        let _ = app.update(Message::Action(Action::History));
        assert!(
            matches!(&app.palette_entries()[0], terminal::app::Entry::History(c) if c == "cargo run -p compositeur -- --session")
        );
        capture_at(&app, "terminal-history", BOARD);
    }

    #[test]
    fn without_the_sidebar_and_with_a_running_command() {
        let mut app = board_app();
        let _ = app.update(Message::Action(Action::ToggleSidebar));
        assert!(!app.sidebar_shown());
        marked(
            &mut app,
            1,
            b"\r\x1b[Kjust test-boot\r\n\x1b]133;C;cmdline_url=just%20test-boot\x07\x1b[1mQEMU\x1b[0m d\xc3\xa9marre l'image\r\n\
              \xe2\x94\x8c\xe2\x94\x80\xe2\x94\x80\xe2\x94\x90 \xe2\x95\x94\xe2\x95\x90\xe2\x95\x90\xe2\x95\x97 \xe2\x96\x88\xe2\x96\x84\xe2\x96\x80 \xe2\x96\x91\xe2\x96\x92\xe2\x96\x93\r\n\
              \xe2\x94\x94\xe2\x94\x80\xe2\x94\x80\xe2\x94\x98 \xe2\x95\x9a\xe2\x95\x90\xe2\x95\x90\xe2\x95\x9d \xe2\x95\xad\xe2\x94\x80\xe2\x95\xae\r\n",
        );
        assert!(app.panes[&1].session.running.is_some());
        assert!(found_at(&app, "just test-boot", BOARD));
        capture_at(&app, "terminal-running", BOARD);
    }

    /// The longest horizontal run of pixels of `tint` in `image`: its row, first and last
    /// column, in pixels of the capture.
    fn longest_run(image: &image::RgbaImage, tint: color::Color) -> (u32, u32, u32) {
        let wanted = [tint.r, tint.g, tint.b];
        let mut best = (0, 0, 0);
        for y in 0..image.height() {
            let mut start = None;
            for x in 0..image.width() {
                if image.get_pixel(x, y).0[..3] == wanted {
                    let from = *start.get_or_insert(x);
                    if x - from > best.2 - best.1 {
                        best = (y, from, x);
                    }
                } else {
                    start = None;
                }
            }
        }
        best
    }

    /// Lot Q-281: the shell is told the columns that the blocks and the prompt draw, whatever
    /// the window's width. A full row of output and a full typed line are drawn whole, inside
    /// their card: the card's own color after them, as wide as its padding at least.
    #[test]
    fn the_shell_is_told_the_columns_the_blocks_and_the_prompt_draw() {
        let _turn = theme_turn();
        color::set_active(Theme::Dark);
        let colors = look::colors();
        let (red, magenta) = (colors.ansi[1], colors.ansi[5]);
        for width in [700.0, 931.0, BOARD.0, 1517.0] {
            let size = (width, BOARD.1);
            let mut app = board_app();
            app.size = iced::Size::new(size.0, size.1);
            settle_at(&mut app, size);
            let columns = app.panes[&1].size().columns;
            let full = "\u{2588}".repeat(columns);
            // The cursor hidden, so that it does not cover the typed line's last cell.
            let session = format!(
                "\r\x1b[Kfill\r\n\x1b]133;C;cmdline_url=fill\x07\x1b[31m{full}\x1b[0m\r\n\
                 \x1b]133;D;0\x07\x1b]133;A\x07\x1b]133;B\x07\x1b[35m{full}\x1b[0m\x1b[?25l"
            );
            marked(&mut app, 1, session.as_bytes());
            settle_at(&mut app, size);
            assert_eq!(app.panes[&1].size().columns, columns, "{width}");
            // The finished blocks reflowed to them.
            for block in &app.panes[&1].session.blocks {
                assert!(block.output.rows.iter().all(|r| r.len() == columns));
            }
            let name = format!("terminal-columns-{width}");
            capture_at(&app, &name, size);
            let image = captured(&name);
            // The capture is at scale 2; each cell on whole pixels.
            let cell = cell_size(look::FONT_SIZE).0;
            let expected = columns as f32 * cell * 2.0;
            for (what, tint, padding) in [
                ("output", red, look::BLOCK_PADDING.1),
                ("prompt", magenta, look::PROMPT_PADDING),
            ] {
                let (y, first, last) = longest_run(&image, tint);
                let drawn = (last + 1 - first) as f32;
                assert!(
                    (drawn - expected).abs() <= 2.0,
                    "{width}: the {what} draws {drawn} of {expected} pixels, {columns} columns"
                );
                let card = image.get_pixel(first - 1, y).0;
                let room = (last + 1..image.width())
                    .take_while(|&x| image.get_pixel(x, y).0 == card)
                    .count() as f32;
                assert!(
                    room >= 2.0 * padding - 2.0,
                    "{width}: the {what}'s card has {room} pixels after its last column"
                );
            }
        }
    }

    /// Lot Q-281: `ls` on a terminal pads its columns with tabs: room, not glyphs, every
    /// column starting on its stop. A visual reference.
    #[test]
    fn ls_columns_padded_with_tabs() {
        color::set_active(Theme::Dark);
        let mut app = board_app();
        settle_at(&mut app, BOARD);
        let names = [
            "cargo-target",
            "claude-wsl.tar.gz",
            "compositor-Q-277-release",
            "home-cles-config.tar.gz",
            "pkg-build",
            "scripts.tar.gz",
            "sherlockOs",
            "sherlockOs-beta4",
            "sherlockOs-depot-complet.bundle",
            "wt-847",
            "wt-adr-store",
            "wt-G-03-xwayland-gpu",
            "wt-G-08-star-citizen",
            "wt-G-11-heroic",
            "wt-J-16-discord-ptt",
            "wt-L-15-inquiry",
            "wt-lot-J-51a",
            "wt-lot-Q-223",
        ];
        // As GNU ls lays them out: six rows, columns as wide as their longest name and the
        // gap after it, padded with tabs to their start.
        let rows = 6;
        let mut output = String::new();
        let starts = [0usize, 32, 72];
        for row in 0..rows {
            let mut at = 0;
            for (index, name) in names.iter().enumerate().skip(row).step_by(rows) {
                let start = starts[index / rows];
                while at < start {
                    let next = (at / 8 + 1) * 8;
                    output.push('\t');
                    at = next;
                }
                output.push_str(&format!("\x1b[1;34m{name}\x1b[0m"));
                at += name.len();
            }
            output.push_str("\r\n");
        }
        let session = format!(
            "\r\x1b[Kls\r\n\x1b]133;C;cmdline_url=ls\x07{output}\
             \x1b]133;D;0\x07\x1b]133;A\x07\x1b]133;B\x07"
        );
        marked(&mut app, 1, session.as_bytes());
        let pane = app.panes.get(&1).unwrap();
        let block = pane.session.blocks.last().unwrap();
        assert_eq!(block.command, "ls");
        assert_eq!(block.output.len(), rows);
        let text = block.output.text();
        assert!(
            text.starts_with("cargo-target\t\t\tsherlockOs\t"),
            "{text:?}"
        );
        capture_at(&app, "terminal-ls-tabs", BOARD);
    }

    #[test]
    fn a_real_bash_makes_blocks_through_its_marks() {
        let shell = terminal::integration::user_shell();
        if terminal::integration::Shell::of(&shell) != terminal::integration::Shell::Bash
            || !terminal::integration::enabled()
        {
            return;
        }
        let (sender, mut receiver) = mpsc::unbounded();
        let size = GridSize {
            columns: 60,
            lines: 12,
        };
        let pane = Pane::spawn(8, &Launch::default(), size, (8.0, 18.0), sender).unwrap();
        let prompt = wait_for(&mut receiver, |n| {
            matches!(n, Note::Block(terminal::blocks::BlockEvent::Prompt))
        });
        assert!(prompt, "no prompt mark from bash");
        pane.write(b"echo bonjour; false\r".to_vec());
        let mut finished = None;
        let ok = wait_for(&mut receiver, |n| match n {
            Note::Block(terminal::blocks::BlockEvent::Finished { code, output, .. }) => {
                finished = Some((*code, output.text()));
                true
            }
            _ => false,
        });
        assert!(ok, "no end mark from bash");
        let (code, text) = finished.unwrap();
        assert_eq!(code, Some(1));
        assert_eq!(text, "bonjour");
        pane.write(b"exit\r".to_vec());
    }

    /// A scratch home for the saved hosts: their file and `~/.ssh`.
    /// The theme is the process's (`color::set_active`): the tests that change it, or that
    /// read its colours in a capture, take turns.
    fn theme_turn() -> std::sync::MutexGuard<'static, ()> {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        TURN.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn hosts_home(name: &str) -> (PathBuf, terminal::hosts::Hosts) {
        let dir = std::env::temp_dir().join(format!("inquiry-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let hosts = terminal::hosts::Hosts::at(
            dir.join("config/sherlockos/remote-hosts.json"),
            dir.join(".ssh"),
        );
        (dir, hosts)
    }

    fn saved(alias: &str, name: &str, color: Option<remote_hosts::Color>) -> remote_hosts::Host {
        let mut host = remote_hosts::Host::new(&format!("{alias}.example.org"));
        host.alias = alias.into();
        host.name = name.into();
        host.user = Some("lea".into());
        host.color = color;
        host
    }

    /// Lot T-05: Ctrl + Shift + H lists the saved hosts, favourites then the most recent,
    /// each with its color and its address; then « Nouvel hôte… » and the import.
    #[test]
    fn the_hosts_palette_lists_favourites_then_recent_hosts() {
        use terminal::app::{Entry, PaletteMode};
        let mut app = app_with("$ ");
        let (dir, mut hosts) = hosts_home("palette");
        let mut nas = saved(
            "nas",
            "Serveur de la maison",
            Some(remote_hosts::Color::Amber),
        );
        nas.favourite = true;
        let mut vps = saved(
            "vps",
            "VPS de production",
            Some(remote_hosts::Color::Salmon),
        );
        vps.last_used = Some(20);
        let pi = saved("pi", "Raspberry Pi", None);
        for host in [pi, vps, nas] {
            hosts.store.upsert(host, None, &[]).unwrap();
        }
        app.hosts = hosts;
        let _ = app.update(Message::Action(Action::QuickConnect));
        assert_eq!(
            app.palette.as_ref().map(|p| p.mode),
            Some(PaletteMode::Hosts)
        );
        let order: Vec<String> = app.palette_entries().iter().map(Entry::label).collect();
        assert_eq!(
            order,
            [
                "Serveur de la maison",
                "VPS de production",
                "Raspberry Pi",
                "Nouvel hôte…",
                "Importer depuis ~/.ssh"
            ]
        );
        assert!(found(&app, "lea@vps.example.org"));
        capture(&app, "terminal-hosts");
        // A query filters by name, address or tag.
        let _ = app.update(Message::PaletteInput("prod".into()));
        assert_eq!(app.palette_entries()[0].label(), "VPS de production");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Four hosts in two groups, one a favourite, one behind a jump host (lot T-17).
    fn home_hosts(name: &str) -> (PathBuf, terminal::hosts::Hosts) {
        let (dir, mut hosts) = hosts_home(name);
        let mut nas = saved(
            "nas",
            "Serveur de la maison",
            Some(remote_hosts::Color::Amber),
        );
        nas.favourite = true;
        nas.tags = vec!["maison".into(), "sauvegardes".into()];
        let mut vps = saved(
            "vps",
            "VPS de production",
            Some(remote_hosts::Color::Salmon),
        );
        vps.group = Some("Travail/Production".into());
        vps.os = Some(remote_hosts::Os::Debian);
        vps.last_used = Some(remote_hosts::store::now() - 7200);
        let mut ci = saved("ci", "Runner de la CI", None);
        ci.group = Some("Travail/Production".into());
        ci.os = Some(remote_hosts::Os::Ubuntu);
        let mut pi = saved("pi", "Raspberry Pi", Some(remote_hosts::Color::Green));
        pi.jump = Some("nas".into());
        for host in [nas, vps, ci, pi] {
            hosts.store.upsert(host, None, &[]).unwrap();
        }
        (dir, hosts)
    }

    /// Lot T-17: « Serveurs » opens from the title bar's button as a tab of its own: the hosts
    /// by group, favourites first, with their system, tags, state and last connection; the
    /// arrows choose a card, Enter connects; Escape goes back to the terminal.
    #[test]
    fn the_servers_home_shows_the_hosts_by_group_with_their_state() {
        let _turn = theme_turn();
        use remote_hosts::probe::Reach;
        use terminal::servers::{HomeMsg, Section};
        for theme in [Theme::Dark, Theme::Light] {
            color::set_active(theme);
            let mut app = app_with("$ ");
            let (dir, hosts) = home_hosts(&format!("home-{theme:?}"));
            app.hosts = hosts;
            app.size = iced::Size::new(BOARD.0, BOARD.1);
            let _ = app.update(Message::Home(HomeMsg::Open));
            assert!(app.home.open && app.home.shown);
            for (alias, reach) in [
                (
                    "nas",
                    Reach::Up {
                        banner: Some("SSH-2.0-OpenSSH_9.6p1 Ubuntu-3ubuntu13.5".into()),
                    },
                ),
                ("vps", Reach::Up { banner: None }),
                ("ci", Reach::Down),
                ("pi", Reach::Behind("nas".into())),
            ] {
                let _ = app.update(Message::Home(HomeMsg::Reached(alias.into(), reach)));
            }
            // The banner named the system of a host that had none.
            assert_eq!(
                app.hosts.store.get("nas").unwrap().os,
                Some(remote_hosts::Os::Ubuntu)
            );
            for words in [
                "FAVORIS",
                "TRAVAIL › PRODUCTION",
                "VPS de production",
                "lea@vps.example.org",
                "Injoignable · Jamais connecté",
                "Par nas · Jamais connecté",
                "Joignable · il y a 2 h",
                "sauvegardes",
            ] {
                assert!(found_at(&app, words, BOARD), "{words}");
            }
            let name = match theme {
                Theme::Dark => "terminal-servers-dark",
                Theme::Light => "terminal-servers-light",
            };
            capture_at(&app, name, BOARD);
            let _ = std::fs::remove_dir_all(&dir);
        }
        color::set_active(Theme::Dark);
        let mut app = app_with("$ ");
        let (dir, hosts) = home_hosts("home");
        app.hosts = hosts;
        let _ = app.update(Message::Home(HomeMsg::Open));
        // The search filters by group too.
        let _ = app.update(Message::Home(HomeMsg::Query("production".into())));
        assert_eq!(app.home.shown_hosts(&app.hosts.store.hosts).len(), 2);
        let _ = app.update(Message::Home(HomeMsg::Query(String::new())));
        let _ = app.update(Message::Home(HomeMsg::Move(1)));
        assert_eq!(app.home.chosen, 1);
        let _ = app.update(Message::Home(HomeMsg::Move(-1)));
        assert_eq!(app.home.chosen, 0);
        let _ = app.update(Message::Home(HomeMsg::Section(Section::History)));
        assert!(found_at(
            &app,
            terminal::servers::text::HISTORY_EMPTY.get(),
            BOARD
        ));
        // Escape: back to the terminal, the home's tab still there.
        let _ = app.update(Message::Home(HomeMsg::Hide));
        assert!(app.home.open && !app.home.shown);
        let _ = app.update(Message::Home(HomeMsg::Show));
        assert!(app.home.shown);
        let _ = app.update(Message::SelectTab(0));
        assert!(!app.home.shown);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// No host yet: the home says what it is for and offers the form and the import; the new
    /// tab's menu offers « Serveurs »; the history lists the connections, latest first.
    #[test]
    fn the_servers_home_empty_its_history_and_the_new_tab_menu() {
        use terminal::servers::{HomeMsg, Section};
        let (dir, hosts) = hosts_home("home-empty");
        let mut app = app_with("$ ");
        app.hosts = hosts;
        app.size = iced::Size::new(BOARD.0, BOARD.1);
        let _ = app.update(Message::Home(HomeMsg::Open));
        assert!(found_at(
            &app,
            terminal::servers::text::EMPTY_TITLE.get(),
            BOARD
        ));
        assert!(found_at(&app, terminal::hosts::text::IMPORT.get(), BOARD));
        capture_at(&app, "terminal-servers-empty", BOARD);
        let _ = app.update(Message::Home(HomeMsg::New));
        assert!(app.hosts.editor.is_some());
        let _ = app.update(Message::Hosts(terminal::hosts::HostMsg::CloseEditor));
        // A connection is in the history, shared with Evidence.
        app.hosts
            .store
            .upsert(saved("vps", "VPS de production", None), None, &[])
            .unwrap();
        let now = remote_hosts::store::now();
        app.hosts.store.record("vps", "evidence", true, now - 30);
        app.hosts.store.record("vps", "inquiry", false, now);
        let _ = app.update(Message::Home(HomeMsg::Section(Section::History)));
        assert!(found_at(&app, "Inquiry · à l'instant", BOARD));
        assert!(found_at(&app, "Échec", BOARD));
        capture_at(&app, "terminal-servers-history", BOARD);
        // The menu beside « + ».
        let _ = app.update(Message::Home(HomeMsg::Hide));
        let _ = app.update(Message::Home(HomeMsg::TabBarPointer(300.0)));
        let _ = app.update(Message::Home(HomeMsg::NewTabMenu));
        assert_eq!(app.home.menu, Some(300.0));
        assert!(found_at(
            &app,
            terminal::servers::text::NEW_TAB.get(),
            BOARD
        ));
        assert!(found_at(&app, "VPS de production", BOARD));
        capture_at(&app, "terminal-new-tab-menu", BOARD);
        // Closing the last terminal's tab keeps the window on the home.
        let _ = app.update(Message::Home(HomeMsg::CloseNewTabMenu));
        let _ = app.update(Message::CloseTab(0));
        assert!(app.tabs.is_empty() && app.home.shown);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lot T-18: « Clés et identités » lists the identities and the keys of `~/.ssh` with
    /// their fingerprints, a key installed on a host chosen under it; « Hôtes connus » lists
    /// `known_hosts`, a key forgotten after a question; an identity is made in its form and
    /// chosen in a host's. No secret is typed: the session's keyring is left alone.
    #[test]
    fn the_keys_identities_and_known_hosts_of_the_servers_home() {
        let _turn = theme_turn();
        color::set_active(Theme::Dark);
        use terminal::keys::{IdMsg, KeysMsg};
        use terminal::servers::{HomeMsg, Section};
        const BLOB: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        let keys = |m: KeysMsg| Message::Home(HomeMsg::Keys(m));
        let mut app = app_with("$ ");
        let (dir, hosts) = home_hosts("keys");
        app.hosts = hosts;
        app.size = iced::Size::new(BOARD.0, BOARD.1);
        let ssh = dir.join(".ssh");
        std::fs::create_dir_all(&ssh).unwrap();
        std::fs::write(ssh.join("id_ed25519_travail"), "private").unwrap();
        std::fs::write(
            ssh.join("id_ed25519_travail.pub"),
            format!("ssh-ed25519 {BLOB} lea@portable\n"),
        )
        .unwrap();
        std::fs::write(
            ssh.join("known_hosts"),
            format!("nas.example.org,192.0.2.4 ssh-ed25519 {BLOB}\n|1|abc=|def= ssh-rsa {BLOB}\n"),
        )
        .unwrap();
        let _ = app.update(Message::Home(HomeMsg::Open));
        let _ = app.update(Message::Home(HomeMsg::Section(Section::Keys)));
        // What the scan finds, given as the task would.
        let found = remote_hosts::inventory::keys(&ssh);
        let known = remote_hosts::inventory::read_known_hosts(&ssh.join("known_hosts"))
            .map_err(|e| e.to_string());
        let _ = app.update(keys(KeysMsg::Scanned(found, known)));
        // An identity made in its form, its key one of `~/.ssh`.
        let _ = app.update(keys(KeysMsg::Identity(IdMsg::Edit(None))));
        let _ = app.update(keys(KeysMsg::Identity(IdMsg::Name(
            "Léa, clé du travail".into(),
        ))));
        let _ = app.update(keys(KeysMsg::Identity(IdMsg::User("lea".into()))));
        let choice = terminal::keys::KeyChoice {
            path: Some(ssh.join("id_ed25519_travail")),
            label: "id_ed25519_travail".into(),
        };
        let _ = app.update(keys(KeysMsg::Identity(IdMsg::Key(choice))));
        assert!(found_at(&app, terminal::keys::text::GENERATE.get(), BOARD));
        capture_at(&app, "terminal-identity", BOARD);
        let _ = app.update(keys(KeysMsg::Identity(IdMsg::Save)));
        assert!(app.home.keys.editor.is_none());
        let identity = app
            .hosts
            .store
            .identity("lea-cle-du-travail")
            .unwrap()
            .clone();
        assert_eq!(identity.user.as_deref(), Some("lea"));
        // A host takes it in its form; its passphrase is then the identity's.
        let _ = app.update(Message::Home(HomeMsg::Edit("vps".into())));
        assert!(found_at(&app, terminal::keys::text::IDENTITY.get(), BOARD));
        let _ = app.update(Message::Hosts(terminal::hosts::HostMsg::Identity(Some(
            identity.id.clone(),
        ))));
        let _ = app.update(Message::Hosts(terminal::hosts::HostMsg::Save));
        let vps = app.hosts.store.get("vps").unwrap().clone();
        assert_eq!(vps.identity.as_deref(), Some("lea-cle-du-travail"));
        assert_eq!(
            terminal::remote::secret_alias(&app.hosts.store, &vps),
            "@lea-cle-du-travail"
        );
        for words in [
            "Léa, clé du travail",
            "1 hôte",
            "id_ed25519_travail",
            "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU",
            "lea@portable",
            // Its key named as the page names the folder, not by the test's own path.
            "lea · ~/.ssh/id_ed25519_travail",
        ] {
            assert!(found_at(&app, words, BOARD), "{words}");
        }
        let _ = app.update(keys(KeysMsg::InstallOn(Some(0))));
        assert!(found_at(&app, "VPS de production", BOARD));
        capture_at(&app, "terminal-servers-keys", BOARD);
        let _ = app.update(keys(KeysMsg::Install(0, "vps".into())));
        assert_eq!(app.home.keys.installing, None);
        // The known hosts; the hashed one said so; a key forgotten after a question.
        let _ = app.update(Message::Home(HomeMsg::Show));
        let _ = app.update(Message::Home(HomeMsg::Section(Section::Known)));
        assert!(found_at(&app, "nas.example.org, 192.0.2.4", BOARD));
        assert!(found_at(&app, terminal::keys::text::HASHED.get(), BOARD));
        let _ = app.update(keys(KeysMsg::Forget(Some(0))));
        assert!(found_at(
            &app,
            "Oublier la clé de nas.example.org, 192.0.2.4\u{a0}?",
            BOARD
        ));
        capture_at(&app, "terminal-servers-known", BOARD);
        let _ = app.update(keys(KeysMsg::Forget(None)));
        assert_eq!(app.home.keys.forgetting, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lot T-19: a host's port forwards set in its form, listed by host in « Redirections »,
    /// each opened alone; its group typed; the rules marked « Au démarrage » and its startup
    /// command go with its connection; its tab carries its square.
    #[test]
    fn the_port_forwards_of_the_hosts_their_page_and_the_connected_tab() {
        use remote_hosts::{Forward, ForwardKind};
        use terminal::forwards::RowEdit;
        use terminal::hosts::{Field, HostMsg};
        use terminal::servers::{HomeMsg, Section};
        let _turn = theme_turn();
        color::set_active(Theme::Dark);
        let mut app = app_with("$ ");
        let (dir, mut hosts) = home_hosts("forwards");
        let vps = hosts
            .store
            .hosts
            .iter_mut()
            .find(|h| h.alias == "vps")
            .unwrap();
        vps.forwards = vec![
            Forward {
                kind: ForwardKind::Local,
                name: "Postgres".into(),
                bind: None,
                port: 5432,
                to: Some("localhost:5432".into()),
                auto: true,
            },
            Forward {
                kind: ForwardKind::Dynamic,
                name: "Proxy".into(),
                bind: None,
                port: 1080,
                to: None,
                auto: false,
            },
        ];
        vps.startup = Some("tmux new -A -s main".into());
        app.hosts = hosts;
        app.size = iced::Size::new(BOARD.0, BOARD.1);
        // Its connection: the automatic rule and the startup command.
        let launch = terminal::remote::launch(app.hosts.store.get("vps").unwrap(), true, None);
        assert_eq!(
            launch.command,
            [
                "ssh",
                "-o",
                "StrictHostKeyChecking=yes",
                "-L",
                "5432:localhost:5432",
                "-t",
                "--",
                "vps",
                "tmux new -A -s main; exec \"${SHELL:-/bin/sh}\" -l"
            ]
        );
        let _ = app.update(Message::Home(HomeMsg::Open));
        let _ = app.update(Message::Home(HomeMsg::Section(Section::Forwards)));
        for words in [
            "Postgres",
            "5432 → localhost:5432",
            "SOCKS 1080",
            terminal::forwards::text::OPEN.get(),
            terminal::forwards::text::AUTO.get(),
        ] {
            assert!(found_at(&app, words, BOARD), "{words}");
        }
        capture_at(&app, "terminal-servers-forwards", BOARD);
        // The form: a rule added, its group changed; a rule ssh could not read refused.
        let _ = app.update(Message::Home(HomeMsg::Edit("vps".into())));
        let editor = app.hosts.editor.as_ref().unwrap();
        assert_eq!(editor.group, "Travail/Production");
        assert_eq!(editor.forwards.len(), 2);
        let _ = app.update(Message::Hosts(HostMsg::AddForward));
        let _ = app.update(Message::Hosts(HostMsg::Forward(
            2,
            RowEdit::Port("8080".into()),
        )));
        let _ = app.update(Message::Hosts(HostMsg::Forward(
            2,
            RowEdit::To("intranet".into()),
        )));
        // A tall window, to see the whole form.
        app.size = iced::Size::new(BOARD.0, 1500.0);
        capture_at(&app, "terminal-host-form-forwards", (BOARD.0, 1500.0));
        app.size = iced::Size::new(BOARD.0, BOARD.1);
        let _ = app.update(Message::Hosts(HostMsg::Save));
        assert!(app.hosts.editor.as_ref().unwrap().error.is_some());
        let _ = app.update(Message::Hosts(HostMsg::Forward(
            2,
            RowEdit::To("intranet:80".into()),
        )));
        let _ = app.update(Message::Hosts(HostMsg::Forward(1, RowEdit::Remove)));
        let _ = app.update(Message::Hosts(HostMsg::Field(
            Field::Group,
            " Travail / Recette ".into(),
        )));
        let _ = app.update(Message::Hosts(HostMsg::Save));
        assert!(app.hosts.editor.is_none());
        let vps = app.hosts.store.get("vps").unwrap();
        assert_eq!(vps.group.as_deref(), Some("Travail/Recette"));
        assert_eq!(vps.forwards.len(), 2);
        assert_eq!(vps.forwards[1].args(), ["-L", "8080:intranet:80"]);
        // A tab connected to it carries its square.
        let _ = app.update(Message::Home(HomeMsg::Hide));
        let mut pane = fed(2, "lea@vps:~$ ");
        pane.inside = Some(terminal::pane::Inside::Remote(terminal::remote::Remote {
            alias: "vps".into(),
            name: "VPS de production".into(),
            color: Some(remote_hosts::Color::Salmon),
            env: Vec::new(),
        }));
        app.add_tab(pane);
        assert!(found_at(&app, "De", BOARD));
        capture_at(&app, "terminal-host-tab", BOARD);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lot T-25: `sherlockos-terminal --host vps --cwd /etc/nginx` (Evidence's « Ouvrir un
    /// terminal ici ») connects the saved host as « Serveurs » does, its key checked first,
    /// with no tab of this machine opened before; the folder waits for that host's tab.
    #[test]
    fn a_host_asked_on_the_command_line_is_connected_as_from_the_servers() {
        let (dir, hosts) = home_hosts("start");
        let mut app = App::new(Launch::default(), None);
        app.hosts = hosts;
        app.hosts.start = Some(terminal::args::HostStart {
            alias: "vps".into(),
            port: None,
            folder: Some("/etc/nginx".into()),
        });
        let (sender, _receiver) = mpsc::unbounded();
        let _ = app.update(Message::Ready(sender));
        assert!(app.tabs.is_empty(), "no tab of this machine first");
        assert!(app.hosts.start.is_none());
        assert_eq!(
            app.hosts.folder,
            Some(("vps".to_owned(), "/etc/nginx".to_owned()))
        );
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("VPS de production")),
            "{:?}",
            app.notice
        );
        // Without a host asked, the first tab is this machine's, as before.
        let mut local = App::new(Launch::default(), None);
        let (sender, _receiver) = mpsc::unbounded();
        let _ = local.update(Message::Ready(sender));
        assert_eq!(local.tabs.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lot T-22: Ctrl + Shift + O shows the files of the tab's host beside its terminal: its
    /// folder read over the tab's connection, entered and left with the keyboard; a local
    /// tab says where the files come from; an error says what to do.
    #[test]
    fn the_files_of_a_tab_s_host_beside_its_terminal() {
        use remote_hosts::sftp::{Entry, Error, Listing};
        use terminal::files_panel::{FilesMsg, text};
        use terminal::input::Action;
        let _turn = theme_turn();
        let files = |m: FilesMsg| Message::Files(m);
        let entry = |name: &str, folder: bool, size: u64| Entry {
            name: name.into(),
            folder,
            link: false,
            size,
            mode: String::new(),
        };
        let listing = |path: &str| Listing {
            path: path.into(),
            entries: vec![
                entry("conf.d", true, 4096),
                entry("sites-enabled", true, 4096),
                entry("nginx.conf", false, 2_656),
                entry("acces.log", false, 48_211_330),
                entry(".htpasswd", false, 44),
            ],
        };
        let mut app = app_with("$ ");
        let (dir, hosts) = home_hosts("files");
        app.hosts = hosts;
        app.size = iced::Size::new(BOARD.0, BOARD.1);
        // A tab of this machine: the panel says where a server's files come from.
        let _ = app.update(Message::Action(Action::Files));
        assert!(app.files.shown && app.files.alias.is_none());
        assert!(found_at(&app, text::LOCAL.get(), BOARD));
        let mut pane = fed(2, "lea@vps:/etc/nginx$ ");
        pane.inside = Some(terminal::pane::Inside::Remote(terminal::remote::Remote {
            alias: "vps".into(),
            name: "VPS de production".into(),
            color: Some(remote_hosts::Color::Salmon),
            env: Vec::new(),
        }));
        app.add_tab(pane);
        // The panel follows the tab: the host's files are asked for.
        let _ = app.update(Message::Nothing);
        assert_eq!(app.files.alias.as_deref(), Some("vps"));
        assert!(app.files.loading);
        let _ = app.update(files(FilesMsg::Listed(
            "vps".into(),
            Ok(listing("/etc/nginx")),
        )));
        // Another host's late answer is not shown.
        let _ = app.update(files(FilesMsg::Listed(
            "nas".into(),
            Ok(Listing::default()),
        )));
        assert_eq!(app.files.path.as_deref(), Some("/etc/nginx"));
        for words in [
            "VPS de production",
            "/etc/nginx",
            "nginx.conf",
            "48,2\u{a0}Mo",
            // The same folder in Evidence, in sight (lot T-24).
            "Ouvrir dans Evidence",
        ] {
            assert!(found_at(&app, words, BOARD), "{words}");
        }
        let _ = app.update(files(FilesMsg::Move(1)));
        assert_eq!(app.files.chosen, Some(1));
        for theme in [Theme::Dark, Theme::Light] {
            color::set_active(theme);
            let name = match theme {
                Theme::Dark => "terminal-files-dark",
                Theme::Light => "terminal-files-light",
            };
            capture_at(&app, name, BOARD);
        }
        color::set_active(Theme::Dark);
        // Enter on a folder reads it; Escape gives the keyboard back to the terminal.
        let _ = app.update(files(FilesMsg::OpenChosen));
        assert!(app.files.loading);
        let _ = app.update(files(FilesMsg::Release));
        assert!(!app.files.keys && app.files.shown);
        // The tab not connected yet: what to do, and « Réessayer ».
        let _ = app.update(files(FilesMsg::Listed("vps".into(), Err(Error::Login))));
        assert!(found_at(&app, text::RETRY.get(), BOARD));
        // An empty folder says so.
        let _ = app.update(files(FilesMsg::Listed(
            "vps".into(),
            Ok(Listing {
                path: "/srv/vide".into(),
                entries: Vec::new(),
            }),
        )));
        assert!(found_at(&app, text::EMPTY.get(), BOARD));
        // Ctrl + Shift + O with the keyboard in the terminal gives it to the panel; again, hides.
        let _ = app.update(Message::Action(Action::Files));
        assert!(app.files.shown && app.files.keys);
        let _ = app.update(Message::Action(Action::Files));
        assert!(!app.files.shown);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lot T-20: « Extraits » lists the snippets and makes one in its form; Ctrl + Shift + I
    /// offers them in a tab connected to a host, those used there first; the one chosen waits
    /// on the line and remembers the host.
    #[test]
    fn the_snippets_page_their_form_and_the_palette() {
        use terminal::app::{Entry, PaletteMode};
        use terminal::servers::{HomeMsg, Section};
        use terminal::snippets::SnippetMsg;
        let _turn = theme_turn();
        color::set_active(Theme::Dark);
        let snippet = |m: SnippetMsg| Message::Home(HomeMsg::Snippet(m));
        let mut app = app_with("$ ");
        let (dir, mut hosts) = home_hosts("snippets");
        hosts.store.upsert_snippet(
            remote_hosts::Snippet {
                name: "Journaux du service".into(),
                command: "journalctl -u nginx -f".into(),
                tags: vec!["web".into()],
                hosts: vec!["vps".into()],
            },
            None,
        );
        app.hosts = hosts;
        app.size = iced::Size::new(BOARD.0, BOARD.1);
        let _ = app.update(Message::Home(HomeMsg::Open));
        let _ = app.update(Message::Home(HomeMsg::Section(Section::Snippets)));
        let _ = app.update(snippet(SnippetMsg::Edit(None)));
        let _ = app.update(snippet(SnippetMsg::Name("Place sur les disques".into())));
        let _ = app.update(snippet(SnippetMsg::Command("df -h | sort -k5 -r".into())));
        let _ = app.update(snippet(SnippetMsg::Tags("disque, maintenance".into())));
        capture_at(&app, "terminal-snippet-form", BOARD);
        let _ = app.update(snippet(SnippetMsg::Save));
        assert!(app.home.snippet.is_none());
        assert_eq!(app.hosts.store.snippets.len(), 2);
        for words in [
            "Place sur les disques",
            "df -h | sort -k5 -r",
            "maintenance",
            "journalctl -u nginx -f",
        ] {
            assert!(found_at(&app, words, BOARD), "{words}");
        }
        capture_at(&app, "terminal-servers-snippets", BOARD);
        // In a tab connected to the VPS, the snippet used there comes first.
        let _ = app.update(Message::Home(HomeMsg::Hide));
        let mut pane = fed(2, "lea@vps:~$ ");
        pane.inside = Some(terminal::pane::Inside::Remote(terminal::remote::Remote {
            alias: "vps".into(),
            name: "VPS de production".into(),
            color: None,
            env: Vec::new(),
        }));
        app.add_tab(pane);
        let _ = app.update(Message::Action(Action::Snippets));
        assert_eq!(app.palette.as_ref().unwrap().mode, PaletteMode::Snippets);
        let names: Vec<String> = app.palette_entries().iter().map(Entry::label).collect();
        assert_eq!(names, ["Journaux du service", "Place sur les disques"]);
        capture_at(&app, "terminal-snippets-palette", BOARD);
        let _ = app.update(Message::PaletteInput("disque".into()));
        let _ = app.update(Message::PaletteSubmit);
        assert!(app.palette.is_none());
        let disks = app
            .hosts
            .store
            .snippets
            .iter()
            .find(|s| s.name == "Place sur les disques")
            .unwrap();
        assert_eq!(disks.hosts, ["vps"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The form adds a host: written in the file and for OpenSSH, `~/.ssh/config` including
    /// it once; a second host of the same name gets its own alias.
    #[test]
    fn the_form_saves_a_host_for_inquiry_and_openssh() {
        use terminal::hosts::{Field, HostMsg};
        let mut app = app_with("$ ");
        let (dir, hosts) = hosts_home("form");
        app.hosts = hosts;
        std::fs::create_dir_all(dir.join(".ssh")).unwrap();
        std::fs::write(
            dir.join(".ssh/config"),
            "Host perso\n    HostName 203.0.113.7\n",
        )
        .unwrap();
        let _ = app.update(Message::Hosts(HostMsg::Edit(None)));
        for (field, value) in [
            (Field::Name, "Serveur de la maison"),
            (Field::Hostname, "nas.local"),
            (Field::User, "lea"),
            (Field::Port, "2222"),
            (Field::Tags, "maison"),
        ] {
            let _ = app.update(Message::Hosts(HostMsg::Field(field, value.into())));
        }
        let _ = app.update(Message::Hosts(HostMsg::Color(Some(
            remote_hosts::Color::Blue,
        ))));
        let _ = app.update(Message::Hosts(HostMsg::Auth(remote_hosts::Auth::Password)));
        assert!(found(&app, "Mot de passe"));
        capture(&app, "terminal-host-editor");
        let _ = app.update(Message::Hosts(HostMsg::Save));
        assert!(app.hosts.editor.is_none());
        let host = app.hosts.store.get("serveur-de-la-maison").unwrap().clone();
        assert_eq!(host.port, Some(2222));
        assert_eq!(host.color, Some(remote_hosts::Color::Blue));
        let file =
            std::fs::read_to_string(dir.join("config/sherlockos/remote-hosts.json")).unwrap();
        assert!(file.contains("\"hostname\": \"nas.local\""), "{file}");
        let managed = std::fs::read_to_string(dir.join(".ssh/sherlockos-hosts")).unwrap();
        assert!(
            managed.contains("Host serveur-de-la-maison\n    HostName nas.local\n    Port 2222\n")
        );
        let config = std::fs::read_to_string(dir.join(".ssh/config")).unwrap();
        assert!(
            config.ends_with("Host perso\n    HostName 203.0.113.7\n"),
            "{config}"
        );
        assert_eq!(config.matches("Include sherlockos-hosts").count(), 1);
        // A wrong value is said, not saved; the same name gets another alias.
        let _ = app.update(Message::Hosts(HostMsg::Edit(None)));
        let _ = app.update(Message::Hosts(HostMsg::Field(
            Field::Name,
            "Serveur de la maison".into(),
        )));
        let _ = app.update(Message::Hosts(HostMsg::Field(
            Field::Hostname,
            "a b".into(),
        )));
        let _ = app.update(Message::Hosts(HostMsg::Save));
        assert!(app.hosts.editor.as_ref().is_some_and(|e| e.error.is_some()));
        let _ = app.update(Message::Hosts(HostMsg::Field(
            Field::Hostname,
            "nas2.local".into(),
        )));
        let _ = app.update(Message::Hosts(HostMsg::Save));
        assert!(app.hosts.store.get("serveur-de-la-maison-2").is_some());
        // Importing gives the host written by hand.
        let _ = app.update(Message::Hosts(HostMsg::Import));
        assert!(app.hosts.store.get("perso").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A changed key is said loudly, with its fingerprint, before anything is sent.
    #[test]
    fn a_changed_host_key_is_shown_before_connecting() {
        use terminal::hosts::{HostMsg, KeyPrompt};
        let mut app = app_with("$ ");
        let (dir, mut hosts) = hosts_home("key");
        let host = saved("nas", "Serveur de la maison", None);
        hosts.store.upsert(host.clone(), None, &[]).unwrap();
        app.hosts = hosts;
        let key = remote_hosts::known_hosts::Key {
            kind: "ssh-ed25519".into(),
            blob: "AAAA".into(),
            fingerprint: "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s".into(),
        };
        let verdict = remote_hosts::known_hosts::Verdict::Changed(vec![key.clone()]);
        let _ = app.update(Message::Hosts(HostMsg::Checked(
            "nas".into(),
            verdict,
            false,
        )));
        assert_eq!(
            app.hosts.prompt,
            Some(KeyPrompt {
                host,
                keys: vec![key],
                changed: true,
                secret: false
            })
        );
        assert!(found(
            &app,
            "Attention\u{a0}: la clé de lea@nas.example.org a changé"
        ));
        assert!(found(&app, "Remplacer la clé et se connecter"));
        capture(&app, "terminal-host-changed");
        let _ = app.update(Message::Hosts(HostMsg::CancelPrompt));
        assert!(app.hosts.prompt.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tab connected to a host is named after it, its dot and line in its color.
    #[test]
    fn a_hosts_tab_is_named_and_colored_after_it() {
        let mut app = app_with("$ ");
        let host = saved(
            "nas",
            "Serveur de la maison",
            Some(remote_hosts::Color::Amber),
        );
        let launch = terminal::remote::launch(&host, true, None);
        let mut pane = fed(2, "lea@nas:~$ ");
        pane.inside = launch.inside;
        app.add_tab(pane);
        assert_eq!(app.pane_name(&app.panes[&2]), "Serveur de la maison");
        assert!(found(&app, "Serveur de la maison"));
        capture(&app, "terminal-host-tab");
    }
}
