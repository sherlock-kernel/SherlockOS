//! Steam's install dialog and a paused download's « Resume », answered without showing Steam
//! (issues #897 and #913, lots Q-225 and Q-228). The Games interface asks with its own
//! confirmation, then hands Steam an address; the compositor presses Steam's button for the
//! player, who already said yes, and keeps Steam out of the space.
//!
//! The Games interface writes one line in `$XDG_RUNTIME_DIR/sherlockos-steam-install` just
//! before it hands Steam the address:
//!
//! - `ask <appid>` before `steam://install/<appid>`: Steam's install dialog, titled `Install`, is
//!   accepted. Steam opens it as a window of its own when its library window does not exist,
//!   and inside its library window (hidden in the game mode) when it does.
//! - `resume <appid>` before `steam://nav/games/details/<appid>`: the main button of the game's
//!   page in the library window (« Resume ») is pressed, then a dialog it may open.
//!
//! A request less than `ASK_WINDOW` old is taken once (`pressed <appid>`). A thread of the
//! compositor, on a connection of its own to XWayland, looks at what Steam's windows draw
//! (`steam_click.rs`), and once the button stands still, moves the X server's pointer onto it
//! through XTEST and clicks: Steam takes no Return in that dialog (measured on its real client).
//! A dialog is accepted once it is gone; a page's button once pressed. The file then says
//! `accepted <appid>`, and the Games interface checks Steam's manifest for the download.
//!
//! When the button is not found within `SEARCH`, or the dialog stays after `CLICKS` clicks, the
//! window that holds it shows in front, with the keyboard (`shown <appid>`): the install dialog
//! as one of Steam's questions, the library window as if the player had opened Steam (the
//! file `sherlockos-steam-shown` is created, and B in the Games interface removes it). Without any
//! window of Steam, the file says `missed <appid>`. A window titled `Install` that maps while no
//! request waits is one of Steam's questions and shows (`steam.rs`).

use std::{
    fs,
    io::{self, Read as _},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};

use smithay::{reexports::calloop::channel, utils::IsAlive as _, xwayland::X11Surface};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection as _,
    errors::{ConnectError, ConnectionError, ReplyError},
    protocol::xproto::{
        AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, ImageFormat,
        MOTION_NOTIFY_EVENT, MapState, WindowClass,
    },
    protocol::xtest::ConnectionExt as _,
    rust_connection::RustConnection,
};

use crate::State;
use crate::steam_click::{self, Button, Image, Wanted};

/// The file the Games interface writes before it asks Steam for an install or a resume.
pub const INSTALL_FILE: &str = "sherlockos-steam-install";

/// The title of Steam's install dialog when it is a window of its own (an English Steam).
pub const DIALOG_TITLE: &str = "Install";

/// How old a request may be when it is taken.
pub const ASK_WINDOW: Duration = Duration::from_secs(20);

/// How long the thread looks for the button once the request is taken: Steam may have to
/// start first.
pub const SEARCH: Duration = Duration::from_secs(40);

/// How often Steam's windows are looked at.
const ROUND: Duration = Duration::from_millis(300);

/// How often the request's file and the file of Steam shown are read.
const TICK: Duration = Duration::from_millis(250);

/// How long a dialog may take to go after a click, and how many clicks it gets.
const CLOSE_WAIT: Duration = Duration::from_secs(3);
const CLICKS: u32 = 3;

/// How long a page's button that was already there when the request came is waited on to
/// change (Steam on its way to the game's page) before it is taken as the game's.
const PAGE_WAIT: Duration = Duration::from_secs(3);

/// Steam's windows smaller than this hold no dialog.
const MIN_WINDOW: (u16, u16) = (300, 200);

/// The file holds one short line.
const MARK_MAX: u64 = 64;

/// The line of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Written by the Games interface: accept the next install dialog.
    Ask(u32),
    /// Written by the Games interface: press « Resume » on the game's page.
    Resume(u32),
    /// The request is taken: its button is looked for.
    Pressed(u32),
    /// The dialog went after the click, or the page's button was pressed.
    Accepted(u32),
    /// The window holding Steam's dialog or page is shown to the player.
    Shown(u32),
    /// No window of Steam came.
    Missed(u32),
}

impl Mark {
    pub fn parse(text: &str) -> Option<Self> {
        let (word, appid) = text.trim().split_once(' ')?;
        let appid = appid.trim().parse().ok().filter(|appid| *appid > 0)?;
        Some(match word {
            "ask" => Self::Ask(appid),
            "resume" => Self::Resume(appid),
            "pressed" => Self::Pressed(appid),
            "accepted" => Self::Accepted(appid),
            "shown" => Self::Shown(appid),
            "missed" => Self::Missed(appid),
            _ => return None,
        })
    }

    pub fn line(self) -> String {
        let (word, appid) = match self {
            Self::Ask(appid) => ("ask", appid),
            Self::Resume(appid) => ("resume", appid),
            Self::Pressed(appid) => ("pressed", appid),
            Self::Accepted(appid) => ("accepted", appid),
            Self::Shown(appid) => ("shown", appid),
            Self::Missed(appid) => ("missed", appid),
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

/// The request of the Games interface less than `ASK_WINDOW` old at `now`: the game and what
/// to press.
pub fn asked(path: &Path, now: SystemTime) -> Option<(u32, Wanted)> {
    let (mark, written) = read(path)?;
    let request = match mark {
        Mark::Ask(appid) => (appid, Wanted::Dialog),
        Mark::Resume(appid) => (appid, Wanted::Page),
        _ => return None,
    };
    let age = now.duration_since(written).unwrap_or_default();
    (age < ASK_WINDOW).then_some(request)
}

/// Whether a window of Steam with this title is its install dialog, as a window of its own.
pub fn is_install_dialog(title: &str) -> bool {
    title.trim() == DIALOG_TITLE
}

/// Where the file is, if the session has a runtime folder.
pub fn default_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join(INSTALL_FILE))
}

/// The request being answered.
#[derive(Debug)]
pub(crate) struct Accepting {
    appid: u32,
    wanted: Wanted,
}

/// What the thread gave.
pub(crate) struct Done {
    appid: u32,
    result: Result<(), Error>,
}

/// What the thread tells the compositor.
pub(crate) enum Said {
    /// Another window is over Steam's button: this one goes on top of the X server's stack.
    /// Steam maps or activates its hidden library after its dialog (seen on the reference
    /// laptop): the click would land on the library.
    Raise(u32),
    Done(Done),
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
    /// Not found in time, or still there after the clicks: the window to show, if any.
    #[error("Steam's button was not pressed in time")]
    NotDone(Option<u32>),
}

impl State {
    /// Starts the watch of the request's file and of the file of Steam shown, once XWayland is
    /// ready.
    pub(crate) fn watch_steam_requests(&mut self) {
        let timer = smithay::reexports::calloop::timer::Timer::from_duration(TICK);
        let inserted = self.loop_handle.insert_source(timer, |_, _, state| {
            state.steam_tick();
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(TICK)
        });
        if let Err(err) = inserted {
            tracing::warn!("Steam's requests are not watched: {}", err.error);
        }
    }

    fn steam_tick(&mut self) {
        // Unmapped and destroyed windows leave the list by their events (xwayland.rs). Not by
        // `is_mapped()`: in smithay it says XWayland has associated the window's `wl_surface`,
        // which comes a moment after the map request, and a tick in that moment lost the library
        // Steam hid at its map: « Ouvrir dans Steam » then showed nothing (issue #971).
        self.steam_hidden.retain(|s| s.alive());
        self.steam_shown_changed();
        if self.steam_accepting.is_some() {
            return;
        }
        let Some(path) = self.steam_install_file.clone() else {
            return;
        };
        if let Some((appid, wanted)) = asked(&path, SystemTime::now()) {
            self.start_steam_request(appid, wanted);
        }
    }

    /// Whether `surface` is a window kept out of the space while a request is answered.
    pub(crate) fn steam_answering(&self, surface: &X11Surface) -> bool {
        self.steam_accepting.is_some() && self.steam_hidden.contains(surface)
    }

    /// Remembers a window of Steam kept out of the space.
    pub(crate) fn steam_hide(&mut self, surface: &X11Surface) {
        if !self.steam_hidden.contains(surface) {
            self.steam_hidden.push(surface.clone());
        }
    }

    /// Takes `surface`, a window of Steam about to show, if it is the install dialog of a
    /// request of the Games interface: it stays out of the space and its button is pressed.
    pub(crate) fn accept_steam_install(&mut self, surface: &X11Surface) -> bool {
        if !is_install_dialog(&surface.title())
            || !crate::steam::is_steam_window([
                surface.class().as_str(),
                surface.instance().as_str(),
            ])
        {
            return false;
        }
        let answering = match &self.steam_accepting {
            Some(accepting) => accepting.wanted == Wanted::Dialog,
            None => {
                let asked = self
                    .steam_install_file
                    .as_deref()
                    .and_then(|path| asked(path, SystemTime::now()));
                match asked {
                    Some((appid, Wanted::Dialog)) => {
                        self.start_steam_request(appid, Wanted::Dialog)
                    }
                    _ => false,
                }
            }
        };
        if answering {
            tracing::info!("Steam's install dialog is answered without being shown");
            self.steam_hide(surface);
            if let Some(xwm) = self.xwm.as_mut() {
                let _ = xwm.raise_window(surface);
            }
        }
        answering
    }

    /// Takes the request for `appid` and starts the thread that presses its button.
    fn start_steam_request(&mut self, appid: u32, wanted: Wanted) -> bool {
        let (Some(display), Some(path)) = (self.x_display, self.steam_install_file.clone()) else {
            return false;
        };
        if let Err(err) = write(&path, Mark::Pressed(appid)) {
            tracing::warn!("Steam's request is not taken: {err}");
            return false;
        }
        // On top of the X server's stack: the click lands on them, not on a window above.
        if let Some(xwm) = self.xwm.as_mut() {
            for surface in &self.steam_hidden {
                let _ = xwm.raise_window(surface);
            }
        }
        let sender = self.steam_install_sender();
        let started = thread::Builder::new()
            .name("steam-install".into())
            .spawn(move || {
                let raise = |window| {
                    let _ = sender.send(Said::Raise(window));
                };
                let result = press(display, wanted, Instant::now() + SEARCH, raise);
                let _ = sender.send(Said::Done(Done { appid, result }));
            });
        if let Err(err) = started {
            tracing::warn!("Steam's request: no thread to press its button: {err}");
            self.answer_steam_install(Mark::Missed(appid));
            return false;
        }
        tracing::info!(appid, ?wanted, "Steam's button is looked for");
        self.steam_accepting = Some(Accepting { appid, wanted });
        true
    }

    /// The channel the pressing thread answers on, made once.
    fn steam_install_sender(&mut self) -> channel::Sender<Said> {
        if let Some(sender) = &self.steam_install_sender {
            return sender.clone();
        }
        let (sender, receiver) = channel::channel();
        let inserted = self
            .loop_handle
            .insert_source(receiver, |event, _, state| match event {
                channel::Event::Msg(Said::Done(done)) => state.steam_install_done(done),
                channel::Event::Msg(Said::Raise(window)) => state.raise_steam_window(window),
                channel::Event::Closed => {}
            });
        if let Err(err) = inserted {
            // The thread's answer is then lost: Steam's window stays hidden if the click fails.
            tracing::warn!("Steam's request: no answer from its thread: {err}");
        }
        self.steam_install_sender = Some(sender.clone());
        sender
    }

    /// Puts the hidden window of Steam `window` on top of the X server's stack.
    fn raise_steam_window(&mut self, window: u32) {
        let Some(surface) = self
            .steam_hidden
            .iter()
            .find(|s| s.window_id() == window)
            .cloned()
        else {
            return;
        };
        if let Some(xwm) = self.xwm.as_mut() {
            tracing::debug!(window, "Steam's window raised for its button");
            let _ = xwm.raise_window(&surface);
        }
    }

    /// The thread ended: the button was pressed, or Steam's window shows now.
    fn steam_install_done(&mut self, done: Done) {
        let Some(Accepting { appid, .. }) = self.steam_accepting.take_if(|a| a.appid == done.appid)
        else {
            return;
        };
        match done.result {
            Ok(()) => {
                tracing::info!(appid, "Steam's button pressed");
                self.answer_steam_install(Mark::Accepted(appid));
            }
            Err(Error::NotDone(window)) => {
                let shown = window.is_some_and(|window| self.show_steam_window(window));
                tracing::warn!(appid, shown, "Steam's button was not pressed");
                self.answer_steam_install(if shown {
                    Mark::Shown(appid)
                } else {
                    Mark::Missed(appid)
                });
            }
            Err(err) => {
                tracing::warn!(appid, "Steam's button was not pressed: {err}");
                self.answer_steam_install(Mark::Missed(appid));
            }
        }
    }

    /// Shows the window of Steam `window` (an X11 id) in front, with the keyboard, as a last
    /// resort: whether it shows.
    fn show_steam_window(&mut self, window: u32) -> bool {
        let Some(surface) = self
            .steam_hidden
            .iter()
            .find(|s| s.window_id() == window && s.alive() && s.is_mapped())
            .cloned()
        else {
            // Already in the space: it is in front once given the keyboard.
            let shown = self
                .space
                .elements()
                .find(|w| w.x11_surface().is_some_and(|s| s.window_id() == window))
                .cloned();
            if let Some(shown) = &shown {
                self.space.raise_element(shown, true);
                self.focus(Some(shown.clone()));
            }
            return shown.is_some();
        };
        self.steam_hidden.retain(|s| *s != surface);
        // The library: shown as if the player had opened Steam, until B in the Games interface.
        if crate::xwayland::steam_hides(&surface) {
            crate::steam::show_everything();
            self.steam_let_through = true;
        }
        self.show_steam_question(surface);
        true
    }

    fn answer_steam_install(&self, mark: Mark) {
        let Some(path) = &self.steam_install_file else {
            return;
        };
        if let Err(err) = write(path, mark) {
            tracing::warn!("the Games interface is not told about Steam's request: {err}");
        }
    }

    /// The file of Steam shown came or went (« Ouvrir dans Steam », B in the Games interface):
    /// Steam's library and views show or hide again.
    fn steam_shown_changed(&mut self) {
        let now = crate::steam::lets_through();
        if now == self.steam_let_through {
            return;
        }
        self.steam_let_through = now;
        if now {
            let hidden = std::mem::take(&mut self.steam_hidden);
            for surface in hidden {
                if crate::xwayland::steam_hides(&surface) || self.x11_window(&surface).is_some() {
                    self.steam_hidden.push(surface);
                } else {
                    self.show_steam_question(surface);
                }
            }
        } else {
            let shown: Vec<_> = self
                .space
                .elements()
                .filter_map(|w| w.x11_surface().cloned().map(|s| (w.clone(), s)))
                .filter(|(_, s)| crate::xwayland::steam_hides(s))
                .collect();
            for (window, surface) in shown {
                tracing::info!(title = surface.title(), "a window of Steam is hidden again");
                let focused = self.focused_window().as_ref() == Some(&window);
                self.space.unmap_elem(&window);
                self.steam_hide(&surface);
                if focused {
                    self.focus(self.top_window());
                }
            }
        }
    }
}

/// Looks at Steam's windows until the button `wanted` is pressed, at most until `deadline`.
fn press(
    display: u32,
    wanted: Wanted,
    deadline: Instant,
    raise: impl Fn(u32),
) -> Result<(), Error> {
    let (conn, screen) = RustConnection::connect(Some(&format!(":{display}")))?;
    let root = conn.setup().roots[screen].root;
    let started = Instant::now();
    // The buttons already there when the request came, by window: a page Steam has not left yet.
    let mut before: Vec<(u32, Button)> = Vec::new();
    let mut first = true;
    let mut seen: Option<(u32, Button)> = None;
    let mut clicks = 0;
    let mut page_pressed = false;
    let mut largest: Option<(u32, u32)> = None;
    while Instant::now() < deadline {
        let mut target = None;
        for (window, area) in steam_windows(&conn, root)? {
            if largest.is_none_or(|(_, most)| area > most) {
                largest = Some((window, area));
            }
            let Some(found) = grab(&conn, window, |image| steam_click::buttons(&image))? else {
                continue;
            };
            let wanted = if page_pressed { Wanted::Dialog } else { wanted };
            let Some(button) = steam_click::pick(&found, wanted) else {
                continue;
            };
            if first {
                before.push((window, button));
            }
            target = Some((window, button));
            break;
        }
        first = false;
        let Some((window, button)) = target else {
            seen = None;
            thread::sleep(ROUND);
            continue;
        };
        // Pressed once it stands still for a round (Steam animates its dialogs in).
        let still = seen == Some((window, button));
        seen = Some((window, button));
        let stale =
            !button.beside && before.contains(&(window, button)) && started.elapsed() < PAGE_WAIT;
        if !still || stale {
            thread::sleep(ROUND);
            continue;
        }
        if !click(&conn, root, window, button.center())? {
            // Another of Steam's windows is over it: raised, then clicked at the next round.
            raise(window);
            thread::sleep(ROUND);
            continue;
        }
        seen = None;
        if button.beside {
            if gone(&conn, window)? {
                return Ok(());
            }
            clicks += 1;
            if clicks >= CLICKS {
                return Err(Error::NotDone(Some(window)));
            }
        } else {
            // A page's button: pressed once only (« Resume » becomes « Pause »). A dialog it
            // opens (an install not started yet) is answered next.
            page_pressed = true;
            thread::sleep(Duration::from_millis(1500));
            let opened = grab(&conn, window, |image| {
                steam_click::pick(&steam_click::buttons(&image), Wanted::Dialog).is_some()
            })?;
            if opened != Some(true) {
                return Ok(());
            }
        }
    }
    Err(Error::NotDone(
        seen.map(|(w, _)| w).or(largest.map(|(w, _)| w)),
    ))
}

/// Whether the dialog of `window` went within `CLOSE_WAIT`: the window closed, or the dialog
/// drawn inside it is gone.
fn gone(conn: &RustConnection, window: u32) -> Result<bool, Error> {
    let until = Instant::now() + CLOSE_WAIT;
    while Instant::now() < until {
        thread::sleep(ROUND);
        let open = grab(conn, window, |image| {
            steam_click::pick(&steam_click::buttons(&image), Wanted::Dialog).is_some()
        })?;
        if open != Some(true) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Steam's windows the X server shows (kept out of the space or not), big enough for a dialog,
/// with their area.
fn steam_windows(conn: &RustConnection, root: u32) -> Result<Vec<(u32, u32)>, Error> {
    let mut found = Vec::new();
    // The window manager puts each window in a frame: two levels are enough.
    let mut level = vec![root];
    for _ in 0..2 {
        let mut next = Vec::new();
        for parent in level {
            let Ok(tree) = conn.query_tree(parent)?.reply() else {
                continue;
            };
            for window in tree.children {
                let Ok(attrs) = conn.get_window_attributes(window)?.reply() else {
                    continue;
                };
                if attrs.map_state != MapState::VIEWABLE
                    || attrs.override_redirect
                    || attrs.class != WindowClass::INPUT_OUTPUT
                {
                    continue;
                }
                next.push(window);
                let Ok(class) = conn
                    .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 64)?
                    .reply()
                else {
                    continue;
                };
                let names: Vec<&str> = class
                    .value
                    .split(|byte| *byte == 0)
                    .filter_map(|name| std::str::from_utf8(name).ok())
                    .collect();
                if !crate::steam::is_steam_window(names) {
                    continue;
                }
                let Ok(geometry) = conn.get_geometry(window)?.reply() else {
                    continue;
                };
                if geometry.width >= MIN_WINDOW.0 && geometry.height >= MIN_WINDOW.1 {
                    let area = u32::from(geometry.width) * u32::from(geometry.height);
                    found.push((window, area));
                }
            }
        }
        level = next;
    }
    Ok(found)
}

/// What `look` sees in the image of `window`; none when the window is gone or unmapped.
fn grab<T>(
    conn: &RustConnection,
    window: u32,
    look: impl FnOnce(Image) -> T,
) -> Result<Option<T>, Error> {
    let Ok(geometry) = conn.get_geometry(window)?.reply() else {
        return Ok(None);
    };
    let (width, height) = (geometry.width, geometry.height);
    let Ok(image) = conn
        .get_image(ImageFormat::Z_PIXMAP, window, 0, 0, width, height, !0)?
        .reply()
    else {
        return Ok(None);
    };
    // Depth 24 or 32: four bytes a pixel.
    let (width, height) = (usize::from(width), usize::from(height));
    if !matches!(image.depth, 24 | 32) || height == 0 || image.data.len() < width * height * 4 {
        return Ok(None);
    }
    let stride = image.data.len() / height;
    Ok(Some(look(Image {
        data: &image.data,
        width,
        height,
        stride,
    })))
}

/// Moves the X server's pointer to `at` in `window` and clicks, if the pointer is then over
/// that window: whether it clicked.
fn click(conn: &RustConnection, root: u32, window: u32, at: (i32, i32)) -> Result<bool, Error> {
    let (Ok(x), Ok(y)) = (i16::try_from(at.0), i16::try_from(at.1)) else {
        return Ok(false);
    };
    let place = conn.translate_coordinates(window, root, x, y)?.reply()?;
    conn.xtest_fake_input(
        MOTION_NOTIFY_EVENT,
        0,
        CURRENT_TIME,
        root,
        place.dst_x,
        place.dst_y,
        0,
    )?;
    conn.flush()?;
    // The window under the pointer, among the root's children: the frame of `window`.
    let under = conn.query_pointer(root)?.reply()?;
    if under.child == NONE || under.child != top_level(conn, root, window)? {
        tracing::debug!(window, "another window is over Steam's button");
        return Ok(false);
    }
    conn.xtest_fake_input(BUTTON_PRESS_EVENT, 1, CURRENT_TIME, NONE, 0, 0, 0)?;
    conn.flush()?;
    thread::sleep(Duration::from_millis(50));
    conn.xtest_fake_input(BUTTON_RELEASE_EVENT, 1, CURRENT_TIME, NONE, 0, 0, 0)?;
    conn.flush()?;
    conn.get_input_focus()?.reply()?;
    Ok(true)
}

/// The root's child that holds `window`.
fn top_level(conn: &RustConnection, root: u32, window: u32) -> Result<u32, Error> {
    let mut current = window;
    for _ in 0..8 {
        let parent = conn.query_tree(current)?.reply()?.parent;
        if parent == root || parent == NONE {
            return Ok(current);
        }
        current = parent;
    }
    Ok(current)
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
    fn the_mark_reads_and_writes_its_lines() {
        for mark in [
            Mark::Ask(1_222_140),
            Mark::Resume(70),
            Mark::Pressed(70),
            Mark::Accepted(70),
            Mark::Shown(70),
            Mark::Missed(70),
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

    /// One request is taken once, and only for a while.
    #[test]
    fn only_a_fresh_request_of_the_games_interface_is_taken() {
        let dir = dir("asked");
        let path = dir.join(INSTALL_FILE);
        let now = SystemTime::now() + Duration::from_secs(1);
        assert_eq!(asked(&path, now), None, "no request");
        write(&path, Mark::Ask(70)).unwrap();
        assert_eq!(asked(&path, now), Some((70, Wanted::Dialog)));
        assert_eq!(asked(&path, now + ASK_WINDOW), None, "too old");
        write(&path, Mark::Resume(71)).unwrap();
        assert_eq!(asked(&path, now), Some((71, Wanted::Page)));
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
}
