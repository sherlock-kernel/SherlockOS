//! Typing in every pane of a tab at once (lot T-23), as Termius's and iTerm2's broadcast input:
//! the same command on three servers side by side. Ctrl + Shift + M, « Diffuser la saisie » in
//! the palette and in the bar's « Fichier » menu turn it on for the active tab; what is typed or
//! pasted in its pane with the keyboard also goes to the others. A band over the panes says so,
//! with « Arrêter », and their borders turn amber. Only keys and pastes are sent: what Inquiry
//! itself writes (a snippet, a recipe, `cd`) stays in its pane.

use iced::widget::{container, row, space};
use iced::{Alignment, Element, Length, Task};
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::terminal as look;
use sherlock_ui::{color, metrics};

use crate::app::{App, Message};
use crate::pane::PaneId;

pub mod text {
    use sherlock_ui::i18n::Tr;

    pub const ACTION: Tr = Tr("terminal-broadcast");
    pub const STOP: Tr = Tr("terminal-broadcast-stop");
    pub const ALONE: Tr = Tr("terminal-broadcast-alone");
}

/// The panes of each tab that broadcasts, as last told to them.
pub type Told = Vec<Vec<PaneId>>;

impl App {
    /// Ctrl + Shift + M: the active tab broadcasts, or stops.
    pub fn toggle_broadcast(&mut self) -> Task<Message> {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return Task::none();
        };
        if !tab.broadcast && tab.panes.len() < 2 {
            self.notice = Some(text::ALONE.get().to_owned());
            return Task::none();
        }
        tab.broadcast = !tab.broadcast;
        self.notice = None;
        Task::none()
    }

    /// The panes of the broadcasting tabs, each told the others' writers when they changed:
    /// a pane split, closed, or the broadcast turned on or off.
    pub fn sync_broadcast(&mut self) {
        let wanted: Told = self
            .tabs
            .iter()
            .filter(|tab| tab.broadcast && tab.panes.len() > 1)
            .map(|tab| {
                let mut ids: Vec<PaneId> = tab.panes.iter().map(|(_, id)| *id).collect();
                ids.sort_unstable();
                ids
            })
            .collect();
        if wanted == self.broadcast_told {
            return;
        }
        for pane in self.panes.values_mut() {
            pane.echoes.clear();
        }
        for ids in &wanted {
            for id in ids {
                let echoes = ids
                    .iter()
                    .filter(|other| *other != id)
                    .filter_map(|other| self.panes.get(other).and_then(|p| p.writer()))
                    .collect();
                if let Some(pane) = self.panes.get_mut(id) {
                    pane.echoes = echoes;
                }
            }
        }
        // A tab left with one pane stops.
        for tab in &mut self.tabs {
            if tab.panes.len() < 2 {
                tab.broadcast = false;
            }
        }
        self.broadcast_told = wanted;
    }

    /// The band over the panes of a broadcasting tab.
    pub fn broadcast_band(&self, count: usize) -> Element<'_, Message> {
        let p = color::palette();
        let line = row![
            ui::icon(Icon::Keyboard, metrics::ICON_SIZE, p.amber_text),
            ui::body(sherlock_ui::t!("terminal-broadcast-on", count = count)).color(p.amber_text),
            space::horizontal(),
            ui::secondary_button(
                text::STOP.get(),
                Some(Message::Action(crate::input::Action::Broadcast)),
            ),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        container(line)
            .width(Length::Fill)
            .padding([metrics::GAP_ICON, look::BROADCAST_PADDING])
            .style(look::broadcast_band)
            .into()
    }
}
