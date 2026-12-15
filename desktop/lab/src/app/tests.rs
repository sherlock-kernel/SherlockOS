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

use docker_engine::sandbox::{self, Change};
use docker_engine::{Action, Engine, Failure, Paths, State};
use iced::{Pixels, Settings};
use iced_test::simulator::Simulator;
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
        default_font: typography::UI,
        default_text_size: Pixels(typography::UI_SIZE),
        ..Settings::default()
    }
}

fn simulator(app: &App) -> Simulator<'_, Message> {
    Simulator::with_size(settings(), sherlock_ui::lab::WINDOW, app.view())
}

fn shows(app: &App, text: &str) -> bool {
    simulator(app).find(text).is_ok()
}

/// Writes the window's capture to `target/tmp/lab-<name>-tiny-skia.png`.
fn capture(app: &App, name: &str, size: (f32, f32)) {
    let mut ui = Simulator::with_size(settings(), size, app.view());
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
             «\u{a0}sudo gpasswd -a alex docker\u{a0}» ; déconnecte-toi ensuite, puis reconnecte-toi."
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
        let mut sandboxes = with_sandboxes();
        let _ = sandboxes.update(Message::NewSandbox);
        let _ = sandboxes.update(Message::SandboxName("essai-script".into()));
        let _ = sandboxes.update(Message::AskThrowAway(id("ba03")));
        for (name, size) in [("1080p", (1920.0, 1080.0)), ("small", (760.0, 520.0))] {
            capture(&sandboxes, &format!("sandboxes-{theme}-{name}"), size);
        }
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
fn shown() -> (App, Arc<Mutex<Vec<String>>>) {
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
    assert!(shows(&app, "Docker a refusé : port is already allocated"));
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

/// The Lab on a Docker with the two containers of `listed` and three sandboxes: the first
/// running with the network cut, the second frozen with the network, the third stopped.
fn with_sandboxes() -> App {
    let sandboxes = format!(
        r#"[{{"Id":"{}","Names":["/essai-smithay"],"Image":"debian:stable-slim","State":"running",
             "Labels":{{"org.sherlockos.lab.sandbox":"1"}},"NetworkSettings":{{"Networks":{{"none":{{}}}}}}}},
           {{"Id":"{}","Names":["/revue-api"],"Image":"node:22-slim","State":"paused",
             "Labels":{{"org.sherlockos.lab.sandbox":"1"}},"NetworkSettings":{{"Networks":{{"bridge":{{}}}}}}}},
           {{"Id":"{}","Names":["/script-inconnu"],"Image":"alpine:3","State":"exited",
             "Labels":{{"org.sherlockos.lab.sandbox":"1"}},"NetworkSettings":{{"Networks":{{}}}}}}]"#,
        id("ba01"),
        id("ba02"),
        id("ba03")
    );
    let mut all = docker_engine::containers(listed().as_bytes());
    all.extend(docker_engine::containers(sandboxes.as_bytes()));
    let mut app = lab(Paths::default());
    app.section = Section::Sandboxes;
    let _ = app.update(Message::Read(Box::new(Engine::Running {
        version: "29.1.0".into(),
        containers: all,
    })));
    app
}

#[test]
fn the_sandboxes_are_listed_apart_with_their_state_and_network() {
    let mut app = with_sandboxes();
    assert_eq!(app.listed(true).unwrap().len(), 3);
    assert_eq!(
        app.listed(false).unwrap().len(),
        2,
        "not among the containers"
    );
    for line in [
        "Bacs à sable",
        "Nouveau bac à sable",
        "essai-smithay",
        "debian:stable-slim",
        "Réseau coupé",
        "Figé",
        "Réseau ouvert",
        "script-inconnu",
        "Arrêté",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
    let mut ui = simulator(&app);
    for button in [
        "Terminal",
        "Figer",
        "Ouvrir le réseau",
        "Reprendre",
        "Couper le réseau",
        "Lancer",
    ] {
        ui.click(button).unwrap();
    }
    let messages: Vec<_> = ui.into_messages().collect();
    let (running, frozen, stopped) = (id("ba01"), id("ba02"), id("ba03"));
    assert!(matches!(
        &messages[..],
        [
            Message::Shell(a),
            Message::Change(b, Change::Freeze),
            Message::Change(c, Change::OpenNetwork),
            Message::Change(d, Change::Thaw),
            Message::Change(e, Change::CutNetwork),
            Message::Act(f, Action::Start),
        ] if *a == running && *b == running && *c == running && *d == frozen && *e == frozen
            && *f == stopped
    ));
    let _ = app.update(Message::Open(Section::Containers));
    assert!(
        !shows(&app, "essai-smithay"),
        "the containers leave them out"
    );
}

#[test]
fn a_sandbox_is_named_checked_and_made_sealed() {
    let mut app = with_sandboxes();
    let _ = app.update(Message::NewSandbox);
    assert!(!shows(&app, "Nouveau bac à sable"), "the form is open");
    assert!(shows(
        &app,
        "Il naît sans réseau et sans accès à tes fichiers. L'image est téléchargée si elle manque."
    ));
    let _ = app.update(Message::SandboxName("Essai".into()));
    assert!(shows(
        &app,
        "Des minuscules, des chiffres et des tirets, 32 au plus, sans tiret au début."
    ));
    let _ = app.update(Message::CreateSandbox);
    assert!(
        !app.form.as_ref().unwrap().creating,
        "a wrong name is not sent"
    );
    let _ = app.update(Message::SandboxName("front-next".into()));
    assert!(shows(&app, "Ce nom est déjà pris."));
    let _ = app.update(Message::CreateSandbox);
    assert!(!app.form.as_ref().unwrap().creating, "nor a taken one");
    let _ = app.update(Message::SandboxName("essai".into()));
    let _ = app.update(Message::SandboxBase("alpine:3"));
    let _ = app.update(Message::CreateSandbox);
    assert!(app.form.as_ref().unwrap().creating);
    assert!(shows(&app, "Création…"));
    let _ = app.update(Message::CancelSandbox);
    assert!(app.form.is_some(), "kept while Docker makes it");
    let _ = app.update(Message::Created(Err(Failure::Refused(
        "pull access denied".into(),
    ))));
    assert!(shows(&app, "Docker a refusé : pull access denied"));
    let _ = app.update(Message::Created(Ok(id("ba04"))));
    assert!(app.form.is_none());

    // What Docker is asked: the container made sealed, then started.
    let dir = folder("create");
    let socket = dir.join("docker.sock");
    let log = Arc::new(Mutex::new(Vec::new()));
    fake_docker(
        &socket,
        vec![
            (
                "/containers/create?name=essai".into(),
                201,
                format!(r#"{{"Id":"{}","Warnings":[]}}"#, id("ba04")),
            ),
            (
                format!("/containers/{}/start", id("ba04")),
                204,
                String::new(),
            ),
        ],
        log.clone(),
    );
    assert_eq!(
        sandbox::create(&socket, "essai", "alpine:3"),
        Ok(id("ba04"))
    );
    assert_eq!(sandbox::create(&socket, "a/../b", "alpine:3").ok(), None);
    assert_eq!(sandbox::create(&socket, "essai", "evil:latest").ok(), None);
    let log = log.lock().unwrap().clone();
    let made = sandbox::config("alpine:3", "essai").to_string();
    assert_eq!(
        log,
        [
            format!("POST /v1.41/containers/create?name=essai HTTP/1.1 {made}"),
            format!("POST /v1.41/containers/{}/start HTTP/1.1", id("ba04")),
        ],
        "a wrong name or image never sent"
    );

    // An image missing is pulled; Docker says its failure in the pull's lines.
    let socket = dir.join("pull.sock");
    let log = Arc::new(Mutex::new(Vec::new()));
    fake_docker(
        &socket,
        vec![(
            "/images/create?fromImage=alpine&tag=3".into(),
            200,
            "{\"status\":\"Pulling\"}\n{\"error\":\"pull access denied\"}\n".into(),
        )],
        log.clone(),
    );
    assert_eq!(
        sandbox::create(&socket, "essai", "alpine:3"),
        Err(Failure::Refused("pull access denied".into()))
    );
    assert_eq!(log.lock().unwrap().len(), 2, "made, pulled, not made again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sandbox_is_frozen_cut_and_thrown_away_once_confirmed() {
    let mut app = with_sandboxes();
    let (running, frozen) = (id("ba01"), id("ba02"));
    for (which, change) in [
        (&running, Change::Thaw),
        (&running, Change::CutNetwork),
        (&frozen, Change::Freeze),
        (&frozen, Change::OpenNetwork),
        (&running, Change::ThrowAway),
    ] {
        let _ = app.update(Message::Change(which.clone(), change));
        assert_eq!(
            app.busy, None,
            "{change:?} does not fit, or is not confirmed"
        );
    }
    let _ = app.update(Message::AskThrowAway(running.clone()));
    assert!(shows(
        &app,
        "Jeter essai-smithay et tout ce qu'il contient ?"
    ));
    let mut ui = simulator(&app);
    ui.click("Annuler").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(messages[..], [Message::CancelThrowAway]));
    let _ = app.update(Message::Change(running.clone(), Change::ThrowAway));
    assert_eq!(app.busy.as_deref(), Some(running.as_str()), "confirmed");
    let _ = app.update(Message::Change(frozen.clone(), Change::Thaw));
    assert_eq!(app.busy.as_deref(), Some(running.as_str()), "one at a time");
    let _ = app.update(Message::Changed(running.clone(), Err(Failure::Silent)));
    assert!((app.busy.is_none() && app.confirm.is_none()));
    assert!(shows(
        &app,
        "Docker n'a pas répondu à temps. Réessaie dans un instant."
    ));

    // What Docker is asked for each.
    let dir = folder("change");
    let socket = dir.join("docker.sock");
    let log = Arc::new(Mutex::new(Vec::new()));
    let ok = |path: String, status| (path, status, String::new());
    fake_docker(
        &socket,
        vec![
            ok(format!("/containers/{running}/pause"), 204),
            ok(format!("/containers/{running}/unpause"), 204),
            ok("/networks/bridge/connect".into(), 200),
            ok("/networks/bridge/disconnect".into(), 200),
            ok(format!("/containers/{running}?v=1&force=1"), 204),
        ],
        log.clone(),
    );
    for change in [
        Change::Freeze,
        Change::Thaw,
        Change::OpenNetwork,
        Change::CutNetwork,
        Change::ThrowAway,
    ] {
        assert_eq!(
            sandbox::change(&socket, &running, change),
            Ok(()),
            "{change:?}"
        );
    }
    assert_eq!(
        sandbox::change(&socket, "../x", Change::ThrowAway),
        Err(Failure::Gone),
        "never sent"
    );
    let (attach, detach) = (
        format!(r#"{{"Container":"{running}"}}"#),
        format!(r#"{{"Container":"{running}","Force":true}}"#),
    );
    assert_eq!(
        *log.lock().unwrap(),
        [
            format!("POST /v1.41/containers/{running}/pause HTTP/1.1"),
            format!("POST /v1.41/containers/{running}/unpause HTTP/1.1"),
            format!("POST /v1.41/networks/none/disconnect HTTP/1.1 {detach}"),
            format!("POST /v1.41/networks/bridge/connect HTTP/1.1 {attach}"),
            format!("POST /v1.41/networks/bridge/disconnect HTTP/1.1 {detach}"),
            format!("DELETE /v1.41/containers/{running}?v=1&force=1 HTTP/1.1"),
        ],
        "made in none: left first, then the bridge joined; thrown away with its volumes"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_running_sandbox_s_shell_opens_in_the_terminal() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = folder("shell");
    let out = dir.join("args");
    let terminal = dir.join("terminal");
    std::fs::write(
        &terminal,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > {}.part\nmv {0}.part {0}\n",
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&terminal, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut app = with_sandboxes();
    app.terminal = terminal.into_os_string();
    let _ = app.update(Message::Shell(id("ba02")));
    let _ = app.update(Message::Shell(id("ba01")));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !out.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let args = std::fs::read_to_string(&out).unwrap();
    let running = id("ba01");
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "--sandbox",
            "essai-smithay",
            "-e",
            "docker",
            "exec",
            "-it",
            running.as_str(),
            "sh"
        ],
        "the running one only, by Docker's id"
    );
    app.terminal = dir.join("none").into_os_string();
    let _ = app.update(Message::Shell(running));
    assert!(shows(&app, "Le terminal n'a pas pu s'ouvrir."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sandboxes_speak_english_too() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::English));
    let app = with_sandboxes();
    for line in [
        "Sandboxes",
        "New sandbox",
        "Network cut",
        "Frozen",
        "Throw away",
    ] {
        assert!(shows(&app, line), "{line} missing");
    }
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
fn with_made_and_form() -> App {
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
        "Conteneur de dev : rust:1",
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
    assert!(shows(&app, "Sans dépôt git : git n'est pas installé."));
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
        "Conteneur de dev : maven:3-eclipse-temurin-21",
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
        "Un dossier de ce nom existe déjà ici : rien n'a été remplacé."
    ));
    assert!(app.projects.form.is_some(), "the form stays, to rename");
    let _ = app.update(Message::CancelProject);
    assert!(app.projects.form.is_none());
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
fn with_tools_shown() -> App {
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
