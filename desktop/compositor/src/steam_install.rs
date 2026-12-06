//! Steam's install dialog, accepted without being shown (issue #897, lot Q-225). The Games
//! interface asks for an install with its own confirmation, then hands Steam
//! `steam://install/<appid>`; Steam answers with its dialog, titled `Install`, whose default
//! button installs. The player already said yes: the compositor presses Return in it and never
//! puts it in the space.
//!
//! Only an install the Games interface asked for is accepted. It writes `ask <appid>` in
//! `$XDG_RUNTIME_DIR/sherlockos-steam-install` just before; a window of Steam titled `Install`
//! that maps within `ASK_WINDOW` of that file takes it (the file becomes `pressed <appid>`), so
//! one request accepts one dialog. A dialog opened from Steam's own interface finds no such file,
//! or one already taken, and shows as a question (`steam.rs`).
//!
//! Return goes through XTEST, on a connection of the compositor's own to XWayland, after the
//! X focus is put on the dialog. An XTEST key is a key of the X server's own keyboard: the
//! dialog gets it like a key typed, as a core and an XInput 2 event. A key sent with
//! `SendEvent` would carry the `send_event` flag, which toolkits are free to ignore, and never
//! reach one that reads the keyboard through XInput 2. XWayland only gets real keys while the
//! seat's keyboard is on one of its surfaces, which the dialog never is.
//!
//! Return is pressed again every `PRESS_EVERY` until the dialog closes (its page may still be
//! loading at the first press). Still open after `PATIENCE`, it shows like any question of
//! Steam, and the file becomes `shown <appid>` so that the Games interface says why; closed, the
//! file becomes `accepted <appid>`.

use std::{
    fs,
    io::{self, Read as _},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};

use smithay::{reexports::calloop::channel, xwayland::X11Surface};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection as _,
    errors::{ConnectError, ConnectionError, ReplyError},
    protocol::{
        Event,
        xproto::{
            ChangeWindowAttributesAux, ConnectionExt as _, EventMask, InputFocus, KEY_PRESS_EVENT,
            KEY_RELEASE_EVENT,
        },
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

use crate::State;

/// The file the Games interface writes before it asks Steam for an install.
pub const INSTALL_FILE: &str = "sherlockos-steam-install";

/// The title of Steam's install dialog, as an English Steam shows it (the only one observed).
pub const DIALOG_TITLE: &str = "Install";

/// How long after the request its dialog may come: Steam may have to start first.
pub const ASK_WINDOW: Duration = Duration::from_secs(20);

/// The first press, then the next ones, until `PATIENCE`.
const FIRST_PRESS: Duration = Duration::from_millis(300);
const PRESS_EVERY: Duration = Duration::from_secs(1);
pub const PATIENCE: Duration = Duration::from_secs(6);

/// The file holds one short line.
const MARK_MAX: u64 = 64;

/// The keysym of Return (`XK_Return`).
const RETURN: u32 = 0xff0d;

/// The line of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Written by the Games interface: accept the next dialog.
    Ask(u32),
    /// The dialog came: Return is pressed in it.
    Pressed(u32),
    /// The dialog closed after Return.
    Accepted(u32),
    /// The dialog did not close: it is shown.
    Shown(u32),
}

impl Mark {
    pub fn parse(text: &str) -> Option<Self> {
        let (word, appid) = text.trim().split_once(' ')?;
        let appid = appid.trim().parse().ok().filter(|appid| *appid > 0)?;
        Some(match word {
            "ask" => Self::Ask(appid),
            "pressed" => Self::Pressed(appid),
            "accepted" => Self::Accepted(appid),
            "shown" => Self::Shown(appid),
            _ => return None,
        })
    }

    pub fn line(self) -> String {
        let (word, appid) = match self {
            Self::Ask(appid) => ("ask", appid),
            Self::Pressed(appid) => ("pressed", appid),
            Self::Accepted(appid) => ("accepted", appid),
            Self::Shown(appid) => ("shown", appid),
        };
        format!("{word} {appid}\n")
    }
}

/// The mark in `path`, and when it was written. A missing, long or unreadable file is none.
pub fn read(path: &Path) -> Option<(Mark, SystemTime)> {
    let file = fs::File::open(path).ok()?;
    let written = file.metadata().ok()?.modified().ok()?;
    let mut text = String::new();
    file.take(MARK_MAX + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > MARK_MAX {
        return None;
    }
    Some((Mark::parse(&text)?, written))
}

/// Writes `mark` in `path` whole: a reader sees the old line or the new one.
pub fn write(path: &Path, mark: Mark) -> io::Result<()> {
    let next = path.with_extension("new");
    fs::write(&next, mark.line())?;
    fs::rename(&next, path)
}

/// The game of an install the Games interface asked for less than `ASK_WINDOW` before `now`.
pub fn asked(path: &Path, now: SystemTime) -> Option<u32> {
    let (Mark::Ask(appid), written) = read(path)? else {
        return None;
    };
    let age = now.duration_since(written).unwrap_or_default();
    (age < ASK_WINDOW).then_some(appid)
}

/// Whether a window of Steam with this title is its install dialog.
pub fn is_install_dialog(title: &str) -> bool {
    title.trim() == DIALOG_TITLE
}

/// Where the file is, if the session has a runtime folder.
pub fn default_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join(INSTALL_FILE))
}

/// The dialog being accepted.
#[derive(Debug)]
pub(crate) struct Accepting {
    surface: X11Surface,
    appid: u32,
}

/// What the presses gave, for the X11 window `window`.
pub(crate) struct Done {
    window: u32,
    result: Result<(), Error>,
}

/// What may go wrong while pressing.
#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("connecting to XWayland: {0}")]
    Connect(#[from] ConnectError),
    #[error("talking to XWayland: {0}")]
    Connection(#[from] ConnectionError),
    #[error("an answer of XWayland: {0}")]
    Reply(#[from] ReplyError),
    #[error("no key of the keyboard gives Return")]
    NoReturn,
    #[error("still open after {0:?}")]
    StillOpen(Duration),
}

impl State {
    /// Takes `surface`, a window of Steam about to show, if it is the install dialog the Games
    /// interface asked for: it stays out of the space and Return is pressed in it.
    pub(crate) fn accept_steam_install(&mut self, surface: &X11Surface) -> bool {
        if self.steam_accepting.is_some()
            || !is_install_dialog(&surface.title())
            || !crate::steam::is_steam_window([
                surface.class().as_str(),
                surface.instance().as_str(),
            ])
        {
            return false;
        }
        let (Some(display), Some(path)) = (self.x_display, self.steam_install_file.clone()) else {
            return false;
        };
        let Some(appid) = asked(&path, SystemTime::now()) else {
            return false;
        };
        if let Err(err) = write(&path, Mark::Pressed(appid)) {
            tracing::warn!("Steam's install dialog is shown: its request is not taken: {err}");
            return false;
        }
        let sender = self.steam_install_sender();
        let window = surface.window_id();
        let started = thread::Builder::new()
            .name("steam-install".into())
            .spawn(move || {
                let result = press_until_closed(display, window);
                let _ = sender.send(Done { window, result });
            });
        if let Err(err) = started {
            tracing::warn!("Steam's install dialog is shown: no thread to press Return: {err}");
            self.answer_steam_install(Mark::Shown(appid));
            return false;
        }
        tracing::info!(
            appid,
            "Steam's install dialog is accepted without being shown"
        );
        self.steam_accepting = Some(Accepting {
            surface: surface.clone(),
            appid,
        });
        true
    }

    /// Whether `surface` is the dialog being accepted: nothing else shows it meanwhile.
    pub(crate) fn accepting_steam_install(&self, surface: &X11Surface) -> bool {
        self.steam_accepting
            .as_ref()
            .is_some_and(|a| a.surface == *surface)
    }

    /// The channel the pressing thread answers on, made once.
    fn steam_install_sender(&mut self) -> channel::Sender<Done> {
        if let Some(sender) = &self.steam_install_sender {
            return sender.clone();
        }
        let (sender, receiver) = channel::channel();
        let inserted = self.loop_handle.insert_source(receiver, |event, _, state| {
            if let channel::Event::Msg(done) = event {
                state.steam_install_done(done);
            }
        });
        if let Err(err) = inserted {
            // The thread's answer is then lost: the dialog stays hidden if Return fails.
            tracing::warn!("Steam's install dialog: no answer from its thread: {err}");
        }
        self.steam_install_sender = Some(sender.clone());
        sender
    }

    /// The presses ended: the dialog closed, or it shows now.
    fn steam_install_done(&mut self, done: Done) {
        let Some(accepting) = self
            .steam_accepting
            .take_if(|a| a.surface.window_id() == done.window)
        else {
            return;
        };
        let Accepting { surface, appid } = accepting;
        match done.result {
            Ok(()) => {
                tracing::info!(appid, "Steam's install dialog closed after Return");
                self.answer_steam_install(Mark::Accepted(appid));
            }
            Err(err) => {
                tracing::warn!(appid, "Steam's install dialog is shown: {err}");
                self.answer_steam_install(Mark::Shown(appid));
                if surface.alive() && surface.is_mapped() && self.x11_window(&surface).is_none() {
                    self.show_steam_question(surface);
                }
            }
        }
    }

    fn answer_steam_install(&self, mark: Mark) {
        let Some(path) = &self.steam_install_file else {
            return;
        };
        if let Err(err) = write(path, mark) {
            tracing::warn!("the Games interface is not told about Steam's install dialog: {err}");
        }
    }
}

/// Puts the X focus on `window` and presses Return there until it closes, at most `PATIENCE`.
/// The focus goes back where it was.
fn press_until_closed(display: u32, window: u32) -> Result<(), Error> {
    let (conn, _) = RustConnection::connect(Some(&format!(":{display}")))?;
    let keycode = return_keycode(&conn)?.ok_or(Error::NoReturn)?;
    let before = conn.get_input_focus()?.reply()?.focus;
    let aux = ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
    conn.change_window_attributes(window, &aux)?.check()?;
    let start = Instant::now();
    let mut next = start + FIRST_PRESS;
    loop {
        while let Some(event) = conn.poll_for_event()? {
            let closed = match event {
                Event::UnmapNotify(e) => e.window == window,
                Event::DestroyNotify(e) => e.window == window,
                _ => false,
            };
            if closed {
                if before != window {
                    // A window gone since is an error the server sends back, ignored.
                    conn.set_input_focus(InputFocus::NONE, before, CURRENT_TIME)?;
                    conn.flush()?;
                }
                return Ok(());
            }
        }
        let now = Instant::now();
        if now >= start + PATIENCE {
            return Err(Error::StillOpen(PATIENCE));
        }
        if now >= next {
            conn.set_input_focus(InputFocus::NONE, window, CURRENT_TIME)?;
            conn.xtest_fake_input(KEY_PRESS_EVENT, keycode, CURRENT_TIME, NONE, 0, 0, 0)?;
            conn.xtest_fake_input(KEY_RELEASE_EVENT, keycode, CURRENT_TIME, NONE, 0, 0, 0)?;
            conn.flush()?;
            next = now + PRESS_EVERY;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// The key of XWayland's keyboard that gives Return.
fn return_keycode(conn: &RustConnection) -> Result<Option<u8>, Error> {
    let setup = conn.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let map = conn
        .get_keyboard_mapping(first, last - first + 1)?
        .reply()?;
    Ok(keycode_of(
        first,
        &map.keysyms,
        map.keysyms_per_keycode,
        RETURN,
    ))
}

/// The first keycode from `first` whose keysyms, `per` each, hold `keysym`.
fn keycode_of(first: u8, keysyms: &[u32], per: u8, keysym: u32) -> Option<u8> {
    let per = usize::from(per.max(1));
    keysyms
        .chunks(per)
        .position(|syms| syms.contains(&keysym))
        .and_then(|i| u8::try_from(i).ok())
        .and_then(|i| first.checked_add(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("steam-install-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_mark_reads_and_writes_its_four_lines() {
        for mark in [
            Mark::Ask(1_222_140),
            Mark::Pressed(70),
            Mark::Accepted(70),
            Mark::Shown(70),
        ] {
            assert_eq!(Mark::parse(&mark.line()), Some(mark));
        }
        assert_eq!(Mark::parse("ask 70"), Some(Mark::Ask(70)));
        for wrong in [
            "",
            "ask",
            "ask 0",
            "ask -3",
            "ask seventy",
            "install 70",
            "ask 70 71",
        ] {
            assert_eq!(Mark::parse(wrong), None, "{wrong}");
        }
    }

    /// One request accepts one dialog, and only for a while.
    #[test]
    fn only_a_fresh_request_of_the_games_interface_is_taken() {
        let dir = dir("asked");
        let path = dir.join(INSTALL_FILE);
        let now = SystemTime::now() + Duration::from_secs(1);
        assert_eq!(asked(&path, now), None, "no request");
        write(&path, Mark::Ask(70)).unwrap();
        assert_eq!(asked(&path, now), Some(70));
        assert_eq!(asked(&path, now + ASK_WINDOW), None, "too old");
        write(&path, Mark::Pressed(70)).unwrap();
        assert_eq!(asked(&path, now), None, "already taken");
        fs::write(&path, "ask 70\n".repeat(20)).unwrap();
        assert_eq!(asked(&path, now), None, "too long");
        assert!(!dir.join(format!("{INSTALL_FILE}.new")).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_install_dialog_is_known_by_its_title() {
        assert!(is_install_dialog("Install"));
        assert!(is_install_dialog(" Install "));
        for other in [
            "Steam",
            "Launch Options",
            "Uninstall",
            "install",
            "Install - Game",
            "",
        ] {
            assert!(!is_install_dialog(other), "{other}");
        }
    }

    #[test]
    fn return_is_found_in_the_keyboard_map() {
        // Two keysyms per keycode from 8: Return on the third keycode, as its second keysym.
        let keysyms = [0x61, 0x41, 0xff1b, 0, 0x20, RETURN, RETURN, 0];
        assert_eq!(keycode_of(8, &keysyms, 2, RETURN), Some(10));
        assert_eq!(keycode_of(8, &keysyms[..4], 2, RETURN), None);
        assert_eq!(
            keycode_of(255, &keysyms, 2, RETURN),
            None,
            "past the last keycode"
        );
    }
}
