//! The desktop's players on the phone (lot AN-07b): fake MPRIS players on a private bus, the
//! fake phone paired, asking for them and pressing their buttons as KDE Connect's Android
//! application does.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use android_link::media;
use android_link::players::{self, Players};
use android_link::vault::Memory;
use common::Bus;
use common::fake::{LOOPBACK, Phone, Running, pair};
use kdeconnect::tls::Expected;
use kdeconnect::{Link, Packet};
use serde_json::{Map, Value as Json, json};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

type Calls = Arc<Mutex<Vec<String>>>;

struct Root {
    identity: &'static str,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    #[zbus(property)]
    fn identity(&self) -> String {
        self.identity.into()
    }
}

/// A player of the desktop: what it plays, and what it was asked.
struct Player {
    calls: Calls,
    playing: bool,
    volume: f64,
    art: String,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play_pause(&self) {
        self.calls.lock().unwrap().push("PlayPause".into());
    }
    fn next(&self) {
        self.calls.lock().unwrap().push("Next".into());
    }
    fn seek(&self, offset: i64) {
        self.calls.lock().unwrap().push(format!("Seek {offset}"));
    }
    #[zbus(property)]
    fn playback_status(&self) -> String {
        if self.playing { "Playing" } else { "Paused" }.into()
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let mut map = HashMap::new();
        let mut put = |key: &str, value: Value<'_>| {
            map.insert(key.to_owned(), OwnedValue::try_from(value).unwrap());
        };
        put("xesam:title", Value::from("Clair de lune"));
        put("xesam:artist", Value::from(vec!["Claude Debussy"]));
        put("xesam:album", Value::from("Suite bergamasque"));
        put("mpris:length", Value::from(300_000_000i64));
        put("mpris:artUrl", Value::from(self.art.as_str()));
        map
    }
    #[zbus(property)]
    fn position(&self) -> i64 {
        42_000_000
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.volume
    }
    #[zbus(property)]
    fn set_volume(&mut self, volume: f64) {
        self.volume = volume;
        self.calls.lock().unwrap().push(format!("Volume {volume}"));
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }
}

/// A player on its own connection, under `name`.
fn serve(
    bus: &Bus,
    name: &str,
    identity: &'static str,
    art: &str,
    calls: &Calls,
) -> zbus::Connection {
    let connection = bus.connect();
    let player = Player {
        calls: calls.clone(),
        playing: true,
        volume: 0.5,
        art: art.to_owned(),
    };
    zbus::block_on(async {
        connection
            .object_server()
            .at(players::PATH, Root { identity })
            .await
            .unwrap();
        connection
            .object_server()
            .at(players::PATH, player)
            .await
            .unwrap();
        connection.request_name(name).await.unwrap();
    });
    connection
}

/// The next `kdeconnect.mpris` packet the phone gets.
fn next(link: &mut Link) -> Packet {
    loop {
        let packet = Phone::receive(link);
        if packet.kind == media::MPRIS {
            return packet;
        }
    }
}

/// The next player list the phone gets.
fn list(link: &mut Link) -> Vec<String> {
    loop {
        let packet = next(link);
        if let Some(list) = packet.body.get("playerList") {
            assert_eq!(
                packet.body.get("supportAlbumArtPayload"),
                Some(&json!(true))
            );
            return serde_json::from_value(list.clone()).unwrap();
        }
    }
}

fn ask(link: &mut Link, body: Json) {
    link.send(&Packet::with(media::REQUEST, body)).unwrap();
}

fn calls_until(calls: &Calls, n: usize) -> Vec<String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let now = calls.lock().unwrap().clone();
        if now.len() >= n {
            return now;
        }
        assert!(std::time::Instant::now() < deadline, "calls: {now:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_desktops_players_are_on_the_phone_and_obey_it() {
    let bus = Bus::start("players");
    let calls = Calls::default();
    let dir = std::env::temp_dir().join(format!("android-covers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cover = dir.join("pochette bergamasque.png");
    let png = b"\x89PNG\r\n\x1a\n a cover".to_vec();
    std::fs::write(&cover, &png).unwrap();
    let art = format!("file://{}", cover.to_string_lossy().replace(' ', "%20"));
    let _rhythmbox = serve(
        &bus,
        "org.mpris.MediaPlayer2.rhythmbox",
        "Rhythmbox",
        &art,
        &calls,
    );
    // The phone's own player, put on the session by `media`: never sent back to it.
    let _phones = serve(
        &bus,
        "org.mpris.MediaPlayer2.kdeconnect_0123456789abcdef0123456789abcdef",
        "Spotify (Galaxy S24)",
        "",
        &Calls::default(),
    );
    let address = bus.address.clone();
    let connect: players::Connect = Box::new(move || {
        zbus::block_on(
            zbus::connection::Builder::address(address.as_str())?
                .method_timeout(Duration::from_secs(2))
                .build(),
        )
    });
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        42_200..=42_250,
        vec![Box::new(Players::new(connect, LOOPBACK, 42_260..=42_290))],
    );
    let (mut link, computer) = pair(&running, &phone, &vault);

    // Linked: the list, without the phone's own player.
    assert_eq!(list(&mut link), ["Rhythmbox"]);
    ask(&mut link, json!({"requestPlayerList": true}));
    assert_eq!(list(&mut link), ["Rhythmbox"]);

    // What plays, as the Android application asks for it.
    ask(
        &mut link,
        json!({"player": "Rhythmbox", "requestNowPlaying": true, "requestVolume": true}),
    );
    let now = next(&mut link).body;
    let want: Map<String, Json> = serde_json::from_value(json!({
        "player": "Rhythmbox", "title": "Clair de lune", "artist": "Claude Debussy",
        "album": "Suite bergamasque", "albumArtUrl": art, "url": "", "length": 300_000,
        "pos": 42_000, "isPlaying": true, "canPlay": true, "canPause": true,
        "canGoNext": true, "canGoPrevious": false, "canSeek": true, "volume": 50,
    }))
    .unwrap();
    assert_eq!(now, want);

    // Its buttons; an action that is not a button is not called.
    ask(
        &mut link,
        json!({"player": "Rhythmbox", "action": "PlayPause"}),
    );
    ask(&mut link, json!({"player": "Rhythmbox", "action": "Quit"}));
    ask(&mut link, json!({"player": "Rhythmbox", "action": "Next"}));
    ask(&mut link, json!({"player": "Rhythmbox", "setVolume": 180}));
    ask(&mut link, json!({"player": "Rhythmbox", "Seek": 5_000_000}));
    ask(
        &mut link,
        json!({"player": "Rhythmbox", "SetPosition": 60_000}),
    );
    assert_eq!(
        calls_until(&calls, 5),
        [
            "PlayPause",
            "Next",
            "Volume 1",
            "Seek 5000000",
            "Seek 18000000"
        ]
    );

    // A change of the player reaches the phone.
    zbus::block_on(async {
        let iface = _rhythmbox
            .object_server()
            .interface::<_, Player>(players::PATH)
            .await
            .unwrap();
        let mut player = iface.get_mut().await;
        player.playing = false;
        let emitter: &SignalEmitter<'_> = iface.signal_emitter();
        player.playback_status_changed(emitter).await.unwrap();
    });
    let changed = loop {
        let packet = next(&mut link);
        if packet.body.contains_key("isPlaying") {
            break packet.body;
        }
    };
    assert_eq!(changed.get("player"), Some(&json!("Rhythmbox")));
    assert_eq!(changed.get("isPlaying"), Some(&json!(false)));
    assert_eq!(changed.get("pos"), Some(&json!(42_000)));

    // A cover the player does not show is not sent; its own is, over TLS with the pin.
    ask(
        &mut link,
        json!({"player": "Rhythmbox", "albumArtUrl": "file:///etc/passwd"}),
    );
    ask(
        &mut link,
        json!({"player": "Rhythmbox", "albumArtUrl": art}),
    );
    let offered = loop {
        let packet = next(&mut link);
        if packet.body.contains_key("transferringAlbumArt") {
            break packet;
        }
    };
    assert_eq!(offered.body.get("albumArtUrl"), Some(&json!(art)));
    assert_eq!(
        offered.payload_size,
        Some(i64::try_from(png.len()).unwrap())
    );
    let own = kdeconnect::Own::from_secret(&phone.own.to_secret()).unwrap();
    let mut fetched = Vec::new();
    let expected = Expected {
        device_id: link.identity.device_id.clone(),
        pinned: Some(computer.clone()),
    };
    kdeconnect::payload::fetch(
        std::net::SocketAddr::new(LOOPBACK, offered.payload_port.unwrap()),
        &own,
        expected,
        png.len() as u64,
        players::MAX_ART,
        &mut fetched,
    )
    .unwrap();
    assert_eq!(fetched, png);

    // Another player comes, with the same name: told apart; then it goes.
    let other = serve(
        &bus,
        "org.mpris.MediaPlayer2.rhythmbox2",
        "Rhythmbox",
        "",
        &calls,
    );
    assert_eq!(list(&mut link), ["Rhythmbox", "Rhythmbox [2]"]);
    drop(other);
    assert_eq!(list(&mut link), ["Rhythmbox"]);
    let _ = std::fs::remove_dir_all(&dir);
}
