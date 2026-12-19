//! What opens over the window arrives (lot UX-11): the palette and the cards (a host, an
//! identity, a snippet, a host's key) grow a little into place while they fade in with their
//! veil, as every sheet of the desktop does (`motion::Appear::SHEET`); the context menu and the
//! new tab's menu unfold from their corner (`motion::Appear::MENU`). There at once under
//! « Réduire les animations ».

use std::time::{Duration, Instant};

use iced::widget::{pin, stack};
use iced::{Element, Length};
use sherlock_ui::animated::reveal;
use sherlock_ui::motion::{Appear, Pose};

use crate::app::{App, Message};

/// What is over the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// The palette, in any of its modes.
    Palette,
    /// A host's form.
    HostEditor,
    /// An identity's form.
    IdentityEditor,
    /// A snippet's form.
    SnippetEditor,
    /// The key of a host met for the first time.
    HostKey,
    /// The context menu of a pane.
    Menu,
    /// The menu of the tab bar's « + ».
    NewTabMenu,
    /// A tab's menu.
    TabMenu,
}

impl Overlay {
    /// How it arrives: a menu faster than a sheet.
    pub fn appear(self) -> Appear {
        match self {
            Self::Menu | Self::NewTabMenu | Self::TabMenu => Appear::MENU,
            _ => Appear::SHEET,
        }
    }

    fn is_menu(self) -> bool {
        matches!(self, Self::Menu | Self::NewTabMenu | Self::TabMenu)
    }
}

impl App {
    /// The overlay on top of the others, as `view` stacks them.
    pub fn overlay_open(&self) -> Option<Overlay> {
        if self.tab_menu.is_some() {
            Some(Overlay::TabMenu)
        } else if self.home.menu.is_some() {
            Some(Overlay::NewTabMenu)
        } else if self.menu.is_some() {
            Some(Overlay::Menu)
        } else if self.hosts.prompt.is_some() {
            Some(Overlay::HostKey)
        } else if self.home.snippet.is_some() {
            Some(Overlay::SnippetEditor)
        } else if self.home.keys.editor.is_some() {
            Some(Overlay::IdentityEditor)
        } else if self.hosts.editor.is_some() {
            Some(Overlay::HostEditor)
        } else if self.palette.is_some() {
            Some(Overlay::Palette)
        } else {
            None
        }
    }

    /// After a message: an overlay that was not the one on top before arrives from now.
    /// Nothing is kept when nothing may move, so that no frame is asked.
    pub(crate) fn overlay_changed(&mut self, before: Option<Overlay>) {
        let after = self.overlay_open();
        if after == before {
            return;
        }
        self.overlay_arrived = after
            .filter(|overlay| !overlay.appear().entered(Duration::ZERO))
            .map(|overlay| (overlay, Instant::now()));
    }

    /// How `overlay` is drawn at `now`: on its way in when it is the one that just opened, at
    /// rest otherwise.
    pub fn overlay_pose_at(&self, overlay: Overlay, now: Instant) -> Pose {
        match self.overlay_arrived {
            Some((arriving, at)) if arriving == overlay => {
                overlay.appear().entering(now.saturating_duration_since(at))
            }
            _ => Pose::REST,
        }
    }

    /// An overlay is still on its way in: frames are needed.
    pub fn overlay_arriving(&self, now: Instant) -> bool {
        self.overlay_arrived.is_some_and(|(overlay, at)| {
            !overlay.appear().entered(now.saturating_duration_since(at))
        })
    }

    /// `panel` at (`x`, `y`) over `veil`, both drawn as the pose of `overlay` says: the veil
    /// fades in, a sheet grows around its center, a menu unfolds from its corner.
    pub(crate) fn arriving<'a>(
        &self,
        overlay: Overlay,
        veil: impl Into<Element<'a, Message>>,
        panel: impl Into<Element<'a, Message>>,
        (x, y): (f32, f32),
    ) -> Element<'a, Message> {
        let pose = self.overlay_pose_at(overlay, Instant::now());
        let (veil, panel) = (veil.into(), panel.into());
        if pose.is_rest() {
            return stack![veil, pin(panel).x(x).y(y)]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }
        let panel = if overlay.is_menu() {
            reveal(panel)
                .opacity(pose.opacity)
                .scale(pose.scale, (0.0, 0.0))
        } else {
            reveal(panel).pose(pose)
        };
        stack![reveal(veil).opacity(pose.opacity), pin(panel).x(x).y(y)]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// The card on top, for the form's shared layer (`hosts_view::overlay`): the one that
    /// arrives when a card just opened.
    pub(crate) fn card_open(&self) -> Overlay {
        self.overlay_open()
            .filter(|overlay| !overlay.is_menu() && *overlay != Overlay::Palette)
            .unwrap_or(Overlay::HostEditor)
    }
}
