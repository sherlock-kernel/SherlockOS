//! Whose dialog a window is (lot Q-316): the file picker that Evidence draws for Firefox is a
//! window of Firefox's, under its icon in the dock, above its window, never an Evidence icon
//! of its own, as a sheet on macOS or a common dialog on Windows.
//!
//! With a Wayland parent (`wayland:<handle>`), the picker imports it through xdg-foreign and the
//! compositor knows its owner. An X11 parent (`x11:<xid>`, Chromium or an Electron application
//! under XWayland, a game of Proton) cannot be named over Wayland, and an application may give
//! no parent at all: the backend then claims the picker's process for the application that
//! asked, on the compositor's shell socket (`sherlock_dialog_owner_v1`), with what it knows of
//! the caller: the parent given, its process (the peer of the D-Bus connection that made the
//! request), its app id. The claim lasts as long as the picker runs.

use shell_protocol::client::sherlock_dialog_owner_v1::SherlockDialogOwnerV1;
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{self, WlRegistry},
};

/// What the compositor is told of the application a dialog is for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Claim {
    /// The portal's `parent_window`: `wayland:<handle>`, `x11:<xid>`, or empty.
    pub parent: String,
    /// The process of the application that asked, 0 when unknown.
    pub caller: u32,
    /// The portal's app id of the application, empty for most programs of the host.
    pub app_id: String,
    pub modal: bool,
}

/// The unique bus name of the application that made the request at `handle`. The frontend
/// names a request `/org/freedesktop/portal/desktop/request/<sender>/<token>`, the sender's
/// unique name without its colon, its dots turned into underscores (`:1.42` gives `1_42`).
pub fn sender_of(handle: &str) -> Option<String> {
    let rest = handle.strip_prefix("/org/freedesktop/portal/desktop/request/")?;
    let (sender, token) = rest.split_once('/')?;
    let valid = !sender.is_empty()
        && !token.is_empty()
        && sender
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    valid.then(|| format!(":{}", sender.replace('_', ".")))
}

/// The process of the D-Bus connection `name`, as the bus knows it; 0 when it does not.
pub async fn pid_of(bus: &zbus::Connection, name: &str) -> u32 {
    let reply = bus
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetConnectionUnixProcessID",
            &(name,),
        )
        .await;
    match reply.and_then(|r| r.body().deserialize::<u32>()) {
        Ok(pid) => pid,
        Err(err) => {
            tracing::debug!(name, "no process for the connection: {err}");
            0
        }
    }
}

/// The process of the application that made the request at `handle`, 0 when unknown (a
/// Flatpak's requests come through its D-Bus proxy: its app id then tells it).
pub async fn caller_pid(bus: &zbus::Connection, handle: &str) -> u32 {
    match sender_of(handle) {
        Some(sender) => pid_of(bus, &sender).await,
        None => 0,
    }
}

/// A claim made: it lasts until this is dropped.
pub struct Held {
    connection: Connection,
    owner: SherlockDialogOwnerV1,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.owner.destroy();
        let _ = self.connection.flush();
    }
}

struct Registry;

impl Dispatch<WlRegistry, GlobalListContents> for Registry {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Registry: SherlockDialogOwnerV1);

/// Claims the windows of process `pid` for the application `claim` describes, on the shell
/// socket of the session. `None` when the compositor does not offer it (another compositor, a
/// session without shell socket): the dialog then shows as its own program's.
pub fn claim(pid: u32, claim: &Claim) -> Option<Held> {
    let connection = shell_protocol::connect()
        .inspect_err(|err| tracing::debug!("no shell socket for the dialog's owner: {err}"))
        .ok()?;
    claim_on(connection, pid, claim)
}

/// `claim` on an open connection.
pub fn claim_on(connection: Connection, pid: u32, claim: &Claim) -> Option<Held> {
    let (globals, mut queue) = registry_queue_init::<Registry>(&connection).ok()?;
    let owner: SherlockDialogOwnerV1 = globals
        .bind(&queue.handle(), 1..=1, ())
        .inspect_err(|err| tracing::debug!("no sherlock_dialog_owner_v1: {err}"))
        .ok()?;
    owner.claim(
        pid,
        claim.parent.clone(),
        claim.caller,
        claim.app_id.clone(),
        u32::from(claim.modal),
    );
    // Arrived before the dialog's first window can show.
    queue.roundtrip(&mut Registry).ok()?;
    tracing::info!(
        pid,
        parent = claim.parent,
        caller = claim.caller,
        app_id = claim.app_id,
        "dialog claimed for the application that asked"
    );
    Some(Held { connection, owner })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caller_is_read_from_the_handle_of_its_request() {
        assert_eq!(
            sender_of("/org/freedesktop/portal/desktop/request/1_42/gtk123").as_deref(),
            Some(":1.42")
        );
        assert_eq!(
            sender_of("/org/freedesktop/portal/desktop/request/1_2345/t").as_deref(),
            Some(":1.2345")
        );
        for other in [
            "",
            "/org/freedesktop/portal/desktop/request/1_42",
            "/org/freedesktop/portal/desktop/request//t",
            "/org/freedesktop/portal/desktop/session/1_42/t",
            "/org/freedesktop/portal/desktop/request/1.42/t",
        ] {
            assert_eq!(sender_of(other), None, "{other}");
        }
    }
}
