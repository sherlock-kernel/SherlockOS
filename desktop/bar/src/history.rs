//! The notification centre's side of `org.sherlockos.Notifications.History`, the private interface
//! of the notification daemon (`docs/notifications.md`): the history, grouped by application,
//! « Tout effacer », the actions of a notification still open, and `Changed`.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use iced::futures::stream::{self, BoxStream};
use iced::futures::{Stream, StreamExt};
use iced::widget::svg;
use sherlock_ui::notifications as ui;
use sherlock_ui::rows::Rows;
use zbus::Connection;

/// Where the daemon serves the interface.
pub const NAME: &str = "org.freedesktop.Notifications";
pub const PATH: &str = "/org/sherlockos/Notifications";
pub const INTERFACE: &str = "org.sherlockos.Notifications.History";

// What the centre keeps of `List` (Q-38): the daemon's own bounds, here again because any
// program that takes the name after it could send more, and the centre lays it all out.

/// Notifications kept, the newest ones: the daemon's history.
pub const MAX_ENTRIES: usize = ui::HISTORY;
/// Actions kept of one notification, and bytes of an action key (the daemon's bounds).
pub const MAX_ACTIONS: usize = 32;
pub const MAX_KEY_BYTES: usize = 256;

/// What `List` sends for one notification (see the daemon's `history::Entry`).
type Wire = (
    u32,
    String,
    String,
    String,
    Vec<(String, String)>,
    bool,
    i64,
    bool,
    String,
);

/// Longest icon name or path of the wire kept, in bytes.
pub const MAX_ICON_BYTES: usize = 4096;

/// A notification of the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u32,
    /// The application the daemon found (lot Q-292), « Application » when it found none.
    pub app: String,
    /// The icon of its application, as its desktop file gives it: a theme name or a path.
    pub icon_name: String,
    /// That icon, found by `list`, off the interface thread.
    pub icon: Option<svg::Handle>,
    pub summary: String,
    pub body: String,
    /// Key and label of each action; only an open notification can still run one.
    pub actions: Vec<(String, String)>,
    pub open: bool,
    /// When it came, in seconds since 1970.
    pub received: i64,
    pub critical: bool,
    /// `received` as the centre shows it (`panel::when`), set by the bar.
    pub when: String,
}

/// `text`, its first `max` characters and the « … » the daemon may add.
fn cut(text: String, max: usize) -> String {
    match text.char_indices().nth(max + 1) {
        Some((at, _)) => text[..at].to_owned(),
        None => text,
    }
}

impl From<Wire> for Entry {
    /// Within the daemon's bounds, whoever sent it.
    fn from(wire: Wire) -> Self {
        let (id, app, summary, body, actions, open, received, critical, icon_name) = wire;
        let app = if app.trim().is_empty() {
            ui::text::UNKNOWN_APP.get().to_owned()
        } else {
            app
        };
        let icon_name = if icon_name.len() <= MAX_ICON_BYTES {
            icon_name
        } else {
            String::new()
        };
        let actions = actions
            .into_iter()
            .filter(|(key, _)| !key.is_empty() && key.len() <= MAX_KEY_BYTES)
            .take(MAX_ACTIONS)
            .map(|(key, label)| (key, cut(label, ui::MAX_LABEL_CHARS)))
            .collect();
        Self {
            id,
            app: cut(app, ui::MAX_APP_NAME_CHARS),
            icon_name,
            icon: None,
            summary: cut(summary, ui::MAX_SUMMARY_CHARS),
            body: cut(body, ui::MAX_BODY_CHARS),
            actions,
            open,
            received,
            critical,
            when: String::new(),
        }
    }
}

/// The notifications of one application, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub app: String,
    /// The icon of its newest notification's application.
    pub icon: Option<svg::Handle>,
    pub entries: Vec<Entry>,
}

/// Groups `entries` (newest first) by application: the group of the newest notification
/// first, each group in the order its notifications came.
pub fn group(entries: Vec<Entry>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for entry in entries {
        match groups.iter_mut().find(|g| g.app == entry.app) {
            Some(group) => group.entries.push(entry),
            None => groups.push(Group {
                app: entry.app.clone(),
                icon: entry.icon.clone(),
                entries: vec![entry],
            }),
        }
    }
    groups
}

/// The cards of the notification centre and the notifications of each, as rows that arrive
/// and leave (lot UX-12b): a notification cleared folds, and a card with it once it was its
/// last; one that comes while the centre is open opens its place. The list shown when the
/// centre opens is there whole.
#[derive(Debug, Default)]
pub struct Shown {
    pub cards: Rows<String, Group>,
    /// The notifications of each card on the list; a card that leaves is drawn as it was.
    pub entries: HashMap<String, Rows<u32, Entry>>,
}

impl Shown {
    /// The centre lists `groups` at `now`.
    pub fn sync(&mut self, groups: &[Group], now: Duration) {
        let cards = groups.iter().map(|g| (g.app.clone(), g.clone()));
        self.cards.sync(cards.collect(), now);
        self.entries
            .retain(|app, _| groups.iter().any(|g| &g.app == app));
        for group in groups {
            let entries = group.entries.iter().map(|e| (e.id, e.clone()));
            self.entries
                .entry(group.app.clone())
                .or_default()
                .sync(entries.collect(), now);
        }
    }

    /// A card or a notification is on its way in or out: frames are needed.
    pub fn moving(&self, now: Duration) -> bool {
        self.cards.moving(now) || self.entries.values().any(|rows| rows.moving(now))
    }

    /// A frame: what arrived is in place, what left is forgotten.
    pub fn tick(&mut self, now: Duration) {
        self.cards.tick(now);
        self.entries.values_mut().for_each(|rows| rows.tick(now));
    }
}

/// The history, newest first.
pub async fn list(bus: &Connection) -> zbus::Result<Vec<Entry>> {
    let reply = bus
        .call_method(Some(NAME), PATH, Some(INTERFACE), "List", &())
        .await?;
    let wire: Vec<Wire> = reply.body().deserialize()?;
    let mut entries: Vec<Entry> = wire
        .into_iter()
        .take(MAX_ENTRIES)
        .map(Entry::from)
        .collect();
    with_icons(&mut entries);
    Ok(entries)
}

/// Finds the icon of each entry's application, each icon once: off the interface thread.
fn with_icons(entries: &mut [Entry]) {
    static FINDER: OnceLock<crate::tray::icon::Finder> = OnceLock::new();
    let finder = FINDER.get_or_init(crate::tray::icon::Finder::from_env);
    let mut found: HashMap<String, Option<svg::Handle>> = HashMap::new();
    for entry in entries.iter_mut().filter(|e| !e.icon_name.is_empty()) {
        let icon = found
            .entry(entry.icon_name.clone())
            .or_insert_with(|| finder.application(&entry.icon_name));
        entry.icon = icon.clone();
    }
}

/// The key of the action a click on a notification runs.
pub const DEFAULT_ACTION: &str = "default";

/// « × » of a notification or of an application's card: the notifications `ids` leave the
/// history, and close (dismissed) if they are still on screen.
pub async fn remove(bus: &Connection, ids: &[u32]) -> zbus::Result<()> {
    bus.call_method(Some(NAME), PATH, Some(INTERFACE), "Remove", &(ids,))
        .await
        .map(|_| ())
}

/// « Tout effacer ».
pub async fn clear(bus: &Connection) -> zbus::Result<()> {
    bus.call_method(Some(NAME), PATH, Some(INTERFACE), "Clear", &())
        .await
        .map(|_| ())
}

/// Runs the action `key` of the open notification `id`, after handing the application the
/// activation `token` of the click when one came (lot Q-52d).
pub async fn invoke(bus: &Connection, id: u32, key: &str, token: Option<&str>) -> zbus::Result<()> {
    let reply = match token {
        Some(token) => {
            let body = (id, key, token);
            bus.call_method(Some(NAME), PATH, Some(INTERFACE), "InvokeActivated", &body)
                .await
        }
        None => {
            bus.call_method(
                Some(NAME),
                PATH,
                Some(INTERFACE),
                "InvokeAction",
                &(id, key),
            )
            .await
        }
    };
    reply.map(|_| ())
}

/// A click on notification `id` in the centre (`Open`, lot Q-286), with the activation `token`
/// of the click when one came: the daemon takes the user to its application.
pub async fn open(bus: &Connection, id: u32, token: Option<&str>) -> zbus::Result<()> {
    let body = (id, token.unwrap_or_default());
    bus.call_method(Some(NAME), PATH, Some(INTERFACE), "Open", &body)
        .await
        .map(|_| ())
}

/// One item per `Changed` of the daemon, on `bus`. Ends when the bus closes.
pub async fn changes(bus: &Connection) -> zbus::Result<impl Stream<Item = ()> + use<>> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        // Only the daemon that owns the name: no other client makes the centre read again.
        .sender(NAME)?
        .interface(INTERFACE)?
        .member("Changed")?
        .path(PATH)?
        .build();
    let messages = zbus::MessageStream::for_match_rule(rule, bus, None).await?;
    Ok(messages.filter_map(|message| async move { message.ok().map(|_| ()) }))
}

/// `changes` on the session bus, for an iced subscription: nothing when the bus cannot be
/// reached (logged once).
pub fn watch() -> BoxStream<'static, ()> {
    stream::once(async {
        let watched = match crate::bus::session().await {
            Ok(bus) => changes(&bus).await,
            Err(error) => Err(error),
        };
        match watched {
            Ok(changes) => crate::bus::coalesce(changes.boxed(), crate::bus::SIGNAL_GAP),
            Err(error) => {
                tracing::warn!(%error, "the notification centre will not follow the history");
                stream::empty().boxed()
            }
        }
    })
    .flatten()
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u32, app: &str) -> Entry {
        Entry {
            id,
            app: app.to_owned(),
            icon_name: String::new(),
            icon: None,
            summary: format!("n{id}"),
            body: String::new(),
            actions: Vec::new(),
            open: false,
            received: 0,
            critical: false,
            when: String::new(),
        }
    }

    /// Lot UX-12b: the centre as it opens is there whole; a notification cleared folds where
    /// it was, its card stays; the last of a card takes the card with it; one that comes
    /// opens its place. With « Réduire les animations », nothing moves.
    #[test]
    fn what_is_cleared_folds_and_what_comes_opens_its_place() {
        use sherlock_ui::motion::set_thread_still;
        set_thread_still(Some(false));
        let at = Duration::from_secs(10);
        let later = at + Duration::from_secs(2);
        let mut shown = Shown::default();
        let first = group(vec![
            entry(3, "Sherlock"),
            entry(2, "Mises à jour"),
            entry(1, "Sherlock"),
        ]);
        shown.sync(&first, at);
        assert!(!shown.moving(at), "the centre opens whole");
        // One of Sherlock's cleared: it leaves, its card stays.
        let cleared = group(vec![entry(3, "Sherlock"), entry(2, "Mises à jour")]);
        shown.sync(&cleared, at);
        assert!(shown.moving(at));
        assert!(!shown.cards.moving(at), "the card stays");
        let sherlock = &cleared[0];
        let drawn =
            shown.entries["Sherlock"].drawn(sherlock.entries.iter().map(|e| (&e.id, e)), at);
        let ids: Vec<(u32, bool)> = drawn.iter().map(|r| (*r.key, r.leaving)).collect();
        assert_eq!(ids, [(3, false), (1, true)], "it folds where it was");
        shown.tick(later);
        assert!(!shown.moving(later));
        // The updates' last one cleared: its card leaves; a new one comes.
        let changed = group(vec![entry(4, "Inquiry"), entry(3, "Sherlock")]);
        shown.sync(&changed, later);
        let cards = shown
            .cards
            .drawn(changed.iter().map(|g| (&g.app, g)), later);
        let cards: Vec<(&str, bool, bool)> = cards
            .iter()
            .map(|r| (r.key.as_str(), r.leaving, r.at_rest()))
            .collect();
        assert_eq!(
            cards,
            [
                ("Inquiry", false, false),
                ("Sherlock", false, true),
                ("Mises à jour", true, false)
            ]
        );
        // Still: nothing kept, nothing moves.
        set_thread_still(Some(true));
        let mut still = Shown::default();
        still.sync(&first, at);
        still.sync(&cleared, at);
        assert!(!still.moving(at));
        set_thread_still(None);
    }

    #[test]
    fn groups_follow_the_newest_notification_of_each_application() {
        let groups = group(vec![
            entry(5, "Sherlock"),
            entry(4, "Conteneurs"),
            entry(3, "Sherlock"),
            entry(2, "Mises à jour"),
            entry(1, "Conteneurs"),
        ]);
        let apps: Vec<_> = groups.iter().map(|g| g.app.as_str()).collect();
        assert_eq!(apps, ["Sherlock", "Conteneurs", "Mises à jour"]);
        let ids: Vec<_> = groups[1].entries.iter().map(|e| e.id).collect();
        assert_eq!(ids, [4, 1]);
        assert!(group(Vec::new()).is_empty());
    }

    #[test]
    fn an_entry_is_kept_within_the_daemon_bounds() {
        let actions = (0..1000)
            .map(|i| (format!("k{i}"), "Libellé".repeat(100)))
            .chain([
                (String::new(), String::from("vide")),
                ("k".repeat(300), String::new()),
            ])
            .collect();
        let entry = Entry::from((
            1,
            "a".repeat(10_000),
            "é".repeat(10_000),
            "b".repeat(1 << 20),
            actions,
            true,
            0,
            false,
            "i".repeat(MAX_ICON_BYTES + 1),
        ));
        assert_eq!(entry.app.chars().count(), ui::MAX_APP_NAME_CHARS + 1);
        assert!(entry.icon_name.is_empty());
        assert_eq!(entry.summary.chars().count(), ui::MAX_SUMMARY_CHARS + 1);
        assert_eq!(entry.body.chars().count(), ui::MAX_BODY_CHARS + 1);
        assert_eq!(entry.actions.len(), MAX_ACTIONS);
        assert!(entry.actions.iter().all(|(k, l)| {
            !k.is_empty()
                && k.len() <= MAX_KEY_BYTES
                && l.chars().count() <= ui::MAX_LABEL_CHARS + 1
        }));
        // What is within the bounds stays whole.
        assert_eq!(
            cut(String::from("Sherlock"), ui::MAX_APP_NAME_CHARS),
            "Sherlock"
        );
    }

    /// The daemon names the application it found (lot Q-292): the centre groups by it, and
    /// says « Application » when it found none.
    #[test]
    fn the_application_the_daemon_found_groups_its_notifications() {
        let wire = |id: u32, app: &str, icon: &str| -> Wire {
            let none = String::new();
            let (app, icon) = (app.to_owned(), icon.to_owned());
            (
                id,
                app,
                none.clone(),
                none,
                Vec::new(),
                false,
                0,
                false,
                icon,
            )
        };
        let discord = "com.discordapp.Discord";
        let entries: Vec<Entry> = [
            wire(3, "Discord", discord),
            wire(2, "", ""),
            wire(1, "Discord", discord),
        ]
        .into_iter()
        .map(Entry::from)
        .collect();
        assert_eq!(entries[0].icon_name, discord);
        let groups = group(entries);
        let apps: Vec<_> = groups.iter().map(|g| g.app.as_str()).collect();
        assert_eq!(apps, ["Discord", ui::text::UNKNOWN_APP.get()]);
        assert_eq!(groups[0].entries.len(), 2);
    }
}
