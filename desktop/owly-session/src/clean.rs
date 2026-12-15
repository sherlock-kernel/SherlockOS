//! What comes from the network, made safe to show: bounded, without control or direction
//! characters, escaped before markup (ADR 0072).

/// Longest sender or device name shown, in characters.
pub const NAME_MAX: usize = 64;
/// Longest file name shown.
pub const FILE_MAX: usize = 128;
/// Longest link shown.
pub const LINK_MAX: usize = 2048;
/// Most items of a request listed; the others are counted.
pub const ITEMS_MAX: usize = 50;

/// Whether a character is never shown: controls, and the invisible ones that change the order
/// or the joining of the text around them (bidirectional overrides and isolates, zero-width
/// characters, the byte order mark).
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}')
}

/// The text without hidden characters, its runs of white space made one space, trimmed.
pub fn strip(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(4 * LINK_MAX));
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = !out.is_empty();
        } else if !hidden(c) {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(c);
        }
    }
    out
}

/// At most `max` characters, the last one « … » when the text was longer.
pub fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// A sender's or a device's name. Empty when nothing is left: the caller shows its own word.
pub fn name(text: &str) -> String {
    cut(&strip(text), NAME_MAX)
}

/// A file name: its last component only, so that it never reads as a path.
pub fn file_name(text: &str) -> String {
    let last = text.rsplit(['/', '\\']).next().unwrap_or_default();
    cut(&strip(last), FILE_MAX)
}

/// A link, shown as text and never opened.
pub fn link(text: &str) -> String {
    cut(&strip(text), LINK_MAX)
}

/// The text escaped for the notifications' markup (`<b>`, `<i>`, `<a>`).
pub fn markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_and_control_characters_are_removed() {
        assert_eq!(name("Jane\u{202E}gnp.exe"), "Janegnp.exe");
        assert_eq!(name("a\u{0}b\u{1b}[31mc\u{7f}"), "ab[31mc");
        assert_eq!(name("\u{FEFF}iPhone\u{200B} de\nJane\t "), "iPhone de Jane");
        assert_eq!(name(" \u{2066} \u{2069} "), "");
    }

    #[test]
    fn texts_are_bounded_with_an_ellipsis() {
        let long = "é".repeat(500);
        let short = name(&long);
        assert_eq!(short.chars().count(), NAME_MAX);
        assert!(short.ends_with('…'));
        assert_eq!(file_name(&long).chars().count(), FILE_MAX);
        assert_eq!(link(&"a".repeat(5000)).chars().count(), LINK_MAX);
        assert_eq!(cut("abc", 3), "abc");
    }

    #[test]
    fn a_file_name_never_reads_as_a_path() {
        assert_eq!(file_name("../../.ssh/authorized_keys"), "authorized_keys");
        assert_eq!(file_name("C:\\photos\\IMG_1.HEIC"), "IMG_1.HEIC");
        assert_eq!(file_name("IMG_0001.jpg"), "IMG_0001.jpg");
    }

    #[test]
    fn markup_is_escaped() {
        assert_eq!(
            markup("<a href=\"x\">Jane's</a> & co"),
            "&lt;a href=&quot;x&quot;&gt;Jane&#39;s&lt;/a&gt; &amp; co"
        );
    }
}
