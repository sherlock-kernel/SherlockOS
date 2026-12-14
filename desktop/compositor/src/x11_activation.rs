//! `_NET_ACTIVE_WINDOW` from X11 applications (lot Q-52). smithay 0.7's window manager does
//! not read this client message: Discord, Steam or AnyDesk under XWayland asked for their
//! window in vain. The compositor hears it itself, as an X11 client of XWayland that watches
//! the root window's substructure (an application sends the message there with that mask),
//! read in the loop without blocking. `activation` decides.
//!
//! The same connection keeps `WM_STATE` true to what the user sees (issue #916): smithay 0.7
//! writes it only at map, so a window minimized by the compositor stayed `NormalState` and Wine
//! never learnt it was iconic, nor restored (ICCCM 4.1.3.1, 4.1.4). Nor did smithay write
//! `WithdrawnState` when an application unmaps its window (lot Q-277): Wine waits for it before
//! mapping the window again, and its window stayed gone for good. It also hands
//! `WM_TAKE_FOCUS` with a real server time to the X11 window that gets the keyboard: smithay
//! sends `CurrentTime`, and Wine's globally active windows (`input` false in `WM_HINTS`) set
//! their focus from that message. The time comes from a property touched on a window of this
//! connection, whose `PropertyNotify` carries it.

use std::{io, os::fd::OwnedFd, rc::Rc};

use smithay::reexports::{
    calloop::{Interest, Mode, PostAction, generic::Generic},
    rustix,
};
use x11rb::{
    connection::Connection as _,
    errors::{ConnectError, ConnectionError, ReplyError, ReplyOrIdError},
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _,
            CreateWindowAux, EventMask, PropMode, Property, Window as XWindow, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use smithay::xwayland::X11Surface;

use crate::State;

/// Requests read in one turn of the loop at most: a client that floods the root window cannot
/// hold the loop.
const PER_TURN: usize = 64;

/// ICCCM 4.1.3.1: the states of `WM_STATE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WmState {
    /// Unmapped by its application: neither shown nor iconic.
    Withdrawn,
    Normal,
    Iconic,
}

impl WmState {
    /// The property's value: the state, then the icon window (none).
    pub(crate) fn property(self) -> [u32; 2] {
        let state = match self {
            Self::Withdrawn => 0,
            Self::Normal => 1,
            Self::Iconic => 3,
        };
        [state, x11rb::NONE]
    }
}

/// The connection that hears the requests, writes `WM_STATE` and hands `WM_TAKE_FOCUS`.
pub(crate) struct Listener {
    conn: RustConnection,
    active_window: Atom,
    wm_state: Atom,
    wm_protocols: Atom,
    wm_take_focus: Atom,
    /// A window of this connection, never mapped: a property touched on it gives the time.
    clock: XWindow,
}

/// What came on the connection.
enum Heard {
    /// `_NET_ACTIVE_WINDOW`: window and source.
    Activate(u32, u32),
    /// The server's time, asked for a `WM_TAKE_FOCUS`.
    Time(u32),
}

/// What may go wrong while connecting.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("connecting to XWayland: {0}")]
    Connect(#[from] ConnectError),
    #[error("talking to XWayland: {0}")]
    Connection(#[from] ConnectionError),
    #[error("an answer of XWayland: {0}")]
    Reply(#[from] ReplyError),
    #[error("a window of our own on XWayland: {0}")]
    Id(#[from] ReplyOrIdError),
    #[error("the connection's socket: {0}")]
    Io(#[from] io::Error),
}

impl Listener {
    fn connect(display: u32) -> Result<Self, Error> {
        let (conn, screen) = RustConnection::connect(Some(&format!(":{display}")))?;
        let root = conn.setup().roots[screen].root;
        let atom = |name: &[u8]| -> Result<Atom, Error> {
            Ok(conn.intern_atom(false, name)?.reply()?.atom)
        };
        let active_window = atom(b"_NET_ACTIVE_WINDOW")?;
        let wm_state = atom(b"WM_STATE")?;
        let wm_protocols = atom(b"WM_PROTOCOLS")?;
        let wm_take_focus = atom(b"WM_TAKE_FOCUS")?;
        let aux = ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY);
        conn.change_window_attributes(root, &aux)?.check()?;
        let clock = conn.generate_id()?;
        let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        conn.create_window(
            0,
            clock,
            root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &aux,
        )?
        .check()?;
        Ok(Self {
            conn,
            active_window,
            wm_state,
            wm_protocols,
            wm_take_focus,
            clock,
        })
    }

    /// Writes `WM_STATE` of `window`. A window already destroyed makes an error that comes
    /// back as an event, which `requests` skips.
    fn set_wm_state(&self, window: XWindow, state: WmState) -> Result<(), ConnectionError> {
        self.conn.change_property32(
            PropMode::REPLACE,
            window,
            self.wm_state,
            self.wm_state,
            &state.property(),
        )?;
        self.conn.flush()
    }

    /// Asks the server's time: it comes back as a `PropertyNotify` on `clock`, after everything
    /// this connection sent before.
    fn ask_time(&self) -> Result<(), ConnectionError> {
        self.conn.change_property8(
            PropMode::APPEND,
            self.clock,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            &[],
        )?;
        self.conn.flush()
    }

    /// Hands `WM_TAKE_FOCUS` at `time` to `window`, if it takes part in that protocol.
    fn take_focus(&self, window: XWindow, time: u32) -> Result<(), Error> {
        let protocols = self
            .conn
            .get_property(false, window, self.wm_protocols, AtomEnum::ATOM, 0, 32)?
            .reply()?;
        let takes = protocols
            .value32()
            .is_some_and(|mut atoms| atoms.any(|atom| atom == self.wm_take_focus));
        if !takes {
            return Ok(());
        }
        let event = ClientMessageEvent::new(
            32,
            window,
            self.wm_protocols,
            [self.wm_take_focus, time, 0, 0, 0],
        );
        self.conn
            .send_event(false, window, EventMask::NO_EVENT, event)?;
        self.conn.flush()?;
        Ok(())
    }

    fn fd(&self) -> io::Result<OwnedFd> {
        Ok(rustix::io::dup(self.conn.stream())?)
    }

    /// What came: the requests, window and source of each, and the times asked. `Err` once the
    /// connection is lost.
    fn requests(&self) -> Result<Vec<Heard>, ConnectionError> {
        let mut requests = Vec::new();
        for _ in 0..PER_TURN {
            match self.conn.poll_for_event()? {
                Some(Event::ClientMessage(message)) if message.type_ == self.active_window => {
                    let source = message.data.as_data32()[0];
                    requests.push(Heard::Activate(message.window, source));
                }
                Some(Event::PropertyNotify(notify))
                    if notify.window == self.clock && notify.state == Property::NEW_VALUE =>
                {
                    requests.push(Heard::Time(notify.time));
                }
                Some(_) => {}
                None => break,
            }
        }
        Ok(requests)
    }
}

impl State {
    /// Hears `_NET_ACTIVE_WINDOW` on XWayland's display `display`, for as long as it answers.
    pub(crate) fn listen_x11_activation(&mut self, display: u32) {
        let listener = match Listener::connect(display) {
            Ok(listener) => listener,
            Err(err) => {
                tracing::warn!("X11 applications cannot activate their windows: {err}");
                return;
            }
        };
        let fd = match listener.fd() {
            Ok(fd) => fd,
            Err(err) => {
                tracing::warn!("X11 applications cannot activate their windows: {err}");
                return;
            }
        };
        let listener = Rc::new(listener);
        self.activation.x11 = Some(listener.clone());
        let source = Generic::new(fd, Interest::READ, Mode::Level);
        let inserted =
            self.loop_handle
                .insert_source(source, move |_, _, state| match listener.requests() {
                    Ok(requests) => {
                        for heard in requests {
                            match heard {
                                Heard::Activate(window, source) => {
                                    if let Some(surface) = state.x11_surface_by_id(window) {
                                        state.x11_activation(&surface, source);
                                    }
                                }
                                Heard::Time(time) => state.x11_take_focus(&listener, time),
                            }
                        }
                        Ok(PostAction::Continue)
                    }
                    Err(err) => {
                        tracing::debug!("XWayland gone for the activation requests: {err}");
                        Ok(PostAction::Remove)
                    }
                });
        if let Err(err) = inserted {
            tracing::warn!("X11 applications cannot activate their windows: {err}");
        }
    }
}

impl State {
    /// Keeps `WM_STATE` of `surface` true to what is shown: iconic while minimized, normal once
    /// back (ICCCM 4.1.4; issue #916).
    pub(crate) fn x11_wm_state(&self, surface: &X11Surface, iconic: bool) {
        let state = if iconic {
            WmState::Iconic
        } else {
            WmState::Normal
        };
        self.write_wm_state(surface, state);
    }

    /// The application unmapped its managed window: `WithdrawnState`, as ICCCM 4.1.4 asks of the
    /// window manager (lot Q-277). Wine waits for it before it maps the window again, to change
    /// its style or size or to bring it back from the tray. smithay 0.7 does not write it: its
    /// `X11Surface::set_mapped(false)` writes `IconicState`, and only while the window has its
    /// frame, which smithay has destroyed before `XwmHandler::unmapped_window` is called.
    pub(crate) fn x11_withdrawn(&self, surface: &X11Surface) {
        if surface.is_override_redirect() {
            return;
        }
        self.write_wm_state(surface, WmState::Withdrawn);
    }

    fn write_wm_state(&self, surface: &X11Surface, state: WmState) {
        let Some(listener) = &self.activation.x11 else {
            tracing::debug!(
                ?state,
                "WM_STATE of the X11 window not written: no connection"
            );
            return;
        };
        if let Err(err) = listener.set_wm_state(surface.window_id(), state) {
            tracing::warn!("WM_STATE of the X11 window not written: {err}");
        }
    }

    /// An X11 window got the keyboard: `WM_TAKE_FOCUS` follows, with the server's time.
    pub(crate) fn x11_focused(&self) {
        if let Some(listener) = &self.activation.x11
            && let Err(err) = listener.ask_time()
        {
            tracing::warn!("no time asked for WM_TAKE_FOCUS: {err}");
        }
    }

    /// The time came: the X11 window that has the keyboard now, if any, takes the focus at it.
    fn x11_take_focus(&self, listener: &Listener, time: u32) {
        let focus = self.seat.get_keyboard().and_then(|k| k.current_focus());
        let Some(crate::focus::KeyboardFocus::X11(surface)) = focus else {
            return;
        };
        if let Err(err) = listener.take_focus(surface.window_id(), time) {
            tracing::debug!("WM_TAKE_FOCUS not handed: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WmState;

    /// ICCCM 4.1.3.1: WithdrawnState 0, NormalState 1, IconicState 3, then the icon window.
    #[test]
    fn wm_state_values_are_those_of_the_icccm() {
        assert_eq!(WmState::Withdrawn.property(), [0, 0]);
        assert_eq!(WmState::Normal.property(), [1, 0]);
        assert_eq!(WmState::Iconic.property(), [3, 0]);
    }
}
