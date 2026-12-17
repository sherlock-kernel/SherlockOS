//! The « En cours de lecture » card (lot D-79): its state, what it does, and its view, in its
//! own glass between the calendar and the notification centre.
//!
//! In its header, the application's icon and name, and a dot per player when there are several;
//! then the track's picture (the application's icon without one), its title and the line under
//! it, and the buttons the player allows; then the progress, which seeks where the player
//! allows it. A click on the picture or the title brings the player's window forward: through
//! the compositor, the window of the player's process or of its desktop entry, else the
//! player's own `Raise`.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use iced::futures::stream::BoxStream;
use iced::futures::{SinkExt, StreamExt};
use iced::widget::{Row, column, container, mouse_area, row, space, text};
use iced::{Alignment, Element, Length, Task};
use sherlock_ui::color;
use sherlock_ui::component::{self as ui};
use sherlock_ui::motion::{Appear, Pose};
use sherlock_ui::panels::{self, Glyph, text as words};
use sherlock_ui::typography;

use super::art::{self, Art};
use super::dbus::{self, Action};
use super::{Event, Player, Players, Status};
use crate::app;
use crate::source::shell::{can_raise, raise};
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
    /// The seconds ticked since the players were last read.
    ticks: u32,
}

/// Every how many seconds the player shown is read again while it plays under the open panel:
/// its position, and a length a browser gave after the track (lot D-79h).
pub const READ_AGAIN: u32 = 3;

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
            ticks: 0,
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
        self.ticks = 0;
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
            Message::Raise => {
                // Through the compositor first: a player's own `Raise` comes without an
                // activation token, which the compositor takes as a request for attention.
                let shown = self.players.shown();
                if shown.is_some_and(|p| raise(p.pid, p.desktop_entry.as_deref())) {
                    return Task::none();
                }
                return self.act(Action::Raise);
            }
            Message::Art(url, picture) => self.art.done(url, picture),
            Message::Look(key, found) => {
                self.looks.insert(key, found);
            }
            Message::Sent(Err(error)) => tracing::warn!(%error, "a media player did not answer"),
            Message::Sent(Ok(())) => {}
            Message::Tick => {
                self.now = Instant::now();
                if let Some(bus) = self.tick() {
                    return Task::perform(dbus::resync(vec![bus]), Message::Events);
                }
            }
        }
        Task::none()
    }

    /// A second passed: the player shown, when it is due to be read again (`READ_AGAIN`).
    fn tick(&mut self) -> Option<String> {
        self.ticks += 1;
        if self.ticks < READ_AGAIN || !self.ticking() {
            return None;
        }
        self.ticks = 0;
        self.players.shown().map(|p| p.bus.clone())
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

    /// The card's content, without its glass: the player shown, or the one leaving.
    pub fn view(&self) -> Option<Element<'_, app::Message>> {
        let player = self.players.shown().or(match &self.motion {
            Some((_, Some(leaving))) => Some(leaving),
            _ => None,
        })?;
        let look = self.looks.get(&app_key(player)).and_then(Option::as_ref);
        let name = look.map_or_else(|| player.name(), |l| l.name.clone());
        let icon = look.and_then(|l| l.icon.as_ref());
        let content = column![
            self.header(player, &name, icon),
            self.body(player, &name, icon),
            self.progress(player),
        ]
        .spacing(panels::MEDIA_GAP)
        .width(Length::Fill);
        Some(content.into())
    }

    fn header<'a>(
        &'a self,
        player: &Player,
        name: &str,
        icon: Option<&Icon>,
    ) -> Element<'a, app::Message> {
        let icon = crate::app::tray::icon_view(icon, panels::MEDIA_ICON, name);
        let name = ui::ellipsis(name.to_owned())
            .size(typography::small_size())
            .style(panels::secondary_text)
            .width(Length::Fill);
        let mut header = row![icon, name]
            .spacing(panels::HEADER_GAP)
            .align_y(Alignment::Center)
            .height(panels::MEDIA_HEADER);
        let count = self.players.visible().count();
        if count > 1 {
            let dots = self
                .players
                .visible()
                .take(panels::MEDIA_DOTS)
                .map(|other| self.dot(other, other.bus == player.bus));
            header = header.push(Row::with_children(dots).align_y(Alignment::Center));
        }
        header.into()
    }

    /// The dot of a player: lit for the one shown; a click shows another.
    fn dot<'a>(&self, player: &Player, shown: bool) -> Element<'a, app::Message> {
        let p = color::palette();
        let tint = if shown {
            p.text_primary
        } else {
            p.text_tertiary
        };
        let dot = container(space())
            .width(panels::MEDIA_DOT)
            .height(panels::MEDIA_DOT)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(tint.into())),
                border: iced::border::rounded(panels::MEDIA_DOT / 2.0),
                ..container::Style::default()
            });
        let room = container(dot).center(panels::MEDIA_DOT_ROOM);
        if shown {
            return room.into();
        }
        let pick = app::Message::Media(Message::Pick(player.bus.clone()));
        let dot = iced::widget::button(room)
            .padding(0)
            .style(sherlock_ui::theme::icon_button)
            .on_press(pick);
        // It sinks under a press, as the kit's controls do (lot UX-32c).
        ui::pressable(dot, true)
    }

    fn body<'a>(
        &'a self,
        player: &Player,
        name: &str,
        icon: Option<&Icon>,
    ) -> Element<'a, app::Message> {
        let side = panels::MEDIA_ART;
        let art: Element<'a, app::Message> = match player
            .track
            .art
            .as_deref()
            .and_then(|url| self.art.get(url))
        {
            // It fades with the card and with the panel as it folds (lot D-79h).
            Some(Art::Ready(picture)) => {
                sherlock_ui::picture::picture(picture.handle.clone(), side).into()
            }
            _ => {
                let icon = crate::app::tray::icon_view(icon, panels::MEDIA_ICON_LARGE, name);
                container(icon)
                    .center(side)
                    .style(|theme| container::Style {
                        border: iced::border::rounded(panels::MEDIA_ART_RADIUS),
                        ..panels::card(theme)
                    })
                    .into()
            }
        };
        let title = if player.track.title.trim().is_empty() {
            name.to_owned()
        } else {
            player.track.title.clone()
        };
        let mut lines = column![
            ui::ellipsis(title)
                .font(typography::ui_semibold())
                .width(Length::Fill)
        ]
        .spacing(2.0);
        if let Some(subtitle) = player.track.subtitle() {
            lines = lines.push(
                ui::ellipsis(subtitle)
                    .size(typography::small_size())
                    .style(panels::secondary_text)
                    .width(Length::Fill),
            );
        }
        // The picture and the title bring the player forward, when it can be.
        let open = row![art, lines]
            .spacing(panels::HEADER_GAP + 4.0)
            .align_y(Alignment::Center)
            .width(Length::Fill);
        let raisable = player.can.raise || can_raise(player.pid, player.desktop_entry.as_deref());
        let open: Element<'a, app::Message> = if raisable {
            ui::pressable_area(
                mouse_area(open)
                    .on_press(app::Message::Media(Message::Raise))
                    .interaction(iced::mouse::Interaction::Pointer),
                panels::MEDIA_ART_RADIUS,
            )
        } else {
            open.into()
        };
        row![open, self.buttons(player)]
            .spacing(panels::HEADER_GAP)
            .align_y(Alignment::Center)
            .height(side)
            .into()
    }

    /// Before, play or pause, after: each where the player allows it.
    fn buttons<'a>(&self, player: &Player) -> Element<'a, app::Message> {
        let can = player.can;
        let act = |action: Action, allowed: bool| {
            (can.control && allowed).then(|| app::Message::Media(Message::Act(action)))
        };
        let playing = player.status == Status::Playing;
        let (glyph, label, allowed) = if playing {
            (Glyph::Pause, words::PAUSE.get(), can.pause)
        } else {
            (Glyph::Play, words::PLAY.get(), can.play)
        };
        row![
            panels::glyph_button(
                Glyph::Previous,
                words::PREVIOUS_TRACK.get(),
                act(Action::Previous, can.previous),
            ),
            panels::glyph_button(glyph, label, act(Action::PlayPause, allowed)),
            panels::glyph_button(
                Glyph::Next,
                words::NEXT_TRACK.get(),
                act(Action::Next, can.next)
            ),
        ]
        .spacing(2.0)
        .align_y(Alignment::Center)
        .into()
    }

    /// The time played, the progress, the length; a rail that does nothing for a track without
    /// a length (a live stream).
    fn progress<'a>(&self, player: &Player) -> Element<'a, app::Message> {
        let time = |line: String| {
            text(line)
                .font(typography::ui())
                .size(typography::small_size())
                .style(panels::secondary_text)
        };
        let Some(length) = player.track.length else {
            let rail = ui::slider::<app::Message>(0, None);
            return container(rail)
                .center_y(panels::MEDIA_PROGRESS)
                .width(Length::Fill)
                .into();
        };
        let at = match self.dragging {
            Some(seconds) => Duration::from_secs_f32(seconds.max(0.0)),
            None => player.position_at(self.now),
        };
        let total = length.as_secs_f32().max(1.0);
        let rail: Element<'a, app::Message> = if player.seekable() {
            iced::widget::slider(0.0..=total, at.as_secs_f32().min(total), |s| {
                app::Message::Media(Message::Seeking(s))
            })
            .on_release(app::Message::Media(Message::Seeked))
            .step(0.5_f32)
            .style(sherlock_ui::theme::slider)
            .width(Length::Fill)
            .into()
        } else {
            ui::progress_bar(at.as_secs_f32() / total)
        };
        row![
            time(clock(at)),
            container(rail)
                .center_y(panels::MEDIA_PROGRESS)
                .width(Length::Fill),
            time(clock(length)),
        ]
        .spacing(panels::HEADER_GAP)
        .align_y(Alignment::Center)
        .height(panels::MEDIA_PROGRESS)
        .into()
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
        assert!(card.there() && card.view().is_some());
        let after = later + Duration::from_secs(1);
        card.settle(after);
        assert!(!card.there() && card.view().is_none());
        // Closed, nothing moves.
        let _ = card.set_open(false);
        let event = Event::Appeared(String::from("org.mpris.MediaPlayer2.b"), playing("Deux"));
        let _ = card.update(Message::Event(event), after);
        assert!(!card.running(after) && !card.ticking());
    }

    #[test]
    fn the_player_shown_is_read_again_every_few_seconds_while_it_plays() {
        let mut card = Card::default();
        let _ = card.set_open(true);
        let bus = String::from("org.mpris.MediaPlayer2.firefox.instance_1_2");
        card.players
            .apply(Event::Appeared(bus.clone(), playing("Un")), Instant::now());
        let mut read = Vec::new();
        for _ in 0..(3 * READ_AGAIN) {
            read.push(card.tick());
        }
        let due: Vec<usize> = (1..=3).map(|n| n * READ_AGAIN as usize - 1).collect();
        for (second, bus_read) in read.iter().enumerate() {
            assert_eq!(bus_read.is_some(), due.contains(&second), "second {second}");
        }
        assert_eq!(read[due[0]].as_deref(), Some(bus.as_str()));
        // Paused: nothing to count, nothing read.
        let paused = Changes {
            status: Some(Status::Paused),
            ..Changes::default()
        };
        card.players
            .apply(Event::Changed(bus, paused), Instant::now());
        assert!((0..2 * READ_AGAIN).all(|_| card.tick().is_none()));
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
