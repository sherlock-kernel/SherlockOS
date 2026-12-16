//! The dialogs over the window arrive (lot UX-11): the one just opened grows a little into
//! place while it fades in with its veil, as every sheet of the desktop does
//! (`motion::Appear::SHEET`). It is there at once under « Réduire les animations ».

use std::time::Duration;

use iced::widget::{container, opaque, space, stack};
use iced::{Element, Length};
use sherlock_ui::animated::reveal;
use sherlock_ui::motion::{Appear, Pose};
use sherlock_ui::theme;

use crate::app::{App, Message};

/// A dialog of the window that says or asks one thing, and that this module makes arrive.
/// The sheets that already come in their own way (the connection to a server, its
/// credentials, « Aller au dossier », the large preview) are not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    /// « Vider la corbeille ? »
    EmptyTrash,
    /// « Supprimer définitivement ? », on a server.
    DeleteForGood,
    /// The password of an archive.
    Password,
    /// « Propriétés ».
    Properties,
    /// A name already taken where the items are pasted.
    Taken,
    /// « Ouvrir avec une autre application ».
    Chooser,
    /// The picker's « existe déjà », before a save replaces a file.
    Replace,
}

impl App {
    /// The dialog over the others, as `sheet_layers` stacks them.
    pub(crate) fn dialog_open(&self) -> Option<Dialog> {
        if self.picking.as_ref().is_some_and(|p| p.replace.is_some()) {
            Some(Dialog::Replace)
        } else if self.chooser.is_some() {
            Some(Dialog::Chooser)
        } else if self.pending_paste.is_some() {
            Some(Dialog::Taken)
        } else if self.properties.is_some() {
            Some(Dialog::Properties)
        } else if self.ask_password.is_some() {
            Some(Dialog::Password)
        } else if self.remote.confirm_delete.is_some() {
            Some(Dialog::DeleteForGood)
        } else if self.confirm_empty {
            Some(Dialog::EmptyTrash)
        } else {
            None
        }
    }

    /// After a message: a dialog that was not the one shown before arrives from now. Nothing
    /// is kept when nothing may move, so that no frame is asked.
    pub(crate) fn dialog_changed(&mut self, before: Option<Dialog>) {
        let after = self.dialog_open();
        if after == before {
            return;
        }
        self.dialog_arrived = after
            .filter(|_| !Appear::SHEET.entered(Duration::ZERO))
            .map(|dialog| (dialog, self.now()));
    }

    /// How `dialog` is drawn at `now`: on its way in when it is the one that just opened, at
    /// rest otherwise.
    pub(crate) fn dialog_pose_at(&self, dialog: Dialog, now: Duration) -> Pose {
        match self.dialog_arrived {
            Some((arriving, at)) if arriving == dialog => {
                Appear::SHEET.entering(now.saturating_sub(at))
            }
            _ => Pose::REST,
        }
    }

    /// A dialog is still on its way in: frames are needed.
    pub(crate) fn dialog_arriving(&self, now: Duration) -> bool {
        self.dialog_arrived
            .is_some_and(|(_, at)| !Appear::SHEET.entered(now.saturating_sub(at)))
    }

    /// `panel` in the middle of the window, on the veil that keeps the window from the
    /// pointer: on its way in when `dialog` just opened.
    pub(super) fn over_window<'a>(
        &self,
        dialog: Dialog,
        panel: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        veiled(self.dialog_pose_at(dialog, self.now()), panel)
    }
}

/// `panel` in the middle of the window, on its veil, drawn as `pose` says. At rest it is the
/// veil and the panel, as before the lot; on its way in the veil fades in and the panel grows
/// into place with it.
fn veiled<'a>(pose: Pose, panel: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    if pose.is_rest() {
        return opaque(container(panel).center(Length::Fill).style(theme::scrim));
    }
    let veil = container(space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::scrim);
    opaque(stack![
        reveal(veil).opacity(pose.opacity),
        container(reveal(panel).pose(pose)).center(Length::Fill),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::text;
    use iced_test::simulator;
    use sherlock_ui::component as ui;
    use sherlock_ui::{color, metrics};

    /// The picture of a panel on its veil, at `pose`, over the window's color.
    fn drawn(pose: Pose, name: &str) -> Vec<u8> {
        let panel = ui::floating_panel(text("Vider la corbeille ?"), metrics::DIALOG_WIDTH);
        let window = container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::window);
        let view: Element<'_, Message> = stack![window, veiled(pose, panel)].into();
        let mut ui =
            simulator::Simulator::with_size(iced::Settings::default(), (480.0, 320.0), view);
        let snapshot = ui.snapshot(&theme::window_theme()).expect("picture");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&dir).expect("captures folder");
        let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
        let written = dir.join(format!("{name}-{renderer}.png"));
        let _ = std::fs::remove_file(&written);
        assert!(
            snapshot
                .matches_image(dir.join(format!("{name}.png")))
                .expect("writing the capture")
        );
        ::image::open(&written)
            .expect("capture")
            .to_rgb8()
            .into_raw()
    }

    /// How far two pictures are from each other: the sum of what their channels differ by.
    fn distance(a: &[u8], b: &[u8]) -> u64 {
        a.iter()
            .zip(b)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum()
    }

    /// The dialog on its way in is between nothing and itself: its veil is lighter and its
    /// panel fainter than at rest, and neither is missing. Not yet there, the window is bare.
    #[test]
    fn a_dialog_on_its_way_in_is_drawn_between_nothing_and_itself() {
        let _theme = crate::testing::in_theme(color::Theme::Dark);
        sherlock_ui::motion::set_thread_still(Some(false));
        let rest = drawn(Pose::REST, "evidence-dialog-rest");
        let start = drawn(
            Appear::SHEET.entering(Duration::ZERO),
            "evidence-dialog-start",
        );
        let half = drawn(
            Pose {
                opacity: 0.5,
                offset: 0.0,
                scale: 0.98,
            },
            "evidence-dialog-half",
        );
        assert!(distance(&start, &rest) > 0, "the dialog is seen at rest");
        let (to_rest, to_start) = (distance(&half, &rest), distance(&half, &start));
        assert!(to_rest > 0 && to_start > 0, "{to_rest} {to_start}");
        assert!(to_rest < distance(&start, &rest));
        assert!(to_start < distance(&start, &rest));
    }
}
