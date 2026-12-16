//! The page shown arrives (lot UX-11): a section opened, a container's logs, a sandbox's page
//! or the way back rise into place while they fade in, as every page of the desktop does
//! (`motion::Appear::PAGE`, as Supplies since UX-02). There at once under « Réduire les
//! animations ».

use std::time::{Duration, Instant};

use sherlock_ui::motion::{Appear, Pose};

use super::{App, Section};

/// What tells one page from another: the section, and whether a container's logs or a
/// sandbox's page are open in it.
pub(crate) type PageKey = (Section, bool, bool);

impl App {
    pub(crate) fn page_key(&self) -> PageKey {
        (
            self.section,
            self.section == Section::Containers && self.logs.is_some(),
            self.section == Section::Sandboxes && self.sandboxes.page.is_some(),
        )
    }

    /// After a message: a page that is not the one shown before arrives from now. Nothing is
    /// kept when nothing may move, so that no frame is asked.
    pub(crate) fn page_changed(&mut self, before: PageKey) {
        if self.page_key() == before {
            return;
        }
        let now = Instant::now();
        self.page_now = now;
        self.page_arrived = (!Appear::PAGE.entered(Duration::ZERO)).then_some(now);
    }

    /// A frame: the page is drawn at `now`, and forgotten once it is in place.
    pub(crate) fn page_tick(&mut self, now: Instant) {
        self.page_now = now;
        if self.page_pose().is_rest() {
            self.page_arrived = None;
        }
    }

    /// How the page is drawn at the last frame: on its way in, or at rest.
    pub fn page_pose(&self) -> Pose {
        self.page_arrived.map_or(Pose::REST, |at| {
            Appear::PAGE.entering(self.page_now.saturating_duration_since(at))
        })
    }

    /// The page is on its way in: frames are needed.
    pub fn page_arriving(&self) -> bool {
        self.page_arrived.is_some()
    }
}
