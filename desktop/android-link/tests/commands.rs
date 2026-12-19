//! The commands the phone runs (lot AN-11): the fake phone gets the list of
//! `phone-commands.conf`, none at first, again when the file changes; runs one by its name and
//! gets its output and its end; stops one; never runs a name that is not listed. Its « add a
//! command » makes the file, explained, and opens it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
mod common;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use android_link::commands::{self, Commands};
use android_link::vault::Memory;
use common::fake::{Phone, Running, pair};
use kdeconnect::{Link, Packet};
use serde_json::{Map, Value, json};

/// The next packet of the plugin the phone gets.
fn next(link: &mut Link) -> Packet {
    loop {
        let packet = Phone::receive(link);
        if packet.kind == commands::LIST || packet.kind == commands::OUTPUT {
            return packet;
        }
    }
}

/// The next output packet: a list sent again while the file was being written is passed.
fn next_output(link: &mut Link) -> Packet {
    loop {
        let packet = next(link);
        if packet.kind == commands::OUTPUT {
            return packet;
        }
    }
}

/// The list in a `kdeconnect.runcommand` packet.
fn list(packet: &Packet) -> Map<String, Value> {
    assert_eq!(packet.kind, commands::LIST, "{packet:?}");
    assert_eq!(packet.body["canAddCommand"], json!(true));
    let text = packet.body["commandList"].as_str().unwrap();
    serde_json::from_str(text).unwrap()
}

fn request(link: &mut Link, body: Value) {
    link.send(&Packet::with(commands::REQUEST, body)).unwrap();
}

/// A command's output until its end: the command, its lines and its exit code.
fn output(link: &mut Link) -> (String, Vec<String>, Vec<String>, i64) {
    let started = next_output(link);
    assert_eq!(started.body["commandStarted"], json!(true), "{started:?}");
    let command = started.body["command"].as_str().unwrap().to_owned();
    let id = started.body["id"].clone();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    loop {
        let packet = next_output(link);
        assert_eq!(packet.body["id"], id);
        if packet.body.get("commandFinished") == Some(&json!(true)) {
            let code = packet.body["exitCode"].as_i64().unwrap();
            assert_eq!(packet.body["success"], json!(code == 0));
            return (command, out, err, code);
        }
        for (key, lines) in [("stdout", &mut out), ("stderr", &mut err)] {
            let these = packet.body[key].as_array().unwrap();
            assert!(these.len() <= 5);
            lines.extend(these.iter().map(|l| l.as_str().unwrap().to_owned()));
        }
    }
}

#[test]
fn the_phone_runs_only_the_commands_listed() {
    let dir = std::env::temp_dir().join(format!("android-commands-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("config/phone-commands.conf");
    let _ = std::fs::remove_file(&file);
    let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
    let seen = opened.clone();
    let plugin = Commands::new(
        Some(file.clone()),
        dir.clone(),
        Box::new(move |path| seen.lock().unwrap().push(path.to_owned())),
    );
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        42_400..=42_450,
        vec![Box::new(plugin)],
    );
    let (mut link, _) = pair(&running, &phone, &vault);

    // None by default.
    assert!(list(&next(&mut link)).is_empty());
    // « Add a command »: the file is made, only comments, and opened.
    request(&mut link, json!({"setup": true}));
    let deadline = Instant::now() + Duration::from_secs(10);
    while opened.lock().unwrap().is_empty() {
        assert!(Instant::now() < deadline, "never opened");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(*opened.lock().unwrap(), std::slice::from_ref(&file));
    let header = std::fs::read_to_string(&file).unwrap();
    assert!(header.lines().all(|l| l.starts_with("# ")), "{header}");

    // The user lists commands: the phone gets them.
    std::fs::write(
        &file,
        format!(
            "{header}Bonjour = echo bonjour; pwd; echo oups >&2\nLignes = seq 1 12\n\
             Échec = exit 3\nAttente = sleep 30; echo jamais\n"
        ),
    )
    .unwrap();
    let listed = loop {
        let listed = list(&next(&mut link));
        if !listed.is_empty() {
            break listed;
        }
    };
    let names: Vec<&String> = listed.keys().collect();
    assert_eq!(names, ["Attente", "Bonjour", "Lignes", "Échec"]);
    assert_eq!(listed["Lignes"]["command"], json!("seq 1 12"));
    assert_eq!(listed["Lignes"]["name"], json!("Lignes"));

    // Run by its name, in the home folder; its output comes back.
    request(&mut link, json!({"key": "Bonjour"}));
    let (command, out, err, code) = output(&mut link);
    assert_eq!(command, "echo bonjour; pwd; echo oups >&2");
    assert_eq!(out, ["bonjour".to_owned(), dir.display().to_string()]);
    assert_eq!((err, code), (vec!["oups".to_owned()], 0));
    request(&mut link, json!({"key": "Lignes"}));
    let (_, out, _, _) = output(&mut link);
    assert_eq!(out, (1..=12).map(|n| n.to_string()).collect::<Vec<_>>());
    request(&mut link, json!({"key": "Échec"}));
    assert_eq!(output(&mut link).3, 3);

    // A name that is not listed, or a command line, runs nothing: the next packet is the list.
    request(&mut link, json!({"key": "echo intrus"}));
    request(&mut link, json!({"key": "Inconnue"}));
    request(&mut link, json!({"requestCommandList": true}));
    assert_eq!(list(&next(&mut link)).len(), 4);

    // Stopped by the phone: ended by SIGTERM.
    request(&mut link, json!({"key": "Attente"}));
    let started = next_output(&mut link);
    assert_eq!(started.body["commandStarted"], json!(true));
    request(&mut link, json!({"stop": true}));
    let finished = next_output(&mut link);
    assert_eq!(
        finished.body["commandFinished"],
        json!(true),
        "{finished:?}"
    );
    assert_eq!(finished.body["exitCode"], json!(128 + 15));
    assert_eq!(finished.body["success"], json!(false));
    drop(link);
    let _ = std::fs::remove_file(&file);
}
