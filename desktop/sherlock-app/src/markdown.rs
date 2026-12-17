//! Sherlock's words as Markdown (lot A-28d2): the renderer the launcher shares
//! (`sherlock_ui::sherlock::markdown`, lot A-31c); a link opens on a click only, a code block
//! has its « Copier », and its « Insérer » that puts the code in the composer (lot SH-04); in
//! Inquiry's panel a one-line shell block has « Exécuter », that Inquiry asks about (lot SH-09).

use iced::Element;
use iced::widget::markdown::Item;
use sherlock_ui::sherlock::markdown::{self, Actions};

use crate::app::Message;

impl Actions for Message {
    fn link(url: String) -> Self {
        Message::Link(url)
    }

    fn copy(code: String) -> Option<Self> {
        Some(Message::Copy(code))
    }

    fn insert(code: String) -> Option<Self> {
        Some(Message::Insert(code))
    }

    fn run(code: String) -> Option<Self> {
        Some(Message::Run(code))
    }
}

/// `items` shown; with `run`, « Exécuter » on one-line shell blocks (Inquiry's panel, lot SH-09).
pub fn view(items: &[Item], run: bool) -> Element<'_, Message> {
    markdown::view_with(items, false, run)
}
