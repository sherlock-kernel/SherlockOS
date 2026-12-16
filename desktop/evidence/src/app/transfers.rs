//! The queue of transfers on the application's side (lot E-40): a paste, a drop or F6 asks a
//! copy or a move, which waits its turn (`transfer_queue`); the one under way shows its bar in
//! the status bar as before, and « Transferts » lists them all, with pause, resume, calling
//! off, and another try for one that failed. Tried again, a transfer goes on after what it
//! did; the ones left unfinished are kept in a file and offered again at the next start
//! (lot E-44, `transfer_saved`).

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
        // A move on one disk is a rename, instant: said in the list, no « Pause » (lot E-44).
        // Known here for local folders only: a server is not asked on the interface's thread.
        let instant = moving
            && !sources
                .iter()
                .chain([&dest])
                .any(|p| crate::remote::is_remote(p))
            && !crate::transfer_job::crosses_disks(&sources, &dest);
        let id = self.queue.push(sources, dest, moving, taken);
        if let Some(job) = self.queue.get_mut(id) {
            job.instant = instant;
        }
        tracing::info!(id, waiting = self.queue.active(), "a transfer in the queue");
        let start = self.start_transfers();
        Task::batch([start, self.save_transfers()])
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
        let left = job.left(false).to_vec();
        let Job {
            id,
            dest,
            moving,
            taken,
            progress,
            resumed,
            partial,
            ..
        } = job;
        self.progress = Some(progress.clone());
        let trash = self.config.trash.clone();
        let text = if moving {
            sherlock_ui::texts::evidence::moving(left.len())
        } else {
            sherlock_ui::texts::evidence::copying(left.len())
        };
        self.busy += 1;
        self.notice = Some(Notice { text, error: false });
        Task::perform(
            async move {
                // Tried again (lot E-44): the half-written item of a copy cut by Evidence
                // closing goes to the trash; the items a move carried already are passed over.
                if let Some(partial) = &partial
                    && let Err(error) =
                        crate::transfer_job::discard_partial(partial, trash.as_ref())
                {
                    tracing::warn!(%error, "the half-written item stays");
                }
                let sources: Vec<PathBuf> = match resumed && moving {
                    true => left
                        .into_iter()
                        .filter(|s| !crate::transfer_job::moved_already(s, &dest))
                        .collect(),
                    false => left,
                };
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
        let task = match message {
            TransferMessage::Toggle => {
                self.transfers_open = !self.transfers_open;
                return Task::none();
            }
            TransferMessage::Pause(id, paused) => {
                self.queue.pause(id, paused);
                return Task::none();
            }
            TransferMessage::Cancel(id) => {
                self.queue.cancel(id);
                Task::none()
            }
            // « Réessayer », and « Reprendre » for one left from last time.
            TransferMessage::Retry(id) => {
                self.queue.retry(id);
                self.start_transfers()
            }
            // « Retirer », and « Abandonner » for one left from last time.
            TransferMessage::Remove(id) => {
                self.queue.remove(id);
                Task::none()
            }
            TransferMessage::ClearFinished => {
                self.queue.clear_finished();
                Task::none()
            }
            TransferMessage::Over(id, outcome, step) => {
                self.queue
                    .finish(id, outcome.as_ref().map(|_| ()).map_err(Clone::clone));
                // The listing, the history and the notice as any operation (`Stepped`), then
                // the next transfer.
                let over = self.handle(Message::Stepped(outcome, step, Recorded::Done));
                Task::batch([over, self.start_transfers()])
            }
        };
        Task::batch([task, self.save_transfers()])
    }

    /// The transfers left from last time, read at start (lot E-44): offered again, the list
    /// open to say so.
    pub(crate) fn restore_transfers(&mut self, path: PathBuf) {
        let saved = crate::transfer_saved::read(&path);
        if !saved.is_empty() {
            tracing::info!(count = saved.len(), "transfers left from last time");
            for one in saved {
                self.queue.restore(one);
            }
            self.transfers_open = true;
        }
        self.transfers_file = Some(path);
    }

    /// What is left to do, kept for the next start when it changed, off the interface thread.
    pub(super) fn save_transfers(&mut self) -> Task<Message> {
        let Some(path) = self.transfers_file.clone() else {
            return Task::none();
        };
        let text = crate::transfer_saved::to_text(&self.queue);
        if self.transfers_saved.as_ref() == Some(&text) {
            return Task::none();
        }
        self.transfers_saved = Some(text.clone());
        self.transfers_writes += 1;
        let number = self.transfers_writes;
        Task::perform(
            async move {
                if let Err(error) = crate::transfer_saved::write(&path, text.as_deref(), number) {
                    tracing::warn!(%error, "the transfers are not kept for the next start");
                }
            },
            |()| Message::Inert,
        )
    }

    /// While a transfer runs: what it handled kept for the next start, at most once a second,
    /// in case Evidence closes in the middle.
    pub(super) fn save_running_transfer(&mut self) -> Task<Message> {
        let Some(job) = self.queue.running() else {
            return Task::none();
        };
        let mark = (job.id, job.progress.items(), job.progress.current());
        if self.transfers_mark.as_ref() == Some(&mark)
            || self
                .transfers_saved_at
                .is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(1))
        {
            return Task::none();
        }
        self.transfers_mark = Some(mark);
        self.transfers_saved_at = Some(std::time::Instant::now());
        self.save_transfers()
    }
}
