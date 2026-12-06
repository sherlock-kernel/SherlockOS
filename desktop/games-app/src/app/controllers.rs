//! « Manettes » (lot J-52, `docs/design/game-mode-ux.md` 6.10): what its cards say besides a
//! controller's name, how it is joined and whether it charges, and the one pressed last, tagged
//! « Utilisée »; the parts the controller reaches on the page.

use std::collections::HashMap;

use super::{App, Target};
use crate::pad::{self, Controller, Details};

/// What the controllers told besides their names.
#[derive(Debug, Default)]
pub struct Pads {
    /// The event device of the controller pressed last, while it is plugged in.
    pub used: Option<String>,
    /// How each controller is joined and whether it charges, by its event device.
    pub details: HashMap<String, Details>,
}

impl Pads {
    /// A controller told something besides its presses.
    pub fn event(&mut self, event: pad::Event) {
        match event {
            pad::Event::Details(device, details) => {
                self.details.insert(device, details);
            }
            pad::Event::Used(device) => self.used = Some(device),
            pad::Event::Gone(device) => {
                self.details.remove(&device);
                if self.used.as_deref() == Some(device.as_str()) {
                    self.used = None;
                }
            }
            _ => {}
        }
    }

    pub fn details(&self, pad: &Controller) -> Details {
        self.details.get(&pad.device).copied().unwrap_or_default()
    }

    /// Whether `pad` is the one pressed last.
    pub fn is_used(&self, pad: &Controller) -> bool {
        self.used.as_deref() == Some(pad.device.as_str())
    }
}

impl App {
    /// The rows of « Manettes »: each card's « Tester la vibration » when it can vibrate.
    pub(crate) fn controllers_rows(&self) -> Vec<Vec<Target>> {
        self.controllers
            .iter()
            .map(|pad| {
                if pad.rumble {
                    vec![Target::Rumble(pad.device.clone())]
                } else {
                    Vec::new()
                }
            })
            .collect()
    }

    /// The controller the header shows: the one pressed last, else one of the family whose
    /// marks are drawn.
    pub(crate) fn shown_controller(&self) -> Option<&Controller> {
        self.controllers
            .iter()
            .find(|c| self.pads.is_used(c))
            .or_else(|| self.controllers.iter().find(|c| c.kind == self.kind))
            .or(self.controllers.first())
    }
}
