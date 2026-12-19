//! `org.sherlockos.Notifications.History`: a small private interface of the daemon, for the
//! notification centre of the top bar. It lists the history, empties it, and runs an action of
//! a notification that is still open. `Changed` tells a listener to read the list again. See
//! "History over D-Bus" in `docs/notifications.md`.

use std::sync::Arc;

use zbus::object_server::SignalEmitter;

use crate::core::Core;
use crate::model::{INLINE_REPLY, Notification, Urgency};

/// Object path and interface name. The daemon serves them on the same connection as
/// `org.freedesktop.Notifications`, under the same well-known name.
pub const PATH: &str = "/org/sherlockos/Notifications";
pub const INTERFACE: &str = "org.sherlockos.Notifications.History";

/// One notification of the history, as `List` sends it (`(usssa(ss)bxbs)`): id, application
/// (empty when unknown), title, body as plain text, actions as key and label, whether it is
/// still open, the time it came in seconds since 1970, whether it is critical, the icon of its
/// application (the `Icon` of its desktop file, a theme name or a path; empty without one).
/// The application and its icon are the ones the daemon found (lot Q-292).
pub type Entry = (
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

/// The history entry of `note`.
pub fn entry(note: &Notification, open: bool) -> Entry {
    let body = note.body.iter().map(|span| span.text.as_str()).collect();
    let received = note
        .received
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    (
        note.id,
        note.origin.name.clone(),
        note.summary.clone(),
        body,
        // The centre has no text field: a reply is typed in the bubble (lot AN-04b).
        note.actions
            .iter()
            .filter(|(key, _)| key != INLINE_REPLY)
            .cloned()
            .collect(),
        open,
        received,
        note.urgency == Urgency::Critical,
        note.origin.icon_name.clone().unwrap_or_default(),
    )
}

/// Ids `Remove` reads at most: the whole history.
pub const MAX_REMOVED: usize = sherlock_ui::notifications::HISTORY;
/// Longest activation token passed on to an application: the compositor's are far shorter.
pub const MAX_TOKEN_BYTES: usize = 256;

pub(crate) struct History {
    pub(crate) core: Arc<Core>,
}

#[zbus::interface(name = "org.sherlockos.Notifications.History")]
impl History {
    /// The history, newest first.
    async fn list(&self) -> Vec<Entry> {
        self.core.history_entries()
    }

    /// Empties the history (« Tout effacer »). Open notifications stay on screen.
    async fn clear(&self) {
        self.core.clear_history();
    }

    /// Takes the notifications `ids` out of the history (« × » in the centre, D-23d); those
    /// still on screen close, dismissed. At most `MAX_REMOVED` ids are read.
    async fn remove(&self, ids: Vec<u32>) {
        self.core.remove(&ids[..ids.len().min(MAX_REMOVED)]);
    }

    /// Runs the action `key` of the notification `id`, as its button on a bubble would:
    /// `ActionInvoked`, then it closes unless it is resident. An id that is no longer open, or
    /// a key it does not have, is an error.
    async fn invoke_action(&self, id: u32, key: String) -> zbus::fdo::Result<()> {
        if self.core.invoke(id, &key) {
            Ok(())
        } else {
            Err(zbus::fdo::Error::Failed(format!(
                "notification {id} is not open or has no action {key}"
            )))
        }
    }

    /// `InvokeAction`, preceded by `ActivationToken` with the activation `token` of the click in
    /// the centre (lot Q-52d): the application brings its window forward with it. A token
    /// longer than `MAX_TOKEN_BYTES` is not passed on.
    async fn invoke_activated(&self, id: u32, key: String, token: String) -> zbus::fdo::Result<()> {
        let token = (token.len() <= MAX_TOKEN_BYTES && !token.is_empty()).then_some(token.as_str());
        if self.core.invoke_activated(id, &key, token) {
            Ok(())
        } else {
            Err(zbus::fdo::Error::Failed(format!(
                "notification {id} is not open or has no action {key}"
            )))
        }
    }

    /// A click on notification `id` in the centre (lot Q-286): what a click on its bubble does
    /// while it is open, its application brought forward even once it closed
    /// (`Core::open_from_history`), with the activation `token` of the click. An id the
    /// history no longer has is an error.
    async fn open(&self, id: u32, token: String) -> zbus::fdo::Result<()> {
        let token = (token.len() <= MAX_TOKEN_BYTES && !token.is_empty()).then_some(token);
        if !self.core.in_history(id) {
            return Err(zbus::fdo::Error::Failed(format!(
                "notification {id} is not in the history"
            )));
        }
        // On a thread of its own, never the bus's executor: bringing the window forward talks
        // to the compositor, and asking whether the application is still on the bus waits for
        // a reply this executor would read.
        let core = Arc::clone(&self.core);
        std::thread::Builder::new()
            .name(String::from("open"))
            .spawn(move || core.open_from_history(id, token.as_deref()))
            .map(|_| ())
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// The history changed: a notification came, closed, or the history was emptied.
    #[zbus(signal)]
    pub(crate) async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}
