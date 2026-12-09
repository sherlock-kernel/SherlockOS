//! The control sequences alacritty's engine leaves aside or gets wrong, which Inquiry handles
//! itself (lot L-15b, `docs/terminal.md`), as esctest2, the conformance suite, found them. The
//! reading thread finds them in the bytes, as it finds the shell's marks. One the engine ignores
//! is parsed whole, then applied to the grid; one it gets wrong is cancelled in its parser just
//! before its last byte (CAN, as a program could), then done here instead:
//!
//! - DECSTR, the soft reset (`CSI ! p`, ignored by the engine): part of xterm's `rs2` that
//!   `reset` and `tput init` write, and how the suite starts each of its tests;
//! - DECALN (`ESC # 8`): the engine fills the screen with `E` but leaves the margins and the
//!   cursor; they go to the whole screen and home;
//! - CUU, CUD, CNL, CPL (`CSI n A`, `B`, `E`, `F`, done here): the engine neither stops them at
//!   the scrolling region's margins nor counts them right in origin mode;
//! - CPR (`CSI 6 n`, done here): the cursor's place is relative to the scrolling region in
//!   origin mode; and its DEC form (`CSI ? 6 n`), which the engine does not answer;
//! - xterm's modes 47 and 1047 (the other screen, without 1049's saved cursor) and 1048 (save
//!   and restore the cursor), which the engine ignores; the other screen is cleared on the way
//!   in, as with 1049;
//! - DECRQCRA, the checksum of a rectangle (`CSI Pid ; Pp ; Pt ; Pl ; Pb ; Pr * y`), and
//!   XTREPORTSGR, the attributes a rectangle's cells share (`CSI Pt ; Pl ; Pb ; Pr # |`), both
//!   ignored by the engine: how the suite reads back what the screen shows, one cell at a time.
//!   Only a pane launched for the suite answers them (`Launch::read_back`): they let whatever a
//!   program prints read the screen back, and a user's pane has no use for that.
//!
//! A sequence may be split across two reads: the scanner keeps its state between them.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Attr, CharsetIndex, ClearMode, Color, Handler, Mode, NamedMode, NamedPrivateMode, PrivateMode,
    StandardCharset,
};

/// Longest parameter list kept; a longer sequence is none of ours.
const MAX_PARAMS: usize = 64;

/// CAN: cancels the sequence the engine's parser is in.
pub const CANCEL: u8 = 0x18;

/// One sequence of ours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sequence {
    /// DECSTR.
    SoftReset,
    /// DECALN.
    Align,
    /// CUU, CUD, CNL, CPL: rows up (negative) or down, and whether to the first column.
    Vertical(i32, bool),
    /// CPR, or its DEC form.
    CursorReport { dec: bool },
    /// DECSET (true) or DECRST of xterm's modes 47, 1047, 1048, in order.
    Modes(bool, Vec<u16>),
    /// DECRQCRA, its parameters.
    Checksum(Vec<u16>),
    /// XTREPORTSGR, its rectangle.
    Rendition(Vec<u16>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Ground,
    Escape,
    /// After `ESC #`.
    Hash,
    /// Inside a control sequence, its parameters collected; `?` first, or not.
    Params {
        dec: bool,
    },
    /// After an intermediate byte: `!`, `*` or `#`.
    Intermediate(u8),
}

/// The scanner of a stream of bytes.
#[derive(Debug)]
pub struct Scanner {
    state: State,
    params: Vec<u8>,
    read_back: bool,
}

impl Scanner {
    /// A scanner; it finds DECRQCRA and XTREPORTSGR only with `read_back`.
    pub fn new(read_back: bool) -> Self {
        Self {
            state: State::Ground,
            params: Vec::new(),
            read_back,
        }
    }

    /// The sequences that end in `bytes`, each with the offset just past its last byte.
    pub fn scan(&mut self, bytes: &[u8]) -> Vec<(usize, Sequence)> {
        let mut found = Vec::new();
        for (at, &byte) in bytes.iter().enumerate() {
            let mut done = |sequence| {
                found.push((at + 1, sequence));
                State::Ground
            };
            self.state = match (self.state, byte) {
                (_, 0x1b) => State::Escape,
                (State::Escape, b'#') => State::Hash,
                (State::Hash, b'8') => done(Sequence::Align),
                (State::Escape, b'[') => {
                    self.params.clear();
                    State::Params { dec: false }
                }
                (State::Params { dec: false }, b'?') if self.params.is_empty() => {
                    State::Params { dec: true }
                }
                (State::Params { dec }, b'0'..=b'9' | b';') if self.params.len() < MAX_PARAMS => {
                    self.params.push(byte);
                    State::Params { dec }
                }
                (State::Params { dec: false }, b'!' | b'*' | b'#') => State::Intermediate(byte),
                (State::Params { dec: false }, b'A' | b'B' | b'E' | b'F') => {
                    let rows = i32::from(self.numbers().first().copied().unwrap_or(0).max(1));
                    let up = matches!(byte, b'A' | b'F');
                    done(Sequence::Vertical(
                        if up { -rows } else { rows },
                        matches!(byte, b'E' | b'F'),
                    ))
                }
                (State::Params { dec }, b'n') if self.params == b"6" => {
                    done(Sequence::CursorReport { dec })
                }
                (State::Params { dec: true }, b'h' | b'l') => {
                    let modes: Vec<u16> = self
                        .numbers()
                        .into_iter()
                        .filter(|m| matches!(m, 47 | 1047 | 1048))
                        .collect();
                    if modes.is_empty() {
                        State::Ground
                    } else {
                        done(Sequence::Modes(byte == b'h', modes))
                    }
                }
                (State::Intermediate(b'!'), b'p') => done(Sequence::SoftReset),
                (State::Intermediate(b'*'), b'y') if self.read_back => {
                    done(Sequence::Checksum(self.numbers()))
                }
                (State::Intermediate(b'#'), b'|') if self.read_back => {
                    done(Sequence::Rendition(self.numbers()))
                }
                _ => State::Ground,
            };
        }
        found
    }

    /// The parameters, an empty one as 0.
    fn numbers(&self) -> Vec<u16> {
        self.params
            .split(|&b| b == b';')
            .map(|p| {
                std::str::from_utf8(p)
                    .ok()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(0)
            })
            .collect()
    }
}

impl Sequence {
    /// Whether the engine gets it wrong: it is cancelled in its parser before its last byte.
    pub fn replaces_the_engine(&self) -> bool {
        matches!(self, Self::Vertical(..) | Self::CursorReport { .. })
    }

    /// Applies the sequence to `term`; what to write back to the program, if anything.
    pub fn apply<T: EventListener>(&self, term: &mut Term<T>) -> Option<String> {
        match self {
            Self::SoftReset => soft_reset(term),
            Self::Align => {
                // After the engine's own: the margins go, the cursor goes home.
                term.set_scrolling_region(1, None);
                term.goto(0, 0);
            }
            Self::Vertical(rows, first_column) => vertical(term, *rows, *first_column),
            Self::CursorReport { dec } => return Some(cursor_report(term, *dec)),
            Self::Modes(set, modes) => {
                for &mode in modes {
                    xterm_mode(term, *set, mode);
                }
            }
            Self::Checksum(params) => return Some(checksum(term, params)),
            Self::Rendition(params) => return Some(rendition(term, params)),
        }
        None
    }
}

/// CUU, CUD, CNL, CPL, as xterm does them: a cursor inside the scrolling region stops at its
/// margin, one outside it at the edge of the screen; the column stays, or goes to the first.
fn vertical<T: EventListener>(term: &mut Term<T>, rows: i32, first_column: bool) {
    let (top, bottom) = scrolling_region(term);
    let last = term.screen_lines() as i32 - 1;
    let line = term.grid().cursor.point.line.0;
    let target = if rows < 0 {
        let limit = if line >= top { top } else { 0 };
        line.saturating_add(rows).max(limit)
    } else {
        let limit = if line <= bottom { bottom } else { last };
        line.saturating_add(rows).min(limit)
    };
    let cursor = &mut term.grid_mut().cursor;
    cursor.point.line = Line(target);
    if first_column {
        cursor.point.column = Column(0);
    }
    cursor.input_needs_wrap = false;
}

/// xterm's modes 47 and 1047 (the other screen) and 1048 (the saved cursor). Leaving the other
/// screen with 1047 clears it first; with 47 it stays.
fn xterm_mode<T: EventListener>(term: &mut Term<T>, set: bool, mode: u16) {
    let other = term.mode().contains(TermMode::ALT_SCREEN);
    match (mode, set) {
        (1048, true) => term.save_cursor_position(),
        (1048, false) => term.restore_cursor_position(),
        (47 | 1047, true) if !other => term.swap_alt(),
        (47 | 1047, false) if other => {
            if mode == 1047 {
                term.clear_screen(ClearMode::All);
            }
            term.swap_alt();
        }
        _ => {}
    }
}

/// CPR's answer, `CSI row ; column R`, from 1, the row relative to the scrolling region in
/// origin mode; the DEC form, `CSI ? row ; column R`, as xterm answers it (without the page).
fn cursor_report<T: EventListener>(term: &mut Term<T>, dec: bool) -> String {
    let point = term.grid().cursor.point;
    let top = if term.mode().contains(TermMode::ORIGIN) {
        scrolling_region(term).0
    } else {
        0
    };
    let row = (point.line.0 - top).max(0) + 1;
    let column = point.column.0 + 1;
    if dec {
        format!("\x1b[?{row};{column}R")
    } else {
        format!("\x1b[{row};{column}R")
    }
}

/// DECSTR, as xterm does it: the cursor shown, insert and origin modes off, autowrap on (xterm's
/// default, which `reset` expects), the cursor keys and the keypad in normal mode, the scrolling
/// region the whole screen, the attributes and the character sets to their defaults, and the
/// saved cursor at the home position. The cursor itself does not move, and the screen stays.
fn soft_reset<T: EventListener>(term: &mut Term<T>) {
    let cursor = term.grid().cursor.point;
    term.set_private_mode(PrivateMode::Named(NamedPrivateMode::ShowCursor));
    term.unset_mode(Mode::Named(NamedMode::Insert));
    term.unset_private_mode(PrivateMode::Named(NamedPrivateMode::Origin));
    term.set_private_mode(PrivateMode::Named(NamedPrivateMode::LineWrap));
    term.unset_private_mode(PrivateMode::Named(NamedPrivateMode::CursorKeys));
    term.unset_keypad_application_mode();
    term.set_scrolling_region(1, None);
    term.terminal_attribute(Attr::Reset);
    for index in [
        CharsetIndex::G0,
        CharsetIndex::G1,
        CharsetIndex::G2,
        CharsetIndex::G3,
    ] {
        term.configure_charset(index, StandardCharset::Ascii);
    }
    term.set_active_charset(CharsetIndex::G0);
    // The saved cursor: home, with the attributes just reset.
    term.goto(0, 0);
    term.save_cursor_position();
    term.goto(cursor.line.0, cursor.column.0);
}

/// The rows of the scrolling region, from 0, read through the engine's own origin mode: the
/// region is not public. The cursor comes back as it was, its pending wrap too.
fn scrolling_region<T: EventListener>(term: &mut Term<T>) -> (i32, i32) {
    let cursor = term.grid().cursor.clone();
    let origin = term.mode().contains(TermMode::ORIGIN);
    if !origin {
        term.set_private_mode(PrivateMode::Named(NamedPrivateMode::Origin));
    }
    term.goto(0, 0);
    let top = term.grid().cursor.point.line.0;
    let lines = term.screen_lines() as i32;
    term.goto(lines, 0);
    let bottom = term.grid().cursor.point.line.0;
    if !origin {
        term.unset_private_mode(PrivateMode::Named(NamedPrivateMode::Origin));
    }
    term.grid_mut().cursor = cursor;
    (top, bottom)
}

/// The cells of a rectangle given as `top ; left ; bottom ; right`, from 1, a missing or 0 value
/// its default (the whole screen): relative to the scrolling region in origin mode, clamped to
/// the screen (to the region in origin mode). Rows and columns from 0; empty when the
/// rectangle is.
fn rectangle<T: EventListener>(
    term: &mut Term<T>,
    params: &[u16],
) -> (
    std::ops::RangeInclusive<usize>,
    std::ops::RangeInclusive<usize>,
) {
    let param = |index: usize| params.get(index).copied().map_or(0, usize::from);
    let (first, last) = if term.mode().contains(TermMode::ORIGIN) {
        let (top, bottom) = scrolling_region(term);
        (top.max(0) as usize, bottom.max(0) as usize)
    } else {
        (0, term.screen_lines() - 1)
    };
    let columns = term.columns();
    let or = |value: usize, default: usize| if value == 0 { default } else { value };
    let top = first + or(param(0), 1) - 1;
    let left = or(param(1), 1) - 1;
    let bottom = (first + or(param(2), last - first + 1) - 1).min(last);
    let right = (or(param(3), columns) - 1).min(columns - 1);
    (top..=bottom, left..=right)
}

/// DECRQCRA's answer, `DCS Pid ! ~ XXXX ST`, for `Pid ; Pp` then the rectangle: the 16-bit sum
/// of the characters, an empty cell counted as a space (xterm since patch 334), attributes left
/// out; an empty rectangle sums to 0.
fn checksum<T: EventListener>(term: &mut Term<T>, params: &[u16]) -> String {
    let id = params.first().copied().unwrap_or(0);
    let (lines, columns) = rectangle(term, params.get(2..).unwrap_or_default());
    let grid = term.grid();
    let mut sum: u32 = 0;
    for line in lines {
        let row = &grid[Line(line as i32)];
        for column in columns.clone() {
            let cell = &row[Column(column)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            let c = if cell.c == '\0' { ' ' } else { cell.c };
            sum = sum.wrapping_add(u32::from(c));
        }
    }
    format!("\x1bP{id}!~{:04X}\x1b\\", sum & 0xffff)
}

/// XTREPORTSGR's answer, `CSI Ps ; … m`: the attributes and colors every cell of the rectangle
/// has, as xterm writes them (`0` first, an indexed color past 15 as `38:5:n`, a true color as
/// `38:2::r:g:b`). An empty rectangle has none but `0`.
fn rendition<T: EventListener>(term: &mut Term<T>, params: &[u16]) -> String {
    let (lines, columns) = rectangle(term, params);
    let grid = term.grid();
    let mut common: Option<Vec<String>> = None;
    for line in lines {
        for column in columns.clone() {
            let cell = &grid[Line(line as i32)][Column(column)];
            let codes = cell_rendition(cell.flags, cell.fg, cell.bg);
            common = Some(match common {
                None => codes,
                Some(kept) => kept.into_iter().filter(|c| codes.contains(c)).collect(),
            });
        }
    }
    let mut answer = String::from("\x1b[0");
    for code in common.unwrap_or_default() {
        answer.push(';');
        answer.push_str(&code);
    }
    answer.push('m');
    answer
}

/// The SGR codes of a cell, its default colors left out.
fn cell_rendition(flags: Flags, fg: Color, bg: Color) -> Vec<String> {
    let mut codes: Vec<String> = [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::UNDERLINE, "4"),
        (Flags::INVERSE, "7"),
        (Flags::HIDDEN, "8"),
        (Flags::STRIKEOUT, "9"),
        (Flags::DOUBLE_UNDERLINE, "21"),
    ]
    .into_iter()
    .filter(|(flag, _)| flags.contains(*flag))
    .map(|(_, code)| code.to_owned())
    .collect();
    codes.extend(color_rendition(fg, 30, 90, 38));
    codes.extend(color_rendition(bg, 40, 100, 48));
    codes
}

/// A color as SGR writes it: `base + n` for the first eight, `bright + n` for the next eight,
/// `extended:5:n` past them, `extended:2::r:g:b` for a true color; none for the default.
fn color_rendition(color: Color, base: u16, bright: u16, extended: u16) -> Option<String> {
    let index = match color {
        Color::Spec(rgb) => return Some(format!("{extended}:2::{}:{}:{}", rgb.r, rgb.g, rgb.b)),
        Color::Indexed(index) => u16::from(index),
        Color::Named(named) if (named as usize) < 16 => named as u16,
        Color::Named(_) => return None,
    };
    Some(match index {
        0..8 => (base + index).to_string(),
        8..16 => (bright + index - 8).to_string(),
        _ => format!("{extended}:5:{index}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::{GridSize, Pane};

    fn scan(checksums: bool, chunks: &[&[u8]]) -> Vec<Sequence> {
        let mut scanner = Scanner::new(checksums);
        chunks
            .iter()
            .flat_map(|chunk| scanner.scan(chunk))
            .map(|(_, s)| s)
            .collect()
    }

    #[test]
    fn sequences_are_found_whole_or_split() {
        assert_eq!(
            scan(true, &[b"ab\x1b[1;0;2;3;2;3*y"]),
            [Sequence::Checksum(vec![1, 0, 2, 3, 2, 3])]
        );
        assert_eq!(
            scan(true, &[b"\x1b[7;;", b"1;1*", b"y"]),
            [Sequence::Checksum(vec![7, 0, 1, 1])]
        );
        assert_eq!(scan(false, &[b"\x1b[", b"!p"]), [Sequence::SoftReset]);
        // Others are not ours, and a checksum is only found when asked for.
        assert!(scan(true, &[b"\x1b[2J\x1b[1;2y\x1b[1*x\x1b]0;*y\x07\x1b[?1!p"]).is_empty());
        assert!(scan(false, &[b"\x1b[1;0;1;1;1;1*y"]).is_empty());
        assert_eq!(
            scan(false, &[b"\x1b[A\x1b[3B\x1b[0E\x1b[2F\x1b#8"]),
            [
                Sequence::Vertical(-1, false),
                Sequence::Vertical(3, false),
                Sequence::Vertical(1, true),
                Sequence::Vertical(-2, true),
                Sequence::Align,
            ]
        );
        assert_eq!(
            scan(false, &[b"\x1b[6n\x1b[?6n\x1b[5n\x1b[?2A\x1b[>6n"]),
            [
                Sequence::CursorReport { dec: false },
                Sequence::CursorReport { dec: true },
            ]
        );
    }

    fn pane(columns: usize, lines: usize) -> Pane {
        Pane::detached(1, GridSize { columns, lines }, (8.0, 16.0))
    }

    fn sum(pane: &Pane, params: &[u16]) -> String {
        Sequence::Checksum(params.to_vec())
            .apply(&mut pane.term.lock())
            .unwrap()
    }

    #[test]
    fn the_checksum_counts_characters_and_empty_cells_as_spaces() {
        let pane = pane(10, 4);
        pane.feed(b"AB\r\n\x1b[1mC");
        assert_eq!(sum(&pane, &[3, 0, 1, 1, 1, 1]), "\x1bP3!~0041\x1b\\");
        let two = format!("\x1bP4!~{:04X}\x1b\\", 65 + 66 + 67 + 32);
        assert_eq!(sum(&pane, &[4, 0, 1, 1, 2, 2]), two);
        // The whole screen by default: 40 cells, 37 of them empty.
        let all = format!("\x1bP5!~{:04X}\x1b\\", 65 + 66 + 67 + 37 * 32);
        assert_eq!(sum(&pane, &[5]), all);
        // Clamped to the screen.
        assert_eq!(sum(&pane, &[6, 0, 4, 10, 99, 99]), "\x1bP6!~0020\x1b\\");
    }

    #[test]
    fn in_origin_mode_the_checksum_is_relative_to_the_region() {
        let pane = pane(10, 6);
        pane.feed(b"\x1b[3;1HX\x1b[2;4r\x1b[?6h\x1b[3;5H");
        assert_eq!(sum(&pane, &[1, 0, 2, 1, 2, 1]), "\x1bP1!~0058\x1b\\");
        // The cursor did not move.
        assert_eq!(pane.term.lock().grid().cursor.point.line.0, 3);
        assert_eq!(pane.term.lock().grid().cursor.point.column.0, 4);
    }

    fn cursor(pane: &Pane) -> (i32, usize) {
        let point = pane.term.lock().grid().cursor.point;
        (point.line.0, point.column.0)
    }

    fn apply(pane: &Pane, sequence: Sequence) -> Option<String> {
        sequence.apply(&mut pane.term.lock())
    }

    #[test]
    fn vertical_moves_stop_at_the_margins_from_inside_the_region() {
        let pane = pane(10, 10);
        // A region of rows 3 to 6 (2 to 5 from 0), the cursor inside it.
        pane.feed(b"\x1b[3;6r\x1b[4;5H");
        apply(&pane, Sequence::Vertical(99, false));
        assert_eq!(cursor(&pane), (5, 4));
        apply(&pane, Sequence::Vertical(-99, true));
        assert_eq!(cursor(&pane), (2, 0));
        // Outside it, up to the edge of the screen.
        pane.feed(b"\x1b[8;3H");
        apply(&pane, Sequence::Vertical(99, false));
        assert_eq!(cursor(&pane), (9, 2));
        pane.feed(b"\x1b[2;3H");
        apply(&pane, Sequence::Vertical(-99, false));
        assert_eq!(cursor(&pane), (0, 2));
        // In origin mode, one row up is one row up.
        pane.feed(b"\x1b[?6h\x1b[3;1H");
        apply(&pane, Sequence::Vertical(-1, false));
        assert_eq!(cursor(&pane), (3, 0));
    }

    #[test]
    fn the_cursor_report_is_relative_to_the_region_in_origin_mode() {
        let pane = pane(10, 10);
        pane.feed(b"\x1b[3;6r\x1b[5;4H");
        let report = |dec| apply(&pane, Sequence::CursorReport { dec }).unwrap();
        assert_eq!(report(false), "\x1b[5;4R");
        pane.feed(b"\x1b[?6h\x1b[2;4H");
        assert_eq!(report(false), "\x1b[2;4R");
        assert_eq!(report(true), "\x1b[?2;4R");
    }

    #[test]
    fn alignment_clears_the_margins_and_homes_the_cursor() {
        let pane = pane(10, 10);
        pane.feed(b"\x1b[3;6r\x1b[5;4H\x1b#8");
        apply(&pane, Sequence::Align);
        assert_eq!(cursor(&pane), (0, 0));
        assert_eq!(scrolling_region(&mut pane.term.lock()), (0, 9));
        assert_eq!(pane.term.lock().grid()[Line(9)][Column(9)].c, 'E');
    }

    #[test]
    fn xterm_s_other_screen_modes_and_saved_cursor() {
        let pane = pane(10, 4);
        assert_eq!(
            scan(false, &[b"\x1b[?1;47h\x1b[?1048l\x1b[?25h\x1b[?1047;1048h"]),
            [
                Sequence::Modes(true, vec![47]),
                Sequence::Modes(false, vec![1048]),
                Sequence::Modes(true, vec![1047, 1048]),
            ]
        );
        pane.feed(b"main\x1b[2;3H");
        apply(&pane, Sequence::Modes(true, vec![1048]));
        pane.feed(b"\x1b[4;4H");
        apply(&pane, Sequence::Modes(false, vec![1048]));
        assert_eq!(cursor(&pane), (1, 2));
        let first = |pane: &Pane| pane.term.lock().grid()[Line(0)][Column(0)].c;
        apply(&pane, Sequence::Modes(true, vec![1047]));
        assert!(pane.mode().contains(TermMode::ALT_SCREEN));
        pane.feed(b"\x1b[Halt");
        assert_eq!(first(&pane), 'a');
        apply(&pane, Sequence::Modes(false, vec![1047]));
        assert!(!pane.mode().contains(TermMode::ALT_SCREEN));
        assert_eq!(first(&pane), 'm');
    }

    #[test]
    fn the_rendition_is_what_the_cells_share_as_xterm_writes_it() {
        let pane = pane(10, 4);
        assert_eq!(
            scan(true, &[b"\x1b[1;2;1;2#|"]),
            [Sequence::Rendition(vec![1, 2, 1, 2])]
        );
        assert!(scan(false, &[b"\x1b[1;2;1;2#|"]).is_empty());
        pane.feed(b"a\x1b[1;3;31;44mb\x1b[0;7;38:5:200;48;2;1;2;3mc\x1b[0;9;93mdd");
        let report = |params: &[u16]| apply(&pane, Sequence::Rendition(params.to_vec())).unwrap();
        assert_eq!(report(&[1, 1, 1, 1]), "\x1b[0m");
        assert_eq!(report(&[1, 2, 1, 2]), "\x1b[0;1;3;31;44m");
        assert_eq!(report(&[1, 3, 1, 3]), "\x1b[0;7;38:5:200;48:2::1:2:3m");
        assert_eq!(report(&[1, 4, 1, 5]), "\x1b[0;9;93m");
        // What two cells share.
        assert_eq!(report(&[1, 2, 1, 4]), "\x1b[0m");
    }

    #[test]
    fn the_soft_reset_resets_modes_and_region_but_not_the_cursor_or_the_screen() {
        let pane = pane(10, 6);
        pane.feed(b"\x1b[2;4r\x1b[?6h\x1b[4h\x1b[?7l\x1b[?25l\x1b[1;7m\x1b(0\x1b[2;3Hq");
        let mut term = pane.term.lock();
        Sequence::SoftReset.apply(&mut term);
        let mode = *term.mode();
        assert!(!mode.contains(TermMode::ORIGIN) && !mode.contains(TermMode::INSERT));
        assert!(mode.contains(TermMode::LINE_WRAP) && mode.contains(TermMode::SHOW_CURSOR));
        let cursor = term.grid().cursor.clone();
        assert_eq!((cursor.point.line.0, cursor.point.column.0), (2, 3));
        assert!(cursor.template.flags.is_empty());
        // The region is the whole screen again.
        assert_eq!(scrolling_region(&mut term), (0, 5));
        // The line drawing set is gone; what it drew stays.
        drop(term);
        pane.feed(b"q\x1b8");
        let term = pane.term.lock();
        assert_eq!(term.grid()[Line(2)][Column(2)].c, '─');
        assert_eq!(term.grid()[Line(2)][Column(3)].c, 'q');
        // The saved cursor is home.
        assert_eq!(term.grid().cursor.point.line.0, 0);
        assert_eq!(term.grid().cursor.point.column.0, 0);
    }
}
