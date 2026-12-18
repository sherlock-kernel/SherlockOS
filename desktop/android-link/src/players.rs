//! The desktop's players on the phone (ADR 0079, lot AN-07b), as KDE Connect's « Multimedia
//! control »: every MPRIS player of the session (a browser, Rhythmbox, Spotify…) is listed on
//! the phone with its title, artist, album, cover, position and volume, and the phone's buttons
//! drive it. The phone's own players, put on the session by `media` (`kdeconnect_<device>`),
//! are left out, as playerctld, which only relays the others.
//!
//! KDE Connect's packets (`plugins/mpriscontrol/mpriscontrolplugin.cpp` of kdeconnect-kde, the
//! desktop's side; `MprisPlugin.kt` of kdeconnect-android, the phone's):
//!
//! - from the phone, `kdeconnect.mpris.request`: `requestPlayerList`; for a `player`,
//!   `requestNowPlaying`, `requestVolume`, `action`, `Seek` (µs), `SetPosition` (ms),
//!   `setVolume` (0–100), `setLoopStatus`, `setShuffle`, `albumArtUrl` (the cover asked);
//! - to the phone, `kdeconnect.mpris`: `playerList` with `supportAlbumArtPayload`; a player's
//!   `title`, `artist`, `album`, `albumArtUrl`, `url`, `length` and `pos` (ms), `isPlaying`,
//!   `canPlay`, `canPause`, `canGoNext`, `canGoPrevious`, `canSeek`, `volume`, `loopStatus`,
//!   `shuffle`; and the cover, `transferringAlbumArt` with the file as payload.
//!
//! What the phone asks is untrusted, where kdeconnect-kde calls any method the phone names: the
//! player must be one listed, the action one of the six buttons (`Play`, `Pause`, `PlayPause`,
//! `Stop`, `Next`, `Previous`), the volume 0–100, a position within a day, the loop status one
//! of MPRIS's three. A cover is sent only if it is the player's own (`mpris:artUrl`), a local
//! file (`file://`), a regular one of 8 MiB at most, to the phone's address with its pin.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use futures_lite::StreamExt as _;
use kdeconnect::payload::Offer;
use kdeconnect::tls::Expected;
use kdeconnect::{Own, Packet};
use serde_json::{Map, Value as Json, json};
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

use crate::media::{MPRIS, REQUEST};
use crate::notifications::clean;
use crate::service::{Command, Event, Peer, Plugin};

pub const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The players' bus names start so.
const PREFIX: &str = "org.mpris.MediaPlayer2.";
/// Left out: the phones' own players (ours, and kdeconnectd's), and playerctld, a relay.
const LEFT_OUT: [&str; 2] = [
    "org.mpris.MediaPlayer2.kdeconnect",
    "org.mpris.MediaPlayer2.playerctld",
];
/// The buttons the phone may press.
pub const ACTIONS: [&str; 6] = ["Play", "Pause", "PlayPause", "Stop", "Next", "Previous"];
const LOOP_STATUSES: [&str; 3] = ["None", "Track", "Playlist"];
/// The most players listed.
pub const MAX_PLAYERS: usize = 16;
const MAX_NAME: usize = 64;
const MAX_TEXT: usize = 512;
const MAX_URL: usize = 4096;
/// The largest cover sent.
pub const MAX_ART: u64 = 8 * 1024 * 1024;
/// A position or a jump at most a day, in microseconds.
const MAX_US: i64 = 24 * 3600 * 1_000_000;

/// How the plugin reaches the session bus.
pub type Connect = crate::media::Connect;

enum Job {
    Linked(Peer),
    Packet(Peer, Packet),
    Gone(String),
    /// A bus name changed hands: the name, its new owner (empty: gone).
    Owner(String, String),
    /// A player's properties changed: its unique name, the interface, what changed.
    Changed(String, String, HashMap<String, OwnedValue>),
    /// A player jumped: its unique name, the position in microseconds.
    Seeked(String, i64),
}

/// The plugin.
pub struct Players {
    connect: Option<Connect>,
    offer_ip: IpAddr,
    offer_ports: RangeInclusive<u16>,
    jobs: Option<Sender<Job>>,
}

impl Players {
    /// `connect` gives the session bus; covers are offered on `offer_ip`, a port of
    /// `offer_ports` (the session: every address, 1739 to 1764; the tests: the loopback).
    pub fn new(connect: Connect, offer_ip: IpAddr, offer_ports: RangeInclusive<u16>) -> Players {
        Players {
            connect: Some(connect),
            offer_ip,
            offer_ports,
            jobs: None,
        }
    }

    fn job(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Plugin for Players {
    fn incoming(&self) -> &'static [&'static str] {
        &[REQUEST]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[MPRIS]
    }

    fn start(&mut self, own: Arc<Own>, events: Sender<Event>) {
        let Some(connect) = self.connect.take() else {
            return;
        };
        let (jobs, receiver) = channel();
        self.jobs = Some(jobs.clone());
        let (offer_ip, offer_ports) = (self.offer_ip, self.offer_ports.clone());
        std::thread::spawn(move || {
            let bus = match connect() {
                Ok(bus) => bus,
                Err(error) => {
                    tracing::warn!(%error, "the desktop's players are not shown on the phone");
                    return;
                }
            };
            watch(&bus, &jobs);
            let mut worker = Worker {
                bus,
                own,
                events,
                offer_ip,
                offer_ports,
                players: BTreeMap::new(),
                linked: BTreeMap::new(),
                volumes: HashMap::new(),
            };
            worker.list();
            worker.run(&receiver);
        });
    }

    fn linked(&mut self, peer: &Peer) {
        self.job(Job::Linked(peer.clone()));
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        self.job(Job::Packet(peer.clone(), packet));
    }

    fn unlinked(&mut self, device_id: &str) {
        self.job(Job::Gone(device_id.to_owned()));
    }

    fn unpaired(&mut self, device_id: &str) {
        self.job(Job::Gone(device_id.to_owned()));
    }
}

/// Whether `name` is a player the phone sees.
pub fn is_shown(name: &str) -> bool {
    name.starts_with(PREFIX) && !LEFT_OUT.iter().any(|out| name.starts_with(out))
}

/// The signals the worker follows, each stream on a thread of its own: the players that come
/// and go, and what they say changed. Subscribed before the players are listed.
fn watch(bus: &Connection, jobs: &Sender<Job>) {
    let owners = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")
        .and_then(|b| b.interface("org.freedesktop.DBus"))
        .and_then(|b| b.member("NameOwnerChanged"))
        .and_then(|b| b.arg0ns("org.mpris.MediaPlayer2"))
        .map(|b| b.build());
    let players = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(PATH)
        .map(|b| b.build());
    for rule in [owners, players] {
        let stream = rule
            .and_then(|rule| zbus::block_on(MessageStream::for_match_rule(rule, bus, Some(256))));
        let mut stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                tracing::warn!(%error, "the players' signals are not followed");
                continue;
            }
        };
        let jobs = jobs.clone();
        std::thread::spawn(move || {
            zbus::block_on(async {
                while let Some(Ok(message)) = stream.next().await {
                    if let Some(job) = signal(&message)
                        && jobs.send(job).is_err()
                    {
                        return;
                    }
                }
            });
        });
    }
}

/// A signal as a job, if it is one of those followed.
fn signal(message: &zbus::Message) -> Option<Job> {
    let header = message.header();
    let member = header.member()?.as_str().to_owned();
    let interface = header.interface()?.as_str().to_owned();
    match (interface.as_str(), member.as_str()) {
        ("org.freedesktop.DBus", "NameOwnerChanged") => {
            let (name, _old, new): (String, String, String) = message.body().deserialize().ok()?;
            Some(Job::Owner(name, new))
        }
        (PROPERTIES, "PropertiesChanged") => {
            let sender = header.sender()?.as_str().to_owned();
            let (iface, changed, _): (String, HashMap<String, OwnedValue>, Vec<String>) =
                message.body().deserialize().ok()?;
            Some(Job::Changed(sender, iface, changed))
        }
        (PLAYER, "Seeked") => {
            let sender = header.sender()?.as_str().to_owned();
            let position: i64 = message.body().deserialize().ok()?;
            Some(Job::Seeked(sender, position))
        }
        _ => None,
    }
}

/// A player of the desktop, by the name the phone sees.
struct Known {
    /// Its well-known name, `org.mpris.MediaPlayer2.…`.
    service: String,
    /// Its unique name, which signs its signals.
    owner: String,
}

fn string(value: Option<&OwnedValue>) -> Option<String> {
    value.and_then(|v| String::try_from(v.try_clone().ok()?).ok())
}

fn boolean(value: Option<&OwnedValue>) -> Option<bool> {
    value.and_then(|v| bool::try_from(v).ok())
}

fn float(value: Option<&OwnedValue>) -> Option<f64> {
    value.and_then(|v| f64::try_from(v).ok())
}

fn integer(value: Option<&OwnedValue>) -> Option<i64> {
    let value = value?;
    i64::try_from(value)
        .ok()
        .or_else(|| {
            u64::try_from(value)
                .ok()
                .map(|v| i64::try_from(v).unwrap_or(i64::MAX))
        })
        .or_else(|| i32::try_from(value).ok().map(i64::from))
}

/// The fields of MPRIS's `Metadata`, as kdeconnect-kde puts them in a packet.
pub fn metadata(body: &mut Map<String, Json>, metadata: &HashMap<String, OwnedValue>) {
    let text = |key: &str| {
        string(metadata.get(key))
            .map(|v| clean(&v, MAX_TEXT))
            .unwrap_or_default()
    };
    let mut title = text("xesam:title");
    let artists: Vec<String> = metadata
        .get("xesam:artist")
        .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default();
    let artist = clean(&artists.join(", "), MAX_TEXT);
    let mut album = text("xesam:album");
    let url = string(metadata.get("xesam:url")).unwrap_or_default();
    let art = string(metadata.get("mpris:artUrl")).unwrap_or_default();
    // A local file without its tags: its name, and its folder as the album.
    if title.is_empty()
        && artist.is_empty()
        && let Some(path) = url.strip_prefix("file://")
    {
        let path = decode(path);
        let mut parts = path.rsplit('/');
        title = clean(parts.next().unwrap_or_default(), MAX_TEXT);
        if album.is_empty() {
            album = clean(parts.next().unwrap_or_default(), MAX_TEXT);
        }
    }
    let length = integer(metadata.get("mpris:length")).map_or(-1, |us| us.clamp(0, MAX_US) / 1000);
    body.insert("title".into(), Json::from(title));
    body.insert("artist".into(), Json::from(artist));
    body.insert("album".into(), Json::from(album));
    body.insert("albumArtUrl".into(), Json::from(bounded_url(&art)));
    body.insert("length".into(), Json::from(length));
    body.insert("url".into(), Json::from(bounded_url(&url)));
}

/// An address kept whole or not at all, without control characters.
fn bounded_url(url: &str) -> String {
    if url.len() > MAX_URL || url.chars().any(char::is_control) {
        String::new()
    } else {
        url.to_owned()
    }
}

/// A percent-encoded path, decoded; what does not decode stays as it was.
pub fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| path.to_owned())
}

struct Worker {
    bus: Connection,
    own: Arc<Own>,
    events: Sender<Event>,
    offer_ip: IpAddr,
    offer_ports: RangeInclusive<u16>,
    players: BTreeMap<String, Known>,
    linked: BTreeMap<String, Peer>,
    /// The volume last told, by player: told again only when it changes.
    volumes: HashMap<String, i64>,
}

impl Worker {
    fn run(&mut self, jobs: &Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            match job {
                Job::Linked(peer) => {
                    self.send_list(&peer.id);
                    self.linked.insert(peer.id.clone(), peer);
                }
                Job::Gone(device) => {
                    self.linked.remove(&device);
                }
                Job::Packet(peer, packet) => self.request(&peer, &packet),
                Job::Owner(name, owner) => self.owner(&name, &owner),
                Job::Changed(sender, iface, changed) if iface == PLAYER => {
                    self.changed(&sender, &changed);
                }
                Job::Changed(..) => {}
                Job::Seeked(sender, position) => {
                    if let Some(name) = self.by_owner(&sender) {
                        let pos = position.clamp(0, MAX_US) / 1000;
                        self.to_all(&json!({"player": name, "pos": pos}));
                    }
                }
            }
        }
    }

    fn send(&self, device: &str, body: &Json) {
        let packet = Packet::with(MPRIS, body.clone());
        let _ = self
            .events
            .send(Event::Command(Command::Send(device.to_owned(), packet)));
    }

    fn to_all(&self, body: &Json) {
        for id in self.linked.keys() {
            self.send(id, body);
        }
    }

    fn send_list(&self, device: &str) {
        let list: Vec<&String> = self.players.keys().collect();
        self.send(
            device,
            &json!({"playerList": list, "supportAlbumArtPayload": true}),
        );
    }

    fn by_owner(&self, owner: &str) -> Option<String> {
        self.players
            .iter()
            .find(|(_, known)| known.owner == owner)
            .map(|(name, _)| name.clone())
    }

    /// The players already on the bus.
    fn list(&mut self) {
        let names: Vec<String> = zbus::block_on(self.bus.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "ListNames",
            &(),
        ))
        .ok()
        .and_then(|reply| reply.body().deserialize().ok())
        .unwrap_or_default();
        for name in names.into_iter().filter(|n| is_shown(n)) {
            self.add(&name);
        }
    }

    fn owner(&mut self, name: &str, owner: &str) {
        if !is_shown(name) {
            return;
        }
        let before = self.players.len();
        self.players.retain(|_, known| known.service != name);
        let removed = self.players.len() != before;
        if owner.is_empty() {
            if removed {
                self.list_to_all();
            }
            return;
        }
        self.add(name);
    }

    fn list_to_all(&self) {
        for id in self.linked.keys() {
            self.send_list(id);
        }
    }

    /// A player comes: named by its identity, `[2]` after the same name taken.
    fn add(&mut self, service: &str) {
        if self.players.len() >= MAX_PLAYERS
            || self.players.values().any(|known| known.service == service)
        {
            return;
        }
        let owner: Option<String> = zbus::block_on(self.bus.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetNameOwner",
            &(service,),
        ))
        .ok()
        .and_then(|reply| reply.body().deserialize().ok());
        let Some(owner) = owner else {
            return;
        };
        let identity = self
            .get(service, ROOT, "Identity")
            .and_then(|v| string(Some(&v)))
            .map(|name| clean(&name, MAX_NAME))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| clean(service.trim_start_matches(PREFIX), MAX_NAME));
        let mut name = identity.clone();
        let mut n = 2;
        while self.players.contains_key(&name) {
            name = format!("{identity} [{n}]");
            n += 1;
        }
        tracing::debug!(service, name, "a player of the desktop");
        self.players.insert(
            name,
            Known {
                service: service.to_owned(),
                owner,
            },
        );
        self.list_to_all();
    }

    fn get(&self, service: &str, iface: &str, property: &str) -> Option<OwnedValue> {
        let reply = zbus::block_on(self.bus.call_method(
            Some(service),
            PATH,
            Some(PROPERTIES),
            "Get",
            &(iface, property),
        ))
        .ok()?;
        reply.body().deserialize().ok()
    }

    fn get_all(&self, service: &str) -> HashMap<String, OwnedValue> {
        zbus::block_on(self.bus.call_method(
            Some(service),
            PATH,
            Some(PROPERTIES),
            "GetAll",
            &(PLAYER,),
        ))
        .ok()
        .and_then(|reply| reply.body().deserialize().ok())
        .unwrap_or_default()
    }

    fn set(&self, service: &str, property: &str, value: Value<'_>) {
        let set = zbus::block_on(self.bus.call_method(
            Some(service),
            PATH,
            Some(PROPERTIES),
            "Set",
            &(PLAYER, property, value),
        ));
        if let Err(error) = set {
            tracing::debug!(%error, property, "a player's property not set");
        }
    }

    fn call<B>(&self, service: &str, method: &str, body: &B)
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let called =
            zbus::block_on(
                self.bus
                    .call_method(Some(service), PATH, Some(PLAYER), method, body),
            );
        if let Err(error) = called {
            tracing::debug!(%error, method, "a player's method failed");
        }
    }

    /// What a player says changed, to every phone, as kdeconnect-kde does.
    fn changed(&mut self, sender: &str, changed: &HashMap<String, OwnedValue>) {
        let Some(name) = self.by_owner(sender) else {
            return;
        };
        let Some(service) = self.players.get(&name).map(|k| k.service.clone()) else {
            return;
        };
        let mut body = Map::new();
        if let Some(volume) = float(changed.get("Volume")) {
            let volume = (volume.clamp(0.0, 1.0) * 100.0).round() as i64;
            if self.volumes.insert(name.clone(), volume) != Some(volume) {
                body.insert("volume".into(), Json::from(volume));
            }
        }
        if let Some(Ok(map)) = changed
            .get("Metadata")
            .map(|v| v.try_clone().map(HashMap::<String, OwnedValue>::try_from))
            && let Ok(map) = map
        {
            metadata(&mut body, &map);
        }
        if let Some(status) = string(changed.get("PlaybackStatus")) {
            body.insert("isPlaying".into(), Json::from(status == "Playing"));
        }
        if let Some(status) = string(changed.get("LoopStatus"))
            && LOOP_STATUSES.contains(&status.as_str())
        {
            body.insert("loopStatus".into(), Json::from(status));
        }
        for (property, key) in [
            ("Shuffle", "shuffle"),
            ("CanPause", "canPause"),
            ("CanPlay", "canPlay"),
            ("CanGoNext", "canGoNext"),
            ("CanGoPrevious", "canGoPrevious"),
        ] {
            if let Some(value) = boolean(changed.get(property)) {
                body.insert(key.into(), Json::from(value));
            }
        }
        if let Some(rate) = float(changed.get("Rate")) {
            body.insert("rate".into(), Json::from(rate));
        }
        if body.is_empty() {
            return;
        }
        body.insert("player".into(), Json::from(name));
        // The position too, when the player can seek.
        let can_seek = self
            .get(&service, PLAYER, "CanSeek")
            .and_then(|v| bool::try_from(&v).ok())
            .unwrap_or(false);
        body.insert("canSeek".into(), Json::from(can_seek));
        if can_seek
            && let Some(us) = self
                .get(&service, PLAYER, "Position")
                .and_then(|v| integer(Some(&v)))
        {
            body.insert("pos".into(), Json::from(us.clamp(0, MAX_US) / 1000));
        }
        self.to_all(&Json::Object(body));
    }

    /// What the phone asks.
    fn request(&mut self, peer: &Peer, packet: &Packet) {
        let body = &packet.body;
        let player = body
            .get("player")
            .and_then(Json::as_str)
            .unwrap_or_default();
        if let Some(url) = body.get("albumArtUrl").and_then(Json::as_str) {
            self.send_art(peer, player, url);
            return;
        }
        let service = self.players.get(player).map(|k| k.service.clone());
        if service.is_none() || body.get("requestPlayerList").and_then(Json::as_bool) == Some(true)
        {
            self.send_list(&peer.id);
        }
        let Some(service) = service else {
            return;
        };
        if let Some(action) = body.get("action").and_then(Json::as_str) {
            match ACTIONS.iter().find(|a| **a == action) {
                Some(action) => self.call(&service, action, &()),
                None => tracing::info!(action, "an action the phone may not call"),
            }
        }
        if let Some(status) = body.get("setLoopStatus").and_then(Json::as_str)
            && LOOP_STATUSES.contains(&status)
        {
            self.set(&service, "LoopStatus", Value::from(status));
        }
        if let Some(shuffle) = body.get("setShuffle").and_then(Json::as_bool) {
            self.set(&service, "Shuffle", Value::from(shuffle));
        }
        if let Some(volume) = body.get("setVolume").and_then(Json::as_i64) {
            let volume = volume.clamp(0, 100) as f64 / 100.0;
            self.set(&service, "Volume", Value::from(volume));
        }
        if let Some(offset) = body.get("Seek").and_then(Json::as_i64) {
            self.call(&service, "Seek", &(offset.clamp(-MAX_US, MAX_US),));
        }
        if let Some(ms) = body.get("SetPosition").and_then(Json::as_i64) {
            let wanted = ms.clamp(0, MAX_US / 1000) * 1000;
            let now = self
                .get(&service, PLAYER, "Position")
                .and_then(|v| integer(Some(&v)))
                .unwrap_or(0);
            self.call(&service, "Seek", &(wanted - now,));
        }
        let mut answer = Map::new();
        if body.get("requestNowPlaying").and_then(Json::as_bool) == Some(true) {
            let all = self.get_all(&service);
            if let Some(Ok(map)) = all
                .get("Metadata")
                .map(|v| v.try_clone().map(HashMap::<String, OwnedValue>::try_from))
                && let Ok(map) = map
            {
                metadata(&mut answer, &map);
            } else {
                metadata(&mut answer, &HashMap::new());
            }
            let pos = integer(all.get("Position")).unwrap_or(0).clamp(0, MAX_US) / 1000;
            answer.insert("pos".into(), Json::from(pos));
            let playing = string(all.get("PlaybackStatus")).as_deref() == Some("Playing");
            answer.insert("isPlaying".into(), Json::from(playing));
            for (property, key) in [
                ("CanPause", "canPause"),
                ("CanPlay", "canPlay"),
                ("CanGoNext", "canGoNext"),
                ("CanGoPrevious", "canGoPrevious"),
                ("CanSeek", "canSeek"),
            ] {
                answer.insert(
                    key.into(),
                    Json::from(boolean(all.get(property)).unwrap_or(false)),
                );
            }
            if let Some(status) = string(all.get("LoopStatus"))
                && LOOP_STATUSES.contains(&status.as_str())
            {
                answer.insert("loopStatus".into(), Json::from(status));
            }
            if let Some(shuffle) = boolean(all.get("Shuffle")) {
                answer.insert("shuffle".into(), Json::from(shuffle));
            }
            if let Some(rate) = float(all.get("Rate")) {
                answer.insert("rate".into(), Json::from(rate));
            }
        }
        if body.get("requestVolume").and_then(Json::as_bool) == Some(true) {
            let volume = self
                .get(&service, PLAYER, "Volume")
                .and_then(|v| float(Some(&v)))
                .unwrap_or(1.0);
            answer.insert(
                "volume".into(),
                Json::from((volume.clamp(0.0, 1.0) * 100.0).round() as i64),
            );
        }
        if !answer.is_empty() {
            answer.insert("player".into(), Json::from(player));
            self.send(&peer.id, &Json::Object(answer));
        }
    }

    /// The cover the phone asks, if it is the player's own and a local file.
    fn send_art(&self, peer: &Peer, player: &str, url: &str) {
        let Some(known) = self.players.get(player) else {
            return;
        };
        let own_url = self
            .get(&known.service, PLAYER, "Metadata")
            .and_then(|v| HashMap::<String, OwnedValue>::try_from(v).ok())
            .and_then(|map| string(map.get("mpris:artUrl")));
        if own_url.as_deref() != Some(url) {
            tracing::info!("a cover asked that is not the player's");
            return;
        }
        let Some(path) = url
            .strip_prefix("file://")
            .map(|p| PathBuf::from(decode(p)))
        else {
            return;
        };
        let Ok(file) = File::open(&path) else {
            return;
        };
        let size = match file.metadata() {
            Ok(meta) if meta.is_file() && meta.len() <= MAX_ART => meta.len(),
            _ => return,
        };
        let Ok(offer) = Offer::listen_on(self.offer_ip, self.offer_ports.clone()) else {
            return;
        };
        let mut packet = Packet::with(
            MPRIS,
            json!({"transferringAlbumArt": true, "player": player, "albumArtUrl": url}),
        );
        packet.payload_size = i64::try_from(size).ok();
        packet.payload_port = Some(offer.port);
        let _ = self
            .events
            .send(Event::Command(Command::Send(peer.id.clone(), packet)));
        let (own, peer) = (self.own.clone(), peer.clone());
        std::thread::spawn(move || {
            let expected = Expected {
                device_id: peer.id.clone(),
                pinned: Some(peer.pin.clone()),
            };
            let mut file = file;
            if let Err(error) = offer.serve(peer.ip, &own, expected, &mut file, size) {
                tracing::debug!(%error, "a cover not sent");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phones_own_players_and_the_relay_are_left_out() {
        assert!(is_shown("org.mpris.MediaPlayer2.rhythmbox"));
        assert!(is_shown("org.mpris.MediaPlayer2.firefox.instance_1_42"));
        assert!(!is_shown("org.mpris.MediaPlayer2.kdeconnect_0a1b2c"));
        assert!(!is_shown("org.mpris.MediaPlayer2.kdeconnect.mpris_000001"));
        assert!(!is_shown("org.mpris.MediaPlayer2.playerctld"));
        assert!(!is_shown("org.freedesktop.Notifications"));
    }

    #[test]
    fn a_file_without_tags_is_named_by_its_path() {
        let mut map = HashMap::new();
        map.insert(
            "xesam:url".to_owned(),
            OwnedValue::try_from(Value::from(
                "file:///home/a/Musique/Satie/Gymnop%C3%A9die.flac",
            ))
            .unwrap(),
        );
        map.insert(
            "mpris:length".to_owned(),
            OwnedValue::try_from(Value::from(183_000_000i64)).unwrap(),
        );
        let mut body = Map::new();
        metadata(&mut body, &map);
        assert_eq!(body["title"], json!("Gymnopédie.flac"));
        assert_eq!(body["album"], json!("Satie"));
        assert_eq!(body["length"], json!(183_000));
        let mut empty = Map::new();
        metadata(&mut empty, &HashMap::new());
        assert_eq!(empty["length"], json!(-1));
    }
}
