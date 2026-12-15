//! The links of the grid: those a program marks (OSC 8, lot T-08: `ls --hyperlink`, GCC,
//! systemd), then the addresses written out, found under the pointer on the line it wraps
//! into, without the punctuation that ends a sentence. The web and mail open
//! (`sherlock_app::outside`), and this machine's files (`files`, lot T-07).

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Direction, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};

/// What starts a link, then what it goes on with: no space, quote, bracket nor control.
const PATTERN: &str = "(https?://|mailto:|file://|ftp://)[^\\s<>\"'`{}|\\\\^\u{0}-\u{1f}\u{7f}]+";

/// The search of links, built once.
pub struct Links(Option<RegexSearch>);

impl Default for Links {
    fn default() -> Self {
        Self(RegexSearch::new(PATTERN).ok())
    }
}

/// A link found: where it lies, and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub range: Match,
    pub url: String,
}

/// `text` without what follows a link in a sentence: a full stop, a comma, a closing bracket
/// it did not open.
pub fn trimmed(text: &str) -> &str {
    let mut end = text.len();
    loop {
        let Some(last) = text[..end].chars().next_back() else {
            return "";
        };
        let unbalanced = last == ')' && {
            let kept = &text[..end];
            kept.matches(')').count() > kept.matches('(').count()
        };
        if matches!(last, '.' | ',' | ';' | ':' | '!' | '?') || unbalanced {
            end -= last.len_utf8();
        } else {
            return &text[..end];
        }
    }
}

impl Links {
    /// The link at `point`, if one covers it.
    pub fn at<T>(&mut self, term: &Term<T>, point: Point) -> Option<Link> {
        if point.line < term.topmost_line()
            || point.line > term.bottommost_line()
            || point.column.0 >= term.columns()
        {
            return None;
        }
        let start = term.line_search_left(point);
        let end = term.line_search_right(point);
        if let Some(link) = marked(term, point, start, end) {
            return Some(link);
        }
        let regex = self.0.as_mut()?;
        let found = RegexIter::new(start, end, Direction::Right, term, regex)
            .find(|m| m.contains(&point))?;
        let text = term.bounds_to_string(*found.start(), *found.end());
        let url = trimmed(&text).to_owned();
        // What was cut is ASCII punctuation: one cell each.
        let cut = text.chars().count() - url.chars().count();
        let mut last = *found.end();
        for _ in 0..cut {
            last = if last.column.0 == 0 {
                Point::new(last.line - 1, Column(term.columns().saturating_sub(1)))
            } else {
                Point::new(last.line, last.column - 1)
            };
        }
        if url.is_empty() || point > last {
            return None;
        }
        Some(Link {
            range: *found.start()..=last,
            url,
        })
    }
}

/// The link a program marked (OSC 8) at `point`: the cells around it that carry the same one,
/// on the line it wraps into. Its address is the program's, shown on its own text.
fn marked<T>(term: &Term<T>, point: Point, start: Point, end: Point) -> Option<Link> {
    let grid = term.grid();
    let link = grid[point]
        .hyperlink()
        .filter(|l| !crate::graphics::is_mark(l.uri()))?;
    let same = |p: Point| grid[p].hyperlink().as_ref() == Some(&link);
    let last_column = Column(term.columns().saturating_sub(1));
    let before = |p: Point| {
        if p.column.0 > 0 {
            Some(Point::new(p.line, p.column - 1))
        } else if p.line > start.line {
            Some(Point::new(p.line - 1, last_column))
        } else {
            None
        }
    };
    let after = |p: Point| {
        if p.column < last_column {
            Some(Point::new(p.line, p.column + 1))
        } else if p.line < end.line {
            Some(Point::new(p.line + 1, Column(0)))
        } else {
            None
        }
    };
    let mut first = point;
    while let Some(p) = before(first).filter(|p| same(*p)) {
        first = p;
    }
    let mut last = point;
    while let Some(p) = after(last).filter(|p| same(*p)) {
        last = p;
    }
    Some(Link {
        range: first..=last,
        url: link.uri().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_s_punctuation_is_not_the_link_s() {
        assert_eq!(trimmed("https://example.org."), "https://example.org");
        assert_eq!(
            trimmed("https://example.org/a_(b)"),
            "https://example.org/a_(b)"
        );
        assert_eq!(trimmed("https://example.org/a)."), "https://example.org/a");
        assert_eq!(trimmed("https://x.org/?q=1,"), "https://x.org/?q=1");
    }
}
