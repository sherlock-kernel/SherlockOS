//! The receiving window as a state machine (ADR 0072, « Receiving, step by step »): what the
//! agent asks, what `owly` says, the clock; what to do in return. No process and no interface
//! here, and no clock of its own: every input comes with the time, so that the tests drive it.

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::card::{Mode, Policy};
use crate::event::{Event, Request};

/// How long the sheet before a mode that cuts the Wi-Fi waits for an answer: then it is
/// « Annuler ».
pub const CONFIRM_WAIT: Duration = Duration::from_secs(30);

/// How long after Owly's own wait a request's sheet stays, should `withdrawn` never come.
const REQUEST_MARGIN: Duration = Duration::from_secs(2);

/// Where the window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Nothing is held and nothing listens.
    Closed,
    /// The sheet asks before the Wi-Fi is cut.
    Asking,
    /// The radio and the receiver are starting.
    Starting,
    /// Devices nearby may send, until the end of the window.
    Open,
    /// The window ended; only the transfers under way go on.
    Finishing,
    /// Everything was stopped; the Wi-Fi is coming back.
    Restoring,
}

/// What the user, `owly` or the system did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// The tile or the indicator: open the window.
    Open,
    /// The answer of the sheet before the Wi-Fi is cut.
    Confirm(bool),
    /// `radio up` said `ready`.
    RadioReady,
    /// `receive` said `ready`.
    ReceiverReady,
    /// A process could not start, did not get ready in time, or ended on its own.
    Broken,
    /// An event of the receiver.
    Event(Event),
    /// The answer of a request's sheet. Closing it without « Accepter » is `accept: false`.
    Answer { id: u64, accept: bool },
    /// The user stops it; `confirmed` once he said yes to losing a transfer under way.
    Stop { confirmed: bool },
    /// The computer is going to sleep.
    Sleep,
    /// The Wi-Fi came back, or did not within its wait.
    WifiBack(bool),
    /// The time passed.
    Tick,
}

/// What a notification says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// Files are in the folder.
    Received(Vec<PathBuf>),
    /// Links to show, never to open.
    Links(Vec<String>),
    /// A transfer failed.
    Failed,
    /// Receiving could not start.
    NotStarted,
    /// It stopped with a transfer under way: the sleep, a crash, the user.
    Interrupted,
    /// The Wi-Fi is back, or is not.
    WifiBack(bool),
}

/// What the agent must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Show the sheet before the Wi-Fi is cut; close it.
    AskConfirm,
    CloseConfirm,
    /// Ask whether to stop a transfer under way.
    AskStop,
    /// `owly radio up --for` this bound, then, once ready, `owly receive`.
    StartRadio(Duration),
    StartReceiver,
    /// Show a request's sheet; close it.
    ShowRequest(Request),
    CloseRequest(u64),
    /// Write the answer to the receiver.
    Answer {
        id: u64,
        accept: bool,
    },
    /// Stop the receiver, then the radio, each within its bound.
    StopAll,
    /// Follow NetworkManager until the Wi-Fi is back, then send `WifiBack`.
    WatchWifi,
    Notify(Notice),
}

/// A request waiting for its sheet, or shown.
#[derive(Debug, Clone)]
struct Waiting {
    request: Request,
    since: Instant,
}

/// The receiving window.
#[derive(Debug, Clone)]
pub struct Window {
    mode: Mode,
    policy: Policy,
    phase: Phase,
    /// When the sheet asked, or the window opened.
    since: Instant,
    /// The end of the window, once open.
    until: Option<Instant>,
    /// The bound given to `owlyd`: nothing goes past it.
    bound: Option<Instant>,
    waiting: VecDeque<Waiting>,
    /// The request whose sheet is shown, and since when.
    shown: Option<Waiting>,
    /// The transfers accepted and not ended.
    transfers: BTreeSet<u64>,
}

impl Window {
    pub fn new(mode: Mode, now: Instant) -> Window {
        Window {
            mode,
            policy: mode.policy(),
            phase: Phase::Closed,
            since: now,
            until: None,
            bound: None,
            waiting: VecDeque::new(),
            shown: None,
            transfers: BTreeSet::new(),
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The time left in the window, while it is open.
    pub fn left(&self, now: Instant) -> Option<Duration> {
        match self.phase {
            Phase::Open => self.until.map(|until| until.saturating_duration_since(now)),
            _ => None,
        }
    }

    /// Whether a transfer accepted is under way: « Réception… ».
    pub fn receiving(&self) -> bool {
        !self.transfers.is_empty()
    }

    /// Whether the Wi-Fi is cut now because of it.
    pub fn wifi_cut(&self) -> bool {
        !self.mode.keeps_wifi()
            && matches!(
                self.phase,
                Phase::Starting | Phase::Open | Phase::Finishing | Phase::Restoring
            )
    }

    pub fn handle(&mut self, input: Input, now: Instant) -> Vec<Output> {
        let mut out = Vec::new();
        match (self.phase, input) {
            (Phase::Closed, Input::Open) => {
                self.since = now;
                if self.policy.confirm {
                    self.phase = Phase::Asking;
                    out.push(Output::AskConfirm);
                } else {
                    self.start(now, &mut out);
                }
            }
            (Phase::Asking, Input::Confirm(yes)) => {
                out.push(Output::CloseConfirm);
                if yes {
                    self.start(now, &mut out);
                } else {
                    self.phase = Phase::Closed;
                }
            }
            (Phase::Asking, Input::Stop { .. } | Input::Sleep) => {
                out.push(Output::CloseConfirm);
                self.phase = Phase::Closed;
            }
            (Phase::Asking, Input::Tick) if now >= self.since + CONFIRM_WAIT => {
                out.push(Output::CloseConfirm);
                self.phase = Phase::Closed;
            }
            (Phase::Starting, Input::RadioReady) => out.push(Output::StartReceiver),
            (Phase::Starting, Input::ReceiverReady) => {
                self.phase = Phase::Open;
                self.until = Some(now + self.policy.window);
            }
            (Phase::Starting, Input::Broken) => {
                out.push(Output::Notify(Notice::NotStarted));
                self.stop(&mut out);
            }
            (Phase::Open | Phase::Finishing, input) => self.listening(input, now, &mut out),
            (Phase::Restoring, Input::WifiBack(back)) => {
                out.push(Output::Notify(Notice::WifiBack(back)));
                self.phase = Phase::Closed;
            }
            (Phase::Starting, Input::Stop { .. } | Input::Sleep) => self.stop(&mut out),
            _ => {}
        }
        out
    }

    fn start(&mut self, now: Instant, out: &mut Vec<Output>) {
        self.phase = Phase::Starting;
        self.since = now;
        self.bound = Some(now + self.policy.radio_bound());
        out.push(Output::StartRadio(self.policy.radio_bound()));
    }

    fn listening(&mut self, input: Input, now: Instant, out: &mut Vec<Output>) {
        match input {
            Input::Event(Event::Request(request)) => {
                if self.phase == Phase::Finishing {
                    out.push(Output::Answer {
                        id: request.id,
                        accept: false,
                    });
                } else {
                    self.waiting.push_back(Waiting {
                        request,
                        since: now,
                    });
                    self.show_next(now, out);
                }
            }
            Input::Event(Event::Withdrawn { id }) => {
                self.waiting.retain(|w| w.request.id != id);
                if self.shown.as_ref().is_some_and(|w| w.request.id == id) {
                    self.shown = None;
                    out.push(Output::CloseRequest(id));
                    self.show_next(now, out);
                }
            }
            Input::Answer { id, accept } => {
                if self.shown.as_ref().is_some_and(|w| w.request.id == id) {
                    self.shown = None;
                    out.push(Output::CloseRequest(id));
                    let accept = accept && self.phase == Phase::Open;
                    out.push(Output::Answer { id, accept });
                    if accept {
                        self.transfers.insert(id);
                    }
                    self.show_next(now, out);
                }
            }
            Input::Event(Event::Received { id, paths }) => {
                self.transfers.remove(&id);
                out.push(Output::Notify(Notice::Received(paths)));
            }
            Input::Event(Event::Urls { id, urls }) => {
                self.transfers.remove(&id);
                out.push(Output::Notify(Notice::Links(urls)));
            }
            Input::Event(Event::Failed { id, .. }) => {
                if self.transfers.remove(&id) {
                    out.push(Output::Notify(Notice::Failed));
                }
            }
            Input::Stop { confirmed } => {
                if self.receiving() && !confirmed {
                    out.push(Output::AskStop);
                } else {
                    self.interrupt(out);
                }
            }
            Input::Sleep | Input::Broken => self.interrupt(out),
            Input::Tick => self.tick(now, out),
            _ => {}
        }
        self.finish_if_done(out);
    }

    fn tick(&mut self, now: Instant, out: &mut Vec<Output>) {
        if let Some(shown) = &self.shown
            && now >= shown.since + shown.request.timeout + REQUEST_MARGIN
        {
            let id = shown.request.id;
            self.shown = None;
            out.push(Output::CloseRequest(id));
            out.push(Output::Answer { id, accept: false });
            self.show_next(now, out);
        }
        if self.bound.is_some_and(|bound| now >= bound) {
            self.interrupt(out);
            return;
        }
        if self.phase == Phase::Open && self.until.is_some_and(|until| now >= until) {
            self.phase = Phase::Finishing;
            for waiting in self.waiting.drain(..).chain(self.shown.take()) {
                out.push(Output::CloseRequest(waiting.request.id));
                out.push(Output::Answer {
                    id: waiting.request.id,
                    accept: false,
                });
            }
        }
    }

    /// Shows the next request when none is shown; those that waited past their time are
    /// refused without a sheet.
    fn show_next(&mut self, now: Instant, out: &mut Vec<Output>) {
        while self.shown.is_none() {
            let Some(next) = self.waiting.pop_front() else {
                return;
            };
            if now >= next.since + next.request.timeout {
                out.push(Output::Answer {
                    id: next.request.id,
                    accept: false,
                });
                continue;
            }
            out.push(Output::ShowRequest(next.request.clone()));
            self.shown = Some(next);
        }
    }

    fn finish_if_done(&mut self, out: &mut Vec<Output>) {
        if self.phase == Phase::Finishing && self.transfers.is_empty() {
            self.stop(out);
        }
    }

    /// Stops with what is under way lost, and says so.
    fn interrupt(&mut self, out: &mut Vec<Output>) {
        if self.phase == Phase::Restoring || self.phase == Phase::Closed {
            return;
        }
        if self.receiving() {
            out.push(Output::Notify(Notice::Interrupted));
        }
        self.stop(out);
    }

    fn stop(&mut self, out: &mut Vec<Output>) {
        for waiting in self.waiting.drain(..).chain(self.shown.take()) {
            out.push(Output::CloseRequest(waiting.request.id));
        }
        self.transfers.clear();
        self.until = None;
        self.bound = None;
        out.push(Output::StopAll);
        if self.mode.keeps_wifi() {
            self.phase = Phase::Closed;
        } else {
            self.phase = Phase::Restoring;
            out.push(Output::WatchWifi);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: u64) -> Request {
        Request {
            id,
            sender: "Example iPhone".into(),
            items: vec!["photo.jpg".into()],
            more: 0,
            timeout: Duration::from_secs(15),
            icon: None,
        }
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// A window opened and listening, at `t0`.
    fn open(mode: Mode, t0: Instant) -> Window {
        let mut window = Window::new(mode, t0);
        window.handle(Input::Open, t0);
        if mode.policy().confirm {
            window.handle(Input::Confirm(true), t0);
        }
        window.handle(Input::RadioReady, t0);
        window.handle(Input::ReceiverReady, t0);
        assert_eq!(window.phase(), Phase::Open);
        window
    }

    #[test]
    fn a_mode_that_cuts_the_wifi_asks_first() {
        let t0 = Instant::now();
        let mut window = Window::new(Mode::Exclusive, t0);
        assert_eq!(window.handle(Input::Open, t0), [Output::AskConfirm]);
        assert!(!window.wifi_cut(), "nothing cut while asking");
        assert_eq!(
            window.handle(Input::Confirm(true), t0),
            [Output::CloseConfirm, Output::StartRadio(secs(360))]
        );
        assert!(window.wifi_cut());
        assert_eq!(
            window.handle(Input::RadioReady, t0),
            [Output::StartReceiver]
        );
        assert!(window.handle(Input::ReceiverReady, t0).is_empty());
        assert_eq!(window.left(t0 + secs(20)), Some(secs(40)));
    }

    #[test]
    fn no_answer_or_cancel_is_a_refusal() {
        let t0 = Instant::now();
        let mut window = Window::new(Mode::ActiveMonitor, t0);
        window.handle(Input::Open, t0);
        assert!(window.handle(Input::Tick, t0 + secs(29)).is_empty());
        assert_eq!(
            window.handle(Input::Tick, t0 + secs(30)),
            [Output::CloseConfirm]
        );
        assert_eq!(window.phase(), Phase::Closed);
        window.handle(Input::Open, t0 + secs(40));
        assert_eq!(
            window.handle(Input::Confirm(false), t0 + secs(41)),
            [Output::CloseConfirm]
        );
        assert_eq!(window.phase(), Phase::Closed);
    }

    #[test]
    fn a_mode_that_keeps_the_wifi_opens_at_once_for_ten_minutes() {
        let t0 = Instant::now();
        let mut window = Window::new(Mode::Shared, t0);
        assert_eq!(
            window.handle(Input::Open, t0),
            [Output::StartRadio(secs(900))]
        );
        window.handle(Input::RadioReady, t0);
        window.handle(Input::ReceiverReady, t0);
        assert!(!window.wifi_cut());
        assert_eq!(window.left(t0), Some(secs(600)));
        assert_eq!(
            window.handle(Input::Tick, t0 + secs(600)),
            [Output::StopAll],
            "no Wi-Fi to watch"
        );
        assert_eq!(window.phase(), Phase::Closed);
    }

    #[test]
    fn a_request_is_shown_answered_and_received() {
        let t0 = Instant::now();
        let mut window = open(Mode::Exclusive, t0);
        assert_eq!(
            window.handle(Input::Event(Event::Request(request(7))), t0),
            [Output::ShowRequest(request(7))]
        );
        assert_eq!(
            window.handle(
                Input::Answer {
                    id: 7,
                    accept: true
                },
                t0 + secs(3)
            ),
            [
                Output::CloseRequest(7),
                Output::Answer {
                    id: 7,
                    accept: true
                }
            ]
        );
        assert!(window.receiving());
        let paths = vec![PathBuf::from("/home/u/T/photo.jpg")];
        assert_eq!(
            window.handle(
                Input::Event(Event::Received {
                    id: 7,
                    paths: paths.clone()
                }),
                t0 + secs(50)
            ),
            [Output::Notify(Notice::Received(paths))]
        );
        assert!(!window.receiving());
    }

    #[test]
    fn requests_wait_in_turn_and_expire_as_refusals() {
        let t0 = Instant::now();
        let mut window = open(Mode::Exclusive, t0);
        window.handle(Input::Event(Event::Request(request(1))), t0);
        assert!(
            window
                .handle(Input::Event(Event::Request(request(2))), t0)
                .is_empty(),
            "the second waits"
        );
        assert_eq!(
            window.handle(Input::Event(Event::Withdrawn { id: 1 }), t0 + secs(1)),
            [Output::CloseRequest(1), Output::ShowRequest(request(2))]
        );
        // Owly's wait counts from the request, not from its sheet.
        assert!(window.handle(Input::Tick, t0 + secs(16)).is_empty());
        assert_eq!(
            window.handle(Input::Tick, t0 + secs(17)),
            [
                Output::CloseRequest(2),
                Output::Answer {
                    id: 2,
                    accept: false
                }
            ],
            "Owly's 15 s and a margin: refused"
        );
        // An answer for a request no longer shown does nothing.
        assert!(
            window
                .handle(
                    Input::Answer {
                        id: 2,
                        accept: true
                    },
                    t0 + secs(19)
                )
                .is_empty()
        );
    }

    #[test]
    fn the_radio_is_never_given_back_during_a_transfer() {
        let t0 = Instant::now();
        let mut window = open(Mode::Exclusive, t0);
        window.handle(Input::Event(Event::Request(request(7))), t0 + secs(50));
        window.handle(
            Input::Answer {
                id: 7,
                accept: true,
            },
            t0 + secs(55),
        );
        window.handle(Input::Event(Event::Request(request(8))), t0 + secs(58));
        assert_eq!(
            window.handle(Input::Tick, t0 + secs(60)),
            [
                Output::CloseRequest(8),
                Output::Answer {
                    id: 8,
                    accept: false
                }
            ],
            "the end of the window refuses what waits, keeps the transfer"
        );
        assert_eq!(window.phase(), Phase::Finishing);
        assert_eq!(
            window.handle(Input::Event(Event::Request(request(9))), t0 + secs(70)),
            [Output::Answer {
                id: 9,
                accept: false
            }]
        );
        assert_eq!(
            window.handle(
                Input::Event(Event::Failed {
                    id: 7,
                    reason: String::new()
                }),
                t0 + secs(90)
            ),
            [
                Output::Notify(Notice::Failed),
                Output::StopAll,
                Output::WatchWifi
            ]
        );
        assert_eq!(window.phase(), Phase::Restoring);
        assert_eq!(
            window.handle(Input::WifiBack(true), t0 + secs(95)),
            [Output::Notify(Notice::WifiBack(true))]
        );
        assert_eq!(window.phase(), Phase::Closed);
        assert!(!window.wifi_cut());
    }

    #[test]
    fn the_bound_stops_everything_even_a_transfer() {
        let t0 = Instant::now();
        let mut window = open(Mode::Exclusive, t0);
        window.handle(Input::Event(Event::Request(request(7))), t0 + secs(50));
        window.handle(
            Input::Answer {
                id: 7,
                accept: true,
            },
            t0 + secs(51),
        );
        window.handle(Input::Tick, t0 + secs(60));
        assert_eq!(
            window.handle(Input::Tick, t0 + secs(360)),
            [
                Output::Notify(Notice::Interrupted),
                Output::StopAll,
                Output::WatchWifi
            ]
        );
    }

    #[test]
    fn stopping_a_transfer_asks_first_and_sleep_does_not() {
        let t0 = Instant::now();
        let mut window = open(Mode::Exclusive, t0);
        window.handle(Input::Event(Event::Request(request(7))), t0);
        window.handle(
            Input::Answer {
                id: 7,
                accept: true,
            },
            t0,
        );
        assert_eq!(
            window.handle(Input::Stop { confirmed: false }, t0),
            [Output::AskStop]
        );
        assert_eq!(window.phase(), Phase::Open);
        assert_eq!(
            window.handle(Input::Sleep, t0),
            [
                Output::Notify(Notice::Interrupted),
                Output::StopAll,
                Output::WatchWifi
            ]
        );
        let mut idle = open(Mode::Concurrent, t0);
        assert_eq!(
            idle.handle(Input::Stop { confirmed: false }, t0),
            [Output::StopAll]
        );
    }

    #[test]
    fn a_broken_start_or_process_closes_and_says_so() {
        let t0 = Instant::now();
        let mut window = Window::new(Mode::Exclusive, t0);
        window.handle(Input::Open, t0);
        window.handle(Input::Confirm(true), t0);
        assert_eq!(
            window.handle(Input::Broken, t0),
            [
                Output::Notify(Notice::NotStarted),
                Output::StopAll,
                Output::WatchWifi
            ]
        );
        let mut window = open(Mode::Exclusive, t0);
        window.handle(Input::Event(Event::Request(request(3))), t0);
        assert_eq!(
            window.handle(Input::Broken, t0),
            [Output::CloseRequest(3), Output::StopAll, Output::WatchWifi]
        );
    }

    #[test]
    fn a_refusal_or_a_late_acceptance_is_written_as_a_refusal() {
        let t0 = Instant::now();
        let mut window = open(Mode::Exclusive, t0);
        window.handle(Input::Event(Event::Request(request(4))), t0);
        assert_eq!(
            window.handle(
                Input::Answer {
                    id: 4,
                    accept: false
                },
                t0
            ),
            [
                Output::CloseRequest(4),
                Output::Answer {
                    id: 4,
                    accept: false
                }
            ]
        );
        assert!(!window.receiving());
    }

    #[test]
    fn links_are_notified_never_opened() {
        let t0 = Instant::now();
        let mut window = open(Mode::Shared, t0);
        window.handle(Input::Event(Event::Request(request(5))), t0);
        window.handle(
            Input::Answer {
                id: 5,
                accept: true,
            },
            t0,
        );
        let urls = vec!["https://example.org".to_owned()];
        assert_eq!(
            window.handle(
                Input::Event(Event::Urls {
                    id: 5,
                    urls: urls.clone()
                }),
                t0
            ),
            [Output::Notify(Notice::Links(urls))]
        );
    }
}
