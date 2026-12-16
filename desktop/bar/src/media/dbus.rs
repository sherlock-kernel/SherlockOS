//! The players on the bus (lot D-79): read when the bar starts, then followed on their
//! signals, and what the card asks of them.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use iced::futures::StreamExt;
use iced::futures::stream::{self, BoxStream};
use system_services::mpris::{PATH, PLAYER, PREFIX, ROOT};
use zbus::Connection;
use zbus::zvariant::OwnedValue;

use super::{Changes, Event, micros, number};

/// `playerctld` repeats the player that was active last under a name of its own: the card would
/// show that player twice.
pub const PROXY: &str = "org.mpris.MediaPlayer2.playerctld";
/// What `Properties` is called on the bus.
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// What the card asks of a player.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    PlayPause,
    Next,
    Previous,
    /// To this position in the track `id` (`SetPosition`), or by the difference with the
    /// position the card counts (`Seek`) when the player names no track.
    Seek {
        id: Option<String>,
        to: Duration,
        from: Duration,
    },
    /// Its window brought forward.
    Raise,
}

/// Sends `action` to the player `player`.
pub async fn send(bus: &Connection, player: &str, action: Action) -> zbus::Result<()> {
    let call = |interface: &'static str, method: &'static str| async move {
        bus.call_method(Some(player), PATH, Some(interface), method, &())
            .await
            .map(drop)
    };
    match action {
        Action::PlayPause => call(PLAYER, "PlayPause").await,
        Action::Next => call(PLAYER, "Next").await,
        Action::Previous => call(PLAYER, "Previous").await,
        Action::Raise => call(ROOT, "Raise").await,
        Action::Seek { id, to, from } => {
            let to_us = i64::try_from(to.as_micros()).unwrap_or(i64::MAX);
            let reply = match id.as_deref().map(zbus::zvariant::ObjectPath::try_from) {
                Some(Ok(track)) => {
                    let body = &(track, to_us);
                    bus.call_method(Some(player), PATH, Some(PLAYER), "SetPosition", body)
                        .await
                }
                _ => {
                    let from_us = i64::try_from(from.as_micros()).unwrap_or(i64::MAX);
                    let body = &(to_us.saturating_sub(from_us),);
                    bus.call_method(Some(player), PATH, Some(PLAYER), "Seek", body)
                        .await
                }
            };
            reply.map(drop)
        }
    }
}

/// Every property of `player`, of both its interfaces, and the process that owns its name.
pub async fn read(bus: &Connection, player: &str) -> zbus::Result<Changes> {
    let mut all: HashMap<String, OwnedValue> = HashMap::new();
    for interface in [ROOT, PLAYER] {
        let reply = bus
            .call_method(
                Some(player),
                PATH,
                Some(PROPERTIES),
                "GetAll",
                &(interface,),
            )
            .await?;
        let properties: HashMap<String, OwnedValue> = reply.body().deserialize()?;
        all.extend(properties);
    }
    let mut changes = Changes::read(&all);
    let dbus = zbus::fdo::DBusProxy::new(bus).await?;
    let name = zbus::names::BusName::try_from(player)?;
    changes.pid = dbus.get_connection_unix_process_id(name).await.ok();
    Ok(changes)
}

/// What `player` plays now, read whole from its player interface (`GetAll`): the track and its
/// length, the state, the rate and the position. Browsers never put `Position` in
/// `PropertiesChanged`, and Firefox gives `mpris:length` after the track, without a signal: what
/// the signals said is completed by this read (lot D-79h). Only the position when the player
/// will not give them all.
pub async fn refresh(bus: &Connection, player: &str) -> Option<Changes> {
    let whole = bus
        .call_method(Some(player), PATH, Some(PROPERTIES), "GetAll", &(PLAYER,))
        .await;
    if let Ok(reply) = whole
        && let Ok(properties) = reply.body().deserialize::<HashMap<String, OwnedValue>>()
    {
        return Some(Changes::read(&properties));
    }
    let at = position(bus, player).await?;
    Some(Changes {
        position: Some(at),
        ..Changes::default()
    })
}

/// Where `player` is in its track now, asked to it.
pub async fn position(bus: &Connection, player: &str) -> Option<Duration> {
    let reply = bus
        .call_method(
            Some(player),
            PATH,
            Some(PROPERTIES),
            "Get",
            &(PLAYER, "Position"),
        )
        .await
        .ok()?;
    let value: OwnedValue = reply.body().deserialize().ok()?;
    number(&value).map(micros)
}

/// Whether the bus name is a player the card follows.
fn followed(name: &str) -> bool {
    name.starts_with(PREFIX) && name != PROXY
}

/// A signal about the players, before it is told apart by player.
enum Signal {
    /// A name changed owners: the name, its old owner, its new one.
    Owner(String, String, String),
    /// Properties of the object of this sender changed: those read, those only named.
    Properties(String, Box<Changes>, bool),
    Seeked(String, Duration),
}

/// The match rules of the signals the players send, or of the bus daemon about them.
fn rules() -> zbus::Result<[zbus::MatchRule<'static>; 3]> {
    let signal = || zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal);
    Ok([
        signal()
            .sender("org.freedesktop.DBus")?
            .interface("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg0ns(ROOT)?
            .build(),
        signal()
            .path(PATH)?
            .interface(PROPERTIES)?
            .member("PropertiesChanged")?
            .build(),
        signal()
            .path(PATH)?
            .interface(PLAYER)?
            .member("Seeked")?
            .build(),
    ])
}

/// The signal a message carries.
fn signal(message: &zbus::Message) -> Option<Signal> {
    let header = message.header();
    let sender = header.sender()?.to_string();
    match header.member()?.as_str() {
        "NameOwnerChanged" => {
            let (name, old, new): (String, String, String) = message.body().deserialize().ok()?;
            Some(Signal::Owner(name, old, new))
        }
        "PropertiesChanged" => {
            type Body = (String, HashMap<String, OwnedValue>, Vec<String>);
            let (interface, changed, invalidated): Body = message.body().deserialize().ok()?;
            if interface != ROOT && interface != PLAYER {
                return None;
            }
            Some(Signal::Properties(
                sender,
                Box::new(Changes::read(&changed)),
                !invalidated.is_empty(),
            ))
        }
        "Seeked" => {
            let (position,): (i64,) = message.body().deserialize().ok()?;
            Some(Signal::Seeked(sender, micros(position as f64)))
        }
        _ => None,
    }
}

/// The players followed on `bus`, and their owners.
struct Follow {
    bus: Connection,
    /// The names each unique connection owns: signals come from the unique name.
    owners: HashMap<String, Vec<String>>,
    /// Players that could not be read when they came (their object not there yet): read again
    /// at their first signal.
    unread: HashSet<String>,
}

impl Follow {
    fn names_of(&self, sender: &str) -> Vec<String> {
        self.owners.get(sender).cloned().unwrap_or_default()
    }

    /// The player `name`, come under `owner`.
    async fn appeared(&mut self, name: String, owner: String) -> Vec<Event> {
        let names = self.owners.entry(owner).or_default();
        if !names.contains(&name) {
            names.push(name.clone());
        }
        match read(&self.bus, &name).await {
            Ok(changes) => {
                self.unread.remove(&name);
                vec![Event::Appeared(name, changes)]
            }
            Err(error) => {
                tracing::debug!(%name, %error, "a media player cannot be read");
                self.unread.insert(name);
                Vec::new()
            }
        }
    }

    /// What a signal means, player by player.
    async fn events(&mut self, signal: Signal) -> Vec<Event> {
        match signal {
            Signal::Owner(name, old, new) => {
                if !followed(&name) {
                    return Vec::new();
                }
                let mut events = Vec::new();
                if !old.is_empty() {
                    if let Some(names) = self.owners.get_mut(&old) {
                        names.retain(|n| *n != name);
                    }
                    self.unread.remove(&name);
                    events.push(Event::Vanished(name.clone()));
                }
                if !new.is_empty() {
                    events.extend(self.appeared(name, new).await);
                }
                events
            }
            Signal::Properties(sender, changes, invalidated) => {
                let mut events = Vec::new();
                for name in self.names_of(&sender) {
                    if self.unread.contains(&name) {
                        events.extend(self.appeared(name, sender.clone()).await);
                        continue;
                    }
                    let changes = if invalidated {
                        read(&self.bus, &name)
                            .await
                            .unwrap_or_else(|_| (*changes).clone())
                    } else {
                        (*changes).clone()
                    };
                    let moves = changes.moves();
                    events.push(Event::Changed(name.clone(), changes));
                    if moves && let Some(read) = refresh(&self.bus, &name).await {
                        events.push(Event::Changed(name, read));
                    }
                }
                events
            }
            Signal::Seeked(sender, at) => self
                .names_of(&sender)
                .into_iter()
                .map(|name| Event::Seeked(name, at))
                .collect(),
        }
    }
}

/// The players on `bus`: each one there now, then what changes, live.
pub async fn follow(bus: Connection) -> zbus::Result<BoxStream<'static, Event>> {
    // The signals first: nothing that happens while the players are read is lost.
    let mut signals = Vec::new();
    for rule in rules()? {
        signals.push(zbus::MessageStream::for_match_rule(rule, &bus, None).await?);
    }
    let signals = stream::select_all(signals)
        .filter_map(|message| async move { signal(&message.ok()?) })
        .boxed();
    let mut state = Follow {
        bus: bus.clone(),
        owners: HashMap::new(),
        unread: HashSet::new(),
    };
    let dbus = zbus::fdo::DBusProxy::new(&bus).await?;
    let mut first = Vec::new();
    for name in dbus.list_names().await? {
        let name = name.to_string();
        if !followed(&name) {
            continue;
        }
        let Ok(owner) = dbus
            .get_name_owner(zbus::names::BusName::try_from(name.as_str())?)
            .await
        else {
            continue;
        };
        first.extend(state.appeared(name, owner.to_string()).await);
    }
    let live = stream::unfold((signals, state), |(mut signals, mut state)| async move {
        let signal = signals.next().await?;
        let events = state.events(signal).await;
        Some((stream::iter(events), (signals, state)))
    })
    .flatten();
    Ok(stream::iter(first).chain(live).boxed())
}

/// The players of the session bus, for an iced subscription: nothing without a bus.
pub fn watch() -> BoxStream<'static, Event> {
    stream::once(async {
        let followed = match crate::bus::session().await {
            Ok(bus) => follow(bus).await,
            Err(error) => Err(error),
        };
        followed.unwrap_or_else(|error| {
            tracing::warn!(%error, "the bar will not show what plays");
            stream::empty().boxed()
        })
    })
    .flatten()
    .boxed()
}

/// Each player of `names` read again (`refresh`) on the session bus: when the card opens, and
/// every few seconds while it shows a track that plays.
pub async fn resync(names: Vec<String>) -> Vec<Event> {
    match crate::bus::session().await {
        Ok(bus) => resync_on(&bus, names).await,
        Err(_) => Vec::new(),
    }
}

/// `resync` on `bus`: the card's count may have drifted from the player's, and a browser may
/// have learnt the track's length since, without saying so.
pub async fn resync_on(bus: &Connection, names: Vec<String>) -> Vec<Event> {
    let mut events = Vec::new();
    for name in names {
        if let Some(changes) = refresh(bus, &name).await {
            events.push(Event::Changed(name, changes));
        }
    }
    events
}

/// Sends `action` to `player` on the session bus; the error as a text.
pub async fn act(player: String, action: Action) -> Result<(), String> {
    let bus = crate::bus::session().await.map_err(|e| e.to_string())?;
    send(&bus, &player, action).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proxy_of_playerctl_is_never_followed() {
        assert!(!followed(PROXY) && followed("org.mpris.MediaPlayer2.vlc"));
        assert!(!followed("org.freedesktop.Notifications"));
    }
}
