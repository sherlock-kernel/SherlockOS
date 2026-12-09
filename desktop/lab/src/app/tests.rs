//! The Lab against a fake Docker: a Unix socket of the test that answers the Engine API's
//! requests as Docker does, never the machine's. Docker missing, stopped and closed to the user
//! are said apart, each with what to do. Captures: `lab-<state>-<theme>-<size>` in
//! `target/tmp`.

use std::borrow::Cow;
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use docker_engine::{Engine, Paths, State};
use iced::{Pixels, Settings};
use iced_test::simulator::Simulator;
use sherlock_ui::color::{self, Theme};
use sherlock_ui::{theme, typography};

use super::*;

/// A folder of its own for the test `name`, empty.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lab-{}-{name}", std::process::id()));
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
            "Labels":{{"com.docker.compose.project":"shop"}}}}]"#,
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
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                header.clear();
            }
            let line = request.trim().to_owned();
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
    sherlock_ui::motion::set_reduced(true);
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
    }
    color::set_active(Theme::Dark);
}
