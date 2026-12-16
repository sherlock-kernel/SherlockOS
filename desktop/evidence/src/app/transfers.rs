//! The queue of transfers on the application's side (lot E-40): a paste, a drop or F6 asks a
//! copy or a move, which waits its turn (`transfer_queue`); the one under way shows its bar in
//! the status bar as before, and « Transferts » lists them all, with pause, resume, calling
//! off, and another try for one that failed.

use std::path::PathBuf;

use iced::Task;

use super::{App, Message, Notice, Outcome, Recorded, Undoable, done, made};
use crate::transfer_queue::Job;

#[derive(Debug, Clone)]
pub enum TransferMessage {
    /// « Transferts » in the status bar or the menu, Ctrl+J: the list opens or closes.
    Toggle,
    Pause(u64, bool),
    Cancel(u64),
    Retry(u64),
    Remove(u64),
    ClearFinished,
    /// A transfer is over: its number, its outcome, and its step for Ctrl+Z.
    Over(u64, Outcome, Option<Undoable>),
}

impl App {
    /// Copies or moves `sources` into `dest`: after the transfers asked before.
    pub(super) fn transfer(
        &mut self,
        sources: Vec<PathBuf>,
        dest: PathBuf,
        moving: bool,
        taken: crate::transfer_job::Taken,
    ) -> Task<Message> {
        let id = self.queue.push(sources, dest, moving, taken);
        tracing::info!(id, waiting = self.queue.active(), "a transfer in the queue");
        self.start_transfers()
    }

    /// The next transfer starts, when none is under way.
    fn start_transfers(&mut self) -> Task<Message> {
        match self.queue.start_next() {
            Some(job) => self.run_job(job),
            None => Task::none(),
        }
    }

    /// Runs `job` off the interface thread; its bar is the status bar's.
    fn run_job(&mut self, job: Job) -> Task<Message> {
        let Job {
            id,
            sources,
            dest,
            moving,
            taken,
            progress,
            ..
        } = job;
        self.progress = Some(progress.clone());
        let trash = self.config.trash.clone();
        let text = if moving {
            sherlock_ui::texts::evidence::moving(sources.len())
        } else {
            sherlock_ui::texts::evidence::copying(sources.len())
        };
        self.busy += 1;
        self.notice = Some(Notice { text, error: false });
        Task::perform(
            async move {
                // Kept for Ctrl+Z (E-10): a move goes back, a copy goes to the trash.
                let result = if moving {
                    crate::transfer_job::move_(&sources, &dest, taken, trash.as_ref(), progress)
                        .and_then(|report| {
                            let step = crate::undo::moved(&report);
                            let (text, select) = done(report)?;
                            Ok((text, select, Some(step)))
                        })
                } else {
                    crate::transfer_job::copy(&sources, &dest, taken, trash.as_ref(), progress)
                        .and_then(made)
                };
                match result {
                    Ok((text, select, step)) => (Ok((text, select)), step),
                    Err(error) => {
                        tracing::warn!(%error, "transfer failed");
                        (Err(error.to_string()), None)
                    }
                }
            },
            move |(outcome, step)| Message::Transfers(TransferMessage::Over(id, outcome, step)),
        )
    }

    pub(super) fn transfer_message(&mut self, message: TransferMessage) -> Task<Message> {
        match message {
            TransferMessage::Toggle => self.transfers_open = !self.transfers_open,
            TransferMessage::Pause(id, paused) => self.queue.pause(id, paused),
            TransferMessage::Cancel(id) => self.queue.cancel(id),
            TransferMessage::Retry(id) => {
                self.queue.retry(id);
                return self.start_transfers();
            }
            TransferMessage::Remove(id) => self.queue.remove(id),
            TransferMessage::ClearFinished => self.queue.clear_finished(),
            TransferMessage::Over(id, outcome, step) => {
                self.queue
                    .finish(id, outcome.as_ref().map(|_| ()).map_err(Clone::clone));
                // The listing, the history and the notice as any operation (`Stepped`), then
                // the next transfer.
                let over = self.handle(Message::Stepped(outcome, step, Recorded::Done));
                return Task::batch([over, self.start_transfers()]);
            }
        }
        Task::none()
    }
}
