//! « Presse-papiers » (lot A-55): the items of the compositor's clipboard history found by
//! what they hold or the application they came from, as Raycast's history; choosing one puts
//! it back on the clipboard, as Super + V does, for the next paste.
//!
//! The history is read through `sherlock_clipboard_history_v1` on the shell socket (ADR 0021,
//! lot D-42), by a thread of the process for as long as it lives, as the panel of Super + V
//! reads it (`clipboard-panel`, which depends on this crate: its reading is not shared). What
//! the compositor keeps out of it (a password manager's copies, lot D-42e) never reaches it.

use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use shell_protocol::clipboard::client::sherlock_clipboard_history_v1::{
    self as protocol, SherlockClipboardHistoryV1,
};
use sherlock_ui::launcher::{Glyph, text};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

use crate::search::fold;
use crate::source::{Action, Hit, Query, Source, Tile};

/// The items shown at most.
pub const MAX_CLIPS: usize = 3;
/// The shortest query that looks in the history.
pub const MIN_QUERY: usize = 2;
/// Characters of an item's title at most: its first line.
const TITLE: usize = 80;

/// What an item is: the protocol's `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Link,
    Files,
    Image,
}

impl Kind {
    fn from_wire(value: u32) -> Self {
        match value {
            1 => Self::Link,
            2 => Self::Files,
            3 => Self::Image,
            _ => Self::Text,
        }
    }
}

/// One item of the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub id: u32,
    pub kind: Kind,
    pub pinned: bool,
    /// When it was copied, in seconds since the Unix epoch.
    pub time: u64,
    /// The app_id or X11 class of its application; empty when unknown.
    pub app: String,
    pub preview: String,
}

impl Clip {
    /// Its application as a name: the last part of an app_id, with a capital.
    pub fn app_name(&self) -> String {
        let last = self.app.rsplit('.').next().unwrap_or_default();
        let mut chars = last.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => String::new(),
        }
    }
}

/// The history, kept up to date. Cheap to clone: the clones share it.
#[derive(Debug, Clone, Default)]
pub struct Live(Arc<Mutex<Vec<Clip>>>);

/// The history's object and its connection, to put an item back.
static CONTROL: Mutex<Option<(Connection, SherlockClipboardHistoryV1)>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Live {
    /// Items that never change: the tests'.
    pub fn fixed(list: Vec<Clip>) -> Self {
        Self(Arc::new(Mutex::new(list)))
    }

    /// The session's, read by one thread for the whole process, started the first time.
    pub fn session() -> Self {
        static SESSION: OnceLock<Live> = OnceLock::new();
        SESSION
            .get_or_init(|| {
                let live = Self::default();
                let kept = live.clone();
                let spawned = std::thread::Builder::new()
                    .name("launcher-clipboard".into())
                    .spawn(move || {
                        if let Err(error) = watch(&kept) {
                            tracing::info!(%error, "no clipboard history in the launcher");
                        }
                        lock(&kept.0).clear();
                        *lock(&CONTROL) = None;
                    });
                if let Err(error) = spawned {
                    tracing::warn!(%error, "the clipboard's history will not be found");
                }
                live
            })
            .clone()
    }

    /// The items now, pinned first, then the newest.
    pub fn list(&self) -> Vec<Clip> {
        lock(&self.0).clone()
    }
}

/// Puts item `id` back on the clipboard (ADR 0030), when the history is read.
pub fn put_back(id: u32) {
    match lock(&CONTROL).as_ref() {
        Some((connection, history)) => {
            history.paste(id);
            if let Err(error) = connection.flush() {
                tracing::warn!(%error, "cannot send to the compositor");
            }
        }
        None => tracing::warn!(id, "no clipboard history to put the item back from"),
    }
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("no shell socket in this session")]
    NoSocket,
    #[error("shell socket: {0}")]
    Socket(#[from] std::io::Error),
    #[error("Wayland: {0}")]
    Connect(#[from] wayland_client::ConnectError),
    #[error("Wayland: {0}")]
    Globals(#[from] wayland_client::globals::GlobalError),
    #[error("the compositor has no clipboard history: {0}")]
    Bind(#[from] wayland_client::globals::BindError),
    #[error("Wayland: {0}")]
    Dispatch(#[from] wayland_client::DispatchError),
}

/// What the thread gathers between two `done`.
#[derive(Default)]
struct Gathered {
    items: std::collections::BTreeMap<u32, Clip>,
    done: bool,
}

fn watch(live: &Live) -> Result<(), Error> {
    let path = shell_protocol::socket_from_env().ok_or(Error::NoSocket)?;
    let connection = Connection::from_socket(UnixStream::connect(path)?)?;
    let (globals, mut queue) = registry_queue_init::<Gathered>(&connection)?;
    let history: SherlockClipboardHistoryV1 = globals.bind(&queue.handle(), 1..=1, ())?;
    *lock(&CONTROL) = Some((connection, history));
    let mut gathered = Gathered::default();
    loop {
        queue.blocking_dispatch(&mut gathered)?;
        if std::mem::take(&mut gathered.done) {
            let mut items: Vec<Clip> = gathered.items.values().cloned().collect();
            items.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then(b.time.cmp(&a.time))
                    .then(b.id.cmp(&a.id))
            });
            *lock(&live.0) = items;
        }
    }
}

impl Dispatch<SherlockClipboardHistoryV1, ()> for Gathered {
    fn event(
        gathered: &mut Self,
        _: &SherlockClipboardHistoryV1,
        event: protocol::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            protocol::Event::Item {
                id,
                kind,
                pinned,
                time,
                app,
                preview,
            } => {
                let kind = Kind::from_wire(match kind {
                    WEnum::Value(kind) => kind as u32,
                    WEnum::Unknown(value) => value,
                });
                let clip = Clip {
                    id,
                    kind,
                    pinned: pinned != 0,
                    time: u64::from(time),
                    app,
                    preview,
                };
                gathered.items.insert(id, clip);
            }
            protocol::Event::Removed { id } => {
                gathered.items.remove(&id);
            }
            protocol::Event::Done => gathered.done = true,
            // The state (on or off) and the thumbnails: the launcher shows neither.
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Gathered {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// The history.
#[derive(Debug, Clone, Default)]
pub struct Clips {
    live: Live,
}

impl Clips {
    pub fn new(live: Live) -> Self {
        Self { live }
    }
}

/// Its first line that is not blank, cut to `TITLE` characters.
fn title(preview: &str) -> String {
    let line = preview
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    if line.chars().count() <= TITLE {
        return line.to_owned();
    }
    let cut: String = line.chars().take(TITLE - 1).collect();
    format!("{cut}…")
}

impl Source for Clips {
    fn section(&self) -> &'static str {
        text::CLIPBOARD.get()
    }

    /// Every word of the query is in what it holds or its application's name, as in the
    /// panel of Super + V; in the history's order.
    fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        if query.raw.trim().chars().count() < MIN_QUERY {
            return Vec::new();
        }
        self.live
            .list()
            .into_iter()
            .filter(|clip| {
                let folded = fold(&format!("{}\n{}", clip.preview, clip.app_name()));
                query
                    .terms
                    .iter()
                    .all(|term| folded.contains(term.as_str()))
            })
            .take(limit.min(MAX_CLIPS))
            .map(|clip| {
                let app = clip.app_name();
                let glyph = match clip.kind {
                    Kind::Files => Glyph::File,
                    _ => Glyph::Copy,
                };
                Hit {
                    title: title(&clip.preview),
                    subtitle: Some(if app.is_empty() {
                        text::CLIP_LINE.get().to_owned()
                    } else {
                        text::clip_from(&app)
                    }),
                    tile: Tile::Glyph(glyph),
                    action: Action::PutBack(clip.id),
                    app: None,
                    actions: Vec::new(),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(id: u32, kind: Kind, app: &str, preview: &str) -> Clip {
        Clip {
            id,
            kind,
            pinned: false,
            time: u64::from(id),
            app: app.into(),
            preview: preview.into(),
        }
    }

    fn source() -> Clips {
        Clips::new(Live::fixed(vec![
            clip(
                4,
                Kind::Link,
                "org.mozilla.firefox",
                "https://example.com/facture",
            ),
            clip(
                3,
                Kind::Text,
                "org.kde.kate",
                "\n  Réunion jeudi à 14 h\nsalle B",
            ),
            clip(2, Kind::Files, "", "/home/camille/Facture-2026.pdf"),
            clip(1, Kind::Text, "", &"long ".repeat(40)),
        ]))
    }

    fn found(query: &str) -> Vec<Hit> {
        source().search(&Query::new(query), 10)
    }

    #[test]
    fn an_item_is_found_by_what_it_holds_or_its_application() {
        let facture = found("facture");
        let ids: Vec<Action> = facture.iter().map(|h| h.action.clone()).collect();
        assert_eq!(ids, [Action::PutBack(4), Action::PutBack(2)]);
        assert_eq!(facture[1].tile, Tile::Glyph(Glyph::File));
        // Without accents, its first line as title, its application under it.
        let reunion = found("reunion");
        assert_eq!(reunion[0].title, "Réunion jeudi à 14 h");
        assert_eq!(
            reunion[0].subtitle.as_deref(),
            Some(text::clip_from("Kate").as_str())
        );
        assert_eq!(found("kate").len(), 1);
        // A long one is cut.
        let long = &found("long")[0].title;
        assert_eq!(long.chars().count(), TITLE);
        assert!(long.ends_with('…'));
        assert_eq!(
            found("long")[0].subtitle.as_deref(),
            Some(text::CLIP_LINE.get())
        );
    }

    #[test]
    fn a_short_query_or_no_history_finds_nothing() {
        assert!(found("f").is_empty());
        assert_eq!(source().search(&Query::new("e"), 10).len(), 0);
        assert!(
            Clips::default()
                .search(&Query::new("facture"), 10)
                .is_empty()
        );
        assert_eq!(source().section(), text::CLIPBOARD.get());
    }
}
