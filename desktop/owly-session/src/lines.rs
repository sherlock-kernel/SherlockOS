//! Lines of a pipe, each bounded: an overlong line is dropped whole, never kept in memory.

use std::io::{self, BufRead};

/// Longest line read from `owly`: a request with its preview (256 KiB before Base64) and fifty
/// names fits.
pub const LINE_MAX: usize = 512 * 1024;

/// One line, or the fact that one was too long.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Text(String),
    Overlong,
}

/// The lines of `reader`, split on `\n` (or on other bytes too), at most `max` bytes each.
/// Ends at the end of the input or at a read error.
pub struct Lines<R> {
    reader: R,
    max: usize,
    breaks: &'static [u8],
}

impl<R: BufRead> Lines<R> {
    pub fn new(reader: R, max: usize) -> Self {
        Lines {
            reader,
            max,
            breaks: b"\n",
        }
    }

    /// Split on each of `breaks`: `owly send` rewrites its progress after a `\r`.
    pub fn split_on(reader: R, max: usize, breaks: &'static [u8]) -> Self {
        Lines {
            reader,
            max,
            breaks,
        }
    }
}

impl<R: BufRead> Iterator for Lines<R> {
    type Item = io::Result<Line>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut line = Vec::new();
        let mut overlong = false;
        loop {
            let buffer = match self.reader.fill_buf() {
                Ok(buffer) => buffer,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Some(Err(error)),
            };
            if buffer.is_empty() {
                if line.is_empty() && !overlong {
                    return None;
                }
                break;
            }
            let (part, end) = match buffer.iter().position(|b| self.breaks.contains(b)) {
                Some(at) => (&buffer[..at], Some(at + 1)),
                None => (buffer, None),
            };
            if !overlong {
                if line.len() + part.len() > self.max {
                    overlong = true;
                    line = Vec::new();
                } else {
                    line.extend_from_slice(part);
                }
            }
            let used = end.unwrap_or(buffer.len());
            self.reader.consume(used);
            if end.is_some() {
                break;
            }
        }
        Some(Ok(if overlong {
            Line::Overlong
        } else {
            Line::Text(String::from_utf8_lossy(&line).into_owned())
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    fn read(input: &[u8], max: usize) -> Vec<Line> {
        Lines::new(BufReader::with_capacity(4, input), max)
            .map(|line| line.unwrap_or(Line::Overlong))
            .collect()
    }

    #[test]
    fn lines_are_split_and_the_last_one_kept() {
        assert_eq!(
            read(b"one\ntwo\nthree", 16),
            [
                Line::Text("one".into()),
                Line::Text("two".into()),
                Line::Text("three".into())
            ]
        );
        assert!(read(b"", 16).is_empty());
    }

    #[test]
    fn an_overlong_line_is_dropped_and_the_next_one_read() {
        assert_eq!(
            read(b"0123456789abcdef!\nok\n", 16),
            [Line::Overlong, Line::Text("ok".into())]
        );
        assert_eq!(
            read(b"0123456789abcdef", 16),
            [Line::Text("0123456789abcdef".into())]
        );
    }

    #[test]
    fn progress_rewritten_after_a_carriage_return_is_split() {
        let lines: Vec<Line> = Lines::split_on(&b"1 / 4 bytes\r2 / 4 bytes\n"[..], 64, b"\r\n")
            .map(|line| line.unwrap_or(Line::Overlong))
            .collect();
        assert_eq!(
            lines,
            [
                Line::Text("1 / 4 bytes".into()),
                Line::Text("2 / 4 bytes".into())
            ]
        );
    }

    #[test]
    fn invalid_utf8_is_replaced_not_refused() {
        assert_eq!(read(b"a\xffb\n", 16), [Line::Text("a\u{fffd}b".into())]);
    }
}
