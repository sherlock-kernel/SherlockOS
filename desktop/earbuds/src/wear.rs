//! Wear detection (ADR 0073, lot EB-05): when an earbud leaves an ear the playback pauses, and
//! when it is back it resumes. This module only decides; `playback` finds the players and acts.
//!
//! The rules: the number of earbuds in an ear falling pauses (from 2 to 1, or from 1 to 0); it
//! coming back to what it was resumes what was paused, within `RESUME_WITHIN`. Both earbuds put
//! in the case forget the pause: the user is done listening. The first report of a channel
//! (no state before) decides nothing: earbuds already out when they connect pause nothing.

use std::time::{Duration, Instant};

use crate::model::{Placement, Wear};

/// Past this long out of the ear, the earbud put back resumes nothing: the user has moved on.
pub const RESUME_WITHIN: Duration = Duration::from_secs(5 * 60);

/// What the change of wear asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Nothing,
    /// Pause the players whose sound goes to the earbuds.
    Pause,
    /// Resume the players paused for these earbuds, those still paused.
    Resume,
    /// Forget the players paused: they will not be resumed.
    Forget,
}

/// The pause under way for one pair: how many earbuds were in an ear before, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pause {
    pub worn: u8,
    pub at: Instant,
}

/// One pair's wear detection: the pause it made, if any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detection {
    pub pause: Option<Pause>,
}

impl Detection {
    /// The wear went from `before` to `after` at `now`: what to do. The detection keeps the
    /// pause it asks until it resumes or forgets it.
    pub fn change(&mut self, before: Option<Wear>, after: Wear, now: Instant) -> Decision {
        let Some(before) = before else {
            return Decision::Nothing;
        };
        let (was, is) = (before.in_ears(), after.in_ears());
        let in_case = after.primary == Placement::InCase && after.secondary == Placement::InCase;
        if let Some(pause) = self.pause {
            if now.saturating_duration_since(pause.at) > RESUME_WITHIN || in_case {
                self.pause = None;
                return Decision::Forget;
            }
            if is >= pause.worn {
                self.pause = None;
                return Decision::Resume;
            }
            return Decision::Nothing;
        }
        if is < was {
            self.pause = Some(Pause { worn: was, at: now });
            return Decision::Pause;
        }
        Decision::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: Placement = Placement::InEar;
    const OUT: Placement = Placement::OutOfEar;
    const CASE: Placement = Placement::InCase;

    fn wear(primary: Placement, secondary: Placement) -> Wear {
        Wear { primary, secondary }
    }

    #[test]
    fn one_earbud_out_pauses_and_back_resumes() {
        let mut d = Detection::default();
        let t = Instant::now();
        assert_eq!(d.change(None, wear(IN, IN), t), Decision::Nothing);
        assert_eq!(
            d.change(Some(wear(IN, IN)), wear(IN, OUT), t),
            Decision::Pause
        );
        // The other one out too: still the same pause.
        assert_eq!(
            d.change(Some(wear(IN, OUT)), wear(OUT, OUT), t),
            Decision::Nothing
        );
        assert_eq!(
            d.change(Some(wear(OUT, OUT)), wear(IN, OUT), t),
            Decision::Nothing
        );
        assert_eq!(
            d.change(Some(wear(IN, OUT)), wear(IN, IN), t),
            Decision::Resume
        );
        assert_eq!(d.pause, None);
    }

    #[test]
    fn a_single_earbud_worn_pauses_and_resumes_alone() {
        let mut d = Detection::default();
        let t = Instant::now();
        assert_eq!(
            d.change(Some(wear(IN, CASE)), wear(OUT, CASE), t),
            Decision::Pause
        );
        assert_eq!(
            d.change(Some(wear(OUT, CASE)), wear(IN, CASE), t),
            Decision::Resume
        );
    }

    #[test]
    fn nothing_is_resumed_late_or_once_both_are_in_the_case() {
        let mut d = Detection::default();
        let t = Instant::now();
        assert_eq!(
            d.change(Some(wear(IN, IN)), wear(OUT, IN), t),
            Decision::Pause
        );
        let late = t + RESUME_WITHIN + Duration::from_secs(1);
        assert_eq!(
            d.change(Some(wear(OUT, IN)), wear(IN, IN), late),
            Decision::Forget
        );
        assert_eq!(
            d.change(Some(wear(IN, IN)), wear(OUT, OUT), t),
            Decision::Pause
        );
        assert_eq!(
            d.change(Some(wear(OUT, OUT)), wear(CASE, CASE), t),
            Decision::Forget
        );
        assert_eq!(
            d.change(Some(wear(CASE, CASE)), wear(IN, IN), t),
            Decision::Nothing
        );
    }

    #[test]
    fn earbuds_put_in_pause_nothing() {
        let mut d = Detection::default();
        let t = Instant::now();
        assert_eq!(
            d.change(Some(wear(OUT, OUT)), wear(IN, OUT), t),
            Decision::Nothing
        );
        assert_eq!(
            d.change(Some(wear(IN, OUT)), wear(IN, IN), t),
            Decision::Nothing
        );
    }
}
