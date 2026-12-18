//! The text copied, for a service of the session (version 2 of `sherlock_clipboard_history_v1`,
//! lot AN-07b): `sherlockos-android` follows what is copied on the desktop and gives what is
//! copied on a paired phone (ADR 0079). The compositor offers the protocol on its shell socket
//! only.
//!
//! Both ways the text travels in a file in memory: a Wayland message holds 4 KiB at most, a copy
//! up to [`MAX_TEXT`]. The compositor never gives a secret, nothing while the session is locked,
//! nor the text this connection gave itself.

use std::fmt;
use std::io::{self, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::time::Duration;

use wayland_client::globals::{BindError, GlobalError, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{ConnectError, Connection, Dispatch, DispatchError, EventQueue, QueueHandle};

use crate::clipboard::client::sherlock_clipboard_history_v1::{
    self as history, SherlockClipboardHistoryV1,
};

/// The longest text the compositor gives or takes, in bytes: the history's.
pub const MAX_TEXT: usize = 1 << 20;

/// The version of the protocol that follows the text.
pub const VERSION: u32 = 2;

/// A text copied on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    /// When it was copied, in seconds since the Unix epoch.
    pub time: u64,
}

/// What can go wrong.
#[derive(Debug)]
pub enum Error {
    /// No shell socket in the environment, or nobody listens there.
    NoShell,
    Connect(ConnectError),
    Globals(GlobalError),
    /// The compositor does not offer version 2.
    Unsupported(BindError),
    /// The compositor went away.
    Dispatch(DispatchError),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoShell => write!(f, "no shell socket in the session"),
            Error::Connect(error) => write!(f, "cannot open the connection: {error}"),
            Error::Globals(error) => write!(f, "cannot list the compositor's globals: {error}"),
            Error::Unsupported(error) => {
                write!(f, "the compositor does not follow the text copied: {error}")
            }
            Error::Dispatch(error) => write!(f, "lost the compositor: {error}"),
            Error::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Error::Io(error)
    }
}

/// The texts received and not yet taken.
#[derive(Default)]
struct Copies(Vec<Copied>);

impl Dispatch<WlRegistry, GlobalListContents> for Copies {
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

impl Dispatch<SherlockClipboardHistoryV1, ()> for Copies {
    fn event(
        copies: &mut Self,
        _: &SherlockClipboardHistoryV1,
        event: history::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // The items of the history are the panel's: only the text is read here.
        if let history::Event::Text { fd, size, time } = event
            && let Some(text) = read_text(fd, size)
        {
            copies.0.push(Copied {
                text,
                time: u64::from(time),
            });
        }
    }
}

/// The `size` bytes of UTF-8 at the start of `fd`, bounded.
fn read_text(fd: OwnedFd, size: u32) -> Option<String> {
    let size = usize::try_from(size)
        .ok()
        .filter(|s| *s > 0 && *s <= MAX_TEXT)?;
    let mut bytes = vec![0; size];
    std::os::unix::fs::FileExt::read_exact_at(&std::fs::File::from(fd), &mut bytes, 0).ok()?;
    String::from_utf8(bytes).ok()
}

/// A connection that follows the text copied, and gives one.
pub struct ClipboardText {
    connection: Connection,
    queue: EventQueue<Copies>,
    history: SherlockClipboardHistoryV1,
    copies: Copies,
}

impl ClipboardText {
    /// Connects to the shell socket of the session (`WAYLAND_DISPLAY`, `XDG_RUNTIME_DIR`).
    pub fn connect() -> Result<Self, Error> {
        let path = crate::socket_from_env().ok_or(Error::NoShell)?;
        let stream = std::os::unix::net::UnixStream::connect(&path).map_err(|_| Error::NoShell)?;
        let connection = Connection::from_socket(stream).map_err(Error::Connect)?;
        Self::with_connection(connection)
    }

    /// Follows the text copied on `connection`, which must be the shell socket's. The
    /// clipboard's text, if it is one, comes first.
    pub fn with_connection(connection: Connection) -> Result<Self, Error> {
        let (globals, queue) =
            registry_queue_init::<Copies>(&connection).map_err(Error::Globals)?;
        let history: SherlockClipboardHistoryV1 = globals
            .bind(&queue.handle(), VERSION..=VERSION, ())
            .map_err(Error::Unsupported)?;
        history.follow_text();
        connection
            .flush()
            .map_err(|e| Error::Io(io::Error::other(e)))?;
        Ok(Self {
            connection,
            queue,
            history,
            copies: Copies::default(),
        })
    }

    /// Makes `text` the clipboard, kept in the history as a copy from `app`. Above
    /// [`MAX_TEXT`] or empty, nothing is sent.
    pub fn set(&mut self, text: &str, app: &str) -> Result<(), Error> {
        let Ok(size) = u32::try_from(text.len()) else {
            return Ok(());
        };
        if text.is_empty() || text.len() > MAX_TEXT {
            return Ok(());
        }
        let mut file = std::fs::File::from(
            rustix::fs::memfd_create("clipboard-text", rustix::fs::MemfdFlags::CLOEXEC)
                .map_err(io::Error::from)?,
        );
        file.write_all(text.as_bytes())?;
        self.history.set_text(file.as_fd(), size, app.to_owned());
        self.connection
            .flush()
            .map_err(|e| Error::Io(io::Error::other(e)))?;
        Ok(())
    }

    /// Waits at most `timeout` for the compositor, and returns the texts copied since the last
    /// call, oldest first.
    pub fn wait(&mut self, timeout: Duration) -> Result<Vec<Copied>, Error> {
        self.connection
            .flush()
            .map_err(|e| Error::Io(io::Error::other(e)))?;
        self.queue
            .dispatch_pending(&mut self.copies)
            .map_err(Error::Dispatch)?;
        if self.copies.0.is_empty()
            && let Some(guard) = self.queue.prepare_read()
        {
            let ready = {
                let fd = guard.connection_fd();
                let mut fds = [rustix::event::PollFd::new(
                    &fd,
                    rustix::event::PollFlags::IN,
                )];
                let timeout = rustix::event::Timespec::try_from(timeout).ok();
                match rustix::event::poll(&mut fds, timeout.as_ref()) {
                    Ok(n) => n > 0,
                    Err(rustix::io::Errno::INTR) => false,
                    Err(error) => return Err(Error::Io(error.into())),
                }
            };
            if ready {
                guard.read().map_err(|e| Error::Io(io::Error::other(e)))?;
            }
        }
        self.queue
            .dispatch_pending(&mut self.copies)
            .map_err(Error::Dispatch)?;
        Ok(std::mem::take(&mut self.copies.0))
    }
}

impl Drop for ClipboardText {
    fn drop(&mut self) {
        self.history.destroy();
        let _ = self.connection.flush();
    }
}
