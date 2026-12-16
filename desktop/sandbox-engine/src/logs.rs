//! A sandbox's journal (lot L-25): what its VM and its image's program wrote, as Podman keeps
//! it (`podman logs`), its output and its errors put back in order by their times.

use crate::engine::{Engine, container};
use crate::podman::{Failure, QUICK};

/// The lines of the journal read at most.
pub const TAIL: usize = 200;

/// A line of the journal: its time (« 22:01:02 »), its text, whether it went to the errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub at: String,
    pub text: String,
    pub error: bool,
}

/// The lines `podman logs --timestamps` wrote, on its output and its errors, in their order.
pub fn merge(out: &str, err: &str) -> Vec<(String, Line)> {
    let read = |text: &str, error: bool| -> Vec<(String, Line)> {
        text.lines()
            .filter(|line| !line.is_empty())
            .map(|line| {
                let (stamp, text) = line.split_once(' ').unwrap_or(("", line));
                let at = stamp.get(11..19).unwrap_or("").to_owned();
                let text = text.chars().take(2000).collect();
                (stamp.to_owned(), Line { at, text, error })
            })
            .collect()
    };
    let mut lines = read(out, false);
    lines.extend(read(err, true));
    // Stable: two lines of one time keep their stream's order.
    lines.sort_by(|a, b| a.0.cmp(&b.0));
    lines
}

impl Engine {
    /// The last `tail` lines of the sandbox's journal.
    pub fn logs(&self, name: &str, tail: usize) -> Result<Vec<Line>, Failure> {
        self.get(name)?;
        let tail = tail.to_string();
        let (out, err) = self.podman.output(
            &["logs", "--timestamps", "--tail", &tail, &container(name)],
            QUICK,
        )?;
        let lines = merge(&out, &err);
        let skip = lines.len().saturating_sub(tail.parse().unwrap_or(TAIL));
        Ok(lines.into_iter().skip(skip).map(|(_, line)| line).collect())
    }
}
