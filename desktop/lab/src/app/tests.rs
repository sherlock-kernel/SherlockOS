//! The Lab against a fake Docker: a Unix socket of the test that answers the Engine API's
//! requests as Docker does, never the machine's. Docker missing, stopped and closed to the user
//! are said apart, each with what to do; the containers are listed, acted on and their logs
//! read (lot L-11). Captures: `lab-<state>-<theme>-<size>` in
//! `target/tmp`.

use std::borrow::Cow;
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use docker_engine::{Action, Engine, Failure, Paths, State};
use iced::{Pixels, Settings};
use iced_test::simulator::Simulator;
use sandbox_engine::{Isolation, Readiness, Step};
use sherlock_ui::color::{self, Theme};
use sherlock_ui::{theme, typography};

use super::*;

/// A folder of its own for the test `name`, empty: one per call, as tests run side by side.
fn folder(name: &str) -> PathBuf {
    static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lab-{}-{name}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Docker's paths in `dir`: its daemon's program there when `installed`, no `systemctl`.
fn paths(dir: &Path, installed: bool) -> Paths {
    let dockerd = dir.join("dockerd");
    if installed {
        std::fs::write(&dockerd, "").unwrap();
    }
    Paths {
        socket: dir.join("docker.sock"),
        dockerd,
        systemctl: dir.join("no-systemctl").into_os_string(),
    }
}

/// A container id of the fake: its four letters, then zeros up to Docker's 64 digits.
pub fn id(start: &str) -> String {
    format!("{start:0<64}")
}

/// The containers the fake lists.
pub fn listed() -> String {
    format!(
        r#"[{{"Id":"{}","Names":["/shop-db-1"],"Image":"postgres:16","State":"exited",
            "Labels":{{"com.docker.compose.project":"shop"}}}},
           {{"Id":"{}","Names":["/front-next"],"Image":"node:22-alpine","State":"running",
            "Labels":{{"com.docker.compose.project":"shop"}},
            "Ports":[{{"IP":"0.0.0.0","PrivatePort":3000,"PublicPort":3000,"Type":"tcp"}},
                     {{"IP":"::","PrivatePort":3000,"PublicPort":3000,"Type":"tcp"}},
                     {{"PrivatePort":9229,"Type":"tcp"}}]}}]"#,
        id("5a1e"),
        id("f00d")
    )
}

/// A fake Docker on `socket`: each request answered from `answers` (its path under the API, its
/// status and body; 404 otherwise), its line logged in `log`.
pub fn fake_docker(
    socket: &Path,
    answers: Vec<(String, u16, String)>,
    log: Arc<Mutex<Vec<String>>>,
) {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let mut reader = BufReader::new(&stream);
            let mut request = String::new();
            let _ = reader.read_line(&mut request);
            let (mut header, mut length) = (String::new(), 0);
            while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                if let Some(n) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap_or(0);
                }
                header.clear();
            }
            // A body, when sent, is logged after the request's line.
            let mut body = vec![0; length];
            let _ = std::io::Read::read_exact(&mut reader, &mut body);
            let mut line = request.trim().to_owned();
            if length > 0 {
                line = format!("{line} {}", String::from_utf8_lossy(&body));
            }
            log.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line.clone());
            let path = line.split(' ').nth(1).unwrap_or("");
            let path = path.strip_prefix(docker_engine::API).unwrap_or(path);
            let (status, body) = answers
                .iter()
                .find(|(p, ..)| p == path)
                .map_or((404, r#"{"message":"no such path"}"#), |(_, s, b)| {
                    (*s, b.as_str())
                });
            let answer = match status {
                204 | 304 => format!("HTTP/1.1 {status} No Content\r\n\r\n"),
                // Docker answers its lists in chunks.
                _ => format!(
                    "HTTP/1.1 {status} OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n0\r\n\r\n",
                    body.len()
                ),
            };
            let _ = (&stream).write_all(answer.as_bytes());
        }
    });
}

/// The answers of a Docker that runs with two containers.
pub fn running() -> Vec<(String, u16, String)> {
    vec![
        ("/version".into(), 200, r#"{"Version":"29.1.0"}"#.into()),
        ("/containers/json?all=1".into(), 200, listed()),
    ]
}

/// The Lab in a test: made-up account, the Docker of `paths`.
fn lab(paths: Paths) -> App {
    let (mut app, _) = App::new(paths);
    app.user = "alex".into();
    app
}

fn settings() -> Settings {
    Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    }
}

/// The window as it is once the page shown is in place: a page that just took another's
/// place is drawn where it stays, not on its way in (lot UX-11).
fn view_in_place(app: &App) -> iced::Element<'_, Message> {
    sherlock_ui::motion::set_thread_still(Some(true));
    let view = app.view();
    sherlock_ui::motion::set_thread_still(None);
    view
}

fn simulator(app: &App) -> Simulator<'_, Message> {
    Simulator::with_size(settings(), sherlock_ui::lab::WINDOW, view_in_place(app))
}

fn shows(app: &App, text: &str) -> bool {
    simulator(app).find(text).is_ok()
}

/// Writes the window's capture to `target/tmp/lab-<name>-tiny-skia.png`.
fn capture(app: &App, name: &str, size: (f32, f32)) {
    let mut ui = Simulator::with_size(settings(), size, view_in_place(app));
    let snapshot = ui.snapshot(&theme::window_theme()).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    std::fs::create_dir_all(&dir).unwrap();
    let written = dir.join(format!("lab-{name}-tiny-skia.png"));
    let _ = std::fs::remove_file(&written);
    assert!(
        snapshot
            .matches_image(dir.join(format!("lab-{name}.png")))
            .unwrap()
    );
}

#[test]
fn docker_missing_stopped_and_closed_are_said_apart() {
    let dir = folder("states");
    let absent = paths(&dir.join("x"), false);
    assert_eq!(docker_engine::read(&absent), Engine::Absent);
    let stopped = {
        std::fs::create_dir_all(dir.join("installed")).unwrap();
        paths(&dir.join("installed"), true)
    };
    assert_eq!(docker_engine::read(&stopped), Engine::Stopped);

    let mut app = lab(absent);
    assert!(
        shows(&app, "Lecture de Docker…"),
        "nothing said before Docker answers"
    );
    let _ = app.update(Message::Read(Box::new(Engine::Absent)));
    assert!(shows(&app, "Docker n'est pas installé"));
    assert!(shows(&app, "Pas installé"), "the engine's card says it too");
    assert!(simulator(&app).find("Démarrer Docker").is_err());

    let _ = app.update(Message::Read(Box::new(Engine::Denied)));
    assert!(shows(&app, "Ton compte n'a pas accès à Docker"));
    assert!(
        shows(
            &app,
            "Il n'est pas dans le groupe docker. Un administrateur peut l'y ajouter avec \
             «\u{a0}sudo gpasswd -a alex docker\u{a0}»\u{a0}; déconnecte-toi ensuite, puis reconnecte-toi."
        ),
        "what to do names the account"
    );

    let _ = app.update(Message::Read(Box::new(Engine::Stopped)));
    assert!(shows(&app, "Docker est arrêté"));
    let mut ui = simulator(&app);
    ui.click("Démarrer Docker").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(messages[..], [Message::StartDocker]));
    let _ = app.update(Message::StartDocker);
    assert!(app.starting);
    assert!(shows(&app, "Démarrage…"), "the button waits for systemd");
    let _ = app.update(Message::StartDocker);
    assert!(app.starting, "asked once");
    let _ = app.update(Message::DockerStarted(false));
    assert!(!app.starting && app.start_refused);
    assert!(shows(
        &app,
        "Docker n'a pas démarré. Réessaie dans un instant."
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_running_docker_is_read_through_its_socket_and_counted_in_the_sections() {
    let dir = folder("running");
    let paths = paths(&dir, true);
    let log = Arc::new(Mutex::new(Vec::new()));
    fake_docker(&paths.socket, running(), log.clone());
    let engine = docker_engine::read(&paths);
    let Engine::Running {
        version,
        containers,
    } = &engine
    else {
        panic!("{engine:?}");
    };
    assert_eq!(version, "29.1.0");
    assert_eq!(containers.len(), 2);
    assert_eq!(containers[0].state, State::Running, "running first");
    assert_eq!(
        *log.lock().unwrap(),
        [
            "GET /v1.41/version HTTP/1.1",
            "GET /v1.41/containers/json?all=1 HTTP/1.1"
        ],
        "only reads: nothing started or stopped by a read"
    );

    let mut app = lab(paths);
    let _ = app.update(Message::Read(Box::new(engine)));
    assert!(shows(&app, "En marche · 29.1.0"), "the engine's card");
    assert!(shows(&app, "2"), "the count beside « Conteneurs »");
    let mut ui = simulator(&app);
    ui.click("Conteneurs").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(messages[..], [Message::Open(Section::Containers)]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_tick_waits_for_the_read_under_way() {
    let dir = folder("tick");
    let (mut app, _) = App::new(paths(&dir, false));
    assert!(app.reading, "read at once");
    let _ = app.update(Message::Tick);
    let _ = app.update(Message::Read(Box::new(Engine::Absent)));
    assert!(!app.reading);
    let _ = app.update(Message::Tick);
    assert!(app.reading, "read again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_window_speaks_english_too() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::English));
    let mut app = lab(Paths::default());
    let _ = app.update(Message::Read(Box::new(Engine::Stopped)));
    assert!(shows(&app, "Containers"));
    assert!(shows(&app, "Docker is stopped"));
    assert!(shows(&app, "Start Docker"));
    sherlock_ui::i18n::set_thread_language(None);
}

/// The captures of each state, in both themes, on a 1920 × 1080 screen and in a small window.
#[test]
fn captures_of_the_lab() {
    sherlock_ui::motion::set_thread_still(Some(true));
    let mut app = lab(Paths::default());
    let states = [
        ("reading", None),
        ("absent", Some(Engine::Absent)),
        ("stopped", Some(Engine::Stopped)),
        ("denied", Some(Engine::Denied)),
    ];
    for which in Theme::ALL {
        color::set_active(which);
        let theme = match which {
            Theme::Dark => "dark",
            Theme::Light => "light",
        };
        for (name, engine) in &states {
            app.engine = engine.clone();
            capture(&app, &format!("{name}-{theme}-1080p"), (1920.0, 1080.0));
            capture(&app, &format!("{name}-{theme}-small"), (760.0, 520.0));
        }
        let (mut list, _) = shown();
        for (name, size) in [("1080p", (1920.0, 1080.0)), ("small", (760.0, 520.0))] {
            capture(&list, &format!("containers-{theme}-{name}"), size);
        }
        // The images on a large screen, the volumes in a small window (lot L-20).
        let (mut kept, dir, _) = on_shelf(Shelf::Images);
        capture(&kept, &format!("images-{theme}-1080p"), (1920.0, 1080.0));
        let _ = kept.update(dock(Dock::Shelf(Shelf::Volumes)));
        let found = docker_engine::resources::read(&kept.paths.socket);
        let _ = kept.update(dock(Dock::Read(found.map(Box::new))));
        capture(&kept, &format!("volumes-{theme}-small"), (760.0, 520.0));
        let _ = std::fs::remove_dir_all(&dir);
        // The form open on the agent and the frozen one's timeline on a large screen; the list
        // alone in a small window.
        let mut sandboxes = with_sandboxes();
        sandboxes.now = 1_765_790_180;
        capture(
            &sandboxes,
            &format!("sandboxes-{theme}-small"),
            (760.0, 520.0),
        );
        // A sandbox whose start failed, and microVMs that do not start here (lots L-41 to
        // L-43): « échec » on its card, the probe's « Isolation réduite » above them all.
        let mut failed = with_sandboxes();
        failed.now = 1_765_790_180;
        failed.sandboxes.readiness = Some(Readiness::Ready(Isolation::Container(
            sandbox_engine::Fallback::KrunFailed,
        )));
        failed.sandboxes.failed = Some((
            "facture-pdf".into(),
            "La machine virtuelle s'est arrêtée en démarrant. Le noyau des microVM (libkrunfw) \
             manque ou ne va pas avec libkrun\u{a0}: mets à jour le système dans Control Room. \
             Elle a écrit\u{a0}: «\u{a0}Error: krun: could not load libkrunfw.so.5\u{a0}»"
                .into(),
        ));
        let _ = failed.update(bac(Bac::More("agent-site".into())));
        for (name, size) in [("1080p", (1920.0, 1080.0)), ("small", (760.0, 520.0))] {
            capture(&failed, &format!("sandboxes-failed-{theme}-{name}"), size);
        }
        let _ = sandboxes.update(bac(Bac::NewFrom("agent")));
        // The presets' images: Python's and the agent's there, Linux's prepared (lot L-21).
        sandboxes.sandboxes.images = Some(vec![
            "docker.io/library/python:3-slim".into(),
            "docker.io/library/node:22".into(),
        ]);
        sandboxes.sandboxes.preparing = Some(("linux", 13 << 20, 30 << 20));
        let _ = sandboxes.update(bac(Bac::Timeline("essai".into())));
        let _ = sandboxes.update(bac(Bac::Snapshots("essai".into(), Ok(two_snapshots()))));
        capture(
            &sandboxes,
            &format!("sandboxes-{theme}-1080p"),
            (1920.0, 1080.0),
        );
        // A sandbox's page (lot L-23): its overview on a large screen, its settings in a small
        // window.
        let mut page = with_sandboxes();
        page.now = 1_765_790_180;
        let _ = page.update(bac(Bac::Open("agent-site".into())));
        capture(
            &page,
            &format!("sandbox-page-{theme}-1080p"),
            (1920.0, 1080.0),
        );
        let _ = page.update(bac(Bac::Tab(Tab::Files)));
        let _ = page.update(bac(Bac::Listed(
            "agent-site".into(),
            "/projet".into(),
            Ok(project_entries()),
        )));
        capture(
            &page,
            &format!("sandbox-files-{theme}-small"),
            (760.0, 520.0),
        );
        let _ = page.update(bac(Bac::Tab(Tab::Settings)));
        capture(
            &page,
            &format!("sandbox-settings-{theme}-small"),
            (760.0, 520.0),
        );
        // The project made and a form on a large screen; the catalog alone in a small window.
        capture(
            &with_made_and_form(),
            &format!("templates-{theme}-1080p"),
            (1920.0, 1080.0),
        );
        let mut catalog = lab(Paths::default());
        catalog.section = Section::Templates;
        capture(
            &catalog,
            &format!("templates-{theme}-small"),
            (760.0, 520.0),
        );
        let tools = with_tools_shown();
        capture(&tools, &format!("tools-{theme}-1080p"), (1920.0, 1080.0));
        capture(&tools, &format!("tools-{theme}-small"), (760.0, 520.0));
        let _ = list.update(Message::Logs(id("f00d")));
        let _ = list.update(Message::LogsRead(id("f00d"), Ok(log_lines())));
        capture(&list, &format!("logs-{theme}-1080p"), (1920.0, 1080.0));
        capture(&list, &format!("logs-{theme}-small"), (760.0, 520.0));
    }
    color::set_active(Theme::Dark);
}

/// What front-next wrote, made up.
fn log_lines() -> Vec<String> {
    (0..40)
        .map(|n| {
            format!(
                "2026-12-09 10:{:02}:00  GET /api/orders/{n} 200 in {}ms",
                n,
                12 + n % 7
            )
        })
        .collect()
}

/// A Docker with three containers: front-next started 3 h 5 min before the read, the other
/// two stopped, with a fourth made by hand without a project. Its socket's log, and the Lab
/// showing what it read.
pub(super) fn shown() -> (App, Arc<Mutex<Vec<String>>>) {
    let dir = folder("shown");
    let paths = paths(&dir, true);
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut answers = running();
    answers.push((
        format!("/containers/{}/json", id("f00d")),
        200,
        r#"{"State":{"StartedAt":"2026-12-09T07:00:00.123Z"}}"#.into(),
    ));
    fake_docker(&paths.socket, answers, log.clone());
    let mut engine = docker_engine::read(&paths);
    if let Engine::Running { containers, .. } = &mut engine {
        docker_engine::started(&paths.socket, containers);
    }
    let mut app = lab(paths);
    let _ = app.update(Message::Read(Box::new(engine)));
    app.now = docker_engine::logs::seconds("2026-12-09T10:05:00Z").unwrap();
    (app, log)
}

#[test]
fn the_containers_are_listed_with_their_state_ports_and_uptime() {
    let (app, log) = shown();
    assert!(
        log.lock().unwrap().contains(&format!(
            "GET /v1.41/containers/{}/json HTTP/1.1",
            id("f00d")
        )),
        "the running one asked when it started; the stopped one not"
    );
    assert_eq!(log.lock().unwrap().len(), 3);
    for line in [
        "front-next",
        "node:22-alpine · shop",
        "En marche depuis 3 h",
        "9229/tcp, 3000→3000/tcp",
        "shop-db-1",
        "postgres:16 · shop",
        "Arrêté",
        "Actualiser",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    let mut ui = simulator(&app);
    ui.click("Démarrer").unwrap();
    ui.click("Arrêter").unwrap();
    ui.click("Redémarrer").unwrap();
    ui.click("Actualiser").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    let (front, db) = (id("f00d"), id("5a1e"));
    assert!(matches!(
        &messages[..],
        [
            Message::Act(a, Action::Start),
            Message::Act(b, Action::Stop),
            Message::Act(c, Action::Restart),
            Message::Refresh,
        ] if *a == db && *b == front && *c == front
    ));
}

#[test]
fn a_container_opens_in_the_terminal_shows_its_details_and_is_removed_once_asked() {
    let (mut app, log) = shown();
    let (front, db) = (id("f00d"), id("5a1e"));
    let dir = folder("container-more");
    // « Terminal », only on a running container: `docker exec` in Inquiry.
    app.terminal = fake_program(&dir, "terminal");
    let mut ui = simulator(&app);
    ui.click("Terminal").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(&messages[..], [Message::ContainerShell(a)] if *a == front));
    let _ = app.update(Message::ContainerShell(db.clone()));
    let _ = app.update(Message::ContainerShell(front.clone()));
    let args = ran(&dir, "terminal");
    assert_eq!(args[1..6], ["-e", "docker", "exec", "-it", front.as_str()]);
    app.terminal = dir.join("none").into_os_string();
    let _ = app.update(Message::ContainerShell(front.clone()));
    assert!(shows(&app, "Le terminal n'a pas pu s'ouvrir."));

    // « Inspecter »: read once, shown under its row, its variables' values never.
    let _ = app.update(Message::Details(front.clone()));
    assert!(shows(&app, "Lecture des détails…"));
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|l| l.contains(&format!("/containers/{front}/json")))
    );
    let inspect = docker_engine::inspect::of_json(
        serde_json::json!({
            "Created": "2026-12-09T06:59:58.5Z",
            "Config": {"Image": "node:22-alpine", "Cmd": ["npm", "run", "dev"],
                       "Env": ["API_TOKEN=abc", "NODE_ENV=development"]},
            "State": {"Running": true},
            "HostConfig": {"RestartPolicy": {"Name": "unless-stopped"}},
            "Mounts": [{"Type": "bind", "Source": "/home/alex/shop", "Destination": "/app", "RW": true}],
            "NetworkSettings": {"Networks": {"shop_default": {}}},
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let _ = app.update(Message::DetailsRead(front.clone(), Ok(inspect)));
    for line in [
        "npm run dev",
        "2026-12-09 06:59:58",
        "Sauf s'il a été arrêté",
        "/home/alex/shop → /app, en écriture",
        "shop_default",
        "API_TOKEN, NODE_ENV (valeurs cachées)",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    assert!(!shows(&app, "abc"));
    for (theme, said) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(theme);
        capture(
            &app,
            &format!("container-details-{said}-small"),
            (760.0, 620.0),
        );
    }
    color::set_active(Theme::Dark);
    assert!(
        matches!(app.back(), Some(Message::Details(a)) if a == front),
        "Échap closes them"
    );
    let _ = app.update(Message::Details(front.clone()));
    assert!(app.details.is_none());

    // « Supprimer » asks first; Docker deletes it, forced, its volumes kept.
    let _ = app.update(Message::Act(db.clone(), Action::Remove));
    assert_eq!(app.busy, None, "not without its confirmation");
    let _ = app.update(Message::AskRemoveContainer(db.clone()));
    assert!(shows(
        &app,
        "Supprimer le conteneur shop-db-1\u{a0}? Ses volumes sont gardés."
    ));
    assert!(matches!(app.back(), Some(Message::CancelRemoveContainer)));
    let _ = app.update(Message::Act(db.clone(), Action::Remove));
    assert_eq!(app.busy.as_deref(), Some(db.as_str()));
    let _ = app.update(Message::Acted(db.clone(), Ok(())));
    assert!(app.remove_ask.is_none() && app.busy.is_none());

    let socket = dir.join("docker.sock");
    let asked = Arc::new(Mutex::new(Vec::new()));
    fake_docker(
        &socket,
        vec![(format!("/containers/{db}?force=true"), 204, String::new())],
        asked.clone(),
    );
    assert_eq!(docker_engine::act(&socket, &db, Action::Remove), Ok(()));
    assert_eq!(
        asked.lock().unwrap()[..],
        [format!("DELETE /v1.41/containers/{db}?force=true HTTP/1.1")]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_action_goes_to_docker_once_and_its_refusal_is_said() {
    let (mut app, _) = shown();
    let (front, db) = (id("f00d"), id("5a1e"));
    let _ = app.update(Message::Act(front.clone(), Action::Start));
    assert_eq!(app.busy, None, "a running container is not started");
    let _ = app.update(Message::Act(db.clone(), Action::Stop));
    assert_eq!(app.busy, None, "a stopped one is not stopped");
    let _ = app.update(Message::Act(front.clone(), Action::Restart));
    assert_eq!(app.busy.as_deref(), Some(front.as_str()));
    assert!(shows(&app, "En cours…"));
    let _ = app.update(Message::Act(db.clone(), Action::Start));
    assert_eq!(app.busy.as_deref(), Some(front.as_str()), "one at a time");
    let _ = app.update(Message::Acted(front.clone(), Ok(())));
    assert_eq!(app.busy, None);
    assert!(app.failed.is_none());
    let _ = app.update(Message::Acted(
        db.clone(),
        Err(Failure::Refused("port is already allocated".into())),
    ));
    // Lot UX-08: what happened in our words, not Docker's line, which « Détails » unfolds.
    assert!(shows(
        &app,
        "Un autre programme utilise déjà un port de ce conteneur. Arrête-le, puis réessaie."
    ));
    assert!(!shows(&app, "port is already allocated"));
    let unfold: Vec<Message> = {
        let mut ui = simulator(&app);
        ui.click("Détails")
            .expect("« Détails » is under the sentence");
        ui.into_messages().collect()
    };
    assert!(
        matches!(unfold[..], [Message::FailureDetails]),
        "{unfold:?}"
    );
    let _ = app.update(Message::FailureDetails);
    assert!(shows(&app, "port is already allocated"));
    assert!(shows(&app, "Masquer les détails"));
    // A refusal the Lab has no sentence for: a plain one, the line still under « Détails ».
    let _ = app.update(Message::Acted(
        db.clone(),
        Err(Failure::Refused("OCI runtime create failed".into())),
    ));
    assert!(shows(&app, "Docker a refusé cette action."));
    assert!(!shows(&app, "OCI runtime create failed"), "folded again");
    let _ = app.update(Message::Acted(db, Err(Failure::Gone)));
    assert!(shows(&app, "Ce conteneur n'existe plus."));

    // What Docker is asked, and how its answers are read.
    let dir = folder("act");
    let socket = dir.join("docker.sock");
    let log = Arc::new(Mutex::new(Vec::new()));
    fake_docker(
        &socket,
        vec![
            (
                format!("/containers/{front}/restart?t=10"),
                204,
                String::new(),
            ),
            (format!("/containers/{front}/stop?t=10"), 304, String::new()),
            (
                format!("/containers/{}/start", id("5a1e")),
                500,
                r#"{"message":"driver failed: port is already allocated\nmore"}"#.into(),
            ),
        ],
        log.clone(),
    );
    assert_eq!(docker_engine::act(&socket, &front, Action::Restart), Ok(()));
    assert_eq!(
        docker_engine::act(&socket, &front, Action::Stop),
        Ok(()),
        "already stopped"
    );
    assert_eq!(
        docker_engine::act(&socket, &id("5a1e"), Action::Start),
        Err(Failure::Refused(
            "driver failed: port is already allocated".into()
        ))
    );
    assert_eq!(
        docker_engine::act(&socket, &id("dead"), Action::Start),
        Err(Failure::Gone)
    );
    assert_eq!(
        docker_engine::act(&socket, "../../x", Action::Start),
        Err(Failure::Gone),
        "never sent"
    );
    assert_eq!(log.lock().unwrap().len(), 4);
    assert_eq!(
        docker_engine::act(&dir.join("none.sock"), &front, Action::Start),
        Err(Failure::Silent)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_logs_are_read_followed_and_closed() {
    let (mut app, _) = shown();
    let front = id("f00d");
    let _ = app.update(Message::Logs(front.clone()));
    let logs = app.logs.clone().unwrap();
    assert!(logs.follow, "a running container's logs are followed");
    assert!(logs.reading);
    assert!(shows(&app, "Journal de front-next"));
    assert!(shows(&app, "Lecture du journal…"));
    let _ = app.update(Message::Tick);
    assert!(app.logs.as_ref().unwrap().reading, "one read at a time");

    // Docker frames each write without a terminal.
    let dir = folder("logs");
    let socket = dir.join("docker.sock");
    let frame = |stream: u8, text: &str| {
        let mut out = vec![stream as char, '\0', '\0', '\0', '\0', '\0', '\0'];
        out.push(char::from(text.len() as u8));
        out.into_iter().collect::<String>() + text
    };
    let body = frame(1, "ready on :3000\n") + &frame(2, "\u{1b}[33mslow query\u{1b}[0m\n");
    fake_docker(
        &socket,
        vec![(
            format!("/containers/{front}/logs?stdout=1&stderr=1&tail=500"),
            200,
            body,
        )],
        Arc::new(Mutex::new(Vec::new())),
    );
    let lines = docker_engine::logs(&socket, &front, sherlock_ui::lab::LOG_TAIL).unwrap();
    assert_eq!(lines, ["ready on :3000", "slow query"]);
    let _ = app.update(Message::LogsRead(front.clone(), Ok(lines)));
    assert!(shows(&app, "ready on :3000\nslow query"));
    let _ = app.update(Message::Tick);
    assert!(app.logs.as_ref().unwrap().reading, "followed: read again");
    let _ = app.update(Message::LogsRead(front.clone(), Ok(Vec::new())));
    assert!(shows(&app, "Ce conteneur n'a encore rien écrit."));

    let mut ui = simulator(&app);
    ui.click("Suivre").unwrap();
    ui.click("Retour").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(
        messages[..],
        [Message::Follow(false), Message::CloseLogs]
    ));
    let _ = app.update(Message::Follow(false));
    let _ = app.update(Message::Tick);
    assert!(
        !app.logs.as_ref().unwrap().reading,
        "not followed: not read again"
    );
    let _ = app.update(Message::LogsRead(id("5a1e"), Ok(vec!["other".into()])));
    assert!(!shows(&app, "other"), "another container's lines are left");
    let _ = app.update(Message::CloseLogs);
    assert!(shows(&app, "shop-db-1"), "the list again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What `/system/df` and `/networks` answer: three images (one used, one untagged), two
/// volumes (one mounted), Docker's bridge and a Compose network.
fn kept() -> Vec<(String, u16, String)> {
    let df = serde_json::json!({
        "LayersSize": 2_000_000_000_u64,
        "Images": [
            { "Id": format!("sha256:{}", id("1a")), "RepoTags": ["python:3.13-slim"],
              "Size": 150_000_000, "Created": 1_765_000_000, "Containers": 2 },
            { "Id": format!("sha256:{}", id("2b")), "RepoTags": ["node:22", "node:lts"],
              "Size": 1_000_000_000, "Created": 1_765_200_000, "Containers": 0 },
            { "Id": format!("sha256:{}", id("3c")), "RepoTags": ["<none>:<none>"],
              "Size": 150_000_000, "Created": 1_764_000_000, "Containers": 0 },
        ],
        "Volumes": [
            { "Name": "shop_db", "Driver": "local",
              "Labels": { "com.docker.compose.project": "shop" },
              "UsageData": { "Size": 42_000_000, "RefCount": 1 } },
            { "Name": "abandoned", "Driver": "local",
              "UsageData": { "Size": 9_000_000, "RefCount": 0 } },
        ],
        "BuildCache": [{ "Size": 300_000_000, "Shared": false }],
    });
    let networks = serde_json::json!([
        { "Id": id("b1"), "Name": "bridge", "Driver": "bridge", "Containers": {} },
        { "Id": id("c2"), "Name": "shop_default", "Driver": "bridge",
          "Containers": { "x": {} } },
        { "Id": id("d3"), "Name": "old_default", "Driver": "bridge", "Containers": {} },
    ]);
    let mut answers = running();
    answers.push(("/system/df".into(), 200, df.to_string()));
    answers.push(("/networks".into(), 200, networks.to_string()));
    answers
}

/// The Lab on the shelf `shelf`, what Docker keeps read from the fake.
fn on_shelf(shelf: Shelf) -> (App, PathBuf, Arc<Mutex<Vec<String>>>) {
    let dir = folder("shelf");
    let paths = paths(&dir, true);
    let log = Arc::new(Mutex::new(Vec::new()));
    fake_docker(&paths.socket, kept(), log.clone());
    let engine = docker_engine::read(&paths);
    let found = docker_engine::resources::read(&paths.socket);
    let mut app = lab(paths);
    let _ = app.update(Message::Read(Box::new(engine)));
    app.now = 1_765_290_000;
    let _ = app.update(Message::Docker(Dock::Shelf(shelf)));
    assert!(shows(&app, "Lecture de ce que Docker garde…"));
    let _ = app.update(Message::Docker(Dock::Read(found.map(Box::new))));
    (app, dir, log)
}

fn dock(message: Dock) -> Message {
    Message::Docker(message)
}

#[test]
fn images_are_a_shelf_removed_pruned_and_pulled() {
    use docker_engine::resources::Removal;
    let (mut app, dir, _) = on_shelf(Shelf::Images);
    for line in [
        "Images 2 Go · volumes 51 Mo · cache de build 300 Mo",
        "node:22, node:lts",
        "1 Go · inutilisée · il y a 1 jour",
        "python:3.13-slim",
        "150 Mo · utilisée par 2 conteneurs · il y a 3 jours",
        "Sans nom (3c0000000000)",
        "Supprimer les images inutilisées",
        "Vider le cache de build",
        "Télécharger une image",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    // « Supprimer » of a used image is not asked; of an unused one, it asks first.
    let python = Removal::Image(format!("sha256:{}", id("1a")));
    let _ = app.update(dock(Dock::Ask(python)));
    assert_eq!(app.docker.confirm, None, "used by two containers");
    let node = Removal::Image(format!("sha256:{}", id("2b")));
    let _ = app.update(dock(Dock::Ask(node.clone())));
    assert!(shows(&app, "Supprimer node:22, node:lts\u{a0}?"));
    let _ = app.update(dock(Dock::Cancel));
    assert!(!shows(&app, "Supprimer node:22, node:lts\u{a0}?"));
    let _ = app.update(dock(Dock::Ask(node.clone())));
    let _ = app.update(dock(Dock::Confirm));
    assert_eq!(app.docker.removing, Some(node.clone()));
    let _ = app.update(dock(Dock::Ask(Removal::Cache)));
    assert_eq!(app.docker.confirm, None, "one removal at a time");
    let _ = app.update(dock(Dock::Removed(node, Ok(0))));
    assert!(shows(&app, "Supprimé."));

    // A prune says what it asks and what it freed; Docker's refusal is said.
    let _ = app.update(dock(Dock::Ask(Removal::UnusedImages)));
    assert!(shows(
        &app,
        "Supprimer toutes les images qu'aucun conteneur n'utilise\u{a0}? Il faudra les télécharger de nouveau."
    ));
    let _ = app.update(dock(Dock::Confirm));
    let _ = app.update(dock(Dock::Removed(
        Removal::UnusedImages,
        Ok(2_000_000_000),
    )));
    assert!(shows(&app, "2 Go libérés."));
    let _ = app.update(dock(Dock::Ask(Removal::Cache)));
    let _ = app.update(dock(Dock::Confirm));
    let _ = app.update(dock(Dock::Removed(
        Removal::Cache,
        Err(Failure::Refused("builder busy".into())),
    )));
    // Lot UX-08: a plain sentence, Docker's own words under « Détails ».
    assert!(shows(&app, "Docker a refusé cette action."));
    assert!(!shows(&app, "builder busy"));
    let _ = app.update(Message::FailureDetails);
    assert!(shows(&app, "builder busy"));
    let _ = app.update(Message::FailureDetails);

    // A pull: a name Docker could not take is said at once; one that it can, pulled.
    let _ = app.update(dock(Dock::PullName("Python 3".into())));
    let _ = app.update(dock(Dock::Pull));
    assert_eq!(app.docker.pulling, None);
    assert!(shows(
        &app,
        "Un nom d'image s'écrit en minuscules, comme python:3.13-slim ou ghcr.io/org/app:v1."
    ));
    let _ = app.update(dock(Dock::PullName("alpine:3.22".into())));
    let _ = app.update(dock(Dock::Pull));
    assert_eq!(app.docker.pulling.as_deref(), Some("alpine:3.22"));
    assert!(shows(&app, "Téléchargement de alpine:3.22…"));
    let _ = app.update(dock(Dock::Pulled("alpine:3.22".into(), Ok(()))));
    assert!(shows(&app, "alpine:3.22 est téléchargée."));
    assert!(app.docker.pull.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_a_container_uses_and_docker_s_own_network_stay() {
    let (mut app, dir, _) = on_shelf(Shelf::Volumes);
    for line in [
        "shop_db",
        "42 Mo · monté par un conteneur · projet shop",
        "abandoned",
        "9 Mo · inutilisé",
        "Supprimer les volumes inutilisés",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    use docker_engine::resources::Removal;
    let _ = app.update(dock(Dock::Ask(Removal::Volume("shop_db".into()))));
    assert_eq!(app.docker.confirm, None, "mounted");
    let _ = app.update(dock(Dock::Ask(Removal::Volume("abandoned".into()))));
    assert!(shows(&app, "Supprimer abandoned\u{a0}?"));
    let _ = app.update(dock(Dock::Cancel));
    let _ = app.update(dock(Dock::Shelf(Shelf::Networks)));
    let found = docker_engine::resources::read(&app.paths.socket);
    let _ = app.update(dock(Dock::Read(found.map(Box::new))));
    for line in [
        "old_default",
        "bridge · aucun conteneur",
        "shop_default",
        "bridge · un conteneur",
        "bridge · réseau de Docker",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    for (network, asked) in [(id("b1"), false), (id("c2"), false), (id("d3"), true)] {
        let _ = app.update(dock(Dock::Ask(Removal::Network(network))));
        assert_eq!(app.docker.confirm.is_some(), asked);
        let _ = app.update(dock(Dock::Cancel));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_docker_is_asked_to_remove_prune_and_pull() {
    use docker_engine::resources::{Removal, pull, remove};
    let dir = folder("prune");
    let socket = dir.join("docker.sock");
    let log = Arc::new(Mutex::new(Vec::new()));
    let image = format!("sha256:{}", id("2b"));
    fake_docker(
        &socket,
        vec![
            (format!("/images/{image}"), 200, "[]".into()),
            (
                "/images/prune?filters=%7B%22dangling%22%3A%5B%22false%22%5D%7D".into(),
                200,
                r#"{"SpaceReclaimed":1250000000}"#.into(),
            ),
            (
                "/volumes/abandoned".into(),
                409,
                r#"{"message":"volume is in use"}"#.into(),
            ),
            (
                "/images/create?fromImage=alpine&tag=3.22".into(),
                200,
                "{\"status\":\"Pulling from library/alpine\"}\n{\"status\":\"Downloaded\"}\n"
                    .into(),
            ),
            ("/images/alpine:3.22/json".into(), 200, "{}".into()),
            (
                "/images/create?fromImage=nope&tag=latest".into(),
                200,
                "{\"error\":\"pull access denied for nope\"}\n".into(),
            ),
        ],
        log.clone(),
    );
    assert_eq!(remove(&socket, &Removal::Image(image.clone())), Ok(0));
    assert_eq!(remove(&socket, &Removal::UnusedImages), Ok(1_250_000_000));
    assert_eq!(
        remove(&socket, &Removal::Volume("abandoned".into())),
        Err(Failure::Refused("volume is in use".into()))
    );
    assert_eq!(pull(&socket, "alpine:3.22"), Ok(()));
    assert_eq!(
        pull(&socket, "nope"),
        Err(Failure::Refused("pull access denied for nope".into()))
    );
    let lines = log.lock().unwrap().clone();
    assert_eq!(lines[0], format!("DELETE /v1.41/images/{image} HTTP/1.1"));
    assert!(lines[1].starts_with("POST /v1.41/images/prune?filters="));
    assert_eq!(lines[2], "DELETE /v1.41/volumes/abandoned HTTP/1.1");
    assert_eq!(
        lines.len(),
        6,
        "a failed pull asks for nothing more: {lines:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_compose_project_is_stopped_and_started_again() {
    let dir = folder("compose");
    let project = dir.join("shop");
    std::fs::create_dir_all(&project).unwrap();
    let container = |id_start: &str, name: &str, state: &str| {
        serde_json::json!({
            "Id": id(id_start), "Names": [format!("/{name}")], "Image": "postgres:16",
            "State": state,
            "Labels": {
                "com.docker.compose.project": "shop",
                "com.docker.compose.project.working_dir": project.display().to_string(),
                "com.docker.compose.project.config_files":
                    project.join("compose.yaml").display().to_string(),
            },
        })
    };
    let list = serde_json::json!([
        container("5a1e", "shop-db-1", "running"),
        container("f00d", "shop-web-1", "exited"),
    ]);
    let mut app = lab(paths(&dir, true));
    let engine = Engine::Running {
        version: "29.1.0".into(),
        containers: docker_engine::containers(list.to_string().as_bytes()),
    };
    let _ = app.update(Message::Read(Box::new(engine)));
    let where_ = project.display().to_string();
    assert!(shows(&app, "PROJETS COMPOSE"));
    assert!(shows(&app, &format!("1 sur 2 en marche · {where_}")));

    // « Arrêter » runs `docker compose … down` in its folder, with its files.
    app.docker.docker = fake_program(&dir, "docker").into();
    let _ = app.update(dock(Dock::Compose("shop".into(), false)));
    assert_eq!(app.docker.composing.as_deref(), Some("shop"));
    assert!(shows(&app, "En cours…"));
    let compose = app.docker.projects["shop"].clone();
    let done = super::docker::compose_run(&app.docker.docker, "shop", &compose, false);
    assert_eq!(done, Ok(()));
    let args = ran(&dir, "docker");
    assert_eq!(args[0], where_);
    assert_eq!(
        args[1..],
        [
            "compose".to_owned(),
            "-p".into(),
            "shop".into(),
            "--project-directory".into(),
            where_.clone(),
            "-f".into(),
            project.join("compose.yaml").display().to_string(),
            "down".into(),
        ]
    );
    let _ = app.update(dock(Dock::Composed("shop".into(), Ok(()))));

    // Gone from Docker's list, the project stays, to be started again.
    let _ = app.update(Message::Read(Box::new(Engine::Running {
        version: "29.1.0".into(),
        containers: Vec::new(),
    })));
    assert!(shows(&app, &format!("Arrêté · {where_}")));
    let mut ui = simulator(&app);
    ui.click("Démarrer").unwrap();
    assert!(matches!(
        &ui.into_messages().collect::<Vec<_>>()[..],
        [Message::Docker(Dock::Compose(name, true))] if name == "shop"
    ));
    let _ = app.update(dock(Dock::Compose("shop".into(), true)));
    let _ = app.update(dock(Dock::Composed(
        "shop".into(),
        Err("no such service: db".into()),
    )));
    // Lot UX-08: a plain sentence, Docker's own words under « Détails ».
    assert!(shows(&app, "Docker a refusé cette action."));
    assert!(!shows(&app, "no such service: db"));
    let _ = app.update(Message::FailureDetails);
    assert!(shows(&app, "no such service: db"));
    let _ = app.update(Message::FailureDetails);
    // A name Compose could not have given is never run.
    assert!(super::docker::compose_run(&app.docker.docker, "-rm", &compose, true).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_running_container_shows_its_processor_and_memory() {
    use docker_engine::resources::Stats;
    let (mut app, _) = shown();
    let front = id("f00d");
    let stats = |cpu: u64, system: u64| Stats {
        cpu,
        system,
        cpus: 4,
        memory: 200 << 20,
        limit: 2 << 30,
    };
    let _ = app.update(dock(Dock::Stats(vec![(
        front.clone(),
        stats(1_000, 10_000),
    )])));
    assert!(shows(&app, "Mémoire 200 Mio sur 2 Gio"));
    let _ = app.update(dock(Dock::Stats(vec![(front, stats(1_250, 12_000))])));
    assert!(shows(&app, "Processeur 50\u{202F}% · 200 Mio sur 2 Gio"));
}

#[test]
fn the_shelves_speak_english_too() {
    let (mut app, dir, _) = on_shelf(Shelf::Images);
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::English));
    for line in [
        "Images 2 GB · volumes 51 MB · build cache 300 MB",
        "1 GB · unused · 1 day ago",
        "Remove unused images",
        "Pull an image",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    let _ = app.update(dock(Dock::Shelf(Shelf::Volumes)));
    assert!(shows(
        &app,
        "42 MB · mounted by one container · project shop"
    ));
    sherlock_ui::i18n::set_thread_language(None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_uptime_is_said_in_its_largest_unit() {
    use sherlock_ui::lab::text::running_since;
    assert_eq!(running_since(42), "En marche depuis 42 s");
    assert_eq!(running_since(5 * 60 + 59), "En marche depuis 5 min");
    assert_eq!(running_since(3 * 3600 + 300), "En marche depuis 3 h");
    assert_eq!(running_since(86_400), "En marche depuis 1 jour");
    assert_eq!(running_since(9 * 86_400), "En marche depuis 9 jours");
    assert_eq!(
        running_since(-5),
        "En marche depuis 0 s",
        "a clock behind Docker's"
    );
}

/// A sandbox as Podman lists it: its spec in its label, its state and ports.
fn sandbox_json(
    spec: &sandbox_engine::spec::Spec,
    state: &str,
    isolation: &str,
    ports: &[(u16, u16)],
) -> serde_json::Value {
    let ports: Vec<_> = ports
        .iter()
        .map(|(inside, host)| serde_json::json!({"container_port": inside, "host_port": host}))
        .collect();
    serde_json::json!({
        "Id": format!("{:0<64}", spec.name.len()),
        "State": state,
        "Ports": ports,
        "Created": 1_765_700_000,
        "Labels": {
            "org.sherlockos.sandbox": spec.name,
            "org.sherlockos.sandbox.spec": serde_json::to_string(spec).unwrap(),
            "org.sherlockos.sandbox.key": "0123456789abcdef0123456789abcdef",
            "org.sherlockos.sandbox.isolation": isolation,
        },
    })
}

/// The four sandboxes of the captures: an AI agent running on a project, the browser running
/// with its page published, a plain Linux frozen, a suspect file's stopped, a container for
/// want of KVM.
fn four_sandboxes() -> Vec<sandbox_engine::Sandbox> {
    use sandbox_engine::spec::{Folder, preset};
    let mut agent = preset("agent").unwrap().spec("agent-site");
    agent.folder = Some(Folder {
        host: "/home/alex/Projets/site".into(),
        writable: true,
        git_read_only: false,
    });
    let browser = preset("browser").unwrap().spec("navigateur");
    let mut linux = preset("linux").unwrap().spec("essai");
    linux.throwaway = false;
    let suspect = preset("suspect").unwrap().spec("facture-pdf");
    let list = serde_json::json!([
        sandbox_json(&agent, "running", "microvm", &[(7070, 40_001)]),
        sandbox_json(
            &browser,
            "running",
            "microvm",
            &[(5800, 41_234), (7070, 40_002)]
        ),
        sandbox_json(&linux, "paused", "microvm", &[(7070, 40_003)]),
        sandbox_json(&suspect, "exited", "container-nokvm", &[]),
    ]);
    sandbox_engine::engine::parse_list(&list.to_string())
}

/// The Lab on « Bacs à sable », its engine ready with microVMs and the four sandboxes read
/// twice: the agent's processor known.
pub(super) fn with_sandboxes() -> App {
    let mut app = lab(Paths::default());
    app.section = Section::Sandboxes;
    app.sandboxes.engine.home = "/home/alex".into();
    let at = std::time::Instant::now();
    for (cpu_usec, later) in [(1_000_000, 0), (1_360_000, 3)] {
        let usage = sandbox_engine::Usage {
            cpu_usec,
            memory: 340 << 20,
            at: at + std::time::Duration::from_secs(later),
        };
        let _ = app.update(Message::Sandbox(Bac::Read(Box::new(sandboxes::Read {
            readiness: Readiness::Ready(Isolation::MicroVm),
            list: Ok(four_sandboxes()),
            usage: vec![("agent-site".into(), usage)],
            full: Vec::new(),
            cgroups: Default::default(),
        }))));
    }
    app
}

pub(super) fn bac(message: Bac) -> Message {
    Message::Sandbox(message)
}

#[test]
fn the_sandboxes_show_their_state_isolation_network_and_usage() {
    let app = with_sandboxes();
    assert_eq!(app.sandboxes.listed().unwrap().len(), 4);
    let live = app.sandboxes.live["agent-site"];
    assert_eq!(live.cpu.map(f32::round), Some(12.0), "0.36 s in 3 s");
    for line in [
        "Bacs à sable",
        "Nouveau bac à sable",
        "agent-site",
        "Agent IA",
        "microVM",
        "conteneur",
        "jetable",
        "persistant",
        "en marche",
        "figé",
        "arrêté",
        "Processeur 12\u{202F}% · 340 Mio sur 4 Gio",
        "Réseau limité à 10 domaines",
        "~/Projets/site partagé en écriture",
        "Port 5800",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    assert!(
        simulator(&app).find("Installer Codex").is_err(),
        "the installs are on the sandbox's page"
    );
    assert!(
        simulator(&app).find("7070 → 127.0.0.1:40002").is_err(),
        "the guest's port is not offered"
    );
    let mut ui = simulator(&app);
    for button in [
        "Ouvrir dans le navigateur",
        "Reprendre",
        "Démarrer",
        "Détails",
    ] {
        ui.click(button).unwrap();
    }
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(
            &messages[..],
            [
                Message::Sandbox(Bac::Browse(41_234)),
                Message::Sandbox(Bac::Do(a, Act::Thaw)),
                Message::Sandbox(Bac::Do(b, Act::Start)),
                Message::Sandbox(Bac::Open(c)),
            ] if a == "essai" && b == "facture-pdf" && c == "agent-site"
        ),
        "{messages:?}"
    );
}

#[test]
fn what_the_engine_lacks_is_said_with_what_to_do() {
    let mut app = lab(Paths::default());
    app.section = Section::Sandboxes;
    assert!(shows(&app, "Lecture des bacs à sable…"));
    let read = |readiness| {
        Message::Sandbox(Bac::Read(Box::new(sandboxes::Read {
            readiness,
            list: Ok(Vec::new()),
            usage: Vec::new(),
            full: Vec::new(),
            cgroups: Default::default(),
        })))
    };
    let _ = app.update(read(Readiness::NoPodman));
    assert!(shows(&app, "Les bacs à sable ne sont pas disponibles"));
    assert!(
        simulator(&app).find("Nouveau bac à sable").is_err(),
        "nothing to make them with"
    );
    let _ = app.update(read(Readiness::Ready(Isolation::Container(
        sandbox_engine::Fallback::NoKvm,
    ))));
    assert!(shows(
        &app,
        "Isolation réduite. Cet ordinateur n'offre pas KVM, le bac à sable partage donc le \
         noyau du système."
    ));
    assert!(
        shows(&app, "Nouveau bac à sable"),
        "still offered, said as such"
    );
    assert!(
        shows(&app, "Linux vierge"),
        "the empty list offers the presets"
    );
    let mut ui = simulator(&app);
    ui.click("Python").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(
        &messages[..],
        [Message::Sandbox(Bac::NewFrom("python"))]
    ));
}

#[test]
fn a_new_sandbox_takes_its_preset_then_what_is_changed() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::New));
    let form = app.sandboxes.form.as_ref().unwrap();
    assert_eq!((form.preset.id, form.name.as_str()), ("linux", "linux"));
    assert_eq!(form.network, NetworkChoice::Cut);
    for line in [
        "MODÈLE",
        "Linux vierge",
        "Tester un fichier suspect",
        "Créer et démarrer",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }

    let _ = app.update(bac(Bac::Preset("agent")));
    let form = app.sandboxes.form.as_ref().unwrap();
    assert_eq!(form.name, "agent", "free: agent-site is another");
    assert_eq!(form.network, NetworkChoice::Allow);
    assert!(form.domains.contains("anthropic.com"));
    assert!(form.writable, "an agent writes its project");

    let _ = app.update(bac(Bac::Advanced(true)));
    for line in ["Processeurs", "Mémoire", "Disque", "Ports"] {
        assert!(shows(&app, line), "{line} missing");
    }
    let _ = app.update(bac(Bac::Cpus(4)));
    let _ = app.update(bac(Bac::Memory(Mib(8192))));
    let _ = app.update(bac(Bac::Ports("3000, 80800".into())));
    let _ = app.update(bac(Bac::Create));
    let form = app.sandboxes.form.as_ref().unwrap();
    assert!(!form.creating);
    assert!(form.failed.is_some(), "a port past 65535");
    assert!(shows(&app, form.failed.as_deref().unwrap()));
    let _ = app.update(bac(Bac::Ports("3000".into())));
    let made = app.sandboxes.form.as_ref().unwrap().spec().unwrap();
    assert_eq!(
        (made.cpus, made.memory_mib, made.ports.clone()),
        (4, 8192, vec![3000])
    );
    assert!(matches!(
        made.network,
        sandbox_engine::spec::Network::Allow { .. }
    ));

    // An image of one's own (lot L-31), named as Docker names it; its program started.
    assert!(
        shows(&app, "docker.io/library/node:22"),
        "the preset's image"
    );
    let _ = app.update(bac(Bac::Image("postgres:16".into())));
    let made = app.sandboxes.form.as_ref().unwrap().spec().unwrap();
    assert_eq!(made.image, "docker.io/library/postgres:16");
    assert!(made.run_image_command && made.base.is_none());
    assert_eq!(made.cpus, 4, "the rest of the form kept");
    let _ = app.update(bac(Bac::Image(String::new())));
    let made = app.sandboxes.form.as_ref().unwrap().spec().unwrap();
    assert_eq!(made.image, "docker.io/library/node:22");

    let _ = app.update(bac(Bac::Name("agent-site".into())));
    let _ = app.update(bac(Bac::Create));
    let failed = app.sandboxes.form.as_ref().unwrap().failed.clone().unwrap();
    assert!(
        failed.contains("s'appelle déjà"),
        "the name is taken: {failed}"
    );
    assert!(shows(&app, &failed));

    let _ = app.update(bac(Bac::Name("agent-2".into())));
    let _ = app.update(bac(Bac::Create));
    assert!(app.sandboxes.form.as_ref().unwrap().creating);
    let _ = app.update(bac(Bac::Name("other".into())));
    assert_eq!(
        app.sandboxes.form.as_ref().unwrap().name,
        "agent-2",
        "held while it is made"
    );
    let _ = app.update(bac(Bac::Created(
        "agent-2".into(),
        Err(sandbox_engine::Failure::Refused(
            "no space left on device".into(),
        )),
    )));
    assert!(shows(&app, "Podman a refusé. no space left on device"));
    let _ = app.update(bac(Bac::Created("agent-2".into(), Ok(()))));
    assert!(app.sandboxes.form.is_none());
}

#[test]
fn a_sandbox_s_page_shows_what_it_is_and_uses_in_its_tabs() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    // The installs, « Dupliquer » and « Supprimer » in « Plus » (lot L-43).
    let _ = app.update(bac(Bac::More("agent-site".into())));
    for line in [
        "agent-site",
        "Agent IA · docker.io/library/node:22",
        "Retour",
        "Vue d'ensemble",
        "Instantanés",
        "Réglages",
        "Terminal",
        "Redémarrer",
        "Installer Claude Code",
        "Supprimer",
        "Machine virtuelle (krun), son propre noyau",
        "12\u{202F}% d'un processeur",
        "340 Mio sur 4 Gio",
        "~/Projets/site partagé en écriture",
        "Aucun port publié.",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    // The snapshots are a tab: read as it opens.
    let _ = app.update(bac(Bac::Tab(Tab::Snapshots)));
    assert_eq!(app.sandboxes.timeline.as_deref(), Some("agent-site"));
    assert!(shows(&app, "Prendre un instantané"));
    // A stopped one: « Terminal » starts it, then opens its shell.
    let _ = app.update(bac(Bac::Open("facture-pdf".into())));
    assert!(app.sandboxes.timeline.is_none());
    assert!(shows(&app, "Arrêté\u{a0}: il n'utilise rien."));
    let _ = app.update(bac(Bac::Shell("facture-pdf".into())));
    assert_eq!(app.sandboxes.busy, Some(("facture-pdf".into(), Act::Start)));
    assert_eq!(app.sandboxes.shell_after.as_deref(), Some("facture-pdf"));
    assert!(shows(&app, "Démarrage…"));
    let dir = folder("bac-page-shell");
    app.terminal = fake_program(&dir, "terminal");
    let _ = app.update(bac(Bac::Done("facture-pdf".into(), Ok(()))));
    assert_eq!(ran(&dir, "terminal")[1..3], ["--sandbox", "facture-pdf"]);
    assert_eq!(app.sandboxes.shell_after, None);
    let _ = std::fs::remove_dir_all(&dir);
    // Escape goes back to the list.
    assert!(matches!(app.back(), Some(Message::Sandbox(Bac::Close))));
    let _ = app.update(Message::Back);
    assert_eq!(app.sandboxes.page, None);
    assert!(shows(&app, "Nouveau bac à sable"));
}

/// The entries of `/projet`, as the engine reads them.
fn project_entries() -> Vec<sandbox_engine::files::Entry> {
    sandbox_engine::files::parse(
        "directory\t4096\t1765700000\tsrc\n\
         regular file\t2048\t1765790000\tnotes.txt\n\
         regular file\t180\t1765780000\tpackage.json\n",
    )
}

#[test]
fn a_sandbox_s_files_are_browsed_sent_and_downloaded() {
    let mut app = with_sandboxes();
    app.now = 1_765_790_180;
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    let _ = app.update(bac(Bac::Tab(Tab::Files)));
    let files = app.sandboxes.page.as_ref().unwrap().files.clone().unwrap();
    assert_eq!(files.dir, "/projet", "its shared folder first");
    assert!(shows(&app, "Lecture du dossier…"));
    let listed = |dir: &str| {
        bac(Bac::Listed(
            "agent-site".into(),
            dir.into(),
            Ok(project_entries()),
        ))
    };
    // A late answer for another folder is dropped.
    let _ = app.update(listed("/ailleurs"));
    assert!(shows(&app, "Lecture du dossier…"));
    let _ = app.update(listed("/projet"));
    for line in [
        "/projet",
        "src",
        "Dossier",
        "notes.txt",
        "Il y a 3 min · 2 Ko",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    let mut ui = simulator(&app);
    ui.click("src").unwrap();
    ui.click("Dossier parent").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(
            &messages[..],
            [Message::Sandbox(Bac::Dir(a)), Message::Sandbox(Bac::Dir(b))]
                if a == "/projet/src" && b == "/"
        ),
        "{messages:?}"
    );
    // A download: one at a time, said once done.
    let _ = app.update(bac(Bac::Download("/projet/notes.txt".into())));
    assert!(shows(&app, "Copie…"));
    let _ = app.update(bac(Bac::Download("/projet/package.json".into())));
    let _ = app.update(bac(Bac::Downloaded(Ok(
        "/home/alex/Téléchargements/notes.txt".into(),
    ))));
    assert!(shows(&app, "Copié dans ~/Téléchargements/notes.txt."));
    // A file sent: said, the folder read again; a refusal said.
    let _ = app.update(bac(Bac::SendChosen(Ok(Some("/home/alex/a.txt".into())))));
    assert!(shows(&app, "Envoi…"));
    let _ = app.update(bac(Bac::Sent(Ok("/projet/a.txt".into()))));
    assert!(shows(&app, "Envoyé dans /projet/a.txt."));
    assert!(shows(&app, "Lecture du dossier…"));
    let _ = app.update(bac(Bac::SendChosen(Ok(Some("/home/alex/b.txt".into())))));
    let _ = app.update(bac(Bac::Sent(Err(sandbox_engine::Failure::Refused(
        "no space left on device".into(),
    )))));
    assert!(shows(&app, "Podman a refusé. no space left on device"));
    // Files dropped from Evidence (lot L-33): said under the bar, taken while the folder shows
    // and no copy is under way, sent one after the other, how many said.
    assert!(shows(
        &app,
        "Ou glisse des fichiers ici depuis Evidence\u{a0}: ils sont copiés dans ce dossier."
    ));
    assert!(app.takes_files());
    let dropped = vec!["/home/alex/a.txt".into(), "/home/alex/projet".into()];
    let _ = app.update(bac(Bac::Dropped(dropped.clone())));
    assert!(shows(&app, "Envoi…"));
    assert!(!app.takes_files(), "one copy at a time");
    let _ = app.update(bac(Bac::SentMany(Ok(2))));
    assert!(shows(&app, "2 fichiers envoyés dans ce dossier."));
    // Elsewhere than « Fichiers », a drop goes nowhere.
    let _ = app.update(listed("/projet"));
    let _ = app.update(bac(Bac::Tab(Tab::Overview)));
    assert!(!app.takes_files());
    let _ = app.update(bac(Bac::Dropped(dropped)));
    let _ = app.update(bac(Bac::Tab(Tab::Files)));
    assert!(!shows(&app, "Envoi…"));
    // A stopped sandbox is started first.
    let _ = app.update(bac(Bac::Open("facture-pdf".into())));
    let _ = app.update(bac(Bac::Tab(Tab::Files)));
    assert!(shows(
        &app,
        "Démarre le bac à sable pour parcourir ses fichiers."
    ));
}

#[test]
fn a_sandbox_s_journal_is_read_live_and_it_can_be_duplicated() {
    use sandbox_engine::logs::Line;
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Open("navigateur".into())));
    let _ = app.update(bac(Bac::Tab(Tab::Logs)));
    assert!(shows(&app, "Lecture des journaux…"));
    let line = |at: &str, text: &str, error| Line {
        at: at.into(),
        text: text.into(),
        error,
    };
    let _ = app.update(bac(Bac::Logs(
        "navigateur".into(),
        Ok(vec![
            line("22:01:02", "[app] Firefox prêt", false),
            line("22:01:03", "avertissement : GPU absent", true),
        ]),
    )));
    for said in [
        "22:01:02",
        "[app] Firefox prêt",
        "avertissement : GPU absent",
    ] {
        assert!(shows(&app, said), "{said} missing");
    }
    // Another sandbox's answer is not this page's.
    let _ = app.update(bac(Bac::Logs("essai".into(), Ok(Vec::new()))));
    assert!(shows(&app, "[app] Firefox prêt"));
    let _ = app.update(bac(Bac::Logs("navigateur".into(), Ok(Vec::new()))));
    assert!(shows(&app, "Rien n'a été écrit pour l'instant."));
    // « Dupliquer »: a copy under a free name, from its disk now, in « Plus » (lot L-43).
    let _ = app.update(bac(Bac::More("navigateur".into())));
    let mut ui = simulator(&app);
    ui.click("Dupliquer").unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert_eq!(
        app.sandboxes.busy,
        Some(("navigateur".into(), Act::Duplicate))
    );
    assert!(shows(&app, "Duplication…"));
}

#[test]
fn a_sandbox_is_exported_to_the_downloads_and_an_export_imported() {
    let mut app = with_sandboxes();
    let home = app.sandboxes.engine.home.clone();
    let _ = app.update(bac(Bac::Open("navigateur".into())));
    let _ = app.update(bac(Bac::More("navigateur".into())));
    let mut ui = simulator(&app);
    ui.click("Exporter").unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert_eq!(app.sandboxes.busy, Some(("navigateur".into(), Act::Export)));
    assert!(shows(&app, "Exportation…"));
    let _ = app.update(bac(Bac::Export("essai".into())));
    assert_eq!(
        app.sandboxes.busy,
        Some(("navigateur".into(), Act::Export)),
        "one at a time"
    );
    let _ = app.update(bac(Bac::Exported(
        "navigateur".into(),
        Ok(home.join("Téléchargements/navigateur.sandbox.tar")),
    )));
    assert_eq!(app.sandboxes.busy, None);
    let _ = app.update(bac(Bac::Close));
    assert!(shows(
        &app,
        "Exporté dans ~/Téléchargements/navigateur.sandbox.tar. Ce fichier refait le bac à sable sur un autre ordinateur avec «\u{a0}Importer…\u{a0}»."
    ));
    // « Importer… » beside « Nouveau bac à sable »: the portal, then the engine.
    let mut ui = simulator(&app);
    ui.click("Importer…").unwrap();
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>()[..],
        [Message::Sandbox(Bac::Import)]
    ));
    let _ = app.update(bac(Bac::ImportChosen(Ok(Some(
        home.join("site.sandbox.tar"),
    )))));
    assert!(app.sandboxes.importing);
    assert!(shows(&app, "Importation du bac à sable…"));
    let _ = app.update(bac(Bac::Imported(Ok("site-2".into()))));
    assert!(!app.sandboxes.importing);
    assert!(shows(&app, "Bac à sable «\u{a0}site-2\u{a0}» importé."));
    let _ = app.update(bac(Bac::Imported(Err(sandbox_engine::Failure::NotExport))));
    assert!(shows(&app, "Ce fichier n'est pas un bac à sable exporté."));
}

#[test]
fn a_sandbox_is_kept_as_a_model_and_a_sandbox_made_from_it() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    let _ = app.update(bac(Bac::More("agent-site".into())));
    let mut ui = simulator(&app);
    ui.click("Enregistrer comme modèle").unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    // Its name first, the sandbox's by default.
    assert_eq!(
        app.sandboxes.page.as_ref().unwrap().model_name.as_deref(),
        Some("agent-site")
    );
    assert!(shows(
        &app,
        "Le modèle garde son disque tel qu'il est et ses réglages\u{a0}: chaque bac à sable fait depuis lui part de là."
    ));
    let _ = app.update(bac(Bac::ModelName("Mon agent".into())));
    let _ = app.update(bac(Bac::SaveModel));
    assert_eq!(
        app.sandboxes.busy,
        Some(("agent-site".into(), Act::SaveModel))
    );
    assert!(shows(&app, "Enregistrement du modèle…"));
    let sandbox = app.sandboxes.get("agent-site").unwrap().clone();
    let model = sandbox_engine::models::Model {
        id: "mon-agent".into(),
        name: "Mon agent".into(),
        spec: sandbox_engine::spec::Spec {
            image: "localhost/sherlockos-model/mon-agent:1".into(),
            base: None,
            ..sandbox.spec.clone()
        },
        made: 0,
    };
    let _ = app.update(bac(Bac::ModelSaved(
        "agent-site".into(),
        Box::new(Ok(model.clone())),
    )));
    assert_eq!(app.sandboxes.busy, None);
    assert!(shows(
        &app,
        "Modèle «\u{a0}Mon agent\u{a0}» enregistré\u{a0}: il est parmi les modèles de «\u{a0}Nouveau bac à sable\u{a0}»."
    ));
    // Among the presets, « Mon modèle »: a sandbox from it starts from its image and settings.
    let _ = app.update(bac(Bac::Close));
    let _ = app.update(bac(Bac::New));
    assert!(shows(&app, "Mon modèle"));
    let _ = app.update(bac(Bac::FromModel("mon-agent".into())));
    let form = app.sandboxes.form.as_ref().unwrap();
    assert_eq!(form.name, "mon-agent");
    let made = form.spec().unwrap();
    assert_eq!(made.image, "localhost/sherlockos-model/mon-agent:1");
    assert_eq!(
        (made.memory_mib, made.network.clone()),
        (sandbox.spec.memory_mib, sandbox.spec.network.clone())
    );
    for (theme, said) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(theme);
        capture(
            &app,
            &format!("sandbox-models-{said}-1080p"),
            (1920.0, 1080.0),
        );
    }
    color::set_active(Theme::Dark);
    // « Retirer ce modèle »: gone from the presets, the form closed.
    let _ = app.update(bac(Bac::RemoveModel("mon-agent".into())));
    assert!(app.sandboxes.models.is_empty() && app.sandboxes.form.is_none());
}

#[test]
fn a_model_is_built_from_a_dockerfile_each_step_said_and_a_failure_explained() {
    use sandbox_engine::build::{BuildError, BuildStep};
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::New));
    assert!(shows(&app, "Depuis un Dockerfile…"));
    let mut ui = simulator(&app);
    ui.click("Depuis un Dockerfile…").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(&messages[..], [Message::Sandbox(Bac::Dockerfile)]),
        "{messages:?}"
    );
    // The file chosen: built under its folder's name, each step said as it starts.
    let _ = app.update(bac(Bac::DockerfileChosen(Ok(Some(
        "/home/alex/Projets/api/Dockerfile".into(),
    )))));
    assert_eq!(app.sandboxes.building.as_ref().unwrap().name, "api");
    assert!(shows(&app, "Préparation de la construction…"));
    let _ = app.update(bac(Bac::BuildStep(BuildStep {
        step: 2,
        total: 5,
        instruction: "RUN apt-get install -y python3".into(),
    })));
    assert!(shows(
        &app,
        "Étape 2 sur 5\u{a0}: RUN apt-get install -y python3"
    ));
    for (theme, said) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(theme);
        capture(
            &app,
            &format!("sandbox-dockerfile-{said}-1080p"),
            (1920.0, 1080.0),
        );
    }
    color::set_active(Theme::Dark);
    // A step that failed: what to do, its last lines.
    let _ = app.update(bac(Bac::Built(Box::new(Err(
        sandbox_engine::Failure::Build(BuildError::Step {
            step: 2,
            instruction: "RUN apt-get install -y pyton3".into(),
            code: Some(100),
            last: vec!["E: Unable to locate package pyton3".into()],
        }),
    )))));
    assert!(app.sandboxes.building.is_none());
    assert!(shows(
        &app,
        "L'étape 2 a échoué (code 100)\u{a0}: RUN apt-get install -y pyton3. Ses dernières lignes\u{a0}:"
    ));
    assert!(shows(&app, "E: Unable to locate package pyton3"));
    // Built: among the presets, chosen in the open form.
    let _ = app.update(bac(Bac::DockerfileChosen(Ok(Some(
        "/home/alex/Projets/api/Dockerfile".into(),
    )))));
    let sandbox = app.sandboxes.get("agent-site").unwrap().clone();
    let model = sandbox_engine::models::Model {
        id: "api".into(),
        name: "api".into(),
        spec: sandbox_engine::spec::Spec {
            image: "localhost/sherlockos-model/api:1".into(),
            base: None,
            ..sandbox.spec.clone()
        },
        made: 0,
    };
    let _ = app.update(bac(Bac::Built(Box::new(Ok(model)))));
    assert!(app.sandboxes.build_failed.is_none());
    assert!(shows(
        &app,
        "Modèle «\u{a0}api\u{a0}» construit\u{a0}: il est parmi les modèles de «\u{a0}Nouveau bac à sable\u{a0}»."
    ));
    let form = app.sandboxes.form.as_ref().unwrap();
    assert_eq!(form.model.as_ref().map(|m| m.id.as_str()), Some("api"));
}

#[test]
fn the_downloads_folder_is_the_user_s() {
    let home = folder("downloads");
    assert_eq!(sandboxes::downloads(&home), home, "none: the home folder");
    std::fs::create_dir_all(home.join("Downloads")).unwrap();
    assert_eq!(sandboxes::downloads(&home), home.join("Downloads"));
    std::fs::create_dir_all(home.join(".config")).unwrap();
    std::fs::create_dir_all(home.join("Téléchargements")).unwrap();
    std::fs::write(
        home.join(".config/user-dirs.dirs"),
        "XDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n",
    )
    .unwrap();
    if std::env::var_os("XDG_CONFIG_HOME").is_none() {
        assert_eq!(sandboxes::downloads(&home), home.join("Téléchargements"));
    }
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_sandbox_s_settings_are_applied_by_making_it_again() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    let _ = app.update(bac(Bac::Tab(Tab::Settings)));
    let settings = app
        .sandboxes
        .page
        .as_ref()
        .unwrap()
        .settings
        .clone()
        .unwrap();
    assert_eq!(settings.memory, 4096);
    assert_eq!(settings.network, sandboxes::NetworkChoice::Allow);
    assert!(settings.writable);
    // Nothing changed: nothing to apply.
    let _ = app.update(bac(Bac::Apply));
    assert_eq!(app.sandboxes.busy, None);
    assert!(shows(&app, "Rien n'a changé."));
    // A wrong port is said; the form's fields are the page's while it is open.
    let _ = app.update(bac(Bac::Ports("80, abc".into())));
    let _ = app.update(bac(Bac::Apply));
    assert_eq!(app.sandboxes.busy, None);
    assert!(app.sandboxes.form.is_none(), "the list's form is untouched");
    let _ = app.update(bac(Bac::Revert));
    let _ = app.update(bac(Bac::Cpus(8)));
    let _ = app.update(bac(Bac::Memory(sandboxes::Mib(8192))));
    let mut ui = simulator(&app);
    ui.click("Appliquer").unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert_eq!(app.sandboxes.busy, Some(("agent-site".into(), Act::Change)));
    assert!(shows(&app, "Application des réglages…"));
    // Refused: said under the settings, kept as typed.
    let _ = app.update(bac(Bac::Done(
        "agent-site".into(),
        Err(sandbox_engine::Failure::Refused(
            "no space left on device".into(),
        )),
    )));
    let settings = app
        .sandboxes
        .page
        .as_ref()
        .unwrap()
        .settings
        .as_ref()
        .unwrap();
    assert_eq!((settings.cpus, settings.memory), (8, 8192));
    assert!(shows(&app, "Podman a refusé. no space left on device"));
    // Applied: read again from the sandbox at the next read.
    app.sandboxes.busy = Some(("agent-site".into(), Act::Change));
    let _ = app.update(bac(Bac::Done("agent-site".into(), Ok(()))));
    assert_eq!(app.sandboxes.page.as_ref().unwrap().settings, None);
}

#[test]
fn a_sandbox_s_variables_and_start_command_are_set_in_its_settings() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Open("agent-site".into())));
    let _ = app.update(bac(Bac::Tab(Tab::Settings)));
    for line in [
        "Variables d'environnement",
        "Ajouter une variable",
        "Commande de démarrage",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    // The variables are under the sizes and the network, beyond the window's edge: the wheel
    // brings « Ajouter une variable » into sight first, as a person would (lot L-38). The
    // page's actions take one line since lot L-43: a lower window keeps them out of sight.
    let low = (sherlock_ui::lab::WINDOW.0, 560.0);
    let mut ui = Simulator::with_size(settings(), low, view_in_place(&app));
    assert!(
        ui.click("Ajouter une variable").is_err(),
        "out of sight at first"
    );
    sherlock_ui::probe::click_seen(&mut ui, "Ajouter une variable", low).unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    let _ = app.update(bac(Bac::AddVariable));
    let _ = app.update(bac(Bac::Variable(
        0,
        "DATABASE_URL=postgres://db/app".into(),
    )));
    let _ = app.update(bac(Bac::Variable(1, "HTTP_PROXY=http://ailleurs".into())));
    let _ = app.update(bac(Bac::Command("  npm run dev ".into())));
    let form = |app: &App| {
        app.sandboxes
            .page
            .as_ref()
            .unwrap()
            .settings
            .clone()
            .unwrap()
    };
    let sandbox = app
        .sandboxes
        .listed()
        .unwrap()
        .iter()
        .find(|s| s.spec.name == "agent-site")
        .unwrap()
        .clone();
    // The engine's own proxy variable is refused before Podman hears of it.
    assert_eq!(
        form(&app).apply(sandbox.spec.clone()),
        Err(sandbox_engine::text::invalid(
            sandbox_engine::spec::Invalid::Variables
        ))
    );
    let _ = app.update(bac(Bac::RemoveVariable(1)));
    let _ = app.update(bac(Bac::AddVariable));
    let made = form(&app).apply(sandbox.spec.clone()).unwrap();
    assert_eq!(
        made.env,
        ["DATABASE_URL=postgres://db/app"],
        "an empty one is dropped"
    );
    assert_eq!(made.command.as_deref(), Some("npm run dev"));
    // Read back from a sandbox made with them.
    let mut sandbox = sandbox;
    sandbox.spec.env = made.env.clone();
    sandbox.spec.command = made.command.clone();
    let back = sandboxes::Form::of(&sandbox);
    assert_eq!(back.variables, ["DATABASE_URL=postgres://db/app"]);
    assert_eq!(back.command, "npm run dev");
    for (theme, said) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        color::set_active(theme);
        // Tall enough for the variables and the start command, under the sizes and the
        // network (lot L-37): a small window showed only the top of « Réglages ».
        capture(
            &app,
            &format!("sandbox-variables-{said}-tall"),
            (900.0, 1150.0),
        );
    }
    color::set_active(Theme::Dark);
}

#[test]
fn a_creation_shows_its_steps_and_the_download_s_share() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::NewFrom("python")));
    let _ = app.update(bac(Bac::Create));
    assert!(app.sandboxes.form.as_ref().unwrap().creating);
    // Before the first step: the download is said, its share not known yet.
    assert!(shows(&app, "Téléchargement de l'image…"));
    let step = |done, total| bac(Bac::Step("python".into(), Step::Pulling { done, total }));
    let _ = app.update(step(43, 100));
    assert!(shows(&app, "Téléchargement de l'image… 43\u{202F}%"));
    // Another sandbox's step is not this form's.
    let _ = app.update(bac(Bac::Step("autre".into(), Step::Starting)));
    assert!(shows(&app, "Téléchargement de l'image… 43\u{202F}%"));
    let _ = app.update(bac(Bac::Step("python".into(), Step::Starting)));
    assert!(shows(&app, "Démarrage de la machine virtuelle…"));
    let _ = app.update(bac(Bac::Created("python".into(), Ok(()))));
    assert!(app.sandboxes.form.is_none());
}

#[test]
fn the_presets_images_are_prepared_ahead_and_said_on_their_tiles() {
    let mut app = with_sandboxes();
    let data = folder("prepared");
    app.sandboxes.engine.data = data.clone();
    // No Podman here: a preparation that ran would fail, said; none runs in this test.
    app.sandboxes.engine.podman.program = data.join("no-podman");
    let _ = app.update(bac(Bac::New));
    // Python's image there, the others not: the light presets queued, the first prepared.
    let _ = app.update(bac(Bac::Images(Ok(vec![
        "docker.io/library/python:3-slim".into(),
    ]))));
    let s = &app.sandboxes;
    assert_eq!(s.preparing, Some(("linux", 0, 0)));
    let queued: Vec<&str> = s.queue.iter().map(|p| p.id).collect();
    assert_eq!(queued, ["python", "node"], "never prepared at its version");
    assert!(shows(&app, "Prête"), "Python's tile");
    assert!(shows(&app, "À télécharger"), "Rust's tile");
    let _ = app.update(bac(Bac::Preparing("linux", 43, 100)));
    assert!(shows(&app, "43\u{202F}%"));
    // A creation of the image being prepared shows the preparation's share.
    let _ = app.update(bac(Bac::Preset("linux")));
    let _ = app.update(bac(Bac::Create));
    assert!(shows(&app, "Téléchargement de l'image… 43\u{202F}%"));
    let _ = app.update(bac(Bac::Created("linux".into(), Ok(()))));
    // Done: the next one; a failure said with the preset's name.
    let _ = app.update(bac(Bac::Prepared("linux", Ok(()))));
    assert_eq!(app.sandboxes.preparing, Some(("python", 0, 0)));
    let _ = app.update(bac(Bac::Prepared(
        "python",
        Err(sandbox_engine::Failure::Refused("manifest unknown".into())),
    )));
    assert_eq!(app.sandboxes.preparing, Some(("node", 0, 0)));
    let _ = app.update(bac(Bac::Prepared("node", Ok(()))));
    assert_eq!(app.sandboxes.preparing, None);
    let _ = app.update(bac(Bac::New));
    assert!(shows(
        &app,
        "L'image de «\u{a0}Python\u{a0}» n'a pas pu être téléchargée. Podman a refusé. manifest unknown"
    ));
    // The others, when asked.
    let _ = app.update(bac(Bac::Images(Ok(vec![
        "docker.io/library/python:3-slim".into(),
    ]))));
    let _ = app.update(bac(Bac::PrepareAll));
    assert_eq!(app.sandboxes.preparing.map(|(id, _, _)| id), Some("linux"));
    let queued: Vec<&str> = app.sandboxes.queue.iter().map(|p| p.id).collect();
    assert_eq!(queued, ["python", "node", "rust", "go", "agent", "browser"]);
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn a_suspect_file_is_asked_for_and_a_folder_of_secrets_refused() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::NewFrom("suspect")));
    assert!(shows(&app, "Fichier à examiner"));
    let _ = app.update(bac(Bac::Create));
    assert!(shows(&app, "Choisis d'abord le fichier à examiner."));
    let _ = app.update(bac(Bac::FileChosen(Ok(Some(
        "/home/alex/facture.pdf".into(),
    )))));
    assert!(app.sandboxes.form.as_ref().unwrap().spec().is_ok());

    let home = folder("secrets");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    app.sandboxes.engine.home = home.clone();
    let _ = app.update(bac(Bac::FolderChosen(Ok(Some(home.join(".ssh"))))));
    let form = app.sandboxes.form.as_ref().unwrap();
    assert_eq!(form.folder, None);
    assert!(
        form.failed.as_deref().unwrap().contains(".ssh"),
        "{:?}",
        form.failed
    );
    let _ = app.update(bac(Bac::FolderChosen(Ok(Some(home.clone())))));
    assert_eq!(
        app.sandboxes.form.as_ref().unwrap().folder,
        None,
        "nor the home"
    );
    std::fs::create_dir_all(home.join("Projets/site")).unwrap();
    let _ = app.update(bac(Bac::FolderChosen(Ok(Some(home.join("Projets/site"))))));
    assert_eq!(
        app.sandboxes.form.as_ref().unwrap().folder,
        Some(home.join("Projets/site"))
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn an_action_fits_the_state_and_waits_for_the_engine() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Do("essai".into(), Act::Freeze)));
    assert_eq!(app.sandboxes.busy, None, "a frozen one is not frozen");
    let _ = app.update(bac(Bac::Do("navigateur".into(), Act::Start)));
    assert_eq!(app.sandboxes.busy, None, "a running one is not started");
    let _ = app.update(bac(Bac::Do("essai".into(), Act::Remove)));
    assert_eq!(app.sandboxes.busy, None, "not removed unasked");
    let _ = app.update(bac(Bac::AskRemove("essai".into())));
    assert!(shows(
        &app,
        "Supprimer essai avec son disque et ses instantanés\u{a0}?"
    ));
    let _ = app.update(bac(Bac::Do("essai".into(), Act::Remove)));
    assert_eq!(app.sandboxes.busy, Some(("essai".into(), Act::Remove)));
    assert!(shows(&app, "Suppression…"));
    let _ = app.update(bac(Bac::Do("navigateur".into(), Act::Freeze)));
    assert_eq!(
        app.sandboxes.busy,
        Some(("essai".into(), Act::Remove)),
        "one at a time"
    );
    let _ = app.update(bac(Bac::Done(
        "essai".into(),
        Err(sandbox_engine::Failure::TimedOut),
    )));
    assert_eq!(app.sandboxes.busy, None);
    assert!(app.sandboxes.failed.is_some());
    assert!(shows(&app, &app.sandboxes.failed.as_ref().unwrap().1));
}

#[test]
fn the_shell_and_an_agent_s_install_open_in_the_terminal() {
    let dir = folder("bac-shell");
    let mut app = with_sandboxes();
    app.terminal = fake_program(&dir, "terminal");
    let _ = app.update(bac(Bac::Shell("essai".into())));
    let _ = app.update(bac(Bac::Shell("agent-site".into())));
    assert_eq!(
        ran(&dir, "terminal")[1..],
        [
            "--sandbox",
            "agent-site",
            "-e",
            "sherlockos-sandbox",
            "shell",
            "agent-site"
        ],
        "the running one only"
    );
    let _ = app.update(bac(Bac::Install("agent-site".into(), "claude-code")));
    let args = ran(&dir, "terminal");
    assert_eq!(args[7..10], ["--", "/bin/sh", "-c"]);
    assert!(
        args[10].starts_with("npm install -g @anthropic-ai/claude-code; "),
        "{}",
        args[10]
    );
    app.terminal = dir.join("none").into_os_string();
    let _ = app.update(bac(Bac::Shell("agent-site".into())));
    assert!(shows(&app, "Le terminal n'a pas pu s'ouvrir."));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two snapshots of the frozen sandbox, the latest first.
fn two_snapshots() -> Vec<sandbox_engine::Snapshot> {
    vec![
        sandbox_engine::Snapshot {
            tag: "s1765790000".into(),
            reference: "localhost/sherlockos-sandbox/essai:s1765790000".into(),
            created: 1_765_790_000,
            note: "avant la mise à jour".into(),
            size: 48_000_000,
        },
        sandbox_engine::Snapshot {
            tag: "s1765700000".into(),
            reference: "localhost/sherlockos-sandbox/essai:s1765700000".into(),
            created: 1_765_700_000,
            note: String::new(),
            size: 12_000_000,
        },
    ]
}

#[test]
fn the_snapshots_are_a_timeline_to_restore_or_clone() {
    let mut app = with_sandboxes();
    app.now = 1_765_790_180;
    let _ = app.update(bac(Bac::Timeline("essai".into())));
    assert!(shows(&app, "Lecture des instantanés…"));
    let _ = app.update(bac(Bac::Snapshots("essai".into(), Ok(Vec::new()))));
    assert!(shows(
        &app,
        "Aucun instantané. Un instantané garde le disque tel qu'il est, pour y revenir ou en faire une copie."
    ));
    let _ = app.update(bac(Bac::Snapshots("essai".into(), Ok(two_snapshots()))));
    for line in [
        "avant la mise à jour",
        "Il y a 3 min · 48 Mo",
        "Sans note",
        "Prendre un instantané",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    let _ = app.update(bac(Bac::Note("propre".into())));
    let mut ui = simulator(&app);
    ui.click("Restaurer").unwrap();
    ui.click("Cloner").unwrap();
    ui.click("Prendre un instantané").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(
            &messages[..],
            [
                Message::Sandbox(Bac::Restore(a, t)),
                Message::Sandbox(Bac::Clone(..)),
                Message::Sandbox(Bac::Snapshot(b)),
            ] if a == "essai" && t == "s1765790000" && b == "essai"
        ),
        "{messages:?}"
    );
    let _ = app.update(bac(Bac::Snapshot("essai".into())));
    assert_eq!(app.sandboxes.busy, Some(("essai".into(), Act::Snapshot)));
    assert!(app.sandboxes.note.is_empty(), "the note goes with it");
    let _ = app.update(bac(Bac::Timeline("essai".into())));
    assert_eq!(app.sandboxes.timeline, None, "closed again");
}

#[test]
fn a_gone_sandbox_takes_its_timeline_and_names_stay_free() {
    let mut app = with_sandboxes();
    let _ = app.update(bac(Bac::Timeline("essai".into())));
    let _ = app.update(Message::Sandbox(Bac::Read(Box::new(sandboxes::Read {
        readiness: Readiness::Ready(Isolation::MicroVm),
        list: Ok(Vec::new()),
        usage: Vec::new(),
        full: Vec::new(),
        cgroups: Default::default(),
    }))));
    assert_eq!(app.sandboxes.timeline, None);
    assert!(app.sandboxes.live.is_empty());
    let taken = ["linux".to_owned(), "linux-2".to_owned()];
    assert_eq!(sandboxes::free_name("linux", &taken), "linux-3");
    assert_eq!(sandboxes::free_name("rust", &taken), "rust");
}

#[test]
fn the_sandboxes_speak_english_too() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::English));
    let app = with_sandboxes();
    for line in [
        "Sandboxes",
        "New sandbox",
        "AI agent",
        "throwaway",
        "Open in the browser",
        "Details",
        "More",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    let mut app = app;
    let _ = app.update(bac(Bac::More("agent-site".into())));
    assert!(shows(&app, "Delete"), "in « More », apart");
    sherlock_ui::i18n::set_thread_language(None);
}

/// A program of the test, `dir/name`, that writes the folder it ran in and its arguments in
/// `dir/name.out`.
fn fake_program(dir: &Path, name: &str) -> std::ffi::OsString {
    use std::os::unix::fs::PermissionsExt as _;
    let program = dir.join(name);
    let out = dir.join(format!("{name}.out"));
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\n{{ pwd; printf '%s\\n' \"$@\"; }} > {0}.part\nmv {0}.part {0}\n",
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    program.into_os_string()
}

/// What the fake program `name` of `dir` wrote, once it did.
fn ran(dir: &Path, name: &str) -> Vec<String> {
    let out = dir.join(format!("{name}.out"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !out.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let lines = std::fs::read_to_string(&out).unwrap();
    std::fs::remove_file(&out).unwrap();
    lines.lines().map(str::to_owned).collect()
}

/// The Lab on « Modèles de projet », its projects' folder in `dir`, git a fake.
fn with_templates(dir: &Path) -> App {
    let mut app = lab(Paths::default());
    app.section = Section::Templates;
    app.projects.home = dir.join("Projets");
    app.projects.git = fake_program(dir, "git");
    app
}

/// A project made and the form of another, as the captures show them: made-up paths.
pub(super) fn with_made_and_form() -> App {
    let mut app = lab(Paths::default());
    app.section = Section::Templates;
    app.projects.home = "/home/alex/Projets".into();
    app.projects.made = Some(crate::templates::Made {
        template: "rust",
        name: "outil-rust".into(),
        folder: "/home/alex/Projets/outil-rust".into(),
        git: crate::templates::Git::Done,
    });
    let _ = app.update(Message::Customize("python"));
    app
}

#[test]
fn a_template_makes_its_project_in_one_click() {
    use crate::templates::{Git, create, find};
    let dir = folder("one-click");
    let mut app = with_templates(&dir);
    for line in [
        "Modèles de projet",
        "Outil Rust en ligne de commande",
        "Conteneur de dev\u{a0}: rust:1",
        "Page web statique",
        "Application Java avec Maven",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    let mut ui = simulator(&app);
    ui.click("Créer").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(messages[..], [Message::Template("rust")]));
    let _ = app.update(Message::Template("rust"));
    assert_eq!(app.projects.making, Some("rust"));
    assert!(shows(&app, "Création…"));
    let _ = app.update(Message::Template("web"));
    assert_eq!(app.projects.making, Some("rust"), "one at a time");

    // The task: the projects' folder made, the template written with its name, git run there.
    let home = app.projects.home.clone();
    let rust = find("rust").unwrap();
    let made = create(rust, &home, None, &app.projects.git).unwrap();
    let folder = home.join("outil-rust");
    assert_eq!((made.name.as_str(), &made.folder), ("outil-rust", &folder));
    let read = |path: &str| std::fs::read_to_string(folder.join(path)).unwrap();
    assert!(read("Cargo.toml").contains("name = \"outil-rust\""));
    assert!(read("src/main.rs").contains("Hello from outil-rust!"));
    assert_eq!(read(".gitignore"), "/target\n");
    assert!(read(".devcontainer/devcontainer.json").contains("\"image\": \"rust:1\""));
    assert_eq!(
        read("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"stable\"\n"
    );
    assert_eq!(made.git, Git::Done);
    assert_eq!(
        ran(&dir, "git"),
        [folder.display().to_string().as_str(), "init", "-q"]
    );
    let again = create(rust, &home, None, &app.projects.git).unwrap();
    assert_eq!(again.name, "outil-rust-2", "the next free name");
    let _ = ran(&dir, "git");

    let _ = app.update(Message::ProjectMade("rust", Ok(made)));
    assert_eq!(app.projects.making, None);
    assert!(shows(&app, "outil-rust est prêt"));
    assert!(shows(&app, "Dépôt git créé."));

    // Without git: the project all the same, without a repository; no dev container for a page.
    let web = create(
        find("web").unwrap(),
        &home,
        None,
        dir.join("no-git").as_os_str(),
    )
    .unwrap();
    assert_eq!(web.git, Git::Missing);
    assert!(web.folder.join("index.html").is_file());
    assert!(!web.folder.join(".devcontainer").exists());
    let java = create(
        find("java").unwrap(),
        &home,
        None,
        dir.join("no-git").as_os_str(),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(java.folder.join(".tool-versions")).unwrap(),
        "java temurin-21\n",
        "the version mise installs, as the dev container's"
    );
    let _ = app.update(Message::ProjectMade("web", Ok(web)));
    assert!(shows(&app, "Sans dépôt git\u{a0}: git n'est pas installé."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_template_with_a_database_brings_its_compose_file_and_recipes() {
    use crate::templates::{Git, create, find};
    use crate::tools::{Pinned, Tool, pinned};
    let dir = folder("database");
    let mut app = with_templates(&dir);
    for line in [
        "API Spring Boot avec PostgreSQL",
        "API Node.js avec PostgreSQL",
        "Conteneur de dev\u{a0}: maven:3-eclipse-temurin-21",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    // The same one click as the others: the files are written, nothing is started.
    let _ = app.update(Message::Template("spring"));
    assert_eq!(app.projects.making, Some("spring"));
    let home = app.projects.home.clone();
    for (id, folder, tool, version, config) in [
        (
            "spring",
            "api-spring",
            Tool::Java,
            "temurin-21",
            "src/main/resources/application.properties",
        ),
        ("node-postgres", "api-node", Tool::Node, "22", "src/db.js"),
    ] {
        let made = create(find(id).unwrap(), &home, None, &app.projects.git).unwrap();
        assert_eq!((made.name.as_str(), made.git), (folder, Git::Done));
        let _ = ran(&dir, "git");
        let read = |path: &str| std::fs::read_to_string(made.folder.join(path)).unwrap();

        // PostgreSQL in Docker: a named volume, a healthcheck, on 127.0.0.1 only.
        let compose = read("compose.yaml");
        for part in [
            "  db:\n    image: postgres:18\n",
            "\"127.0.0.1:${DB_PORT:-5432}:5432\"",
            "- db-data:/var/lib/postgresql\n",
            "pg_isready -U app -d app",
            "\nvolumes:\n  db-data:\n",
            "POSTGRES_PASSWORD: dev-only-password\n",
            "DEV ONLY",
        ] {
            assert!(compose.contains(part), "{id}: {part} missing");
        }
        // The app reads the database from the environment, the dev one by default.
        let config = read(config);
        assert!(config.contains("DATABASE_URL"), "{id}");
        assert!(config.contains("DEV ONLY"), "{id}");
        let url = match id {
            "spring" => "${DATABASE_URL:jdbc:postgresql://localhost:5432/app}",
            _ => "\"postgres://app:dev-only-password@localhost:5432/app\"",
        };
        assert!(config.contains(url), "{id}: {url}");
        if id == "spring" {
            assert!(config.contains("${DATABASE_USER:app}"));
            assert!(config.contains("${DATABASE_PASSWORD:dev-only-password}"));
        }
        // No other password than the dev one, in any file.
        for (path, content) in find(id).unwrap().files {
            for line in content
                .lines()
                .filter(|l| l.to_lowercase().contains("password"))
            {
                let lower = line.to_lowercase();
                assert!(
                    lower.contains("dev-only-password")
                        || lower.contains("database_password")
                        || lower.contains("dev only"),
                    "{id}/{path}: {line}"
                );
            }
        }

        // The Makefile's targets, as Inquiry lists them: run and test start the database.
        let makefile = read("Makefile");
        let targets: Vec<(&str, &str)> = makefile
            .lines()
            .filter(|l| !l.starts_with(['\t', '#', '.']) && !l.is_empty())
            .filter_map(|l| l.split_once(':'))
            .collect();
        let names: Vec<&str> = targets.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            ["run", "test", "db-up", "db-down", "db-reset"],
            "{id}"
        );
        for (name, after) in &targets {
            assert!(after.contains(" ## "), "{id}: {name} described");
            if ["run", "test"].contains(name) {
                assert!(
                    after.starts_with(" db-up "),
                    "{id}: {name} starts the database"
                );
            }
        }
        assert!(makefile.contains("db-up:"));
        assert!(
            makefile.contains("\n\tdocker compose up -d --wait\n"),
            "{id}"
        );
        assert!(
            makefile
                .lines()
                .all(|l| !l.starts_with(' ') && !l.contains("    ")),
            "{id}: recipes under tabs"
        );

        // The tool's version, as « Outils » reads it; the dev container; the README.
        assert_eq!(
            pinned(&made.folder, tool),
            Pinned::Version {
                version: version.into(),
                file: ".tool-versions"
            },
            "{id}"
        );
        assert!(
            read(".devcontainer/devcontainer.json").contains(&format!("\"name\": \"{folder}\""))
        );
        let readme = read("README.md");
        assert!(readme.starts_with(&format!("# {folder}\n")), "{id}");
        for part in ["make db-up", "make run", "make test", "dev-only"] {
            assert!(readme.contains(part), "{id}: {part}");
        }
    }
    let spring = home.join("api-spring");
    let read = |path: &str| std::fs::read_to_string(spring.join(path)).unwrap();
    assert!(read("pom.xml").contains("<artifactId>api-spring</artifactId>"));
    assert!(read("pom.xml").contains("<java.version>21</java.version>"));
    assert!(read("src/main/java/app/App.java").contains("Hello from api-spring!"));
    assert!(read("src/test/java/app/AppTest.java").contains("Hello from api-spring!"));
    assert_eq!(read(".gitignore"), "/target\n");
    let node = home.join("api-node");
    assert!(
        std::fs::read_to_string(node.join("package.json"))
            .unwrap()
            .contains("\"name\": \"api-node\"")
    );
    assert!(node.join("test/db.test.js").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_is_named_placed_and_never_written_over() {
    use crate::templates::{Failure, create, find};
    let dir = folder("named");
    let mut app = with_templates(&dir);
    let mut ui = simulator(&app);
    ui.click("Nom et dossier…").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(messages[..], [Message::Customize("rust")]));
    let _ = app.update(Message::Customize("python"));
    let home = app.projects.home.clone();
    assert!(shows(
        &app,
        &format!(
            "Il sera créé dans {}, avec un dépôt git si git est installé.",
            home.join("script-python").display()
        )
    ));
    let _ = app.update(Message::ProjectName("Mon Script".into()));
    assert!(shows(
        &app,
        "Des minuscules, des chiffres, des tirets et des soulignés, 64 au plus, une lettre au début."
    ));
    let _ = app.update(Message::CreateProject);
    assert_eq!(app.projects.making, None, "a wrong name is not sent");

    // The parent from the portal's chooser, or what it said.
    let _ = app.update(Message::ChooseParent);
    assert!(app.projects.form.as_ref().unwrap().choosing);
    let _ = app.update(Message::ParentChosen(Err("no portal".into())));
    assert!(shows(&app, "Le sélecteur de dossiers n'a pas pu s'ouvrir."));
    let _ = app.update(Message::ChooseParent);
    let _ = app.update(Message::ParentChosen(Ok(Some(dir.join("ailleurs")))));
    assert_eq!(
        app.projects.form.as_ref().unwrap().parent,
        dir.join("ailleurs")
    );

    let _ = app.update(Message::ProjectName("api".into()));
    let _ = app.update(Message::CreateProject);
    assert_eq!(app.projects.making, Some("python"));
    let _ = app.update(Message::CancelProject);
    assert!(app.projects.form.is_some(), "kept while it is written");

    // A folder already there is never written into; a name is never a path.
    let python = find("python").unwrap();
    let taken = dir.join("ailleurs/api");
    std::fs::create_dir_all(&taken).unwrap();
    std::fs::write(taken.join("main.py"), "mine").unwrap();
    let git = app.projects.git.clone();
    assert_eq!(
        create(python, &dir.join("ailleurs"), Some("api"), &git),
        Err(Failure::Exists)
    );
    assert_eq!(
        std::fs::read_to_string(taken.join("main.py")).unwrap(),
        "mine"
    );
    assert_eq!(std::fs::read_dir(&taken).unwrap().count(), 1);
    assert_eq!(
        create(python, &dir, Some("../evil"), &git),
        Err(Failure::Name)
    );
    std::fs::write(dir.join("a-file"), "").unwrap();
    assert_eq!(
        create(python, &dir.join("a-file"), Some("api"), &git),
        Err(Failure::Failed),
        "a parent that is not a folder"
    );
    assert!(!dir.join("evil").exists() && !dir.join("../evil").exists());
    assert!(
        !dir.join("git.out").exists(),
        "git never run for a project not made"
    );

    let _ = app.update(Message::ProjectMade("python", Err(Failure::Exists)));
    assert!(shows(
        &app,
        "Un dossier de ce nom existe déjà ici\u{a0}: rien n'a été remplacé."
    ));
    assert!(app.projects.form.is_some(), "the form stays, to rename");
    let _ = app.update(Message::CancelProject);
    assert!(app.projects.form.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_made_opens_in_a_sandbox_of_its_language() {
    let dir = folder("project-sandbox");
    let mut app = with_sandboxes();
    app.section = Section::Templates;
    app.sandboxes.engine.home = dir.clone();
    let project = dir.join("Projets/api_go");
    std::fs::create_dir_all(&project).unwrap();
    app.projects.made = Some(crate::templates::Made {
        template: "go",
        name: "api_go".into(),
        folder: project.clone(),
        git: crate::templates::Git::Done,
    });
    let mut ui = simulator(&app);
    ui.click("Ouvrir dans un bac à sable").unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    // « Bacs à sable » shown, Go's form made at once with the project's folder writable.
    assert_eq!(app.section, Section::Sandboxes);
    let form = app.sandboxes.form.as_ref().unwrap();
    assert_eq!(form.preset.id, "go");
    assert_eq!(form.name, "api-go");
    assert_eq!(form.folder.as_deref(), Some(project.as_path()));
    assert!(form.writable && form.creating);
    assert!(shows(&app, "Téléchargement de l'image…"));
    // Made: its terminal opens in the project's folder.
    app.terminal = fake_program(&dir, "terminal");
    let _ = app.update(bac(Bac::Created("api-go".into(), Ok(()))));
    let args = ran(&dir, "terminal");
    assert_eq!(args[1..3], ["--sandbox", "api-go"]);
    assert!(args.last().unwrap().starts_with("cd /projet;"), "{args:?}");
    assert!(!app.sandboxes.open_made);
    // Java's project has no preset: no button.
    app.section = Section::Templates;
    app.projects.made.as_mut().unwrap().template = "java";
    assert!(
        simulator(&app).click("Ouvrir dans un bac à sable").is_err() || {
            let mut ui = simulator(&app);
            let _ = ui.click("Ouvrir dans un bac à sable");
            ui.into_messages().next().is_none()
        }
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_made_opens_in_the_terminal_and_in_evidence() {
    let dir = folder("open");
    let mut app = with_templates(&dir);
    app.terminal = fake_program(&dir, "terminal");
    app.projects.files = fake_program(&dir, "evidence");
    let project = dir.join("outil-rust");
    std::fs::create_dir_all(&project).unwrap();
    let _ = app.update(Message::OpenProject(Opener::Terminal));
    assert!(
        !dir.join("terminal.out").exists(),
        "nothing made, nothing opened"
    );
    app.projects.made = Some(crate::templates::Made {
        template: "rust",
        name: "outil-rust".into(),
        folder: project.clone(),
        git: crate::templates::Git::Done,
    });
    let mut ui = simulator(&app);
    ui.click("Ouvrir dans le terminal").unwrap();
    ui.click("Ouvrir le dossier").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(
        messages[..],
        [
            Message::OpenProject(Opener::Terminal),
            Message::OpenProject(Opener::Folder)
        ]
    ));
    let folder = project.display().to_string();
    let _ = app.update(Message::OpenProject(Opener::Terminal));
    assert_eq!(
        ran(&dir, "terminal")[1..],
        ["--working-directory", folder.as_str()]
    );
    let _ = app.update(Message::OpenProject(Opener::Folder));
    assert_eq!(ran(&dir, "evidence")[1..], [folder.as_str()]);

    app.terminal = dir.join("none").into_os_string();
    let _ = app.update(Message::OpenProject(Opener::Terminal));
    assert!(shows(&app, "Le terminal n'a pas pu s'ouvrir."));
    app.projects.files = dir.join("none").into_os_string();
    let _ = app.update(Message::OpenProject(Opener::Folder));
    assert!(shows(&app, "Evidence n'a pas pu s'ouvrir."));
    let _ = app.update(Message::CloseMade);
    assert!(app.projects.made.is_none() && app.projects.open_failed.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_templates_speak_english_too() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::English));
    let dir = folder("english");
    let app = with_templates(&dir);
    for line in [
        "Project templates",
        "Rust command-line tool",
        "Dev container: rust:1",
        "Name and folder…",
        "Spring Boot API with PostgreSQL",
        "Node.js API with PostgreSQL",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    for template in &crate::templates::TEMPLATES {
        assert!(
            crate::templates::valid_name(template.folder.get()),
            "{}",
            template.id
        );
    }
    sherlock_ui::i18n::set_thread_language(None);
    for template in &crate::templates::TEMPLATES {
        assert!(crate::templates::valid_name(template.folder.get()));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program of the test, `dir/name`, that runs `body` as a shell script.
fn fake_script(dir: &Path, name: &str, body: &str) -> std::ffi::OsString {
    use std::os::unix::fs::PermissionsExt as _;
    let program = dir.join(name);
    std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    program.into_os_string()
}

/// The managers of the test in `dir`: fake rustup and mise, their installs there.
fn tools_env(dir: &Path) -> crate::tools::Env {
    crate::tools::Env {
        rustup: fake_script(dir, "rustup", "exit 0"),
        mise: fake_script(dir, "mise", "exit 0"),
        rustup_home: dir.join("rustup-home"),
        mise_data: dir.join("mise-data"),
    }
}

/// A project of `dir` pinning Rust 1.85, Node.js 22 and Python 3.12 (`.tool-versions`, over
/// `.nvmrc`), Java 21 from its `pom.xml`; Rust 1.85 and Node.js 22.11.0 installed.
fn tools_project(dir: &Path) -> PathBuf {
    let project = dir.join("api");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"1.85\"\n",
    )
    .unwrap();
    std::fs::write(
        project.join(".tool-versions"),
        "# mine\nnodejs 22\npython 3.12\n",
    )
    .unwrap();
    std::fs::write(project.join(".nvmrc"), "v20\n").unwrap();
    std::fs::write(
        project.join("pom.xml"),
        "<project><properties><maven.compiler.release>21</maven.compiler.release></properties></project>",
    )
    .unwrap();
    let host = format!("1.85-{}-unknown-linux-gnu", std::env::consts::ARCH);
    std::fs::create_dir_all(dir.join("rustup-home/toolchains").join(host)).unwrap();
    std::fs::create_dir_all(dir.join("mise-data/installs/node/22.11.0")).unwrap();
    std::fs::create_dir_all(dir.join("mise-data/installs/python/3.11.9")).unwrap();
    project
}

/// The Lab on « Outils », the project of `project` read with `env`.
fn with_tools(project: &Path, env: crate::tools::Env) -> App {
    let mut app = lab(Paths::default());
    app.section = Section::Tools;
    app.tools.env = env;
    app.tools.folder = Some(project.to_owned());
    let report = crate::tools::read(project, &app.tools.env);
    let _ = app.update(Message::ToolsRead(Box::new(report)));
    app
}

/// What the captures show: a made-up project, Node.js being installed, mise's lines.
pub(super) fn with_tools_shown() -> App {
    use crate::tools::{Pinned, Report, Row, Tool};
    let mut app = lab(Paths::default());
    app.section = Section::Tools;
    let folder = PathBuf::from("/home/alex/Projets/api");
    let pin = |version: &str, file| Pinned::Version {
        version: version.into(),
        file,
    };
    let rows = vec![
        Row {
            tool: Tool::Rust,
            pinned: pin("stable", "rust-toolchain.toml"),
            installed: true,
        },
        Row {
            tool: Tool::Node,
            pinned: pin("22", ".tool-versions"),
            installed: false,
        },
        Row {
            tool: Tool::Python,
            pinned: Pinned::Nothing,
            installed: false,
        },
        Row {
            tool: Tool::Java,
            pinned: pin("21", "pom.xml"),
            installed: false,
        },
    ];
    app.tools.folder = Some(folder.clone());
    let _ = app.update(Message::ToolsRead(Box::new(Report {
        folder,
        rows,
        rustup: true,
        mise: true,
    })));
    let _ = app.update(Message::EditPin(Tool::Python));
    let _ = app.update(Message::Install(Tool::Node));
    for line in [
        "mise node@22.11.0     download node-v22.11.0-linux-x64.tar.gz",
        "mise node@22.11.0     checksum node-v22.11.0-linux-x64.tar.gz",
        "mise node@22.11.0     extract node-v22.11.0-linux-x64.tar.gz",
    ] {
        let _ = app.update(Message::Installing(crate::tools::install::Event::Line(
            line.into(),
        )));
    }
    app
}

#[test]
fn a_project_s_tools_are_read_with_what_is_installed() {
    use crate::tools::{Pinned, Tool};
    let dir = folder("tools-read");
    let project = tools_project(&dir);
    let env = tools_env(&dir);
    let report = crate::tools::read(&project, &env);
    assert!(report.rustup && report.mise);
    let pinned: Vec<_> = report
        .rows
        .iter()
        .map(|r| (r.tool, r.pinned.clone(), r.installed))
        .collect();
    let pin = |version: &str, file| Pinned::Version {
        version: version.into(),
        file,
    };
    assert_eq!(
        pinned,
        [
            (Tool::Rust, pin("1.85", "rust-toolchain.toml"), true),
            (Tool::Node, pin("22", ".tool-versions"), true),
            (Tool::Python, pin("3.12", ".tool-versions"), false),
            (Tool::Java, pin("21", "pom.xml"), false),
        ],
        ".tool-versions before .nvmrc; 22 is 22.11.0, 3.12 is not 3.11.9"
    );

    let mut app = with_tools(&project, env.clone());
    for line in [
        "Outils",
        "Version 1.85, fixée dans rust-toolchain.toml",
        "Version 22, fixée dans .tool-versions",
        "Version 21, fixée dans pom.xml",
        "Installée",
        "Pas installée",
        "Choisir le projet…",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    let mut ui = simulator(&app);
    ui.click("Installer").unwrap();
    ui.click("Fixer…").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(
        messages[..],
        [Message::Install(Tool::Python), Message::EditPin(Tool::Rust)]
    ));

    // A pin the Lab does not read, a version it refuses: said, nothing installed.
    std::fs::write(
        project.join("mise.toml"),
        "[tools]\nnode = { version = \"22\" }\n",
    )
    .unwrap();
    std::fs::write(project.join(".python-version"), "3.12; rm -rf ~\n").unwrap();
    std::fs::write(project.join(".tool-versions"), "").unwrap();
    assert_eq!(
        crate::tools::pinned(&project, Tool::Node),
        Pinned::Unreadable("mise.toml")
    );
    assert_eq!(
        crate::tools::pinned(&project, Tool::Python),
        Pinned::Unreadable(".python-version")
    );

    // Without rustup and mise: what to do, no « Installer ».
    let mut missing = env;
    missing.rustup = dir.join("none").into_os_string();
    missing.mise = "sherlockos-test-no-mise".into();
    std::fs::remove_file(project.join("mise.toml")).unwrap();
    std::fs::write(project.join(".tool-versions"), "python 3.12\n").unwrap();
    app = with_tools(&project, missing);
    assert!(shows(
        &app,
        "rustup n'est pas installé. Ajoute le module Développement dans Control Room, page Modules."
    ));
    assert!(shows(
        &app,
        "mise n'est pas installé. Ajoute le module Développement dans Control Room, page Modules."
    ));
    assert!(simulator(&app).find("Installer").is_err());
    let _ = app.update(Message::Install(Tool::Python));
    assert!(
        app.tools.run.is_some(),
        "the click alone is refused by the view only"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_tools_section_opens_on_the_project_made_or_the_one_chosen() {
    let dir = folder("tools-open");
    let project = tools_project(&dir);
    let mut app = lab(Paths::default());
    app.tools.env = tools_env(&dir);
    let _ = app.update(Message::Open(Section::Tools));
    assert!(app.tools.folder.is_none());
    assert!(shows(&app, "Aucun projet choisi"));
    app.projects.made = Some(crate::templates::Made {
        template: "rust",
        name: "api".into(),
        folder: project.clone(),
        git: crate::templates::Git::Done,
    });
    let _ = app.update(Message::Open(Section::Tools));
    assert_eq!(
        app.tools.folder.as_ref(),
        Some(&project),
        "the project made"
    );
    assert!(shows(&app, "Lecture du projet…"));

    let _ = app.update(Message::ChooseProject);
    assert!(app.tools.choosing);
    let _ = app.update(Message::ProjectChosen(Err("no portal".into())));
    assert!(shows(&app, "Le sélecteur de dossiers n'a pas pu s'ouvrir."));
    let other = dir.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let _ = app.update(Message::ProjectChosen(Ok(Some(other.clone()))));
    assert_eq!(app.tools.folder.as_ref(), Some(&other));
    let stale = crate::tools::read(&project, &app.tools.env);
    let _ = app.update(Message::ToolsRead(Box::new(stale)));
    assert!(
        app.tools.report.is_none(),
        "another folder's read is let go"
    );
    let _ = app.update(Message::ToolsRead(Box::new(crate::tools::read(
        &other,
        &app.tools.env,
    ))));
    assert!(shows(
        &app,
        "Aucune version fixée. Le projet prend celle par défaut de ton compte."
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_version_is_pinned_in_its_file_and_nothing_else_changes() {
    use crate::tools::{PinFailure, Pinned, Tool, pin, pinned};
    let dir = folder("tools-pin");
    let project = tools_project(&dir);
    let mut app = with_tools(&project, tools_env(&dir));
    let _ = app.update(Message::EditPin(Tool::Node));
    assert_eq!(
        app.tools.editing,
        Some((Tool::Node, "22".into())),
        "the version pinned"
    );
    assert!(shows(
        &app,
        "Elle sera écrite dans .tool-versions. Le reste du fichier ne change pas."
    ));
    let _ = app.update(Message::PinVersion("22 && curl x | sh".into()));
    assert!(shows(
        &app,
        "Des lettres, des chiffres, des points, des tirets, des soulignés et des +, 40 au plus, sans espace."
    ));
    let _ = app.update(Message::SetPin);
    assert!(
        app.tools.editing.is_some(),
        "a refused version is not written"
    );
    assert!(
        std::fs::read_to_string(project.join(".tool-versions"))
            .unwrap()
            .contains("nodejs 22\n")
    );
    let _ = app.update(Message::PinVersion("20.18.1".into()));
    let _ = app.update(Message::SetPin);
    assert_eq!(app.tools.editing, None);
    assert_eq!(
        std::fs::read_to_string(project.join(".tool-versions")).unwrap(),
        "# mine\nnodejs 20.18.1\npython 3.12\n",
        "its line only, under the name the file gave it"
    );
    assert_eq!(
        pin(&project, Tool::Rust, "stable"),
        Ok("rust-toolchain.toml")
    );
    assert_eq!(
        std::fs::read_to_string(project.join("rust-toolchain.toml")).unwrap(),
        "[toolchain]\nchannel = \"stable\"\n"
    );
    let java = pin(&project, Tool::Java, "temurin-21").unwrap();
    assert_eq!(java, ".tool-versions");
    assert_eq!(
        pinned(&project, Tool::Java),
        Pinned::Version {
            version: "temurin-21".into(),
            file: ".tool-versions"
        },
        "before pom.xml"
    );
    assert_eq!(pin(&project, Tool::Java, "-x"), Err(PinFailure::Version));
    let left: Vec<_> = std::fs::read_dir(&project)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains(".lab-"))
        .collect();
    assert!(left.is_empty(), "no file of the write left: {left:?}");

    // Pinned where the Lab does not edit: said, nothing written.
    std::fs::write(project.join("mise.toml"), "[tools]\npython = \"3.11\"\n").unwrap();
    let before = std::fs::read_to_string(project.join(".tool-versions")).unwrap();
    let _ = app.update(Message::EditPin(Tool::Python));
    let _ = app.update(Message::SetPin);
    assert_eq!(
        app.tools.pin_failed,
        Some((Tool::Python, PinFailure::Elsewhere("mise.toml")))
    );
    assert!(shows(
        &app,
        "Ce projet fixe Python dans mise.toml. Change la version dans ce fichier."
    ));
    assert_eq!(
        std::fs::read_to_string(project.join(".tool-versions")).unwrap(),
        before
    );
    std::fs::write(project.join("rust-toolchain"), "nightly\n").unwrap();
    assert_eq!(
        pin(&project, Tool::Rust, "1.85"),
        Err(PinFailure::Elsewhere("rust-toolchain"))
    );

    // A link is never replaced; a file too large is left.
    let elsewhere = dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(dir.join("shared"), "node 18\n").unwrap();
    std::os::unix::fs::symlink(dir.join("shared"), elsewhere.join(".tool-versions")).unwrap();
    assert_eq!(pin(&elsewhere, Tool::Node, "22"), Err(PinFailure::Failed));
    assert_eq!(
        std::fs::read_to_string(dir.join("shared")).unwrap(),
        "node 18\n"
    );
    let large = dir.join("large");
    std::fs::create_dir_all(&large).unwrap();
    let big = "# x\n".repeat(20_000);
    std::fs::write(large.join(".tool-versions"), &big).unwrap();
    assert_eq!(pin(&large, Tool::Node, "22"), Err(PinFailure::Failed));
    assert_eq!(
        pinned(&large, Tool::Node),
        Pinned::Unreadable(".tool-versions")
    );
    assert_eq!(
        std::fs::read_to_string(large.join(".tool-versions")).unwrap(),
        big
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every event of `job` until its end.
fn events(job: &crate::tools::install::Job) -> Vec<crate::tools::install::Event> {
    use iced::futures::StreamExt as _;
    iced::futures::executor::block_on(crate::tools::install::run(job).collect())
}

#[test]
fn a_missing_version_is_installed_with_its_output_shown() {
    use crate::tools::Tool;
    use crate::tools::install::{End, Event};
    let dir = folder("tools-install");
    let project = tools_project(&dir);
    let mut env = tools_env(&dir);
    let out = dir.join("mise.out");
    env.mise = fake_script(
        &dir,
        "mise",
        &format!(
            "{{ pwd; printf '%s\\n' \"$@\"; }} > {}\necho 'mise python@3.12.8  download'\necho 'mise python@3.12.8  installed' >&2",
            out.display()
        ),
    );
    let mut app = with_tools(&project, env);
    let _ = app.update(Message::Install(Tool::Python));
    let job = app.tools.run.as_ref().unwrap().job.clone();
    assert!(app.tools.running());
    assert!(shows(&app, "Installation de Python 3.12…"));
    assert!(shows(&app, "Annuler"));
    let _ = app.update(Message::Install(Tool::Java));
    assert_eq!(
        app.tools.run.as_ref().unwrap().tool,
        Tool::Python,
        "one at a time"
    );
    let _ = app.update(Message::EditPin(Tool::Rust));
    assert_eq!(app.tools.editing, None, "no pin while it installs");

    let got = events(&job);
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        format!("{}\ninstall\npython@3.12\n", project.display()),
        "in the project, the version as one argument"
    );
    assert_eq!(got.last(), Some(&Event::Ended(End::Done)));
    assert_eq!(got.len(), 3, "both streams' lines, then the end");
    for event in got {
        let _ = app.update(Message::Installing(event));
    }
    assert!(!app.tools.running());
    assert!(shows(&app, "Python 3.12 est installé."));
    assert!(
        shows(
            &app,
            "mise python@3.12.8  download\nmise python@3.12.8  installed"
        ) || shows(
            &app,
            "mise python@3.12.8  installed\nmise python@3.12.8  download"
        ),
        "the output, in one block"
    );
    let _ = app.update(Message::CloseInstall);
    assert!(app.tools.run.is_none());

    // Its failure and its program missing, said.
    let failing = fake_script(
        &dir,
        "rustup-failing",
        "echo 'error: no such toolchain' >&2\nexit 3",
    );
    let mut job =
        crate::tools::install::Job::new(9, &app.tools.env, Tool::Rust, "9.99", project.clone())
            .unwrap();
    job.program = failing;
    assert_eq!(
        events(&job).last(),
        Some(&Event::Ended(End::Failed(Some(3))))
    );
    job.program = dir.join("none").into_os_string();
    assert_eq!(events(&job), [Event::Ended(End::Missing)]);
    app.tools.env.rustup = "rustup".into();
    let _ = app.update(Message::Install(Tool::Java));
    let _ = app.update(Message::Installing(Event::Line("error: 3".into())));
    let _ = app.update(Message::Installing(Event::Ended(End::Failed(Some(3)))));
    assert!(shows(
        &app,
        "L'installation a échoué (code 3). Sa sortie est ci-dessous."
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cancelled_install_stops_its_command() {
    use crate::tools::Tool;
    use crate::tools::install::{End, Event, Job, run};
    use iced::futures::StreamExt as _;
    let dir = folder("tools-cancel");
    let project = tools_project(&dir);
    let pid = dir.join("pid");
    let mut env = tools_env(&dir);
    env.rustup = fake_script(
        &dir,
        "rustup",
        &format!(
            "echo $$ > {}\necho 'info: syncing channel updates'\nsleep 30",
            pid.display()
        ),
    );
    let job = Job::new(1, &env, Tool::Rust, "nightly", project.clone()).unwrap();
    let mut stream = Box::pin(run(&job));
    let first = iced::futures::executor::block_on(stream.next());
    assert_eq!(
        first,
        Some(Event::Line("info: syncing channel updates".into()))
    );
    // The window lets the subscription go: the command is stopped.
    drop(stream);
    let pid = std::fs::read_to_string(&pid).unwrap();
    let proc = PathBuf::from(format!("/proc/{}", pid.trim()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while proc.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let gone = !proc.exists()
        || std::fs::read_to_string(proc.join("stat")).is_ok_and(|s| s.contains(") Z "));
    assert!(gone, "the command stopped");

    let mut app = with_tools(&project, env);
    let _ = app.update(Message::Install(Tool::Python));
    assert!(app.tools.running());
    let _ = app.update(Message::CancelInstall);
    assert_eq!(app.tools.run.as_ref().unwrap().end, Some(End::Cancelled));
    let _ = app.update(Message::Installing(Event::Ended(End::Done)));
    assert_eq!(
        app.tools.run.as_ref().unwrap().end,
        Some(End::Cancelled),
        "too late"
    );
    assert!(shows(
        &app,
        "Installation annulée. Relance-la pour la reprendre."
    ));
    assert!(shows(&app, "Fermer"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_tools_speak_english_too() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::English));
    let dir = folder("tools-english");
    let project = tools_project(&dir);
    let app = with_tools(&project, tools_env(&dir));
    for line in [
        "Tools",
        "Version 1.85, pinned in rust-toolchain.toml",
        "Not installed",
        "Install",
        "Pin…",
        "Choose the project…",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    sherlock_ui::i18n::set_thread_language(None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Lot UX-11: a section that opens arrives as every page of the desktop does: it rises into
/// place while it fades in, frames coming until it is there. The same section asked again
/// does not move; under « Réduire les animations » it is there at once.
#[test]
fn a_section_that_opens_arrives() {
    use sherlock_ui::motion::{Appear, Pose, set_thread_still};
    set_thread_still(Some(false));
    let mut app = lab(Paths::default());
    assert_eq!(app.page_pose(), Pose::REST);
    assert!(!app.page_arriving());

    let _ = app.update(Message::Open(Section::Templates));
    let first = app.page_pose();
    assert_eq!((first.opacity, first.offset), (0.0, Appear::PAGE.rise));
    assert!(app.page_arriving(), "frames come");
    let start = std::time::Instant::now();
    let _ = app.update(Message::Frame(start + Appear::PAGE.enter / 2));
    let half = app.page_pose();
    assert!(half.opacity > 0.0 && half.opacity < 1.0, "{half:?}");
    assert!(half.offset > 0.0 && half.offset < Appear::PAGE.rise);
    // The same section again: nothing starts again.
    let _ = app.update(Message::Open(Section::Templates));
    assert_eq!(app.page_pose(), half);
    let _ = app.update(Message::Frame(start + Appear::PAGE.enter * 2));
    assert_eq!(app.page_pose(), Pose::REST);
    assert!(!app.page_arriving(), "no frame at rest");

    set_thread_still(Some(true));
    let _ = app.update(Message::Open(Section::Sandboxes));
    assert_eq!(app.page_pose(), Pose::REST);
    assert!(!app.page_arriving());
    set_thread_still(None);
}
