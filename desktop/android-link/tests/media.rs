//! The phone's music as a player of the session (lot AN-07): the fake phone lists its players
//! and says what plays; `org.mpris.MediaPlayer2.kdeconnect_<device>` shows it on a private bus,
//! and its buttons go back to the phone.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use android_link::media::{self, Media};
use android_link::vault::Memory;
use common::Bus;
use common::fake::{Phone, Running, pair};
use kdeconnect::{Link, Packet};
use serde_json::json;
use zbus::zvariant::{OwnedValue, Value};

const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

/// The next packet of the media plugin the phone gets.
fn asked(link: &mut Link) -> serde_json::Map<String, serde_json::Value> {
    loop {
        let packet = Phone::receive(link);
        if packet.kind == media::REQUEST {
            return packet.body;
        }
    }
}

fn properties(client: &zbus::Connection, name: &str) -> Option<HashMap<String, OwnedValue>> {
    let reply = zbus::block_on(client.call_method(
        Some(name),
        media::PATH,
        Some("org.freedesktop.DBus.Properties"),
        "GetAll",
        &(PLAYER,),
    ))
    .ok()?;
    reply.body().deserialize().ok()
}

fn until(
    client: &zbus::Connection,
    name: &str,
    what: &str,
    wanted: impl Fn(Option<&HashMap<String, OwnedValue>>) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let now = properties(client, name);
        if wanted(now.as_ref()) {
            return;
        }
        assert!(Instant::now() < deadline, "never: {what}; last {now:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn status(props: Option<&HashMap<String, OwnedValue>>) -> Option<String> {
    String::try_from(props?.get("PlaybackStatus")?.try_clone().ok()?).ok()
}

fn title(props: Option<&HashMap<String, OwnedValue>>) -> Option<String> {
    let metadata: HashMap<String, OwnedValue> =
        HashMap::try_from(props?.get("Metadata")?.try_clone().ok()?).ok()?;
    String::try_from(metadata.get("xesam:title")?.try_clone().ok()?).ok()
}

#[test]
fn the_phones_music_is_a_player_of_the_session_and_obeys() {
    let bus = Bus::start("media");
    let client = bus.connect();
    let address = bus.address.clone();
    let connect: media::Connect = Box::new(move || {
        zbus::block_on(zbus::connection::Builder::address(address.as_str())?.build())
    });
    let vault = Memory::default();
    let phone = Phone::new();
    let running = Running::with(
        Arc::new(vault.clone()),
        phone.udp.local_addr().unwrap(),
        Arc::new(AtomicBool::new(true)),
        41_900..=41_950,
        vec![Box::new(Media::new(connect))],
    );
    let (mut link, _) = pair(&running, &phone, &vault);
    let name = media::bus_name(phone.id());

    // Linked, the computer asks for the players, then for each one's state.
    assert_eq!(
        asked(&mut link).get("requestPlayerList"),
        Some(&json!(true))
    );
    link.send(&Packet::with(
        media::MPRIS,
        json!({"playerList": ["Spotify", "YouTube Music"], "supportAlbumArtPayload": false}),
    ))
    .unwrap();
    let first = asked(&mut link);
    assert_eq!(first.get("player"), Some(&json!("Spotify")));
    assert_eq!(first.get("requestNowPlaying"), Some(&json!(true)));
    assert_eq!(
        asked(&mut link).get("player"),
        Some(&json!("YouTube Music"))
    );

    // Spotify plays: the session has a player for it.
    link.send(&Packet::with(
        media::MPRIS,
        json!({
            "player": "Spotify", "title": "Clair de lune", "artist": "Debussy",
            "album": "Suite bergamasque", "isPlaying": true, "pos": 1000, "length": 300_000,
            "volume": 40, "canPlay": true, "canPause": true, "canGoNext": true,
            "canGoPrevious": true, "canSeek": true,
        }),
    ))
    .unwrap();
    until(&client, &name, "Spotify playing", |p| {
        status(p).as_deref() == Some("Playing") && title(p).as_deref() == Some("Clair de lune")
    });
    let identity: OwnedValue = zbus::block_on(client.call_method(
        Some(name.as_str()),
        media::PATH,
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &("org.mpris.MediaPlayer2", "Identity"),
    ))
    .unwrap()
    .body()
    .deserialize()
    .unwrap();
    assert_eq!(String::try_from(identity).unwrap(), "Spotify (Galaxy S24)");

    // Its buttons go to the phone.
    let call = |method: &str| {
        zbus::block_on(client.call_method(
            Some(name.as_str()),
            media::PATH,
            Some(PLAYER),
            method,
            &(),
        ))
        .unwrap();
    };
    call("PlayPause");
    let pressed = asked(&mut link);
    assert_eq!(pressed.get("player"), Some(&json!("Spotify")));
    assert_eq!(pressed.get("action"), Some(&json!("PlayPause")));
    call("Next");
    assert_eq!(asked(&mut link).get("action"), Some(&json!("Next")));
    zbus::block_on(client.call_method(
        Some(name.as_str()),
        media::PATH,
        Some(PLAYER),
        "Seek",
        &(5_000_000i64,),
    ))
    .unwrap();
    assert_eq!(asked(&mut link).get("Seek"), Some(&json!(5_000_000)));
    zbus::block_on(client.call_method(
        Some(name.as_str()),
        media::PATH,
        Some("org.freedesktop.DBus.Properties"),
        "Set",
        &(PLAYER, "Volume", Value::from(0.75f64)),
    ))
    .unwrap();
    assert_eq!(asked(&mut link).get("setVolume"), Some(&json!(75)));

    // Paused on the phone: paused here, the same player.
    link.send(&Packet::with(
        media::MPRIS,
        json!({"player": "Spotify", "isPlaying": false}),
    ))
    .unwrap();
    until(&client, &name, "Spotify paused", |p| {
        status(p).as_deref() == Some("Paused") && title(p).as_deref() == Some("Clair de lune")
    });

    // Another player starts: it is the one shown.
    link.send(&Packet::with(
        media::MPRIS,
        json!({"player": "YouTube Music", "title": "Gymnopédie No. 1", "isPlaying": true}),
    ))
    .unwrap();
    until(&client, &name, "YouTube Music shown", |p| {
        title(p).as_deref() == Some("Gymnopédie No. 1")
    });

    // Out of reach: the player leaves the session.
    drop(link);
    until(&client, &name, "the player gone", |p| p.is_none());
}
