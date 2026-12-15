//! What the media players of the session play (lot D-79), for the « En cours de lecture » card
//! of the clock's panel: every player that speaks MPRIS on the session bus
//! (`org.mpris.MediaPlayer2.*`, the names of `system_services::mpris`), its application, its
//! track, where it is in it and what it lets the card do.
//!
//! The players are read when the bar starts, then followed on their signals alone: a name that
//! comes or goes (`NameOwnerChanged`), a property that changes (`PropertiesChanged`), a jump in
//! the track (`Seeked`). Nothing polls. MPRIS never announces the position while it plays: it is
//! read again after each change of state, of rate or of track, then counted on locally from the
//! rate (`Player::position_at`).

pub mod art;
pub mod card;
pub mod dbus;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use system_services::mpris::PREFIX;
use zbus::zvariant::{OwnedValue, Value};

/// Most players followed: a browser gives one per tab that plays.
pub const MAX_PLAYERS: usize = 16;
/// Longest text kept from a player (a title, an artist), in characters.
pub const MAX_TEXT: usize = 512;
/// Longest address of a track's picture kept, in bytes: a picture written in it (`data:`)
/// within `art::MAX_BYTES`, in base64.
pub const MAX_ART_URL: usize = art::MAX_BYTES / 3 * 4 + 256;
/// Most artists kept for a track.
pub const MAX_ARTISTS: usize = 8;

/// Whether a player plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    #[default]
    Stopped,
}

impl Status {
    /// `PlaybackStatus`; anything else is stopped.
    pub fn parse(status: &str) -> Self {
        match status {
            "Playing" => Self::Playing,
            "Paused" => Self::Paused,
            _ => Self::Stopped,
        }
    }
}

/// What a player plays, from its `Metadata`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    /// `mpris:trackid`, which `SetPosition` names.
    pub id: Option<String>,
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    /// `xesam:url`: for a browser, the page that plays.
    pub url: Option<String>,
    /// `mpris:artUrl`: its picture, a `file://`, `https://` or `data:` address.
    pub art: Option<String>,
    pub length: Option<Duration>,
}

impl Track {
    /// The track of a `Metadata` dictionary. What is missing or of another type stays empty.
    pub fn from_metadata(metadata: &HashMap<String, OwnedValue>) -> Self {
        let field = |key: &str| metadata.get(key).map(|value| &**value);
        let text_of = |key: &str| field(key).and_then(text).unwrap_or_default();
        let length = field("mpris:length")
            .and_then(number)
            .filter(|us| *us > 0.0)
            .map(|us| Duration::from_micros(us as u64));
        let artists = field("xesam:artist")
            .map(texts)
            .unwrap_or_default()
            .into_iter()
            .filter(|a| !a.trim().is_empty())
            .take(MAX_ARTISTS)
            .collect();
        Self {
            id: field("mpris:trackid")
                .and_then(text)
                .filter(|t| !t.is_empty()),
            title: text_of("xesam:title"),
            artists,
            album: text_of("xesam:album"),
            url: field("xesam:url").and_then(text).filter(|t| !t.is_empty()),
            art: field("mpris:artUrl").and_then(address),
            length,
        }
    }

    /// The line under the title: the artists, else the album, else the site of the page that
    /// plays, `www.` taken off.
    pub fn subtitle(&self) -> Option<String> {
        if !self.artists.is_empty() {
            return Some(self.artists.join(", "));
        }
        if !self.album.trim().is_empty() {
            return Some(self.album.clone());
        }
        self.url.as_deref().and_then(site)
    }
}

/// The host of a web address, without `www.`: `youtube.com` for a video's page. `None` for
/// anything but `http` and `https`.
pub fn site(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?.split(':').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then(|| host.to_lowercase())
}

/// What a player lets the card do (its `Can*` properties). MPRIS says `CanControl` false makes
/// every other one false.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Can {
    pub play: bool,
    pub pause: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
    pub control: bool,
    pub raise: bool,
}

/// Properties of a player that changed, read from `GetAll` or `PropertiesChanged`: `None` for
/// those not in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    pub identity: Option<String>,
    pub desktop_entry: Option<String>,
    pub status: Option<Status>,
    pub track: Option<Track>,
    pub rate: Option<f64>,
    pub position: Option<Duration>,
    pub can_play: Option<bool>,
    pub can_pause: Option<bool>,
    pub can_next: Option<bool>,
    pub can_previous: Option<bool>,
    pub can_seek: Option<bool>,
    pub can_control: Option<bool>,
    pub can_raise: Option<bool>,
    /// The process that owns the name, from the bus daemon: its windows are the player's.
    pub pid: Option<u32>,
}

impl Changes {
    /// The properties of either interface of a player, by their names.
    pub fn read(properties: &HashMap<String, OwnedValue>) -> Self {
        let field = |key: &str| properties.get(key).map(|value| &**value);
        let flag = |key: &str| match field(key) {
            Some(Value::Bool(on)) => Some(*on),
            _ => None,
        };
        let metadata = properties.get("Metadata").map(|value| {
            let map: HashMap<String, OwnedValue> = value
                .try_clone()
                .ok()
                .and_then(|value| value.try_into().ok())
                .unwrap_or_default();
            Track::from_metadata(&map)
        });
        Self {
            identity: field("Identity").and_then(text),
            desktop_entry: field("DesktopEntry").and_then(text),
            status: field("PlaybackStatus")
                .and_then(text)
                .map(|s| Status::parse(&s)),
            track: metadata,
            rate: field("Rate").and_then(number).filter(|r| r.is_finite()),
            position: field("Position").and_then(number).map(micros),
            can_play: flag("CanPlay"),
            can_pause: flag("CanPause"),
            can_next: flag("CanGoNext"),
            can_previous: flag("CanGoPrevious"),
            can_seek: flag("CanSeek"),
            can_control: flag("CanControl"),
            can_raise: flag("CanRaise"),
            pid: None,
        }
    }

    /// Whether the position must be read again after these changes.
    pub fn moves(&self) -> bool {
        self.status.is_some() || self.rate.is_some() || self.track.is_some()
    }
}

/// A duration from MPRIS's microseconds, 0 for a negative one.
pub(crate) fn micros(us: f64) -> Duration {
    Duration::from_micros(us.max(0.0) as u64)
}

/// A text, cut at `MAX_TEXT` characters.
fn text(value: &Value<'_>) -> Option<String> {
    match value {
        Value::Str(s) => Some(s.as_str().chars().take(MAX_TEXT).collect()),
        Value::ObjectPath(path) => Some(path.as_str().chars().take(MAX_TEXT).collect()),
        Value::Value(inner) => text(inner),
        _ => None,
    }
}

/// The address of a picture, whole: `None` past `MAX_ART_URL`, where a cut one would be no
/// picture at all.
fn address(value: &Value<'_>) -> Option<String> {
    match value {
        Value::Str(s) if !s.is_empty() && s.len() <= MAX_ART_URL => Some(s.as_str().to_owned()),
        Value::Value(inner) => address(inner),
        _ => None,
    }
}

/// Texts: a list, or a single one where a list is due (some players send the artist so).
fn texts(value: &Value<'_>) -> Vec<String> {
    match value {
        Value::Array(array) => array.inner().iter().filter_map(text).collect(),
        Value::Value(inner) => texts(inner),
        other => text(other).into_iter().collect(),
    }
}

/// A number of any width: players disagree on the type of `mpris:length`.
pub(crate) fn number(value: &Value<'_>) -> Option<f64> {
    Some(match value {
        Value::U8(n) => f64::from(*n),
        Value::I16(n) => f64::from(*n),
        Value::U16(n) => f64::from(*n),
        Value::I32(n) => f64::from(*n),
        Value::U32(n) => f64::from(*n),
        Value::I64(n) => *n as f64,
        Value::U64(n) => *n as f64,
        Value::F64(n) => *n,
        Value::Value(inner) => return number(inner),
        _ => return None,
    })
}

/// A player of the session.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// Its name on the bus, `org.mpris.MediaPlayer2.…`.
    pub bus: String,
    /// The application's name, as it gives it (`Identity`): « Mozilla Firefox ».
    pub identity: String,
    /// Its desktop entry, without `.desktop` (`DesktopEntry`): `firefox`.
    pub desktop_entry: Option<String>,
    pub status: Status,
    pub track: Track,
    /// How fast it plays, 1 at the normal speed.
    pub rate: f64,
    pub can: Can,
    pub pid: Option<u32>,
    /// Where it was in the track at `at`.
    position: Duration,
    at: Instant,
    /// When it last became the one to show: higher is more recent.
    active: u64,
}

impl Player {
    fn new(bus: String, now: Instant) -> Self {
        Self {
            bus,
            identity: String::new(),
            desktop_entry: None,
            status: Status::Stopped,
            track: Track::default(),
            rate: 1.0,
            can: Can::default(),
            pid: None,
            position: Duration::ZERO,
            at: now,
            active: 0,
        }
    }

    /// The application's name: its `Identity`, else the last part of its bus name.
    pub fn name(&self) -> String {
        if !self.identity.trim().is_empty() {
            return self.identity.clone();
        }
        let rest = self.bus.strip_prefix(PREFIX).unwrap_or(&self.bus);
        rest.split('.').next().unwrap_or(rest).to_owned()
    }

    /// Where it is in the track at `now`: the last position read, and the time played since
    /// at its rate, within the track's length.
    pub fn position_at(&self, now: Instant) -> Duration {
        let mut position = self.position;
        if self.status == Status::Playing && self.rate > 0.0 {
            let played = now.saturating_duration_since(self.at).as_secs_f64() * self.rate;
            position += Duration::from_secs_f64(played.min(1e9));
        }
        match self.track.length {
            Some(length) => position.min(length),
            None => position,
        }
    }

    /// Whether the card may seek in its track: it allows it, and the track has a length.
    pub fn seekable(&self) -> bool {
        self.can.control && self.can.seek && self.track.length.is_some()
    }

    /// Takes `changes` in, at `now`. The position counted so far is kept as the new start
    /// before the state or the rate change, so that a pause holds where it was.
    fn apply(&mut self, changes: Changes, now: Instant) {
        let moved = changes.status.is_some() || changes.rate.is_some();
        if moved {
            self.position = self.position_at(now);
            self.at = now;
        }
        if let Some(identity) = changes.identity {
            self.identity = identity;
        }
        if let Some(entry) = changes.desktop_entry {
            let entry = entry.trim_end_matches(".desktop").to_owned();
            self.desktop_entry = (!entry.is_empty()).then_some(entry);
        }
        if let Some(status) = changes.status {
            self.status = status;
        }
        if let Some(rate) = changes.rate {
            self.rate = rate.max(0.0);
        }
        if let Some(track) = changes.track {
            // Another track starts at its beginning, until the position is read.
            if track.id != self.track.id || track.title != self.track.title {
                self.position = Duration::ZERO;
                self.at = now;
            }
            self.track = track;
        }
        if let Some(position) = changes.position {
            self.position = position;
            self.at = now;
        }
        let can = &mut self.can;
        for (field, change) in [
            (&mut can.play, changes.can_play),
            (&mut can.pause, changes.can_pause),
            (&mut can.next, changes.can_next),
            (&mut can.previous, changes.can_previous),
            (&mut can.seek, changes.can_seek),
            (&mut can.control, changes.can_control),
            (&mut can.raise, changes.can_raise),
        ] {
            if let Some(change) = change {
                *field = change;
            }
        }
        if changes.pid.is_some() {
            self.pid = changes.pid;
        }
    }
}

/// What the bus says of the players.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A player is there, with all its properties.
    Appeared(String, Changes),
    /// Some of its properties changed.
    Changed(String, Changes),
    /// It jumped in its track, to this position.
    Seeked(String, Duration),
    /// It left the bus.
    Vanished(String),
}

/// The players of the session, and which one the card shows.
#[derive(Debug, Clone, Default)]
pub struct Players {
    list: Vec<Player>,
    /// Counts the activations, for `Player::active`.
    clock: u64,
}

impl Players {
    /// Takes in what the bus said, at `now`.
    pub fn apply(&mut self, event: Event, now: Instant) {
        match event {
            Event::Appeared(bus, changes) => {
                self.list.retain(|p| p.bus != bus);
                if self.list.len() >= MAX_PLAYERS {
                    return;
                }
                let playing = changes.status == Some(Status::Playing);
                let mut player = Player::new(bus, now);
                player.apply(changes, now);
                if playing {
                    self.clock += 1;
                    player.active = self.clock;
                }
                self.list.push(player);
                self.list.sort_by(|a, b| a.bus.cmp(&b.bus));
            }
            Event::Changed(bus, changes) => {
                let starts = changes.status == Some(Status::Playing);
                if let Some(player) = self.list.iter_mut().find(|p| p.bus == bus) {
                    let was = player.status;
                    player.apply(changes, now);
                    if starts && was != Status::Playing {
                        self.clock += 1;
                        player.active = self.clock;
                    }
                }
            }
            Event::Seeked(bus, position) => {
                if let Some(player) = self.list.iter_mut().find(|p| p.bus == bus) {
                    player.position = position;
                    player.at = now;
                }
            }
            Event::Vanished(bus) => self.list.retain(|p| p.bus != bus),
        }
    }

    /// The players the card can show, in the order of their names: those that play or are
    /// paused. A stopped player has nothing to show.
    pub fn visible(&self) -> impl Iterator<Item = &Player> {
        self.list.iter().filter(|p| p.status != Status::Stopped)
    }

    /// The player the card shows: the one that started playing last, or was chosen last;
    /// else one that plays, else the first.
    pub fn shown(&self) -> Option<&Player> {
        self.visible().fold(None, |best: Option<&Player>, player| {
            let key = |p: &Player| (p.active, p.status == Status::Playing);
            match best {
                Some(best) if key(best) >= key(player) => Some(best),
                _ => Some(player),
            }
        })
    }

    /// The player of this bus name.
    pub fn get(&self, bus: &str) -> Option<&Player> {
        self.list.iter().find(|p| p.bus == bus)
    }

    /// The user chose this player: the card shows it until another one starts playing.
    pub fn pick(&mut self, bus: &str) {
        if let Some(player) = self.list.iter_mut().find(|p| p.bus == bus) {
            self.clock += 1;
            player.active = self.clock;
        }
    }

    /// Whether the card has something to show.
    pub fn any(&self) -> bool {
        self.visible().next().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata(entries: Vec<(&str, Value<'static>)>) -> HashMap<String, OwnedValue> {
        entries
            .into_iter()
            .map(|(k, v)| (k.to_owned(), OwnedValue::try_from(v).unwrap()))
            .collect()
    }

    #[test]
    fn a_track_reads_what_players_send_and_says_who_or_where() {
        let music = metadata(vec![
            ("mpris:trackid", Value::from("/org/mpris/track/1")),
            ("xesam:title", Value::from("Clair de lune")),
            ("xesam:artist", Value::from(vec!["Debussy", " "])),
            ("xesam:album", Value::from("Suite bergamasque")),
            ("mpris:length", Value::from(300_000_000u64)),
            ("mpris:artUrl", Value::from("file:///tmp/art.png")),
        ]);
        let track = Track::from_metadata(&music);
        assert_eq!(track.title, "Clair de lune");
        assert_eq!(track.artists, ["Debussy"]);
        assert_eq!(track.length, Some(Duration::from_secs(300)));
        assert_eq!(track.subtitle().as_deref(), Some("Debussy"));
        assert_eq!(track.id.as_deref(), Some("/org/mpris/track/1"));
        // A browser's tab: no artist, its page's site; a length in i64, an artist as one text.
        let tab = metadata(vec![
            ("xesam:title", Value::from("Une vidéo")),
            (
                "xesam:url",
                Value::from("https://www.youtube.com/watch?v=x"),
            ),
            ("mpris:length", Value::from(-5i64)),
        ]);
        let track = Track::from_metadata(&tab);
        assert_eq!(track.length, None);
        assert_eq!(track.subtitle().as_deref(), Some("youtube.com"));
        let single = metadata(vec![("xesam:artist", Value::from("Seule"))]);
        assert_eq!(Track::from_metadata(&single).artists, ["Seule"]);
        assert_eq!(site("file:///home/a.mp3"), None);
        assert_eq!(
            site("http://user@Music.Example.org:8080/x").as_deref(),
            Some("music.example.org")
        );
        // A picture written in its address is kept whole, never cut as a title is.
        let data = format!("data:image/png;base64,{}", "A".repeat(4000));
        let art = metadata(vec![("mpris:artUrl", Value::from(data.clone()))]);
        assert_eq!(
            Track::from_metadata(&art).art.as_deref(),
            Some(data.as_str())
        );
        // A title longer than the bound is cut.
        let long = metadata(vec![("xesam:title", Value::from("a".repeat(5000)))]);
        assert_eq!(Track::from_metadata(&long).title.chars().count(), MAX_TEXT);
    }

    fn changes(status: Status, title: &str) -> Changes {
        Changes {
            identity: Some(String::from("Lecteur")),
            status: Some(status),
            track: Some(Track {
                title: title.to_owned(),
                length: Some(Duration::from_secs(200)),
                ..Track::default()
            }),
            rate: Some(1.0),
            can_control: Some(true),
            can_seek: Some(true),
            ..Changes::default()
        }
    }

    #[test]
    fn the_position_counts_on_while_it_plays_and_holds_on_pause() {
        let start = Instant::now();
        let mut players = Players::default();
        let mut first = changes(Status::Playing, "Un");
        first.position = Some(Duration::from_secs(10));
        players.apply(Event::Appeared("a".into(), first), start);
        let later = start + Duration::from_secs(5);
        let player = players.shown().unwrap();
        assert_eq!(player.position_at(later), Duration::from_secs(15));
        assert!(player.seekable());
        // Paused at 15 s: it stays there.
        let paused = Changes {
            status: Some(Status::Paused),
            ..Changes::default()
        };
        players.apply(Event::Changed("a".into(), paused), later);
        let much_later = later + Duration::from_secs(60);
        let player = players.get("a").unwrap();
        assert_eq!(player.position_at(much_later), Duration::from_secs(15));
        // A jump, then twice as fast, never past the end.
        let rate = Changes {
            status: Some(Status::Playing),
            rate: Some(2.0),
            ..Changes::default()
        };
        players.apply(
            Event::Seeked("a".into(), Duration::from_secs(100)),
            much_later,
        );
        players.apply(Event::Changed("a".into(), rate), much_later);
        let player = players.get("a").unwrap();
        assert_eq!(
            player.position_at(much_later + Duration::from_secs(10)),
            Duration::from_secs(120)
        );
        assert_eq!(
            player.position_at(much_later + Duration::from_secs(1000)),
            Duration::from_secs(200)
        );
        // Another track starts from its beginning.
        let next = Changes {
            track: changes(Status::Playing, "Deux").track,
            ..Changes::default()
        };
        players.apply(Event::Changed("a".into(), next), much_later);
        assert_eq!(
            players.get("a").unwrap().position_at(much_later),
            Duration::ZERO
        );
    }

    #[test]
    fn the_card_shows_the_player_that_started_last_or_was_chosen() {
        let now = Instant::now();
        let mut players = Players::default();
        assert!(!players.any() && players.shown().is_none());
        players.apply(
            Event::Appeared("b".into(), changes(Status::Paused, "B")),
            now,
        );
        players.apply(
            Event::Appeared("a".into(), changes(Status::Paused, "A")),
            now,
        );
        players.apply(
            Event::Appeared("s".into(), changes(Status::Stopped, "S")),
            now,
        );
        // Stopped: not shown. Both paused: the first by name.
        let names: Vec<_> = players.visible().map(|p| p.bus.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(players.shown().unwrap().bus, "a");
        // « b » starts: it is shown; then « a » is chosen.
        let play = Changes {
            status: Some(Status::Playing),
            ..Changes::default()
        };
        players.apply(Event::Changed("b".into(), play.clone()), now);
        assert_eq!(players.shown().unwrap().bus, "b");
        players.pick("a");
        assert_eq!(players.shown().unwrap().bus, "a");
        // « s » starts playing: it comes first; it quits, « a » is back.
        players.apply(Event::Changed("s".into(), play), now);
        assert_eq!(players.shown().unwrap().bus, "s");
        players.apply(Event::Vanished("s".into()), now);
        assert_eq!(players.shown().unwrap().bus, "a");
    }

    #[test]
    fn a_player_without_identity_is_named_by_its_bus_name() {
        let player = Player::new(
            "org.mpris.MediaPlayer2.vlc.instance42".into(),
            Instant::now(),
        );
        assert_eq!(player.name(), "vlc");
    }
}
