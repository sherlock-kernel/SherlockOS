//! Command blocks. On the reading thread, `Tracker` follows the shell's marks: where a command's
//! output starts (`C`), where it ends and with which code (`D`); it then copies the output's
//! rows out of the grid and tells the window (`Note::Block`). At each new prompt (`A`) the grid
//! is moved up so the prompt is its first line and its history is emptied: the live grid only
//! holds the prompt and the running command, the finished ones live in their blocks, as in the
//! Terminal board. A shell without marks never reaches any of this: the pane stays classic.
//!
//! On the window's side, `Block` is what a finished command shows: its line, folder, branch,
//! code and duration, its output, folded when long.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Row};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Flags};
use sherlock_ui::terminal as look;

use crate::marks::Mark;
use crate::pane::{Listener, Note};

/// Rows of output kept for a block: past it, its start is dropped.
const MAX_ROWS: usize = 20_000;

/// Output rows copied from the grid.
#[derive(Debug, Clone, Default)]
pub struct Captured {
    pub rows: Vec<Row<Cell>>,
    /// The output was longer than the history: its start is missing.
    pub truncated: bool,
}

/// Where a TAB stops: every 8 columns, as the grid sets them.
const TAB_STOP: usize = 8;

/// The text of `row` from column `from` to `to`, both included: a TAB once, without the room
/// it crossed, as alacritty copies it.
pub fn row_text(row: &Row<Cell>, from: usize, to: usize) -> String {
    let mut text = String::new();
    let mut column = from;
    while column <= to && column < row.len() {
        let cell = &row[Column(column)];
        column += 1;
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        text.push(cell.c);
        if let Some(extra) = cell.zerowidth() {
            text.extend(extra);
        }
        if cell.c == '\t' {
            while !column.is_multiple_of(TAB_STOP)
                && column < row.len()
                && row[Column(column)].c == ' '
            {
                column += 1;
            }
        }
    }
    text
}

/// `rows` laid out again on `columns`: the wrapped rows of a line joined, then cut where the
/// grid would wrap them, as a terminal reflows its screen when it is resized.
pub fn reflow(rows: &[Row<Cell>], columns: usize) -> Vec<Row<Cell>> {
    let columns = columns.max(2);
    if rows.iter().all(|row| row.len() == columns) {
        return rows.to_vec();
    }
    let mut out = Vec::with_capacity(rows.len());
    let mut line: Vec<Cell> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let wrapped = row
            .last()
            .is_some_and(|cell| cell.flags.contains(Flags::WRAPLINE));
        for column in 0..row.len() {
            let mut cell = row[Column(column)].clone();
            cell.flags
                .remove(Flags::WRAPLINE | Flags::LEADING_WIDE_CHAR_SPACER);
            // The spacer a wide character left at the end of a row: not part of the line.
            if row[Column(column)]
                .flags
                .contains(Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            line.push(cell);
        }
        if !wrapped || index + 1 == rows.len() {
            out.extend(cut(std::mem::take(&mut line), columns));
        }
    }
    out
}

/// One line of cells cut into rows of `columns`, its trailing blank cells dropped.
fn cut(mut line: Vec<Cell>, columns: usize) -> Vec<Row<Cell>> {
    let blank = Cell::default();
    while line.last().is_some_and(|cell| *cell == blank) {
        line.pop();
    }
    let mut rows = Vec::new();
    let mut row: Vec<Cell> = Vec::with_capacity(columns);
    let mut cells = line.into_iter().peekable();
    while let Some(cell) = cells.next() {
        let wide = cell.flags.contains(Flags::WIDE_CHAR);
        let width = if wide { 2 } else { 1 };
        if row.len() + width > columns {
            // A wide character that does not fit the last column goes to the next row.
            if row.len() < columns {
                let mut spacer = Cell::default();
                spacer.flags.insert(Flags::LEADING_WIDE_CHAR_SPACER);
                row.push(spacer);
            }
            rows.push(finish(std::mem::take(&mut row), columns, true));
        }
        row.push(cell);
        if wide && let Some(next) = cells.next_if(|c| c.flags.contains(Flags::WIDE_CHAR_SPACER)) {
            row.push(next);
        }
    }
    rows.push(finish(row, columns, false));
    rows
}

/// A row of `columns` from `cells`, blank after them, marked as going on when `wrapped`.
fn finish(mut cells: Vec<Cell>, columns: usize, wrapped: bool) -> Row<Cell> {
    let occupied = cells.len();
    cells.resize_with(columns, Cell::default);
    if wrapped && let Some(last) = cells.last_mut() {
        last.flags.insert(Flags::WRAPLINE);
    }
    Row::from_vec(cells, occupied)
}

impl Captured {
    /// The rows laid out again on `columns` (`reflow`).
    pub fn reflow(&mut self, columns: usize) {
        self.rows = reflow(&self.rows, columns);
    }

    /// The text of the rows, the wrapped ones joined, without trailing spaces.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for row in &self.rows {
            let line = row_text(row, 0, row.len().saturating_sub(1));
            out.push_str(line.trim_end());
            let wrapped = row
                .last()
                .is_some_and(|cell| cell.flags.contains(Flags::WRAPLINE));
            if !wrapped {
                out.push('\n');
            }
        }
        while out.ends_with('\n') {
            out.pop();
        }
        out
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// What the reading thread tells the window about the shell's commands.
#[derive(Debug, Clone)]
pub enum BlockEvent {
    /// A prompt is shown: the shell is integrated, the pane shows blocks.
    Prompt,
    /// Where the user's input starts on the grid (screen line, column).
    Input(usize, usize),
    /// A command runs: its line when known.
    Started {
        command: String,
        at: Instant,
        /// The first row of its output, from the top of the history.
        start: usize,
    },
    /// It ended: its code when given, its output.
    Finished {
        code: Option<i32>,
        output: Captured,
        at: Instant,
    },
    /// What the shell wrote before its first prompt (a greeting).
    Intro(Captured),
    Directory(PathBuf),
}

/// The running command, as the reading thread follows it.
#[derive(Debug, Clone)]
struct Output {
    /// The first row of its output, counted from the top of the history.
    start: usize,
}

/// The reading thread's follower of the marks.
#[derive(Debug, Default)]
pub struct Tracker {
    /// The shell has sent the mark of a command running: a prompt without one since the
    /// last means an abandoned line, not output to keep.
    proven: bool,
    prompted: bool,
    running: Option<Output>,
    /// Where the input starts, from the top of the history.
    input: Option<(usize, usize)>,
}

/// The line of `point` counted from the top of the history.
fn absolute<T>(term: &Term<T>, line: Line) -> usize {
    (term.grid().history_size() as i32 + line.0).max(0) as usize
}

/// The rows from `start` (from the top of the history) to the cursor, the cursor's when it
/// holds text, the blank ones at the end dropped.
fn capture<T>(term: &Term<T>, start: usize) -> Captured {
    let grid = term.grid();
    let history = grid.history_size();
    let cursor = grid.cursor.point;
    let end = if cursor.column.0 > 0 {
        cursor.line.0 + 1
    } else {
        cursor.line.0
    };
    let first = start as i32 - history as i32;
    let top = term.topmost_line().0;
    let truncated = first < top;
    let mut from = first.max(top);
    if end - from > MAX_ROWS as i32 {
        from = end - MAX_ROWS as i32;
    }
    let mut rows: Vec<Row<Cell>> = (from..end).map(|line| grid[Line(line)].clone()).collect();
    while rows.last().is_some_and(|row| row.is_clear()) {
        rows.pop();
    }
    Captured { rows, truncated }
}

/// The text from `from` to the cursor: the command line when the shell did not give it.
fn typed<T>(term: &Term<T>, from: (usize, usize)) -> String {
    let history = term.grid().history_size() as i32;
    let cursor = term.grid().cursor.point;
    let line = Line(from.0 as i32 - history);
    if line > cursor.line || line < term.topmost_line() {
        return String::new();
    }
    let start = Point::new(line, Column(from.1.min(term.columns() - 1)));
    let end = Point::new(cursor.line, term.last_column());
    let text = term.bounds_to_string(start, end);
    text.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

impl Tracker {
    /// Notes `mark`, parsed up to its end: the cursor stands where the shell put it.
    pub fn mark<T: EventListener>(&mut self, mark: Mark, term: &mut Term<T>, listener: &Listener) {
        let note = |event| listener.note(Note::Block(event));
        match mark {
            Mark::Directory(path) => note(BlockEvent::Directory(path)),
            Mark::Notify { title, body } => listener.note(Note::Notify(title, body)),
            Mark::InputStart => {
                let cursor = term.grid().cursor.point;
                self.input = Some((absolute(term, cursor.line), cursor.column.0));
                note(BlockEvent::Input(
                    cursor.line.0.max(0) as usize,
                    cursor.column.0,
                ));
            }
            Mark::Executed(command) => {
                if self.running.is_some() {
                    return;
                }
                let command = command
                    .filter(|c| !c.trim().is_empty())
                    .unwrap_or_else(|| self.input.map(|i| typed(term, i)).unwrap_or_default());
                let cursor = term.grid().cursor.point;
                let mut start = absolute(term, cursor.line);
                // The output starts on the next line when the shell left the cursor after the
                // command (no line feed seen yet).
                if cursor.column.0 > 0 {
                    start += 1;
                }
                self.running = Some(Output { start });
                note(BlockEvent::Started {
                    command: command.trim().to_owned(),
                    at: Instant::now(),
                    start,
                });
            }
            Mark::Finished(code) => {
                let Some(running) = self.running.take() else {
                    return;
                };
                self.proven = true;
                note(BlockEvent::Finished {
                    code,
                    output: capture(term, running.start),
                    at: Instant::now(),
                });
            }
            Mark::PromptStart => {
                if let Some(running) = self.running.take() {
                    // A prompt without the end of the command: it ended, its code unknown.
                    note(BlockEvent::Finished {
                        code: None,
                        output: capture(term, running.start),
                        at: Instant::now(),
                    });
                } else if !self.proven && !self.prompted {
                    let greeting = capture(term, 0);
                    if !greeting.is_empty() {
                        note(BlockEvent::Intro(greeting));
                    }
                }
                self.prompted = true;
                self.input = None;
                lift(term);
                note(BlockEvent::Prompt);
            }
        }
    }
}

/// Moves the cursor's line to the top of the screen and empties the history: what was above
/// is in its block already.
fn lift<T: EventListener>(term: &mut Term<T>) {
    let lines = term.screen_lines();
    let grid = term.grid_mut();
    let line = grid.cursor.point.line.0.max(0) as usize;
    if line > 0 {
        grid.scroll_up(&(Line(0)..Line(lines as i32)), line);
        grid.cursor.point.line = Line(0);
    }
    grid.clear_history();
    term.selection = None;
    term.scroll_display(alacritty_terminal::grid::Scroll::Bottom);
}

/// A finished command, as its block shows it.
#[derive(Debug, Clone)]
pub struct Block {
    pub id: u64,
    pub command: String,
    pub directory: Option<PathBuf>,
    /// The branch of the folder when it ran.
    pub branch: Option<String>,
    /// `None`: still running, or the shell gave no code.
    pub code: Option<i32>,
    pub finished: bool,
    pub duration: Duration,
    pub output: Captured,
    /// The user unfolded a long output.
    pub expanded: bool,
}

/// The command running in a pane, until its block is made.
#[derive(Debug, Clone)]
pub struct Running {
    pub command: String,
    pub directory: Option<PathBuf>,
    pub branch: Option<String>,
    pub started: Instant,
    /// The first row of its output, from the top of the history.
    pub start: usize,
}

/// The blocks of a pane, and what its shell is doing.
#[derive(Debug, Default)]
pub struct Session {
    /// A prompt mark came: the shell is integrated and the pane shows blocks.
    pub integrated: bool,
    pub blocks: Vec<Block>,
    pub running: Option<Running>,
    /// Where the user's input starts on the grid, at the prompt.
    pub input: Option<(usize, usize)>,
    /// The shell's folder, as its last mark said.
    pub directory: Option<PathBuf>,
    /// The block the keyboard went to (lot T-09): Ctrl+Shift+Up and Down move it, copying and
    /// running again take it rather than the last one. `None`: the prompt.
    pub chosen: Option<u64>,
    next: u64,
}

impl Session {
    /// Takes one event of the reading thread; `branch` is the folder's branch now. Returns the
    /// block a command just made.
    pub fn apply(&mut self, event: BlockEvent, branch: Option<String>) -> Option<&Block> {
        match event {
            BlockEvent::Prompt => {
                self.integrated = true;
                self.input = Some((0, 0));
            }
            BlockEvent::Input(line, column) => self.input = Some((line, column)),
            BlockEvent::Directory(path) => self.directory = Some(path),
            BlockEvent::Started { command, at, start } => {
                self.input = None;
                self.chosen = None;
                self.running = Some(Running {
                    command,
                    directory: self.directory.clone(),
                    branch,
                    started: at,
                    start,
                });
            }
            BlockEvent::Finished { code, output, at } => {
                let running = self.running.take()?;
                self.next += 1;
                self.blocks.push(Block {
                    id: self.next,
                    command: running.command,
                    directory: running.directory,
                    branch: running.branch,
                    code,
                    finished: true,
                    duration: at.saturating_duration_since(running.started),
                    output,
                    expanded: false,
                });
                return self.blocks.last();
            }
            BlockEvent::Intro(output) => {
                self.next += 1;
                self.blocks.push(Block {
                    id: self.next,
                    command: String::new(),
                    directory: None,
                    branch: None,
                    code: None,
                    finished: true,
                    duration: Duration::ZERO,
                    output,
                    expanded: true,
                });
            }
        }
        None
    }

    pub fn block_mut(&mut self, id: u64) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|b| b.id == id)
    }

    pub fn block(&self, id: u64) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id)
    }

    /// Moves the chosen block one command up (`up`) or down, past the last to the prompt; the
    /// shell's welcome, which ran no command, is passed over. Returns the index of the block
    /// chosen in `blocks`, `None` at the prompt.
    pub fn choose(&mut self, up: bool) -> Option<usize> {
        let commands: Vec<usize> = (0..self.blocks.len())
            .filter(|&i| !self.blocks[i].command.is_empty())
            .collect();
        let now = self
            .chosen
            .and_then(|id| commands.iter().position(|&i| self.blocks[i].id == id));
        let next = match (now, up) {
            (None, true) => commands.len().checked_sub(1),
            (None, false) => None,
            (Some(at), true) => Some(at.saturating_sub(1)),
            (Some(at), false) => Some(at + 1).filter(|&n| n < commands.len()),
        };
        let index = next.map(|n| commands[n]);
        self.chosen = index.map(|i| self.blocks[i].id);
        index
    }

    /// The chosen block, else the last that ran a command.
    pub fn chosen_or_last(&self) -> Option<&Block> {
        self.chosen
            .and_then(|id| self.block(id))
            .or_else(|| self.blocks.iter().rev().find(|b| !b.command.is_empty()))
    }

    /// The shell waits at its prompt: no command runs.
    pub fn at_prompt(&self) -> bool {
        self.integrated && self.running.is_none()
    }
}

/// How a block's output shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fold {
    /// Rows shown, from the end of the output.
    pub shown: usize,
    /// Rows hidden above them.
    pub hidden: usize,
}

impl Block {
    pub fn failed(&self) -> bool {
        self.code.is_some_and(|code| code != 0)
    }

    /// A long output shows its last rows: one for a success (its summary), more for a failure
    /// (the error is at the end), all of it once unfolded.
    pub fn fold(&self) -> Fold {
        fold(self.output.len(), self.failed(), self.expanded)
    }
}

/// `fold` for `rows` rows of output.
pub fn fold(rows: usize, failed: bool, expanded: bool) -> Fold {
    let keep = if failed {
        look::FOLD_KEEP_FAILED
    } else {
        look::FOLD_KEEP
    };
    if expanded || rows <= look::FOLD_FROM {
        Fold {
            shown: rows,
            hidden: 0,
        }
    } else {
        Fold {
            shown: keep,
            hidden: rows - keep,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::{GridSize, Pane};

    #[test]
    fn short_outputs_show_whole_and_long_ones_their_end() {
        assert_eq!(
            fold(3, false, false),
            Fold {
                shown: 3,
                hidden: 0
            }
        );
        let long = fold(39, false, false);
        assert_eq!(long.shown + long.hidden, 39);
        assert_eq!(long.shown, look::FOLD_KEEP);
        assert!(fold(39, true, false).shown > long.shown);
        assert_eq!(fold(39, false, true).hidden, 0);
    }

    #[test]
    fn the_keyboard_goes_from_command_to_command_then_back_to_the_prompt() {
        let mut session = Session::default();
        let now = Instant::now();
        session.apply(BlockEvent::Intro(Captured::default()), None);
        for command in ["ls", "cargo build"] {
            session.apply(
                BlockEvent::Started {
                    command: command.into(),
                    at: now,
                    start: 0,
                },
                None,
            );
            session.apply(
                BlockEvent::Finished {
                    code: Some(0),
                    output: Captured::default(),
                    at: now,
                },
                None,
            );
        }
        // Up from the prompt: the last command; up again: the first, and it stays there (the
        // welcome is no command).
        assert_eq!(session.choose(true), Some(2));
        assert_eq!(session.chosen_or_last().unwrap().command, "cargo build");
        assert_eq!(session.choose(true), Some(1));
        assert_eq!(session.choose(true), Some(1));
        assert_eq!(session.chosen_or_last().unwrap().command, "ls");
        assert_eq!(session.choose(false), Some(2));
        assert_eq!(session.choose(false), None);
        assert_eq!(session.chosen, None);
        // A command that starts takes the keyboard back to its prompt.
        session.choose(true);
        session.apply(
            BlockEvent::Started {
                command: "make".into(),
                at: now,
                start: 0,
            },
            None,
        );
        assert_eq!(session.chosen, None);
    }

    fn pane() -> Pane {
        Pane::detached(
            1,
            GridSize {
                columns: 30,
                lines: 8,
            },
            (8.0, 18.0),
        )
    }

    /// The blocks the marks of a session make, as the window gets them.
    fn session(pane: &Pane, bytes: &[u8]) -> Vec<BlockEvent> {
        pane.feed_marked(bytes);
        pane.drain_notes()
            .into_iter()
            .filter_map(|note| match note {
                Note::Block(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_command_its_output_and_its_code() {
        let pane = pane();
        let events = session(
            &pane,
            b"hello\r\n\x1b]133;A\x07\x1b]133;B\x07ls\r\n\x1b]133;C\x07a\r\nb\r\n\
              \x1b]133;D;2\x07\x1b]133;A\x07\x1b]133;B\x07",
        );
        let kinds: Vec<&str> = events
            .iter()
            .map(|e| match e {
                BlockEvent::Prompt => "prompt",
                BlockEvent::Input(..) => "input",
                BlockEvent::Started { .. } => "started",
                BlockEvent::Finished { .. } => "finished",
                BlockEvent::Intro(_) => "intro",
                BlockEvent::Directory(_) => "folder",
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "intro", "prompt", "input", "started", "finished", "prompt", "input"
            ]
        );
        let BlockEvent::Started { command, .. } = &events[3] else {
            panic!()
        };
        assert_eq!(command, "ls");
        let BlockEvent::Finished { code, output, .. } = &events[4] else {
            panic!()
        };
        assert_eq!(*code, Some(2));
        assert_eq!(output.text(), "a\nb");
        // The new prompt is the grid's first line, its history empty.
        let term = pane.term.lock();
        assert_eq!(term.grid().cursor.point.line, Line(0));
        assert_eq!(term.grid().history_size(), 0);
    }

    #[test]
    fn an_output_longer_than_the_screen_is_kept_whole() {
        let pane = pane();
        let mut bytes = b"\x1b]133;A\x07\x1b]133;C;cmdline_url=seq%2020\x07".to_vec();
        for n in 1..=20 {
            bytes.extend_from_slice(format!("{n}\r\n").as_bytes());
        }
        bytes.extend_from_slice(b"\x1b]133;D;0\x07\x1b]133;A\x07");
        let events = session(&pane, &bytes);
        let output = events.iter().find_map(|e| match e {
            BlockEvent::Finished { output, .. } => Some(output),
            _ => None,
        });
        let output = output.unwrap();
        assert_eq!(output.len(), 20);
        assert!(output.text().starts_with("1\n2\n") && output.text().ends_with("\n20"));
    }

    #[test]
    fn an_abandoned_line_is_dropped_once_the_shell_is_proven() {
        let pane = pane();
        let events = session(
            &pane,
            b"\x1b]133;A\x07\x1b]133;C\x07\x1b]133;D;0\x07\x1b]133;A\x07git sta^C\r\n\x1b]133;A\x07",
        );
        assert!(!events.iter().any(|e| matches!(e, BlockEvent::Intro(_))));
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, BlockEvent::Finished { .. }))
                .count(),
            1
        );
        let term = pane.term.lock();
        assert!(term.grid()[Line(0)].is_clear());
    }

    /// The rows of `text` fed to a pane `columns` wide, as a block copies them.
    fn rows(columns: usize, text: &str) -> Captured {
        let pane = Pane::detached(1, GridSize { columns, lines: 8 }, (8.0, 18.0));
        pane.feed(text.as_bytes());
        let term = pane.term.lock();
        let mut rows: Vec<Row<Cell>> = (0..8).map(|l| term.grid()[Line(l)].clone()).collect();
        while rows.last().is_some_and(Row::is_clear) {
            rows.pop();
        }
        Captured {
            rows,
            truncated: false,
        }
    }

    /// Lot Q-281: a TAB is copied once, without the room it crossed.
    #[test]
    fn a_tab_is_copied_as_a_tab() {
        let captured = rows(40, "a\tb\r\ncargo-target\t\tsrc\r\n");
        assert_eq!(captured.text(), "a\tb\ncargo-target\t\tsrc");
        assert_eq!(row_text(&captured.rows[1], 2, 24), "rgo-target\t\ts");
    }

    /// Lot Q-281: a finished block reflows with the screen, narrower then wider, losing
    /// nothing; a wide character that does not fit goes to the next row.
    #[test]
    fn a_block_reflows_as_the_screen() {
        let mut captured = rows(20, "0123456789abcdefghijKLMNO\r\nshort\r\n\r\nend\r\n");
        assert_eq!(captured.len(), 5);
        let text = captured.text();
        captured.reflow(8);
        assert_eq!(captured.len(), 7);
        assert!(captured.rows.iter().all(|row| row.len() == 8));
        assert_eq!(captured.text(), text);
        assert_eq!(row_text(&captured.rows[3], 0, 7), "O       ");
        captured.reflow(40);
        assert_eq!(captured.len(), 4);
        assert_eq!(captured.text(), text);
        let mut wide = rows(10, "abcdefgh\u{6f22}\u{5b57}\r\n");
        wide.reflow(9);
        assert_eq!(wide.text(), "abcdefgh\u{6f22}\u{5b57}");
        assert!(
            wide.rows[0][Column(8)]
                .flags
                .contains(Flags::LEADING_WIDE_CHAR_SPACER)
        );
        assert_eq!(wide.rows[1][Column(0)].c, '\u{6f22}');
    }
}
