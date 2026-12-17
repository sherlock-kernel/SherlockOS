//! The list of transfers (lot E-40): over the window's bottom right corner, above the status
//! bar; each copy or move with what it carries and where, its bar and its bytes, its state in
//! words, and its buttons: « Pause » or « Reprendre », « Annuler », « Réessayer », « Retirer ».
//! A move on one disk says it is instant, without « Pause »; one left when Evidence closed
//! offers « Reprendre » and « Abandonner » (lot E-44).

use iced::widget::{Column, column, container, mouse_area, opaque, row, space, stack};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::component as ui;
use sherlock_ui::ellipsis::ellipsis;
use sherlock_ui::evidence as more;
use sherlock_ui::scroll::scroll;
use sherlock_ui::texts::{self as all_texts, evidence as t};
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message, TransferMessage};
use crate::transfer_queue::{Job, State};

fn send(message: TransferMessage) -> Message {
    Message::Transfers(message)
}

/// « Copie de « photo.jpg » vers « Documents » », or of « 3 éléments ».
fn title(job: &Job) -> String {
    let what = match job.sources.as_slice() {
        [one] => format!(
            "«\u{a0}{}\u{a0}»",
            one.file_name().unwrap_or_default().to_string_lossy()
        ),
        all => all_texts::items(all.len()),
    };
    let folder = job.dest.file_name().unwrap_or(job.dest.as_os_str());
    t::transfer(job.moving, &what, &folder.to_string_lossy())
}

fn small<'a>(content: impl Into<String>, tint: color::Color) -> Element<'a, Message> {
    ui::body(content.into())
        .size(typography::small_size())
        .color(tint)
        .wrapping(iced::widget::text::Wrapping::None)
        .into()
}

impl App {
    /// The list over the window, a press outside closing it; `None` while closed.
    pub(crate) fn transfers_layer(&self) -> Option<Element<'_, Message>> {
        if !self.transfers_open {
            return None;
        }
        let catcher = mouse_area(space().width(Length::Fill).height(Length::Fill))
            .on_press(send(TransferMessage::Toggle));
        let placed = container(opaque(self.transfers_panel()))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            // Under the title bar: its buttons stay within reach.
            .padding(Padding {
                top: metrics::TITLE_BAR_HEIGHT + more::TRANSFERS_MARGIN,
                right: more::TRANSFERS_MARGIN,
                bottom: metrics::STATUS_BAR_HEIGHT + more::TRANSFERS_MARGIN,
                left: more::TRANSFERS_MARGIN,
            });
        Some(stack![opaque(catcher), placed].into())
    }

    fn transfers_panel(&self) -> Element<'_, Message> {
        let finished = self.queue.jobs.iter().any(Job::finished);
        let header = row![
            ui::body(t::TRANSFERS.get()).font(typography::ui_semibold()),
            space::horizontal(),
        ]
        .push(finished.then(|| {
            ui::secondary_button(
                t::CLEAR_FINISHED.get(),
                Some(send(TransferMessage::ClearFinished)),
            )
        }))
        .align_y(Alignment::Center)
        .height(metrics::FIELD_HEIGHT);
        let body: Element<'_, Message> = if self.queue.jobs.is_empty() {
            small(t::TRANSFERS_NONE.get(), color::palette().text_tertiary)
        } else {
            let rows = self.queue.jobs.iter().enumerate().flat_map(|(i, job)| {
                let line = (i > 0).then(ui::divider);
                line.into_iter().chain([transfer_row(job)])
            });
            container(scroll(
                Column::with_children(rows).spacing(metrics::GAP_ROW),
            ))
            .max_height(more::TRANSFERS_MAX_HEIGHT)
            .into()
        };
        ui::floating_panel(
            column![header, body].spacing(metrics::GAP_ROW),
            more::TRANSFERS_WIDTH,
        )
    }
}

/// One transfer: its title and state, its bar while under way, what went wrong, its buttons.
fn transfer_row(job: &Job) -> Element<'_, Message> {
    let palette = color::palette();
    let fraction = job.progress.fraction();
    let paused = job.progress.paused();
    let state = match &job.state {
        State::Running if paused => t::TRANSFER_PAUSED.get().to_owned(),
        // A rename has no bytes to count.
        State::Running if job.is_instant() => t::TRANSFER_RUNNING.get().to_owned(),
        State::Running => {
            sherlock_ui::strings::percent((fraction * 100.0).round().clamp(0.0, 100.0) as u8)
        }
        State::Waiting => t::TRANSFER_WAITING.get().to_owned(),
        State::Done => t::TRANSFER_DONE.get().to_owned(),
        State::Stopped => t::TRANSFER_STOPPED.get().to_owned(),
        State::Failed(_) => t::TRANSFER_FAILED.get().to_owned(),
        State::Interrupted => t::TRANSFER_INTERRUPTED.get().to_owned(),
    };
    let state_tint = match job.state {
        State::Failed(_) => palette.salmon_text,
        _ => palette.text_tertiary,
    };
    let top = row![
        ellipsis(title(job)).width(Length::Fill),
        small(state, state_tint),
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center);
    let mut rows = Column::new().push(top).spacing(metrics::GAP_ICON);
    let instant = job.is_instant();
    if instant && matches!(job.state, State::Waiting | State::Running) {
        rows = rows.push(small(t::TRANSFER_INSTANT.get(), palette.text_tertiary));
    }
    if job.state == State::Running && !instant {
        let done = job.progress.done.load(std::sync::atomic::Ordering::Relaxed);
        let total = job
            .progress
            .total
            .load(std::sync::atomic::Ordering::Relaxed);
        rows = rows
            .push(ui::progress_bar(fraction))
            .push(small(t::transfer_bytes(done, total), palette.text_tertiary));
    }
    if let State::Failed(error) = &job.state {
        rows = rows.push(
            ui::body(error.as_str())
                .size(typography::small_size())
                .color(palette.salmon_text),
        );
    }
    let id = job.id;
    let button = |label: &'static str, message| ui::secondary_button(label, Some(send(message)));
    let buttons: Vec<Element<'_, Message>> = match job.state {
        // Renamed at once: nothing to pause.
        State::Running if instant => {
            vec![button(t::CANCEL.get(), TransferMessage::Cancel(id)).into()]
        }
        State::Running => vec![
            match paused {
                true => button(t::RESUME.get(), TransferMessage::Pause(id, false)),
                false => button(t::PAUSE.get(), TransferMessage::Pause(id, true)),
            }
            .into(),
            button(t::CANCEL.get(), TransferMessage::Cancel(id)).into(),
        ],
        State::Interrupted => vec![
            button(t::ABANDON.get(), TransferMessage::Remove(id)).into(),
            button(t::RESUME.get(), TransferMessage::Retry(id)).into(),
        ],
        State::Waiting => vec![button(t::CANCEL.get(), TransferMessage::Cancel(id)).into()],
        State::Failed(_) | State::Stopped => vec![
            button(t::REMOVE_TRANSFER.get(), TransferMessage::Remove(id)).into(),
            button(t::RETRY.get(), TransferMessage::Retry(id)).into(),
        ],
        State::Done => vec![button(t::REMOVE_TRANSFER.get(), TransferMessage::Remove(id)).into()],
    };
    let actions = row![space::horizontal()]
        .extend(buttons)
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
    rows.push(actions).into()
}
