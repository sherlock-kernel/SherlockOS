//! The queue of transfers (lot E-40): copies and moves wait their turn and run one at a time,
//! each with its progress; one under way can be paused (between two chunks, in the middle of a
//! file too) and resumed, any can be called off, and one that failed or was stopped can be
//! tried again. What went wrong is kept in words. Tried again, a transfer goes on after the
//! items it handled already; the ones left when Evidence closed are offered again at its next
//! start (lot E-44, `transfer_saved`). No iced here.

use std::path::PathBuf;
use std::sync::Arc;

use crate::transfer_job::{Progress, Taken};

/// Where a transfer is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Waiting,
    Running,
    Done,
    /// What went wrong, as the user reads it.
    Failed(String),
    /// Called off by the user while under way.
    Stopped,
    /// Left unfinished when Evidence closed: offered again at its next start (lot E-44).
    Interrupted,
}

/// A copy or a move, with what it carries, where, and how taken names are handled.
#[derive(Debug, Clone)]
pub struct Job {
    pub id: u64,
    pub sources: Vec<PathBuf>,
    pub dest: PathBuf,
    pub moving: bool,
    pub taken: Taken,
    pub progress: Arc<Progress>,
    pub state: State,
    /// The first sources, handled already: tried again, the transfer starts after them.
    pub done_items: usize,
    /// A move on one disk, renamed at once: nothing to pause (lot E-44).
    pub instant: bool,
    /// Tried again or left from last time: a source moved already is passed over.
    pub resumed: bool,
    /// The item a copy was writing when Evidence closed: half-written, it goes to the trash
    /// before the copy goes on.
    pub partial: Option<PathBuf>,
}

impl Job {
    /// Over, one way or another: it can be taken out of the list.
    pub fn finished(&self) -> bool {
        matches!(self.state, State::Done | State::Failed(_) | State::Stopped)
    }

    /// It can be tried again.
    pub fn retryable(&self) -> bool {
        matches!(
            self.state,
            State::Failed(_) | State::Stopped | State::Interrupted
        )
    }

    /// The sources left to handle; under way (`running`), without the ones it handled so far.
    pub fn left(&self, running: bool) -> &[PathBuf] {
        let handled = match running {
            true => self.done_items + self.progress.items(),
            false => self.done_items,
        };
        &self.sources[handled.min(self.sources.len())..]
    }

    /// Renamed at once: neither its size nor a pause.
    pub fn is_instant(&self) -> bool {
        self.moving && (self.instant || self.progress.instant())
    }
}

/// The transfers asked, in their order.
#[derive(Debug, Default)]
pub struct Queue {
    pub jobs: Vec<Job>,
    next: u64,
}

impl Queue {
    /// A transfer asked: it waits its turn. Returns its number.
    pub fn push(
        &mut self,
        sources: Vec<PathBuf>,
        dest: PathBuf,
        moving: bool,
        taken: Taken,
    ) -> u64 {
        self.next += 1;
        self.jobs.push(Job {
            id: self.next,
            sources,
            dest,
            moving,
            taken,
            progress: Arc::new(Progress::default()),
            state: State::Waiting,
            done_items: 0,
            instant: false,
            resumed: false,
            partial: None,
        });
        self.next
    }

    /// A transfer left from last time, offered again: « Reprendre » or « Abandonner ».
    pub fn restore(&mut self, saved: crate::transfer_saved::Saved) -> u64 {
        let id = self.push(saved.sources, saved.dest, saved.moving, saved.taken);
        if let Some(job) = self.get_mut(id) {
            job.state = State::Interrupted;
            job.resumed = true;
            job.partial = saved.partial;
        }
        id
    }

    pub fn get(&self, id: u64) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    /// The transfer under way.
    pub fn running(&self) -> Option<&Job> {
        self.jobs.iter().find(|j| j.state == State::Running)
    }

    /// The next transfer to start, when none is under way: the first waiting, now running.
    pub fn start_next(&mut self) -> Option<Job> {
        if self.running().is_some() {
            return None;
        }
        let job = self.jobs.iter_mut().find(|j| j.state == State::Waiting)?;
        job.state = State::Running;
        Some(job.clone())
    }

    /// The transfer `id` ended: done, stopped by the user, or failed with `error`.
    pub fn finish(&mut self, id: u64, outcome: Result<(), String>) {
        let Some(job) = self.get_mut(id) else {
            return;
        };
        job.progress.set_paused(false);
        // Stopped or failed, the copy removed what it was writing; the items handled are
        // passed over next time.
        job.partial = None;
        if outcome.is_err() {
            job.done_items = (job.done_items + job.progress.items()).min(job.sources.len());
        }
        job.state = match outcome {
            Ok(()) => State::Done,
            Err(_) if job.progress.stopped() => State::Stopped,
            Err(error) => State::Failed(error),
        };
    }

    /// Pauses the transfer under way, or lets it go on.
    pub fn pause(&mut self, id: u64, paused: bool) {
        if let Some(job) = self.get_mut(id).filter(|j| j.state == State::Running) {
            job.progress.set_paused(paused);
        }
    }

    /// Calls the transfer off: one waiting leaves the list, one under way stops at its next
    /// chunk (what it was writing is removed, `transfer_job`).
    pub fn cancel(&mut self, id: u64) {
        match self.get(id).map(|j| j.state.clone()) {
            Some(State::Waiting) => self.jobs.retain(|j| j.id != id),
            Some(State::Running) => {
                if let Some(job) = self.get_mut(id) {
                    job.progress.set_paused(false);
                    job.progress.stop();
                }
            }
            _ => {}
        }
    }

    /// A transfer failed, stopped or left from last time waits its turn again, after the
    /// items it handled already (lot E-44).
    pub fn retry(&mut self, id: u64) {
        if let Some(job) = self.get_mut(id).filter(|j| j.retryable()) {
            job.progress = Arc::new(Progress::default());
            job.state = State::Waiting;
            job.resumed = true;
        }
    }

    /// Takes a transfer that is over out of the list, or one left from last time given up
    /// (« Abandonner »).
    pub fn remove(&mut self, id: u64) {
        self.jobs
            .retain(|j| j.id != id || !(j.finished() || j.state == State::Interrupted));
    }

    /// Takes every transfer that is over out of the list.
    pub fn clear_finished(&mut self) {
        self.jobs.retain(|j| !j.finished());
    }

    /// The transfers not over yet, not counting the ones left from last time.
    pub fn active(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| !j.finished() && j.state != State::Interrupted)
            .count()
    }

    /// The transfers that failed, to be said.
    pub fn failed(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| matches!(j.state, State::Failed(_)))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue_of(count: usize) -> (Queue, Vec<u64>) {
        let mut queue = Queue::default();
        let ids = (0..count)
            .map(|i| {
                queue.push(
                    vec![PathBuf::from(format!("/a/{i}"))],
                    PathBuf::from("/b"),
                    false,
                    Taken::KeepBoth,
                )
            })
            .collect();
        (queue, ids)
    }

    #[test]
    fn transfers_run_one_at_a_time_in_their_order() {
        let (mut queue, ids) = queue_of(3);
        assert_eq!(queue.start_next().map(|j| j.id), Some(ids[0]));
        assert!(queue.start_next().is_none(), "one at a time");
        queue.finish(ids[0], Ok(()));
        assert_eq!(queue.get(ids[0]).unwrap().state, State::Done);
        assert_eq!(queue.start_next().map(|j| j.id), Some(ids[1]));
        queue.finish(ids[1], Err("Le serveur ne répond plus.".into()));
        assert_eq!(
            queue.get(ids[1]).unwrap().state,
            State::Failed("Le serveur ne répond plus.".into())
        );
        assert_eq!((queue.active(), queue.failed()), (1, 1));
        assert_eq!(queue.start_next().map(|j| j.id), Some(ids[2]));
    }

    #[test]
    fn a_transfer_is_paused_called_off_and_tried_again() {
        let (mut queue, ids) = queue_of(3);
        let running = queue.start_next().expect("the first");
        queue.pause(ids[0], true);
        assert!(running.progress.paused());
        // Paused only under way.
        queue.pause(ids[1], true);
        assert!(!queue.get(ids[1]).unwrap().progress.paused());
        // Called off: a waiting one leaves, the one under way stops and ends « Arrêté ».
        queue.cancel(ids[1]);
        assert!(queue.get(ids[1]).is_none());
        queue.cancel(ids[0]);
        assert!(running.progress.stopped() && !running.progress.paused());
        queue.finish(ids[0], Err("Interrompu".into()));
        assert_eq!(queue.get(ids[0]).unwrap().state, State::Stopped);
        // Tried again: waiting in its place, with a fresh progress.
        queue.retry(ids[0]);
        let job = queue.get(ids[0]).unwrap();
        assert!(job.state == State::Waiting && !job.progress.stopped());
        assert_eq!(queue.start_next().map(|j| j.id), Some(ids[0]));
        queue.finish(ids[0], Ok(()));
        queue.retry(ids[0]);
        assert_eq!(
            queue.get(ids[0]).unwrap().state,
            State::Done,
            "done stays done"
        );
        queue.clear_finished();
        assert_eq!(queue.jobs.len(), 1);
        queue.remove(ids[2]);
        assert_eq!(queue.jobs.len(), 1, "only a finished one is taken out");
    }
    /// Lot E-44: a move that failed after its first item goes on after it; one left from
    /// last time is offered again, then given up or resumed, never counted as under way.
    #[test]
    fn a_transfer_goes_on_after_what_it_did() {
        let tmp = crate::testing::TempDir::new("queue-resume");
        let (src, dest) = (tmp.path().join("src"), tmp.path().join("dest"));
        std::fs::create_dir_all(&src).expect("folder");
        std::fs::create_dir_all(&dest).expect("folder");
        std::fs::write(src.join("a"), "a").expect("write");
        let sources = vec![src.join("a"), src.join("b"), src.join("c")];
        let mut queue = Queue::default();
        let id = queue.push(sources.clone(), dest.clone(), true, Taken::KeepBoth);
        let job = queue.start_next().expect("started");
        let outcome = crate::transfer_job::move_(
            job.left(false),
            &dest,
            job.taken,
            None,
            job.progress.clone(),
        );
        assert!(outcome.is_err(), "b is not there");
        assert!(dest.join("a").exists());
        queue.finish(id, outcome.map(|_| ()).map_err(|e| e.to_string()));
        let job = queue.get(id).expect("there");
        assert_eq!(job.left(false), &sources[1..]);
        // There now: tried again, it goes on with b and c, and a is not asked for again.
        std::fs::write(src.join("b"), "b").expect("write");
        std::fs::write(src.join("c"), "c").expect("write");
        queue.retry(id);
        let job = queue.start_next().expect("again");
        assert!(job.resumed && job.progress.items() == 0);
        crate::transfer_job::move_(
            job.left(false),
            &dest,
            job.taken,
            None,
            job.progress.clone(),
        )
        .expect("moved");
        queue.finish(id, Ok(()));
        assert_eq!(queue.get(id).map(|j| j.state.clone()), Some(State::Done));
        assert_eq!(std::fs::read_dir(&dest).expect("list").count(), 3);

        // Left from last time: offered, not under way, given up or resumed.
        let saved = |name: &str| crate::transfer_saved::Saved {
            sources: vec![PathBuf::from(format!("/a/{name}"))],
            dest: PathBuf::from("/b"),
            moving: false,
            taken: Taken::Skip,
            partial: Some(PathBuf::from(format!("/b/{name}"))),
        };
        let mut queue = Queue::default();
        let (kept, dropped) = (queue.restore(saved("x")), queue.restore(saved("y")));
        let job = queue.get(kept).expect("there");
        assert!(job.state == State::Interrupted && job.resumed && job.partial.is_some());
        assert_eq!(queue.active(), 0);
        assert!(queue.start_next().is_none(), "nothing starts by itself");
        queue.clear_finished();
        assert_eq!(queue.jobs.len(), 2, "not cleared with the finished ones");
        queue.remove(dropped);
        queue.retry(kept);
        assert_eq!(queue.start_next().map(|j| j.id), Some(kept));
        assert_eq!(queue.jobs.len(), 1);
    }
}
