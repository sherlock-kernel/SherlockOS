//! The « En cours de lecture » card (lot D-79): its state and what it does; its view, in its
//! own glass between the calendar and the notification centre, is the next lot.
//!
//! In its header, the application's icon and name, and a dot per player when there are several;
//! then the track's picture (the application's icon without one), its title and the line under
//! it, and the buttons the player allows; then the progress, which seeks where the player
//! allows it. A click on the picture or the title brings the player's window forward.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use iced::Task;
use iced::futures::stream::BoxStream;
use iced::futures::{SinkExt, StreamExt};
use sherlock_ui::motion::{Appear, Pose};

use super::art;
use super::dbus::{self, Action};
use super::{Event, Player, Players, Status};
use crate::tray::Icon;

/// How the card arrives in an open panel and leaves it: as a row of a list.
pub const APPEAR: Appear = Appear::ROW;

/// What the card hears and does.
#[derive(Debug, Clone)]
pub enum Message {
    /// What the bus said of the players.
    Event(Event),
    /// The positions read again when the panel opens.
    Events(Vec<Event>),
    /// A button: to the player shown.
    Act(Action),
    /// The progress dragged to this many seconds, then let go.
    Seeking(f32),
    Seeked,
    /// A dot: this player shown.
    Pick(String),
    /// The picture or the title: the player's window.
    Raise,
    /// A picture loaded, or not.
    Art(String, Option<art::Picture>),
    /// The application of a player, read from its desktop entry.
    Look(String, Option<Look>),
    /// A command went, or why not.
    Sent(Result<(), String>),
    /// A second passed while a track plays under the open panel.
    Tick,
}

/// The application of a player, from its desktop entry: its name in the user's language and
/// its icon.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub name: String,
    pub icon: Option<Icon>,
}

/// The card's state, kept by the bar.
#[derive(Debug, Clone)]
pub struct Card {
    pub players: Players,
    pub art: art::Cache,
    /// The application of each desktop entry asked for: `None` while it is read or when none
    /// matches.
    pub looks: HashMap<String, Option<Look>>,
    /// The panel of the clock is open: pictures are loaded and the card moves.
    pub open: bool,
    /// The instant the positions are counted to: the last event or tick.
    pub now: Instant,
    /// The position dragged to, in seconds, while the progress is held.
    pub dragging: Option<f32>,
    /// The card arriving since, or leaving since with the player it showed, on the clock of
    /// the animations.
    motion: Option<(Duration, Option<Player>)>,
    /// The card was there at the last change.
    was_there: bool,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            players: Players::default(),
            art: art::Cache::default(),
            looks: HashMap::new(),
            open: false,
            now: Instant::now(),
            dragging: None,
            motion: None,
            was_there: false,
        }
    }
}

/// The key of a player's application: its desktop entry, else the first part of its bus
/// name after the MPRIS prefix (`vlc` for `org.mpris.MediaPlayer2.vlc.instance42`).
pub fn app_key(player: &Player) -> String {
    match &player.desktop_entry {
        Some(entry) => entry.clone(),
        None => {
            let rest = player
                .bus
                .strip_prefix(system_services::mpris::PREFIX)
                .unwrap_or(&player.bus);
            rest.split('.').next().unwrap_or(rest).to_owned()
        }
    }
}

/// The application `key` names, read from its desktop entry and the icon theme. Blocking: a
/// task runs it.
pub fn look(key: &str) -> Option<Look> {
    let entry = crate::names::entry(key)?;
    let icon = entry.icon.as_deref().and_then(|icon| {
        let path = Path::new(icon);
        if path.is_absolute() {
            return crate::tray::icon::drawing(path, icon);
        }
        let source = crate::tray::Source {
            name: Some(icon.to_owned()),
            pixmaps: Vec::new(),
        };
        crate::tray::icon::Finder::from_env().find(&source, None)
    });
    Some(Look {
        name: entry.name,
        icon,
    })
}

/// A tick a second, for as long as it is listened to: on a thread of its own, the bar having
/// no timer of an async runtime.
pub fn seconds() -> BoxStream<'static, ()> {
    let (mut sender, receiver) = iced::futures::channel::mpsc::channel(1);
    let spawned = std::thread::Builder::new()
        .name(String::from("bar-media-tick"))
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                if iced::futures::executor::block_on(sender.send(())).is_err() {
                    return;
                }
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "the progress of a track will not move");
    }
    receiver.boxed()
}

/// A duration as a clock shows it: « 3:07 », « 1:02:03 ».
pub fn clock(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

impl Card {
    /// Whether the card shows, or is still leaving.
    pub fn there(&self) -> bool {
        self.players.any() || matches!(self.motion, Some((_, Some(_))))
    }

    /// Something moves: frames are needed.
    pub fn running(&self, now: Duration) -> bool {
        match &self.motion {
            Some((since, None)) => !APPEAR.entered(now.saturating_sub(*since)),
            Some((since, Some(_))) => !APPEAR.left(now.saturating_sub(*since)),
            None => false,
        }
    }

    /// The second ticks are needed: the panel is open on a track that plays.
    pub fn ticking(&self) -> bool {
        self.open
            && self
                .players
                .shown()
                .is_some_and(|p| p.status == Status::Playing)
    }

    /// The motion over by `now`: the card at rest.
    pub fn settle(&mut self, now: Duration) {
        if !self.running(now) {
            self.motion = None;
        }
    }

    /// The panel of the clock opens or closes. Opening reads the positions again and loads
    /// what the card shows.
    pub fn set_open(&mut self, open: bool) -> Task<Message> {
        self.open = open;
        self.motion = None;
        self.was_there = self.players.any();
        if !open {
            self.dragging = None;
            return Task::none();
        }
        self.now = Instant::now();
        let names = self.players.visible().map(|p| p.bus.clone()).collect();
        let resync = Task::perform(dbus::resync(names), Message::Events);
        Task::batch([resync, self.wants()])
    }

    /// What the card shows and does not have yet: the picture of the track shown, while the
    /// panel is open, and the application of each player.
    fn wants(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        let keys: Vec<String> = self.players.visible().map(app_key).collect();
        for key in keys {
            if self.looks.contains_key(&key) {
                continue;
            }
            self.looks.insert(key.clone(), None);
            tasks.push(Task::perform(
                async move {
                    let found = look(&key);
                    (key, found)
                },
                |(key, found)| Message::Look(key, found),
            ));
        }
        let art = self
            .players
            .shown()
            .and_then(|p| p.track.art.clone())
            .filter(|_| self.open);
        if let Some(url) = art
            && self.art.start(&url)
        {
            tasks.push(Task::perform(art::load(url), |(url, picture)| {
                Message::Art(url, picture)
            }));
        }
        Task::batch(tasks)
    }

    /// Takes the card's message in; `now` on the clock of the animations.
    pub fn update(&mut self, message: Message, now: Duration) -> Task<Message> {
        match message {
            Message::Event(event) => {
                self.now = Instant::now();
                let leaving = self.players.shown().cloned();
                self.players.apply(event, self.now);
                self.moved(leaving, now);
                return self.wants();
            }
            Message::Events(events) => {
                self.now = Instant::now();
                for event in events {
                    self.players.apply(event, self.now);
                }
            }
            Message::Act(action) => return self.act(action),
            Message::Seeking(seconds) => self.dragging = Some(seconds),
            Message::Seeked => {
                let Some(seconds) = self.dragging.take() else {
                    return Task::none();
                };
                let Some(player) = self.players.shown() else {
                    return Task::none();
                };
                let to = Duration::from_secs_f32(seconds.max(0.0));
                let action = Action::Seek {
                    id: player.track.id.clone(),
                    to,
                    from: player.position_at(Instant::now()),
                };
                // Shown where it was let go at once: `Seeked` confirms it.
                let bus = player.bus.clone();
                self.now = Instant::now();
                self.players.apply(Event::Seeked(bus, to), self.now);
                return self.act(action);
            }
            Message::Pick(bus) => {
                self.players.pick(&bus);
                return self.wants();
            }
            Message::Raise => return self.act(Action::Raise),
            Message::Art(url, picture) => self.art.done(url, picture),
            Message::Look(key, found) => {
                self.looks.insert(key, found);
            }
            Message::Sent(Err(error)) => tracing::warn!(%error, "a media player did not answer"),
            Message::Sent(Ok(())) => {}
            Message::Tick => self.now = Instant::now(),
        }
        Task::none()
    }

    /// The card came or went with the last change: it arrives, or leaves showing `before`,
    /// while the panel is open.
    fn moved(&mut self, before: Option<Player>, now: Duration) {
        let there = self.players.any();
        if there == self.was_there {
            return;
        }
        self.was_there = there;
        if self.open {
            self.motion = Some((now, (!there).then_some(before).flatten()));
        }
    }

    fn act(&self, action: Action) -> Task<Message> {
        let Some(player) = self.players.shown() else {
            return Task::none();
        };
        let allowed = match &action {
            Action::PlayPause => {
                player.can.control
                    && match player.status {
                        Status::Playing => player.can.pause,
                        _ => player.can.play,
                    }
            }
            Action::Next => player.can.control && player.can.next,
            Action::Previous => player.can.control && player.can.previous,
            Action::Seek { .. } => player.seekable(),
            Action::Raise => player.can.raise,
        };
        if !allowed {
            return Task::none();
        }
        Task::perform(dbus::act(player.bus.clone(), action), Message::Sent)
    }

    /// How the card looks at `now`, arriving or leaving.
    pub fn pose(&self, now: Duration) -> Pose {
        match &self.motion {
            Some((since, None)) => APPEAR.entering(now.saturating_sub(*since)),
            Some((since, Some(_))) => APPEAR.leaving(now.saturating_sub(*since)),
            None if self.players.any() => Pose::REST,
            None => Pose::GONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Changes;

    #[test]
    fn times_read_as_a_clock() {
        assert_eq!(clock(Duration::from_secs(7)), "0:07");
        assert_eq!(clock(Duration::from_secs(187)), "3:07");
        assert_eq!(clock(Duration::from_secs(3723)), "1:02:03");
    }

    fn playing(title: &str) -> Changes {
        Changes {
            status: Some(Status::Playing),
            track: Some(crate::media::Track {
                title: title.to_owned(),
                length: Some(Duration::from_secs(60)),
                ..Default::default()
            }),
            can_control: Some(true),
            can_play: Some(true),
            can_pause: Some(true),
            ..Changes::default()
        }
    }

    #[test]
    fn the_card_arrives_and_leaves_in_an_open_panel_and_ticks_while_it_plays() {
        let mut card = Card::default();
        let _ = card.set_open(true);
        assert!(!card.there() && !card.ticking());
        let start = Duration::from_secs(10);
        let event = Event::Appeared(String::from("org.mpris.MediaPlayer2.a"), playing("Un"));
        let _ = card.update(Message::Event(event), start);
        assert!(card.there() && card.ticking());
        // It arrives, then rests.
        assert!(card.running(start));
        assert!(card.pose(start).opacity < 1.0 || sherlock_ui::motion::still());
        let later = start + Duration::from_secs(1);
        assert!(!card.running(later));
        card.settle(later);
        assert_eq!(card.pose(later), Pose::REST);
        // The player quits: the card leaves showing it, then is gone.
        let gone = Event::Vanished(String::from("org.mpris.MediaPlayer2.a"));
        let _ = card.update(Message::Event(gone), later);
        assert!(card.there());
        let after = later + Duration::from_secs(1);
        card.settle(after);
        assert!(!card.there());
        // Closed, nothing moves.
        let _ = card.set_open(false);
        let event = Event::Appeared(String::from("org.mpris.MediaPlayer2.b"), playing("Deux"));
        let _ = card.update(Message::Event(event), after);
        assert!(!card.running(after) && !card.ticking());
    }

    #[test]
    fn the_application_is_named_by_its_desktop_entry_or_its_bus_name() {
        let mut players = Players::default();
        let mut with_entry = playing("Un");
        with_entry.desktop_entry = Some(String::from("firefox.desktop"));
        players.apply(
            Event::Appeared(
                String::from("org.mpris.MediaPlayer2.firefox.instance_1_2"),
                with_entry,
            ),
            Instant::now(),
        );
        players.apply(
            Event::Appeared(
                String::from("org.mpris.MediaPlayer2.vlc.instance42"),
                playing("Deux"),
            ),
            Instant::now(),
        );
        let keys: Vec<_> = players.visible().map(app_key).collect();
        assert_eq!(keys, ["firefox", "vlc"]);
    }
}
