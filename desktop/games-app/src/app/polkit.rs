//! The password polkit asks for, in the game mode (lot J-60): the Games interface started by
//! the session is the session's polkit agent (`system_services::agent`), as KDE's dialog is
//! the desktop's. A question shows as a sheet with the on-screen keyboard, over the interface,
//! or in the surface of « Accès rapide » when a game or another window is in front (opened for
//! it, closed after). A types, ≡ or « OK » sends the password, B cancels; a wrong one is asked
//! again, three times at most, by polkit's own count (`agent::TRIES`).

use iced::Task;
use iced::futures::StreamExt;
use iced::futures::stream::{self, BoxStream};
use system_services::agent::{self, Asked, Event};
use system_services::secret::Secret;

use super::{App, Message};
use crate::input::Input;
use crate::osk::{self, Keyboard};
use crate::pad::Press;

/// The question shown.
#[derive(Debug, Clone)]
pub struct Auth {
    pub asked: Asked,
    pub keyboard: Keyboard,
    /// The password was sent: the helper is checking it.
    pub checking: bool,
    /// « Accès rapide »'s surface was opened for it: closed once it is over.
    pub opened_quick: bool,
}

/// polkit's questions while the interface runs as the session's agent; nothing when another
/// agent holds the session or there is no session (started from a terminal).
pub fn questions() -> BoxStream<'static, Message> {
    stream::once(async {
        let Some(session) = agent::session_id() else {
            tracing::info!("no logind session: no polkit agent");
            return stream::empty().boxed();
        };
        let bus = match zbus::Connection::system().await {
            Ok(bus) => bus,
            Err(error) => {
                tracing::warn!(%error, "no system bus: no polkit agent");
                return stream::empty().boxed();
            }
        };
        let helper = system_services::admin::Helper::system();
        match agent::serve(&bus, &session, helper).await {
            Ok(events) => {
                tracing::info!(session, "the polkit agent of the game mode");
                // The connection lives as long as the questions do.
                events
                    .map(move |event| {
                        let _ = &bus;
                        Message::Polkit(event)
                    })
                    .boxed()
            }
            Err(problem) => {
                tracing::warn!(%problem, "another polkit agent holds the session");
                stream::empty().boxed()
            }
        }
    })
    .flatten()
    .boxed()
}

impl App {
    /// What the agent says: a question shown, taken back, or over.
    pub(crate) fn polkit(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Asked(asked) => {
                let opened_quick = self.auth.as_ref().is_some_and(|a| a.opened_quick);
                self.auth = Some(Auth {
                    asked,
                    keyboard: Keyboard::new("", true),
                    checking: false,
                    opened_quick,
                });
                // A game or another window in front: shown in the surface over everything.
                if !self.front && self.menu.is_none() {
                    if let Some(auth) = &mut self.auth {
                        auth.opened_quick = true;
                    }
                    return self.toggle_quick();
                }
                Task::none()
            }
            Event::Cancelled(cookie) | Event::Done(cookie, _) => {
                let ours = self.auth.as_ref().is_some_and(|a| a.asked.cookie == cookie);
                if !ours {
                    return Task::none();
                }
                let auth = self.auth.take();
                if auth.is_some_and(|a| a.opened_quick) && self.menu.is_some() {
                    return self.toggle_quick();
                }
                Task::none()
            }
            // What PAM says on the way: the desktop's agent shows it (lot UX-01), not this one.
            Event::Said(..) => Task::none(),
        }
    }

    /// A press while the question shows: the keyboard types, ≡ sends, B cancels.
    pub(crate) fn auth_press(&mut self, press: Press) -> Task<Message> {
        let physical = self.input.now == Input::Keyboard;
        let Some(auth) = &mut self.auth else {
            return Task::none();
        };
        if auth.checking {
            return Task::none();
        }
        let keyboard = &mut auth.keyboard;
        let outcome = match press {
            Press::Move(direction) => {
                keyboard.focus = keyboard.focus.moved(&Keyboard::rows(), direction);
                return Task::none();
            }
            Press::Select if physical => osk::Outcome::Done,
            Press::Select => match keyboard.key(keyboard.focus) {
                Some(key) => keyboard.press(key),
                None => osk::Outcome::Typed,
            },
            Press::Options | Press::Erase => keyboard.press(osk::Key::Backspace),
            Press::Search => keyboard.press(osk::Key::Space),
            Press::Menu => osk::Outcome::Done,
            Press::Back => {
                auth.asked.answer(None);
                return Task::none();
            }
            _ => osk::Outcome::Typed,
        };
        if outcome == osk::Outcome::Done && !keyboard.text.is_empty() {
            let password = Secret::new(std::mem::take(&mut keyboard.text));
            auth.checking = true;
            auth.asked.answer(Some(password));
        }
        Task::none()
    }
}
