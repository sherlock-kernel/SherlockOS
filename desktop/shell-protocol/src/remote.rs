//! The pointer and the keyboard driven for a paired device, the client side
//! (`sherlock_remote_input_v1`, lot AN-11): `sherlockos-android` moves the pointer, clicks,
//! scrolls and types for the phone used as touchpad and keyboard (ADR 0079); the portal backend
//! drives them for an application the user let control the desktop (version 2, RemoteDesktop).
//! The compositor
//! offers the protocol on its shell socket only, and refuses what it must (a locked session,
//! the session's keys): this side only sends.

use std::fmt;
use std::io;

use wayland_client::globals::{BindError, GlobalError, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{ConnectError, Connection, Dispatch, EventQueue, QueueHandle};

use crate::remote_input::client::sherlock_remote_input_v1::{self as wire, SherlockRemoteInputV1};

/// The modifiers held around a key or a text, summed (the protocol's `modifiers`).
pub const SHIFT: u32 = 1;
pub const CTRL: u32 = 2;
pub const ALT: u32 = 4;
pub const SUPER: u32 = 8;

/// Linux's codes of the three buttons of a mouse.
pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;
pub const BTN_MIDDLE: u32 = 0x112;

/// What can go wrong.
#[derive(Debug)]
pub enum Error {
    /// No shell socket in the environment, or nobody listens there.
    NoShell,
    Connect(ConnectError),
    Globals(GlobalError),
    /// The compositor does not offer the protocol.
    Unsupported(BindError),
    /// The compositor went away.
    Lost(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoShell => write!(f, "no shell socket in the session"),
            Error::Connect(error) => write!(f, "cannot open the connection: {error}"),
            Error::Globals(error) => write!(f, "cannot list the compositor's globals: {error}"),
            Error::Unsupported(error) => {
                write!(f, "the compositor does not take remote input: {error}")
            }
            Error::Lost(error) => write!(f, "lost the compositor: {error}"),
        }
    }
}

impl std::error::Error for Error {}

struct Nothing;

impl Dispatch<WlRegistry, GlobalListContents> for Nothing {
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

impl Dispatch<SherlockRemoteInputV1, ()> for Nothing {
    fn event(
        _: &mut Self,
        _: &SherlockRemoteInputV1,
        _: wire::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// A connection that drives the pointer and the keyboard.
pub struct RemoteInput {
    connection: Connection,
    queue: EventQueue<Nothing>,
    input: SherlockRemoteInputV1,
}

impl RemoteInput {
    /// Connects to the shell socket of the session (`WAYLAND_DISPLAY`, `XDG_RUNTIME_DIR`).
    pub fn connect() -> Result<Self, Error> {
        let path = crate::socket_from_env().ok_or(Error::NoShell)?;
        let stream = std::os::unix::net::UnixStream::connect(&path).map_err(|_| Error::NoShell)?;
        let connection = Connection::from_socket(stream).map_err(Error::Connect)?;
        Self::with_connection(connection)
    }

    /// Binds the protocol on `connection`, which must be the shell socket's.
    pub fn with_connection(connection: Connection) -> Result<Self, Error> {
        let (globals, queue) =
            registry_queue_init::<Nothing>(&connection).map_err(Error::Globals)?;
        let input: SherlockRemoteInputV1 = globals
            .bind(&queue.handle(), 1..=2, ())
            .map_err(Error::Unsupported)?;
        Ok(Self {
            connection,
            queue,
            input,
        })
    }

    pub fn motion(&self, dx: f64, dy: f64) {
        self.input.motion(dx, dy);
    }

    /// `button`: from [`BTN_LEFT`] to `BTN_TASK` (0x117).
    pub fn button(&self, button: u32, pressed: bool) {
        self.input.button(button, u32::from(pressed));
    }

    pub fn scroll(&self, dx: f64, dy: f64) {
        self.input.scroll(dx, dy);
    }

    /// A key by Linux's code, pressed and released with `modifiers` held.
    pub fn key(&self, code: u32, modifiers: u32) {
        self.input.key(code, modifiers);
    }

    /// The version the compositor offers: 2 for the requests of the portal.
    pub fn version(&self) -> u32 {
        use wayland_client::Proxy as _;
        self.input.version()
    }

    /// The pointer to `(x, y)` of a frame `width` × `height` showing the screen `output`
    /// (version 2).
    pub fn motion_absolute(&self, output: &str, (x, y): (f64, f64), (width, height): (u32, u32)) {
        if self.version() >= 2 {
            self.input
                .motion_absolute(output.to_owned(), x, y, width, height);
        }
    }

    /// The same in a frame showing the window of the foreign toplevel `identifier` (version 2).
    pub fn motion_window(&self, identifier: &str, (x, y): (f64, f64), (width, height): (u32, u32)) {
        if self.version() >= 2 {
            self.input
                .motion_window(identifier.to_owned(), x, y, width, height);
        }
    }

    /// A key by Linux's code, pressed or released (version 2).
    pub fn key_state(&self, code: u32, pressed: bool) {
        if self.version() >= 2 {
            self.input.key_state(code, u32::from(pressed));
        }
    }

    /// The key giving the X11 `keysym`, pressed or released (version 2).
    pub fn keysym_state(&self, keysym: u32, pressed: bool) {
        if self.version() >= 2 {
            self.input.keysym_state(keysym, u32::from(pressed));
        }
    }

    /// Steps of a wheel, `horizontal` or not (version 2).
    pub fn wheel(&self, horizontal: bool, steps: i32) {
        if self.version() >= 2 {
            self.input.wheel(u32::from(horizontal), steps);
        }
    }

    /// `text` typed with `modifiers` held around each character.
    pub fn text(&self, text: &str, modifiers: u32) {
        self.input.text(text.to_owned(), modifiers);
    }

    /// Sends what was asked, and reads what the compositor said, without waiting: an error
    /// says the compositor is gone.
    pub fn flush(&mut self) -> Result<(), Error> {
        self.connection
            .flush()
            .map_err(|e| Error::Lost(io::Error::other(e)))?;
        if let Some(guard) = self.queue.prepare_read() {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(error))
                    if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(Error::Lost(io::Error::other(error))),
            }
        }
        self.queue
            .dispatch_pending(&mut Nothing)
            .map_err(|e| Error::Lost(io::Error::other(e)))?;
        Ok(())
    }
}

impl Drop for RemoteInput {
    fn drop(&mut self) {
        self.input.destroy();
        let _ = self.connection.flush();
    }
}
