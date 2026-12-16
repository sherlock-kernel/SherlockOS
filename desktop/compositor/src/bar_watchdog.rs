//! The bar's watchdog (lot Q-300): a bar whose process runs but that shows nothing on a lit
//! screen is stopped, and the session starts it again (`keep` in `sherlockos-session`, ADR
//! 0005).
//!
//! The bar is a **process**: the one named `bar` (`/proc/<pid>/comm`) among the clients of the
//! shell socket, or the one that created a layer surface of namespace `bar`. It holds several
//! connections to the shell socket (its surfaces on one, the workspaces and windows of
//! `source::shell` on another): it shows something when one of the `bar` surfaces of any of
//! them has a buffer on a screen of the space (lot Q-300b; judged per connection, the one
//! without a surface had the bar stopped every 16 s). Nothing is judged while no screen is lit,
//! while the screens are dark, or on the login screen: the bar then has nowhere to show.
//!
//! The patience starts from the first frame the bar drew: `PATIENCE` once it has drawn one
//! (its surface lost, closed or forgotten since), `FIRST_FRAME_PATIENCE` before (its renderer
//! starting, slow on a loaded machine rendering on the processor). Only a process named `bar`
//! is ever signalled.

use std::time::Duration;

use smithay::reexports::{
    calloop::{
        RegistrationToken,
        timer::{TimeoutAction, Timer},
    },
    wayland_server::{Client, Resource, backend::ClientId},
};

use crate::{State, layer::has_content};

/// How long a bar that has drawn may then show nothing on a lit screen.
pub const PATIENCE: Duration = Duration::from_secs(15);

/// How long a bar may take for its first frame: well under a second on a GPU, several seconds
/// with lavapipe on a loaded virtual machine (17 s seen in the install journey of CI).
pub const FIRST_FRAME_PATIENCE: Duration = Duration::from_secs(60);

/// How often the bar is looked at.
pub const CHECK_EVERY: Duration = Duration::from_secs(2);

/// The process name of the bar (`desktop/bar`'s binary).
pub const PROCESS: &str = "bar";

/// Stops the process `pid`; whether a signal was sent.
pub type Stopper = Box<dyn FnMut(i32) -> bool>;

/// The bars watched, and how they are stopped.
pub struct Watchdog {
    patience: Duration,
    first_frame: Duration,
    /// The process name of the bar: `PROCESS`, another in the tests.
    process: String,
    watched: Vec<Watched>,
    stopper: Stopper,
    timer: Option<RegistrationToken>,
}

impl Default for Watchdog {
    fn default() -> Self {
        Self {
            patience: PATIENCE,
            first_frame: FIRST_FRAME_PATIENCE,
            process: PROCESS.to_owned(),
            watched: Vec::new(),
            stopper: Box::new(stop_bar),
            timer: None,
        }
    }
}

/// A process of the bar, with its connections: since when it shows nothing on a lit screen,
/// and whether it has drawn a frame yet.
struct Watched {
    pid: i32,
    clients: Vec<Client>,
    since: Option<Duration>,
    drawn: bool,
}

/// The patience for a bar that has `drawn` its first frame or not.
pub fn patience_for(drawn: bool, patience: Duration, first_frame: Duration) -> Duration {
    if drawn { patience } else { first_frame }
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
    /// Watches `client` as a connection of the bar's process (lot Q-300), once.
    pub(crate) fn watch_bar_client(&mut self, client: &Client) {
        let Ok(credentials) = client.get_credentials(&self.display_handle) else {
            return;
        };
        let pid = credentials.pid;
        let id = client.id();
        if let Some(watched) = self.bar_watchdog.watched.iter_mut().find(|w| w.pid == pid) {
            if !watched.clients.iter().any(|c| c.id() == id) {
                watched.clients.push(client.clone());
            }
            return;
        }
        tracing::info!(pid, "bar watchdog: the bar is watched");
        self.bar_watchdog.watched.push(Watched {
            pid,
            clients: vec![client.clone()],
            since: None,
            drawn: false,
        });
        self.start_bar_watchdog();
    }

    /// A client of the shell socket connected: watched if its process is the bar.
    pub(crate) fn shell_client_connected(&mut self, client: &Client) {
        let Ok(credentials) = client.get_credentials(&self.display_handle) else {
            return;
        };
        if process_name(credentials.pid).as_deref() == Some(self.bar_watchdog.process.as_str()) {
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

    /// Whether a `bar` surface of one of `clients` has a buffer on a screen of the space.
    fn bar_shown_by(&self, clients: &[ClientId]) -> bool {
        self.space.outputs().any(|output| {
            smithay::desktop::layer_map_for_output(output)
                .layers()
                .any(|layer| {
                    let surface = layer.wl_surface();
                    layer.namespace() == PROCESS
                        && surface.client().is_some_and(|c| clients.contains(&c.id()))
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
        // Connections closed; a process without any left is gone: the session starts it
        // again, and the new one is watched anew.
        for watched in &mut self.bar_watchdog.watched {
            watched.clients.retain(|c| c.get_credentials(&dh).is_ok());
        }
        self.bar_watchdog.watched.retain(|w| !w.clients.is_empty());
        let (long, first) = (self.bar_watchdog.patience, self.bar_watchdog.first_frame);
        let mut stopped = Vec::new();
        for i in 0..self.bar_watchdog.watched.len() {
            let (ids, pid, since) = {
                let w = &self.bar_watchdog.watched[i];
                let ids: Vec<ClientId> = w.clients.iter().map(Client::id).collect();
                (ids, w.pid, w.since)
            };
            let shown = self.bar_shown_by(&ids);
            if shown && !self.bar_watchdog.watched[i].drawn {
                self.bar_watchdog.watched[i].drawn = true;
                tracing::info!(pid, "bar watchdog: the bar drew its first frame");
            }
            let drawn = self.bar_watchdog.watched[i].drawn;
            let patience = patience_for(drawn, long, first);
            match verdict(shown, lit, since, now, patience) {
                Verdict::Fine => self.bar_watchdog.watched[i].since = None,
                Verdict::Waiting { since: from } => {
                    if since.is_none() && drawn {
                        tracing::info!(
                            pid,
                            "bar watchdog: the bar shows nothing on a lit screen, waiting"
                        );
                    }
                    self.bar_watchdog.watched[i].since = Some(from);
                }
                Verdict::Stop { since: from } => {
                    let seconds = now.saturating_sub(from).as_secs();
                    let surfaces = self.bar_surface_count(&ids);
                    tracing::warn!(
                        pid,
                        seconds,
                        surfaces,
                        drawn,
                        "bar watchdog: the bar has shown nothing on a lit screen: stopped, \
                         the session starts it again"
                    );
                    if !(self.bar_watchdog.stopper)(pid) {
                        tracing::warn!(pid, "bar watchdog: no signal sent");
                    }
                    stopped.push(pid);
                }
            }
        }
        // Not stopped twice: a process that outlives the signal is watched again when it
        // creates a new surface.
        self.bar_watchdog
            .watched
            .retain(|w| !stopped.contains(&w.pid));
    }

    /// The `bar` surfaces of `clients` the compositor knows, shown or not: in the log line of
    /// a bar stopped, to tell a surface lost from one that never drew.
    fn bar_surface_count(&self, clients: &[ClientId]) -> usize {
        let mine = |layer: &smithay::desktop::LayerSurface| {
            layer.namespace() == PROCESS
                && layer
                    .wl_surface()
                    .client()
                    .is_some_and(|c| clients.contains(&c.id()))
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
    pub fn set_bar_watchdog(
        &mut self,
        patience: Duration,
        first_frame: Duration,
        stopper: Stopper,
    ) {
        self.bar_watchdog.patience = patience;
        self.bar_watchdog.first_frame = first_frame;
        self.bar_watchdog.stopper = stopper;
    }

    /// The process name the bar's connections are known by: for the tests, whose connections
    /// all come from the test's process.
    pub fn set_bar_process(&mut self, name: &str) {
        name.clone_into(&mut self.bar_watchdog.process);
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
    fn the_first_frame_has_a_longer_patience() {
        let (long, first) = (PATIENCE, FIRST_FRAME_PATIENCE);
        assert_eq!(patience_for(false, long, first), first);
        assert_eq!(patience_for(true, long, first), long);
        // 17 s without a first frame, as lavapipe took in CI: still waiting.
        let start = Duration::from_secs(10);
        let now = start + Duration::from_secs(17);
        assert_eq!(
            verdict(
                false,
                true,
                Some(start),
                now,
                patience_for(false, long, first)
            ),
            Verdict::Waiting { since: start }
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
