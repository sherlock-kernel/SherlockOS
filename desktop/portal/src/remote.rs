//! `org.freedesktop.impl.portal.RemoteDesktop` (lot RD-01): an application the user lets
//! control the desktop, AnyDesk, RustDesk or Chrome Remote Desktop, sees the screen through a
//! screen share of the same session and drives the pointer and the keyboard.
//!
//! As GNOME's and KDE's backends: `CreateSession`, `SelectDevices` (the keyboard and the
//! pointer; there is no touch screen), the screens through `ScreenCast.SelectSources` on the
//! same session, then `Start` asks in the picker, which says that the application would
//! control the computer, with the switch of the control on, and « Se souvenir de ce choix »
//! when the application asks for it. The `Notify…` calls then go to the compositor through
//! `sherlock_remote_input_v1` (version 2) on its shell socket, which takes them as its own
//! mouse and keyboard and refuses them while the session is locked, the session's keys and the
//! power keys. The bar shows « Arrêter le partage » while the application may drive the
//! input; a click ends the session.
//!
//! `ConnectToEIS` (version 2 of the interface, libei) is not offered: the frontend then tells
//! the application, which falls back to the `Notify…` calls.

use std::path::PathBuf;

use shell_protocol::remote::RemoteInput;
use zbus::{
    Connection,
    zvariant::{ObjectPath, OwnedObjectPath},
};

use crate::screencast::{
    DEVICES, FAILED, KEYBOARD, Options, POINTER, SUCCESS, Session, Sessions, begin, lock, open,
};
use crate::{capture::Source, screencast::Selection};

/// What drives the pointer and the keyboard: the compositor's `sherlock_remote_input_v1`, or
/// in the tests what records it.
pub trait Input: Send {
    fn motion(&self, dx: f64, dy: f64);
    fn motion_absolute(&self, output: &str, at: (f64, f64), size: (u32, u32));
    fn motion_window(&self, identifier: &str, at: (f64, f64), size: (u32, u32));
    fn button(&self, button: u32, pressed: bool);
    fn scroll(&self, dx: f64, dy: f64);
    fn wheel(&self, horizontal: bool, steps: i32);
    fn key_state(&self, code: u32, pressed: bool);
    fn keysym_state(&self, keysym: u32, pressed: bool);
    /// Sends what was asked: an error says the compositor is gone.
    fn flush(&mut self) -> Result<(), String>;
}

impl Input for RemoteInput {
    fn motion(&self, dx: f64, dy: f64) {
        RemoteInput::motion(self, dx, dy);
    }
    fn motion_absolute(&self, output: &str, at: (f64, f64), size: (u32, u32)) {
        RemoteInput::motion_absolute(self, output, at, size);
    }
    fn motion_window(&self, identifier: &str, at: (f64, f64), size: (u32, u32)) {
        RemoteInput::motion_window(self, identifier, at, size);
    }
    fn button(&self, button: u32, pressed: bool) {
        RemoteInput::button(self, button, pressed);
    }
    fn scroll(&self, dx: f64, dy: f64) {
        RemoteInput::scroll(self, dx, dy);
    }
    fn wheel(&self, horizontal: bool, steps: i32) {
        RemoteInput::wheel(self, horizontal, steps);
    }
    fn key_state(&self, code: u32, pressed: bool) {
        RemoteInput::key_state(self, code, pressed);
    }
    fn keysym_state(&self, keysym: u32, pressed: bool) {
        RemoteInput::keysym_state(self, keysym, pressed);
    }
    fn flush(&mut self) -> Result<(), String> {
        RemoteInput::flush(self).map_err(|e| e.to_string())
    }
}

/// The compositor's remote input, on its shell socket: version 2 or nothing.
pub fn compositor_input() -> Result<Box<dyn Input>, String> {
    let input = RemoteInput::connect().map_err(|e| e.to_string())?;
    if input.version() < 2 {
        return Err(String::from("the compositor is too old to drive input"));
    }
    Ok(Box::new(input))
}

/// What `Start` runs: the picker (the program, run with `--pick`) and the connection that
/// drives the input. The tests give their own.
#[derive(Clone)]
pub struct Tools {
    pub picker: PathBuf,
    pub input: fn() -> Result<Box<dyn Input>, String>,
}

impl Tools {
    /// This program as the picker, the compositor's input.
    pub fn session() -> std::io::Result<Self> {
        Ok(Self {
            picker: sherlock_ui::program::own()?,
            input: compositor_input,
        })
    }
}

/// Linux's codes of the buttons a mouse has: BTN_LEFT to BTN_TASK.
const BUTTONS: std::ops::RangeInclusive<i32> = 0x110..=0x117;

pub struct RemoteDesktop {
    pub sessions: Sessions,
    pub tools: Tools,
}

/// The devices asked in the options of `SelectDevices`: all we have when not said.
pub fn devices_asked(options: &Options) -> u32 {
    let asked = options.get("types").and_then(|v| u32::try_from(v).ok());
    asked.map_or(DEVICES, |t| t & DEVICES)
}

/// One input event of the `Notify…` calls.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Motion(f64, f64),
    /// A point of the stream of PipeWire node `stream`.
    Absolute(u32, f64, f64),
    Button(i32, bool),
    Axis(f64, f64),
    Wheel(u32, i32),
    Keycode(i32, bool),
    Keysym(i32, bool),
}

impl Event {
    /// The device the event needs.
    pub fn device(&self) -> u32 {
        match self {
            Event::Keycode(..) | Event::Keysym(..) => KEYBOARD,
            _ => POINTER,
        }
    }
}

/// What the input of `session` sends for `event`: nothing unless the device was granted.
/// Returns whether something was sent.
pub fn drive(session: &mut Session, event: &Event) -> bool {
    if session.granted & event.device() == 0 {
        return false;
    }
    let Some(input) = &session.input else {
        return false;
    };
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    match *event {
        Event::Motion(dx, dy) => input.motion(finite(dx), finite(dy)),
        Event::Absolute(stream, x, y) => {
            let Some((source, share)) = session.shares.iter().find(|(_, s)| s.node == stream)
            else {
                return false;
            };
            let at = (finite(x), finite(y));
            match source {
                Source::Screen(screen) => input.motion_absolute(&screen.name, at, share.size),
                Source::Window(window) => input.motion_window(&window.identifier, at, share.size),
            }
        }
        Event::Button(button, pressed) => {
            if !BUTTONS.contains(&button) {
                return false;
            }
            input.button(button as u32, pressed);
        }
        Event::Axis(dx, dy) => input.scroll(finite(dx), finite(dy)),
        Event::Wheel(axis, steps) => input.wheel(axis == 1, steps),
        Event::Keycode(code, pressed) => {
            let Ok(code) = u32::try_from(code) else {
                return false;
            };
            input.key_state(code, pressed);
        }
        Event::Keysym(sym, pressed) => input.keysym_state(sym as u32, pressed),
    }
    true
}

impl RemoteDesktop {
    /// Sends `event` for the session at `session_handle`, at once.
    fn notify(&self, session_handle: ObjectPath<'_>, event: Event) {
        let path = OwnedObjectPath::from(session_handle);
        let mut sessions = lock(&self.sessions);
        let Some(session) = sessions.get_mut(&path) else {
            return;
        };
        if !drive(session, &event) {
            return;
        }
        let lost = session.input.as_mut().and_then(|i| i.flush().err());
        if let Some(err) = lost {
            tracing::warn!("remote desktop: {err}");
            session.input = None;
        }
    }
}

/// A state of the portal: 1 pressed, 0 released.
fn pressed(state: u32) -> bool {
    state != 0
}

#[zbus::interface(name = "org.freedesktop.impl.portal.RemoteDesktop")]
impl RemoteDesktop {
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
            remote: true,
            devices: DEVICES,
            // The screens only, unless SelectSources says otherwise.
            selection: Selection::default(),
            ..Session::default()
        };
        open(bus, &self.sessions, session_handle, session).await
    }

    async fn select_devices(
        &self,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        _app_id: String,
        options: Options,
    ) -> (u32, Options) {
        let path = OwnedObjectPath::from(session_handle);
        match lock(&self.sessions).get_mut(&path) {
            Some(session) if session.remote => {
                session.devices = devices_asked(&options);
                session.persist.read(&options);
                (SUCCESS, Options::new())
            }
            _ => (FAILED, Options::new()),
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
        let remote = lock(&self.sessions).get(&path).is_some_and(|s| s.remote);
        if !remote {
            return (FAILED, Options::new());
        }
        match begin(bus, &self.sessions, &path, &self.tools).await {
            Ok(results) => (SUCCESS, results),
            Err(code) => (code, Options::new()),
        }
    }

    async fn notify_pointer_motion(
        &self,
        session_handle: ObjectPath<'_>,
        _options: Options,
        dx: f64,
        dy: f64,
    ) {
        self.notify(session_handle, Event::Motion(dx, dy));
    }

    async fn notify_pointer_motion_absolute(
        &self,
        session_handle: ObjectPath<'_>,
        _options: Options,
        stream: u32,
        x: f64,
        y: f64,
    ) {
        self.notify(session_handle, Event::Absolute(stream, x, y));
    }

    async fn notify_pointer_button(
        &self,
        session_handle: ObjectPath<'_>,
        _options: Options,
        button: i32,
        state: u32,
    ) {
        self.notify(session_handle, Event::Button(button, pressed(state)));
    }

    async fn notify_pointer_axis(
        &self,
        session_handle: ObjectPath<'_>,
        _options: Options,
        dx: f64,
        dy: f64,
    ) {
        // The end of a scroll (`finish`) needs nothing more: each step is a frame.
        if dx != 0.0 || dy != 0.0 {
            self.notify(session_handle, Event::Axis(dx, dy));
        }
    }

    async fn notify_pointer_axis_discrete(
        &self,
        session_handle: ObjectPath<'_>,
        _options: Options,
        axis: u32,
        steps: i32,
    ) {
        self.notify(session_handle, Event::Wheel(axis, steps));
    }

    async fn notify_keyboard_keycode(
        &self,
        session_handle: ObjectPath<'_>,
        _options: Options,
        keycode: i32,
        state: u32,
    ) {
        self.notify(session_handle, Event::Keycode(keycode, pressed(state)));
    }

    async fn notify_keyboard_keysym(
        &self,
        session_handle: ObjectPath<'_>,
        _options: Options,
        keysym: i32,
        state: u32,
    ) {
        self.notify(session_handle, Event::Keysym(keysym, pressed(state)));
    }

    #[zbus(property, name = "AvailableDeviceTypes")]
    fn available_device_types(&self) -> u32 {
        DEVICES
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{OwnedValue, Value};

    #[test]
    fn the_devices_asked_are_those_we_have() {
        assert_eq!(devices_asked(&Options::new()), DEVICES);
        let touch = Options::from([(String::from("types"), OwnedValue::from(4u32 | KEYBOARD))]);
        assert_eq!(devices_asked(&touch), KEYBOARD);
        let odd = Options::from([(
            String::from("types"),
            OwnedValue::try_from(Value::from("all")).unwrap(),
        )]);
        assert_eq!(devices_asked(&odd), DEVICES);
    }

    #[test]
    fn nothing_is_driven_without_the_device_granted() {
        let mut session = Session {
            remote: true,
            devices: DEVICES,
            granted: POINTER,
            ..Session::default()
        };
        // No connection: nothing sent, whatever the device.
        assert!(!drive(&mut session, &Event::Motion(1.0, 1.0)));
        // The keyboard not granted.
        assert_eq!(Event::Keycode(30, true).device(), KEYBOARD);
        assert_eq!(Event::Wheel(0, 1).device(), POINTER);
        session.granted = 0;
        assert!(!drive(&mut session, &Event::Keysym(0x61, true)));
    }
}
