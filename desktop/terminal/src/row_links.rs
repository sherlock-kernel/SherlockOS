//! The links of a finished block's output (lot T-07b): its rows are copies, out of the grid,
//! so the grid's search does not reach them. Found under the pointer, on the line it wraps
//! into, in this order:
//!
//! - a link a program marked (OSC 8), its address the program's;
//! - an address written out (`https://`, `mailto:`, `file://`, `ftp://`), without the
//!   punctuation that ends a sentence;
//! - a path the output names (`src/main.rs:12:5`, `~/notes.txt`, `/etc/hosts`), read from the
//!   block's folder, and only when something is there: its line and column are shown in the
//!   link but not used (the file opens in its application).

use std::path::{Path, PathBuf};

use alacritty_terminal::grid::Row;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell, Flags};

/// What a link opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Url(String),
    Path(PathBuf),
}

/// A link found: its first and last cells (line, column), and what it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub target: Target,
}

const SCHEMES: [&str; 5] = ["https://", "http://", "mailto:", "file://", "ftp://"];

/// A character of the logical line, where it stands, and the link its program marked.
struct Char {
    c: char,
    at: (usize, usize),
    marked: Option<alacritty_terminal::term::cell::Hyperlink>,
}

/// The link at `at` in `rows`, with `folder` for the paths that do not start at the root.
pub fn at(rows: &[Row<Cell>], at: (usize, usize), folder: Option<&Path>) -> Option<Found> {
    let (line, column) = at;
    let row = rows.get(line)?;
    if column >= row.len() {
        return None;
    }
    let wraps = |l: usize| {
        rows[l]
            .last()
            .is_some_and(|c| c.flags.contains(Flags::WRAPLINE))
    };
    let mut first = line;
    while first > 0 && wraps(first - 1) {
        first -= 1;
    }
    let mut last = line;
    while last + 1 < rows.len() && wraps(last) {
        last += 1;
    }
    let mut chars = Vec::new();
    for (l, row) in rows.iter().enumerate().take(last + 1).skip(first) {
        for c in 0..row.len() {
            let cell = &row[Column(c)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            chars.push(Char {
                c: cell.c,
                at: (l, c),
                marked: cell.hyperlink(),
            });
        }
    }
    // The character under the pointer, or the wide one whose spacer it is.
    let index = chars.iter().rposition(|ch| ch.at <= at)?;
    marked(&chars, index)
        .or_else(|| written(&chars, index))
        .or_else(|| named(&chars, index, folder))
}

fn marked(chars: &[Char], index: usize) -> Option<Found> {
    let link = chars[index]
        .marked
        .clone()
        .filter(|l| !crate::graphics::is_mark(l.uri()))?;
    let same = |i: usize| chars[i].marked.as_ref() == Some(&link);
    let mut start = index;
    while start > 0 && same(start - 1) {
        start -= 1;
    }
    let mut end = index;
    while end + 1 < chars.len() && same(end + 1) {
        end += 1;
    }
    Some(Found {
        start: chars[start].at,
        end: chars[end].at,
        target: Target::Url(link.uri().to_owned()),
    })
}

/// Whether `c` may go on an address: no space, quote, bracket nor control.
fn in_address(c: char) -> bool {
    !(c.is_whitespace() || c.is_control() || "<>\"'`{}|\\^".contains(c))
}

fn written(chars: &[Char], index: usize) -> Option<Found> {
    let text: Vec<char> = chars.iter().map(|ch| ch.c).collect();
    // The run of address characters around the pointer, then a scheme inside it.
    let mut start = index;
    while start > 0 && in_address(text[start - 1]) {
        start -= 1;
    }
    let mut end = index;
    while end + 1 < text.len() && in_address(text[end + 1]) {
        end += 1;
    }
    if !in_address(text[index]) {
        return None;
    }
    let run: String = text[start..=end].iter().collect();
    let (offset, _) = SCHEMES
        .iter()
        .filter_map(|scheme| run.find(scheme).map(|at| (at, scheme)))
        .min_by_key(|(at, _)| *at)?;
    let from = start + run[..offset].chars().count();
    let url = crate::urls::trimmed(&run[offset..]);
    let to = from + url.chars().count().checked_sub(1)?;
    if !(from..=to).contains(&index) || SCHEMES.contains(&url) {
        return None;
    }
    Some(Found {
        start: chars[from].at,
        end: chars[to].at,
        target: Target::Url(url.to_owned()),
    })
}

/// Whether `c` may go on a path the output names.
fn in_path(c: char) -> bool {
    c.is_alphanumeric() || "._-/~+@%:".contains(c)
}

fn named(chars: &[Char], index: usize, folder: Option<&Path>) -> Option<Found> {
    let text: Vec<char> = chars.iter().map(|ch| ch.c).collect();
    if !in_path(text[index]) {
        return None;
    }
    let mut start = index;
    while start > 0 && in_path(text[start - 1]) {
        start -= 1;
    }
    let mut end = index;
    while end + 1 < text.len() && in_path(text[end + 1]) {
        end += 1;
    }
    let word: String = text[start..=end].iter().collect();
    // What ends a sentence, then `:line` and `:line:column`, are not of the path.
    let word = word.trim_end_matches(['.', ',', ';', ':']);
    let path = without_position(word);
    if !path.contains('/') || path.contains("://") {
        return None;
    }
    let path = if let Some(rest) = path.strip_prefix("~/") {
        std::env::var_os("HOME").map(PathBuf::from)?.join(rest)
    } else if path.starts_with('/') {
        PathBuf::from(path)
    } else {
        folder?.join(path)
    };
    std::fs::symlink_metadata(&path).ok()?;
    let to = start + word.chars().count() - 1;
    if !(start..=to).contains(&index) {
        return None;
    }
    Some(Found {
        start: chars[start].at,
        end: chars[to].at,
        target: Target::Path(path),
    })
}

/// `src/main.rs:12:5` → `src/main.rs`.
fn without_position(word: &str) -> &str {
    let mut path = word;
    for _ in 0..2 {
        if let Some((before, after)) = path.rsplit_once(':')
            && !after.is_empty()
            && after.chars().all(|c| c.is_ascii_digit())
        {
            path = before;
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::{GridSize, Pane};
    use alacritty_terminal::index::Line;

    /// The rows a pane shows once fed `text`.
    fn rows(text: &str) -> Vec<Row<Cell>> {
        let pane = Pane::detached(
            1,
            GridSize {
                columns: 40,
                lines: 6,
            },
            crate::grid::cell_size(14.0),
        );
        pane.feed(text.as_bytes());
        let term = pane.term.lock();
        (0..6).map(|l| term.grid()[Line(l)].clone()).collect()
    }

    #[test]
    fn an_output_s_links_its_addresses_and_the_paths_it_names() {
        let folder = std::env::temp_dir().join(format!("inquiry-rows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/main.rs"), "fn main() {}").unwrap();
        let rows = rows(
            "  --> src/main.rs:12:5\r\n\
             voir https://example.org/docs.\r\n\
             absent/chemin.rs et 3/4\r\n\
             \x1b]8;;file:///tmp\x1b\\ici\x1b]8;;\x1b\\ fin\r\n",
        );
        let found = at(&rows, (0, 8), Some(&folder)).unwrap();
        assert_eq!(found.target, Target::Path(folder.join("src/main.rs")));
        assert_eq!((found.start, found.end), ((0, 6), (0, 21)));
        let url = at(&rows, (1, 10), Some(&folder)).unwrap();
        assert_eq!(url.target, Target::Url("https://example.org/docs".into()));
        assert_eq!((url.start, url.end), ((1, 5), (1, 28)));
        // Nothing there, or no path at all: no link.
        assert_eq!(at(&rows, (2, 3), Some(&folder)), None);
        assert_eq!(at(&rows, (2, 21), Some(&folder)), None);
        assert_eq!(at(&rows, (1, 1), Some(&folder)), None);
        let marked = at(&rows, (3, 1), None).unwrap();
        assert_eq!(marked.target, Target::Url("file:///tmp".into()));
        assert_eq!((marked.start, marked.end), ((3, 0), (3, 2)));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_link_goes_on_where_its_line_wraps() {
        let long = format!("https://example.org/{}", "a".repeat(40));
        let rows = rows(&format!("{long}\r\n"));
        let found = at(&rows, (1, 3), None).unwrap();
        assert_eq!(found.target, Target::Url(long));
        assert_eq!((found.start, found.end), ((0, 0), (1, 19)));
    }

    #[test]
    fn a_position_after_a_path_is_not_of_it() {
        assert_eq!(without_position("src/main.rs:12:5"), "src/main.rs");
        assert_eq!(without_position("src/main.rs:12"), "src/main.rs");
        assert_eq!(without_position("a/b"), "a/b");
    }
}
