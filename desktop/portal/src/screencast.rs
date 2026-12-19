//! `org.freedesktop.impl.portal.ScreenCast`, the backend that `xdg-desktop-portal` calls when an
//! application (Discord, Chrome, Firefox) asks to share the screen. It asks the user what to
//! share in our picker, then shares it into PipeWire; the frontend hands the PipeWire node to
//! the application.
//!
//! A session lives at the path the frontend gives, with `org.freedesktop.impl.portal.Session`:
//! closing it, or the application leaving, stops its shares. A remote desktop's session
//! (`remote.rs`) is one of these too: the frontend selects its screens here.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use zbus::{
    Connection,
    object_server::SignalEmitter,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

use crate::remote::{Input, Tools};
use crate::{
    capture::{self, Share, Source},
    persist::{Persist, Restore},
    picker,
};

/// `AvailableSourceTypes`: a screen (`MONITOR`) or a window (`WINDOW`).
pub const MONITOR: u32 = 1;
pub const WINDOW: u32 = 2;
/// `AvailableCursorModes`: hidden or drawn into the frames, never as metadata.
const CURSOR_HIDDEN: u32 = 1;
const CURSOR_EMBEDDED: u32 = 2;
/// The devices of a remote desktop: the keyboard and the pointer; never a touch screen.
pub const KEYBOARD: u32 = 1;
pub const POINTER: u32 = 2;
pub const DEVICES: u32 = KEYBOARD | POINTER;
/// Answers of a request.
pub(crate) const SUCCESS: u32 = 0;
pub(crate) const CANCELLED: u32 = 1;
pub(crate) const FAILED: u32 = 2;

pub(crate) type Options = HashMap<String, OwnedValue>;

/// What the application asked for in `SelectSources`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub types: u32,
    pub multiple: bool,
    pub cursor: bool,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            types: MONITOR,
            multiple: false,
            cursor: true,
        }
    }
}

impl Selection {
    /// Reads the options of `SelectSources`, keeping what we can do.
    pub fn from_options(options: &Options) -> Self {
        let number = |key: &str| options.get(key).and_then(|v| u32::try_from(v).ok());
        let types = number("types").map_or(MONITOR, |t| t & (MONITOR | WINDOW));
        Self {
            types: if types == 0 { MONITOR } else { types },
            multiple: options
                .get("multiple")
                .and_then(|v| bool::try_from(v).ok())
                .unwrap_or(false),
            cursor: number("cursor_mode").is_none_or(|m| m != CURSOR_HIDDEN),
        }
    }
}

/// A session: what it asked for, the application, and its shares once started.
#[derive(Default)]
pub struct Session {
    pub app_id: String,
    pub selection: Selection,
    /// A screen or a window is shared: a screen share, or a remote desktop that selected
    /// sources.
    pub cast: bool,
    /// A remote desktop's (`remote.rs`).
    pub remote: bool,
    /// The devices a remote desktop asked for, then those the user let it drive.
    pub devices: u32,
    pub granted: u32,
    /// « Se souvenir de ce choix »: what the application asked for and the data handed back.
    pub persist: Persist,
    pub shares: Vec<(Source, Share)>,
    /// The connection that drives the pointer and the keyboard, for the devices granted.
    pub input: Option<Box<dyn Input>>,
}

/// The sessions open, by path: shared with the indicator.
pub type Sessions = Arc<Mutex<HashMap<OwnedObjectPath, Session>>>;

pub struct ScreenCast {
    pub sessions: Sessions,
    pub tools: Tools,
}

/// Where the bar follows the shares and stops them (`org.sherlockos.ScreenShare1`).
pub const SHARES_PATH: &str = "/org/sherlockos/ScreenShare";
pub const SHARES_INTERFACE: &str = "org.sherlockos.ScreenShare1";

/// The applications sharing now, one per session that shares or controls the desktop.
fn sharing(sessions: &Sessions) -> Vec<String> {
    lock(sessions)
        .values()
        .filter(|s| !s.shares.is_empty() || s.granted != 0)
        .map(|s| s.app_id.clone())
        .collect()
}

/// Tells the bar what is shared now.
pub(crate) async fn announce(bus: &Connection, sessions: &Sessions) {
    let apps = sharing(sessions);
    let emitted = (bus.emit_signal(
        None::<()>,
        SHARES_PATH,
        SHARES_INTERFACE,
        "Changed",
        &(apps,),
    ))
    .await;
    if let Err(err) = emitted {
        tracing::warn!("screen share indicator: {err}");
    }
}

/// Ends the session at `path`: its shares stop, the frontend is told (`Closed`), and its
/// object goes.
async fn end(bus: &Connection, sessions: &Sessions, path: &OwnedObjectPath) {
    let session = lock(sessions).remove(path);
    // The shares stop as they drop: their threads join, off the bus's thread.
    blocking::unblock(move || drop(session)).await;
    let server = bus.object_server();
    if let Ok(object) = server.interface::<_, SessionObject>(path).await {
        let _ = SessionObject::closed(object.signal_emitter()).await;
    }
    let _ = server.remove::<SessionObject, _>(path).await;
    announce(bus, sessions).await;
}

/// Ends the sessions whose shares all stopped: their screen or window went away, or PipeWire
/// stopped reading. The frontend tells the application; the bar's indicator goes.
pub async fn reap(bus: &Connection, sessions: &Sessions) {
    let over: Vec<OwnedObjectPath> = lock(sessions)
        .iter()
        .filter(|(_, s)| !s.shares.is_empty() && s.shares.iter().all(|(_, sh)| !sh.running()))
        .map(|(path, _)| path.clone())
        .collect();
    for path in over {
        tracing::info!(%path, "screen share over");
        end(bus, sessions, &path).await;
    }
}

/// `org.sherlockos.ScreenShare1`: the bar's indicator and its « Arrêter le partage ».
pub struct Shares {
    pub sessions: Sessions,
}

#[zbus::interface(name = "org.sherlockos.ScreenShare1")]
impl Shares {
    /// The applications sharing now.
    async fn sharing(&self) -> Vec<String> {
        sharing(&self.sessions)
    }

    /// Stops every share: the applications are told their session closed.
    async fn stop_all(&self, #[zbus(connection)] bus: &Connection) {
        let paths: Vec<OwnedObjectPath> = lock(&self.sessions).keys().cloned().collect();
        for path in paths {
            end(bus, &self.sessions, &path).await;
        }
    }
}

pub(crate) fn lock(
    sessions: &Sessions,
) -> std::sync::MutexGuard<'_, HashMap<OwnedObjectPath, Session>> {
    sessions.lock().unwrap_or_else(PoisonError::into_inner)
}

#[zbus::interface(name = "org.freedesktop.impl.portal.ScreenCast")]
impl ScreenCast {
    async fn create_session(
        &self,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        app_id: String,
        _options: Options,
        #[zbus(connection)] bus: &Connection,
    ) -> (u32, Options) {
        let session = Session {
            app_id,
            ..Session::default()
        };
        open(bus, &self.sessions, session_handle, session).await
    }

    async fn select_sources(
        &self,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        _app_id: String,
        options: Options,
    ) -> (u32, Options) {
        let path = OwnedObjectPath::from(session_handle);
        match lock(&self.sessions).get_mut(&path) {
            Some(session) => {
                session.selection = Selection::from_options(&options);
                session.cast = true;
                session.persist.read(&options);
                (SUCCESS, Options::new())
            }
            None => (FAILED, Options::new()),
        }
    }

    async fn start(
        &self,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        _app_id: String,
        _parent_window: String,
        _options: Options,
        #[zbus(connection)] bus: &Connection,
    ) -> (u32, Options) {
        let path = OwnedObjectPath::from(session_handle);
        match begin(bus, &self.sessions, &path, &self.tools).await {
            Ok(results) => (SUCCESS, results),
            Err(code) => (code, Options::new()),
        }
    }

    #[zbus(property, name = "AvailableSourceTypes")]
    fn available_source_types(&self) -> u32 {
        MONITOR | WINDOW
    }

    #[zbus(property, name = "AvailableCursorModes")]
    fn available_cursor_modes(&self) -> u32 {
        CURSOR_HIDDEN | CURSOR_EMBEDDED
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        5
    }
}

/// What the frontend tells the application of a stream.
fn stream_properties(source: &Source, (w, h): (u32, u32)) -> HashMap<&'static str, Value<'static>> {
    let kind = match source {
        Source::Screen(_) => MONITOR,
        Source::Window(_) => WINDOW,
    };
    HashMap::from([
        ("source_type", Value::from(kind)),
        ("size", Value::from((w as i32, h as i32))),
    ])
}

/// Why a share could not start.
#[derive(Debug, thiserror::Error)]
pub(crate) enum StartError {
    #[error(transparent)]
    Capture(#[from] capture::Error),
    #[error(transparent)]
    Picker(#[from] picker::Error),
}

/// What a session asks at `Start`.
#[derive(Debug, Clone)]
pub(crate) struct Ask {
    pub app_id: String,
    pub selection: Selection,
    pub cast: bool,
    pub devices: u32,
    pub persist: Persist,
}

/// What `Start` gives: the shares, the devices the application may drive, and what is
/// remembered when the user said so.
pub(crate) struct Started {
    pub shares: Vec<(Source, Share)>,
    pub granted: u32,
    pub remember: Option<Restore>,
}

/// What the user chose, or what was remembered: the sources, the devices, whether to keep it.
pub(crate) fn decide(
    ask: &Ask,
    sources: &[Source],
    pick: impl FnOnce(&picker::Request) -> Result<Option<picker::Answer>, picker::Error>,
) -> Result<Option<(Vec<Source>, u32, bool)>, picker::Error> {
    // Remembered: every source there again, and the devices asked among those let before.
    if let Some(restore) = &ask.persist.restore {
        let chosen = match ask.cast {
            true => restore.resolve(sources),
            false => Some(Vec::new()),
        };
        let devices = ask.devices & restore.devices == ask.devices;
        let something = ask.cast || ask.devices != 0;
        if let Some(chosen) = chosen
            && devices
            && something
        {
            tracing::info!(app_id = ask.app_id, "the choice remembered: not asked");
            return Ok(Some((chosen, ask.devices, true)));
        }
    }
    let request = picker::Request {
        app_id: ask.app_id.clone(),
        selection: ask.selection.clone(),
        sources: sources.to_vec(),
        devices: ask.devices,
        persist: ask.persist.mode != crate::persist::PERSIST_NONE,
        cast: ask.cast,
    };
    let Some(answer) = pick(&request)? else {
        return Ok(None);
    };
    let granted = if answer.control { ask.devices } else { 0 };
    Ok(Some((answer.sources, granted, answer.remember)))
}

/// Asks the user, or takes what was remembered, then starts a share of each source chosen.
/// `None`: cancelled.
pub(crate) fn start(ask: &Ask, picker: &std::path::Path) -> Result<Option<Started>, StartError> {
    let sources = match ask.cast {
        true => capture::sources()?,
        false => Vec::new(),
    };
    let pick = |request: &picker::Request| {
        let mut command = std::process::Command::new(picker);
        command.arg("--pick");
        picker::pick_with(command, request)
    };
    let Some((chosen, granted, remember)) = decide(ask, &sources, pick)? else {
        return Ok(None);
    };
    let mut shares = Vec::new();
    for source in &chosen {
        let share = capture::share(source.clone(), ask.selection.cursor)?;
        shares.push((source.clone(), share));
    }
    let remember = remember.then(|| Restore::of(&chosen, granted));
    Ok(Some(Started {
        shares,
        granted,
        remember,
    }))
}

/// Puts `session` at `session_handle`, with its `Session` object.
pub(crate) async fn open(
    bus: &Connection,
    sessions: &Sessions,
    session_handle: ObjectPath<'_>,
    session: Session,
) -> (u32, Options) {
    let path = OwnedObjectPath::from(session_handle);
    let object = SessionObject {
        path: path.clone(),
        sessions: Arc::clone(sessions),
    };
    if let Err(err) = bus.object_server().at(&path, object).await {
        tracing::warn!("session {path}: {err}");
        return (FAILED, Options::new());
    }
    lock(sessions).insert(path, session);
    (SUCCESS, Options::new())
}

/// `Start` of the session at `path`, for both portals: asks, starts the shares, connects the
/// remote input when devices were granted, and answers the results. `Err`: the answer code.
pub(crate) async fn begin(
    bus: &Connection,
    sessions: &Sessions,
    path: &OwnedObjectPath,
    tools: &Tools,
) -> Result<Options, u32> {
    let Some((ask, remote)) = lock(sessions).get(path).map(|s| {
        let ask = Ask {
            app_id: s.app_id.clone(),
            selection: s.selection.clone(),
            // A screen share shares, SelectSources called or not.
            cast: s.cast || !s.remote,
            devices: if s.remote { s.devices } else { 0 },
            persist: s.persist.clone(),
        };
        (ask, s.remote)
    }) else {
        tracing::warn!(%path, "a share asked for an unknown session");
        return Err(FAILED);
    };
    // Said in the log: whether an application's request reaches the backend at all.
    tracing::info!(ask.app_id, ?ask.selection, ask.cast, ask.devices, "screen share asked");
    // The picker waits for the user, the shares for PipeWire: off the bus's thread.
    let tools = tools.clone();
    let started = blocking::unblock(move || {
        let started = start(&ask, &tools.picker)?;
        // The pointer and the keyboard, on the compositor's shell socket.
        let input = match &started {
            Some(s) if s.granted != 0 => match (tools.input)() {
                Ok(input) => Some(input),
                Err(err) => {
                    tracing::warn!("remote desktop: {err}");
                    None
                }
            },
            _ => None,
        };
        Ok::<_, StartError>((started, input, ask))
    })
    .await;
    let (started, input, ask) = match started {
        Ok((Some(started), input, ask)) => (started, input, ask),
        Ok((None, _, _)) => return Err(CANCELLED),
        Err(err) => {
            tracing::warn!("screen share: {err}");
            return Err(FAILED);
        }
    };
    let granted = if input.is_some() { started.granted } else { 0 };
    let mut results: Vec<(&str, Value<'_>)> = Vec::new();
    if ask.cast {
        let streams: Vec<(u32, HashMap<&str, Value<'_>>)> = (started.shares.iter())
            .map(|(source, share)| (share.node, stream_properties(source, share.size)))
            .collect();
        results.push(("streams", Value::from(streams)));
    }
    if remote {
        results.push(("devices", Value::from(granted)));
        results.push(("clipboard_enabled", Value::from(false)));
    }
    let remember = started.remember.map(|mut r| {
        r.devices = granted;
        r
    });
    results.extend(ask.persist.results(remember.as_ref()));
    let results: Options = results
        .into_iter()
        .filter_map(|(k, v)| Some((k.to_owned(), OwnedValue::try_from(v).ok()?)))
        .collect();
    match lock(sessions).get_mut(path) {
        Some(session) => {
            session.shares = started.shares;
            session.granted = granted;
            session.input = input;
        }
        // Closed while the user chose: the shares stop.
        None => return Err(CANCELLED),
    }
    if granted != 0 {
        tracing::info!(
            ask.app_id,
            granted,
            "remote desktop: the application drives the input"
        );
    }
    announce(bus, sessions).await;
    Ok(results)
}

/// `org.freedesktop.impl.portal.Session` of a session.
struct SessionObject {
    path: OwnedObjectPath,
    sessions: Sessions,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Session")]
impl SessionObject {
    async fn close(&self, #[zbus(connection)] bus: &Connection) {
        end(bus, &self.sessions, &self.path).await;
    }

    #[zbus(signal)]
    async fn closed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(pairs: &[(&str, Value<'_>)]) -> Options {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), OwnedValue::try_from(v.clone()).unwrap()))
            .collect()
    }

    #[test]
    fn the_options_keep_what_can_be_shared() {
        assert_eq!(
            Selection::from_options(&Options::new()),
            Selection::default()
        );
        let asked = options(&[
            ("types", Value::from(MONITOR | WINDOW | 4)),
            ("multiple", Value::from(true)),
            ("cursor_mode", Value::from(CURSOR_HIDDEN)),
        ]);
        let selection = Selection::from_options(&asked);
        assert_eq!(
            selection,
            Selection {
                types: MONITOR | WINDOW,
                multiple: true,
                cursor: false,
            }
        );
        // Only a virtual screen, which we do not have: a real one instead.
        let virtual_only = options(&[("types", Value::from(4u32))]);
        assert_eq!(Selection::from_options(&virtual_only).types, MONITOR);
        // Metadata is not offered: drawn in.
        let metadata = options(&[("cursor_mode", Value::from(4u32))]);
        assert!(Selection::from_options(&metadata).cursor);
    }

    #[test]
    fn a_stream_says_its_kind_and_size() {
        let screen = Source::Screen(capture::Screen {
            name: String::from("eDP-1"),
            description: String::new(),
        });
        let properties = stream_properties(&screen, (1920, 1080));
        assert_eq!(properties["source_type"], Value::from(MONITOR));
        assert_eq!(properties["size"], Value::from((1920, 1080)));
    }
}
