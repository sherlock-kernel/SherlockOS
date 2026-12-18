//! A text of the phone made safe to show: valid UTF-8 (invalid bytes replaced), no control
//! character but the line break, no blank line runs, bounded.

/// What ends a text cut at its bound.
pub const ELLIPSIS: char = '…';

/// `bytes` as a text of at most `max` bytes: invalid UTF-8 replaced, control characters
/// dropped (a tab becomes a space, `\r\n` and `\r` become `\n`), at most two line breaks in a
/// row, trimmed, cut on a character with `…` when longer.
pub fn clean(bytes: &[u8], max: usize) -> String {
    let lossy = String::from_utf8_lossy(bytes);
    clean_str(&lossy, max)
}

/// The same as `clean`, for a text already in UTF-8.
pub fn clean_str(text: &str, max: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max));
    let mut breaks = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let c = match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                '\n'
            }
            '\t' => ' ',
            // Bidirectional overrides and isolates could turn a number or a name around.
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => continue,
            c if c.is_control() && c != '\n' => continue,
            c => c,
        };
        if c == '\n' {
            breaks += 1;
            if breaks > 2 {
                continue;
            }
        } else {
            breaks = 0;
        }
        out.push(c);
    }
    let trimmed = out.trim();
    cut(trimmed, max)
}

/// `text` cut to at most `max` bytes on a character boundary, `…` at the end when cut.
pub fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let room = max.saturating_sub(ELLIPSIS.len_utf8());
    let mut end = room;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = text[..end].trim_end().to_owned();
    out.push(ELLIPSIS);
    out
}

/// One line of `text`, for a title: line breaks become spaces.
pub fn one_line(text: &str) -> String {
    text.split('\n')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` for the body of a desktop notification, whose markup the daemon reads: `&`, `<` and
/// `>` escaped, so that the phone's text never becomes markup.
pub fn escape_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_and_overrides_are_dropped() {
        assert_eq!(clean(b"a\x00b\x1b[31mc\td", 100), "ab[31mc d");
        assert_eq!(clean_str("\u{202E}0612\u{2066}", 100), "0612");
        assert_eq!(clean(b"one\r\ntwo\rthree", 100), "one\ntwo\nthree");
        assert_eq!(clean(b"a\n\n\n\n\nb", 100), "a\n\nb");
    }

    #[test]
    fn invalid_utf8_is_replaced_and_the_bound_holds() {
        assert_eq!(clean(b"caf\xc3", 100), "caf\u{FFFD}");
        let long = "é".repeat(100);
        let cut = clean_str(&long, 11);
        assert!(cut.len() <= 11, "{cut}");
        assert!(cut.ends_with(ELLIPSIS));
        assert_eq!(clean_str("short", 5), "short");
    }

    #[test]
    fn markup_is_escaped() {
        assert_eq!(
            escape_markup("<b>a & b</b>"),
            "&lt;b&gt;a &amp; b&lt;/b&gt;"
        );
        assert_eq!(one_line("a\n b \n\nc"), "a b c");
    }
}
