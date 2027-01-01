//! Applications that want to know when the user is away (`ext-idle-notify-v1`, lot Q-332):
//! Discord shows « Absent », a chat stops marking messages as read.
//!
//! They hear the same inactivity as the lock: every input that puts the lock off
//! (`State::note_input`) says the user is back, and what keeps the session awake
//! (`State::idle_inhibited`: a visible video, a game, logind) keeps them from being away. A
//! client may ask to ignore the latter (`get_input_idle_notification`, version 2): it then
//! hears the inputs alone.

use std::time::Duration;

use smithay::{
    delegate_idle_notify,
    reexports::{
        calloop::{
            LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        wayland_server::DisplayHandle,
    },
    wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState},
};

use crate::State;

/// How often what keeps the session awake is looked at: a window hidden or shown, or a cookie
/// of the bus, says nothing by itself.
const CHECK: Duration = Duration::from_secs(1);
/// An input tells the clients at most this often: a mouse of 1000 Hz would otherwise arm each
/// client's timer a thousand times a second.
const TELL_EVERY: Duration = Duration::from_millis(100);

/// What the clients are told.
pub(crate) struct IdleNotify {
    notifier: IdleNotifierState<State>,
    /// When an input was last told, from startup.
    told: Option<Duration>,
}

impl IdleNotify {
    pub(crate) fn new(dh: &DisplayHandle, handle: &LoopHandle<'static, State>) -> Self {
        let inserted = handle.insert_source(Timer::from_duration(CHECK), |_, _, state| {
            state.follow_idle_inhibitors();
            TimeoutAction::ToDuration(CHECK)
        });
        if let Err(err) = inserted {
            tracing::warn!("idle notifications: {}: videos are not followed", err.error);
        }
        Self {
            notifier: IdleNotifierState::new(dh, handle.clone()),
            told: None,
        }
    }
}

/// An input at `now` is told, the last one told at `told`.
fn tells(told: Option<Duration>, now: Duration) -> bool {
    told.is_none_or(|told| now.saturating_sub(told) >= TELL_EVERY)
}

impl State {
    /// An input happened: who waits for the user's absence waits again, who was told of it
    /// hears the user is back.
    pub(crate) fn notify_idle_activity(&mut self) {
        let now = self.now();
        if tells(self.idle_notify.told, now) {
            self.idle_notify.told = Some(now);
            self.idle_notify.notifier.notify_activity(&self.seat);
        }
    }

    fn follow_idle_inhibitors(&mut self) {
        let inhibited = self.idle_inhibited();
        self.idle_notify.notifier.set_is_inhibited(inhibited);
    }
}

impl IdleNotifierHandler for State {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle_notify.notifier
    }
}

delegate_idle_notify!(State);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fast_mouse_is_told_ten_times_a_second() {
        let ms = Duration::from_millis;
        assert!(tells(None, ms(0)));
        assert!(!tells(Some(ms(1000)), ms(1001)));
        assert!(!tells(Some(ms(1000)), ms(1099)));
        assert!(tells(Some(ms(1000)), ms(1100)));
    }
}
