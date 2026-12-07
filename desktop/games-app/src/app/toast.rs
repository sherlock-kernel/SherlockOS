//! The toast (lot J-40): a result that needs no answer, at the bottom of the screen for
//! `games::TOAST`, never taking the focus. Over a game or another window, it is drawn in a
//! surface of its own, a strip at the bottom of the screen.

use std::time::Instant;

use iced::Task;
use sherlock_ui::games as look;

use super::{App, Message};

impl App {
    /// Says `words` in a toast. Over a game or another window, in a surface of its own at the
    /// bottom of the screen, which takes neither the keyboard nor the pointer.
    pub(crate) fn say(&mut self, words: String) -> Task<Message> {
        self.notice = Some(words);
        self.notice_since = Some(Instant::now());
        if self.front || !self.session || self.toast_window.is_some() {
            return Task::none();
        }
        let (id, open) = Message::layershell_open(toast_surface());
        self.toast_window = Some(id);
        open
    }

    /// Every second: the toast goes once shown long enough, and its surface with it. A toast
    /// set without `say` is timed from the first tick that sees it.
    pub(crate) fn toast_tick(&mut self, now: Instant) -> Task<Message> {
        if self.notice.is_some() {
            let since = *self.notice_since.get_or_insert(now);
            if now.saturating_duration_since(since) < look::TOAST {
                return Task::none();
            }
        }
        self.notice = None;
        self.notice_since = None;
        match self.toast_window.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    pub fn is_toast_window(&self, id: iced::window::Id) -> bool {
        self.toast_window == Some(id)
    }
}

/// The strip at the bottom of the screen a toast is drawn in over a game: in front of it,
/// without the keyboard, the pointer going through.
fn toast_surface() -> iced_exwlshell::reexport::NewLayerShellSettings {
    use iced_exwlshell::reexport::{
        Anchor, KeyboardInteractivity, Layer, LayerSize, NewLayerShellSettings,
    };
    NewLayerShellSettings {
        anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
        layer: Layer::Overlay,
        size: LayerSize::fill_width(look::TOAST_STRIP),
        exclusive_zone: Some(-1),
        keyboard_interactivity: KeyboardInteractivity::None,
        events_transparent: true,
        namespace: Some(String::from("sherlockos-games-toast")),
        ..NewLayerShellSettings::default()
    }
}
