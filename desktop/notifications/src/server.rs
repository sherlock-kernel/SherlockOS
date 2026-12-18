//! The `org.freedesktop.Notifications` server, on the session bus (Desktop Notifications
//! Specification 1.2), with zbus.

use std::collections::HashMap;
use std::sync::Arc;

use zbus::blocking::{Connection, connection};
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

use crate::core::Core;
use crate::model::{Reason, Request};

/// The well-known name, the object path and the interface of the specification.
pub const NAME: &str = "org.freedesktop.Notifications";
pub const PATH: &str = "/org/freedesktop/Notifications";
pub const INTERFACE: &str = "org.freedesktop.Notifications";

/// What the server can do: actions as buttons, a body with bold and italic, icons that do
/// not move, and KDE's reply typed in the bubble (`inline-reply`, lot AN-04b).
const CAPABILITIES: [&str; 5] = [
    "actions",
    "body",
    "body-markup",
    "icon-static",
    "inline-reply",
];

struct Server {
    core: Arc<Core>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> u32 {
        let sender = sender(&header);
        // Who it is, asked once per sender (lot Q-292): the application when its name and
        // hints say nothing (`origin`). Awaited, never blocking: the reply comes through this
        // executor.
        let pid = if sender.is_empty() || self.core.knows_sender(&sender) {
            None
        } else {
            process_of(connection, &sender).await
        };
        self.core.notify(Request {
            sender,
            pid,
            app_name,
            replaces_id,
            app_icon,
            summary,
            body,
            actions,
            hints,
            expire_timeout,
            ..Request::default()
        })
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<()> {
        // The specification asks for an empty error when the notification does not exist; one
        // of another application does not exist for this one.
        let sender = sender(&header);
        if !self.core.close_from(id, &sender) {
            return Err(zbus::fdo::Error::Failed(String::new()));
        }
        // To the application, as every signal of its notifications (`Core::emit`).
        self.core.signal_closed_to(&sender, id, Reason::Closed);
        Ok(())
    }

    async fn get_capabilities(&self) -> Vec<String> {
        CAPABILITIES.map(String::from).to_vec()
    }

    /// Name, vendor, version, version of the specification. The OS has no name yet.
    #[zbus(out_args("name", "vendor", "version", "spec_version"))]
    async fn get_server_information(&self) -> (String, String, String, String) {
        (
            String::from(env!("CARGO_PKG_NAME")),
            String::from("SherlockOS"),
            String::from(env!("CARGO_PKG_VERSION")),
            String::from("1.2"),
        )
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    /// The text typed in the reply field of notification `id` (KDE's extension, lot AN-04b).
    #[zbus(signal)]
    async fn notification_replied(
        emitter: &SignalEmitter<'_>,
        id: u32,
        text: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

/// The unique bus name of the caller, empty on a direct connection.
fn sender(header: &Header<'_>) -> String {
    header.sender().map(|s| s.to_string()).unwrap_or_default()
}

/// The process of the unique bus name `sender` (`GetConnectionUnixProcessID`).
async fn process_of(connection: &zbus::Connection, sender: &str) -> Option<u32> {
    let name = zbus::names::BusName::try_from(sender).ok()?;
    let proxy = zbus::fdo::DBusProxy::new(connection).await.ok()?;
    proxy.get_connection_unix_process_id(name).await.ok()
}

/// Serves `core` on the bus `builder` connects to. `Ok(None)` when another daemon already owns
/// the name (Plasma, another notification daemon): this one must not run.
pub fn start(
    builder: connection::Builder<'_>,
    core: &Arc<Core>,
) -> zbus::Result<Option<Connection>> {
    let server = Server {
        core: Arc::clone(core),
    };
    let history = crate::history::History {
        core: Arc::clone(core),
    };
    let bus = builder
        .serve_at(PATH, server)?
        .serve_at(crate::history::PATH, history)?
        .build()?;
    match bus.request_name_with_flags(NAME, RequestNameFlags::DoNotQueue.into()) {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {}
        Ok(_) | Err(zbus::Error::NameTaken) => return Ok(None),
        Err(error) => return Err(error),
    }
    core.attach(bus.clone())
        .map_err(|e| zbus::Error::Failure(e.to_string()))?;
    Ok(Some(bus))
}
