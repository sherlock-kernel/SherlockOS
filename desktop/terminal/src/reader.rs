//! The thread of a pane: it reads what the shell writes, parses it into the grid under the lock,
//! and writes what the user typed. Alacritty's own loop does the same but parses whole reads:
//! this one stops at each mark of the shell (`marks`) to note it where the cursor stands, which
//! is how a command and its output become a block (`blocks::Tracker`).

use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener, OnResize, WindowSize};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::tty::{self, EventedPty, EventedReadWrite};
use alacritty_terminal::vte::ansi;
use polling::{Event as Interest, Events, PollMode, Poller};

use crate::blocks::Tracker;
use crate::marks::{Mark, Scanner};
use crate::pane::Listener;
use crate::sequences::{self, Sequence};

/// The keys alacritty's pseudo-terminal registers its two sources under.
const PTY: usize = 0;
const CHILD: usize = 1;
/// One read at most; past this much parsed under the lock, the window gets a turn.
const READ_BUFFER: usize = 0x1_0000;
const LOCKED_READ: usize = 0x10_0000;
/// `EIO`: the shell's side hung up; the child's end follows.
const EIO: i32 = 5;

/// What the window sends the thread.
#[derive(Debug)]
pub enum Input {
    Bytes(Cow<'static, [u8]>),
    Resize(WindowSize),
    Shutdown,
}

/// The window's side of the thread.
#[derive(Clone)]
pub struct Writer {
    sender: Sender<Input>,
    poller: Arc<Poller>,
}

impl Writer {
    pub fn send(&self, input: Input) {
        if self.sender.send(input).is_ok() {
            let _ = self.poller.notify();
        }
    }
}

/// Starts the thread on `pty`, parsing into `term`; with `read_back`, it answers DECRQCRA and
/// XTREPORTSGR (`sequences`), for the conformance suite only.
pub fn spawn(
    mut pty: tty::Pty,
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    read_back: bool,
) -> std::io::Result<Writer> {
    let poller = Arc::new(Poller::new()?);
    // SAFETY: the pseudo-terminal and its signal pipe stay alive in the thread below until it
    // deregisters them, the contract of `register`.
    unsafe { pty.register(&poller, Interest::readable(PTY), PollMode::Level)? };
    let (sender, receiver) = mpsc::channel();
    let writer = Writer {
        sender,
        poller: Arc::clone(&poller),
    };
    let mut thread = Thread {
        pty,
        poller,
        receiver,
        term,
        listener,
        parser: ansi::Processor::new(),
        scanner: Scanner::default(),
        sequences: sequences::Scanner::new(read_back),
        graphics: crate::graphics::Scanner::default(),
        tracker: Tracker::default(),
        pending: VecDeque::new(),
        written: 0,
    };
    std::thread::Builder::new()
        .name("inquiry-pty".into())
        .spawn(move || thread.run())?;
    Ok(writer)
}

/// What the thread stops at in the bytes it reads.
enum Found {
    Mark(Mark),
    Sequence(Sequence),
    Graphics(crate::graphics::Command),
}

struct Thread {
    pty: tty::Pty,
    poller: Arc<Poller>,
    receiver: Receiver<Input>,
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    parser: ansi::Processor,
    scanner: Scanner,
    sequences: sequences::Scanner,
    /// Kitty's graphics commands (lot T-11).
    graphics: crate::graphics::Scanner,
    tracker: Tracker,
    /// What waits to be written, and how much of the first is.
    pending: VecDeque<Cow<'static, [u8]>>,
    written: usize,
}

impl Thread {
    fn run(&mut self) {
        let mut buffer = vec![0u8; READ_BUFFER];
        let Some(capacity) = NonZeroUsize::new(64) else {
            return;
        };
        let mut events = Events::with_capacity(capacity);
        let mut writable = false;
        'run: loop {
            // A synchronized update (mode 2026) ends at its timeout at the latest.
            let timeout = self
                .parser
                .sync_timeout()
                .sync_timeout()
                .map(|at| at.saturating_duration_since(Instant::now()));
            events.clear();
            if let Err(error) = self.poller.wait(&mut events, timeout) {
                if error.kind() == ErrorKind::Interrupted {
                    continue;
                }
                tracing::error!(%error, "the pane stops polling");
                break;
            }
            if events.is_empty() && timeout.is_some() {
                let mut term = self.term.lock();
                self.parser.stop_sync(&mut *term);
                self.listener.answer_pending(&term);
                drop(term);
                self.listener.send_event(Event::Wakeup);
            }
            if !self.drain() {
                break;
            }
            for event in events.iter() {
                match event.key {
                    CHILD => {
                        if let Some(tty::ChildEvent::Exited(status)) = self.pty.next_child_event() {
                            // What the shell wrote last is read before it is told gone.
                            let _ = self.read(&mut buffer);
                            if let Some(status) = status {
                                self.listener.send_event(Event::ChildExit(status));
                            }
                            self.term.lock().exit();
                            self.listener.send_event(Event::Wakeup);
                            break 'run;
                        }
                    }
                    PTY if event.readable => {
                        if let Err(error) = self.read(&mut buffer) {
                            if error.raw_os_error() == Some(EIO) {
                                continue;
                            }
                            tracing::error!(%error, "the pane stops reading");
                            break 'run;
                        }
                    }
                    _ => {}
                }
                if event.key == PTY
                    && event.writable
                    && let Err(error) = self.write()
                {
                    tracing::error!(%error, "the pane stops writing");
                    break 'run;
                }
            }
            let wants = !self.pending.is_empty();
            if wants != writable {
                writable = wants;
                let interest = if wants {
                    Interest::all(PTY)
                } else {
                    Interest::readable(PTY)
                };
                if let Err(error) = self.pty.reregister(&self.poller, interest, PollMode::Level) {
                    tracing::error!(%error, "the pane stops polling");
                    break;
                }
            }
        }
        let _ = self.pty.deregister(&self.poller);
    }

    /// The window's inputs: false when it asked the thread to end.
    fn drain(&mut self) -> bool {
        loop {
            match self.receiver.try_recv() {
                Ok(Input::Bytes(bytes)) => self.pending.push_back(bytes),
                Ok(Input::Resize(size)) => self.pty.on_resize(size),
                Ok(Input::Shutdown) | Err(TryRecvError::Disconnected) => return false,
                Err(TryRecvError::Empty) => return true,
            }
        }
    }

    /// Reads what is there, parsed up to each mark, the mark noted, then the rest.
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<()> {
        let mut parsed = 0;
        loop {
            let count = match self.pty.reader().read(buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) =>
                {
                    break;
                }
                Err(error) => return Err(error),
            };
            let bytes = &buffer[..count];
            let mut found: Vec<(usize, Found)> = self
                .scanner
                .scan(bytes)
                .into_iter()
                .map(|(end, mark)| (end, Found::Mark(mark)))
                .collect();
            let graphics = self.graphics.scan(bytes);
            found.extend(
                graphics
                    .into_iter()
                    .map(|(end, command)| (end, Found::Graphics(command))),
            );
            let sequences = self.sequences.scan(bytes);
            if !sequences.is_empty() || found.iter().any(|(_, f)| matches!(f, Found::Graphics(_))) {
                found.extend(
                    sequences
                        .into_iter()
                        .map(|(end, sequence)| (end, Found::Sequence(sequence))),
                );
                found.sort_by_key(|(end, _)| *end);
            }
            let mut term = self.term.lock();
            let mut from = 0;
            for (end, found) in found {
                if matches!(&found, Found::Sequence(s) if s.replaces_the_engine()) {
                    // Done here instead: the engine's parser drops it before its last byte.
                    self.parser
                        .advance(&mut *term, &bytes[from..(end - 1).max(from)]);
                    self.parser.advance(&mut *term, &[sequences::CANCEL]);
                } else {
                    self.parser.advance(&mut *term, &bytes[from..end]);
                }
                from = end;
                match found {
                    Found::Mark(mark) => self.tracker.mark(mark, &mut term, &self.listener),
                    Found::Graphics(command) => {
                        let size = *self.listener.size.lock();
                        let cell = (f32::from(size.cell_width), f32::from(size.cell_height));
                        let answer = self
                            .listener
                            .images
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .apply(command, &mut term, cell);
                        if let Some(answer) = answer {
                            self.listener.send_event(Event::PtyWrite(
                                String::from_utf8_lossy(&answer).into_owned(),
                            ));
                        }
                    }
                    Found::Sequence(sequence) => {
                        // Through the listener, after the answers asked for before it.
                        if let Some(answer) = sequence.apply(&mut term) {
                            self.listener.send_event(Event::PtyWrite(answer));
                        }
                    }
                }
            }
            self.parser.advance(&mut *term, &bytes[from..]);
            self.listener.answer_pending(&term);
            drop(term);
            parsed += count;
            if parsed >= LOCKED_READ {
                break;
            }
        }
        if parsed > 0 && self.parser.sync_bytes_count() < parsed {
            self.listener.send_event(Event::Wakeup);
        }
        Ok(())
    }

    fn write(&mut self) -> std::io::Result<()> {
        while let Some(bytes) = self.pending.front() {
            match self.pty.writer().write(&bytes[self.written..]) {
                Ok(0) => break,
                Ok(count) => {
                    self.written += count;
                    if self.written >= bytes.len() {
                        self.pending.pop_front();
                        self.written = 0;
                    }
                }
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) =>
                {
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}
