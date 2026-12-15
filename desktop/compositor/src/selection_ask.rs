//! Sherlock's key over text just selected (lot A-49): Super + S, the Copilot key or the
//! assistant key, pressed while the window that has the keyboard holds a selection it made in
//! the last `FRESH`, writes « Explique-moi ce texte : « … » » in Sherlock's panel, for the user
//! to read, change and send, as the other programs' requests (lot A-32). Nothing is sent by
//! itself.
//!
//! The selection is the primary one (what is highlighted, not what was copied), read as text
//! the way a Wayland client would, from a Wayland application or an X11 one; a selection a
//! password manager marks secret is never read. It goes to the launcher's service as an `ask`
//! line, never on a command line. Without a fresh selection, or when the launcher's service
//! does not answer, the key opens the panel as before (`launcher --sherlock`).

use std::{
    io::{self, Read as _},
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

use smithay::{
    reexports::{
        calloop::channel,
        wayland_server::{Resource as _, backend::ClientId},
    },
    wayland::selection::{SelectionTarget, primary_selection::request_primary_client_selection},
};

use crate::{State, focus::KeyboardFocus, handlers::SelectionOrigin};

/// How long a selection stays offered to Sherlock after it was made.
pub const FRESH: Duration = Duration::from_secs(120);

/// Bytes of the selection read at most: the request holds far fewer (`sherlock_ui::ask`).
pub const MAX_SELECTION: usize = 16 << 10;

/// Longest wait for the application to write its selection.
const DEADLINE: Duration = Duration::from_secs(1);

/// Pause between two looks at an empty pipe.
const TICK: Duration = Duration::from_millis(5);

/// The text types read, the first one offered.
const TEXT_TYPES: [&str; 2] = ["text/plain;charset=utf-8", "text/plain"];

/// Who made a selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Wayland(ClientId),
    X11,
}

/// The last primary selection: when, by whom, and the text type it offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Primary {
    pub at: Instant,
    pub owner: Owner,
    pub mime: &'static str,
}

impl Primary {
    /// A new primary selection, if Sherlock may be offered it: text, not secret, made by an
    /// application (not cleared, not the compositor's).
    pub fn of(origin: &SelectionOrigin, mime_types: &[String], at: Instant) -> Option<Self> {
        if crate::handlers::is_secret(mime_types) {
            return None;
        }
        let mime = TEXT_TYPES
            .into_iter()
            .find(|t| mime_types.iter().any(|m| m == t))?;
        let owner = match origin {
            SelectionOrigin::Wayland(Some(client)) => Owner::Wayland(client.clone()),
            SelectionOrigin::X11 => Owner::X11,
            SelectionOrigin::Wayland(None) | SelectionOrigin::Compositor => return None,
        };
        Some(Self { at, owner, mime })
    }

    /// Offered to Sherlock at `now` while `focused` has the keyboard: made there, and fresh.
    pub fn offered(&self, focused: Option<&Owner>, now: Instant) -> bool {
        focused == Some(&self.owner) && now.saturating_duration_since(self.at) < FRESH
    }
}

/// The last primary selection, and where the reading thread answers.
#[derive(Default)]
pub struct SelectionAsk {
    primary: Option<Primary>,
    back: Option<channel::Sender<bool>>,
}

/// Everything `pipe` gives before its end or the deadline, `MAX_SELECTION` bytes at most (the
/// rest is not read), as text. `None` when nothing came in time.
fn read_bounded(pipe: io::PipeReader) -> Option<String> {
    let pipe = OwnedFd::from(pipe);
    smithay::reexports::rustix::fs::fcntl_setfl(
        &pipe,
        smithay::reexports::rustix::fs::OFlags::NONBLOCK,
    )
    .ok()?;
    let mut file = std::fs::File::from(pipe);
    let deadline = Instant::now() + DEADLINE;
    let mut bytes = Vec::new();
    let mut piece = [0u8; 4096];
    loop {
        match file.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => {
                bytes.extend_from_slice(&piece[..n]);
                if bytes.len() >= MAX_SELECTION {
                    bytes.truncate(MAX_SELECTION);
                    break;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    if bytes.is_empty() {
                        return None;
                    }
                    break;
                }
                std::thread::sleep(TICK);
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

impl State {
    /// A new selection: the primary one is kept for Sherlock's key.
    pub(crate) fn selection_ask_saw(
        &mut self,
        target: SelectionTarget,
        origin: &SelectionOrigin,
        mime_types: &[String],
    ) {
        if target == SelectionTarget::Primary {
            self.selection_ask.primary = Primary::of(origin, mime_types, Instant::now());
        }
    }

    /// What has the keyboard, as a selection's owner.
    fn focused_owner(&self) -> Option<Owner> {
        match self.seat.get_keyboard()?.current_focus()? {
            KeyboardFocus::Wayland(surface) => surface.client().map(|c| Owner::Wayland(c.id())),
            KeyboardFocus::X11(_) => Some(Owner::X11),
        }
    }

    /// Sherlock's key: the fresh selection of the window that has the keyboard is read, then
    /// written in his panel; `false` when there is none, and the key does what it did before.
    pub(crate) fn ask_about_selection(&mut self) -> bool {
        if self.is_locked() {
            return false;
        }
        let focused = self.focused_owner();
        let Some(primary) = self
            .selection_ask
            .primary
            .clone()
            .filter(|p| p.offered(focused.as_ref(), Instant::now()))
        else {
            return false;
        };
        let Some(back) = self.selection_ask_sender() else {
            return false;
        };
        let (reader, writer) = match io::pipe() {
            Ok(pipe) => pipe,
            Err(err) => {
                tracing::warn!("selection for Sherlock: no pipe: {err}");
                return false;
            }
        };
        let fd = OwnedFd::from(writer);
        match (&primary.owner, self.x_display) {
            (Owner::X11, Some(display)) => {
                crate::x11_paste::read_primary(display, primary.mime, fd);
            }
            (Owner::X11, None) => return false,
            (Owner::Wayland(_), _) => {
                if let Err(err) =
                    request_primary_client_selection(&self.seat, primary.mime.into(), fd)
                {
                    tracing::debug!("selection for Sherlock: gone: {err}");
                    return false;
                }
            }
        }
        let spawned = std::thread::Builder::new()
            .name("selection-ask".into())
            .spawn(move || {
                let request = read_bounded(reader)
                    .as_deref()
                    .and_then(sherlock_ui::ask::selection);
                let sent = request.is_some_and(|request| {
                    let socket = sherlock_ui::ask::session_socket();
                    socket.is_some_and(|socket| sherlock_ui::ask::send(&socket, &request).is_ok())
                });
                // The loop may have ended: nothing to do then.
                let _ = back.send(sent);
            });
        match spawned {
            Ok(_) => true,
            Err(err) => {
                tracing::warn!("selection for Sherlock: no thread: {err}");
                false
            }
        }
    }

    /// The sender of the reading thread, its receiver put in the loop the first time: a
    /// selection not handed over opens the panel as the key does without one.
    fn selection_ask_sender(&mut self) -> Option<channel::Sender<bool>> {
        if let Some(sender) = &self.selection_ask.back {
            return Some(sender.clone());
        }
        let (sender, receiver) = channel::channel();
        let inserted = self.loop_handle.insert_source(receiver, |event, _, state| {
            if let channel::Event::Msg(false) = event {
                state.start_sherlock_panel();
            }
        });
        if let Err(err) = inserted {
            tracing::warn!("selection for Sherlock: {}", err.error);
            return None;
        }
        self.selection_ask.back = Some(sender.clone());
        Some(sender)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(list: &[&str]) -> Vec<String> {
        list.iter().map(|t| (*t).to_owned()).collect()
    }

    #[test]
    fn only_a_fresh_text_selection_of_the_focused_application_is_offered() {
        let now = Instant::now();
        let text = types(&["text/plain;charset=utf-8", "text/html"]);
        let x11 = Primary::of(&SelectionOrigin::X11, &text, now).expect("offered");
        assert_eq!(x11.mime, "text/plain;charset=utf-8");
        assert!(x11.offered(Some(&Owner::X11), now + Duration::from_secs(5)));
        // Too old, or another window has the keyboard, or none.
        assert!(!x11.offered(Some(&Owner::X11), now + FRESH));
        assert!(!x11.offered(None, now));
        // Not text, secret, cleared, or the compositor's own (a screenshot).
        assert!(Primary::of(&SelectionOrigin::X11, &types(&["image/png"]), now).is_none());
        let secret = types(&["text/plain", crate::handlers::SECRET_HINT]);
        assert!(Primary::of(&SelectionOrigin::X11, &secret, now).is_none());
        assert!(Primary::of(&SelectionOrigin::Wayland(None), &text, now).is_none());
        assert!(Primary::of(&SelectionOrigin::Compositor, &text, now).is_none());
        let plain = Primary::of(&SelectionOrigin::X11, &types(&["text/plain"]), now);
        assert_eq!(plain.map(|p| p.mime), Some("text/plain"));
    }

    #[test]
    fn the_selection_is_read_whole_or_bounded() {
        use std::io::Write as _;
        let (reader, mut writer) = io::pipe().expect("pipe");
        writer
            .write_all("Le noyau a paniqué".as_bytes())
            .expect("written");
        drop(writer);
        assert_eq!(read_bounded(reader).as_deref(), Some("Le noyau a paniqué"));
        let (reader, mut writer) = io::pipe().expect("pipe");
        let long = "a".repeat(MAX_SELECTION + 10);
        let writing = std::thread::spawn(move || {
            let _ = writer.write_all(long.as_bytes());
        });
        assert_eq!(read_bounded(reader).map(|t| t.len()), Some(MAX_SELECTION));
        let _ = writing.join();
        // A writer that never writes: nothing, after the deadline.
        let (reader, writer) = io::pipe().expect("pipe");
        assert_eq!(read_bounded(reader), None);
        drop(writer);
    }
}
