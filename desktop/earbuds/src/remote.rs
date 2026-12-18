//! The buttons of headphones and earbuds (lot EB-11): a press, a double and a triple press of
//! AirPods, the play, next and previous buttons of any headset, sent to the session's player.
//!
//! **Why a player of our own.** A headset's buttons are AVRCP « pass-through » commands, sent to
//! the computer's AVRCP target. BlueZ answers them through a media player registered with it
//! (`org.bluez.Media1.RegisterPlayer`), and only without one makes them keys of an input device
//! (`uinput`, « AirPods (AVRCP) »). With no player registered, BlueZ's target has no playback
//! status to give: AirPods then send no « next » or « previous » at all, nor the pause of their
//! own wear detection (LibrePods' notes say the same; PipeWire's stand-in player,
//! `bluez5.dummy-avrcp-player`, is off by default, and SherlockOS runs no `mpris-proxy`). So
//! the service registers one player with each adapter, at `PATH` on the system bus:
//!
//! - its methods (`Play`, `Pause`, `PlayPause`, `Stop`, `Next`, `Previous`) go to the session's
//!   player through MPRIS, the one the media keys choose (`system_services::mpris::send`);
//!   `Stop` pauses, so that the music can go on;
//! - its properties are those of that player: `PlaybackStatus`, so that the earbuds send
//!   « pause » while it plays and « play » while it is paused, and `Metadata` (title, artists,
//!   album, length), which some headsets and cars show; it can always play, pause, go next and
//!   go back, so that BlueZ always gives the button to it.
//!
//! The service registers it again when BlueZ comes back or an adapter appears.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use futures::{FutureExt, StreamExt, stream};
use system_services::mpris::{self, Command};
use zbus::Connection;
use zbus::object_server::InterfaceRef;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

/// Where the player is served on the system bus.
pub const PATH: &str = "/org/sherlockos/earbuds/player";
/// Its name in BlueZ.
pub const IDENTITY: &str = "SherlockOS";
/// BlueZ's interface that takes players.
const MEDIA: &str = "org.bluez.Media1";
/// Bursts of the players' signals are read once, this long after the first.
const SETTLE: Duration = Duration::from_millis(150);

/// What the session plays, as the player shows it to BlueZ.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Playing {
    /// `Playing`, `Paused` or `Stopped`.
    pub status: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    /// In microseconds; 0 when unknown.
    pub length: i64,
}

impl Playing {
    /// Nothing plays: no player, or none readable.
    pub fn stopped() -> Self {
        Self {
            status: String::from("Stopped"),
            ..Self::default()
        }
    }

    /// From a player's `PlaybackStatus` and `Metadata`; a status other than MPRIS's three is
    /// `Stopped`, a field of the wrong type is left out.
    pub fn read(status: &str, metadata: &HashMap<String, OwnedValue>) -> Self {
        let text = |key: &str| {
            metadata
                .get(key)
                .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
                .unwrap_or_default()
        };
        let artists = metadata
            .get("xesam:artist")
            .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default();
        let length = metadata
            .get("mpris:length")
            .and_then(|v| match &**v {
                Value::I64(n) => Some(*n),
                Value::U64(n) => i64::try_from(*n).ok(),
                Value::I32(n) => Some(i64::from(*n)),
                Value::U32(n) => Some(i64::from(*n)),
                _ => None,
            })
            .filter(|n| *n > 0)
            .unwrap_or(0);
        let status = match status {
            "Playing" | "Paused" => status.to_owned(),
            _ => String::from("Stopped"),
        };
        Self {
            status,
            title: text("xesam:title"),
            artists,
            album: text("xesam:album"),
            length,
        }
    }

    /// MPRIS's `Metadata`, the fields known only.
    pub fn metadata(&self) -> HashMap<String, OwnedValue> {
        let mut metadata = HashMap::new();
        let mut put = |key: &str, value: Value<'_>| {
            if let Ok(value) = OwnedValue::try_from(value) {
                metadata.insert(key.to_owned(), value);
            }
        };
        if !self.title.is_empty() {
            put("xesam:title", Value::from(self.title.as_str()));
        }
        if !self.artists.is_empty() {
            put("xesam:artist", Value::from(self.artists.clone()));
        }
        if !self.album.is_empty() {
            put("xesam:album", Value::from(self.album.as_str()));
        }
        if self.length > 0 {
            put("mpris:length", Value::from(self.length));
        }
        metadata
    }
}

/// The command a button asks, for the session's player: `Stop` pauses.
pub fn command(button: Command) -> Command {
    match button {
        Command::Stop => Command::Pause,
        other => other,
    }
}

/// The player BlueZ calls.
pub struct Player {
    /// The session bus, where the players are.
    pub session: Connection,
    pub playing: Playing,
}

impl Player {
    async fn press(&self, button: Command) {
        let sent = command(button);
        match mpris::send(&self.session, sent).await {
            Ok(player) => tracing::info!(?button, %player, "a headphone button"),
            Err(problem) => tracing::info!(?button, %problem, "a headphone button, no player"),
        }
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    async fn play(&self) {
        self.press(Command::Play).await;
    }
    async fn pause(&self) {
        self.press(Command::Pause).await;
    }
    async fn play_pause(&self) {
        self.press(Command::PlayPause).await;
    }
    async fn stop(&self) {
        self.press(Command::Stop).await;
    }
    async fn next(&self) {
        self.press(Command::Next).await;
    }
    async fn previous(&self) {
        self.press(Command::Previous).await;
    }

    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.playing.status.clone()
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        self.playing.metadata()
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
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
        true
    }
}

/// What the session plays now: the player the media keys would choose, its status and what it
/// plays.
pub async fn now(session: &Connection) -> Playing {
    let Ok(players) = mpris::players(session).await else {
        return Playing::stopped();
    };
    let Some(name) = mpris::choose(&players).map(str::to_owned) else {
        return Playing::stopped();
    };
    let status = players
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, s)| s.clone())
        .unwrap_or_default();
    let metadata = mpris::property(session, &name, "Metadata")
        .await
        .and_then(|v| HashMap::<String, OwnedValue>::try_from(v).ok())
        .unwrap_or_default();
    Playing::read(&status, &metadata)
}

/// The dictionary BlueZ takes with `RegisterPlayer`.
fn properties(playing: &Playing) -> HashMap<&'static str, Value<'static>> {
    let mut map = HashMap::new();
    map.insert("PlaybackStatus", Value::from(playing.status.clone()));
    let metadata: HashMap<String, Value<'static>> = playing
        .metadata()
        .into_iter()
        .map(|(k, v)| (k, Value::from(v)))
        .collect();
    map.insert("Metadata", Value::from(metadata));
    for flag in [
        "CanControl",
        "CanPlay",
        "CanPause",
        "CanGoNext",
        "CanGoPrevious",
    ] {
        map.insert(flag, Value::from(true));
    }
    map.insert("Identity", Value::from(IDENTITY));
    map
}

/// The adapters BlueZ offers players on (`org.bluez.Media1`), by path.
pub fn adapters(objects: &crate::bluez::Objects) -> Vec<String> {
    let mut found: Vec<String> = objects
        .iter()
        .filter(|(_, interfaces)| interfaces.contains_key(MEDIA))
        .map(|(path, _)| path.to_string())
        .collect();
    found.sort();
    found
}

/// The adapters the player is registered with, and BlueZ's process then: a BlueZ started again
/// forgot them.
#[derive(Debug, Default)]
struct Registered {
    owner: Option<String>,
    adapters: HashSet<String>,
}

/// Registers the player with each adapter of BlueZ it is not registered with yet.
async fn register(system: &Connection, registered: &mut Registered, playing: &Playing) {
    let owner = match (
        zbus::fdo::DBusProxy::new(system).await,
        zbus::names::BusName::try_from("org.bluez"),
    ) {
        (Ok(dbus), Ok(name)) => dbus.get_name_owner(name).await.ok().map(|o| o.to_string()),
        _ => None,
    };
    if owner != registered.owner {
        registered.adapters.clear();
        registered.owner = owner.clone();
    }
    if owner.is_none() {
        return;
    }
    let objects = match crate::bluez::objects(system).await {
        Ok(objects) => objects,
        Err(error) => {
            tracing::debug!(%error, "BlueZ's adapters not read");
            return;
        }
    };
    let present = adapters(&objects);
    registered.adapters.retain(|a| present.contains(a));
    for adapter in present {
        if registered.adapters.contains(&adapter) {
            continue;
        }
        let Ok(path) = ObjectPath::try_from(PATH) else {
            return;
        };
        let reply = system
            .call_method(
                Some("org.bluez"),
                adapter.as_str(),
                Some(MEDIA),
                "RegisterPlayer",
                &(path, properties(playing)),
            )
            .await;
        match reply {
            Ok(_) => {
                tracing::info!(%adapter, "the headphones' buttons go to the session's player");
                registered.adapters.insert(adapter);
            }
            Err(error) => {
                tracing::warn!(%adapter, %error, "the player not registered with BlueZ");
                // Not tried again before BlueZ's next change.
                registered.adapters.insert(adapter);
            }
        }
    }
}

/// One item per change of the session's players: a player's property, a player arriving or
/// leaving.
async fn player_changes(session: &Connection) -> zbus::Result<stream::BoxStream<'static, ()>> {
    let properties = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path(mpris::PATH)?
        .build();
    let owners = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .build();
    let properties = zbus::MessageStream::for_match_rule(properties, session, None).await?;
    let owners = zbus::MessageStream::for_match_rule(owners, session, None).await?;
    let owners = owners.filter_map(|message| async move {
        let message = message.ok()?;
        let (name, _, _): (String, String, String) = message.body().deserialize().ok()?;
        name.starts_with(mpris::PREFIX).then_some(())
    });
    Ok(stream::select(properties.map(|_| ()), owners).boxed())
}

/// Serves the player on `system`, registers it with BlueZ and keeps it following the session's
/// players on `session`; runs until both buses' streams end.
pub async fn run(system: Connection, session: Connection) {
    let playing = now(&session).await;
    let player = Player {
        session: session.clone(),
        playing: playing.clone(),
    };
    if let Err(error) = system.object_server().at(PATH, player).await {
        tracing::warn!(%error, "the headphones' player not served");
        return;
    }
    let iface: InterfaceRef<Player> = match system.object_server().interface(PATH).await {
        Ok(iface) => iface,
        Err(error) => {
            tracing::warn!(%error, "the headphones' player not found");
            return;
        }
    };
    let mut registered = Registered::default();
    register(&system, &mut registered, &playing).await;
    let bluez = match system_services::bluetooth::changes(&system).await {
        Ok(changes) => changes,
        Err(problem) => {
            tracing::warn!(%problem, "BlueZ's changes not followed");
            stream::pending().boxed()
        }
    };
    let bluez_owner = match owner_changes(&system).await {
        Ok(changes) => changes,
        Err(error) => {
            tracing::warn!(%error, "BlueZ's restarts not followed");
            stream::pending().boxed()
        }
    };
    let players = match player_changes(&session).await {
        Ok(changes) => changes,
        Err(error) => {
            tracing::warn!(%error, "the session's players not followed");
            stream::pending().boxed()
        }
    };
    enum Change {
        Bluez,
        Players,
    }
    let bluez = stream::select(bluez, bluez_owner).map(|()| Change::Bluez);
    let mut changes = stream::select(bluez, players.map(|()| Change::Players)).fuse();
    while let Some(change) = changes.next().await {
        async_io::Timer::after(SETTLE).await;
        let mut bluez_changed = matches!(change, Change::Bluez);
        while let Some(Some(more)) = changes.next().now_or_never() {
            bluez_changed |= matches!(more, Change::Bluez);
        }
        let playing = now(&session).await;
        follow(&iface, playing.clone()).await;
        if bluez_changed {
            register(&system, &mut registered, &playing).await;
        }
    }
}

/// One item each time `org.bluez` changes hands (BlueZ stopped or started).
async fn owner_changes(system: &Connection) -> zbus::Result<stream::BoxStream<'static, ()>> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, "org.bluez")?
        .build();
    let messages = zbus::MessageStream::for_match_rule(rule, system, None).await?;
    Ok(messages.map(|_| ()).boxed())
}

/// The player shows `playing`: its properties change, and BlueZ hears of it, only when it
/// differs.
async fn follow(iface: &InterfaceRef<Player>, playing: Playing) {
    let mut player = iface.get_mut().await;
    if player.playing == playing {
        return;
    }
    let status = player.playing.status != playing.status;
    let metadata = player.playing.metadata() != playing.metadata();
    player.playing = playing;
    let emitter = iface.signal_emitter();
    if status && let Err(error) = player.playback_status_changed(emitter).await {
        tracing::debug!(%error, "PlaybackStatus not announced");
    }
    if metadata && let Err(error) = player.metadata_changed(emitter).await {
        tracing::debug!(%error, "Metadata not announced");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(v: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(v).unwrap()
    }

    #[test]
    fn a_players_metadata_is_read_and_given_back() {
        let mut metadata = HashMap::new();
        metadata.insert(
            String::from("xesam:title"),
            value(Value::from("Clair de lune")),
        );
        metadata.insert(
            String::from("xesam:artist"),
            value(Value::from(vec![String::from("Debussy")])),
        );
        metadata.insert(String::from("xesam:album"), value(Value::from("Suite")));
        metadata.insert(
            String::from("mpris:length"),
            value(Value::from(300_000_000_u64)),
        );
        metadata.insert(String::from("mpris:trackid"), value(Value::from(7_i32)));
        let playing = Playing::read("Playing", &metadata);
        assert_eq!(playing.status, "Playing");
        assert_eq!(playing.title, "Clair de lune");
        assert_eq!(playing.artists, vec![String::from("Debussy")]);
        assert_eq!(playing.album, "Suite");
        assert_eq!(playing.length, 300_000_000);
        let back = playing.metadata();
        assert_eq!(back.len(), 4, "the track id is not given");
        assert_eq!(Playing::read("Playing", &back), playing);
    }

    #[test]
    fn what_does_not_fit_is_left_out() {
        let mut metadata = HashMap::new();
        metadata.insert(String::from("xesam:title"), value(Value::from(3_u32)));
        metadata.insert(String::from("xesam:artist"), value(Value::from("one")));
        metadata.insert(String::from("mpris:length"), value(Value::from(-5_i64)));
        let playing = Playing::read("Buffering", &metadata);
        assert_eq!(playing, Playing::stopped());
        assert!(playing.metadata().is_empty());
        assert_eq!(Playing::read("Paused", &HashMap::new()).status, "Paused");
    }

    #[test]
    fn stop_pauses_and_the_rest_go_as_they_are() {
        assert_eq!(command(Command::Stop), Command::Pause);
        for button in [
            Command::Play,
            Command::Pause,
            Command::PlayPause,
            Command::Next,
            Command::Previous,
        ] {
            assert_eq!(command(button), button);
        }
    }

    #[test]
    fn bluez_is_told_the_player_can_do_everything() {
        let map = properties(&Playing::stopped());
        assert_eq!(map["PlaybackStatus"], Value::from("Stopped"));
        assert_eq!(map["CanGoNext"], Value::from(true));
        assert_eq!(map["CanGoPrevious"], Value::from(true));
        assert_eq!(map["CanControl"], Value::from(true));
        assert_eq!(map["Identity"], Value::from(IDENTITY));
    }
}
