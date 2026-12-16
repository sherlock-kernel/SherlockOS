//! The bar's watchdog (lot Q-300): a bar whose process runs but that shows nothing on a lit
//! screen for `PATIENCE` is stopped, and the session starts it again (`keep` in
//! `sherlockos-session`, ADR 0005).
//!
//! The bar is the process of a client of the shell socket named `bar` (`/proc/<pid>/comm`), or
//! the client that created a layer surface of namespace `bar`. It shows something when one of
//! its `bar` surfaces has a buffer on a screen of the space. Nothing is judged while no screen
//! is lit, while the screens are dark, or on the login screen: the bar then has nowhere to show.
//! Its surface gone (closed, never configured, forgotten) and its process still there: stopped
//! too, which is the case the watchdog is for. Only a process named `bar` is ever signalled.

use std::time::Duration;

use smithay::reexports::{
    calloop::{
        RegistrationToken,
        timer::{TimeoutAction, Timer},
    },
    wayland_server::{Client, Resource, backend::ClientId},
};

use crate::{State, layer::has_content};

/// How long the bar may show nothing on a lit screen. Its first frame takes well under a
/// second, even with a Vulkan driver that starts slowly.
pub const PATIENCE: Duration = Duration::from_secs(15);

/// How often the bar is looked at.
pub const CHECK_EVERY: Duration = Duration::from_secs(2);

/// The process name of the bar (`desktop/bar`'s binary).
pub const PROCESS: &str = "bar";

/// Stops the process `pid`; whether a signal was sent.
pub type Stopper = Box<dyn FnMut(i32) -> bool>;

/// The bars watched, and how they are stopped.
pub struct Watchdog {
    patience: Duration,
    watched: Vec<Watched>,
    stopper: Stopper,
    timer: Option<RegistrationToken>,
}

impl Default for Watchdog {
    fn default() -> Self {
        Self {
            patience: PATIENCE,
            watched: Vec::new(),
            stopper: Box::new(stop_bar),
            timer: None,
        }
    }
}

/// A client of the bar: since when it shows nothing on a lit screen.
struct Watched {
    client: Client,
    pid: i32,
    since: Option<Duration>,
}

/// What the watchdog does with a bar at `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// It shows, or there is nowhere to show: nothing to wait for.
    Fine,
    /// Nothing shown since `since`, still within the patience.
    Waiting { since: Duration },
    /// Nothing shown for the whole patience: stopped.
    Stop { since: Duration },
}

/// The verdict on a bar at `now` that shows nothing since `since` (if it does not show), the
/// screens being `lit` or not.
pub fn verdict(
    shown: bool,
    lit: bool,
    since: Option<Duration>,
    now: Duration,
    patience: Duration,
) -> Verdict {
    if shown || !lit {
        return Verdict::Fine;
    }
    let since = since.unwrap_or(now);
    if now.saturating_sub(since) >= patience {
        Verdict::Stop { since }
    } else {
        Verdict::Waiting { since }
    }
}

/// The name of the process `pid` (`/proc/<pid>/comm`), if it can be read.
pub fn process_name(pid: i32) -> Option<String> {
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    Some(comm.trim_end().to_owned())
}

/// Sends SIGTERM to `pid` if it is a process named `bar`, never to the compositor or to
/// process 1.
fn stop_bar(pid: i32) -> bool {
    if pid <= 1 || u32::try_from(pid).ok() == Some(std::process::id()) {
        return false;
    }
    if process_name(pid).as_deref() != Some(PROCESS) {
        tracing::warn!(pid, "bar watchdog: the process is not the bar, left alone");
        return false;
    }
    let Some(process) = rustix::process::Pid::from_raw(pid) else {
        return false;
    };
    match rustix::process::kill_process(process, rustix::process::Signal::TERM) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(pid, %error, "bar watchdog: cannot stop the bar");
            false
        }
    }
}

impl State {
    /// Watches `client` as a bar (lot Q-300), once.
    pub(crate) fn watch_bar_client(&mut self, client: &Client) {
        let id = client.id();
        if self
            .bar_watchdog
            .watched
            .iter()
            .any(|w| w.client.id() == id)
        {
            return;
        }
        let Ok(credentials) = client.get_credentials(&self.display_handle) else {
            return;
        };
        tracing::info!(pid = credentials.pid, "bar watchdog: the bar is watched");
        self.bar_watchdog.watched.push(Watched {
            client: client.clone(),
            pid: credentials.pid,
            since: None,
        });
        self.start_bar_watchdog();
    }

    /// A client of the shell socket connected: watched if its process is the bar.
    pub(crate) fn shell_client_connected(&mut self, client: &Client) {
        let Ok(credentials) = client.get_credentials(&self.display_handle) else {
            return;
        };
        if process_name(credentials.pid).as_deref() == Some(PROCESS) {
            self.watch_bar_client(client);
        }
    }

    fn start_bar_watchdog(&mut self) {
        if self.bar_watchdog.timer.is_some() {
            return;
        }
        let timer = Timer::from_duration(CHECK_EVERY);
        let token = self.loop_handle.insert_source(timer, |_, _, state| {
            state.check_bar();
            TimeoutAction::ToDuration(CHECK_EVERY)
        });
        match token {
            Ok(token) => self.bar_watchdog.timer = Some(token),
            Err(err) => tracing::warn!("bar watchdog: no timer: {}", err.error),
        }
    }

    /// Whether a `bar` surface of `client` has a buffer on a screen of the space.
    fn bar_shown_by(&self, client: &ClientId) -> bool {
        self.space.outputs().any(|output| {
            smithay::desktop::layer_map_for_output(output)
                .layers()
                .any(|layer| {
                    let surface = layer.wl_surface();
                    layer.namespace() == PROCESS
                        && surface.client().is_some_and(|c| &c.id() == client)
                        && has_content(surface)
                })
        })
    }

    /// Looks at the bars watched: one that showed nothing on a lit screen for the whole
    /// patience is stopped, with a line in the log. Every `CHECK_EVERY`; the tests call it.
    pub fn check_bar(&mut self) {
        let now = self.now();
        let lit = self.space.outputs().next().is_some() && !self.screens_dark() && !self.greeter;
        let dh = self.display_handle.clone();
        // A bar that left: the session starts it again, and the new one is watched anew.
        self.bar_watchdog
            .watched
            .retain(|w| w.client.get_credentials(&dh).is_ok());
        let patience = self.bar_watchdog.patience;
        let mut stopped = Vec::new();
        for i in 0..self.bar_watchdog.watched.len() {
            let (id, pid, since) = {
                let w = &self.bar_watchdog.watched[i];
                (w.client.id(), w.pid, w.since)
            };
            let shown = self.bar_shown_by(&id);
            match verdict(shown, lit, since, now, patience) {
                Verdict::Fine => self.bar_watchdog.watched[i].since = None,
                Verdict::Waiting { since: from } => {
                    if since.is_none() {
                        tracing::info!(
                            pid,
                            "bar watchdog: the bar shows nothing on a lit screen, waiting"
                        );
                    }
                    self.bar_watchdog.watched[i].since = Some(from);
                }
                Verdict::Stop { since: from } => {
                    let seconds = now.saturating_sub(from).as_secs();
                    let surfaces = self.bar_surface_count(&id);
                    tracing::warn!(
                        pid,
                        seconds,
                        surfaces,
                        "bar watchdog: the bar has shown nothing on a lit screen: stopped, \
                         the session starts it again"
                    );
                    if !(self.bar_watchdog.stopper)(pid) {
                        tracing::warn!(pid, "bar watchdog: no signal sent");
                    }
                    stopped.push(id);
                }
            }
        }
        // Not stopped twice: a process that outlives the signal is watched again when it
        // creates a new surface.
        self.bar_watchdog
            .watched
            .retain(|w| !stopped.contains(&w.client.id()));
    }

    /// The `bar` surfaces of `client` the compositor knows, shown or not: in the log line of a
    /// bar stopped, to tell a surface lost from one that never drew.
    fn bar_surface_count(&self, client: &ClientId) -> usize {
        let mine = |layer: &smithay::desktop::LayerSurface| {
            layer.namespace() == PROCESS
                && layer
                    .wl_surface()
                    .client()
                    .is_some_and(|c| &c.id() == client)
        };
        let mapped: usize = self
            .space
            .outputs()
            .map(|o| {
                smithay::desktop::layer_map_for_output(o)
                    .layers()
                    .filter(|l| mine(l))
                    .count()
            })
            .sum();
        let waiting = self.unmapped_layers.iter().filter(|(l, _)| mine(l)).count();
        let parked = self.parked_layers.iter().filter(|l| mine(l)).count();
        mapped + waiting + parked
    }

    /// How the bar is stopped, and after how long: for the tests, which watch a client of
    /// their own process.
    pub fn set_bar_watchdog(&mut self, patience: Duration, stopper: Stopper) {
        self.bar_watchdog.patience = patience;
        self.bar_watchdog.stopper = stopper;
    }

    /// The pids of the bars watched: for the tests.
    pub fn bars_watched(&self) -> Vec<i32> {
        self.bar_watchdog.watched.iter().map(|w| w.pid).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Duration = Duration::from_secs(15);

    #[test]
    fn a_bar_shown_or_without_a_screen_is_fine() {
        let now = Duration::from_secs(100);
        assert_eq!(
            verdict(true, true, Some(Duration::ZERO), now, P),
            Verdict::Fine
        );
        assert_eq!(
            verdict(false, false, Some(Duration::ZERO), now, P),
            Verdict::Fine
        );
    }

    #[test]
    fn a_bar_that_shows_nothing_is_stopped_after_the_patience() {
        let start = Duration::from_secs(10);
        assert_eq!(
            verdict(false, true, None, start, P),
            Verdict::Waiting { since: start }
        );
        let later = start + Duration::from_secs(14);
        assert_eq!(
            verdict(false, true, Some(start), later, P),
            Verdict::Waiting { since: start }
        );
        let end = start + P;
        assert_eq!(
            verdict(false, true, Some(start), end, P),
            Verdict::Stop { since: start }
        );
    }

    #[test]
    fn only_a_process_named_bar_is_signalled() {
        // The test process is not the bar: nothing sent, nothing killed.
        let me = i32::try_from(std::process::id()).unwrap();
        assert!(!stop_bar(me));
        assert!(!stop_bar(1));
        assert!(!stop_bar(0));
    }
}
