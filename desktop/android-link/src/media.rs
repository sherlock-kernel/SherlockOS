//! The phone's music on the desktop (ADR 0079, lot AN-07): the player the phone plays from
//! (`kdeconnect.mpris`) becomes an MPRIS player of the session, so the bar's media card, the
//! media keys and the earbuds' buttons show and drive it as any other.
//!
//! Each linked phone has one player on the bus, `org.mpris.MediaPlayer2.kdeconnect_<device>`:
//! the phone's player that plays, else the one heard last. Its buttons, its position and its
//! volume go back to the phone as `kdeconnect.mpris.request`. Out of reach or unpaired, the
//! name leaves the bus and the bar forgets it.
//!
//! Untrusted input: names and texts cleaned and bounded, at most 16 players a phone, positions
//! and lengths bounded to a day, the volume to 0–100. The phone's album art is a path on the
//! phone: not shown.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use kdeconnect::{Own, Packet};
use serde_json::{Map, Value as Json, json};
use zbus::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use crate::notifications::clean;
use crate::service::{Command, Event, Peer, Plugin};

pub const MPRIS: &str = "kdeconnect.mpris";
pub const REQUEST: &str = "kdeconnect.mpris.request";

pub const PATH: &str = "/org/mpris/MediaPlayer2";
/// The bus name's prefix of the phones' players.
pub const PREFIX: &str = "org.mpris.MediaPlayer2.kdeconnect_";
/// The most players kept per phone.
pub const MAX_PLAYERS: usize = 16;
const MAX_NAME: usize = 64;
const MAX_TEXT: usize = 512;
/// The longest track and position kept, in milliseconds.
const MAX_MS: i64 = 24 * 3600 * 1000;
const TRACK: &str = "/org/sherlockos/Android/track";

/// What a phone's player says, merged from its packets (they carry only what changed).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Milliseconds, when said.
    pub length: i64,
    pub position: i64,
    /// When the position was said: it runs on while playing.
    pub said_at: Option<Instant>,
    pub volume: u8,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
}

impl State {
    /// Merges a `kdeconnect.mpris` player packet's fields.
    pub fn merge(&mut self, body: &Map<String, Json>, now: Instant) {
        let text = |key: &str, max: usize| {
            body.get(key)
                .and_then(Json::as_str)
                .map(|value| clean(value, max))
        };
        let flag = |key: &str| body.get(key).and_then(Json::as_bool);
        let ms = |key: &str| {
            body.get(key)
                .and_then(Json::as_i64)
                .map(|v| v.clamp(0, MAX_MS))
        };
        if let Some(title) = text("title", MAX_TEXT) {
            self.title = title;
        }
        if let Some(artist) = text("artist", MAX_TEXT) {
            self.artist = artist;
        }
        if let Some(album) = text("album", MAX_TEXT) {
            self.album = album;
        }
        if let Some(playing) = flag("isPlaying") {
            self.position = self.position_at(now);
            self.said_at = Some(now);
            self.playing = playing;
        }
        if let Some(length) = ms("length") {
            self.length = length;
        }
        if let Some(position) = ms("pos") {
            self.position = position;
            self.said_at = Some(now);
        }
        if let Some(volume) = body.get("volume").and_then(Json::as_i64) {
            self.volume = u8::try_from(volume.clamp(0, 100)).unwrap_or(0);
        }
        for (key, field) in [
            ("canPlay", &mut self.can_play),
            ("canPause", &mut self.can_pause),
            ("canGoNext", &mut self.can_next),
            ("canGoPrevious", &mut self.can_previous),
            ("canSeek", &mut self.can_seek),
        ] {
            if let Some(value) = flag(key) {
                *field = value;
            }
        }
    }

    /// The position now, in milliseconds: it runs while playing, never past the length.
    pub fn position_at(&self, now: Instant) -> i64 {
        let ran = match (self.playing, self.said_at) {
            (true, Some(at)) => {
                i64::try_from(now.saturating_duration_since(at).as_millis()).unwrap_or(MAX_MS)
            }
            _ => 0,
        };
        let position = self.position.saturating_add(ran);
        if self.length > 0 {
            position.min(self.length)
        } else {
            position
        }
    }
}

/// A bus name's last element from a device id: letters, digits and `_`.
pub fn bus_name(device_id: &str) -> String {
    let element: String = device_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .map(|c| if c == '-' { '_' } else { c })
        .collect();
    format!("{PREFIX}{element}")
}

/// The root interface of MPRIS.
struct Root {
    identity: String,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {}
    fn quit(&self) {}
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> String {
        self.identity.clone()
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// The player interface of MPRIS, its commands sent to the phone.
struct Player {
    device: String,
    player: String,
    state: State,
    events: Sender<Event>,
}

impl Player {
    fn ask(&self, mut body: Map<String, Json>) {
        body.insert("player".into(), Json::from(self.player.clone()));
        let packet = Packet::new(REQUEST, body);
        let _ = self
            .events
            .send(Event::Command(Command::Send(self.device.clone(), packet)));
    }

    fn action(&self, action: &str) {
        let mut body = Map::new();
        body.insert("action".into(), Json::from(action));
        self.ask(body);
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play_pause(&self) {
        self.action("PlayPause");
    }
    fn play(&self) {
        self.action("Play");
    }
    fn pause(&self) {
        self.action("Pause");
    }
    fn stop(&self) {
        self.action("Stop");
    }
    fn next(&self) {
        self.action("Next");
    }
    fn previous(&self) {
        self.action("Previous");
    }
    /// `offset` in microseconds, as KDE Connect's `Seek`.
    fn seek(&self, offset: i64) {
        let mut body = Map::new();
        body.insert("Seek".into(), Json::from(offset));
        self.ask(body);
    }
    /// `position` in microseconds; KDE Connect's `SetPosition` is in milliseconds.
    fn set_position(&self, _track: ObjectPath<'_>, position: i64) {
        let mut body = Map::new();
        body.insert("SetPosition".into(), Json::from(position.max(0) / 1000));
        self.ask(body);
    }
    fn open_uri(&self, _uri: String) {}

    #[zbus(property)]
    fn playback_status(&self) -> String {
        if self.state.playing {
            "Playing".into()
        } else if self.state.title.is_empty() {
            "Stopped".into()
        } else {
            "Paused".into()
        }
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let mut metadata = HashMap::new();
        let mut put = |key: &str, value: Value<'_>| {
            if let Ok(value) = OwnedValue::try_from(value) {
                metadata.insert(key.to_owned(), value);
            }
        };
        if let Ok(track) = ObjectPath::try_from(TRACK) {
            put("mpris:trackid", Value::from(track));
        }
        put("xesam:title", Value::from(self.state.title.as_str()));
        if !self.state.artist.is_empty() {
            put(
                "xesam:artist",
                Value::from(vec![self.state.artist.as_str()]),
            );
        }
        if !self.state.album.is_empty() {
            put("xesam:album", Value::from(self.state.album.as_str()));
        }
        if self.state.length > 0 {
            put("mpris:length", Value::from(self.state.length * 1000));
        }
        metadata
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.state.position_at(Instant::now()) * 1000
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        f64::from(self.state.volume) / 100.0
    }
    #[zbus(property)]
    fn set_volume(&mut self, volume: f64) {
        let percent = (volume.clamp(0.0, 1.0) * 100.0).round() as i64;
        let mut body = Map::new();
        body.insert("setVolume".into(), Json::from(percent));
        self.ask(body);
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.state.can_next
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.state.can_previous
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.state.can_play
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.state.can_pause
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.state.can_seek
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// How the plugin reaches the session bus: one connection per phone, its own MPRIS name.
pub type Connect = Box<dyn Fn() -> zbus::Result<Connection> + Send>;

enum Job {
    Linked(Peer),
    Packet(Peer, Packet),
    Gone(String),
}

/// One phone: its players and the one shown.
#[derive(Default)]
struct Phone {
    players: BTreeMap<String, (State, Instant)>,
    shown: Option<(Connection, String)>,
}

/// The plugin.
pub struct Media {
    connect: Option<Connect>,
    jobs: Option<Sender<Job>>,
}

impl Media {
    pub fn new(connect: Connect) -> Media {
        Media {
            connect: Some(connect),
            jobs: None,
        }
    }

    fn job(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Plugin for Media {
    fn incoming(&self) -> &'static [&'static str] {
        &[MPRIS]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[REQUEST]
    }

    fn start(&mut self, _own: Arc<Own>, events: Sender<Event>) {
        let Some(connect) = self.connect.take() else {
            return;
        };
        let (jobs, receiver) = channel();
        self.jobs = Some(jobs);
        std::thread::spawn(move || {
            Worker {
                connect,
                events,
                phones: HashMap::new(),
            }
            .run(receiver)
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

struct Worker {
    connect: Connect,
    events: Sender<Event>,
    phones: HashMap<String, Phone>,
}

impl Worker {
    fn run(mut self, jobs: Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            match job {
                Job::Linked(peer) => {
                    self.phones.remove(&peer.id);
                    self.send(&peer.id, json!({"requestPlayerList": true}));
                }
                Job::Packet(peer, packet) => self.packet(&peer, &packet),
                Job::Gone(device) => {
                    // The connection dropped: the name leaves the bus.
                    self.phones.remove(&device);
                }
            }
        }
    }

    fn send(&self, device: &str, body: Json) {
        let packet = Packet::with(REQUEST, body);
        let _ = self
            .events
            .send(Event::Command(Command::Send(device.to_owned(), packet)));
    }

    fn packet(&mut self, peer: &Peer, packet: &Packet) {
        let now = Instant::now();
        if let Some(list) = packet.body.get("playerList").and_then(Json::as_array) {
            let names: Vec<String> = list
                .iter()
                .filter_map(Json::as_str)
                .map(|name| clean(name, MAX_NAME))
                .filter(|name| !name.is_empty())
                .take(MAX_PLAYERS)
                .collect();
            let phone = self.phones.entry(peer.id.clone()).or_default();
            phone.players.retain(|name, _| names.contains(name));
            for name in &names {
                if !phone.players.contains_key(name) {
                    phone.players.insert(
                        name.clone(),
                        (State::default(), now - Duration::from_secs(1)),
                    );
                }
            }
            for name in names {
                self.send(
                    &peer.id,
                    json!({"player": name, "requestNowPlaying": true, "requestVolume": true}),
                );
            }
        } else if let Some(name) = packet.body.get("player").and_then(Json::as_str) {
            let name = clean(name, MAX_NAME);
            let phone = self.phones.entry(peer.id.clone()).or_default();
            if name.is_empty()
                || (!phone.players.contains_key(&name) && phone.players.len() >= MAX_PLAYERS)
            {
                return;
            }
            let entry = phone
                .players
                .entry(name)
                .or_insert_with(|| (State::default(), now));
            entry.0.merge(&packet.body, now);
            entry.1 = now;
        } else {
            return;
        }
        self.show(peer);
    }

    /// Puts the phone's player that plays, else the one heard last, on the bus.
    fn show(&mut self, peer: &Peer) {
        let Some(phone) = self.phones.get_mut(&peer.id) else {
            return;
        };
        let chosen = phone
            .players
            .iter()
            .filter(|(_, (state, _))| !state.title.is_empty())
            .max_by_key(|(_, (state, heard))| (state.playing, *heard))
            .map(|(name, (state, _))| (name.clone(), state.clone()));
        let Some((name, state)) = chosen else {
            phone.shown = None;
            return;
        };
        if let Some((connection, shown)) = &phone.shown
            && *shown == name
        {
            if let Err(error) = zbus::block_on(update(connection, state)) {
                tracing::info!(%error, "the phone's player not updated");
            }
            return;
        }
        phone.shown = None;
        let player = Player {
            device: peer.id.clone(),
            player: name.clone(),
            state,
            events: self.events.clone(),
        };
        let root = Root {
            identity: format!("{name} ({})", peer.name),
        };
        match (self.connect)().and_then(|connection| {
            zbus::block_on(async {
                connection.object_server().at(PATH, root).await?;
                connection.object_server().at(PATH, player).await?;
                connection.request_name(bus_name(&peer.id)).await?;
                Ok::<_, zbus::Error>(())
            })?;
            Ok(connection)
        }) {
            Ok(connection) => phone.shown = Some((connection, name)),
            Err(error) => tracing::info!(%error, "the phone's player not on the bus"),
        }
    }
}

/// The player's new state, its properties said changed.
async fn update(connection: &Connection, state: State) -> zbus::Result<()> {
    let iface = connection
        .object_server()
        .interface::<_, Player>(PATH)
        .await?;
    let mut player = iface.get_mut().await;
    player.state = state;
    let emitter: &SignalEmitter<'_> = iface.signal_emitter();
    player.playback_status_changed(emitter).await?;
    player.metadata_changed(emitter).await?;
    player.volume_changed(emitter).await?;
    player.can_play_changed(emitter).await?;
    player.can_pause_changed(emitter).await?;
    player.can_go_next_changed(emitter).await?;
    player.can_go_previous_changed(emitter).await?;
    player.can_seek_changed(emitter).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_players_packets_are_merged_and_its_position_runs() {
        let start = Instant::now();
        let mut state = State::default();
        let body = json!({
            "player": "Spotify", "title": "Clair de lune\u{202e}", "artist": "Debussy",
            "isPlaying": true, "pos": 1000, "length": 300_000, "volume": 140,
            "canPlay": true, "canPause": true, "canGoNext": true,
        });
        state.merge(body.as_object().unwrap(), start);
        assert_eq!(state.title, "Clair de lune");
        assert_eq!(state.volume, 100);
        assert!(state.playing && state.can_next && !state.can_seek);
        assert_eq!(state.position_at(start + Duration::from_secs(2)), 3000);
        assert_eq!(state.position_at(start + Duration::from_secs(900)), 300_000);
        // Only what changed: paused, the position stays.
        let later = start + Duration::from_secs(5);
        state.merge(json!({"isPlaying": false}).as_object().unwrap(), later);
        assert!(!state.playing);
        assert_eq!(state.position_at(later + Duration::from_secs(60)), 6000);
        assert_eq!(state.title, "Clair de lune");
        state.merge(
            json!({"pos": -5, "length": i64::MAX}).as_object().unwrap(),
            later,
        );
        assert_eq!(state.position, 0);
        assert_eq!(state.length, MAX_MS);
    }

    #[test]
    fn the_bus_name_is_valid() {
        assert_eq!(
            bus_name("a1b2_c3-d4"),
            "org.mpris.MediaPlayer2.kdeconnect_a1b2_c3_d4"
        );
    }
}
